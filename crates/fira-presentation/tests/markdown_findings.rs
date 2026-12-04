//! finding-synthesis-slice, Task 7 (R-27, D-7; F-6, F-10): the Markdown view
//! shows each finding's recorded fields and, only when present, the hypotheses
//! of `coverage.unanchored_hypotheses`, labelled as not findings.
//!
//! Every report here is a fixture built from the bundled example report. Real
//! Part A audits have no findings and no hypotheses (L-10).

use std::path::PathBuf;

use fira_core::finding::{FailureScenario, Finding};
use fira_core::model::{Confidence, FindingId, GateName, Maturity, ReleaseImpact, Severity};
use fira_core::report::AuditReport;
use fira_presentation::render_markdown;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .unwrap()
        .to_path_buf()
}

fn golden_report() -> AuditReport {
    let path = workspace_root().join("schemas/examples/valid/s11-audit-report.json");
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).expect("golden report deserializes into AuditReport")
}

/// The Markdown of the example report without findings, up to and including the
/// coverage counts. Pinned from the renderer as it was before Task 7.
const BEFORE_TASK7_UP_TO_COUNTS: &str = "# FIRA Guardian Audit Report — aud-0001\n\n\
- schema version: 1.0.0\n\
- created at: 2026-09-16T10:00:00Z\n\
- release target: v1.2.0\n\
- applied profile: library (v1.0.0)\n\n\
## System model summary\n\n\
Single-crate parsing library with an existing unit test suite.\n\n\
## Technical assessment\n\n\
- result: READY\n\
- human decision: NOT_APPLICABLE\n\n\
## Gates\n\n\
| Gate | Level | State |\n|------|-------|-------|\n\
| Tests | required | PASS |\n\n\
## Findings\n\n\
_No findings recorded._\n\n\
## Coverage\n\n\
- audited areas: 1\n\
- skipped areas: 0\n\
- blocked areas: 0\n\
- executed mechanisms: 1\n";

// --- Compatibility: no findings, no hypotheses (the production shape) ---------

/// A report without findings or hypotheses renders exactly as before Task 7.
#[test]
fn report_without_findings_or_hypotheses_renders_as_before() {
    let mut report = golden_report();
    report.findings.clear();
    assert!(report.coverage.unanchored_hypotheses.is_empty());
    let expected = format!(
        "{BEFORE_TASK7_UP_TO_COUNTS}\n### Known limitations\n\n- Only existing test mechanisms were executed.\n"
    );
    assert_eq!(render_markdown(&report), expected);
}

/// The same, with no known limitations: the end of Coverage is unchanged too.
#[test]
fn report_without_findings_hypotheses_or_limitations_renders_as_before() {
    let mut report = golden_report();
    report.findings.clear();
    report.coverage.known_limitations.clear();
    assert!(report.coverage.unanchored_hypotheses.is_empty());
    assert_eq!(render_markdown(&report), BEFORE_TASK7_UP_TO_COUNTS);
}

// --- Finding fields (R-27) -----------------------------------------------------

const FIRST_LINE: &str = "- **RR-001** (LOW): Parser rejection path exercised by tests\n";
const DETAIL_LINE: &str =
    "  - maturity: FINDING; confidence: HIGH; release impact: NON_BLOCKING; gates affected: Tests\n";

/// The `## Findings` section of `md`, up to (excluding) the blank line before
/// `## Coverage`.
fn findings_section(md: &str) -> &str {
    let start = md.find("## Findings\n").expect("findings section");
    let rest = &md[start..];
    let end = rest
        .find("\n## Coverage")
        .expect("coverage section follows");
    &rest[..end]
}

fn golden_finding() -> Finding {
    golden_report().findings[0].clone()
}

#[test]
fn finding_first_line_is_unchanged() {
    let md = render_markdown(&golden_report());
    assert!(md.contains(FIRST_LINE), "{md}");
    // The detail line directly follows the unchanged first line.
    assert!(md.contains(&format!("{FIRST_LINE}{DETAIL_LINE}")), "{md}");
}

#[test]
fn finding_detail_line_shows_recorded_fields() {
    let md = render_markdown(&golden_report());
    assert_eq!(
        findings_section(&md),
        format!("## Findings\n\n{FIRST_LINE}{DETAIL_LINE}")
    );
}

