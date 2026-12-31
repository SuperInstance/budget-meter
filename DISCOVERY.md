# DISCOVERY.md — seed integration: receipt-backed metering with a hierarchical budget

Stage 1 of `budget-meter` consumed the vision at
`../vision/CONSTITUTIONAL-STACK.md` §5 (STAKE: "an agent that can lose
something has something to lose"; conservation law `gamma+eta<=C`; "property
must live in the receipt chain, not an app database") and §2's budget-meter
entry, `../vision/HONEST-COGNITION.md`,
`../vision/OPEN-QUESTIONS-FOR-DISCOVERY.md`, and the accountable-emergence
seeds (02-mechanisms, 03-critique, 05-linter, 07-final-critique). This file
records what was folded, what was deferred, and what the seeds did NOT
anticipate — the last being the most valuable output.

## 1. FOLDED

### 1.1 The kill was already determined by the constitution — folded exactly

CONSTITUTIONAL-STACK's budget-meter entry names the kill verbatim: "an
over-budget dispatch must be refused with a receipt, never silently
admitted." The vision also names the two properties this crate is built
around: "receipt-backed metering + hierarchical budget (worker <= crew <=
orchestrator), auto-degrade/refuse on overspend, each receipt a line item."
All four were folded as stated: the receipt ledger is the backing, the
scope tree is the hierarchy, the policy is auto-degrade-or-refuse, and one
receipt is one line item.

### 1.2 "Never silently admitted" is the budget's form of "no effect without a record"

02-mechanisms §2 (effect-reachability through the record) and §1 (the
capability partition) are the seeds' structural anti-vacuity machinery:
the record is not a log of the action, it is the *source* of the action's
capability. The budget's version of that is: **a draw and a record are the
same operation.** `Meter::dispatch` has exactly one path that draws, and
that path writes a line item and a receipt before returning. There is no
API that moves quanta without writing the line item, and no API that
writes a line item without moving quanta (the refusal is the exception:
it writes a line item of ZERO and moves nothing — a refusal is a real
event that costs nothing, and saying so is the point of the organ).

Folded as a *structure*, not a policy: the draw happens inside the write,
not beside it.

### 1.3 The vacuity discipline, applied to the meter itself

05-linter's disease — "a constraint is only as strong as the failure mode
it names" — was applied to every constraint this crate ships, including
the ones the crate invents for itself. The result is in
`tests/vacuity.rs`: 13 constraints, each naming a constructible failure
mode and each with a firing test; and four faults that CANNOT fire through
the public API, labelled as declared-unreachable with the reason
(`tests/vacuity.rs::the_declared_unreachable_faults_are_the_ones_that_cannot_fire`).
The meter also ships a public tamper seam (`line_items_mut`,
`receipts_mut`) so that the two live conservation faults can be
constructed rather than merely asserted.

### 1.4 "Each receipt a line item" folded as a *checkable* 1:1

The vision says "each receipt a line item" and means it literally. Folded:
`Meter::verify_line_items` checks that the meter kept as many line items
as receipts, that each line item sits at the receipt position it claims,
and that each receipt still binds the canonical bytes of its line item
(`LineItemFault::DigestMismatch` names the first broken one). So "each
receipt is a line item" is not a convention here; it is a check with a
failure mode.

### 1.5 STAKE: the loss must be provable, so the money's history is a receipt

CONSTITUTIONAL-STACK §5 says property must live in the receipt chain,
not an app database, and that conservation (`gamma+eta<=C`) is the budget
of the incidents. Folded: the meter's money history is the receipt chain
(the quanta are the escrow ledger's, but the *claim* about them — what was
drawn, by whom, at what cost, and what was refused — is the chain's), and
conservation is checked across three independent accounts rather than
asserted once.

## 2. DEFERRED

- **A grant that reserves the parent's headroom.** Deferred deliberately,
  and §3.2 explains why: under the grant rules the parent's check is
  implied by the child's unless the parent spends on its own account, so
  a reserving grant would make the parent's check vacuous. A "grant
  reserves" variant would need a different hierarchy relation (the
  parent's headroom as the SUM of the children's remainders), which is a
  different organ, not a flag.
- **A reaper for a settlement that never arrives.** escrow-budget has the
  mechanism (quarantine, `resolve_quarantine`); budget-meter exposes the
  quarantine but not the resolution. Deferred to stage 2, when the
  timeout policy is settled.
- **Per-dispatch caps distinct from a scope's total allowance.** The
  "over a per-item cap" reading of `Refusal::Infeasible` is realised here
  as the scope's whole allowance. A separate cap is a small addition but
  adds a third kind of "does not fit" to reason about.
- **Multi-unit budgets.** One unit (quanta). The family's certificate
  vocabulary is typed by unit, so this scales, but it is not built.
- **Forensic views.** Reading a budget over time is receipt-explorer's
  organ; this crate keeps the record, not the explorer.

## 3. What the seeds did NOT anticipate (the valuable part)

### 3.1 escrow-budget's delegation DAG and a hierarchical budget are DIFFERENT MODELS, and composing them naively double-counts

This is the finding that shaped the crate.

