//! Line items: the budget's own record. One line item per receipt.
//!
//! The meter's ledger holds receipts; the budget's own record holds line
//! items. The two are the same length and in the same order: a receipt is
//! the *evidence* of a line item (it binds the line item's canonical bytes
//! by digest), and a line item is the *reading* of a receipt. Every receipt
//! the meter writes is a line item, and every line item the meter keeps has
//! a receipt.

use crate::scope::ScopeId;

/// What kind of line item this is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// A dispatch admitted in full: `charge` quanta drawn.
    Charged {
        /// The quanta drawn.
        charge: u64,
    },
    /// A dispatch admitted at a reduced charge: the request did not fit, so
    /// the largest charge that did fit was taken instead.
    Degraded {
        /// The charge asked for.
        requested: u64,
        /// The charge actually drawn.
        charged: u64,
    },
    /// A dispatch refused: nothing was drawn.
    Refused {
        /// The charge asked for.
        requested: u64,
        /// The headroom that was left at the binding scope.
        remaining: u64,
        /// How far the request overshot the headroom.
        overspend: u64,
        /// The scope whose headroom was the binding constraint.
        binding: ScopeId,
    },
    /// A settlement that claimed more than was reserved: refused, nothing
    /// drawn, the books untouched.
    Rejected {
        /// The charge the settlement claimed.
        requested: u64,
        /// The charge that was reserved.
        reserved: u64,
    },
    /// Quanta given back after a settlement came in under its reservation.
    Refunded {
        /// The quanta given back.
        amount: u64,
    },
    /// Work whose outcome became uncertain: the quanta stay held, neither
    /// spent nor returned.
    Quarantined {
        /// The quanta still held.
        held: u64,
    },
}

impl LineKind {
    /// The amount this line item draws. Negative for a refund.
    pub fn draw(&self) -> i64 {
        match self {
            LineKind::Charged { charge } => *charge as i64,
            LineKind::Degraded { charged, .. } => *charged as i64,
            LineKind::Refused { .. } => 0,
            LineKind::Rejected { .. } => 0,
            LineKind::Refunded { amount } => -(*amount as i64),
            LineKind::Quarantined { .. } => 0,
        }
    }

    /// The action kind the receipt carrying this line item is filed under.
    pub fn action_kind(&self) -> &'static str {
        match self {
            LineKind::Charged { .. } => "meter-charge",
            LineKind::Degraded { .. } => "meter-degrade",
            LineKind::Refused { .. } => "meter-refusal",
            LineKind::Rejected { .. } => "meter-rejection",
            LineKind::Refunded { .. } => "meter-refund",
            LineKind::Quarantined { .. } => "meter-quarantine",
        }
    }
}

/// One line of the budget's record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineItem {
    /// The receipt position this line item was written at.
    pub receipt_seq: u64,
    /// The scope the line item is booked against.
    pub scope: ScopeId,
    /// What kind of line item this is.
    pub kind: LineKind,
    /// The effect that was dispatched.
    pub effect: String,
    /// The epoch the line item was written in.
    pub epoch: u64,
}

impl LineItem {
    /// The amount this line item draws. Negative for a refund.
    pub fn draw(&self) -> i64 {
        self.kind.draw()
    }

    /// The canonical bytes this line item is bound by in its receipt.
    ///
    /// The family's conventions: a version tag (`BLMT1`), length-prefixed
    /// UTF-8 strings, little-endian integers, and no floats anywhere.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(96);
        out.extend_from_slice(b"BLMT1");
        put_str(&mut out, self.scope.as_bytes());
        put_str(&mut out, self.effect.as_bytes());
        out.extend_from_slice(&self.epoch.to_le_bytes());
        let (tag, charge, requested, remaining, binding) = match &self.kind {
            LineKind::Charged { charge } => (0u8, *charge, 0u64, 0u64, ""),
            LineKind::Degraded { requested, charged } => (1, *charged, *requested, 0, ""),
            LineKind::Refused {
                requested,
                remaining,
                binding,
                ..
            } => (2, 0, *requested, *remaining, *binding),
            LineKind::Rejected {
                requested,
                reserved,
            } => (3, 0, *requested, *reserved, ""),
            LineKind::Refunded { amount } => (4, 0, *amount, 0, ""),
            LineKind::Quarantined { held } => (5, 0, *held, 0, ""),
        };
        out.push(tag);
        out.extend_from_slice(&charge.to_le_bytes());
        out.extend_from_slice(&requested.to_le_bytes());
        out.extend_from_slice(&remaining.to_le_bytes());
        put_str(&mut out, binding.as_bytes());
        out
    }
}

fn put_str(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: LineKind) -> LineItem {
        LineItem {
            receipt_seq: 0,
            scope: "worker-1",
            kind,
            effect: "summarize: report.pdf".to_string(),
            epoch: 0,
        }
    }

    #[test]
    fn the_canonical_bytes_are_deterministic_and_tagged() {
        let charged = item(LineKind::Charged { charge: 300 });
        assert_eq!(charged.canonical_bytes(), charged.canonical_bytes());
        assert_eq!(&charged.canonical_bytes()[..5], b"BLMT1");
    }

    #[test]
    fn the_kinds_draw_their_own_amounts() {
        assert_eq!(item(LineKind::Charged { charge: 300 }).draw(), 300);
        assert_eq!(
            item(LineKind::Degraded {
                requested: 200,
                charged: 100,
            })
            .draw(),
            100
        );
        assert_eq!(
            item(LineKind::Refused {
                requested: 200,
                remaining: 100,
                overspend: 100,
                binding: "worker-1",
            })
            .draw(),
            0
        );
        assert_eq!(
            item(LineKind::Rejected {
                requested: 500,
                reserved: 300,
            })
            .draw(),
            0
        );
        assert_eq!(item(LineKind::Refunded { amount: 50 }).draw(), -50);
        assert_eq!(item(LineKind::Quarantined { held: 300 }).draw(), 0);
    }

    #[test]
    fn different_kinds_have_different_bytes_and_different_action_kinds() {
        let charged = item(LineKind::Charged { charge: 300 });
        let refunded = item(LineKind::Refunded { amount: 300 });
        assert_ne!(charged.canonical_bytes(), refunded.canonical_bytes());
        assert_ne!(
            LineKind::Charged { charge: 1 }.action_kind(),
            LineKind::Refunded { amount: 1 }.action_kind()
        );
        assert_eq!(
            LineKind::Charged { charge: 1 }.action_kind(),
            "meter-charge"
        );
    }
}
