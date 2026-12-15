//! Atrium domain rules: pure task/run/loop state, validation and scheduling primitives.
//!
//! This crate must not depend on I/O, async runtimes, databases or web frameworks. Feature work
//! starts in P1-06; P0 only establishes the workspace boundary.

/// Crate marker used until domain modules land in P1.
pub const CRATE_MARKER: &str = "atrium-core";
