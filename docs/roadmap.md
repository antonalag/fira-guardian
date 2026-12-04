# FIRA Guardian — Roadmap Index

> **Index only.** This document is a navigational, evidence-based summary. The
> **authoritative** tracking for each unit remains its own spec folder under
> `.kiro/specs/` (`requirements.md` / `design.md` / `tasks.md`). This index does
> **not** replace them, does **not** invent task IDs, and does **not** renumber
> or rewrite history. Frozen contract: `1.0-frozen+corr1-4` (unchanged).
>
> **Reconciliation update (post PR #13–#19).** Reference state: local `main` at
> `a2b4a87` (merge of PR #19), clean working tree. Derived **only from local Git
> history and local files**; remote state was not queried. `.kiro/` is
> git-ignored, so spec checkboxes and approvals are **not versioned** and
> evidence reports live outside the repo (`~/Documentos/workspace/fira-evidence/`).

Status vocabulary (evidence-per-acceptance-criterion standard):
- **Verified** — evidence supports every acceptance criterion.
- **Partial** — delivered, but at least one criterion is unmet or overstated.
- **Core-complete, integration-pending** — library logic delivered + tested, but
  not wired into the real audit path.
- **Unverified** — code merged and tests exist, but a per-AC pass has not been
  performed this phase (not a claim of incompleteness; a claim about evidence).

Two axes are kept separate from here on (an integrated PR does **not** by itself
show that every acceptance criterion or task is verified):
- **Integration** — the code is merged into `main` (observed in the local merge
  history).
- **Acceptance** — the spec's acceptance criteria were checked against evidence
  (spec `tasks.md` checkboxes and/or an evidence report). Spec checkboxes are
  never changed by this index.
Confidence tags: **[observed]** read from the cited file; **[inferred]** reasoned;
**[open]** not established.

---

## 1. Numbered tasks

| Task (authoritative spec) | Evidence-based status | Notes / evidence |
|---|---|---|
| task-01-foundation | Unverified | Workspace guards; not re-inspected per-AC this phase [open] |
| task-02-schemas | Unverified (strongly supported) | S1–S12 schemas + VR validator present [observed]; full corpus/VR-parity pass pending |
| task-04-core-domain | Unverified | Serde domain types present [observed]; AC pass pending |
| task-05-evidence-execution-interfaces | Unverified | `ExecutionResult`/evidence/S12 types present [observed]; AC pass pending |
| task-06-confidence-rubric | Partial (acceptance pass pending) | VR5 rubric + `RecomputeHook` impl present (`fira-core/src/confidence/mod.rs`) [observed]. **Now wired** into the audit path: `validate_report` in `fira-adapters/src/cli.rs` calls `ConfidenceRubric.recompute_confidence`, and `fira-cli` calls `run_audit` [observed]. Per-AC pass of task-06 not performed [open] |
| task-07-verdict-engine | Partial (strongly supported) | §11 engine present and called in `run_audit` [observed]. **VR7 now has an implementor** (`impl RecomputeHook for VerdictEngine`, `fira-core/src/verdict/mod.rs`), invoked by `validate_report` [observed]. `run_audit` still builds `findings` empty (`cli.rs`, `let findings = Vec::new()`), so the engine runs over gate states only [observed]. Adapter and `recompute_verdict` each use their own empty expectation-violation set; they are equivalent only while both are empty (vr-enforcement-wiring `requirements.md` O-13) [observed, spec]. Per-AC pass pending [open] |
| task-08-policy-profiles | Unverified | Five profiles present [observed]; AC pass pending |
| task-09-system-classification | Partial | CORE classifier faithful to design §4 [observed]; consuming `indicates_*` signals **not detected** by RUNTIME → advanced classes `--profile`-only (see §3.2). Unchanged by PR #13–#19 |
| task-10-runtime-cli | **Partial** | Discovery scope overstated (no CI/Dockerfile mechanism discovery); advanced-class signal detection absent (see §3.1, §3.2). Unchanged by PR #13–#19 |
| task-11-persistence | Unverified (strongly supported) | WS-1 external-workspace sink + 15 persistence tests observed green [observed] |
| task-12-reaudit-lifecycle | **Core-complete, integration-pending** | (unchanged; no `reconcile` call in `fira-cli`/`fira-adapters` as of `a2b4a87`) CORE `reconcile`/`decide` delivered + unit-tested [observed]; §2.2 flow wiring / AC-9 **not** demonstrated — `reconcile` not called by `fira-cli`/`fira-adapters`; adapter provider `prior: None` [observed]. Historical anomaly: lifecycle commit message says "Task 11" though the spec dir is `task-12-reaudit-lifecycle` — **noted, not rewritten** |
| task-13-kiro-adapter | Unverified | Kiro adapter merged [observed]; AC pass pending |
| task-14-execution-safety-bounds | Partial (strongly supported) | Bounded exec / 300s / timeout / non-terminating + tests [observed]; TIMEOUT coverage representation gap (see §3.3) |

## 2. Unnumbered slices
Integration = code merged in local `main`. Acceptance = per-AC evidence. A merged
PR is **not** treated as acceptance.

| Slice (authoritative spec) | PR | Integration | Acceptance / spec state | Notes |
|---|---|---|---|---|
| execution-gate-eval-slice | #13 [inferred] | Integrated | **Not verified per AC**: `tasks.md` 0/8 checked; header still "draft for review" [observed] | Execution-backed Build/Tests gates; scoped to two gates **by design** |
| fencing-invariant-property-slice | #14 [inferred] | Integrated | **Not verified per AC**: `tasks.md` 0/9 checked; header still "draft" [observed] | Single-property audit with **Option A UNVERIFIED ceiling — a deliberate design decision, not a defect** (spec §9.1); suite-pass is not property-exercised |
| surface-failed-mechanisms-slice | #15 [inferred] | Integrated | **Not verified per AC**: `tasks.md` 0/5 checked; header still "draft" [observed] | FAILED mechanisms surfaced as negative-evidence limitations; no gate/finding change **by design** |
| report-provenance-slice | #16 | Integrated | **Completed**: `tasks.md` 7/7 checked [observed] | Provenance fields (`created_at`, `determinism_inputs_hash`, via `assess_with_inputs_hash`). Spec header text still says "NOT AUTHORIZED" (documentation not refreshed) [observed]. Hash is produced but **not verified** by any code (vr-enforcement-wiring O-12) [observed, spec] |
| vr-enforcement-wiring-slice | #17 | Integrated: `validate_report` (`run_vrs` + VR5 + VR7) is called from `run_audit` (`cli.rs`) [observed] | **Documentation pending**: `tasks.md` 0/9 checked (incl. Task 0 precondition) and header "NOT AUTHORIZED" [observed]. Not marked complete here | Per-task and per-AC pass not recorded. Hash verification and a shared expectation-violation source are out of its scope (spec O-12/O-13) |
| failure-classification-slice | #18, #19 | Integrated (#18 code; #19 TypeScript tests) | **Completed**: `tasks.md` Tasks 0–7 checked; Task 7 verification report delivered [observed]. **P-3 CLOSED** (`failure-classification-slice/requirements.md §9`) with evidence in `fira-evidence/failure-classification-slice/p-3-kiro-e2e/report.md` [observed]; the P-3 tests reached `main` through PR #19 (`e70f7aa`) [observed] | Closure is **limited** to the exercised INFRA scenario (`ProgramNotFound`, `make`, Linux/Unix). Not covered: `ProgramNotExecutable`, `ProjectPathUnavailable`, `Other`, Markdown projection, independent schema validation, `tsc`, full Rust gate in that phase. **P-2 remains open** (BLOCKED(INFRA) and ERROR(APP) have no producer, L-4/L-7). `tasks.md` header still says Task 7 is `[ ]`/not authorized while its box is `[x]` (stale header, not edited) [observed] |
| phase0-reconciliation-slice | — | Documentation only | `tasks.md` 4/5; Task 5 (human diff review) unchecked [observed] | Origin of this index (+ `docs/validation/README.md`) |

PR-to-slice mapping for #13, #14 and #15 is **[inferred]**: it rests on local
merge-commit branch names (`feature/ktask-15-execution-gate-eval-slice`,
`feature/task-16-fencing-invariant-property-slice`,
`feature/task-17-surface-failed-mechanisms-slice`) and commit subjects. The diff
of each PR was **not** checked against its spec, and PR numbers come from local
merge-commit text, not from the remote.

Not verified by this update: no tests, builds or checks were run; test results
for PR #13–#19 are **not** re-established here.

> No historical checkbox is changed by Phase 0. Checking boxes in a task's own
> `tasks.md` requires a focused per-AC pass first (the §Status standard above).

---

## 3. Reconciliation notes (Phase 0)

### 3.1 Discovery scope (Decision 1)
Delivered discovery parses **Cargo.toml, package.json scripts, Makefile targets**
only (`crates/fira-runtime/src/discovery.rs`) [observed]. The Task 10 spec text
additionally lists "CI/Dockerfile"; those parsers are **not implemented** and are
**deferred** (tracked in §4). Not a contract violation: the §6/S12 `source` enum
lists allowed sources, not a delivery mandate [inferred]. The frozen contract and
the Task 10 spec are **not** edited.

**Presence signals vs executable-mechanism discovery.** `detect_signals` sets
`has_dockerfile` (a `Dockerfile` exists) and `has_ci_config` (`.github`,
`.gitlab-ci.yml` or `.circleci` exists) as **presence-only booleans** in
`ClassificationSignals` [observed, `discovery.rs`]. They do **not** discover or
parse any executable mechanism: no CI or Dockerfile content is read, and no
CI/Dockerfile mechanism is offered to the execution interface. Mechanism
discovery for CI/Dockerfile remains **not implemented** and the READ +
EXECUTE_EXISTING boundary is unchanged.

### 3.2 Advanced-profile auto-classification gap (Decision 2)
`detect_signals` never sets `indicates_service` / `indicates_batch_job` /
`indicates_stateful_distribution` [observed], so auto-classification resolves only
to `library`, `cli_tool`, or `Undetermined`; the three advanced classes are
reachable **only via `--profile`**. Human confirm + `--profile` authority is
intact [observed]. Conservative detectors are a **review-gated proposal**
(slice `design.md §2.1`), not implemented.

### 3.3 TIMEOUT coverage (Decision 4 — Option X)
Contract §13 / S9 schema support `blocked_areas{area, blocking_condition,
execution_result_ref}`; the Task 14 spec expects TIMEOUT there; the delivered
`build_coverage` leaves `blocked_areas` empty and routes TIMEOUT + NOT_RUN into
`known_limitations` [observed]. This is a **spec-vs-code gap, not a contract
violation** (empty `blocked_areas` is schema-valid; semantics preserved)
[inferred]. **Phase 0 = Option X (document only).** Option Y (populate
`blocked_areas` for TIMEOUT) is optional future work (§4). No change made.

> **Post-PR #18 note.** `fira-adapters/src/cli.rs` now also populates
> `blocked_areas` (`infra_blocked_areas`) for results classified `INFRA_LEVEL`
> [observed]. Whether TIMEOUT is now represented in `blocked_areas` was **not
> re-verified** here; the TIMEOUT gap above stays **pending review**.

---

## 4. Cross-cutting work (dependency-ordered; items 1, 2 and 4 integrated, items 3, 5, 6, 7 NOT implemented)

Represented as **new unnumbered slices** (precedent: the delivered slices). **No
task IDs invented.** Item status below was updated after PR #13–#19; items 3, 5,
6 and 7 are still proposals with no spec folder and no code. Slice names that do
not appear here (e.g. any `structural-signals-slice`) are not roadmap items.

1. **report-provenance-slice** — **[Completed; integrated, PR #16.]** Real `created_at`; `determinism_inputs_hash`;
   accurate TIMEOUT/NOT_RUN/BLOCKED coverage (incl. the §3.3 Option-Y question).
   *Prereq:* none. *Acceptance:* identical hash across unchanged re-audits.
   *Status note:* the §3.3 TIMEOUT coverage question is **not** re-established
   here; see the §3.3 post-PR #18 note.
2. **vr-enforcement-wiring-slice** — **[Integrated, PR #17; spec tasks/approval documentation pending.]** Wire `run_vrs` + the VR5 confidence recompute
   into the CLI; ~~record that VR7 verdict recompute has no implementor yet~~
   (superseded: `VerdictEngine` implements `RecomputeHook` and is called by
   `validate_report` [observed]). *Prereq:* 1 (provenance fields exist for the
   validated report).
3. **discovery-and-signals-slice** — **[Proposed; not started. No spec folder; the local branch of that name has no commits beyond `main`'s history. Not ready: heuristic sign-off not given.]** CI/Dockerfile discovery (§3.1) + the
   review-gated `indicates_*` detectors (§3.2). *Prereq:* heuristic sign-off.
4. **failure-classification-slice** — **[Completed; integrated, PR #18 + #19; P-3 closed within its stated scope; P-2 open.]** APP/INFRA `ExecutionResult.classification`
   (§6); the prerequisite between an observed FAILED/TIMEOUT and a gate
   FAIL/finding. *Prereq:* 1–2 (both satisfied).
5. **finding-synthesis-slice** — **[Proposed; no spec, no code. `run_audit` still emits empty `findings`.]** Evidence→finding (P8) + justified gate evaluation
   beyond Build/Tests; fencing stays Option A/UNVERIFIED. *Prereq:* 4.
6. **reaudit-integration-slice** — **[Proposed; blocked by 5.]** Wire the delivered CORE `reconcile` into the
   CLI (§task-12). **Separate from finding synthesis** (Decision 6). *Prereq:* 5
   (findings must exist) + prior-report load/persist.
7. **narrative-divergence-slice** — **[Deferred.]** P7 narrative ingestion + divergence,
   after core evaluation is stable. *Prereq:* 5 (immutable blind observations).

Dependencies (as declared in the items above; the numbering is presentation
order only, **not** a technical dependency chain):
- Item 2 depends on item 1.
- Item 3 is independent of items 4 and 5 (failure-classification spec §10) and
  requires its own heuristic sign-off.
- Item 4 declares prerequisites 1–2, both satisfied; it is completed.
- Item 5 depends on item 4 (completed). It still requires its own spec and
  explicit approval.
- Item 6 depends on item 5 and on prior-report load/persist.
- Item 7 depends on item 5.
No other dependencies are asserted.
> Each cross-cutting slice, and the §3.2 signal heuristics, require explicit human
> approval before any code. This index only records them.

---

## 5. Invariants preserved (unchanged by Phase 0)

Frozen contract + `CONTRACT_VERSION`; schemas; READ + EXECUTE_EXISTING capability
boundary; blind-first; human risk acceptance; deterministic verdict semantics;
the 300s execution bound; the Option A fencing UNVERIFIED ceiling; deferral of
narrative/P7. See `docs/contract/frozen-mvp-contract.md` and
`docs/validation/README.md`.