`escrow-budget`'s delegation DAG models **funding transfers**: a parent's
reservation *contains* the child's reservation, the child's escrow is
carved out of the parent's escrow, and the child's settlement refunds into
the parent's escrow. That is a tree of *envelopes*.

A hierarchical budget models **limits**: a worker's allowance is a bound on
what may be drawn, and a spend draws down the worker AND its crew AND the
orchestrator. That is a tree of *ceilings*.

These two cannot be composed by simply stacking them. If the orchestrator
grants a crew an envelope of 600 *and* the crew's spend is counted against
the orchestrator's drawn total, the same 600 is in the books twice: once
as an escrow holding, once as a draw. Then the conservation law the task
demands — "the sum of line items == total drawn" — cannot hold in both
books at once, and the *escrow* book is the one that is right about the
money (an envelope is not a spend).

Resolution, and it is a clean one: **escrow-budget supplies the POOL and
the fault-tolerant machinery; budget-meter supplies the LIMITS.** The
escrow ledger holds the quanta, runs the pre-dispatch reservation
lifecycle, provides the idempotency, the epoch fence, the quarantine and
the overcharge refusal; the meter owns the scope tree, the headroom
arithmetic, the receipts and the verdicts. The two are tied together by
exactly one law, and it is the strongest form of the family's two-number
law — two independent implementations of the same fact:

```text
meter.total_drawn() == escrow.escrow + escrow.quarantine + escrow.spent
```

escrow-budget keeps those buckets in its own four-bucket partition; this
crate keeps its own counter and its own line-item list. When they
disagree, somebody is wrong, and `verify_conservation` says so.

The seeds did not anticipate this because neither the vision nor the
accountable-emergence seeds ever pair a budget with a fault-tolerant
escrow: the vision's budget-meter entry just says "consumes
receipt-ledger + escrow-budget (estate)". The estate composition is
possible, but only along one seam, and the other seam double-counts.

### 3.2 A grant is a LIMIT, not a reservation — and the hierarchy's strength depends on it

Let `A(s)` be a scope's allowance and `D(s)` what has been drawn
*through* it. Folded: `remaining(s) = A(s) - D(s)`, and a **grant does
not consume the grantor's headroom**; a draw through a scope does. The
grant rules are `A(child) <= A(parent)` and
`sum(A(children)) <= A(parent)`.

From those, for a scope `p` and one of its children `c`:

```text
remaining(p) - remaining(c)
    = (A(p) - A(c)) - own_drawn(p) - sum over c's siblings of D
    >= (A(p) - A(c)) - own_drawn(p) - (A(p) - A(c))
    = -own_drawn(p)
```

