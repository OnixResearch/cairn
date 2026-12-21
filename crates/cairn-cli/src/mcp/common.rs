use std::path::{Component, Path};

use crate::support::{CapabilityRoot, CapabilityRootKind};

use super::*;

#[derive(Debug, Clone)]
pub(super) struct McpContext {
    pinned_root: PathBuf,
    canonical_root: PathBuf,
}

impl McpContext {
    pub(super) fn open(root: &Path) -> Result<Self, Box<dyn Error>> {
        let _ = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, root)?;
        let canonical_root = fs::canonicalize(root)?;
        Ok(Self {
            pinned_root: root.to_path_buf(),
            canonical_root,
        })
    }

    pub(super) fn canonical_root(&self) -> &Path {
        &self.canonical_root
    }

    pub(super) fn resolve_root(&self, input: &Value) -> Result<PathBuf, Box<dyn Error>> {
        let Some(raw_value) = input.get("root") else {
            return Ok(self.pinned_root.clone());
        };
        if raw_value.is_null() {
            return Ok(self.pinned_root.clone());
        }
        let raw = raw_value
            .as_str()
            .ok_or("MCP argument root must be a string")?;
        self.resolve_confined_dir(raw, "root")
    }

    pub(super) fn resolve_confined_dir(
        &self,
        raw: &str,
        label: &str,
    ) -> Result<PathBuf, Box<dyn Error>> {
        if raw.is_empty() || raw.contains('\0') {
            return Err(format!("MCP {label} must be a non-empty valid path").into());
        }
        let requested = Path::new(raw);
        if requested
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(format!(
                "MCP {label} selector escapes lifecycle bounds and pinned root: {raw}"
            )
            .into());
        }
        let candidate = if requested.is_absolute() || self.pinned_root == Path::new(".") {
            requested.to_path_buf()
        } else {
            self.pinned_root.join(requested)
        };
        match CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &candidate) {
            Ok(_) => {
                let canonical = fs::canonicalize(&candidate)?;
                if !canonical.starts_with(&self.canonical_root) {
                    return Err(format!("MCP {label} escapes pinned root: {raw}").into());
                }
                Ok(candidate)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Allow non-existent subdirectories inside the pinned root (e.g. cairn_init).
                let mut existing = candidate.clone();
                let mut missing_tail = Vec::new();
                while !existing.exists() {
                    let Some(name) = existing.file_name() else {
                        return Err(format!("MCP {label} escapes pinned root: {raw}").into());
                    };
                    missing_tail.push(name.to_os_string());
                    let Some(parent) = existing.parent() else {
                        return Err(format!("MCP {label} escapes pinned root: {raw}").into());
                    };
                    existing = parent.to_path_buf();
                }
                let _ = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &existing)?;
                let canonical_existing = fs::canonicalize(&existing)?;
                if !canonical_existing.starts_with(&self.canonical_root) {
                    return Err(format!("MCP {label} escapes pinned root: {raw}").into());
                }
                if missing_tail
                    .iter()
                    .any(|seg| seg == ".." || seg.to_string_lossy().contains('\0'))
                {
                    return Err(format!("MCP {label} escapes pinned root: {raw}").into());
                }
                Ok(candidate)
            }
            Err(error) => Err(format!(
                "MCP {label} is not a safe directory inside pinned root: {error}"
            )
            .into()),
        }
    }

    pub(super) fn resolve_confined_path(
        &self,
        base: &Path,
        raw: &str,
        label: &str,
    ) -> Result<PathBuf, Box<dyn Error>> {
        if raw.is_empty() || raw.contains('\0') {
            return Err(format!("MCP {label} must be a non-empty valid path").into());
        }
        let requested = Path::new(raw);
        if requested
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(format!(
                "MCP {label} selector escapes lifecycle bounds and pinned root: {raw}"
            )
            .into());
        }
        let candidate = if requested.is_absolute() {
            requested.to_path_buf()
        } else {
            base.join(requested)
        };
        let (parent_cap, leaf) =
            CapabilityRoot::open_file_parent(CapabilityRootKind::EvidenceBundle, &candidate, false)
                .map_err(|error| {
                    format!("MCP {label} escapes pinned root or is unreadable: {error}")
                })?;
        let parent_dir = candidate
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let canonical_parent = fs::canonicalize(parent_dir)?;
        if !canonical_parent.starts_with(&self.canonical_root) {
            return Err(format!("MCP {label} escapes pinned root: {raw}").into());
        }
        if let Ok(meta) = parent_cap.metadata_nofollow(&leaf) {
            if meta.file_type().is_symlink() {
                return Err(format!("MCP {label} must not be a symlink: {raw}").into());
            }
        }
        Ok(candidate)
    }

    pub(super) fn resolve_confined_existing_dir(
        &self,
        raw: &str,
        label: &str,
    ) -> Result<PathBuf, Box<dyn Error>> {
        if raw.is_empty() || raw.contains('\0') {
            return Err(format!("MCP {label} must be a non-empty valid path").into());
        }
        let requested = Path::new(raw);
        if requested
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(format!(
                "MCP {label} selector escapes lifecycle bounds and pinned root: {raw}"
            )
            .into());
        }
        let candidate = if requested.is_absolute() || self.pinned_root == Path::new(".") {
            requested.to_path_buf()
        } else {
            self.pinned_root.join(requested)
        };
        let _ = CapabilityRoot::open_nofollow(CapabilityRootKind::Repository, &candidate).map_err(
            |error| format!("MCP {label} is not a safe directory inside pinned root: {error}"),
        )?;
        let canonical = fs::canonicalize(&candidate)?;
        if !canonical.starts_with(&self.canonical_root) {
            return Err(format!("MCP {label} escapes pinned root: {raw}").into());
        }
        Ok(candidate)
    }

    pub(super) fn confine_input(
        &self,
        tool_name: &str,
        input: &Value,
    ) -> Result<(PathBuf, Value), Box<dyn Error>> {
        reject_client_policy_override(input)?;
        let root = self.resolve_root(input)?;
        let mut confined = input.clone();
        if let Some(object) = confined.as_object_mut() {
            let has_lifecycle_store =
                tool_name == "cairn_selected_work" && object.contains_key("lifecycle_store");
            if !has_lifecycle_store {
                object.insert("root".to_string(), Value::String(path_string(&root)));
            }
            if let Some(store_value) = object.get("lifecycle_store") {
                let raw = store_value
                    .as_str()
                    .ok_or("MCP argument lifecycle_store must be a string")?;
                let checked = self.resolve_confined_existing_dir(raw, "lifecycle_store")?;
                object.insert(
                    "lifecycle_store".to_string(),
                    Value::String(path_string(&checked)),
                );
            }
            if let Some(snapshot_value) = object.get("snapshot") {
                let raw = snapshot_value
                    .as_str()
                    .ok_or("MCP argument snapshot must be a string")?;
                let checked = self.resolve_confined_path(&root, raw, "snapshot")?;
                let relative = checked.strip_prefix(&root).unwrap_or(&checked);
                object.insert("snapshot".to_string(), Value::String(path_string(relative)));
            }
            if tool_name != "cairn_readiness" {
                if let Some(evidence) = object.get("cross_repo_evidence") {
                    let items = evidence
                        .as_array()
                        .ok_or("cross_repo_evidence must be an array of explicit paths")?;
                    let mut confined_items = Vec::with_capacity(items.len());
                    for item in items {
                        let raw = item
                            .as_str()
                            .ok_or("cross_repo_evidence entries must be paths")?;
                        let checked =
                            self.resolve_confined_path(&root, raw, "cross_repo_evidence")?;
                        let relative = checked.strip_prefix(&root).unwrap_or(&checked);
                        confined_items
                            .push(Value::String(relative.to_string_lossy().replace('\\', "/")));
                    }
                    object.insert(
                        "cross_repo_evidence".to_string(),
                        Value::Array(confined_items),
                    );
                }
            }
        }
        Ok((root, confined))
    }
}

