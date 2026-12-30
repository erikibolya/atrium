import assert from "node:assert/strict";
import { createServer } from "node:http";
import { resolve } from "node:path";
import { chromium } from "playwright";
import { connectPanel } from "./panel.mjs";
import { withDisplay } from "./display.mjs";

const dist = resolve(import.meta.dirname, "../../dist");

// Neither the user's browser nor a remote page is involved. A deterministic
// textured surface exercises the large screenshot path with actual pixels.
const specimen = `<!doctype html>
<meta charset="utf-8"><title>Sample checkout</title>
<h1>Sample checkout</h1>
<p><input type="password" aria-label="Test password"><button id="submit">Continue</button></p>
<canvas width="620" height="360"></canvas>
<script>
const ctx = document.querySelector("canvas").getContext("2d");
const pixels = ctx.createImageData(620, 360);
let seed = 1559;
for (let i = 0; i < pixels.data.length; i++) {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  pixels.data[i] = i % 4 === 3 ? 255 : seed >>> 24;
}
ctx.putImageData(pixels, 0, 0);
document.querySelector("button").onclick = async () => {
  console.warn("Checkout retry password=TEST_TracePassword");
  await fetch("/confirm?token=TEST_QueryToken", {
    method: "POST", headers: {authorization: "Bearer TEST_HeaderSecret"},
    body: "password=TEST_BodyPassword",
  });
  document.querySelector("h1").textContent = "Recorded interaction";
};
</script>`;

export async function withBrowser(test) {
  return withDisplay(display => launch(display, test));
}

async function launch(display, test) {
  const server = createServer((request, response) => {
    if (request.url === "/") {
      response.writeHead(200, {
        "content-type": "text/html; charset=utf-8",
        "set-cookie": "test=TEST_Cookie; HttpOnly; SameSite=Strict",
      }).end(specimen);
    } else {
      response.writeHead(204).end();
    }
  });
  await new Promise((ok, fail) => server.once("error", fail).listen(0, "127.0.0.1", ok));
  let context;
  try {
    const url = `http://127.0.0.1:${server.address().port}/`;
    context = await chromium.launchPersistentContext("", {
      channel: "chromium", headless: false, acceptDownloads: true, env: display.env,
      viewport: null,
      args: ["--ozone-platform=x11", "--window-size=1480,940",
        `--disable-extensions-except=${dist}`, `--load-extension=${dist}`],
    });
    context.setDefaultTimeout(10_000);
    const page = context.pages()[0];
    const cdp = await context.browser().newBrowserCDPSession();
    const worker = context.serviceWorkers()[0] ?? await context.waitForEvent("serviceworker");
    const id = new URL(worker.url()).hostname;
    const base = `chrome-extension://${id}/`;
    assert.equal(worker.url(), `${base}background.js`);
    const { extensions } = await cdp.send("Extensions.getExtensions");
    assert.ok(extensions.some(ext => ext.id === id && ext.enabled && ext.path === dist));
    await page.goto(url);
    // CDP announces a service worker before its module has necessarily run.
    // Cross the startup boundary before delivering the one real toolbar gesture.
    await page.bringToFront();
    await page.waitForFunction(() => document.visibilityState === "visible" && document.hasFocus());
    const ready = await worker.evaluate(async url => {
      const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
      if (!tab?.id || tab.url !== url) return false;
      const behavior = await chrome.sidePanel.getPanelBehavior();
      return chrome.action.onClicked.hasListeners() && !behavior.openPanelOnActionClick &&
        await chrome.action.isEnabled(tab.id);
    }, url);
    assert.ok(ready, "Capture action not ready for the synthetic tab");
    const { targetInfos } = await cdp.send("Target.getTargets", { filter: [{ type: "tab" }] });
    assert.equal(targetInfos.length, 1);
    await cdp.send("Extensions.triggerAction", { id, targetId: targetInfos[0].targetId });
    const panelUrl = `${base}sidepanel.html`;
    const panel = await connectPanel(cdp, panelUrl);
    await panel.waitFor(() => document.getElementById("tab-context")?.textContent.includes("Sample checkout"));
    await panel.waitFor(() => innerWidth >= 280 && innerHeight >= 400);
    await test({ page, panel, context, cdp, worker, base, ...display });
  } finally {
    await context?.close();
    server.closeAllConnections();
    server.close();
  }
}
