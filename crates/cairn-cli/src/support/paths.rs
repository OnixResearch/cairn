use super::*;

pub(crate) fn resolve_under_root(root: &Path, path: std::path::PathBuf) -> std::path::PathBuf {
    if path.is_absolute() {
        path
    } else {
        root.join(path)
    }
}

pub(crate) fn is_safe_relative_reference(path: &str) -> bool {
    let path = Path::new(path);
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

pub(crate) fn safe_relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

const MAX_COLLECT_FILES: usize = 65_536;

pub(crate) fn collect_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    collect_files_inner(root, true)
}

pub(crate) fn collect_files_skipping_symlinks(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    collect_files_inner(root, false)
}

fn collect_files_inner(root: &Path, reject_symlinks: bool) -> std::io::Result<Vec<PathBuf>> {
    let capability = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, root)?;
    let mut files = Vec::new();
    let mut dirs = vec![PathBuf::from(".")];
    let mut visited = 0usize;
    while let Some(current_rel) = dirs.pop() {
        let entries = capability.entries(&current_rel)?;
        for entry in entries {
            visited = visited.saturating_add(1);
            if visited > MAX_COLLECT_FILES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "directory walk exceeds maximum file count",
                ));
            }
            let file_type = entry.file_type();
            let child_rel = if current_rel == Path::new(".") {
                PathBuf::from(entry.file_name())
            } else {
                current_rel.join(entry.file_name())
            };
            if file_type.is_symlink() {
                if reject_symlinks {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "refusing symlink in file walk: {}",
                            root.join(&child_rel).display()
                        ),
                    ));
                }
                continue;
            }
            if file_type.is_dir() {
                dirs.push(child_rel);
            } else if file_type.is_file() {
                files.push(root.join(child_rel));
            }
        }
    }
    files.sort();
    Ok(files)
}

pub(crate) fn portable_json_hash(root: &Path, value: &Value) -> String {
    canonical_json_hash(&portable_json(root, value))
}

pub(crate) fn portable_json(root: &Path, value: &Value) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| portable_json(root, item)).collect())
        }
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| (key.clone(), portable_json(root, value)))
                .collect(),
        ),
        Value::String(text) => Value::String(portable_text(root, text)),
        other => other.clone(),
    }
}

pub(crate) fn portable_text(root: &Path, text: &str) -> String {
    let mut normalized = text.to_string();
    let root_text = path_string(root);
    if !root_text.is_empty() && root_text != "." {
        normalized = normalized.replace(&root_text, ".");
    }
    if let Ok(canonical_root) = root.canonicalize() {
        let canonical_text = path_string(canonical_root);
        if !canonical_text.is_empty() && canonical_text != "." {
            normalized = normalized.replace(&canonical_text, ".");
        }
    }
    normalized
}

pub(crate) fn file_content_manifest(root: &Path, paths: &[PathBuf]) -> Value {
    let mut unique = paths.to_vec();
    unique.sort();
    unique.dedup();
    let entries = unique
        .iter()
        .map(|path| {
            let exists = path.exists();
            let content_hash = if exists {
                fs::read(path).ok().map(|bytes| blake3_hex(&bytes))
            } else {
                None
            };
            json!({
                "path": portable_text(root, &path_string(path)),
                "exists": exists,
                "content_hash": content_hash,
            })
        })
        .collect::<Vec<_>>();
    let manifest = json!({"entries": entries});
    json!({
        "entries": manifest["entries"].clone(),
        "manifest_hash": portable_json_hash(root, &manifest),
    })
}

pub(crate) fn tree_content_paths(root: &Path, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(vec![dir.to_path_buf()]);
    }
    let mut files = collect_files(dir)?;
    if files.is_empty() {
        files.push(dir.to_path_buf());
    }
    Ok(files
        .into_iter()
        .map(|path| root.join(path.strip_prefix(root).unwrap_or(&path)))
        .collect())
}

fn open_parent_dir_nofollow(parent: &Path) -> std::io::Result<cap_std::fs::Dir> {
    use cap_fs_ext::DirExt;
    use std::path::Component;

    let absolute = std::path::absolute(parent)?;
    let anchor = absolute
        .ancestors()
        .last()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing anchor"))?;
    let mut directories = vec![cap_std::fs::Dir::open_ambient_dir(
        anchor,
        cap_std::ambient_authority(),
    )?];
    for component in absolute.components() {
        match component {
            Component::Normal(name) => {
                let dir = directories.last().ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing parent dir")
                })?;
                match dir.symlink_metadata(name) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "parent component must not be a symlink",
                        ));
                    }
                    Ok(_) => directories.push(dir.open_dir_nofollow(name)?),
                    Err(error) => return Err(error),
                }
            }
            Component::ParentDir if directories.len() > 1 => {
                directories.pop();
            }
            Component::ParentDir
            | Component::CurDir
            | Component::RootDir
            | Component::Prefix(_) => {}
        }
    }
    directories
        .pop()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing parent dir"))
}

