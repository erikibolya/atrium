import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { assertScrubbed } from "./capture.mjs";

const toggle = "#receipt-contact-sheet .contact-sheet-toggle";
const root = "#receipt-contact-sheet";
const status = `${root} [role="status"]`;
const sheetEnabled = process.env.ATRIUM_VISUAL_WEBM_CONTACT_SHEETS === "1";

// Use the browser's native select keyboard handling without opening a popup.
export async function choose(panel, selector, direction, expected) {
  const [key, code] = direction === "next" ? ["ArrowDown", 40] : ["ArrowUp", 38];
  assert.ok(await panel.evaluate(sel => {
    const select = document.querySelector(sel);
    select.focus();
    return select.checkVisibility() && document.activeElement === select;
  }, selector));
  for (const type of ["rawKeyDown", "keyUp"]) {
    await panel.send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code });
  }
  await panel.waitFor(({ selector, expected }) => {
    const select = document.querySelector(selector);
    return select.value === expected && document.activeElement === select;
  }, { selector, expected });
}

async function checkFailure(panel, message) {
  await panel.waitFor(message => {
    const sheet = document.getElementById("receipt-contact-sheet");
    return sheet.querySelector('[role="status"]').textContent === message &&
      sheet.querySelector("button").ariaExpanded === "false" && !sheet.querySelector("img, ol");
  }, message);
  assertScrubbed(await panel.text(status));
}

async function checkSheet(panel, calls, video) {
  await panel.waitFor(() => {
    const root = document.getElementById("receipt-contact-sheet");
    return root.querySelector("img")?.naturalWidth ||
      root.querySelector('[role="status"]').textContent.includes("unavailable");
  });
  const paths = calls.map(response => new URL(response.url()).pathname);
  const capturePath = `/api/v1/captures/${video.capture_id}`;
  assert.equal(paths[0], capturePath);
  assert.equal(calls[0].status(), 200);
  const capture = await calls[0].json();
  assert.equal(capture.media.sha256, video.media.sha256);
  const item = capture.derivation?.artifacts?.find(a => a.kind === "contact_sheet");
  if (!sheetEnabled) {
    assert.deepEqual(paths, [capturePath]);
    assert.equal(item, undefined);
    await checkFailure(panel, "Video preview unavailable. Try again later.");
    return;
  }
  assert.ok(item, "Expected four server-generated video frames");
  const path = `/api/v1/artifacts/${item.artifact_id}/preview`;
  assert.deepEqual(paths, [capturePath, `${path}/descriptor`, path]);
  for (const call of calls.slice(1)) {
    assert.equal(call.status(), 200);
    assert.match(await call.headerValue("cache-control"), /\bno-store\b/);
  }
  const bytes = await calls[2].body();
  assert.equal(bytes.length, item.size_bytes);
  assert.equal(`sha256:${createHash("sha256").update(bytes).digest("hex")}`, item.sha256);
  assert.equal(await panel.text(status), "");
  const shown = await panel.evaluate(() => {
    const root = document.getElementById("receipt-contact-sheet");
    const image = root.querySelector("figure img");
    const labels = Array.from(root.querySelectorAll("ol li"));
    const nodes = [image, ...labels, document.getElementById("receipt-history"), root.querySelector("button")];
    return {
      visible: nodes.every(node => {
        const { left, right, width, height } = node.getBoundingClientRect();
        return left >= 0 && right <= innerWidth && width > 0 && height > 0 && node.checkVisibility();
      }) && document.documentElement.scrollWidth <= innerWidth,
      expanded: root.querySelector("button").ariaExpanded,
      alt: image.alt, source: image.src, width: image.naturalWidth, height: image.naturalHeight,
      times: labels.map(label => label.textContent),
    };
  });
  assert.ok(shown.visible && shown.expanded === "true");
  assert.match(shown.alt, /^Four frames/);
  assert.ok(shown.source === `data:image/png;base64,${bytes.toString("base64")}`);
  assert.deepEqual([shown.width, shown.height], [item.width, item.height]);
  assert.ok(shown.width > 0 && shown.width <= 320 && shown.height > 0 && shown.height <= 180);
  assert.equal(shown.times.length, 4);
  const ms = shown.times.map(label => {
    assert.match(label, /^00:(?:0\d\.\d{3}|10\.000)$/);
    return Math.round(Number(label.slice(3)) * 1000);
  });
  assert.deepEqual(ms, item.timestamps_ms);
  assert.ok(ms.every((time, i) => time > (ms[i - 1] ?? -1)));
  assert.equal(ms.at(-1), video.media.duration_ms, "Streaming WebM ends at the final decoded PTS");
  return calls[2];
}

