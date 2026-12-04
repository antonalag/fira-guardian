//! Finding admission, Part A (finding-synthesis-slice).
//!
//! Pure, deterministic CORE types for finding candidates and the lexical
//! grammar of their anchors. This module performs no filesystem, process,
//! clock or network access: the adapter reads an anchor's file through the
//! confined `RepositoryReader` and hands CORE only the resulting line count.
//!
//! A candidate is not a finding. Nothing here builds a `Finding`, assigns
//! confidence, severity or `release_impact`, or publishes anything.
//!
//! [`admit`] has three outcomes (R-2, R-4, R-10): a candidate that fails the
//! text validations is rejected ([`InvalidCandidate`]); a valid candidate that
//! meets every admission condition is [`Admission::Admissible`]; any other
//! valid candidate is an [`Admission::Hypothesis`] carrying its entry already
//! formatted for `coverage.unanchored_hypotheses` (`design.md §4`).
//!
//! Anchor grammar (R-18): `path:start` or `path:start-end`, split at the last
//! `:`. `start` and `end` are non-empty runs of ASCII digits with
//! `start >= 1` and `end >= start` (`path:start` means `end == start`). The
//! path is non-empty, relative (it does not begin with `/` or `\`, nor with a
//! Windows drive prefix: an ASCII letter, `:` and then `/` or `\`), contains
//! no NUL and has no `..` component (components split on `/` and `\`). Paths
//! containing an intermediate `:` are split at the last `:` (L-6).
//!
//! # Anchor status binding
//!
//! An [`AnchorStatus`] records the exact raw text it was computed for. [`admit`]
//! uses a status only if that text is byte-identical to the candidate's own
//! anchor text (main anchor, and the failure-scenario anchor when it is
//! evaluated). On a mismatch the state is recomputed from the candidate's text
//! with no line count, so it can never be resolved: absent text gives
//! `not provided`, invalid grammar gives `malformed`, anything else gives
//! `unresolved`. No new reason or rejection code exists for a mismatch; it is
//! indistinguishable from an unresolved anchor in the output (R-21).
//!
//! # Known limitations
//!
//! - The binding is by anchor text only. It prevents reusing a status computed
//!   for a different text, but it does not show that a status was computed in
//!   the same project context: two projects sharing an anchor text produce
//!   interchangeable statuses.
//! - `trigger` and `consequence` count as missing only when empty
//!   (`is_empty`); a whitespace-only text counts as present (R-2 c says
//!   "no vacíos"; only the title uses the blank criterion of R-10.1).
//! - Hypothesis entries have three accepted ambiguities (D-15 is not widened):
//!   a `ref_id` equal to `none` renders as `evidence=none`, like an empty list;
//!   a main anchor text equal to `none` renders as `anchor=none`, like an absent
//!   anchor (only the reasons tell them apart); and a title may itself begin
//!   with a prefix token such as `[anchored-insufficient]`, after the real
//!   prefix.

use crate::evidence::SupportMapping;
use crate::model::{EvidenceType, GateName, IdRef, Sufficiency};

#[cfg(test)]
mod tests;

/// Closed origin of a candidate's evidence (R-6, TRUST-1).
///
/// Only the auditor's own inspection and an execution result are
/// representable. Agent assertions, declared claims and narrative have no
/// variant, so they cannot be expressed as evidence.
#[derive(Debug)]
pub enum EvidenceOrigin {
    /// Evidence gathered by the auditor's own inspection of the project.
    AuditorInspection,
    /// Evidence taken from the result of running a project-declared mechanism.
    ExecutionResult,
}

/// One piece of evidence attached to a candidate.
#[derive(Debug)]
pub struct CandidateEvidence {
    /// Id referenced by `SupportMapping::evidence_refs`.
    pub ref_id: IdRef,
    pub evidence_type: EvidenceType,
    pub locator: String,
    pub valid: bool,
    pub origin: EvidenceOrigin,
}

/// Failure scenario supplied with a candidate of the failure class.
#[derive(Debug)]
pub struct FailureScenarioInput {
    /// Raw anchor text as given by the producer (grammar in the module docs).
    pub anchor: Option<String>,
    pub trigger: String,
    pub consequence: String,
}

