# P10 — Brief Workspace v2: závěrečný report (20. 12. 2026)

Větev: `feat/brief-workspace-v2` (lokálně, nepushed). Produkce: https://atrium.ibolya.cz.
Server image `atrium-server:a12a541`, commit `a12a541` (backend validace/caps); poslední UI commit
`52beb3c` (instalovaný desktop), poslední datový seed `e6de98f`. Novější commity jsou už jen
data/generátor/testy/dokumentace bez potřeby restartu serveru nebo reinstalace desktopu.
Datové briefy v produkci: master rev 17 (2 640 uzlů / 777 hran), app rev 16, mock rev 16.

## Hotovo

- **Multi-app ActiJobs**: master projekt `ActiJobs` + nezávislé subprojekty `actijobs-admin`,
  `actijobs-business`, `actijobs-public` s vlastními týmy, pauznutými loopy, app-scoped briefy,
  plánovými vlnami a mockupy; všech 5 ActiJobs projektů je `paused`, 0 tasků.
- **Funkční pavouk**: 2,640 uzlů v masteru (299 page/screen, 1,345 action, 205 rule, 257 state,
  58 integration, 32 platform projects, 384 API actions), 777 hran (84 cross-app, všech 615 unikátních page linků); React Flow +
  dagre drill-down po vrstvách portfolio → app → book → page → akce/pravidla/stavy, vyhledávání,
  filtry, incoming/outgoing cross-app externí uzly v rozsahu vlastní aplikace; všechny
  interaktivní potomky v rámci stránky mají unikátní viditelné názvy (0 duplicit).
- **Katalog**: virtualizovaný strom 469/1,008/1,179/2,640 uzlů (1,500-node syntetický test),
  klávesnice včetně Home/End focusu, editace detailu, sdílený výběr s mapou, mockup v panelu.
- **ER model**: React Flow canvas, 46 entit (40 core + 6 lookup stubů), 611 core EF sloupců + 6 stub PK sloupců, všech 70 vazeb (0 dangling), PK/FK/unique/nullable
  markery, kardinalita včetně `many_to_one`, search i read-only, collapse/focus, editor + tabulka,
  rename sloupce udrží vazby.
- **Statické HTML wireframy**: deterministický `wireframe.ts` (Admin/Business/Public shelly,
  tokeny `#1A9A9B`/`#922176`, Open Sans, 45 KiB cap včetně CSP meta, malformed-data guardy);
  všech 299 screens a 1,807 interaktivních uzlů má anchor (698 item anchorů, 7 řádkových
  tabulkových anchorů, 431 action-bar anchorů, 671 sekčních anchorů); 1,393/1,393 BookStack image refs;
  5 stránek s BookStack tabulkami se renderuje jako skutečné HTML tabulky (hlavičky/řádky, escapování,
  řádkový limit) místo zploštěného textu; list/table screeny mají v náčrtu statický filtr
  (`data-filter` / `data-filter-item`, live ověřeno na „Stavy - Typ práce…“: 5 filtrovatelných
  řádků); všech 299 screens má konkrétní layout (0× generic / 0× public_shell); galerie 299 screens
  (virtualizace, preview, fullscreen, reload, HTML code/copy/download).
- **BookStack + repo stopa**: 299 stránek / 29 knih / 4 police, 26 kurátorovaných cross-app toků,
  268/299 screens mapováno na 54 reálných Razor routes (`Razor:` ref na page/action nodech),
  klikatelné source linky, 57 otevřených otázek v masteru, mock 13 knih / 15 zdrojů / 57 otázek;
  app karty v Overview mají deep-link do Catalogu předfiltrovaného na danou aplikaci.
- **Backend ochrana**: core validace v2 tvaru (unique ids, parent/screen/edge refs, caps) → 422
  na REST/MCP; workspace cap 7 MiB (DB CHECK 8 MiB), MCP response cap 10 MiB; 45 KiB boundary test;
  desktops defensivní filtrace malformed workspace.
