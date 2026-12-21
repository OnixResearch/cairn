//! Pure, deterministic advisory analysis modules for Cairn.
//!
//! These modules provide non-authoritative semantic, compatibility,
//! convergence, and reasoning-kernel analyses over core Cairn types.
//! Filesystem access, environment reads, process control, and presentation live
//! in shell crates. Octet checks modules under `verified/` with its
//! `verified_purity` lint.

pub mod verified;
pub use verified::assurance_targets;
pub use verified::assurance_targets::*;
pub use verified::concurrent_change_footprints;
pub use verified::concurrent_change_footprints::*;
pub use verified::convergence;
pub use verified::convergence::*;
pub use verified::governance_fabric;
pub use verified::refinement_typed_dependencies;
pub use verified::refinement_typed_dependencies::*;
pub use verified::requirement_consistency;
pub use verified::requirement_consistency::*;
pub use verified::revision_classification;
pub use verified::revision_classification::*;
pub use verified::scoped_claim_derivations;
pub use verified::scoped_claim_derivations::*;
pub use verified::support_maintenance;
pub use verified::support_maintenance::*;
pub use verified::typed_requirement_contracts;
pub use verified::typed_requirement_contracts::*;
