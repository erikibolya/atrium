//! Coalesced in-process wake broker for the supervisor loop.
//!
//! Wakes are an optimisation only: the runner also performs a durable periodic Postgres tick
//! fallback, so a lost wake (process restart, another process, or a wake arriving during a tick)
//! never strands Ready work. Generations are monotonic; multiple triggers received before the
//! next tick coalesce into one generation bump, and a wake arriving while a tick is running is
//! observed by comparing the generation captured before/after the tick.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::watch;

/// Reason a supervisor wake was requested (used for observability and tests; coalesced).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WakeReason {
    /// A task became Ready or was created/queued.
    TaskReady,
    /// A run/command/lease completed, failed, expired or changed state.
    CommandCompleted,
    /// A worker registered, heartbeated, changed capacity or released a lease.
    WorkerCapacity,
    /// A project loop changed state (pause/resume/drain).
    LoopChanged,
    /// Budget limits/spend or waits changed.
    BudgetChanged,
    /// A temporary capacity boost was granted/revoked/expired.
    BoostChanged,
    /// The periodic lease recovery sweep ran.
    RecoverySweep,
    /// Deploy-wide drain started, progressed or resumed.
    DeployDrain,
    /// Explicit operator/test trigger.
    Manual,
}

impl WakeReason {
    /// Stable lowercase reason label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TaskReady => "task_ready",
            Self::CommandCompleted => "command_completed",
            Self::WorkerCapacity => "worker_capacity",
            Self::LoopChanged => "loop_changed",
            Self::BudgetChanged => "budget_changed",
            Self::BoostChanged => "boost_changed",
            Self::RecoverySweep => "recovery_sweep",
            Self::DeployDrain => "deploy_drain",
            Self::Manual => "manual",
        }
    }
}

/// Coalescing wake broker backed by a monotonic generation counter and watch channel.
#[derive(Debug)]
pub struct WakeBroker {
    generation: AtomicU64,
    sender: watch::Sender<u64>,
}

impl Default for WakeBroker {
    fn default() -> Self {
        let (sender, _receiver) = watch::channel(0);
        Self {
            generation: AtomicU64::new(0),
            sender,
        }
    }
}

impl WakeBroker {
    /// Creates a fresh broker (tests use their own instance or the global helper).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests a wake, bumping the generation and notifying waiters. Bursts coalesce naturally
    /// because only the latest generation value matters.
    pub fn notify(&self, _reason: WakeReason) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.sender.send_replace(generation);
        generation
    }

    /// Returns the current generation.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Waits until the generation differs from `observed` or `timeout` elapses. Returns true when
    /// a wake was observed.
    pub async fn wait_for_change(&self, observed: u64, timeout: Duration) -> bool {
        if self.generation() != observed {
            return true;
        }
        let mut receiver = self.sender.subscribe();
        if *receiver.borrow_and_update() != observed {
            return true;
        }
        tokio::select! {
            result = receiver.changed() => result.is_ok(),
            () = tokio::time::sleep(timeout) => self.generation() != observed,
        }
    }
}

static GLOBAL_BROKER: LazyLock<WakeBroker> = LazyLock::new(WakeBroker::default);

/// Requests a wake on the process-wide supervisor broker.
pub fn wake_supervisor(reason: WakeReason) {
    let _ = GLOBAL_BROKER.notify(reason);
}

/// Returns the process-wide broker generation.
#[must_use]
pub fn supervisor_wake_generation() -> u64 {
    GLOBAL_BROKER.generation()
}

/// Waits for a change after `observed` on the process-wide broker.
pub async fn wait_for_supervisor_wake(observed: u64, timeout: Duration) -> bool {
    GLOBAL_BROKER.wait_for_change(observed, timeout).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn broker_coalesces_bursts_and_preserves_wake_during_wait() {
        let broker = WakeBroker::new();
        let before = broker.generation();
        assert_eq!(broker.notify(WakeReason::TaskReady), before + 1);
        assert_eq!(broker.notify(WakeReason::WorkerCapacity), before + 2);
        assert_eq!(broker.generation(), before + 2);
        assert!(
            broker
                .wait_for_change(before, Duration::from_millis(1))
                .await
        );

        // A wake that arrives before the wait begins is not lost.
        let observed = broker.generation();
        broker.notify(WakeReason::CommandCompleted);
        assert!(
            broker
                .wait_for_change(observed, Duration::from_millis(1))
                .await
        );

        // Timeout with no wake returns false.
        let quiet = broker.generation();
        assert!(
            !broker
                .wait_for_change(quiet, Duration::from_millis(1))
                .await
        );
    }
}
