// Use only normalized paths, including for the final open. Owner-controlled staging
// parents must remain private and stationary during conversion and verification.
import fs from "node:fs";
import path from "node:path";

export function checkedPath(input, allowMissing = false) {
  if (typeof input !== "string" || !input) throw new Error("invalid path");
  const absolute = path.resolve(input);
  let current = path.parse(absolute).root;
  for (const part of absolute.slice(current.length).split(path.sep)) {
    current = path.join(current, part);
    const stat = fs.lstatSync(current, { throwIfNoEntry: !allowMissing });
    if (!stat) break;
    if (stat.isSymbolicLink()) throw new Error("symlink");
  }
  return absolute;
}

export function readRegular(file, cap) {
  const target = checkedPath(file);
  const before = fs.lstatSync(target);
  if (!before.isFile() || before.nlink !== 1) throw new Error("invalid file");
  const fd = fs.openSync(target, fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW | fs.constants.O_NONBLOCK);
  try {
    const stat = fs.fstatSync(fd);
    if (!stat.isFile() || stat.nlink !== 1 || stat.dev !== before.dev || stat.ino !== before.ino) throw new Error("changed file");
    if (stat.size > cap) throw new RangeError("size limit");
    const bytes = Buffer.allocUnsafe(stat.size);
    let offset = 0;
    while (offset < stat.size) {
      const n = fs.readSync(fd, bytes, offset, stat.size - offset);
      if (!n) throw new Error("short read");
      offset += n;
    }
    if (fs.fstatSync(fd).size !== stat.size) throw new Error("changed file");
    return bytes;
  } finally {
    fs.closeSync(fd);
  }
}
