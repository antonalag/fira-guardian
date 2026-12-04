//! finding-synthesis-slice, Task 2: admission and its validations (R-1 to
//! R-11, R-7a, R-10a; F-1, F-8, F-8a), observed through the public API only.
//! Task 3: hypothesis grammar battery, `order_hypotheses` and
//! `problems_message` (R-12 to R-17, R-34, R-35; F-6, F-7).
//!
//! Every candidate here is synthetic. These tests show that the admission
//! framework classifies injected candidates as specified; they do not show
//! that FIRA discovers defects or produces findings (requirements §2).

use serde_json::{json, Value};

use fira_core::confidence::{recompute_confidence_outcome, ConfidenceOutcome};
use fira_core::evidence::SupportMapping;
use fira_core::finding::Finding;
use fira_core::finding_admission::{
    admit, anchor_status, order_hypotheses, problems_message, Admission, AnchorStatus,
    CandidateEvidence, EvidenceOrigin, FailureScenarioInput, FindingCandidate, InvalidCandidate,
};
use fira_core::model::{EvidenceType, GateName, IdRef, Sufficiency};
use fira_core::validation::{run_vrs, StaticValidationContext, Vr};

// --- Builders ----------------------------------------------------------------

/// Line count reported for every anchor file that "exists" in these tests.
const LINES: usize = 100;

fn evidence(ref_id: &str, valid: bool) -> CandidateEvidence {
    CandidateEvidence {
        ref_id: IdRef(ref_id.to_string()),
        evidence_type: EvidenceType::Code,
        locator: "src/lib.rs:1".to_string(),
        valid,
        origin: EvidenceOrigin::AuditorInspection,
    }
}

fn mapping(refs: &[&str], sufficiency: Sufficiency) -> SupportMapping {
    SupportMapping {
        claim: "claim text".to_string(),
        evidence_refs: refs.iter().map(|r| IdRef(r.to_string())).collect(),
        relevant_span: "span".to_string(),
        sufficiency,
        unverified_remainder: match sufficiency {
            Sufficiency::Sufficient => None,
            Sufficiency::Insufficient => Some("remainder".to_string()),
        },
    }
}

fn scenario(anchor: Option<&str>) -> FailureScenarioInput {
    FailureScenarioInput {
        anchor: anchor.map(str::to_string),
        trigger: "trigger text".to_string(),
        consequence: "consequence text".to_string(),
    }
}

/// A non-failure-class candidate that is admissible with a resolved main
/// anchor: one SUFFICIENT mapping over valid evidence `E-1`.
fn admissible_base() -> FindingCandidate {
    FindingCandidate {
        title: "Unbounded retry in worker".to_string(),
        category: "input-validation".to_string(),
        gates_affected: vec![GateName::Tests],
        anchor: Some("src/lib.rs:1".to_string()),
        evidence: vec![evidence("E-1", true)],
        mappings: vec![mapping(&["E-1"], Sufficiency::Sufficient)],
        failure_scenario: None,
    }
}

/// A failure-class candidate (FailureRecovery gate) that is admissible with
/// both anchors resolved.
fn failure_class_base() -> FindingCandidate {
    FindingCandidate {
        gates_affected: vec![GateName::FailureRecovery],
        failure_scenario: Some(scenario(Some("src/worker.rs:4"))),
        ..admissible_base()
    }
}

/// Admit with explicitly supplied statuses (used for the binding tests, where
/// a status deliberately belongs to another text).
fn admit_with(
    candidate: FindingCandidate,
    main: AnchorStatus,
    scenario: AnchorStatus,
) -> Result<Admission, InvalidCandidate> {
    admit(candidate, &main, &scenario)
}

/// Admit with statuses computed, as the adapter does, from the candidate's
/// own anchor texts and the given line counts (`None`: the reader failed).
fn admit_lines(
    candidate: FindingCandidate,
    main_lines: Option<usize>,
    scenario_lines: Option<usize>,
) -> Result<Admission, InvalidCandidate> {
    let main = anchor_status(candidate.anchor.as_deref(), main_lines);
    let scenario_text = candidate
        .failure_scenario
        .as_ref()
        .and_then(|scenario| scenario.anchor.as_deref());
    let scenario = anchor_status(scenario_text, scenario_lines);
    admit(candidate, &main, &scenario)
}

/// Both anchor files exist with `LINES` lines.
fn admit_resolved(candidate: FindingCandidate) -> Result<Admission, InvalidCandidate> {
    admit_lines(candidate, Some(LINES), Some(LINES))
}

/// The main anchor's file cannot be read.
fn admit_main_unresolved(candidate: FindingCandidate) -> Result<Admission, InvalidCandidate> {
    admit_lines(candidate, None, Some(LINES))
}

/// The failure-scenario anchor's file cannot be read.
fn admit_scenario_unresolved(candidate: FindingCandidate) -> Result<Admission, InvalidCandidate> {
    admit_lines(candidate, Some(LINES), None)
}

fn hypothesis(result: Result<Admission, InvalidCandidate>) -> String {
    match result {
        Ok(Admission::Hypothesis(line)) => line,
        other => panic!("expected a hypothesis, got {other:?}"),
    }
}

fn admissible_title(result: Result<Admission, InvalidCandidate>) -> String {
    match result {
        Ok(Admission::Admissible(candidate)) => candidate.title().to_string(),
        other => panic!("expected an admissible candidate, got {other:?}"),
    }
}

fn rejected(result: Result<Admission, InvalidCandidate>) -> InvalidCandidate {
    match result {
        Err(invalid) => invalid,
        other => panic!("expected a rejection, got {other:?}"),
    }
}

fn reasons_of(line: &str) -> &str {
    line.rsplit_once(" | reasons=")
        .map(|(_, reasons)| reasons)
        .expect("entry has a reasons field")
}

// --- Three outcomes (F-1) ----------------------------------------------------

#[test]
fn valid_candidate_meeting_r2_is_admissible() {
    assert_eq!(
        admissible_title(admit_resolved(admissible_base())),
        "Unbounded retry in worker"
    );
    assert_eq!(
        admissible_title(admit_resolved(failure_class_base())),
        "Unbounded retry in worker"
    );
}