/// A finding candidate as supplied by a producer (none exists in Part A).
///
/// It deliberately carries no epistemic state, confidence, severity,
/// `release_impact` or mandatory `Finding` texts (D-2, D-3).
#[derive(Debug)]
pub struct FindingCandidate {
    pub title: String,
    pub category: String,
    pub gates_affected: Vec<GateName>,
    /// Raw main anchor text as given by the producer.
    pub anchor: Option<String>,
    pub evidence: Vec<CandidateEvidence>,
    pub mappings: Vec<SupportMapping>,
    pub failure_scenario: Option<FailureScenarioInput>,
}

/// Lexically parsed anchor (private). Borrows the path from the raw text.
#[derive(Debug)]
struct Anchor<'a> {
    path: &'a str,
    start: usize,
    end: usize,
}

impl<'a> Anchor<'a> {
    /// Split `raw` at its last `:` into a path and a line range. Only the shape
    /// is checked here; the value rules live in [`Anchor::is_well_formed`].
    fn split(raw: &'a str) -> Option<Self> {
        let (path, range) = raw.rsplit_once(':')?;
        let (start, end) = match range.split_once('-') {
            Some((start, end)) => (parse_line(start)?, parse_line(end)?),
            None => {
                let line = parse_line(range)?;
                (line, line)
            }
        };
        Some(Anchor { path, start, end })
    }

    fn is_well_formed(&self) -> bool {
        self.start >= 1 && self.end >= self.start && is_relative_clean_path(self.path)
    }

    fn parse(raw: &'a str) -> Option<Self> {
        Anchor::split(raw).filter(Anchor::is_well_formed)
    }
}

/// A non-empty run of ASCII digits that fits in `usize`. Signs, spaces and any
/// other character are rejected (`str::parse` alone would accept a leading
/// `+`).
fn parse_line(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// `C:\...` or `C:/...` (any ASCII letter): an absolute Windows path.
fn has_windows_drive_prefix(path: &str) -> bool {
    matches!(
        path.as_bytes(),
        [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic()
    )
}

fn is_relative_clean_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.starts_with('\\')
        && !has_windows_drive_prefix(path)
        && !path.contains('\0')
        && !path.split(['/', '\\']).any(|component| component == "..")
}

/// The path of a well-formed anchor, or `None` if `raw` does not follow the
/// anchor grammar.
///
/// The adapter needs the path to read the file before calling [`anchor_status`];
/// CORE never reads it. A `None` here means no read is attempted.
pub fn anchor_path(raw: &str) -> Option<&str> {
    Anchor::parse(raw).map(|anchor| anchor.path)
}

/// Internal state of an anchor. Never exposed: callers observe it only through
/// the behavior of admission (D-17).
#[derive(Debug)]
enum AnchorState {
    NotProvided,
    Malformed,
    Unresolved,
    Resolved,
}

/// Opaque anchor status (D-17). It has no public state accessor; it is built
/// only by [`anchor_status`] and consumed by admission.
#[derive(Debug)]
pub struct AnchorStatus {
    state: AnchorState,
    /// Exact raw text the state was computed for (`None`: no anchor). Admission
    /// uses the state only for this same text (see the module docs).
    source: Option<String>,
}

/// The state of `raw` given its file's line count (rules on [`anchor_status`]).
fn anchor_state(raw: Option<&str>, line_count: Option<usize>) -> AnchorState {
    match raw {
        None => AnchorState::NotProvided,
        Some(raw) => match Anchor::parse(raw) {
            None => AnchorState::Malformed,
            Some(anchor) => match line_count {
                Some(lines) if anchor.end <= lines => AnchorState::Resolved,
                Some(_) | None => AnchorState::Unresolved,
            },
        },
    }
}

/// Run `f` on the state of `status` if it was computed for exactly `text`;
/// otherwise on the state recomputed from `text` with no line count, which is
/// never resolved.
fn with_bound_state<R>(
    status: &AnchorStatus,
    text: Option<&str>,
    f: impl FnOnce(&AnchorState) -> R,
) -> R {
    if status.source.as_deref() == text {
        f(&status.state)
    } else {
        f(&anchor_state(text, None))
    }
}

/// Status of an anchor given its raw text and the line count of its file.
///
/// - `raw == None` → not provided.
/// - `raw` does not follow the grammar → malformed (regardless of
///   `line_count`).
/// - `line_count == None` (the reader failed for any reason) or
///   `end > line_count` → unresolved. The cause is not recorded (R-21).
/// - Otherwise → resolved.
pub fn anchor_status(raw: Option<&str>, line_count: Option<usize>) -> AnchorStatus {
    AnchorStatus {
        state: anchor_state(raw, line_count),
        source: raw.map(str::to_string),
    }
}

// --- Admission -------------------------------------------------------------

/// A valid candidate that meets every admission condition (R-2).
///
/// A transient CORE value (R-8): it is not a finding and offers no publication
/// operation. Its only field is private, it has no public constructor (only
/// [`admit`] builds it) and its only accessor is [`AdmissibleCandidate::title`]
/// (D-18). It deliberately implements no `Clone`, `Default`, `Serialize`,
/// `Deserialize`, `From` or `Into<Finding>` (R-7, R-7a).
#[derive(Debug)]
pub struct AdmissibleCandidate {
    candidate: FindingCandidate,
}

impl AdmissibleCandidate {
    /// The candidate's title, exactly as supplied. It passed every validation.
    pub fn title(&self) -> &str {
        &self.candidate.title
    }
}

/// Outcome of [`admit`] for a valid candidate. No `Clone` (R-7a).
#[derive(Debug)]
pub enum Admission {
    /// Meets every admission condition. Part A has no publication route for it.
    Admissible(AdmissibleCandidate),
    /// Does not meet the admission conditions: the entry for
    /// `coverage.unanchored_hypotheses`, already formatted (`design.md §4`).
    Hypothesis(String),
}

/// Closed rejection causes (R-10), in evaluation order. Private.
#[derive(Debug)]
enum Rejection {
    TitleBlank,
    TitleTooLong,
    ProhibitedLanguage,
    UnrepresentableText,
}

impl Rejection {
    fn code(&self) -> &'static str {
        match self {
            Rejection::TitleBlank => "title-blank",
            Rejection::TitleTooLong => "title-too-long",
            Rejection::ProhibitedLanguage => "prohibited-language",
            Rejection::UnrepresentableText => "unrepresentable-text",
        }
    }
}

