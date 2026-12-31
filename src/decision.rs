//! The three-valued dispatch decision, and its mapping onto honest-core's
//! closed verdict vocabulary.
//!
//! A dispatch reaches the meter and comes out one of three ways.
//!
//! | decision | trit | honest-core `Verdict` | meaning |
//! |---|---|---|---|
//! | [`Decision::Admitted`] | +1 | `Accept` | the request fit every scope in the chain |
//! | [`Decision::Degraded`] | 0 | `Refuse(Budget)` | it did not fit; a reduced charge was admitted |
//! | [`Decision::Refused`] | -1 | `Refuse(Budget)` or `Refuse(Infeasible)` | it did not fit and nothing was admitted |
//!
//! Both over-budget outcomes map onto `Refusal::Budget`, and that is
//! deliberate: honest-core's closed vocabulary has no code for "admitted in
//! part", and the family rule is that a new refusal kind is a new minor
//! version of `honest-core`, never an ad-hoc string. So the *request as
//! stated* — which really did exceed the usable headroom — is reported as
//! the budget refusal it is, while the amount that was actually admitted
//! stays in this crate's own decision and in the receipt's payload. See
//! `DISCOVERY.md` for the full argument.

use honest_core::{Cert, Refusal, Value, Verdict};

use crate::scope::ScopeId;

/// The certificate kind every budget refusal carries.
pub const OVERSPEND_CERT_KIND: &str = "budget-meter/overspend";

/// The certificate unit every budget refusal carries.
pub const OVERSPEND_CERT_UNIT: &str = "quanta";

/// The composition-rule slot value for a refusal that named no reduction.
pub const OVERSPEND_RULE: &str = "budget-meter/overspend";

/// The composition-rule slot value for a refusal that admitted a reduction.
pub const DEGRADE_RULE: &str = "budget-meter/degrade";

/// What to do with a dispatch that does not fit the remaining allowance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverspendPolicy {
    /// Refuse it. Nothing is drawn, and the refusal is receipted.
    #[default]
    Refuse,
    /// Admit it at the largest charge that still fits, and receipt the
    /// reduction. The reduction is never silent: the decision says so and
    /// the receipt says so.
    Degrade,
}

/// What the meter decided about a dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The request fit every scope in the chain and was admitted in full.
    Admitted {
        /// The quanta drawn.
        charge: u64,
        /// What the charging scope had left after the draw.
        remaining: u64,
    },
    /// The request did not fit; it was admitted at the largest charge that
    /// did fit.
    Degraded {
        /// The charge asked for.
        requested: u64,
        /// The charge actually drawn.
        charged: u64,
        /// What the charging scope had left after the draw.
        remaining: u64,
    },
    /// The request was refused. Nothing was drawn.
    Refused {
        /// The charge asked for.
        requested: u64,
        /// The headroom that was left at the binding scope.
        remaining: u64,
        /// How far the request overshot the headroom.
        overspend: u64,
        /// The scope whose headroom was the binding constraint.
        binding: ScopeId,
        /// Why it was refused.
        why: Refusal,
    },
}

