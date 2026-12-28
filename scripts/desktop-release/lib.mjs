// P6-07 desktop release tooling shared library (Node 24 built-ins only).
// No secrets are ever logged or embedded here. Private signing keys are only ever read from the
// process environment by the Tauri CLI/bundler; this script checks presence, never values.

import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const REPO_ROOT = path.resolve(fileURLToPath(new URL("../..", import.meta.url)));
export const PLATFORM_TARGET = "windows-x86_64-nsis";
export const LINUX_TARGET = "linux-x86_64-elf";

export function artifactName(target, version) {
  if (target === PLATFORM_TARGET) return `Atrium_${version}_x64-setup.exe`;
  if (target === LINUX_TARGET) return `Atrium_${version}_linux-x86_64.bin`;
  throw new Error("unsupported desktop target");
}

function checkTargetPath(url, target, suffix) {
  if (target !== PLATFORM_TARGET && target !== LINUX_TARGET) throw new Error("unsupported desktop target");
  if ((target === LINUX_TARGET) !== url.pathname.endsWith(`/linux-x86_64${suffix}`)) {
    throw new Error("channel path does not match the desktop target");
  }
}
export const CHANNEL_MANIFEST_SCHEMA_VERSION = 1;
export const IDENTIFIER = "dev.erikibolya.atrium";
export const PRODUCT_NAME = "Atrium";
export const REQUIRED_ICONS = [
  "icons/32x32.png",
  "icons/128x128.png",
  "icons/128x128@2x.png",
  "icons/icon.ico",
  "icons/icon.png",
];
export const EXPECTED_PNG_DIMENSIONS = {
  "icons/32x32.png": [32, 32],
  "icons/128x128.png": [128, 128],
  "icons/128x128@2x.png": [256, 256],
  "icons/icon.png": [512, 512],
};
export const WINDOW_LABELS = ["hub", "studio", "capture", "brief"];
export const BUILD_COMMIT_LIMIT = 128;
const BASE64_RE = /^[A-Za-z0-9+/]+={0,2}$/;
const SEMVER_RE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
const COMMIT_RE = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;
const MAX_INSTALLER_BYTES = 128 * 1024 * 1024;
function isSemver(value) {
  const parsed = typeof value === "string" && SEMVER_RE.exec(value);
  if (!parsed || parsed.slice(1, 4).some(v => v.length > 20 || BigInt(v) > 0xffffffffffffffffn)) return false;
  return !parsed[4]?.split(".").some(part => /^0\d+$/.test(part));
}
const PUB_DATE_RE =
  /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})$/;
// Assemble markers at runtime so this scanner source does not flag itself.
const RAW_SECRET_MARKER = ["rsign", "encrypted", "secret", "key"].join(" ");
const RAW_SECRET_COMMENT = ["untrusted comment:", RAW_SECRET_MARKER].join(" ");
const PRIVATE_KEY_MARKERS = [
  RAW_SECRET_MARKER,
  ["BEGIN", "PRIVATE", "KEY"].join(" "),
  ["BEGIN", "OPENSSH", "PRIVATE", "KEY"].join(" "),
  Buffer.from(RAW_SECRET_COMMENT).toString("base64").slice(0, 48),
];

export function readText(file) {
  return fs.readFileSync(file, "utf8");
}

export function readJson(file) {
  return JSON.parse(readText(file));
}

