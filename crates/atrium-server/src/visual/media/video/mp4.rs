use super::{Fields, Header, Read, Seek, Source, Span, number};

type Boxes = Fields<[u8; 4]>;

fn atom<R: Read + Seek>(source: &mut Source<R>, data: &mut Span) -> Option<([u8; 4], Span)> {
    let header = source.prefix::<8>(data)?;
    let size = number(&header[..4])?;
    let kind = header[4..].try_into().ok()?;
    let payload = match size {
        0 => data.len,
        1 => u64::from_be_bytes(source.prefix(data)?).checked_sub(16)?,
        n => n.checked_sub(8)?,
    };
    Some((kind, data.take(payload)?))
}

fn identity(bytes: &[u8]) -> bool {
    let mut matrix = [0; 36];
    matrix[1] = 1;
    matrix[17] = 1;
    matrix[32] = 0x40;
    bytes == matrix
}

fn geometry<R: Read + Seek>(
    mvhd: &[u8],
    tkhd: &[u8],
    mut entry: Span,
    source: &mut Source<R>,
) -> Option<(u32, u32)> {
    // Both matrices must be identity, and track display size must agree
    // exactly with the visual sample entry (16.16 fixed point in tkhd).
    if !identity(&mvhd[mvhd.len() - 64..mvhd.len() - 28])
        || !identity(&tkhd[tkhd.len() - 44..tkhd.len() - 8])
    {
        return None;
    }
    let sample = source.prefix::<78>(&mut entry)?;
    let width = u32::try_from(number(&sample[24..26])?).ok()?;
    let height = u32::try_from(number(&sample[26..28])?).ok()?;
    if width == 0
        || height == 0
        || number(&tkhd[tkhd.len() - 8..tkhd.len() - 4])? != u64::from(width) << 16
        || number(&tkhd[tkhd.len() - 4..])? != u64::from(height) << 16
    {
        return None;
    }
    let extensions = Boxes::parse(entry, source, atom)?;
    if extensions.has(*b"clap") {
        return None;
    }
    if extensions.has(*b"pasp") {
        let mut buf = [0; 8];
        let aspect = source.read(extensions.one(*b"pasp")?, &mut buf)?;
        if aspect.len() != 8 || aspect[..4] != aspect[4..] || aspect[..4] == [0; 4] {
            return None;
        }
    }
    Some((width, height))
}

fn duration(mvhd: &[u8], tkhd: &[u8]) -> Option<u64> {
    let (scale, ticks) = if mvhd[0] == 1 {
        (number(&mvhd[20..24])?, number(&mvhd[24..32])?)
    } else {
        (number(&mvhd[12..16])?, number(&mvhd[16..20])?)
    };
    let track = if tkhd[0] == 1 {
        number(&tkhd[28..36])?
    } else {
        number(&tkhd[20..24])?
    };
    if ticks != track
        || ticks == u64::MAX
        || (ticks == u64::from(u32::MAX) && (mvhd[0] == 0 || tkhd[0] == 0))
    {
        return None;
    }
    let ms = (u128::from(ticks) * 1000 + u128::from(scale / 2)).checked_div(u128::from(scale))?;
    u64::try_from(ms).ok().filter(|n| *n > 0)
}

pub(super) fn inspect<R: Read + Seek>(source: &mut Source<R>, file: Span) -> Option<Header> {
    let root = Boxes::parse(file, source, atom)?;
    if root.one(*b"ftyp")?.len < 8 || root.has(*b"moof") {
        return None;
    }
    let movie = Boxes::parse(root.one(*b"moov")?, source, atom)?;
    let mut movie_buffer = [0; 112];
    let mvhd = source.read(movie.one(*b"mvhd")?, &mut movie_buffer)?;
    if !matches!((mvhd.first()?, mvhd.len()), (0, 100) | (1, 112)) || movie.has(*b"mvex") {
        return None;
    }
    let mut selected = None;
    let mut ids = Vec::new();
    for data in movie.all(*b"trak") {
        let track = Boxes::parse(data, source, atom)?;
        let mut track_buffer = [0; 96];
        let tkhd = source.read(track.one(*b"tkhd")?, &mut track_buffer)?;
        let id = match (tkhd.first()?, tkhd.len()) {
            (0, 84) => number(&tkhd[12..16])?,
            (1, 96) => number(&tkhd[20..24])?,
            _ => return None,
        };
        if id == 0 || ids.len() >= 32 || ids.contains(&id) {
            return None;
        }
        ids.push(id);
        let media = Boxes::parse(track.one(*b"mdia")?, source, atom)?;
        let handler = source.prefix::<24>(&mut media.one(*b"hdlr")?)?;
        if &handler[8..12] != b"vide" {
            continue;
        }
        if selected.is_some() || tkhd[3] & 1 == 0 {
            return None;
        }
        let minf = Boxes::parse(media.one(*b"minf")?, source, atom)?;
        let stbl = Boxes::parse(minf.one(*b"stbl")?, source, atom)?;
        let mut description = stbl.one(*b"stsd")?;
        if source.prefix::<8>(&mut description)? != *b"\0\0\0\0\0\0\0\x01" {
            return None;
        }
        let samples = Boxes::parse(description, source, atom)?;
        let [(codec, sample)] = samples.0.as_slice() else {
            return None;
        };
        if !matches!(
            codec,
            b"avc1" | b"avc3" | b"mp4v" | b"vp09" | b"av01" | b"hvc1" | b"hev1"
        ) || sample.len < 78
        {
            return None;
        }
        selected = Some(Header {
            dimensions: geometry(mvhd, tkhd, *sample, source),
            duration_ms: duration(mvhd, tkhd),
        });
    }
    selected
}
