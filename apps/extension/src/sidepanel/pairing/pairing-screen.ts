/**
 * DOM renderer for the pairing instructions/pairing status card inside the side panel. Uses only
 * safe DOM APIs (`createElement`, `textContent`, `replaceChildren`), never HTML interpolation.
 */
import type { ConnectionConfig } from "../../lib/config.ts";
import type { Language } from "../../lib/i18n.ts";
import { pairingInstructions, pairingScreenModel, type PairingScreenModel } from "./pairing.ts";

export interface PairingScreenElements {
  steps: HTMLElement;
  status: HTMLElement;
}

export interface PairingScreenRenderResult {
  model: PairingScreenModel;
  steps: string[];
}

export function renderPairingScreen(
  elements: PairingScreenElements,
  config: ConnectionConfig,
  language: Language = "en",
): PairingScreenRenderResult {
  const doc = typeof document !== "undefined" ? document : undefined;
  const steps = pairingInstructions(language);
  if (doc) {
    const nodes = steps.map((text, index) => {
      const item = doc.createElement("p");
      item.className = "pairing-step";
      item.setAttribute("role", "listitem");
      item.textContent = `${index + 1}. ${text}`;
      return item;
    });
    elements.steps.replaceChildren(...nodes);
  }
  const model = pairingScreenModel(config, language);
  elements.status.textContent = model.text;
  elements.status.dataset.pairingState = model.state;
  elements.status.dataset.tone = model.tone;
  return { model, steps };
}