/// A rejected candidate (R-10): neither admissible nor a hypothesis. Opaque.
///
/// It exposes only the closed code of the first failed validation and the
/// title when it is reportable, that is, when the title itself passes every
/// title validation (R-34). No other candidate text is kept.
#[derive(Debug)]
pub struct InvalidCandidate {
    rejection: Rejection,
    title: Option<String>,
}

impl InvalidCandidate {
    /// Closed code of the first failed validation (R-34).
    pub fn code(&self) -> &'static str {
        self.rejection.code()
    }

    /// The candidate's title if it is reportable; `None` otherwise.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
}

/// Closed hypothesis reasons (R-14). Declaration order is the fixed listing
/// order. Private.
#[derive(Debug)]
enum Reason {
    AnchorNotProvided,
    AnchorMalformed,
    AnchorUnresolved,
    FailureScenarioMissing,
    FailureScenarioAnchorUnresolved,
    NoValidSufficientMapping,
}

impl Reason {
    fn code(&self) -> &'static str {
        match self {
            Reason::AnchorNotProvided => "anchor-not-provided",
            Reason::AnchorMalformed => "anchor-malformed",
            Reason::AnchorUnresolved => "anchor-unresolved",
            Reason::FailureScenarioMissing => "failure-scenario-missing",
            Reason::FailureScenarioAnchorUnresolved => "failure-scenario-anchor-unresolved",
            Reason::NoValidSufficientMapping => "no-valid-sufficient-mapping",
        }
    }

    /// Anchor and failure-scenario reasons select the `[unanchored]` prefix
    /// (R-13).
    fn is_anchoring(&self) -> bool {
        match self {
            Reason::AnchorNotProvided
            | Reason::AnchorMalformed
            | Reason::AnchorUnresolved
            | Reason::FailureScenarioMissing
            | Reason::FailureScenarioAnchorUnresolved => true,
            Reason::NoValidSufficientMapping => false,
        }
    }
}

/// Maximum title length in Unicode scalar values (R-10.2).
const MAX_TITLE_CHARS: usize = 200;

/// Prohibited adjudication words, as in VR9 (R-10.3).
const PROHIBITED_TOKENS: [&str; 2] = ["correct", "safe"];

/// Lowercase category tokens of the failure class (same set as VR2).
const FAILURE_CLASS_TOKENS: [&str; 3] = ["concurrency", "durability", "recovery"];

