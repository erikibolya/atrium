import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { open } from "node:fs/promises";
import { join } from "node:path";
import { attachTarget } from "../../browser/panel.mjs";

// Observe the already-created native recorder. No start/stop interception,
// synthetic recorder events, extra track consumers or modified build.
export async function observe({ cdp, base }, events) {
  const { targetInfos } = await cdp.send("Target.getTargets");
  const target = targetInfos.find(t => t.url === `${base}offscreen.html`);
  assert.ok(target, "Offscreen target unavailable");
  const { send } = await attachTarget(cdp, target.targetId, event => {
    if (event.method === "Runtime.bindingCalled" && event.params.name === "motionSample") {
      events.push(JSON.parse(event.params.payload));
    }
  });
  await send("Runtime.enable");
  await send("Runtime.addBinding", { name: "motionSample" });
  const { result } = await send("Runtime.evaluate", { expression: "MediaRecorder.prototype" });
  const { objects } = await send("Runtime.queryObjects", { prototypeObjectId: result.objectId });
  const reply = await send("Runtime.callFunctionOn", {
    objectId: objects.objectId,
    functionDeclaration: `function () {
      const recorder = this.find(r => r.state === "recording");
      if (!recorder) return false;
      const track = recorder.stream.getVideoTracks()[0];
      function report(e) {
        const stats = track.stats;
        motionSample(JSON.stringify({
          type: e.type, ms: Date.now(), timecode: e.timecode, size: e.data?.size,
          total: stats?.totalFrames, discarded: stats?.discardedFrames, delivered: stats?.deliveredFrames
        }));
      }
      report({type:"attached"});
      recorder.addEventListener("dataavailable", report);
      recorder.addEventListener("stop", report);
      return true;
    }`,
  });
  assert.equal(reply.result.value, true);
}

function intervals(times) {
  const gaps = times.slice(1).map((t, i) => ({ at: times[i], gap: t - times[i] }))
    .sort((a, b) => b.gap - a.gap);
  return {
    count: times.length, first: times[0], last: times.at(-1),
    median: gaps[Math.floor(gaps.length / 2)]?.gap, over250: gaps.filter(g => g.gap > 250).length,
    largest: gaps.slice(0, 4),
  };
}

export function report(events, source, started, duration) {
  const chunks = events.filter(e => e.type === "dataavailable");
  const stop = events.find(e => e.type === "stop")?.ms;
  const origin = stop ? stop - duration : started;
  const relative = e => e && ({ ...e, ms: e.ms - origin });
  console.log("Recorder events ms", {
    inferredStartAfterSessionMs: origin - started, attached: relative(events[0]),
    firstObservedChunk: relative(chunks[0]), penultimate: relative(chunks.at(-2)),
    final: relative(chunks.at(-1)), stopped: relative(events.find(e => e.type === "stop")),
    observedBytes: chunks.reduce((s, e) => s + e.size, 0),
  });
  console.log("Chunk arrivals ms", intervals(chunks.map(e => e.ms - origin)));
  source.times = source.times.map(t => t - origin);
  console.log("Canvas draws ms", intervals(source.times), "viewport", source.viewport);
}

