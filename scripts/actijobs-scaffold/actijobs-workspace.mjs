// ActiJobs scaffolding workspace data for Atrium Brief.
// Combines the BookStack assignment index (shelves Admin, Business, Public, Zadání) with a
// read-only scaffold of D:\dev\ActiJobs. Synthetic prototype/data-model details are marked in
// activity/notes; no secrets or real environment values are included.

import fs from "node:fs";
import { demoWorkspace } from "../brief-demo/actijobs-workspace.mjs";

const index = JSON.parse(
  fs.readFileSync(new URL("./bookstack-index.json", import.meta.url), "utf8"),
);

const shelfMeta = {
  admin: { app: "admin", label: "Admin" },
  business: { app: "business", label: "Business" },
  public: { app: "public", label: "Public" },
  zadani: { app: "cross", label: "Zadání" },
};

const summaries = {
  homepage: "Admin homepage – login, dashboard, KPI a souhrny.",
  "tikety-r16": "Výpis a zpracování support tiketů, stavy a typy tiketů (14 stránek).",
  "inzerenti-vap": "Výpis a správa inzerentů, detail účtu, hromadné akce, služby a ActiBony (25 stránek).",
  uchazeci: "Výpis a správa uchazečů z Public – odpovědi, uložené nabídky a ActiAgenti.",
  inzerce: "Výpis, hledání, detail, blokace a odblokování inzerovaných nabídek.",
  ucetnictvi: "Objednávky, doklady, převystavení, dobropisy a bankovní výpisy.",
  promokody: "Výpis, detail, tvorba a řady promokódů včetně přiřazení firem.",
  zpravy: "Interní zprávy administrace – fronta k odeslání, odeslané zprávy a editor.",
  "nastaveni-O0t":
    "Globální nastavení portálu – státy, banky, měny a kurzy, lokalizace, datové zdroje, profesní číselníky (36 stránek).",
  sluzby: "Správa služeb portálu – členství, ActiBony, typy inzercí, ceníky a inzerce.",
  "navigace-adminu": "Finální podoba levého menu administrace a rozcestníky Nastavení / Datové zdroje.",
  registrace: "Registrace firmy – e-mail, IČO, ověření v rejstříku, smluvní dokumenty, inzertní profil a administrátor (11 stránek).",
  "specialni-stavy": "Speciální stavy – registrační odkaz, chybějící/pozastavené členství, uživatel bez práv.",
  "predstrankapro-firmy-a-home":
    "Předstránka pro firmy, homepage a přihlášení včetně pohledů podle stavu členství.",
  cenik: "Ceník služeb a inzerce.",
  "nakup-sluzeb": "Nákup služeb, ActiBonů a inzerce (16 stránek).",
  "muj-ucet-sUe":
    "Firemní účet – objednávky, uživatelé a podúčty, firmy a subjekty, fakturační údaje, zařízení a inzertní profily (47 stránek).",
  "nabidky-4To":
    "Nabídky firmy – výpis, stavy, devítisekční formulář nové nabídky, inzerce, zvýhodnění, blokace a odblokování (31 stránek).",
  "odpovedi-8NE": "Odpovědi na inzerované nabídky, detail, filtry a zpracování uchazeče.",
  podklady: "Podklady k inzertnímu profilu a výpisu odpovědí.",
  "registrace-a-prihlaseni-0wt": "Registrace a přihlášení uchazeče o práci.",
  home: "Domovská stránka Public – hero vyhledávání, doporučené nabídky a rychlé odkazy.",
  hledani:
    "Fullscreen hledací okno – profese, inzerent, klíčové slovo, lokalita, další filtry, ukládání hledání a ActiAgenti (10 stránek).",
  nabidky:
    "Výpis a výsledky vyhledávání nabídek, detail v modálním okně i na stránce, sdílení, nahlášení a detail inzerenta (12 stránek).",
  odpoved: "Odpověď na nabídku – detail, proces odeslání, kontaktní údaje, přílohy a zprávy.",
  "muj-ucet-oX5":
    "Uchazečský účet – ActiAgenti, změna hesla/e-mailu, e-maily, zařízení, historie odpovědí, zprávy a profil (18 stránek).",
  "napoveda-a-faq": "Nápověda a FAQ; část nápovědy mimo ceník a tikety čeká na dokončení.",
  "zadani-projektu": "Rozcestník, přehled a kontext projektu, pravidla spolupráce a dokumentace.",
  "otevrene-body-a-nalezy":
    "Souhrn otevřených bodů k doplnění a nálezů z dokumentace (překlepy, nekonzistence, logika/UX).",
};

