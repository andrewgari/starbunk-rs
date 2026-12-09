//! Role-based two-phase Secret Santa (registry, then assignment).

pub mod assign;
pub mod derangement;
pub mod interaction;
pub mod permission;
pub mod registry;
pub mod year;

pub use assign::{run_assign, AssignError, AssignOutcome, DmSender};
pub use derangement::derange;
pub use registry::{FileStore, RatmasStore};