So **a parent's headroom is never tighter than its child's — unless the
parent has spent on its own account.** Read the other way: a hierarchy
whose ancestors never spend is a hierarchy of *redundant* checks. The
tightest scope in a chain is always the leaf, so the chain check at the
ancestor levels is implied by the leaf's check and forbids nothing on its
own — precisely the vacuity the seeds warn about ("a constraint is only as
strong as the failure mode it names").

This is a genuine discovery about the shape of hierarchical budgets, and
it is why two decisions in this crate look odd until you know it:

- The meter lets a scope spend **on its own account** (the orchestrator
  and a crew may both dispatch), which is the only way an ancestor's
  headroom can bind at all. The constructible case is in
  `tests/hierarchy.rs::an_ancestors_headroom_can_bind_and_the_refusal_names_it`:
  an orchestrator that granted 600 to its crew and then spent 700 of its
  own 1000 has 300 left, and a worker request for 350 is refused with
  `binding: "orchestrator"`.
- The grant rules bound the children's allowances by the parent's, so the
  over-commitment above is caught at the NEXT dispatch, not at the grant.
  That is a deliberate, reported behaviour, not an oversight: reserving at
  the grant would make the ancestor's check vacuous (see above), and the
  meter refuses the resulting dispatch instead.

### 3.3 escrow-budget's delegation-cycle rule meets the root of a hierarchy

`escrow-budget` refuses a delegation cycle: an agent cannot delegate to
itself. A hierarchical budget's root is the OWNER of the pool of quanta, so
in the obvious composition the orchestrator would be both the sender and
the receiver of every reservation — and escrow-budget refuses exactly that
(`Error::DelegationCycle`).

The obvious resolution ("the orchestrator may not spend on its own
account") is WRONG for this crate, because of §3.2: if the root can never
spend, the root's headroom check is permanently implied by its children's
and therefore permanently vacuous. The resolution actually used: **the
escrow ledger's root agent is a fixed internal pool label
(`budget-meter/pool`), and the orchestrator is an ordinary scope in the
tree that may spend on its own account.** The pool is only the money; the
orchestrator's allowance is the pool's size, and the meter's orchestrator
headroom coincides exactly with the pool's free balance.

The seeds do not mention this collision at all, and it is the kind of
thing that a naive composition would have discovered as a bug and papered
over with a special case.

### 3.4 The closed verdict vocabulary has NO code for "admitted in part" — the family needs one at the next minor version

`honest-core`'s `Verdict` is four-valued (`Accept`, `Refuse`,
`Inconclusive`, `CouldNotLook`) and its `Refusal` vocabulary is a
closed set of ten kinds. budget-meter's decision is three-valued
(Admitted / Degraded / Refused), and the middle one has no honest home:

- `Inconclusive` would be a lie. honest-core defines it as "the procedure
  looked and could not decide". The meter DID decide: it decided to admit
  a smaller charge. Reporting a decision as an indecision is exactly the
  dishonesty the family exists to prevent.
- `Accept` would also be a lie, for the request as stated: the request
  exceeded the usable headroom, and honest-core's `Refusal::Budget` exists
  for exactly that ("the spend would exceed the class's usable headroom").
- A new refusal kind (`REFUSE-DEGRADED`) would be the *honest* answer,
  but the family's own rule forbids it here: "adding a kind is a new minor
  version of this crate, never an ad-hoc string". That rule is about
  `honest-core`, which this crate does not own.

Resolution: **both over-budget outcomes map onto `Refusal::Budget`**, and
the distinction between them lives where it can be carried honestly — in
this crate's own `Decision` type and in the receipt's action kind
(`meter-degrade` vs `meter-refusal`). The request *as stated* really did
exceed the usable headroom in both cases, so the refusal is truthful; the
amount actually admitted is in the decision and in the receipt's payload.

The finding for the family: **honest-core's next minor version needs a
"partially admitted" verdict**, and this crate is the evidence for it. The
same gap will appear in any organ that can admit less than was asked for
— which is most of them.

### 3.5 The family's receipt format has no slot for a dynamic string — and a budget needs one

`receipt_ledger::Receipt::new` takes `actor: &'static str` and
`action_kind: &'static str`, and `honest_core::Cert` takes
`kind`/`unit`/`rule` as `&'static str`. There is therefore NO way to
put a runtime-named scope ("crew-alpha") into a receipt's certificate. A
budget refusal, though, is *about* a scope.

Two consequences, both folded:

1. **Scope labels are `&'static str` in this crate**, so the scope name
   rides in the receipt's ACTOR slot, where a reader sees it in the clear
   ("crew-alpha refused …"). The cost is that callers must pass static
   labels; the benefit is that the receipt names the spender without
   hashing it away.
2. **The number rides in the certificate's BOUND**, which is exactly what
   an honest-core certificate is for: "a bound in a unit about a kind of
   quantity". A budget's headroom IS a bound; the overspend is stated in
   quanta, exactly, in the slot the family built for it. The bound is an
   `i64`, which is why amounts are capped at `i64::MAX` here — the meter
   refuses rather than rounds.

What still does not fit: the **binding scope** of a refusal, when it is an
ancestor rather than the leaf. It is carried in the payload digest (so it
is provably there) and readable in the line item and the rendered trail,
but it is not in the certificate. The candidate change for the family: a
receipt format with a dynamic-string slot — a change to receipt-ledger's
canonical encoding, i.e. a new minor version of that crate, not this one.

### 3.6 "Each receipt a line item" needs a signed amount, and the family prefers unsigned

The money a scope has drawn is not the money it has spent: a settlement
under the reservation gives part of it back. Append-only records cannot
un-write a charge, so the refund must be its own line item, and the
line-item total is a SIGNED sum (a refund draws a negative amount).

The family's certificate and quantisation machinery is unsigned
(`Value` is a non-negative rational; escrow-budget's quanta are `u64`).
budget-meter keeps the *amounts* unsigned (`u64`) and only the running
*drawn counter* signed (`i64`), because the counter is the only thing
that can go down. The overflow case is closed by construction: a refund is
bounded by the charge it refunds, so a scope can never draw a negative
amount, and `ConservationFault::NegativeDraw` is declared-unreachable.

### 3.7 The vacuity audit found a fault in the crate's OWN first design

The first version of the meter's conservation check compared the line-item
sum with the meter's counter — two numbers this crate maintains in one
place. That check cannot fail, and a check that cannot fail is the seeds'
disease in miniature. The shipped check compares three accounts, two of
which are maintained independently of the third: the line-item list (a
record), the scope counters (this crate's arithmetic), and the escrow
ledger's buckets (escrow-budget's arithmetic, in another crate, written by
another author). Only the last comparison is a real cross-check, and it
is the one that would catch a disagreement between two implementations of
the same fact — the shape the family's two-number law is aiming at.

## 4. What was folded from the seeds' *open questions*

- OPEN-QUESTIONS asks whether the seeds' constraints name no failure mode
  "elsewhere in our crates". Answered here for this crate: the meter
  exports no constraint it cannot fail; the four that cannot are labelled
  as unreachable with the reason, rather than quietly shipped as if they
  were live.
- OPEN-QUESTIONS' `constraint-vacuity-lint` line is untouched: this
  crate's hand-built audit is the instance, not the general tool. The
  general tool would want to lint *this* file too — the declared-
  unreachable faults are exactly the entries a linter would have to
  understand.
- The seeds' "the medium must stay inert" (02-mechanisms §12-13) is
  folded in the refusal path: a refusal writes a line item of zero and
  moves no money. The record of the refusal is not the same thing as a
  draw, and the two are never conflated in the books.
