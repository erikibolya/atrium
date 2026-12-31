import { execFileSync } from "node:child_process";
import { pins } from "./rust-upstream.mjs";
import { alternatives } from "./rust-alternatives.mjs";

// Node 24 has neither a TOML parser nor a tar reader. Use the Python 3.11+
// standard library in isolated mode; never extract archives or import crate code.
const scan = String.raw`
import hashlib, io, json, os, re, sys, tarfile, tomllib
from pathlib import Path

registry = "registry+https://github.com/rust-lang/crates.io-index"
home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
cache = home / "registry/cache/index.crates.io-1949cf8c6b5b557f"
legal = re.compile(r"^(?:licen[cs]es?|copying|copyright|notices?|third[-_ ]party(?:[-_ ]notices?)?|patents|unlicense|authors|attributions?|credits)(?:[._ -].*)?$", re.I)
def digest(b):
    return hashlib.sha256(b).hexdigest()

def git_id(kind, data):
    return hashlib.sha1(f"{kind} {len(data)}\0".encode() + data).digest()

def source_proof(tar, members, pkg, omitted=None):
    def read(path):
        return tar.extractfile(members[path]).read()
    vcs = json.loads(read(".cargo_vcs_info.json"))
    if vcs["git"].get("dirty"):
        raise ValueError("dirty upstream source")
    # Rebuild the upstream package tree without Cargo's generated metadata.
    tree = {}
    for path, member in members.items():
        if path in (".cargo_vcs_info.json", "Cargo.lock", "Cargo.toml"):
            continue
        parts = ("Cargo.toml" if path == "Cargo.toml.orig" else path).split("/")
        folder = tree
        for part in parts[:-1]:
            folder = folder.setdefault(part, {})
        mode = b"100755" if member.mode & 0o111 else b"100644"
        data = read(path)
        if pkg["name"] == "webview2-com-macros" and path in ("README.md", "src/lib.rs"):
            data = data.replace(b"\r\n", b"\n")
        if pkg["name"] in ("dlopen2", "dlopen2_derive"):
            data = data.replace(b"\r\n", b"\n")
            if path == "README.md":
                if git_id("blob", data).hex() != "3f0ca2bc0f68bdff21f7b0e1ba4d62cd87d0b2b7":
                    raise ValueError("unexpected workspace README")
                continue
        folder[parts[-1]] = (mode, git_id("blob", data))
    # Whole upstream directories excluded from the crate. Never replace
    # published content with a pinned subtree, even if its ID matches.
    for name, oid in (omitted or {}).items():
        if name in tree or "/" in name:
            raise ValueError("alternative tree mismatch: overlapping directory")
        tree[name] = (b"40000", bytes.fromhex(oid))
    def tree_id(folder):
        entries = {}
        for name, value in folder.items():
            directory = isinstance(value, dict)
            mode, oid = (b"40000", tree_id(value)) if directory else value
            entries[name + ("/" if mode == b"40000" else "")] = mode + b" " + name.encode() + b"\0" + oid
        return git_id("tree", b"".join(entries[k] for k in sorted(entries)))
    proof = dict(repository=pkg.get("repository"), revision=vcs["git"]["sha1"],
                 path=vcs["path_in_vcs"], tree=tree_id(tree).hex())
    if pkg["name"] == "webview2-com-sys":
        proof["loaders"] = {p: digest(read(p)) for p in sorted(members) if p.endswith((".dll", ".lib"))}
    if pkg["name"] == "selectors":
        lib = read("lib.rs")
        header = lib.split(b"\n\n", 1)[0] + b"\n"
        sources = [p for p in members if p.endswith(".rs")]
        if not all(read(p).startswith(header) for p in sources):
            raise ValueError("inconsistent selectors license headers")
        proof["notice"] = dict(file="lib.rs", blob=git_id("blob", lib).hex(),
                               sha256=digest(header), text=header.decode(), rustFiles=len(sources))
    return proof

# Inclusive source lines in the lock-verified archives. Pin the excerpt as
# well so a shifted comment cannot silently include code or lose attribution.
regex_notice = "1da90afc813820fe7bd8e550f9ca5f964645fe5dba795d91819a2a6ce4abfc86"
embedded = {
    "axum-0.8.9": ("src/extract/ws.rs", 750, 770, "640af8c930be06438f5e9df2ab470cb90c21de731390eb999d2d58a58599cb94"),
    "futures-channel-0.3.34": ("src/mpsc/queue.rs", 1, 26, "9e752188d388918985f0d152d553c7d237d858a9dc2e51b97cb1b20e6c15ec7a"),
    "is-wsl-0.4.0": ("src/lib.rs", 36, 59, "8acf0896060a360bfcc56c9b7b68a7e16377706d0b19d4fd80b984cec44bd48d"),
    "ring-0.17.14": ("src/polyfill/slice.rs", 1, 23, "a8040aa6ad623505276a81cf93128024eb4f8e5411b78b15c68a43ba3290295d"),
    "schemars-1.2.3": ("src/_private/regex_syntax.rs", 3, 30, regex_notice),
    "schemars_derive-0.8.22": ("src/regex_syntax.rs", 2, 29, regex_notice),
    "tracing-subscriber-0.3.24": ("src/fmt/time/datetime.rs", 1, 193, "e4c82b854ec22d96d4c41fabde629bd2bb08624ce44531dd47eb5c9243514595"),
    "uuid-1.29.3": ("src/rng.rs", 217, 244, "f9762e5b7a00d04242275225504e1230f3c648b30b88d7062e85921d490aee8f"),
}

def source_groups(stem, tar, members):
    groups = {}
    for path, member in sorted(members.items()):
        data = tar.extractfile(member).read()
        first = 1
        if stem == "matchit-0.8.4" and path == "README.md":
            first, last = 125, 127
        elif stem == "dpi-0.1.2" and path == "README.md":
            first, last = 5, 18
        elif stem == "dpi-0.1.2" and path == "src/libm.rs":
            last = 10
        elif stem == "ring-0.17.14" and b"Permission to use, copy" in data and "LICENSE" not in path:
            last = len(data.partition(b"\n\n")[0].splitlines()) if data.startswith(b"//") else 13
        elif (stem in ("moxcms-0.8.2", "pxfm-0.2.2", "aws-lc-sys-0.48.0")
              and data.startswith(b"/*") and b"Redistribution and use in source" in data):
            last = 40 if stem == "aws-lc-sys-0.48.0" else 28
        else:
            continue
        notice = b"".join(data.splitlines(keepends=True)[first-1:last])
        group = groups.setdefault((first, last, notice), dict(firstLine=first, lastLine=last,
                                  sha256=digest(notice), text=notice.decode(), sources=[]))
        group["sources"].append(dict(file=path, fileSha256=digest(data)))
    return list(groups.values())

def scan(row):
    name, version = row["name"], row["version"]
    stem = name + "-" + version
    raw = (cache / (stem + ".crate")).read_bytes()
    if digest(raw) != row["checksum"]:
        raise ValueError(stem + ": archive checksum mismatch")
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as tar:
        members = {}
        for m in tar:
            prefix, sep, path = m.name.partition("/")
            if (prefix != stem or not sep or {"", ".", ".."}.intersection(path.split("/"))
                    or "\\" in path or path in members or not m.isfile()):
                raise ValueError(stem + ": unexpected archive entry")
            members[path] = m
        manifest = tar.extractfile(members["Cargo.toml"]).read()
        pkg = tomllib.loads(manifest.decode())["package"]
        if (pkg["name"], pkg["version"]) != (name, version):
            raise ValueError(stem + ": archive identity mismatch")
        declared = pkg.get("license-file")
        files = []
        for path, m in sorted(members.items()):
            parts = path.split("/")
            legal_dir = any(p.lower() in ("license", "licenses", "licences") for p in parts[:-1])
            if path != declared and not legal.fullmatch(parts[-1]) and not legal_dir:
                continue
            data = tar.extractfile(m).read()
            files.append(dict(file=path, sha256=digest(data), text=data.decode()))
        result = dict(name=name, version=version, checksum=row["checksum"], license=pkg.get("license"),
                      licenseFile=declared, files=files)
        if stem in ("matchit-0.8.4", "dpi-0.1.2", "ring-0.17.14", "aws-lc-sys-0.48.0",
                    "moxcms-0.8.2", "pxfm-0.2.2"):
            result["sourceGroups"] = source_groups(stem, tar, members)
        if stem in embedded:
            path, first, last, expected = embedded[stem]
            data = tar.extractfile(members[path]).read()
            notice = b"".join(data.splitlines(keepends=True)[first-1:last])
            if digest(notice) != expected:
                raise ValueError(stem + ": embedded notice mismatch")
            result["sourceNotice"] = dict(file=path, fileSha256=digest(data), firstLine=first,
                                          lastLine=last, sha256=expected, text=notice.decode())
        if name + "@" + version in selected["proofs"]:
            result["source"] = source_proof(tar, members, pkg)
        if name + "@" + version in selected["alternatives"]:
            pin = selected["alternatives"][name + "@" + version]
            if pin.get("tree") or pin.get("listing") or pin.get("missing"):
                proof = source_proof(tar, members, pkg, pin.get("omitted"))
                if proof["tree"] != pin.get("tree") or proof["revision"] != pin["revision"] or proof["path"] != "":
                    raise ValueError(stem + ": alternative tree mismatch")
            vcs = json.loads(tar.extractfile(members[".cargo_vcs_info.json"]).read())
            if vcs["git"].get("dirty") or vcs.get("path_in_vcs", "") != "":
                raise ValueError(stem + ": unexpected upstream source")
            original = tar.extractfile(members["Cargo.toml.orig"]).read()
            result["manifestSource"] = dict(repository=pkg["repository"], revision=vcs["git"]["sha1"],
                                            blob=git_id("blob", original).hex())
            if name == "brotli-decompressor":
                path = "src/context.rs"
                data = tar.extractfile(members[path]).read()
                header = b"".join(data.splitlines(keepends=True)[4:8])
                result["sourceNotice"] = dict(file=path, fileSha256=digest(data),
                                              sha256=digest(header), text=header.decode())
        return result

lock = Path("Cargo.lock").read_bytes()
parsed = tomllib.loads(lock.decode())
if parsed["version"] != 4:
    raise ValueError("expected Cargo.lock v4")
rows = {}
for row in parsed["package"]:
    key = row["name"] + "@" + row["version"]
    if key in rows or row.get("source") not in (None, registry):
        raise ValueError("ambiguous or unsupported lock source: " + key)
    rows[key] = row
selected = json.load(sys.stdin)
if sorted(selected["local"]) != sorted(k for k, r in rows.items() if not r.get("source")):
    raise ValueError("unexpected local packages")
print(json.dumps(dict(lockSha256=digest(lock), packages=[scan(rows[k]) for k in selected["external"]])))
`;

export function archives(cwd, selected, env = process.env) {
  return JSON.parse(execFileSync("python3", ["-I", "-B", "-c", scan], {
    cwd, env, input: JSON.stringify({ ...selected, proofs: [...pins.keys()], alternatives: Object.fromEntries(alternatives) }),
    maxBuffer: 64 * 1024 * 1024,
    stdio: "pipe",
  }));
}