/// Gates of the failure class (same set as VR2).
const FAILURE_CLASS_GATES: [GateName; 3] = [
    GateName::Concurrency,
    GateName::PersistenceDurability,
    GateName::FailureRecovery,
];

/// Exact copy of the private `contains_word` criterion of VR9
/// (`validation/rules/vr09_language.rs`): ASCII-lowercase both sides; a match
/// counts only if it is preceded and followed by the start/end of the text or
/// a byte that is not ASCII alphanumeric. Kept identical on purpose (F-8a).
fn contains_word(haystack: &str, token: &str) -> bool {
    let hay = haystack.to_ascii_lowercase();
    let tok = token.to_ascii_lowercase();
    let bytes = hay.as_bytes();
    let mut start = 0;
    while let Some(pos) = hay[start..].find(&tok) {
        let idx = start + pos;
        let before_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let after = idx + tok.len();
        let after_ok = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = idx + tok.len();
    }
    false
}

fn has_prohibited_word(text: &str) -> bool {
    PROHIBITED_TOKENS
        .iter()
        .any(|token| contains_word(text, token))
}

/// Unicode category Cc (`char::is_control`) plus U+2028 and U+2029.
fn is_control(c: char) -> bool {
    c.is_control() || c == '\u{2028}' || c == '\u{2029}'
}

/// `|` or a control character: text that cannot be interpolated (R-10.4).
fn is_unrepresentable(text: &str) -> bool {
    text.chars().any(|c| c == '|' || is_control(c))
}

fn is_unrepresentable_ref_id(ref_id: &str) -> bool {
    ref_id.is_empty() || ref_id.contains(',') || is_unrepresentable(ref_id)
}

/// The title checks of R-10.1 to R-10.4, in order. Used both for rejection
/// and to decide whether a rejected candidate's title is reportable.
fn title_rejection(title: &str) -> Option<Rejection> {
    if title.trim().is_empty() {
        Some(Rejection::TitleBlank)
    } else if title.chars().count() > MAX_TITLE_CHARS {
        Some(Rejection::TitleTooLong)
    } else if has_prohibited_word(title) {
        Some(Rejection::ProhibitedLanguage)
    } else if is_unrepresentable(title) {
        Some(Rejection::UnrepresentableText)
    } else {
        None
    }
}

/// The validations of R-10 in order, stopping at the first failure. No text
/// is rewritten (R-11). Word checks never look at anchors, `ref_id`,
/// `locator` or `relevant_span`; `|`/control checks only look at the
/// interpolated components (R-10a).
fn validate(candidate: &FindingCandidate) -> Result<(), Rejection> {
    let title = candidate.title.as_str();

    // R-10.1, R-10.2.
    if title.trim().is_empty() {
        return Err(Rejection::TitleBlank);
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(Rejection::TitleTooLong);
    }

    // R-10.3: the six descriptive fields, in order.
    let mut descriptive: Vec<&str> = vec![title, candidate.category.as_str()];
    for mapping in &candidate.mappings {
        descriptive.push(mapping.claim.as_str());
        if let Some(remainder) = &mapping.unverified_remainder {
            descriptive.push(remainder.as_str());
        }
    }
    if let Some(scenario) = &candidate.failure_scenario {
        descriptive.push(scenario.trigger.as_str());
        descriptive.push(scenario.consequence.as_str());
    }
    if descriptive.into_iter().any(has_prohibited_word) {
        return Err(Rejection::ProhibitedLanguage);
    }

    // R-10.4: the interpolated components.
    let anchor_bad = candidate.anchor.as_deref().is_some_and(is_unrepresentable);
    let ref_id_bad = candidate
        .evidence
        .iter()
        .any(|evidence| is_unrepresentable_ref_id(&evidence.ref_id.0));
    if is_unrepresentable(title) || anchor_bad || ref_id_bad {
        return Err(Rejection::UnrepresentableText);
    }

    Ok(())
}

/// Failure class, decided exactly as VR2 and the confidence rubric decide it.
fn is_failure_class(candidate: &FindingCandidate) -> bool {
    let lower = candidate.category.to_ascii_lowercase();
    let category_hit = FAILURE_CLASS_TOKENS
        .iter()
        .any(|token| lower.contains(token));
    let gate_hit = candidate
        .gates_affected
        .iter()
        .any(|gate| FAILURE_CLASS_GATES.contains(gate));
    category_hit || gate_hit
}

