//! # budget-meter
//!
//! Receipt-backed metering with a hierarchical budget.
//!
//! A budget is a claim about who may spend what, and a claim nobody can
//! check is a mood. This crate makes the claim checkable: every spend is a
//! **line item**, every line item has a **receipt**, and the receipts are
//! hash-chained. An over-budget dispatch is **refused with a receipt naming
//! the overspend** — never quietly admitted, never quietly dropped.
//!
//! ## The hierarchy
//!
//! Three scopes, one relation:
//!
//! ```text
//! orchestrator        the pool; holds the quanta
//!   +- crew          a limit inside the orchestrator's limit
//!      +- worker    a limit inside the crew's limit
//! ```
//!
//! A worker can never hold more than its crew allows, and a crew can never
//! hold more than the orchestrator allows. A grant that would break that is
//! refused at the moment of the grant, not discovered later.
//!
//! A dispatch draws down **every** scope in its chain: the worker's own
//! allowance, its crew's, and the orchestrator's. The request must fit the
//! headroom of all three; the tightest one is the **binding** constraint
//! and the one the refusal names.
//!
//! ## The three answers
//!
//! | decision | trit | meaning |
//! |---|---|---|
//! | `Admitted` | +1 | it fit every scope; the full charge was drawn |
//! | `Degraded` | 0 | it did not fit; the largest charge that did fit was drawn |
//! | `Refused` | -1 | it did not fit; nothing was drawn |
//!
//! `Refused` is the default, and it is the answer the kill demands. A
//! degraded dispatch is never silent either: the decision says it was
//! degraded and the receipt binds the reduction. The receipt still maps
//! that degrade onto `Refuse(Budget)`. [`Decision::to_admission`] is the
//! additive path that reports the same degrade as a partial admission:
//! the charge that was drawn, the overspend, and the budget refusal. A
//! partial admission is not an acceptance.
//!
//! ## Example
//!
//! ```
//! use budget_meter::{Decision, Meter, OverspendPolicy};
//!
//! let mut meter = Meter::new("orchestrator", 1000).unwrap();
//! meter.grant_crew("crew-alpha", 600).unwrap();
//! meter.grant_worker("crew-alpha", "worker-1", 400).unwrap();
//!
//! // A dispatch that fits every scope is admitted and draws exactly its cost.
//! let decision = meter.dispatch("worker-1", 300, "summarize: report.pdf").unwrap();
//! assert!(matches!(decision, Decision::Admitted { charge: 300, .. }));
//! assert_eq!(meter.total_drawn(), 300);
//! assert_eq!(meter.remaining("worker-1"), Some(100));
//! assert_eq!(meter.remaining("crew-alpha"), Some(300));
//! assert_eq!(meter.remaining("orchestrator"), Some(700));
//!
//! // A dispatch that does not fit is refused, with a receipt, and draws nothing.
//! let decision = meter.dispatch("worker-1", 500, "translate: contract.txt").unwrap();
//! assert!(matches!(decision, Decision::Refused { .. }));
//! assert_eq!(meter.total_drawn(), 300); // the refusal drew nothing
//! assert_eq!(meter.remaining("worker-1"), Some(100));
//!
//! // The refusal is on the chain, and it names the overspend.
//! let last = meter.receipts().get(1).unwrap();
//! assert!(last.receipt.verdict.refusal().is_some());
//!
//! // Every receipt is a line item, and the books agree.
//! assert!(meter.verify_line_items().is_ok());
//! assert!(meter.verify_conservation().is_ok());
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod decision;
pub mod error;
pub mod line_item;
pub mod meter;
pub mod scope;

pub use decision::{Decision, OverspendPolicy};
pub use error::{ConservationFault, Error, LineItemFault, MAX_AMOUNT};
pub use line_item::{LineItem, LineKind};
pub use meter::{Meter, POOL_AGENT};
pub use scope::{Scope, ScopeId};

pub use honest_core::{Admission, Anchor, Cert, Outcome, Refusal, Value, Verdict};
pub use receipt_ledger::{Ledger, Receipt};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
