//! Conservation: the line items, the scope counters and the escrow ledger are
//! three accounts of the same fact, and they must agree.

use budget_meter::{ConservationFault, Error, LineItemFault, LineKind, Meter};

mod common;
use common::standard_meter;

#[test]
fn the_line_items_sum_to_the_total_drawn() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap(); // refused

    let sum: i64 = meter.line_items().iter().map(|i| i.draw()).sum();
    assert_eq!(sum, meter.total_drawn());
    assert_eq!(sum, 300);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn the_scope_counters_agree_with_the_line_items() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    assert_eq!(meter.scope("worker-1").unwrap().own_drawn(), 300);
    assert_eq!(meter.scope("crew-alpha").unwrap().own_drawn(), 0);
    assert_eq!(meter.scope("orchestrator").unwrap().own_drawn(), 0);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn the_escrow_ledger_agrees_with_the_meter() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    // escrow-budget keeps its own buckets; the meter keeps its own counter.
    let audit = meter.escrow_audit();
    assert_eq!(audit.escrow + audit.quarantine + audit.spent, 300);
    assert_eq!(meter.total_drawn(), 300);
    assert!(meter.verify_escrow().is_ok());
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn the_orchestrators_headroom_is_the_pools_free_balance() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    // The orchestrator's allowance IS the pool's size, so its headroom and
    // the pool's free balance are the same number.
    let audit = meter.escrow_audit();
    assert_eq!(meter.remaining("orchestrator"), Some(audit.available));
    assert_eq!(audit.available, 700);

    meter.dispatch("worker-1", 50, "index: notes.txt").unwrap();
    let audit = meter.escrow_audit();
    assert_eq!(meter.remaining("orchestrator"), Some(audit.available));
    assert_eq!(audit.available, 650);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn a_tampered_line_item_is_caught_by_the_receipt_that_carries_it() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    // Change a charge in the record: the receipt that binds it no longer
    // matches.
    meter.line_items_mut()[0].kind = LineKind::Charged { charge: 999 };

    match meter.verify_line_items() {
        Err(LineItemFault::DigestMismatch { index }) => assert_eq!(index, 0),
        other => panic!("expected a digest mismatch, got {other:?}"),
    }
}

#[test]
fn a_tampered_line_item_is_caught_by_the_conservation_check() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    meter.line_items_mut()[0].kind = LineKind::Charged { charge: 999 };

    match meter.verify_conservation() {
        Err(ConservationFault::LineItemsDisagree {
            drawn,
            line_items,
            scope,
        }) => {
            assert_eq!(drawn, 300);
            assert_eq!(line_items, 999);
            assert_eq!(scope, "worker-1");
        }
        other => panic!("expected a line-item disagreement, got {other:?}"),
    }
}

#[test]
fn a_settlement_under_the_reservation_refunds_and_keeps_the_books_consistent() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let settled = meter.settle("worker-1", 250).unwrap();
    assert_eq!(settled, 250);

    // 50 came back; the meter and the escrow agree on 250.
    assert_eq!(meter.total_drawn(), 250);
    let audit = meter.escrow_audit();
    assert_eq!(audit.escrow + audit.quarantine + audit.spent, 250);
    assert_eq!(audit.spent, 250);
    assert_eq!(meter.remaining("worker-1"), Some(150));
    assert!(meter.verify_conservation().is_ok());
    assert!(meter.verify_line_items().is_ok());
    // The refund is its own line item, carrying a negative draw.
    let last = meter.line_items().last().unwrap();
    assert!(matches!(last.kind, LineKind::Refunded { amount: 50 }));
    assert_eq!(last.draw(), -50);
}

#[test]
fn a_settlement_above_the_reservation_is_refused_and_changes_nothing() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let err = meter
        .settle("worker-1", 500)
        .expect_err("a settlement above the reservation must be refused");
    assert_eq!(
        err,
        Error::Overcharge {
            requested: 500,
            reserved: 300,
        }
    );

    // The books did not move: the full 300 is still drawn.
    assert_eq!(meter.total_drawn(), 300);
    assert_eq!(meter.remaining("worker-1"), Some(100));
    let audit = meter.escrow_audit();
    assert_eq!(audit.escrow + audit.quarantine + audit.spent, 300);
    // The refusal is on the chain, and it drew nothing.
    let last = meter.line_items().last().unwrap();
    assert!(matches!(last.kind, LineKind::Rejected { .. }));
    assert_eq!(last.draw(), 0);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn a_replayed_dispatch_draws_nothing() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let err = meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .expect_err("the same dispatch must not draw twice");
    assert_eq!(
        err,
        Error::DuplicateEffect {
            scope: "worker-1",
            effect: "summarize: report.pdf".to_string(),
            charged: 300,
        }
    );
    assert_eq!(meter.total_drawn(), 300);
    let audit = meter.escrow_audit();
    assert_eq!(audit.escrow + audit.quarantine + audit.spent, 300);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn an_epoch_fence_holds_the_money_without_moving_it() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    let report = meter.advance_epoch().unwrap();
    // The dispatched work is quarantined: its outcome is uncertain.
    assert_eq!(report.quarantined.len(), 1);
    assert!(report.released.is_empty());

    // The money is still drawn, and still held by the escrow ledger.
    assert_eq!(meter.total_drawn(), 300);
    let audit = meter.escrow_audit();
    assert_eq!(audit.quarantine, 300);
    assert_eq!(audit.escrow + audit.quarantine + audit.spent, 300);
    assert!(meter.verify_conservation().is_ok());
    // The quarantine is on the chain.
    let last = meter.line_items().last().unwrap();
    assert!(matches!(last.kind, LineKind::Quarantined { held: 300 }));
    assert_eq!(last.draw(), 0);
}

#[test]
fn a_quarantined_dispatch_can_still_be_settled() {
    let mut meter = standard_meter();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    meter.advance_epoch().unwrap();

    meter.settle("worker-1", 300).unwrap();
    assert_eq!(meter.total_drawn(), 300);
    let audit = meter.escrow_audit();
    assert_eq!(audit.spent, 300);
    assert_eq!(audit.quarantine, 0);
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn the_meter_refuses_a_request_it_cannot_book_exactly() {
    let mut meter = Meter::new("orchestrator", 100).unwrap();

    let err = meter
        .dispatch("orchestrator", budget_meter::MAX_AMOUNT + 1, "too: big")
        .expect_err("an amount above the bookable bound must be refused");
    assert_eq!(
        err,
        Error::AmountTooLarge {
            requested: budget_meter::MAX_AMOUNT + 1,
            max: budget_meter::MAX_AMOUNT,
        }
    );
    // An amount inside the bound but above the scope's whole allowance is a
    // decision, not an error: refused as infeasible.
    let decision = meter
        .dispatch("orchestrator", 101, "over: capacity")
        .unwrap();
    assert!(matches!(decision, budget_meter::Decision::Refused { .. }));
    assert_eq!(decision.draw(), 0);
    let err = meter
        .dispatch("orchestrator", 0, "zero")
        .expect_err("a zero charge is not a dispatch");
    assert_eq!(err, Error::ZeroAmount);
    assert_eq!(meter.total_drawn(), 0);
}
