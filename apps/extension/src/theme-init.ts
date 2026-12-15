/**
 * Apply the cached Atrium theme before first paint (loaded as a classic script in <head>).
 * Uses the same localStorage key in sidepanel and overlay (same extension origin).
 */
const THEME_KEY = "atrium:theme";

function applyTheme(theme: string | null): void {
  document.documentElement.dataset.atriumTheme =
    theme === "light" ? "atrium-light" : "atrium-dark";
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
