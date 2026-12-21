//! Shell adapter for `cairn annotate` (Metabox v1 / Qualifier v0.8.0 ambient
//! annotations, span review, causal threads, atomic batch append, compaction,
//! annotation-drift probes, and read-only MCP views).

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use cairn_core::verified::ambient_annotations::{
    build_annotation_record, build_review_report, compute_span_content_hash,
    normalize_subject_path, parse_json_strict, parse_log, plan_compaction, reduce_annotations,
    resolve_writable_target, AmbientAnnotationsPolicy, AnnotationError, AnnotationKind,
    CompactionMode, MetaboxRecord, NewAnnotationRequest, ObservedSource, ParsedLog, Span,
    NON_CLAIMS, REVIEW_PLAN_DOMAIN,
};
use cairn_core::verified::annotation_drift_probe::{
    derive_change_scope_subjects, matches_exact_subject_components, project_annotation_drift,
    verify_saved_annotation_drift_receipt, AnnotationDriftMode, AnnotationDriftPolicy,
    AnnotationDriftProfileConfig, AnnotationDriftProjection, AnnotationDriftSelector,
    AnnotationDriftVerification, DriftProjectionRequest, LogInventoryEntry,
    ANNOTATION_DRIFT_PRODUCER_ID,
};
use cairn_core::verified::evidence::canonical_json;
use cairn_core::verified::probe::is_blake3_hex;
use cairn_core::{
    all_probe_assertions_passed, blake3_hex, canonical_json_hash, evaluate_probe_assertions,
    parse_content_bound_requirement_registry_value, probe_declaration_hash, probe_receipt_hash,
    validate_content_bound_requirement_registry, validate_probe_declaration, Policy,
    CONTENT_BOUND_REQUIREMENT_REGISTRY_SCHEMA_V1, PROBE_RECEIPT_SCHEMA_V1,
};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::Dir;
use serde_json::{json, Value};

use crate::support::{
    default_policy_path, load_policy_file, print_json, safe_relative_path, CapabilityRoot,
    CapabilityRootKind,
};

const DEFAULT_PACK_DIR: &str = ".cairn/annotation-packs";
const MAX_SOURCE_READ_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SCAN_ENTRIES: usize = 16_384;
const MAX_PROBE_DECL_BYTES: u64 = 64 * 1024;

pub(crate) fn run_annotate(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    let Some(subcommand) = args.first().map(String::as_str) else {
        return Err("annotate requires a subcommand: record, reply, replace, resolve, close, show, threads, review, compact, probe, or probe-receipt".into());
    };
    let rest = &args[1..];
    match subcommand {
        "record" => run_record(rest),
        "reply" => run_reply(rest),
        "replace" => run_replace(rest),
        "resolve" | "close" => run_resolve(rest),
        "show" => run_show(rest),
        "threads" => run_threads(rest),
        "review" => run_review(rest),
        "compact" => run_compact(rest),
        "probe" => run_annotate_probe(rest),
        "probe-receipt" => run_annotate_probe_receipt(rest),
        other => Err(format!("unknown annotate subcommand: {other}").into()),
    }
}

struct LockGuard {
    parent: Dir,
    leaf: PathBuf,
}

impl LockGuard {
    fn acquire(cap: &CapabilityRoot, log_rel: &Path) -> Result<Self, Box<dyn Error>> {
        let lock_rel = lock_path_for(log_rel)?;
        if let Some(parent_rel) = lock_rel.parent().filter(|p| !p.as_os_str().is_empty()) {
            cap.create_dir_all(parent_rel)?;
        }
        let parent_rel = lock_rel
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let leaf = PathBuf::from(
            lock_rel
                .file_name()
                .ok_or("annotation log lock path requires filename")?,
        );
        let parent = open_dir_nofollow(cap, parent_rel)?;
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        let mut file = parent
            .open_with(&leaf, &opts)
            .map_err(|e| format!("annotation.lock.busy: failed to acquire lock: {e}"))?;
        use std::io::Write;
        writeln!(file, "pid={}", std::process::id())?;
        file.sync_all()?;
        Ok(Self { parent, leaf })
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = self.parent.remove_file(&self.leaf);
    }
}

fn lock_path_for(log_rel: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let name = log_rel
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("annotation log path must have valid UTF-8 filename")?;
    let lock_name = format!(".{name}.lock");
    Ok(
        match log_rel.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(parent) => parent.join(lock_name),
            None => PathBuf::from(lock_name),
        },
    )
}

static PUBLISH_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);
const MAX_TEMP_PUBLISH_ATTEMPTS: usize = 64;

fn open_dir_nofollow(cap: &CapabilityRoot, rel: &Path) -> Result<Dir, Box<dyn Error>> {
    cap.open_dir_nofollow(rel).map_err(Into::into)
}

fn atomic_publish_bytes(
    cap: &CapabilityRoot,
    rel: &Path,
    bytes: &[u8],
) -> Result<(), Box<dyn Error>> {
    let rel = cap.relative(rel)?;
    if let Some(parent_rel) = rel.parent().filter(|p| !p.as_os_str().is_empty()) {
        cap.create_dir_all(parent_rel)?;
    }
    let parent_rel = rel
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let leaf = rel
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or("invalid destination filename")?;
    let dir = open_dir_nofollow(cap, parent_rel)?;

    // Reject symlink or non-regular destination before writing or overwriting.
    if let Ok(meta) = dir.symlink_metadata(leaf) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(
                "annotation.destination.unsafe: destination is symlink or non-regular".into(),
            );
        }
    }

    let content_tag = &blake3_hex(bytes)[..16];
    let pid = std::process::id();
    let mut opts = cap_std::fs::OpenOptions::new();
    opts.write(true).create_new(true).follow(FollowSymlinks::No);

    let mut chosen_tmp: Option<(String, cap_std::fs::File)> = None;
    for _ in 0..MAX_TEMP_PUBLISH_ATTEMPTS {
        let seq = PUBLISH_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = format!(".{leaf}.tmp.{pid}.{seq}.{content_tag}");
        match dir.open_with(&candidate, &opts) {
            Ok(file) => {
                chosen_tmp = Some((candidate, file));
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let (tmp_name, mut file) = chosen_tmp
        .ok_or("annotation.publish.temp_collision: failed to allocate unique temporary file")?;

    let write_res: Result<(), Box<dyn Error>> = (|| {
        use std::io::Write;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        dir.rename(&tmp_name, &dir, leaf)?;
        if let Ok(d) = dir.open(".") {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = dir.remove_file(&tmp_name);
        return Err(err);
    }
    Ok(())
}

fn read_optional_log(
    cap: &CapabilityRoot,
    log_rel: &Path,
    policy: &AmbientAnnotationsPolicy,
) -> Result<Option<Vec<u8>>, Box<dyn Error>> {
    match cap.read_bounded(log_rel, policy.max_log_bytes as u64) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("annotation.log.unreadable: {e}").into()),
    }
}

fn current_rfc3339_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Pure civil-from-days UTC formatting (Howard Hinnant algorithm).
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097).cast_unsigned();
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn default_issuer() -> String {
    std::env::var("USER")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local-user".to_string())
}

fn observe_git_commits(root: &Path, refs: impl Iterator<Item = String>) -> BTreeMap<String, bool> {
    let mut map = BTreeMap::new();
    for r in refs {
        if map.contains_key(&r) {
            continue;
        }
        let Some(oid) = r.strip_prefix("git:") else {
            continue;
        };
        if !(oid.len() == 40 || oid.len() == 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
            map.insert(r, false);
            continue;
        }
        let ok = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["cat-file", "-t", oid])
            .output()
            .is_ok_and(|out| {
                out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "commit"
            });
        map.insert(r, ok);
    }
    map
}

fn load_annotations_policy(
    policy_path: &Path,
) -> Result<(Policy, AmbientAnnotationsPolicy), Box<dyn Error>> {
    let policy = load_policy_file(policy_path.to_path_buf())?;
    let ann_policy = AmbientAnnotationsPolicy::from_policy_value(&policy.raw)?;
    Ok((policy, ann_policy))
}

struct ParsedSubjectSpan {
    subject: String,
    line_range: Option<(usize, usize)>,
}

fn parse_subject_and_span(raw: &str) -> Result<ParsedSubjectSpan, Box<dyn Error>> {
    if raw.contains("://") {
        return Ok(ParsedSubjectSpan {
            subject: normalize_subject_path(raw)?,
            line_range: None,
        });
    }
    if let Some((path_part, span_part)) = raw.rsplit_once(':') {
        if !path_part.is_empty() && !span_part.is_empty() {
            let mut segs = span_part.split('-');
            let start = segs
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or_else(|| format!("invalid line number in `{raw}`"))?;
            let end = match segs.next() {
                Some(s) => s
                    .parse::<usize>()
                    .map_err(|_| format!("invalid end line number in `{raw}`"))?,
                None => start,
            };
            if segs.next().is_some() || start == 0 || end < start {
                return Err(format!("invalid span range in `{raw}`").into());
            }
            return Ok(ParsedSubjectSpan {
                subject: normalize_subject_path(path_part)?,
                line_range: Some((start, end)),
            });
        }
    }
    Ok(ParsedSubjectSpan {
        subject: normalize_subject_path(raw)?,
        line_range: None,
    })
}

fn observe_source(cap: &CapabilityRoot, subject: &str) -> ObservedSource {
    if subject.contains("://") {
        return ObservedSource::Missing;
    }
    let rel = match cap.relative(Path::new(subject)) {
        Ok(r) => r,
        Err(e) => return ObservedSource::Diagnostic(format!("unsafe subject path: {e}")),
    };
    match cap.read_bounded(&rel, MAX_SOURCE_READ_BYTES) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(s) => ObservedSource::Available(s),
            Err(_) => ObservedSource::Diagnostic("source file is not valid UTF-8".to_string()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => ObservedSource::Missing,
        Err(e) => ObservedSource::Diagnostic(format!("source unreadable or unsafe: {e}")),
    }
}

fn default_log_for_subject(subject: &str) -> Result<PathBuf, Box<dyn Error>> {
    if subject.contains("://") {
        return Err("URI subject requires explicit --log PATH".into());
    }
    Ok(PathBuf::from(format!("{subject}.qual")))
}

struct CommonWriteOpts {
    root: PathBuf,
    policy_path: PathBuf,
    log_path: Option<PathBuf>,
    issuer: String,
    issuer_type: Option<String>,
    created_at: String,
    tags: Vec<String>,
    git_ref: Option<String>,
    format: String,
}

