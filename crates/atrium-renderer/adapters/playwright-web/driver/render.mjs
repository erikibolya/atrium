// Dependency-free Node 24 driver for the first-party `playwright-web` renderer adapter.
//
// The Rust adapter binary (`atrium-renderer-playwright-web`) validates the protocol/config and
// embeds this script into the isolated workspace at runtime. It is an internal helper, not a
// standalone protocol adapter: it reads one JSON job on stdin, performs the declared source
// build (if any), serves the built site on 127.0.0.1, drives headless Chrome/Chromium/Edge over
// the DevTools Protocol (Node 24 built-in WebSocket/fetch), writes raw artifacts under `out/`
// and emits NDJSON progress/log lines plus one internal `driver_result` or `error` message.
// Final sanitization, hashing, manifest validation and artifact caps are enforced by the Rust
// adapter using the shared P4-02 sanitizer; this script never emits scripts or stale CSS.

import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import http from 'node:http';
import path from 'node:path';

const MAX_LINE_BYTES = 4 * 1024 * 1024;
const MAX_CAPTURE_BYTES = 64 * 1024;
const MAX_WARNINGS = 100;
const MAX_WARNING_CHARS = 500;
const BUILD_DEFAULT_TIMEOUT_MS = 60_000;
const BROWSER_START_TIMEOUT_MS = 15_000;
const NAVIGATION_TIMEOUT_MS = 20_000;
const POLL_INTERVAL_MS = 25;

const CODE_CLASS = {
  toolchain_missing: 'infrastructure',
  toolchain_mismatch: 'infrastructure',
  sandbox_unavailable: 'infrastructure',
  sandbox_start_failed: 'infrastructure',
  sandbox_limit_exceeded: 'infrastructure',
  timeout: 'infrastructure',
  oom: 'infrastructure',
  output_limit: 'infrastructure',
  renderer_crash: 'infrastructure',
  protocol_error: 'infrastructure',
  manifest_invalid: 'infrastructure',
  artifact_io_failed: 'infrastructure',
  hash_mismatch: 'infrastructure',
  build_failed: 'task',
  config_invalid: 'task',
  validation_failed: 'task',
  renderer_stale_build: 'infrastructure',
};

class AdapterError extends Error {
  constructor(code, message, details = {}, retryable = false) {
    super(message);
    this.code = code;
    this.adapterMessage = message;
    this.details = details;
    this.retryable = retryable;
  }
}

const programStart = Date.now();

function emit(message) {
  try {
    fs.writeSync(1, `${JSON.stringify(message)}\n`);
  } catch {
    // stdout closed by orchestrator; nothing useful to do.
  }
}

function emitProgress(phase, percent) {
  emit({ type: 'progress', phase, percent });
}

function emitLog(level, message) {
  emit({ type: 'log', level, message: message.slice(0, 500) });
}

function emitError(error) {
  const code = error instanceof AdapterError ? error.code : 'renderer_crash';
  const message =
    error instanceof AdapterError ? error.adapterMessage : 'playwright-web adapter failed.';
  const details = error instanceof AdapterError ? error.details : {};
  emit({
    type: 'error',
    error: {
      code,
      classification: CODE_CLASS[code] || 'infrastructure',
      retryable: error instanceof AdapterError ? error.retryable : false,
      message: message.slice(0, 2000),
      details: details || {},
    },
  });
}

