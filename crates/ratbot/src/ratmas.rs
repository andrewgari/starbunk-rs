//! Role-based two-phase Secret Santa (registry, then assignment).

pub mod assign;
pub mod config;
pub mod copy;
pub mod derangement;
pub mod interaction;
pub mod lock;
pub mod permission;
pub mod registry;
pub mod toggle;
pub mod year;

pub use assign::{run_assign, AssignError, AssignOutcome, DmSender};
pub use derangement::derange;
pub use registry::{FileStore, RatmasStore};