fn parse_common_write_opts(
    args: &[String],
) -> Result<(CommonWriteOpts, Vec<String>), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut log_path = None;
    let mut issuer = None;
    let mut issuer_type = None;
    let mut created_at = None;
    let mut tags = Vec::new();
    let mut git_ref = None;
    let mut session = None;
    let mut format = "json".to_string();
    let mut positionals = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                root = PathBuf::from(require_opt_val(args, &mut i, "--root")?);
            }
            "--policy" => {
                policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?);
            }
            "--log" => {
                log_path = Some(PathBuf::from(require_opt_val(args, &mut i, "--log")?));
            }
            "--issuer" => {
                issuer = Some(require_opt_val(args, &mut i, "--issuer")?);
            }
            "--issuer-type" => {
                issuer_type = Some(require_opt_val(args, &mut i, "--issuer-type")?);
            }
            "--created-at" => {
                created_at = Some(require_opt_val(args, &mut i, "--created-at")?);
            }
            "--tag" => {
                tags.push(require_opt_val(args, &mut i, "--tag")?);
            }
            "--ref" => {
                git_ref = Some(require_opt_val(args, &mut i, "--ref")?);
            }
            "--session" => {
                session = Some(require_opt_val(args, &mut i, "--session")?);
            }
            "--format" => {
                format = require_opt_val(args, &mut i, "--format")?;
            }
            arg if arg.starts_with("--") => {
                return Err(format!("unknown option: {arg}").into());
            }
            pos => {
                positionals.push(pos.to_string());
                i += 1;
            }
        }
    }
    if let Some(s) = session {
        tags.push(format!("session:{s}"));
    }
    if !matches!(format.as_str(), "json" | "text") {
        return Err("invalid --format (expected json or text)".into());
    }
    Ok((
        CommonWriteOpts {
            root,
            policy_path,
            log_path,
            issuer: issuer.unwrap_or_else(default_issuer),
            issuer_type,
            created_at: created_at.unwrap_or_else(current_rfc3339_utc),
            tags,
            git_ref,
            format,
        },
        positionals,
    ))
}

fn require_opt_val(args: &[String], idx: &mut usize, flag: &str) -> Result<String, Box<dyn Error>> {
    let val = args
        .get(*idx + 1)
        .filter(|v| !v.is_empty() && !v.starts_with("--"))
        .ok_or_else(|| format!("{flag} requires a value"))?
        .clone();
    *idx += 2;
    Ok(val)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StdinRecordRequest {
    subject: String,
    kind: String,
    message: String,
    #[serde(default)]
    start_line: Option<usize>,
    #[serde(default)]
    end_line: Option<usize>,
    #[serde(default)]
    start_col: Option<usize>,
    #[serde(default)]
    end_col: Option<usize>,
    #[serde(default)]
    issuer: Option<String>,
    #[serde(default)]
    issuer_type: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    references: Option<String>,
    #[serde(default)]
    supersedes: Option<String>,
    #[serde(rename = "ref", default)]
    git_ref: Option<String>,
    #[serde(default)]
    log: Option<String>,
}

fn run_record(args: &[String]) -> Result<(), Box<dyn Error>> {
    if args.iter().any(|a| a == "--stdin") {
        let filtered: Vec<String> = args.iter().filter(|a| *a != "--stdin").cloned().collect();
        let (opts, positionals) = parse_common_write_opts(&filtered)?;
        if !positionals.is_empty() {
            return Err("record --stdin accepts no positional arguments".into());
        }
        return run_record_stdin(opts);
    }

    let (opts, positionals) = parse_common_write_opts(args)?;
    if positionals.len() != 3 {
        return Err(
            "usage: cairn annotate record <kind> <subject[:line[-end]]> <message> [options]".into(),
        );
    }
    let kind = AnnotationKind::parse(&positionals[0])?;
    let ParsedSubjectSpan {
        subject,
        line_range,
    } = parse_subject_and_span(&positionals[1])?;
    let message = positionals[2].clone();

    let (_, ann_policy) = load_annotations_policy(&opts.policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &opts.root)?;

    let span = match line_range {
        Some((start, end)) => {
            let obs = observe_source(&cap, &subject);
            let content_hash = match obs {
                ObservedSource::Available(text) => compute_span_content_hash(&text, start, end),
                ObservedSource::Missing => None,
                ObservedSource::Diagnostic(diag) => {
                    return Err(format!("cannot bind span for `{subject}`: {diag}").into());
                }
            };
            Some(Span {
                start_line: start,
                end_line: end,
                start_col: None,
                end_col: None,
                content_hash,
            })
        }
        None => None,
    };

    let record = build_annotation_record(
        NewAnnotationRequest {
            subject: subject.clone(),
            issuer: opts.issuer,
            issuer_type: opts.issuer_type,
            created_at: opts.created_at,
            kind,
            message,
            span,
            tags: opts.tags,
            references: None,
            supersedes: None,
            git_ref: opts.git_ref,
        },
        &ann_policy,
    )?;

    let log_rel = match &opts.log_path {
        Some(p) => cap.relative(p)?,
        None => cap.relative(&default_log_for_subject(&subject)?)?,
    };
    let append_res = append_records_locked(&cap, &opts.root, &log_rel, &[record], &ann_policy)?;

    if opts.format == "text" {
        println!("{}", append_res["ids"][0].as_str().unwrap_or_default());
        Ok(())
    } else {
        print_json(append_res)
    }
}

fn run_record_stdin(opts: CommonWriteOpts) -> Result<(), Box<dyn Error>> {
    use std::io::Read;
    let (_, ann_policy) = load_annotations_policy(&opts.policy_path)?;
    let mut raw_stdin = String::new();
    std::io::stdin()
        .take((ann_policy.max_log_bytes as u64).saturating_add(1))
        .read_to_string(&mut raw_stdin)?;
    if raw_stdin.len() > ann_policy.max_log_bytes {
        return Err("annotation.batch.oversize: stdin exceeds max_log_bytes".into());
    }

    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &opts.root)?;
    let mut requests = Vec::new();
    for line in raw_stdin.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let _ = parse_json_strict(line, ann_policy.max_depth)?;
        let req: StdinRecordRequest = serde_json::from_str(line)?;
        requests.push(req);
    }
    if requests.is_empty() {
        return Err("annotation.batch.empty: --stdin contained no records".into());
    }

    let mut target_log_rel: Option<PathBuf> = opts
        .log_path
        .as_ref()
        .map(|p| cap.relative(p))
        .transpose()?;
    let mut built_records = Vec::with_capacity(requests.len());

    for req in requests {
        let subject = normalize_subject_path(&req.subject)?;
        let item_log_rel = match (&opts.log_path, &req.log) {
            (Some(cli_log), Some(item_log)) => {
                let c = cap.relative(cli_log)?;
                let i = cap.relative(Path::new(item_log))?;
                if c != i {
                    return Err(
                        "annotation.batch.mixed_destination: item log differs from --log".into(),
                    );
                }
                c
            }
            (Some(cli_log), None) => cap.relative(cli_log)?,
            (None, Some(item_log)) => cap.relative(Path::new(item_log))?,
            (None, None) => cap.relative(&default_log_for_subject(&subject)?)?,
        };
        if let Some(prev) = &target_log_rel {
            if prev != &item_log_rel {
                return Err(
                    "annotation.batch.mixed_destination: batch targets multiple logs".into(),
                );
            }
        } else {
            target_log_rel = Some(item_log_rel);
        }

        let span = match req.start_line {
            Some(start) => {
                let end = req.end_line.unwrap_or(start);
                let obs = observe_source(&cap, &subject);
                let content_hash = match obs {
                    ObservedSource::Available(text) => compute_span_content_hash(&text, start, end),
                    ObservedSource::Missing => None,
                    ObservedSource::Diagnostic(diag) => {
                        return Err(format!("annotation.batch.source_unreadable: {diag}").into());
                    }
                };
                Some(Span {
                    start_line: start,
                    end_line: end,
                    start_col: req.start_col,
                    end_col: req.end_col,
                    content_hash,
                })
            }
            None => None,
        };

        let kind = AnnotationKind::parse(&req.kind)?;
        let rec = build_annotation_record(
            NewAnnotationRequest {
                subject,
                issuer: req.issuer.unwrap_or_else(|| opts.issuer.clone()),
                issuer_type: req.issuer_type.or_else(|| opts.issuer_type.clone()),
                created_at: req.created_at.unwrap_or_else(|| opts.created_at.clone()),
                kind,
                message: req.message,
                span,
                tags: req.tags,
                references: req.references,
                supersedes: req.supersedes,
                git_ref: req.git_ref,
            },
            &ann_policy,
        )?;
        built_records.push(rec);
    }

    let log_rel = target_log_rel.ok_or("annotation.batch.no_destination")?;
    let res = append_records_locked(&cap, &opts.root, &log_rel, &built_records, &ann_policy)?;
    if opts.format == "text" {
        for id in res["ids"].as_array().into_iter().flatten() {
            println!("{}", id.as_str().unwrap_or_default());
        }
        Ok(())
    } else {
        print_json(res)
    }
}

fn append_records_locked(
    cap: &CapabilityRoot,
    root: &Path,
    log_rel: &Path,
    records: &[MetaboxRecord],
    policy: &AmbientAnnotationsPolicy,
) -> Result<Value, Box<dyn Error>> {
    let _lock = LockGuard::acquire(cap, log_rel)?;
    let existing = read_optional_log(cap, log_rel, policy)?.unwrap_or_default();

    // Simulate successive graph states across the full batch before publishing any byte.
    let mut simulated = existing.clone();
    for rec in records {
        if let Some(target_id) = rec
            .body
            .get("references")
            .and_then(Value::as_str)
            .or_else(|| rec.body.get("supersedes").and_then(Value::as_str))
        {
            let parsed_cur = parse_log(&simulated, policy)?;
            let commit_refs = collect_git_refs(&parsed_cur);
            let observed_commits = observe_git_commits(root, commit_refs.into_iter());
            let graph = reduce_annotations(&parsed_cur, policy, &observed_commits)?;
            let _ = resolve_writable_target(&graph, target_id)?;
        }
        simulated.extend_from_slice(rec.raw_line.as_bytes());
        simulated.push(b'\n');
    }

    // Validate the final simulated stream completely (size, records, edges, cycles, conflicts).
    let parsed_final = parse_log(&simulated, policy)?;
    let mut final_refs = collect_git_refs(&parsed_final);
    for rec in records {
        if let Some(r) = rec.body.get("ref").and_then(Value::as_str) {
            final_refs.push(r.to_string());
        }
    }
    let observed_commits = observe_git_commits(root, final_refs.into_iter());
    let _ = reduce_annotations(&parsed_final, policy, &observed_commits)?;

    // Recheck existing file bytes haven't drifted under lock before atomic publish.
    let recheck = read_optional_log(cap, log_rel, policy)?.unwrap_or_default();
    if recheck != existing {
        return Err("annotation.log.concurrent_modification".into());
    }

    atomic_publish_bytes(cap, log_rel, &simulated)?;
    let ids: Vec<String> = records.iter().map(|r| r.id.clone()).collect();
    Ok(json!({
        "schema": "cairn.annotate.append.v1",
        "log": log_rel.to_string_lossy().replace('\\', "/"),
        "appended": ids.len(),
        "ids": ids,
        "stream_blake3": blake3_hex(&simulated),
        "non_claims": NON_CLAIMS,
    }))
}

