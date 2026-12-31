import assert from "node:assert/strict";

// Chromium can reuse both the registration and the DevTools target. Observe
// the actual running state from a page session independent of the worker.
async function transition(session, scriptURL, status, action, versionId) {
  const { promise, resolve, reject } = Promise.withResolvers();
  const changed = ({ versions }) => {
    const match = versions.find(version => version.scriptURL === scriptURL &&
      version.status === "activated" && version.runningStatus === status &&
      (versionId === undefined || version.versionId === versionId));
    if (match) resolve(match);
  };
  session.on("ServiceWorker.workerVersionUpdated", changed);
  const timeout = setTimeout(() => reject(new Error(`MV3 worker never reached ${status}`)), 10_000);
  try {
    const [version] = await Promise.all([promise, action()]);
    return version;
  } finally {
    clearTimeout(timeout);
    session.off("ServiceWorker.workerVersionUpdated", changed);
  }
}

export async function restartWorker({ context, page, panel, base }, targetId) {
  const session = await context.newCDPSession(page);
  const script = `${base}background.js`;
  try {
    const active = await transition(session, script, "running", () => session.send("ServiceWorker.enable"));
    assert.equal(active.targetId, targetId);
    const { versionId } = active;
    await transition(session, script, "stopped",
      () => session.send("ServiceWorker.stopWorker", { versionId }), versionId);
    const restarted = await transition(session, script, "running", () => panel.reload(), versionId);
    assert.ok(restarted.targetId, "Missing CDP target after panel woke the worker");
    return restarted.targetId;
  } finally {
    await session.detach();
  }
}
