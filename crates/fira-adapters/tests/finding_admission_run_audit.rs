//! finding-synthesis-slice, Task 6: real `run_audit` runs with the production
//! (empty) candidate list (R-A, R-C; F-9). There is no injection point in
//! `run_audit`: injected candidates are tested on `synthesize_hypotheses` in
//! the adapter's unit tests, and the call order (admission before any write)
//! is checked by diff review (F-12).
//!
//! These runs show only that the wiring leaves a real report without findings
//! or hypotheses; they do not show that FIRA discovers defects.

use std::fs;
use std::path::{Path, PathBuf};

use fira_adapters::cli::{run_audit, AuditArgs, AuditOutput, Format, ProfileArg};
use fira_core::model::ExecutionOutcome;
use tempfile::tempdir;

fn cli_tool_args(project: PathBuf, workspace: &Path) -> AuditArgs {
    AuditArgs {
        project,
        release_target: "v1".to_string(),
        profile: Some(ProfileArg::CliTool),
        depth: None,
        assume_yes: true,
        format: Format::Both,
        output: None,
        workspace: Some(workspace.to_path_buf()),
    }
}

/// The report fields finding admission must leave as they are (R-A, F-9).
fn assert_no_admission_output(out: &AuditOutput) {
    let report = &out.report;
    assert!(
        report.findings.is_empty(),
        "findings: {:?}",
        report.findings
    );
    assert!(
        report.coverage.unanchored_hypotheses.is_empty(),
        "unanchored_hypotheses: {:?}",
        report.coverage.unanchored_hypotheses
    );
    for limitation in &report.coverage.known_limitations {
        let lower = limitation.to_ascii_lowercase();
        assert!(
            !lower.contains("admission") && !lower.contains("hypothes"),
            "admission added a known limitation: {limitation}"
        );
    }
    for gate in &report.gates {
        assert!(
            gate.supporting_findings.is_empty(),
            "{:?}: {:?}",
            gate.name,
            gate.supporting_findings
        );
    }
    assert!(report.technical_assessment.blocking_findings.is_empty());
    assert!(report.technical_assessment.risk_findings.is_empty());

    // The persisted canonical report carries the same empty field.
    let persisted = fs::read_to_string(Path::new(&out.canonical_location).join("report.json"))
        .expect("canonical report.json is persisted");
    let value: serde_json::Value = serde_json::from_str(&persisted).unwrap();
    assert_eq!(
        value["coverage"]["unanchored_hypotheses"],
        serde_json::json!([])
    );
    assert_eq!(value["findings"], serde_json::json!([]));
}

/// R-A: a real audit with the empty candidate list succeeds and adds nothing.
#[test]
fn real_audit_with_no_candidates_adds_no_findings_or_hypotheses() {
    let project = tempdir().unwrap();
    let workspace = tempdir().unwrap();
    let out = run_audit(cli_tool_args(
        project.path().to_path_buf(),
        workspace.path(),
    ))
    .expect("audit runs");
    assert_no_admission_output(&out);
}

/// R-C: a mechanism that ran and FAILED (UNCLASSIFIED: nothing attributes it)
/// still yields neither a hypothesis nor a finding (D-8).
#[test]
fn real_audit_with_a_failed_unclassified_mechanism_adds_no_findings_or_hypotheses() {
    let project = tempdir().unwrap();
    fs::write(
        project.path().join("Makefile"),
        "build:\n\ttrue\ntest:\n\ttrue\ncheck:\n\tfalse\n",
    )
    .unwrap();
    let workspace = tempdir().unwrap();
    let out = run_audit(cli_tool_args(
        project.path().to_path_buf(),
        workspace.path(),
    ))
    .expect("audit runs");

    assert!(
        out.report
            .coverage
            .executed_mechanisms
            .iter()
            .any(|m| m.outcome == ExecutionOutcome::Failed),
        "the fixture must contain a FAILED mechanism: {:?}",
        out.report.coverage.executed_mechanisms
    );
    assert_no_admission_output(&out);
}