export function writeJson(file, value) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`, "utf8");
}

export function ensureChannel(channel) {
  if (channel !== "dev" && channel !== "stable") {
    throw new Error(`invalid channel "${channel}"; expected dev or stable`);
  }
  return channel;
}

export function isPlaceholderHost(host) {
  const normalized = String(host ?? "").trim().replace(/\.$/, "").toLowerCase();
  return (
    normalized === "example" ||
    normalized === "invalid" ||
    normalized === "test" ||
    normalized.endsWith(".example") ||
    normalized.endsWith(".invalid") ||
    normalized.endsWith(".test")
  );
}

export function validateHttpsUrl(raw, { allowPlaceholder = false, maxLength = 2048 } = {}) {
  if (typeof raw !== "string") throw new Error("URL must be a string");
  const value = raw.trim();
  if (!value || value.length > maxLength || /[\s\u0000-\u001f\u007f]/.test(value)) {
    throw new Error("URL is empty, too long or contains whitespace/control characters");
  }
  let url;
  try {
    url = new URL(value);
  } catch {
    throw new Error("URL could not be parsed");
  }
  if (url.protocol !== "https:") throw new Error("URL must use https");
  if (!url.hostname) throw new Error("URL must include a host");
  if (url.username || url.password) throw new Error("URL must not contain credentials");
  if (url.hash) throw new Error("URL must not contain a fragment");
  if (!allowPlaceholder && isPlaceholderHost(url.hostname)) {
    throw new Error(`URL host "${url.hostname}" is a reserved placeholder domain`);
  }
  return url;
}

export function parseCargoPackageVersion(cargoToml) {
  let inPackage = false;
  for (const rawLine of cargoToml.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith("[")) {
      inPackage = line === "[package]";
      continue;
    }
    if (!inPackage) continue;
    const match = /^version\s*=\s*"([^"]+)"\s*$/.exec(line);
    if (match) return match[1];
  }
  return null;
}

export function versionPaths(root = REPO_ROOT) {
  return {
    packageJson: path.join(root, "apps/desktop/package.json"),
    cargoToml: path.join(root, "apps/desktop/src-tauri/Cargo.toml"),
    tauriConf: path.join(root, "apps/desktop/src-tauri/tauri.conf.json"),
  };
}

export function readVersions(root = REPO_ROOT) {
  const paths = versionPaths(root);
  const packageVersion = readJson(paths.packageJson).version;
  const cargoVersion = parseCargoPackageVersion(readText(paths.cargoToml));
  const tauriVersion = readJson(paths.tauriConf).version;
  return { packageVersion, cargoVersion, tauriVersion };
}

export function assertVersionsConsistent(root = REPO_ROOT) {
  const { packageVersion, cargoVersion, tauriVersion } = readVersions(root);
  const versions = { packageJson: packageVersion, cargoToml: cargoVersion, tauriConf: tauriVersion };
  for (const [name, value] of Object.entries(versions)) {
    if (!isSemver(value)) {
      throw new Error(`${name} version is missing or not semver: ${JSON.stringify(value)}`);
    }
  }
  const unique = new Set(Object.values(versions));
  if (unique.size !== 1) {
    throw new Error(
      `desktop version mismatch across package.json/Cargo.toml/tauri.conf.json: ${JSON.stringify(versions)}`,
    );
  }
  return packageVersion;
}

export function stampVersion(root, nextVersion, { dryRun = false } = {}) {
  if (!isSemver(nextVersion)) {
    throw new Error(`invalid version "${nextVersion}"; expected semver like 0.2.0`);
  }
  const paths = versionPaths(root);
  const packageJson = readJson(paths.packageJson);
  packageJson.version = nextVersion;
  const tauriConf = readJson(paths.tauriConf);
  tauriConf.version = nextVersion;
  const cargoLines = readText(paths.cargoToml).split(/\r?\n/);
  let inPackage = false;
  let cargoUpdated = false;
  const nextCargoLines = cargoLines.map((line) => {
    const trimmed = line.trim();
    if (trimmed.startsWith("[")) {
      inPackage = trimmed === "[package]";
      return line;
    }
    if (inPackage && /^version\s*=\s*"/.test(trimmed) && !cargoUpdated) {
      cargoUpdated = true;
      return `version = "${nextVersion}"`;
    }
    return line;
  });
  if (!cargoUpdated) throw new Error("could not locate [package] version in Cargo.toml");

  if (!dryRun) {
    fs.writeFileSync(paths.packageJson, `${JSON.stringify(packageJson, null, 2)}\n`, "utf8");
    fs.writeFileSync(paths.cargoToml, `${nextCargoLines.join("\n")}\n`, "utf8");
    fs.writeFileSync(paths.tauriConf, `${JSON.stringify(tauriConf, null, 2)}\n`, "utf8");
    const lockPath = path.join(root, "apps/desktop/package-lock.json");
    if (fs.existsSync(lockPath)) {
      const lock = readJson(lockPath);
      lock.version = nextVersion;
      if (lock.packages && lock.packages[""]) lock.packages[""].version = nextVersion;
      fs.writeFileSync(lockPath, `${JSON.stringify(lock, null, 2)}\n`, "utf8");
    }
  }
  return {
    version: nextVersion,
    dryRun,
    files: [
      "apps/desktop/package.json",
      "apps/desktop/src-tauri/Cargo.toml",
      "apps/desktop/src-tauri/tauri.conf.json",
      "apps/desktop/package-lock.json (if present)",
    ],
  };
}

export function loadChannelTemplates(root = REPO_ROOT) {
  const file = path.join(root, "scripts/desktop-release/channels.json");
  const raw = readJson(file);
  if (raw.schema_version !== 1) throw new Error("channels.json schema_version must be 1");
  if (raw.platform !== PLATFORM_TARGET) {
    throw new Error(`channels.json platform must be ${PLATFORM_TARGET}`);
  }
  const channels = raw.channels;
  if (!channels || typeof channels !== "object") throw new Error("channels.json missing channels");
  const keys = Object.keys(channels).sort();
  if (keys.join(",") !== "dev,stable") throw new Error("channels.json must define exactly dev and stable");
  const result = { schema_version: 1, platform: PLATFORM_TARGET, channels: {} };
  const endpoints = new Set();
  const bases = new Set();
  for (const channel of ["dev", "stable"]) {
    const entry = channels[channel];
    if (!entry || typeof entry !== "object") throw new Error(`channel ${channel} is missing`);
    const url = validateHttpsUrl(entry.endpoint, { allowPlaceholder: true });
    const base = validateHttpsUrl(entry.artifact_base_url, { allowPlaceholder: true });
    if (!isPlaceholderHost(url.hostname) || !isPlaceholderHost(base.hostname)) {
      throw new Error(
        `channels.json templates must stay placeholder domains; real endpoints are env-configured at release build time`,
      );
    }
    if (!url.pathname.endsWith(`/${channel}/latest.json`)) {
      throw new Error(`channel ${channel} template endpoint must end with /${channel}/latest.json`);
    }
    if (!base.pathname.endsWith(`/${channel}/`)) {
      throw new Error(`channel ${channel} template artifact_base_url must end with /${channel}/`);
    }
    const other = channel === "dev" ? "stable" : "dev";
    if (url.pathname.includes(`/${other}/`) || base.pathname.includes(`/${other}/`)) {
      throw new Error(`channel ${channel} template must not reference ${other} artifacts`);
    }
    if (endpoints.has(entry.endpoint) || bases.has(entry.artifact_base_url)) {
      throw new Error("dev and stable channel endpoints/artifact URLs must be distinct");
    }
    endpoints.add(entry.endpoint);
    bases.add(entry.artifact_base_url);
    result.channels[channel] = {
      endpoint: entry.endpoint,
      artifact_base_url: entry.artifact_base_url,
    };
  }
  return result;
}

export function resolveChannelConfig(root, channel, env = {}, target = PLATFORM_TARGET) {
  ensureChannel(channel);
  const templates = loadChannelTemplates(root);
  const upper = channel.toUpperCase();
  const endpointEnv = `ATRIUM_UPDATER_${upper}_ENDPOINT`;
  const baseEnv = `ATRIUM_UPDATER_${upper}_ARTIFACT_BASE_URL`;
  const endpointRaw = String(env[endpointEnv] ?? "").trim() || templates.channels[channel].endpoint;
  const baseRaw =
    String(env[baseEnv] ?? "").trim() || templates.channels[channel].artifact_base_url;
  const errors = [];
  let endpoint = null;
  let artifactBase = null;
  try {
    const url = validateHttpsUrl(endpointRaw);
    if (/[?#%]/.test(url.href)) throw new Error("endpoint must have a plain path without a query or fragment");
    if (!url.pathname.endsWith(`/${channel}/latest.json`)) {
      throw new Error(`endpoint path must end with /${channel}/latest.json`);
    }
    checkTargetPath(url, target, `/${channel}/latest.json`);
    const other = channel === "dev" ? "stable" : "dev";
    if (url.pathname.includes(`/${other}/`)) {
      throw new Error(`endpoint must not reference ${other} channel artifacts`);
    }
    endpoint = url.toString();
  } catch (error) {
    errors.push(`${endpointEnv}: ${error.message}`);
  }
  try {
    const url = validateHttpsUrl(baseRaw);
    if (/[?#%]/.test(url.href)) throw new Error("artifact base URL must have a plain path without a query or fragment");
    if (!url.pathname.endsWith(`/${channel}/`)) {
      throw new Error(`artifact base URL path must end with /${channel}/`);
    }
    checkTargetPath(url, target, `/${channel}/`);
    const other = channel === "dev" ? "stable" : "dev";
    if (url.pathname.includes(`/${other}/`)) {
      throw new Error(`artifact base URL must not reference ${other} channel artifacts`);
    }
    artifactBase = url.toString();
  } catch (error) {
    errors.push(`${baseEnv}: ${error.message}`);
  }
  return {
    channel,
    endpoint,
    artifact_base_url: artifactBase,
    configured: errors.length === 0,
    errors,
  };
}

export function assertChannelConfigured(resolved) {
  if (!resolved.configured) {
    throw new Error(`updater channel ${resolved.channel} is not configured: ${resolved.errors.join("; ")}`);
  }
  return resolved;
}

export function validatePublicKeyBase64(raw) {
  if (typeof raw !== "string") throw new Error("updater public key must be a string");
  const value = raw.trim();
  if (!value || value.length > 4096) throw new Error("updater public key is empty or too long");
  if (!BASE64_RE.test(value) || value.length % 4 !== 0) {
    throw new Error("updater public key must be base64 (contents of the .key.pub file)");
  }
  const decoded = Buffer.from(value, "base64");
  const text = decoded.toString("utf8");
  const lines = text.trim().split(/\r?\n/);
  if (lines.length < 2 || !/^untrusted comment: minisign public key/i.test(lines[0])) {
    throw new Error("updater public key must decode to a minisign public key file");
  }
  if (/placeholder|replace[_ -]?me|changeme|example/i.test(text)) {
    throw new Error("updater public key looks like a placeholder, not a real minisign key");
  }
  const keyLine = lines[1].trim();
  if (!BASE64_RE.test(keyLine)) throw new Error("minisign public key line is not base64");
  const keyBytes = Buffer.from(keyLine, "base64");
  if (keyBytes.length !== 42) throw new Error("minisign public key must decode to 42 bytes");
  const algorithm = keyBytes.subarray(0, 2).toString("latin1");
  if (!["Ed", "ED", "SL"].includes(algorithm)) {
    throw new Error("minisign public key algorithm is not supported");
  }
  if (keyBytes.subarray(10).every((byte) => byte === 0)) {
    throw new Error("minisign public key material is empty");
  }
  return value;
}

export function resolveUpdaterPubkeyOptional(env = {}) {
  const inline = String(env.ATRIUM_UPDATER_PUBKEY ?? "").trim();
  const filePath = String(env.ATRIUM_UPDATER_PUBKEY_FILE ?? "").trim();
  if (inline && filePath) {
    throw new Error("set only one of ATRIUM_UPDATER_PUBKEY or ATRIUM_UPDATER_PUBKEY_FILE");
  }
  if (inline) return validatePublicKeyBase64(inline);
  if (filePath) {
    if (!fs.existsSync(filePath)) throw new Error("ATRIUM_UPDATER_PUBKEY_FILE does not exist");
    return validatePublicKeyBase64(readText(filePath));
  }
  return null;
}

export function resolveUpdaterPubkey(env = {}) {
  const key = resolveUpdaterPubkeyOptional(env);
  if (!key) {
    throw new Error(
      "updater public key is not configured; owner must provision the real minisign public key via ATRIUM_UPDATER_PUBKEY or ATRIUM_UPDATER_PUBKEY_FILE",
    );
  }
  return key;
}

export function validateSignatureBase64(raw, { version } = {}) {
  if (typeof raw !== "string") throw new Error("signature must be a string");
  const value = raw.trim();
  if (!value || value.length < 40 || value.length > 16384) {
    throw new Error("signature is empty or has an invalid length");
  }
  if (!BASE64_RE.test(value) || value.length % 4 !== 0) {
    throw new Error("signature must be base64 `.sig` content");
  }
  const text = Buffer.from(value, "base64").toString("utf8");
  const lines = text.trim().split(/\r?\n/);
  if (!lines[0]?.startsWith("untrusted comment: signature from")) {
    throw new Error("signature is not a minisign signature");
  }
  const trustedLine = lines.find((line) => line.startsWith("trusted comment: "));
  if (!trustedLine) throw new Error("signature is missing the trusted comment");
  if (version) {
    const tokens = trustedLine.slice("trusted comment: ".length).split(/\s+/);
    const versions = tokens.filter((token) => token.startsWith("version:"));
    if (versions.length !== 1) throw new Error("signature must contain exactly one signed version");
    const signedVersion = versions[0].slice(8);
    const normalize = (v) => String(v).replace(/^v/, "");
    if (normalize(signedVersion) !== normalize(version)) {
      throw new Error(
        `signature signed version ${signedVersion} does not match manifest version ${version}`,
      );
    }
  }
  return value;
}

export function sha256Bytes(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

export function sha256File(file) {
  return sha256Bytes(fs.readFileSync(file));
}

export function normalizeCommit(value) {
  const commit = String(value ?? "").trim().toLowerCase();
  if (!/^[0-9a-f]{7,64}$/.test(commit) || /^0+$/.test(commit)) {
    throw new Error(`commit must be 7..64 hex characters and not all zeros: ${JSON.stringify(value)}`);
  }
  return commit;
}

export function assertReleaseIdentity(channel, version, commit) {
  ensureChannel(channel);
  if (!isSemver(version)) throw new Error("release version must be semver");
  if (channel === "stable" && SEMVER_RE.exec(version)[4]) {
    throw new Error("stable channel does not accept a prerelease version");
  }
  if (typeof commit !== "string" || !COMMIT_RE.test(commit) || /^0+$/.test(commit)) {
    throw new Error("a full nonzero lowercase Git commit is required");
  }
}

export function commitsMatch(expected, actual) {
  const left = String(expected ?? "").trim().toLowerCase();
  const right = String(actual ?? "").trim().toLowerCase();
  if (!/^[0-9a-f]{7,64}$/.test(left) || !/^[0-9a-f]{7,64}$/.test(right)) return false;
  const [short, long] = left.length <= right.length ? [left, right] : [right, left];
  return long.startsWith(short);
}

export function validateManifestObject(manifest, target = PLATFORM_TARGET) {
  if (target !== PLATFORM_TARGET && target !== LINUX_TARGET) return ["unsupported desktop target"];
  const errors = [];
  if (!manifest || typeof manifest !== "object" || Array.isArray(manifest)) {
    return ["manifest must be a JSON object"];
  }
  const allowed = ["schema_version", "channel", "version", "commit", "pub_date", "notes", "platforms"];
  for (const key of Object.keys(manifest)) {
    if (!allowed.includes(key)) errors.push(`unknown manifest field: ${key}`);
  }
  for (const key of allowed) {
    if (!(key in manifest)) errors.push(`missing manifest field: ${key}`);
  }
  if (manifest.schema_version !== CHANNEL_MANIFEST_SCHEMA_VERSION) {
    errors.push("schema_version must be 1");
  }
  if (manifest.channel !== "dev" && manifest.channel !== "stable") {
    errors.push("channel must be dev or stable");
  }
  try {
    assertReleaseIdentity(manifest.channel, manifest.version, manifest.commit);
  } catch (error) {
    errors.push(error.message);
  }
  if (typeof manifest.pub_date !== "string" || !PUB_DATE_RE.test(manifest.pub_date)) {
    errors.push("pub_date must be an ISO-8601 UTC/offset date-time");
  }
  if (typeof manifest.notes !== "string" || [...manifest.notes].length > 20000) {
    errors.push("notes must be a string with at most 20000 characters");
  }
  if (!manifest.platforms || typeof manifest.platforms !== "object" || Array.isArray(manifest.platforms)) {
    errors.push("platforms must be an object");
  } else {
    const platformKeys = Object.keys(manifest.platforms);
    if (platformKeys.length !== 1 || platformKeys[0] !== target) {
      errors.push(`platforms must contain exactly ${target}`);
    }
    const platform = manifest.platforms[target];
    if (!platform || typeof platform !== "object" || Array.isArray(platform)) {
      errors.push(`platform ${target} entry is missing`);
    } else {
      const platformAllowed = ["url", "signature", "sha256", "size_bytes"];
      for (const key of Object.keys(platform)) {
        if (!platformAllowed.includes(key)) errors.push(`unknown platform field: ${key}`);
      }
      for (const key of platformAllowed) {
        if (!(key in platform)) errors.push(`missing platform field: ${key}`);
      }
      try {
        const url = validateHttpsUrl(platform.url);
        const filename = encodeURIComponent(artifactName(target, manifest.version));
        const suffix = `/${manifest.channel}/${filename}`;
        checkTargetPath(url, target, suffix);
        const other = manifest.channel === "dev" ? "stable" : "dev";
        if (url.href !== platform.url || url.search || !url.pathname.endsWith(suffix) || !url.href.endsWith(suffix) ||
            url.pathname.includes(`/${other}/`) || url.pathname.slice(0, -suffix.length).includes("%")) {
          throw new Error("expected the exact channel and versioned x64 installer path");
        }
        // The built-in Ops static server caps each file at OPS_UI_MAX_ASSET_BYTES.
        if (url.pathname.startsWith("/ops/updates/") && platform.size_bytes > 32 * 1024 * 1024) {
          errors.push("platform size_bytes exceeds the 32 MiB Ops update channel limit");
        }
      } catch (error) {
        errors.push(`platform url: ${error.message}`);
      }
      try {
        validateSignatureBase64(platform.signature, { version: manifest.version });
      } catch (error) {
        errors.push(`platform signature: ${error.message}`);
      }
      if (typeof platform.sha256 !== "string" || !/^[0-9a-f]{64}$/.test(platform.sha256)) {
        errors.push("platform sha256 must be 64 lowercase hex characters");
      }
      if (
        !Number.isSafeInteger(platform.size_bytes) ||
        platform.size_bytes < 1 ||
        platform.size_bytes > MAX_INSTALLER_BYTES
      ) {
        errors.push("platform size_bytes must be a positive integer no greater than 128 MiB");
      }
    }
  }
  return errors;
}

export function assertValidManifest(manifest, target = PLATFORM_TARGET) {
  const errors = validateManifestObject(manifest, target);
  if (errors.length > 0) throw new Error(`invalid channel manifest: ${errors.join("; ")}`);
  return manifest;
}

export function buildChannelManifest({
  target = PLATFORM_TARGET,
  channel,
  version,
  commit,
  pubDate,
  notes = "",
  url,
  signature,
  sha256,
  sizeBytes,
}) {
  ensureChannel(channel);
  const manifest = {
    schema_version: CHANNEL_MANIFEST_SCHEMA_VERSION,
    channel,
    version,
    commit: normalizeCommit(commit),
    pub_date: pubDate ?? new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    notes: String(notes),
    platforms: {
      [target]: {
        url: String(url ?? "").trim(),
        signature: String(signature ?? "").trim(),
        sha256,
        size_bytes: sizeBytes,
      },
    },
  };
  return assertValidManifest(manifest, target);
}

export function verifyChannelManifestObject(
  manifest,
  { channel, expectedVersion, expectedCommit, artifactPath, target = PLATFORM_TARGET } = {},
) {
  assertValidManifest(manifest, target);
  const errors = [];
  if (channel !== undefined && manifest.channel !== ensureChannel(channel)) {
    errors.push(`manifest channel ${manifest.channel} does not match expected ${channel}`);
  }
  if (expectedVersion !== undefined && manifest.version !== expectedVersion) {
    errors.push(`manifest version ${manifest.version} does not match expected ${expectedVersion}`);
  }
  if (expectedCommit === undefined || String(expectedCommit).trim() === "") {
    errors.push("explicit expected commit is required");
  } else if (target === LINUX_TARGET ? expectedCommit !== manifest.commit : !commitsMatch(expectedCommit, manifest.commit)) {
    errors.push(`manifest commit ${manifest.commit} does not match expected ${expectedCommit}`);
  }
  const platform = manifest.platforms[target];
  if (!artifactPath) {
    errors.push("artifact path is required for hash verification");
  } else if (!fs.existsSync(artifactPath)) {
    errors.push("artifact file does not exist");
  } else {
    const bytes = fs.readFileSync(artifactPath);
    if (target === LINUX_TARGET && (path.basename(artifactPath) !== artifactName(target, manifest.version) ||
        bytes.length < 64 || bytes.subarray(0, 7).toString("hex") !== "7f454c46020101" ||
        ![2, 3].includes(bytes.readUInt16LE(16)) || bytes.readUInt16LE(18) !== 62)) {
      errors.push("expected a versioned Linux x86_64 ELF executable");
    }
    if (bytes.length !== platform.size_bytes) {
      errors.push(`artifact size ${bytes.length} does not match manifest ${platform.size_bytes}`);
    }
    const digest = sha256Bytes(bytes);
    if (digest !== platform.sha256) {
      errors.push(`artifact sha256 ${digest} does not match manifest ${platform.sha256}`);
    }
  }
  if (errors.length > 0) throw new Error(`channel manifest verification failed: ${errors.join("; ")}`);
  return manifest;
}

export function buildCommitFromEnvOrGit(root = REPO_ROOT, env = process.env) {
  const injected = String(env.ATRIUM_BUILD_COMMIT ?? "").trim();
  if (injected) {
    if (injected.length > BUILD_COMMIT_LIMIT) throw new Error("ATRIUM_BUILD_COMMIT is too long");
    return normalizeCommit(injected);
  }
  const result = spawnSync("git", ["rev-parse", "HEAD"], {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "ignore"],
  });
  if (result.status === 0) {
    const commit = String(result.stdout ?? "").trim();
    if (COMMIT_RE.test(commit) && !/^0+$/.test(commit)) return commit.toLowerCase();
  }
  return null;
}

export function buildUpdaterOverlay({ baseConf, pubkey, endpoint }) {
  const baseUpdater = baseConf?.plugins?.updater;
  if (!baseUpdater || typeof baseUpdater !== "object") {
    throw new Error("base tauri.conf.json is missing fail-closed plugins.updater");
  }
  return {
    plugins: {
      updater: {
        ...baseUpdater,
        pubkey,
        endpoints: [endpoint],
      },
    },
  };
}

export function validateIconFile(file) {
  if (!fs.existsSync(file)) throw new Error(`missing icon ${file}`);
  const bytes = fs.readFileSync(file);
  if (bytes.length < 24) throw new Error(`icon ${file} is truncated`);
  if (file.endsWith(".png")) {
    const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    if (!bytes.subarray(0, 8).equals(signature)) throw new Error(`icon ${file} is not a PNG`);
    if (bytes.subarray(12, 16).toString("latin1") !== "IHDR") {
      throw new Error(`icon ${file} is missing IHDR`);
    }
    const width = bytes.readUInt32BE(16);
    const height = bytes.readUInt32BE(20);
    if (width < 16 || height < 16 || width > 4096 || height > 4096) {
      throw new Error(`icon ${file} has invalid dimensions ${width}x${height}`);
    }
    return { kind: "png", width, height, size: bytes.length };
  }
  if (file.endsWith(".ico")) {
    if (bytes.readUInt16LE(0) !== 0 || bytes.readUInt16LE(2) !== 1) {
      throw new Error(`icon ${file} is not a valid ICO header`);
    }
    const count = bytes.readUInt16LE(4);
    if (count < 1 || bytes.length < 6 + count * 16) {
      throw new Error(`icon ${file} has no ICO entries`);
    }
    return { kind: "ico", entries: count, size: bytes.length };
  }
  throw new Error(`unsupported icon type ${file}`);
}

function collectFilesRecursive(dir) {
  if (!fs.existsSync(dir)) return [];
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...collectFilesRecursive(full));
    else if (entry.isFile()) out.push(full);
  }
  return out;
}

export function collectRepoChecks(root = REPO_ROOT) {
  const errors = [];
  const info = {};
  const addError = (message) => errors.push(message);
  const tauriDir = path.join(root, "apps/desktop/src-tauri");

  try {
    info.version = assertVersionsConsistent(root);
  } catch (error) {
    addError(error.message);
  }

  let tauriConf = null;
  try {
    tauriConf = readJson(path.join(tauriDir, "tauri.conf.json"));
    if (tauriConf.productName !== PRODUCT_NAME) addError(`productName must be ${PRODUCT_NAME}`);
    if (tauriConf.identifier !== IDENTIFIER) addError(`identifier must be frozen ${IDENTIFIER}`);
    if (tauriConf.app?.withGlobalTauri !== false) addError("app.withGlobalTauri must be false");
    const csp = tauriConf.app?.security?.csp;
    if (typeof csp !== "string" || csp.trim() === "" || csp === "null") {
      addError("app.security.csp must be a strict non-null CSP string");
    } else {
      for (const part of ["default-src 'self'", "script-src 'self'", "connect-src 'self'", "ipc: http://ipc.localhost"]) {
        if (!csp.includes(part)) addError(`CSP missing required directive: ${part}`);
      }
      if (csp.includes("unsafe-eval") || csp.includes("*")) addError("CSP must not allow unsafe-eval or wildcard sources");
    }
    const hub = tauriConf.app?.windows?.find((window) => window.label === "hub");
    if (!hub) addError("tauri.conf.json must keep the hub window declaration");
    if (hub && hub.visible !== false) addError("hub window must stay hidden until theme applied (visible:false)");
    const bundle = tauriConf.bundle;
    if (!bundle || bundle.active !== true) addError("bundle.active must be true");
    if (!Array.isArray(bundle?.targets) || !bundle.targets.includes("nsis")) {
      addError("bundle.targets must include nsis");
    }
    if (bundle?.createUpdaterArtifacts !== true) addError("bundle.createUpdaterArtifacts must be true");
    const windowsConfig = bundle?.windows;
    if (windowsConfig?.webviewInstallMode?.type !== "downloadBootstrapper") {
      addError("bundle.windows.webviewInstallMode type must be downloadBootstrapper");
    }
    if (windowsConfig?.allowDowngrades !== false) addError("bundle.windows.allowDowngrades must be false");
    const nsis = windowsConfig?.nsis;
    if (nsis?.installMode !== "currentUser") addError("NSIS installMode must be currentUser");
    if (!Array.isArray(nsis?.languages) || !nsis.languages.includes("English") || !nsis.languages.includes("Czech")) {
      addError("NSIS languages must include English and Czech");
    }
    if (nsis?.installerIcon !== "icons/icon.ico") addError("NSIS installerIcon must be icons/icon.ico");
    const icons = Array.isArray(bundle?.icon) ? bundle.icon : [];
    for (const required of REQUIRED_ICONS) {
      if (!icons.includes(required)) addError(`bundle.icon missing ${required}`);
    }
    for (const icon of icons) {
      const full = path.join(tauriDir, icon);
      try {
        const parsed = validateIconFile(full);
        const expected = EXPECTED_PNG_DIMENSIONS[icon];
        if (expected && parsed.kind === "png" && (parsed.width !== expected[0] || parsed.height !== expected[1])) {
          addError(
            `icon ${icon} dimensions ${parsed.width}x${parsed.height} must be ${expected[0]}x${expected[1]}`,
          );
        }
      } catch (error) {
        addError(error.message);
      }
    }
    const updater = tauriConf.plugins?.updater;
    if (!updater || typeof updater !== "object") {
      addError("plugins.updater must exist (fail-closed config so the updater plugin initializes)");
    } else {
      if (typeof updater.pubkey !== "string") addError("plugins.updater.pubkey must be a string");
      if (updater.pubkey && updater.pubkey !== "") {
        try {
          validatePublicKeyBase64(updater.pubkey);
        } catch (error) {
          addError(`plugins.updater.pubkey: ${error.message}`);
        }
      }
      if (!Array.isArray(updater.endpoints) || updater.endpoints.length !== 0) {
        addError("base plugins.updater.endpoints must be empty (release overlay configures the channel endpoint)");
      }
      if (updater.dangerousInsecureTransportProtocol !== false) addError("dangerousInsecureTransportProtocol must be false");
      if (updater.dangerousAcceptInvalidCerts !== false) addError("dangerousAcceptInvalidCerts must be false");
      if (updater.dangerousAcceptInvalidHostnames !== false) addError("dangerousAcceptInvalidHostnames must be false");
      if (updater.requireSignedVersion !== true) addError("updater requireSignedVersion must be true");
      if (updater.allowDowngrades !== false) addError("updater allowDowngrades must be false");
      if (updater.windows?.installMode !== "passive") addError("updater Windows installMode must be passive");
    }
  } catch (error) {
    addError(`tauri.conf.json: ${error.message}`);
  }

  for (const label of WINDOW_LABELS) {
    const file = path.join(tauriDir, `capabilities/${label}.json`);
    if (!fs.existsSync(file)) {
      addError(`missing capability file for ${label}`);
      continue;
    }
    try {
      const cap = readJson(file);
      if (!Array.isArray(cap.windows) || cap.windows.length !== 1 || cap.windows[0] !== label) {
        addError(`capability ${label}.json must target only window "${label}"`);
      }
      if (!Array.isArray(cap.permissions) || cap.permissions.length !== 1 || cap.permissions[0] !== "core:default") {
        addError(`capability ${label}.json must keep least-privilege permissions ["core:default"]`);
      }
    } catch (error) {
      addError(`capability ${label}.json: ${error.message}`);
    }
  }

  try {
    const templates = loadChannelTemplates(root);
    info.channels = {
      dev: templates.channels.dev.endpoint,
      stable: templates.channels.stable.endpoint,
    };
  } catch (error) {
    addError(error.message);
  }

  try {
    const schema = readJson(path.join(root, "scripts/desktop-release/channel-manifest.schema.json"));
    if (schema.$schema !== "https://json-schema.org/draft/2020-12/schema") addError("manifest schema must use draft 2020-12");
    if (!Array.isArray(schema.required) || !schema.required.includes("platforms")) {
      addError("manifest schema missing required fields");
    }
  } catch (error) {
    addError(`channel manifest schema: ${error.message}`);
  }

  const secretScanRoots = [
    path.join(root, "scripts/desktop-release"),
    path.join(root, "docs/release"),
    path.join(root, "apps/desktop/src-tauri/tauri.conf.json"),
    path.join(root, ".github/workflows/desktop-release.yml"),
  ];
  for (const target of secretScanRoots) {
    const files = fs.existsSync(target)
      ? fs.statSync(target).isDirectory()
        ? collectFilesRecursive(target)
        : [target]
      : [];
    for (const file of files) {
      if (/\.(key|pem|pfx|p12)$/i.test(file)) {
        addError(`private key-like file must not be committed: ${path.relative(root, file)}`);
        continue;
      }
      let text;
      try {
        text = fs.readFileSync(file, "utf8");
      } catch {
        continue;
      }
      for (const marker of PRIVATE_KEY_MARKERS) {
        if (text.includes(marker)) {
          addError(`private key material marker found in ${path.relative(root, file)}`);
        }
      }
    }
  }

  const workflowFile = path.join(root, ".github/workflows/desktop-release.yml");
  if (!fs.existsSync(workflowFile)) {
    addError("missing .github/workflows/desktop-release.yml");
  } else {
    const workflow = readText(workflowFile);
    if (!workflow.includes("workflow_dispatch")) addError("release workflow must be manual workflow_dispatch");
    if (workflow.includes("pull_request_target")) addError("release workflow must not use pull_request_target");
    if (workflow.includes("git push") || workflow.includes("git tag ")) {
      addError("release workflow must not push branches or create tags");
    }
    const usesLines = workflow.split(/\r?\n/).filter((line) => /^\s*-?\s*uses:/.test(line));
    if (usesLines.length === 0) addError("release workflow has no pinned actions?");
    for (const line of usesLines) {
      if (!/@[0-9a-f]{40}(\s|#|$)/.test(line)) {
        addError(`release workflow action must be pinned to a full commit SHA: ${line.trim()}`);
      }
    }
  }

  info.tauriConfParsed = tauriConf !== null;
  return { errors, info };
}

export function assertRepoChecks(root = REPO_ROOT) {
  const result = collectRepoChecks(root);
  if (result.errors.length > 0) {
    throw new Error(`desktop release configuration check failed:\n- ${result.errors.join("\n- ")}`);
  }
  return result;
}
