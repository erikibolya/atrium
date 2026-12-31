//! Accept a narrow, non-recursive subset of `WebM`. Bound input packets before
//! `FFmpeg` probes the stream; an output frame cap alone cannot do this.

use super::MAX_FRAMES;

const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1f43_b675;

fn number(bytes: &[u8]) -> Option<u64> {
    if !(1..=8).contains(&bytes.len()) {
        return None;
    }
    Some(bytes.iter().fold(0, |n, &b| (n << 8) | u64::from(b)))
}

fn vint_len(bytes: &[u8]) -> Option<usize> {
    usize::try_from(bytes.first()?.leading_zeros() + 1).ok()
}

fn elements(mut bytes: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    let mut result = Vec::new();
    while !bytes.is_empty() {
        let n = vint_len(bytes)?;
        if n > 4 || result.len() >= 512 {
            return None;
        }
        let id = u32::try_from(number(bytes.get(..n)?)?).ok()?;
        bytes = &bytes[n..];
        let n = vint_len(bytes)?;
        let raw = number(bytes.get(..n)?)?;
        bytes = &bytes[n..];
        let mask = (1_u64 << (7 * n)) - 1;
        let len = if raw & mask == mask {
            if !matches!(id, SEGMENT | CLUSTER) {
                return None;
            }
            bytes.len()
        } else {
            usize::try_from(raw & mask).ok()?
        };
        let (payload, rest) = bytes.split_at_checked(len)?;
        result.push((id, payload));
        bytes = rest;
    }
    Some(result)
}

fn unique<'a>(items: &[(u32, &'a [u8])], id: u32) -> Option<&'a [u8]> {
    let mut found = items.iter().filter(|item| item.0 == id);
    let value = found.next()?.1;
    found.next().is_none().then_some(value)
}

fn check_info(data: &[u8], duration: u32) -> Option<()> {
    let fields = elements(data)?;
    let mut seen_duration = false;
    let mut seen_scale = false;
    for (id, value) in fields {
        match id {
            0x002a_d7b1 if !seen_scale && number(value)? == 1_000_000 => seen_scale = true,
            0x4489 if !seen_duration => {
                let ms = match value.len() {
                    4 => f64::from(f32::from_be_bytes(value.try_into().ok()?)),
                    8 => f64::from_be_bytes(value.try_into().ok()?),
                    _ => return None,
                };
                if !(0.0..=10_000.0).contains(&ms) || (ms - f64::from(duration)).abs() > 1.0 {
                    return None;
                }
                seen_duration = true;
            }
            0x002a_d7b1 | 0x4489 => return None,
            _ => {}
        }
    }
    Some(())
}

fn check_track(data: &[u8], width: u32, height: u32) -> Option<()> {
    let track = elements(unique(&elements(data)?, 0xae)?)?;
    let video = elements(unique(&track, 0xe0)?)?;
    if unique(&track, 0x86)? != b"V_VP8"
        || number(unique(&track, 0x83)?)? != 1
        || number(unique(&track, 0xd7)?)? != 1
        || number(unique(&video, 0xb0)?)? != u64::from(width)
        || number(unique(&video, 0xba)?)? != u64::from(height)
        // ContentEncodings, CodecPrivate, TrackTimestampScale and CodecDelay
        // would invalidate the direct packet/time correspondence.
        || track.iter().any(|(id, _)| matches!(id, 0x6d80 | 0x63a2 | 0x0023_314f | 0x56aa))
    {
        return None;
    }
    Some(())
}

fn cluster(data: &[u8], times: &mut Vec<u32>, duration: u32) -> Option<()> {
    let entries = elements(data)?;
    let base = i64::try_from(number(unique(&entries, 0xe7)?)?).ok()?;
    let count = times.len();
    for (id, block) in entries {
        match id {
            0xe7 | 0xa7 | 0xab | 0xec | 0xbf => continue,
            0xa3 => {}
            _ => return None,
        }
        let &[0x81, hi, lo, flags, tag, ..] = block else {
            return None;
        };
        // One visible VP8 frame per SimpleBlock, no lacing or invisible frames.
        if flags & !0x81 != 0 || tag & 0x10 == 0 || times.len() >= MAX_FRAMES {
            return None;
        }
        let offset = i64::from(i16::from_be_bytes([hi, lo]));
        let pts = u32::try_from(base.checked_add(offset)?).ok()?;
        // Streaming WebM can omit Duration; the last video PTS then defines
        // the inclusive endpoint. Keep the packet time for decoder verification.
        if pts > duration || times.last().is_some_and(|&prev| pts <= prev) {
            return None;
        }
        times.push(pts);
    }
    (times.len() > count).then_some(())
}

pub(super) fn inspect(data: &[u8], width: u32, height: u32, duration: u32) -> Option<Vec<u32>> {
    let root = elements(data)?;
    let [(0x1a45_dfa3, header), (SEGMENT, body)] = root.as_slice() else {
        return None;
    };
    if unique(&elements(header)?, 0x4282)? != b"webm" {
        return None;
    }
    let children = elements(body)?;
    check_info(unique(&children, 0x1549_a966)?, duration)?;
    check_track(unique(&children, 0x1654_ae6b)?, width, height)?;
    let mut times = Vec::new();
    for (id, item) in children {
        match id {
            CLUSTER => cluster(item, &mut times, duration)?,
            // Info, Tracks, SeekHead, Tags, Cues, Void, CRC.
            0x1549_a966 | 0x1654_ae6b | 0x114d_9b74 | 0x1254_c367 | 0x1c53_bb6b | 0xec | 0xbf => {}
            _ => return None,
        }
    }
    // Live WebM often omits Duration. Require PTS coverage at both ends.
    (times.len() >= 4 && times[0] <= 1000 && duration - times.last()? <= 1000).then_some(times)
}

#[test]
fn last_packet_can_land_on_but_not_beyond_the_duration() {
    let mut bytes = vec![0xe7, 0x81, 0];
    for pts in [0_u16, 3250, 6500, 10_000] {
        let [hi, lo] = pts.to_be_bytes();
        bytes.extend([0xa3, 0x85, 0x81, hi, lo, 0x80, 0x10]);
    }
    let mut times = Vec::new();
    assert!(cluster(&bytes, &mut times, 10_000).is_some());
    assert_eq!(times, [0, 3250, 6500, 10_000]);
    assert!(cluster(&bytes, &mut Vec::new(), 9999).is_none());
}

#[test]
fn input_packet_and_duration_limits() {
    let mut bytes = vec![0xe7, 0x81, 0];
    for i in 0_u16..=300 {
        let [hi, lo] = i.to_be_bytes();
        bytes.extend([0xa3, 0x85, 0x81, hi, lo, 0x80, 0x10]);
    }
    let mut times = Vec::new();
    assert!(cluster(&bytes, &mut times, 1000).is_none());
    assert_eq!(times.len(), MAX_FRAMES);
    let mut info = vec![0x44, 0x89, 0x88];
    info.extend(1000_f64.to_be_bytes());
    assert!(check_info(&info, 1000).is_some());
    assert!(check_info(&info, 2000).is_none());
    info[3..].copy_from_slice(&f64::NAN.to_be_bytes());
    assert!(check_info(&info, 1000).is_none());
}
