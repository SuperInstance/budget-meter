//! The budget hierarchy: scopes, their allowances, and the tree they form.
//!
//! A scope is one node of the budget tree — a worker, the crew it belongs
//! to, the orchestrator above that. Each scope carries an **allowance**: the
//! most it may ever have drawn. A worker never holds more than its crew
//! allows, and a crew never holds more than the orchestrator allows; those
//! two relations are the hierarchy, and they are checked when a scope is
//! granted, not after the fact.

use std::collections::BTreeMap;

/// A scope's stable identity.
///
/// Scope labels are `&'static str` because every receipt names its actor
/// statically (`receipt_ledger::Receipt::new` takes `&'static str`), and a
/// budget record whose reader cannot name the spender is not a record.
pub type ScopeId = &'static str;

/// One node of the budget hierarchy.
///
/// A scope has an **allowance** (the most it may ever have drawn), a
/// **parent** (the scope it answers to), and a counter of what it has drawn
/// *itself*. What it has drawn *through* its children is derived from the
/// tree, so a draw never has to be counted twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    id: ScopeId,
    parent: Option<ScopeId>,
    allowance: u64,
    own_drawn: i64,
}

impl Scope {
    pub(crate) fn new(id: ScopeId, parent: Option<ScopeId>, allowance: u64) -> Self {
        Self {
            id,
            parent,
            allowance,
            own_drawn: 0,
        }
    }

    /// The scope's label.
    pub fn id(&self) -> ScopeId {
        self.id
    }

    /// The scope this one answers to, if any. The root has none.
    pub fn parent(&self) -> Option<ScopeId> {
        self.parent
    }

    /// The most this scope may ever have drawn.
    pub fn allowance(&self) -> u64 {
        self.allowance
    }

    /// What this scope has drawn directly, not counting its children.
    ///
    /// Negative after a refund: a settlement that came in under its
    /// reservation gives the difference back.
    pub fn own_drawn(&self) -> i64 {
        self.own_drawn
    }

    pub(crate) fn add_drawn(&mut self, delta: i64) {
        self.own_drawn += delta;
    }
}

/// The children of every scope, keyed by parent.
///
/// Kept beside the scopes so the tree can be walked without borrowing the
/// scope map twice.
pub(crate) type Children = BTreeMap<ScopeId, Vec<ScopeId>>;
