//! Adapter side of finding admission, Part A (finding-synthesis-slice).
//!
//! Task 4: anchor check (D-5, R-19 to R-23). CORE decides the anchor grammar
//! and the anchor state; the adapter supplies the only I/O fact CORE needs, the
//! line count of the anchored file, read through the confined
//! [`RepositoryReader`]. This module only reads: it never writes, creates or
//! removes anything and never runs a process.
//!
//! Task 6: [`synthesize_hypotheses`], the integration step `run_audit` calls
//! (design §6): it classifies the candidates with CORE and returns either the
//! hypothesis entries or `AdapterError::Admission`.
//!
//! # Order per candidate (D-20, R-22a)
//!
//! 1. [`anchor_path`] (CORE) checks the anchor grammar lexically. A text it
//!    rejects is never read.
//! 2. The reader reads the whole file with `read_file(path, None)`.
//! 3. The lines are counted with `str::lines()`.
//! 4. [`anchor_status`] (CORE) builds the status, bound to the exact raw text.
//! 5. `admit` (CORE; called by [`synthesize_hypotheses`]) runs the D-15
//!    validations and then the reasons.
//!
//! The read therefore happens **before** the D-15 text validations: files of
//! candidates that are later rejected are read too (L-17). This is accepted
//! because `anchor_path` rejects an empty path, an absolute path (`/`, `\`, a
//! Windows drive prefix), a `..` component and NUL before any read (R-18); the
//! reader confines every read to the canonical project root, with symlinks
//! resolved and component-wise containment (R-20); and the operation is
//! read-only (R-23).
//!
//! Any reader error (outside the project, missing, not a regular file, not
//! UTF-8, read failure) gives the same unresolved anchor. The cause is
//! discarded: it is neither returned, logged nor persisted (R-21).
//!
//! # Known limitations
//!
//! - TOCTOU (L-2): the tree can change between the reader's canonicalization and
//!   its read, and between this check and the persistence of the report. No hash
//!   of the read content is kept. Not mitigated here.
//! - Read size (L-5): the whole file is read for each anchor present, with no
//!   size limit and no cache. Not mitigated here.
//! - The anchors describe the tree after the project's mechanisms ran (L-3):
//!   `run_audit` calls [`synthesize_hypotheses`] after `run_mechanisms` (R-22).
//! - A valid range does not show that the content supports the claim (L-4).
//! - `str::lines()` defines the count (L-6): `\n` and `\r\n` end a line, a lone
//!   `\r` does not, and an empty file has no lines.

use fira_core::finding_admission::{
    admit, anchor_path, anchor_status, order_hypotheses, problems_message, AdmissibleCandidate,
    Admission, AnchorStatus, FindingCandidate, InvalidCandidate,
};
use fira_core::interfaces::RepositoryReader;

use crate::cli::AdapterError;

/// The only problem code the adapter adds to the closed set of R-34: a valid,
/// admissible candidate that Part A has no route to publish (R-9, D-14).
const ADMISSIBLE_WITHOUT_PUBLICATION_ROUTE: &str = "admissible-without-publication-route";

/// Status of one anchor text, observed by CORE's `admit` (D-17).
///
/// `raw` must be the candidate's own anchor text (main anchor or
/// failure-scenario anchor): the returned status is bound to it, and `admit`
/// trusts a status only for the exact text it was built for.
///
/// Steps, in this order (D-20): lexical check with [`anchor_path`]; if the
/// grammar holds, one full read with `read_file(path, None)`; the line count
/// with `str::lines()`; then [`anchor_status`]. No text and an invalid grammar
/// cause no read. Every reader error maps to "no line count", i.e. an unresolved
/// anchor, without keeping the cause.
pub(crate) fn anchor_status_via_reader(
    reader: &dyn RepositoryReader,
    raw: Option<&str>,
) -> AnchorStatus {
    let line_count = raw
        .and_then(anchor_path)
        .and_then(|path| reader.read_file(path, None).ok())
        .map(|content| content.lines().count());
    anchor_status(raw, line_count)
}

