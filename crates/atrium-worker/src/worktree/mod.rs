//! Git worktree lifecycle service for task runs (P2-03).
//!
//! P2-03 owns this module: one worktree per run, clean base-branch sync on reuse, branch safety,
//! merge-to-dev (never main, never force) and cleanup, executed through the bounded command runner
//! in [`crate::exec`].
