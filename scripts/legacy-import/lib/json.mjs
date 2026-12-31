// Compare decimal values, not spelling or the binary expansion of a float.
// The JSON grammar has already been checked by V8. Never expand an exponent.
function decimal(token) {
  const [mantissa, exponent = "0"] = token.split(/[eE]/);
  const [whole, fraction = ""] = mantissa.split(".");
  const digits = (whole.replace(/^-/, "") + fraction).replace(/^0+/, "");
  if (!digits) return "0";
  let end = digits.length;
  while (digits[end - 1] === "0") end--;
  const power = Number(exponent) - fraction.length + (digits.length - end);
  return `${whole.startsWith("-") ? "-" : ""}${digits.slice(0, end)}e${power}`;
}

export function parseJson(text) {
  // Node 24 exposes the original primitive token even if Number has already
  // rounded it. Fail before redaction, normalization or hashing loses evidence.
  return JSON.parse(text, (_key, value, context) => {
    if (typeof value === "number") {
      if (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value))) {
        throw new SyntaxError("Unsupported numeric range");
      }
      const emitted = String(value);
      if (context.source !== emitted && decimal(context.source) !== decimal(emitted)) {
        throw new SyntaxError("Lossy JSON number");
      }
    }
    return value;
  });
}
