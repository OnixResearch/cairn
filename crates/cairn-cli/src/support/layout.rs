use super::*;

#[derive(Debug, Clone, Copy)]
pub(crate) struct SelectedLayout {
    pub(crate) layout: LifecycleLayout,
}

pub(crate) fn detect_layout(_root: &Path) -> SelectedLayout {
    SelectedLayout {
        layout: LifecycleLayout::Native,
    }
}

fn lifecycle_subdirectory_is_present(root: &Path, layout: LifecycleLayout) -> bool {
    [
        specs_dir(layout),
        changes_dir(layout),
        archive_dir(layout).to_string(),
    ]
    .iter()
    .any(|relative| root.join(relative).is_dir())
}

pub(crate) fn legacy_only_lifecycle_root(root: &Path) -> bool {
    // r[impl cairn.lifecycle_directory.legacy_diagnostic]
    lifecycle_subdirectory_is_present(root, LifecycleLayout::LegacyCairn)
        && !lifecycle_subdirectory_is_present(root, LifecycleLayout::Native)
}

pub(crate) fn reject_legacy_only_lifecycle_root(root: &Path) -> Result<(), Box<dyn Error>> {
    if legacy_only_lifecycle_root(root) {
        return Err(format!(
            "cairn.lifecycle_directory.migration_required: {} contains old cairn/ lifecycle content but no native .cairn/ lifecycle content; preview `cairn migrate cairn --root {}`",
            root.display(),
            root.display()
        )
        .into());
    }
    Ok(())
}

const MAX_POLICY_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const DEFAULT_POLICY_RELATIVE_PATH: &str = "cairn-policy/generated/cairn-policy.json";
pub(crate) const EMBEDDED_DEFAULT_POLICY_BYTES: &[u8] =
    include_bytes!("../../../../cairn-policy/generated/cairn-policy.json");

pub(crate) fn load_policy_file(path: PathBuf) -> Result<Policy, Box<dyn Error>> {
    load_policy_file_with_budget(path, None)
}

fn read_policy_bytes_from_disk(
    path: &Path,
    budget: Option<&super::observation_budget::ObservationBudget>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let leaf = path.file_name().ok_or("policy path has no file name")?;
    let capability =
        CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, parent)?.with_budget(budget);
    capability
        .read_bounded(Path::new(leaf), MAX_POLICY_BYTES)
        .map_err(|source| format!("failed to read policy {}: {source}", path.display()).into())
}

fn default_policy_path_absent_without_symlinks(base_dir: &Path, rel_path: &Path) -> bool {
    let mut current = base_dir.to_path_buf();
    for component in rel_path.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return false;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => return false,
        }
    }
    false
}

pub(crate) fn should_fallback_to_embedded_default_policy_with(
    path: &Path,
    cairn_policy_env: Option<&str>,
    base_dir: &Path,
) -> bool {
    if cairn_policy_env.is_some_and(|value| !value.is_empty()) {
        return false;
    }
    if path != Path::new(DEFAULT_POLICY_RELATIVE_PATH) {
        return false;
    }
    default_policy_path_absent_without_symlinks(base_dir, path)
}

pub(crate) fn should_fallback_to_embedded_default_policy(path: &Path) -> bool {
    let env_policy = std::env::var("CAIRN_POLICY").ok();
    should_fallback_to_embedded_default_policy_with(path, env_policy.as_deref(), Path::new("."))
}

pub(crate) fn load_policy_file_with_budget(
    path: PathBuf,
    budget: Option<&super::observation_budget::ObservationBudget>,
) -> Result<Policy, Box<dyn Error>> {
    let bytes = match read_policy_bytes_from_disk(&path, budget) {
        Ok(bytes) => bytes,
        Err(error) => {
            if should_fallback_to_embedded_default_policy(&path) {
                EMBEDDED_DEFAULT_POLICY_BYTES.to_vec()
            } else {
                return Err(error);
            }
        }
    };
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|source| format!("failed to parse policy {}: {source}", path.display()))?;
    validate_policy_json(value.clone()).map_err(|source| {
        let diagnostic = policy_schema_compatibility_diagnostic(&value, &source)
            .unwrap_or_else(|| source.to_string());
        format!("failed to parse policy {}: {diagnostic}", path.display()).into()
    })
}

