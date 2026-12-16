/**
 * Atrium Brief message catalogs (EN/CS from day one). The Brief shell is a placeholder for the
 * P8-01 authoring domain; every visible string lives here and Czech is a complete record so
 * missing keys fail typecheck.
 */
import type { BriefLocale } from "./types";

const en = {
  "brief.title": "Atrium Brief",
  "brief.subtitle": "Authoring workspace for briefs, flowcharts and dependency graphs.",
  "brief.phaseBadge": "P8-01",
  "brief.region": "Atrium Brief workspace",
  "brief.connection.aria": "Brief connection status",
  "brief.connection.online": "Online",
  "brief.connection.offline": "Offline",
  "brief.connection.reconnecting": "Reconnecting",
  "brief.connection.unknown": "Status unknown",

  "brief.auth.title": "Sign in to use Atrium Brief",
  "brief.auth.body":
    "Atrium Brief needs a signed-in desktop profile. Sign in from the shell to continue.",
  "brief.offline.title": "Atrium Brief is offline",
  "brief.offline.body":
    "The Atrium server is unreachable. Brief authoring will be available again once the connection is restored.",
  "brief.gate.connectionLabel": "Connection",
  "brief.gate.version": "Version {version}",

  "brief.project.label": "Project",
  "brief.project.none": "No project selected",
  "brief.project.current": "{project}",

  "brief.placeholder.title": "Brief authoring arrives in P8-01",
  "brief.placeholder.body":
    "Atrium Brief is a placeholder window in this build. Structured briefs, flowchart and dependency graphs, approvals and converting selected nodes into tasks or goals are not available yet. Nothing is created, fetched or invented here.",
  "brief.planned.heading": "Planned for P8-01",
  "brief.planned.1": "Structured briefs with human approvals and revision history",
  "brief.planned.2": "Flowchart, dependency and machine graph nodes",
  "brief.planned.3": "Convert selected nodes into linked tasks and goals",
  "brief.noDataNote":
    "No briefs, documents or project data are loaded by this shell. It makes no API calls.",
  "brief.backToHub": "Back to Hub",
  "brief.status.label": "Brief status",
  "brief.status.connection": "Connection: {state}",
  "brief.status.version": "Version {version}",
  "brief.keyboardHint": "Press Tab to reach the available controls. Esc closes dialogs opened by the shell.",
} as const;

export type BriefMessageKey = keyof typeof en;
export type BriefMessageParams = Record<string, string | number>;

const cs: Record<BriefMessageKey, string> = {
  "brief.title": "Atrium Brief",
  "brief.subtitle": "Pracovní prostor pro zadání, vývojové diagramy a grafy závislostí.",
  "brief.phaseBadge": "P8-01",
  "brief.region": "Pracovní prostor Atrium Brief",
  "brief.connection.aria": "Stav připojení Brief",
  "brief.connection.online": "Online",
  "brief.connection.offline": "Offline",
  "brief.connection.reconnecting": "Připojování…",
  "brief.connection.unknown": "Stav neznámý",

  "brief.auth.title": "Pro Atrium Brief se přihlaste",
  "brief.auth.body":
    "Atrium Brief vyžaduje přihlášený profil v aplikaci. Pro pokračování se přihlaste v obalu aplikace.",
  "brief.offline.title": "Atrium Brief je offline",
  "brief.offline.body":
    "Server Atrium není dostupný. Tvorba zadání bude znovu dostupná po obnovení připojení.",
  "brief.gate.connectionLabel": "Připojení",
  "brief.gate.version": "Verze {version}",

  "brief.project.label": "Projekt",
  "brief.project.none": "Není vybrán žádný projekt",
  "brief.project.current": "{project}",

  "brief.placeholder.title": "Tvorba zadání přijde v P8-01",
  "brief.placeholder.body":
    "Atrium Brief je v této sestavě zástupné okno. Strukturovaná zadání, vývojové a závislostní grafy, schvalování ani převod vybraných uzlů na úkoly nebo cíle zatím nejsou dostupné. Zde se nic nevytváří, nenačítá ani nepředstírá.",
  "brief.planned.heading": "Plánováno pro P8-01",
  "brief.planned.1": "Strukturovaná zadání s lidským schvalováním a historií revizí",
  "brief.planned.2": "Uzly vývojových, závislostních a strojových grafů",
  "brief.planned.3": "Převod vybraných uzlů na propojené úkoly a cíle",
  "brief.noDataNote":
    "Tento obal nenačítá žádná zadání, dokumenty ani data projektu. Nevolá žádná API.",
  "brief.backToHub": "Zpět do Hubu",
  "brief.status.label": "Stav Brief",
  "brief.status.connection": "Připojení: {state}",
  "brief.status.version": "Verze {version}",
  "brief.keyboardHint": "Klávesou Tab se dostanete k dostupným prvkům. Esc zavírá dialogy otevřené obalem.",
};

export const BRIEF_CATALOGS: Record<BriefLocale, Record<BriefMessageKey, string>> = {
  en,
  cs,
};

export function interpolateBrief(template: string, params?: BriefMessageParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_match, name: string) => {
    const value = params[name];
    return value === undefined ? `{${name}}` : String(value);
  });
}

export function translateBrief(
  locale: BriefLocale,
  key: BriefMessageKey,
  params?: BriefMessageParams,
): string {
  const safeLocale: BriefLocale = locale === "cs" ? "cs" : "en";
  return interpolateBrief(BRIEF_CATALOGS[safeLocale][key] ?? BRIEF_CATALOGS.en[key], params);
}

export interface BriefI18n {
  locale: BriefLocale;
  t: (key: BriefMessageKey, params?: BriefMessageParams) => string;
}

export function createBriefI18n(locale: BriefLocale): BriefI18n {
  const safeLocale: BriefLocale = locale === "cs" ? "cs" : "en";
  return {
    locale: safeLocale,
    t: (key, params) => translateBrief(safeLocale, key, params),
  };
}