function remainingMs(defaultMs) {
  const wall = Number(request.limits.wall_timeout_ms || 180000);
  const left = programStart + wall - 500 - Date.now();
  if (left <= 0) {
    throw new AdapterError('timeout', 'Render exceeded the request wall-clock timeout.');
  }
  return Math.max(1, Math.min(defaultMs, left));
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function killChildTree(child) {
  if (!child || child.exitCode !== null) {
    return;
  }
  try {
    if (process.platform === 'win32') {
      const systemRoot = process.env.SystemRoot || process.env.SYSTEMROOT || 'C:\\Windows';
      const taskkill = path.join(systemRoot, 'System32', 'taskkill.exe');
      const result = spawnSync(taskkill, ['/PID', String(child.pid), '/T', '/F'], {
        stdio: 'ignore',
        windowsHide: true,
      });
      if (result.error || result.status !== 0) {
        try {
          child.kill('SIGKILL');
        } catch {
          // already gone
        }
      }
    } else {
      try {
        process.kill(-child.pid, 'SIGKILL');
      } catch {
        try {
          child.kill('SIGKILL');
        } catch {
          // already gone
        }
      }
    }
  } catch {
    try {
      child.kill('SIGKILL');
    } catch {
      // already gone
    }
  }
}

function boundedCollector(stream, cap = MAX_CAPTURE_BYTES) {
  let bytes = 0;
  const chunks = [];
  stream.on('data', (chunk) => {
    if (bytes >= cap) return;
    const remaining = cap - bytes;
    const piece = chunk.length > remaining ? chunk.subarray(0, remaining) : chunk;
    chunks.push(piece);
    bytes += piece.length;
  });
  stream.on('error', () => {});
  return () => Buffer.concat(chunks).toString('utf8');
}

function runProcess(program, args, options, timeoutMs, label) {
  return new Promise((resolve, reject) => {
    let child;
    try {
      child = spawn(program, args, {
        cwd: options.cwd,
        env: options.env || process.env,
        detached: process.platform !== 'win32',
        stdio: ['ignore', 'pipe', 'pipe'],
        windowsHide: true,
      });
    } catch {
      reject(new AdapterError('renderer_crash', `${label} could not be started.`));
      return;
    }
    const outText = boundedCollector(child.stdout);
    const errText = boundedCollector(child.stderr);
    let timedOut = false;
    let spawnFailed = false;
    const timer = setTimeout(() => {
      timedOut = true;
      killChildTree(child);
    }, Math.max(1, timeoutMs));
    child.on('error', () => {
      spawnFailed = true;
      clearTimeout(timer);
      reject(new AdapterError('renderer_crash', `${label} could not be started.`));
    });
    child.on('close', (code, signal) => {
      clearTimeout(timer);
      if (spawnFailed) return;
      if (timedOut) {
        reject(new AdapterError('timeout', `${label} exceeded its timeout.`));
        return;
      }
      resolve({ code, signal, stdout: outText(), stderr: errText() });
    });
  });
}

function validateRelativePosix(value, label) {
  if (
    typeof value !== 'string' ||
    value.length === 0 ||
    value.length > 512 ||
    value.includes('\\') ||
    value.includes('\0') ||
    value.startsWith('/') ||
    value.split('/').some((segment) => segment === '' || segment === '.' || segment === '..')
  ) {
    throw new AdapterError('config_invalid', `${label} must be a safe relative POSIX path.`);
  }
  return value;
}

function isScriptFile(relative) {
  const lower = relative.toLowerCase();
  return ['.js', '.mjs', '.cjs', '.ts'].some((ext) => lower.endsWith(ext));
}

function isExcludedName(name) {
  const lower = name.toLowerCase();
  return (
    lower === '.git' ||
    lower === 'node_modules' ||
    lower === '.env' ||
    lower.startsWith('.env.') ||
    lower.startsWith('.') ||
    lower === 'id_rsa' ||
    lower === 'id_ed25519' ||
    lower.endsWith('.pem') ||
    lower.endsWith('.key') ||
    lower.endsWith('.pfx')
  );
}

function resolveContainedFile(root, relative, label) {
  validateRelativePosix(relative, label);
  let current = root;
  for (const segment of relative.split('/')) {
    current = path.join(current, segment);
    let stat;
    try {
      stat = fs.lstatSync(current);
    } catch {
      throw new AdapterError('validation_failed', `${label} is missing from the source tree.`);
    }
    if (stat.isSymbolicLink()) {
      throw new AdapterError('validation_failed', 'Source tree contains symlink entries.');
    }
  }
  const finalStat = fs.lstatSync(current);
  if (!finalStat.isFile()) {
    throw new AdapterError('validation_failed', `${label} is not a regular file.`);
  }
  return current;
}

function mimeFor(relative) {
  const lower = relative.toLowerCase();
  if (lower.endsWith('.html') || lower.endsWith('.htm')) return 'text/html';
  if (lower.endsWith('.css')) return 'text/css';
  if (lower.endsWith('.js') || lower.endsWith('.mjs')) return 'application/javascript';
  if (lower.endsWith('.json')) return 'application/json';
  if (lower.endsWith('.svg')) return 'image/svg+xml';
  if (lower.endsWith('.png')) return 'image/png';
  if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
  if (lower.endsWith('.webp')) return 'image/webp';
  if (lower.endsWith('.gif')) return 'image/gif';
  if (lower.endsWith('.ico')) return 'image/x-icon';
  if (lower.endsWith('.woff')) return 'font/woff';
  if (lower.endsWith('.woff2')) return 'font/woff2';
  if (lower.endsWith('.ttf')) return 'font/ttf';
  if (lower.endsWith('.otf')) return 'font/otf';
  if (lower.endsWith('.txt')) return 'text/plain';
  if (lower.endsWith('.xml')) return 'application/xml';
  return 'application/octet-stream';
}

function roleFor(relative) {
  const lower = relative.toLowerCase();
  if (lower.endsWith('.html') || lower.endsWith('.htm')) return 'preview_html';
  if (lower.endsWith('.css')) return 'css';
  return 'asset';
}

function copyTree(source, destination, options) {
  const {
    excludeRel = new Set(),
    skipScripts = false,
    maxCount = 5000,
    maxTotalBytes = 64 * 1024 * 1024,
    maxFileBytes = 16 * 1024 * 1024,
  } = options || {};
  let count = 0;
  let totalBytes = 0;
  let skippedScripts = false;
  const walk = (srcDir, dstDir, prefix) => {
    fs.mkdirSync(dstDir, { recursive: true });
    const entries = fs.readdirSync(srcDir, { withFileTypes: true });
    entries.sort((left, right) => left.name.localeCompare(right.name));
    for (const entry of entries) {
      const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
      if (isExcludedName(entry.name)) continue;
      if (excludeRel.has(rel)) continue;
      const srcPath = path.join(srcDir, entry.name);
      const dstPath = path.join(dstDir, entry.name);
      const stat = fs.lstatSync(srcPath);
      if (stat.isSymbolicLink()) {
        throw new AdapterError('validation_failed', 'Source tree contains symlink entries.');
      }
      if (stat.isDirectory()) {
        if (excludeRel.has(`${rel}/`)) continue;
        walk(srcPath, dstPath, rel);
        continue;
      }
      if (!stat.isFile()) {
        throw new AdapterError('validation_failed', 'Source tree contains a non-regular file.');
      }
      if (skipScripts && isScriptFile(rel)) {
        skippedScripts = true;
        continue;
      }
      if (stat.size > maxFileBytes) {
        throw new AdapterError('artifact_io_failed', 'A preview file exceeds the artifact byte cap.');
      }
      count += 1;
      totalBytes += stat.size;
      if (count > maxCount || totalBytes > maxTotalBytes) {
        throw new AdapterError('artifact_io_failed', 'Render output exceeds configured artifact limits.');
      }
      const bytes = fs.readFileSync(srcPath);
      fs.mkdirSync(path.dirname(dstPath), { recursive: true });
      fs.writeFileSync(dstPath, bytes);
    }
  };
  walk(source, destination, '');
  return { skippedScripts };
}

function ensureInside(root, candidate, message) {
  const resolvedRoot = path.resolve(root);
  const resolved = path.resolve(candidate);
  if (resolved !== resolvedRoot && !resolved.startsWith(resolvedRoot + path.sep)) {
    throw new AdapterError('artifact_io_failed', message);
  }
  return resolved;
}

function safeMkdir(root, relative) {
  let current = root;
  for (const segment of relative.split('/')) {
    if (!segment) continue;
    current = path.join(current, segment);
    ensureInside(root, current, 'Output directory escaped its root.');
    try {
      const stat = fs.lstatSync(current);
      if (stat.isSymbolicLink() || !stat.isDirectory()) {
        throw new AdapterError('artifact_io_failed', 'Output directory contains an unsafe entry.');
      }
    } catch (error) {
      if (error instanceof AdapterError) throw error;
      fs.mkdirSync(current);
    }
  }
  return current;
}

function writeOutputFile(root, relative, bytes) {
  validateRelativePosix(relative, 'Artifact path');
  const target = ensureInside(root, path.join(root, ...relative.split('/')), 'Artifact path escaped the output directory.');
  safeMkdir(root, relative.split('/').slice(0, -1).join('/'));
  try {
    const stat = fs.lstatSync(target);
    if (stat.isSymbolicLink() || !stat.isFile()) {
      throw new AdapterError('artifact_io_failed', 'Output path is not a regular file.');
    }
  } catch (error) {
    if (error instanceof AdapterError) throw error;
  }
  fs.writeFileSync(target, bytes);
}

function pngDimensions(buffer) {
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  if (buffer.length < 24 || !buffer.subarray(0, 8).equals(signature)) return null;
  if (buffer.toString('ascii', 12, 16) !== 'IHDR') return null;
  return { width: buffer.readUInt32BE(16), height: buffer.readUInt32BE(20) };
}

let request;
let job;
let config;
let server;
let browserProcess;
let cdp;
let serverPort = 0;
let browserPort = 0;

function normalizeBasePath(value) {
  const raw = value || '/';
  if (!raw.startsWith('/') || !raw.endsWith('/') || raw.includes('..') || raw.includes('\\')) {
    throw new AdapterError('config_invalid', 'base_path must start and end with "/".');
  }
  if (!/^\/[A-Za-z0-9._\/-]*$/.test(raw) || raw.includes('//')) {
    throw new AdapterError('config_invalid', 'base_path contains unsupported characters.');
  }
  return raw;
}

function joinUrl(basePath, route) {
  const cleanRoute = route || '/';
  const trimmed = cleanRoute.replace(/^\/+/, '');
  if (basePath === '/') return `/${trimmed}`;
  return `${basePath}${trimmed}`;
}

function startServer(serveDir, basePath, entry, configuredPort) {
  const realRoot = fs.realpathSync(serveDir);
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      try {
        if (req.method !== 'GET' && req.method !== 'HEAD') {
          res.writeHead(405, { 'Content-Type': 'text/plain' });
          res.end('Method Not Allowed');
          return;
        }
        let pathname;
        try {
          pathname = decodeURIComponent(new URL(req.url || '/', 'http://127.0.0.1').pathname);
        } catch {
          res.writeHead(400, { 'Content-Type': 'text/plain' });
          res.end('Bad Request');
          return;
        }
        if (pathname.includes('\0') || pathname.includes('\\')) {
          res.writeHead(400, { 'Content-Type': 'text/plain' });
          res.end('Bad Request');
          return;
        }
        if (basePath !== '/') {
          if (!pathname.startsWith(basePath)) {
            res.writeHead(404, { 'Content-Type': 'text/plain' });
            res.end('Not Found');
            return;
          }
          pathname = `/${pathname.slice(basePath.length)}`;
        }
        const rawSegments = pathname.split('/').filter((segment) => segment.length > 0);
        if (rawSegments.some((segment) => segment === '.' || segment === '..')) {
          res.writeHead(400, { 'Content-Type': 'text/plain' });
          res.end('Bad Request');
          return;
        }
        const rel = rawSegments.join('/');
        const candidates = [];
        if (rel === '') {
          candidates.push(entry);
        } else {
          if (pathname.endsWith('/')) {
            candidates.push(`${rel}/index.html`);
          } else {
            candidates.push(rel, `${rel}.html`, `${rel}/index.html`);
          }
        }
        let filePath = null;
        for (const candidate of candidates) {
          const resolved = path.resolve(realRoot, ...candidate.split('/'));
          if (resolved !== realRoot && !resolved.startsWith(realRoot + path.sep)) continue;
          try {
            let current = realRoot;
            let unsafe = false;
            for (const segment of candidate.split('/')) {
              current = path.join(current, segment);
              const st = fs.lstatSync(current);
              if (st.isSymbolicLink()) {
                unsafe = true;
                break;
              }
            }
            if (unsafe) continue;
            const real = fs.realpathSync(current);
            if (real !== realRoot && !real.startsWith(realRoot + path.sep)) continue;
            if (fs.statSync(real).isFile()) {
              filePath = real;
              break;
            }
          } catch {
            // try next candidate
          }
        }
        if (!filePath) {
          res.writeHead(404, { 'Content-Type': 'text/plain', 'X-Content-Type-Options': 'nosniff' });
          res.end('Not Found');
          return;
        }
        const bytes = fs.readFileSync(filePath);
        res.writeHead(200, {
          'Content-Type': mimeFor(filePath),
          'Content-Length': String(bytes.length),
          'Cache-Control': 'no-store',
          'X-Content-Type-Options': 'nosniff',
        });
        if (req.method === 'HEAD') res.end();
        else res.end(bytes);
      } catch {
        res.writeHead(500, { 'Content-Type': 'text/plain' });
        res.end('Internal Server Error');
      }
    });
    server.on('error', () => {
      reject(new AdapterError('renderer_crash', 'Local preview server failed to start.'));
    });
    const port = configuredPort && configuredPort > 0 ? configuredPort : 0;
    server.listen(port, '127.0.0.1', () => {
      const address = server.address();
      if (!address || typeof address === 'string') {
        server.close();
        reject(new AdapterError('renderer_crash', 'Local preview server failed to bind loopback.'));
        return;
      }
      serverPort = address.port;
      resolve({ server, port: address.port, realRoot });
    });
  });
}