/// Classify every candidate and return the hypothesis entries for
/// `coverage.unanchored_hypotheses`, or the admission error (design §6).
///
/// For each candidate, in input order: the main anchor and the
/// failure-scenario anchor are checked with [`anchor_status_via_reader`] (the
/// read precedes the D-15 validations, D-20), then CORE's `admit` classifies
/// it. A hypothesis entry is collected; an admissible candidate (no
/// publication route in Part A, R-9) or a rejected one is a problem. Every
/// candidate is processed: all problems are reported, not just the first
/// (R-33).
///
/// - Any problem → `Err(AdapterError::Admission(..))` with the message of
///   `problems_message`, and **no** hypothesis is returned: the valid entries
///   of the batch are discarded (R-33a, D-20, L-18).
/// - No problem → `Ok` with the entries ordered and deduplicated by
///   `order_hypotheses`.
///
/// Adapter contract with `problems_message` (R-35a, D-19): titles come only from
/// `AdmissibleCandidate::title()` and `InvalidCandidate::title()`; codes only
/// from `InvalidCandidate::code()` and [`ADMISSIBLE_WITHOUT_PUBLICATION_ROUTE`].
/// The type system does not enforce this (L-19); the tests below do. No
/// `AdmissibleCandidate` leaves this function (R-8), and only its title is read
/// (D-18). The return type carries only entries or the error, so the caller's
/// findings, gates, assessment, hash and coverage areas are out of reach (R-25).
///
/// Limitation: a reportable title appears verbatim in the error's `Display`.
/// The Kiro adapter classifies CLI failures by substrings of that text
/// (`adapters/kiro/src/errors.ts`, `mapCliFailure`), so a title containing for
/// example "output" or "--workspace" could be classified as `Output` or
/// `WorkspaceUnresolved` instead of `AuditFailed`. Unreachable while the
/// production candidate list is empty; not changed here.
pub(crate) fn synthesize_hypotheses(
    reader: &dyn RepositoryReader,
    candidates: Vec<FindingCandidate>,
) -> Result<Vec<String>, AdapterError> {
    let mut hypotheses: Vec<String> = Vec::new();
    // Kept until the message is built: the titles are borrowed from them.
    let mut admissible: Vec<AdmissibleCandidate> = Vec::new();
    let mut invalid: Vec<InvalidCandidate> = Vec::new();

    for candidate in candidates {
        let main = anchor_status_via_reader(reader, candidate.anchor.as_deref());
        let scenario_text = candidate
            .failure_scenario
            .as_ref()
            .and_then(|scenario| scenario.anchor.as_deref());
        let scenario = anchor_status_via_reader(reader, scenario_text);
        match admit(candidate, &main, &scenario) {
            Ok(Admission::Hypothesis(entry)) => hypotheses.push(entry),
            Ok(Admission::Admissible(candidate)) => admissible.push(candidate),
            Err(rejected) => invalid.push(rejected),
        }
    }

    if admissible.is_empty() && invalid.is_empty() {
        return Ok(order_hypotheses(hypotheses));
    }

    let problems: Vec<(Option<&str>, &str)> = admissible
        .iter()
        .map(|candidate| {
            (
                Some(candidate.title()),
                ADMISSIBLE_WITHOUT_PUBLICATION_ROUTE,
            )
        })
        .chain(
            invalid
                .iter()
                .map(|rejected| (rejected.title(), rejected.code())),
        )
        .collect();
    Err(AdapterError::Admission(problems_message(&problems)))
}

