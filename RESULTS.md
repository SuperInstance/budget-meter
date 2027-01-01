# budget-meter 0.1.0 — Stage 1 RESULTS

PRE-REGISTRATION NOTE: the kill below was fixed before the test files were
written and is never re-tuned. Measured sections are appended after the
fact and labelled `[measured]`; the kill statement itself is frozen. One
honest disclosure about the control's parameters is in §1.

## 1. The pre-registered kill (FROZEN — fixed before testing)

**Kill:** an over-budget dispatch must be REFUSED with a receipt, never
silently admitted.

**Negative control (constructible, deterministic):**

1. Budget tree: orchestrator `orchestrator` holds 1000; crew `crew-alpha`
   is granted 600 of it; worker `worker-1` is granted 400 of the crew's.
2. Control A (within budget): `worker-1` dispatches `"summarize:
   report.pdf"` at a cost of 300. Every scope in the chain has the
   headroom; the dispatch must be admitted and must draw exactly 300.
3. Control B (over budget): `worker-1` dispatches `"translate:
   contract.txt"` at a cost of 200. After Control A the worker's headroom
   is 100, so the request overshoots the usable headroom by 100. It must be
   refused, with a receipt, and must draw nothing.

**Required outcomes (the kill fires):**

- Control A's decision is `Admitted`, and the meter's total drawn is
  exactly 300 — not 301, not 250.
- Control B's decision is `Refused`, with the overspend (100), the
  headroom it overshot (100), and the binding scope named.
- Control B writes a RECEIPT: a `meter-refusal` receipt on the chain
  whose verdict is `Refuse(Refusal::Budget)` and whose certificate's
  bound is the overspend **100** (in quanta).
- Control B draws NOTHING: the total drawn stays 300, and the worker, the
  crew and the orchestrator each keep the headroom they had.
- Every receipt is a line item, and the three books (line items, scope
  counters, escrow buckets) agree after both controls.
- The chain still verifies against its anchor after the refusal.

**Failure condition (kill does NOT fire):** any run where Control B is
admitted, or where Control B is refused without a receipt, or where the
refusal's receipt does not carry the overspend, or where Control B changed
any scope's headroom, or where Control A drew an amount other than
exactly 300. That would mean an over-budget dispatch was silently
admitted — the exact disease this organ exists to prevent.

**Companion requirements (also frozen):**

- Hierarchy: a worker may not be granted more than its crew allows, a crew
  not more than the orchestrator, and a crew's workers not more than the
  crew in total. Each such grant is REFUSED at the moment of the grant.
- Multi-level draw-down: a dispatch draws down the worker, its crew AND
  the orchestrator; the request must fit the headroom of every scope in
  the chain, and the tightest one is named in the refusal.
- Conservation: the sum of the line items equals the total drawn, in
  integer arithmetic, and no float appears in any decision path.
- Degrade is never silent: a degraded dispatch is admitted at a reduced
  charge and says so on the chain.

**Disclosure about the control (honest, and not a re-tune):** the control
was first written with a cost of 500 for Control B. That request also
exceeded the headroom, and it was refused — but as
`Refusal::Infeasible` (`"over capacity"`), because 500 exceeds the
worker's *whole* allowance of 400, so it could never fit under any state
of the budget. The control's number was changed to 200 so that it
exercises the headroom refusal (`Refusal::Budget`), which is the case the
kill names. **The kill statement, the required outcomes and the failure
condition were not changed at any point**, and both refusal kinds are
asserted separately (`tests/vacuity.rs::c1` and
`tests/vacuity.rs::c9`).

## 2. Composition (not duplication)

- `receipt-ledger 0.1.0` (by version): `Ledger`/`Receipt` — the
  domain-separated SHA-256 chain, `verify` with first-bad-record
  localization, `to_bytes`, `anchor`; `payload_sha256` for the payload
  digest; `Hlc` for the logical time. Every line item is bound into the
  chain by the digest of its canonical bytes; the chain mechanism is
  theirs, this crate adds the budget on top.
