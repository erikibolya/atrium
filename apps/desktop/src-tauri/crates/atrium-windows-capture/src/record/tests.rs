use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering::SeqCst},
    Arc,
};

fn format(ms: u64) -> Format {
    let settings = Settings::new("windows:picker", true, (1920, 1080), 30, ms).unwrap();
    Format::new((2, 2), settings).unwrap()
}

const HEADER: &[u8] = b"\0\0\0\x0cftypisom";
type Samples = Vec<(u8, i64, i64)>;

#[test]
fn early_stop_at_one_fps_uses_actual_end_with_one_tick_minimum() {
    let (control, _rx) = Control::channel(Arc::default());
    let f = Format {
        fps: 1,
        ..format(2000)
    };
    for (ns, ticks, ms) in [(100_000_000, 1_000_000, 100), (155, 2, 1), (0, 1, 1)] {
        let mut observed = vec![];
        let frames = samples([frame(0, false), Sample::End(Duration::from_nanos(ns))]);
        let clip = encode(&control, f, Codec::new(&mut observed), frames).unwrap();
        assert_eq!(observed, [(16, 0, ticks)]);
        assert_eq!(clip.duration_ms, ms);
    }
}

#[test]
fn preparation_does_not_consume_the_share_window() {
    let (control, ready) = Control::channel(Arc::default());
    let dropped = AtomicBool::new(false);
    let (send, _receive) = mpsc::sync_channel(4);
    let mut prepared = Instant::now();
    let f = format(100);
    produce(
        &control,
        f,
        |authorize| {
            thread::sleep(Duration::from_millis(150));
            prepared = Instant::now();
            authorize()?;
            Ok(Synthetic {
                dropped: &dropped,
                next: Box::new(|| Ok(Poll::Ready(Some(vec![255; 16])))),
            })
        },
        &send,
    )
    .unwrap();
    assert!(ready.try_recv().unwrap().unwrap() >= prepared + f.duration);
}

#[test]
fn owner_loss_during_setup_vetoes_start_capture() {
    let (control, ready) = Control::channel(Arc::default());
    let (send, receive) = mpsc::sync_channel(1);
    let result = produce::<Synthetic>(
        &control,
        format(100),
        |authorize| {
            control.abandoned.store(true, SeqCst);
            authorize()?;
            panic!("started after cancellation")
        },
        &send,
    );
    assert_eq!(result.err(), Some(Error::Cancelled));
    assert!(ready.try_recv().is_err());
    assert!(receive.try_recv().is_err());
}

#[test]
fn pending_copy_cannot_extend_sharing_or_publish_an_extra_sample() {
    let (control, ready) = Control::channel(Arc::default());
    let dropped = AtomicBool::new(false);
    let mut reads = 0;
    let mut observed = vec![];
    let clip = run(
        &control,
        format(150),
        |authorize| {
            authorize()?;
            Ok(Synthetic {
                dropped: &dropped,
                next: Box::new(|| {
                    reads += 1;
                    Ok(if reads == 1 {
                        Poll::Ready(Some(vec![0; 16]))
                    } else {
                        Poll::Pending
                    })
                }),
            })
        },
        || {
            Ok(Codec {
                dropped: Some(&dropped),
                ..Codec::new(&mut observed)
            })
        },
    )
    .unwrap();
    assert!(reads > 2);
    assert_eq!(clip.frame_count, 1);
    assert!(clip.duration_ms <= 150);
    assert!(Instant::now() >= ready.try_recv().unwrap().unwrap());
}

#[test]
fn second_sample_at_one_fps_contains_the_completed_update() {
    let (control, _ready) = Control::channel(Arc::default());
    let dropped = AtomicBool::new(false);
    let mut observed = vec![];
    let f = Format {
        fps: 1,
        ..format(1300)
    };
    let mut pending = false;
    let mut first = None::<Instant>;
    let clip = run(
        &control,
        f,
        |authorize| {
            authorize()?;
            Ok(Synthetic {
                dropped: &dropped,
                next: Box::new(|| {
                    let Some(start) = first else {
                        first = Some(Instant::now());
                        return Ok(Poll::Ready(Some(vec![0; 16])));
                    };
                    if start.elapsed() < Duration::from_millis(200) {
                        return Ok(Poll::Ready(None));
                    }
                    if !pending {
                        pending = true;
                        return Ok(Poll::Pending);
                    }
                    Ok(Poll::Ready(Some(vec![255; 16])))
                }),
            })
        },
        || Ok(Codec::new(&mut observed)),
    )
    .unwrap();
    assert_eq!(clip.frame_count, 2);
    assert_eq!(observed[0].0, 16);
    assert_eq!((observed[1].0, observed[1].1), (235, 10_000_000));
}

