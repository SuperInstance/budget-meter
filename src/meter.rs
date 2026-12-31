//! The metering engine.
//!
//! One engine holds a budget tree (worker <= crew <= orchestrator), the
//! escrow ledger that holds the quanta, and the receipt ledger that holds
//! the evidence. Every spend is a line item; every line item has a
//! receipt; every receipt is hash-chained.

use std::collections::BTreeMap;

use honest_core::{Cert, Outcome, Refusal, Value, Verdict};
use receipt_ledger::{payload_sha256, Anchor, Hlc, Ledger, Receipt};

use escrow_budget::Ledger as Escrow;

use crate::decision::{
    Decision, OverspendPolicy, OVERSPEND_CERT_KIND, OVERSPEND_CERT_UNIT, OVERSPEND_RULE,
};
use crate::error::{ConservationFault, Error, LineItemFault, MAX_AMOUNT};
use crate::line_item::{LineItem, LineKind};
use crate::scope::{Children, Scope, ScopeId};

/// The escrow ledger's root agent: the pool that holds the quanta.
///
/// The pool is a fixed internal label rather than the orchestrator's own
/// name, because escrow-budget refuses a delegation cycle: an agent cannot
/// delegate to itself. The orchestrator is a scope in the tree like any
/// other, and it may spend on its own account; the pool is only the money.
pub const POOL_AGENT: &str = "budget-meter/pool";

/// A reservation the meter has opened and not yet settled.
#[derive(Clone, Debug)]
struct OpenReservation {
    scope: ScopeId,
    effect: String,
    reservation: escrow_budget::ReservationId,
    charged: u64,
}

/// A metering engine over a hierarchical budget.
///
/// The engine keeps three things that must agree: the **line items** (the
/// budget's own record), the **scope counters** (what each scope has
/// drawn), and the **escrow ledger** (an independent implementation of the
/// same fact, which holds the quanta). `verify_conservation` checks all
/// three against each other; a disagreement is a fault, never a rounding.
#[derive(Debug)]
pub struct Meter {
    orchestrator: ScopeId,
    escrow: Escrow,
    receipts: Ledger,
    scopes: BTreeMap<ScopeId, Scope>,
    children: Children,
    line_items: Vec<LineItem>,
    total_drawn: i64,
    policy: OverspendPolicy,
    epoch: u64,
    base_ms: u64,
    open: Vec<OpenReservation>,
    settled: BTreeMap<(ScopeId, String), u64>,
}

impl Meter {
    /// A new engine over a single orchestrator scope with `allowance`
    /// quanta, refusing any dispatch that does not fit.
    pub fn new(orchestrator: ScopeId, allowance: u64) -> Result<Self, Error> {
        Self::with_policy(orchestrator, allowance, OverspendPolicy::Refuse)
    }

    /// A new engine with an explicit policy for over-budget dispatches.
    pub fn with_policy(
        orchestrator: ScopeId,
        allowance: u64,
        policy: OverspendPolicy,
    ) -> Result<Self, Error> {
        if orchestrator.is_empty() {
            return Err(Error::EmptyScope);
        }
        if allowance == 0 {
            return Err(Error::ZeroAmount);
        }
        if allowance > MAX_AMOUNT {
            return Err(Error::AmountTooLarge {
                requested: allowance,
                max: MAX_AMOUNT,
            });
        }
        let mut scopes = BTreeMap::new();
        scopes.insert(orchestrator, Scope::new(orchestrator, None, allowance));
        let mut children: Children = BTreeMap::new();
        children.insert(orchestrator, Vec::new());
        let mut escrow = Escrow::new(allowance, POOL_AGENT);
        // Every scope can hold a reservation, the orchestrator included.
        escrow.register_agent(orchestrator).map_err(Error::Escrow)?;
        Ok(Self {
            orchestrator,
            escrow,
            receipts: Ledger::new(),
            scopes,
            children,
            line_items: Vec::new(),
            total_drawn: 0,
            policy,
            epoch: 0,
            base_ms: 1_700_000_000_000,
            open: Vec::new(),
            settled: BTreeMap::new(),
        })
    }

