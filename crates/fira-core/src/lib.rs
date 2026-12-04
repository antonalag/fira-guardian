//! # FIRA Guardian — CORE
//!
//! Platform-independent audit domain for FIRA Guardian, an independent,
//! evidence-based Release Readiness Auditor.
//!
//! This crate is platform-independent: it must not depend on `fira-policy`,
//! `fira-runtime`, `fira-adapters`, `fira-presentation`, or `fira-cli`, nor on
//! any host/OS capability. It owns the domain model, engines, and abstract
//! capability interfaces, and talks to the outside world only through those
//! interfaces. See `docs/contract/frozen-mvp-contract.md` (§1 layer ownership).

/// Frozen MVP Contract version this build targets.
///
/// Must equal the repository-root `CONTRACT_VERSION` file (asserted below).
pub const CONTRACT_VERSION: &str = "1.0-frozen+corr1-4";

/// Shared enums and id newtypes referenced across the domain model.
pub mod model;

/// AuditRequest (S1): invocation input.
pub mod request;

/// EpistemicState (S3).
pub mod epistemic;

/// Claim / Requirement / Invariant family (S6).
pub mod requirement;

/// Finding + FailureScenario + Confidence (S7).
pub mod finding;

/// Gate (S8).
pub mod gate;

/// CoverageStatement (S9).
pub mod coverage;

/// TechnicalAssessment + HumanDecision (S10).
pub mod assessment;

/// AuditReport (S11): the canonical machine report.
pub mod report;

/// EvidenceRef + SupportMapping (S4).
pub mod evidence;

/// ExecutionResult + VerificationMechanism (S5 / S12).
pub mod execution;

/// Abstract capability interfaces: RepositoryReader, CommandExecutor,
/// EvidenceCollector, AuditContextProvider.
///
/// CORE declares the trait shapes and calls only these four interfaces; it never
/// touches host FS or processes directly. The implementations (capability
/// enforcement, process execution, discovery, persistence) are RUNTIME/adapter
/// concerns, not CORE.
pub mod interfaces;

/// Validation-rule (VR) enforcement — the semantic / cross-reference portion of
/// VR1–VR13 (the structural rules live in the JSON Schemas under `schemas/`).
///
/// Every check is a pure computation over a parsed JSON value plus a small
/// `ValidationContext`; no host FS/process/network access.
pub mod validation;

/// Confidence rubric (CONF-1/CONF-2; E1/E5).
///
/// A pure function that derives a finding's confidence outcome from the
/// structured evidence model — never from the recorded `confidence` (CONF-1) —
/// plus the VR5 recompute-and-compare hook.
pub mod confidence;

/// Deterministic verdict engine (C10).
///
/// A pure function that computes the `TechnicalAssessment` from the structured
/// gates + findings — never from the recorded assessment (C10) — plus the VR7
/// recompute-and-compare hook.
pub mod verdict;

/// P1 system classification (§12): structural signals → `ProfileId` (or
/// `Undetermined`). Generic classification only — no `AuditProfile`/POLICY
/// reference. Profile resolution and the confirm-gate projection are POLICY.
pub mod classification;

/// Re-audit lifecycle reconciliation (§14): a pure CORE step that computes each
/// current finding's `lifecycle_status`/`regression` from the current round and
/// an optional prior report. Never changes verdict weight ([`verdict`]) and
/// performs no FS/process I/O (the prior report is handed in as data).
pub mod lifecycle;

/// Execution-grounded gate evaluation (§6/§7, Tests + Build slice): a pure CORE
/// step that derives the Tests/Build gate states from the raw `ExecutionResult`s
/// of project-declared mechanisms. Only canonical test/build mechanisms back a
/// gate; all other gates stay `UNKNOWN`. Never produces a static VERIFIED
/// (C6/VR11); fail-safe (C5). The verdict engine ([`verdict`]) is unchanged.
pub mod gate_eval;

/// Single-property semantic audit (one targeted property: the JournalStore
/// recovery-generation fencing invariant). A pure CORE classifier over gathered
/// evidence that honors the §3 facet ladder: a `VERIFIED` conclusion requires an
/// execution-based `OBSERVED` facet (C6/VR11), so a passing test mechanism alone
/// never verifies the property (the ceiling is `UNVERIFIED`). Not a generic
/// extraction framework.
pub mod property_audit;

/// Failure classification (S5 `classification`): a pure CORE function that maps
/// normalized, platform-neutral run facts gathered by the runtime to an S5
/// `(outcome, classification)` pair. No I/O and no captured output; conservative
/// (no fact yields `APP_LEVEL`; `INFRA_LEVEL` only for a FIRA-selected launcher
/// the operating system reported as not found or not executable).
pub mod failure_classification;

/// Report provenance (S11 `determinism_inputs_hash` / `created_at`): pure
/// canonicalization and hashing of the verdict-engine inputs (`fira-dih/1`).
/// No clock, FS, process or network access; the clock is read by the adapter.
pub mod provenance;

/// Finding admission, Part A (finding-synthesis-slice): pure CORE types and
/// lexical anchor parsing that decide whether a synthetic finding candidate
/// meets the minimum epistemic conditions for a future `Finding`. It builds no
/// `Finding`, assigns no confidence or severity, and performs no FS/process
/// I/O (the adapter supplies the only I/O fact, an anchor file's line count).
pub mod finding_admission;

#[cfg(test)]
mod contract_version_test {
    use super::CONTRACT_VERSION;

    #[test]
    fn matches_root_marker_and_frozen_value() {
        let root = include_str!("../../../CONTRACT_VERSION");
        assert_eq!(root.trim(), CONTRACT_VERSION);
        assert_eq!(CONTRACT_VERSION, "1.0-frozen+corr1-4");
    }
}