export async function reviewHistory({ panel, context }, serverUrl, receipts, localVideo, title) {
  assert.deepEqual(receipts.map(row => row.kind), ["trace", "video", "screenshot"]);
  const [latest, video] = receipts;
  assert.equal(video.media?.sha256, `sha256:${localVideo.sha256}`);
  assert.equal(video.media.size_bytes, localVideo.size);
  assert.equal(await panel.text("#receipt-count"), "Successful uploads in this project: 3");
  assert.ok(await panel.evaluate(id => document.getElementById("receipt-card").dataset.captureId === id &&
    document.getElementById("receipt-history").options.length === 3 &&
    document.getElementById("receipt-actions").checkVisibility() &&
    !document.getElementById("receipt-contact-sheet").checkVisibility(), latest.capture_id));

  const calls = [];
  const observe = response => {
    if (response.request().method() === "GET" && response.url().startsWith(`${serverUrl}/api/v1/`) &&
        /^\/api\/v1\/(captures|artifacts)\//.test(new URL(response.url()).pathname)) calls.push(response);
  };
  context.on("response", observe);
  try {
    await choose(panel, "#receipt-history", "next", "1");
    assert.ok(await panel.evaluate(() => document.getElementById("receipt-read-only").checkVisibility() &&
      !document.querySelector("#receipt-card[data-capture-id]") && !document.getElementById("receipt-actions").checkVisibility() &&
      !document.getElementById("chat-open").checkVisibility() && document.getElementById("receipt-video").checkVisibility()));
    assert.match(await panel.text("#receipt-video"), /\d+ × \d+ · \d+ KiB/);
    assert.equal(await panel.text(toggle), "Show video frames");
    assert.equal(calls.length, 0);
    await panel.click(toggle);
    const response = await checkSheet(panel, calls, video);
    await choose(panel, "#language-select", "next", "cs");
    assert.equal(await panel.text(toggle), "Zobrazit snímky videa");
    assert.ok(await panel.evaluate(() => !document.querySelector("#receipt-contact-sheet img, #receipt-contact-sheet li")));
    if (response) {
      // Alter only the delivered response; the immutable server file and its
      // descriptor still describe the original PNG.
      const body = Buffer.from(await response.body());
      body[body.length - 1] ^= 1;
      const corrupt = route => route.fulfill({ status: 200, headers: response.headers(), body });
      await context.route(response.url(), corrupt);
      try {
        await panel.click(toggle);
        await checkFailure(panel, "Náhled videa není dostupný. Zkuste to později.");
        assert.equal(calls.length, 6);
      } finally {
        await context.unroute(response.url(), corrupt);
      }
      await panel.click(toggle);
      await panel.waitFor(() => document.querySelector("#receipt-contact-sheet img")?.naturalWidth > 0);
      assert.equal(calls.length, 9);
      assert.equal(await panel.text(toggle), "Skrýt snímky videa");
    }
    await choose(panel, "#receipt-history", "next", "2");
    assert.ok((await panel.text("#receipt-line")).includes(`Úkol: ${title}`));
    assert.ok(await panel.evaluate(() => !document.querySelector("#receipt-contact-sheet img, #receipt-contact-sheet button") &&
      !document.getElementById("receipt-video").checkVisibility() &&
      !document.getElementById("receipt-actions").checkVisibility()));
    await choose(panel, "#language-select", "previous", "en");
    assert.ok(await panel.evaluate(async receipts => {
      const store = (await chrome.storage.local.get("atrium.receipts.v1"))["atrium.receipts.v1"];
      return JSON.stringify(store.receipts) === JSON.stringify(receipts);
    }, receipts));
    console.log(`History: keyboard, EN/CS, read-only task and ${response ?
      "server PNG, four timestamps, rejected altered bytes and retry" : "unavailable frames without a decoder"} verified.`);
  } finally {
    context.off("response", observe);
  }
}
