//! Unit tests for the anchor grammar (R-18, F-4), `anchor_path` and
//! `anchor_status`. They live inside the module because `AnchorStatus` is
//! opaque (D-17): only this module can inspect its internal state.

use super::{anchor_path, anchor_status, AnchorState, AnchorStatus};

fn state(status: &AnchorStatus) -> &AnchorState {
    &status.state
}

fn is_not_provided(status: &AnchorStatus) -> bool {
    matches!(state(status), AnchorState::NotProvided)
}

fn is_malformed(status: &AnchorStatus) -> bool {
    matches!(state(status), AnchorState::Malformed)
}

fn is_unresolved(status: &AnchorStatus) -> bool {
    matches!(state(status), AnchorState::Unresolved)
}

fn is_resolved(status: &AnchorStatus) -> bool {
    matches!(state(status), AnchorState::Resolved)
}

// --- Grammar: positives (F-4) ----------------------------------------------

#[test]
fn accepts_single_line_anchor() {
    assert_eq!(anchor_path("a/b.rs:3"), Some("a/b.rs"));
}

#[test]
fn accepts_line_range_anchor() {
    assert_eq!(anchor_path("a/b.rs:3-9"), Some("a/b.rs"));
}

#[test]
fn accepts_range_with_equal_bounds() {
    assert_eq!(anchor_path("a/b.rs:3-3"), Some("a/b.rs"));
}

#[test]
fn accepts_single_component_path() {
    assert_eq!(anchor_path("main.rs:1"), Some("main.rs"));
}

#[test]
fn accepts_dot_components_that_are_not_parent() {
    assert_eq!(anchor_path("./a.rs:1"), Some("./a.rs"));
    assert_eq!(anchor_path("a..b.rs:1"), Some("a..b.rs"));
    assert_eq!(anchor_path("a/...:1"), Some("a/..."));
    assert_eq!(anchor_path(".../a.rs:1"), Some(".../a.rs"));
}

#[test]
fn splits_at_the_last_colon() {
    // L-6: an intermediate `:` stays in the path.
    assert_eq!(anchor_path("a:b.rs:3"), Some("a:b.rs"));
    assert_eq!(anchor_path("a:b.rs:3-4"), Some("a:b.rs"));
}

#[test]
fn accepts_leading_zeros_as_decimal() {
    assert_eq!(anchor_path("a.rs:03-010"), Some("a.rs"));
    let status = anchor_status(Some("a.rs:03-010"), Some(10));
    assert!(is_resolved(&status), "{status:?}");
}

#[test]
fn prohibited_words_do_not_affect_anchor_grammar() {
    // R-10a: word checks never apply to anchors.
    assert_eq!(
        anchor_path("src/safe/correct.rs:1"),
        Some("src/safe/correct.rs")
    );
}

// --- Grammar: negatives (F-4) ----------------------------------------------

#[test]
fn rejects_absolute_path() {
    assert_eq!(anchor_path("/a/b.rs:3"), None);
    assert_eq!(anchor_path("\\a\\b.rs:3"), None);
}

const WINDOWS_ABSOLUTE: [&str; 6] = [
    "C:\\Users\\project\\src\\main.rs:3",
    "C:/Users/project/src/main.rs:3",
    "C:\\Users\\project\\src\\main.rs:3-9",
    "C:/Users/project/src/main.rs:3-9",
    "c:/a.rs:1",
    "Z:\\a.rs:1",
];

#[test]
fn rejects_windows_drive_absolute_path() {
    for raw in WINDOWS_ABSOLUTE {
        assert_eq!(anchor_path(raw), None, "{raw:?}");
    }
}

#[test]
fn windows_drive_absolute_path_is_malformed() {
    for raw in WINDOWS_ABSOLUTE {
        assert!(is_malformed(&anchor_status(Some(raw), None)), "{raw:?}");
        assert!(
            is_malformed(&anchor_status(Some(raw), Some(100))),
            "{raw:?}"
        );
    }
}

#[test]
fn intermediate_colon_that_is_not_a_drive_prefix_is_accepted() {
    // L-6 compatibility: only a leading `<letter>:` + separator is absolute.
    assert_eq!(anchor_path("a:b.rs:3"), Some("a:b.rs"));
    assert_eq!(anchor_path("src/C:/x.rs:1"), Some("src/C:/x.rs"));
    assert_eq!(anchor_path("ab:/x.rs:1"), Some("ab:/x.rs"));
    assert_eq!(anchor_path("1:/x.rs:1"), Some("1:/x.rs"));
}

#[test]
fn status_records_its_exact_source_text() {
    assert_eq!(anchor_status(None, Some(3)).source, None);
    for raw in ["a.rs:1", " a.rs:1", "../a.rs:1", "a.rs:9"] {
        for lines in [None, Some(3)] {
            let status = anchor_status(Some(raw), lines);
            assert_eq!(status.source.as_deref(), Some(raw), "{raw:?}");
        }
    }
}