/// A reference counts only if at least one evidence item has that `ref_id` and
/// every evidence item sharing it has `valid = true`, so an invalid item is
/// never hidden by a valid one with the same id.
fn is_valid_reference(candidate: &FindingCandidate, reference: &IdRef) -> bool {
    let mut matching = candidate
        .evidence
        .iter()
        .filter(|evidence| evidence.ref_id == *reference)
        .peekable();
    matching.peek().is_some() && matching.all(|evidence| evidence.valid)
}

/// R-2 (b): a SUFFICIENT mapping with non-empty `evidence_refs`, each of which
/// is a valid reference ([`is_valid_reference`]). Confidence plays no part
/// (R-3).
fn has_valid_sufficient_mapping(candidate: &FindingCandidate) -> bool {
    candidate.mappings.iter().any(|mapping| {
        mapping.sufficiency == Sufficiency::Sufficient
            && !mapping.evidence_refs.is_empty()
            && mapping
                .evidence_refs
                .iter()
                .all(|reference| is_valid_reference(candidate, reference))
    })
}

/// Every applicable reason, in the fixed order of R-14. Each anchor status is
/// used only for the candidate text it was computed for ([`with_bound_state`]).
fn reasons(
    candidate: &FindingCandidate,
    main_anchor: &AnchorStatus,
    scenario_anchor: &AnchorStatus,
) -> Vec<Reason> {
    let mut out = Vec::new();

    let main_reason = with_bound_state(
        main_anchor,
        candidate.anchor.as_deref(),
        |state| match state {
            AnchorState::NotProvided => Some(Reason::AnchorNotProvided),
            AnchorState::Malformed => Some(Reason::AnchorMalformed),
            AnchorState::Unresolved => Some(Reason::AnchorUnresolved),
            AnchorState::Resolved => None,
        },
    );
    out.extend(main_reason);

    // The failure-scenario anchor is evaluated only for a failure-class
    // candidate that has a scenario. `trigger`/`consequence` are missing only
    // when empty (R-2 c); whitespace-only text counts as present.
    if is_failure_class(candidate) {
        let (missing, unresolved) = match &candidate.failure_scenario {
            None => (true, false),
            Some(scenario) => {
                let texts_missing = scenario.trigger.is_empty() || scenario.consequence.is_empty();
                with_bound_state(
                    scenario_anchor,
                    scenario.anchor.as_deref(),
                    |state| match state {
                        AnchorState::NotProvided | AnchorState::Malformed => (true, false),
                        AnchorState::Unresolved => (texts_missing, true),
                        AnchorState::Resolved => (texts_missing, false),
                    },
                )
            }
        };
        if missing {
            out.push(Reason::FailureScenarioMissing);
        }
        if unresolved {
            out.push(Reason::FailureScenarioAnchorUnresolved);
        }
    }

    if !has_valid_sufficient_mapping(candidate) {
        out.push(Reason::NoValidSufficientMapping);
    }

    out
}

/// Serialized gate name (frozen contract §20; the serde form of `GateName`).
fn gate_name(gate: GateName) -> &'static str {
    match gate {
        GateName::Build => "Build",
        GateName::Tests => "Tests",
        GateName::Requirements => "Requirements",
        GateName::Correctness => "Correctness",
        GateName::FailureRecovery => "FailureRecovery",
        GateName::PersistenceDurability => "PersistenceDurability",
        GateName::Concurrency => "Concurrency",
        GateName::Security => "Security",
        GateName::Observability => "Observability",
        GateName::Documentation => "Documentation",
        GateName::OperationalReadiness => "OperationalReadiness",
    }
}

/// Byte-ordered, deduplicated, comma-joined list, or `none` when empty.
fn list_or_none(mut items: Vec<&str>) -> String {
    items.sort_unstable();
    items.dedup();
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(",")
    }
}

/// Hypothesis entry in the grammar of `design.md §4` (D-13):
///
/// `<prefix> <title> | anchor=<raw|none> | gates=<..|none> | evidence=<..|none> | reasons=<..>`
///
/// The prefix is `[unanchored]` if any anchor or failure-scenario reason
/// applies, else `[anchored-insufficient]` (R-13). The interpolated producer
/// texts (title, main anchor text, `ref_id`s) already passed R-10.4.
fn format_hypothesis(candidate: &FindingCandidate, reasons: &[Reason]) -> String {
    let prefix = if reasons.iter().any(Reason::is_anchoring) {
        "[unanchored]"
    } else {
        "[anchored-insufficient]"
    };
    let anchor = candidate.anchor.as_deref().unwrap_or("none");
    let gates = list_or_none(
        candidate
            .gates_affected
            .iter()
            .map(|gate| gate_name(*gate))
            .collect(),
    );
    let evidence = list_or_none(
        candidate
            .evidence
            .iter()
            .map(|evidence| evidence.ref_id.0.as_str())
            .collect(),
    );
    let reasons = reasons
        .iter()
        .map(Reason::code)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{prefix} {title} | anchor={anchor} | gates={gates} | evidence={evidence} | reasons={reasons}",
        title = candidate.title
    )
}