fn collect_git_refs(parsed: &ParsedLog) -> Vec<String> {
    parsed
        .records()
        .filter_map(|r| {
            r.body
                .get("ref")
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .collect()
}

fn resolve_log_from_opts(
    cap: &CapabilityRoot,
    opts: &CommonWriteOpts,
    subject_hint: Option<&str>,
) -> Result<PathBuf, Box<dyn Error>> {
    match (&opts.log_path, subject_hint) {
        (Some(p), _) => Ok(cap.relative(p)?),
        (None, Some(subj)) => Ok(cap.relative(&default_log_for_subject(subj)?)?),
        (None, None) => Err("operation requires --log PATH".into()),
    }
}

fn run_reply(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut kind_opt: Option<String> = None;
    let mut filtered = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--kind" {
            kind_opt = Some(require_opt_val(args, &mut i, "--kind")?);
        } else {
            filtered.push(args[i].clone());
            i += 1;
        }
    }
    let (opts, positionals) = parse_common_write_opts(&filtered)?;
    if positionals.len() != 2 {
        return Err(
            "usage: cairn annotate reply <target_id> <message> --log PATH [options]".into(),
        );
    }
    let target_input = &positionals[0];
    let message = positionals[1].clone();
    let kind = AnnotationKind::parse(kind_opt.as_deref().unwrap_or("comment"))?;

    let (_, ann_policy) = load_annotations_policy(&opts.policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &opts.root)?;
    let log_rel = resolve_log_from_opts(&cap, &opts, None)?;
    let existing =
        read_optional_log(&cap, &log_rel, &ann_policy)?.ok_or("annotation.log.not_found")?;
    let parsed = parse_log(&existing, &ann_policy)?;
    let observed_commits = observe_git_commits(&opts.root, collect_git_refs(&parsed).into_iter());
    let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
    let target_id = resolve_writable_target(&graph, target_input)?;
    let subject = graph.nodes[&target_id].record.subject.clone();

    let rec = build_annotation_record(
        NewAnnotationRequest {
            subject,
            issuer: opts.issuer,
            issuer_type: opts.issuer_type,
            created_at: opts.created_at,
            kind,
            message,
            span: None,
            tags: opts.tags,
            references: Some(target_id),
            supersedes: None,
            git_ref: opts.git_ref,
        },
        &ann_policy,
    )?;
    let res = append_records_locked(&cap, &opts.root, &log_rel, &[rec], &ann_policy)?;
    if opts.format == "text" {
        println!("{}", res["ids"][0].as_str().unwrap_or_default());
        Ok(())
    } else {
        print_json(res)
    }
}

fn run_replace(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (opts, positionals) = parse_common_write_opts(args)?;
    if positionals.len() != 3 {
        return Err(
            "usage: cairn annotate replace <target_id> <kind> <message> --log PATH [options]"
                .into(),
        );
    }
    let target_input = &positionals[0];
    let kind = AnnotationKind::parse(&positionals[1])?;
    let message = positionals[2].clone();

    let (_, ann_policy) = load_annotations_policy(&opts.policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &opts.root)?;
    let log_rel = resolve_log_from_opts(&cap, &opts, None)?;
    let existing =
        read_optional_log(&cap, &log_rel, &ann_policy)?.ok_or("annotation.log.not_found")?;
    let parsed = parse_log(&existing, &ann_policy)?;
    let observed_commits = observe_git_commits(&opts.root, collect_git_refs(&parsed).into_iter());
    let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
    let target_id = resolve_writable_target(&graph, target_input)?;
    let target_node = &graph.nodes[&target_id];

    let rec = build_annotation_record(
        NewAnnotationRequest {
            subject: target_node.record.subject.clone(),
            issuer: opts.issuer,
            issuer_type: opts.issuer_type,
            created_at: opts.created_at,
            kind,
            message,
            span: target_node.annotation.span.clone(),
            tags: opts.tags,
            references: None,
            supersedes: Some(target_id),
            git_ref: opts.git_ref,
        },
        &ann_policy,
    )?;
    let res = append_records_locked(&cap, &opts.root, &log_rel, &[rec], &ann_policy)?;
    if opts.format == "text" {
        println!("{}", res["ids"][0].as_str().unwrap_or_default());
        Ok(())
    } else {
        print_json(res)
    }
}

fn run_resolve(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut reason_opt: Option<String> = None;
    let mut filtered = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--reason" {
            reason_opt = Some(require_opt_val(args, &mut i, "--reason")?);
        } else {
            filtered.push(args[i].clone());
            i += 1;
        }
    }
    let (mut opts, positionals) = parse_common_write_opts(&filtered)?;
    if positionals.is_empty() || positionals.len() > 2 {
        return Err("usage: cairn annotate resolve <target_id> --reason <fixed|wontfix|duplicate|invalid|obsolete> [message] --log PATH [options]".into());
    }
    let reason =
        reason_opt.ok_or("resolve requires --reason <fixed|wontfix|duplicate|invalid|obsolete>")?;
    let reason_tag = format!("reason:{reason}");
    if !opts.tags.iter().any(|t| t == &reason_tag) {
        opts.tags.push(reason_tag);
    }
    let target_input = &positionals[0];
    let message = positionals
        .get(1)
        .cloned()
        .unwrap_or_else(|| format!("resolved ({reason})"));

    let (_, ann_policy) = load_annotations_policy(&opts.policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &opts.root)?;
    let log_rel = resolve_log_from_opts(&cap, &opts, None)?;
    let existing =
        read_optional_log(&cap, &log_rel, &ann_policy)?.ok_or("annotation.log.not_found")?;
    let parsed = parse_log(&existing, &ann_policy)?;
    let observed_commits = observe_git_commits(&opts.root, collect_git_refs(&parsed).into_iter());
    let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
    let target_id = resolve_writable_target(&graph, target_input)?;
    let subject = graph.nodes[&target_id].record.subject.clone();

    let rec = build_annotation_record(
        NewAnnotationRequest {
            subject,
            issuer: opts.issuer,
            issuer_type: opts.issuer_type,
            created_at: opts.created_at,
            kind: AnnotationKind::Resolve,
            message,
            span: None,
            tags: opts.tags,
            references: None,
            supersedes: Some(target_id),
            git_ref: opts.git_ref,
        },
        &ann_policy,
    )?;
    let res = append_records_locked(&cap, &opts.root, &log_rel, &[rec], &ann_policy)?;
    if opts.format == "text" {
        println!("{}", res["ids"][0].as_str().unwrap_or_default());
        Ok(())
    } else {
        print_json(res)
    }
}

fn discover_qual_logs(
    cap: &CapabilityRoot,
    roots: &[PathBuf],
    exclusions: &[&str],
    reject_symlinks: bool,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut found = BTreeSet::new();
    let mut stack: Vec<PathBuf> = roots.to_vec();
    let mut visited = 0usize;

    while let Some(dir_rel) = stack.pop() {
        let entries = match cap.entries_bounded(&dir_rel, MAX_SCAN_ENTRIES) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("annotation.scan.error: {e}").into()),
        };
        for entry in entries {
            visited += 1;
            if visited > MAX_SCAN_ENTRIES {
                return Err("annotation.scan.budget_exceeded".into());
            }
            let name = entry.file_name().to_string_lossy();
            if exclusions.iter().any(|ex| ex == &name.as_ref()) {
                continue;
            }
            let child = if dir_rel == Path::new(".") {
                PathBuf::from(entry.file_name())
            } else {
                dir_rel.join(entry.file_name())
            };
            let ft = entry.file_type();
            if ft.is_symlink() {
                if reject_symlinks || name.ends_with(".qual") {
                    return Err(
                        format!("annotation.scan.symlink_rejected: {}", child.display()).into(),
                    );
                }
                continue;
            }
            if ft.is_dir() {
                stack.push(child);
            } else if ft.is_file() && name.ends_with(".qual") {
                found.insert(child);
            }
        }
    }
    Ok(found.into_iter().collect())
}

fn collect_selected_logs(
    cap: &CapabilityRoot,
    log_opt: Option<&Path>,
    subject_opt: Option<&str>,
    ann_policy: &AmbientAnnotationsPolicy,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    if let Some(log) = log_opt {
        return Ok(vec![cap.relative(log)?]);
    }
    if let Some(subj) = subject_opt {
        let subj_norm = normalize_subject_path(subj)?;
        let mut logs = BTreeSet::new();
        let sidecar = default_log_for_subject(&subj_norm)?;
        match cap.metadata_nofollow(&sidecar) {
            Ok(_) => {
                logs.insert(cap.relative(&sidecar)?);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("annotation.log.unreadable: {e}").into()),
        }
        if let Some(parent) = Path::new(&subj_norm)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            let dir_log = parent.join(".qual");
            match cap.metadata_nofollow(&dir_log) {
                Ok(_) => {
                    logs.insert(cap.relative(&dir_log)?);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("annotation.log.unreadable: {e}").into()),
            }
        } else {
            match cap.metadata_nofollow(Path::new(".qual")) {
                Ok(_) => {
                    logs.insert(PathBuf::from(".qual"));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("annotation.log.unreadable: {e}").into()),
            }
        }
        let discovered = discover_qual_logs(
            cap,
            &[PathBuf::from(".")],
            &[".git", "target", ".cairn", "node_modules"],
            false,
        )?;
        let selected = [subj_norm];
        for cand in discovered {
            if logs.contains(&cand) {
                continue;
            }
            if let Some(bytes) = read_optional_log(cap, &cand, ann_policy)? {
                let parsed = parse_log(&bytes, ann_policy)?;
                if parsed
                    .records()
                    .any(|r| matches_exact_subject_components(&r.subject, &selected))
                {
                    logs.insert(cand);
                }
            }
        }
        return Ok(logs.into_iter().collect());
    }
    discover_qual_logs(
        cap,
        &[PathBuf::from(".")],
        &[".git", "target", ".cairn", "node_modules"],
        true,
    )
}

