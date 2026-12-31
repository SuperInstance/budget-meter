//! Errors, conservation faults, and the admissibility bound on amounts.

use crate::scope::ScopeId;

/// The largest amount the meter will book, in quanta.
///
/// Amounts are `u64` inside the meter but must fit in an `i64`, because
/// the overspend is stated exactly in a certificate bound
/// (`honest_core::Value::int`). A request above this bound is refused
/// rather than rounded — the meter never rounds a number it is about to
/// write into a record.
pub const MAX_AMOUNT: u64 = i64::MAX as u64;

/// Why the meter refused to act.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A scope label was empty. An unnameable scope cannot be receipted.
    EmptyScope,
    /// A scope with this label already exists.
    DuplicateScope(ScopeId),
    /// No scope with this label.
    UnknownScope(ScopeId),
    /// The parent of the scope being granted does not exist.
    UnknownParent(ScopeId),
    /// The grant would give a scope more than its parent allows.
    HierarchyViolation {
        /// The scope being granted.
        scope: ScopeId,
        /// The parent that would be exceeded.
        parent: ScopeId,
        /// The allowance asked for.
        requested: u64,
        /// The most the parent could still allow, grant headroom aside.
        parent_allowance: u64,
        /// The grant headroom the parent has left.
        allowed: u64,
    },
    /// A charge of zero was asked for. Zero draws nothing, so it is not a
    /// dispatch.
    ZeroAmount,
    /// The amount asked for is larger than the meter will book.
    AmountTooLarge {
        /// The amount asked for.
        requested: u64,
        /// The largest amount the meter books.
        max: u64,
    },
    /// The effect label was empty. An effect nobody can name cannot be
    /// replayed against.
    EmptyEffect,
    /// This scope already dispatched this effect; the second one would
    /// draw the same charge twice.
    DuplicateEffect {
        /// The scope that already dispatched it.
        scope: ScopeId,
        /// The effect that was already dispatched.
        effect: String,
        /// The charge already drawn for it.
        charged: u64,
    },
    /// The settlement claims more than was reserved.
    Overcharge {
        /// The charge the settlement claimed.
        requested: u64,
        /// The charge that was reserved.
        reserved: u64,
    },
    /// The scope has no open reservation to settle.
    NothingOpen(ScopeId),
    /// The escrow ledger refused the operation.
    Escrow(escrow_budget::Error),
    /// The receipt ledger refused the receipt.
    Ledger(receipt_ledger::PushError),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyScope => write!(f, "scope label is empty"),
            Self::DuplicateScope(s) => write!(f, "scope {s} already exists"),
            Self::UnknownScope(s) => write!(f, "unknown scope {s}"),
            Self::UnknownParent(s) => write!(f, "unknown parent scope {s}"),
            Self::HierarchyViolation {
                scope,
                parent,
                requested,
                parent_allowance,
                allowed,
            } => write!(
                f,
                "granting {scope} {requested} exceeds what {parent} allows ({} left of {})",
                allowed, parent_allowance
            ),
            Self::ZeroAmount => write!(f, "amount is zero"),
            Self::AmountTooLarge { requested, max } => {
                write!(
                    f,
                    "amount {requested} exceeds the largest bookable amount {max}"
                )
            }
            Self::EmptyEffect => write!(f, "effect label is empty"),
            Self::DuplicateEffect {
                scope,
                effect,
                charged,
            } => write!(
                f,
                "{scope} already dispatched {effect:?} (charged {charged}); a replay draws nothing"
            ),
            Self::Overcharge {
                requested,
                reserved,
            } => write!(
                f,
                "settlement claims {requested} but only {reserved} was reserved"
            ),
            Self::NothingOpen(s) => write!(f, "scope {s} has no open reservation"),
            Self::Escrow(e) => write!(f, "escrow ledger refused: {e}"),
            Self::Ledger(e) => write!(f, "receipt ledger refused: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Why a conservation check failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConservationFault {
    /// The line items do not sum to the amount the meter says it drew.
    LineItemsDisagree {
        /// The amount the meter says it drew.
        drawn: i64,
        /// The sum of the line items.
        line_items: i64,
        /// The scope whose line items disagree with the scope counters.
        scope: ScopeId,
    },
    /// The scope counters do not sum to the amount the meter says it drew.
    ScopesDisagree {
        /// The amount the meter says it drew.
        drawn: i64,
        /// The sum of the scope counters.
        scopes: i64,
    },
    /// The escrow ledger's own buckets do not sum to the amount the meter
    /// says it drew. Two independent implementations of the same fact
    /// disagree, so one of them is wrong.
    EscrowDisagrees {
        /// The amount the meter says it drew.
        drawn: i64,
        /// What the escrow ledger holds plus what it has spent.
        escrow: u64,
    },
    /// A scope has drawn more than its allowance.
    Overdrawn {
        /// The scope that is overdrawn.
        scope: ScopeId,
        /// Its allowance.
        allowance: u64,
        /// What it has drawn.
        drawn: i64,
    },
    /// A scope's drawn amount is negative: more was refunded than was
    /// drawn.
    NegativeDraw {
        /// The scope.
        scope: ScopeId,
        /// Its drawn amount.
        drawn: i64,
    },
    /// The hierarchy no longer holds: a scope holds more than its parent
    /// allows.
    HierarchyBroken {
        /// The scope.
        scope: ScopeId,
        /// Its parent.
        parent: ScopeId,
        /// The scope's allowance.
        allowance: u64,
        /// The parent's allowance.
        parent_allowance: u64,
    },
}