impl Decision {
    /// The stable wire code: `ADMITTED`, `DEGRADED` or `REFUSED`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Admitted { .. } => "ADMITTED",
            Self::Degraded { .. } => "DEGRADED",
            Self::Refused { .. } => "REFUSED",
        }
    }

    /// The trit: `+1` admitted, `0` degraded, `-1` refused.
    pub fn tristate(&self) -> i8 {
        match self {
            Self::Admitted { .. } => 1,
            Self::Degraded { .. } => 0,
            Self::Refused { .. } => -1,
        }
    }

    /// Whether the dispatch went ahead.
    ///
    /// A degraded dispatch *did* go ahead, at a reduced charge — so this is
    /// true for it even though `to_verdict` reports a refusal. Consumers
    /// that gate on the shared vocabulary should read the decision, not the
    /// verdict alone.
    pub fn dispatched(&self) -> bool {
        !matches!(self, Self::Refused { .. })
    }

    /// The quanta this decision drew. Zero for a refusal.
    pub fn draw(&self) -> i64 {
        match self {
            Self::Admitted { charge, .. } => *charge as i64,
            Self::Degraded { charged, .. } => *charged as i64,
            Self::Refused { .. } => 0,
        }
    }

    /// The honest-core verdict this maps to.
    ///
    /// The mapping is the family's: no ad-hoc strings, the closed refusal
    /// vocabulary only, and the certificate's bound carries the overspend in
    /// quanta so the receipt *names* the number that stopped the dispatch.
    pub fn to_verdict(&self) -> Verdict {
        match self {
            Self::Admitted { .. } => Verdict::Accept,
            Self::Degraded {
                requested, charged, ..
            } => Verdict::Refuse {
                why: Refusal::Budget,
                cert: Some(Cert {
                    kind: OVERSPEND_CERT_KIND,
                    unit: OVERSPEND_CERT_UNIT,
                    bound: Value::int((requested - charged) as i64),
                    rule: Some(DEGRADE_RULE),
                }),
            },
            Self::Refused { overspend, why, .. } => Verdict::Refuse {
                why: *why,
                cert: Some(Cert {
                    kind: OVERSPEND_CERT_KIND,
                    unit: OVERSPEND_CERT_UNIT,
                    bound: Value::int(*overspend as i64),
                    rule: Some(OVERSPEND_RULE),
                }),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_values_map_onto_the_closed_vocabulary() {
        let admitted = Decision::Admitted {
            charge: 100,
            remaining: 300,
        };
        assert_eq!(admitted.to_verdict(), Verdict::Accept);
        assert!(admitted.to_verdict().accepted());
        assert!(admitted.dispatched());

        let degraded = Decision::Degraded {
            requested: 200,
            charged: 100,
            remaining: 0,
        };
        match degraded.to_verdict() {
            Verdict::Refuse { why, cert } => {
                assert_eq!(why, Refusal::Budget);
                let cert = cert.expect("a degraded dispatch names its reduction");
                assert_eq!(cert.kind, OVERSPEND_CERT_KIND);
                assert_eq!(cert.unit, OVERSPEND_CERT_UNIT);
                assert_eq!(cert.bound.num(), 100);
                assert_eq!(cert.rule, Some(DEGRADE_RULE));
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        // A degraded dispatch still went ahead, at a reduced charge.
        assert!(degraded.dispatched());
        assert_eq!(degraded.draw(), 100);

        let refused = Decision::Refused {
            requested: 200,
            remaining: 100,
            overspend: 100,
            binding: "worker-1",
            why: Refusal::Budget,
        };
        match refused.to_verdict() {
            Verdict::Refuse { why, cert } => {
                assert_eq!(why, Refusal::Budget);
                let cert = cert.expect("a refusal names its overspend");
                assert_eq!(cert.bound.num(), 100);
                assert_eq!(cert.rule, Some(OVERSPEND_RULE));
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert!(!refused.dispatched());
        assert_eq!(refused.draw(), 0);
    }

    #[test]
    fn codes_and_trits_cover_the_three_values() {
        let admitted = Decision::Admitted {
            charge: 1,
            remaining: 1,
        };
        assert_eq!(admitted.code(), "ADMITTED");
        assert_eq!(admitted.tristate(), 1);

        let degraded = Decision::Degraded {
            requested: 2,
            charged: 1,
            remaining: 0,
        };
        assert_eq!(degraded.code(), "DEGRADED");
        assert_eq!(degraded.tristate(), 0);

        let refused = Decision::Refused {
            requested: 2,
            remaining: 1,
            overspend: 1,
            binding: "w",
            why: Refusal::Budget,
        };
        assert_eq!(refused.code(), "REFUSED");
        assert_eq!(refused.tristate(), -1);
    }

    #[test]
    fn the_default_policy_refuses() {
        assert_eq!(OverspendPolicy::default(), OverspendPolicy::Refuse);
    }
}