// Read the panel's blob in bounded slices. Reject any discrepancy with the
// original IndexedDB digest before submitting the private file to FFmpeg.
export async function decode({ panel, home }, saved, source, draft) {
  const { media: { duration_ms: duration }, capture_elapsed_ms: elapsed } = draft;
  const path = join(home, "motion.webm");
  const file = await open(path, "wx", 0o600);
  const hash = createHash("sha256");
  try {
    await panel.evaluate(async () => {
      const read = request => new Promise((ok, fail) => {
        request.onsuccess = () => ok(request.result);
        request.onerror = () => fail(request.error);
      });
      const db = await read(indexedDB.open("atrium-capture-media"));
      try {
        const id = document.querySelector("#record-detail").dataset.draftId;
        const value = await read(db.transaction("recordings").objectStore("recordings").get(id));
        window.motionBlob = value instanceof Blob ? value : new Blob(value);
      } finally {
        db.close();
      }
    });
    const step = 1024 * 1024;
    for (let offset = 0; offset < saved.size; offset += step) {
      const base64 = await panel.evaluate(async ([offset, step]) => {
        const bytes = await window.motionBlob.slice(offset, offset + step).arrayBuffer();
        return new Uint8Array(bytes).toBase64();
      }, [offset, step]);
      const data = Buffer.from(base64, "base64");
      hash.update(data);
      await file.writeFile(data);
    }
  } finally {
    await file.close();
  }
  assert.equal(hash.digest("hex"), saved.sha256);
  console.log("Diagnostic copy SHA-256 verified");
  const probe = JSON.parse(execFileSync("ffprobe", ["-v", "error", "-select_streams", "v:0",
    "-show_entries", "packet=pts_time,duration_time,flags:stream=codec_name,width,height,time_base,duration",
    "-of", "json", path], { maxBuffer: 8 * 1024 ** 2 }));
  const { packets, streams } = probe;
  const pts = packets.map(p => Math.round(Number(p.pts_time) * 1000));
  console.log("Packet PTS ms", streams, intervals(pts), "last packet", packets.at(-1),
    "last keyframe", packets.findLast(p => p.flags.includes("K")));

  // Decode every frame once. Return only the centre luma row, plus showinfo
  // timestamps from the same decoder pass (no implicit constant-rate output).
  const run = spawnSync("ffmpeg", ["-nostdin", "-hide_banner", "-nostats", "-xerror",
    "-threads", "2", "-copyts", "-i", path, "-filter_threads", "1",
    "-vf", "crop=iw:4:0:ih/2-2,scale=320:1,format=gray,showinfo=checksum=0",
    "-fps_mode", "passthrough", "-threads", "1", "-f", "rawvideo", "-"],
  { maxBuffer: 16 * 1024 ** 2, timeout: 120000 });
  const log = run.stderr.toString();
  assert.equal(run.status, 0, run.error?.message ?? log.slice(-1000));
  const times = Array.from(log.matchAll(/\bn:\s*\d+\s+pts:\s*(-?\d+)\s+pts_time:/g),
    m => Number(m[1]));
  assert.match(log, /config in time_base:\s*1\/1000\b/);
  assert.ok(times.length && run.stdout.length === times.length * 320);
  console.log("Decoded PTS ms", intervals(times), "tail", times.slice(-8),
    "metadata minus last PTS ms", duration - times.at(-1), "elapsed minus last PTS ms", elapsed - times.at(-1));
  assert.equal(Math.max(...pts), duration, "Draft must end at the last WebM video timestamp");
  assert.equal(Math.max(...times), duration, "The last timestamp must correspond to a decoded frame");
  const longest = intervals(times).largest[0];
  const gap = longest?.gap >= 1000 ? { start_ms: longest.at, end_ms: longest.at + longest.gap } : undefined;
  assert.deepEqual(draft.frame_gap, gap, "The panel must identify the longest decoded interval ≥1 s");

  const [width, height] = source.viewport;
  const scale = Math.min(1, width / height * streams[0].height / streams[0].width);
  const indices = times.map((_, i) => {
    let index = 0;
    for (let bit = 0; bit < 12; bit++) {
      const x = Math.round(160 + (bit < 6 ? bit - 6.5 : bit - 4.5) * 16 * scale);
      if (run.stdout[i * 320 + x] > 127) index |= 1 << bit;
    }
    return index;
  });
  const inputs = indices.map(i => source.times[i - 1]);
  // Initial frames can precede a readable marker. Keep them in decoded PTS
  // statistics but never invent a draw timestamp for them.
  const drift = inputs.map((t, i) => t - times[i]).filter(Number.isFinite);
  console.log("Decoded draw sequence", {
    first: indices.slice(0, 8), last: indices.slice(-8), unique: new Set(indices).size,
    invalid: inputs.filter(t => t === undefined).length,
    backwards: indices.filter((n, i) => i && n < indices[i - 1]).length,
    firstDrawMs: inputs[0] ?? null, lastDrawMs: inputs.at(-1) ?? null,
    tailWithoutDrawMs: Number.isFinite(inputs.at(-1)) ? elapsed - inputs.at(-1) : null,
    drawMinusPtsMs: drift.length ? [Math.min(...drift), Math.max(...drift)] : null,
  });
}