function closeServer() {
  if (!server) return;
  try {
    if (typeof server.closeAllConnections === 'function') server.closeAllConnections();
    server.close();
  } catch {
    // already closed
  }
  server = null;
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener('message', (event) => {
      let message;
      try {
        const raw = typeof event.data === 'string' ? event.data : Buffer.from(event.data).toString('utf8');
        message = JSON.parse(raw);
      } catch {
        return;
      }
      if (typeof message.id === 'number') {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.error) {
          pending.reject(new AdapterError('renderer_crash', `Browser command ${pending.method} failed.`));
        } else {
          pending.resolve(message.result || {});
        }
        return;
      }
      if (message.method) {
        const handlers = this.listeners.get(message.method);
        if (handlers) {
          for (const handler of handlers) {
            try {
              handler(message.params || {});
            } catch {
              // listener failures are handled by waiting promises/timeouts
            }
          }
        }
      }
    });
    ws.addEventListener('close', () => {
      for (const pending of this.pending.values()) {
        pending.reject(new AdapterError('renderer_crash', 'Browser connection closed unexpectedly.'));
      }
      this.pending.clear();
    });
    ws.addEventListener('error', () => {
      for (const pending of this.pending.values()) {
        pending.reject(new AdapterError('renderer_crash', 'Browser connection failed.'));
      }
      this.pending.clear();
    });
  }

  send(method, params = {}, timeoutMs = 10_000) {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) {
          reject(new AdapterError('renderer_crash', `Browser command ${method} timed out.`));
        }
      }, Math.max(1, timeoutMs));
      const wrappedResolve = (value) => {
        clearTimeout(timer);
        resolve(value);
      };
      const wrappedReject = (error) => {
        clearTimeout(timer);
        reject(error);
      };
      this.pending.set(id, { resolve: wrappedResolve, reject: wrappedReject, method });
      try {
        this.ws.send(JSON.stringify({ id, method, params }));
      } catch {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(new AdapterError('renderer_crash', `Browser command ${method} could not be sent.`));
      }
    });
  }

  on(method, handler) {
    let handlers = this.listeners.get(method);
    if (!handlers) {
      handlers = [];
      this.listeners.set(method, handlers);
    }
    handlers.push(handler);
  }

  once(method, timeoutMs) {
    return new Promise((resolve, reject) => {
      let settled = false;
      const timer = setTimeout(() => {
        if (!settled) {
          settled = true;
          reject(new AdapterError('timeout', `Timed out waiting for browser event ${method}.`));
        }
      }, Math.max(1, timeoutMs));
      this.on(method, (params) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolve(params);
      });
    });
  }
}

