use thiserror::Error;

/// Structured invariant violation or simulation failure carrying a canonical repro token.
#[derive(Debug, Error)]
pub enum SimError {
    #[error("[{repro}] step {step}: dependency cycle admitted into active graph: {detail}")]
    CycleAdmitted {
        repro: String,
        step: usize,
        detail: String,
    },

    #[error("[{repro}] step {step}: premature archive admitted for `{change}`: {detail}")]
    PrematureArchiveAdmitted {
        repro: String,
        step: usize,
        change: String,
        detail: String,
    },

    #[error("[{repro}] step {step}: blocked sync admitted for `{change}`: {detail}")]
    BlockedSyncAdmitted {
        repro: String,
        step: usize,
        change: String,
        detail: String,
    },

    #[error("[{repro}] step {step}: invalid next-ready selection `{change}`: {detail}")]
    InvalidNextReady {
        repro: String,
        step: usize,
        change: String,
        detail: String,
    },

    #[error("[{repro}] determinism divergence for `{subject}`: expected `{expected}`, observed `{actual}`")]
    DeterminismDivergence {
        repro: String,
        subject: String,
        expected: String,
        actual: String,
    },

    #[error("[{repro}] forged `{target}` mutation `{mutation}` was unexpectedly accepted")]
    ForgeryAccepted {
        repro: String,
        target: &'static str,
        mutation: String,
    },

    #[error("[{repro}] valid `{target}` fixture was unexpectedly rejected: {detail}")]
    ValidFixtureRejected {
        repro: String,
        target: &'static str,
        detail: String,
    },

    #[error("[{repro}] COB lock invariant violated for `{change_id}`: {detail}")]
    CobLockViolation {
        repro: String,
        change_id: String,
        detail: String,
    },

    #[error("[{repro}] COB duplicate change `{change_id}` was unexpectedly accepted")]
    CobDuplicateAccepted { repro: String, change_id: String },

    #[error("[{repro}] COB tamper `{kind}` on `{change_id}` was unexpectedly accepted")]
    CobTamperAccepted {
        repro: String,
        change_id: String,
        kind: &'static str,
    },

    #[error("workflow contract violation ({rule}): {detail}")]
    WorkflowContractViolation { rule: &'static str, detail: String },

    #[error("negative invariant oracle failed to fire for `{oracle}`")]
    NegativeOracleDidNotFire { oracle: &'static str },

    #[error("simulation I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("simulation JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("simulation Git error: {0}")]
    Git(#[from] git2::Error),

    #[error("simulation COB error: {0}")]
    Cob(#[from] onix_cairn_radicle_cob::CobError),

    #[error("simulation COB store error: {0}")]
    CobStore(#[from] onix_radicle_cob_git_store::GitCobStoreError),

    #[error("simulation core COB error: {0}")]
    CoreCob(#[from] cairn_core::ChangeCobError),

    #[error("simulation keystore error: {0}")]
    Keystore(String),
}
