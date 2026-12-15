//! Atrium headless worker library.
//!
//! Worker modules execute one claimed task attempt in an isolated worktree: process execution
//! containment, git worktrees, `OpenCode` runtime adapter and run execution. The binary entry point
//! lives in `main.rs`; P2 tasks contribute disjoint modules under this crate.

#![forbid(unsafe_code)]

pub mod exec;
pub mod opencode;
pub mod worktree;
