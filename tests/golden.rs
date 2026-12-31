//! The pinned golden: one real run, its bytes frozen, and the proof that
//! two runs of the same scenario are identical.

use budget_meter::{Decision, Meter};

/// The scenario the golden is pinned from.
fn scenario() -> Meter {
    let mut meter = Meter::new("orchestrator", 1000).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
    // Admitted: fits every scope, draws exactly its cost.
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    // Refused: the headroom is 100 and the request is 200.
    meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    // Settled under the reservation: 50 comes back.
    meter.settle("worker-1", 250).unwrap();
    // Admitted again: 100 fits the 150 that is left.
    meter.dispatch("worker-1", 100, "index: notes.txt").unwrap();
    meter
}

#[test]
fn the_golden_scenario_produces_the_pinned_decisions() {
    let mut meter = Meter::new("orchestrator", 1000).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();

    let first = meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    assert_eq!(first.code(), "ADMITTED");
    assert_eq!(first.tristate(), 1);

    let second = meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    assert_eq!(second.code(), "REFUSED");
    assert_eq!(second.tristate(), -1);
    assert!(matches!(
        second,
        Decision::Refused {
            overspend: 100,
            binding: "worker-1",
            ..
        }
    ));

    meter.settle("worker-1", 250).unwrap();

    let third = meter.dispatch("worker-1", 100, "index: notes.txt").unwrap();
    assert_eq!(third.code(), "ADMITTED");

    assert_eq!(meter.total_drawn(), 350);
    assert_eq!(meter.remaining("worker-1"), Some(50));
    assert_eq!(meter.remaining("crew-alpha"), Some(250));
    assert_eq!(meter.remaining("orchestrator"), Some(650));
    assert_eq!(meter.line_items().len(), 4);
    assert_eq!(meter.receipts().len(), 4);
}

#[test]
fn the_golden_trail_is_pinned() {
    let meter = scenario();
    assert_eq!(meter.to_text(), "#0 meter-charge by worker-1: charged 300 quanta for \"summarize: report.pdf\" (epoch 0)\n#1 meter-refusal by worker-1: refused: asked 200, worker-1 had 100 left, overspend 100 for \"translate: contract.txt\" (epoch 0)\n#2 meter-refund by worker-1: refunded 50 quanta for \"summarize: report.pdf\" (epoch 0)\n#3 meter-charge by worker-1: charged 100 quanta for \"index: notes.txt\" (epoch 0)\n");
}

#[test]
fn the_golden_chain_root_is_pinned() {
    let meter = scenario();
    assert_eq!(
        receipt_ledger::digest_hex(&meter.receipts().root()),
        "43ef689b2e48f04d6ea5e70174fea7151532dcc30634e526ab6699664020bbe3"
    );
}

#[test]
fn the_golden_ledger_image_is_pinned() {
    let meter = scenario();
    // The export image: magic, version, count, head, then the rows.
    let image = meter.receipts().to_bytes();
    assert_eq!(&image[..4], b"RLDG");
    assert_eq!(image[4], 1);
    assert_eq!(u64::from_le_bytes(image[5..13].try_into().unwrap()), 4);
}

#[test]
fn two_runs_of_the_same_scenario_are_identical() {
    let first = scenario();
    let second = scenario();

    assert_eq!(first.receipts().root(), second.receipts().root());
    assert_eq!(first.to_text(), second.to_text());
    assert_eq!(first.total_drawn(), second.total_drawn());
    assert_eq!(first.receipts().to_bytes(), second.receipts().to_bytes());
    assert!(first.verify_line_items().is_ok());
    assert!(second.verify_line_items().is_ok());
    assert!(first.verify_conservation().is_ok());
    assert!(second.verify_conservation().is_ok());
}