/// Admit a candidate (pure and deterministic, R-1).
///
/// `main_anchor` and `scenario_anchor` are the statuses the caller built with
/// [`anchor_status`] from the candidate's main anchor and failure-scenario
/// anchor texts. A status computed for a different text is not trusted: its
/// state is recomputed conservatively and is never resolved (module docs). The
/// candidate is taken by value so an admissible candidate can be held without
/// `Clone`.
///
/// 1. The validations of R-10 run first, in order; the first failure rejects
///    the candidate (`Err`), keeping the title only if it is reportable.
/// 2. Otherwise every applicable reason of R-14 is collected. No reason →
///    [`Admission::Admissible`]; any reason → [`Admission::Hypothesis`].
pub fn admit(
    candidate: FindingCandidate,
    main_anchor: &AnchorStatus,
    scenario_anchor: &AnchorStatus,
) -> Result<Admission, InvalidCandidate> {
    if let Err(rejection) = validate(&candidate) {
        let title = match title_rejection(&candidate.title) {
            None => Some(candidate.title),
            Some(_) => None,
        };
        return Err(InvalidCandidate { rejection, title });
    }

    let reasons = reasons(&candidate, main_anchor, scenario_anchor);
    if reasons.is_empty() {
        Ok(Admission::Admissible(AdmissibleCandidate { candidate }))
    } else {
        Ok(Admission::Hypothesis(format_hypothesis(
            &candidate, &reasons,
        )))
    }
}

// --- Ordering and problem message --------------------------------------------

/// Hypothesis entries in byte order, with byte-identical entries removed
/// (R-15, R-35). Entries that differ in any byte (case, whitespace) are kept.
///
/// The result depends only on the set of entries, not on their input order.
/// It does not check that the entries follow the grammar of `design.md §4`
/// (L-19): the entries are expected to come from [`Admission::Hypothesis`].
pub fn order_hypotheses(mut entries: Vec<String>) -> Vec<String> {
    // `Ord` for `String` compares the UTF-8 bytes.
    entries.sort_unstable();
    entries.dedup();
    entries
}

/// Line text for a problem whose title is not reportable (R-34).
const TITLE_OMITTED: &str = "(title omitted)";

/// The message of `AdapterError::Admission` (R-34, R-35); the signature is
/// fixed (D-19).
///
/// Each problem is `(title, code)`: `title` is `None` when it is not
/// reportable. The message is the header
/// `finding admission rejected <N> candidate(s):` followed by one line per
/// problem, `- <code>: <title>` or `- <code>: (title omitted)`, joined with
/// `\n` and with no trailing newline. `<N>` counts every problem. Lines are
/// ordered with every omitted title first, then present titles by bytes, then
/// codes by bytes. Repeated problems are kept, not deduplicated. The result does
/// not depend on the input order. An empty slice gives the header alone.
///
/// **It does not validate its arguments (D-19, L-19).** Any title and any code
/// are copied verbatim. The adapter contract (R-35a) guarantees that titles come
/// only from [`AdmissibleCandidate::title`] or [`InvalidCandidate::title`] and
/// codes only from [`InvalidCandidate::code`] or
/// `admissible-without-publication-route`; the type system does not enforce it.
pub fn problems_message(problems: &[(Option<&str>, &str)]) -> String {
    let mut sorted = problems.to_vec();
    sorted.sort_by_key(|(title, code)| (title.is_some(), title.unwrap_or(""), *code));
    let mut out = format!(
        "finding admission rejected {} candidate(s):",
        problems.len()
    );
    for (title, code) in sorted {
        out.push('\n');
        out.push_str("- ");
        out.push_str(code);
        out.push_str(": ");
        out.push_str(title.unwrap_or(TITLE_OMITTED));
    }
    out
}
