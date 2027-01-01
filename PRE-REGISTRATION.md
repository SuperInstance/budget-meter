# budget-meter 0.2.0 pre-registration

Frozen before the first test run of this candidate.
The 0.1.0 kill in RESULTS.md stays frozen and is not re-tuned.
This file is not edited after the first `cargo test` of 0.2.0.

## Scope

honest-core 0.1.3 is live and carries `Admission::PartiallyAdmitted`.
budget-meter 0.1.0 maps `Degraded` to `Refusal::Budget` because that
verdict did not exist. 0.2.0 adds an additive path,
`Decision::to_admission`, that reports a real degrade as
`Admission::PartiallyAdmitted`:

- admitted portion: the charge that was drawn, kind
  `budget-meter/charged`, unit `quanta`
- refused portion: the overspend (`requested - charged`), kind
  `budget-meter/overspend`, unit `quanta`
- why: `Refusal::Budget`

`Decision::to_verdict` stays the published mapping. A degrade receipt
still carries `Refuse(Refusal::Budget)`. Published decision codes stay
`ADMITTED`, `DEGRADED`, and `REFUSED`. The golden chain root stays
`43ef689b2e48f04d6ea5e70174fea7151532dcc30634e526ab6699664020bbe3`
unless a defect fix forces a move, which would be disclosed with both
numbers.

A string side-table for dynamic scope names is out of scope for this
candidate. Scope labels and receipt actors stay `&'static str`.

## Kills

K-CONSERVE. The conservation triple-check is unchanged. After the
published controls, and after a degraded dispatch, the line-item sum,
the scope counters, and the escrow buckets still equal the meter's
total drawn. `verify_conservation` returns `Ok`. A disagreement is a
failure. The existing conservation tests are re-run and not edited.

K-PARTIAL-NOT-ACCEPT. A partial admission never collapses to Accept.
For a degraded dispatch with a positive charge and a positive
overspend, `to_admission` returns `PartiallyAdmitted`,
`Admission::accepted()` is false, and `Admission::as_verdict()` is
`None`. The same admission claimed as `ACCEPT` is refused.
`to_verdict` on that degrade remains `Refuse(Refusal::Budget)` and
`Verdict::accepted()` is false.

K-ZERO-OVERSPEND. A `Degraded` dispatch with zero overspend is not a
partial admission. `Decision::Degraded { requested: n, charged: n, .. }`
for `n > 0` does not produce `Admission::PartiallyAdmitted`.
`to_admission` returns `None` for that value. A degrade with a zero
charge is also not a partial admission.

## Hold

If any kill fails, the result is recorded as a failure. These
statements are not rewritten to match a later run. Existing tests are
not edited to accommodate the new path.

## Denominators

Every rate in RESULTS.md and the lane report prints its denominator.
A conservation rate is passing conservation checks over conservation
checks run. A kill rate is kills held over kills registered.
