//! Pre-registered kills for the additive partial-admission path.
//! Kill statements: PRE-REGISTRATION.md. Existing tests are not edited.

use budget_meter::{Admission, Decision, Meter, OverspendPolicy, Refusal, Verdict};

fn degraded_meter() -> (Meter, Decision) {
    let mut meter = Meter::with_policy("orchestrator", 1000, OverspendPolicy::Degrade).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();
    let decision = meter
        .dispatch("worker-1", 200, "translate: contract.txt")
        .unwrap();
    (meter, decision)
}

#[test]
fn k_partial_admission_never_collapses_to_accept() {
    let (_meter, decision) = degraded_meter();
    match decision {
        Decision::Degraded {
            requested: 200,
            charged: 100,
            ..
        } => {}
        other => panic!("expected a degradation, got {other:?}"),
    }

    let admission = decision
        .to_admission()
        .expect("a degrade with a positive overspend is a partial admission");
    match admission {
        Admission::PartiallyAdmitted {
            admitted,
            refused,
            why,
        } => {
            assert_eq!(admitted.kind, "budget-meter/charged");
            assert_eq!(admitted.unit, "quanta");
            assert_eq!(admitted.bound.num(), 100);
            assert_eq!(refused.kind, "budget-meter/overspend");
            assert_eq!(refused.unit, "quanta");
            assert_eq!(refused.bound.num(), 100);
            assert_eq!(why, Refusal::Budget);
        }
        other => panic!("expected a partial admission, got {other:?}"),
    }
    assert!(!admission.accepted());
    assert_eq!(admission.as_verdict(), None);
    assert_eq!(admission.code(), "PARTIALLY-ADMITTED");
    assert!(admission.verify_code("ACCEPT").is_err());
    assert!(!admission.verifies_as_accept());

    // The published receipt mapping is unchanged.
    match decision.to_verdict() {
        Verdict::Refuse { why, cert } => {
            assert_eq!(why, Refusal::Budget);
            let cert = cert.expect("the legacy degrade verdict still names the reduction");
            assert_eq!(cert.bound.num(), 100);
        }
        other => panic!("legacy mapping moved: {other:?}"),
    }
    assert!(!decision.to_verdict().accepted());
    assert_eq!(decision.code(), "DEGRADED");
}

#[test]
fn k_zero_overspend_is_not_a_partial_admission() {
    let zero_overspend = Decision::Degraded {
        requested: 100,
        charged: 100,
        remaining: 0,
    };
    assert_eq!(zero_overspend.to_admission(), None);
    assert!(!matches!(
        zero_overspend.to_admission(),
        Some(Admission::PartiallyAdmitted { .. })
    ));

    let zero_charge = Decision::Degraded {
        requested: 100,
        charged: 0,
        remaining: 100,
    };
    assert_eq!(zero_charge.to_admission(), None);
}

#[test]
fn k_conserve_after_a_degraded_dispatch() {
    let (meter, decision) = degraded_meter();
    assert!(matches!(decision, Decision::Degraded { .. }));
    assert_eq!(meter.total_drawn(), 400);

    let line_sum: i64 = meter.line_items().iter().map(|item| item.draw()).sum();
    let audit = meter.escrow_audit();
    let escrow_held = audit.escrow + audit.quarantine + audit.spent;
    assert_eq!(line_sum, meter.total_drawn());
    assert_eq!(escrow_held as i64, meter.total_drawn());
    assert_eq!(meter.remaining("worker-1"), Some(0));
    assert!(meter.verify_conservation().is_ok());
    assert!(meter.verify_line_items().is_ok());

    // The degrade receipt still carries the published refusal mapping.
    let entry = meter.receipts().get(1).unwrap();
    assert_eq!(entry.receipt.action_kind, "meter-degrade");
    assert!(matches!(
        entry.receipt.verdict,
        Verdict::Refuse {
            why: Refusal::Budget,
            ..
        }
    ));
}

#[test]
fn admitted_and_refused_admissions_keep_the_published_verdicts() {
    let admitted = Decision::Admitted {
        charge: 300,
        remaining: 100,
    };
    let admission = admitted.to_admission().unwrap();
    assert!(admission.accepted());
    assert_eq!(admission.as_verdict(), Some(Verdict::Accept));
    assert_eq!(admitted.to_verdict(), Verdict::Accept);

    let refused = Decision::Refused {
        requested: 200,
        remaining: 100,
        overspend: 100,
        binding: "worker-1",
        why: Refusal::Budget,
    };
    let admission = refused.to_admission().unwrap();
    assert!(!admission.accepted());
    assert_eq!(admission.as_verdict(), Some(refused.to_verdict()));
}