impl core::fmt::Display for ConservationFault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::LineItemsDisagree {
                drawn,
                line_items,
                scope,
            } => write!(
                f,
                "line items sum to {line_items} but the meter says it drew {drawn} (scope {scope})"
            ),
            Self::ScopesDisagree { drawn, scopes } => write!(
                f,
                "scope counters sum to {scopes} but the meter says it drew {drawn}"
            ),
            Self::EscrowDisagrees { drawn, escrow } => write!(
                f,
                "the escrow ledger holds and has spent {escrow} but the meter says it drew {drawn}"
            ),
            Self::Overdrawn {
                scope,
                allowance,
                drawn,
            } => write!(
                f,
                "scope {scope} has drawn {drawn} against an allowance of {allowance}"
            ),
            Self::NegativeDraw { scope, drawn } => {
                write!(f, "scope {scope} has a negative drawn amount ({drawn})")
            }
            Self::HierarchyBroken {
                scope,
                parent,
                allowance,
                parent_allowance,
            } => write!(
                f,
                "scope {scope} holds {allowance} while its parent {parent} allows {parent_allowance}"
            ),
        }
    }
}

impl std::error::Error for ConservationFault {}

/// Why a line item does not match the receipt that carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineItemFault {
    /// The meter kept a different number of line items than receipts.
    CountMismatch {
        /// How many line items the meter kept.
        line_items: usize,
        /// How many receipts the ledger holds.
        receipts: usize,
    },
    /// The receipt at this position does not bind the line item's bytes.
    DigestMismatch {
        /// The 0-based position of the broken line item.
        index: usize,
    },
    /// The line item claims a different receipt position than the receipt
    /// it sits beside.
    SequenceMismatch {
        /// The 0-based position of the broken line item.
        index: usize,
        /// The position the line item claims.
        line_item: u64,
        /// The position the receipt carries.
        receipt: u64,
    },
}

impl core::fmt::Display for LineItemFault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::CountMismatch {
                line_items,
                receipts,
            } => write!(
                f,
                "the meter kept {line_items} line items but the ledger holds {receipts} receipts"
            ),
            Self::DigestMismatch { index } => {
                write!(f, "the receipt at {index} does not bind its line item")
            }
            Self::SequenceMismatch {
                index,
                line_item,
                receipt,
            } => write!(
                f,
                "line item {index} claims receipt {line_item} but sits beside receipt {receipt}"
            ),
        }
    }
}

impl std::error::Error for LineItemFault {}
