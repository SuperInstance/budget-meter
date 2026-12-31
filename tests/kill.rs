//! The pre-registered kill: an over-budget dispatch must be REFUSED with a
//! receipt, never silently admitted.
//!
//! The kill statement was written into RESULTS.md before any of these tests
//! ran and is never re-tuned.

use budget_meter::{Decision, Meter, OverspendPolicy, Refusal};

mod common;
use common::standard_meter;

#[test]
fn a_within_budget_dispatch_is_admitted_and_draws_exactly_its_cost() {
    let mut meter = standard_meter();

    let decision = meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    match decision {
        Decision::Admitted { charge, remaining } => {
            assert_eq!(charge, 300);
            assert_eq!(remaining, 100);
        }
        other => panic!("expected an admission, got {other:?}"),
    }
    assert_eq!(meter.total_drawn(), 300);
    assert_eq!(meter.remaining("worker-1"), Some(100));
    assert_eq!(meter.remaining("crew-alpha"), Some(300));
    assert_eq!(meter.remaining("orchestrator"), Some(700));
}

#[test]
fn an_over_budget_dispatch_is_refused_with_a_receipt_naming_the_overspend() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    // 200 asked for, 100 left: the request overshoots the headroom by 100.
    let decision = meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();

    match decision {
        Decision::Refused {
            requested,
            remaining,
            overspend,
            binding,
            why,
        } => {
            assert_eq!(requested, 200);
            assert_eq!(remaining, 100);
            assert_eq!(overspend, 100);
            assert_eq!(binding, "worker-1");
            assert_eq!(why, Refusal::Budget);
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(decision.tristate(), -1);
    assert_eq!(decision.code(), "REFUSED");
    assert!(!decision.dispatched());
    assert_eq!(decision.draw(), 0);
}

#[test]
fn a_refused_dispatch_draws_nothing() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let before = meter.total_drawn();

    meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();

    // The refusal must not have touched a single quantum.
    assert_eq!(meter.total_drawn(), before);
    assert_eq!(meter.remaining("worker-1"), Some(100));
    assert_eq!(meter.remaining("crew-alpha"), Some(300));
    assert_eq!(meter.remaining("orchestrator"), Some(700));
    // The refusal is a line item of zero, and the books still agree.
    assert_eq!(meter.line_items().last().unwrap().draw(), 0);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn the_refusal_receipt_carries_the_budget_refusal_and_its_overspend() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();

    let entry = meter
        .receipts()
        .get(1)
        .expect("the refusal is on the chain");
    assert_eq!(entry.receipt.action_kind, "meter-refusal");
    assert_eq!(entry.receipt.actor, "worker-1");
    match entry.receipt.verdict {
        budget_meter::Verdict::Refuse { why, cert } => {
            assert_eq!(why, Refusal::Budget);
            let cert = cert.expect("a budget refusal names its overspend");
            assert_eq!(cert.kind, "budget-meter/overspend");
            assert_eq!(cert.unit, "quanta");
            // The bound IS the overspend: 200 asked, 100 left, 100 over.
            assert_eq!(cert.bound.num(), 100);
            assert_eq!(cert.bound.den(), 1);
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_refusal_is_on_the_chain_and_the_chain_still_verifies() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();

    assert_eq!(meter.receipts().len(), 2);
    let anchor = meter.receipts().anchor();
    assert!(meter.verify_receipts(Some(&anchor)).is_ok());
    // Every receipt is a line item.
    assert_eq!(meter.line_items().len(), meter.receipts().len());
    assert!(meter.verify_line_items().is_ok());
}

#[test]
fn an_over_budget_dispatch_is_never_silently_admitted() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    // A long series of over-budget requests: every one refused, none drawn.
    for i in 0..8 {
        let decision = meter.dispatch("worker-1", 101 + i, "burst").unwrap();
        assert!(
            matches!(decision, Decision::Refused { .. }),
            "request {i} was not refused: {decision:?}"
        );
    }
    assert_eq!(meter.total_drawn(), 300);
    assert_eq!(meter.remaining("worker-1"), Some(100));
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn the_default_policy_refuses_and_the_degrade_policy_admits_less() {
    // The default refuses.
    let mut strict = standard_meter();
    strict
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let strict_decision = strict
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    assert!(matches!(strict_decision, Decision::Refused { .. }));

    // The degrade policy admits the largest charge that still fits, and says so.
    let mut degrading = Meter::with_policy("orchestrator", 1000, OverspendPolicy::Degrade).unwrap();
    degrading.grant_crew("crew-alpha", 600).unwrap();
    degrading
        .grant_worker("crew-alpha", "worker-1", 400)
        .unwrap();
    degrading
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let decision = degrading
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    match decision {
        Decision::Degraded {
            requested,
            charged,
            remaining,
        } => {
            assert_eq!(requested, 200);
            assert_eq!(charged, 100);
            assert_eq!(remaining, 0);
        }
        other => panic!("expected a degradation, got {other:?}"),
    }
    assert_eq!(decision.tristate(), 0);
    assert_eq!(decision.code(), "DEGRADED");
    // The reduction is never silent: it is receipted, and the books agree.
    assert_eq!(degrading.total_drawn(), 400);
    assert_eq!(degrading.remaining("worker-1"), Some(0));
    let entry = degrading.receipts().get(1).unwrap();
    assert_eq!(entry.receipt.action_kind, "meter-degrade");
    assert!(entry.receipt.verdict.refusal().is_some());
    assert!(degrading.verify_conservation().is_ok());
}

#[test]
fn a_degrade_with_no_headroom_left_refuses_rather_than_admitting_nothing() {
    let mut meter = Meter::with_policy("orchestrator", 1000, OverspendPolicy::Degrade).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
    meter
        .dispatch("worker-1", 400, "summarize: report.pdf")
        .unwrap();
    assert_eq!(meter.remaining("worker-1"), Some(0));

    // Nothing is left to degrade into: the dispatch is refused.
    let decision = meter
        .dispatch("worker-1", 100, "translate: contract.txt")
        .unwrap();
    assert!(matches!(decision, Decision::Refused { .. }));
    assert_eq!(meter.total_drawn(), 400);
    assert!(meter.verify_conservation().is_ok());
}
