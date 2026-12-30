/** Bound the proxy envelope before decoding, and verify bytes before handing them to the DOM. */
export async function verifiedBlob(
  encoded: string,
  { size_bytes: size, mime, sha256 }: { size_bytes: number; mime: string; sha256: string },
  maxBytes: number,
  inspect: (data: string) => void,
) {
  if (!Number.isSafeInteger(size) || size <= 0 || size > maxBytes || typeof encoded !== "string" ||
      encoded.length !== Math.ceil(size / 3) * 4) throw new Error("Invalid media length");
  const data = atob(encoded);
  if (data.length !== size) throw new Error("Invalid media length");
  inspect(data);
  const bytes = new Uint8Array(size);
  for (let i = 0; i < size; i++) bytes[i] = data.charCodeAt(i);
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  const hex = Array.from(digest, byte => byte.toString(16).padStart(2, "0")).join("");
  if (`sha256:${hex}` !== sha256) throw new Error("Invalid media digest");
  return new Blob([bytes], { type: mime });
}
