// Opt-in: node apps/extension/tests/limits/quota/recording.mjs
// Same private Xvfb, Chromium profile and loopback specimen as tests/browser.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { withBrowser } from "../../browser/chromium.mjs";
import { mediaDigest } from "../../browser/capture.mjs";

execFileSync(process.execPath, ["scripts/build.mjs"], {
  cwd: resolve(import.meta.dirname, "../../.."), stdio: "inherit",
});

const ceiling = 16 * 1024 * 1024;
const sessionKey = "atrium.recording.session.v1";
const stateKey = "atrium.recording.state.v1";
const draftsKey = "atrium.recordings.v1";
const local = (panel, key) => panel.evaluate(async key => (await chrome.storage.local.get(key))[key], key);

async function quota(panel, origin, quotaSize) {
  assert.ok(quotaSize > 0 && quotaSize <= ceiling);
  try {
    await panel.send("Storage.overrideQuotaForOrigin", { origin, quotaSize });
  } catch (cause) {
    throw new Error("STOP: Storage.overrideQuotaForOrigin unavailable", { cause });
  }
  const result = await panel.send("Storage.getUsageAndQuota", { origin });
  assert.ok(result.overrideActive && result.quota === quotaSize,
    `STOP: Chromium did not enforce requested override ${quotaSize}: ${JSON.stringify(result)}`);
  console.log("Quota", result.quota, "usage", result.usage);
}

async function start(panel) {
  await panel.click("#record-start");
  await panel.click("#record-confirm");
  await panel.waitFor(() => !document.querySelector("#record-stop").disabled ||
    document.querySelector("#record-status").dataset.tone === "error");
  assert.equal(await panel.text("#record-state-badge"), "Recording", await panel.text("#record-status"));
}

// Bound both the number of frames and the time spent generating motion.
async function motion(page, textured, batch = 0) {
  await page.evaluate(async ({ textured, batch }) => {
    const ctx = document.querySelector("canvas").getContext("2d");
    const frame = ctx.createImageData(320, 180);
    let seed = 1559 + batch;
    for (let n = 0; n < 20; n++) {
      if (textured) {
        for (let i = 0; i < frame.data.length; i++) {
          seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
          frame.data[i] = i % 4 === 3 ? 255 : seed >>> 24;
        }
        ctx.putImageData(frame, 0, 0);
      } else {
        ctx.fillStyle = `hsl(${n * 17} 80% 50%)`;
        ctx.fillRect(0, 0, 620, 360);
      }
      await new Promise(resolve => setTimeout(resolve, 80));
    }
  }, { textured, batch });
}