fn run_show(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut log_path = None;
    let mut history = false;
    let mut format = "json".to_string();
    let mut target = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = PathBuf::from(require_opt_val(args, &mut i, "--root")?),
            "--policy" => policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?),
            "--log" => log_path = Some(PathBuf::from(require_opt_val(args, &mut i, "--log")?)),
            "--format" => format = require_opt_val(args, &mut i, "--format")?,
            "--history" => {
                history = true;
                i += 1;
            }
            arg if arg.starts_with("--") => return Err(format!("unknown option: {arg}").into()),
            pos => {
                if target.replace(pos.to_string()).is_some() {
                    return Err("show accepts a single annotation ID".into());
                }
                i += 1;
            }
        }
    }
    let id = target.ok_or("show requires an annotation ID")?;
    let (_, ann_policy) = load_annotations_policy(&policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root)?;
    let logs = collect_selected_logs(&cap, log_path.as_deref(), None, &ann_policy)?;

    for log_rel in logs {
        let Some(bytes) = read_optional_log(&cap, &log_rel, &ann_policy)? else {
            continue;
        };
        let parsed = parse_log(&bytes, &ann_policy)?;
        let observed_commits = observe_git_commits(&root, collect_git_refs(&parsed).into_iter());
        let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
        if let Some(node) = graph.nodes.get(&id) {
            let history_chain = if history {
                let mut chain = Vec::new();
                for nid in &graph.topo_order {
                    let n = &graph.nodes[nid];
                    if n.root_id == node.root_id {
                        chain.push(json!({
                            "id": n.record.id,
                            "kind": n.annotation.kind.as_str(),
                            "issuer": n.record.issuer,
                            "created_at": n.record.created_at,
                            "message": n.annotation.message,
                            "references": n.annotation.references,
                            "supersedes": n.annotation.supersedes,
                        }));
                    }
                }
                Some(chain)
            } else {
                None
            };
            let payload = json!({
                "schema": "cairn.annotate.show.v1",
                "log": safe_relative_path(&root, &log_rel),
                "id": node.record.id,
                "root_id": node.root_id,
                "tip_id": node.tip_id,
                "subject": node.record.subject,
                "kind": node.annotation.kind.as_str(),
                "issuer": node.record.issuer,
                "issuer_type": node.record.issuer_type,
                "created_at": node.record.created_at,
                "message": node.annotation.message,
                "span": node.annotation.span,
                "tags": node.annotation.tags,
                "open": node.open,
                "closure": node.closure,
                "history": history_chain,
                "non_claims": NON_CLAIMS,
            });
            if format == "text" {
                println!(
                    "{} [{}] {} ({}): {}",
                    node.record.id,
                    node.annotation.kind.as_str(),
                    node.record.subject,
                    if node.open { "open" } else { "closed" },
                    node.annotation.message
                );
                return Ok(());
            }
            return print_json(payload);
        }
    }
    Err(format!("annotation `{id}` not found").into())
}

fn inspect_threads_payload(
    root: &Path,
    policy_path: &Path,
    log_opt: Option<&Path>,
    subject_opt: Option<&str>,
    open_only: bool,
) -> Result<Value, Box<dyn Error>> {
    let (_, ann_policy) = load_annotations_policy(policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;
    let logs = collect_selected_logs(&cap, log_opt, subject_opt, &ann_policy)?;

    let mut all_threads = Vec::new();
    let mut fork_conflicts = Vec::new();
    let mut opaque_count = 0usize;

    for log_rel in &logs {
        let Some(bytes) = read_optional_log(&cap, log_rel, &ann_policy)? else {
            continue;
        };
        let parsed = parse_log(&bytes, &ann_policy)?;
        let observed_commits = observe_git_commits(root, collect_git_refs(&parsed).into_iter());
        let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
        opaque_count += graph.opaque_ids.len();
        fork_conflicts.extend(graph.fork_conflicts);
        for t in graph.threads {
            if let Some(subj) = subject_opt {
                if !matches_exact_subject_components(&t.subject, &[normalize_subject_path(subj)?]) {
                    continue;
                }
            }
            if open_only && !t.open {
                continue;
            }
            all_threads.push(t);
        }
    }
    all_threads.sort_by(|a, b| (&a.subject, &a.root_id).cmp(&(&b.subject, &b.root_id)));

    Ok(json!({
        "schema": "cairn.annotate.threads.v1",
        "logs": logs.iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>(),
        "threads": all_threads,
        "fork_conflicts": fork_conflicts,
        "opaque_count": opaque_count,
        "non_claims": NON_CLAIMS,
    }))
}

fn inspect_review_payload(
    root: &Path,
    policy_path: &Path,
    log_opt: Option<&Path>,
    subject_opt: Option<&str>,
    open_only: bool,
) -> Result<Value, Box<dyn Error>> {
    let (_, ann_policy) = load_annotations_policy(policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;
    let logs = collect_selected_logs(&cap, log_opt, subject_opt, &ann_policy)?;

    let mut all_rows = Vec::new();
    let mut fork_conflicts = Vec::new();
    let mut sources: BTreeMap<String, ObservedSource> = BTreeMap::new();

    for log_rel in &logs {
        let Some(bytes) = read_optional_log(&cap, log_rel, &ann_policy)? else {
            continue;
        };
        let parsed = parse_log(&bytes, &ann_policy)?;
        let observed_commits = observe_git_commits(root, collect_git_refs(&parsed).into_iter());
        let graph = reduce_annotations(&parsed, &ann_policy, &observed_commits)?;
        fork_conflicts.extend(graph.fork_conflicts.clone());
        for id in &graph.open_tip_ids {
            let subj = &graph.nodes[id].record.subject;
            if !sources.contains_key(subj) {
                sources.insert(subj.clone(), observe_source(&cap, subj));
            }
        }
        let report = build_review_report(&graph, &sources, &ann_policy, open_only)?;
        for row in report.rows {
            if let Some(subj) = subject_opt {
                if !matches_exact_subject_components(&row.subject, &[normalize_subject_path(subj)?])
                {
                    continue;
                }
            }
            all_rows.push(row);
        }
    }
    all_rows.sort_by(|a, b| (&a.subject, &a.metabox_id).cmp(&(&b.subject, &b.metabox_id)));

    let mut preimage = Vec::from(REVIEW_PLAN_DOMAIN.as_bytes());
    preimage.push(0);
    preimage.extend_from_slice(
        canonical_json(&json!({
            "schema": REVIEW_PLAN_DOMAIN,
            "rows": all_rows,
        }))
        .as_bytes(),
    );
    let review_plan_hash = blake3_hex(&preimage);

    Ok(json!({
        "schema": "cairn.annotation-review.v1",
        "logs": logs.iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>(),
        "rows": all_rows,
        "fork_conflicts": fork_conflicts,
        "review_plan_hash": review_plan_hash,
        "non_claims": NON_CLAIMS,
    }))
}

fn run_threads(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut log_path = None;
    let mut subject = None;
    let mut open_only = false;
    let mut format = "json".to_string();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = PathBuf::from(require_opt_val(args, &mut i, "--root")?),
            "--policy" => policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?),
            "--log" => log_path = Some(PathBuf::from(require_opt_val(args, &mut i, "--log")?)),
            "--subject" => subject = Some(require_opt_val(args, &mut i, "--subject")?),
            "--format" => format = require_opt_val(args, &mut i, "--format")?,
            "--open-only" => {
                open_only = true;
                i += 1;
            }
            arg => return Err(format!("unexpected argument or option: {arg}").into()),
        }
    }
    let payload = inspect_threads_payload(
        &root,
        &policy_path,
        log_path.as_deref(),
        subject.as_deref(),
        open_only,
    )?;
    if format == "text" {
        for t in payload["threads"].as_array().into_iter().flatten() {
            println!(
                "{} [{}] {} ({}): {}",
                t["tip_id"].as_str().unwrap_or_default(),
                t["kind"].as_str().unwrap_or_default(),
                t["subject"].as_str().unwrap_or_default(),
                if t["open"].as_bool() == Some(true) {
                    "open"
                } else {
                    "closed"
                },
                t["message"].as_str().unwrap_or_default(),
            );
        }
        Ok(())
    } else {
        print_json(payload)
    }
}

fn run_review(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut log_path = None;
    let mut subject = None;
    let mut open_only = false;
    let mut format = "json".to_string();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = PathBuf::from(require_opt_val(args, &mut i, "--root")?),
            "--policy" => policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?),
            "--log" => log_path = Some(PathBuf::from(require_opt_val(args, &mut i, "--log")?)),
            "--subject" => subject = Some(require_opt_val(args, &mut i, "--subject")?),
            "--format" => format = require_opt_val(args, &mut i, "--format")?,
            "--open-only" => {
                open_only = true;
                i += 1;
            }
            arg => return Err(format!("unexpected argument or option: {arg}").into()),
        }
    }
    let payload = inspect_review_payload(
        &root,
        &policy_path,
        log_path.as_deref(),
        subject.as_deref(),
        open_only,
    )?;
    if format == "text" {
        for r in payload["rows"].as_array().into_iter().flatten() {
            println!(
                "{} [{} / {}] {}: {}",
                r["metabox_id"].as_str().unwrap_or_default(),
                r["kind"].as_str().unwrap_or_default(),
                r["freshness"].as_str().unwrap_or_default(),
                r["subject"].as_str().unwrap_or_default(),
                r["message"].as_str().unwrap_or_default(),
            );
        }
        Ok(())
    } else {
        print_json(payload)
    }
}