struct Codec<'a> {
    samples: &'a mut Samples,
    dropped: Option<&'a AtomicBool>,
    trailer: Result<Vec<u8>, Error>,
}

impl<'a> Codec<'a> {
    fn new(samples: &'a mut Samples) -> Self {
        Self {
            samples,
            dropped: None,
            trailer: Ok(HEADER.into()),
        }
    }
}

impl Writer for Codec<'_> {
    fn write(&mut self, data: &[u8], start: i64, duration: i64) -> Result<(), Error> {
        assert_eq!(data.len(), 6);
        assert!(duration > 0);
        self.samples.push((data[0], start, duration));
        Ok(())
    }

    fn finish(self) -> Result<Vec<u8>, Error> {
        if let Some(flag) = self.dropped {
            assert!(flag.load(SeqCst), "share remained open during Finalize");
        }
        self.trailer
    }
}

fn frame(index: u64, white: bool) -> Sample {
    let pixel = if white { [255; 4] } else { [0, 0, 0, 255] };
    Sample::Frame(index, Some(pixel.repeat(4)))
}

fn samples(frames: impl IntoIterator<Item = Sample>) -> Receiver<Sample> {
    let (send, receive) = mpsc::channel();
    for sample in frames {
        send.send(sample).unwrap();
    }
    receive
}

#[test]
fn pts_do_not_drift_at_fractional_rates_and_stay_under_the_deadline() {
    let f = format(120_000);
    for fps in 1..=30 {
        let f = Format { fps, ..f };
        assert_eq!(f.limit(), 120 * u64::from(fps));
        for index in 1..=f.limit() {
            let due = f.due(index);
            assert_eq!(f.index(due), index);
            assert_eq!(f.index(due - Duration::from_nanos(1)), index - 1);
            assert!(f.pts(index) > f.pts(index - 1));
            assert!(f.pts(index) <= 1_200_000_000);
        }
        assert_eq!(f.pts(f.limit()), 1_200_000_000);
    }
}

#[test]
fn sparse_updates_and_encoder_backpressure_preserve_elapsed_time_and_pixels() {
    let (control, _rx) = Control::channel(Arc::default());
    let mut observed = vec![];
    let frames = samples([
        frame(0, false),
        frame(1, true),
        Sample::Frame(4, None),
        frame(9, false),
        Sample::End(Duration::from_millis(417)),
    ]);
    let clip = encode(&control, format(1000), Codec::new(&mut observed), frames).unwrap();
    assert_eq!(clip.frame_count, 4);
    assert_eq!(clip.duration_ms, 417);
    assert_eq!(clip.bytes, HEADER);
    assert_eq!(
        observed,
        [
            (16, 0, 333_333),
            (235, 333_333, 1_000_000),
            (235, 1_333_333, 1_666_667),
            (16, 3_000_000, 1_170_000),
        ]
    );
}

#[test]
fn a_partial_last_frame_fills_only_the_requested_fraction() {
    let (control, _rx) = Control::channel(Arc::default());
    let mut observed = vec![];
    let frames = samples([
        frame(0, false),
        frame(1, true),
        Sample::End(Duration::from_secs(1)),
    ]);
    let clip = encode(&control, format(50), Codec::new(&mut observed), frames).unwrap();
    assert_eq!(clip.duration_ms, 50);
    assert_eq!(observed, [(16, 0, 333_333), (235, 333_333, 166_667)]);
}

#[test]
fn corrupted_input_missing_end_and_failed_trailers_do_not_publish_a_clip() {
    let (control, _rx) = Control::channel(Arc::default());
    let end = || Sample::End(Duration::from_secs(1));
    for invalid in [
        vec![end()],
        vec![frame(0, true)],
        vec![frame(0, true), frame(0, true), end()],
        vec![frame(0, true), frame(30, true), end()],
        vec![frame(1, true), end()],
        vec![Sample::Frame(0, None), end()],
        vec![Sample::Frame(0, Some(vec![0; 15])), end()],
    ] {
        assert!(encode(
            &control,
            format(1000),
            Codec::new(&mut vec![]),
            samples(invalid)
        )
        .is_err());
    }
    for trailer in [
        Ok(b"not an mp4 stream".to_vec()),
        Err(Error::TooLarge),
        Err(Error::Failed),
    ] {
        let mut observed = vec![];
        let writer = Codec {
            trailer,
            ..Codec::new(&mut observed)
        };
        let expected = writer
            .trailer
            .as_ref()
            .err()
            .copied()
            .unwrap_or(Error::Failed);
        let frames = samples([frame(0, true), end()]);
        assert_eq!(
            encode(&control, format(1000), writer, frames).err(),
            Some(expected)
        );
    }
}

