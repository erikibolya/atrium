//! Release job gate. This program never installs the staged update.
use atrium_desktop_lib::updater::{verify_staged_release, DesktopTarget, UpdateChannel};
use atrium_desktop_lib::version::DESKTOP_VERSION;
use std::path::Path;

fn main() -> Result<(), &'static str> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [directory, channel, commit] = &args[..] else {
        return Err("expected: directory dev|stable commit");
    };
    let channel = UpdateChannel::parse(channel).ok_or("invalid channel")?;
    let base = std::env::var("ATRIUM_UPDATER_ARTIFACT_BASE_URL").map_err(|_| "missing base URL")?;
    let key = std::env::var("ATRIUM_UPDATER_PUBKEY").map_err(|_| "missing public key")?;
    verify_staged_release(
        Path::new(directory),
        channel,
        DESKTOP_VERSION,
        commit,
        &base,
        &key,
        DesktopTarget::current().map_err(|err| err.code())?,
    )
    .map_err(|err| err.code())?;
    println!(
        "Verified Atrium {DESKTOP_VERSION} ({}) at {commit}",
        channel.as_str()
    );
    Ok(())
}
