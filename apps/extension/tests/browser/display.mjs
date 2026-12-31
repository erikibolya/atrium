import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { existsSync } from "node:fs";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Run a completely separate X server. Never inherit a real DISPLAY, Wayland
// socket, session bus, downloads directory, browser profile or database URL.
export async function withDisplay(test) {
  const home = await mkdtemp(join(tmpdir(), "atrium-display-"));
  const env = {
    PATH: process.env.PATH, HOME: home, XAUTHORITY: join(home, "auth"), LANG: "C.UTF-8",
    XDG_RUNTIME_DIR: home, LIBGL_ALWAYS_SOFTWARE: "1",
  };
  const mesa = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";
  if (existsSync(mesa)) {
    env.__EGL_VENDOR_LIBRARY_FILENAMES = mesa;
    env.__GLX_VENDOR_LIBRARY_NAME = "mesa";
  }
  // FamilyWild and empty address/display fields cover the dynamic display
  // number returned by Xvfb. This cookie exists only inside this private home.
  await writeFile(env.XAUTHORITY, Buffer.concat([
    Buffer.from([255, 255, 0, 0, 0, 0, 0, 18]), Buffer.from("MIT-MAGIC-COOKIE-1"),
    Buffer.from([0, 16]), randomBytes(16),
  ]), { mode: 0o600, flag: "wx" });
  const x = spawn("Xvfb", ["-displayfd", "3", "-screen", "0", "1600x1000x24",
    "-nolisten", "tcp", "-noreset", "-auth", env.XAUTHORITY], {
    env, stdio: ["ignore", "ignore", "inherit", "pipe"],
  });
  const exited = once(x, "exit");
  try {
    const [number] = await Promise.race([
      once(x.stdio[3], "data", { signal: AbortSignal.timeout(10_000) }),
      exited.then(() => { throw new Error("Cannot start private X server"); }),
    ]);
    assert.match(number.toString(), /^\d+\n$/);
    env.DISPLAY = `:${number.toString().trim()}`;
    function input(...args) {
      assert.equal(x.exitCode, null);
      assert.equal(x.signalCode, null);
      return execFileSync("xdotool", args, { env, timeout: 5000, encoding: "utf8" }).trim();
    }
    await test({ env, input, home });
  } finally {
    if (x.pid) {
      x.kill();
      await exited;
    }
    await rm(home, { recursive: true, force: true });
  }
}
