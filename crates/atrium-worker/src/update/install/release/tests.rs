use super::{ClockSample, Duration, Instant, SystemTime, Timestamp, VerificationStart, expired};

fn claim() -> (VerificationStart, Timestamp) {
    let start = VerificationStart {
        now: Timestamp::from_unix_millis(1_800_000_000_000).unwrap(),
        clocks: ClockSample {
            monotonic: Instant::now(),
            wall: SystemTime::UNIX_EPOCH + Duration::from_secs(100),
        },
    };
    let expiry = Timestamp::from_unix_millis(start.now.unix_millis() + 10_000).unwrap();
    (start, expiry)
}

#[test]
fn utc_jump_during_claim_rejects_dispatch_on_arrival() {
    let (start, expiry) = claim();
    // The host suspended while waiting for the claim response.
    let mut delivery = start.clocks;
    delivery.wall += Duration::from_secs(10);
    let result = start
        .deadline(expiry)
        .and_then(|deadline| deadline.check_at(delivery));
    assert_eq!(result, Err(expired()));
}

#[test]
fn utc_jump_expires_release_even_when_monotonic_time_pauses() {
    let (start, expiry) = claim();
    let mut now = start.clocks;
    now.monotonic += Duration::from_secs(4);
    now.wall += Duration::from_secs(4);
    let deadline = start.deadline(expiry).unwrap();
    assert!(deadline.check_at(now).is_ok());
    now.wall += Duration::from_millis(5999);
    assert!(deadline.check_at(now).is_ok());
    now.wall += Duration::from_millis(1);
    assert_eq!(deadline.check_at(now), Err(expired()));
}

#[test]
fn utc_rollback_cannot_extend_monotonic_deadline() {
    let (start, expiry) = claim();
    let mut now = start.clocks;
    now.monotonic += Duration::from_secs(10);
    now.wall -= Duration::from_secs(10);
    assert_eq!(
        start.deadline(expiry).unwrap().check_at(now),
        Err(expired())
    );
}
