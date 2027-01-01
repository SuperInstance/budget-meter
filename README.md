# budget-meter

Money you can spend, and a record of what you spent it on.

Every budget says something like "this crew may spend 600, and each of its
workers may spend 400 of that." Most systems enforce that with a number in
a variable, a check in a function, and no evidence afterwards. When
something goes over — or under, or twice — nobody can say what happened.

`budget-meter` makes the budget a record. Every spend becomes a **line
item**, every line item gets a **receipt**, and the receipts are
hash-chained, so the trail cannot be quietly rewritten. When a request does
not fit, it is **refused with a receipt naming the overspend**. It is never
quietly admitted, and it is never quietly dropped.

## The shape of it

```text
orchestrator        holds the pool
  +- crew          a limit inside the orchestrator's limit
     +- worker    a limit inside the crew's limit
```

A worker can never hold more than its crew allows, and a crew can never hold
more than the orchestrator allows. A grant that would break that is refused
at the moment of the grant.

A dispatch draws down **every** scope above it: the worker's own
allowance, its crew's, and the orchestrator's. The request has to fit the
headroom of all of them. The tightest one is the binding constraint, and a
refusal names it.

## The three answers

| answer | what it means |
|---|---|
| `Admitted` | it fit every scope; the full charge was drawn |
| `Degraded` | it did not fit; the largest charge that did fit was drawn |
| `Refused` | it did not fit; nothing was drawn |

`Refused` is the default. A degraded dispatch is never silent either: the
answer says it was degraded and the receipt binds the reduction. All the
arithmetic is integer — quanta in, quanta out, no rounding anywhere.

The receipt still records a degrade as a budget refusal, which is the
published mapping. A caller that wants the partial admission can ask
`Decision::to_admission`: the charge that was drawn is the admitted
portion, the overspend is the refused portion, and the reason is the
budget refusal. That partial admission is not an acceptance. A degrade
that overspent nothing is not reported as partial.

## Example

```rust
use budget_meter::{Decision, Meter};

let mut meter = Meter::new("orchestrator", 1000).unwrap();
meter.grant_crew("crew-alpha", 600).unwrap();
meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();

// A dispatch that fits every scope is admitted and draws exactly its cost.
let decision = meter.dispatch("worker-1", 300, "summarize: report.pdf").unwrap();
assert!(matches!(decision, Decision::Admitted { charge: 300, .. }));
assert_eq!(meter.total_drawn(), 300);
assert_eq!(meter.remaining("worker-1"), Some(100));
assert_eq!(meter.remaining("crew-alpha"), Some(300));
assert_eq!(meter.remaining("orchestrator"), Some(700));

// A dispatch that does not fit is refused, with a receipt, and draws nothing.
let decision = meter.dispatch("worker-1", 200, "translate: contract.txt").unwrap();
match decision {
    Decision::Refused { overspend, binding, .. } => {
        // 200 asked for, 100 left: 100 over, and the worker is the tight one.
        assert_eq!(overspend, 100);
        assert_eq!(binding, "worker-1");
    }
    other => panic!("expected a refusal, got {other:?}"),
}
assert_eq!(meter.total_drawn(), 300); // the refusal drew nothing
assert_eq!(meter.remaining("worker-1"), Some(100));

// The refusal is on the chain, and it names the overspend.
let last = meter.receipts().get(1).unwrap();
assert!(last.receipt.verdict.refusal().is_some());

// Every receipt is a line item, and three independent books agree.
assert!(meter.verify_line_items().is_ok());
assert!(meter.verify_conservation().is_ok());
```

## What it deliberately does not do

- **No silent admission.** A request that does not fit is refused, and the
  refusal is on the chain. There is no path where a dispatch draws money
  without saying so.
- **No silent degradation.** Degrading is a policy you choose, and it is
  receipted like any other decision.
- **No float arithmetic.** Amounts are whole quanta. A request above the
  largest bookable amount is refused, not rounded.
- **No unbounded grants.** A worker that would hold more than its crew
  allows is refused at the grant, and the meter says which parent was
  exceeded and by how much.
- **No double charging.** The same scope dispatching the same effect twice
  draws once; the second attempt is refused.
- **No floating books.** Three accounts of the same fact — the line items,
  the scope counters, and the escrow ledger's own totals — are checked
  against each other, and a disagreement is reported as a fault.

## Dependencies

`receipt-ledger`, `honest-core` 0.1.3 and `escrow-budget` — all from the
same family, all resolved by version. No other dependencies.

## License

MIT OR Apache-2.0.