    /// The policy applied to over-budget dispatches.
    pub fn policy(&self) -> OverspendPolicy {
        self.policy
    }

    /// Change the policy applied to over-budget dispatches.
    pub fn set_policy(&mut self, policy: OverspendPolicy) {
        self.policy = policy;
    }

    /// The orchestrator scope: the root of the budget tree.
    pub fn orchestrator(&self) -> ScopeId {
        self.orchestrator
    }

    /// The current epoch.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The quanta the meter says it has drawn.
    pub fn total_drawn(&self) -> i64 {
        self.total_drawn
    }

    /// Every scope in the tree.
    pub fn scopes(&self) -> impl Iterator<Item = &Scope> {
        self.scopes.values()
    }

    /// One scope by label.
    pub fn scope(&self, id: &str) -> Option<&Scope> {
        self.scopes.get(id)
    }

    /// What a scope has left: its allowance less everything drawn through
    /// it.
    pub fn remaining(&self, id: &str) -> Option<u64> {
        self.scopes.get(id).map(|s| self.remaining_of(s.id()))
    }

    /// The budget's own record: one line item per receipt.
    pub fn line_items(&self) -> &[LineItem] {
        &self.line_items
    }

    /// The budget's own record, mutable.
    ///
    /// Tampering with a line item breaks its receipt's digest and the
    /// conservation check — by design, the same seam
    /// `receipt_ledger::Ledger::get_mut` offers.
    pub fn line_items_mut(&mut self) -> &mut [LineItem] {
        &mut self.line_items
    }

    /// The receipt ledger: the evidence for every line item.
    pub fn receipts(&self) -> &Ledger {
        &self.receipts
    }

    /// The receipt ledger, mutable.
    ///
    /// Tampering with a stored receipt breaks the chain by design — the
    /// same seam `receipt_ledger::Ledger::get_mut` offers. `verify_receipts`
    /// names the first bad record.
    pub fn receipts_mut(&mut self) -> &mut Ledger {
        &mut self.receipts
    }

    /// The escrow ledger's own point-in-time totals.
    pub fn escrow_audit(&self) -> escrow_budget::Audit {
        self.escrow.audit()
    }

    /// The escrow ledger's own six invariants.
    pub fn verify_escrow(&self) -> Result<(), escrow_budget::Error> {
        self.escrow.verify_invariants()
    }

    /// Grant a crew an allowance under the orchestrator.
    ///
    /// Refused when the crew would hold more than the orchestrator allows,
    /// or more than the orchestrator's remaining grant headroom.
    pub fn grant_crew(&mut self, crew: ScopeId, allowance: u64) -> Result<(), Error> {
        let parent = self.orchestrator;
        self.grant(crew, parent, allowance)
    }

    /// Grant a worker an allowance under a crew.
    ///
    /// Refused when the worker would hold more than its crew allows, or
    /// more than the crew's remaining grant headroom.
    pub fn grant_worker(
        &mut self,
        crew: ScopeId,
        worker: ScopeId,
        allowance: u64,
    ) -> Result<(), Error> {
        self.grant(worker, crew, allowance)
    }

    fn grant(&mut self, scope: ScopeId, parent: ScopeId, allowance: u64) -> Result<(), Error> {
        if scope.is_empty() {
            return Err(Error::EmptyScope);
        }
        if allowance == 0 {
            return Err(Error::ZeroAmount);
        }
        if allowance > MAX_AMOUNT {
            return Err(Error::AmountTooLarge {
                requested: allowance,
                max: MAX_AMOUNT,
            });
        }
        if self.scopes.contains_key(scope) {
            return Err(Error::DuplicateScope(scope));
        }
        let parent_allowance = self
            .scopes
            .get(parent)
            .ok_or(Error::UnknownParent(parent))?
            .allowance();
        let already: u64 = self
            .children
            .get(parent)
            .map(|kids| {
                kids.iter()
                    .filter_map(|k| self.scopes.get(*k))
                    .map(|s| s.allowance())
                    .sum()
            })
            .unwrap_or(0);
        if allowance > parent_allowance || already.saturating_add(allowance) > parent_allowance {
            return Err(Error::HierarchyViolation {
                scope,
                parent,
                requested: allowance,
                parent_allowance,
                allowed: parent_allowance.saturating_sub(already),
            });
        }
        // The scope now exists in both books: the meter and the escrow.
        self.escrow.register_agent(scope).map_err(Error::Escrow)?;
        self.scopes
            .insert(scope, Scope::new(scope, Some(parent), allowance));
        self.children.entry(parent).or_default().push(scope);
        self.children.entry(scope).or_default();
        Ok(())
    }

