use super::{Cursor, DetectedMedia, Read, Seek, SeekFrom, VisualConfig, validate_reader};
use crate::error::ErrorCode;
use std::io;

// Two real header slices separated by a virtual payload. A read inside the
// hole fails rather than materializing it, even if a future parser regresses.
const LENGTH: u64 = 500 * 1024 * 1024;
struct Sparse<'a> {
    head: &'a [u8],
    tail: &'a [u8],
    position: u64,
    seeks: usize,
    bytes: usize,
    fail_at: Option<u64>,
}

impl Read for Sparse<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let last = LENGTH - self.tail.len() as u64;
        let (data, offset) = if self.position >= last {
            (self.tail, self.position - last)
        } else {
            (self.head, self.position)
        };
        let start = usize::try_from(offset).unwrap();
        buf.copy_from_slice(
            data.get(start..start + buf.len())
                .expect("read outside headers"),
        );
        self.bytes += buf.len();
        self.position += buf.len() as u64;
        Ok(buf.len())
    }
}

impl Seek for Sparse<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let SeekFrom::Start(offset) = pos else {
            panic!("expected absolute seek")
        };
        self.seeks += 1;
        if self.fail_at == Some(offset) {
            return Err(io::Error::other("seek failed"));
        }
        self.position = offset;
        Ok(offset)
    }
}

fn check(mime: &str, head: &[u8], tail: &[u8], optional_field: u64) {
    let media = DetectedMedia {
        mime: mime.into(),
        width: 318,
        height: 180,
    };
    let mut input = Sparse {
        head,
        tail,
        position: 0,
        seeks: 0,
        bytes: 0,
        fail_at: None,
    };
    let config = VisualConfig::default();
    let error = validate_reader(&media, &mut input, LENGTH, &[], &config).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ValidationFailed);
    assert!(
        input.bytes <= 512 && input.seeks <= 64,
        "{} bytes, {} seeks",
        input.bytes,
        input.seeks
    );
    input.fail_at = Some(LENGTH - optional_field);
    let failure = validate_reader(&media, &mut input, LENGTH, &[], &config).unwrap_err();
    assert_eq!(failure.code(), ErrorCode::InternalError);
}

#[test]
fn large_webm_cluster_with_trailing_tracks() {
    let mut head = b"\x1a\x45\xdf\xa3\x87\x42\x82\x84webm\x18\x53\x80\x67\xff\
        \x15\x49\xa9\x66\x80\x1f\x43\xb6\x75"
        .to_vec();
    let tail = b"\x16\x54\xae\x6b\x9c\xae\x9a\xd7\x81\x01\x73\xc5\x81\x01\
        \x83\x81\x01\x86\x85V_VP8\xe0\x87\xb0\x82\x01\x40\xba\x81\xb4";
    let size = LENGTH - head.len() as u64 - 8 - tail.len() as u64;
    head.extend((size | (1 << 56)).to_be_bytes());
    check("video/webm", &head, tail, 1);
}

fn atom(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let len = u32::try_from(data.len() + 8).unwrap();
    [&len.to_be_bytes()[..], &kind, data].concat()
}

#[test]
fn large_extended_mdat_with_trailing_moov() {
    let mut movie = [0; 100];
    let mut track = [0; 84];
    for matrix in [&mut movie[36..72], &mut track[40..76]] {
        matrix[1] = 1;
        matrix[17] = 1;
        matrix[32] = 0x40;
    }
    track[3] = 1;
    track[15] = 1;
    track[76..78].copy_from_slice(&320_u16.to_be_bytes());
    track[80..82].copy_from_slice(&180_u16.to_be_bytes());
    let mut handler = [0; 24];
    handler[8..12].copy_from_slice(b"vide");
    let mut entry = vec![0; 78];
    entry[24..28].copy_from_slice(b"\x01\x40\0\xb4");
    entry.extend(atom(*b"pasp", b"\0\0\0\x01\0\0\0\x01"));
    let mut description = 1_u64.to_be_bytes().to_vec();
    description.extend(atom(*b"avc1", &entry));
    let mut media = atom(*b"hdlr", &handler);
    media.extend(atom(
        *b"minf",
        &atom(*b"stbl", &atom(*b"stsd", &description)),
    ));
    let mut video = atom(*b"tkhd", &track);
    video.extend(atom(*b"mdia", &media));
    let mut moov = atom(*b"mvhd", &movie);
    moov.extend(atom(*b"trak", &video));
    let tail = atom(*b"moov", &moov);
    let mut head = atom(*b"ftyp", b"mp42\0\0\0\0");
    let size = LENGTH - head.len() as u64 - tail.len() as u64;
    head.extend(b"\0\0\0\x01mdat");
    head.extend(size.to_be_bytes());
    check("video/mp4", &head, &tail, 8);
}

#[test]
fn short_staged_file_fails_closed() {
    let media = DetectedMedia {
        mime: "video/mp4".into(),
        width: 320,
        height: 180,
    };
    let error =
        validate_reader(&media, Cursor::new([]), 1024, &[], &VisualConfig::default()).unwrap_err();
    assert_eq!(error.status().as_u16(), 500);
}