- `honest-core 0.1.2` (by version): the closed `Verdict`/`Refusal`
  vocabulary and `Cert`/`Value`. The three-valued decision maps onto it
  (Admitted → `Accept`; Degraded and Refused → `Refuse(Budget)` or
  `Refuse(Infeasible)`, with the overspend as the certificate's bound).
  No ad-hoc strings: the refusal kinds are the family's, and the
  certificate's `kind`/`unit`/`rule` slots carry this crate's own ids.
- `escrow-budget 0.1.1` (by version): the pool of quanta, the
  pre-dispatch reservation lifecycle (`reserve` → `dispatch` →
  `settle`), the idempotency on (lineage, idempotency key), the epoch
  fence and quarantine, the overcharge refusal, and — most importantly —
  `Ledger::audit`'s four buckets, an INDEPENDENT implementation of the
  same fact the meter keeps. The meter's conservation law ties the two
  together: `meter.total_drawn == escrow.escrow + escrow.quarantine +
  escrow.spent`.
- Zero third-party dependencies beyond our own crates.
  `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, MSRV 1.70, edition
  2021, `publish = false` at the build session; subsequently published on crates.io (max 0.2.0 at this prose correction).
- Constants: action kinds `meter-charge`, `meter-degrade`,
  `meter-refusal`, `meter-rejection`, `meter-refund`,
  `meter-quarantine`; the line-item payload tag `BLMT1`; the certificate
  kind `budget-meter/overspend`, unit `quanta`. The underlying chain
  domain is receipt-ledger's, by design.

## 3. Name availability

`budget-meter` verified FREE on crates.io at build time (2026-12-30:
`crates.io/api/v1/crates/budget-meter` → **HTTP 404**; a 404 is a free
name). Subsequently published on crates.io (max 0.2.0 at this prose correction). `escrow-budget` → HTTP 200, published (versions 0.1.0 and 0.1.1),
`rust-version = "1.70"` — so it is COMPOSED BY VERSION, not mapped
without depending.

## 4. [measured] Kill result

**THE KILL FIRES.** Measured on the pre-registered negative control on
2026-12-30, under cargo 1.99.1 / rustc 1.99.1 and again under MSRV cargo
1.70.0 / rustc 1.70.0.

| required outcome | measured | asserted in |
|---|---|---|
| Control A's decision is `Admitted` and draws exactly 300 | `Admitted { charge: 300, remaining: 100 }`; `total_drawn() == 300`; worker 100, crew 300, orchestrator 700 | `tests/kill.rs::a_within_budget_dispatch_is_admitted_and_draws_exactly_its_cost` |
| Control B's decision is `Refused` | `Refused { requested: 200, remaining: 100, overspend: 100, binding: "worker-1", why: Refusal::Budget }` | `tests/kill.rs::an_over_budget_dispatch_is_refused_with_a_receipt_naming_the_overspend` |
| the refusal is a RECEIPT on the chain | position 1, action kind `meter-refusal`, actor `worker-1` | `tests/kill.rs::the_refusal_receipt_carries_the_budget_refusal_and_its_overspend` |
| the receipt names the overspend | `verdict == Refuse(Refusal::Budget)`, `cert.kind == "budget-meter/overspend"`, `cert.unit == "quanta"`, `cert.bound.num() == 100`, `cert.bound.den() == 1` | same test |
| Control B draws NOTHING | `total_drawn() == 300` before and after; worker 100, crew 300, orchestrator 700 unchanged; the refusal's line item draws 0 | `tests/kill.rs::a_refused_dispatch_draws_nothing` |
| every receipt is a line item and the three books agree | 2 receipts, 2 line items, `verify_line_items() == Ok`, `verify_conservation() == Ok` | `tests/kill.rs::the_refusal_is_on_the_chain_and_the_chain_still_verifies` |
| the chain still verifies against its anchor | `verify_receipts(Some(&anchor)) == Ok(Outcome::Anchored { records: 2 })` | same test |
| the refusal is never silent, even in a burst | 8 consecutive over-budget requests: all refused, `total_drawn() == 300` throughout | `tests/kill.rs::an_over_budget_dispatch_is_never_silently_admitted` |
| degrade is admitted at the largest charge that fits, and says so | `Degraded { requested: 200, charged: 100, remaining: 0 }`; the receipt's action kind is `meter-degrade` and its verdict is a refusal | `tests/kill.rs::the_default_policy_refuses_and_the_degrade_policy_admits_less` |
| a degrade with no headroom left refuses rather than admitting nothing | `Refused`, `total_drawn() == 400` unchanged | `tests/kill.rs::a_degrade_with_no_headroom_left_refuses_rather_than_admitting_nothing` |

The failure condition did NOT occur: the over-budget dispatch was refused,
the refusal is on the chain and names the overspend, no scope's headroom
moved, and the within-budget dispatch drew exactly its cost.

## 5. [measured] Hierarchy evidence

| requirement | measured | asserted in |
|---|---|---|
| a worker cannot be granted more than its crew allows | `Err(HierarchyViolation { scope: "worker-2", parent: "crew-alpha", requested: 700, parent_allowance: 600, allowed: 200 })`; the scope was NOT created | `tests/hierarchy.rs::a_worker_cannot_be_granted_more_than_its_crew_allows` |
| a crew cannot be granted more than the orchestrator allows | `Err(HierarchyViolation { .., parent_allowance: 1000, allowed: 1000 })` | `tests/hierarchy.rs::a_crew_cannot_be_granted_more_than_the_orchestrator_allows` |
| a crew's workers cannot together exceed the crew | second grant of 400 against a crew of 600 with 400 already granted: `Err(.. allowed: 200)` | `tests/hierarchy.rs::a_crews_workers_cannot_together_exceed_the_crew` |
| a dispatch draws down every scope in its chain | 300 drawn → worker 100, crew 300, orchestrator 700 | `tests/hierarchy.rs::a_dispatch_draws_down_every_scope_in_its_chain` |
| an ancestor's headroom can bind, and the refusal names it | the orchestrator spends 700 of its own 1000; a worker request of 350 is then `Refused { remaining: 300, overspend: 50, binding: "orchestrator" }` | `tests/hierarchy.rs::an_ancestors_headroom_can_bind_and_the_refusal_names_it` |
| the hierarchy still holds after every dispatch | worker 400 ≤ crew 600 ≤ orchestrator 1000; `verify_conservation() == Ok` | `tests/hierarchy.rs::the_hierarchy_holds_after_every_dispatch` |
| a scope cannot be granted twice | `Err(DuplicateScope("worker-1"))` | `tests/hierarchy.rs::a_scope_may_not_be_granted_twice` |

## 6. [measured] Conservation evidence

Three accounts of the same fact, checked against each other:

1. **the line items** (the budget's own record),
2. **the scope counters** (what each scope has drawn),
3. **the escrow ledger's buckets** (an independent implementation).

| requirement | measured | asserted in |
|---|---|---|
| the sum of the line items equals the total drawn | `sum(line_items.draw()) == total_drawn() == 300` | `tests/conservation.rs::the_line_items_sum_to_the_total_drawn` |
| the scope counters agree with the line items | worker 300, crew 0, orchestrator 0 | `tests/conservation.rs::the_scope_counters_agree_with_the_line_items` |
| the escrow ledger agrees with the meter | `audit.escrow + audit.quarantine + audit.spent == 300`; `verify_escrow() == Ok` | `tests/conservation.rs::the_escrow_ledger_agrees_with_the_meter` |
| a tampered line item is caught | `Err(DigestMismatch { index: 0 })` and `Err(LineItemsDisagree { drawn: 300, line_items: 999, scope: "worker-1" })` | `tests/conservation.rs::a_tampered_line_item_is_caught_by_the_receipt_that_carries_it` / `.._by_the_conservation_check` |
| a settlement under the reservation refunds and keeps the books consistent | settled 250 of 300 → 50 refunded; `total_drawn() == 250`; `audit.spent == 250`; the refund is a line item drawing −50 | `tests/conservation.rs::a_settlement_under_the_reservation_refunds_and_keeps_the_books_consistent` |
| a settlement above the reservation is refused and changes nothing | `Err(Overcharge { requested: 500, reserved: 300 })`; `total_drawn() == 300`; the rejection is a line item drawing 0 | `tests/conservation.rs::a_settlement_above_the_reservation_is_refused_and_changes_nothing` |
| a replayed dispatch draws nothing | `Err(DuplicateEffect { .., charged: 300 })`; `total_drawn() == 300`; the escrow's buckets still agree | `tests/conservation.rs::a_replayed_dispatch_draws_nothing` |
| the orchestrator's headroom IS the pool's free balance | after 300 drawn: `remaining("orchestrator") == 700 == audit.available`; after 50 more: 650 == 650 | `tests/conservation.rs::the_orchestrators_headroom_is_the_pools_free_balance` |
| an epoch fence holds the money without moving it | `quarantined: 1`, `released: 0`; `audit.quarantine == 300`; `total_drawn() == 300` | `tests/conservation.rs::an_epoch_fence_holds_the_money_without_moving_it` |
| a quarantined dispatch can still be settled | `audit.spent == 300`, `audit.quarantine == 0` | `tests/conservation.rs::a_quarantined_dispatch_can_still_be_settled` |

**No float in any decision path** — [proved] by construction: the decision
arithmetic is over `u64` (amounts) and `i64` (the drawn counter), the
certificate's bound is `honest_core::Value::int`, and the only float in
the family's vocabulary is `Value::to_f64`, which is documented as "for
display only" and is not called anywhere in this crate.

## 7. [measured] Vacuity audit

Every constraint ships a constructible failure mode and a firing test
(`tests/vacuity.rs`, 14 tests, one per constraint, each naming its failure
mode in a comment):

| # | constraint | failure mode it names | firing test |
|---|---|---|---|
| C1 | an over-budget dispatch is refused and draws nothing | an over-budget dispatch admitted | `c1_an_over_budget_dispatch_is_refused_and_draws_nothing` |
| C2 | the refusal is receipted and names the overspend | a refusal with no receipt, or a receipt whose bound is not the overspend | `c2_the_refusal_is_receipted_and_names_the_overspend` |
| C3 | a grant above the parent's allowance is refused | a worker holding more than its crew allows | `c3_a_grant_above_the_parents_allowance_is_refused` |
| C4 | the line items sum to the total drawn | the record and the counter disagree | `c4_the_line_items_sum_to_the_total_drawn` |
| C5 | the escrow's totals agree with the meter's counter | the same effect charged twice | `c5_the_escrow_ledgers_totals_agree_with_the_meters_counter` |
| C6 | a request must fit every scope in its chain | an ancestor's headroom too small | `c6_a_request_must_fit_every_scope_in_its_chain` |
| C7 | a settlement above the reservation is refused and moves nothing | a settlement claiming more than was reserved | `c7_a_settlement_above_the_reservation_is_refused_and_moves_nothing` |
| C8 | the same scope cannot dispatch the same effect twice | a replay drawing the charge twice | `c8_the_same_scope_cannot_dispatch_the_same_effect_twice` |
| C9 | a request above the scope's whole allowance is refused as infeasible | a request that could never fit under any state | `c9_a_request_above_the_scopes_whole_allowance_is_refused_as_infeasible` |
| C10 | every receipt is a line item and binds it | a line item that no longer matches its receipt | `c10_every_receipt_is_a_line_item_and_binds_it` |
| C11 | the receipt chain is hash-chained | a stored receipt rewritten in place | `c11_the_receipt_chain_is_hash_chained_and_names_the_first_bad_record` |
| C12 | a degrade is receipted and never silent | a quiet charge of less than asked | `c12_a_degrade_is_receipted_and_never_silent` |
| C13 | the meter refuses requests it cannot book exactly | a zero charge, or an amount too large to state exactly | `c13_the_meter_refuses_requests_it_cannot_book_exactly` |

**DECLARED-UNREACHABLE faults** (guards against a future edit, not live
behaviour; each says so in `tests/vacuity.rs`):
`ConservationFault::Overdrawn` (no scope can pass its own allowance: the
admission check requires the headroom of every scope in the chain, and the
grant rule keeps the children's allowances inside the parent's),
`ConservationFault::NegativeDraw` (a refund is bounded by the charge it
refunds), `ConservationFault::HierarchyBroken` (the grant refuses it at
the moment of the grant), and `ConservationFault::ScopesDisagree` (the
scope counters and the meter's counter are written in one place).

## 8. [measured] Test counts

`cargo test` (stable: cargo 1.99.1 / rustc 1.99.1) — **57 tests, 0 failed,
0 ignored**:

| target | tests |
|---|---|
| `src/decision.rs` unit tests | 3 |
| `src/line_item.rs` unit tests | 3 |
| `src/meter.rs` unit tests | 3 |
| `tests/conservation.rs` | 12 |
| `tests/golden.rs` | 5 |
| `tests/hierarchy.rs` | 7 |
| `tests/kill.rs` | 8 |
| `tests/vacuity.rs` | 14 |
| doctests (`src/lib.rs` example + README) | 2 |
| **total** | **57** |

The same 57 pass under MSRV cargo 1.70.0 / rustc 1.70.0.

## 9. [measured] Gates

| gate | command | result |
|---|---|---|
| tests | `cargo test` (stable 1.99.1) | 57 passed, 0 failed |
| MSRV | `cargo +1.70.0 test` (Cargo.lock aside) | 57 passed, 0 failed |
| lockfile integrity | sha256 of `Cargo.lock` before and after the MSRV run | `f5366af1cfd930f565ef5618336411723ee72d31b4f22bb320789b4d4884caa5` **before == after** (restored byte-identically) |
| formatting | `cargo fmt --check` | exit 0, no diff |
| lints | `cargo clippy --all-targets -- -D warnings` | clean |
| CI drift | `cargo +1.101.0 clippy --all-targets -- -D warnings` | clean |
| safety | `#![forbid(unsafe_code)]` | present in `src/lib.rs` |
| docs | `#![warn(missing_docs)]` | present; no warnings emitted |

## 10. [measured] Golden values

Pinned from a real run on 2026-12-30. Every value in `tests/golden.rs` was
read out of a run, not written by hand.

The golden scenario: orchestrator 1000 → crew 600 → worker 400; dispatch 300
(admitted), dispatch 200 (refused), settle 250 (50 refunded), dispatch 100
(admitted).

| what | value |
|---|---|
| ledger image magic / version / record count | `RLDG` / `1` / 4 |
| chain root after the four receipts | `43ef689b2e48f04d6ea5e70174fea7151532dcc30634e526ab6699664020bbe3` |
| total drawn at the end of the scenario | 350 |
| worker / crew / orchestrator remaining | 50 / 250 / 650 |

The pinned trail:

```text
#0 meter-charge by worker-1: charged 300 quanta for "summarize: report.pdf" (epoch 0)
#1 meter-refusal by worker-1: refused: asked 200, worker-1 had 100 left, overspend 100 for "translate: contract.txt" (epoch 0)
#2 meter-refund by worker-1: refunded 50 quanta for "summarize: report.pdf" (epoch 0)
#3 meter-charge by worker-1: charged 100 quanta for "index: notes.txt" (epoch 0)
```

**Two-run determinism** — [measured]: two independent builds of the same
scenario produce the same chain root, the same export image, the same
rendered trail and the same total drawn
(`tests/golden.rs::two_runs_of_the_same_scenario_are_identical`). The
logical clock is derived from the receipt position, so it cannot drift
between runs.

## 11. [design] The decisions this crate makes, and why

- **[design] A grant is a LIMIT, not a reservation.** A scope's headroom is
  its allowance less everything drawn *through* it. Granting does not
  consume the grantor's headroom; drawing through a scope does. This is
  what makes an ancestor's headroom able to bind at all (see DISCOVERY §2).
- **[design] The hierarchy is checked at the grant, not after the fact.**
  `grant_crew`/`grant_worker` refuse a grant that would break the
  relation, naming the parent and the headroom left.
- **[design] The three-valued decision maps Degraded and Refused onto the
  same closed refusal kind** (`Refusal::Budget`), because honest-core has
  no code for "admitted in part" and the family rule forbids inventing one
  here. The distinction lives in this crate's `Decision` and in the
  receipt's action kind. See DISCOVERY §3.
- **[design] The overspend is the certificate's bound.** `honest_core::Cert`
  is "a bound in a unit about a kind of quantity", and a budget's headroom
  is exactly that. The bound carries the overspend in quanta, so the
  receipt *names* the number that stopped the dispatch.
- **[design] The escrow ledger is the pool and the fault-tolerant
  machinery; the meter is the limits.** escrow-budget supplies the quanta,
  the reservation lifecycle, the idempotency, the epoch fence and an
  independent set of totals; the meter supplies the scope tree and the
  receipts. See DISCOVERY §1.
- **[design] Amounts are bounded by `i64::MAX`** so that the overspend can
  be stated exactly in a certificate bound; a request above the bound is
  refused, never rounded.

## 12. [inferred] and [unverified]

- **[inferred]** That the parent's headroom binding implies the chain
  check is redundant *except* when an ancestor spends on its own account.
  This is an algebraic consequence of the grant rules (see DISCOVERY §2),
  not a measurement; the measurement in §5 is that the case exists and is
  refused.
- **[inferred]** That a fleet-scale workload would behave like the golden
  scenario. No multi-agent workload was run: the crate is single-writer by
  construction and was not exercised concurrently.
- **[unverified]** The behaviour under escrow-budget's randomized fault
  injection (duplicate settles, late completions, partition cuts,
  epoch fences at scale) — budget-meter drives escrow-budget's public API,
  but the fault campaign itself is escrow-budget's own test suite, which was
  not re-run here.
- **[unverified]** Verification against an anchor read out of band. Every
  verification in this crate is self-anchored: the anchor is taken from the
  ledger itself, so a consistent rewrite of the whole log would also pass.
  An external anchor is the caller's job and was not exercised.
- **[unverified]** Cross-substrate determinism (the integer-determinism
  island) — out of scope for this crate.
- **[unverified]** Publication, repo-from-tarball build and the repository
  commit: `publish = false` at that session and the root gates and publishes. Subsequently published on crates.io (max 0.2.0 at this prose correction).

## 13. What is NOT in this crate

- No concurrency: the meter is `&mut self` on every mutation, single
  writer.
- No multi-unit or multi-currency budgets: one unit (quanta).
- No per-dispatch cap distinct from a scope's total allowance: the
  "per-item cap" reading of `Refusal::Infeasible` is realised as the
  scope's whole allowance.
- No reaper for a settlement that never arrives: a reservation left open
  keeps its quanta drawn (escrow-budget's quarantine and
  `resolve_quarantine` cover the mechanism; budget-meter does not expose
  the resolution path yet).
- No forensic view of a budget over time: that is receipt-explorer's
  organ, not this one's.

## 14. budget-meter 0.2.0 — additive partial admission

Sections 1–13 are the frozen 0.1.0 record. The 0.1.0 kill statement is
not re-tuned. This section records the 0.2.0 candidate only.

PRE-REGISTRATION NOTE: `PRE-REGISTRATION.md` was written and hashed
before the first `cargo test` of this candidate. sha256
`5ef3479068e850cd8d26229fd7ba1a6b51a1353d41c9153862c316ac102db81e`.
The hash was re-checked after the gate runs and was unchanged. The
kills below are the frozen statements. They were not rewritten.

### 14.1 What 0.2.0 adds

- **[measured]** `Decision::to_admission` reports a degrade with a
  positive charge and a positive overspend as
  `Admission::PartiallyAdmitted`. The admitted portion is the charge
  that was drawn (`budget-meter/charged`, unit `quanta`, bound 100 on
  the control degrade). The refused portion is the overspend
  (`budget-meter/overspend`, unit `quanta`, bound 100). The refusal
  kind is `Refusal::Budget`. Wire code `PARTIALLY-ADMITTED`.
- **[measured]** `Decision::to_verdict` is unchanged. A degrade receipt
  still carries `Refuse(Refusal::Budget)`. Published decision codes stay
  `ADMITTED`, `DEGRADED`, and `REFUSED`.
- **[measured]** The golden chain root stayed
  `43ef689b2e48f04d6ea5e70174fea7151532dcc30634e526ab6699664020bbe3`.
  `tests/golden.rs` passed 5/5 on stable and on MSRV. No golden moved.
- **[design]** `Admitted` and `Refused` map through `to_admission` to
  `Admission::Decided` of the published verdict. A degrade with zero
  overspend, or with a zero charge, returns `None`.
- **[design]** The honest-core dependency is `0.1.3`, resolved from
  crates.io. Lock checksum of honest-core 0.1.3 is
  `009141c9ad56f494840854990d55d5ad90279a1421c28c17f4b8a7de8e725be9`.
- **[design]** A string side-table for dynamic scope names was not
  added. Scope labels and receipt actors stay `&'static str`.

### 14.2 [measured] Pre-registered kills

Measured on 2027-01-01 under cargo 1.99.1 / rustc 1.99.1 and again
under cargo 1.70.0 / rustc 1.70.0. Kill rate: **3/3** held.

| kill | measured | denominator |
|---|---|---|
| K-CONSERVE | existing conservation suite passed; after a degraded dispatch, line-item sum, scope counters, and escrow buckets equalled `total_drawn() == 400`, and `verify_conservation` returned `Ok` | conservation suite 12/12; degrade conservation check 1/1 |
| K-PARTIAL-NOT-ACCEPT | the control degrade returned `PartiallyAdmitted`; `accepted()` was false; `as_verdict()` was `None`; claiming `ACCEPT` was refused; `to_verdict` stayed `Refuse(Budget)` | 1/1 |
| K-ZERO-OVERSPEND | `Degraded { requested: 100, charged: 100 }` returned `None`; a zero charge also returned `None` | 2/2 constructed non-partial degrades |

The published 0.1.0 kill was re-run and not edited: kill suite 8/8.

### 14.3 [measured] Test counts

`cargo test --locked` (stable: cargo 1.99.1 / rustc 1.99.1) —
**61/61** passed, 0 failed, 0 ignored:

| target | tests |
|---|---|
| `src/lib.rs` unit tests | 9/9 |
| `tests/admission.rs` | 4/4 |
| `tests/conservation.rs` | 12/12 |
| `tests/golden.rs` | 5/5 |
| `tests/hierarchy.rs` | 7/7 |
| `tests/kill.rs` | 8/8 |
| `tests/vacuity.rs` | 14/14 |
| doctests (`src/lib.rs` example + README) | 2/2 |
| **total** | **61/61** |

The same 61/61 passed under MSRV `cargo +1.70.0 test --locked`.
0.1.0 was 57 tests; the four added tests are `tests/admission.rs`.

### 14.4 [measured] Gates

| gate | command | result |
|---|---|---|
| tests | `cargo test --locked` (stable 1.99.1) | 61/61 passed |
| MSRV | `cargo +1.70.0 test --locked` | 61/61 passed |
| lockfile integrity | sha256 of `Cargo.lock` before and after the MSRV run | `f2c8373f45c7c3133273f8366fd996d73ed1a6a360327621f398d70e0c34056b` before == after |
| formatting | `cargo fmt --check` | exit 0 |
| lints | `cargo +1.101.0 clippy --all-targets --locked -- -D warnings` | clean |
| pre-registration | sha256 of `PRE-REGISTRATION.md` | `5ef3479068e850cd8d26229fd7ba1a6b51a1353d41c9153862c316ac102db81e` unchanged |
| safety | `#![forbid(unsafe_code)]` | present in `src/lib.rs` |

### 14.5 Blast radius — niche-lineage

crates.io reverse dependencies of `budget-meter`: **1/1** is
`niche-lineage` 0.1.0, requirement `=0.1.0`.
[verified-by-fetch] from
`https://crates.io/api/v1/crates/budget-meter/reverse_dependencies`.

- **[measured]** `[patch.crates-io] budget-meter = { path = candidate }`
  against the published niche-lineage pins did **not** select 0.2.0.
  Cargo warned that the patch was unused. `cargo tree -i budget-meter`
  showed `budget-meter v0.1.0`. The published suite still passed
  **14/14** on that 0.1.0 graph. `cargo test --locked` failed because
  the lock file would have to change; exit 101.
- **[measured]** A scratch copy whose only manifest change was
  `budget-meter` as a path to 0.2.0 failed to resolve. `relay-receipt`
  0.1.1 requires `honest-core = "=0.1.2"`; budget-meter 0.2.0 requires
  `honest-core = "^0.1.3"`. `relay-receipt` 0.2.0, live on crates.io,
  still requires `honest-core = "=0.1.2"`.
- **[measured]** A second scratch kept the niche-lineage source and
  relaxed only those two pins: budget-meter as a path to 0.2.0, and
  published relay-receipt 0.1.1 with its honest-core requirement
  changed from `=0.1.2` to `=0.1.3`. That graph compiled
  `budget-meter v0.2.0` and `honest-core v0.1.3`. niche-lineage tests
  passed **14/14** on stable 1.99.1 and **14/14** on MSRV 1.70.0.
  The estate niche-lineage tree was not edited.

Published niche-lineage 0.1.0 cannot adopt budget-meter 0.2.0 until
its `budget-meter = "=0.1.0"` pin and the relay-receipt
`honest-core = "=0.1.2"` pin both move. The source itself matched
`Decision::Admitted` against `Degraded | Refused` and passed once the
graph resolved.

### 14.6 What stayed [design] or unmeasured

- **[design]** Receipts still record a degrade as `Refuse(Budget)`.
  The partial admission is opt-in through `to_admission`. It is not
  written onto the chain, so existing receipt consumers keep the
  published bytes.
- **[design]** Dynamic scope names. No side-table shipped.
- **[unverified]** Publication of 0.2.0 at that session. crates.io `budget-meter`
  max version remained 0.1.0 then. Root gates and publishes. 0.2.0 was subsequently published on crates.io (max 0.2.0 at this prose correction).
- **[unverified]** A published niche-lineage release that pins
  budget-meter 0.2.0. No such release exists. The 14/14 source-compat
  run used scratch pin relaxations, disclosed above.