fn is_symlink_open_error(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    if matches!(error.raw_os_error(), Some(40 | 62)) {
        return true;
    }
    let lower = error.to_string().to_ascii_lowercase();
    matches!(error.kind(), std::io::ErrorKind::InvalidInput)
        || lower.contains("symlink")
        || lower.contains("symbolic links")
}

fn read_bounded_text_no_symlink_inner(
    path: &Path,
    max_bytes: u64,
    label: &str,
    allow_missing: bool,
) -> Result<String, Box<dyn std::error::Error>> {
    use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt, OpenOptionsSyncExt};
    use std::io::Read;

    let leaf = path
        .file_name()
        .ok_or_else(|| format!("{label} {} must name a regular file", path.display()))?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let parent_dir = match open_parent_dir_nofollow(parent) {
        Ok(dir) => dir,
        Err(error) if allow_missing && error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(String::new());
        }
        Err(error) if is_symlink_open_error(&error) => {
            return Err(format!("{label} {} must not be a symlink", path.display()).into());
        }
        Err(error) => return Err(error.into()),
    };

    match parent_dir.symlink_metadata(leaf) {
        Err(error) if allow_missing && error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(String::new());
        }
        Err(error) => return Err(error.into()),
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(format!("{label} {} must not be a symlink", path.display()).into());
        }
        Ok(metadata) if !metadata.is_file() => {
            return Err(format!("{label} {} must be a regular file", path.display()).into());
        }
        Ok(_) => {}
    }

    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No).nonblock(true);
    let file = match parent_dir.open_with(leaf, &options) {
        Ok(file) => file,
        Err(error) if allow_missing && error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(String::new());
        }
        Err(error) if is_symlink_open_error(&error) => {
            return Err(format!("{label} {} must not be a symlink", path.display()).into());
        }
        Err(error) => return Err(error.into()),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(format!("{label} {} must be a regular file", path.display()).into());
    }
    if metadata.len() > max_bytes {
        return Err(format!("{label} exceeds the reviewed byte bound").into());
    }
    let read_limit = max_bytes
        .checked_add(1)
        .ok_or_else(|| format!("{label} exceeds the reviewed byte bound"))?;
    let mut bytes = Vec::new();
    file.take(read_limit).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(format!("{label} exceeds the reviewed byte bound").into());
    }
    Ok(String::from_utf8(bytes)?)
}

pub(crate) fn read_bounded_text_no_symlink(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    read_bounded_text_no_symlink_inner(path, max_bytes, label, false)
}

pub(crate) fn read_existing_bounded_text_no_symlink(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    read_bounded_text_no_symlink_inner(path, max_bytes, label, true)
}

pub(crate) fn read_bounded_json_no_symlink(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let text = read_bounded_text_no_symlink(path, max_bytes, label)?;
    Ok(serde_json::from_str(&text)?)
}

pub(crate) fn path_string(path: impl Into<PathBuf>) -> String {
    path.into().display().to_string()
}

fn guarded_relative_path(path: &Path) -> std::io::Result<()> {
    if path.as_os_str().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "observation file path must be a normal path relative to the admitted root",
        ));
    }
    Ok(())
}

pub(crate) fn read_guarded_bytes(
    root: &Path,
    relative: &Path,
    max_bytes: u64,
) -> std::io::Result<Vec<u8>> {
    guarded_relative_path(relative)?;
    CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, root)?.read_bounded(relative, max_bytes)
}

pub(crate) fn write_guarded_bytes(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    guarded_relative_path(relative)?;
    let capability = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, root)?;
    capability.write_atomic(relative, bytes, true)
}

pub(crate) fn read_evidence_bounded_file(
    path: &str,
    maximum: u64,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let (root, relative) = CapabilityRoot::open_file_parent(
        CapabilityRootKind::EvidenceBundle,
        Path::new(path),
        false,
    )?;
    Ok(root.read_bounded(&relative, maximum)?)
}

pub(crate) fn read_optional_regular_utf8(
    root: &CapabilityRoot,
    relative: &Path,
    max_bytes: usize,
    label: &str,
) -> Result<Option<String>, Box<dyn Error>> {
    let metadata = match root.symlink_metadata(relative) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!("{label} is not a safe regular file: {}", relative.display()).into());
    }
    let max_bytes = u64::try_from(max_bytes)?;
    let bytes = root.read_bounded(relative, max_bytes)?;
    Ok(Some(String::from_utf8(bytes).map_err(|error| {
        format!("{label} is not UTF-8 at {}: {error}", relative.display())
    })?))
}

