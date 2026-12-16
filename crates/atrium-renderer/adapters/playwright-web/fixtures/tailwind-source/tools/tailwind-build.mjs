// Checked-in offline fixture stand-in for the Tailwind CLI.
// Usage: node tools/tailwind-build.mjs <sourceRoot> <inputCss> <outputCss>
// It scans source markup for utility classes and writes fresh CSS; it never reads a committed
// compiled stylesheet. Production profiles use the project's project-local Tailwind CLI/script.
import fs from 'node:fs';
import path from 'node:path';

const [sourceRoot, inputCss, outputCss] = process.argv.slice(2);
if (!sourceRoot || !inputCss || !outputCss) {
  process.stderr.write('usage: tailwind-build.mjs <sourceRoot> <inputCss> <outputCss>\n');
  process.exit(2);
}
const input = fs.readFileSync(inputCss, 'utf8');
if (!input.includes('@import "tailwindcss"') && !input.includes("tailwindcss")) {
  process.stderr.write('not a tailwind input\n');
  process.exit(3);
}

function escapeSelector(token) {
  let output = '';
  for (const ch of token) {
    if (/[A-Za-z0-9_-]/.test(ch)) output += ch;
    else output += `\\${ch}`;
  }
  return output;
}

const classes = new Set();
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name.startsWith('.') || entry.name === 'node_modules' || entry.name === 'dist') continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full);
    } else if (entry.isFile() && entry.name.toLowerCase().endsWith('.html')) {
      const html = fs.readFileSync(full, 'utf8');
      const regex = /class="([^"]*)"/g;
      let match;
      while ((match = regex.exec(html))) {
        for (const token of match[1].split(/\s+/)) {
          if (token) classes.add(token);
        }
      }
    }
  }
}
walk(sourceRoot);

const base = input
  .replace(/\/\*[\s\S]*?\*\//g, '')
  .replace(/@import[^;]+;/g, '')
  .trim();
const rules = [];
if (base) rules.push(base);
for (const token of [...classes].sort()) {
  const selector = `.${escapeSelector(token)}`;
  const bg = token.match(/^bg-\[(#[0-9a-fA-F]{3,8})\]$/);
  const fg = token.match(/^text-\[(#[0-9a-fA-F]{3,8})\]$/);
  const spacing = token.match(/^p-(\d+)$/);
  const height = token.match(/^h-(\d+)$/);
  if (bg) rules.push(`${selector} { background-color: ${bg[1]}; }`);
  else if (fg) rules.push(`${selector} { color: ${fg[1]}; }`);
  else if (spacing) rules.push(`${selector} { padding: ${Number(spacing[1]) * 0.25}rem; }`);
  else if (height) rules.push(`${selector} { height: ${Number(height[1]) * 0.25}rem; }`);
  else if (token !== 'stale-only-marker') rules.push(`${selector} { }`);
}
const css = `/* rebuilt from source by offline fixture tailwind-build.mjs */\n${rules.join('\n')}\n`;
fs.mkdirSync(path.dirname(outputCss), { recursive: true });
fs.writeFileSync(outputCss, css);
