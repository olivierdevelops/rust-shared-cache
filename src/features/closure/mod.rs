pub mod fold_full_key;
pub mod guard_module_layout;
pub mod plan_closure_lookup;
pub mod ports;
pub mod relocate;
pub mod render_dep_info;

pub use fold_full_key::fold_full_key;
pub use guard_module_layout::guard_module_layout;
pub use plan_closure_lookup::plan_closure_lookup;
pub use ports::{ClosureScrubber, ClosureStore, DepInfo, DepInfoReader, DepInfoWriter, PathProbe};
pub use relocate::{anchor_closure, redact_closure, relocate_env, resolve_closure};
pub use render_dep_info::render_dep_info;

pub use crate::domain::ClosureDecision;
