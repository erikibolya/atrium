//! Atrium headless worker library.
//!
//! Worker modules execute one claimed task attempt in an isolated worktree: process execution
//! containment, git worktrees, `OpenCode` runtime adapter and run execution. The binary entry point
//! lives in `main.rs`; P2 tasks contribute disjoint modules under this crate.

#![forbid(unsafe_code)]

pub mod capacity;
pub mod cleanup;
pub mod client;
pub mod config;
pub mod design_generation;
pub mod disk;
pub mod exec;
pub mod executor;
mod net;
pub mod opencode;
pub mod proof;
pub mod protocol;
pub mod renderer;
pub mod runtime;
pub mod update;
pub mod worktree;
