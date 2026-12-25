// Mock workspace data for the Atrium Brief demo project. Inspired by the ActiJobs BookStack
// shelves (Admin, Business, Public, Zadání) but synthetic and clearly labelled as demo data.
// Used by scripts/brief-demo/seed.mjs; no secret or real project data belongs here.

export const demoProject = {
  name: "ActiJobs – Briefing Demo (mock)",
  slug: "actijobs-briefing-demo",
  description:
    "Mockovací projekt pro ladění Atrium Brief Workspace. Data jsou syntetická ukázka prostředí, nejde o zpracování reálného ActiJobs zadání.",
  default_branch: "dev",
};

export const demoTasks = [
  {
    title: "M0 – Zmapovat zadání a architekturu",
    role_key: "orchestrator",
    status: "backlog",
  },
  {
    title: "M1 – Public: Home, hledání a detail nabídky",
    role_key: "programmer",
    status: "backlog",
  },
  {
    title: "M2 – Business: průvodce nabídkou a firemní účet",
    role_key: "programmer",
    status: "backlog",
  },
  {
    title: "M3 – Admin: inzerce, inzerenti, tikety a nastavení",
    role_key: "programmer",
    status: "backlog",
  },
];

const prototypeHtml = `<!doctype html>
<html lang="cs">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ActiJobs – klikací prototyp</title>
<style>
  :root { color-scheme: light; --bg:#f5f7fb; --card:#ffffff; --ink:#10203a; --muted:#5c6b82; --line:#dfe6f0; --brand:#0f766e; --brand-2:#0d9488; --warn:#b45309; --danger:#b91c1c; }
  * { box-sizing: border-box; }
  body { margin:0; font-family: "Segoe UI", system-ui, sans-serif; background:var(--bg); color:var(--ink); }
  header { display:flex; align-items:center; gap:16px; padding:14px 24px; background:var(--card); border-bottom:1px solid var(--line); position:sticky; top:0; z-index:2; }
  .brand { font-weight:700; font-size:18px; color:var(--brand); letter-spacing:-0.02em; }
  nav { display:flex; gap:6px; margin-left:auto; flex-wrap:wrap; }
  nav button { border:1px solid var(--line); background:#fff; color:var(--ink); border-radius:8px; padding:7px 11px; cursor:pointer; font-size:13px; }
  nav button.active, nav button:hover { border-color:var(--brand); color:var(--brand); background:#ecfdf5; }
  main { max-width:1080px; margin:24px auto; padding:0 20px 40px; }
  .screen { display:none; }
  .screen.active { display:block; }
  .hero { background:linear-gradient(135deg,#0f766e,#115e59); color:#fff; border-radius:16px; padding:28px; }
  .hero h1 { margin:0 0 8px; font-size:28px; }
  .hero p { margin:0; opacity:.9; }
  .search { display:flex; gap:8px; margin-top:18px; }
  .search input { flex:1; min-width:0; border:0; border-radius:10px; padding:11px 13px; font-size:14px; }
  .search button, .btn { border:0; border-radius:10px; padding:10px 14px; background:var(--brand); color:#fff; font-weight:600; cursor:pointer; }
  .btn.secondary { background:#fff; color:var(--brand); border:1px solid var(--line); }
  .btn.ghost { background:transparent; color:var(--muted); border:1px solid var(--line); }
  .grid { display:grid; grid-template-columns:repeat(auto-fit,minmax(250px,1fr)); gap:14px; margin-top:18px; }
  .card { background:var(--card); border:1px solid var(--line); border-radius:14px; padding:16px; }
  .card h3 { margin:0 0 4px; font-size:16px; }
  .muted { color:var(--muted); font-size:13px; }
  .badge { display:inline-block; border-radius:999px; padding:3px 9px; font-size:11px; font-weight:600; background:#e6fffb; color:var(--brand); }
  .badge.warn { background:#fff7ed; color:var(--warn); }
  .badge.danger { background:#fef2f2; color:var(--danger); }
  .badge.neutral { background:#eef2f7; color:var(--muted); }
  .row { display:flex; align-items:center; justify-content:space-between; gap:12px; padding:12px 0; border-bottom:1px solid var(--line); }
  .row:last-child { border-bottom:0; }
  .stack { display:grid; gap:12px; margin-top:16px; }
  label { display:grid; gap:5px; font-size:13px; color:var(--muted); }
  input, select, textarea { border:1px solid var(--line); border-radius:9px; padding:9px 10px; font:inherit; color:var(--ink); background:#fff; }
  form.card { display:grid; gap:12px; max-width:460px; }
  .split { display:grid; grid-template-columns:1.4fr 1fr; gap:18px; align-items:start; }
  .toast { position:fixed; right:20px; bottom:20px; background:#10203a; color:#fff; padding:11px 14px; border-radius:10px; font-size:13px; display:none; }
  .toast.show { display:block; }
  @media (max-width:760px) { .split { grid-template-columns:1fr; } header { flex-wrap:wrap; } nav { margin-left:0; } }
</style>
</head>
<body>
<header>
  <div class="brand">ActiJobs <span class="muted" style="font-weight:400">· prototyp</span></div>
  <nav>
    <button type="button" data-nav="home" class="active">Home / hledání</button>
    <button type="button" data-nav="detail">Detail nabídky</button>
    <button type="button" data-nav="business">Business</button>
    <button type="button" data-nav="auth">Přihlášení</button>
  </nav>
</header>
<main>
  <section class="screen active" id="screen-home" data-proto-screen="home">
    <div class="hero">
      <h1>Najděte práci, která vám sedne</h1>
      <p>Statický klikací prototyp pro ladění Atrium Briefu. Bez backendu, data jsou ukázková.</p>
      <div class="search">
        <input id="job-query" type="search" placeholder="Profese, firma nebo klíčové slovo…" aria-label="Hledat nabídku">
        <button type="button" id="job-search">Hledat</button>
      </div>
    </div>
    <div class="row" style="margin-top:20px">
      <div><strong>Doporučené nabídky</strong><div class="muted" id="job-count">3 nabídky</div></div>
      <select id="job-filter" aria-label="Filtr zaměstnání">
        <option value="">Všechny typy</option>
        <option value="Plný úvazek">Plný úvazek</option>
        <option value="Brigáda">Brigáda</option>
      </select>
    </div>
    <div class="grid" id="job-list"></div>
  </section>

  <section class="screen" id="screen-detail" data-proto-screen="detail">
    <div class="split">
      <div class="card">
        <span class="badge">Aktivní nabídka</span>
        <h1 style="margin:10px 0 4px;font-size:24px">Senior .NET / Blazor developer</h1>
        <div class="muted">Amrest s.r.o. · Praha · Plný úvazek · 90 000–130 000 Kč</div>
        <p style="line-height:1.6">Hledáme zkušeného vývojáře pro rozvoj pracovního portálu. Podílíte se na návrhu domény, API i Blazor hybrid UI a spolupracujete s produktovým týmem.</p>
        <h3>Co vás čeká</h3>
        <ul>
          <li>Návrh a vývoj modulů Public, Business a Admin</li>
          <li>PostgreSQL, migrace a integrace externích služeb</li>
          <li>Code review, testy a spolupráce s QA</li>
        </ul>
        <div style="display:flex;gap:8px;flex-wrap:wrap;margin-top:16px">
          <button type="button" class="btn" data-action="apply">Odpovědět na nabídku</button>
          <button type="button" class="btn secondary" data-action="save">Uložit nabídku</button>
          <button type="button" class="btn ghost" data-nav="home">Zpět na hledání</button>
        </div>
      </div>
      <aside class="card">
        <h3>Firma</h3>
        <p class="muted">Amrest s.r.o. · ověřený inzerent</p>
        <h3 style="margin-top:16px">Podmínky</h3>
        <div class="row"><span>Nástup</span><strong>Ihned</strong></div>
        <div class="row"><span>Vzdělání</span><strong>VŠ / praxe</strong></div>
        <div class="row"><span>Jazyky</span><strong>CS, EN B2</strong></div>
      </aside>
    </div>
  </section>

  <section class="screen" id="screen-business" data-proto-screen="business">
    <div class="row">
      <div><h1 style="margin:0;font-size:24px">Business přehled</h1><div class="muted">Ukázkový firemní účet Amrest s.r.o.</div></div>
      <button type="button" class="btn" data-action="new-listing">+ Nová nabídka</button>
    </div>
    <div class="grid">
      <div class="card"><div class="muted">Aktivní inzerce</div><div style="font-size:30px;font-weight:700">3</div><span class="badge">2 čekají na schválení</span></div>
      <div class="card"><div class="muted">ActiBony</div><div style="font-size:30px;font-weight:700">1 250</div><span class="badge neutral">platnost 90 dní</span></div>
      <div class="card"><div class="muted">Odpovědi</div><div style="font-size:30px;font-weight:700">48</div><span class="badge">12 nových</span></div>
    </div>
    <div class="card" style="margin-top:16px">
      <h3>Moje nabídky</h3>
      <div class="row"><div><strong>Senior .NET / Blazor developer</strong><div class="muted">Praha · zveřejněno 12. 12. 2026</div></div><span class="badge">Aktivní</span><button type="button" class="btn secondary" data-nav="detail">Detail</button></div>
      <div class="row"><div><strong>Účetní / mzdová účetní</strong><div class="muted">Brno · odesláno ke schválení</div></div><span class="badge warn">Ke schválení</span><button type="button" class="btn ghost" data-action="new-listing">Upravit</button></div>
      <div class="row"><div><strong>Obsluha kavárny – brigáda</strong><div class="muted">Olomouc · koncept</div></div><span class="badge neutral">Koncept</span><button type="button" class="btn ghost" data-action="new-listing">Pokračovat</button></div>
    </div>
  </section>

  <section class="screen" id="screen-auth" data-proto-screen="auth">
    <div class="split">
      <form class="card" id="auth-form">
        <h1 style="margin:0;font-size:22px">Přihlášení</h1>
        <p class="muted" style="margin:0">Prototypový formulář – po odeslání se přesune na Business přehled.</p>
        <label>E-mail<input type="email" value="demo@amrest.cz" required></label>
        <label>Heslo<input type="password" value="demo" required></label>
        <div style="display:flex;gap:8px;flex-wrap:wrap">
          <button type="submit" class="btn">Přihlásit se</button>
          <button type="button" class="btn secondary" data-action="register">Vytvořit účet</button>
        </div>
      </form>
      <div class="card">
        <h3>Registrace firmy</h3>
        <p class="muted">Ukázka kroků: e-mail → ověření → IČO firmy → ověření subjektu → první nabídka.</p>
        <div class="row"><span>1. Základní údaje</span><span class="badge">Hotovo</span></div>
        <div class="row"><span>2. Ověření e-mailu</span><span class="badge">Hotovo</span></div>
        <div class="row"><span>3. Ověření firmy</span><span class="badge warn">Čeká</span></div>
        <div class="row"><span>4. První nabídka</span><span class="badge neutral">Plánováno</span></div>
      </div>
    </div>
  </section>
</main>
<div class="toast" id="toast" role="status"></div>
<script>
  const jobs = [
    { title: "Senior .NET / Blazor developer", company: "Amrest s.r.o.", city: "Praha", type: "Plný úvazek", pay: "90–130 tis. Kč" },
    { title: "Účetní / mzdová účetní", company: "KFC", city: "Brno", type: "Plný úvazek", pay: "45–55 tis. Kč" },
    { title: "Obsluha kavárny – brigáda", company: "Amrest s.r.o.", city: "Olomouc", type: "Brigáda", pay: "160 Kč/hod" }
  ];
  function showToast(text) {
    const el = document.getElementById("toast");
    el.textContent = text;
    el.classList.add("show");
    setTimeout(() => el.classList.remove("show"), 2200);
  }
  function go(screen) {
    document.querySelectorAll(".screen").forEach((el) => el.classList.toggle("active", el.id === "screen-" + screen));
    document.querySelectorAll("nav button").forEach((el) => el.classList.toggle("active", el.dataset.nav === screen));
    window.scrollTo({ top: 0 });
  }
  function renderJobs() {
    const query = (document.getElementById("job-query").value || "").toLowerCase().trim();
    const type = document.getElementById("job-filter").value;
    const list = document.getElementById("job-list");
    const filtered = jobs.filter((job) =>
      (!query || (job.title + " " + job.company + " " + job.city).toLowerCase().includes(query)) &&
      (!type || job.type === type)
    );
    document.getElementById("job-count").textContent = filtered.length + " nabídky";
    list.innerHTML = filtered.map((job) =>
      '<article class="card"><span class="badge">' + job.type + '</span><h3 style="margin-top:10px">' + job.title + '</h3>' +
      '<div class="muted">' + job.company + ' · ' + job.city + '</div><div style="margin:10px 0;font-weight:600">' + job.pay + '</div>' +
      '<button type="button" class="btn secondary" data-nav="detail">Detail nabídky</button></article>'
    ).join("") || '<div class="card muted">Žádná nabídka neodpovídá filtru.</div>';
  }
  document.addEventListener("click", (event) => {
    const nav = event.target.closest("[data-nav]");
    if (nav) { go(nav.dataset.nav); return; }
    const action = event.target.closest("[data-action]");
    if (!action) return;
    const kind = action.dataset.action;
    if (kind === "apply") showToast("Odpověď odeslána (mock).");
    if (kind === "save") showToast("Nabídka uložena mezi uložené (mock).");
    if (kind === "register") showToast("Registrace firmy spuštěna (mock).");
    if (kind === "new-listing") showToast("Průvodce novou nabídkou (mock).");
  });
  document.getElementById("job-search").addEventListener("click", renderJobs);
  document.getElementById("job-query").addEventListener("input", renderJobs);
  document.getElementById("job-filter").addEventListener("change", renderJobs);
  document.getElementById("auth-form").addEventListener("submit", (event) => {
    event.preventDefault();
    showToast("Přihlášeno (mock).");
    go("business");
  });
  renderJobs();
</script>
</body>
</html>`;

