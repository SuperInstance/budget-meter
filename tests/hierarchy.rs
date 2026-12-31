//! The hierarchy invariant: a worker cannot be granted more than its crew
//! allows, a crew cannot be granted more than the orchestrator allows, and a
//! dispatch draws down every scope above it.

use budget_meter::{Decision, Error, Meter};

mod common;
use common::standard_meter;

#[test]
fn a_worker_cannot_be_granted_more_than_its_crew_allows() {
    let mut meter = standard_meter();

    // The crew holds 600; a worker may not hold 700.
    let err = meter
        .grant_worker("crew-alpha", "worker-2", 700)
        .expect_err("a grant above the crew's allowance must be refused");
    match err {
        Error::HierarchyViolation {
            scope,
            parent,
            requested,
            parent_allowance,
            allowed,
        } => {
            assert_eq!(scope, "worker-2");
            assert_eq!(parent, "crew-alpha");
            assert_eq!(requested, 700);
            assert_eq!(parent_allowance, 600);
            // worker-1 already holds 400 of the crew's 600.
            assert_eq!(allowed, 200);
        }
        other => panic!("expected a hierarchy violation, got {other:?}"),
    }
    // The refused grant left no scope behind.
    assert!(meter.scope("worker-2").is_none());
    assert!(meter.remaining("worker-2").is_none());
}

#[test]
fn a_crew_cannot_be_granted_more_than_the_orchestrator_allows() {
    let mut meter = Meter::new("orchestrator", 1000).unwrap();

    let err = meter
        .grant_crew("crew-huge", 1_500)
        .expect_err("a crew above the orchestrator's allowance must be refused");
    match err {
        Error::HierarchyViolation {
            scope,
            parent,
            requested,
            parent_allowance,
            allowed,
        } => {
            assert_eq!(scope, "crew-huge");
            assert_eq!(parent, "orchestrator");
            assert_eq!(requested, 1_500);
            assert_eq!(parent_allowance, 1_000);
            assert_eq!(allowed, 1_000);
        }
        other => panic!("expected a hierarchy violation, got {other:?}"),
    }
    assert!(meter.scope("crew-huge").is_none());
}

#[test]
fn a_crews_workers_cannot_together_exceed_the_crew() {
    let mut meter = Meter::new("orchestrator", 1000).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();

    // 400 + 400 would be 800 against a crew that allows 600.
    let err = meter
        .grant_worker("crew-alpha", "worker-2", 400)
        .expect_err("the siblings' grants must not exceed the crew");
    match err {
        Error::HierarchyViolation {
            parent, allowed, ..
        } => {
            assert_eq!(parent, "crew-alpha");
            assert_eq!(allowed, 200);
        }
        other => panic!("expected a hierarchy violation, got {other:?}"),
    }
    assert!(meter.scope("worker-2").is_none());
}

#[test]
fn a_dispatch_draws_down_every_scope_in_its_chain() {
    let mut meter = standard_meter();

    meter
        .dispatch("worker-1", 300, "summarize: report.pdf")
        .unwrap();

    assert_eq!(meter.remaining("worker-1"), Some(100));
    assert_eq!(meter.remaining("crew-alpha"), Some(300));
    assert_eq!(meter.remaining("orchestrator"), Some(700));
    // The same 300 is what the meter says it drew.
    assert_eq!(meter.total_drawn(), 300);
}

#[test]
fn an_ancestors_headroom_can_bind_and_the_refusal_names_it() {
    let mut meter = standard_meter();

    // The orchestrator spends on its own account, over-committing itself:
    // it granted 600 to the crew and then spent 700 of its own 1000.
    meter
        .dispatch("orchestrator", 700, "orchestrate: fleet")
        .unwrap();
    assert_eq!(meter.remaining("orchestrator"), Some(300));

    // The worker still has 400 of its own, but the orchestrator has only 300.
    let decision = meter
        .dispatch("worker-1", 350, "summarize: report.pdf")
        .unwrap();
    match decision {
        Decision::Refused {
            requested,
            remaining,
            overspend,
            binding,
            ..
        } => {
            assert_eq!(requested, 350);
            assert_eq!(remaining, 300);
            assert_eq!(overspend, 50);
            // The binding constraint is the ancestor, not the worker.
            assert_eq!(binding, "orchestrator");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    // Nothing was drawn by the refused dispatch.
    assert_eq!(meter.total_drawn(), 700);
}

#[test]
fn the_hierarchy_holds_after_every_dispatch() {
    let mut meter = standard_meter();
    meter.dispatch("worker-1", 100, "summarize: a").unwrap();
    meter.dispatch("worker-1", 100, "summarize: b").unwrap();
    meter.dispatch("crew-alpha", 50, "crew: triage").unwrap();

    // worker (400) <= crew (600) <= orchestrator (1000).
    let worker = meter.scope("worker-1").unwrap();
    let crew = meter.scope("crew-alpha").unwrap();
    let orchestrator = meter.scope("orchestrator").unwrap();
    assert!(worker.allowance() <= crew.allowance());
    assert!(crew.allowance() <= orchestrator.allowance());
    assert!(meter.verify_conservation().is_ok());
}

#[test]
fn a_scope_may_not_be_granted_twice() {
    let mut meter = standard_meter();
    let err = meter
        .grant_worker("crew-alpha", "worker-1", 10)
        .expect_err("a duplicate scope must be refused");
    assert_eq!(err, Error::DuplicateScope("worker-1"));
}