type ReadFrame<'a> = dyn FnMut() -> Result<Poll<Option<Vec<u8>>>, Error> + 'a;

struct Synthetic<'a> {
    dropped: &'a AtomicBool,
    next: Box<ReadFrame<'a>>,
}

impl Source for Synthetic<'_> {
    fn ended_at(&self) -> Option<Instant> {
        None
    }

    fn next(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error> {
        (self.next)()
    }
}

impl Drop for Synthetic<'_> {
    fn drop(&mut self) {
        assert!(!self.dropped.swap(true, SeqCst));
    }
}

#[test]
fn failed_map_after_first_frame_cannot_publish_a_partial_clip() {
    let (control, _ready) = Control::channel(Arc::default());
    let dropped = AtomicBool::new(false);
    let mut observed = vec![];
    let mut first = true;
    assert_eq!(crate::frames::map_failure(true), Ok(None));
    let result = run(
        &control,
        format(3000),
        |authorize| {
            authorize()?;
            Ok(Synthetic {
                dropped: &dropped,
                next: Box::new(|| {
                    if std::mem::take(&mut first) {
                        Ok(Poll::Ready(Some(vec![255; 16])))
                    } else {
                        crate::frames::map_failure(false).map(Poll::Ready)
                    }
                }),
            })
        },
        || Ok(Codec::new(&mut observed)),
    );
    assert_eq!(result.err(), Some(Error::Failed));
    assert!(observed.is_empty());
}

#[test]
fn unconfirmed_loss_and_failure_racing_close_cannot_finish_a_clip() {
    struct Fault {
        first: bool,
        closed: Option<Instant>,
        error: Error,
    }
    impl Source for Fault {
        fn ended_at(&self) -> Option<Instant> {
            self.closed
        }
        fn next(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error> {
            if std::mem::take(&mut self.first) {
                return Ok(Poll::Ready(Some(vec![255; 16])));
            }
            if self.error == Error::Failed {
                self.closed = Some(Instant::now());
            }
            Err(self.error)
        }
    }
    for error in [Error::SourceLost, Error::Failed] {
        let (control, _ready) = Control::channel(Arc::default());
        let (send, _receive) = mpsc::sync_channel(1);
        let result = produce(
            &control,
            format(3000),
            |authorize| {
                authorize()?;
                Ok(Fault {
                    first: true,
                    closed: None,
                    error,
                })
            },
            &send,
        );
        assert_eq!(result.err(), Some(error));
    }
}

#[test]
fn source_end_precedes_slow_native_cleanup() {
    struct Closing<'a>(&'a mut Option<Instant>);
    impl Source for Closing<'_> {
        fn ended_at(&self) -> Option<Instant> {
            *self.0
        }
        fn next(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error> {
            Ok(Poll::Ready(Some(vec![255; 16])))
        }
        fn refresh(&mut self) -> Result<(), Error> {
            *self.0 = Some(Instant::now());
            thread::sleep(Duration::from_millis(50));
            Err(Error::SourceLost)
        }
    }
    let (control, ready) = Control::channel(Arc::default());
    let (send, _receive) = mpsc::sync_channel(1);
    let f = Format {
        fps: 1,
        ..format(3000)
    };
    let mut closed = None;
    let end = produce(
        &control,
        f,
        |authorize| {
            authorize()?;
            Ok(Closing(&mut closed))
        },
        &send,
    )
    .unwrap();
    let authorized = ready.recv().unwrap().unwrap() - f.duration;
    assert!(end.elapsed <= closed.unwrap() - authorized);
}