fn run_compact(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut log_path = None;
    let mut pack_dir = PathBuf::from(DEFAULT_PACK_DIR);
    let mut mode_str = "prune-superseded".to_string();
    let mut execute = false;
    let mut expected_plan_hash = None;
    let mut issuer = None;
    let mut created_at = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = PathBuf::from(require_opt_val(args, &mut i, "--root")?),
            "--policy" => policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?),
            "--log" => log_path = Some(PathBuf::from(require_opt_val(args, &mut i, "--log")?)),
            "--pack-dir" => pack_dir = PathBuf::from(require_opt_val(args, &mut i, "--pack-dir")?),
            "--mode" => mode_str = require_opt_val(args, &mut i, "--mode")?,
            "--plan-hash" => {
                expected_plan_hash = Some(require_opt_val(args, &mut i, "--plan-hash")?)
            }
            "--issuer" => issuer = Some(require_opt_val(args, &mut i, "--issuer")?),
            "--created-at" => created_at = Some(require_opt_val(args, &mut i, "--created-at")?),
            "--execute" => {
                execute = true;
                i += 1;
            }
            arg => return Err(format!("unexpected argument or option: {arg}").into()),
        }
    }

    let mode = CompactionMode::parse(&mode_str)?;
    let log_path = log_path.ok_or("compact requires --log PATH")?;
    let (_, ann_policy) = load_annotations_policy(&policy_path)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root)?;
    let log_rel = cap.relative(&log_path)?;
    let pack_dir_rel = cap.relative(&pack_dir)?;

    let issuer_val = issuer.unwrap_or_else(default_issuer);
    let created_val = created_at.unwrap_or_else(current_rfc3339_utc);
    let subject_str = log_rel.to_string_lossy().replace('\\', "/");

    if !execute {
        let bytes =
            read_optional_log(&cap, &log_rel, &ann_policy)?.ok_or("annotation.log.not_found")?;
        let parsed = parse_log(&bytes, &ann_policy)?;
        let observed_commits = observe_git_commits(&root, collect_git_refs(&parsed).into_iter());
        let plan = plan_compaction(
            &bytes,
            &ann_policy,
            mode,
            &observed_commits,
            Some((&issuer_val, &created_val, &subject_str)),
        )?;
        let mut val = serde_json::to_value(&plan)?;
        val["executed"] = json!(false);
        return print_json(val);
    }

    let expected_hash = expected_plan_hash.ok_or("compact --execute requires --plan-hash HASH")?;
    let _lock = LockGuard::acquire(&cap, &log_rel)?;
    let bytes =
        read_optional_log(&cap, &log_rel, &ann_policy)?.ok_or("annotation.log.not_found")?;
    let parsed = parse_log(&bytes, &ann_policy)?;
    let observed_commits = observe_git_commits(&root, collect_git_refs(&parsed).into_iter());
    let plan = plan_compaction(
        &bytes,
        &ann_policy,
        mode,
        &observed_commits,
        Some((&issuer_val, &created_val, &subject_str)),
    )?;

    if plan.plan_hash != expected_hash {
        return Err(format!(
            "annotation.compact.stale_plan: expected `{expected_hash}`, current `{}`",
            plan.plan_hash
        )
        .into());
    }

    // Publish and verify immutable pack before modifying the active log.
    let pack_file_rel = pack_dir_rel.join(format!("{}.qual.pack", plan.pack_blake3));
    if cap.metadata_nofollow(&pack_file_rel).is_err() {
        atomic_publish_bytes(&cap, &pack_file_rel, &bytes)?;
    }
    let verified_pack = cap.read_bounded(&pack_file_rel, ann_policy.max_log_bytes as u64)?;
    if blake3_hex(&verified_pack) != plan.pack_blake3 || verified_pack.len() != bytes.len() {
        return Err("annotation.compact.pack_verification_failed".into());
    }

    if mode != CompactionMode::Pack {
        atomic_publish_bytes(&cap, &log_rel, &plan.after_bytes_vec)?;
    }

    let mut val = serde_json::to_value(&plan)?;
    val["executed"] = json!(true);
    val["pack_path"] = json!(pack_file_rel.to_string_lossy().replace('\\', "/"));
    print_json(val)
}

fn run_annotate_probe(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut change: Option<String> = None;
    let mut scope_paths: Vec<String> = Vec::new();
    let mut cli_logs: Vec<PathBuf> = Vec::new();
    let mut out_path: Option<String> = None;
    let mut profile_opt: Option<String> = None;
    let mut revisit_text = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = PathBuf::from(require_opt_val(args, &mut i, "--root")?),
            "--policy" => policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?),
            "--change" => change = Some(require_opt_val(args, &mut i, "--change")?),
            "--scope" => scope_paths.push(require_opt_val(args, &mut i, "--scope")?),
            "--log" => cli_logs.push(PathBuf::from(require_opt_val(args, &mut i, "--log")?)),
            "--out" => out_path = Some(require_opt_val(args, &mut i, "--out")?),
            "--profile" => profile_opt = Some(require_opt_val(args, &mut i, "--profile")?),
            "--revisit-text" => {
                revisit_text = true;
                i += 1;
            }
            arg => return Err(format!("unexpected argument or option: {arg}").into()),
        }
    }

    let (policy, ann_policy) = load_annotations_policy(&policy_path)?;
    let drift_policy = AnnotationDriftPolicy::from_policy_value(&policy.raw)?;
    let resolved_profile = if profile_opt.is_some() {
        profile_opt
    } else if let Some(change_name) = change.as_deref() {
        let layout = crate::support::detect_layout(&root).layout;
        let profile_ctx =
            crate::workflow::load_workflow_profile_context(&root, layout, change_name, &policy)?;
        Some(profile_ctx.selection.profile_id)
    } else {
        None
    };
    let profile_cfg = drift_policy.for_profile(resolved_profile.as_deref());

    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &root)?;
    let mut explicit_logs: Vec<PathBuf> = drift_policy.logs.iter().map(PathBuf::from).collect();
    explicit_logs.extend(cli_logs);

    let (selector, logs) = if let Some(change_name) = &change {
        build_change_selector(&cap, &root, change_name, &explicit_logs, &ann_policy)?
    } else {
        let mut normalized = Vec::with_capacity(scope_paths.len());
        for p in &scope_paths {
            normalized.push(normalize_subject_path(p)?);
        }
        if normalized.is_empty() {
            let discovered_logs = discover_qual_logs(
                &cap,
                &[PathBuf::from(".")],
                &[".git", "target", ".cairn", "node_modules"],
                true,
            )?;
            let mut subj_set = BTreeSet::new();
            for l in discovered_logs.iter().chain(explicit_logs.iter()) {
                let rel = cap.relative(l)?;
                if let Some(bytes) = read_optional_log(&cap, &rel, &ann_policy)? {
                    let parsed = parse_log(&bytes, &ann_policy)?;
                    for r in parsed.records() {
                        subj_set.insert(r.subject.clone());
                    }
                }
            }
            normalized = subj_set.into_iter().collect();
        }
        let logs = collect_logs_for_subjects(&cap, &normalized, &explicit_logs, &ann_policy)?;
        (
            AnnotationDriftSelector::Repository {
                repository_label: "repository".to_string(),
                allowed_roots: vec![".".to_string()],
                exclusions: vec![
                    ".git".to_string(),
                    ".cairn".to_string(),
                    "target".to_string(),
                ],
                selected_subjects: normalized,
            },
            logs,
        )
    };

    let projection = execute_drift_projection(
        &cap,
        &root,
        &selector,
        &profile_cfg,
        &logs,
        &ann_policy,
        revisit_text,
    )?;

    let out_val = serde_json::to_value(&projection)?;
    if let Some(out) = &out_path {
        let rel = cap.relative(Path::new(out))?;
        atomic_publish_bytes(
            &cap,
            &rel,
            (serde_json::to_string_pretty(&out_val)? + "\n").as_bytes(),
        )?;
    }
    print_json(out_val)
}

fn parse_footprint_requirements(fp_val: &Value) -> Result<Vec<String>, Box<dyn Error>> {
    let Some(obj) = fp_val.as_object() else {
        return Err(
            "annotation_drift.scope_unavailable: footprint.json must be a JSON object".into(),
        );
    };
    let mut reqs = Vec::new();
    if obj.get("schema").and_then(Value::as_str) == Some("cairn.change-footprint.v1") {
        let revisions = obj.get("revisions").and_then(Value::as_array).ok_or(
            "annotation_drift.scope_unavailable: change footprint missing `revisions` array",
        )?;
        for rev in revisions {
            let id = rev
                .get("requirement")
                .and_then(|r| r.get("requirement_id"))
                .and_then(Value::as_str)
                .filter(|id| !id.trim().is_empty())
                .ok_or("annotation_drift.scope_unavailable: malformed revision requirement_id in footprint.json")?;
            reqs.push(id.to_string());
        }
    } else {
        let has_changed = obj.contains_key("changed_requirements");
        let has_consumed = obj.contains_key("consumed_requirements");
        if !has_changed && !has_consumed {
            return Err(
                "annotation_drift.scope_unavailable: footprint.json missing required `changed_requirements` or `consumed_requirements`"
                    .into(),
            );
        }
        for key in ["changed_requirements", "consumed_requirements"] {
            let Some(val) = obj.get(key) else {
                continue;
            };
            let arr = val.as_array().ok_or_else(|| {
                format!("annotation_drift.scope_unavailable: footprint `{key}` must be an array")
            })?;
            for item in arr {
                if let Some(id) = item.as_str().filter(|s| !s.trim().is_empty()) {
                    reqs.push(id.to_string());
                } else if let Some(id) = item
                    .get("requirement_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                {
                    reqs.push(id.to_string());
                } else {
                    return Err(format!(
                        "annotation_drift.scope_unavailable: malformed requirement entry in `{key}`"
                    )
                    .into());
                }
            }
        }
    }
    if reqs.is_empty() {
        return Err("annotation_drift.scope_unavailable: footprint selects no requirements".into());
    }
    Ok(reqs)
}

