//! Signed update discovery. Fetch the exact manifest bytes before accepting any
//! fields, including the download address, release notes and expected commit.

use std::time::Duration;

use reqwest::{redirect::Policy, Client, StatusCode};
use semver::Version;
use serde_json::Value;
use tauri_plugin_updater::RemoteRelease;
use url::Url;

use super::{
    decode_minisign_public_key, decode_minisign_signature, full_release_commit, normalize_sha256,
    parse_https_url, signed_version_matches, verify_minisign_signature, verify_payload,
    ChannelManifest, DesktopTarget, UpdateChannel, UpdateRejection as Reject,
    CHANNEL_MANIFEST_SCHEMA_VERSION, MAX_MANIFEST_NOTES_LEN,
};

const MAX_MANIFEST_BYTES: u64 = 128 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 16_384;
const MAX_INSTALLER_BYTES: u64 = 128 * 1024 * 1024;
const METADATA_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

pub(super) struct Source {
    pub(super) target: DesktopTarget,
    client: Client,
    endpoint: Url,
    base: Url,
    channel: UpdateChannel,
    key: String,
}

fn channel_url(
    raw: &str,
    channel: UpdateChannel,
    file: &str,
    target: DesktopTarget,
) -> Result<Url, Reject> {
    let url = parse_https_url(raw).ok_or(Reject::InsecureEndpoint)?;
    let other = match channel {
        UpdateChannel::Stable => "/dev/",
        UpdateChannel::Dev => "/stable/",
    };
    let linux_path = format!("/linux-x86_64/{}/{file}", channel.as_str());
    if (target == DesktopTarget::LinuxElf) != url.path().ends_with(&linux_path)
        || url.query().is_some()
        || url.path().contains('%')
        || url.path().contains(other)
        || !url
            .path()
            .ends_with(&format!("/{}/{file}", channel.as_str()))
    {
        return Err(Reject::InsecureEndpoint);
    }
    Ok(url)
}

impl Source {
    pub(super) fn from_config(
        config: &Value,
        channel: UpdateChannel,
        artifact_base: Option<&str>,
        target: DesktopTarget,
    ) -> Result<Self, Reject> {
        let config: tauri_plugin_updater::Config =
            serde_json::from_value(config.clone()).map_err(|_| Reject::Unconfigured)?;
        if config.dangerous_accept_invalid_certs
            || config.dangerous_accept_invalid_hostnames
            || config.dangerous_insecure_transport_protocol
            || config.allow_downgrades
            || !config.require_signed_version
            || config.endpoints.len() != 1
            || decode_minisign_public_key(&config.pubkey).is_none()
        {
            return Err(Reject::Unconfigured);
        }
        Ok(Self {
            target,
            client: client_builder().build().map_err(|_| Reject::Network)?,
            endpoint: channel_url(config.endpoints[0].as_str(), channel, "latest.json", target)?,
            base: channel_url(
                artifact_base.ok_or(Reject::Unconfigured)?,
                channel,
                "",
                target,
            )?,
            channel,
            key: config.pubkey,
        })
    }

    pub(super) async fn check(&self, current: &str) -> Result<Option<ChannelManifest>, Reject> {
        let signature = self
            .endpoint
            .join("latest.json.sig")
            .map_err(|_| Reject::InsecureEndpoint)?;
        let (json, signature) = tokio::try_join!(
            get(
                &self.client,
                &self.endpoint,
                MAX_MANIFEST_BYTES,
                METADATA_TIMEOUT
            ),
            get(
                &self.client,
                &signature,
                MAX_SIGNATURE_BYTES,
                METADATA_TIMEOUT
            ),
        )?;
        let manifest = authenticate(
            &json,
            &signature,
            self.channel,
            &self.base,
            &self.key,
            self.target,
        )?;
        let current = Version::parse(current).map_err(|_| Reject::ManifestInvalid)?;
        let offered = Version::parse(&manifest.version).map_err(|_| Reject::ManifestInvalid)?;
        match offered.cmp_precedence(&current) {
            std::cmp::Ordering::Greater => Ok(Some(manifest)),
            std::cmp::Ordering::Equal => Ok(None),
            std::cmp::Ordering::Less => Err(Reject::NotNewer),
        }
    }

    pub(super) async fn download(&self, release: &ChannelManifest) -> Result<Vec<u8>, Reject> {
        let url = installer_url(release, self.channel, &self.base, self.target)?;
        let platform = &release.platforms[self.target.key()];
        let bytes = get(&self.client, &url, platform.size_bytes, DOWNLOAD_TIMEOUT).await?;
        verify_payload(platform, &self.key, &release.version, &bytes)?;
        Ok(bytes)
    }
}

fn client_builder() -> reqwest::ClientBuilder {
    // Separate from the authenticated REST proxy. No cookies, credentials, or redirects.
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        // Offers can sit in a dialog for minutes. The CDN may have closed a
        // metadata connection by the time the user clicks Install or retries.
        .pool_max_idle_per_host(0)
        .connect_timeout(Duration::from_secs(8))
        .user_agent(concat!("AtriumDesktop/", env!("CARGO_PKG_VERSION")))
}