#[cfg(test)]
mod tests {
    //! Observed through CORE's `admit` on a candidate that is admissible except
    //! for the anchor under test (D-17): `Admissible` = resolved; a hypothesis
    //! with `anchor-unresolved` = unresolved; `anchor-malformed` = invalid
    //! grammar. Every candidate is synthetic.

    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};

    use fira_core::evidence::SupportMapping;
    use fira_core::finding_admission::{
        admit, Admission, CandidateEvidence, EvidenceOrigin, FailureScenarioInput, FindingCandidate,
    };
    use fira_core::interfaces::{CapabilityError, LineRange, RepositoryReader};
    use fira_core::model::{Depth, EvidenceType, GateName, IdRef, Sufficiency};
    use fira_runtime::FsRepositoryReader;
    use tempfile::{tempdir, TempDir};

    use super::anchor_status_via_reader;

    // --- Builders --------------------------------------------------------------

    const TITLE: &str = "Anchor check";

    /// Admissible except, possibly, for its main anchor `anchor`.
    fn candidate(anchor: Option<&str>) -> FindingCandidate {
        FindingCandidate {
            title: TITLE.to_string(),
            category: "input-validation".to_string(),
            gates_affected: vec![GateName::Tests],
            anchor: anchor.map(str::to_string),
            evidence: vec![CandidateEvidence {
                ref_id: IdRef("E-1".to_string()),
                evidence_type: EvidenceType::Code,
                locator: "src/a.rs:1".to_string(),
                valid: true,
                origin: EvidenceOrigin::AuditorInspection,
            }],
            mappings: vec![SupportMapping {
                claim: "claim text".to_string(),
                evidence_refs: vec![IdRef("E-1".to_string())],
                relevant_span: "span".to_string(),
                sufficiency: Sufficiency::Sufficient,
                unverified_remainder: None,
            }],
            failure_scenario: None,
        }
    }

    /// Failure-class candidate whose main anchor is `main` and whose
    /// failure-scenario anchor is `scenario`.
    fn failure_candidate(main: &str, scenario: &str) -> FindingCandidate {
        FindingCandidate {
            gates_affected: vec![GateName::FailureRecovery],
            failure_scenario: Some(FailureScenarioInput {
                anchor: Some(scenario.to_string()),
                trigger: "trigger text".to_string(),
                consequence: "consequence text".to_string(),
            }),
            ..candidate(Some(main))
        }
    }

    /// Run the anchor check on both anchors of `candidate`, as the integration
    /// step will, and admit it. Returns `"admissible"` or the hypothesis entry.
    fn observe(reader: &dyn RepositoryReader, candidate: FindingCandidate) -> String {
        let main = anchor_status_via_reader(reader, candidate.anchor.as_deref());
        let scenario_text = candidate
            .failure_scenario
            .as_ref()
            .and_then(|scenario| scenario.anchor.as_deref());
        let scenario = anchor_status_via_reader(reader, scenario_text);
        match admit(candidate, &main, &scenario) {
            Ok(Admission::Admissible(admissible)) => {
                assert_eq!(admissible.title(), TITLE);
                "admissible".to_string()
            }
            Ok(Admission::Hypothesis(line)) => line,
            Err(invalid) => panic!("unexpected rejection {}", invalid.code()),
        }
    }

    fn observe_anchor(reader: &dyn RepositoryReader, anchor: &str) -> String {
        observe(reader, candidate(Some(anchor)))
    }

    fn unresolved_line(anchor: &str) -> String {
        format!(
            "[unanchored] {TITLE} | anchor={anchor} | gates=Tests | evidence=E-1 | reasons=anchor-unresolved"
        )
    }

    fn malformed_line(anchor: &str) -> String {
        format!(
            "[unanchored] {TITLE} | anchor={anchor} | gates=Tests | evidence=E-1 | reasons=anchor-malformed"
        )
    }

    /// `<tmp>/project` (the audited root) and a sibling `<tmp>/outside` holding
    /// files with plenty of lines, so a confinement leak would resolve.
    struct Layout {
        _tmp: TempDir,
        project: PathBuf,
        outside: PathBuf,
    }

    impl Layout {
        fn new() -> Self {
            let tmp = tempdir().unwrap();
            let project = tmp.path().join("project");
            let outside = tmp.path().join("outside");
            fs::create_dir_all(project.join("src")).unwrap();
            fs::create_dir_all(&outside).unwrap();
            fs::write(outside.join("secret.rs"), "1\n2\n3\n4\n5\n").unwrap();
            fs::write(outside.join("x.rs"), "1\n2\n3\n4\n5\n").unwrap();
            Layout {
                _tmp: tmp,
                project,
                outside,
            }
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            fs::write(self.project.join(rel), bytes).unwrap();
        }

        fn reader(&self) -> FsRepositoryReader {
            FsRepositoryReader::new(&self.project).unwrap()
        }
    }

    // --- Literal cases of tasks.md, Task 4 ---------------------------------------

    #[test]
    fn valid_range_is_resolved() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n4\n5\n");
        let reader = layout.reader();
        assert_eq!(observe_anchor(&reader, "src/a.rs:2-5"), "admissible");
        assert_eq!(observe_anchor(&reader, "src/a.rs:5"), "admissible");
        assert_eq!(observe_anchor(&reader, "src/a.rs:1"), "admissible");
    }

    #[test]
    fn range_beyond_the_last_line_is_unresolved() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n4\n5\n");
        let reader = layout.reader();
        for anchor in ["src/a.rs:2-6", "src/a.rs:6", "src/a.rs:6-9"] {
            assert_eq!(observe_anchor(&reader, anchor), unresolved_line(anchor));
        }
    }

    #[test]
    fn last_line_with_trailing_newline() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n");
        let reader = layout.reader();
        assert_eq!(observe_anchor(&reader, "src/a.rs:3"), "admissible");
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:4"),
            unresolved_line("src/a.rs:4")
        );
    }

    #[test]
    fn last_line_without_trailing_newline() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3");
        let reader = layout.reader();
        assert_eq!(observe_anchor(&reader, "src/a.rs:3"), "admissible");
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:4"),
            unresolved_line("src/a.rs:4")
        );
    }

    #[test]
    fn crlf_line_endings() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\r\n2\r\n3\r\n");
        let reader = layout.reader();
        assert_eq!(observe_anchor(&reader, "src/a.rs:3"), "admissible");
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:4"),
            unresolved_line("src/a.rs:4")
        );
    }

    #[test]
    fn lone_carriage_return_does_not_end_a_line() {
        // `str::lines()` defines the count (L-6).
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\r2\r3");
        let reader = layout.reader();
        assert_eq!(observe_anchor(&reader, "src/a.rs:1"), "admissible");
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:2"),
            unresolved_line("src/a.rs:2")
        );
    }

    #[test]
    fn empty_file_is_unresolved() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"");
        let reader = layout.reader();
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:1"),
            unresolved_line("src/a.rs:1")
        );
    }

    #[test]
    fn missing_file_is_unresolved() {
        let layout = Layout::new();
        let reader = layout.reader();
        assert_eq!(
            observe_anchor(&reader, "src/missing.rs:1"),
            unresolved_line("src/missing.rs:1")
        );
    }

    #[test]
    fn directory_is_unresolved() {
        let layout = Layout::new();
        fs::create_dir(layout.project.join("src/a.rs")).unwrap();
        let reader = layout.reader();
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:1"),
            unresolved_line("src/a.rs:1")
        );
    }

    #[test]
    fn non_utf8_file_is_unresolved() {
        let layout = Layout::new();
        layout.write("src/a.rs", &[0xff, 0xfe, b'\n', b'x', b'\n']);
        let reader = layout.reader();
        assert_eq!(
            observe_anchor(&reader, "src/a.rs:1"),
            unresolved_line("src/a.rs:1")
        );
    }

    #[cfg(unix)]
    #[test]
    fn valid_internal_symlink_is_resolved() {
        use std::os::unix::fs::symlink;
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n");
        symlink("a.rs", layout.project.join("src/alias.rs")).unwrap();
        symlink("src", layout.project.join("srcdir")).unwrap();
        let reader = layout.reader();
        assert_eq!(observe_anchor(&reader, "src/alias.rs:3"), "admissible");
        assert_eq!(observe_anchor(&reader, "srcdir/a.rs:3"), "admissible");
        assert_eq!(
            observe_anchor(&reader, "src/alias.rs:4"),
            unresolved_line("src/alias.rs:4")
        );
    }

    #[cfg(unix)]
    #[test]
    fn dangling_symlink_is_unresolved() {
        use std::os::unix::fs::symlink;
        let layout = Layout::new();
        symlink("missing.rs", layout.project.join("src/gone.rs")).unwrap();
        let reader = layout.reader();
        assert_eq!(
            observe_anchor(&reader, "src/gone.rs:1"),
            unresolved_line("src/gone.rs:1")
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_to_a_file_outside_is_unresolved() {
        use std::os::unix::fs::symlink;
        let layout = Layout::new();
        symlink(
            layout.outside.join("secret.rs"),
            layout.project.join("src/out.rs"),
        )
        .unwrap();
        let reader = layout.reader();
        // The outside file has 5 lines: only confinement keeps this unresolved.
        assert_eq!(
            observe_anchor(&reader, "src/out.rs:1"),
            unresolved_line("src/out.rs:1")
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_to_a_directory_outside_is_unresolved() {
        use std::os::unix::fs::symlink;
        let layout = Layout::new();
        symlink(&layout.outside, layout.project.join("ext")).unwrap();
        let reader = layout.reader();
        assert_eq!(
            observe_anchor(&reader, "ext/secret.rs:1"),
            unresolved_line("ext/secret.rs:1")
        );
    }

    #[test]
    fn invalid_grammar_is_malformed() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n");
        let reader = layout.reader();
        for anchor in [
            "/abs.rs:1",
            "../outside/secret.rs:1",
            "C:/a.rs:1",
            "C:\\a.rs:1",
            "src/a.rs:0",
            "src/a.rs:3-1",
            "src/a.rs",
        ] {
            assert_eq!(observe_anchor(&reader, anchor), malformed_line(anchor));
        }
    }

    /// Prepares one cause of an unresolved anchor in a fresh layout.
    type Setup = Box<dyn Fn(&Layout)>;

    /// The output does not reveal why an anchor is unresolved (R-21): the same
    /// anchor text gives a byte-identical entry for every cause.
    #[test]
    fn unresolved_causes_are_indistinguishable() {
        const ANCHOR: &str = "src/x.rs:2";
        let mut setups: Vec<(&str, Setup)> = vec![
            ("missing", Box::new(|_: &Layout| {})),
            (
                "out of range",
                Box::new(|l: &Layout| l.write("src/x.rs", b"only one line\n")),
            ),
            ("empty", Box::new(|l: &Layout| l.write("src/x.rs", b""))),
            (
                "directory",
                Box::new(|l: &Layout| fs::create_dir(l.project.join("src/x.rs")).unwrap()),
            ),
            (
                "not utf-8",
                Box::new(|l: &Layout| l.write("src/x.rs", &[0xff, b'\n', 0xfe, b'\n'])),
            ),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            setups.push((
                "dangling symlink",
                Box::new(|l: &Layout| symlink("missing.rs", l.project.join("src/x.rs")).unwrap()),
            ));
            setups.push((
                "symlink to a file outside",
                Box::new(|l: &Layout| {
                    symlink(l.outside.join("x.rs"), l.project.join("src/x.rs")).unwrap()
                }),
            ));
            setups.push((
                "symlink to a directory outside",
                Box::new(|l: &Layout| {
                    fs::remove_dir(l.project.join("src")).unwrap();
                    symlink(&l.outside, l.project.join("src")).unwrap()
                }),
            ));
        }
        let expected = unresolved_line(ANCHOR);
        for (cause, setup) in setups {
            let layout = Layout::new();
            setup(&layout);
            let reader = layout.reader();
            assert_eq!(observe_anchor(&reader, ANCHOR), expected, "{cause}");
        }
    }

    #[test]
    fn failure_scenario_anchor_is_checked_the_same_way() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n");
        layout.write("src/s.rs", b"1\n2\n");
        let reader = layout.reader();
        assert_eq!(
            observe(&reader, failure_candidate("src/a.rs:1", "src/s.rs:2")),
            "admissible"
        );
        assert_eq!(
            observe(&reader, failure_candidate("src/a.rs:1", "src/s.rs:3")),
            "[unanchored] Anchor check | anchor=src/a.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-anchor-unresolved"
        );
        assert_eq!(
            observe(&reader, failure_candidate("src/a.rs:1", "src/none.rs:1")),
            "[unanchored] Anchor check | anchor=src/a.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-anchor-unresolved"
        );
        assert_eq!(
            observe(&reader, failure_candidate("src/a.rs:1", "../outside/x.rs:1")),
            "[unanchored] Anchor check | anchor=src/a.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-missing"
        );
    }

    // --- Lexical check before the read (D-20), with a counting reader ------------

    /// A reader that records every call and answers `read_file` with a fixed
    /// result. It reads nothing from disk.
    struct CountingReader {
        answer: Result<String, CapabilityError>,
        reads: RefCell<Vec<(String, Option<LineRange>)>>,
    }

    impl CountingReader {
        fn new(answer: Result<String, CapabilityError>) -> Self {
            CountingReader {
                answer,
                reads: RefCell::new(Vec::new()),
            }
        }

        fn reads(&self) -> Vec<(String, Option<LineRange>)> {
            self.reads.borrow().clone()
        }
    }

    impl RepositoryReader for CountingReader {
        fn read_file(
            &self,
            path: &str,
            range: Option<LineRange>,
        ) -> Result<String, CapabilityError> {
            self.reads.borrow_mut().push((path.to_string(), range));
            self.answer.clone()
        }

        fn list_structure(
            &self,
            _path: &str,
            _depth: Option<Depth>,
        ) -> Result<Vec<String>, CapabilityError> {
            panic!("the anchor check must only call read_file");
        }

        fn resolve_ref(&self, _locator: &str) -> Result<bool, CapabilityError> {
            panic!("the anchor check must only call read_file");
        }
    }

    #[test]
    fn no_anchor_text_causes_no_read() {
        let reader = CountingReader::new(Ok("1\n".to_string()));
        let line = observe(&reader, candidate(None));
        assert!(line.ends_with("reasons=anchor-not-provided"), "{line}");
        assert!(reader.reads().is_empty());
    }

    #[test]
    fn invalid_grammar_causes_no_read() {
        let reader = CountingReader::new(Ok("1\n2\n3\n".to_string()));
        let invalid = [
            "/etc/passwd:1",
            "../outside.rs:1",
            "a/../../b.rs:1",
            "C:/a.rs:1",
            "\\\\server\\share\\a.rs:1",
            ":1",
            "a.rs:0",
            "a.rs",
        ];
        for anchor in invalid {
            assert_eq!(observe_anchor(&reader, anchor), malformed_line(anchor));
        }
        // A NUL in the path is rejected lexically too. (Through `admit` such a
        // main anchor text is rejected as `unrepresentable-text`, so only the
        // check itself is called here.)
        anchor_status_via_reader(&reader, Some("a\0b.rs:1"));
        assert!(reader.reads().is_empty(), "{:?}", reader.reads());
    }

    #[test]
    fn valid_grammar_causes_one_whole_file_read_of_the_exact_path() {
        let reader = CountingReader::new(Ok("1\n2\n3\n".to_string()));
        assert_eq!(observe_anchor(&reader, "src/a:b.rs:2-3"), "admissible");
        assert_eq!(reader.reads(), vec![("src/a:b.rs".to_string(), None)]);
    }

    #[test]
    fn every_reader_error_gives_the_same_unresolved_anchor() {
        let errors = [
            CapabilityError::Unavailable,
            CapabilityError::NotPermitted,
            CapabilityError::NotFound("src/a.rs".to_string()),
            CapabilityError::Failed("read failed: secret detail".to_string()),
        ];
        for error in errors {
            let reader = CountingReader::new(Err(error.clone()));
            let line = observe_anchor(&reader, "src/a.rs:1");
            assert_eq!(line, unresolved_line("src/a.rs:1"), "{error:?}");
            assert!(!line.contains("secret detail"));
            assert_eq!(reader.reads().len(), 1);
        }
    }

    // --- Read-only: the audited tree is left unchanged (F-11, R-23) --------------

    /// Every entry under `root`, without following symlinks: its relative path,
    /// kind, and file bytes or symlink target.
    fn snapshot(root: &Path) -> Vec<(PathBuf, String)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                let meta = fs::symlink_metadata(&path).unwrap();
                if meta.file_type().is_symlink() {
                    let target = fs::read_link(&path).unwrap();
                    out.push((rel, format!("symlink {}", target.display())));
                } else if meta.is_dir() {
                    out.push((rel, "dir".to_string()));
                    walk(root, &path, out);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    out.push((rel, format!("file {bytes:?}")));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out.sort();
        out
    }

    #[test]
    fn anchor_checks_leave_the_tree_unchanged() {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n");
        layout.write("src/bad.rs", &[0xff, b'\n']);
        fs::create_dir(layout.project.join("src/dir")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink("a.rs", layout.project.join("src/alias.rs")).unwrap();
            symlink("missing.rs", layout.project.join("src/gone.rs")).unwrap();
            symlink(
                layout.outside.join("secret.rs"),
                layout.project.join("src/out.rs"),
            )
            .unwrap();
        }
        let tmp_root = layout.project.parent().unwrap().to_path_buf();
        let before = snapshot(&tmp_root);

        let reader = layout.reader();
        for anchor in [
            "src/a.rs:2",
            "src/a.rs:9",
            "src/bad.rs:1",
            "src/dir:1",
            "src/alias.rs:1",
            "src/gone.rs:1",
            "src/out.rs:1",
            "src/missing.rs:1",
            "../outside/secret.rs:1",
        ] {
            observe_anchor(&reader, anchor);
        }
        observe(&reader, failure_candidate("src/a.rs:1", "src/a.rs:3"));

        assert_eq!(snapshot(&tmp_root), before);
    }

    // =========================================================================
    // Task 6: synthesize_hypotheses with injected candidates (F-9, F-10, F-12,
    // F-14). The candidates are synthetic; nothing here shows that FIRA
    // produces findings.
    // =========================================================================

    use super::synthesize_hypotheses;
    use crate::cli::AdapterError;

    /// The closed code set of R-34.
    const CLOSED_CODES: [&str; 5] = [
        "title-blank",
        "title-too-long",
        "prohibited-language",
        "unrepresentable-text",
        "admissible-without-publication-route",
    ];

    fn titled(title: &str, anchor: Option<&str>) -> FindingCandidate {
        FindingCandidate {
            title: title.to_string(),
            ..candidate(anchor)
        }
    }

    /// A candidate that becomes a hypothesis: no main anchor.
    fn hypothesis_candidate(title: &str) -> FindingCandidate {
        titled(title, None)
    }

    /// A candidate that is admissible against a project where `src/a.rs` has
    /// at least one line.
    fn admissible_candidate(title: &str) -> FindingCandidate {
        titled(title, Some("src/a.rs:1"))
    }

    /// A candidate rejected for `safe` in its category (title reportable).
    fn rejected_candidate(title: &str) -> FindingCandidate {
        FindingCandidate {
            category: "safe handling".to_string(),
            ..titled(title, None)
        }
    }

    fn project_with_a() -> Layout {
        let layout = Layout::new();
        layout.write("src/a.rs", b"1\n2\n3\n");
        layout
    }

    fn admission_message(result: Result<Vec<String>, AdapterError>) -> String {
        match result {
            Err(AdapterError::Admission(message)) => message,
            Err(other) => panic!("expected AdapterError::Admission, got {other:?}"),
            Ok(entries) => panic!("expected an admission error, got Ok({entries:?})"),
        }
    }

    fn entries(result: Result<Vec<String>, AdapterError>) -> Vec<String> {
        match result {
            Ok(entries) => entries,
            Err(error) => panic!("expected Ok, got {error:?}"),
        }
    }

    /// The `(code, title)` of every problem line of a message.
    fn problem_lines(message: &str) -> Vec<(String, String)> {
        message
            .lines()
            .skip(1)
            .map(|line| {
                let body = line.strip_prefix("- ").expect("problem line prefix");
                let (code, title) = body.split_once(": ").expect("code: title");
                (code.to_string(), title.to_string())
            })
            .collect()
    }

    /// Every permutation of `0..n` (Heap's algorithm).
    fn index_permutations(n: usize) -> Vec<Vec<usize>> {
        fn heap(k: usize, items: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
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
        let mut items: Vec<usize> = (0..n).collect();
        let mut out = Vec::new();
        heap(n, &mut items, &mut out);
        out
    }

    #[test]
    fn empty_batch_gives_no_hypothesis_and_reads_nothing() {
        let reader = CountingReader::new(Ok("1\n".to_string()));
        assert_eq!(
            entries(synthesize_hypotheses(&reader, vec![])),
            Vec::<String>::new()
        );
        assert!(reader.reads().is_empty());
    }

    #[test]
    fn hypotheses_only_are_returned_ordered_and_deduplicated() {
        let layout = project_with_a();
        let reader = layout.reader();
        let batch = vec![
            hypothesis_candidate("Zeta"),
            hypothesis_candidate("Alpha"),
            hypothesis_candidate("Alpha"),
            titled("Mid", Some("src/a.rs:9")),
        ];
        assert_eq!(
            entries(synthesize_hypotheses(&reader, batch)),
            vec![
                "[unanchored] Alpha | anchor=none | gates=Tests | evidence=E-1 | reasons=anchor-not-provided".to_string(),
                "[unanchored] Mid | anchor=src/a.rs:9 | gates=Tests | evidence=E-1 | reasons=anchor-unresolved".to_string(),
                "[unanchored] Zeta | anchor=none | gates=Tests | evidence=E-1 | reasons=anchor-not-provided".to_string(),
            ]
        );
    }

    #[test]
    fn admissible_candidate_is_an_error_with_its_verbatim_title() {
        let layout = project_with_a();
        let reader = layout.reader();
        let title = "  Worker   retries  ";
        let message = admission_message(synthesize_hypotheses(
            &reader,
            vec![admissible_candidate(title)],
        ));
        assert_eq!(
            message,
            format!(
                "finding admission rejected 1 candidate(s):\n- admissible-without-publication-route: {title}"
            )
        );
    }

    #[test]
    fn rejected_candidate_is_an_error_with_its_code() {
        let reader = CountingReader::new(Ok("1\n".to_string()));
        let message = admission_message(synthesize_hypotheses(
            &reader,
            vec![rejected_candidate("Category issue")],
        ));
        assert_eq!(
            message,
            "finding admission rejected 1 candidate(s):\n- prohibited-language: Category issue"
        );
    }

    #[test]
    fn every_problem_is_listed_in_the_exact_format() {
        let layout = project_with_a();
        let reader = layout.reader();
        let batch = vec![
            rejected_candidate("Beta"),
            admissible_candidate("Alpha"),
            titled("   ", None),
            rejected_candidate("Alpha"),
            admissible_candidate("Beta"),
        ];
        assert_eq!(
            admission_message(synthesize_hypotheses(&reader, batch)),
            "finding admission rejected 5 candidate(s):\n\
             - title-blank: (title omitted)\n\
             - admissible-without-publication-route: Alpha\n\
             - prohibited-language: Alpha\n\
             - admissible-without-publication-route: Beta\n\
             - prohibited-language: Beta"
        );
    }

    #[test]
    fn result_does_not_depend_on_input_order() {
        let layout = project_with_a();
        let reader = layout.reader();

        let ok_batch = |i: usize| match i {
            0 => hypothesis_candidate("C"),
            1 => hypothesis_candidate("A"),
            2 => titled("B", Some("src/a.rs:9")),
            _ => hypothesis_candidate("A"),
        };
        let reference = entries(synthesize_hypotheses(
            &reader,
            (0..4).map(ok_batch).collect(),
        ));
        for order in index_permutations(4) {
            let batch = order.into_iter().map(ok_batch).collect();
            assert_eq!(entries(synthesize_hypotheses(&reader, batch)), reference);
        }

        let err_batch = |i: usize| match i {
            0 => rejected_candidate("B"),
            1 => admissible_candidate("A"),
            2 => titled("x|y", None),
            3 => hypothesis_candidate("H"),
            _ => admissible_candidate("A"),
        };
        let reference = admission_message(synthesize_hypotheses(
            &reader,
            (0..5).map(err_batch).collect(),
        ));
        for order in index_permutations(5) {
            let batch = order.into_iter().map(err_batch).collect();
            assert_eq!(
                admission_message(synthesize_hypotheses(&reader, batch)),
                reference
            );
        }
    }

    #[test]
    fn a_problem_discards_every_hypothesis_of_the_batch() {
        // F-14 / R-33a: the valid hypotheses do not reach the message.
        let layout = project_with_a();
        let reader = layout.reader();
        let batch = vec![
            hypothesis_candidate("HypothesisOnlyOne"),
            titled("HypothesisOnlyTwo", Some("src/a.rs:9")),
            rejected_candidate("Problem"),
        ];
        let message = admission_message(synthesize_hypotheses(&reader, batch));
        assert_eq!(
            message,
            "finding admission rejected 1 candidate(s):\n- prohibited-language: Problem"
        );
        for absent in [
            "HypothesisOnly",
            "[unanchored]",
            "[anchored-insufficient]",
            "reasons=",
        ] {
            assert!(!message.contains(absent), "{absent}: {message}");
        }
    }

    #[test]
    fn title_is_omitted_for_every_title_cause() {
        // F-12.1: (title, expected code); the title never reaches the message.
        let long = "T".repeat(201);
        let cases: Vec<(String, &str)> = vec![
            (String::new(), "title-blank"),
            ("   ".to_string(), "title-blank"),
            (long, "title-too-long"),
            ("Looks correct here".to_string(), "prohibited-language"),
            ("Looks safe here".to_string(), "prohibited-language"),
            ("Pipe|title".to_string(), "unrepresentable-text"),
            ("Control\u{7}title".to_string(), "unrepresentable-text"),
            ("Line\u{2028}sep".to_string(), "unrepresentable-text"),
        ];
        let reader = CountingReader::new(Ok("1\n".to_string()));
        for (title, code) in cases {
            let message =
                admission_message(synthesize_hypotheses(&reader, vec![titled(&title, None)]));
            assert_eq!(
                message,
                format!("finding admission rejected 1 candidate(s):\n- {code}: (title omitted)"),
                "{title:?}"
            );
            if !title.trim().is_empty() {
                assert!(!message.contains(title.as_str()), "{title:?}");
            }
        }
    }

    #[test]
    fn title_is_present_when_another_field_causes_the_rejection() {
        // F-12.2: (case, candidate, expected code).
        let with_scenario = |trigger: &str, consequence: &str| FindingCandidate {
            failure_scenario: Some(FailureScenarioInput {
                anchor: None,
                trigger: trigger.to_string(),
                consequence: consequence.to_string(),
            }),
            ..titled("Present", None)
        };
        let with_ref = |ref_id: &str| {
            let mut c = titled("Present", None);
            c.evidence[0].ref_id = IdRef(ref_id.to_string());
            c
        };
        let cases: Vec<(&str, FindingCandidate, &str)> = vec![
            (
                "category",
                FindingCandidate {
                    category: "safe".to_string(),
                    ..titled("Present", None)
                },
                "prohibited-language",
            ),
            (
                "claim",
                {
                    let mut c = titled("Present", None);
                    c.mappings[0].claim = "is correct".to_string();
                    c
                },
                "prohibited-language",
            ),
            (
                "unverified_remainder",
                {
                    let mut c = titled("Present", None);
                    c.mappings[0].sufficiency = Sufficiency::Insufficient;
                    c.mappings[0].unverified_remainder = Some("not safe".to_string());
                    c
                },
                "prohibited-language",
            ),
            ("trigger", with_scenario("safe", "c"), "prohibited-language"),
            (
                "consequence",
                with_scenario("t", "correct"),
                "prohibited-language",
            ),
            ("empty ref_id", with_ref(""), "unrepresentable-text"),
            (
                "ref_id with comma",
                with_ref("E-1,E-2"),
                "unrepresentable-text",
            ),
            ("ref_id with pipe", with_ref("E|1"), "unrepresentable-text"),
            (
                "ref_id with control",
                with_ref("E\n1"),
                "unrepresentable-text",
            ),
            (
                "anchor text",
                titled("Present", Some("src/a|b.rs:1")),
                "unrepresentable-text",
            ),
        ];
        let reader = CountingReader::new(Ok("1\n".to_string()));
        for (case, candidate, code) in cases {
            let message = admission_message(synthesize_hypotheses(&reader, vec![candidate]));
            assert_eq!(
                message,
                format!("finding admission rejected 1 candidate(s):\n- {code}: Present"),
                "{case}"
            );
        }
    }

    #[test]
    fn sentinel_texts_never_reach_the_message() {
        // F-12.3: distinctive texts in every non-reportable field, and in a
        // title that is not reportable. Only the code and reportable titles
        // ("Reportable ...") may appear.
        let layout = project_with_a();
        let reader = layout.reader();
        let sentinel_fields = |title: &str| {
            let mut c = FindingCandidate {
                title: title.to_string(),
                category: "SENTINEL_CATEGORY".to_string(),
                gates_affected: vec![GateName::FailureRecovery],
                anchor: Some("src/SENTINEL_ANCHOR.rs:1".to_string()),
                failure_scenario: Some(FailureScenarioInput {
                    anchor: Some("src/SENTINEL_SCENARIO.rs:1".to_string()),
                    trigger: "SENTINEL_TRIGGER".to_string(),
                    consequence: "SENTINEL_CONSEQUENCE".to_string(),
                }),
                ..candidate(None)
            };
            c.evidence[0].ref_id = IdRef("SENTINEL_REF".to_string());
            c.evidence[0].locator = "SENTINEL_LOCATOR".to_string();
            c.mappings[0].claim = "SENTINEL_CLAIM".to_string();
            c.mappings[0].relevant_span = "SENTINEL_SPAN".to_string();
            c.mappings[0].evidence_refs = vec![IdRef("SENTINEL_REF".to_string())];
            c
        };
        let batch = vec![
            // Title not reportable (prohibited word) + sentinels everywhere.
            sentinel_fields("SENTINEL_TITLE is safe"),
            // Rejected by the category, sentinels elsewhere.
            FindingCandidate {
                category: "SENTINEL_CATEGORY correct".to_string(),
                ..sentinel_fields("Reportable one")
            },
            // Rejected by the anchor text.
            FindingCandidate {
                anchor: Some("src/SENTINEL_ANCHOR|x.rs:1".to_string()),
                ..sentinel_fields("Reportable two")
            },
            // Rejected by a ref_id.
            {
                let mut c = sentinel_fields("Reportable three");
                c.evidence[0].ref_id = IdRef("SENTINEL_REF|x".to_string());
                c
            },
            // Rejected by the trigger and the claim.
            {
                let mut c = sentinel_fields("Reportable four");
                c.failure_scenario.as_mut().unwrap().trigger = "SENTINEL_TRIGGER safe".to_string();
                c.mappings[0].claim = "SENTINEL_CLAIM correct".to_string();
                c
            },
            // A valid hypothesis carrying sentinels (discarded on error).
            sentinel_fields("Reportable five"),
        ];
        let message = admission_message(synthesize_hypotheses(&reader, batch));
        assert!(!message.contains("SENTINEL"), "{message}");
        assert_eq!(
            message,
            "finding admission rejected 5 candidate(s):\n\
             - prohibited-language: (title omitted)\n\
             - prohibited-language: Reportable four\n\
             - prohibited-language: Reportable one\n\
             - unrepresentable-text: Reportable three\n\
             - unrepresentable-text: Reportable two"
        );
    }

    #[test]
    fn every_reachable_code_belongs_to_the_closed_set() {
        // F-12.4: one candidate per reachable code, all in one batch.
        let layout = project_with_a();
        let reader = layout.reader();
        let batch = vec![
            titled(" ", None),
            titled(&"x".repeat(201), None),
            rejected_candidate("Language"),
            titled("Pipe|", None),
            admissible_candidate("Admissible"),
        ];
        let message = admission_message(synthesize_hypotheses(&reader, batch));
        let codes: Vec<String> = problem_lines(&message)
            .into_iter()
            .map(|(code, _)| code)
            .collect();
        for code in &codes {
            assert!(CLOSED_CODES.contains(&code.as_str()), "{code}");
        }
        let mut reached = codes.clone();
        reached.sort();
        reached.dedup();
        let mut closed: Vec<String> = CLOSED_CODES.iter().map(|c| c.to_string()).collect();
        closed.sort();
        assert_eq!(reached, closed, "every closed code is reachable: {message}");
    }

    #[test]
    fn anchors_are_checked_through_the_reader() {
        let layout = project_with_a();
        layout.write("src/s.rs", b"1\n2\n");
        let reader = layout.reader();

        // Main anchor resolved → admissible → error.
        let message = admission_message(synthesize_hypotheses(
            &reader,
            vec![admissible_candidate("Main resolved")],
        ));
        assert!(message.ends_with("- admissible-without-publication-route: Main resolved"));

        // Main anchor unresolved → hypothesis.
        assert_eq!(
            entries(synthesize_hypotheses(&reader, vec![titled("Main out", Some("src/a.rs:4"))])),
            vec!["[unanchored] Main out | anchor=src/a.rs:4 | gates=Tests | evidence=E-1 | reasons=anchor-unresolved".to_string()]
        );

        // Failure-scenario anchor resolved → admissible → error.
        let message = admission_message(synthesize_hypotheses(
            &reader,
            vec![FindingCandidate {
                title: "Scenario resolved".to_string(),
                ..failure_candidate("src/a.rs:1", "src/s.rs:2")
            }],
        ));
        assert!(message.ends_with("- admissible-without-publication-route: Scenario resolved"));

        // Failure-scenario anchor unresolved → hypothesis.
        assert_eq!(
            entries(synthesize_hypotheses(
                &reader,
                vec![FindingCandidate {
                    title: "Scenario out".to_string(),
                    ..failure_candidate("src/a.rs:1", "src/s.rs:3")
                }]
            )),
            vec!["[unanchored] Scenario out | anchor=src/a.rs:1 | gates=FailureRecovery | evidence=E-1 | reasons=failure-scenario-anchor-unresolved".to_string()]
        );
    }

    #[test]
    fn reads_follow_d20_order() {
        // A malformed anchor is never read.
        let reader = CountingReader::new(Ok("1\n".to_string()));
        entries(synthesize_hypotheses(
            &reader,
            vec![titled("M", Some("../x.rs:1"))],
        ));
        assert!(reader.reads().is_empty());

        // A candidate rejected for its title still had its valid anchors read:
        // the read precedes the D-15 validations (D-20, L-17).
        let reader = CountingReader::new(Ok("1\n".to_string()));
        admission_message(synthesize_hypotheses(
            &reader,
            vec![titled("is safe", Some("src/a.rs:1"))],
        ));
        assert_eq!(reader.reads(), vec![("src/a.rs".to_string(), None)]);

        // Both anchors of a failure-class candidate, main first.
        let reader = CountingReader::new(Ok("1\n2\n".to_string()));
        admission_message(synthesize_hypotheses(
            &reader,
            vec![failure_candidate("src/a.rs:1", "src/s.rs:2")],
        ));
        assert_eq!(
            reader.reads(),
            vec![
                ("src/a.rs".to_string(), None),
                ("src/s.rs".to_string(), None)
            ]
        );
    }

    #[test]
    fn synthesis_leaves_the_tree_unchanged() {
        let layout = project_with_a();
        let tmp_root = layout.project.parent().unwrap().to_path_buf();
        let before = snapshot(&tmp_root);
        let reader = layout.reader();
        let _ = synthesize_hypotheses(
            &reader,
            vec![
                admissible_candidate("A"),
                hypothesis_candidate("B"),
                rejected_candidate("C"),
                titled("D", Some("../outside/secret.rs:1")),
            ],
        );
        assert_eq!(snapshot(&tmp_root), before);
    }

    #[test]
    fn admission_error_displays_the_message_verbatim() {
        let message = "finding admission rejected 1 candidate(s):\n- title-blank: (title omitted)";
        assert_eq!(
            AdapterError::Admission(message.to_string()).to_string(),
            message
        );
    }
}
