use super::*;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balances the successful call on this test thread.
        unsafe { RoUninitialize() }
    }
}

fn number(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes[..4].try_into().unwrap())
}

// Walk actual box boundaries; strings inside the H.264 payload don't count.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        if data.is_empty() {
            return None;
        }
        let (header, size) = match number(data) {
            0 => (8, data.len()),
            1 => (
                16,
                u64::from_be_bytes(data[8..16].try_into().unwrap()) as usize,
            ),
            n => (8, n as usize),
        };
        let (item, tail) = data.split_at(size);
        data = tail;
        Some((&item[4..8], &item[header..]))
    })
}

fn one<'a>(parent: &'a [u8], name: &[u8; 4]) -> &'a [u8] {
    let mut matched = boxes(parent).filter(|(kind, _)| kind == name);
    let (_, payload) = matched.next().expect("required MP4 box");
    assert!(matched.next().is_none());
    payload
}

#[test]
fn invalid_configuration_before_loading_mf() {
    for (size, fps) in [
        ((0, 240), 30),
        ((319, 240), 30),
        ((320, 241), 30),
        ((u32::MAX, u32::MAX), 30),
        ((320, 240), 0),
        ((320, 240), 31),
    ] {
        assert!(matches!(
            Encoder::new(size, fps),
            Err(Error::InvalidSettings)
        ));
    }
}

/// Requires Windows with Media Foundation and the inbox H.264 encoder.
#[test]
fn synthetic_nv12_produces_one_avc_track_in_memory() {
    // SAFETY: initialize the test thread before creating any MF object.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let _apartment = Apartment;
    drop(Encoder::new((320, 240), 25).unwrap()); // cancellation
    let mut encoder = Encoder::new((320, 240), 25).unwrap();
    let mut frame = vec![128; 320 * 240 * 3 / 2];
    assert_eq!(
        encoder.write(&frame[1..], 0, 400_000),
        Err(Error::InvalidSettings)
    );
    for (start, duration) in [(-1, 1), (0, 0), (0, -1), (END_100NS, 1), (i64::MAX, 1)] {
        assert_eq!(
            encoder.write(&frame, start, duration),
            Err(Error::InvalidSettings)
        );
    }
    for i in 0..10 {
        frame[..320 * 240].fill(16 + i as u8 * 20);
        encoder.write(&frame, i * 400_000, 400_000).unwrap();
    }
    assert_eq!(
        encoder.write(&frame, 0, 400_000),
        Err(Error::InvalidSettings)
    );
    let data = encoder.finish().unwrap();
    assert_avc(&data, 10, 400);
    assert!(Encoder::supported());
}

#[test]
fn lone_nv12_frame_keeps_its_duration_in_one_avc_track() {
    // SAFETY: initialize the test thread before creating any MF object.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let _apartment = Apartment;
    let mut encoder = Encoder::new((320, 240), 25).unwrap();
    let frame = vec![128; 320 * 240 * 3 / 2];
    encoder.write(&frame, 0, 400_000).unwrap();
    assert_eq!(
        encoder.write(&frame, 399_999, 1),
        Err(Error::InvalidSettings)
    );
    assert_avc(&encoder.finish().unwrap(), 1, 40);
}

#[test]
fn each_fresh_writer_finalizes_its_first_frame_immediately_after_submission() {
    // SAFETY: this test owns the calling thread's MTA until all writers drop.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let _apartment = Apartment;
    let mut frame = vec![128; 320 * 240 * 3 / 2];
    // Every independent clip must pass, including the first one on a cold codec.
    for level in 16..40 {
        frame[..320 * 240].fill(level);
        let mut encoder = Encoder::new((320, 240), 25).unwrap();
        encoder.write(&frame, 0, 400_000).unwrap();
        assert_avc(&encoder.finish().unwrap(), 1, 40);
    }
}

#[test]
fn concurrent_writers_preserve_every_neutral_first_frame() {
    // Both writers can start while another recording or capability probe
    // is active. Each owns its apartment, stream and completion channel.
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                start.wait();
                // SAFETY: this thread releases its encoders before exiting the MTA.
                unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
                let _apartment = Apartment;
                let frame = vec![128; 320 * 240 * 3 / 2];
                for _ in 0..12 {
                    let mut encoder = Encoder::new((320, 240), 25).unwrap();
                    encoder.write(&frame, 0, 400_000).unwrap();
                    assert_avc(&encoder.finish().unwrap(), 1, 40);
                }
            });
        }
    });
}

fn assert_avc(data: &[u8], samples: u32, duration_ms: u64) {
    assert!(data.len() <= crate::MAX_BYTES);
    assert_eq!(&data[4..8], b"ftyp");
    assert!(one(data, b"ftyp").len() >= 8);
    assert!(!one(data, b"mdat").is_empty());
    let track = one(one(data, b"moov"), b"trak");
    let media = one(track, b"mdia");
    assert_eq!(&one(media, b"hdlr")[8..12], b"vide");
    let table = one(one(media, b"minf"), b"stbl");
    assert_eq!(number(&one(table, b"stsz")[8..]), samples);
    let mdhd = one(media, b"mdhd");
    let offset = match mdhd[0] {
        0 => 12,
        1 => 20,
        version => panic!("unexpected mdhd version {version}"),
    };
    let scale = u64::from(number(&mdhd[offset..]));
    assert!(scale > 0);
    let times = one(table, b"stts");
    assert_eq!(times.len(), 8 + 8 * number(&times[4..]) as usize);
    let mut count = 0;
    let mut ticks = 0;
    for entry in times[8..].chunks_exact(8) {
        let n = number(entry);
        let delta = number(&entry[4..]);
        assert!(n > 0 && delta > 0);
        count += n;
        ticks += u64::from(n) * u64::from(delta);
    }
    assert_eq!(count, samples);
    assert_eq!(ticks * 1000, duration_ms * scale);
    let description = one(table, b"stsd");
    assert_eq!(number(&description[4..]), 1);
    let avc = one(&description[8..], b"avc1");
    assert_eq!(&avc[24..28], &[1, 64, 0, 240]);
    assert_eq!(one(&avc[78..], b"avcC")[0], 1);
}