async function fetchJson(url, options) {
  const response = await fetch(url, options);
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}`);
  }
  return response.json();
}

async function launchBrowser(browserPath) {
  const profileDir = path.join(workRoot, 'chrome-profile');
  fs.mkdirSync(profileDir, { recursive: true });
  const args = [
    '--headless=new',
    '--disable-gpu',
    '--disable-background-networking',
    '--disable-background-timer-throttling',
    '--disable-breakpad',
    '--disable-client-side-phishing-detection',
    '--disable-component-update',
    '--disable-crash-reporter',
    '--disable-default-apps',
    '--disable-dev-shm-usage',
    '--disable-domain-reliability',
    '--disable-extensions',
    '--disable-features=Translate,MediaRouter,OptimizationHints,InterestFeedContentSuggestions,AutofillServerCommunication',
    '--disable-sync',
    '--metrics-recording-only',
    '--mute-audio',
    '--no-default-browser-check',
    '--no-first-run',
    '--no-sandbox',
    '--hide-scrollbars',
    '--force-color-profile=srgb',
    '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1',
    '--remote-debugging-address=127.0.0.1',
    '--remote-debugging-port=0',
    `--user-data-dir=${profileDir}`,
    'about:blank',
  ];
  let child;
  try {
    child = spawn(browserPath, args, {
      detached: process.platform !== 'win32',
      stdio: ['ignore', 'ignore', 'pipe'],
      windowsHide: true,
    });
  } catch {
    throw new AdapterError('toolchain_missing', 'Headless browser could not be started.');
  }
  browserProcess = child;
  let stderrText = '';
  let exited = false;
  child.stderr.on('data', (chunk) => {
    if (stderrText.length < MAX_CAPTURE_BYTES) {
      stderrText += chunk.toString('utf8').slice(0, MAX_CAPTURE_BYTES - stderrText.length);
    }
  });
  child.on('error', () => {
    exited = true;
  });
  child.on('exit', () => {
    exited = true;
  });
  const devToolsFile = path.join(profileDir, 'DevToolsActivePort');
  const deadline = Date.now() + remainingMs(BROWSER_START_TIMEOUT_MS);
  let port = 0;
  let browserPathSuffix = '';
  while (Date.now() < deadline) {
    if (exited) {
      throw new AdapterError('renderer_crash', 'Headless browser exited before it was ready.');
    }
    try {
      if (fs.existsSync(devToolsFile)) {
        const lines = fs.readFileSync(devToolsFile, 'utf8').split(/\r?\n/);
        if (lines.length >= 2 && lines[0].trim()) {
          port = Number.parseInt(lines[0].trim(), 10);
          browserPathSuffix = lines[1].trim();
          if (Number.isInteger(port) && port > 0 && browserPathSuffix.startsWith('/devtools/browser/')) {
            break;
          }
        }
      }
    } catch {
      // retry until deadline
    }
    const match = stderrText.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)(\/devtools\/browser\/\S+)/);
    if (match) {
      port = Number.parseInt(match[1], 10);
      browserPathSuffix = match[2];
      break;
    }
    await sleep(POLL_INTERVAL_MS);
  }
  if (!port || !browserPathSuffix) {
    throw new AdapterError('renderer_crash', 'Headless browser did not expose a DevTools endpoint.');
  }
  browserPort = port;
  let versionInfo = {};
  let pageTarget = null;
  const fetchDeadline = Date.now() + remainingMs(5000);
  while (Date.now() < fetchDeadline) {
    try {
      versionInfo = await fetchJson(`http://127.0.0.1:${port}/json/version`);
      const list = await fetchJson(`http://127.0.0.1:${port}/json/list`);
      pageTarget = Array.isArray(list) ? list.find((entry) => entry.type === 'page' && entry.webSocketDebuggerUrl) : null;
      if (pageTarget) break;
      const created = await fetchJson(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' });
      if (created && created.webSocketDebuggerUrl) {
        pageTarget = created;
        break;
      }
    } catch {
      // endpoint may not be ready yet
    }
    await sleep(POLL_INTERVAL_MS);
  }
  if (!pageTarget || !pageTarget.webSocketDebuggerUrl) {
    throw new AdapterError('renderer_crash', 'Headless browser DevTools page target is unavailable.');
  }
  const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new AdapterError('renderer_crash', 'Browser DevTools connection timed out.')), remainingMs(5000));
    ws.addEventListener(
      'open',
      () => {
        clearTimeout(timer);
        resolve();
      },
      { once: true },
    );
    ws.addEventListener(
      'error',
      () => {
        clearTimeout(timer);
        reject(new AdapterError('renderer_crash', 'Browser DevTools connection failed.'));
      },
      { once: true },
    );
  });
  cdp = new CdpClient(ws);
  return { browserVersion: String(versionInfo.Browser || 'unknown'), port };
}