export const demoWorkspace = {
  schema_version: 1,
  mode: "mock",
  overview: {
    summary:
      "ActiJobs je pracovní portál složený ze tří navazujících aplikací: Business pro inzerenty (správa inzercí), Public pro uchazeče o práci (hledání a odpovědi) a Admin pro správu dat a nastavení portálu. Tento projekt je mockovací ukázka pro ladění Atrium Brief Workspace podle BookStack polic Admin, Business, Public a Zadání.",
    apps: [
      {
        key: "business",
        name: "ActiJobs.Business",
        purpose: "Správa inzercí, firemních účtů, služeb, ActiBonů, objednávek a fakturace.",
        tech: ".NET · Blazor hybrid · Au.Net.UI",
      },
      {
        key: "public",
        name: "ActiJobs.Public",
        purpose: "Vyhledávání nabídek práce, detail nabídky, odpovědi, uložené nabídky a uživatelský účet.",
        tech: ".NET · Blazor hybrid · Au.Net.UI",
      },
      {
        key: "admin",
        name: "ActiJobs.Admin",
        purpose: "Správa inzerce, inzerentů, uchazečů, tiketů, účtování a globálního nastavení portálu.",
        tech: ".NET · Blazor hybrid · Au.Net.UI",
      },
    ],
    tech_stack: [
      "PostgreSQL 17",
      "Nejnovější .NET",
      "Blazor hybrid (Server + WASM s dynamickým přepínáním)",
      "Sdílená knihovna Au.Net a UI knihovna Au.Net.UI (Refactored komponenty)",
      "ASP.NET Core Identity bez externího poskytovatele",
      "Lokalizace z JSON balíčků přes Roslyn kompilátor + cache",
    ],
    constraints: [
      "Enterprise produkt určený do produkce – kvalita, testy a auditovatelnost.",
      "Používat výhradně komponenty Au.Net.UI označené Refactored; staré komponenty nepoužívat.",
      "Veškeré UI texty multijazyčně (překladové balíčky + cache).",
      "Žádná tajemství v repu, logách ani promptech.",
      "Mock data nejsou zpracováním reálného ActiJobs projektu – slouží k ladění prostředí.",
    ],
    sources: [
      {
        kind: "bookstack",
        label: "BookStack – police Admin",
        url: "https://bookstack.vpn.actijobs.com/shelves/admin",
        note: "Homepage, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví, Promokódy, Zprávy, Nastavení, Služby, Navigace adminu.",
      },
      {
        kind: "bookstack",
        label: "BookStack – police Business",
        url: "https://bookstack.vpn.actijobs.com/shelves/business",
        note: "Registrace, Speciální stavy, Ceník, Nákup služeb, Můj účet, Nabídky, Odpovědi, Podklady.",
      },
      {
        kind: "bookstack",
        label: "BookStack – police Public",
        url: "https://bookstack.vpn.actijobs.com/shelves/public",
        note: "Registrace a přihlášení, Home, Hledání, Nabídky, Odpověď, Můj účet, Nápověda a FAQ.",
      },
      {
        kind: "bookstack",
        label: "BookStack – police Zadání",
        url: "https://bookstack.vpn.actijobs.com/shelves/zadani",
        note: "Přehled a kontext, Pravidla spolupráce a dokumentace, Otevřené body a nálezy.",
      },
      {
        kind: "note",
        label: "Mock demo",
        note: "Syntetická data vytvořená pro první náhled a ladění Brief Workspace; reálné zpracování ActiJobs přijde po odsouhlasení prostředí.",
      },
    ],
  },
  steps: [
    {
      id: "step-registration",
      app_key: "public",
      title: "Registrace a přihlášení",
      summary: "Jednotný vstup pro uchazeče i firmy, ověření e-mailu a obnova hesla.",
      detail:
        "Public: registrace uchazeče, přihlášení, obnova hesla, ověření e-mailu. Business: registrace firmy, ověření e-mailu, ověření firmy (IČO), převzetí již registrované firmy. Identity přes ASP.NET Core Identity, bez externího poskytovatele.",
      status: "partial",
      open_questions: [
        "Business Homepage a přihlášení nemají v podkladech rozpracovaný popis.",
        "Chybí podklad pro změnu hesla a změnu e-mailu v Nastavení účtu.",
      ],
      diagram_ids: ["state-registration"],
      screen_ids: ["auth"],
    },
    {
      id: "step-public-search",
      app_key: "public",
      title: "Home a hledání nabídek",
      summary: "Vyhledávání podle profese, firmy a klíčového slova, filtry a stránkování.",
      detail:
        "Home obsahuje vyhledávací pole, doporučené nabídky a filtr podle typu úvazku. Hledání podporuje profese, inzerenty a klíčová slova; prázdný stav a počty v kategoriích je potřeba sjednotit s reálnými daty.",
      status: "partial",
      open_questions: [
        "Počty v kategoriích jsou v mocku stejné (vzorová data).",
        "Sjednotit terminologii Inzerent vs Firma v prázdných stavech.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["home"],
    },
    {
      id: "step-public-detail",
      app_key: "public",
      title: "Detail nabídky a odpověď",
      summary: "Zobrazení nabídky, uložení, odpověď uchazeče a přehled vlastních odpovědí.",
      detail:
        "Detail nabídky zobrazuje firmu, podmínky, náplň práce a akce Uložit / Odpovědět. Odpověď vytváří záznam v Applications a je viditelná v Můj účet a v Admin → Uchazeči / Odpovědi.",
      status: "todo",
      open_questions: [
        "Prázdný stav Odpovědí pro uchazeče bez odpovědí chybí v podkladech.",
        "Prázdné stavy Uložených nabídek a ActiAgentů nejsou doloženy.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["detail"],
    },
    {
      id: "step-public-account",
      app_key: "public",
      title: "Můj účet, zprávy a uložené nabídky",
      summary: "Profil uchazeče, notifikace, zprávy, zařízení a bezpečnost účtu.",
      detail:
        "Můj účet obsahuje profil, uložené nabídky, odpovědi, zprávy a nastavení e-mailů a zařízení. Public rozcestník musí obsahovat položku Zprávy.",
      status: "partial",
      open_questions: [
        "Rozcestník Public – přidat položku Zprávy.",
        "Sjednotit relativní a absolutní formáty dat.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["home", "detail"],
    },
    {
      id: "step-business-listing",
      app_key: "business",
      title: "Nová nabídka – průvodce",
      summary: "Vícekrokový průvodce vytvořením inzerce včetně náhledu a odeslání ke schválení.",
      detail:
        "Kroky průvodce: základní údaje, popis pozice, lokalita, mzda, benefity, požadavky, kontakt a náhled. Koncept lze uložit a později dokončit; odesláním se nabídka dostane do schvalovacího procesu Adminu.",
      status: "needs_decision",
      open_questions: [
        "Jednotlivé kroky průvodce vytvořením nabídky chybí v BookStacku odkázané.",
        "Možnosti podle stavu nabídky (Aktivní, Neaktivní, Koncept, Blokované) – chybí odkazy.",
      ],
      diagram_ids: ["flow-apps", "algo-listing-approval"],
      screen_ids: ["business"],
    },
    {
      id: "step-business-company",
      app_key: "business",
      title: "Firmy, subjekty a ověření",
      summary: "Registrace firmy, ověření IČO, přidání další firmy a správa uživatelů.",
      detail:
        "Business umožňuje spravovat firmu/subjekty, kontaktní osoby, uživatelská práva a ověření. Ověření firem řeší Admin přes Tikety a existující registraci firmy.",
      status: "partial",
      open_questions: [
        "Tikety – chybí podklad pro Přidání další firmy a dokončení Nápovědy u Převzetí firmy.",
        "Sjednotit texty a terminologii (IČO, Ziskový subjekt, právní forma).",
      ],
      diagram_ids: ["flow-apps", "state-registration"],
      screen_ids: ["business", "auth"],
    },
    {
      id: "step-business-billing",
      app_key: "business",
      title: "Ceník, služby, ActiBony a fakturace",
      summary: "Nákup služeb a ActiBonů, objednávky, faktury a dobropisy.",
      detail:
        "Business ceník, nákup služeb, peněženka ActiBony, objednávky a fakturace; Admin Účetnictví spravuje objednávky a faktury. Platební metody a fakturační údaje se řídí nastavením státu.",
      status: "needs_decision",
      open_questions: [
        "Objednávky – chybí funkcionalita v zadání.",
        "Fakturace – chybí potvrzení ověření ověřovacím kódem a výsledek ověření.",
        "Banky, měny a kurzy – rozhodnout, zda data tahat z API.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["business"],
    },
    {
      id: "step-admin-moderation",
      app_key: "admin",
      title: "Admin – inzerce, inzerenti, uchazeči a tikety",
      summary: "Moderace nabídek, správa inzerentů a uchazečů, tiketový systém a zprávy.",
      detail:
        "Admin spravuje inzerci (výpis, detail, hledání, blokování, odblokování, schvalování), inzerenty (detail účtu, hromadné akce, ActiBony, fakturace), uchazeče a tikety. Události a zprávy jsou navazující moduly.",
      status: "partial",
      open_questions: [
        "Události – chybí funkcionalita; zablokování nabídky z tiketu není dořešené.",
        "Zprávy – mazání/odvolání zprávy zařazené k odeslání není dořešené.",
        "Inzerenti – chybí potvrzení akcí Ověřit, Odblokovat, Obnovit, Zablokovat a Smazat účet.",
      ],
      diagram_ids: ["flow-apps", "algo-listing-approval"],
      screen_ids: ["business"],
    },
    {
      id: "step-admin-settings",
      app_key: "admin",
      title: "Admin – nastavení, banky, měny, jazyky a data",
      summary: "Globální nastavení portálu: státy, banky, měny a kurzy, lokalizace, datové zdroje, služby.",
      detail:
        "Nastavení pokrývá státy, banky, měny a měnové kurzy, právní formy, obory činností, profese, smluvní dokumenty, hostované služby, datové zdroje a navigaci adminu. Každá sekce má seznam, detail, formulář, potvrzení a výsledkovou hlášku.",
      status: "partial",
      open_questions: [
        "Služby – obsah čeká na zadání (Členství, ActiBony, Typy inzercí, Ceníky).",
        "Nastavení – Smluvní dokumenty a Hostované služby (CRON) čekají na zadání.",
        "Datové zdroje – Profese, Seznamy, Firmy, Nabídky čekají na obsah.",
        "Přidat stát a fakturační údaje – chybí plné formuláře.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["business"],
    },
    {
      id: "step-integrations",
      app_key: "admin",
      title: "Integrace, e-maily a audit",
      summary: "Notifikace, e-mailové balíčky, napojení na externí služby a auditní stopa.",
      detail:
        "Zprávy a e-maily (šablony, fronta odesílání), napojení na platební systémy a API služeb, audit změn a role/oprávnění. AiDevBoard je doporučený doplňkový dashboard mimo zadání.",
      status: "todo",
      open_questions: [
        "Napojení plateb a fakturace není v zadání technicky specifikované.",
        "AiDevBoard – není součástí zadání, pouze doporučený nástroj.",
      ],
      diagram_ids: ["flow-apps"],
      screen_ids: ["business"],
    },
  ],
  diagrams: [
    {
      id: "flow-apps",
      title: "Tok mezi Public, Business a Admin",
      kind: "application_flow",
      description:
        "Základní aplikační tok ActiJobs: uchazeč hledá a odpovídá, firma spravuje nabídky a Admin schvaluje a moderuje.",
      nodes: [
        { id: "n-reg", kind: "screen", title: "Registrace / přihlášení", text: "Public a Business vstupní bod", x: 0.06, y: 0.42, group: "Public" },
        { id: "n-home", kind: "screen", title: "Public – Home / hledání", text: "Vyhledávání nabídek", x: 0.06, y: 0.12, group: "Public" },
        { id: "n-detail", kind: "screen", title: "Detail nabídky", text: "Nabídka a podmínky", x: 0.31, y: 0.12, group: "Public" },
        { id: "n-response", kind: "process", title: "Odpověď uchazeče", text: "Uloží Applications", x: 0.58, y: 0.12, group: "Public" },
        { id: "n-business", kind: "screen", title: "Business – Přehled", text: "Firemní účet a statistiky", x: 0.06, y: 0.72, group: "Business" },
        { id: "n-wizard", kind: "process", title: "Nová nabídka – průvodce", text: "Koncept → odeslání", x: 0.31, y: 0.72, group: "Business" },
        { id: "n-review", kind: "decision", title: "Schválení inzerce", text: "Admin kontrola", x: 0.58, y: 0.72, group: "Admin" },
        { id: "n-admin", kind: "screen", title: "Admin – Inzerce / Tikety", text: "Moderace a podpora", x: 0.84, y: 0.72, group: "Admin" },
        { id: "n-billing", kind: "process", title: "Objednávky a fakturace", text: "Služby, ActiBony, faktury", x: 0.58, y: 0.42, group: "Business" },
      ],
      edges: [
        { id: "e1", from: "n-home", to: "n-detail", kind: "flow", label: "výběr nabídky" },
        { id: "e2", from: "n-detail", to: "n-response", kind: "flow", label: "Odpovědět" },
        { id: "e3", from: "n-reg", to: "n-home", kind: "flow", label: "uchazeč" },
        { id: "e4", from: "n-reg", to: "n-business", kind: "flow", label: "firma" },
        { id: "e5", from: "n-business", to: "n-wizard", kind: "flow", label: "nová nabídka" },
        { id: "e6", from: "n-wizard", to: "n-review", kind: "flow", label: "odeslat ke schválení" },
        { id: "e7", from: "n-review", to: "n-detail", kind: "flow", label: "schváleno / aktivní" },
        { id: "e8", from: "n-review", to: "n-wizard", kind: "branch", label: "zamítnuto / úprava" },
        { id: "e9", from: "n-admin", to: "n-review", kind: "flow", label: "moderace" },
        { id: "e10", from: "n-wizard", to: "n-billing", kind: "flow", label: "služby / ActiBony" },
        { id: "e11", from: "n-billing", to: "n-business", kind: "flow", label: "fakturace" },
      ],
    },
    {
      id: "state-registration",
      title: "Stavový automat – registrace a ověření firmy",
      kind: "state_machine",
      description: "Stavy účtu a firmy od návštěvníka po aktivní ověřený firemní účet.",
      nodes: [
        { id: "s-start", kind: "start", title: "Návštěvník", text: "Nepřihlášený uživatel", x: 0.06, y: 0.45 },
        { id: "s-unverified", kind: "state", title: "Neověřený účet", text: "Registrace dokončena, e-mail neověřen", x: 0.31, y: 0.2 },
        { id: "s-email", kind: "state", title: "E-mail ověřen", text: "Může dokončit profil firmy", x: 0.31, y: 0.7 },
        { id: "s-company", kind: "state", title: "Firma čeká na ověření", text: "IČO / subjekt čeká na Admin", x: 0.58, y: 0.7 },
        { id: "s-active", kind: "state", title: "Aktivní firemní účet", text: "Může vytvářet nabídky", x: 0.84, y: 0.7 },
        { id: "s-blocked", kind: "state", title: "Blokovaný účet", text: "Admin blokace / bez přístupu", x: 0.58, y: 0.2 },
      ],
      edges: [
        { id: "t1", from: "s-start", to: "s-unverified", kind: "transition", label: "registrace" },
        { id: "t2", from: "s-unverified", to: "s-email", kind: "transition", label: "ověřit e-mail" },
        { id: "t3", from: "s-email", to: "s-company", kind: "transition", label: "přidat firmu / IČO" },
        { id: "t4", from: "s-company", to: "s-active", kind: "transition", label: "Admin ověří" },
        { id: "t5", from: "s-company", to: "s-blocked", kind: "transition", label: "Admin zamítne / zablokuje" },
        { id: "t6", from: "s-active", to: "s-blocked", kind: "transition", label: "blokace účtu" },
      ],
    },
    {
      id: "algo-listing-approval",
      title: "Algoritmus schválení nabídky",
      kind: "algorithm",
      description: "Deterministický návrh validace a schválení inzerce před zveřejněním na Public.",
      nodes: [
        { id: "a-start", kind: "start", title: "Start", text: "Firma odešle nabídku", x: 0.04, y: 0.45 },
        { id: "a-validate", kind: "process", title: "Validace polí", text: "Povinné údaje, mzda, kontakt", x: 0.22, y: 0.45 },
        { id: "a-duplicate", kind: "decision", title: "Duplicita?", text: "Stejná firma + pozice", x: 0.42, y: 0.45 },
        { id: "a-autocheck", kind: "process", title: "Automatické kontroly", text: "Vulgární slova, odkazy, sankce", x: 0.62, y: 0.45 },
        { id: "a-review", kind: "decision", title: "Ruční kontrola?", text: "Riziko / nový inzerent", x: 0.82, y: 0.45 },
        { id: "a-reject", kind: "end", title: "Zamítnuto / vráceno", text: "Firma dostane důvod", x: 0.42, y: 0.82 },
        { id: "a-publish", kind: "end", title: "Zveřejněno", text: "Nabídka je aktivní na Public", x: 0.82, y: 0.12 },
      ],
      edges: [
        { id: "b1", from: "a-start", to: "a-validate", kind: "flow", label: "" },
        { id: "b2", from: "a-validate", to: "a-duplicate", kind: "flow", label: "ok" },
        { id: "b3", from: "a-validate", to: "a-reject", kind: "branch", label: "chyba" },
        { id: "b4", from: "a-duplicate", to: "a-autocheck", kind: "flow", label: "ne" },
        { id: "b5", from: "a-duplicate", to: "a-reject", kind: "branch", label: "ano" },
        { id: "b6", from: "a-autocheck", to: "a-review", kind: "flow", label: "ok" },
        { id: "b7", from: "a-autocheck", to: "a-reject", kind: "branch", label: "nález" },
        { id: "b8", from: "a-review", to: "a-publish", kind: "flow", label: "bez rizika" },
        { id: "b9", from: "a-review", to: "a-reject", kind: "branch", label: "Admin zamítne" },
      ],
    },
  ],
  data_models: [
    {
      id: "dm-core",
      title: "Core datový model ActiJobs",
      description: "Zjednodušený relační model pro účty, firmy, nabídky, odpovědi, objednávky, faktury a tikety.",
      entities: [
        {
          id: "companies",
          name: "companies",
          description: "Firmy / inzerenti.",
          columns: [
            { id: "companies-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "companies-name", name: "name", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "Název firmy" },
            { id: "companies-ico", name: "ico", data_type: "varchar(16)", nullable: true, primary_key: false, unique: true, default: null, notes: "IČO" },
            { id: "companies-status", name: "status", data_type: "company_status", nullable: false, primary_key: false, unique: false, default: "'unverified'", notes: "unverified / verified / blocked" },
          ],
        },
        {
          id: "users",
          name: "users",
          description: "Uživatelské účty a jejich vazba na firmu.",
          columns: [
            { id: "users-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "users-company", name: "company_id", data_type: "uuid", nullable: true, primary_key: false, unique: false, default: null, notes: "FK companies.id" },
            { id: "users-email", name: "email", data_type: "varchar(320)", nullable: false, primary_key: false, unique: true, default: null, notes: "Login" },
            { id: "users-verified", name: "email_verified_at", data_type: "timestamptz", nullable: true, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
        {
          id: "job_listings",
          name: "job_listings",
          description: "Inzerované nabídky práce.",
          columns: [
            { id: "listings-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "listings-company", name: "company_id", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK companies.id" },
            { id: "listings-title", name: "title", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "listings-status", name: "status", data_type: "listing_status", nullable: false, primary_key: false, unique: false, default: "'draft'", notes: "draft / pending / active / blocked / expired" },
            { id: "listings-published", name: "published_at", data_type: "timestamptz", nullable: true, primary_key: false, unique: false, default: null, notes: "" },
          ],
        },
        {
          id: "applications",
          name: "applications",
          description: "Odpovědi uchazečů na nabídky.",
          columns: [
            { id: "apps-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "apps-listing", name: "listing_id", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK job_listings.id" },
            { id: "apps-user", name: "user_id", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK users.id" },
            { id: "apps-status", name: "status", data_type: "application_status", nullable: false, primary_key: false, unique: false, default: "'new'", notes: "new / viewed / rejected / hired" },
          ],
        },
        {
          id: "orders",
          name: "orders",
          description: "Objednávky služeb a ActiBonů.",
          columns: [
            { id: "orders-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "orders-company", name: "company_id", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK companies.id" },
            { id: "orders-service", name: "service_id", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK services.id" },
            { id: "orders-total", name: "total_cents", data_type: "integer", nullable: false, primary_key: false, unique: false, default: "0", notes: "" },
            { id: "orders-status", name: "status", data_type: "order_status", nullable: false, primary_key: false, unique: false, default: "'open'", notes: "open / paid / cancelled" },
          ],
        },
        {
          id: "invoices",
          name: "invoices",
          description: "Vystavené faktury a dobropisy.",
          columns: [
            { id: "inv-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "inv-order", name: "order_id", data_type: "uuid", nullable: false, primary_key: false, unique: false, default: null, notes: "FK orders.id" },
            { id: "inv-number", name: "number", data_type: "varchar(32)", nullable: false, primary_key: false, unique: true, default: null, notes: "" },
            { id: "inv-total", name: "total_cents", data_type: "integer", nullable: false, primary_key: false, unique: false, default: "0", notes: "" },
          ],
        },
        {
          id: "tickets",
          name: "tickets",
          description: "Support tikety Adminu.",
          columns: [
            { id: "tickets-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "tickets-company", name: "company_id", data_type: "uuid", nullable: true, primary_key: false, unique: false, default: null, notes: "FK companies.id" },
            { id: "tickets-subject", name: "subject", data_type: "varchar(200)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "tickets-status", name: "status", data_type: "ticket_status", nullable: false, primary_key: false, unique: false, default: "'open'", notes: "open / in_progress / closed" },
          ],
        },
        {
          id: "services",
          name: "services",
          description: "Typy inzercí a doplňkových služeb.",
          columns: [
            { id: "services-id", name: "id", data_type: "uuid", nullable: false, primary_key: true, unique: true, default: "gen_random_uuid()", notes: "" },
            { id: "services-code", name: "code", data_type: "varchar(32)", nullable: false, primary_key: false, unique: true, default: null, notes: "" },
            { id: "services-name", name: "name", data_type: "varchar(120)", nullable: false, primary_key: false, unique: false, default: null, notes: "" },
            { id: "services-price", name: "price_cents", data_type: "integer", nullable: false, primary_key: false, unique: false, default: "0", notes: "" },
          ],
        },
      ],
      relations: [
        { id: "rel-company-users", from_entity: "companies", from_columns: ["id"], to_entity: "users", to_columns: ["company_id"], cardinality: "one_to_many", label: "má uživatele" },
        { id: "rel-company-listings", from_entity: "companies", from_columns: ["id"], to_entity: "job_listings", to_columns: ["company_id"], cardinality: "one_to_many", label: "inzeruje nabídky" },
        { id: "rel-listing-apps", from_entity: "job_listings", from_columns: ["id"], to_entity: "applications", to_columns: ["listing_id"], cardinality: "one_to_many", label: "přijímá odpovědi" },
        { id: "rel-user-apps", from_entity: "users", from_columns: ["id"], to_entity: "applications", to_columns: ["user_id"], cardinality: "one_to_many", label: "podává odpovědi" },
        { id: "rel-company-orders", from_entity: "companies", from_columns: ["id"], to_entity: "orders", to_columns: ["company_id"], cardinality: "one_to_many", label: "objednává" },
        { id: "rel-service-orders", from_entity: "services", from_columns: ["id"], to_entity: "orders", to_columns: ["service_id"], cardinality: "one_to_many", label: "je objednána" },
        { id: "rel-order-invoices", from_entity: "orders", from_columns: ["id"], to_entity: "invoices", to_columns: ["order_id"], cardinality: "one_to_many", label: "fakturuje" },
        { id: "rel-company-tickets", from_entity: "companies", from_columns: ["id"], to_entity: "tickets", to_columns: ["company_id"], cardinality: "one_to_many", label: "otevírá tikety" },
      ],
    },
  ],
  prototype: {
    id: "proto-actijobs",
    title: "ActiJobs – klikací prototyp (mock)",
    html: prototypeHtml,
    screens: [
      { id: "home", title: "Home / hledání", description: "Vyhledávání a filtr nabídek práce." },
      { id: "detail", title: "Detail nabídky", description: "Nabídka, podmínky, odpověď a uložení." },
      { id: "business", title: "Business přehled", description: "Firemní dashboard, nabídky, ActiBony." },
      { id: "auth", title: "Přihlášení / registrace", description: "Přihlášení a kroky registrace firmy." },
    ],
    notes: "Statický HTML/CSS/JS prototyp bez backendu. Navigace přes tlačítka v hlavičce a v kartách.",
    updated_at: "2026-12-20T06:00:00.000Z",
  },
  plan: {
    status: "approved",
    milestones: [
      { id: "m0", title: "M0 – Discovery a architektura", description: "Zmapování zadání, architektury, datového modelu a základních toků.", status: "done", wave_ids: ["w0"] },
      { id: "m1", title: "M1 – Public MVP", description: "Home, hledání, detail nabídky, registrace a odpověď uchazeče.", status: "active", wave_ids: ["w1"] },
      { id: "m2", title: "M2 – Business portál", description: "Firemní účet, průvodce nabídkou, subjekty, služby a ActiBony.", status: "planned", wave_ids: ["w2"] },
      { id: "m3", title: "M3 – Admin a integrace", description: "Moderace, tikety, nastavení portálu, účtování a integrace.", status: "planned", wave_ids: ["w3"] },
    ],
    waves: [
      { id: "w0", milestone_id: "m0", title: "Wave 0 – Discovery", sequence: 1, state: "done" },
      { id: "w1", milestone_id: "m1", title: "Wave 1 – Public MVP", sequence: 2, state: "materialized" },
      { id: "w2", milestone_id: "m2", title: "Wave 2 – Business portál", sequence: 3, state: "draft" },
      { id: "w3", milestone_id: "m3", title: "Wave 3 – Admin a integrace", sequence: 4, state: "draft" },
    ],
    tasks: [
      { id: "t0", wave_id: "w0", title: "Zmapovat BookStack zadání a architekturu", role_key: "orchestrator", kind: "implementation", priority: 10, acceptance_criteria: ["Architektura a moduly popsány", "Otevřené body evidovány"], dependency_ids: [], state: "done", materialized_task_id: null },
      { id: "t1", wave_id: "w0", title: "Připravit datový model a ER diagram", role_key: "programmer", kind: "implementation", priority: 8, acceptance_criteria: ["ER diagram odpovídá doméně", "Vazby mají kardinalitu"], dependency_ids: ["t0"], state: "done", materialized_task_id: null },
      { id: "t2", wave_id: "w1", title: "Public – Home a hledání nabídek", role_key: "programmer", kind: "implementation", priority: 9, acceptance_criteria: ["Vyhledávání podle profese/firmy/klíčového slova", "Prázdný stav a stránkování"], dependency_ids: ["t1"], state: "in_progress", materialized_task_id: null },
      { id: "t3", wave_id: "w1", title: "Public – Detail nabídky a odpověď", role_key: "programmer", kind: "implementation", priority: 8, acceptance_criteria: ["Detail zobrazí podmínky a firmu", "Odpověď se uloží a je vidět v účtu"], dependency_ids: ["t2"], state: "approved", materialized_task_id: null },
      { id: "t4", wave_id: "w1", title: "Public – Registrace a přihlášení", role_key: "programmer", kind: "implementation", priority: 8, acceptance_criteria: ["Registrace, login, obnova hesla", "Ověření e-mailu"], dependency_ids: ["t1"], state: "approved", materialized_task_id: null },
      { id: "t5", wave_id: "w2", title: "Business – průvodce novou nabídkou", role_key: "programmer", kind: "implementation", priority: 9, acceptance_criteria: ["Kroky průvodce a koncept", "Odeslání ke schválení"], dependency_ids: ["t2"], state: "draft", materialized_task_id: null },
      { id: "t6", wave_id: "w2", title: "Business – firmy, subjekty a ověření", role_key: "programmer", kind: "implementation", priority: 8, acceptance_criteria: ["Detail firmy a uživatelé", "Ověření IČO"], dependency_ids: ["t4"], state: "draft", materialized_task_id: null },
      { id: "t7", wave_id: "w2", title: "Business – ceník, služby a ActiBony", role_key: "programmer", kind: "implementation", priority: 7, acceptance_criteria: ["Nákup služeb", "Přehled ActiBonů"], dependency_ids: ["t5"], state: "draft", materialized_task_id: null },
      { id: "t8", wave_id: "w3", title: "Admin – inzerce, inzerenti, uchazeči a tikety", role_key: "programmer", kind: "implementation", priority: 8, acceptance_criteria: ["Moderace nabídek", "Tiketové akce"], dependency_ids: ["t5"], state: "draft", materialized_task_id: null },
      { id: "t9", wave_id: "w3", title: "Admin – nastavení, banky, měny a jazyky", role_key: "programmer", kind: "implementation", priority: 7, acceptance_criteria: ["CRUD číselníky", "Validace a výsledkové hlášky"], dependency_ids: ["t6"], state: "draft", materialized_task_id: null },
      { id: "t10", wave_id: "w3", title: "Integrace plateb, fakturace a audit", role_key: "programmer", kind: "implementation", priority: 6, acceptance_criteria: ["Objednávky a faktury", "Audit změn"], dependency_ids: ["t7", "t9"], state: "draft", materialized_task_id: null },
    ],
  },
  activity: [
    { id: "a1", at: "2026-12-20T06:00:00.000Z", actor: "Mock seed", action: "Demo workspace naplněn", detail: "Projekt ActiJobs – Briefing Demo (mock) byl naplněn syntetickými daty pro ladění prostředí." },
    { id: "a2", at: "2026-12-20T06:01:00.000Z", actor: "Aria (mock)", action: "Navrženy milníky a první vlna", detail: "M0–M3 a vlny w0–w3; první vlna označena jako materialized (mock)." },
    { id: "a3", at: "2026-12-20T06:02:00.000Z", actor: "Aria (mock)", action: "Vygenerován klikací prototyp", detail: "Statický HTML/CSS/JS prototyp se 4 obrazovkami (mock)." },
  ],
};
