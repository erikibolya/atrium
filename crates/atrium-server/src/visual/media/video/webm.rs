use super::{Fields, Header, Read, Seek, Source, Span, number};

type Elements = Fields<u32>;

fn vint<R: Read + Seek>(
    source: &mut Source<R>,
    data: &mut Span,
    max: usize,
) -> Option<(u64, usize)> {
    let [first] = source.prefix::<1>(data)?;
    let len = usize::try_from(first.leading_zeros() + 1).ok()?;
    if len > max {
        return None;
    }
    let mut bytes = [0; 8];
    bytes[0] = first;
    if len > 1 {
        source.read(data.take((len - 1) as u64)?, &mut bytes[1..len])?;
    }
    Some((number(&bytes[..len])?, len))
}

fn element<R: Read + Seek>(source: &mut Source<R>, data: &mut Span) -> Option<(u32, Span)> {
    let id = u32::try_from(vint(source, data, 4)?.0).ok()?;
    let (raw, n) = vint(source, data, 8)?;
    let mask = (1_u64 << (7 * n)) - 1;
    let size = if raw & mask == mask {
        // Live Segment and Cluster may extend to EOF.
        if !matches!(id, 0x1853_8067 | 0x1f43_b675) {
            return None;
        }
        data.len
    } else {
        raw & mask
    };
    Some((id, data.take(size)?))
}

fn uint<R: Read + Seek>(source: &mut Source<R>, span: Span) -> Option<u64> {
    number(source.read(span, &mut [0; 8])?)
}

fn geometry<R: Read + Seek>(source: &mut Source<R>, video: &Elements) -> Option<(u32, u32)> {
    let width = u32::try_from(uint(source, video.one(0xb0)?)?).ok()?;
    let height = u32::try_from(uint(source, video.one(0xba)?)?).ok()?;
    if width == 0 || height == 0 || video.has(0x7670) {
        return None;
    }
    // Display dimensions, units, aspect mode, crop and stereo layout.
    for (id, expected) in [
        (0x54b0, width),
        (0x54ba, height),
        (0x54b2, 0),
        (0x54b3, 0),
        (0x54aa, 0),
        (0x54bb, 0),
        (0x54cc, 0),
        (0x54dd, 0),
        (0x53b8, 0),
    ] {
        if video.has(id) && uint(source, video.one(id)?)? != u64::from(expected) {
            return None;
        }
    }
    Some((width, height))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn duration<R: Read + Seek>(source: &mut Source<R>, info: &Elements) -> Option<u64> {
    let scale = if info.has(0x002a_d7b1) {
        u32::try_from(uint(source, info.one(0x002a_d7b1)?)?).ok()?
    } else {
        1_000_000
    };
    let mut buf = [0; 8];
    let value = source.read(info.one(0x4489)?, &mut buf)?;
    let ticks = match value.len() {
        4 => f64::from(f32::from_be_bytes(value.try_into().ok()?)),
        8 => f64::from_be_bytes(value.try_into().ok()?),
        _ => return None,
    };
    let ms = (ticks * f64::from(scale) / 1_000_000.0).round();
    (1.0..=9_007_199_254_740_992.0)
        .contains(&ms)
        .then_some(ms as u64)
}

pub(super) fn inspect<R: Read + Seek>(source: &mut Source<R>, file: Span) -> Option<Header> {
    let root = Elements::parse(file, source, element)?;
    let [(0x1a45_dfa3, ebml), (0x1853_8067, segment)] = root.0.as_slice() else {
        return None;
    };
    let doc = Elements::parse(*ebml, source, element)?.one(0x4282)?;
    if source.read(doc, &mut [0; 4])? != b"webm" {
        return None;
    }
    let body = Elements::parse(*segment, source, element)?;
    let info = Elements::parse(body.one(0x1549_a966)?, source, element)?;
    let tracks = Elements::parse(body.one(0x1654_ae6b)?, source, element)?;
    let mut selected = None;
    let mut ids = Vec::new();
    for entry in tracks.all(0xae) {
        let track = Elements::parse(entry, source, element)?;
        let id = uint(source, track.one(0xd7)?)?;
        if id == 0 || ids.len() >= 32 || ids.contains(&id) {
            return None;
        }
        ids.push(id);
        if uint(source, track.one(0x83)?)? != 1 {
            if track.has(0xe0) {
                return None;
            }
            continue;
        }
        if selected.is_some()
            || uint(source, track.one(0x73c5)?)? == 0
            || (track.has(0xb9) && uint(source, track.one(0xb9)?)? != 1)
            || track.has(0xe1)
            || !matches!(
                source.read(track.one(0x86)?, &mut [0; 5])?,
                b"V_VP8" | b"V_VP9" | b"V_AV1"
            )
        {
            return None;
        }
        selected = Some(Elements::parse(track.one(0xe0)?, source, element)?);
    }
    let video = selected?;
    Some(Header {
        dimensions: geometry(source, &video),
        duration_ms: duration(source, &info),
    })
}
