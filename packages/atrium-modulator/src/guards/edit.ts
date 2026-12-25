// Normalize a pair of overlapping line ranges to the changed span for advice only.
// Stripping common context from an actual edit would weaken its uniqueness check.
export function span(old: string, next: string) {
  if (!old || old === next || old.length > 8192 || next.length > 8192) return;
  const a = old.split("\n"),
    b = next.split("\n");
  let start = 0,
    end = 0;
  const limit = Math.min(a.length, b.length);
  while (start < limit && a[start] === b[start]) start++;
  while (end < limit && a.at(-1 - end) === b.at(-1 - end)) end++;
  if (start + end > limit) return "ambiguous";
  if (start + end === 0) return;
  return { removed: a.length - start - end, added: b.length - start - end };
}