const openQuestions = {
  admin: [
    "Objednávky – chybí funkcionalita.",
    "Zprávy – není dořešené mazání/odvolání zprávy zařazené k odeslání.",
    "Služby – obsah čeká na zadání (Členství, ActiBony, Typy inzercí, Ceníky).",
    "Nastavení – Smluvní dokumenty a Hostované služby (CRON) čekají na zadání; u Států chybí formulář Přidat stát.",
    "Inzerenti – chybí podklady k Členství, Historii účtu a potvrzovacím dialogům.",
  ],
  business: [
    "Homepage a přihlášení – popis není v podkladech rozpracovaný.",
    "Nastavení účtu – chybí podklad pro změnu hesla a změnu e-mailu.",
    "Nabídky – chybí odkazy u možností podle stavu a kroků průvodce.",
    "Banky, měny a kurzy – rozhodnout, zda data tahat z API.",
  ],
  public: [
    "Rozcestník Public – přidat položku Zprávy.",
    "Chybí prázdné stavy Odpovědí, Uložených nabídek a ActiAgentů.",
  ],
  cross: [
    "AiDevBoard – není součástí zadání, pouze doporučený dashboard.",
    "Zadání v Google Docs po převodu do BookStacku označit jako archiv.",
  ],
};

const bookTitleById = new Map(
  index.map((book) => [`book-${book.slug}`, { title: book.title, shelf: book.shelf, slug: book.slug }]),
);

const shelfOrder = ["admin", "business", "public", "zadani"];
const shelfDescriptions = {
  admin: "Administrace ActiJobs – homepage, tikety, inzerenti, uchazeči, inzerce, účetnictví, promokódy, zprávy, nastavení, služby a navigace.",
  business: "Firemní portál ActiJobs – registrace, speciální stavy, předstránka a home, ceník, nákup služeb, můj účet, nabídky, odpovědi a podklady.",
  public: "Veřejný portál ActiJobs – registrace a přihlášení, home, hledání, nabídky, odpověď, můj účet a nápověda/FAQ.",
  zadani: "Zadání a řídicí podklady projektu – přehled/kontext, pravidla spolupráce, otevřené body a nálezy.",
};
const shelfSteps = shelfOrder.map((shelf) => {
  const books = index.filter((book) => book.shelf === shelf);
  const pageCount = books.reduce((total, book) => total + book.page_count, 0);
  return {
    id: `shelf-${shelf}`,
    app_key: shelf === "zadani" ? "cross" : shelf,
    title: `BookStack police: ${shelfMeta[shelf]?.label ?? shelf}`,
    summary: `${books.length} knih · ${pageCount} stránek`,
    detail: `${shelfDescriptions[shelf]}

BookStack: https://bookstack.vpn.actijobs.com/shelves/${shelf}`,
    status: shelf === "zadani" ? "done" : "partial",
    open_questions: openQuestions[shelf === "zadani" ? "cross" : shelf] ?? [],
    diagram_ids: shelf === "zadani" ? [] : ["flow-apps"],
    screen_ids: shelf === "public" ? ["home", "detail", "auth"] : shelf === "business" ? ["business", "auth"] : [],
  };
});