#[test]
fn rejects_parent_component() {
    for raw in [
        "../a.rs:1",
        "a/../b.rs:1",
        "a/..:1",
        "..:1",
        "a\\..\\b.rs:1",
        "..\\a.rs:1",
    ] {
        assert_eq!(anchor_path(raw), None, "{raw:?}");
    }
}

#[test]
fn rejects_empty_path() {
    assert_eq!(anchor_path(":3"), None);
    assert_eq!(anchor_path(":3-9"), None);
}

#[test]
fn rejects_nul_in_path() {
    assert_eq!(anchor_path("a\0b.rs:1"), None);
    assert_eq!(anchor_path("\0:1"), None);
}

#[test]
fn rejects_start_zero() {
    assert_eq!(anchor_path("a.rs:0"), None);
    assert_eq!(anchor_path("a.rs:0-3"), None);
    assert_eq!(anchor_path("a.rs:0-0"), None);
}

#[test]
fn rejects_end_before_start() {
    assert_eq!(anchor_path("a.rs:5-3"), None);
    assert_eq!(anchor_path("a.rs:2-1"), None);
}

#[test]
fn rejects_missing_or_empty_range() {
    for raw in ["a.rs", "", "a.rs:", "a.rs:-", "a.rs:3-", "a.rs:-3"] {
        assert_eq!(anchor_path(raw), None, "{raw:?}");
    }
}

#[test]
fn rejects_non_digit_range() {
    for raw in [
        "a.rs:x",
        "a.rs:+3",
        "a.rs:3-+4",
        "a.rs: 3",
        "a.rs:3 ",
        "a.rs:3-9-10",
        "a.rs:3–9", // en dash
        "a.rs:٣",   // non-ASCII digit
        "a.rs:3.0",
    ] {
        assert_eq!(anchor_path(raw), None, "{raw:?}");
    }
}

#[test]
fn rejects_line_number_overflow() {
    let raw = format!("a.rs:1-{}0", usize::MAX);
    assert_eq!(anchor_path(&raw), None);
}

// --- anchor_status -----------------------------------------------------------

#[test]
fn absent_anchor_is_not_provided() {
    assert!(is_not_provided(&anchor_status(None, None)));
    assert!(is_not_provided(&anchor_status(None, Some(10))));
}

#[test]
fn malformed_anchor_is_malformed_regardless_of_line_count() {
    for raw in ["/a.rs:1", "../a.rs:1", ":1", "a.rs:0", "a.rs:5-3", "a.rs"] {
        assert!(is_malformed(&anchor_status(Some(raw), None)), "{raw:?}");
        assert!(
            is_malformed(&anchor_status(Some(raw), Some(100))),
            "{raw:?}"
        );
    }
}

#[test]
fn absent_line_count_is_unresolved() {
    assert!(is_unresolved(&anchor_status(Some("a.rs:1"), None)));
    assert!(is_unresolved(&anchor_status(Some("a.rs:1-2"), None)));
}

#[test]
fn end_beyond_line_count_is_unresolved() {
    assert!(is_unresolved(&anchor_status(Some("a.rs:4"), Some(3))));
    assert!(is_unresolved(&anchor_status(Some("a.rs:1-4"), Some(3))));
    assert!(is_unresolved(&anchor_status(Some("a.rs:1"), Some(0))));
}

#[test]
fn end_within_line_count_is_resolved() {
    assert!(is_resolved(&anchor_status(Some("a.rs:3"), Some(3))));
    assert!(is_resolved(&anchor_status(Some("a.rs:1-3"), Some(3))));
    assert!(is_resolved(&anchor_status(Some("a.rs:2-2"), Some(5))));
}

#[test]
fn only_the_end_bound_is_compared_with_line_count() {
    // start <= end is a grammar rule, so end <= line_count implies start does too.
    assert!(is_resolved(&anchor_status(Some("a.rs:1-1"), Some(1))));
    assert!(is_unresolved(&anchor_status(Some("a.rs:1-2"), Some(1))));
}

#[test]
fn anchor_path_and_anchor_status_agree_on_grammar() {
    for raw in [
        "a/b.rs:3",
        "a/b.rs:3-9",
        "a:b.rs:3",
        "/a.rs:1",
        "../a.rs:1",
        ":1",
        "a.rs:0",
        "a.rs:5-3",
        "a.rs",
        "a.rs:+1",
    ] {
        let malformed = is_malformed(&anchor_status(Some(raw), Some(100)));
        assert_eq!(anchor_path(raw).is_none(), malformed, "{raw:?}");
    }
}
