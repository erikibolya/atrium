use super::*;
use crate::Settings;

fn clip() -> Clip {
    Clip {
        bytes: b"synthetic".to_vec(),
        width: 4,
        height: 2,
        duration_ms: 100,
        fps: 10,
        frame_count: 1,
    }
}

fn token() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[test]
fn picker_consent_and_caps_are_required_before_native_startup() {
    let settings = |id, consent, size, fps, ms| Settings::new(id, consent, size, fps, ms);
    let picker = "windows:picker";
    let size = (1920, 1080);
    assert_eq!(
        settings(picker, false, size, 30, 120_000),
        Err(Error::Cancelled)
    );
    for id in ["screen:0", "window:abcdef", "windows:picker ", ""] {
        assert_eq!(
            settings(id, true, size, 30, 120_000),
            Err(Error::InvalidSettings)
        );
    }
    for (dims, fps, ms) in [
        ((1, 200), 30, 1000),
        ((2, 0), 30, 1000),
        ((1921, 1080), 30, 1000),
        ((1920, 1081), 30, 1000),
        (size, 0, 1000),
        (size, 31, 1000),
        (size, 30, 33),
        (size, 1, 999),
        (size, 30, 120_001),
        (size, 30, u64::MAX),
    ] {
        assert_eq!(
            settings(picker, true, dims, fps, ms),
            Err(Error::InvalidSettings)
        );
    }
    assert!(settings(picker, true, size, 30, 120_000).is_ok());
    assert!(settings(picker, true, (2, 2), 1, 1000).is_ok());
}

#[test]
fn no_picker_after_owner_loss_and_no_clip_after_late_owner_loss() {
    let recorder = Recorder::default();
    let gone = Arc::new(AtomicBool::new(true));
    assert_eq!(
        recorder.launch(gone, |_| panic!("unexpected picker")),
        Err(Error::Cancelled)
    );
    let active = token();
    recorder
        .launch(active.clone(), |control| {
            control.started(Instant::now())?;
            Ok(clip())
        })
        .unwrap();
    active.store(true, Ordering::Release);
    assert!(recorder.finished());
    assert_eq!(recorder.stop().err(), Some(Error::Cancelled));
    assert!(!recorder.finished());
    recorder.cancel().unwrap();
}

#[test]
fn a_delayed_picker_observes_owner_loss_without_the_job_lock() {
    let recorder = Recorder::default();
    let active = token();
    let (enter, entered) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            recorder.launch(active.clone(), move |control| {
                enter.send(()).unwrap();
                resume.recv_timeout(Duration::from_secs(3)).unwrap();
                control.started(Instant::now())?;
                panic!("picker continued after owner destruction")
            })
        });
        entered.recv_timeout(Duration::from_secs(3)).unwrap();
        active.store(true, Ordering::Release);
        release.send(()).unwrap();
        assert_eq!(worker.join().unwrap(), Err(Error::Cancelled));
    });
    recorder.cancel().unwrap();
}

#[test]
fn slow_stop_keeps_original_timestamp_and_reservation_for_retry() {
    let recorder = Recorder::default();
    assert_eq!(recorder.remaining(), None);
    let (release, resume) = mpsc::channel();
    recorder
        .launch(token(), move |control| {
            control.started(Instant::now() + Duration::from_secs(60))?;
            resume.recv_timeout(Duration::from_secs(3)).unwrap();
            assert!(control.stop.get().is_some());
            Ok(clip())
        })
        .unwrap();
    assert!(!recorder.finished());
    assert!(
        matches!(recorder.remaining(), Some(left) if !left.is_zero() && left <= Duration::from_secs(60))
    );
    for _ in 0..2 {
        assert_eq!(
            recorder.collect(false, Duration::ZERO).err(),
            Some(Error::Busy)
        );
        assert_eq!(
            recorder.launch(token(), |_| panic!("replaced")),
            Err(Error::Busy)
        );
    }
    let stopped = || {
        *recorder
            .0
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .control
            .stop
            .get()
            .unwrap()
    };
    let timestamp = stopped();
    assert_eq!(
        recorder.collect(false, Duration::ZERO).err(),
        Some(Error::Busy)
    );
    assert_eq!(timestamp, stopped());
    release.send(()).unwrap();
    assert_eq!(recorder.stop().unwrap().bytes, b"synthetic");
    assert_eq!(recorder.remaining(), None);
    assert_eq!(recorder.stop().err(), Some(Error::Cancelled));
}

#[test]
fn delayed_cancel_retains_veto_and_can_never_be_changed_back_to_save() {
    let recorder = Recorder::default();
    let (release, resume) = mpsc::channel();
    let abandoned = token();
    recorder
        .launch(abandoned.clone(), move |control| {
            control.started(Instant::now())?;
            resume.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(clip())
        })
        .unwrap();
    assert_eq!(recorder.remaining(), Some(Duration::ZERO));
    assert_eq!(
        recorder.collect(true, Duration::ZERO).err(),
        Some(Error::Busy)
    );
    assert!(abandoned.load(Ordering::Acquire));
    assert_eq!(
        recorder.launch(token(), |_| panic!("replaced")),
        Err(Error::Busy)
    );
    release.send(()).unwrap();
    assert_eq!(recorder.stop().err(), Some(Error::Cancelled));
    recorder.cancel().unwrap();
}

#[test]
fn startup_failure_or_panic_is_discarded_before_next_launch() {
    let recorder = Recorder::default();
    for panic in [false, true] {
        let expected = if panic {
            Error::Failed
        } else {
            Error::Unavailable
        };
        assert_eq!(
            recorder.launch(token(), move |_| {
                assert!(!panic, "synthetic native failure");
                Err(Error::Unavailable)
            }),
            Err(expected)
        );
        assert_eq!(
            recorder.launch(token(), |_| panic!("replaced")),
            Err(Error::Busy)
        );
        recorder.cancel().unwrap();
    }
    recorder
        .launch(token(), |control| {
            control.started(Instant::now())?;
            Err(Error::Busy)
        })
        .unwrap();
    assert_eq!(recorder.stop().err(), Some(Error::Failed));
}
