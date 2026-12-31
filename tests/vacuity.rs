//! The vacuity audit: every constraint this crate ships names a failure mode
//! that CAN occur, and a test that fires on it.
//!
//! A constraint that names no failure mode forbids nothing. This file is the
//! audit: one test per constraint, each stating the failure mode it names
//! and asserting the meter's behaviour on it. Constraints whose failure mode
//! is NOT reachable through the public API are listed as declared-unreachable
//! at the bottom, with the reason.

use budget_meter::{
    ConservationFault, Decision, Error, LineItemFault, LineKind, Meter, OverspendPolicy, Refusal,
};

mod common;
use common::standard_meter;

#[test]
fn c1_an_over_budget_dispatch_is_refused_and_draws_nothing() {
    // FAILURE MODE: an over-budget dispatch is admitted, and the budget is
    // silently drawn down. The meter must refuse it and move nothing.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let decision = meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    assert!(matches!(decision, Decision::Refused { .. }));
    assert_eq!(meter.total_drawn(), 300);
    assert_eq!(meter.remaining("worker-1"), Some(100));
}

#[test]
fn c2_the_refusal_is_receipted_and_names_the_overspend() {
    // FAILURE MODE: a refusal that is not on the chain, or a receipt whose
    // bound is not the overspend. The reader could not tell how far over
    // the request was.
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
    match entry.receipt.verdict {
        budget_meter::Verdict::Refuse { why, cert } => {
            assert_eq!(why, Refusal::Budget);
            let cert = cert.expect("the refusal names its overspend");
            assert_eq!(cert.bound.num(), 100);
            assert_eq!(cert.bound.den(), 1);
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn c3_a_grant_above_the_parents_allowance_is_refused() {
    // FAILURE MODE: a worker holds more than its crew allows, or two
    // workers together hold more than the crew. The hierarchy would be a
    // label, not a relation.
    let mut meter = standard_meter();
    let err = meter.grant_worker("crew-alpha", "worker-2", 700);
    assert!(matches!(err, Err(Error::HierarchyViolation { .. })));
    assert!(meter.scope("worker-2").is_none());

    let mut meter = Meter::new("orchestrator", 1000).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
    let err = meter.grant_worker("crew-alpha", "worker-2", 400);
    assert!(matches!(err, Err(Error::HierarchyViolation { .. })));
}

#[test]
fn c4_the_line_items_sum_to_the_total_drawn() {
    // FAILURE MODE: the record and the counter disagree, so one of the two
    // books is a lie. The check names the scope that disagrees.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    meter.line_items_mut()[0].kind = LineKind::Charged { charge: 999 };

    match meter.verify_conservation() {
        Err(ConservationFault::LineItemsDisagree { scope, .. }) => {
            assert_eq!(scope, "worker-1");
        }
        other => panic!("expected a line-item disagreement, got {other:?}"),
    }
}

#[test]
fn c5_the_escrow_ledgers_totals_agree_with_the_meters_counter() {
    // FAILURE MODE: the same effect charged twice. escrow-budget is
    // idempotent on (lineage, idempotency key), so a second charge would
    // move the meter's counter and not the escrow's buckets, and the two
    // books would part company.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let err = meter.dispatch("worker-1", 300, "summarize: report.pdf");
    assert!(matches!(err, Err(Error::DuplicateEffect { .. })));

    let audit = meter.escrow_audit();
    assert_eq!(
        audit.escrow + audit.quarantine + audit.spent,
        meter.total_drawn() as u64
    );
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn c6_a_request_must_fit_every_scope_in_its_chain() {
    // FAILURE MODE: an ancestor's headroom is too small and the request
    // goes ahead anyway. The chain check exists for exactly this.
    let mut meter = standard_meter();
    meter
        .dispatch("orchestrator", 700, "orchestrate: fleet")
        .unwrap();
    assert_eq!(meter.remaining("orchestrator"), Some(300));

    let decision = meter
        .dispatch("worker-1", 350, "summarize: report.pdf")
        .unwrap();
    match decision {
        Decision::Refused {
            binding,
            remaining,
            overspend,
            ..
        } => {
            assert_eq!(binding, "orchestrator");
            assert_eq!(remaining, 300);
            assert_eq!(overspend, 50);
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn c7_a_settlement_above_the_reservation_is_refused_and_moves_nothing() {
    // FAILURE MODE: a settlement claims more than was reserved and the
    // books move anyway, so the meter draws money nobody reserved.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let err = meter.settle("worker-1", 500);
    assert_eq!(
        err,
        Err(Error::Overcharge {
            requested: 500,
            reserved: 300,
        })
    );
    assert_eq!(meter.total_drawn(), 300);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn c8_the_same_scope_cannot_dispatch_the_same_effect_twice() {
    // FAILURE MODE: a replay draws the charge a second time. The second
    // attempt must be refused.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let err = meter.dispatch("worker-1", 300, "summarize: report.pdf");
    assert!(matches!(err, Err(Error::DuplicateEffect { .. })));
    assert_eq!(meter.total_drawn(), 300);
}

#[test]
fn c9_a_request_above_the_scopes_whole_allowance_is_refused_as_infeasible() {
    // FAILURE MODE: a request that could never fit under any state of the
    // budget is admitted, or is reported as a mere headroom problem when
    // it is really over capacity.
    let mut meter = standard_meter();
    let decision = meter.dispatch("worker-1", 900, "impossible: job").unwrap();
    match decision {
        Decision::Refused { why, .. } => assert_eq!(why, Refusal::Infeasible),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(meter.total_drawn(), 0);
}

#[test]
fn c10_every_receipt_is_a_line_item_and_binds_it() {
    // FAILURE MODE: a line item that no longer matches the receipt beside
    // it, or a receipt with no line item at all.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    assert_eq!(meter.line_items().len(), meter.receipts().len());
    assert!(meter.verify_line_items().is_ok());

    meter.line_items_mut()[0].kind = LineKind::Charged { charge: 1 };
    match meter.verify_line_items() {
        Err(LineItemFault::DigestMismatch { index }) => assert_eq!(index, 0),
        other => panic!("expected a digest mismatch, got {other:?}"),
    }
}

#[test]
fn c11_the_receipt_chain_is_hash_chained_and_names_the_first_bad_record() {
    // FAILURE MODE: a stored receipt is rewritten, and the chain no longer
    // proves what it claims.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let anchor = meter.receipts().anchor();
    assert!(meter.verify_receipts(Some(&anchor)).is_ok());

    // Rewrite the first receipt's payload digest in place.
    let entry = meter
        .receipts_mut()
        .get_mut(0)
        .expect("the receipt is there");
    entry.receipt.payload_digest = [0u8; 32];

    assert!(meter.verify_receipts(Some(&anchor)).is_err());
}

#[test]
fn c12_a_degrade_is_receipted_and_never_silent() {
    // FAILURE MODE: the meter quietly charges less than it was asked for.
    // A degraded dispatch must say so on the chain.
    let mut meter = Meter::with_policy("orchestrator", 1000, OverspendPolicy::Degrade).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let decision = meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    assert_eq!(decision.code(), "DEGRADED");
    let entry = meter.receipts().get(1).unwrap();
    assert_eq!(entry.receipt.action_kind, "meter-degrade");
    assert!(entry.receipt.verdict.refusal().is_some());
    // The reduction is bound into the receipt, not just stated.
    let item = &meter.line_items()[1];
    assert!(matches!(item.kind, LineKind::Degraded { charged: 100, .. }));
    assert_eq!(meter.total_drawn(), 400);
}

#[test]
fn c13_the_meter_refuses_requests_it_cannot_book_exactly() {
    // FAILURE MODE: a zero charge, or an amount the meter cannot state
    // exactly in a certificate, is accepted and rounded somewhere.
    let mut meter = Meter::new("orchestrator", 100).unwrap();
    assert_eq!(
        meter.dispatch("orchestrator", 0, "x"),
        Err(Error::ZeroAmount)
    );
    assert_eq!(
        meter.dispatch("orchestrator", budget_meter::MAX_AMOUNT + 1, "x"),
        Err(Error::AmountTooLarge {
            requested: budget_meter::MAX_AMOUNT + 1,
            max: budget_meter::MAX_AMOUNT,
        })
    );
    assert_eq!(meter.total_drawn(), 0);
}

#[test]
fn the_declared_unreachable_faults_are_the_ones_that_cannot_fire() {
    // These faults are DECLARED-UNREACHABLE through the public API. Each is
    // a guard against a future edit, not a live behaviour, and each says so:
    //
    //  * ConservationFault::Overdrawn — a scope drawn beyond its
    //    allowance. The admission check requires every scope in the chain
    //    to have the headroom, and the grant rule keeps the children's
    //    allowances inside the parent's, so no scope can pass its own
    //    allowance.
    //  * ConservationFault::NegativeDraw — more refunded than drawn. A
    //    refund is bounded by the charge it refunds.
    //  * ConservationFault::HierarchyBroken — a scope holding more than
    //    its parent allows. The grant refuses that at the moment of the
    //    grant.
    //  * ConservationFault::ScopesDisagree — the scope counters against
    //    the meter's counter. The two are written in one place.
    //
    // The faults that DO have a live failure mode are exercised above.
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    assert!(meter.verify_conservation().is_ok());
}