function cleanupBrowser() {
  if (cdp) {
    try {
      cdp.ws.close();
    } catch {
      // ignore
    }
    cdp = null;
  }
  if (browserProcess) {
    killChildTree(browserProcess);
    browserProcess = null;
  }
}

async function buildSite(sourceRoot, outRoot) {
  const profile = config.profile;
  const entry = config.entry || 'index.html';
  const plan = {
    serveDir: sourceRoot,
    sourceBuild: profile !== 'static',
    tailwindFromSource: false,
    tailwindGenerator: null,
  };
  const tailwindCssPath = (siteRoot) => {
    if (!config.tailwind) return null;
    const rel = validateRelativePosix(config.tailwind.output, 'tailwind.output');
    const target = ensureInside(siteRoot, path.join(siteRoot, ...rel.split('/')), 'Tailwind output escaped the build directory.');
    safeMkdir(siteRoot, rel.split('/').slice(0, -1).join('/'));
    return target;
  };
  const runTailwind = async (siteRoot) => {
    if (!config.tailwind) return;
    const outputCss = tailwindCssPath(siteRoot);
    const inputAbs = resolveContainedFile(sourceRoot, config.tailwind.input, 'Tailwind input');
    try {
      fs.rmSync(outputCss, { force: true });
    } catch {
      // fresh target
    }
    const generator = config.tailwind.generator || (config.tailwind.script ? 'script' : 'cli');
    let result;
    if (generator === 'script') {
      const scriptAbs = resolveContainedFile(sourceRoot, config.tailwind.script, 'Tailwind build script');
      const timeout = remainingMs(Number(config.tailwind.timeout_ms || BUILD_DEFAULT_TIMEOUT_MS));
      result = await runProcess(
        process.execPath,
        [scriptAbs, sourceRoot, inputAbs, outputCss],
        { cwd: sourceRoot, env: process.env },
        timeout,
        'Tailwind source build',
      );
    } else {
      if (!job.tailwind_cli) {
        throw new AdapterError('toolchain_missing', 'Tailwind CLI is unavailable in the sandbox PATH.', {
          reason: 'tailwind_cli_missing',
        });
      }
      const timeout = remainingMs(Number(config.tailwind.timeout_ms || BUILD_DEFAULT_TIMEOUT_MS));
      result = await runProcess(
        job.tailwind_cli,
        ['-i', inputAbs, '-o', outputCss, '--minify'],
        { cwd: sourceRoot, env: process.env },
        timeout,
        'Tailwind source build',
      );
    }
    if (result.code !== 0) {
      throw new AdapterError('build_failed', 'Tailwind source build failed.', {
        stage: 'tailwind',
        exit_code: result.code,
      });
    }
    let stat;
    try {
      stat = fs.lstatSync(outputCss);
    } catch {
      throw new AdapterError('build_failed', 'Tailwind source build did not produce the configured output.', {
        stage: 'tailwind',
      });
    }
    if (stat.isSymbolicLink() || !stat.isFile() || stat.size === 0) {
      throw new AdapterError('build_failed', 'Tailwind source build produced an invalid output file.', {
        stage: 'tailwind',
      });
    }
    if (stat.size > Number(request.limits.max_artifact_bytes)) {
      throw new AdapterError('artifact_io_failed', 'Generated CSS exceeds max_artifact_bytes.');
    }
    plan.tailwindFromSource = true;
    plan.tailwindGenerator = generator;
    emitLog('info', 'Tailwind CSS rebuilt from source.');
  };

  if (profile === 'static') {
    resolveContainedFile(sourceRoot, entry, 'entry');
    return plan;
  }

  const buildDir = path.join(workRoot, 'build');
  fs.mkdirSync(buildDir, { recursive: true });

  if (profile === 'tailwind_source') {
    resolveContainedFile(sourceRoot, config.tailwind.input, 'Tailwind input');
    const excluded = new Set([validateRelativePosix(config.tailwind.output, 'tailwind.output')]);
    copyTree(sourceRoot, buildDir, {
      excludeRel: excluded,
      skipScripts: false,
      maxCount: Math.max(64, Math.min(10_000, Number(request.limits.max_artifacts) * 4)),
      maxFileBytes: Number(request.limits.max_artifact_bytes),
      maxTotalBytes: Math.max(Number(request.limits.max_total_artifact_bytes), 16 * 1024 * 1024),
    });
    await runTailwind(buildDir);
    try {
      resolveContainedFile(buildDir, entry, 'entry');
    } catch {
      throw new AdapterError('build_failed', 'Tailwind source build is missing the configured entry HTML.', {
        stage: 'build',
      });
    }
    plan.serveDir = buildDir;
    return plan;
  }

  // node_build profile: declared project build script produces a fresh site directory.
  const buildConfig = config.build || {};
  const scriptAbs = resolveContainedFile(sourceRoot, buildConfig.script, 'build.script');
  const args = Array.isArray(buildConfig.args) ? buildConfig.args : [];
  const buildTimeout = remainingMs(Number(buildConfig.timeout_ms || BUILD_DEFAULT_TIMEOUT_MS));
  emitProgress('build', 20);
  const result = await runProcess(
    process.execPath,
    [scriptAbs, buildDir, ...args],
    { cwd: sourceRoot, env: { ...process.env, ATRIUM_BUILD_OUTPUT: buildDir } },
    buildTimeout,
    'Project build step',
  );
  if (result.code !== 0) {
    throw new AdapterError('build_failed', 'Project build step failed.', {
      stage: 'build',
      exit_code: result.code,
    });
  }
  let buildStat;
  try {
    buildStat = fs.lstatSync(buildDir);
  } catch {
    throw new AdapterError('build_failed', 'Project build did not produce output.', { stage: 'build' });
  }
  if (buildStat.isSymbolicLink() || !buildStat.isDirectory()) {
    throw new AdapterError('build_failed', 'Project build output is not a regular directory.', { stage: 'build' });
  }
  if (config.tailwind) {
    await runTailwind(buildDir);
  }
  try {
    resolveContainedFile(buildDir, entry, 'entry');
  } catch {
    throw new AdapterError('build_failed', 'Build output is missing the configured entry HTML.', {
      stage: 'build',
    });
  }
  plan.serveDir = buildDir;
  return plan;
}

