import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
test("worker image uses the pinned dependency-free installation only", () => {
    const docker = read("../../../deploy/worker/Dockerfile");
    assert.match(
        docker,
        /^COPY packages\/atrium-modulator\/src\/ \/opt\/atrium\/bin\/atrium-modulator\/$/m,
    );
    assert.equal(docker.match(/^COPY .*atrium-modulator.*$/gm).length, 1);
    const pkg = JSON.parse(read("../package.json"));
    assert.equal(pkg.dependencies, undefined);
    const files = [
        "profile.json",
        "profile.ts",
        "telemetry.ts",
        "guards/edit.ts",
        "guards/index.ts",
        "index.ts",
    ];
    const disk = readdirSync(new URL("../src", import.meta.url), {
        recursive: true,
        withFileTypes: true,
    })
        .filter((x) => x.isFile())
        .map((x) => x.name);
    assert.deepEqual(disk.sort(), files.map((x) => x.split("/").at(-1)).sort());
    const hasher = createHash("sha256");
    for (const name of files) {
        const bytes = readFileSync(new URL("../src/" + name, import.meta.url)),
            size = Buffer.alloc(8);
        size.writeBigUInt64LE(BigInt(bytes.length));
        hasher.update(size);
        hasher.update(bytes);
    }
    const digest = hasher.digest("hex");
    assert.ok(
        read(
            "../../../crates/atrium-worker/src/opencode/modulator.rs",
        ).includes(digest),
        `Review bundle pin ${digest}`,
    );
});