static DEFAULT_POLICY_PATH: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    std::env::var("CAIRN_POLICY")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_POLICY_RELATIVE_PATH.to_string())
});

/// Default generated policy locator.
///
/// A packaged binary sets `CAIRN_POLICY` to its own installed copy so commands
/// work from any working directory. An explicit `--policy` argument always
/// wins because callers read it before falling back here.
// r[impl cairn.supersede.packaged_default_policy]
pub(crate) fn default_policy_path() -> &'static str {
    DEFAULT_POLICY_PATH.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_admission_accepts_exact_bound_and_rejects_overflow() -> Result<(), Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!("cairn-policy-bound-{}", std::process::id()));
        fs::create_dir_all(root.join("child"))?;
        let path = root.join("policy.json");
        let mut bytes =
            include_bytes!("../../../../cairn-policy/generated/cairn-policy.json").to_vec();
        bytes.resize(MAX_POLICY_BYTES as usize, b' ');
        fs::write(&path, &bytes)?;
        assert!(load_policy_file(root.join("child/../policy.json")).is_ok());
        bytes.push(b' ');
        fs::write(&path, bytes)?;
        assert!(load_policy_file(path).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn policy_admission_rejects_linked_leaf_parent_and_link_parent_cancellation(
    ) -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("cairn-policy-links-{}", std::process::id()));
        fs::create_dir_all(root.join("real"))?;
        let policy = include_bytes!("../../../../cairn-policy/generated/cairn-policy.json");
        fs::write(root.join("real/policy.json"), policy)?;
        fs::write(root.join("policy.json"), policy)?;
        symlink("real", root.join("alias"))?;
        symlink("real/policy.json", root.join("leaf"))?;
        assert!(load_policy_file(root.join("real/policy.json")).is_ok());
        for path in ["alias/policy.json", "alias/../policy.json", "leaf"] {
            assert!(load_policy_file(root.join(path)).is_err(), "{path}");
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn embedded_default_policy_fallback_positive_and_negative_controls(
    ) -> Result<(), Box<dyn Error>> {
        let root =
            std::env::temp_dir().join(format!("cairn-embedded-fallback-{}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        fs::create_dir_all(&root)?;

        // Positive: missing default policy with unset CAIRN_POLICY falls back to embedded policy.
        let default_rel = Path::new(DEFAULT_POLICY_RELATIVE_PATH);
        assert!(should_fallback_to_embedded_default_policy_with(
            default_rel,
            None,
            &root
        ));
        assert!(should_fallback_to_embedded_default_policy_with(
            default_rel,
            Some(""),
            &root
        ));
        let embedded_val: Value = serde_json::from_slice(EMBEDDED_DEFAULT_POLICY_BYTES)?;
        assert!(validate_policy_json(embedded_val).is_ok());

        // Negative 1: explicit CAIRN_POLICY must NOT fall back silently.
        assert!(!should_fallback_to_embedded_default_policy_with(
            default_rel,
            Some("/nonexistent/custom-policy.json"),
            &root
        ));

        // Negative 2: explicit --policy path different from default must NOT fall back silently.
        assert!(!should_fallback_to_embedded_default_policy_with(
            Path::new("custom/policy.json"),
            None,
            &root
        ));
        assert!(load_policy_file(root.join("missing-explicit-policy.json")).is_err());

        // Negative 3: existing local policy file (even if corrupt) must NOT fall back silently.
        let local_policy = root.join(DEFAULT_POLICY_RELATIVE_PATH);
        if let Some(parent) = local_policy.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&local_policy, b"{not valid json")?;
        assert!(!should_fallback_to_embedded_default_policy_with(
            default_rel,
            None,
            &root
        ));

        // Negative 4: symlinked policy directory must NOT fall back silently.
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let sym_root = std::env::temp_dir().join(format!(
                "cairn-embedded-fallback-sym-{}",
                std::process::id()
            ));
            if sym_root.exists() {
                fs::remove_dir_all(&sym_root)?;
            }
            fs::create_dir_all(&sym_root)?;
            symlink(root.join("missing-target"), sym_root.join("cairn-policy"))?;
            assert!(!should_fallback_to_embedded_default_policy_with(
                default_rel,
                None,
                &sym_root
            ));
            fs::remove_dir_all(&sym_root)?;
        }

        fs::remove_dir_all(root)?;
        Ok(())
    }
}