pub(super) fn reject_client_policy_override(input: &Value) -> Result<(), Box<dyn Error>> {
    if input.get("policy").is_some_and(|value| !value.is_null()) {
        return Err(
            "MCP client policy override is forbidden: policy is controlled by the server/project"
                .into(),
        );
    }
    Ok(())
}

pub(super) fn mcp_root(input: &Value) -> PathBuf {
    input["root"]
        .as_str()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub(super) fn mcp_selected_policy(
    root: &Path,
    input: &Value,
) -> Result<crate::project_policy::SelectedPolicy, Box<dyn Error>> {
    reject_client_policy_override(input)?;
    crate::project_policy::load(root, &[])
}

pub(super) fn mcp_required_string<'a>(
    input: &'a Value,
    key: &str,
) -> Result<&'a str, Box<dyn Error>> {
    input[key]
        .as_str()
        .ok_or_else(|| format!("missing string argument: {key}").into())
}

pub(super) fn attach_profile_fields(
    value: &mut Value,
    context: &crate::workflow::WorkflowProfileContext,
) {
    if context.selection.compatibility_fallback {
        if let Some(target) = value.as_object_mut() {
            target.remove("spec_effect");
        }
        return;
    }
    let Some(target) = value.as_object_mut() else {
        return;
    };
    let fields = context.receipt_fields();
    let Some(fields) = fields.as_object() else {
        return;
    };
    for (key, field) in fields {
        target.insert(key.clone(), field.clone());
    }
}

pub(super) fn reject_selector_escape(selector: &str) -> Result<(), Box<dyn Error>> {
    if selector.is_empty()
        || selector.contains('/')
        || selector.contains('\\')
        || selector.contains("..")
        || selector.contains('\0')
        || selector.starts_with('.')
    {
        return Err(format!("selector escapes lifecycle bounds: {selector}").into());
    }
    Ok(())
}