- **QA opravy**: všech 5 P1 + 15 P2 nálezů z `P10_REVIEW.md` vyřešeno (včetně incoming cross-app,
  shared selection, source search/counts, undo resetu, ER rename/search, i18n CS, test stubů).
- **Dokumentace**: `docs/BRIEF_WORKSPACE.md`, `docs/CONTRACTS.md`, `docs/SECURITY.md`,
  `docs/TESTING.md`, `docs/adr/P10-brief-visualization.md`, `docs/BOOKSTACK_ACTIJOBS_MAP.md`.

## Ověření

- Desktop: 58 souborů / **452 testů zelených**, `tsc --noEmit` čistý, produkční Vite build OK.
- Rust: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` čisté;
  `cargo test -p atrium-core -p atrium-contracts` zelené; `p8_01_http` 4/4 (včetně malformed v2 422).
- Generátor: `export-mockups.mjs` validation OK (reference, anchors, 45 KiB cap); master 3.73 MB.
- Produkce: `/health/ready` ready; server image `atrium-server:a12a541`; DB briefy v2 rev 16/17,
  5× paused, 0 tasků; seed idempotentní; MCP `initialize` + 31 tools + `atrium_brief_get`
  (1,019,608 B odpověď, workspace 3.73 MB) s dočasným read-only PAT, token revokován.
- Live desktop (instalovaný `C:\Users\eriki\AppData\Local\Atrium\atrium-desktop.exe`): Overview,
  Functional map (469 uzlů, 100% coverage), Catalog (expand all 469 řádků, shared selection),
  mockup iframe `atriumproto://`, ER (46 entit v modelu, fokus 13), Prototype gallery (52 screens),
  Agents & sources (10 zdrojů, usage counts); app karta Publicu „Otevřít v katalogu“ otevře Catalog
  filtrovaný na `public` (selected `public-root`, 469/469 uzlů). Desktop po testu zastaven, port 9222 bez listeneru;
  live znovu ověřena tabulka „Stavy a pravidla“ v Business prototypu (iframe HTML 19 958 B,
  `<table>` s 8 řádky, bez zploštěného `Aktivníano` textu); live ověřen i per-item highlight
  v Public Catalogu (`act-registrace-a-prihlaseni-0wt-registrace-5` → `sec-2-item-0` s třídou
  `wireframe-highlight` v mockup iframe).
- Závěrečná kontrola 20. 12. 2026 08:45: desktop 58 souborů / 452 testů zelených, `tsc --noEmit`
  čistý, `export-mockups.mjs` validation OK (2 640 uzlů / 777 hran / 1 393 image refs / 45 KiB cap),
  `/health/ready` ready, server `atrium-server:a12a541` healthy, všech 5 ActiJobs loopů `paused`,
  0 tasků, žádný běžící desktop ani listener na 9222/8898/8899, pracovní strom čistý (HEAD `7254457`).

## Známé limity / další slice

- AI generování/analýza repa (`brief.generate`, `brief.analyze_repo`) a materializace vln nejsou
  v produkci zapnuté (chybí native AI provider); UI je ukazuje jako entry pointy dalšího slice.
- 31/299 screens (placeholder/cross-app Zadaní) má syntetickou route místo Razor route.
- Extrakce akcí z BookStacku je generická: část popisných vět je v akčních nodech a 448 anchorů
  míří na první sekci (`sec-1`, často skutečně odpovídající sekce, ale ne vždy unikátní prvek).
- 10 z 70 EF vazeb cílí na entity mimo 40 extrahovaných (owned/helper typy) a není v modelu.
- Repo je lokálně na `feat/brief-workspace-v2`, bez push; produkce byla nasazená z lokálních commitů.
- Recurring automation zůstává aktivní do 09:35 Europe/Prague; report je připravený nyní.