const bookSteps = index.map((book) => {
  const meta = shelfMeta[book.shelf] ?? { app: "cross", label: "Zadání" };
  const pageList = book.pages
    .map((page) => {
      const cleanTitle = page.title.replace(/\s+/g, " ").trim().slice(0, 140);
      return `• ${cleanTitle} — https://bookstack.vpn.actijobs.com${page.href}`;
    })
    .join(String.fromCharCode(10));
  const detail = `${summaries[book.slug] ?? `${book.title} – ${book.page_count} stránek v BookStacku.`}

BookStack zdroj: https://bookstack.vpn.actijobs.com/books/${book.slug}

Všech ${book.page_count} stránek:
${pageList}`;
  let status = "partial";
  if (book.shelf === "zadani") status = "done";
  if (["sluzby", "zpravy", "podklady"].includes(book.slug)) status = "needs_decision";
  if (book.title.includes("Nápověda")) status = "needs_decision";
  return {
    id: `book-${book.slug}`,
    parent_id: `shelf-${book.shelf}`,
    app_key: meta.app,
    title: `BookStack: ${book.title}`,
    summary: summaries[book.slug] ?? `${book.page_count} stránek v BookStacku`,
    detail,
    status,
    open_questions: [],
    diagram_ids: meta.app === "cross" ? [] : ["flow-apps"],
    screen_ids: meta.app === "public" ? ["home", "detail", "auth"] : meta.app === "business" ? ["business", "auth"] : [],
  };
});

const taskTitlesByWave = {
  w0: [
    "Projít BookStack police Admin/Business/Public/Zadání a sestavit mapu modulů",
    "Read-only scaffold repa ActiJobs – sloupce, controllery, migrace a závislosti",
  ],
  w1: [
    "Public – Home, hledání a ukládání ActiAgentů",
    "Public – Výpis a detail nabídky, sdílení a nahlášení",
    "Public – Odpověď, přílohy a kontaktní údaje",
    "Public – Můj účet, zprávy, historie odpovědí a profil",
  ],
  w2: [
    "Business – Registrace firmy, IČO/ARES a smluvní dokumenty",
    "Business – Firemní účet, podúčty, firmy a subjekty",
    "Business – Inzertní profil, logo, názvy a stavy",
    "Business – Nová nabídka, inzerce, zvýhodnění a blokace",
    "Business – Odpovědi, ceník, nákup služeb a ActiBony",
  ],
  w3: [
    "Admin – Inzerce, inzerenti a uchazeči (výpisy, detaily, hromadné akce)",
    "Admin – Tikety a jejich typy (14 stránek)",
    "Admin – Účetnictví, objednávky, doklady, dobropisy a bankovní výpis",
    "Admin – Nastavení: státy, banky, měny, kurzy, jazyky a datové zdroje",
    "Admin – Profese, právní formy, obory činností a číselníky",
  ],
  w4: [
    "Integrace – GoPay, Fio, Postmark, ARES, geocoder a Infisical dle docs",
    "AiDevBoard / MCP doplňkový dashboard – pouze pokud bude schváleno",
    "Regresní testy, warningy a release checklist pro produkci",
  ],
};

const makeTasks = () => {
  const tasks = [];
  let order = 0;
  for (const [waveId, titles] of Object.entries(taskTitlesByWave)) {
    titles.forEach((title, index) => {
      const id = `aj-t${order}`;
      tasks.push({
        id,
        wave_id: `aj-${waveId}`,
        title,
        description: `Naplánováno scaffoldingem z BookStacku a read-only analýzy repa ActiJobs.`,
        role_key: index === 0 && waveId === "w0" ? "orchestrator" : "programmer",
        kind: "implementation",
        priority: 10 - index,
        acceptance_criteria: [
          "Odpovídá BookStack zadání a existujícím konvencím repa",
          "Pokryto testy a ověřeno buildem",
        ],
        dependency_ids: order > 0 ? [tasks[order - 1].id] : [],
        state: waveId === "w0" ? "approved" : "draft",
        materialized_task_id: null,
      });
      order += 1;
    });
  }
  return tasks;
};

