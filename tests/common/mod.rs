//! Shared fixtures.

#![allow(dead_code)]

use budget_meter::Meter;

/// A meter with an orchestrator (1000), a crew (600) and a worker (400).
pub fn standard_meter() -> Meter {
    let mut meter = Meter::new("orchestrator", 1000).unwrap();
    meter.grant_crew("crew-alpha", 600).unwrap();
    meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
    meter
}