#[test]
fn valid_candidate_not_meeting_r2_is_a_hypothesis_with_all_reasons() {
    let candidate = FindingCandidate {
        anchor: None,
        mappings: vec![],
        failure_scenario: None,
        ..failure_class_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_eq!(
        reasons_of(&line),
        "anchor-not-provided,failure-scenario-missing,no-valid-sufficient-mapping"
    );
}

#[test]
fn candidate_meeting_r2_but_failing_r10_is_rejected() {
    // Would be admissible, but `safe` in the category fails R-10.3.
    let candidate = FindingCandidate {
        category: "safe handling".to_string(),
        ..admissible_base()
    };
    let invalid = rejected(admit_resolved(candidate));
    assert_eq!(invalid.code(), "prohibited-language");
    assert_eq!(invalid.title(), Some("Unbounded retry in worker"));
}

// --- One row per reason (R-14) ----------------------------------------------

#[test]
fn reason_anchor_not_provided() {
    let candidate = FindingCandidate {
        anchor: None,
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_eq!(
        line,
        "[unanchored] Unbounded retry in worker | anchor=none | gates=Tests | evidence=E-1 | reasons=anchor-not-provided"
    );
}

#[test]
fn reason_anchor_malformed() {
    let candidate = FindingCandidate {
        anchor: Some("/abs.rs:1".to_string()),
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_eq!(
        line,
        "[unanchored] Unbounded retry in worker | anchor=/abs.rs:1 | gates=Tests | evidence=E-1 | reasons=anchor-malformed"
    );
}

#[test]
fn reason_anchor_unresolved() {
    let line = hypothesis(admit_main_unresolved(admissible_base()));
    assert_eq!(
        line,
        "[unanchored] Unbounded retry in worker | anchor=src/lib.rs:1 | gates=Tests | evidence=E-1 | reasons=anchor-unresolved"
    );
}

#[test]
fn reason_failure_scenario_missing() {
    let candidate = FindingCandidate {
        failure_scenario: None,
        ..failure_class_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_eq!(
        line,
        "[unanchored] Unbounded retry in worker | anchor=src/lib.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-missing"
    );
}

#[test]
fn reason_failure_scenario_anchor_unresolved() {
    let line = hypothesis(admit_scenario_unresolved(failure_class_base()));
    assert_eq!(
        line,
        "[unanchored] Unbounded retry in worker | anchor=src/lib.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-anchor-unresolved"
    );
}

#[test]
fn reason_no_valid_sufficient_mapping() {
    let candidate = FindingCandidate {
        mappings: vec![mapping(&["E-1"], Sufficiency::Insufficient)],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_eq!(
        line,
        "[anchored-insufficient] Unbounded retry in worker | anchor=src/lib.rs:1 | gates=Tests | evidence=E-1 | reasons=no-valid-sufficient-mapping"
    );
}

#[test]
fn failure_scenario_missing_causes() {
    let cases: Vec<FailureScenarioInput> = vec![
        FailureScenarioInput {
            trigger: String::new(),
            ..scenario(Some("src/worker.rs:4"))
        },
        FailureScenarioInput {
            consequence: String::new(),
            ..scenario(Some("src/worker.rs:4"))
        },
        scenario(None),
        scenario(Some("../x.rs:1")),
    ];
    for input in cases {
        let candidate = FindingCandidate {
            failure_scenario: Some(input),
            ..failure_class_base()
        };
        let line = hypothesis(admit_resolved(candidate));
        assert_eq!(reasons_of(&line), "failure-scenario-missing", "{line}");
    }
}

#[test]
fn whitespace_only_trigger_or_consequence_counts_as_present() {
    // R-2 c says "no vacíos": only an empty text is missing (`is_empty`).
    for blank in ["   ", " \t "] {
        let with_trigger = FindingCandidate {
            failure_scenario: Some(FailureScenarioInput {
                trigger: blank.to_string(),
                ..scenario(Some("src/worker.rs:4"))
            }),
            ..failure_class_base()
        };
        admissible_title(admit_resolved(with_trigger));

        let with_consequence = FindingCandidate {
            failure_scenario: Some(FailureScenarioInput {
                consequence: blank.to_string(),
                ..scenario(Some("src/worker.rs:4"))
            }),
            ..failure_class_base()
        };
        admissible_title(admit_resolved(with_consequence));
    }
}

#[test]
fn failure_scenario_texts_missing_and_anchor_unresolved_are_both_listed() {
    let candidate = FindingCandidate {
        failure_scenario: Some(FailureScenarioInput {
            trigger: String::new(),
            ..scenario(Some("src/worker.rs:4"))
        }),
        ..failure_class_base()
    };
    let line = hypothesis(admit_scenario_unresolved(candidate));
    assert_eq!(
        reasons_of(&line),
        "failure-scenario-missing,failure-scenario-anchor-unresolved"
    );
}

#[test]
fn non_failure_class_ignores_the_failure_scenario() {
    let candidate = FindingCandidate {
        failure_scenario: Some(FailureScenarioInput {
            trigger: String::new(),
            ..scenario(None)
        }),
        ..admissible_base()
    };
    admissible_title(admit_resolved(candidate));
}

// --- Binding of an anchor status to its source text --------------------------

/// A status computed (and resolved) for a text other than the candidate's.
fn resolved_for(text: &str) -> AnchorStatus {
    anchor_status(Some(text), Some(LINES))
}

#[test]
fn main_status_for_another_text_never_admits() {
    // (candidate main anchor, status, expected reasons)
    let cases: Vec<(Option<&str>, AnchorStatus, &str)> = vec![
        (None, resolved_for("src/main.rs:1"), "anchor-not-provided"),
        // The literal case from the review: a resolved status for another
        // text cannot make an escaping anchor admissible.
        (
            Some("../outside.rs:1"),
            resolved_for("src/main.rs:1"),
            "anchor-malformed",
        ),
        (
            Some("src/other.rs:1"),
            resolved_for("src/main.rs:1"),
            "anchor-unresolved",
        ),
        // Byte-exact comparison: no trimming or normalization.
        (
            Some("src/main.rs:1"),
            resolved_for("src/main.rs:1 "),
            "anchor-unresolved",
        ),
        // A status for "no anchor" does not fit a candidate that has one.
        (
            Some("src/main.rs:1"),
            anchor_status(None, None),
            "anchor-unresolved",
        ),
    ];
    for (text, status, expected) in cases {
        let candidate = FindingCandidate {
            anchor: text.map(str::to_string),
            ..admissible_base()
        };
        let line = hypothesis(admit_with(candidate, status, anchor_status(None, None)));
        assert_eq!(reasons_of(&line), expected, "{line}");
        assert!(line.starts_with("[unanchored] "), "{line}");
    }
}

#[test]
fn main_status_for_the_same_text_is_used_as_is() {
    let candidate = FindingCandidate {
        anchor: Some("src/main.rs:1".to_string()),
        ..admissible_base()
    };
    let status = resolved_for("src/main.rs:1");
    admissible_title(admit_with(candidate, status, anchor_status(None, None)));
}

#[test]
fn scenario_status_for_another_text_never_admits() {
    // (candidate scenario anchor, status, expected reasons)
    let cases: Vec<(Option<&str>, AnchorStatus, &str)> = vec![
        (
            None,
            resolved_for("src/worker.rs:4"),
            "failure-scenario-missing",
        ),
        (
            Some("../outside.rs:1"),
            resolved_for("src/worker.rs:4"),
            "failure-scenario-missing",
        ),
        (
            Some("src/other.rs:4"),
            resolved_for("src/worker.rs:4"),
            "failure-scenario-anchor-unresolved",
        ),
    ];
    for (text, status, expected) in cases {
        let candidate = FindingCandidate {
            failure_scenario: Some(scenario(text)),
            ..failure_class_base()
        };
        let main = resolved_for("src/lib.rs:1");
        let line = hypothesis(admit_with(candidate, main, status));
        assert_eq!(reasons_of(&line), expected, "{line}");
    }

    let candidate = failure_class_base();
    let main = resolved_for("src/lib.rs:1");
    let scenario_status = resolved_for("src/worker.rs:4");
    admissible_title(admit_with(candidate, main, scenario_status));
}

#[test]
fn swapped_statuses_are_not_trusted() {
    let candidate = FindingCandidate {
        anchor: Some("src/a.rs:1".to_string()),
        failure_scenario: Some(scenario(Some("src/b.rs:2"))),
        ..failure_class_base()
    };
    let line = hypothesis(admit_with(
        candidate,
        resolved_for("src/b.rs:2"),
        resolved_for("src/a.rs:1"),
    ));
    assert_eq!(
        reasons_of(&line),
        "anchor-unresolved,failure-scenario-anchor-unresolved"
    );
}

#[test]
fn scenario_status_is_ignored_when_the_scenario_is_not_evaluated() {
    // Not failure-class: the scenario (and its status) play no part.
    let candidate = FindingCandidate {
        failure_scenario: Some(scenario(Some("src/worker.rs:4"))),
        ..admissible_base()
    };
    let main = resolved_for("src/lib.rs:1");
    admissible_title(admit_with(candidate, main, resolved_for("src/other.rs:9")));

    // Failure-class without a scenario: missing, whatever status is passed.
    let candidate = FindingCandidate {
        failure_scenario: None,
        ..failure_class_base()
    };
    let main = resolved_for("src/lib.rs:1");
    let line = hypothesis(admit_with(candidate, main, resolved_for("src/worker.rs:4")));
    assert_eq!(reasons_of(&line), "failure-scenario-missing");
}

// --- Valid mappings (R-2 b) --------------------------------------------------

#[test]
fn mapping_must_be_sufficient_non_empty_existing_and_valid() {
    let cases: Vec<(&str, Vec<CandidateEvidence>, Vec<SupportMapping>)> = vec![
        ("no mappings", vec![evidence("E-1", true)], vec![]),
        (
            "insufficient",
            vec![evidence("E-1", true)],
            vec![mapping(&["E-1"], Sufficiency::Insufficient)],
        ),
        (
            "empty refs",
            vec![evidence("E-1", true)],
            vec![mapping(&[], Sufficiency::Sufficient)],
        ),
        (
            "unknown ref",
            vec![evidence("E-1", true)],
            vec![mapping(&["E-9"], Sufficiency::Sufficient)],
        ),
        (
            "invalid evidence",
            vec![evidence("E-1", false)],
            vec![mapping(&["E-1"], Sufficiency::Sufficient)],
        ),
        (
            "one ref invalid",
            vec![evidence("E-1", true), evidence("E-2", false)],
            vec![mapping(&["E-1", "E-2"], Sufficiency::Sufficient)],
        ),
    ];
    for (label, evidence, mappings) in cases {
        let candidate = FindingCandidate {
            evidence,
            mappings,
            ..admissible_base()
        };
        let line = hypothesis(admit_resolved(candidate));
        assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping", "{label}");
    }
}

#[test]
fn one_valid_sufficient_mapping_is_enough() {
    let candidate = FindingCandidate {
        evidence: vec![evidence("E-1", true), evidence("E-2", false)],
        mappings: vec![
            mapping(&["E-2"], Sufficiency::Sufficient),
            mapping(&["E-1"], Sufficiency::Insufficient),
            mapping(&["E-1"], Sufficiency::Sufficient),
        ],
        ..admissible_base()
    };
    admissible_title(admit_resolved(candidate));
}

#[test]
fn duplicate_ref_id_with_an_invalid_item_is_not_valid_in_either_order() {
    for evidence_items in [
        vec![evidence("E-1", true), evidence("E-1", false)],
        vec![evidence("E-1", false), evidence("E-1", true)],
    ] {
        let candidate = FindingCandidate {
            evidence: evidence_items,
            ..admissible_base()
        };
        let line = hypothesis(admit_resolved(candidate));
        assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping", "{line}");
    }
}

#[test]
fn duplicate_ref_id_with_all_items_valid_is_valid() {
    let candidate = FindingCandidate {
        evidence: vec![evidence("E-1", true), evidence("E-1", true)],
        ..admissible_base()
    };
    admissible_title(admit_resolved(candidate));
}

#[test]
fn invalid_duplicate_of_one_ref_in_a_multi_ref_mapping_is_not_valid() {
    let candidate = FindingCandidate {
        evidence: vec![
            evidence("E-1", true),
            evidence("E-2", true),
            evidence("E-2", false),
        ],
        mappings: vec![mapping(&["E-1", "E-2"], Sufficiency::Sufficient)],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping", "{line}");
}

#[test]
fn mapping_evidence_refs_are_neither_checked_nor_interpolated() {
    // R-10.4 covers the `ref_id`s of `evidence`, which are interpolated; the
    // `evidence_refs` of a mapping are not. A `|` or control character there is
    // not a rejection: the ref simply matches no evidence.
    for odd in ["E|1", "E\n1"] {
        let candidate = FindingCandidate {
            mappings: vec![mapping(&[odd], Sufficiency::Sufficient)],
            ..admissible_base()
        };
        let line = hypothesis(admit_resolved(candidate));
        assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping", "{line}");
        assert!(line.contains(" | evidence=E-1 | "), "{line}");
        assert!(!line.contains(odd), "{line}");
    }
}

// --- Combinations and prefix precedence (R-13) -------------------------------

#[test]
fn every_reason_at_once_in_fixed_order() {
    let candidate = FindingCandidate {
        anchor: Some("src/lib.rs:1".to_string()),
        mappings: vec![],
        failure_scenario: Some(FailureScenarioInput {
            consequence: String::new(),
            ..scenario(Some("src/worker.rs:4"))
        }),
        ..failure_class_base()
    };
    let line = hypothesis(admit_lines(candidate, None, None));
    assert_eq!(
        reasons_of(&line),
        "anchor-unresolved,failure-scenario-missing,failure-scenario-anchor-unresolved,no-valid-sufficient-mapping"
    );
    assert!(line.starts_with("[unanchored] "), "{line}");
}

#[test]
fn any_anchoring_reason_selects_unanchored_prefix() {
    let insufficient = || vec![mapping(&["E-1"], Sufficiency::Insufficient)];
    // (candidate, main line count, scenario line count)
    let cases: Vec<(FindingCandidate, Option<usize>, Option<usize>)> = vec![
        (
            FindingCandidate {
                anchor: None,
                mappings: insufficient(),
                ..admissible_base()
            },
            Some(LINES),
            Some(LINES),
        ),
        (
            FindingCandidate {
                anchor: Some("/abs.rs:1".to_string()),
                mappings: insufficient(),
                ..admissible_base()
            },
            Some(LINES),
            Some(LINES),
        ),
        (
            FindingCandidate {
                mappings: insufficient(),
                ..admissible_base()
            },
            None,
            Some(LINES),
        ),
        (
            FindingCandidate {
                mappings: insufficient(),
                failure_scenario: None,
                ..failure_class_base()
            },
            Some(LINES),
            Some(LINES),
        ),
        (
            FindingCandidate {
                mappings: insufficient(),
                ..failure_class_base()
            },
            Some(LINES),
            None,
        ),
    ];
    for (candidate, main_lines, scenario_lines) in cases {
        let line = hypothesis(admit_lines(candidate, main_lines, scenario_lines));
        assert!(line.starts_with("[unanchored] "), "{line}");
        assert!(
            reasons_of(&line).ends_with(",no-valid-sufficient-mapping"),
            "{line}"
        );
    }
}

#[test]
fn only_the_mapping_reason_selects_anchored_insufficient_prefix() {
    let candidate = FindingCandidate {
        mappings: vec![],
        ..failure_class_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(line.starts_with("[anchored-insufficient] "), "{line}");
    assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping");
}

#[test]
fn design_examples_are_reproduced() {
    // design.md §4, both illustrative entries.
    let unanchored = FindingCandidate {
        title: "Retry loop without bound".to_string(),
        anchor: None,
        failure_scenario: None,
        ..failure_class_base()
    };
    assert_eq!(
        hypothesis(admit_resolved(unanchored)),
        "[unanchored] Retry loop without bound | anchor=none | gates=FailureRecovery | evidence=E-1 | reasons=anchor-not-provided,failure-scenario-missing"
    );

    let anchored = FindingCandidate {
        anchor: Some("src/worker.rs:40-52".to_string()),
        evidence: vec![evidence("E-2", true)],
        mappings: vec![mapping(&["E-2"], Sufficiency::Insufficient)],
        ..failure_class_base()
    };
    assert_eq!(
        hypothesis(admit_resolved(anchored)),
        "[anchored-insufficient] Unbounded retry in worker | anchor=src/worker.rs:40-52 | gates=FailureRecovery | evidence=E-2 | reasons=no-valid-sufficient-mapping"
    );
}

#[test]
fn gate_and_evidence_lists_are_byte_ordered_deduplicated_or_none() {
    let candidate = FindingCandidate {
        anchor: None,
        gates_affected: vec![GateName::Tests, GateName::Build, GateName::Tests],
        evidence: vec![
            evidence("E-2", true),
            evidence("E-10", true),
            evidence("E-2", true),
        ],
        mappings: vec![],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(
        line.contains(" | gates=Build,Tests | evidence=E-10,E-2 | "),
        "{line}"
    );

    let empty = FindingCandidate {
        anchor: None,
        gates_affected: vec![],
        evidence: vec![],
        mappings: vec![],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(empty));
    assert!(line.contains(" | gates=none | evidence=none | "), "{line}");
}

#[test]
fn known_format_ambiguities_are_pinned() {
    // Accepted limitations (D-15 is not widened); pinned so a change is seen.
    // 1. A `ref_id` equal to `none` renders like an empty evidence list.
    let candidate = FindingCandidate {
        anchor: None,
        evidence: vec![evidence("none", true)],
        mappings: vec![],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(line.contains(" | evidence=none | "), "{line}");

    // 2. A main anchor text equal to `none` renders like an absent anchor;
    //    only the reasons tell them apart.
    let candidate = FindingCandidate {
        anchor: Some("none".to_string()),
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(line.contains(" | anchor=none | "), "{line}");
    assert_eq!(reasons_of(&line), "anchor-malformed");

    // 3. A title may begin with a prefix token, after the real prefix.
    let candidate = FindingCandidate {
        title: "[anchored-insufficient] x".to_string(),
        anchor: None,
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(
        line.starts_with("[unanchored] [anchored-insufficient] x | "),
        "{line}"
    );
}

#[test]
fn gate_names_use_their_serialized_form() {
    let all = [
        GateName::Build,
        GateName::Tests,
        GateName::Requirements,
        GateName::Correctness,
        GateName::FailureRecovery,
        GateName::PersistenceDurability,
        GateName::Concurrency,
        GateName::Security,
        GateName::Observability,
        GateName::Documentation,
        GateName::OperationalReadiness,
    ];
    for gate in all {
        let serialized = serde_json::to_value(gate).unwrap();
        let candidate = FindingCandidate {
            gates_affected: vec![gate],
            mappings: vec![],
            failure_scenario: Some(scenario(Some("src/worker.rs:4"))),
            ..admissible_base()
        };
        let line = hypothesis(admit_resolved(candidate));
        let expected = format!(" | gates={} | ", serialized.as_str().unwrap());
        assert!(line.contains(&expected), "{line}");
    }
}

// --- Confidence plays no part (R-3) ------------------------------------------

#[test]
fn candidate_compatible_with_low_confidence_is_not_excluded() {
    // Inspection-only evidence: the rubric would never reach HIGH for such a
    // finding (no OBSERVED facet), yet admission does not look at confidence.
    let candidate = admissible_base();
    admissible_title(admit_resolved(candidate));
    let outcome = recompute_confidence_outcome(&finding_for(
        "input-validation",
        &["Tests"],
        &[mapping(&["E-1"], Sufficiency::Sufficient)],
        json!(["IMPLEMENTED"]),
    ));
    assert_eq!(outcome, ConfidenceOutcome::PublishableNonHigh);
}

// --- Parity with the rubric's SUFFICIENT predicate ---------------------------

/// A `Finding` built only inside this test to call the rubric. Production
/// code never builds a `Finding` from a candidate.
fn finding_for(
    category: &str,
    gates: &[&str],
    mappings: &[SupportMapping],
    facets: Value,
) -> Finding {
    serde_json::from_value(json!({
        "id": "RR-001",
        "maturity": "FINDING",
        "title": "t",
        "severity": "LOW",
        "confidence": "LOW",
        "confidence_derivation": "d",
        "category": category,
        "requirement_source": "declared_claim",
        "gates_affected": gates,
        "epistemic_state": { "facets": facets, "conclusion": "UNVERIFIED" },
        "support_mappings": mappings,
        "impact": "i",
        "release_impact": "NON_BLOCKING",
        "recommended_remediation": "r",
        "verification_criteria": "v",
        "lifecycle_status": "OPEN",
        "regression": false
    }))
    .expect("synthetic finding deserializes")
}

fn admission_accepts_mappings(
    evidence: Vec<CandidateEvidence>,
    mappings: Vec<SupportMapping>,
) -> bool {
    let candidate = FindingCandidate {
        evidence,
        mappings,
        ..admissible_base()
    };
    match admit_resolved(candidate) {
        Ok(Admission::Admissible(_)) => true,
        Ok(Admission::Hypothesis(line)) => {
            assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping");
            false
        }
        Err(invalid) => panic!("unexpected rejection {}", invalid.code()),
    }
}

fn rubric_publishable(mappings: &[SupportMapping]) -> bool {
    let finding = finding_for(
        "input-validation",
        &["Tests"],
        mappings,
        json!(["IMPLEMENTED"]),
    );
    recompute_confidence_outcome(&finding) != ConfidenceOutcome::NotPublishable
}

#[test]
fn sufficient_predicate_matches_rubric_when_all_refs_exist_and_are_valid() {
    let valid = || vec![evidence("E-1", true), evidence("E-2", true)];
    let cases: Vec<Vec<SupportMapping>> = vec![
        vec![],
        vec![mapping(&["E-1"], Sufficiency::Sufficient)],
        vec![mapping(&["E-1"], Sufficiency::Insufficient)],
        vec![
            mapping(&["E-1"], Sufficiency::Insufficient),
            mapping(&["E-2"], Sufficiency::Sufficient),
        ],
        vec![
            mapping(&["E-1"], Sufficiency::Insufficient),
            mapping(&["E-1", "E-2"], Sufficiency::Insufficient),
        ],
        vec![mapping(&["E-1", "E-2"], Sufficiency::Sufficient)],
    ];
    for mappings in cases {
        let rubric = rubric_publishable(&mappings);
        let admission = admission_accepts_mappings(valid(), mappings.clone());
        assert_eq!(admission, rubric, "{mappings:?}");
    }
}

#[test]
fn admission_predicate_implies_rubric_publishable() {
    let cases: Vec<(Vec<CandidateEvidence>, Vec<SupportMapping>)> = vec![
        (
            vec![evidence("E-1", true)],
            vec![mapping(&["E-1"], Sufficiency::Sufficient)],
        ),
        (
            vec![evidence("E-1", false)],
            vec![mapping(&["E-1"], Sufficiency::Sufficient)],
        ),
        (
            vec![evidence("E-1", true)],
            vec![mapping(&["E-9"], Sufficiency::Sufficient)],
        ),
        (
            vec![evidence("E-1", true)],
            vec![mapping(&[], Sufficiency::Sufficient)],
        ),
        (
            vec![evidence("E-1", true), evidence("E-2", false)],
            vec![
                mapping(&["E-2"], Sufficiency::Sufficient),
                mapping(&["E-1"], Sufficiency::Sufficient),
            ],
        ),
        (vec![], vec![mapping(&["E-1"], Sufficiency::Insufficient)]),
        (
            vec![evidence("E-1", true), evidence("E-1", false)],
            vec![mapping(&["E-1"], Sufficiency::Sufficient)],
        ),
    ];
    for (evidence, mappings) in cases {
        let rubric = rubric_publishable(&mappings);
        let admission = admission_accepts_mappings(evidence, mappings.clone());
        assert!(!admission || rubric, "{mappings:?}");
    }
}

// --- Parity of the failure class with VR2 (black box) ------------------------

fn vr2_flags(category: &str, gates: &[&str]) -> bool {
    // A finding with no failure_scenario: VR2 fires iff it is failure-class.
    let report = json!({
        "findings": [{ "title": "t", "category": category, "gates_affected": gates }]
    });
    run_vrs(&report, &StaticValidationContext::default())
        .iter()
        .any(|v| v.vr == Vr::Vr2 && v.locator == "findings[0]")
}

fn admission_sees_failure_class(category: &str, gates: Vec<GateName>) -> bool {
    let candidate = FindingCandidate {
        category: category.to_string(),
        gates_affected: gates,
        failure_scenario: None,
        ..admissible_base()
    };
    match admit_resolved(candidate) {
        Ok(Admission::Admissible(_)) => false,
        Ok(Admission::Hypothesis(line)) => {
            assert_eq!(reasons_of(&line), "failure-scenario-missing");
            true
        }
        Err(invalid) => panic!("unexpected rejection {}", invalid.code()),
    }
}

#[test]
fn failure_class_matches_vr2() {
    let categories = [
        "concurrency",
        "Concurrency",
        "DURABILITY issue",
        "crash-recovery",
        "recoverydata",
        "concurrent access",
        "durable",
        "recover",
        "input-validation",
        "",
        "ＲＥＣＯＶＥＲＹ", // full-width: not an ASCII match
    ];
    let gate_sets: Vec<Vec<GateName>> = vec![
        vec![],
        vec![GateName::Tests],
        vec![GateName::Concurrency],
        vec![GateName::PersistenceDurability],
        vec![GateName::FailureRecovery],
        vec![GateName::Build, GateName::Security, GateName::Correctness],
        vec![GateName::Tests, GateName::FailureRecovery],
    ];
    for category in categories {
        for gates in &gate_sets {
            let names: Vec<String> = gates
                .iter()
                .map(|g| {
                    serde_json::to_value(g)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string()
                })
                .collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            assert_eq!(
                admission_sees_failure_class(category, gates.clone()),
                vr2_flags(category, &names),
                "category {category:?}, gates {names:?}"
            );
        }
    }
}

// --- R-10 validation matrix (F-8) --------------------------------------------

const PROHIBITED_SAMPLES: [&str; 4] = ["correct", "safe", "CORRECT", "Safe"];

/// Put `text` into one of the six descriptive fields of an otherwise
/// admissible failure-class candidate.
fn with_descriptive(field: &str, text: &str) -> FindingCandidate {
    let mut candidate = failure_class_base();
    let text = text.to_string();
    match field {
        "title" => candidate.title = text,
        "category" => candidate.category = text,
        "claim" => candidate.mappings[0].claim = text,
        "unverified_remainder" => candidate.mappings[0].unverified_remainder = Some(text),
        "trigger" => candidate.failure_scenario.as_mut().unwrap().trigger = text,
        "consequence" => candidate.failure_scenario.as_mut().unwrap().consequence = text,
        other => panic!("unknown field {other}"),
    }
    candidate
}

const DESCRIPTIVE_FIELDS: [&str; 6] = [
    "title",
    "category",
    "claim",
    "unverified_remainder",
    "trigger",
    "consequence",
];

#[test]
fn prohibited_words_are_rejected_in_each_descriptive_field() {
    for field in DESCRIPTIVE_FIELDS {
        for word in PROHIBITED_SAMPLES {
            let text = format!("looks {word} here");
            let invalid = rejected(admit_resolved(with_descriptive(field, &text)));
            assert_eq!(invalid.code(), "prohibited-language", "{field}: {text}");
            if field == "title" {
                assert_eq!(invalid.title(), None, "{field}: {text}");
            } else {
                assert_eq!(invalid.title(), Some("Unbounded retry in worker"));
            }
        }
    }
}

#[test]
fn prohibited_words_in_unverified_remainder_of_a_later_mapping_are_rejected() {
    let mut candidate = admissible_base();
    candidate
        .mappings
        .push(mapping(&["E-1"], Sufficiency::Insufficient));
    candidate.mappings[1].unverified_remainder = Some("not safe".to_string());
    let invalid = rejected(admit_resolved(candidate));
    assert_eq!(invalid.code(), "prohibited-language");
}

/// `|` and control characters (Cc, U+2028, U+2029).
const UNREPRESENTABLE_SAMPLES: [&str; 8] = [
    "a|b",
    "a\nb",
    "a\tb",
    "a\u{7}b",
    "a\u{7f}b",
    "a\u{85}b",
    "a\u{2028}b",
    "a\u{2029}b",
];

#[test]
fn unrepresentable_text_is_rejected_in_the_title() {
    for sample in UNREPRESENTABLE_SAMPLES {
        let candidate = FindingCandidate {
            title: sample.to_string(),
            ..admissible_base()
        };
        let invalid = rejected(admit_resolved(candidate));
        assert_eq!(invalid.code(), "unrepresentable-text", "{sample:?}");
        assert_eq!(invalid.title(), None, "{sample:?}");
    }
}

#[test]
fn unrepresentable_text_is_rejected_in_the_main_anchor_text() {
    for sample in UNREPRESENTABLE_SAMPLES {
        let raw = format!("src/{sample}.rs:1");
        let candidate = FindingCandidate {
            anchor: Some(raw.clone()),
            ..admissible_base()
        };
        let invalid = rejected(admit_resolved(candidate));
        assert_eq!(invalid.code(), "unrepresentable-text", "{raw:?}");
        assert_eq!(invalid.title(), Some("Unbounded retry in worker"));
    }
}

#[test]
fn unrepresentable_ref_ids_are_rejected() {
    let mut samples: Vec<String> = UNREPRESENTABLE_SAMPLES
        .iter()
        .map(|s| s.to_string())
        .collect();
    samples.extend([String::new(), "E-1,E-2".to_string()]);
    for sample in samples {
        let candidate = FindingCandidate {
            evidence: vec![evidence("E-1", true), evidence(&sample, true)],
            ..admissible_base()
        };
        let invalid = rejected(admit_resolved(candidate));
        assert_eq!(invalid.code(), "unrepresentable-text", "{sample:?}");
        assert_eq!(invalid.title(), Some("Unbounded retry in worker"));
    }
}

#[test]
fn title_blank_is_rejected_and_omitted() {
    for title in ["", " ", "   ", "\u{3000}"] {
        let candidate = FindingCandidate {
            title: title.to_string(),
            ..admissible_base()
        };
        let invalid = rejected(admit_resolved(candidate));
        assert_eq!(invalid.code(), "title-blank", "{title:?}");
        assert_eq!(invalid.title(), None);
    }
}

#[test]
fn title_length_counts_characters_not_bytes() {
    let accepted = ["a".repeat(200), "é".repeat(200), "界".repeat(200)];
    for title in accepted {
        let candidate = FindingCandidate {
            title: title.clone(),
            ..admissible_base()
        };
        assert_eq!(admissible_title(admit_resolved(candidate)), title);
    }
    for title in ["a".repeat(201), "é".repeat(201)] {
        let candidate = FindingCandidate {
            title,
            ..admissible_base()
        };
        let invalid = rejected(admit_resolved(candidate));
        assert_eq!(invalid.code(), "title-too-long");
        assert_eq!(invalid.title(), None);
    }
}

#[test]
fn title_is_never_modified() {
    let title = "  Padded   title  ";
    let candidate = FindingCandidate {
        title: title.to_string(),
        ..admissible_base()
    };
    assert_eq!(admissible_title(admit_resolved(candidate)), title);

    let candidate = FindingCandidate {
        title: title.to_string(),
        anchor: None,
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(
        line.starts_with("[unanchored]   Padded   title   | anchor=none"),
        "{line}"
    );
}

#[test]
fn checks_run_in_order_and_report_the_first_failure() {
    // blank title beats everything after it.
    let invalid = rejected(admit_resolved(FindingCandidate {
        title: " ".to_string(),
        category: "safe".to_string(),
        evidence: vec![evidence("", true)],
        ..admissible_base()
    }));
    assert_eq!(invalid.code(), "title-blank");

    // too long beats prohibited words in the title.
    let invalid = rejected(admit_resolved(FindingCandidate {
        title: format!("safe {}", "a".repeat(200)),
        ..admissible_base()
    }));
    assert_eq!(invalid.code(), "title-too-long");

    // prohibited words (any field) beat unrepresentable text (any component).
    let invalid = rejected(admit_resolved(FindingCandidate {
        title: "a|b".to_string(),
        category: "safe".to_string(),
        ..admissible_base()
    }));
    assert_eq!(invalid.code(), "prohibited-language");
    assert_eq!(invalid.title(), None);

    let invalid = rejected(admit_resolved(FindingCandidate {
        evidence: vec![evidence("", true)],
        failure_scenario: Some(FailureScenarioInput {
            consequence: "correct".to_string(),
            ..scenario(Some("src/worker.rs:4"))
        }),
        ..failure_class_base()
    }));
    assert_eq!(invalid.code(), "prohibited-language");
    assert_eq!(invalid.title(), Some("Unbounded retry in worker"));

    // validations run before any reason: a rejected candidate is never a
    // hypothesis, even with every anchor missing.
    let invalid = rejected(admit_resolved(FindingCandidate {
        category: "safe".to_string(),
        anchor: None,
        mappings: vec![],
        ..admissible_base()
    }));
    assert_eq!(invalid.code(), "prohibited-language");
}

#[test]
fn prohibited_words_are_not_checked_outside_descriptive_fields() {
    let anchor = "src/safe/correct.rs:1";
    let candidate = FindingCandidate {
        anchor: Some(anchor.to_string()),
        evidence: vec![CandidateEvidence {
            locator: "safe correct".to_string(),
            ..evidence("safe", true)
        }],
        mappings: vec![SupportMapping {
            relevant_span: "correct and safe".to_string(),
            ..mapping(&["safe"], Sufficiency::Sufficient)
        }],
        failure_scenario: Some(scenario(Some("src/safe.rs:2"))),
        ..failure_class_base()
    };
    admissible_title(admit_resolved(candidate));
}

#[test]
fn unrepresentable_text_is_not_checked_in_non_interpolated_fields() {
    for sample in UNREPRESENTABLE_SAMPLES {
        let scenario_anchor = format!("src/{sample}.rs:2");
        let mut candidate = failure_class_base();
        candidate.category = format!("cat {sample}");
        candidate.mappings[0].claim = format!("claim {sample}");
        candidate.mappings[0].relevant_span = format!("span {sample}");
        candidate.evidence[0].locator = format!("loc {sample}");
        candidate
            .mappings
            .push(mapping(&["E-1"], Sufficiency::Insufficient));
        candidate.mappings[1].unverified_remainder = Some(format!("rem {sample}"));
        let scenario = candidate.failure_scenario.as_mut().unwrap();
        scenario.trigger = format!("trigger {sample}");
        scenario.consequence = format!("consequence {sample}");
        scenario.anchor = Some(scenario_anchor);
        admissible_title(admit_resolved(candidate));
    }
}

#[test]
fn neighbouring_words_are_not_rejected() {
    for word in ["safety", "corrected", "unsafe", "incorrect", "correctness"] {
        for field in DESCRIPTIVE_FIELDS {
            let text = format!("about {word} here");
            admissible_title(admit_resolved(with_descriptive(field, &text)));
        }
    }
}

// --- Black-box parity with VR9 (F-8a) ----------------------------------------

fn vr9_flags_title(title: &str) -> bool {
    let report = json!({ "findings": [{ "title": title }] });
    run_vrs(&report, &StaticValidationContext::default())
        .iter()
        .any(|v| v.vr == Vr::Vr9 && v.locator == "findings[0].title")
}

fn admission_rejects_title_for_language(title: &str) -> bool {
    let candidate = FindingCandidate {
        title: title.to_string(),
        ..admissible_base()
    };
    match admit_resolved(candidate) {
        Ok(Admission::Admissible(_)) => false,
        Err(invalid) => {
            assert_eq!(invalid.code(), "prohibited-language", "{title:?}");
            true
        }
        Ok(Admission::Hypothesis(line)) => panic!("unexpected hypothesis {line}"),
    }
}

#[test]
fn title_language_check_matches_vr9() {
    let corpus = [
        "safe",
        "SAFE",
        "Safe.",
        "safe_mode",
        "safe-guard",
        "safeé",
        "safe1",
        "safety",
        "unsafe",
        "correct",
        "correctness",
        "corrected",
        "incorrect",
    ];
    for word in corpus {
        for title in [word.to_string(), format!("Worker is {word} now")] {
            assert_eq!(
                admission_rejects_title_for_language(&title),
                vr9_flags_title(&title),
                "{title:?}"
            );
        }
    }
    // The corpus exercises both sides.
    assert!(vr9_flags_title("safe_mode"));
    assert!(!vr9_flags_title("safe1"));
}

// =============================================================================
// Task 3: hypothesis grammar battery (on the Task 2 formatter, observed through
// `admit`), `order_hypotheses` and `problems_message`.
// =============================================================================

/// Every permutation of `items` (Heap's algorithm), for input-order tests.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    fn heap<T: Clone>(k: usize, items: &mut Vec<T>, out: &mut Vec<Vec<T>>) {
        if k <= 1 {
            out.push(items.clone());
            return;
        }
        for i in 0..k {
            heap(k - 1, items, out);
            let j = if k % 2 == 0 { i } else { 0 };
            items.swap(j, k - 1);
        }
    }
    let mut items = items.to_vec();
    let mut out = Vec::new();
    let k = items.len();
    heap(k, &mut items, &mut out);
    out
}

/// The closed reasons of R-14, in their fixed listing order.
const REASON_ORDER: [&str; 6] = [
    "anchor-not-provided",
    "anchor-malformed",
    "anchor-unresolved",
    "failure-scenario-missing",
    "failure-scenario-anchor-unresolved",
    "no-valid-sufficient-mapping",
];

fn is_byte_ordered_unique_list(list: &str) -> bool {
    if list == "none" {
        return true;
    }
    let items: Vec<&str> = list.split(',').collect();
    !items.iter().any(|item| item.is_empty()) && items.windows(2).all(|w| w[0] < w[1])
}

/// Structural check of one hypothesis entry against `design.md §4`.
fn assert_grammar(line: &str) {
    let (prefix, rest) = line.split_once(' ').expect("prefix and body");
    assert!(
        prefix == "[unanchored]" || prefix == "[anchored-insufficient]",
        "{line}"
    );
    let fields: Vec<&str> = rest.split(" | ").collect();
    assert_eq!(fields.len(), 5, "{line}");
    assert!(!fields[0].is_empty(), "{line}");
    let anchor = fields[1].strip_prefix("anchor=").expect("anchor field");
    let gates = fields[2].strip_prefix("gates=").expect("gates field");
    let evidence = fields[3].strip_prefix("evidence=").expect("evidence field");
    let reasons = fields[4].strip_prefix("reasons=").expect("reasons field");
    assert!(is_byte_ordered_unique_list(gates), "{line}");
    assert!(is_byte_ordered_unique_list(evidence), "{line}");

    let positions: Vec<usize> = reasons
        .split(',')
        .map(|r| {
            REASON_ORDER
                .iter()
                .position(|known| *known == r)
                .unwrap_or_else(|| panic!("unknown reason {r:?} in {line}"))
        })
        .collect();
    assert!(!positions.is_empty(), "{line}");
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{line}");

    let only_mapping = reasons == "no-valid-sufficient-mapping";
    assert_eq!(prefix == "[anchored-insufficient]", only_mapping, "{line}");
    if only_mapping {
        assert_ne!(anchor, "none", "{line}");
    }
}

#[derive(Clone, Copy, Debug)]
enum MainCase {
    NotProvided,
    Malformed,
    Unresolved,
    Resolved,
}

#[derive(Clone, Copy, Debug)]
enum ScenarioCase {
    NotFailureClass,
    NoScenario,
    EmptyTrigger,
    AnchorUnresolved,
    Complete,
}

/// One cell of the reason-combination table.
struct Combination {
    label: String,
    candidate: FindingCandidate,
    main_lines: Option<usize>,
    scenario_lines: Option<usize>,
    expected: Vec<&'static str>,
}

fn combination(main: MainCase, scenario_case: ScenarioCase, mapping_ok: bool) -> Combination {
    let label = format!("{main:?}/{scenario_case:?}/mapping_ok={mapping_ok}");
    let mut candidate = admissible_base();
    let mut expected = Vec::new();
    let mut main_lines = Some(LINES);
    match main {
        MainCase::NotProvided => {
            candidate.anchor = None;
            expected.push("anchor-not-provided");
        }
        MainCase::Malformed => {
            candidate.anchor = Some("/abs.rs:1".to_string());
            expected.push("anchor-malformed");
        }
        MainCase::Unresolved => {
            main_lines = None;
            expected.push("anchor-unresolved");
        }
        MainCase::Resolved => {}
    }
    let mut scenario_lines = Some(LINES);
    match scenario_case {
        ScenarioCase::NotFailureClass => {}
        ScenarioCase::NoScenario => {
            candidate.gates_affected = vec![GateName::FailureRecovery];
            expected.push("failure-scenario-missing");
        }
        ScenarioCase::EmptyTrigger => {
            candidate.gates_affected = vec![GateName::FailureRecovery];
            candidate.failure_scenario = Some(FailureScenarioInput {
                trigger: String::new(),
                ..scenario(Some("src/worker.rs:4"))
            });
            expected.push("failure-scenario-missing");
        }
        ScenarioCase::AnchorUnresolved => {
            candidate.gates_affected = vec![GateName::FailureRecovery];
            candidate.failure_scenario = Some(scenario(Some("src/worker.rs:4")));
            scenario_lines = None;
            expected.push("failure-scenario-anchor-unresolved");
        }
        ScenarioCase::Complete => {
            candidate.gates_affected = vec![GateName::FailureRecovery];
            candidate.failure_scenario = Some(scenario(Some("src/worker.rs:4")));
        }
    }
    if !mapping_ok {
        candidate.mappings = vec![mapping(&["E-1"], Sufficiency::Insufficient)];
        expected.push("no-valid-sufficient-mapping");
    }
    Combination {
        label,
        candidate,
        main_lines,
        scenario_lines,
        expected,
    }
}

fn all_combinations() -> Vec<Combination> {
    let mains = [
        MainCase::NotProvided,
        MainCase::Malformed,
        MainCase::Unresolved,
        MainCase::Resolved,
    ];
    let scenarios = [
        ScenarioCase::NotFailureClass,
        ScenarioCase::NoScenario,
        ScenarioCase::EmptyTrigger,
        ScenarioCase::AnchorUnresolved,
        ScenarioCase::Complete,
    ];
    let mut out = Vec::new();
    for main in mains {
        for scenario_case in scenarios {
            for mapping_ok in [true, false] {
                out.push(combination(main, scenario_case, mapping_ok));
            }
        }
    }
    out
}

#[test]
fn every_reason_combination_has_the_expected_reasons_and_grammar() {
    let combinations = all_combinations();
    assert_eq!(combinations.len(), 40);
    for Combination {
        label,
        candidate,
        main_lines,
        scenario_lines,
        expected,
    } in combinations
    {
        let result = admit_lines(candidate, main_lines, scenario_lines);
        if expected.is_empty() {
            admissible_title(result);
            continue;
        }
        let line = hypothesis(result);
        assert_grammar(&line);
        assert_eq!(reasons_of(&line), expected.join(","), "{label}: {line}");
        let prefix = if expected == ["no-valid-sufficient-mapping"] {
            "[anchored-insufficient] "
        } else {
            "[unanchored] "
        };
        assert!(line.starts_with(prefix), "{label}: {line}");
    }
}

#[test]
fn exact_grammar_of_both_prefixes() {
    let unanchored = FindingCandidate {
        anchor: Some("src/a b.rs:1".to_string()),
        gates_affected: vec![GateName::Security, GateName::Build],
        evidence: vec![evidence("E-2", true), evidence("E-1", true)],
        ..admissible_base()
    };
    assert_eq!(
        hypothesis(admit_main_unresolved(unanchored)),
        "[unanchored] Unbounded retry in worker | anchor=src/a b.rs:1 | gates=Build,Security | evidence=E-1,E-2 | reasons=anchor-unresolved"
    );

    let anchored = FindingCandidate {
        anchor: Some("x.rs:1-1".to_string()),
        mappings: vec![],
        ..failure_class_base()
    };
    assert_eq!(
        hypothesis(admit_resolved(anchored)),
        "[anchored-insufficient] Unbounded retry in worker | anchor=x.rs:1-1 | gates=FailureRecovery | evidence=E-1 | reasons=no-valid-sufficient-mapping"
    );
}

#[test]
fn anchor_text_is_echoed_byte_exact() {
    // Intermediate `:` (L-6) on a resolved anchor, and a raw malformed text.
    let resolved_colon = FindingCandidate {
        anchor: Some("a:b.rs:3".to_string()),
        mappings: vec![],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(resolved_colon));
    assert!(
        line.starts_with("[anchored-insufficient] Unbounded retry in worker | anchor=a:b.rs:3 | "),
        "{line}"
    );

    let malformed_raw = FindingCandidate {
        anchor: Some(" src/x.rs:+1".to_string()),
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(malformed_raw));
    assert!(line.contains(" | anchor= src/x.rs:+1 | "), "{line}");
    assert_eq!(reasons_of(&line), "anchor-malformed");
}

#[test]
fn gate_and_evidence_permutations_give_the_same_entry() {
    let gates = [GateName::Tests, GateName::Build, GateName::Security];
    let ids = ["E-2", "E-10", "a", "B"];
    let mut lines = Vec::new();
    for gate_order in permutations(&gates) {
        for id_order in permutations(&ids) {
            let candidate = FindingCandidate {
                anchor: None,
                gates_affected: gate_order.clone(),
                evidence: id_order.iter().map(|id| evidence(id, true)).collect(),
                ..admissible_base()
            };
            lines.push(hypothesis(admit_resolved(candidate)));
        }
    }
    assert_eq!(lines.len(), 6 * 24);
    for line in &lines {
        assert_eq!(line, &lines[0]);
    }
    assert!(
        lines[0].contains(" | gates=Build,Security,Tests | evidence=B,E-10,E-2,a | "),
        "{}",
        lines[0]
    );
}

#[test]
fn evidence_ids_are_listed_in_byte_order() {
    let candidate = FindingCandidate {
        anchor: None,
        evidence: ["b", "é", "B", "a", "E-2", "E-10"]
            .iter()
            .map(|id| evidence(id, true))
            .collect(),
        mappings: vec![],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(line.contains(" | evidence=B,E-10,E-2,a,b,é | "), "{line}");
}

#[test]
fn evidence_is_none_when_the_candidate_has_no_evidence_items() {
    // Mappings may reference ids; only the candidate's evidence is listed.
    let candidate = FindingCandidate {
        evidence: vec![],
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert!(line.contains(" | evidence=none | "), "{line}");
    assert_eq!(reasons_of(&line), "no-valid-sufficient-mapping");
}

#[test]
fn longest_multibyte_title_is_kept_whole_in_the_entry() {
    let title = "界".repeat(200);
    let candidate = FindingCandidate {
        title: title.clone(),
        anchor: None,
        ..admissible_base()
    };
    let line = hypothesis(admit_resolved(candidate));
    assert_grammar(&line);
    assert!(
        line.starts_with(&format!("[unanchored] {title} | anchor=none | ")),
        "{line}"
    );
}

// --- order_hypotheses (R-15, R-35; F-7) ---------------------------------------

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn order_hypotheses_of_empty_and_single_lists() {
    assert_eq!(order_hypotheses(vec![]), Vec::<String>::new());
    assert_eq!(order_hypotheses(strings(&["x"])), strings(&["x"]));
}

#[test]
fn order_hypotheses_sorts_by_bytes() {
    let input = strings(&[
        "界",
        "a b",
        "[unanchored] x",
        "é",
        "a",
        "[anchored-insufficient] x",
        "B",
    ]);
    assert_eq!(
        order_hypotheses(input),
        strings(&[
            "B",
            "[anchored-insufficient] x",
            "[unanchored] x",
            "a",
            "a b",
            "é",
            "界",
        ])
    );
}

#[test]
fn order_hypotheses_removes_only_identical_entries() {
    let input = strings(&["x", "x ", "x", "X", " x", "x"]);
    assert_eq!(order_hypotheses(input), strings(&[" x", "X", "x", "x "]));
}

#[test]
fn order_hypotheses_is_independent_of_input_order() {
    for order in permutations(&["c", "a", "b", "a"]) {
        assert_eq!(order_hypotheses(strings(&order)), strings(&["a", "b", "c"]));
    }
}

#[test]
fn order_hypotheses_does_not_validate_entries() {
    // L-19: entries are not checked against the grammar; anything passes.
    let input = strings(&["|||", "not a hypothesis", ""]);
    assert_eq!(
        order_hypotheses(input),
        strings(&["", "not a hypothesis", "|||"])
    );
}

#[test]
fn order_hypotheses_over_admission_output_is_input_order_independent() {
    let candidates = || {
        vec![
            FindingCandidate {
                title: "Zeta".to_string(),
                anchor: None,
                ..admissible_base()
            },
            FindingCandidate {
                title: "Alpha".to_string(),
                mappings: vec![],
                ..admissible_base()
            },
            FindingCandidate {
                title: "Alpha".to_string(),
                mappings: vec![],
                ..admissible_base()
            },
            FindingCandidate {
                title: "Mid".to_string(),
                failure_scenario: None,
                ..failure_class_base()
            },
        ]
    };
    let lines: Vec<String> = candidates()
        .into_iter()
        .map(|c| hypothesis(admit_resolved(c)))
        .collect();
    let expected = vec![
        "[anchored-insufficient] Alpha | anchor=src/lib.rs:1 | gates=Tests | evidence=E-1 | reasons=no-valid-sufficient-mapping".to_string(),
        "[unanchored] Mid | anchor=src/lib.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-missing".to_string(),
        "[unanchored] Zeta | anchor=none | gates=Tests | evidence=E-1 | reasons=anchor-not-provided".to_string(),
    ];
    for order in permutations(&lines) {
        assert_eq!(order_hypotheses(order), expected);
    }
}

// --- problems_message (R-34, R-35; D-19, L-19) --------------------------------

const ALL_CODES: [&str; 5] = [
    "title-blank",
    "title-too-long",
    "prohibited-language",
    "unrepresentable-text",
    "admissible-without-publication-route",
];

#[test]
fn problems_message_exact_text_for_single_problems() {
    assert_eq!(
        problems_message(&[(Some("Worker retries"), "admissible-without-publication-route")]),
        "finding admission rejected 1 candidate(s):\n- admissible-without-publication-route: Worker retries"
    );
    assert_eq!(
        problems_message(&[(None, "title-blank")]),
        "finding admission rejected 1 candidate(s):\n- title-blank: (title omitted)"
    );
}

#[test]
fn problems_message_of_an_empty_list_is_the_header_alone() {
    assert_eq!(
        problems_message(&[]),
        "finding admission rejected 0 candidate(s):"
    );
}

#[test]
fn problems_message_orders_omitted_first_then_titles_then_codes() {
    let problems = [
        (Some("b"), "prohibited-language"),
        (None, "unrepresentable-text"),
        (Some("a"), "unrepresentable-text"),
        (Some("a"), "admissible-without-publication-route"),
        (None, "title-blank"),
    ];
    assert_eq!(
        problems_message(&problems),
        "finding admission rejected 5 candidate(s):\n\
         - title-blank: (title omitted)\n\
         - unrepresentable-text: (title omitted)\n\
         - admissible-without-publication-route: a\n\
         - unrepresentable-text: a\n\
         - prohibited-language: b"
    );
}

#[test]
fn omitted_title_precedes_an_empty_present_title_whatever_the_codes() {
    // `Some("")` has the smaller code, yet the omitted title comes first. With
    // the adapter's accessors an empty present title cannot occur (it is
    // rejected as `title-blank`), but the function does not validate (L-19).
    let problems = [
        (Some(""), "admissible-without-publication-route"),
        (None, "unrepresentable-text"),
    ];
    let expected = "finding admission rejected 2 candidate(s):\n\
                    - unrepresentable-text: (title omitted)\n\
                    - admissible-without-publication-route: ";
    for order in permutations(&problems) {
        assert_eq!(problems_message(&order), expected);
    }
}

#[test]
fn every_omitted_title_precedes_every_present_title() {
    let problems = [
        (Some(""), "title-blank"),
        (None, "unrepresentable-text"),
        (Some("A"), "admissible-without-publication-route"),
        (None, "prohibited-language"),
        (Some(""), "admissible-without-publication-route"),
    ];
    let expected = "finding admission rejected 5 candidate(s):\n\
                    - prohibited-language: (title omitted)\n\
                    - unrepresentable-text: (title omitted)\n\
                    - admissible-without-publication-route: \n\
                    - title-blank: \n\
                    - admissible-without-publication-route: A";
    for order in permutations(&problems) {
        let message = problems_message(&order);
        assert_eq!(message, expected);
        let lines: Vec<&str> = message.lines().skip(1).collect();
        let first_present = lines
            .iter()
            .position(|l| !l.ends_with("(title omitted)"))
            .unwrap();
        assert!(lines[first_present..]
            .iter()
            .all(|l| !l.ends_with("(title omitted)")));
    }
}

#[test]
fn problems_message_keeps_and_counts_repeated_problems() {
    let problems = [
        (Some("T"), "prohibited-language"),
        (None, "title-blank"),
        (Some("T"), "prohibited-language"),
        (None, "title-blank"),
    ];
    assert_eq!(
        problems_message(&problems),
        "finding admission rejected 4 candidate(s):\n\
         - title-blank: (title omitted)\n\
         - title-blank: (title omitted)\n\
         - prohibited-language: T\n\
         - prohibited-language: T"
    );
}

#[test]
fn problems_message_orders_titles_by_bytes() {
    let problems = [
        (Some("é"), "title-too-long"),
        (Some("a"), "title-too-long"),
        (Some("B"), "title-too-long"),
        (Some("a b"), "title-too-long"),
    ];
    assert_eq!(
        problems_message(&problems),
        "finding admission rejected 4 candidate(s):\n\
         - title-too-long: B\n\
         - title-too-long: a\n\
         - title-too-long: a b\n\
         - title-too-long: é"
    );
}

#[test]
fn problems_message_is_independent_of_input_order() {
    let problems = [
        (Some("Beta"), "unrepresentable-text"),
        (None, "title-too-long"),
        (Some("Alpha"), "prohibited-language"),
        (Some("Alpha"), "admissible-without-publication-route"),
        (None, "title-too-long"),
    ];
    let reference = problems_message(&problems);
    for order in permutations(&problems) {
        assert_eq!(problems_message(&order), reference);
    }
}

#[test]
fn problems_message_layout_has_one_line_per_problem_and_no_trailing_newline() {
    let problems: Vec<(Option<&str>, &str)> = ALL_CODES
        .iter()
        .enumerate()
        .map(|(i, code)| (if i % 2 == 0 { None } else { Some("T") }, *code))
        .collect();
    let message = problems_message(&problems);
    assert!(!message.ends_with('\n'), "{message:?}");
    assert_eq!(message.split('\n').count(), problems.len() + 1);
    assert_eq!(
        message.split('\n').next(),
        Some("finding admission rejected 5 candidate(s):")
    );
    for code in ALL_CODES {
        assert!(message.contains(&format!("- {code}: ")), "{code}");
    }
}

#[test]
fn problems_message_does_not_validate_its_arguments() {
    // D-19 / L-19: titles and codes are copied verbatim, without any check.
    // Guarding them is the adapter's contract (R-35a), tested in Task 6.
    let message = problems_message(&[(Some("a\nb|c"), "not-a-code")]);
    assert_eq!(
        message,
        "finding admission rejected 1 candidate(s):\n- not-a-code: a\nb|c"
    );
}