const workspace = {
  schema_version: 1,
  mode: "existing_project",
  overview: {
    summary:
      "ActiJobs je pracovní portál složený ze tří aplikací (Business, Public, Admin) nad sdílenou knihovnou Au.Net/Au.Net.UI. Repo D:\\dev\\ActiJobs obsahuje 4 runtime projekty (Public.Server, Business.Server, Admin.Server, StaticContent) + AppHost Aspire, Release.sln, PostgreSQL EF Core migrace, MongoDB přílohy, Redis, Blazor hybrid a integrace GoPay/Fio/ARES/Postmark/Infisical. Tato workspace je read-only scaffolding ze zadání v BookStacku (29 knih, 299 stránek) a struktury repa – nejde o zahájení programování úkolů.",
    apps: [
      { key: "business", name: "ActiJobs.Business", purpose: "Správa inzercí, firemní účty, podúčty, nabídky, odpovědi, služby, ActiBony a fakturace.", tech: ".NET 10 · Blazor hybrid / WASM islands · Au.Net.UI" },
      { key: "public", name: "ActiJobs.Public", purpose: "Vyhledávání a výpis nabídek, detail, odpovědi, ActiAgenti, zprávy a účet uchazeče.", tech: ".NET 10 · Blazor WASM host + API · Au.Net.UI" },
      { key: "admin", name: "ActiJobs.Admin", purpose: "Inzerce, inzerenti, uchazeči, tikety, účetnictví, promokódy, zprávy, nastavení a číselníky.", tech: ".NET 10 · Blazor WASM host + API · Au.Net.UI" },
      { key: "platform", name: "ActiJobs platforma", purpose: "StaticContent, AppHost (Aspire), PostgreSQL, MongoDB, Redis, identity a integrace.", tech: "PostgreSQL · MongoDB · Redis · Aspire · .NET 10" },
    ],
    tech_stack: [
      "PostgreSQL (EF Core, ActiJobsDbContext + ActiAdminDbContext)",
      "MongoDB (AnswerAttachment)",
      "Redis (identity/cache)",
      "Nejnovější .NET 10, ASP.NET Core",
      "Blazor hybrid – Business statické SSR + WASM islands, Public/Admin WASM host + API controllery",
      "Au.Net 1.1.44 + Au.Net.UI (Refactored komponenty)",
      "Aspire AppHost + Docker Compose + Infisical + Seq + OpenTelemetry",
      "Integrace GoPay, Fio, ARES, Postmark, geocoder",
      "Lokalizace JSON → Roslyn balíčky + cache",
    ],
    constraints: [
      "Enterprise produkce – žádná tajemství v repu, logách ani promptech; credentials řešit přes Infisical/env.",
      "Používat komponenty Au.Net.UI označené Refactored; staré komponenty nepoužívat.",
      "Repo ActiJobs je při scaffolding pouze read-only; žádné změny kódu před schválením plánu.",
      "Veškeré UI texty lokalizované (EN/CS balíčky).",
      "Nezpracovávat produkční ani vývojová tajemství v promptech či artefaktech.",
      "Aktuální lokální checkout je na vetvi feat/profession-publish-lock; projektový default branch je dev.",
    ],
    sources: [
      { kind: "repository", label: "Repo ActiJobs", url: "https://gitea.vpn.actijobs.com/ActiUnit/ActiJobs.git", note: "Lokální read-only scaffold D:\\dev\\ActiJobs; Release.sln, 4 runtime projekty, 58 EF migraci, 24 Razor souboru." },
      { kind: "bookstack", label: "BookStack – police Admin", url: "https://bookstack.vpn.actijobs.com/shelves/admin", note: "11 knih: Homepage, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví, Promokódy, Zprávy, Nastavení, Služby, Navigace adminu." },
      { kind: "bookstack", label: "BookStack – police Business", url: "https://bookstack.vpn.actijobs.com/shelves/business", note: "9 knih: Registrace, Speciální stavy, Předstránka a home, Ceník, Nákup služeb, Můj účet, Nabídky, Odpovědi, Podklady." },
      { kind: "bookstack", label: "BookStack – police Public", url: "https://bookstack.vpn.actijobs.com/shelves/public", note: "7 knih: Registrace a přihlášení, Home, Hledání, Nabídky, Odpověď, Můj účet, Nápověda a FAQ." },
      { kind: "bookstack", label: "BookStack – police Zadání", url: "https://bookstack.vpn.actijobs.com/shelves/zadani", note: "Zadání projektu + Otevřené body a nálezy." },
      ...index.map((book) => ({
        kind: "bookstack",
        label: `BookStack kniha: ${book.title}`,
        url: `https://bookstack.vpn.actijobs.com/books/${book.slug}`,
        note: `${book.page_count} stránek · police ${book.shelf}`,
      })),
    ],
  },
  steps: [
    ...shelfSteps,
    ...bookSteps,
    {
      id: "step-architecture",
      app_key: "cross",
      title: "Architektura a tech stack (scaffold repa)",
      summary: "4 runtime aplikace, AppHost Aspire, sdílená Au.Net knihovna, datová úložiště a integrace.",
      detail:
        "Zdroj: read-only analýza D:\\dev\\ActiJobs (větev feat/profession-publish-lock, 091a5a6d). Solutions: ActiJobs.sln, ActiJobs.Public.sln, ActiJobs.Business.sln, ActiJobs.Admin.sln, Release.sln. Runtime: Public.Server (5001), Business.Server (5002), Admin.Server (5003), StaticContent (5004), AppHost (Aspire). Data: PostgreSQL EF Core (ActiJobsDbContext + ActiAdminDbContext), MongoDB (AnswerAttachment), Redis, file system/CDN. Integrace: Infisical, Seq, OpenTelemetry, Postmark, GoPay, Fio, ARES, geocoder.",
      status: "partial",
      open_questions: [
        "RT-07 – lokální start blokuje Infisical 401 (platnost/allowlist machine identity); potřebné platné dev credentials nebo lokální override.",
        "Řada TODO v PLAN.md: centrální správa verzí, NuGet bez sibling Au.Net, middleware/healthcheck, warning baseline.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["business", "auth"],
    },
  ],
  diagrams: demoWorkspace.diagrams,
  data_models: [
    {
      id: "dm-actijobs",
      title: "ActiJobs – datový model (scaffold z EF DbContext)",
      description:
        "Hlavní entity z Database/Context/ActiJobsDbContext.cs a Admin.Database/ActiAdminDbContext.cs; sloupce jsou reprezentativní návrh pro vizualizaci.",
      entities: [
        {
          id: "business_accounts",
          name: "BusinessAccounts",
          description: "Účty inzerentů / firemní účty.",
          columns: [
            { id: "ba-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "ba-name", name: "Name", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "ba-ico", name: "Ico", data_type: "varchar(16)", nullable: true, primary_key: false, unique: true, default: null, notes: "IČO" },
            { id: "ba-status", name: "Status", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "stav účtu / členství" },
          ],
        },
        {
          id: "business_companies",
          name: "BusinessCompanies",
          description: "Firmy a subjekty přiřazené k účtu.",
          columns: [
            { id: "bc-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "bc-account", name: "BusinessAccountId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK BusinessAccounts" },
            { id: "bc-name", name: "Name", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "bc-legal", name: "LegalFormId", data_type: "uuid", nullable: true, primary_key: false, unique: false, default: null, notes: "FK právní formy" },
          ],
        },
        {
          id: "business_profiles",
          name: "BusinessProfiles",
          description: "Inzertní profily firem.",
          columns: [
            { id: "bp-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "bp-company", name: "BusinessCompanyId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK BusinessCompanies" },
            { id: "bp-name", name: "Name", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "bp-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "koncept / aktivní / blokovaný" },
          ],
        },
        {
          id: "offers",
          name: "Offers",
          description: "Nabídky práce.",
          columns: [
            { id: "of-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "of-profile", name: "BusinessProfileId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK BusinessProfiles" },
            { id: "of-title", name: "Title", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "of-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "koncept / aktivní / blokovaná / neaktivní" },
            { id: "of-published", name: "PublishedAt", data_type: "timestamptz", nullable: true, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
        {
          id: "advertisements",
          name: "Advertisements",
          description: "Inzerce / publikované inzeráty a jejich parametry.",
          columns: [
            { id: "ad-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "ad-offer", name: "OfferId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK Offers" },
            { id: "ad-type", name: "AdvertTypeId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK AdvertTypes" },
            { id: "ad-from", name: "ValidFrom", data_type: "timestamptz", nullable: true, primary_key: false, unique: false, default: null, notes: "" },
            { id: "ad-to", name: "ValidTo", data_type: "timestamptz", nullable: true, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
        {
          id: "answers",
          name: "Answers",
          description: "Odpovědi uchazečů na nabídky.",
          columns: [
            { id: "an-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "an-offer", name: "OfferId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK Offers" },
            { id: "an-user", name: "UserId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "uchazeč" },
            { id: "an-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "nová / zobrazená / odmítnutá / přijatá" },
          ],
        },
        {
          id: "orders",
          name: "Orders",
          description: "Objednávky služeb a inzerce.",
          columns: [
            { id: "or-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "or-account", name: "BusinessAccountId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK BusinessAccounts" },
            { id: "or-total", name: "TotalPrice", data_type: "numeric(12,2)", nullable: false, primary_key: false, unique: false, default: "0", notes: "" },
            { id: "or-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "nezaplaceno / zaplaceno / zrušeno" },
          ],
        },
        {
          id: "order_documents",
          name: "OrderDocuments",
          description: "Doklady k objednávkám (PF, VF, OD / dobropisy).",
          columns: [
            { id: "od-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "od-order", name: "OrderId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK Orders" },
            { id: "od-number", name: "Number", data_type: "varchar(32)", nullable: false, primary_key: false, unique: true, default: null, notes: "" },
            { id: "od-kind", name: "Kind", data_type: "varchar(16)", nullable: false, primary_key: false, unique: false, default: null, notes: "PF / VF / OD" },
          ],
        },
        {
          id: "transactions",
          name: "Transactions",
          description: "Platební transakce, ActiBony a bankovní výpis.",
          columns: [
            { id: "tr-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "tr-account", name: "BusinessAccountId", data_type: "uuid", nullable: true, primary_key: false, unique: false, default: null, notes: "FK BusinessAccounts" },
            { id: "tr-order", name: "OrderId", data_type: "uuid", nullable: true, primary_key: false, unique: false, default: null, notes: "FK Orders" },
            { id: "tr-amount", name: "Amount", data_type: "numeric(12,2)", nullable: false, primary_key: false, unique: false, default: "0", notes: "" },
          ],
        },
        {
          id: "tickets",
          name: "Tickets",
          description: "Support tikety Adminu (ověření firmy, schválení loga/názvu, nahlášený inzerát…).",
          columns: [
            { id: "ti-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "ti-company", name: "BusinessCompanyId", data_type: "uuid", nullable: true, primary_key: false, unique: false, default: null, notes: "FK BusinessCompanies" },
            { id: "ti-type", name: "Type", data_type: "varchar(64)", nullable: false, primary_key: false, unique: false, default: null, notes: "typ tiketu" },
            { id: "ti-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "otevřený / řešený / uzavřený" },
          ],
        },
        {
          id: "promo_codes",
          name: "PromoCodes",
          description: "Promokódy a jejich použití.",
          columns: [
            { id: "pc-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "pc-code", name: "Code", data_type: "varchar(32)", nullable: false, primary_key: false, unique: true, default: null, notes: "" },
            { id: "pc-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "aktivní / ukončený" },
          ],
        },
        {
          id: "actibons",
          name: "Actibons",
          description: "ActiBony – firemní kredit / peněženka a transakce.",
          columns: [
            { id: "ab-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "ab-account", name: "BusinessAccountId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK BusinessAccounts" },
            { id: "ab-amount", name: "Amount", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "" },
            { id: "ab-valid", name: "ValidUntil", data_type: "timestamptz", nullable: true, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
        {
          id: "memberships",
          name: "Memberships",
          description: "Členství firemních účtů a ceníky členství.",
          columns: [
            { id: "me-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "me-account", name: "BusinessAccountId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK BusinessAccounts" },
            { id: "me-price", name: "MembershipPriceId", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK MembershipPrices" },
            { id: "me-state", name: "State", data_type: "int", nullable: false, primary_key: false, unique: false, default: "0", notes: "aktivní / pozastavené / neaktivní" },
          ],
        },
        {
          id: "banks",
          name: "Banks",
          description: "Číselník bank podle státu.",
          columns: [
            { id: "bk-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "bk-code", name: "Code", data_type: "varchar(16)", nullable: false, primary_key: false, unique: true, default: null, notes: "" },
            { id: "bk-name", name: "Name", data_type: "varchar(120)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
        {
          id: "cultures",
          name: "Cultures",
          description: "Jazyky/lokalizace portálu.",
          columns: [
            { id: "cu-id", name: "Id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "cu-code", name: "Code", data_type: "varchar(12)", nullable: false, primary_key: false, unique: true, default: null, notes: "cs-CZ / en-US…" },
            { id: "cu-name", name: "Name", data_type: "varchar(120)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
      ],
      relations: [
        { id: "aj-r1", from_entity: "business_accounts", from_columns: ["Id"], to_entity: "business_companies", to_columns: ["BusinessAccountId"], cardinality: "one_to_many", label: "vlastní firmy/subjekty" },
        { id: "aj-r2", from_entity: "business_companies", from_columns: ["Id"], to_entity: "business_profiles", to_columns: ["BusinessCompanyId"], cardinality: "one_to_many", label: "má inzertní profily" },
        { id: "aj-r3", from_entity: "business_profiles", from_columns: ["Id"], to_entity: "offers", to_columns: ["BusinessProfileId"], cardinality: "one_to_many", label: "inzeruje nabídky" },
        { id: "aj-r4", from_entity: "offers", from_columns: ["Id"], to_entity: "advertisements", to_columns: ["OfferId"], cardinality: "one_to_many", label: "publikuje inzerci" },
        { id: "aj-r5", from_entity: "offers", from_columns: ["Id"], to_entity: "answers", to_columns: ["OfferId"], cardinality: "one_to_many", label: "přijímá odpovědi" },
        { id: "aj-r6", from_entity: "business_accounts", from_columns: ["Id"], to_entity: "orders", to_columns: ["BusinessAccountId"], cardinality: "one_to_many", label: "objednává služby" },
        { id: "aj-r7", from_entity: "orders", from_columns: ["Id"], to_entity: "order_documents", to_columns: ["OrderId"], cardinality: "one_to_many", label: "doklady PF/VF/OD" },
        { id: "aj-r8", from_entity: "business_accounts", from_columns: ["Id"], to_entity: "transactions", to_columns: ["BusinessAccountId"], cardinality: "one_to_many", label: "transakce" },
        { id: "aj-r9", from_entity: "orders", from_columns: ["Id"], to_entity: "transactions", to_columns: ["OrderId"], cardinality: "many_to_one", label: "platba objednávky" },
        { id: "aj-r10", from_entity: "business_companies", from_columns: ["Id"], to_entity: "tickets", to_columns: ["BusinessCompanyId"], cardinality: "one_to_many", label: "tikety" },
        { id: "aj-r11", from_entity: "business_accounts", from_columns: ["Id"], to_entity: "actibons", to_columns: ["BusinessAccountId"], cardinality: "one_to_many", label: "ActiBony" },
        { id: "aj-r12", from_entity: "business_accounts", from_columns: ["Id"], to_entity: "memberships", to_columns: ["BusinessAccountId"], cardinality: "one_to_many", label: "členství" },
      ],
    },
  ],
  prototype: {
    ...demoWorkspace.prototype,
    id: "proto-actijobs-scaffold",
    title: "ActiJobs – klikací prototyp (scaffold)",
    notes:
      "Statický HTML/CSS/JS prototyp bez backendu – ukázka pro ladění Briefu, vychází z BookStack obrazovek Home, Detail, Business a Přihlášení. Nejde o finální grafický návrh.",
  },
  plan: {
    status: "draft",
    milestones: [
      { id: "aj-m0", title: "M0 – Discovery a scaffolder", description: "BookStack indexace, read-only scaffold repa, rizika a plán.", status: "active", wave_ids: ["aj-w0"] },
      { id: "aj-m1", title: "M1 – Public", description: "Home, hledání, výpis/detail nabídky, odpovědi, ActiAgenti a účet uchazeče.", status: "planned", wave_ids: ["aj-w1"] },
      { id: "aj-m2", title: "M2 – Business", description: "Registrace firmy, firemní účet, inzertní profily, nabídky, odpovědi, ceník a ActiBony.", status: "planned", wave_ids: ["aj-w2"] },
      { id: "aj-m3", title: "M3 – Admin", description: "Inzerce, inzerenti, uchazeči, tikety, účetnictví, nastavení a číselníky.", status: "planned", wave_ids: ["aj-w3"] },
      { id: "aj-m4", title: "M4 – Integrace a release", description: "Platební a externí integrace, testy, warningy, dokumentace a produkční checklist.", status: "planned", wave_ids: ["aj-w4"] },
    ],
    waves: [
      { id: "aj-w0", milestone_id: "aj-m0", title: "Wave 0 – Discovery", sequence: 1, state: "approved" },
      { id: "aj-w1", milestone_id: "aj-m1", title: "Wave 1 – Public", sequence: 2, state: "draft" },
      { id: "aj-w2", milestone_id: "aj-m2", title: "Wave 2 – Business", sequence: 3, state: "draft" },
      { id: "aj-w3", milestone_id: "aj-m3", title: "Wave 3 – Admin", sequence: 4, state: "draft" },
      { id: "aj-w4", milestone_id: "aj-m4", title: "Wave 4 – Integrace a release", sequence: 5, state: "draft" },
    ],
    tasks: makeTasks(),
  },
  activity: [
    {
      id: "aj-a1",
      at: "2026-12-20T06:30:00.000Z",
      actor: "Scaffolding (read-only)",
      action: "Scaffold repa ActiJobs",
      detail:
        "Projekt ActiJobs byl přidán do Atria. Repo D:\\dev\\ActiJobs bylo prozkoumáno pouze read-only (větev feat/profession-publish-lock, 091a5a6d); nebyly provedeny žádné změny kódu.",
    },
    {
      id: "aj-a2",
      at: "2026-12-20T06:31:00.000Z",
      actor: "Scaffolding (BookStack index)",
      action: "Naimportováno 29 knih / 299 stránek zadání",
      detail:
        "Police Admin, Business, Public a Zadání byly zindexovány do logických kroků, diagramů a zdrojů. Otevřené body jsou převzaté ze stránky Otevřené body k doplnění (stav 30. 11. – 18. 12. 2026).",
    },
    {
      id: "aj-a3",
      at: "2026-12-20T06:32:00.000Z",
      actor: "Scaffolding (demo prototype)",
      action: "Připraven klikací prototyp a datový model",
      detail:
        "Prototyp je syntetická ukázka pro ladění UI; datový model vychází z názvů DbSetů v ActiJobsDbContext. Žádné úkoly nebyly vloženy do fronty ani spuštěny.",
    },
  ],
};

export const actijobsProject = {
  name: "ActiJobs",
  slug: "actijobs",
  description:
    "Pracovní portál ActiJobs (Business, Public, Admin) – Read-only scaffolding zadání z BookStacku a repa ActiJobs do Atrium Brief Workspace. Úkoly zatím nespouštět.",
  default_branch: "dev",
  repository_url: "https://gitea.vpn.actijobs.com/ActiUnit/ActiJobs.git",
};

export const actijobsWorkspace = workspace;
export const actijobsBookCount = bookTitleById.size;