#[test]
fn failure_scenario_anchor_is_shown_only_when_present() {
    let mut report = golden_report();
    let mut with_scenario = golden_finding();
    with_scenario.id = FindingId("RR-002".to_string());
    with_scenario.failure_scenario = Some(FailureScenario {
        anchor: "src/worker.rs:40-52".to_string(),
        trigger: "trigger".to_string(),
        consequence: "consequence".to_string(),
    });
    report.findings.push(with_scenario);
    let md = render_markdown(&report);
    assert_eq!(
        findings_section(&md),
        format!(
            "## Findings\n\n{FIRST_LINE}{DETAIL_LINE}\
             - **RR-002** (LOW): Parser rejection path exercised by tests\n  \
             - maturity: FINDING; confidence: HIGH; release impact: NON_BLOCKING; gates affected: Tests; failure scenario anchor: src/worker.rs:40-52\n"
        )
    );
    assert_eq!(md.matches("failure scenario anchor:").count(), 1);
}

#[test]
fn detail_labels_cover_every_enum_value() {
    let mut report = golden_report();
    report.findings.clear();
    let cases = [
        (
            "RR-010",
            Severity::Critical,
            Maturity::Finding,
            Confidence::High,
            ReleaseImpact::Blocker,
            vec![GateName::Security, GateName::Build],
        ),
        (
            "RR-011",
            Severity::High,
            Maturity::Risk,
            Confidence::Medium,
            ReleaseImpact::Risk,
            vec![GateName::FailureRecovery],
        ),
        (
            "RR-012",
            Severity::Medium,
            Maturity::Finding,
            Confidence::Low,
            ReleaseImpact::NonBlocking,
            vec![
                GateName::PersistenceDurability,
                GateName::Concurrency,
                GateName::OperationalReadiness,
            ],
        ),
    ];
    for (id, severity, maturity, confidence, release_impact, gates) in cases.iter().cloned() {
        let mut f = golden_finding();
        f.id = FindingId(id.to_string());
        f.title = format!("Title {id}");
        f.severity = severity;
        f.maturity = maturity;
        f.confidence = confidence;
        f.release_impact = release_impact;
        f.gates_affected = gates;
        report.findings.push(f);
    }
    let md = render_markdown(&report);
    assert_eq!(
        findings_section(&md),
        "## Findings\n\n\
         - **RR-010** (CRITICAL): Title RR-010\n  \
         - maturity: FINDING; confidence: HIGH; release impact: BLOCKER; gates affected: Security, Build\n\
         - **RR-011** (HIGH): Title RR-011\n  \
         - maturity: RISK; confidence: MEDIUM; release impact: RISK; gates affected: FailureRecovery\n\
         - **RR-012** (MEDIUM): Title RR-012\n  \
         - maturity: FINDING; confidence: LOW; release impact: NON_BLOCKING; gates affected: PersistenceDurability, Concurrency, OperationalReadiness\n"
    );
}

#[test]
fn empty_gates_affected_renders_none() {
    let mut report = golden_report();
    report.findings[0].gates_affected.clear();
    let md = render_markdown(&report);
    assert!(
        md.contains(
            "  - maturity: FINDING; confidence: HIGH; release impact: NON_BLOCKING; gates affected: none\n"
        ),
        "{md}"
    );
}

// --- Hypotheses (R-27, D-13; F-6, F-10) ----------------------------------------

const HEADING: &str = "### Unanchored hypotheses (not findings)";

fn hypotheses() -> Vec<String> {
    vec![
        "[unanchored] Zeta *starred* _under_ `tick` | anchor=none | gates=FailureRecovery | evidence=E-1 | reasons=anchor-not-provided,failure-scenario-missing".to_string(),
        "[anchored-insufficient] Unbounded retry in worker | anchor=src/worker.rs:40-52 | gates=FailureRecovery | evidence=E-2 | reasons=no-valid-sufficient-mapping".to_string(),
        "[unanchored] Zeta *starred* _under_ `tick` | anchor=none | gates=FailureRecovery | evidence=E-1 | reasons=anchor-not-provided,failure-scenario-missing".to_string(),
        "  free text with  spaces  ".to_string(),
    ]
}