async fn get(client: &Client, url: &Url, limit: u64, timeout: Duration) -> Result<Vec<u8>, Reject> {
    let mut response = client
        .get(url.clone())
        .timeout(timeout)
        .send()
        .await
        .map_err(|_| Reject::Network)?;
    if response.status().is_redirection() || response.url() != url {
        return Err(Reject::InsecureEndpoint);
    }
    if response.status() != StatusCode::OK {
        return Err(Reject::Network);
    }
    if response.content_length().is_some_and(|len| len > limit) {
        return Err(Reject::HashMismatch);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Reject::Network)? {
        if bytes.len().saturating_add(chunk.len()) as u64 > limit {
            return Err(Reject::HashMismatch);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn installer_url(
    manifest: &ChannelManifest,
    channel: UpdateChannel,
    base: &Url,
    target: DesktopTarget,
) -> Result<Url, Reject> {
    if manifest.channel != channel {
        return Err(Reject::ChannelNotAllowed);
    }
    let version = Version::parse(&manifest.version).map_err(|_| Reject::ManifestInvalid)?;
    if channel == UpdateChannel::Stable && !version.pre.is_empty() {
        return Err(Reject::ChannelNotAllowed);
    }
    let platform = manifest
        .platforms
        .get(target.key())
        .ok_or(Reject::UnknownPlatform)?;
    if manifest.platforms.len() != 1 || !(1..=MAX_INSTALLER_BYTES).contains(&platform.size_bytes) {
        return Err(Reject::ManifestInvalid);
    }
    let filename = target.filename(&version.to_string()).replace('+', "%2B");
    let allowed = base.join(&filename).map_err(|_| Reject::InsecureEndpoint)?;
    if platform.url != allowed.as_str() {
        return Err(Reject::InsecureEndpoint);
    }
    Ok(allowed)
}

// Unlike the installed client, offline inspection has no compiled artifact
// origin. Still require the same target, channel, version and canonical path.
pub(super) fn check_linux_url(manifest: &ChannelManifest) -> Result<(), Reject> {
    let target = DesktopTarget::LinuxElf;
    let platform = manifest
        .platforms
        .get(target.key())
        .ok_or(Reject::UnknownPlatform)?;
    let directory = parse_https_url(&platform.url)
        .and_then(|url| url.join(".").ok())
        .ok_or(Reject::InsecureEndpoint)?;
    let base = channel_url(directory.as_str(), manifest.channel, "", target)?;
    installer_url(manifest, manifest.channel, &base, target)?;
    Ok(())
}

fn authenticate(
    json: &[u8],
    signature: &[u8],
    channel: UpdateChannel,
    base: &Url,
    key: &str,
    target: DesktopTarget,
) -> Result<ChannelManifest, Reject> {
    if json.len() as u64 > MAX_MANIFEST_BYTES || signature.len() as u64 > MAX_SIGNATURE_BYTES {
        return Err(Reject::ManifestInvalid);
    }
    let signature = std::str::from_utf8(signature).map_err(|_| Reject::SignatureInvalid)?;
    let manifest: ChannelManifest =
        serde_json::from_slice(json).map_err(|_| Reject::ManifestInvalid)?;
    verify_minisign_signature(key, signature, json, Some(&manifest.version))?;
    if manifest.schema_version != CHANNEL_MANIFEST_SCHEMA_VERSION
        || manifest.notes.chars().count() > MAX_MANIFEST_NOTES_LEN
        || manifest.pub_date.is_empty()
        || manifest.pub_date.len() > 64
    {
        return Err(Reject::ManifestInvalid);
    }
    if !full_release_commit(&manifest.commit) {
        return Err(Reject::CommitMismatch);
    }
    let url = installer_url(&manifest, channel, base, target)?;
    let platform = &manifest.platforms[target.key()];
    if normalize_sha256(&platform.sha256).as_deref() != Some(&platform.sha256) {
        return Err(Reject::InvalidHash);
    }
    let (_, comment) = decode_minisign_signature(&platform.signature)?;
    if !signed_version_matches(&comment, &manifest.version) {
        return Err(Reject::SignatureInvalid);
    }
    // The pinned Tauri plugin must interpret the exact same version, platform and URL.
    let remote: RemoteRelease =
        serde_json::from_slice(json).map_err(|_| Reject::ManifestInvalid)?;
    if remote.version.to_string() != manifest.version
        || remote.download_url(target.key()).ok() != Some(&url)
        || remote.signature(target.key()).ok() != Some(&platform.signature)
    {
        return Err(Reject::ManifestInvalid);
    }
    Ok(manifest)
}

/// Verify staged bytes against the release job's independent version and full Git SHA.
/// This offline check never downloads, launches or installs the artifact.
pub fn verify_staged_release(
    directory: &std::path::Path,
    channel: UpdateChannel,
    expected_version: &str,
    expected_commit: &str,
    artifact_base: &str,
    public_key: &str,
    target: DesktopTarget,
) -> Result<(), Reject> {
    let read =
        |file: &str| std::fs::read(directory.join(file)).map_err(|_| Reject::ManifestInvalid);
    let manifest = authenticate(
        &read("latest.json")?,
        &read("latest.json.sig")?,
        channel,
        &channel_url(artifact_base, channel, "", target)?,
        public_key,
        target,
    )?;
    if manifest.version != expected_version {
        return Err(Reject::VersionMismatch);
    }
    if manifest.commit != expected_commit {
        return Err(Reject::CommitMismatch);
    }
    let platform = &manifest.platforms[target.key()];
    let file = target.filename(expected_version);
    let detached = read(&format!("{file}.sig"))?;
    if std::str::from_utf8(&detached).map(str::trim).ok() != Some(&platform.signature) {
        return Err(Reject::SignatureInvalid);
    }
    let bytes = read(&file)?;
    verify_payload(platform, public_key, expected_version, &bytes)?;
    target.check_format(&bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests;