pub(crate) fn read_portable_json<T, E: std::fmt::Display>(
    store: &Path,
    id: &str,
    max_bytes: u64,
    parse: impl FnOnce(&str) -> Result<T, E>,
) -> Result<T, Box<dyn Error>> {
    let root = CapabilityRoot::open(CapabilityRootKind::LocalState, store)?;
    let relative = PathBuf::from(format!("{id}.portable.json"));
    let bytes = root.read_bounded(&relative, max_bytes)?;
    let text = String::from_utf8(bytes)?;
    parse(&text).map_err(|e| e.to_string().into())
}

pub(crate) fn write_portable_json<T, E: std::fmt::Display>(
    store: &Path,
    id: &str,
    state: &T,
    serialize: impl FnOnce(&T) -> Result<String, E>,
) -> Result<(), Box<dyn Error>> {
    let root = CapabilityRoot::open_or_create(CapabilityRootKind::LocalState, store)?;
    let portable = serialize(state).map_err(|e| e.to_string())?;
    root.write_atomic(
        &PathBuf::from(format!("{id}.portable.json")),
        portable.as_bytes(),
        true,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        read_bounded_json_no_symlink, read_existing_bounded_text_no_symlink, resolve_under_root,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn resolves_relative_paths_under_root() {
        assert_eq!(
            resolve_under_root(Path::new("/repo"), PathBuf::from("ledger.json")),
            PathBuf::from("/repo/ledger.json")
        );
    }

    #[test]
    fn keeps_absolute_paths() {
        assert_eq!(
            resolve_under_root(Path::new("/repo"), PathBuf::from("/tmp/ledger.json")),
            PathBuf::from("/tmp/ledger.json")
        );
    }

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "cairn-json-reader-{}-{name}.json",
            std::process::id()
        ))
    }

    #[test]
    fn parses_bounded_json() {
        let path = test_path("valid");
        std::fs::write(&path, br#"{"a":1}"#).unwrap();
        let value = read_bounded_json_no_symlink(&path, 1024, "test input").unwrap();
        assert_eq!(value["a"], 1);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_oversized_json() {
        let path = test_path("oversized");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(11).unwrap();
        let error = read_bounded_json_no_symlink(&path, 10, "test input").unwrap_err();
        assert!(error
            .to_string()
            .contains("exceeds the reviewed byte bound"));
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_json() {
        use std::os::unix::fs::symlink;

        let outside = test_path("outside");
        let link = test_path("symlink");
        std::fs::write(&outside, br#"{"a":1}"#).unwrap();
        symlink(&outside, &link).unwrap();
        let error = read_bounded_json_no_symlink(&link, 1024, "test input").unwrap_err();
        assert!(error.to_string().contains("must not be a symlink"));
        std::fs::remove_file(link).unwrap();
        std::fs::remove_file(outside).unwrap();
    }

    #[test]
    fn existing_bounded_read_enforces_exact_cap_and_missing_empty() {
        let missing = test_path("missing-dir/absent");
        assert_eq!(
            read_existing_bounded_text_no_symlink(&missing, 10, "policy").unwrap(),
            ""
        );

        let exact = test_path("exact-cap");
        std::fs::write(&exact, b"0123456789").unwrap();
        assert_eq!(
            read_existing_bounded_text_no_symlink(&exact, 10, "policy").unwrap(),
            "0123456789"
        );
        let over = read_existing_bounded_text_no_symlink(&exact, 9, "policy").unwrap_err();
        assert!(over.to_string().contains("exceeds the reviewed byte bound"));
        std::fs::remove_file(exact).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn existing_bounded_read_rejects_parent_and_dangling_symlinks() {
        use std::os::unix::fs::symlink;

        let dir =
            std::env::temp_dir().join(format!("cairn-nofollow-parent-{}", std::process::id()));
        let real_sub = dir.join("real");
        let link_sub = dir.join("sym");
        std::fs::create_dir_all(&real_sub).unwrap();
        std::fs::write(real_sub.join("policy.json"), b"{}").unwrap();
        symlink(&real_sub, &link_sub).unwrap();

        let parent_sym_err =
            read_existing_bounded_text_no_symlink(&link_sub.join("policy.json"), 1024, "policy")
                .unwrap_err();
        assert!(parent_sym_err.to_string().contains("must not be a symlink"));

        let dangling = dir.join("dangling.json");
        symlink(dir.join("absent.json"), &dangling).unwrap();
        let dangling_err =
            read_existing_bounded_text_no_symlink(&dangling, 1024, "policy").unwrap_err();
        assert!(dangling_err.to_string().contains("must not be a symlink"));

        std::fs::remove_dir_all(dir).unwrap();
    }
}
