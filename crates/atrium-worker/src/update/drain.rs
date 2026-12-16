//! Explicit-clock drain state machine and drain gate interface for update execution (P3-09).
//!
//! `DrainController` applies the pure contract `evaluate_drain` policy with an explicit clock and
//! active-command count so drain/wait/timeout/cancel behaviour can be tested deterministically
//! without sleeps. `DrainGate` is the hook the worker runtime/heartbeat integration supplies to
//! block new claims, wait for active leases to complete and optionally cancel remaining leases at
//! the deadline; the default `UnwiredDrainGate` fails closed until that runtime bridge is wired.

use std::sync::Arc;

use atrium_contracts::updates::{DrainDecision, evaluate_drain};

/// Desired drain mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainMode {
    /// Wait up to the timeout for active commands to finish; fail the update if still active.
    WaitOnly,
    /// Wait up to the timeout, then request cancellation of remaining leases and proceed.
    CancelAtDeadline,
}

impl DrainMode {
    /// Stable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WaitOnly => "wait_only",
            Self::CancelAtDeadline => "cancel_at_deadline",
        }
    }
}

/// Explicit-clock drain controller state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrainController {
    timeout_ms: u64,
    mode: DrainMode,
    started_at_ms: Option<u64>,
    deadline_ms: Option<u64>,
    active_at_start: u32,
    active_now: u32,
    cancelled: bool,
    finished: Option<DrainFinish>,
}

/// Terminal outcome of a drain observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainFinish {
    /// No active commands remain; proceed with installation.
    Drained,
    /// Deadline elapsed with active commands and cancellation at deadline is enabled.
    CancelledRemaining,
    /// Deadline elapsed with active commands still active; update fails safely.
    TimedOut,
}

impl DrainFinish {
    /// True when installation/restart may proceed after draining.
    #[must_use]
    pub const fn may_proceed(self) -> bool {
        matches!(self, Self::Drained | Self::CancelledRemaining)
    }
}

/// One drain observation result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrainObservation {
    /// Whether installation may proceed.
    pub may_proceed: bool,
    /// Terminal finish when complete.
    pub finish: Option<DrainFinish>,
    /// Active command count observed.
    pub active: u32,
    /// Deadline in explicit clock millis.
    pub deadline_ms: u64,
}

impl DrainController {
    /// Creates a controller with no active drain.
    #[must_use]
    pub const fn new(timeout_ms: u64, mode: DrainMode) -> Self {
        Self {
            timeout_ms,
            mode,
            started_at_ms: None,
            deadline_ms: None,
            active_at_start: 0,
            active_now: 0,
            cancelled: false,
            finished: None,
        }
    }

    /// Starts draining at `now_ms` with `active_now` active commands.
    pub fn begin(&mut self, now_ms: u64, active_now: u32) {
        self.started_at_ms = Some(now_ms);
        self.deadline_ms = Some(now_ms.saturating_add(self.timeout_ms));
        self.active_at_start = active_now;
        self.active_now = active_now;
        self.cancelled = false;
        self.finished = if active_now == 0 {
            Some(DrainFinish::Drained)
        } else {
            None
        };
    }

    /// Observes drain progress at explicit `now_ms` with `active_now` active commands.
    pub fn observe(&mut self, active_now: u32, now_ms: u64) -> DrainObservation {
        self.active_now = active_now;
        let deadline_ms = self
            .deadline_ms
            .unwrap_or_else(|| now_ms.saturating_add(self.timeout_ms));
        if let Some(finish) = self.finished {
            return DrainObservation {
                may_proceed: finish.may_proceed(),
                finish: Some(finish),
                active: active_now,
                deadline_ms,
            };
        }
        let decision = evaluate_drain(
            active_now,
            now_ms,
            deadline_ms,
            self.mode == DrainMode::CancelAtDeadline,
        );
        match decision {
            DrainDecision::Wait => DrainObservation {
                may_proceed: false,
                finish: None,
                active: active_now,
                deadline_ms,
            },
            DrainDecision::Proceed => {
                let finish = if active_now == 0 {
                    DrainFinish::Drained
                } else {
                    self.cancelled = true;
                    DrainFinish::CancelledRemaining
                };
                self.finished = Some(finish);
                DrainObservation {
                    may_proceed: true,
                    finish: Some(finish),
                    active: active_now,
                    deadline_ms,
                }
            }
            DrainDecision::TimedOut => {
                self.finished = Some(DrainFinish::TimedOut);
                DrainObservation {
                    may_proceed: false,
                    finish: Some(DrainFinish::TimedOut),
                    active: active_now,
                    deadline_ms,
                }
            }
        }
    }

    /// True when cancellation of remaining active leases was requested at the deadline.
    #[must_use]
    pub const fn cancelled_remaining(&self) -> bool {
        self.cancelled
    }

    /// Active count observed when the drain began.
    #[must_use]
    pub const fn active_at_start(&self) -> u32 {
        self.active_at_start
    }

    /// Current active count.
    #[must_use]
    pub const fn active_now(&self) -> u32 {
        self.active_now
    }

    /// Configured timeout.
    #[must_use]
    pub const fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// Deadline in explicit clock millis once started.
    #[must_use]
    pub const fn deadline_ms(&self) -> Option<u64> {
        self.deadline_ms
    }
}

/// Drain report returned by a runtime `DrainGate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrainReport {
    /// True when update installation may proceed.
    pub drained: bool,
    /// Active leases when drain started.
    pub active_at_start: u32,
    /// Active leases at completion/timeout.
    pub active_at_end: u32,
    /// Elapsed wait in milliseconds.
    pub waited_ms: u64,
    /// True when the drain deadline elapsed.
    pub timed_out: bool,
    /// True when remaining leases were cancelled at the deadline.
    pub cancelled: bool,
}

/// Drain gate error (no secrets; fixed messages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DrainGateError {
    /// No runtime drain observer is wired (fail closed; update is not attempted).
    #[error("worker drain gate is not wired to the runtime")]
    Unavailable,
    /// Runtime drain machinery failed.
    #[error("worker drain failed")]
    Failed,
}

/// Runtime bridge used by the update executor to stop claims and drain active leases.
pub trait DrainGate: Send + Sync {
    /// Drains active leases up to `timeout_ms`. Implementations must stop new claims, wait for
    /// active commands to complete, and either time out or cancel remaining leases according to
    /// the configured lease rules.
    ///
    /// # Errors
    ///
    /// Returns [`DrainGateError`] when the runtime observer is unavailable or fails.
    fn drain(&self, timeout_ms: u64) -> Result<DrainReport, DrainGateError>;
}

/// Fail-closed drain gate used until the worker runtime registers a real drain observer.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnwiredDrainGate;

impl DrainGate for UnwiredDrainGate {
    fn drain(&self, _timeout_ms: u64) -> Result<DrainReport, DrainGateError> {
        Err(DrainGateError::Unavailable)
    }
}

/// Convenience adapter for an already-drained worker (for example a worker with zero capacity or
/// an explicitly observed snapshot with no active leases).
#[derive(Debug, Clone, Copy, Default)]
pub struct ImmediateDrainGate;

impl DrainGate for ImmediateDrainGate {
    fn drain(&self, _timeout_ms: u64) -> Result<DrainReport, DrainGateError> {
        Ok(DrainReport {
            drained: true,
            active_at_start: 0,
            active_at_end: 0,
            waited_ms: 0,
            timed_out: false,
            cancelled: false,
        })
    }
}

/// Shared reference helper for executors.
#[must_use]
pub fn shared_drain_gate(gate: Arc<dyn DrainGate>) -> Arc<dyn DrainGate> {
    gate
}