#[test]
fn source_change_ends_on_original_pixels_and_releases_before_finalization() {
    struct Changing<'a> {
        calls: &'a mut usize,
        dropped: &'a AtomicBool,
        changed: Option<Instant>,
    }
    impl Drop for Changing<'_> {
        fn drop(&mut self) {
            assert!(!self.dropped.swap(true, SeqCst));
        }
    }
    impl Source for Changing<'_> {
        fn ended_at(&self) -> Option<Instant> {
            self.changed
        }
        fn next(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error> {
            *self.calls += 1;
            match *self.calls {
                1 => Ok(Poll::Ready(Some(vec![255; 16]))),
                2 => {
                    self.changed = Some(Instant::now());
                    Err(Error::SourceLost)
                }
                _ => panic!("read after source change"),
            }
        }
    }
    let (control, ready) = Control::channel(Arc::default());
    let dropped = AtomicBool::new(false);
    let mut observed = vec![];
    let mut calls = 0;
    let result = run(
        &control,
        format(3000),
        |authorize| {
            authorize()?;
            Ok(Changing {
                changed: None,
                calls: &mut calls,
                dropped: &dropped,
            })
        },
        || {
            Ok(Codec {
                dropped: Some(&dropped),
                ..Codec::new(&mut observed)
            })
        },
    )
    .unwrap();
    assert_eq!(calls, 2);
    assert!(ready.try_recv().unwrap().is_ok());
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].0, 235);
    assert_eq!(result.frame_count, 1);
    assert_eq!((result.width, result.height), (2, 2));
}

#[test]
fn startup_fails_without_a_first_frame_or_encoder_and_never_switches_sources() {
    let (control, ready) = Control::channel(Arc::default());
    for (next, expected) in [
        (Err(Error::SourceLost), Error::SourceLost),
        (Ok(Poll::Ready(None)), Error::Timeout),
    ] {
        let dropped = AtomicBool::new(false);
        let mut observed = vec![];
        let result = run(
            &control,
            format(100),
            |authorize| {
                authorize()?;
                Ok(Synthetic {
                    dropped: &dropped,
                    next: Box::new(|| next.clone()),
                })
            },
            || Ok(Codec::new(&mut observed)),
        );
        assert_eq!(result.err(), Some(expected));
        assert!(observed.is_empty());
        assert!(dropped.load(SeqCst));
        assert!(ready.try_recv().is_err());
    }
    let error = run::<Synthetic, Codec>(
        &control,
        format(1000),
        |_| panic!("unauthorized share"),
        || Err(Error::Unavailable),
    );
    assert_eq!(error.err(), Some(Error::Unavailable));
    assert!(ready.try_recv().is_err());
}

#[test]
fn owner_loss_before_or_during_a_frame_cannot_return_pixels() {
    for abandon_on in [1, 2] {
        let (control, ready) = Control::channel(Arc::default());
        let dropped = AtomicBool::new(false);
        let mut calls = 0;
        let mut observed = vec![];
        let result = run(
            &control,
            format(3000),
            |authorize| {
                authorize()?;
                Ok(Synthetic {
                    dropped: &dropped,
                    next: Box::new(|| {
                        calls += 1;
                        if calls == abandon_on {
                            control.abandoned.store(true, SeqCst);
                        }
                        Ok(Poll::Ready(Some(vec![255; 16])))
                    }),
                })
            },
            || Ok(Codec::new(&mut observed)),
        );
        assert_eq!(result.err(), Some(Error::Cancelled));
        assert_eq!(ready.try_recv().is_ok(), abandon_on == 2);
        assert!(dropped.load(SeqCst));
    }
}

#[test]
fn a_full_channel_cannot_extend_native_sharing_when_the_webview_is_idle() {
    let (control, ready) = Control::channel(Arc::default());
    let (send, receive) = mpsc::sync_channel(1);
    let dropped = AtomicBool::new(false);
    let mut reads = 0;
    let start = Instant::now();
    let produced = produce(
        &control,
        format(125),
        |authorize| {
            authorize()?;
            Ok(Synthetic {
                dropped: &dropped,
                next: Box::new(|| {
                    reads += 1;
                    Ok(Poll::Ready(Some(vec![
                        if reads == 1 { 0 } else { 255 };
                        16
                    ])))
                }),
            })
        },
        &send,
    )
    .unwrap();
    let deadline = ready.try_recv().unwrap().unwrap();
    assert!(dropped.load(SeqCst));
    assert!(
        reads <= 2,
        "read and discarded an update during backpressure"
    );
    assert!(Instant::now() >= deadline);
    assert!(deadline >= start + Duration::from_millis(125));
    assert!(produced.elapsed <= Duration::from_millis(125));
    assert!(matches!(receive.try_recv(), Ok(Sample::Frame(0, Some(_)))));
    assert!(receive.try_recv().is_err());
    let Some(Sample::Frame(index, Some(update))) = produced.tail else {
        panic!("lost the only update during encoder backpressure");
    };
    assert!(index > 0);
    assert_eq!(update, [255; 16]);
}