const files = [];
const fileKeys = new Set();
function addOutputFile(relative, role, variantId) {
  validateRelativePosix(relative, 'Artifact path');
  if (!fileKeys.add(relative)) {
    throw new AdapterError('artifact_io_failed', 'Duplicate output path generated.');
  }
  files.push({ path: relative, role, variant_id: variantId || null });
}

function validateOutputPath(relative) {
  return validateRelativePosix(relative, 'Artifact path');
}

async function renderVariant(variant, plan, outRoot) {
  const basePath = normalizeBasePath(config.base_path);
  const route = variant.route || '/';
  const urlPath = joinUrl(basePath, route);
  const url = `http://127.0.0.1:${serverPort}${urlPath}`;
  const entry = config.entry || 'index.html';
  const viewport = variant.viewport;
  const width = Number(viewport.width);
  const height = Number(viewport.height);
  const dsf = Number(viewport.device_scale_factor);
  const variantDir = `variants/${variant.id}`;
  const warnings = [];

  // Copy built/static preview assets and CSS into the variant preview directory (never scripts).
  const copyStats = copyTree(plan.serveDir, path.join(outRoot, variantDir), {
    skipScripts: true,
    maxCount: Math.max(1, Number(request.limits.max_artifacts) - files.length),
    maxFileBytes: Number(request.limits.max_artifact_bytes),
    maxTotalBytes: Number(request.limits.max_total_artifact_bytes),
  });
  if (copyStats.skippedScripts) warnings.push('scripts removed from static preview');
  const copiedFiles = [];
  const collectCopied = (dir, prefix) => {
    const entries = fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name));
    for (const entryItem of entries) {
      const rel = prefix ? `${prefix}/${entryItem.name}` : entryItem.name;
      const full = path.join(dir, entryItem.name);
      if (entryItem.isDirectory()) {
        collectCopied(full, rel);
      } else if (entryItem.isFile()) {
        copiedFiles.push(rel);
      }
    }
  };
  collectCopied(path.join(outRoot, variantDir), '');
  const previewRel = `${variantDir}/${entry}`;
  for (const rel of copiedFiles) {
    if (rel === entry) continue;
    addOutputFile(`${variantDir}/${rel}`, roleFor(rel), variant.id);
  }

  // Theme + viewport emulation.
  let initScriptId = null;
  if (variant.theme) {
    const source = `(() => { const set = () => { if (document.documentElement) document.documentElement.setAttribute('data-theme', ${JSON.stringify(variant.theme)}); }; if (document.documentElement) set(); document.addEventListener('DOMContentLoaded', set, { once: true }); })();`;
    const added = await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source });
    initScriptId = added.identifier || null;
  }
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: dsf,
    mobile: false,
    screenWidth: width,
    screenHeight: height,
  });
  await cdp.send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-color-scheme', value: variant.theme === 'dark' ? 'dark' : 'light' }],
  });

  let mainStatus = 0;
  let blockedRequests = 0;
  const onResponse = (params) => {
    if (params.type === 'Document' && typeof params.response?.url === 'string' && params.response.url.startsWith(`http://127.0.0.1:${serverPort}/`)) {
      mainStatus = Number(params.response.status || 0);
    }
  };
  cdp.on('Network.responseReceived', onResponse);
  const onPaused = (params) => {
    const requestUrl = params.request?.url || '';
    let allow = false;
    try {
      const parsed = new URL(requestUrl);
      if (parsed.protocol === 'http:') {
        allow = parsed.hostname === '127.0.0.1' && Number(parsed.port) === serverPort;
      } else if (parsed.protocol === 'data:' || parsed.protocol === 'blob:' || parsed.protocol === 'about:') {
        allow = true;
      }
    } catch {
      allow = false;
    }
    if (allow) {
      cdp.send('Fetch.continueRequest', { requestId: params.requestId }).catch(() => {});
    } else {
      blockedRequests += 1;
      cdp.send('Fetch.failRequest', { requestId: params.requestId, errorReason: 'BlockedByClient' }).catch(() => {});
    }
  };
  cdp.on('Fetch.requestPaused', onPaused);

  const loadTimeout = remainingMs(NAVIGATION_TIMEOUT_MS);
  const loadPromise = cdp.once('Page.loadEventFired', loadTimeout);
  const navigation = await cdp.send('Page.navigate', { url }, loadTimeout);
  if (navigation.errorText) {
    throw new AdapterError('validation_failed', 'Requested route could not be navigated in the built site.', {
      route,
    });
  }
  await loadPromise;
  if (mainStatus >= 400) {
    throw new AdapterError('validation_failed', 'Requested route is missing from the built site.', {
      route,
    });
  }
  await cdp.send(
    'Runtime.evaluate',
    {
      expression:
        "(async () => { if (document.fonts && document.fonts.ready) { await Promise.race([document.fonts.ready, new Promise(r => setTimeout(r, 1000))]); } await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); return true; })()",
      awaitPromise: true,
      returnByValue: true,
    },
    remainingMs(5000),
  );
  if (blockedRequests > 0) {
    warnings.push('blocked external network requests during render');
  }

  // Serialized DOM snapshot replaces the built entry HTML for the stored preview.
  const domResult = await cdp.send(
    'Runtime.evaluate',
    {
      expression: 'document.documentElement.outerHTML',
      returnByValue: true,
    },
    remainingMs(5000),
  );
  const snapshot = domResult?.result?.value;
  if (typeof snapshot !== 'string' || snapshot.length === 0) {
    throw new AdapterError('renderer_crash', 'Browser did not return a DOM snapshot.');
  }
  const snapshotBytes = Buffer.from(snapshot, 'utf8');
  if (snapshotBytes.length > Number(request.limits.max_artifact_bytes)) {
    throw new AdapterError('artifact_io_failed', 'DOM snapshot exceeds max_artifact_bytes.');
  }
  writeOutputFile(outRoot, previewRel, snapshotBytes);
  addOutputFile(previewRel, 'preview_html', variant.id);

  // Screenshot (PNG) at the requested viewport/DSF.
  const captureParams = { format: 'png', fromSurface: true };
  let expectedWidth = Math.round(width * dsf);
  let expectedHeight = Math.round(height * dsf);
  if (config.screenshot_mode === 'full_page') {
    const metrics = await cdp.send('Page.getLayoutMetrics', {}, remainingMs(5000));
    const content = metrics.cssContentSize || metrics.contentSize;
    if (content && content.width > 0 && content.height > 0) {
      captureParams.captureBeyondViewport = true;
      captureParams.clip = { x: 0, y: 0, width: content.width, height: content.height, scale: 1 };
      expectedWidth = Math.round(content.width * dsf);
      expectedHeight = Math.round(content.height * dsf);
    }
  }
  const shot = await cdp.send('Page.captureScreenshot', captureParams, remainingMs(15_000));
  const shotBytes = Buffer.from(String(shot.data || ''), 'base64');
  const dims = pngDimensions(shotBytes);
  if (!dims || dims.width !== expectedWidth || dims.height !== expectedHeight) {
    throw new AdapterError('renderer_crash', 'Browser returned an invalid screenshot.');
  }
  if (shotBytes.length > Number(request.limits.max_artifact_bytes)) {
    throw new AdapterError('artifact_io_failed', 'Screenshot exceeds max_artifact_bytes.');
  }
  const screenshotRel = `artifacts/${variant.id}.png`;
  writeOutputFile(outRoot, screenshotRel, shotBytes);
  addOutputFile(screenshotRel, 'screenshot', variant.id);

  let pdfRel = null;
  if (config.pdf) {
    const pdf = await cdp.send(
      'Page.printToPDF',
      {
        printBackground: true,
        preferCSSPageSize: false,
        paperWidth: Math.max(2, width / 96),
        paperHeight: Math.max(2, height / 96),
        marginTop: 0,
        marginBottom: 0,
        marginLeft: 0,
        marginRight: 0,
      },
      remainingMs(15_000),
    );
    const pdfBytes = Buffer.from(String(pdf.data || ''), 'base64');
    if (pdfBytes.length < 5 || pdfBytes.subarray(0, 5).toString('ascii') !== '%PDF-') {
      throw new AdapterError('renderer_crash', 'Browser returned an invalid PDF document.');
    }
    if (pdfBytes.length > Number(request.limits.max_artifact_bytes)) {
      throw new AdapterError('artifact_io_failed', 'PDF exceeds max_artifact_bytes.');
    }
    pdfRel = `artifacts/${variant.id}.pdf`;
    writeOutputFile(outRoot, pdfRel, pdfBytes);
    addOutputFile(pdfRel, 'pdf', variant.id);
  }

  if (initScriptId) {
    cdp.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: initScriptId }).catch(() => {});
  }
  return { id: variant.id, preview_path: previewRel, screenshot_path: screenshotRel, warnings };
}

