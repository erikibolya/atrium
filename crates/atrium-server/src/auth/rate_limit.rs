//! In-memory sliding-window login/credential rate limiter with injectable time.
//!
//! Storage is process-local: limits are per server instance and reset on restart. The limiter is
//! deliberately behind the [`SlidingWindowRateLimiter`] interface and takes `now` explicitly so a
//! shared/distributed store (for example PostgreSQL or Redis) can replace it for multi-instance
//! deployments without changing handlers. Callers must pass trusted time from the injected clock.
//!
//! Keys are namespaced strings (`login:account:<normalized_email>`, `login:ip:<address>`,
//! `password_change:account:<uuid>`) so account and IP failure windows cannot collide. Arbitrary
//! `X-Forwarded-For` headers are not trusted; the HTTP layer uses the peer address when the server
//! is configured to provide `ConnectInfo` and otherwise enforces only the account/identifier key.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// Sliding-window policy: at most `max_failures` failures inside `window`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitPolicy {
    /// Maximum failures allowed inside the window before requests are rejected.
    pub max_failures: usize,
    /// Rolling window duration.
    pub window: Duration,
}

impl RateLimitPolicy {
    /// Creates a policy.
    #[must_use]
    pub const fn new(max_failures: usize, window: Duration) -> Self {
        Self {
            max_failures,
            window,
        }
    }

    /// Default login/credential policy: 5 failures per 15 minutes.
    #[must_use]
    pub const fn login_default() -> Self {
        Self::new(5, Duration::minutes(15))
    }
}

impl Default for RateLimitPolicy {
    fn default() -> Self {
        Self::login_default()
    }
}

/// Returned when a rate-limit key currently has no remaining capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitExceeded {
    /// Time until the oldest failure leaves the window.
    pub retry_after: Duration,
}

impl RateLimitExceeded {
    /// Returns the retry delay in whole milliseconds, at least 1 ms.
    #[must_use]
    pub fn retry_after_ms(&self) -> u64 {
        let millis = self.retry_after.whole_milliseconds().max(1);
        u64::try_from(millis).unwrap_or(u64::MAX)
    }
}

/// Thread-safe in-memory sliding-window failure limiter.
#[derive(Debug, Default)]
pub struct SlidingWindowRateLimiter {
    buckets: Mutex<HashMap<String, VecDeque<OffsetDateTime>>>,
}

impl SlidingWindowRateLimiter {
    /// Creates an empty limiter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks whether `key` is currently blocked without recording a failure.
    ///
    /// # Errors
    ///
    /// Returns [`RateLimitExceeded`] with the time until the oldest failure expires when the key
    /// has reached its policy limit.
    pub fn check(
        &self,
        key: &str,
        policy: RateLimitPolicy,
        now: OffsetDateTime,
    ) -> Result<(), RateLimitExceeded> {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(bucket) = buckets.get_mut(key) else {
            return Ok(());
        };
        prune(bucket, policy, now);
        if bucket.is_empty() {
            buckets.remove(key);
            return Ok(());
        }
        if policy.max_failures == 0 || bucket.len() >= policy.max_failures {
            let oldest = bucket.front().copied().unwrap_or(now);
            let retry_after = (oldest + policy.window - now).max(Duration::ZERO);
            return Err(RateLimitExceeded { retry_after });
        }
        Ok(())
    }

    /// Records one failure for `key` at `now`.
    ///
    /// Callers should only record failures for attempts that were not already rejected by
    /// [`Self::check`], so a blocked key's window drains naturally. Failures at or before the
    /// window start are pruned before insertion.
    pub fn record_failure(&self, key: &str, policy: RateLimitPolicy, now: OffsetDateTime) {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        let bucket = buckets.entry(key.to_owned()).or_default();
        prune(bucket, policy, now);
        bucket.push_back(now);
        if bucket.is_empty() {
            buckets.remove(key);
        }
    }

    /// Clears the failure window for `key` (for example after a successful login).
    pub fn clear(&self, key: &str) {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        buckets.remove(key);
    }

    /// Removes expired failures for every key under `policy` at `now`.
    ///
    /// This bounds memory when many unique identifiers are probed over time; callers may invoke
    /// it periodically or after recording failures.
    pub fn prune_expired(&self, policy: RateLimitPolicy, now: OffsetDateTime) {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        buckets.retain(|_, bucket| {
            prune(bucket, policy, now);
            !bucket.is_empty()
        });
    }
}

fn prune(bucket: &mut VecDeque<OffsetDateTime>, policy: RateLimitPolicy, now: OffsetDateTime) {
    if policy.window <= Duration::ZERO {
        bucket.clear();
        return;
    }
    let cutoff = now - policy.window;
    while bucket.front().is_some_and(|timestamp| *timestamp <= cutoff) {
        bucket.pop_front();
    }
}

/// Returns the limiter key for login failures keyed by normalized email.
#[must_use]
pub fn login_account_key(normalized_email: &str) -> String {
    format!(
        "login:account:{}",
        normalized_email.trim().to_ascii_lowercase()
    )
}

/// Returns the limiter key for login failures keyed by peer IP address.
#[must_use]
pub fn login_ip_key(ip_address: &str) -> String {
    format!("login:ip:{ip_address}")
}

/// Returns the limiter key for password-change verification failures keyed by account id.
#[must_use]
pub fn password_change_key(account_id: Uuid) -> String {
    format!("password_change:account:{account_id}")
}