fn parse_registry_requirements(
    reg_val: &Value,
) -> Result<(BTreeSet<String>, String), Box<dyn Error>> {
    let Some(obj) = reg_val.as_object() else {
        return Err(
            "annotation_drift.scope_unavailable: requirement-registry.json must be a JSON object"
                .into(),
        );
    };
    let mut reg_reqs = BTreeSet::new();
    let reg_blake3 = if obj.contains_key("schema_version") {
        let parsed = parse_content_bound_requirement_registry_value(reg_val).map_err(|issue| {
            format!(
                "annotation_drift.scope_unavailable: invalid content-bound requirement registry ({}): {}",
                issue.code, issue.message
            )
        })?;
        if parsed.schema_version != CONTENT_BOUND_REQUIREMENT_REGISTRY_SCHEMA_V1 {
            return Err(format!(
                "annotation_drift.scope_unavailable: unsupported requirement registry schema_version `{}`",
                parsed.schema_version
            )
            .into());
        }
        let validation_issues = validate_content_bound_requirement_registry(&parsed);
        if !validation_issues.is_empty() {
            let summary = validation_issues
                .iter()
                .map(|issue| format!("{} ({}: {})", issue.code, issue.field_path, issue.message))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!(
                "annotation_drift.scope_unavailable: requirement registry digest verification failed: {summary}"
            )
            .into());
        }
        for row in &parsed.rows {
            if row.requirement_id.trim().is_empty() {
                return Err(
                    "annotation_drift.scope_unavailable: empty requirement_id in registry rows"
                        .into(),
                );
            }
            reg_reqs.insert(row.requirement_id.clone());
        }
        parsed.registry_blake3
    } else if let Some(rows_val) = obj.get("rows") {
        let has_content_bound_envelope = [
            "boundary",
            "repository_id",
            "revision",
            "specification_set_blake3",
            "specifications",
            "policy_blake3",
            "receipt",
        ]
        .iter()
        .any(|key| obj.contains_key(*key));
        if has_content_bound_envelope {
            return Err(
                "annotation_drift.scope_unavailable: content-bound requirement registry missing `schema_version`"
                    .into(),
            );
        }
        let arr = rows_val.as_array().ok_or(
            "annotation_drift.scope_unavailable: requirement registry `rows` must be an array",
        )?;
        for r in arr {
            if let Some(row_obj) = r.as_object() {
                let has_content_bound_row = [
                    "specification_path",
                    "specification_blake3",
                    "source_span",
                    "requirement_body_blake3",
                    "row_blake3",
                ]
                .iter()
                .any(|key| row_obj.contains_key(*key));
                if has_content_bound_row {
                    return Err(
                        "annotation_drift.scope_unavailable: content-bound requirement registry rows require full verified `schema_version` envelope"
                            .into(),
                    );
                }
            }
            let id = r
                .get("requirement_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or(
                    "annotation_drift.scope_unavailable: requirement registry row missing `requirement_id`",
                )?;
            reg_reqs.insert(id.to_string());
        }
        obj.get("registry_blake3")
            .and_then(Value::as_str)
            .filter(|s| is_blake3_hex(s))
            .ok_or(
                "annotation_drift.scope_unavailable: requirement registry missing valid `registry_blake3`",
            )?
            .to_string()
    } else if let Some(reqs_val) = obj.get("requirements") {
        let arr = reqs_val.as_array().ok_or(
            "annotation_drift.scope_unavailable: requirement registry `requirements` must be an array",
        )?;
        for r in arr {
            let id = r
                .get("requirement_id")
                .and_then(Value::as_str)
                .or_else(|| r.as_str())
                .filter(|s| !s.trim().is_empty())
                .ok_or(
                    "annotation_drift.scope_unavailable: requirement registry entry missing `requirement_id`",
                )?;
            reg_reqs.insert(id.to_string());
        }
        obj.get("registry_blake3")
            .and_then(Value::as_str)
            .filter(|s| is_blake3_hex(s))
            .ok_or(
                "annotation_drift.scope_unavailable: requirement registry missing valid `registry_blake3`",
            )?
            .to_string()
    } else {
        return Err(
            "annotation_drift.scope_unavailable: requirement registry missing `rows` array".into(),
        );
    };

    if !is_blake3_hex(&reg_blake3) {
        return Err(
            "annotation_drift.scope_unavailable: requirement registry missing valid `registry_blake3`"
                .into(),
        );
    }
    Ok((reg_reqs, reg_blake3))
}

fn build_change_selector(
    cap: &CapabilityRoot,
    _root: &Path,
    change_name: &str,
    explicit_logs: &[PathBuf],
    ann_policy: &AmbientAnnotationsPolicy,
) -> Result<(AnnotationDriftSelector, Vec<PathBuf>), Box<dyn Error>> {
    cairn_core::validate_change_name(change_name)?;
    let change_dir = PathBuf::from(".cairn/changes").join(change_name);
    let footprint_rel = change_dir.join("footprint.json");
    let registry_rel = PathBuf::from(".cairn/requirement-registry.json");
    let trace_rel = PathBuf::from(".cairn/trace-index.json");

    let footprint_bytes = cap.read_bounded(&footprint_rel, 1024 * 1024).map_err(|_| {
        format!(
            "annotation_drift.scope_unavailable: missing `{}`",
            footprint_rel.display()
        )
    })?;
    let registry_bytes = cap
        .read_bounded(&registry_rel, 4 * 1024 * 1024)
        .map_err(|_| {
            "annotation_drift.scope_unavailable: missing `.cairn/requirement-registry.json`"
        })?;
    let trace_bytes = cap
        .read_bounded(&trace_rel, 4 * 1024 * 1024)
        .map_err(|_| "annotation_drift.scope_unavailable: missing `.cairn/trace-index.json`")?;

    let fp_val: Value = serde_json::from_slice(&footprint_bytes)?;
    let reg_val: Value = serde_json::from_slice(&registry_bytes)?;
    let tr_val: Value = serde_json::from_slice(&trace_bytes)?;

    let reqs = parse_footprint_requirements(&fp_val)?;
    let (reg_reqs, actual_reg_blake3) = parse_registry_requirements(&reg_val)?;

    let Some(tr_obj) = tr_val.as_object() else {
        return Err(
            "annotation_drift.scope_unavailable: trace-index.json must be a JSON object".into(),
        );
    };
    let arr = tr_obj
        .get("links")
        .and_then(Value::as_array)
        .ok_or("annotation_drift.scope_unavailable: trace-index.json missing `links` array")?;
    let mut trace_links = Vec::with_capacity(arr.len());
    for l in arr {
        let req_id = l
            .get("requirement_id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or(
                "annotation_drift.scope_unavailable: trace-index link missing `requirement_id`",
            )?;
        let path = l
            .get("source_path")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or("annotation_drift.scope_unavailable: trace-index link missing `source_path`")?;
        trace_links.push((req_id.to_string(), normalize_subject_path(path)?));
    }

    let expected_reg_blake3 = tr_obj
        .get("requirement_registry_blake3")
        .and_then(Value::as_str)
        .filter(|s| is_blake3_hex(s))
        .ok_or(
            "annotation_drift.scope_unavailable: trace-index.json missing valid `requirement_registry_blake3`",
        )?;
    let trace_fresh = expected_reg_blake3 == actual_reg_blake3;

    let subjects = derive_change_scope_subjects(&reqs, &reg_reqs, &trace_links, trace_fresh)?;
    let logs = collect_logs_for_subjects(cap, &subjects, explicit_logs, ann_policy)?;
    Ok((
        AnnotationDriftSelector::Change {
            change: change_name.to_string(),
            footprint_hash: blake3_hex(&footprint_bytes),
            registry_hash: blake3_hex(&registry_bytes),
            trace_index_hash: blake3_hex(&trace_bytes),
            selected_subjects: subjects,
        },
        logs,
    ))
}

fn collect_logs_for_subjects(
    cap: &CapabilityRoot,
    subjects: &[String],
    explicit_logs: &[PathBuf],
    ann_policy: &AmbientAnnotationsPolicy,
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut logs = BTreeSet::new();
    for subj in subjects {
        let sidecar = default_log_for_subject(subj)?;
        logs.insert(cap.relative(&sidecar)?);
        if let Some(parent) = Path::new(subj)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            logs.insert(cap.relative(&parent.join(".qual"))?);
        } else {
            logs.insert(PathBuf::from(".qual"));
        }
    }
    for custom in explicit_logs {
        logs.insert(cap.relative(custom)?);
    }
    let discovered = discover_qual_logs(
        cap,
        &[PathBuf::from(".")],
        &[".git", "target", ".cairn", "node_modules"],
        subjects.is_empty(),
    )?;
    for cand in discovered {
        if logs.contains(&cand) {
            continue;
        }
        if let Some(bytes) = read_optional_log(cap, &cand, ann_policy)? {
            let parsed = parse_log(&bytes, ann_policy)?;
            let matches_scope = subjects.is_empty()
                || parsed
                    .records()
                    .any(|r| matches_exact_subject_components(&r.subject, subjects));
            if matches_scope {
                logs.insert(cand);
            }
        }
    }
    Ok(logs.into_iter().collect())
}

fn execute_drift_projection(
    cap: &CapabilityRoot,
    root: &Path,
    selector: &AnnotationDriftSelector,
    profile_cfg: &AnnotationDriftProfileConfig,
    logs: &[PathBuf],
    ann_policy: &AmbientAnnotationsPolicy,
    include_revisit_text: bool,
) -> Result<AnnotationDriftProjection, Box<dyn Error>> {
    let mut inventory = Vec::with_capacity(logs.len());
    let mut parsed_owned: Vec<(String, ParsedLog)> = Vec::new();
    let mut all_refs = Vec::new();

    for log_rel in logs {
        let rel_str = log_rel.to_string_lossy().replace('\\', "/");
        match read_optional_log(cap, log_rel, ann_policy)? {
            Some(bytes) => {
                let parsed = parse_log(&bytes, ann_policy)?;
                all_refs.extend(collect_git_refs(&parsed));
                inventory.push(LogInventoryEntry {
                    relative_path: rel_str.clone(),
                    exists: true,
                    blake3: Some(
                        cairn_core::verified::evidence::Blake3Hex::parse(
                            parsed.stream_blake3.clone(),
                        )
                        .map_err(|err| format!("invalid annotation log digest: {err}"))?,
                    ),
                });
                parsed_owned.push((rel_str, parsed));
            }
            None => {
                inventory.push(LogInventoryEntry {
                    relative_path: rel_str,
                    exists: false,
                    blake3: None,
                });
            }
        }
    }

    let observed_commits = observe_git_commits(root, all_refs.into_iter());
    let mut sources = BTreeMap::new();
    for subj in selector.subjects() {
        sources.insert(subj.clone(), observe_source(cap, subj));
    }
    let parsed_refs: Vec<(&str, &ParsedLog)> =
        parsed_owned.iter().map(|(p, l)| (p.as_str(), l)).collect();

    Ok(project_annotation_drift(DriftProjectionRequest {
        selector,
        profile_cfg,
        inventory: &inventory,
        parsed_logs: &parsed_refs,
        sources: &sources,
        annotations_policy: ann_policy,
        observed_commits: &observed_commits,
        include_local_revisit_text: include_revisit_text,
    })?)
}

fn run_annotate_probe_receipt(args: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut policy_path = PathBuf::from(default_policy_path());
    let mut probe_file = None;
    let mut out_path = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = PathBuf::from(require_opt_val(args, &mut i, "--root")?),
            "--policy" => policy_path = PathBuf::from(require_opt_val(args, &mut i, "--policy")?),
            "--probe-file" => probe_file = Some(require_opt_val(args, &mut i, "--probe-file")?),
            "--out" => out_path = Some(require_opt_val(args, &mut i, "--out")?),
            arg => return Err(format!("unexpected argument or option: {arg}").into()),
        }
    }
    let probe_file = probe_file.ok_or("probe-receipt requires --probe-file PATH")?;
    run_annotation_drift_probe_receipt(
        &root,
        &policy_path,
        &probe_file,
        out_path.as_deref(),
        "annotate probe-receipt",
    )
}