async function main() {
  const line = await readRequestLine();
  job = JSON.parse(line);
  request = job.request;
  if (!request || typeof request !== 'object') {
    throw new AdapterError('protocol_error', 'Renderer request does not match protocol v1.');
  }
  config = job.config || {};
  const cwd = process.cwd();
  const sourceRoot = path.resolve(cwd, 'source', request.project.source_dir || '.');
  const outRoot = path.resolve(cwd, request.output_dir || 'out');
  if (sourceRoot !== path.resolve(cwd, 'source') && !sourceRoot.startsWith(`${path.resolve(cwd, 'source')}${path.sep}`)) {
    throw new AdapterError('config_invalid', 'project.source_dir escapes the source snapshot.');
  }
  if (!fs.existsSync(sourceRoot) || !fs.statSync(sourceRoot).isDirectory()) {
    throw new AdapterError('artifact_io_failed', 'Source snapshot directory is unavailable.');
  }
  if (!outRoot.startsWith(`${path.resolve(cwd)}${path.sep}`)) {
    throw new AdapterError('config_invalid', 'output_dir escapes the render workspace.');
  }
  const tmpRoot = path.resolve(cwd, 'tmp');
  fs.mkdirSync(tmpRoot, { recursive: true });
  workRoot = fs.mkdtempSync(path.join(tmpRoot, 'atrium-playwright-web-'));
  try {
    if (request.action === 'validate') {
      resolveContainedFile(sourceRoot, config.entry || 'index.html', 'entry');
      emit({
        type: 'driver_result',
        result: {
          files: [],
          variants: request.variants.map((variant) => ({
            id: variant.id,
            preview_path: `variants/${variant.id}/${config.entry || 'index.html'}`,
            screenshot_path: null,
          })),
          warnings: [],
          toolchain: { browser_version: 'detected' },
          build: { profile: config.profile, tailwind_from_source: Boolean(config.tailwind), source_build: config.profile !== 'static' },
        },
      });
      return;
    }
    const plan = await buildSite(sourceRoot, outRoot);
    emitProgress('build', 60);
    const { server: startedServer, port } = await startServer(plan.serveDir, normalizeBasePath(config.base_path), config.entry || 'index.html', config.port);
    server = startedServer;
    emitProgress('serve', 70);
    const browserInfo = await launchBrowser(job.browser);
    emitProgress('render', 80);
    await cdp.send('Page.enable', {}, remainingMs(5000));
    await cdp.send('Runtime.enable', {}, remainingMs(5000));
    await cdp.send('Network.enable', {}, remainingMs(5000));
    await cdp.send('Fetch.enable', { patterns: [{ urlPattern: '*', requestStage: 'Request' }] }, remainingMs(5000));

    const variantResults = [];
    const warnings = [];
    for (const variant of request.variants) {
      const result = await renderVariant(variant, plan, outRoot);
      variantResults.push({ id: result.id, preview_path: result.preview_path, screenshot_path: result.screenshot_path });
      for (const warning of result.warnings || []) {
        const bounded = String(warning).slice(0, MAX_WARNING_CHARS);
        if (warnings.length < MAX_WARNINGS && !warnings.includes(bounded)) warnings.push(bounded);
      }
    }
    emitProgress('capture', 95);
    files.sort((a, b) => a.path.localeCompare(b.path));
    emit({
      type: 'driver_result',
      result: {
        files,
        variants: variantResults,
        warnings,
        toolchain: { browser_version: browserInfo.browserVersion },
        build: {
          profile: config.profile,
          tailwind_from_source: Boolean(plan.tailwindFromSource),
          source_build: Boolean(plan.sourceBuild),
          tailwind_generator: plan.tailwindGenerator,
        },
      },
    });
  } finally {
    cleanupBrowser();
    closeServer();
    try {
      if (workRoot && fs.existsSync(workRoot)) {
        fs.rmSync(workRoot, { recursive: true, force: true });
      }
    } catch {
      // best effort scratch cleanup
    }
  }
}

let workRoot = null;

function readRequestLine() {
  return new Promise((resolve, reject) => {
    let buffer = '';
    process.stdin.setEncoding('utf8');
    process.stdin.on('data', (chunk) => {
      buffer += chunk;
      if (Buffer.byteLength(buffer, 'utf8') > MAX_LINE_BYTES) {
        reject(new AdapterError('protocol_error', 'Renderer request line exceeds the protocol cap.'));
      }
    });
    process.stdin.on('end', () => {
      const line = buffer.trim();
      if (!line) {
        reject(new AdapterError('protocol_error', 'Renderer request line is empty.'));
        return;
      }
      resolve(line);
    });
    process.stdin.on('error', () => {
      reject(new AdapterError('protocol_error', 'Failed to read the renderer request line.'));
    });
  });
}

process.stdout.on('error', () => {});

main()
  .then(() => {
    process.exit(0);
  })
  .catch((error) => {
    emitError(error);
    if (process.env.ATRIUM_PW_DEBUG === '1' && error && error.stack) {
      try {
        process.stderr.write(`${String(error.stack).slice(0, 2000)}\n`);
      } catch {
        // ignore
      }
    }
    process.exit(0);
  });