    /// Dispatch work for a scope, drawing the cost from the budget.
    ///
    /// The request must fit the headroom of *every* scope in the chain —
    /// the scope itself, its crew, and the orchestrator. A request that
    /// does not fit is refused (or degraded, under the degrade policy) with
    /// a receipt naming the overspend, and draws nothing.
    pub fn dispatch(&mut self, scope: ScopeId, cost: u64, effect: &str) -> Result<Decision, Error> {
        if effect.is_empty() {
            return Err(Error::EmptyEffect);
        }
        if cost == 0 {
            return Err(Error::ZeroAmount);
        }
        if cost > MAX_AMOUNT {
            return Err(Error::AmountTooLarge {
                requested: cost,
                max: MAX_AMOUNT,
            });
        }
        if !self.scopes.contains_key(scope) {
            return Err(Error::UnknownScope(scope));
        }
        if let Some(charged) = self.settled.get(&(scope, effect.to_string())) {
            return Err(Error::DuplicateEffect {
                scope,
                effect: effect.to_string(),
                charged: *charged,
            });
        }
        if let Some(open) = self
            .open
            .iter()
            .find(|o| o.scope == scope && o.effect == effect)
        {
            return Err(Error::DuplicateEffect {
                scope,
                effect: effect.to_string(),
                charged: open.charged,
            });
        }

        let (decision, charged) = self.decide(scope, cost);

        if charged > 0 {
            let lineage = self.lineage_of(scope);
            let idempotency = format!("{}|{}", scope, effect);
            let reservation = self
                .escrow
                .reserve(
                    POOL_AGENT,
                    scope,
                    charged,
                    &lineage,
                    self.epoch,
                    effect,
                    &idempotency,
                )
                .map_err(Error::Escrow)?;
            self.escrow.dispatch(reservation).map_err(Error::Escrow)?;
            self.total_drawn += charged as i64;
            self.scopes
                .get_mut(scope)
                .expect("scope checked above")
                .add_drawn(charged as i64);
            self.open.push(OpenReservation {
                scope,
                effect: effect.to_string(),
                reservation,
                charged,
            });
        }

        let kind = match &decision {
            Decision::Admitted { charge, .. } => LineKind::Charged { charge: *charge },
            Decision::Degraded {
                requested, charged, ..
            } => LineKind::Degraded {
                requested: *requested,
                charged: *charged,
            },
            Decision::Refused {
                requested,
                remaining,
                overspend,
                binding,
                ..
            } => LineKind::Refused {
                requested: *requested,
                remaining: *remaining,
                overspend: *overspend,
                binding,
            },
        };
        self.write_item(scope, kind, effect, decision.to_verdict())?;
        Ok(decision)
    }

