#!/usr/bin/env bash
# Linux amd64. Read a tar stream of the probe, observer, Rust pin and CLI archive.
# The only plugin bytes under test come from the specified worker image.
set -euo pipefail
image=${1:?worker image ID}
revision=${2:?full git commit}
[[ $image =~ ^sha256:[0-9a-f]{64}$ && $revision =~ ^[0-9a-f]{40}$ ]]
run() {
    docker --config /nonexistent -H unix:///var/run/docker.sock run --pull=never \
        --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges \
        --cpus=1 --memory=1536m --pids-limit=128 "$@"
}
version=$(run "$image" --version)
[[ $version == "atrium-worker "* && $version == *"($revision)" ]]
echo "$version"
{
    # Keep Node out of the shipped image. The test tools live only in /tmp.
    run --entrypoint tar node:24-bookworm-slim -chf - -C /usr/local/bin node \
        -C /lib/x86_64-linux-gnu libstdc++.so.6
    cat
} | run -i --tmpfs /tmp:rw,exec,nosuid,nodev,size=900m,mode=1777 \
    --entrypoint /bin/sh "$image" -eu -c '
    test "$(id -u)" = 10001
    cd /tmp
    tar --ignore-zeros -xf -
    export LD_LIBRARY_PATH=/tmp
    ./node --version
    ./node -e "
      const fs=require(\"node:fs\"), crypto=require(\"node:crypto\");
      const assert=require(\"node:assert/strict\");
      const cli=fs.readFileSync(\".tools/s15-linux.tgz\");
      assert.equal(crypto.createHash(\"sha512\").update(cli).digest(\"base64\"),
        \"U0NG5ofVscMnoZoDas9NUfZ+6dDc26Tm1yhBBpcR2LioteLzy4dyKjxYVFTFjS0UinqiKLn0iJfbDzG4XUONjg==\");
      const root=\"/opt/atrium/bin/atrium-modulator/\";
      const files=[\"profile.json\",\"profile.ts\",\"telemetry.ts\",\"guards/edit.ts\",\"guards/index.ts\",\"index.ts\"];
      assert.deepEqual(fs.readdirSync(root,{recursive:true}).sort(),[...files,\"guards\"].sort());
      const hash=crypto.createHash(\"sha256\");
      for (const file of files) {
        const path=root+file;
        assert(fs.lstatSync(path).isFile());
        assert.equal(fs.statSync(path).uid,0);
        const bytes=fs.readFileSync(path), size=Buffer.alloc(8);
        size.writeBigUInt64LE(BigInt(bytes.length));
        hash.update(size).update(bytes);
      }
      const digest=hash.digest(\"hex\");
      assert(fs.readFileSync(\"crates/atrium-worker/src/opencode/modulator.rs\",\"utf8\").includes(digest));
      console.log(\"Installed bundle SHA-256\",digest);
    "
    tar -xzf .tools/s15-linux.tgz package/bin/opencode
    ./node packages/atrium-modulator/tests/worker-registration.mjs
    test ! -e packages/atrium-modulator/src
    cp -R /opt/atrium/bin/atrium-modulator packages/atrium-modulator/src
    for mode in shadow enforce; do
        ./node packages/atrium-modulator/tests/probe.mjs package/bin/opencode "$mode"
    done
'