#[test]
fn hypotheses_subsection_present_with_literal_entries() {
    let mut report = golden_report();
    report.coverage.unanchored_hypotheses = hypotheses();
    let md = render_markdown(&report);
    let mut expected_tail = format!("\n{HEADING}\n\n");
    for entry in hypotheses() {
        expected_tail.push_str(&format!("- {entry}\n"));
    }
    // After the known limitations, at the end of Coverage; verbatim, in recorded
    // order, the duplicate kept, nothing escaped or trimmed.
    assert!(
        md.ends_with(&format!(
            "### Known limitations\n\n- Only existing test mechanisms were executed.\n{expected_tail}"
        )),
        "{md}"
    );
    assert_eq!(md.matches(HEADING).count(), 1);
}

#[test]
fn hypotheses_subsection_follows_the_counts_without_limitations() {
    let mut report = golden_report();
    report.findings.clear();
    report.coverage.known_limitations.clear();
    report.coverage.unanchored_hypotheses = vec!["only entry".to_string()];
    assert_eq!(
        render_markdown(&report),
        format!("{BEFORE_TASK7_UP_TO_COUNTS}\n{HEADING}\n\n- only entry\n")
    );
}

#[test]
fn hypotheses_subsection_absent_when_empty() {
    let report = golden_report();
    assert!(report.coverage.unanchored_hypotheses.is_empty());
    let md = render_markdown(&report);
    assert!(!md.contains("Unanchored hypotheses"), "{md}");
    assert!(!md.contains("not findings"), "{md}");
}

#[test]
fn hypotheses_are_not_rendered_as_findings() {
    let mut report = golden_report();
    report.findings.clear();
    report.coverage.unanchored_hypotheses = hypotheses();
    let md = render_markdown(&report);
    assert_eq!(
        findings_section(&md),
        "## Findings\n\n_No findings recorded._\n"
    );
    let coverage_start = md.find("## Coverage").unwrap();
    for entry in hypotheses() {
        let position = md.find(&entry).expect("entry rendered");
        assert!(position > coverage_start, "{entry}");
    }
}

// --- Read-only and no adjudication vocabulary ----------------------------------

#[test]
fn markdown_does_not_mutate_fixture_reports() {
    let mut report = golden_report();
    let mut second = golden_finding();
    second.id = FindingId("RR-002".to_string());
    second.failure_scenario = Some(FailureScenario {
        anchor: "src/a.rs:1".to_string(),
        trigger: "t".to_string(),
        consequence: "c".to_string(),
    });
    report.findings.push(second);
    report.coverage.unanchored_hypotheses = hypotheses();
    let before = report.clone();
    let _ = render_markdown(&report);
    assert_eq!(report, before);
}

/// VR9's whole-word criterion: ASCII-lowercase; a match counts only if bounded
/// by the start/end of the text or a byte that is not ASCII alphanumeric.
fn contains_word(haystack: &str, token: &str) -> bool {
    let hay = haystack.to_ascii_lowercase();
    let bytes = hay.as_bytes();
    let mut start = 0;
    while let Some(pos) = hay[start..].find(token) {
        let idx = start + pos;
        let before_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let after = idx + token.len();
        let after_ok = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = after;
    }
    false
}

#[test]
fn new_scaffolding_has_no_adjudication_words() {
    // Every recorded text is neutral, so a prohibited word could only come from
    // the renderer's own scaffolding, including the new labels and heading.
    let mut report = golden_report();
    report.system_model_summary = "neutral".to_string();
    report.coverage.known_limitations = vec!["neutral".to_string()];
    report.coverage.unanchored_hypotheses = vec!["neutral".to_string()];
    for g in &mut report.gates {
        g.rationale = "neutral".to_string();
    }
    let mut second = golden_finding();
    second.id = FindingId("RR-002".to_string());
    second.failure_scenario = Some(FailureScenario {
        anchor: "src/a.rs:1".to_string(),
        trigger: "neutral".to_string(),
        consequence: "neutral".to_string(),
    });
    report.findings.push(second);
    for f in &mut report.findings {
        f.title = "neutral".to_string();
        f.impact = "neutral".to_string();
        f.confidence_derivation = "neutral".to_string();
    }
    let md = render_markdown(&report);
    assert!(md.contains(HEADING));
    assert!(md.contains("failure scenario anchor:"));
    for word in ["correct", "safe"] {
        assert!(!contains_word(&md, word), "scaffolding contains `{word}`");
    }
}
