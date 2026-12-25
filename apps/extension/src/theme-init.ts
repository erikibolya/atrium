/**
 * Apply the cached Atrium theme before first paint (loaded as a classic script in <head>).
 * Uses the same localStorage key in sidepanel and overlay (same extension origin).
 * Themes match packages/tokens CSS selectors: atrium-dark, atrium-light, atrium-brand,
 * atrium-high-contrast.
 */
const THEME_KEY = "atrium:theme";
const THEMES = ["atrium-dark", "atrium-light", "atrium-brand", "atrium-high-contrast"];

function normalizeTheme(theme: string | null): string {
  if (theme === "light") return "atrium-light";
  if (theme === "dark") return "atrium-dark";
  return theme && THEMES.includes(theme) ? theme : "atrium-dark";
}

function applyTheme(theme: string | null): void {
  const resolved = normalizeTheme(theme);
  document.documentElement.dataset.atriumTheme = resolved;
  document.documentElement.style.colorScheme =
    resolved === "atrium-light" ? "light" : "dark";
}

let savedTheme: string | null = null;
try {
  savedTheme = localStorage.getItem(THEME_KEY);
} catch {
  savedTheme = null;
}
applyTheme(savedTheme);

window.addEventListener("storage", (event) => {
  if (event.key === THEME_KEY) applyTheme(event.newValue);
});
window.addEventListener("atrium:theme-change", ((event: CustomEvent<string>) => {
  applyTheme(event.detail ?? null);
}) as EventListener);