fn configured_logs_from_declaration(decl: &Value) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut logs = Vec::new();
    let Some(drift_section) = decl.get("annotation_drift") else {
        return Ok(logs);
    };
    if let Some(single) = drift_section.get("log") {
        let s = single
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("annotation_drift.log must be a non-empty string")?;
        logs.push(PathBuf::from(s));
    }
    if let Some(many) = drift_section.get("logs") {
        let arr = many
            .as_array()
            .ok_or("annotation_drift.logs must be an array of strings")?;
        for item in arr {
            let s = item
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("annotation_drift.logs entries must be non-empty strings")?;
            logs.push(PathBuf::from(s));
        }
    }
    Ok(logs)
}

fn evaluate_drift_probe_assertions(
    cap: &CapabilityRoot,
    projection_val: &Value,
    assertions: &[Value],
) -> Vec<Value> {
    assertions
        .iter()
        .map(|assertion| {
            if let Some(expected_hash) = assertion.get("file_blake3_equals").and_then(Value::as_str)
            {
                let id = assertion
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("unnamed")
                    .to_string();
                let file = assertion
                    .get("file")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let actual = cap
                    .relative(Path::new(&file))
                    .ok()
                    .and_then(|rel| cap.read_bounded(&rel, MAX_SOURCE_READ_BYTES).ok())
                    .map(|bytes| blake3_hex(&bytes));
                let passed = actual.as_deref() == Some(expected_hash);
                json!({
                    "id": id,
                    "file": file,
                    "operator": "file_blake3_equals",
                    "expected": expected_hash,
                    "actual": actual,
                    "passed": passed,
                })
            } else {
                evaluate_probe_assertions(projection_val, std::slice::from_ref(assertion))
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| json!({"passed": false}))
            }
        })
        .collect()
}

pub(crate) fn run_annotation_drift_probe_receipt(
    root: &Path,
    policy_path: &Path,
    probe_file: &str,
    out_path: Option<&str>,
    command_label: &str,
) -> Result<(), Box<dyn Error>> {
    let (policy, ann_policy) = load_annotations_policy(policy_path)?;
    let drift_policy = AnnotationDriftPolicy::from_policy_value(&policy.raw)?;
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;
    let decl_rel = cap.relative(Path::new(probe_file))?;
    let decl_bytes = cap.read_bounded(&decl_rel, MAX_PROBE_DECL_BYTES)?;
    let decl: Value = serde_json::from_slice(&decl_bytes)?;
    let decl_issues = validate_probe_declaration(&decl);
    if !decl_issues.is_empty() {
        return Err(format!("invalid probe declaration: {:?}", decl_issues).into());
    }
    if decl
        .get("command")
        .and_then(|c| c.get("identity"))
        .and_then(Value::as_str)
        != Some(ANNOTATION_DRIFT_PRODUCER_ID)
    {
        return Err(format!(
            "invalid probe declaration: command.identity must be `{ANNOTATION_DRIFT_PRODUCER_ID}`"
        )
        .into());
    }

    let explicit_profile = match decl.get("annotation_drift").and_then(|v| v.get("profile")) {
        None => None,
        Some(val) => Some(
            val.as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("annotation_drift.profile must be a non-empty string")?
                .to_string(),
        ),
    };
    let change_name = decl
        .get("annotation_drift")
        .and_then(|v| v.get("change"))
        .and_then(Value::as_str);
    let resolved_profile = if let Some(profile) = explicit_profile {
        Some(profile)
    } else if let Some(ch) = change_name {
        let layout = crate::support::detect_layout(root).layout;
        let profile_ctx =
            crate::workflow::load_workflow_profile_context(root, layout, ch, &policy)?;
        Some(profile_ctx.selection.profile_id)
    } else {
        None
    };
    let profile_cfg = drift_policy.for_profile(resolved_profile.as_deref());
    let mut explicit_logs: Vec<PathBuf> = drift_policy.logs.iter().map(PathBuf::from).collect();
    explicit_logs.extend(configured_logs_from_declaration(&decl)?);

    let (selector, logs) = if let Some(ch) = change_name {
        build_change_selector(&cap, root, ch, &explicit_logs, &ann_policy)?
    } else {
        let arr = decl
            .get("annotation_drift")
            .and_then(|v| v.get("scope"))
            .and_then(Value::as_array)
            .ok_or("annotation_drift probe declaration missing `change` or `scope` array")?;
        if arr.is_empty() {
            return Err("annotation_drift.scope_unavailable: probe `scope` cannot be empty".into());
        }
        let mut subjects = Vec::with_capacity(arr.len());
        for item in arr {
            let s = item
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("annotation_drift.scope_unavailable: probe `scope` entries must be non-empty strings")?;
            subjects.push(normalize_subject_path(s)?);
        }
        let logs = collect_logs_for_subjects(&cap, &subjects, &explicit_logs, &ann_policy)?;
        (
            AnnotationDriftSelector::Repository {
                repository_label: "repository".to_string(),
                allowed_roots: vec![".".to_string()],
                exclusions: vec![".git".to_string(), ".cairn".to_string()],
                selected_subjects: subjects,
            },
            logs,
        )
    };

    let projection = execute_drift_projection(
        &cap,
        root,
        &selector,
        &profile_cfg,
        &logs,
        &ann_policy,
        false,
    )?;

    let projection_val = serde_json::to_value(&projection)?;
    let assertion_values = decl["assertions"].as_array().cloned().unwrap_or_default();
    let assertion_results =
        evaluate_drift_probe_assertions(&cap, &projection_val, &assertion_values);
    let assertions_passed =
        !assertion_results.is_empty() && all_probe_assertions_passed(&assertion_results);
    let expected_status = decl
        .get("expected_status_class")
        .and_then(Value::as_str)
        .unwrap_or("success");
    let actual_status = if projection.passed {
        "success"
    } else {
        "failure"
    };
    let status_matches = actual_status == expected_status;
    let valid = status_matches && assertions_passed;

    let mut receipt_issues = Vec::new();
    if !projection.passed {
        receipt_issues.push(json!({
            "code": "annotation_drift.blocked",
            "message": "annotation drift blocking predicate matched",
        }));
    }
    if !assertions_passed {
        receipt_issues.push(json!({
            "code": "probe.assertions.failed",
            "message": "one or more probe assertions failed",
            "field_path": "assertions",
        }));
    }
    if !status_matches {
        receipt_issues.push(json!({
            "code": "probe.status_class.mismatch",
            "message": "probe status class did not match expected_status_class",
            "field_path": "status_class",
        }));
    }

    let mut receipt = json!({
        "schema": PROBE_RECEIPT_SCHEMA_V1,
        "command": command_label,
        "probe_id": decl["id"],
        "requirements": decl["requirements"],
        "coverage_class": decl["coverage_class"],
        "command_identity": ANNOTATION_DRIFT_PRODUCER_ID,
        "argv": decl["command"]["argv"],
        "status_class": actual_status,
        "expected_status_class": expected_status,
        "status_matches": status_matches,
        "assertions": assertion_results,
        "root": ".",
        "probe_file": probe_file,
        "lifecycle_bundle_hash": probe_declaration_hash(&decl),
        "policy": policy.name,
        "policy_hash": canonical_json_hash(&policy.raw),
        "annotation_drift": projection,
        "issues": receipt_issues,
        "valid": valid,
        "verdict": if valid { "PASS" } else { "FAIL" },
    });
    receipt["receipt_hash"] = json!(probe_receipt_hash(&receipt));

    if let Some(out) = out_path {
        let out_rel = cap.relative(Path::new(out))?;
        atomic_publish_bytes(
            &cap,
            &out_rel,
            (serde_json::to_string_pretty(&receipt)? + "\n").as_bytes(),
        )?;
    }
    print_json(receipt)?;
    if valid {
        Ok(())
    } else {
        Err("annotation drift probe failed".into())
    }
}

fn read_optional_bounded_json(
    cap: &CapabilityRoot,
    path: &str,
    max_bytes: u64,
    label: &str,
) -> Result<Option<Value>, AnnotationError> {
    let rel = cap.relative(Path::new(path)).map_err(|e| {
        AnnotationError::new(
            "annotation_drift.probe_path_invalid",
            format!("{label} path `{path}` is invalid: {e}"),
        )
    })?;
    let bytes = match cap.read_bounded(&rel, max_bytes) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(AnnotationError::new(
                "annotation_drift.probe_unreadable",
                format!("{label} at `{path}` unreadable or unsafe: {e}"),
            ));
        }
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|e| {
        AnnotationError::new(
            "annotation_drift.probe_malformed",
            format!("{label} at `{path}` is not valid JSON: {e}"),
        )
    })?;
    Ok(Some(value))
}