    /// Settle an open dispatch at the charge it actually cost.
    ///
    /// A settlement that claims more than was reserved is refused and
    /// changes nothing. A settlement under the reservation gives the
    /// difference back, as a refund line item.
    pub fn settle(&mut self, scope: ScopeId, actual: u64) -> Result<u64, Error> {
        if !self.scopes.contains_key(scope) {
            return Err(Error::UnknownScope(scope));
        }
        let pos = self
            .open
            .iter()
            .rposition(|o| o.scope == scope)
            .ok_or(Error::NothingOpen(scope))?;
        let open = self.open[pos].clone();
        if actual > open.charged {
            let cert = Cert {
                kind: OVERSPEND_CERT_KIND,
                unit: OVERSPEND_CERT_UNIT,
                bound: Value::int((actual - open.charged) as i64),
                rule: Some(OVERSPEND_RULE),
            };
            let kind = LineKind::Rejected {
                requested: actual,
                reserved: open.charged,
            };
            self.write_item(
                scope,
                kind,
                &open.effect,
                Verdict::Refuse {
                    why: Refusal::Infeasible,
                    cert: Some(cert),
                },
            )?;
            return Err(Error::Overcharge {
                requested: actual,
                reserved: open.charged,
            });
        }
        self.escrow
            .settle(open.reservation, actual)
            .map_err(Error::Escrow)?;
        self.open.remove(pos);
        let refund = open.charged - actual;
        if refund > 0 {
            self.total_drawn -= refund as i64;
            self.scopes
                .get_mut(scope)
                .expect("scope checked above")
                .add_drawn(-(refund as i64));
            let kind = LineKind::Refunded { amount: refund };
            self.write_item(scope, kind, &open.effect, Verdict::Accept)?;
        }
        self.settled.insert((scope, open.effect.clone()), actual);
        Ok(actual)
    }

    /// Fence the epoch: undispatched work is released, dispatched work
    /// whose outcome is uncertain is quarantined.
    pub fn advance_epoch(&mut self) -> Result<escrow_budget::EpochReport, Error> {
        let report = self.escrow.advance_epoch();
        self.epoch += 1;
        for id in &report.released {
            if let Some(pos) = self.open.iter().position(|o| o.reservation == *id) {
                let open = self.open.remove(pos);
                let refund = open.charged;
                self.total_drawn -= refund as i64;
                self.scopes
                    .get_mut(open.scope)
                    .expect("scope checked above")
                    .add_drawn(-(refund as i64));
                let kind = LineKind::Refunded { amount: refund };
                self.write_item(open.scope, kind, &open.effect, Verdict::Accept)?;
            }
        }
        for id in &report.quarantined {
            if let Some(open) = self.open.iter().find(|o| o.reservation == *id).cloned() {
                let kind = LineKind::Quarantined { held: open.charged };
                self.write_item(open.scope, kind, &open.effect, Verdict::Inconclusive)?;
            }
        }
        Ok(report)
    }

    /// Check that the three accounts of the same fact agree: the line
    /// items, the scope counters, and the escrow ledger's own buckets.
    pub fn verify_conservation(&self) -> Result<(), ConservationFault> {
        let line_sum: i64 = self.line_items.iter().map(LineItem::draw).sum();
        if line_sum != self.total_drawn {
            return Err(ConservationFault::LineItemsDisagree {
                drawn: self.total_drawn,
                line_items: line_sum,
                scope: self.first_disagreeing_scope(),
            });
        }
        let scope_sum = self.subtree_drawn(self.orchestrator);
        if scope_sum != self.total_drawn {
            return Err(ConservationFault::ScopesDisagree {
                drawn: self.total_drawn,
                scopes: scope_sum,
            });
        }
        let audit = self.escrow.audit();
        let held = audit.escrow + audit.quarantine + audit.spent;
        if held as i64 != self.total_drawn {
            return Err(ConservationFault::EscrowDisagrees {
                drawn: self.total_drawn,
                escrow: held,
            });
        }
        for scope in self.scopes.values() {
            let drawn = self.subtree_drawn(scope.id());
            if drawn < 0 {
                return Err(ConservationFault::NegativeDraw {
                    scope: scope.id(),
                    drawn,
                });
            }
            if drawn > scope.allowance() as i64 {
                return Err(ConservationFault::Overdrawn {
                    scope: scope.id(),
                    allowance: scope.allowance(),
                    drawn,
                });
            }
            if let Some(parent) = scope.parent() {
                let parent_allowance = self
                    .scopes
                    .get(parent)
                    .expect("parent checked at grant time")
                    .allowance();
                if scope.allowance() > parent_allowance {
                    return Err(ConservationFault::HierarchyBroken {
                        scope: scope.id(),
                        parent,
                        allowance: scope.allowance(),
                        parent_allowance,
                    });
                }
            }
        }
        Ok(())
    }

