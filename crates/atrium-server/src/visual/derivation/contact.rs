//! Optional, synchronous `WebM` preview. Call from blocking upload preparation only.

pub(super) struct ContactSheet {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) timestamps_ms: [u32; 4],
    pub(super) rgb: Vec<u8>,
}

#[cfg(not(target_os = "linux"))]
pub(super) fn decode(_: &[u8], _: u32, _: u32, _: u32) -> Option<ContactSheet> {
    None
}

#[cfg(target_os = "linux")]
mod sandbox;
#[cfg(target_os = "linux")]
mod webm;

#[cfg(target_os = "linux")]
const MAX_FRAMES: usize = 300;

#[cfg(target_os = "linux")]
pub(super) fn decode(
    bytes: &[u8],
    width: u32,
    height: u32,
    duration_ms: u32,
) -> Option<ContactSheet> {
    use std::sync::Mutex;
    use std::time::Duration;

    static SLOT: Mutex<()> = Mutex::new(());
    let _slot = SLOT.try_lock().ok()?;
    if bytes.len() > 8 * 1024 * 1024
        || !(1..=1920).contains(&width)
        || !(1..=1080).contains(&height)
        || !(1..=10_000).contains(&duration_ms)
    {
        return None;
    }
    let times = webm::inspect(bytes, width, height, duration_ms)?;
    let divisor = (width * 9).max(height * 16).max(1440);
    let w = ((width * 1440 + divisor / 2) / divisor).max(1);
    let h = ((height * 1440 + divisor / 2) / divisor).max(1);
    let stride = usize::try_from(w * 3).ok()?;
    let size = stride * usize::try_from(h).ok()?;
    let filter = format!(
        "settb=1/1000,metadata=mode=add:key=atrium:value=1,\
         metadata=mode=print:key=atrium:file=pipe\\\\:2,\
         scale=w='if(eq(iw,{width})*eq(ih,{height}),{w},0/0)':h={h},format=rgb24"
    );
    // Scale rejects a changed decoded size (NaN expression). Metadata is emitted
    // before scaling. Require exactly one RGB frame per independently checked PTS.
    let (pixels, metadata) =
        sandbox::run(bytes, &filter, size * times.len(), Duration::from_secs(5))?;
    if pixels.len() != size * times.len() || !matches_pts(&metadata, &times) {
        #[cfg(test)]
        eprintln!(
            "decoded RGB length matches={}; PTS match={}",
            pixels.len() == size * times.len(),
            matches_pts(&metadata, &times)
        );
        return None;
    }
    let last = times.len() - 1;
    let indices = [0, last / 3, 2 * last / 3, last];
    let mut rgb = Vec::with_capacity(size * 4);
    for pair in indices.as_chunks::<2>().0 {
        for offset in (0..size).step_by(stride) {
            for index in pair {
                let start = index * size + offset;
                rgb.extend_from_slice(&pixels[start..start + stride]);
            }
        }
    }
    Some(ContactSheet {
        width: 2 * w,
        height: 2 * h,
        timestamps_ms: indices.map(|i| times[i]),
        rgb,
    })
}

#[cfg(target_os = "linux")]
fn matches_pts(bytes: &[u8], times: &[u32]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut lines = text.lines();
    for (index, time) in times.iter().enumerate() {
        let Some(line) = lines.next() else {
            return false;
        };
        let mut fields = line.split_ascii_whitespace();
        if fields.next() != Some(format!("frame:{index}").as_str())
            || fields.next() != Some(format!("pts:{time}").as_str())
            || !fields.next().is_some_and(|s| s.starts_with("pts_time:"))
            || fields.next().is_some()
            || lines.next() != Some("atrium=1")
        {
            return false;
        }
    }
    lines.next().is_none()
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
