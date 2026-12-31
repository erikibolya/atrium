import { formatTimecode } from "@atrium/annotations";
import type { ContactSheet } from "../lib/contact-sheet.ts";

export interface ContactSheetLabels {
  show: string;
  hide: string;
  loading: string;
  unavailable: string;
  alt: string;
}

/** Mount in a dedicated container. Dispose when the receipt or connection changes. */
export function mountContactSheet(
  root: HTMLElement, load: () => Promise<ContactSheet>, labels: ContactSheetLabels,
): () => void {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "button contact-sheet-toggle";
  const status = document.createElement("div");
  status.className = "status";
  status.setAttribute("role", "status");
  const figure = document.createElement("figure");
  figure.className = "contact-sheet";
  root.replaceChildren(button, status, figure);
  let generation = 0;
  const current = (request: number) => request === generation && button.parentNode === root && root.isConnected !== false;

  function close(message = "") {
    generation++;
    button.setAttribute("aria-expanded", "false");
    button.textContent = labels.show;
    status.textContent = message;
    figure.hidden = true;
    figure.replaceChildren();
  }
  close();

  async function toggle() {
    if (!current(generation)) return;
    if (!figure.hidden) return close();
    const request = ++generation;
    button.setAttribute("aria-expanded", "true");
    button.textContent = labels.hide;
    status.textContent = labels.loading;
    figure.hidden = false;
    try {
      const sheet = await load();
      if (!current(request)) return;
      if (sheet.state !== "available" || typeof sheet.png !== "string" ||
          sheet.png.length > 4 * Math.ceil(524288 / 3) || sheet.png.length % 4 ||
          !/^iVBORw0KGgo[A-Za-z0-9+/]+={0,2}$/.test(sheet.png) ||
          !Array.isArray(sheet.times) || sheet.times.length !== 4 ||
          !sheet.times.every((t, i, times) => Number.isInteger(t) && t >= 0 && t <= 10_000 &&
            (i === 0 || t > times[i - 1]!))) return close(labels.unavailable);
      const image = document.createElement("img");
      image.setAttribute("alt", labels.alt);
      image.addEventListener("error", () => { if (current(request)) close(labels.unavailable); });
      image.setAttribute("src", `data:image/png;base64,${sheet.png}`);
      const caption = document.createElement("figcaption");
      const times = document.createElement("ol");
      for (const ms of sheet.times) {
        const time = document.createElement("li");
        time.textContent = formatTimecode(ms);
        times.append(time);
      }
      caption.append(times);
      figure.replaceChildren(image, caption);
      status.textContent = "";
    } catch {
      if (current(request)) close(labels.unavailable);
    }
  }
  button.addEventListener("click", toggle);
  return () => {
    generation++;
    button.removeEventListener("click", toggle);
    if (button.parentNode === root) root.replaceChildren();
  };
}
