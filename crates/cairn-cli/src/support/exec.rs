use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use bounded_exec::{
    CommandSpec, Disposition, EnvironmentMode, ExecutionLimits, Input, OutcomePolicy, RunRequest,
    TerminationScope,
};

pub(crate) const DEFAULT_TOOL_TIMEOUT_MS: u64 = 120_000;
pub(crate) const DEFAULT_GIT_TIMEOUT_MS: u64 = 30_000;
pub(crate) const DEFAULT_STDOUT_MAX_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const DEFAULT_STDERR_MAX_BYTES: usize = 4 * 1024 * 1024;

static PRIVATE_TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub(crate) struct BoundedExecResult {
    pub(crate) success: bool,
    pub(crate) exit_code: Option<i32>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr_truncated: bool,
    pub(crate) timed_out: bool,
}

fn resolve_program_path(program: &str) -> io::Result<PathBuf> {
    let candidate = Path::new(program);
    if candidate.is_absolute() || program.contains(std::path::MAIN_SEPARATOR) {
        return Ok(candidate.to_path_buf());
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("PATH is unavailable while resolving `{program}`"),
        ));
    };
    for dir in std::env::split_paths(&path_var) {
        let joined = dir.join(program);
        if joined.is_file() {
            return Ok(joined);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("executable `{program}` not found on PATH"),
    ))
}

fn run_request(request: RunRequest) -> io::Result<BoundedExecResult> {
    let output = bounded_exec::run(request)
        .map_err(|err| io::Error::other(format!("bounded execution failed: {err:?}")))?;
    let timed_out = matches!(output.disposition, Disposition::TimedOut);
    let success = matches!(output.disposition, Disposition::Succeeded);
    Ok(BoundedExecResult {
        success,
        exit_code: output.exit_code,
        stdout: output.stdout.bytes,
        stderr: output.stderr.bytes,
        stdout_truncated: output.stdout.truncated,
        stderr_truncated: output.stderr.truncated,
        timed_out,
    })
}

pub(crate) fn run_bounded_command(
    program: &str,
    args: &[String],
    current_dir: Option<&Path>,
    timeout_ms: u64,
    stdout_max_bytes: usize,
    stderr_max_bytes: usize,
) -> io::Result<BoundedExecResult> {
    let resolved = resolve_program_path(program)?;
    let cwd = match current_dir {
        Some(dir) => dir.to_path_buf(),
        None => std::env::current_dir()?,
    };
    let outcome_policy = OutcomePolicy::new(vec![0], false, false).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "bounded exec outcome policy rejected",
        )
    })?;
    let request = RunRequest {
        command: CommandSpec {
            program: resolved,
            args: args.iter().map(Into::into).collect(),
            current_dir: cwd,
            environment_mode: EnvironmentMode::Inherit,
            environment: Vec::new(),
            input: Input::Null,
        },
        limits: ExecutionLimits {
            timeout_ms: timeout_ms.max(1),
            stdin_max_bytes: 1,
            stdout_max_bytes: stdout_max_bytes.max(1),
            stderr_max_bytes: stderr_max_bytes.max(1),
            poll_interval_ms: 10,
            teardown_timeout_ms: 500,
        },
        termination_scope: TerminationScope::ProcessGroup,
        outcome_policy,
    };
    run_request(request)
}

pub(crate) fn run_bounded_git(root: &Path, args: &[&str]) -> io::Result<BoundedExecResult> {
    let resolved = resolve_program_path("git")?;
    let outcome_policy = OutcomePolicy::new(vec![0], true, true).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "git bounded exec outcome policy rejected",
        )
    })?;
    let request = RunRequest {
        command: CommandSpec {
            program: resolved,
            args: args.iter().map(|s| (*s).into()).collect(),
            current_dir: root.to_path_buf(),
            environment_mode: EnvironmentMode::Clear,
            environment: vec![
                ("GIT_TERMINAL_PROMPT".into(), "0".into()),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ("LC_ALL".into(), "C".into()),
            ],
            input: Input::Null,
        },
        limits: ExecutionLimits {
            timeout_ms: DEFAULT_GIT_TIMEOUT_MS,
            stdin_max_bytes: 1,
            stdout_max_bytes: 4 * 1024 * 1024,
            stderr_max_bytes: 1024 * 1024,
            poll_interval_ms: 10,
            teardown_timeout_ms: 500,
        },
        termination_scope: TerminationScope::ProcessGroup,
        outcome_policy,
    };
    run_request(request)
}

pub(crate) fn create_private_temp_dir(prefix: &str) -> io::Result<PathBuf> {
    create_private_temp_dir_in(&std::env::temp_dir(), prefix)
}

pub(crate) fn create_private_temp_dir_in(base: &Path, prefix: &str) -> io::Result<PathBuf> {
    let pid = std::process::id();
    let sanitized: String = prefix
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    for _ in 0..64 {
        let seq = PRIVATE_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = base.join(format!("{sanitized}-{pid}-{nanos}-{seq}"));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        match builder.create(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "failed to create unique private temporary directory",
    ))
}
