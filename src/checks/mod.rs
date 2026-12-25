//! Consistency checks (report-only): pure rules in `rules`, the
//! project-level checks built on them in `project`.

pub(crate) mod feedback;
pub(crate) mod project;
pub(crate) mod rules;
pub(crate) mod workbench;

pub use feedback::*;
pub use rules::*;
pub use workbench::*;