async function released(panel) {
  await panel.waitFor(async key => !(await chrome.storage.session.get(key))[key] &&
    !(await chrome.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length &&
    !(await chrome.permissions.contains({ permissions: ["offscreen"] })), sessionKey);
}

async function preview(panel, id) {
  await panel.waitFor(id => {
    const video = document.querySelector("#record-video");
    return document.querySelector("#record-detail").dataset.draftId === id &&
      video.getBoundingClientRect().width > 0 && video.readyState >= 2 &&
      video.videoWidth > 0 && video.src.startsWith(`blob:${location.origin}/`);
  }, id);
}

async function save(page, panel) {
  await start(panel);
  await motion(page, false);
  await panel.click("#record-stop");
  await panel.waitFor(() => ["Ready", "Error"].includes(document.querySelector("#record-state-badge").textContent));
  assert.equal(await panel.text("#record-state-badge"), "Ready", await panel.text("#record-status"));
  assert.equal((await local(panel, stateKey)).error, null);
  await released(panel);
  const drafts = await local(panel, draftsKey);
  await preview(panel, drafts.active_id);
  return drafts;
}

async function inspect(panel, id) {
  const keys = await panel.evaluate(async id => {
    const read = request => new Promise((ok, fail) => {
      request.onsuccess = () => ok(request.result);
      request.onerror = () => fail(request.error);
    });
    const db = await read(indexedDB.open("atrium-capture-media"));
    try {
      const store = db.transaction("recordings").objectStore("recordings");
      return await Promise.all([read(store.getAllKeys()), read(store.get(["revision", id]))]);
    } finally {
      db.close();
    }
  }, id);
  return { keys: keys[0], revision: keys[1], media: await mediaDigest(panel, "atrium-capture-media", "recordings", id) };
}

await withBrowser(async ({ panel, page, context, base, worker }) => {
  const origin = base.slice(0, -1);
  console.log("Chromium", context.browser().version());
  assert.deepEqual(await panel.evaluate(() => {
    const manifest = chrome.runtime.getManifest();
    return [location.origin, manifest.manifest_version, manifest.permissions.includes("unlimitedStorage")];
  }), [origin, 3, false]);
  await quota(panel, origin, 2 * 1024 * 1024);
  const deadline = setTimeout(() => void context.close({ reason: "quota test deadline" }), 60_000);
  try {
    await page.evaluate(() => document.querySelector("canvas").getContext("2d").clearRect(0, 0, 620, 360));
    const first = await save(page, panel);
    const id = first.active_id;
    assert.equal(first.recordings.length, 1);
    assert.equal(first.recordings[0].draft_id, id);
    assert.equal(first.recordings[0].media.mime, "video/webm");
    const saved = await inspect(panel, id);
    assert.deepEqual(saved.keys, [id, ["revision", id]]);
    assert.ok(saved.revision && saved.media.size > 0);
    assert.equal(saved.media.size, first.recordings[0].media.size_bytes);

    await start(panel);
    await motion(page, true);
    await panel.waitFor(async ({ key, size }) => {
      return (await chrome.storage.session.get(key))[key]?.bytes_received > size;
    }, { key: sessionKey, size: saved.media.size });
    const partial = await panel.evaluate(async key => (await chrome.storage.session.get(key))[key], sessionKey);
    assert.notEqual(partial.recording_id, id);
    const pending = await inspect(panel, partial.recording_id);
    assert.ok(pending.revision && pending.media.size > saved.media.size);
    console.log("Saved bytes", saved.media.size, "partial bytes", pending.media.size);
    // Chromium can leave DOMException.message empty. Observe native transaction
    // aborts without synthesizing errors or changing requests or results.
    await worker.evaluate(() => {
      const original = IDBDatabase.prototype.transaction;
      const aborts = [];
      IDBDatabase.prototype.transaction = function (...args) {
        const tx = original.apply(this, args);
        if (this.name === "atrium-capture-media" && tx.mode === "readwrite") {
          tx.addEventListener("abort", () => aborts.push(tx.error?.name));
        }
        return tx;
      };
      globalThis.finishQuotaProbe = () => {
        IDBDatabase.prototype.transaction = original;
        return aborts;
      };
    });
    const { usage } = await panel.send("Storage.getUsageAndQuota", { origin });
    await quota(panel, origin, usage + 4096);
    // Keep the tab moving through delayed MediaRecorder timeslices under load.
    // Six textured batches total: 120 × 320 × 180 × 4 < 27 MiB, even raw.
    for (let batch = 1; batch <= 5; batch++) {
      await motion(page, true, batch);
      if ((await local(panel, stateKey)).state === "error") break;
    }
    await panel.waitFor(() => document.querySelector("#record-state-badge").textContent === "Error");
    const status = await local(panel, stateKey);
    const message = await panel.text("#record-status");
    const aborts = await worker.evaluate(() => globalThis.finishQuotaProbe());
    console.log("Recording rejected:", aborts, status.error, message);
    assert.ok(aborts.includes("QuotaExceededError"));
    assert.equal(status.state, "error");
    assert.deepEqual(status.error, {
      code: "recording_quota_exceeded", message: "Recording storage quota exceeded.",
    });
    const english = "The browser storage limit was reached. This recording wasn’t saved. Try a shorter recording or free up space outside Atrium.";
    assert.equal(message, english);
    for (const [language, expected] of [
      ["cs", "Úložiště prohlížeče dosáhlo svého limitu. Nahrávka se neuložila. Zkuste kratší nahrávku nebo uvolněte místo mimo Atrium."],
      ["en", english],
    ]) {
      await panel.evaluate(language => {
        const select = document.querySelector("#language-select");
        select.value = language;
        select.dispatchEvent(new Event("change"));
      }, language);
      assert.equal(await panel.text("#record-status"), expected);
    }
    assert.ok(await panel.evaluate(() => {
      const status = document.querySelector("#record-status");
      return status.dataset.tone === "error" && status.getBoundingClientRect().height > 0;
    }));
    await released(panel);
    for (const reload of [false, true]) {
      if (reload) await panel.reload();
      await preview(panel, id);
      assert.equal(await panel.text("#record-status"), english);
      assert.deepEqual((await local(panel, stateKey)).error, status.error);
      assert.deepEqual(await local(panel, draftsKey), first);
      assert.deepEqual(await inspect(panel, id), saved);
    }
    await quota(panel, origin, ceiling);
    const next = await save(page, panel);
    assert.notEqual(next.active_id, id);
    assert.equal(next.recordings.length, 2);
    assert.deepEqual(next.recordings.find(item => item.draft_id === id), first.recordings[0]);
    const retried = await inspect(panel, next.active_id);
    assert.ok(retried.revision && retried.media.size > 0);
    assert.equal(retried.media.size, next.recordings.find(item => item.draft_id === next.active_id).media.size_bytes);
    assert.equal(retried.keys.length, 4);
    const original = await inspect(panel, id);
    assert.deepEqual(original.media, saved.media);
    assert.equal(original.revision, saved.revision);
    console.log("Original draft, revision, digest, preview, cleanup and new recording verified.");
  } finally {
    clearTimeout(deadline);
    await panel.send("Storage.overrideQuotaForOrigin", { origin });
    assert.equal((await panel.send("Storage.getUsageAndQuota", { origin })).overrideActive, false);
  }
});
