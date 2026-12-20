// Builds the ActiJobs Brief Workspace v2 data (master portfolio + Admin/Business/Public apps)
// from the BookStack page snapshot and read-only repository scaffold.
//
// Deterministic, offline, no secrets. The resulting workspace is consumed by seed-v2.mjs and
// export-mockups.mjs; screen HTML is generated on demand by desktop wireframe.ts.

import fs from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { demoWorkspace } from "../brief-demo/actijobs-workspace.mjs";
import { renderWireframeHtml } from "../../apps/desktop/src/modules/brief/wireframe.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const bookstack = JSON.parse(fs.readFileSync(path.join(here, "bookstack-pages.json"), "utf8"));
let repoScaffold = null;
try {
  repoScaffold = JSON.parse(fs.readFileSync(path.join(here, "repo-scaffold.json"), "utf8"));
} catch {
  repoScaffold = null;
}
let bookstackStructure = null;
try {
  bookstackStructure = JSON.parse(fs.readFileSync(path.join(here, "bookstack-structure.json"), "utf8"));
} catch {
  bookstackStructure = null;
}

const APP_ORDER = ["admin", "business", "public"];
const APP_META = {
  admin: {
    name: "ActiJobs Admin",
    label: "Admin",
    projectSlug: "actijobs-admin",
    routeBase: "/admin",
    purpose:
      "Administrace celého portálu – tikety, inzerenti, uchazeči, inzerce, účetnictví, promokódy, zprávy, služby, nastavení a číselníky.",
    tech: ".NET 10 · Blazor hybrid (Admin.Client/Admin.Server) · Au.Net.UI · PostgreSQL",
    team:
      "Samostatný tým Adminu (vlastní Atrium subprojekt, loop a brief). Přes cross-app vazby řeší tikety a schvalování pro Business i Public.",
  },
  business: {
    name: "ActiJobs Business",
    label: "Business",
    projectSlug: "actijobs-business",
    routeBase: "/business",
    purpose:
      "Portál pro firmy a inzerenty – registrace, firemní účet, subjekty, inzertní profily, nabídky, inzerce, odpovědi, ceník, nákup služeb a ActiBony.",
    tech: ".NET 10 · Blazor hybrid (Business.Client/Business.Server) · Au.Net.UI · PostgreSQL",
    team:
      "Samostatný tým Businessu (vlastní Atrium subprojekt, loop a brief). Navazuje na Admin (schvalování, tikety, fakturace) a Public (zveřejnění nabídek, odpovědi).",
  },
  public: {
    name: "ActiJobs Public",
    label: "Public",
    projectSlug: "actijobs-public",
    routeBase: "/public",
    purpose:
      "Portál pro uchazeče o práci – registrace a přihlášení, home, hledání, výpis a detail nabídky, odpověď, ActiAgenti, zprávy a účet uchazeče.",
    tech: ".NET 10 · Blazor hybrid (Public.Client/Public.Server) · Au.Net.UI · PostgreSQL",
    team:
      "Samostatný tým Publicu (vlastní Atrium subprojekt, loop a brief). Navazuje na Business (inzerce, odpovědi) a Admin (nahlášení, moderace, identity).",
  },
  cross: {
    name: "ActiJobs – společná platforma",
    label: "Společné",
    routeBase: "/shared",
    purpose: "Sdílená architektura, Au.Net/Au.Net.UI, integrace, identity, překlady a řídicí podklady.",
    tech: ".NET 10 · Au.Net 1.1.44 · PostgreSQL · MongoDB · Redis · Aspire · Infisical",
    team: "Architektonický/integrační tým zastřešující tři nezávislé app týmy.",
  },
};

const SHELF_META = {
  admin: { app: "admin", label: "Admin" },
  business: { app: "business", label: "Business" },
  public: { app: "public", label: "Public" },
  zadani: { app: "cross", label: "Zadání" },
};

const SHELF_DESCRIPTIONS = {
  admin:
    "Administrace ActiJobs – homepage, tikety, inzerenti, uchazeči, inzerce, účetnictví, promokódy, zprávy, nastavení, služby a navigace.",
  business:
    "Firemní portál ActiJobs – registrace, speciální stavy, předstránka a home, ceník, nákup služeb, můj účet, nabídky, odpovědi a podklady.",
  public:
    "Veřejný portál ActiJobs – registrace a přihlášení, home, hledání, nabídky, odpověď, můj účet a nápověda/FAQ.",
  zadani:
    "Zadání a řídicí podklady projektu – přehled/kontext, pravidla spolupráce, otevřené body a nálezy.",
};

const APP_OPEN_QUESTIONS = {
  admin: [
    "Objednávky – chybí funkcionalita.",
    "Zprávy – není dořešené mazání/odvolání zprávy zařazené k odeslání.",
    "Služby – obsah čeká na zadání (Členství, ActiBony, Typy inzercí, Ceníky).",
    "Nastavení – Smluvní dokumenty a Hostované služby (CRON) čekají na zadání; u Států chybí formulář Přidat stát.",
    "Inzerenti – chybí podklady k Členství, Historii účtu a potvrzovacím dialogům.",
    "Tikety – Přidání další firmy chybí podklad; Převzetí již zaregistrované firmy nemá dokončenou Nápovědu.",
    "Navigace adminu – levé menu doloženo jen ve stavu aktivní položky Nastavení; chybí hover, klávesová navigace, responzivita a viditelnost podle rolí.",
    "Profese – chybí potvrzení a výsledková zpráva u úpravy názvu.",
  ],
  business: [
    "Homepage a přihlášení – popis není v podkladech rozpracovaný.",
    "Nastavení účtu – chybí podklad pro změnu hesla a změnu e-mailu.",
    "Nabídky – chybí odkazy u možností podle stavu a kroků průvodce.",
    "Banky, měny a kurzy – rozhodnout, zda data tahat z API.",
    "Události a Zprávy – chybí funkcionalita.",
    "Firmy a subjekty – opravit překlepy a terminologii dle Otevřených bodů.",
    "Nabídky – chybí prázdný stav seznamu; detail nabídky je shodný s knihou Inzerce.",
    "Odpovědi – chybí prázdný stav; počty v tabulkách jsou v mockupu stejné.",
  ],
  public: [
    "Rozcestník Public – přidat položku Zprávy.",
    "Chybí prázdné stavy Odpovědí, Uložených nabídek a ActiAgentů.",
    "Public – Zprávy – výpis míchá relativní a absolutní data; sjednotit formát.",
    "Nastavení účtu – terminologie e-maily vs emaily; rozdílné kategorie e-mailů proti Business.",
    "Hledání – překlepy v podkladech (Znalost cizých jazyků, Dipečer); sjednotit s exportem.",
  ],
  cross: [
    "AiDevBoard – není součástí zadání, pouze doporučený dashboard.",
    "Zadání v Google Docs po převodu do BookStacku označit jako archiv.",
    "Události – vyjasnit, zda zablokování nabídky z Admin tiketu Nahlášený inzerát vytváří samostatnou Business událost.",
    "BookStack obrázky jsou součást zadání – některé screenshopy jsou starší mockupy (např. admin menu Firmy vs. finální Inzerenti); rozhodující je textová specifikace a finální navigace.",
  ],
};

const SHELF_ORDER = ["admin", "business", "public", "zadani"];
const BOOKS = bookstack.books;
const PAGES = BOOKS.flatMap((book) =>
  book.pages.map((page, pageIndex) => ({ ...page, bookSlug: book.slug, bookTitle: book.title, shelf: book.shelf, pageIndex })),
);

