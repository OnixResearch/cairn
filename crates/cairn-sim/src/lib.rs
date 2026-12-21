#![forbid(unsafe_code)]

//! Seeded deterministic simulation testing (DST) and cryptographic property-chaos
//! harness for Cairn.
//!
//! Provides four self-contained verification suites with canonical repro seed tokens
//! and explicit negative invariant oracles:
//! - [`lifecycle_dst`]: multi-agent concurrent change lifecycle, DAG acyclicity,
//!   blocked sync/archive rejection, crash/restart replay, and graph determinism.
//! - [`receipt_dst`]: cryptographic receipt forgery sweeps and canonical hash
//!   determinism across `cairn-gate-contract`, `cairn-advisory`, and `cairn-core`.
//! - [`cob_dst`]: real Git-backed Radicle COB multi-actor merge, `CobMutationLock`
//!   exclusivity/drop hygiene, duplicate rejection, and tamper fail-closed DST.
//! - [`workflow_contract`]: structural and live-CLI contract verification for
//!   `workflows/autonomous-hardening-loop.ncl`.

pub mod cob_dst;
pub mod error;
pub mod lifecycle_dst;
pub mod receipt_dst;
pub mod rng;
pub mod workflow_contract;
