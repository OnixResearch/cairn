#![deny(clippy::unwrap_used)]

use std::{collections::BTreeMap, fs, path::Path, str::FromStr};

use git_ref_format_core::{RefStr, RefString};
use radicle_cob::{
    change,
    object::{self, Reference},
    ObjectId, Store, TypeName,
};
use radicle_crypto::{
    ssh::keystore::{Keystore, MemorySigner, MemorySignerError},
    PublicKey,
};
use radicle_oid::Oid;
use thiserror::Error;

const COB_REF_PREFIX: &str = "refs/namespaces";
const COB_REF_MIDDLE: &str = "refs/cobs";
const REF_LOG_MESSAGE: &str = "Update collaborative object";
const REF_ROLLBACK_LOG_MESSAGE: &str = "Restore collaborative object reference";
const NAMESPACE_COMPONENT_INDEX: usize = 2;

#[derive(Debug, Error)]
pub enum GitCobStoreError {
    #[error("Git repository path is a symlink: {path}")]
    SymlinkRepository { path: String },
    #[error("failed to inspect Git repository path: {0}")]
    RepositoryIo(#[from] std::io::Error),
    #[error("failed to access Git COB storage: {0}")]
    Git(#[from] git2::Error),
    #[error("invalid COB reference format: {0}")]
    RefFormat(#[from] git_ref_format_core::Error),
    #[error("invalid COB reference target: {0}")]
    Reference(#[from] radicle_cob::object::storage::convert::Error),
    #[error("COB reference is not UTF-8")]
    NonUtf8Reference,
    #[error("reference does not identify a COB: {reference}")]
    InvalidCobReference { reference: String },
    #[error("reference contains an invalid signed COB change: {reference}: {reason}")]
    InvalidCobChange { reference: String, reason: String },
    #[error("COB reference changed outside the new operation ancestry: {reference}")]
    ReferenceDrift { reference: String },
    #[error("explicit Git repository lacks non-empty local config {field}")]
    MissingLocalCommitIdentity { field: &'static str },
}

#[derive(Debug, Error)]
pub enum LoadSignerError {
    #[error("keystore path is a symlink: {path}")]
    SymlinkKeystore { path: String },
    #[error("keystore secret key has overly permissive mode {mode:04o}: {path} (expected 0600 or stricter)")]
    InsecureKeyPermissions { path: String, mode: u32 },
    #[error("failed to inspect keystore path: {0}")]
    KeystoreIo(#[from] std::io::Error),
    #[error("failed to load explicit COB signer: {0}")]
    Signer(#[from] MemorySignerError),
}

fn reject_path_symlinks<E>(
    path: &Path,
    on_symlink: impl Fn(String) -> E,
    on_io: impl Fn(std::io::Error) -> E,
) -> Result<(), E> {
    let absolute = std::path::absolute(path).map_err(&on_io)?;
    let mut current = std::path::PathBuf::new();
    for component in absolute.components() {
        current.push(component.as_os_str());
        if matches!(
            component,
            std::path::Component::RootDir | std::path::Component::Prefix(_)
        ) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current).map_err(&on_io)?;
        if metadata.file_type().is_symlink() {
            return Err(on_symlink(current.display().to_string()));
        }
    }
    Ok(())
}

/// Load a signer from an explicitly supplied keystore path, rejecting symlinks in the
/// path or its ancestors and enforcing restrictive private-key permissions (`0600` on Unix).
pub fn load_signer(keystore_path: &Path) -> Result<MemorySigner, LoadSignerError> {
    reject_path_symlinks(
        keystore_path,
        |path| LoadSignerError::SymlinkKeystore { path },
        LoadSignerError::KeystoreIo,
    )?;
    let keystore = Keystore::new(&keystore_path);
    let secret_path = keystore.secret_key_path();
    let secret_meta = fs::symlink_metadata(secret_path)?;
    if secret_meta.file_type().is_symlink() {
        return Err(LoadSignerError::SymlinkKeystore {
            path: secret_path.display().to_string(),
        });
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = secret_meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(LoadSignerError::InsecureKeyPermissions {
                path: secret_path.display().to_string(),
                mode,
            });
        }
    }
    if let Some(public_path) = keystore.public_key_path() {
        if let Ok(public_meta) = fs::symlink_metadata(public_path) {
            if public_meta.file_type().is_symlink() {
                return Err(LoadSignerError::SymlinkKeystore {
                    path: public_path.display().to_string(),
                });
            }
        }
    }
    Ok(MemorySigner::load(&keystore, None)?)
}

/// Local Git storage for signed Radicle collaborative objects.
pub struct GitCobStore {
    raw: git2::Repository,
}

impl GitCobStore {
    pub fn open(path: &Path) -> Result<Self, GitCobStoreError> {
        reject_path_symlinks(
            path,
            |symlink| GitCobStoreError::SymlinkRepository { path: symlink },
            GitCobStoreError::RepositoryIo,
        )?;
        let dot_git = path.join(".git");
        if let Ok(dot_git_meta) = fs::symlink_metadata(&dot_git) {
            if dot_git_meta.file_type().is_symlink() {
                return Err(GitCobStoreError::SymlinkRepository {
                    path: dot_git.display().to_string(),
                });
            }
        }
        let raw = git2::Repository::open_ext(
            path,
            git2::RepositoryOpenFlags::NO_SEARCH,
            &[] as &[&std::ffi::OsStr],
        )?;
        Ok(Self { raw })
    }

    pub fn raw(&self) -> &git2::Repository {
        &self.raw
    }

    pub fn head_oid(&self) -> Result<Oid, GitCobStoreError> {
        Ok(self.raw.head()?.peel_to_commit()?.id().into())
    }

    pub fn object_ids(&self, type_name: &TypeName) -> Result<Vec<ObjectId>, GitCobStoreError> {
        Ok(<Self as object::Storage>::types(self, type_name)?
            .into_keys()
            .collect())
    }

    pub fn validate_local_commit_identity(&self) -> Result<(), GitCobStoreError> {
        const REQUIRED_LOCAL_FIELDS: &[&str] = &["user.name", "user.email"];

        let config = self.raw.config()?.open_level(git2::ConfigLevel::Local)?;
        for &field in REQUIRED_LOCAL_FIELDS {
            match config.get_string(field) {
                Ok(value) if !value.trim().is_empty() => {}
                Ok(_) => return Err(GitCobStoreError::MissingLocalCommitIdentity { field }),
                Err(error) if error.code() == git2::ErrorCode::NotFound => {
                    return Err(GitCobStoreError::MissingLocalCommitIdentity { field });
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    pub fn namespace_ref_target(
        &self,
        namespace: &PublicKey,
        type_name: &TypeName,
        object_id: &ObjectId,
    ) -> Result<Option<Oid>, GitCobStoreError> {
        let name = cob_ref_name(namespace, type_name, object_id)?;
        match self.raw.find_reference(&name) {
            Ok(reference) => reference
                .target()
                .map(Into::into)
                .ok_or(GitCobStoreError::InvalidCobReference { reference: name })
                .map(Some),
            Err(error) if error.code() == git2::ErrorCode::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Restore a ref only if it still points to the operation being rolled back.
    pub fn restore_namespace_ref(
        &self,
        namespace: &PublicKey,
        type_name: &TypeName,
        object_id: &ObjectId,
        expected_current: Oid,
        target: Option<Oid>,
    ) -> Result<(), GitCobStoreError> {
        let name = cob_ref_name(namespace, type_name, object_id)?;
        match target {
            Some(target) => {
                self.raw.reference_matching(
                    &name,
                    target.into(),
                    true,
                    expected_current.into(),
                    REF_ROLLBACK_LOG_MESSAGE,
                )?;
            }
            None => match self.raw.find_reference(&name) {
                Ok(mut reference) if reference.target() == Some(expected_current.into()) => {
                    reference.delete()?;
                }
                Ok(_) => return Err(GitCobStoreError::ReferenceDrift { reference: name }),
                Err(error) if error.code() == git2::ErrorCode::NotFound => {}
                Err(error) => return Err(error.into()),
            },
        }
        Ok(())
    }

    fn validate_reference_change(
        &self,
        reference: &git2::Reference<'_>,
        type_name: &TypeName,
    ) -> Result<(), GitCobStoreError> {
        let name = reference
            .name()
            .ok_or(GitCobStoreError::NonUtf8Reference)?
            .to_string();
        let target = reference
            .target()
            .ok_or_else(|| GitCobStoreError::InvalidCobReference {
                reference: name.clone(),
            })?;
        let entry = <git2::Repository as change::Storage>::load(&self.raw, target.into()).map_err(
            |error| GitCobStoreError::InvalidCobChange {
                reference: name.clone(),
                reason: error.to_string(),
            },
        )?;
        let manifest =
            <git2::Repository as change::Storage>::manifest_of(&self.raw, &target.into()).map_err(
                |error| GitCobStoreError::InvalidCobChange {
                    reference: name.clone(),
                    reason: error.to_string(),
                },
            )?;
        let namespace = namespace_from_ref(&name)?;
        if !entry.valid_signatures() {
            return Err(GitCobStoreError::InvalidCobChange {
                reference: name,
                reason: "invalid signed COB change signature".to_string(),
            });
        }
        if manifest.type_name != *type_name || entry.author() != &namespace {
            return Err(GitCobStoreError::InvalidCobChange {
                reference: name,
                reason: "manifest type or signed author does not match the reference namespace"
                    .to_string(),
            });
        }
        Ok(())
    }
}

impl Store for GitCobStore {}

impl change::Storage for GitCobStore {
    type StoreError = <git2::Repository as change::Storage>::StoreError;
    type LoadError = <git2::Repository as change::Storage>::LoadError;

    type ObjectId = <git2::Repository as change::Storage>::ObjectId;
    type Parent = <git2::Repository as change::Storage>::Parent;
    type Signatures = <git2::Repository as change::Storage>::Signatures;

    fn store<Signer>(
        &self,
        resource: Option<Self::Parent>,
        related: Vec<Self::Parent>,
        signer: &Signer,
        template: change::Template<Self::ObjectId>,
    ) -> Result<change::Entry, Self::StoreError>
    where
        Signer: radicle_crypto::signature::Signer<Self::Signatures>,
    {
        self.raw.store(resource, related, signer, template)
    }

    fn load(&self, id: Self::ObjectId) -> Result<change::Entry, Self::LoadError> {
        self.raw.load(id)
    }

    fn parents_of(&self, id: &Oid) -> Result<Vec<Oid>, Self::LoadError> {
        self.raw.parents_of(id)
    }

    fn manifest_of(&self, id: &Oid) -> Result<radicle_cob::Manifest, Self::LoadError> {
        self.raw.manifest_of(id)
    }
}

impl object::Storage for GitCobStore {
    type ObjectsError = GitCobStoreError;
    type TypesError = GitCobStoreError;
    type UpdateError = GitCobStoreError;
    type RemoveError = GitCobStoreError;

    type Namespace = PublicKey;

    fn objects(
        &self,
        type_name: &TypeName,
        object_id: &ObjectId,
    ) -> Result<object::Objects, Self::ObjectsError> {
        let glob = format!("{COB_REF_PREFIX}/*/{COB_REF_MIDDLE}/{type_name}/{object_id}");
        let references = self
            .raw
            .references_glob(&glob)?
            .map(|reference| {
                let reference = reference?;
                let name = reference.name().ok_or(GitCobStoreError::NonUtf8Reference)?;
                let formatted = RefString::try_from(name.to_string())?;
                let Some((observed_type, observed_object_id)) =
                    radicle_cob::object::parse_refstr(&formatted)
                else {
                    return Err(GitCobStoreError::InvalidCobReference {
                        reference: name.to_string(),
                    });
                };
                if observed_type != *type_name
                    || observed_object_id != *object_id
                    || RefStr::try_from_str(name).is_err()
                {
                    return Err(GitCobStoreError::InvalidCobReference {
                        reference: name.to_string(),
                    });
                }
                let namespace = namespace_from_ref(name)?;
                if cob_ref_name(&namespace, type_name, object_id)? != name {
                    return Err(GitCobStoreError::InvalidCobReference {
                        reference: name.to_string(),
                    });
                }
                self.validate_reference_change(&reference, type_name)?;
                Ok(Reference::try_from(reference)?)
            })
            .collect::<Result<Vec<_>, GitCobStoreError>>()?;
        Ok(references.into())
    }

    fn types(
        &self,
        type_name: &TypeName,
    ) -> Result<BTreeMap<ObjectId, object::Objects>, Self::TypesError> {
        let glob = format!("{COB_REF_PREFIX}/*/{COB_REF_MIDDLE}/{type_name}/*");
        let mut objects = BTreeMap::new();
        for reference in self.raw.references_glob(&glob)? {
            let reference = reference?;
            let name = reference.name().ok_or(GitCobStoreError::NonUtf8Reference)?;
            let formatted = RefString::try_from(name.to_string())?;
            let Some((observed_type, object_id)) = radicle_cob::object::parse_refstr(&formatted)
            else {
                return Err(GitCobStoreError::InvalidCobReference {
                    reference: name.to_string(),
                });
            };
            if observed_type != *type_name || RefStr::try_from_str(name).is_err() {
                return Err(GitCobStoreError::InvalidCobReference {
                    reference: name.to_string(),
                });
            }
            let namespace = namespace_from_ref(name)?;
            if cob_ref_name(&namespace, type_name, &object_id)? != name {
                return Err(GitCobStoreError::InvalidCobReference {
                    reference: name.to_string(),
                });
            }
            self.validate_reference_change(&reference, type_name)?;
            let converted = Reference::try_from(reference)?;
            objects
                .entry(object_id)
                .and_modify(|entries: &mut object::Objects| entries.push(converted.clone()))
                .or_insert_with(|| object::Objects::new(converted));
        }
        Ok(objects)
    }

    fn update(
        &self,
        namespace: &Self::Namespace,
        type_name: &TypeName,
        object_id: &ObjectId,
        entry: &change::EntryId,
    ) -> Result<(), Self::UpdateError> {
        let name = cob_ref_name(namespace, type_name, object_id)?;
        let new_target: git2::Oid = (*entry).into();
        match self.raw.find_reference(&name) {
            Ok(reference) => {
                let current =
                    reference
                        .target()
                        .ok_or_else(|| GitCobStoreError::InvalidCobReference {
                            reference: name.clone(),
                        })?;
                let _operation = self.raw.find_commit(new_target)?;
                if new_target != current && !self.raw.graph_descendant_of(new_target, current)? {
                    return Err(GitCobStoreError::ReferenceDrift { reference: name });
                }
                self.raw
                    .reference_matching(&name, new_target, true, current, REF_LOG_MESSAGE)?;
            }
            Err(error) if error.code() == git2::ErrorCode::NotFound => {
                self.raw
                    .reference(&name, new_target, false, REF_LOG_MESSAGE)?;
            }
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }

    fn remove(
        &self,
        namespace: &Self::Namespace,
        type_name: &TypeName,
        object_id: &ObjectId,
    ) -> Result<(), Self::RemoveError> {
        let name = cob_ref_name(namespace, type_name, object_id)?;
        self.raw.find_reference(&name)?.delete()?;
        Ok(())
    }
}

fn namespace_from_ref(reference: &str) -> Result<PublicKey, GitCobStoreError> {
    let namespace = reference
        .split('/')
        .nth(NAMESPACE_COMPONENT_INDEX)
        .ok_or_else(|| GitCobStoreError::InvalidCobReference {
            reference: reference.to_string(),
        })?;
    PublicKey::from_str(namespace).map_err(|_| GitCobStoreError::InvalidCobReference {
        reference: reference.to_string(),
    })
}

fn cob_ref_name(
    namespace: &PublicKey,
    type_name: &TypeName,
    object_id: &ObjectId,
) -> Result<String, GitCobStoreError> {
    let candidate =
        format!("{COB_REF_PREFIX}/{namespace}/{COB_REF_MIDDLE}/{type_name}/{object_id}");
    Ok(RefString::try_from(candidate)?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use radicle_cob::object::Storage as _;
    use radicle_crypto::{KeyPair, Seed};

    fn init_repo(dir: &Path) -> git2::Repository {
        let repo = git2::Repository::init(dir).expect("init repo");
        let mut cfg = repo
            .config()
            .expect("config")
            .open_level(git2::ConfigLevel::Local)
            .expect("local");
        cfg.set_str("user.name", "Test").expect("name");
        cfg.set_str("user.email", "test@example.invalid")
            .expect("email");
        let tree_id = repo.treebuilder(None).expect("tb").write().expect("write");
        {
            let tree = repo.find_tree(tree_id).expect("tree");
            let sig = git2::Signature::now("Test", "test@example.invalid").expect("sig");
            let _oid = repo
                .commit(Some("refs/heads/main"), &sig, &sig, "init", &tree, &[])
                .expect("commit");
        }
        repo.set_head("refs/heads/main").expect("head");
        repo
    }

    #[test]
    fn open_uses_no_search_and_rejects_subdir_and_ancestor_symlinks() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo_dir = tmp.path().join("repo");
        init_repo(&repo_dir);
        let sub = repo_dir.join("nested");
        fs::create_dir_all(&sub).expect("mkdir");

        // NO_SEARCH prevents walking up to parent git repo.
        assert!(matches!(
            GitCobStore::open(&sub),
            Err(GitCobStoreError::Git(_))
        ));

        #[cfg(unix)]
        {
            let link_parent = tmp.path().join("link-parent");
            std::os::unix::fs::symlink(tmp.path(), &link_parent).expect("symlink");
            assert!(matches!(
                GitCobStore::open(&link_parent.join("repo")),
                Err(GitCobStoreError::SymlinkRepository { .. })
            ));
        }
    }

    #[cfg(unix)]
    #[test]
    fn load_signer_enforces_0600_and_rejects_symlinks() {
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = tempfile::tempdir().expect("tempdir");
        let ks_dir = tmp.path().join("keys");
        let seed = Seed::new([7u8; 32]);
        let _pk = Keystore::new(&ks_dir)
            .store(KeyPair::from_seed(seed), "test", None)
            .expect("store");
        assert!(load_signer(&ks_dir).is_ok());

        let secret = ks_dir.join("radicle");
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o644)).expect("chmod");
        assert!(matches!(
            load_signer(&ks_dir),
            Err(LoadSignerError::InsecureKeyPermissions { mode: 0o644, .. })
        ));

        fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).expect("chmod");
        assert!(load_signer(&ks_dir).is_ok());

        let link_ks = tmp.path().join("keys-link");
        std::os::unix::fs::symlink(&ks_dir, &link_ks).expect("symlink");
        assert!(matches!(
            load_signer(&link_ks),
            Err(LoadSignerError::SymlinkKeystore { .. })
        ));
    }

    #[test]
    fn objects_rejects_extra_namespace_segment_matching_glob() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo_dir = tmp.path().join("repo");
        let raw = init_repo(&repo_dir);
        let head = raw.head().expect("head").peel_to_commit().expect("c").id();
        let type_name = TypeName::from_str("xyz.onixresearch.cairn-change").expect("type");
        let object_id = ObjectId::from(Oid::from(head));
        let seed = Seed::new([9u8; 32]);
        let pk = PublicKey::from(KeyPair::from_seed(seed).pk);
        // Inject a malformed ref with extra segment between namespace and refs/cobs
        let forged = format!("refs/namespaces/{pk}/extra/refs/cobs/{type_name}/{object_id}");
        raw.reference(&forged, head, true, "forged").expect("ref");

        let store = GitCobStore::open(&repo_dir).expect("open");
        assert!(matches!(
            store.objects(&type_name, &object_id),
            Err(GitCobStoreError::InvalidCobReference { .. })
        ));
    }

    #[test]
    fn update_accepts_transitive_descendant_and_rejects_non_descendant_rollback() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo_dir = tmp.path().join("repo");
        let raw = init_repo(&repo_dir);
        let type_name = TypeName::from_str("xyz.onixresearch.cairn-change").expect("type");
        let seed = Seed::new([11u8; 32]);
        let pk = PublicKey::from(KeyPair::from_seed(seed).pk);

        let sig = git2::Signature::now("Test", "test@example.invalid").expect("sig");
        let tree_id = raw.treebuilder(None).expect("tb").write().expect("write");
        let (c0_oid, d1_oid, c2_oid, divergent_oid) = {
            let tree = raw.find_tree(tree_id).expect("tree");
            let c0_id = raw.commit(None, &sig, &sig, "C0", &tree, &[]).expect("c0");
            let c0 = raw.find_commit(c0_id).expect("find c0");
            let d1_id = raw
                .commit(None, &sig, &sig, "D1", &tree, &[&c0])
                .expect("d1");
            let d1 = raw.find_commit(d1_id).expect("find d1");
            let c2_id = raw
                .commit(None, &sig, &sig, "C2", &tree, &[&d1])
                .expect("c2");
            let div_id = raw
                .commit(None, &sig, &sig, "divergent", &tree, &[&c0])
                .expect("div");
            (
                Oid::from(c0_id),
                Oid::from(d1_id),
                Oid::from(c2_id),
                Oid::from(div_id),
            )
        };
        let object_id = ObjectId::from(c0_oid);
        let store = GitCobStore::open(&repo_dir).expect("open");

        // Initial creator ref at C0.
        store
            .update(&pk, &type_name, &object_id, &c0_oid)
            .expect("create C0");
        // Creator updates to C2 whose direct parent is D1 (which descends from C0).
        store
            .update(&pk, &type_name, &object_id, &c2_oid)
            .expect("transitive descendant C2 -> D1 -> C0 should succeed");
        // Rollback to ancestor D1 or C0 MUST still fail with ReferenceDrift.
        assert!(matches!(
            store.update(&pk, &type_name, &object_id, &d1_oid),
            Err(GitCobStoreError::ReferenceDrift { .. })
        ));
        assert!(matches!(
            store.update(&pk, &type_name, &object_id, &c0_oid),
            Err(GitCobStoreError::ReferenceDrift { .. })
        ));
        // Divergent non-descendant branch MUST still fail with ReferenceDrift.
        assert!(matches!(
            store.update(&pk, &type_name, &object_id, &divergent_oid),
            Err(GitCobStoreError::ReferenceDrift { .. })
        ));
    }
}