function slugPart(value) {
  return String(value ?? "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-zA-Z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .toLowerCase();
}

function clamp(value, limit) {
  const text = String(value ?? "").replace(/\s+/g, " ").trim();
  return text.length > limit ? `${text.slice(0, limit - 1)}…` : text;
}

function uniqueById(items) {
  const seen = new Set();
  return items.filter((item) => {
    if (!item?.id || seen.has(item.id)) return false;
    seen.add(item.id);
    return true;
  });
}

function pageNodeId(page) {
  return `page-${page.bookSlug}-${page.slug}`;
}
function screenIdFor(page) {
  return `screen-${page.bookSlug}-${page.slug}`;
}

// Build lookup of BookStack page links.
const pageByHref = new Map(PAGES.map((page) => [page.href, page]));
const pageByBookAndSlug = new Map(PAGES.map((page) => [`${page.bookSlug}/${page.slug}`, page]));
const pageByTitleLower = new Map(PAGES.map((page) => [page.title.toLowerCase(), page]));

function parseSections(page) {
  const lines = page.text
    .split(/\r?\n/)
    .map((line) => line.replace(/\s+/g, " ").trim())
    .filter(Boolean);
  const headings = (page.headings ?? [])
    .filter((heading) => heading.level > 1)
    .map((heading) => ({ ...heading, text: heading.text.replace(/\s+/g, " ").trim() }));
  const tableRowMap = new Map();
  for (const [tableIndex, table] of (page.tables ?? []).entries()) {
    for (const row of table ?? []) {
      const key = (row ?? []).join("").replace(/\s+/g, " ").trim();
      if (key && !tableRowMap.has(key)) tableRowMap.set(key, tableIndex);
    }
  }
  let headingIndex = 0;
  const sections = [];
  let current = { heading: "", level: 0, lines: [], tableIndices: new Set() };
  const titleHeading = page.title.replace(/\s+/g, " ").trim();
  for (const line of lines) {
    const nextHeading = headingIndex < headings.length ? headings[headingIndex] : null;
    if (nextHeading) {
      const headingText = nextHeading.text;
      if (line === headingText) {
        if (current.heading || current.lines.length || current.tableIndices.size) sections.push(current);
        current = { heading: headingText, level: nextHeading.level, lines: [], tableIndices: new Set(), id: nextHeading.id || "" };
        headingIndex += 1;
        continue;
      }
      if (headingText.length >= 3 && line.startsWith(headingText) && line.length > headingText.length) {
        const remainder = line.slice(headingText.length).trim();
        if (remainder.length >= 4 && (/^[A-ZÁ-Ž„(]/.test(remainder) || /^(Co je vidět|Stav:|Poznámky|Položky|Akce|Možnosti)/i.test(remainder))) {
          if (current.heading || current.lines.length || current.tableIndices.size) sections.push(current);
          current = { heading: headingText, level: nextHeading.level, lines: [remainder], tableIndices: new Set(), id: nextHeading.id || "" };
          headingIndex += 1;
          continue;
        }
      }
    }
    if (tableRowMap.has(line)) {
      current.tableIndices.add(tableRowMap.get(line));
      continue;
    }
    if (!current.heading && (line === titleHeading || (page.headings?.[0] && line === page.headings[0].text))) {
      continue;
    }
    current.lines.push(line);
  }
  if (current.heading || current.lines.length || current.tableIndices.size) sections.push(current);
  return sections;
}

function splitSentences(line) {
  return line
    .split(/(?<=[.!?])\s+(?=[A-ZÁ-Ž„])/)
    .map((part) => part.trim())
    .filter(Boolean);
}

function looksLikeStateHeading(heading) {
  return /^(stavy|stav|stavy a chování|možnosti podle stavu|přihlášený|nepřihlášený|aktivní|neaktivní|pozastavené|prázdný stav|vyplněný stav)/i.test(
    heading.trim(),
  );
}

function extractFields(page) {
  const fields = [];
  const regex = /(?:pole|políčka|položky|položka)\s+([^.;]{3,140})/gi;
  let match;
  while ((match = regex.exec(page.text)) && fields.length < 8) {
    const raw = match[1]
      .replace(/\([^)]*\)/g, " ")
      .replace(/\s+s placeholderem.*$/i, "")
      .replace(/\s+s počítadlem.*$/i, "")
      .replace(/\s+vše povinné.*$/i, "")
      .replace(/\s+a tlačítka.*$/i, "")
      .trim();
    for (const part of raw.split(/,|\s+a\s+/)) {
      const label = part.replace(/\*+/g, "").replace(/^„|“$/g, "").trim();
      if (label.length >= 2 && label.length <= 48 && !/^(tlačít|odkaz|ikona)/i.test(label)) {
        fields.push(label);
      }
    }
  }
  return [...new Set(fields)].slice(0, 6);
}

function extractActions(page) {
  const actions = [];
  const push = (value) => {
    const clean = value.replace(/\s+/g, " ").replace(/^[„“"']|[„“"'.,;:]+$/g, "").trim();
    if (clean.length >= 2 && clean.length <= 44 && !actions.includes(clean)) actions.push(clean);
  };
  const buttonRegex = /tlačítk[ao]?\s+(?:„([^“”]+)“|([A-ZÁ-Ž][\wá-ž/]+(?:\s+[A-ZÁ-Ž][\wá-ž/]+){0,2}))/g;
  let match;
  while ((match = buttonRegex.exec(page.text)) && actions.length < 8) {
    const value = match[1] ?? match[2] ?? "";
    if (value.toLowerCase().includes(" a ")) {
      for (const part of value.split(/\s+a\s+/)) push(part);
    } else {
      push(value);
    }
  }
  const arrowRegex = /→\s*([A-ZÁ-Ž][^.;|]{2,40})/g;
  while ((match = arrowRegex.exec(page.text)) && actions.length < 8) push(match[1]);
  const quotedAfterClick = /(?:kliknutím na|klik na|volbou|tlačítka?)\s+„([^“”]{2,40})“/gi;
  while ((match = quotedAfterClick.exec(page.text)) && actions.length < 8) push(match[1]);
  return actions.slice(0, 8);
}

function extractStates(page, sections) {
  const states = [];
  for (const section of sections) {
    if (section.heading && looksLikeStateHeading(section.heading) && section.lines.length > 0) {
      const first = clamp(section.lines[0].replace(/^stav:\s*/i, ""), 60);
      if (first && section.heading.length <= 36) states.push(section.heading);
      else if (first) states.push(first.slice(0, 28));
    }
  }
  const stateLineRegex = /^Stav:\s*([^.]+)\.?/gim;
  let match;
  while ((match = stateLineRegex.exec(page.text)) && states.length < 6) {
    const value = clamp(match[1], 34);
    if (value && !states.some((state) => state.toLowerCase() === value.toLowerCase())) states.push(value);
  }
  return [...new Set(states)].slice(0, 5);
}

function inferLayout(page, bookSlug, app) {
  const title = page.title.toLocaleLowerCase("cs");
  const book = bookSlug.toLocaleLowerCase("cs");
  const text = page.text.toLocaleLowerCase("cs");
  if (app === "cross") {
    return /otevřené|otevrene|nálezy|nalezy/.test(title) ? "list" : "detail";
  }
  if (app === "public") {
    if (book === "home") return "public_home";
    if (book === "hledani") return "search_modal";
    if (book.startsWith("registrace-a-prihlaseni") || title.includes("přihlášení") || title.includes("registrace")) return "auth";
    if (book === "napoveda-a-faq") return "help";
    if (/modální|modalni|okno|dialog|nahlásit|nahlasit|sdílení|sdileni|telefonní|telefonni|potvrzení|potvrzeni/.test(title) && !/výpis|vypis/.test(title)) return "modal";
    if (/přidání agenta|pridani agenta|úprava agenta|uprava agenta|nastavení agenta|nastaveni agenta|kontaktní údaje|kontaktni udaje|úprava kontaktních|uprava kontaktnich|přihlášení a registrace|změna hesla|zmena hesla|změna e-mailu|zmena e-mailu|změna emailu|zmena emailu|zrušení účtu|zruseni uctu/.test(title)) return "form";
    if (/rozcestník|rozcestnik|nastavení účtu|nastaveni uctu|správa zasílaných|sprava zasilanych|správa zařízení|sprava zarizeni|profil uchazeče|profil uchazece|nastavení agenta|nastaveni agenta/.test(title)) return /nastavení agenta|nastaveni agenta/.test(title) ? "form" : "settings";
    if (/^stavy\b|stavy -|stavy výpisu|stavy vypisu/.test(title)) return "list";
    if (/výběr z actiagenta|vyber z actiagenta/.test(title)) return "detail";
    if (/výpis|vypis|historie|zprávy|zpravy|seznam|poslední|posledni|zobrazené|zobrazene|odpovědi|odpovedi|agenti|actiagenti|uložené|ulozene/.test(title) && !/detail|nastavení|nastaveni|rozes|rozcestník|rozcestnik/.test(title)) return "list";
    if (/detail|odpověď|odpoved|nápověda|napoveda/.test(title) || book === "odpoved") return "detail";
    return "public_shell";
  }
  if (app === "business") {
    if (/předstránka|predstranka|přehled uživatele|členství|clenstvi/.test(title)) return "dashboard";
    if (/pro firmy/.test(title)) return "public_home";
    if (/ceník|cenik|porovnání|porovnani/.test(title)) return "pricing";
    if (/udalosti|událost/.test(title)) return /výpis|vypis/.test(title) ? "list" : "detail";
    if (book === "cenik" && /info a nápověda|info a napoveda/.test(title)) return "modal";
    if (/stavy summary|summary listu/.test(title)) return "list";
    if (book === "podklady" && /odpovědi|odpovedi|výpis|vypis/.test(title)) return "list";
    if (/přidat profil|pridat profil|úprava fakturačních|uprava fakturacnich|název profilu|nazev profilu|logo|firma – změna|firma – zmena|další údaje|dalsi udaje|úprava údajů|uprava udaju/.test(title)) return "form";
    if (/nákup služeb|nakup sluzeb|souhrn|rekapitulace|objednávka|objednavka|offline převod|offline prevod|nabídka na míru|nabidka na miru|průvodce|pruvodce|inzerce|zvýhodnění|zvysovani|zvýhodněni|proces nákupu|proces nakupu/.test(title) && !/stránky|stranky|stavy|podmíněný|podmineny/.test(title)) return "wizard";
    if (/rozcestník|rozcestnik|nastavení účtu|nastaveni uctu/.test(title)) return "settings";
    if (/smazat|zrušení účtu|zruseni uctu|nelze přidat|nelze pridat|nepodařilo se ověřit|nepodarilo se overit|kopírování nabídky|kopirovani nabidky|potvrzující stránka|potvrzujici stranka|podmíněný|podmineny|nepodmíněný|nepodmineny|nedokončená online platba|nedokoncena online platba/.test(title)) return "modal";
    if (/stavy a pravidla|stavy nabídky|stavy nabidky/.test(title)) return "detail";
    if (/nová nabídka|nova nabidka|základní údaje|kde se práce|nastavení a parametry|vzdělání|znalost jazyků|řidičské|mzda a benefity|inzerent a kontakt|popis nabídky|dokončení registrace|vyplnění státu|společnost byla/.test(title)) {
      return /dokončení registrace|vyplnění státu|společnost byla|společnost nebyla/.test(title) ? "wizard" : "form";
    }
    if (/modální|modalni|okno|potvrzení|potvrzeni|smazání|smazani|ukončení|ukonceni|blokace|odblokování|odblokovani|aktivovat|deaktivovat|přidat actibony|prodloužit/.test(title)) return "modal";
    if (/výpis|vypis|seznam|filtry|hledání|hledani|přehled|prehled/.test(title)) return "list";
    if (/detail|náhled|nahled|možnosti|moznosti|správa|nastavení|nastaveni|profil|účet|ucet|faktura|odpověď|odpoved|historie|záznam|zpráva|zpravy/.test(title)) return "detail";
    if (/registrace/.test(title)) return "wizard";
    return /formulář|formular|editor|základní|popis/.test(text.slice(0, 500)) ? "form" : "generic";
  }
  // admin
  if (book === "inzerenti-vap" && /smazaní|smazani/.test(title)) return "list";
  if (book === "sluzby" && /nastavení inzerce|nastaveni inzerce/.test(text)) return "settings";
  if (/homepage/.test(title)) return "dashboard";
  if (/rozcestník|rozcestnik|přehled nastavení|navigace/.test(title)) return "settings";
  if (/nová zpráva|nova zprava|editor zpráv|editor zprav/.test(title)) return "form";
  if (/řady kódů|rady kodu|zprávy k odeslání|zpravy k odeslani|odeslané zprávy|odeslane zpravy/.test(title)) return "list";
  if (/odblokovat nabídku/.test(title)) return "modal";
  if (/smazání|smazani|potvrzovací|potvrzovaci|modální|modalni|okna|potvrzení|potvrzeni/.test(title)) return "modal";
  if (/přidání|pridani|úprava|uprava|tvorba|editor|založení|zalozeni|detailu|nastavení účtu|zmena|změna/.test(title) && !/detail/.test(title) && !/nastavení –|nastavení -|nastavení portálu/.test(title)) return "form";
  if (/výpis|vypis|hledání|hledani|hierarchie|seznam|přehled|prehled|filtry/.test(title)) return "list";
  if (/tikety – |tikety - |inzerce – odpovědi|inzerce - odpovedi|objednávky – stavy|objednavky - stavy|převystavení a dobropis|prevystaveni a dobropis|služby|sluzby|členství|clenstvi|actibony|typy inzercí|typy inzerci|ceníky|ceniky|detail|možnosti|moznosti|nastavení|nastaveni|historie|profil|účtu|uctu|státu|statu|zpráva|zpravy|obsah/.test(title)) return "detail";
  if (/nastavení|nastaveni|státy|staty|banky|měny|meny|kurzy|lokalizace|profese|právní|pravni|obory|dokumenty/.test(`${book} ${title}`)) return "settings";
  return /formulář|formular|pole|vyplňte/.test(text.slice(0, 600)) ? "form" : "generic";
}

function sectionKindFor(heading, layout, app) {
  const h = heading.toLocaleLowerCase("cs");
  if (!heading) return "text";
  if (/související|souvisejici|zadání|zadani/.test(h)) return "text";
  if (/poznámky|poznamky|nálezy|nalezy/.test(h)) return "notice";
  if (/akce|akce a výsledek|chování|chovani|pravidla/.test(h)) return /akce/.test(h) ? "actions" : "list";
  if (/stavy|stav|speciální|specialni|členství|clenstvi/.test(h)) return "cards";
  if (/položky|polozky|možnosti|moznosti|podklady|tlačítka|tlacitka|rychlé funkce|rychle funkce|doporučené|doporucene|zaměstnavatelé|zamestnavatele|sekce formuláře|sekce formular|moduly|karty/.test(h)) return "cards";
  if (/krok|postup|průvodce|pruvodce|wizard/.test(h)) return "wizard_steps";
  if (/taby|taby|záložky|zalozky|přepínače|prepinace/.test(h)) return "tabs";
  if (/tabulka|výpis|vypis|seznam|řádky|radky/.test(h) && layout === "list") return "list";
  if (/formulář|formular|údaje|udaje|pole|fakturační|fakturacni|kontakt|parametry|nastavení a parametry/.test(h) && ["form", "wizard"].includes(layout)) return "form";
  if (/co je vidět|co je videt|základní|popis|přehled|prehled|obsah|text|detail|náhled|nahled/.test(h)) {
    if (layout === "detail" && app !== "public" && /položky|údaje|udaje/.test(h)) return "detail";
    return "text";
  }
  if (/cena|ceny|cenník|cenik|tarif/.test(h)) return "pricing";
  if (/faq|časté dotazy|casté dotazy|otázky/.test(h)) return "faq";
  if (/historie|časová osa|casova osa/.test(h)) return "timeline";
  if (/modální|modalni|dialog|okno|potvrzení|potvrzeni/.test(h)) return "modal";
  return layout === "list" && h.length > 4 ? "list" : "text";
}

function cleanSectionLines(lines) {
  return lines
    .map((line) => line.replace(/\s+/g, " ").trim())
    .filter((line) => line.length > 0 && !/^Související$/i.test(line));
}

const WAITING_PATTERN = /čeká na zadání|čeká na podklad|chodí podklad|doplnit|placeholder|DOPLNIT|není dořešen|chybí podklad/i;

function curatedScaffoldRoute(app, bookSlug, page) {
  const title = page.title.toLocaleLowerCase("cs");
  if (app === "public") {
    if (bookSlug === "home") return "/";
    if (bookSlug === "hledani") return "/hledani";
    if (bookSlug.startsWith("registrace-a-prihlaseni")) return /přihlášení|prihlaseni/.test(title) ? "/prihlaseni" : "/registrace";
    if (bookSlug === "nabidky") {
      if (/detail inzerenta|detail-inzerenta|inzerenta/.test(title)) return null;
      return /detail|náhled|nahled/.test(title) ? "/nabidka/{AdvertisementId:long}" : "/hledani";
    }
    if (bookSlug === "odpoved") return "/nabidka/{AdvertisementId:long}";
    if (bookSlug === "muj-ucet-oX5") {
      if (/změna hesla|zmena hesla/.test(title)) return "/ucet/nastaveni/zmena-hesla";
      if (/změna e-mailu|zmena e-mailu|změna emailu|zmena emailu/.test(title)) return "/ucet/nastaveni/zmena-emailu";
      if (/zrušení účtu|zruseni uctu/.test(title)) return "/ucet/nastaveni/zrusit-ucet";
      if (/přidání agenta|pridani agenta/.test(title)) return "/ucet/agenti/novy";
      if (/úprava agenta|uprava agenta|nastavení agenta|nastaveni agenta/.test(title)) return "/ucet/agenti/aktualizace/{AgentId:int}";
      if (/actiagent|výpis/.test(title) && /agent/.test(title)) return "/ucet/agenti";
      if (/nastavení|nastaveni|správa|rozez|rozcestník|zrušení|zruseni/.test(title)) return "/ucet/nastaveni";
      return "/ucet";
    }
    return null;
  }
  if (app === "business") {
    if (bookSlug === "registrace") return "/registrace";
    if (bookSlug === "predstrankapro-firmy-a-home") {
      if (/předstránka|predstranka|pro firmy/.test(title)) return "/";
      if (/přihlášení|prihlaseni/.test(title)) return "/prihlaseni";
      return "/ucet";
    }
    if (bookSlug === "nabidky-4To") {
      if (/výpis|vypis|stavy|filtry|blokované|blokovane|blokace|odblokování|odblokovani/.test(title)) return "/nabidky/{PreselectedOfferState:int?}";
      if (/nová nabídka|nova nabidka|základní údaje|zakladni udaje|kde se práce|nastavení a parametry|nastaveni a parametry|vzdělání|vzdelani|znalost jazyků|znalost jazyku|řidičské|ridicske|mzda a benefity|inzerent a kontakt|popis nabídky|modální okna|modalni okna/.test(title)) return "/nabidky/vlozit/{OfferId:long?}";
      if (/zvýhodnění|zvysovani|zvyhodneni/.test(title)) return "/nabidky/aktualizace/{OfferId:long}/zvýhodněni";
      if (/inzerce/.test(title)) return "/nabidky/inzerovat/{OfferId:long}";
      return "/nabidky";
    }
    if (bookSlug === "odpovedi-8NE") return "/odpovedi/{OfferId:long?}/{AdvertisementId:long?}";
    if (bookSlug === "nakup-sluzeb") return /nedokončená|nedokoncena|offline|stav/.test(title) ? "/ucet/stav-objednavky" : "/ucet/objednavka-sluzeb";
    if (bookSlug === "muj-ucet-sUe") {
      if (/událost|udalost/.test(title)) return "/ucet";
      if (/nový uživatel|novy uzivatel/.test(title)) return "/ucet/uzivatele/pridani";
      if (/uživatel|uzivatele/.test(title)) return "/ucet/uzivatele";
      if (/objednávk|objednavk/.test(title)) return "/ucet/objednavky";
      if (/faktura/.test(title)) return "/ucet/firmy-udaje";
      if (/actibon|peněženk|penezenk/.test(title)) return "/ucet/penezenka";
      if (/zrušení účtu|zruseni uctu/.test(title)) return "/ucet/nastaveni/zrusit-ucet";
      if (/nastavení účtu|nastaveni uctu/.test(title)) return "/ucet/nastaveni";
      if (/logo|inzertní profil|inzertni profil|profil|firma – změna|firma – zmena|název profilu|nazev profilu|další údaje|dalsi udaje/.test(title)) return "/profily-zamestnavatele/detail";
      return "/ucet";
    }
    return null;
  }
  if (app === "admin") {
    if (bookSlug === "homepage") return "/dashboard";
    if (bookSlug === "tikety-r16") return "/tikety";
    if (bookSlug === "inzerenti-vap") {
      if (/actibony|actibon/.test(title)) return "/firmy/detail/{AccountId:int}/actibony";
      if (/faktura/.test(title)) return "/firmy/detail/{AccountId:int}/fakturacni-udaje";
      if (/členství|clenstvi/.test(title)) return "/firmy/detail/{AccountId:int}/clenstvi";
      if (/objednávky|objednavky|doklady|transakce|účetnictví|ucetnictvi|výpis účtu|vypis uctu/.test(title)) return "/firmy/detail/{AccountId:int}/objednavky-a-faktury";
      if (/nabídky|nabidky|inzerce|inzerentní|inzerentni/.test(title) && /detail|možnosti|moznosti|nabídky|nabidky|inzerce|historie/.test(title)) return "/firmy/detail/{AccountId:int}/nabidky/{PreselectedOfferState:int?}";
      if (/uživatel|uzivatele/.test(title)) return "/firmy/detail/{UserId}";
      return "/firmy";
    }
    if (bookSlug === "uchazeci") return "/uzivatele";
    if (bookSlug === "inzerce") return "/inzerce";
    if (bookSlug === "ucetnictvi") return "/platby";
    if (bookSlug === "promokody") return /tvorba/.test(title) ? "/promo/vytvorit/{Id:long?}" : "/promo";
    if (bookSlug === "sluzby") {
      if (/členství|clenstvi/.test(title)) return "/editace-polozek/clenstvi-inzerce-actibony-ceniky/editace-clenstvi";
      if (/typy inzercí|typy inzerci/.test(title)) return "/editace-polozek/clenstvi-inzerce-actibony-ceniky/editace-typu-inzerci";
      if (/ceníky|ceniky/.test(title)) return "/editace-polozek/clenstvi-inzerce-actibony-ceniky/cenik-inzerci/{SupportedCountryId:int}";
      if (/actibony/.test(title)) return "/editace-polozek/clenstvi-inzerce-actibony-ceniky/editace-cenik-balicku-actibonu/{SupportedCountryId:int}";
      return "/editace-polozek/clenstvi-inzerce-actibony-ceniky";
    }
    if (bookSlug === "nastaveni-O0t") {
      if (/^firmy$|firmy –|firmy -/.test(title)) return "/editace-polozek/nastaveni-firem";
      if (/banky|banka/.test(title)) return "/nastaveni/banky";
      if (/státy|staty/.test(title)) return "/nastaveni/staty/{SupportedCountryId:int?}";
      if (/profese|kategorie/.test(title)) {
        if (/detail-profese|detail profese|detail profes/.test(title)) return "/editace-polozek/profese-kategorie/hierarchie-profesi-a-kategorii/{ParrentId:int}/detail-profese/{Id:int}/";
        if (/detail-kategorie|detail kategorie/.test(title)) return "/editace-polozek/profese-kategorie/hierarchie-profesi-a-kategorii/detail-kategorie/{Id:int}/{ParrentId:int?}";
        if (/přidání|pridani/.test(title)) return "/editace-polozek/profese-kategorie/hierarchie-profesi-a-kategorii/{Id:int?}";
        if (/preklady|překlady/.test(title)) return "/editace-polozek/profese-kategorie/preklady-profesi-a-kategorii";
        return "/editace-polozek/profese-kategorie/vypis-profesi-a-kategorii";
      }
      if (/právní formy|pravni formy/.test(title)) return "/editace-polozek/nastaveni-firem/pravni-formy";
      if (/obory činností|obory cinnosti/.test(title)) return "/editace-polozek/nastaveni-firem/kategorie-firem";
      return "/nastaveni";
    }
    if (bookSlug === "navigace-adminu") return /datové zdroje|datove zdroje/.test(title) ? "/editace-polozek" : "/nastaveni";
    return null;
  }
  return null;
}

function findRazorPageForRoute(app, route) {
  if (!route || !repoScaffold?.ui?.razor_pages) return null;
  const project = app === "admin" ? "Admin.Client" : app === "business" ? "Business.Client" : "Public.Client";
  return (
    repoScaffold.ui.razor_pages.find(
      (page) =>
        page.project === project &&
        (page.route === route || (Array.isArray(page.routes) && page.routes.includes(route))),
    ) ?? null
  );
}

function buildScreenForPage(page, app, bookSlug) {
  const parsed = parseSections(page);
  const intro = parsed.find((section) => !section.heading)?.lines.join(" ") ?? "";
  const contentSections = parsed.filter((section) => section.heading);
  const layout = inferLayout(page, bookSlug, app);
  const actions = extractActions(page);
  const states = extractStates(page, parsed);
  const fields = ["form", "wizard"].includes(layout) ? extractFields(page) : [];
  const sections = [];
  const sectionByHeading = new Map();
  let sectionCounter = 1;
  const nextId = () => `sec-${sectionCounter++}`;

  const summaryText = clamp(intro || contentSections[0]?.lines.join(" ") || page.title, 360);
  if (layout === "public_home") {
    sections.push({
      id: nextId(),
      kind: "hero",
      title: "Vyberte si z aktuálních nabídek práce",
      text: summaryText,
      actions: ["Hledat práci", "Všechny nabídky"],
    });
  }

  const usedHeadings = new Set();
  for (const section of contentSections.slice(0, 14)) {
    const heading = section.heading.replace(/\s+/g, " ").trim();
    if (!heading || /^související$/i.test(heading) || usedHeadings.has(heading)) continue;
    usedHeadings.add(heading);
    const lines = cleanSectionLines(section.lines).filter((line) => line !== heading);
    const structuredTables = [...(section.tableIndices ?? [])]
      .map((tableIndex) => page.tables?.[tableIndex])
      .filter((table) => Array.isArray(table) && table.length > 0);
    if (lines.length === 0 && structuredTables.length === 0) continue;
    let kind = sectionKindFor(heading, layout, app);
    if (looksLikeStateHeading(heading) && !/^(stavy|stav)\b/i.test(heading)) {
      kind = "text";
    } else if (kind === "text" && lines.length >= 2 && lines.every((line) => line.length <= 180)) {
      kind = "list";
    }
    const items = lines.filter((line) => line.length <= 240).slice(0, 10).map((line) => clamp(line, 220));
    const text = lines.join(" ").trim();
    const sectionSpec = {
      id: nextId(),
      kind: structuredTables.length > 0 ? "table" : kind,
      title: clamp(heading, 80),
    };
    if (structuredTables.length > 0) {
      const table = structuredTables[0].map((row) =>
        (Array.isArray(row) ? row : [String(row ?? "")]).map((cell) => clamp(cell, 180)),
      );
      sectionSpec.table = {
        headers: (table[0] ?? []).slice(0, 8),
        rows: table.slice(1),
      };
      if (lines.length > 0) sectionSpec.text = clamp(text, 360);
      sections.push(sectionSpec);
      sectionByHeading.set(heading, sectionSpec.id);
      continue;
    }
    if (kind === "form") {
      const extracted = extractFields({ text: lines.join(" ") });
      sectionSpec.fields = [...new Set([...(extracted.length ? extracted : []), ...fields])].slice(0, 8);
      if (sectionSpec.fields.length === 0) sectionSpec.fields = items.slice(0, 6);
      sectionSpec.text = clamp(text, 280);
    } else if (["list", "table", "cards", "actions", "tabs", "timeline"].includes(kind)) {
      sectionSpec.items = items.length ? items : [clamp(text, 200)];
      if (kind === "actions") sectionSpec.actions = items.slice(0, 5);
    } else if (kind === "detail") {
      sectionSpec.items = items.length ? items : [clamp(text, 200)];
    } else if (kind === "faq" || kind === "pricing" || kind === "wizard_steps") {
      sectionSpec.items = items.length ? items : lines.slice(0, 8);
    } else {
      sectionSpec.text = clamp(text, 360);
      if (items.length > 1 && items.length <= 8) sectionSpec.items = items;
    }
    sections.push(sectionSpec);
    sectionByHeading.set(heading, sectionSpec.id);
  }

  if (fields.length > 0) {
    sections.push({
      id: nextId(),
      kind: "form",
      title: "Formulářové prvky (ze zadání)",
      fields,
      actions: actions.length ? actions.slice(0, 5) : ["Uložit", "Zpět"],
    });
  }

  // Sparse pages (mostly intro prose, e.g. Business dashboard states) still deserve a readable
  // wireframe: pull actual lists from parentheses in the source text and add clearly-labelled
  // sample layout blocks only when the page gives no block structure.
  if (sections.length < 2) {
    const groups = [];
    const groupRegex = /\(([^()]{6,180})\)/g;
    let groupMatch;
    while ((groupMatch = groupRegex.exec(summaryText)) && groups.length < 4) {
      const items = groupMatch[1]
        .split(/,|;|\s+a\s+/)
        .map((item) => item.trim())
        .filter((item) => item.length >= 2 && item.length <= 60);
      if (items.length >= 2) groups.push(items);
    }
    for (const items of groups) {
      sections.push({
        id: nextId(),
        kind: layout === "dashboard" ? "cards" : "list",
        title: layout === "dashboard" ? "Bloky obrazovky (ze zadání)" : "Položky (ze zadání)",
        items,
      });
    }
    if (sections.length < 2 && layout === "dashboard") {
      sections.push({
        id: nextId(),
        kind: "stats",
        title: "Přehled (vzorová data statického náčrtu)",
        items: ["Aktivní nabídky | 8", "Koncepty | 4", "Odpovědi | 48", "ActiBony | 12 000 AB"],
      });
      sections.push({
        id: nextId(),
        kind: "cards",
        title: "Rychlé akce",
        items: ["Nová nabídka – vytvořit nabídku", "Nezobrazené odpovědi – čekají na zpracování", "Dobít ActiBony – peněženka účtu"],
      });
    } else if (sections.length < 2 && ["list", "public_shell"].includes(layout)) {
      sections.push({
        id: nextId(),
        kind: "list",
        title: "Výpis (vzorová data statického náčrtu)",
        items: ["Položka 1 – Aktivní", "Položka 2 – Koncept", "Položka 3 – Ke schválení"],
      });
    } else if (sections.length < 2 && ["form", "wizard"].includes(layout)) {
      sections.push({
        id: nextId(),
        kind: "form",
        title: "Formulář (vzorové rozmístění statického náčrtu)",
        fields: ["Název", "Popis", "Stav", "Poznámka"],
        actions: actions.length ? actions.slice(0, 4) : ["Uložit", "Zpět"],
      });
    } else if (sections.length < 2 && ["detail", "settings"].includes(layout)) {
      sections.push({
        id: nextId(),
        kind: "detail",
        title: "Detaily (vzorové rozmístění statického náčrtu)",
        items: ["Stav | Aktivní", "Vytvořeno | 25. 11. 2026", "Poslední změna | 20. 12. 2026"],
      });
    }
  }

  const fallbackActions = {
    admin:
      layout === "form"
        ? ["Uložit", "Zpět"]
        : layout === "modal"
          ? ["Potvrdit", "Zrušit"]
          : layout === "settings"
            ? ["Uložit nastavení", "Zpět"]
            : layout === "detail"
              ? ["Možnosti", "Zpět"]
              : layout === "dashboard"
                ? ["Přehled", "Nastavení"]
                : layout === "list"
                  ? ["Filtry", "Hledat"]
                  : ["Zpět"],
    business:
      layout === "form" || layout === "wizard"
        ? ["Pokračovat", "Uložit koncept"]
        : layout === "pricing"
          ? ["Vybrat členství", "Porovnat tarify"]
          : layout === "dashboard"
            ? ["Nová nabídka", "Zobrazit odpovědi"]
            : layout === "modal"
              ? ["Potvrdit", "Zrušit"]
              : layout === "detail"
                ? ["Upravit", "Zpět"]
                : layout === "settings"
                  ? ["Uložit změny", "Zpět"]
                  : layout === "list"
                    ? ["Filtry", "Hledat"]
                    : ["Zpět"],
    public:
      layout === "public_home"
        ? ["Hledat práci", "Všechny nabídky"]
        : layout === "search_modal"
          ? ["Zobrazit nabídky", "Uložit hledání"]
          : layout === "auth"
            ? ["Přihlásit se", "Registrovat se"]
            : layout === "detail"
              ? ["Odpovědět", "Uložit nabídku"]
              : layout === "list"
                ? ["Filtry", "Hledat"]
                : layout === "settings"
                  ? ["Uložit nastavení", "Zpět"]
                  : layout === "form"
                    ? ["Uložit", "Zpět"]
                    : layout === "modal"
                      ? ["Potvrdit", "Zrušit"]
                      : ["Zpět"],
  };
  const finalActions = (actions.length ? actions : fallbackActions[app] ?? ["Pokračovat"]).slice(0, 8);

  if (sections.length < 2) {
    sections.push({
      id: nextId(),
      kind: "notice",
      title: "Poznámka",
      text: page.textLength < 120 ? "Stránka je v BookStacku zatím pouze založená – obsah čeká na doplnění." : "Obrazovka vychází z BookStack stránky; detaily jsou uvedené v logickém kroku.",
    });
  }

  const curatedRoute = curatedScaffoldRoute(app, bookSlug, page);
  const scaffoldRazor = findRazorPageForRoute(app, curatedRoute);
  const sourceRefs = [
    { kind: "bookstack", label: `BookStack: ${page.title}`, url: page.url },
    { kind: "repository", label: `Scaffold ${APP_META[app].name}`, path: appLayoutPath(app) },
  ];
  if (scaffoldRazor) {
    sourceRefs.push({
      kind: "repository",
      label: `Razor: ${scaffoldRazor.path}`,
      path: scaffoldRazor.path,
      note: curatedRoute ?? undefined,
    });
  }
  const scaffoldNote = scaffoldRazor
    ? `Scaffold route: ${curatedRoute} (${scaffoldRazor.path}${scaffoldRazor.components?.length ? `; komponenty: ${scaffoldRazor.components.slice(0, 4).join(", ")}` : ""})`
    : "";
  const imageRefs = (page.images ?? []).map(
    (image) => `${clamp(image.alt || "screenshot", 60)} | ${image.src}`,
  );

  const notesLine = contentSections.filter((section) => /^poznámky$/i.test(section.heading)).flatMap((section) => section.lines).join(" ");
  const hasWaiting = WAITING_PATTERN.test(`${page.title} ${page.text.slice(0, 800)}`);

  const screen = {
    id: screenIdFor(page),
    app_key: app,
    route: scaffoldRazor && curatedRoute ? curatedRoute : `/${app}/${bookSlug}/${page.slug}`,
    title: page.title,
    summary: summaryText,
    layout,
    book_slug: bookSlug,
    page_slug: page.slug,
    sections,
    actions: finalActions,
    states: states.length ? states : undefined,
    notes: [notesLine ? clamp(notesLine, 260) : hasWaiting ? "V podkladech je otevřený bod / čeká na doplnění." : "", scaffoldNote].filter(Boolean).join(" · ").slice(0, 520) || undefined,
    source_refs: sourceRefs,
    image_refs: imageRefs,
    nav_key: app === "admin" ? page.bookSlug : undefined,
  };
  return { screen, layout, sections, finalActions, states, parsed, hasWaiting, sectionByHeading };
}

function appLayoutPath(app) {
  if (app === "admin") return "Admin.Client/Layouts/MainLayout.razor";
  if (app === "business") return "Business.Server/Components/App.razor";
  if (app === "public") return "Public.Client/App.razor";
  return "Blazor/Components/Layout/AuFooter.razor";
}

function sourceRefLabelForHeading(page, heading) {
  return `BookStack: ${page.title}${heading ? ` · ${clamp(heading, 60)}` : ""}`;
}

function actionTitleForSentence(sentence, heading) {
  const clean = sentence.replace(/^Co je vidět:\s*/i, "").replace(/^Stav:\s*/i, "").trim();
  const arrow = clean.match(/^(.{6,90}?)\s*→\s*(.{3,90})$/);
  if (arrow) {
    const left = arrow[1].replace(/^Klik(?:nutím)? na\s+/i, "Klik: ").replace(/^Volbou\s+/i, "Volba: ");
    return clamp(`${left} → ${arrow[2]}`, 104);
  }
  const clickOpen = clean.match(/Kliknutím na\s+([^,.;]{2,48})\s+se otevře\s+([^,.;]{2,56})/i);
  if (clickOpen) return clamp(`Klik: ${clickOpen[1]} → ${clickOpen[2]}`, 104);
  const button = clean.match(/tlačítk[ao]?\s+(?:„([^“”]{2,40})“|([A-ZÁ-Ž][\wá-ž/]+(?:\s+[A-ZÁ-Ž][\wá-ž/]+){0,2}))/);
  if (button) return clamp(`Tlačítko ${button[1] ?? button[2]}`, 80);
  const volba = clean.match(/^Volbou\s+([^,.;]{2,80})/i);
  if (volba) return clamp(`Volba: ${volba[1]}`, 100);
  if (heading && clean.length > 96) return clamp(`${heading}: ${clean}`, 100);
  return clamp(clean, 100);
}

function normalizeAnchorText(value) {
  return String(value ?? "").replace(/\s+/g, " ").trim().toLowerCase();
}

const ITEM_ANCHOR_KINDS = new Set([
  "cards",
  "tiles",
  "menu",
  "options",
  "detail",
  "kv",
  "list",
  "table",
  "rows",
  "tabs",
  "timeline",
  "faq",
  "accordion",
  "pricing",
  "modal",
  "dialog",
  "wizard_steps",
  "stats",
  "metrics",
]);

function findCandidateAnchor(sectionSpec, candidate) {
  if (!sectionSpec || !ITEM_ANCHOR_KINDS.has(sectionSpec.kind)) return null;
  const candidateText = normalizeAnchorText(candidate.text);
  const candidateTitle = normalizeAnchorText(candidate.title);
  const candidateHeading = normalizeAnchorText(candidate.heading);
  const needles = [candidateTitle, candidateText]
    .filter((value) => value.length >= 8)
    .map((value) => value.slice(0, Math.min(value.length, 40)));
  if (Array.isArray(sectionSpec.table?.rows)) {
    const rowLimit = Math.min(sectionSpec.table.rows.length, 12);
    for (let rowIndex = 0; rowIndex < rowLimit; rowIndex += 1) {
      const cells = Array.isArray(sectionSpec.table.rows[rowIndex]) ? sectionSpec.table.rows[rowIndex] : [];
      const rowText = normalizeAnchorText(cells.join(" "));
      if (!rowText) continue;
      const firstCell = normalizeAnchorText(cells[0]);
      const hitTitle =
        candidateTitle.length >= 6 &&
        (rowText.includes(candidateTitle.slice(0, 24)) ||
          firstCell === candidateTitle ||
          (firstCell.length >= 6 && candidateTitle.includes(firstCell.slice(0, 24))));
      const hitText = needles.some((needle) => rowText.includes(needle.slice(0, 26)));
      const hitHeading = candidateHeading.length >= 4 && firstCell === candidateHeading;
      if (hitTitle || hitText || hitHeading) return `${sectionSpec.id}-row-${rowIndex}`;
    }
  }
  if (Array.isArray(sectionSpec.items)) {
    const itemLimit = Math.min(sectionSpec.items.length, 12);
    for (let itemIndex = 0; itemIndex < itemLimit; itemIndex += 1) {
      const itemText = normalizeAnchorText(sectionSpec.items[itemIndex]);
      if (itemText.length < 6) continue;
      const hitTitle =
        candidateTitle.length >= 6 &&
        (itemText.includes(candidateTitle.slice(0, 24)) ||
          candidateTitle.includes(itemText.slice(0, 24)));
      const hitText = needles.some(
        (needle) => needle.length >= 10 && itemText.includes(needle.slice(0, 26)),
      );
      if (hitTitle || hitText) return `${sectionSpec.id}-item-${itemIndex}`;
    }
  }
  return null;
}

function disambiguateCandidateTitles(candidates) {
  const counts = new Map();
  for (const candidate of candidates) {
    const key = normalizeAnchorText(candidate.title);
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const used = new Set();
  const result = [];
  for (const candidate of candidates) {
    const key = normalizeAnchorText(candidate.title);
    const duplicate = (counts.get(key) ?? 0) > 1;
    let base = candidate.title;
    if (duplicate) {
      const heading = clamp(normalizeAnchorText(candidate.heading || candidate.sourceHeading), 44);
      base = clamp(heading ? `${candidate.title} – ${candidate.heading || candidate.sourceHeading}` : candidate.title, 104);
    }
    let title = base;
    let suffix = 2;
    while (used.has(normalizeAnchorText(title))) {
      title = clamp(`${base} (${suffix})`, 104);
      suffix += 1;
    }
    used.add(normalizeAnchorText(title));
    result.push(title === candidate.title ? candidate : { ...candidate, title });
  }
  return result;
}

function extractPageActionCandidates(page, parsed, screenInfo) {
  const candidates = [];
  const seen = new Set();
  const skipHeadings = /^(související|souvisejici|zadání|zadani)$/i;
  const add = (sentence, heading, kindHint) => {
    const clean = sentence.replace(/\s+/g, " ").replace(/^[-•]\s*/, "").trim();
    if (clean.length < 16 || /^https?:\/\//i.test(clean)) return;
    // Documentation meta-notes belong in open questions, not in the clickable function tree.
    if (/^(Stav dokumentace|Stav k \d|Poznámky:|Terminologie|Odkaz doplníme)/i.test(clean)) return;
    if (/v podkladech (je|chybí|není)|v mockupu (je|chybí|není)|chybí (podklad|obrazovka|stav|funkcionalita)|stránka zatím/i.test(clean)) return;
    const key = clean.toLowerCase();
    if (seen.has(key)) return;
    seen.add(key);
    const looksRule = /musí|nesmí|pouze pokud|podmínk|validac|chybov|nelze|povinn|pravidlo|maximálně|nejméně|nejvýše/i.test(clean);
    const looksAction = /klik|kliknut|tlačítk|odkaz|otevř|přejde|přesune|zobraz|vyber|zadá|vyplní|ulož|odešl|potvrd|přidá|uprav|smaž|zablok|odblok|aktiv|deaktiv|publik|odpublik|zamkn|odemkn|nahraj|stáhni|export|import|přihlás|odhlás|registr|vyhled|filtruj|seřaď|přepn|→/i.test(clean);
    const looksState = /^stav:|^stavy?\b/i.test(clean);
    if (!looksRule && !looksAction && !looksState) return;
    let kind = kindHint || (looksState ? "state" : looksRule ? "rule" : "action");
    candidates.push({
      text: clamp(clean, 320),
      title: actionTitleForSentence(clean, heading),
      heading: heading ? clamp(heading, 70) : "",
      kind,
      sourceHeading: heading || "",
    });
  };

  const intro = parsed.find((section) => !section.heading)?.lines.join(" ") ?? "";
  for (const sentence of splitSentences(intro)) add(sentence, "", undefined);

  for (const section of parsed.filter((section) => section.heading)) {
    if (skipHeadings.test(section.heading.trim())) continue;
    const isStateBlock = looksLikeStateHeading(section.heading);
    for (const line of section.lines) {
      if (line.length < 8) continue;
      const pieces = splitSentences(line);
      for (const piece of pieces) {
        if (piece.length > 340) {
          for (const sentence of piece.split(/(?<=[.;])\s+/)) add(sentence, section.heading, undefined);
        } else {
          add(piece, section.heading, isStateBlock && piece.length < 160 && /^Stav:/.test(piece) ? "state" : undefined);
        }
      }
      if (isStateBlock && section.lines.length > 0 && /^[A-ZÁ-Ž][^.:]{2,50}$/.test(line.trim())) {
        // state heading itself
      }
    }
    if (isStateBlock && section.lines.length > 0) {
      const firstLine = clamp(section.lines[0], 140);
      if (firstLine.length >= 8) {
        candidates.push({
          text: firstLine,
          title: clamp(section.heading, 100),
          heading: clamp(section.heading, 70),
          kind: "state",
          sourceHeading: section.heading,
        });
      }
    }
  }
  // cap per page to stay bounded while keeping good coverage
  return candidates.slice(0, 20);
}

function buildBookstackModel() {
  const nodes = [];
  const edges = [];
  const screens = [];
  const screenStats = { htmlBytes: [], missingFields: 0 };
  const actionCandidatesByPage = new Map();
  const pageNodeIds = new Set();

  // App roots
  for (const app of APP_ORDER) {
    nodes.push({
      id: `${app}-root`,
      app_key: app,
      kind: "app",
      title: APP_META[app].name,
      summary: APP_META[app].purpose,
      detail: `${APP_META[app].purpose}\n${APP_META[app].team}`,
      route: APP_META[app].routeBase,
      status: "documented",
      source_refs: [
        { kind: "repository", label: `Aplikace ${APP_META[app].name}`, path: appLayoutPath(app) },
      ],
      order: APP_ORDER.indexOf(app),
    });
  }
  nodes.push({
    id: "portfolio-root",
    app_key: "cross",
    kind: "portfolio",
    title: "ActiJobs – portfoliové zadání",
    summary:
      "ActiJobs se skládá ze tří na sebe navazujících aplikací (Admin, Business, Public) nad sdílenou platformou Au.Net/Au.Net.UI. Každá aplikace má vlastní subprojekt, tým, brief a mockupy; cross-app kroky jsou propojené.",
    detail:
      "Master brief zastřešuje architekturu a cross-app toky. App briefy (Admin, Business, Public) obsahují detailní funkční pavouk, screen specifikace a statické HTML náčrty. BookStack zdroj: 29 knih / 299 stránek / 1393 obrázků; repo scaffold: 40 entit, 384 controller akcí, 116 Razor stránek.",
    status: "documented",
    source_refs: [
      { kind: "repository", label: "Repo ActiJobs (read-only scaffold)", path: "D:\\dev\\ActiJobs" },
      { kind: "bookstack", label: "BookStack – všechny police", url: "https://bookstack.vpn.actijobs.com" },
    ],
    order: 0,
  });

  for (const shelf of SHELF_ORDER) {
    const shelfApp = SHELF_META[shelf].app;
    const shelfBooks = BOOKS.filter((book) => book.shelf === shelf);
    const pageCount = shelfBooks.reduce((total, book) => total + book.page_count, 0);
    const node = {
      id: `shelf-${shelf}`,
      parent_id: shelfApp === "cross" ? undefined : `${shelfApp}-root`,
      app_key: shelfApp,
      kind: "shelf",
      title: `BookStack police: ${SHELF_META[shelf].label}`,
      summary: `${shelfBooks.length} knih · ${pageCount} stránek · ${shelfBooks.reduce((a, b) => a + b.pages.reduce((x, p) => x + p.images.length, 0), 0)} obrázků`,
      detail: `${SHELF_DESCRIPTIONS[shelf]}\nBookStack: https://bookstack.vpn.actijobs.com/shelves/${shelf}`,
      status: shelf === "zadani" ? "documented" : "partial",
      source_refs: [{ kind: "bookstack", label: `BookStack police ${SHELF_META[shelf].label}`, url: `https://bookstack.vpn.actijobs.com/shelves/${shelf}` }],
      order: SHELF_ORDER.indexOf(shelf),
    };
    if (!node.parent_id) delete node.parent_id;
    nodes.push(node);
  }

  for (const book of BOOKS) {
    const app = SHELF_META[book.shelf]?.app ?? "cross";
    const firstIntro = book.pages[0]?.text.split(/\r?\n/).map((s) => s.trim()).find((s) => s.length > 40) ?? "";
    nodes.push({
      id: `book-${book.slug}`,
      parent_id: `shelf-${book.shelf}`,
      app_key: app,
      kind: "book",
      title: `BookStack kniha: ${book.title}`,
      summary: `${book.page_count} stránek`,
      detail: `${clamp(firstIntro, 300)}\nBookStack: https://bookstack.vpn.actijobs.com/books/${book.slug}`,
      status: "documented",
      source_refs: [{ kind: "bookstack", label: `BookStack kniha ${book.title}`, url: `https://bookstack.vpn.actijobs.com/books/${book.slug}` }],
      order: book.page_count,
    });
  }

  for (const page of PAGES) {
    const app = SHELF_META[page.shelf]?.app ?? "cross";
    const info = buildScreenForPage(page, app, page.bookSlug);
    const screen = info.screen;
    const rendered = renderWireframeHtml(screen, { appName: APP_META[app]?.name, highlightLabel: "" });
    const bytes = new TextEncoder().encode(rendered).length;
    screenStats.htmlBytes.push(bytes);
    screens.push(screen);

    const pid = pageNodeId(page);
    pageNodeIds.add(pid);
    const pageNode = {
      id: pid,
      parent_id: `book-${page.bookSlug}`,
      app_key: app,
      kind: "page",
      title: page.title,
      summary: screen.summary,
      detail: [
        clamp(info.parsed.find((section) => !section.heading)?.lines.join(" ") ?? "", 420),
        info.parsed.filter((section) => section.heading).map((section) => section.heading).slice(0, 10).join(" · "),
      ]
        .filter(Boolean)
        .join("\n"),
      route: screen.route,
      status: info.hasWaiting ? "needs_decision" : page.textLength < 140 ? "partial" : "documented",
      screen_id: screen.id,
      source_refs: [...screen.source_refs],
      tags: [app, page.bookSlug],
      order: page.pageIndex,
    };
    nodes.push(pageNode);

    const candidates = disambiguateCandidateTitles(
      extractPageActionCandidates(page, info.parsed, info),
    );
    actionCandidatesByPage.set(pid, candidates);
    const usedActionLabels = new Set();
    candidates.slice(0, 18).forEach((candidate, index) => {
      let elementId;
      const matchingActionIndex = info.finalActions.findIndex((label) => candidate.text.toLowerCase().includes(label.toLowerCase()));
      const heroActionLimit = info.layout === "public_home" ? (info.sections.find((section) => section.kind === "hero")?.actions?.length ?? 2) : Number.MAX_SAFE_INTEGER;
      if (matchingActionIndex >= 0 && matchingActionIndex < Math.min(heroActionLimit, 6)) {
        elementId = `act-${matchingActionIndex}`;
      } else {
        const normalizeKey = (value) => String(value ?? "").replace(/\s+/g, " ").trim().toLowerCase();
        const lookupKeys = [candidate.heading, candidate.sourceHeading].filter(Boolean);
        let mapped = null;
        for (const key of lookupKeys) {
          mapped =
            info.sectionByHeading.get(key) ??
            info.sectionByHeading.get(String(key).replace(/\s+/g, " ").trim()) ??
            null;
          if (mapped) break;
        }
        const headingText = normalizeKey(candidate.heading || candidate.sourceHeading);
        if (!mapped && headingText) {
          const sectionHit = info.sections.find((section) => {
            const titleKey = normalizeKey(section.title);
            return (
              titleKey.length >= 3 &&
              (titleKey === headingText ||
                titleKey.startsWith(headingText.slice(0, 28)) ||
                headingText.startsWith(titleKey))
            );
          });
          mapped = sectionHit?.id ?? null;
        }
        if (!mapped) {
          const tokens = `${candidate.title ?? ""} ${candidate.text ?? ""}`
            .toLowerCase()
            .split(/[^\p{L}\p{N}]+/u)
            .filter((token) => token.length >= 5);
          let best = null;
          let bestScore = 0;
          for (const section of info.sections) {
            const haystack = normalizeKey(
              [
                section.title,
                section.text,
                ...(section.items ?? []),
                ...(section.actions ?? []),
                ...(section.fields ?? []),
              ].join(" "),
            );
            const score = [...new Set(tokens)].filter((token) => haystack.includes(token)).length;
            if (score > bestScore) {
              best = section;
              bestScore = score;
            }
          }
          mapped = bestScore >= 2 ? best?.id : null;
        }
        if (!mapped) {
          const headingToken = headingText.split(/\s+/)[0] ?? "";
          const sectionHit = info.sections.find(
            (section) =>
              headingToken.length >= 3 &&
              section.title &&
              normalizeKey(section.title).includes(headingToken),
          );
          mapped = sectionHit?.id ?? info.sections[0]?.id ?? "sec-1";
        }
        const mappedSection = info.sections.find((section) => section.id === mapped) ?? null;
        elementId = findCandidateAnchor(mappedSection, candidate) ?? mapped;
      }
      const actionNode = {
        id: `act-${page.bookSlug}-${page.slug}-${index}`,
        parent_id: pid,
        app_key: app,
        kind: candidate.kind,
        title: candidate.title,
        summary: candidate.heading ? clamp(candidate.heading, 80) : page.title,
        detail: candidate.text,
        trigger: candidate.kind === "action" ? page.title : undefined,
        outcome: candidate.kind === "rule" ? "Pravidlo / validace" : candidate.kind === "state" ? "Stav / větev" : undefined,
        status: "documented",
        screen_id: screen.id,
        element_id: elementId,
        source_refs: [
          {
            kind: "bookstack",
            label: sourceRefLabelForHeading(page, candidate.heading),
            url: page.url,
          },
          ...screen.source_refs.filter((ref) => ref.kind === "repository"),
        ],
        tags: [candidate.kind],
        order: index,
      };
      if (!actionNode.trigger) delete actionNode.trigger;
      if (!actionNode.outcome) delete actionNode.outcome;
      nodes.push(actionNode);
      usedActionLabels.add(candidate.kind);
      // check rendered highlight fits under cap
    });
    // If page has zero action/rule/state nodes, add one default "open screen" action for completeness.
    if (candidates.length === 0) {
      const title = info.layout === "public_home" ? "Hledat práci" : info.finalActions[0] ?? "Otevřít obrazovku";
      nodes.push({
        id: `act-${page.bookSlug}-${page.slug}-0`,
        parent_id: pid,
        app_key: app,
        kind: "action",
        title: clamp(title, 100),
        summary: page.title,
        detail: clamp(`Otevřít obrazovku ${page.title} dle BookStack zadání.`, 220),
        status: "documented",
        screen_id: screen.id,
        element_id: "act-0",
        source_refs: [
          { kind: "bookstack", label: sourceRefLabelForHeading(page, ""), url: page.url },
          ...screen.source_refs.filter((ref) => ref.kind === "repository"),
        ],
        tags: ["action"],
        order: 0,
      });
    }
  }

  // Internal page links -> navigation / cross_app edges.
  const edgeSeen = new Set();
  const addEdge = (edge) => {
    const key = `${edge.from}|${edge.to}|${edge.kind}`;
    if (edge.from === edge.to || edgeSeen.has(key)) return;
    edgeSeen.add(key);
    edges.push(edge);
  };
  for (const page of PAGES) {
    const fromId = pageNodeId(page);
    const fromApp = SHELF_META[page.shelf]?.app ?? "cross";
    let added = 0;
    for (const link of page.links ?? []) {
      if (added >= 8) break;
      let target = null;
      if (link.href.startsWith("/books/")) {
        const [bookSlug, kind, slug] = link.href.replace(/^\/books\//, "").split("/");
        if (kind === "page" && slug) target = pageByBookAndSlug.get(`${bookSlug}/${slug}`);
        else if (!kind || kind === "") {
          // book link: connect to first page? skip for now, book parent already covers
        }
      } else if (link.href.startsWith("https://bookstack.vpn.actijobs.com/books/")) {
        const parts = link.href.replace("https://bookstack.vpn.actijobs.com/books/", "").split("/");
        if (parts[1] === "page" && parts[2]) target = pageByBookAndSlug.get(`${parts[0]}/${parts[2]}`);
      }
      if (!target || target.href === page.href) continue;
      const targetApp = SHELF_META[target.shelf]?.app ?? "cross";
      const kind = fromApp !== targetApp ? "cross_app" : "navigation";
      addEdge({
        id: `edge-${fromId}-${pageNodeId(target)}`,
        from: fromId,
        to: pageNodeId(target),
        kind,
        label: kind === "cross_app" ? `↗ ${APP_META[targetApp]?.label ?? "Společné"}: ${clamp(target.title, 48)}` : clamp(target.title, 56),
      });
      added += 1;
    }
    // Cross-app references in text (e.g. "Admin – Detail tiketu", "Business – Můj účet → Události") tried by known page titles.
    if (fromApp !== "cross") {
      const text = `${page.title} ${page.text}`;
      let textAdded = 0;
      for (const target of PAGES) {
        if (textAdded >= 3) break;
        const targetApp = SHELF_META[target.shelf]?.app ?? "cross";
        if (targetApp === fromApp || targetApp === "cross") continue;
        const titleCore = target.title.replace(/^.*?–\s*/, "").trim();
        if (titleCore.length < 5) continue;
        const pattern = new RegExp(`(?:${APP_META[targetApp].label}|${target.bookTitle})\\s*[–—→-]\\s*${titleCore.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`, "i");
        if (pattern.test(text)) {
          addEdge({
            id: `edge-x-${fromId}-${pageNodeId(target)}`,
            from: fromId,
            to: pageNodeId(target),
            kind: "cross_app",
            label: `↗ ${APP_META[targetApp].label}: ${clamp(target.title, 48)}`,
          });
          textAdded += 1;
        }
      }
    }
  }

  // Platform / cross-app integration root (always present; repo projects are attached below).
  nodes.push({
    id: "platform-root",
    parent_id: "shelf-zadani",
    app_key: "cross",
    kind: "platform",
    title: "ActiJobs – platforma, integrace a cross-app toky",
    summary: "Sdílená knihovna Au.Net/Au.Net.UI, identity, úložiště, integrace a kurátorské cross-app procesy mezi Admin, Business a Public.",
    detail:
      "Repo scaffold obsahuje solution projekty, sdílené Au.Net balíčky, DbContexty, controllery a Blazor klienty. Cross-app toky jsou odvozené z strukturované mapy BookStacku (bookstack-structure.json) včetně citací a otevřených otázek.",
    status: "documented",
    source_refs: [{ kind: "repository", label: "Repo ActiJobs (solution a projekty)", path: "Release.sln" }],
    order: 90,
  });

  // Curated cross-app flows from the structured BookStack domain map (source-backed).
  let xrefIndex = 0;
  for (const reference of bookstackStructure?.cross_app_references ?? []) {
    const fromPages = (reference.from ?? [])
      .map((ref) => pageByBookAndSlug.get(`${ref.book}/${ref.page}`))
      .filter(Boolean);
    const toPages = (reference.to ?? [])
      .map((ref) => pageByBookAndSlug.get(`${ref.book}/${ref.page}`))
      .filter(Boolean);
    if (fromPages.length === 0 || toPages.length === 0) continue;
    const fromPage = fromPages[0];
    const fromApp = SHELF_META[fromPage.shelf]?.app ?? "cross";
    const uniqueFrom = [...new Map(fromPages.map((page) => [page.url, page])).values()];
    const uniqueTo = [...new Map(toPages.map((page) => [page.url, page])).values()];
    const targetPages = uniqueTo.filter((page) => (SHELF_META[page.shelf]?.app ?? "cross") !== fromApp);
    if (targetPages.length === 0) continue;
    const xrefId = `xref-${reference.id}`;
    const refUrls = new Map();
    for (const page of [...uniqueFrom, ...uniqueTo].slice(0, 12)) {
      refUrls.set(page.url, { kind: "bookstack", label: `BookStack: ${page.title}`, url: page.url });
    }
    nodes.push({
      id: xrefId,
      parent_id: "platform-root",
      app_key: "cross",
      kind: "integration",
      title: clamp(reference.flow ?? reference.id, 140),
      summary: clamp(reference.gap ?? "Cross-app proces mezi aplikacemi ActiJobs.", 220),
      detail: `Cross-app tok: ${reference.flow ?? reference.id}${reference.evidence ? `
Důkazy: ${clamp(reference.evidence, 420)}` : ""}${reference.gap ? `
Otevřená otázka: ${clamp(reference.gap, 260)}` : ""}`,
      status: reference.gap ? "needs_decision" : "documented",
      source_refs: [...refUrls.values()],
      tags: ["cross_app", "integration"],
      order: 100 + xrefIndex,
    });
    xrefIndex += 1;
    for (const source of uniqueFrom) {
      const sourceApp = SHELF_META[source.shelf]?.app ?? "cross";
      addEdge({
        id: `edge-xref-in-${reference.id}-${pageNodeId(source)}`,
        from: pageNodeId(source),
        to: xrefId,
        kind: sourceApp === fromApp ? "related" : "cross_app",
        label: `↗ ${clamp(APP_META[sourceApp]?.label ?? "Cross-app", 20)} → ${clamp(APP_META[SHELF_META[targetPages[0].shelf]?.app ?? "cross"]?.label ?? "Společné", 20)}`,
      });
    }
    for (const target of uniqueTo) {
      const toApp = SHELF_META[target.shelf]?.app ?? "cross";
      addEdge({
        id: `edge-xref-out-${reference.id}-${pageNodeId(target)}`,
        from: xrefId,
        to: pageNodeId(target),
        kind: toApp === fromApp ? "related" : "cross_app",
        label: `↗ ${APP_META[toApp]?.label ?? "Společné"}: ${clamp(target.title, 42)}`,
      });
    }
  }

  // Support / integration nodes (architecture / platform) anchored in repo scaffold.
  if (repoScaffold) {
    for (const project of repoScaffold.projects ?? []) {
      if (/[.]Tests?$|Tests$/i.test(project.name)) continue;
      nodes.push({
        id: `platform-project-${slugPart(project.name)}`,
        parent_id: "platform-root",
        app_key: "cross",
        kind: "integration",
        title: project.name,
        summary: clamp(project.purpose ?? `${project.kind} projekt`, 160),
        detail: `${project.path}${Array.isArray(project.in_solutions) && project.in_solutions.length ? ` · Solution: ${project.in_solutions.join(", ")}` : ""}${Array.isArray(project.au_net_packages) && project.au_net_packages.length ? ` · Au.Net: ${project.au_net_packages.join(", ")}` : ""}`,
        status: "documented",
        source_refs: [{ kind: "repository", label: project.path, path: project.path }],
        tags: [project.kind || "project"],
      });
    }
    // Controller actions as API/integration nodes under app roots (source-backed, no mockup needed? link to closest BookStack page if keyword match else omit screen).
    const pageScreenByKeywords = PAGES.map((page) => ({
      page,
      tokens: new Set(slugPart(`${page.title} ${page.bookSlug}`).split("-").filter((token) => token.length >= 4)),
    }));
    for (const controller of repoScaffold.controllers ?? []) {
      if (!controller.active) continue;
      const app = /Admin/i.test(controller.project) || /Admin/i.test(controller.file)
        ? "admin"
        : /Business/i.test(controller.project) || /Business/i.test(controller.file)
          ? "business"
          : /Public/i.test(controller.project) || /Public/i.test(controller.file)
            ? "public"
            : "cross";
      const parentRoot = app === "cross" ? "platform-root" : `${app}-root`;
      const apiRootId = `api-root-${app}`;
      if (!nodes.some((node) => node.id === apiRootId)) {
        nodes.push({
          id: apiRootId,
          parent_id: parentRoot,
          app_key: app,
          kind: "api",
          title: `${app === "cross" ? "Sdílená platforma" : APP_META[app].name} – API vrstva`,
          summary: "Controllery a endpointy načtené read-only z repo scaffoldingu.",
          detail: "Skupina API controllerů (repo scaffold). Každý controller obsahuje své akce; endpointy nejsou vizuální obrazovky, proto nemají mockup.",
          status: "documented",
          source_refs: [{ kind: "repository", label: "Repo scaffold – controllery", path: "repo-scaffold.json" }],
          tags: ["api"],
          order: 900,
        });
      }
      const baseName = controller.class.replace(/Controller$/, "");
      const parentId = `api-${app}-${slugPart(baseName)}`;
      if (!nodes.some((node) => node.id === parentId)) {
        nodes.push({
          id: parentId,
          parent_id: apiRootId,
          app_key: app,
          kind: "api",
          title: `${baseName} (API controller)`,
          summary: `${controller.actions?.length ?? 0} akcí · ${controller.project}`,
          detail: `${controller.file} · route ${controller.route ?? "(controller route)"}`,
          status: "documented",
          source_refs: [{ kind: "repository", label: controller.file, path: controller.file }],
          tags: ["controller"],
        });
      }
      for (const action of controller.actions ?? []) {
        const name = action.name || action.http || "Akce";
        if (!name) continue;
        nodes.push({
          id: `api-${app}-${slugPart(baseName)}-${slugPart(name)}-${slugPart(action.http ?? "")}`,
          parent_id: parentId,
          app_key: app,
          kind: "api",
          title: `${action.http ?? "GET"} ${action.name}`,
          summary: `${controller.project} · ${controller.class}`,
          detail: `${action.http ?? ""} ${action.path ?? action.name}${action.auth ? ` · auth: ${action.auth}` : ""}${action.returns ? ` · returns: ${action.returns}` : ""}`,
          route: action.path ?? undefined,
          status: action.active === false ? "partial" : "documented",
          source_refs: [{ kind: "repository", label: `${controller.file} · ${action.name}`, path: controller.file }],
          tags: ["api", action.http ?? ""],
        });
      }
    }
  }

  return {
    nodes: uniqueById(nodes),
    edges,
    screens: uniqueById(screens),
    stats: {
      pages: PAGES.length,
      screens: screens.length,
      screenBytesMin: Math.min(...screenStats.htmlBytes),
      screenBytesMax: Math.max(...screenStats.htmlBytes),
      screenBytesAvg: Math.round(screenStats.htmlBytes.reduce((a, b) => a + b, 0) / Math.max(1, screenStats.htmlBytes.length)),
      nodes: nodes.length,
      edges: edges.length,
    },
  };
}

function humanize(value) {
  return String(value ?? "")
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/[_-]+/g, " ")
    .trim();
}

function snakeCase(value) {
  return String(value ?? "")
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/[^a-zA-Z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .toLowerCase();
}

function buildDataModelFromScaffold(scaffold) {
  if (!scaffold?.data_model?.entities?.length) return null;
  const entities = scaffold.data_model.entities;
  const nameMap = new Map();
  for (const entity of entities) nameMap.set(entity.name, `entity_${snakeCase(entity.name)}`);
  const mappedEntities = [];
  const relations = [];
  let relationIndex = 1;
  const lookupStubs = new Set();
  const ensureLookupEntity = (targetName) => {
    const existing = nameMap.get(targetName);
    if (existing) return existing;
    const id = `entity_${snakeCase(targetName)}`;
    nameMap.set(targetName, id);
    lookupStubs.add(targetName);
    mappedEntities.push({
      id,
      name: targetName,
      description: `Lookup / helper EF entita (${targetName}) – cíl navigace z repo scaffold; sloupce nejsou v repo-scaffold.json extrahované, zobrazen pouze stub PK sloupec.`,
      columns: [
        {
          id: `${id}-id`,
          name: "Id",
          data_type: "unknown",
          nullable: false,
          primary_key: true,
          unique: false,
          default: null,
          notes: "PK (stub lookup entity – sloupce mimo repo-scaffold extrakci)",
        },
      ],
    });
    return id;
  };
  for (const entity of entities) {
    const entityId = nameMap.get(entity.name);
    const rawColumns = entity.columns ?? [];
    const prioritized = [
      ...rawColumns.filter((column) => column.key),
      ...rawColumns.filter((column) => !column.key && column.fk_hint),
      ...rawColumns.filter((column) => !column.key && !column.fk_hint),
    ];
    const chosen = [];
    const seenColumns = new Set();
    for (const column of prioritized) {
      if (seenColumns.has(column.name)) continue;
      chosen.push(column);
      seenColumns.add(column.name);
    }
    mappedEntities.push({
      id: entityId,
      name: entity.table || entity.name,
      description: clamp(`${entity.name} · ${entity.dbcontext ?? ""} · ${entity.source ?? ""}${entity.description ? ` — ${entity.description}` : ""}`, 240),
      columns: chosen.map((column) => ({
        id: `${entityId}-${slugPart(column.name)}`,
        name: column.name,
        data_type: column.db_type || column.clr_type || "text",
        nullable: Boolean(column.nullable),
        primary_key: Boolean(column.key),
        unique: false,
        default: null,
        notes: [
          column.fk_hint ? `FK → ${column.fk_hint}` : "",
          column.owned ? "owned" : "",
          column.notes ? String(column.notes) : "",
        ]
          .filter(Boolean)
          .join("; ")
          .slice(0, 120),
      })),
    });
    const seenRel = new Set();
    for (const relation of entity.relations ?? []) {
      if (!relation?.to) continue;
      const targetId = ensureLookupEntity(relation.to);
      const key = `${entityId}|${targetId}|${relation.fk ?? relation.nav ?? ""}`;
      if (seenRel.has(key)) continue;
      seenRel.add(key);
      relations.push({
        id: `rel-${relationIndex++}`,
        from_entity: entityId,
        from_columns: relation.fk ? [relation.fk] : relation.nav ? [relation.nav] : [],
        to_entity: targetId,
        to_columns: ["Id"],
        cardinality: "many_to_one",
        label: relation.fk ? `${relation.fk} → ${relation.to}` : `→ ${relation.to}`,
      });
    }
  }
  return {
    id: "dm-actijobs",
    title: "ActiJobs – datový model (repo scaffold)",
    description:
      "Entity a vazby extrahované read-only z EF modelů v Repo ActiJobs (Database/Models, Admin.Database/Models, DbContexty). Zahrnuto je 40 core entit se všemi 611 sloupci (PK/FK první), 6 lookup stub entit (EmployeeScope, AccommodationOption, Education, WorkExperience, FioAccount, ActiJobsQueuedEmailAttachments) a všech 70 vazeb ze scaffoldu; zdroj je repo-scaffold.json.",
    entities: mappedEntities,
    relations,
  };
}

function buildFallbackDataModel() {
  const model = demoWorkspace.data_models?.[0];
  return model ? { ...model, description: `${model.description ?? ""} (zjednodušený fallback)` } : null;
}

const CROSS_APP_DIAGRAM = {
  id: "cross-app-tickets",
  title: "Cross-app toky: Public ↔ Admin ↔ Business",
  kind: "application_flow",
  description:
    "Jak spolu tři aplikace komunikují přes tikety, schvalování, události a objednávky (odvozeno z BookStack stránek Tikety, Události, Inzerce, Nahlášení).",
  nodes: [
    { id: "c-public-report", kind: "screen", title: "Public – Detail nabídky", text: "Nahlásit nabídku", x: 0.04, y: 0.25, group: "Public" },
    { id: "c-admin-ticket", kind: "screen", title: "Admin – Tiket Nahlášený inzerát", text: "Posouzení a blokace", x: 0.34, y: 0.25, group: "Admin" },
    { id: "c-admin-verify", kind: "screen", title: "Admin – Tiket Ověření identity firmy", text: "Schválení / zamítnutí", x: 0.34, y: 0.62, group: "Admin" },
    { id: "c-business-event", kind: "screen", title: "Business – Události", text: "Výsledek tiketu", x: 0.65, y: 0.25, group: "Business" },
    { id: "c-business-offer", kind: "screen", title: "Business – Nabídky", text: "Stav nabídky / blokace", x: 0.65, y: 0.62, group: "Business" },
    { id: "c-admin-billing", kind: "screen", title: "Admin – Účetnictví", text: "Objednávky a doklady", x: 0.34, y: 0.88, group: "Admin" },
    { id: "c-public-detail", kind: "screen", title: "Public – Výpis / Detail nabídky", text: "Zveřejnění po schválení", x: 0.9, y: 0.4, group: "Public" },
  ],
  edges: [
    { id: "ce1", from: "c-public-report", to: "c-admin-ticket", kind: "cross_app", label: "vytvoří tiket" },
    { id: "ce2", from: "c-admin-ticket", to: "c-business-offer", kind: "cross_app", label: "blokace / odblokování" },
    { id: "ce3", from: "c-admin-ticket", to: "c-business-event", kind: "cross_app", label: "událost" },
    { id: "ce4", from: "c-admin-verify", to: "c-business-event", kind: "cross_app", label: "schválení firmy" },
    { id: "ce5", from: "c-business-offer", to: "c-admin-ticket", kind: "cross_app", label: "žádost o odblokování" },
    { id: "ce6", from: "c-admin-billing", to: "c-business-offer", kind: "cross_app", label: "objednávky / fakturace" },
    { id: "ce7", from: "c-business-offer", to: "c-public-detail", kind: "cross_app", label: "zveřejněná inzerce" },
  ],
};

function buildPlan() {
  return {
    status: "draft",
    milestones: [
      { id: "aj-m0", title: "M0 – Discovery a scaffolder", description: "BookStack obsah (299 stránek, 1393 obrázků), repo scaffold, struktura tří aplikací a mockup pipeline.", status: "active", wave_ids: ["aj-w0"] },
      { id: "aj-m1", title: "M1 – Public", description: "Home, hledání, výpis/detail nabídky, odpovědi, ActiAgenti, zprávy a účet uchazeče.", status: "planned", wave_ids: ["aj-w1"] },
      { id: "aj-m2", title: "M2 – Business", description: "Registrace firmy, firemní účet, subjekty, profily, nabídky, odpovědi, ceník a ActiBony.", status: "planned", wave_ids: ["aj-w2"] },
      { id: "aj-m3", title: "M3 – Admin", description: "Tikety, inzerenti, uchazeči, inzerce, účetnictví, promokódy, zprávy, nastavení a číselníky.", status: "planned", wave_ids: ["aj-w3"] },
      { id: "aj-m4", title: "M4 – Integrace a release", description: "Platební a externí integrace, identity, lokalizace, testy, warningy a produkční checklist.", status: "planned", wave_ids: ["aj-w4"] },
    ],
    waves: [
      { id: "aj-w0", milestone_id: "aj-m0", title: "Wave 0 – Discovery", sequence: 1, state: "approved" },
      { id: "aj-w1", milestone_id: "aj-m1", title: "Wave 1 – Public", sequence: 2, state: "draft" },
      { id: "aj-w2", milestone_id: "aj-m2", title: "Wave 2 – Business", sequence: 3, state: "draft" },
      { id: "aj-w3", milestone_id: "aj-m3", title: "Wave 3 – Admin", sequence: 4, state: "draft" },
      { id: "aj-w4", milestone_id: "aj-m4", title: "Wave 4 – Integrace a release", sequence: 5, state: "draft" },
    ],
    tasks: [
      { id: "aj-t0", wave_id: "aj-w0", title: "Projít BookStack všech 4 polic včetně obrázků a sestavit strukturu", role_key: "orchestrator", kind: "implementation", priority: 10, description: "Načíst 299 stránek a 1393 obrázků, sestavit funkční pavouk a mockupy.", acceptance_criteria: ["Všechny stránky mají strukturovaná data", "Každý krok má source ref a mockup"], dependency_ids: [], state: "approved", materialized_task_id: null },
      { id: "aj-t1", wave_id: "aj-w0", title: "Read-only scaffold repa ActiJobs a mapování na BookStack", role_key: "programmer", kind: "implementation", priority: 9, description: "Zmapovat projekty, routes, Razor stránky, DbContext entity a design tokeny.", acceptance_criteria: ["repo-scaffold.json je validní", "ER model vychází z EF entit"], dependency_ids: ["aj-t0"], state: "approved", materialized_task_id: null },
      { id: "aj-t2", wave_id: "aj-w1", title: "Public – Home, hledání a ukládání ActiAgentů", role_key: "programmer", kind: "implementation", priority: 10, description: "Home, fullscreen hledání, filtry, ukládání hledání.", acceptance_criteria: ["Pokryto testy a ověřeno buildem"], dependency_ids: ["aj-t1"], state: "draft", materialized_task_id: null },
      { id: "aj-t3", wave_id: "aj-w1", title: "Public – Výpis a detail nabídky, sdílení a nahlášení", role_key: "programmer", kind: "implementation", priority: 9, description: "Výpis, modální i stránkový detail, sdílení, nahlášení.", acceptance_criteria: ["Odpovídá BookStack zadání"], dependency_ids: ["aj-t2"], state: "draft", materialized_task_id: null },
      { id: "aj-t4", wave_id: "aj-w1", title: "Public – Odpověď, přílohy a kontaktní údaje", role_key: "programmer", kind: "implementation", priority: 8, description: "Proces odpovědi, přílohy, zprávy.", acceptance_criteria: ["Odpověď se uloží"], dependency_ids: ["aj-t3"], state: "draft", materialized_task_id: null },
      { id: "aj-t5", wave_id: "aj-w1", title: "Public – Můj účet, zprávy, historie odpovědí a profil", role_key: "programmer", kind: "implementation", priority: 8, description: "ActiAgenti, e-maily, zařízení, historie, profil.", acceptance_criteria: ["Všechny stavy dle Public knih"], dependency_ids: ["aj-t4"], state: "draft", materialized_task_id: null },
      { id: "aj-t6", wave_id: "aj-w2", title: "Business – Registrace firmy, IČO/ARES a smluvní dokumenty", role_key: "programmer", kind: "implementation", priority: 10, description: "Registrační průvodce a speciální stavy.", acceptance_criteria: ["Pokryto testy"], dependency_ids: ["aj-t1"], state: "draft", materialized_task_id: null },
      { id: "aj-t7", wave_id: "aj-w2", title: "Business – Firemní účet, subjekty, uživatelé a fakturace", role_key: "programmer", kind: "implementation", priority: 9, description: "Můj účet, firmy a subjekty, uživatelé, fakturační a platební údaje.", acceptance_criteria: ["Odpovídá BookStack"], dependency_ids: ["aj-t6"], state: "draft", materialized_task_id: null },
      { id: "aj-t8", wave_id: "aj-w2", title: "Business – Inzertní profily, nabídky, inzerce a zvýhodnění", role_key: "programmer", kind: "implementation", priority: 9, description: "Nová nabídka, devítisekční formulář, stavy, inzerce, zvýhodnění.", acceptance_criteria: ["Pokryto testy"], dependency_ids: ["aj-t7"], state: "draft", materialized_task_id: null },
      { id: "aj-t9", wave_id: "aj-w2", title: "Business – Odpovědi, ceník, nákup služeb a ActiBony", role_key: "programmer", kind: "implementation", priority: 8, description: "Odpovědi, nákup služeb, objednávky, ActiBony.", acceptance_criteria: ["Odpovídá BookStack"], dependency_ids: ["aj-t8"], state: "draft", materialized_task_id: null },
      { id: "aj-t10", wave_id: "aj-w3", title: "Admin – Tikety a jejich typy (14 stránek)", role_key: "programmer", kind: "implementation", priority: 10, description: "Tiketové stavy, typy tiketů, nápověda, zpracování.", acceptance_criteria: ["Pokryto testy"], dependency_ids: ["aj-t1"], state: "draft", materialized_task_id: null },
      { id: "aj-t11", wave_id: "aj-w3", title: "Admin – Inzerenti, uchazeči a inzerce", role_key: "programmer", kind: "implementation", priority: 9, description: "Výpisy, detaily, hromadné akce, blokace, historie.", acceptance_criteria: ["Odpovídá BookStack"], dependency_ids: ["aj-t10"], state: "draft", materialized_task_id: null },
      { id: "aj-t12", wave_id: "aj-w3", title: "Admin – Účetnictví, objednávky, doklady a transakce", role_key: "programmer", kind: "implementation", priority: 8, description: "Objednávky, doklady, převystavení, dobropis, bankovní výpis.", acceptance_criteria: ["Pokryto testy"], dependency_ids: ["aj-t11"], state: "draft", materialized_task_id: null },
      { id: "aj-t13", wave_id: "aj-w3", title: "Admin – Promokódy, zprávy a služby", role_key: "programmer", kind: "implementation", priority: 7, description: "Promokódy, interní zprávy, služby.", acceptance_criteria: ["Odpovídá BookStack"], dependency_ids: ["aj-t11"], state: "draft", materialized_task_id: null },
      { id: "aj-t14", wave_id: "aj-w3", title: "Admin – Nastavení, státy, banky, měny, kurzy a číselníky", role_key: "programmer", kind: "implementation", priority: 8, description: "Státy, banky, měny, kurzy, lokalizace, dokumenty, profese, právní formy, obory.", acceptance_criteria: ["Pokryto testy"], dependency_ids: ["aj-t10"], state: "draft", materialized_task_id: null },
      { id: "aj-t15", wave_id: "aj-w4", title: "Integrace – GoPay, Fio, Postmark, ARES, geocoder, Infisical", role_key: "programmer", kind: "implementation", priority: 8, description: "Externí integrace dle repo a BookStack.", acceptance_criteria: ["Odpovídá docs a testům"], dependency_ids: ["aj-t9", "aj-t12"], state: "draft", materialized_task_id: null },
      { id: "aj-t16", wave_id: "aj-w4", title: "Regresní testy, warningy, výkon a produkční checklist", role_key: "qa", kind: "implementation", priority: 7, description: "Unit, integrační a E2E testy, warning baseline, release checklist.", acceptance_criteria: ["CI zelené"], dependency_ids: ["aj-t15"], state: "draft", materialized_task_id: null },
    ],
  };
}

function buildOverviewSources(appFilter) {
  const sources = [];
  const add = (source) => {
    if (!sources.some((item) => `${item.kind}|${item.url ?? item.path ?? item.label}` === `${source.kind}|${source.url ?? source.path ?? source.label}`)) sources.push(source);
  };
  add({ kind: "repository", label: "Repo ActiJobs (read-only scaffold)", path: "D:\\dev\\ActiJobs", note: repoScaffold ? `Solution projekty: ${repoScaffold.counts?.projects ?? "?"}, controller akce: ${repoScaffold.counts?.actions ?? "?"}, Razor stránky: ${repoScaffold.counts?.razor_pages ?? "?"}, entity: ${repoScaffold.counts?.entities ?? "?"}` : "Read-only scaffold repa." });
  if (repoScaffold?.design?.palette?.length) {
    add({ kind: "repository", label: "Design tokeny a layouty repo", path: "repo-scaffold.json", note: `Paleta: ${repoScaffold.design.palette.length} položek; layouty: ${repoScaffold.ui?.layouts?.length ?? 0}; navigace: ${repoScaffold.counts?.navigation_items ?? 0} položek.` });
  }
  for (const shelf of SHELF_ORDER) {
    if (appFilter && appFilter !== "master" && shelf !== appFilter) continue;
    add({ kind: "bookstack", label: `BookStack police ${SHELF_META[shelf].label}`, url: `https://bookstack.vpn.actijobs.com/shelves/${shelf}`, note: SHELF_DESCRIPTIONS[shelf] });
    for (const book of BOOKS.filter((item) => item.shelf === shelf)) {
      add({ kind: "bookstack", label: `BookStack kniha: ${book.title}`, url: `https://bookstack.vpn.actijobs.com/books/${book.slug}`, note: `${book.page_count} stránek · ${book.pages.reduce((total, page) => total + page.images.length, 0)} obrázků` });
    }
  }
  if (!appFilter || appFilter === "master") {
    add({ kind: "bookstack", label: "BookStack – Zadání projektu (kontext)", url: "https://bookstack.vpn.actijobs.com/books/zadani-projektu", note: "Přehled aplikací, technologie, Au.Net/Au.Net.UI, lokalizace, identita, pravidla." });
  }
  return sources;
}

function buildAppsOverview(projectRefs, selfApp) {
  return APP_ORDER.map((app) => {
    const ref = projectRefs[app] ?? {};
    return {
      key: app,
      name: APP_META[app].name,
      purpose: APP_META[app].purpose,
      tech: APP_META[app].tech,
      project_id: ref.projectId ?? undefined,
      project_slug: APP_META[app].projectSlug,
      brief_id: ref.briefId ?? undefined,
      route_base: APP_META[app].routeBase,
      team: APP_META[app].team,
      note: selfApp === app ? "Tento brief je app-scoped workspace této aplikace." : "Samostatný Atrium subprojekt s vlastním týmem, loopem a briefem.",
    };
  }).map((app) => {
    // Remove undefined keys for compact JSON.
    for (const key of Object.keys(app)) if (app[key] === undefined) delete app[key];
    return app;
  });
}

function makeBaseOverview({ appFilter, projectRefs }) {
  const isMaster = appFilter === "master";
  const appKey = isMaster ? "cross" : appFilter;
  const summary = isMaster
    ? "ActiJobs je pracovní portál složený ze tří aplikací (Admin, Business, Public) nad sdílenou platformou Au.Net/Au.Net.UI. Tento master brief obsahuje kompletní funkční pavouk všech aplikací, cross-app vazby, datový model z repo scaffold a mockup pipeline. Každá aplikace zároveň existuje jako samostatný Atrium subprojekt s vlastním týmem, loopem a app-scoped briefem."
    : `${APP_META[appKey].name} – ${APP_META[appKey].purpose} Tento brief je app-scoped workspace samostatného Atrium subprojektu; cross-app vazby na ostatní aplikace ActiJobs jsou vyznačené v pavouku a zdrojích.`;
  return {
    summary,
    apps: buildAppsOverview(projectRefs, isMaster ? "master" : appKey),
    tech_stack: [
      "PostgreSQL 17 (EF Core – ActiJobsDbContext, ActiAdminDbContext)",
      "MongoDB (AnswerAttachment), Redis (identity/cache), FSR/CDN",
      ".NET 10 / ASP.NET Core / Blazor hybrid (Server + WASM přepínání)",
      "Au.Net 1.1.44 + Au.Net.UI (používat pouze Refactored komponenty)",
      "Aspire AppHost + Docker Compose + Infisical + Seq + OpenTelemetry",
      "GoPay, Fio, ARES, Postmark, geocoder; JSON→Roslyn lokalizace s cache",
    ],
    constraints: [
      "Enterprise produkce – vše na produkční úrovni, žádná tajemství v repu, logách ani promptech.",
      "Používat komponenty Au.Net.UI označené Refactored; staré komponenty nepoužívat.",
      "Repo ActiJobs je při scaffoldingu pouze read-only; žádné změny kódu před schválením plánu.",
      "Celý web multijazyčný (EN/CS balíčky generované z JSON přes Roslyn, cache).",
      "Identita přes .NET Identity bez externího poskytovatele; posoudit rozšíření.",
      "Aktuální lokální checkout je na větvi feat/profession-publish-lock; projektový default branch je dev.",
      "BookStack obrázky jsou součást zadání; některé starší screenshoty se liší od finální navigace – rozhoduje text a finální navigace Adminu.",
    ],
    sources: buildOverviewSources(appFilter),
    open_questions: (() => {
      const appLabel = isMaster || appKey === "cross" ? "" : APP_META[appKey]?.label ?? "";
      const structured = (bookstackStructure?.open_questions ?? [])
        .filter((entry) => {
          if (!entry?.item) return false;
          const entryApp = String(entry.app ?? "");
          if (isMaster || appKey === "cross") return true;
          return entryApp === "all" || entryApp.includes(appLabel) || entryApp === appLabel;
        })
        .map((entry) => {
          const source = entry.source ? ` [${clamp(entry.source, 60)}]` : "";
          return clamp(`${entry.item}${source}`, 260);
        });
      return [
        ...new Set([
          ...(APP_OPEN_QUESTIONS[appKey] ?? []),
          ...(isMaster ? APP_OPEN_QUESTIONS.cross : []),
          ...structured,
        ]),
      ];
    })(),
    team_notes: isMaster
      ? [
          "Admin, Business a Public mají v Atrium vlastní subprojekt (actijobs-admin / actijobs-business / actijobs-public) s vlastním týmem a pozastaveným loopem.",
          "Master brief (projekt ActiJobs) zastřešuje architekturu, cross-app toky a integrační pravidla; app briefy obsahují detailní pavouk, mockupy a zdroje dané aplikace.",
          "Žádné úkoly nejsou materializované ani spuštěné – jde o read-only scaffolding určený k review a ladění.",
        ]
      : [
          `${APP_META[appKey].name} je samostatný Atrium subprojekt; loop je pozastaven a nejsou vytvořené žádné úkoly.`,
          APP_META[appKey].team,
          "Cross-app kroky odkazují na ostatní aplikace ActiJobs; v master briefu jsou dostupné i jejich detaily.",
          "Plán tohoto app briefu obsahuje discovery + vlny této aplikace; integrační/release vlna a plán ostatních aplikací jsou v master briefu.",
        ],
  };
}

function buildWorkspaceVariant({ appFilter, model, projectRefs }) {
  const isMaster = appFilter === "master";
  const appKey = isMaster ? "cross" : appFilter;
  const includedApps = isMaster ? new Set(["admin", "business", "public", "cross"]) : new Set([appFilter]);
  let nodes = model.nodes.filter((node) => includedApps.has(node.app_key ?? "cross"));
  let screens = model.screens.filter((screen) => includedApps.has(screen.app_key));
  let edges = model.edges.filter((edge) => {
    const from = model.nodes.find((n) => n.id === edge.from);
    const to = model.nodes.find((n) => n.id === edge.to);
    return Boolean(from && to && includedApps.has(from.app_key ?? "cross") && includedApps.has(to.app_key ?? "cross"));
  });

  if (isMaster) {
    // Re-parent app roots under portfolio root.
    nodes = nodes.map((node) =>
      node.id === "shelf-zadani" ||
      (APP_ORDER.includes(node.id.replace(/-root$/, "")) && node.id.endsWith("-root"))
        ? { ...node, parent_id: "portfolio-root" }
        : node,
    );
    // Add cross-app overview edges between app roots.
    const rootEdges = [
      { id: "edge-app-admin-business", from: "admin-root", to: "business-root", kind: "cross_app", label: "schvalování firem, tiketů a inzerce" },
      { id: "edge-app-business-public", from: "business-root", to: "public-root", kind: "cross_app", label: "zveřejněné nabídky a odpovědi" },
      { id: "edge-app-public-admin", from: "public-root", to: "admin-root", kind: "cross_app", label: "nahlášení nabídky → tiket" },
    ];
    edges = [...edges, ...rootEdges.filter((edge) => !edges.some((item) => item.id === edge.id))];
  } else {
    // Include lightweight external reference nodes for cross-app edges in both directions.
    // External nodes stay in the current app scope (so app filters/counts do not leak sibling
    // apps); the target/source app is recorded in tags and node text.
    const ownIds = new Set(nodes.map((node) => node.id));
    const nodeById = new Map(model.nodes.map((node) => [node.id, node]));
    const externalNodes = [];
    const remappedEdges = [];
    const ensureExternal = (edge, kind) => {
      const outsideId = kind === "target" ? edge.to : edge.from;
      const outside = nodeById.get(outsideId);
      if (!outside) return null;
      const extId = `ext-${edge.from}-${edge.to}`;
      if (!ownIds.has(extId)) {
        ownIds.add(extId);
        const outsideApp = outside.app_key ?? "cross";
        const appLabel = APP_META[outsideApp]?.label ?? "Společné";
        const parentId = kind === "target" ? edge.from : edge.to;
        externalNodes.push({
          id: extId,
          parent_id: parentId,
          app_key: appFilter,
          kind: "external",
          title: kind === "target"
            ? `↗ ${appLabel}: ${clamp(outside.title, 96)}`
            : `↗ ${appLabel} → tento krok: ${clamp(outside.title, 82)}`,
          summary: clamp(kind === "target" ? `Odchozí cross-app odkaz na ${outside.title}` : `Příchozí cross-app odkaz z ${outside.title}`, 160),
          detail: kind === "target"
            ? `Tento krok odkazuje do jiné aplikace (${appLabel}). Detail cílového kroku je v master briefu nebo v příslušném app subprojektu.`
            : `Do tohoto kroku vede odkaz z jiné aplikace (${appLabel}). Zdrojový krok je detailně popsán v master briefu nebo v příslušném app subprojektu.`,
          status: "documented",
          source_refs: outside.source_refs ?? [],
          tags: ["external", outsideApp, kind === "target" ? "outgoing" : "incoming"],
        });
      }
      return extId;
    };
    for (const edge of model.edges) {
      const fromOwn = ownIds.has(edge.from);
      const toOwn = ownIds.has(edge.to);
      if (fromOwn && toOwn) {
        remappedEdges.push(edge);
      } else if (fromOwn && !toOwn) {
        const extId = ensureExternal(edge, "target");
        if (extId) remappedEdges.push({ ...edge, to: extId });
      } else if (!fromOwn && toOwn) {
        const extId = ensureExternal(edge, "source");
        if (extId) remappedEdges.push({ ...edge, from: extId });
      }
    }
    nodes = [...nodes, ...externalNodes];
    edges = remappedEdges;
  }

  // Ensure unique, compact node objects.
  nodes = uniqueById(nodes).map((node) => {
    const copy = { ...node };
    for (const key of Object.keys(copy)) if (copy[key] === undefined) delete copy[key];
    return copy;
  });

  const dataModels = [];
  if (isMaster || appFilter !== "admin" || true) {
    // All app briefs get the shared ER model for context; Master gets the same model.
    const dm = model.dataModel;
    if (dm) dataModels.push(dm);
  }

  const diagrams = [...(demoWorkspace.diagrams ?? []), CROSS_APP_DIAGRAM];
  const fullPlan = buildPlan();
  const plan = isMaster
    ? fullPlan
    : (() => {
        const appWaveIds = {
          admin: new Set(["aj-w0", "aj-w3"]),
          business: new Set(["aj-w0", "aj-w2"]),
          public: new Set(["aj-w0", "aj-w1"]),
        }[appFilter] ?? new Set();
        const waves = (fullPlan.waves ?? []).filter((wave) => appWaveIds.has(wave.id));
        const milestones = (fullPlan.milestones ?? [])
          .map((milestone) => ({
            ...milestone,
            wave_ids: (milestone.wave_ids ?? []).filter((id) => appWaveIds.has(id)),
          }))
          .filter((milestone) => (milestone.wave_ids?.length ?? 0) > 0);
        const tasks = (fullPlan.tasks ?? []).filter((task) => appWaveIds.has(task.wave_id));
        return { ...fullPlan, milestones, waves, tasks };
      })();
  const specStats = {
    nodes: nodes.length,
    edges: edges.length,
    screens: screens.length,
    books: new Set(nodes.filter((n) => n.kind === "book").map((n) => n.id)).size,
    pages: nodes.filter((n) => n.kind === "page").length,
    actions: nodes.filter((n) => n.kind === "action").length,
    rules: nodes.filter((n) => n.kind === "rule").length,
    states: nodes.filter((n) => n.kind === "state").length,
    api: nodes.filter((n) => n.kind === "api").length,
    ui: nodes.filter((n) => n.kind === "integration" || n.kind === "platform").length,
  };

  const overview = makeBaseOverview({ appFilter, projectRefs });
  const workspace = {
    schema_version: 2,
    mode: "existing_project",
    app_scope: appKey,
    wireframe_version: 1,
    overview,
    spec_nodes: nodes,
    spec_edges: edges,
    screens,
    data_models: dataModels,
    diagrams,
    plan,
    activity: [
      {
        id: "a-bookstack-crawl",
        at: "2026-12-20T00:45:00.000Z",
        actor: "Atrium scaffold",
        action: appKey === "cross"
          ? "Načteno 299 stránek / 1393 obrázků BookStacku"
          : `Načteno ${screens.length} obrazovek aplikace z BookStacku`,
        detail: appKey === "cross"
          ? "Všechny čtyři police (Admin, Business, Public, Zadání) byly přečteny včetně textů, tabulek, seznamů, odkazů a odkazů na screenshoty; zdrojový snapshot je scripts/actijobs-scaffold/bookstack-pages.json."
          : `App brief obsahuje ${screens.length} obrazovek této aplikace; úplný zdrojový snapshot má 299 stránek / 1393 obrázků (scripts/actijobs-scaffold/bookstack-pages.json).`,
      },
      {
        id: "a-repo-scaffold",
        at: "2026-12-20T00:45:00.000Z",
        actor: "Atrium scaffold",
        action: "Read-only scaffold repa ActiJobs",
        detail: repoScaffold
          ? `Extrahováno ${repoScaffold.counts?.projects ?? "?"} projektů, ${repoScaffold.counts?.controllers ?? "?"} controllerů / ${repoScaffold.counts?.actions ?? "?"} akcí, ${repoScaffold.counts?.razor_pages ?? "?"} Razor stránek, ${repoScaffold.counts?.entities ?? "?"} entit. Repo nebylo změněno.`
          : "Repo scaffold nebyl nalezen; použity fallback entity.",
      },
      {
        id: "a-mockup-pipeline",
        at: "2026-12-20T00:45:00.000Z",
        actor: "Atrium scaffold",
        action: `Vygenerován funkční pavouk a ${screens.length} wireframe specifikací`,
        detail: `Pavouk obsahuje ${specStats.nodes} uzlů a ${specStats.edges} vazeb; každý screen má deterministický HTML náčrt v atriumproto sandboxu. Žádné úkoly nebyly vytvořeny ani spuštěny.`,
      },
    ],
  };
  return { workspace, stats: specStats };
}

export function buildActijobsV2({ projectRefs = {} } = {}) {
  const bookstackModel = buildBookstackModel();
  const dataModel = buildDataModelFromScaffold(repoScaffold) ?? buildFallbackDataModel();
  const model = { ...bookstackModel, dataModel };
  const variants = {
    master: buildWorkspaceVariant({ appFilter: "master", model, projectRefs }),
    admin: buildWorkspaceVariant({ appFilter: "admin", model, projectRefs }),
    business: buildWorkspaceVariant({ appFilter: "business", model, projectRefs }),
    public: buildWorkspaceVariant({ appFilter: "public", model, projectRefs }),
  };
  const sizes = Object.fromEntries(
    Object.entries(variants).map(([key, variant]) => [key, new TextEncoder().encode(JSON.stringify(variant.workspace)).length]),
  );
  return {
    generated_at: "2026-12-20T00:00:00.000Z",
    variants,
    sizes,
    stats: {
      bookstack: bookstackModel.stats,
      repo: repoScaffold?.counts ?? null,
      variants: Object.fromEntries(Object.entries(variants).map(([key, variant]) => [key, variant.stats])),
      workspace_bytes: sizes,
    },
  };
}

// CLI stats when executed directly.
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = buildActijobsV2();
  console.log(JSON.stringify(result.stats, null, 2));
}