/// Opt-in readiness helper. Defaults to `Off` with zero filesystem reads or
/// overhead when `annotation_drift` is unconfigured in policy and no explicit
/// opt-in probe is requested.
#[allow(dead_code)]
pub(crate) fn observe_annotation_drift_for_change(
    root: &Path,
    change: &str,
    policy: &Policy,
    profile_name: Option<&str>,
    explicit_decl: Option<&str>,
    explicit_receipt: Option<&str>,
) -> AnnotationDriftVerification {
    let Ok(drift_policy) = AnnotationDriftPolicy::from_policy_value(&policy.raw) else {
        return AnnotationDriftVerification {
            mode: AnnotationDriftMode::Required,
            status: "unavailable".to_string(),
            stale: false,
            passed: false,
            issues: vec!["annotation_drift policy configuration is invalid".to_string()],
            causes: Vec::new(),
            refresh_action: None,
            projection: None,
        };
    };
    let profile_cfg = drift_policy.for_profile(profile_name);
    if profile_cfg.mode == AnnotationDriftMode::Off && explicit_decl.is_none() {
        return AnnotationDriftVerification::off();
    }

    let decl_path = explicit_decl.unwrap_or("probes/annotation-drift.json");
    let receipt_path = explicit_receipt.unwrap_or("probes/annotation-drift.receipt.json");
    let policy_hash = canonical_json_hash(&policy.raw);

    let Ok(ann_policy) = AmbientAnnotationsPolicy::from_policy_value(&policy.raw) else {
        let err = AnnotationError::new(
            "annotation.policy.invalid",
            "invalid ambient_annotations policy",
        );
        return verify_saved_annotation_drift_receipt(
            &profile_cfg,
            Err(&err),
            None,
            None,
            &policy_hash,
            decl_path,
            receipt_path,
        );
    };

    let Ok(cap) = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root) else {
        let err = AnnotationError::new(
            "annotation_drift.root_unavailable",
            "repository root unavailable",
        );
        return verify_saved_annotation_drift_receipt(
            &profile_cfg,
            Err(&err),
            None,
            None,
            &policy_hash,
            decl_path,
            receipt_path,
        );
    };

    let saved_decl = match read_optional_bounded_json(
        &cap,
        decl_path,
        MAX_PROBE_DECL_BYTES,
        "annotation drift probe declaration",
    ) {
        Ok(val) => val,
        Err(err) => {
            return verify_saved_annotation_drift_receipt(
                &profile_cfg,
                Err(&err),
                None,
                None,
                &policy_hash,
                decl_path,
                receipt_path,
            );
        }
    };

    let saved_receipt = match read_optional_bounded_json(
        &cap,
        receipt_path,
        MAX_PROBE_DECL_BYTES,
        "annotation drift probe receipt",
    ) {
        Ok(val) => val,
        Err(err) => {
            return verify_saved_annotation_drift_receipt(
                &profile_cfg,
                Err(&err),
                saved_decl.as_ref(),
                None,
                &policy_hash,
                decl_path,
                receipt_path,
            );
        }
    };

    let mut explicit_logs: Vec<PathBuf> = drift_policy.logs.iter().map(PathBuf::from).collect();
    if let Some(decl_val) = saved_decl.as_ref() {
        match configured_logs_from_declaration(decl_val) {
            Ok(decl_logs) => explicit_logs.extend(decl_logs),
            Err(e) => {
                let err = AnnotationError::new("annotation_drift.probe_malformed", e.to_string());
                return verify_saved_annotation_drift_receipt(
                    &profile_cfg,
                    Err(&err),
                    saved_decl.as_ref(),
                    saved_receipt.as_ref(),
                    &policy_hash,
                    decl_path,
                    receipt_path,
                );
            }
        }
    }

    let proj_res = build_change_selector(&cap, root, change, &explicit_logs, &ann_policy).and_then(
        |(selector, logs)| {
            execute_drift_projection(
                &cap,
                root,
                &selector,
                &profile_cfg,
                &logs,
                &ann_policy,
                false,
            )
        },
    );

    if let Some(decl_val) = saved_decl.as_ref() {
        if let Some(assertions) = decl_val.get("assertions").and_then(Value::as_array) {
            let file_assertions: Vec<Value> = assertions
                .iter()
                .filter(|a| a.get("file_blake3_equals").is_some())
                .cloned()
                .collect();
            if !file_assertions.is_empty() {
                let live_results =
                    evaluate_drift_probe_assertions(&cap, &Value::Null, &file_assertions);
                if let Some(failed) = live_results
                    .iter()
                    .find(|r| r.get("passed").and_then(Value::as_bool) != Some(true))
                {
                    let failed_id = failed
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("unnamed");
                    let err = AnnotationError::new(
                        "annotation_drift.probe_assertion_stale",
                        format!("live file_blake3_equals assertion `{failed_id}` no longer passes"),
                    );
                    return verify_saved_annotation_drift_receipt(
                        &profile_cfg,
                        Err(&err),
                        saved_decl.as_ref(),
                        saved_receipt.as_ref(),
                        &policy_hash,
                        decl_path,
                        receipt_path,
                    );
                }
            }
        }
    }

    match proj_res {
        Ok(proj) => verify_saved_annotation_drift_receipt(
            &profile_cfg,
            Ok(&proj),
            saved_decl.as_ref(),
            saved_receipt.as_ref(),
            &policy_hash,
            decl_path,
            receipt_path,
        ),
        Err(e) => {
            let err = AnnotationError::new("annotation_drift.scope_unavailable", e.to_string());
            verify_saved_annotation_drift_receipt(
                &profile_cfg,
                Err(&err),
                saved_decl.as_ref(),
                saved_receipt.as_ref(),
                &policy_hash,
                decl_path,
                receipt_path,
            )
        }
    }
}

pub(crate) fn mcp_annotate_threads(input: &Value) -> Result<Value, Box<dyn Error>> {
    let root = input
        .get("root")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let policy_path = input
        .get("policy")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(default_policy_path()));
    let log_path = input.get("log").and_then(Value::as_str).map(Path::new);
    let subject = input.get("subject").and_then(Value::as_str);
    let open_only = input
        .get("open_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let mut payload = inspect_threads_payload(&root, &policy_path, log_path, subject, open_only)?;
    payload["mcp"] = json!({"read_only": true, "destructive": false});
    Ok(payload)
}

pub(crate) fn mcp_annotate_review(input: &Value) -> Result<Value, Box<dyn Error>> {
    let root = input
        .get("root")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let policy_path = input
        .get("policy")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(default_policy_path()));
    let log_path = input.get("log").and_then(Value::as_str).map(Path::new);
    let subject = input.get("subject").and_then(Value::as_str);
    let open_only = input
        .get("open_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let mut payload = inspect_review_payload(&root, &policy_path, log_path, subject, open_only)?;
    payload["mcp"] = json!({"read_only": true, "destructive": false});
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cairn_core::{
        evaluate_content_bound_requirement_registry, ContentBoundRevision,
        ContentBoundSpecificationInput,
    };

    #[test]
    fn atomic_publish_does_not_truncate_preexisting_sibling_files() -> Result<(), Box<dyn Error>> {
        let dir = std::env::temp_dir().join(format!(
            "cairn-annotate-atomic-publish-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;

        let payload = b"published-annotation-line\n";
        let content_tag = &blake3_hex(payload)[..16];
        let pid = std::process::id();
        let next_seq = PUBLISH_TEMP_SEQ.load(Ordering::Relaxed);

        let legacy_tmp = dir.join(format!(".target.qual.tmp.{pid}"));
        let colliding_seq_tmp =
            dir.join(format!(".target.qual.tmp.{pid}.{next_seq}.{content_tag}"));
        std::fs::write(&legacy_tmp, b"SENTINEL_LEGACY")?;
        std::fs::write(&colliding_seq_tmp, b"SENTINEL_COLLISION")?;

        let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &dir)?;
        atomic_publish_bytes(&cap, Path::new("target.qual"), payload)?;

        assert_eq!(std::fs::read(dir.join("target.qual"))?, payload);
        assert_eq!(std::fs::read(&legacy_tmp)?, b"SENTINEL_LEGACY");
        assert_eq!(std::fs::read(&colliding_seq_tmp)?, b"SENTINEL_COLLISION");

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn scope_parsers_fail_closed_and_ingest_content_bound_registry_rows(
    ) -> Result<(), Box<dyn Error>> {
        // Missing footprint fields fail closed:
        assert!(parse_footprint_requirements(&json!({})).is_err());
        assert!(parse_footprint_requirements(&json!({"changed_requirements": "bad"})).is_err());
        assert!(parse_footprint_requirements(&json!({"changed_requirements": []})).is_err());
        assert!(parse_footprint_requirements(&json!({"changed_requirements": [123]})).is_err());

        // Real exported ContentBoundRequirementRegistry (`rows` schema) is accepted:
        let policy_bytes = include_bytes!("../../../cairn-policy/generated/cairn-policy.json");
        let eval = evaluate_content_bound_requirement_registry(
            vec![ContentBoundSpecificationInput {
                path: ".cairn/specs/demo/spec.md".to_string(),
                markdown:
                    "## ADDED Requirements\n\n### Requirement: Demo\nr[demo.req.1] The system MUST work.\n"
                        .to_string(),
            }],
            policy_bytes,
            "demo-repo",
            ContentBoundRevision {
                kind: "opaque".to_string(),
                value: "rev-1".to_string(),
            },
        );
        let registry = eval.registry.expect("valid content-bound registry");
        let reg_val = serde_json::to_value(&registry)?;
        let (parsed_reqs, parsed_hash) = parse_registry_requirements(&reg_val)?;
        assert!(parsed_reqs.contains("demo.req.1"));
        assert_eq!(parsed_hash, registry.registry_blake3);

        // Missing registry rows or invalid registry hash rejected:
        assert!(parse_registry_requirements(&json!({"registry_blake3": "a".repeat(64)})).is_err());
        assert!(
            parse_registry_requirements(&json!({"rows": [{"requirement_id": "demo.req.1"}]}))
                .is_err()
        );

        // Tampered row digest / body digest / stripped schema_version rejected:
        let mut tampered_row = reg_val.clone();
        tampered_row["rows"][0]["requirement_body_blake3"] = json!("b".repeat(64));
        assert!(parse_registry_requirements(&tampered_row).is_err());

        let mut tampered_row_hash = reg_val.clone();
        tampered_row_hash["rows"][0]["row_blake3"] = json!("c".repeat(64));
        assert!(parse_registry_requirements(&tampered_row_hash).is_err());

        let mut tampered_reg_hash = reg_val.clone();
        tampered_reg_hash["registry_blake3"] = json!("d".repeat(64));
        assert!(parse_registry_requirements(&tampered_reg_hash).is_err());

        let mut stripped_schema = reg_val.clone();
        stripped_schema
            .as_object_mut()
            .unwrap()
            .remove("schema_version");
        assert!(parse_registry_requirements(&stripped_schema).is_err());

        // Missing freshness hashes in trace-index.json fail closed:
        let dir = std::env::temp_dir().join(format!(
            "cairn-annotate-scope-freshness-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".cairn/changes/demo"))?;
        std::fs::write(
            dir.join(".cairn/changes/demo/footprint.json"),
            serde_json::to_vec(&json!({"changed_requirements": ["demo.req.1"]}))?,
        )?;
        std::fs::write(
            dir.join(".cairn/requirement-registry.json"),
            serde_json::to_vec(&reg_val)?,
        )?;
        std::fs::write(
            dir.join(".cairn/trace-index.json"),
            serde_json::to_vec(&json!({
                "links": [{"requirement_id": "demo.req.1", "source_path": "src/lib.rs"}]
            }))?,
        )?;
        let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &dir)?;
        let err = build_change_selector(
            &cap,
            &dir,
            "demo",
            &[],
            &AmbientAnnotationsPolicy::default_local(),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("requirement_registry_blake3"),
            "err={err}"
        );

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