    /// Check that every receipt still binds the line item beside it.
    pub fn verify_line_items(&self) -> Result<(), LineItemFault> {
        if self.line_items.len() != self.receipts.len() {
            return Err(LineItemFault::CountMismatch {
                line_items: self.line_items.len(),
                receipts: self.receipts.len(),
            });
        }
        for (index, item) in self.line_items.iter().enumerate() {
            let entry = self.receipts.get(index).expect("counts checked above");
            if payload_sha256(&item.canonical_bytes()) != entry.receipt.payload_digest {
                return Err(LineItemFault::DigestMismatch { index });
            }
            if item.receipt_seq != entry.receipt.seq {
                return Err(LineItemFault::SequenceMismatch {
                    index,
                    line_item: item.receipt_seq,
                    receipt: entry.receipt.seq,
                });
            }
        }
        Ok(())
    }

    /// Verify the receipt chain itself, naming the first bad record.
    pub fn verify_receipts(
        &self,
        anchor: Option<&Anchor>,
    ) -> Result<Outcome, receipt_ledger::VerifyFault> {
        self.receipts.verify(anchor)
    }

    /// The budget's own record, rendered for a human.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for item in &self.line_items {
            let what = match &item.kind {
                LineKind::Charged { charge } => format!("charged {charge} quanta"),
                LineKind::Degraded {
                    requested,
                    charged,
                } => format!("degraded: asked {requested}, charged {charged}"),
                LineKind::Refused {
                    requested,
                    remaining,
                    overspend,
                    binding,
                } => format!(
                    "refused: asked {requested}, {binding} had {remaining} left, overspend {overspend}"
                ),
                LineKind::Rejected {
                    requested,
                    reserved,
                } => format!("settlement of {requested} refused: only {reserved} reserved"),
                LineKind::Refunded { amount } => format!("refunded {amount} quanta"),
                LineKind::Quarantined { held } => format!("quarantined: {held} quanta still held"),
            };
            out.push_str(&format!(
                "#{} {} by {}: {} for {:?} (epoch {})
",
                item.receipt_seq,
                item.kind.action_kind(),
                item.scope,
                what,
                item.effect,
                item.epoch
            ));
        }
        out
    }

    fn decide(&self, scope: ScopeId, cost: u64) -> (Decision, u64) {
        let chain = self.chain_of(scope);
        let mut binding = scope;
        let mut tightest = u64::MAX;
        for s in &chain {
            let rem = self.remaining_of(s);
            if rem < tightest {
                tightest = rem;
                binding = *s;
            }
        }
        let allowance = self
            .scopes
            .get(scope)
            .expect("scope checked above")
            .allowance();
        if cost > allowance {
            let remaining = self.remaining_of(scope);
            return (
                Decision::Refused {
                    requested: cost,
                    remaining,
                    overspend: cost - remaining,
                    binding: scope,
                    why: Refusal::Infeasible,
                },
                0,
            );
        }
        if cost <= tightest {
            return (
                Decision::Admitted {
                    charge: cost,
                    remaining: self.remaining_of(scope).saturating_sub(cost),
                },
                cost,
            );
        }
        match self.policy {
            OverspendPolicy::Refuse => (
                Decision::Refused {
                    requested: cost,
                    remaining: tightest,
                    overspend: cost - tightest,
                    binding,
                    why: Refusal::Budget,
                },
                0,
            ),
            OverspendPolicy::Degrade => {
                if tightest == 0 {
                    (
                        Decision::Refused {
                            requested: cost,
                            remaining: 0,
                            overspend: cost,
                            binding,
                            why: Refusal::Budget,
                        },
                        0,
                    )
                } else {
                    (
                        Decision::Degraded {
                            requested: cost,
                            charged: tightest,
                            remaining: self.remaining_of(scope).saturating_sub(tightest),
                        },
                        tightest,
                    )
                }
            }
        }
    }

    fn chain_of(&self, scope: ScopeId) -> Vec<ScopeId> {
        let mut chain = vec![scope];
        let mut current = self.scopes.get(scope).and_then(|s| s.parent());
        while let Some(parent) = current {
            chain.push(parent);
            current = self.scopes.get(parent).and_then(|s| s.parent());
        }
        chain
    }

    fn lineage_of(&self, scope: ScopeId) -> String {
        let mut chain = self.chain_of(scope);
        chain.reverse();
        chain.join("/")
    }

    fn remaining_of(&self, scope: ScopeId) -> u64 {
        let allowance = self.scopes.get(scope).map(|s| s.allowance()).unwrap_or(0);
        let drawn = self.subtree_drawn(scope);
        if drawn <= 0 {
            allowance
        } else {
            allowance.saturating_sub(drawn as u64)
        }
    }

    fn subtree_drawn(&self, scope: ScopeId) -> i64 {
        let own = self.scopes.get(scope).map(|s| s.own_drawn()).unwrap_or(0);
        let children: i64 = self
            .children
            .get(scope)
            .map(|kids| kids.iter().map(|k| self.subtree_drawn(k)).sum())
            .unwrap_or(0);
        own + children
    }

    fn first_disagreeing_scope(&self) -> ScopeId {
        for scope in self.scopes.values() {
            let id = scope.id();
            let booked: i64 = self
                .line_items
                .iter()
                .filter(|item| item.scope == id)
                .map(LineItem::draw)
                .sum();
            if booked != scope.own_drawn() {
                return id;
            }
        }
        self.orchestrator
    }

    fn write_item(
        &mut self,
        scope: ScopeId,
        kind: LineKind,
        effect: &str,
        verdict: Verdict,
    ) -> Result<u64, Error> {
        let seq = self.receipts.len() as u64;
        let item = LineItem {
            receipt_seq: seq,
            scope,
            kind,
            effect: effect.to_string(),
            epoch: self.epoch,
        };
        let digest = payload_sha256(&item.canonical_bytes());
        let receipt = Receipt::new(
            scope,
            item.kind.action_kind(),
            digest,
            verdict,
            self.timestamp(seq),
            None,
        );
        self.receipts.push(receipt).map_err(Error::Ledger)?;
        self.line_items.push(item);
        Ok(seq)
    }

    fn timestamp(&self, seq: u64) -> u64 {
        let physical = self.base_ms + seq / 65_536;
        let logical = (seq % 65_536) as u16;
        Hlc::new(physical, logical)
            .map(|h| h.0)
            .unwrap_or(self.base_ms << 16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meter() -> Meter {
        let mut meter = Meter::new("orchestrator", 1000).unwrap();
        meter.grant_crew("crew-alpha", 600).unwrap();
        meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
        meter
    }

    #[test]
    fn the_logical_clock_never_goes_backwards() {
        let meter = meter();
        let mut previous = 0;
        for seq in 0..1000 {
            let ts = meter.timestamp(seq);
            assert!(ts > previous, "the clock went backwards at {seq}");
            previous = ts;
        }
    }

    #[test]
    fn the_chain_of_a_scope_runs_up_to_the_orchestrator() {
        let meter = meter();
        assert_eq!(
            meter.chain_of("worker-1"),
            vec!["worker-1", "crew-alpha", "orchestrator"]
        );
        assert_eq!(meter.chain_of("orchestrator"), vec!["orchestrator"]);
        assert_eq!(
            meter.lineage_of("worker-1"),
            "orchestrator/crew-alpha/worker-1"
        );
    }

    #[test]
    fn a_scope_nobody_granted_has_no_headroom() {
        let meter = meter();
        assert_eq!(meter.remaining("worker-2"), None);
        assert_eq!(meter.scope("worker-2"), None);
    }
}
