# P10 source coverage audit — ActiJobs Brief v2

Read-only audit of `scripts/actijobs-scaffold/build-actijobs-v2.mjs` (+ `export-mockups.mjs`) against
`bookstack-pages.json`, `bookstack-structure.json`, `repo-scaffold.json` and `docs/BOOKSTACK_ACTIJOBS_MAP.md`.
Basis: `feat/brief-workspace-v2` @ `38d69af` (commit landed during the audit; numbers below are from that HEAD).
Current `export-mockups.mjs` validation: **OK** (no dangling refs, all 1,839 interactive highlights render).

Baseline: master **2,605 nodes / 299 pages / 299 screens / 697 edges (100 cross) / 2,945,850 B**; app variants
admin 936 nodes/114 screens, business 1,138/128, public 447/52; mock 1,212 nodes/104 screens. Interactive nodes:
1,372 actions + 209 rules + 258 states = **1,839** (all have `screen_id`, `element_id`, source refs); API 394.

## 1. BookStack page/book/shelf integrity — PASS

- **299/299 pages have exactly one page node and one linked screen**; 299 unique page-node ids, 299 unique
  screen ids, 0 duplicate `book/page` keys, 0 missing screen/page node, 0 dangling parents. All 29 book nodes and
  4 shelf nodes exist; shelf counts match the map: admin 11/114/638 images, business 9/128/606, public 7/52/149,
  zadani 2/5/0. Node status: 262 documented, 35 needs_decision, 2 partial. App variants: 114/128/52 pages, no zadani.
- 15 slugs are shared across books (7 accounting pages duplicated in `inzerenti-vap` and `ucetnictvi`: `objednavky-vypis-a-filtry`, `doklady`, `prevystaveni-a-dobropis`, …; plus `inzerce`, `registrace`, `rozcestnik`); 25 duplicate titles. IDs include the book slug so there are no collisions; the 7 duplicated accounting pages are source duplication flagged in the map.
- Suspicious tree detail: master has **two roots** — `portfolio-root` and `shelf-zadani` (zadani has no parent; `platform-root` hangs under it). The 5 zadani pages exist only in master, not in app briefs.

## 2. Actions / rules / states extraction

Totals by app: admin 568/42/55 (665), business 563/142/133 (838), public 198/19/69 (286), zadani 43/6/1 (50). All 299 pages have ≥1 interactive node (0 zero-node pages).

- Per-page nodes: min 1, max 18; 24 pages hit the 18-node cap. 9 pages get only a synthetic "Otevřít obrazovku" action (0 extracted candidates): `inzerenti-vap/doklady`, `inzerenti-vap/vypis-uctu-transakce`, `ucetnictvi/doklady`, `ucetnictvi/vypis-uctu-transakce`, `promokody-rady-kodu`, `staty-mena`, `specialni-stavy/stranky-pozastavene-clenstvi-ii`, `homepage-a-prihlaseni`, `muj-ucet-sUe/rozcestnik`. 52 pages have 1 node, 92 have ≤2.
- Distribution skew: business `specialni-stavy` 5 pages/73 nodes (avg 14.6), public `home` 1 page/18, cross `otevrene-body-a-nalezy` 2 pages/36, business `nabidky-4To` 258 nodes/31 pages (avg 8.3); lowest admin `sluzby` 5 pages/5 actions (avg 1.0), admin `homepage` 1, business `podklady` 2 pages/2 actions, admin `uchazeci` 5 pages/14 actions (avg 2.8).
- **170/299 screens use the hard-coded layout fallback action bar** (admin 69, business 73, public 28), e.g. admin `homepage` → `["Filtry","Hledat"]`, `tikety-r16/tikety-obecne` → `["Možnosti","Zpět"]`, `inzerenti-vap/doklady` → `["Uložit","Zpět"]`.
- Explicit buttons: 260 button-like phrases across 143 pages are matched in node/screen text; only 5 missed from nodes (`Přejít`, `Zobrazit`, `Historie`), but list/table actions are weak: **494 lists on 270 pages and 5 tables are not parsed structurally**. Table flattening example in `muj-ucet-sUe/stavy-a-pravidla`: text `Stav profiluAktivovat… Aktivníano (Deaktivovat)anoano…` becomes action node `Aktivníano (Deaktivovat)anoanoanoanoano`.
- Noisy/misclassified: **145/1,372 actions are descriptive prose** ("Zobrazuje číslo události…", "Typ firmy, stát a datum registrace."); **32 state nodes are not state-like** ("Aktivní", "Prázdný stav", "Pozastavené objednávky"); 42 duplicate child titles inside a page (e.g. two "Tlačítko Deaktivovat"); 4 pages with duplicate state titles. Action candidates are capped at 20 then sliced to 18 (`:709`, `:827`).

## 3. Screen specs

- Layouts (299): detail 87, form 41, list 40, modal 28, wizard 28, settings 21, public_shell 21, search_modal 10, dashboard 9, generic 8, auth 3, public_home 2, pricing 1. Generic 8: admin `inzerenti-smazani-inzerenti`, `sluzby/inzerce`; business `cenik/info-a-napoveda`, `nakup-sluzeb/souhrn-stavy-summary-listu`, `podklady/odpovedi`; cross `pravidla-spoluprace…`, `otevrene-body-k-doplneni`, `nalezy-z-dokumentace`.
- Odd layouts: **21/52 public screens fall into `public_shell`**, including modals (`nabidky/modalni-okno-*`), forms (`pridani-agenta`, `nastaveni-agenta`, `uprava-agenta`), settings (`zmena-hesla`, `zruseni-uctu`, `sprava-zarizeni`), lists (`historie-odpovedi`, `zpravy-vypis`); business `udalosti-odblokovani-nabidky` is `modal` (title "odblokování"), `pridat-profil` is `modal` (should form), `uprava-fakturacnich-udaju`/`nazev-profilu-zmena` are `detail`, all 16 `nakup-sluzeb` pages are `wizard`; admin `zpravy/nova-zprava` is `detail`; cross 5 pages fall through the admin branch (`settings`/`list`/`generic`).
- Section coverage: 1,180 sections generated; **107 screens contain template/fallback sections** (121 sections): 23 "Výpis (vzorová data)", 23 "Detaily (vzorové rozmístění)", 19 "Formulář (vzorové rozmístění)", 6 "Přehled", 6 "Rychlé akce", 16 "Položky (ze zadání)", 2 "Bloky obrazovky", 31 "Formulářové prvky (ze zadání)".
- Source headings: 1,486 H2+ headings; parser's sequential equality match consumes 1,426; **60 headings on 23 pages never match** because block extraction glues heading+body (`Možnosti lokalizaceCo je vidět: …`). **4 pages are stuck at the first heading** (0 headings parsed): `inzerce/inzerce-vypis` (4 headings), `nastaveni-O0t/typy-dokumentu` (6), `nastaveni-O0t/lokalizace` (9; falls back to 2 synthetic template sections), `nakup-sluzeb/nedokoncena-online-platba` (2). `contentSections.slice(0,9)` (`:451`) drops content headings on 28 pages: the 10 tiket type pages drop `Vyřízený – schváleno`/`Vyřízený – zamítnuto`, `detail-inzerenta-odpovedi` shows 8 of 16.
- Source refs: all 299 screens have 2 refs (47) or 3 refs (252: add `Razor: <path>`); every ref has label/url. **Image refs: only 739 of 1,393 preserved** (654 lost, 47%) because of `.slice(0,4)` (`:593-596`); 104 pages lose refs, e.g. `podklady/inzertni-profil` 56→4, `podklady/odpovedi` 45→4, `lokalizace` 28→4, `smluvni-dokumenty-verze` 25→4 (0 duplicate refs within a screen).
- Anchors: all 1,839 interactive nodes have an `element_id`; **537 (390 actions, 72 rules, 75 states) fall back to `sec-1` first section**, 426 use `act-i`, 876 another section.
- Routes: 252 screens carry `Razor:` refs, but only **39 distinct Razor paths of 116** are used (Admin 16/54, Business 16/41, Public 7/21; 77 unused); collisions: `/ucet` 40 screens, `/firmy` 25, `/hledani` 18, `/tikety` 14, `/nastaveni` 14, `/registrace` 11, `/nabidky/vlozit/...` 11. Wrong/missed: public `registrace-a-prihlaseni-0wt` (2 pages) stays synthetic because code checks `bookSlug === "registrace-a-prihlaseni"` (`:351`) although `/registrace` and `/prihlaseni` exist; public `detail-inzerenta` and `detail-inzerenta-vypis-nabidek` map to `/nabidka/{AdvertisementId:long}` (offer detail, wrong); public `zmena-hesla`/`zmena-emailu` → `/ucet` and `zruseni-uctu` → `/ucet/nastaveni` (repo has `/ucet/nastaveni/zmena-hesla|zmena-emailu|zrusit-ucet`); all 25 admin `inzerenti-vap` pages → `/firmy` (8 `/firmy/detail/{AccountId:int}/…` routes unused); admin 8 profese pages → one list route (hierarchy/detail/translations routes unused); admin `sluzby` 5 → one route; admin `nastaveni-O0t/firmy` → `/nastaveni` (`/editace-polozek/nastaveni-firem` unused); business 16 `nakup-sluzeb` synthetic (`/ucet/objednavka-sluzeb`, `/ucet/stav-objednavky` unused); business 6 `nabidky-4To` synthetic; business `udalosti-schvaleni-fakturacnich-udaju` → `/ucet/firmy-udaje` and `udalosti-schvaleni-nazvu-inzertniho-profilu` → `/profily-zamestnavatele/detail` (wrong section). Synthetic 47 = admin 4 (`zpravy`), business 33 (`specialni-stavy` 5, `cenik` 4, `nakup-sluzeb` 16, `nabidky-4To` 6, `podklady` 2), public 5, cross 5.

## 4. Repo scaffold coverage

- Entities **40/40**, but columns **292/611** kept (48%); 18 entities truncated (319 columns dropped): `BusinessAccounts` 7/37, `Offers` 9/34, `ActijobsBusinessUser` 9/27, `ActijobsPublicUser` 9/21, …; `unique` always false and `default` always null.
- Relations: **60/70** emitted; 10 dropped because targets are not among the 40 extracted entities (`EmployeeScope`, `AccommodationOption`, `Education`, `WorkExperience`, …). All 60 are hard-coded `many_to_one`; `on_delete`, `inverse`, nav multiplicity and non-`Id` targets (e.g. `SupportedCountry.SupportedCountry`) are ignored.
- Controllers/actions: 394 API nodes = 4 roots + 50 active controllers + **340 action leaves vs 384 source actions**; `.slice(0,14)` (`:1094`) drops **44 actions** (ListItemController 32→14, CompanyController 26→14, PriceController 22→14, Offer/Profession/SettingController 16→14; shared layer 39→21). 4 inactive controllers have 0 actions. Controller summaries say "26 akcí" while exposing 14 children — UI-visible mismatch.
- Projects: **9/33** `platform-project-*` nodes (regex `/Server|AppHost|Blazor|Database/`, `:1033`); 24 omitted incl. all Client projects, Shared, Services, HTTP, Resources, Mapping, MongoDB, Shared.Controllers, DTO, StaticContent, Tests; legacy `DatabaseSeed` is included while `MongoDB`/`Services` are not. README/portfolio mention 33 projects; graph has 9.
- Navigation/design tokens: generator only reads `repoScaffold.design.palette.length` for one overview note (`:1296`); 23 menus/100 items, 10 layouts, 129 components, 68 palette entries, typography, logos and app shells produce **no nodes and no wireframe styling**. `wireframe.ts` hard-codes the 10-item final admin nav (`:91`), teal/magenta `#0f8f91`/`#d8588a` and font `"Segoe UI",Arial` (`:291-293`), unlike repo `#1A9A9B`/`#922176`/Open Sans and the 8-item repo menu; only first 4 components appear in `scaffoldNote` for 252 screens.

## 5. Cross-app flows

- **26/26** `cross_app_references` produce `xref-*` integration nodes in master and 85 edges (26 in, 59 out). But the references cite **73 from-pages and 81 to-pages**: only `fromPages[0]` is linked (47 from-links dropped; 24 refs have multiple from-pages); 12 same-app target pages are filtered out (e.g. all 6 Business event pages in `business-*` refs, 2 Admin tabs, 2 Public pages); 8 refs exceed the 3-target cap (10 target links dropped: `public-report…` 5→3, `business-profile-logo-name…` 5→3, six 4→3).
- Master cross edges: 85 xref + 7 page-links + 5 text-regex + 3 root edges = 100. Text-regex edges are heuristic (e.g. duplicate/ambiguous title hits like `Public Správa… → Business Nastavení účtu`).
- App-scoped briefs: only outgoing cross edges are converted; external nodes = admin 18 (12 xref flows, 4 business, 2 public), business 10 (8 xref, 2 public), public 8 (6 xref, 2 business). **Incoming cross-app edges are dropped** (baseline incoming admin 24, business 38, public 12 vs outgoing 19/11/9); `xref-*` nodes (app_key `cross`) are absent from app briefs; external nodes carry the target `app_key` (scope-filter exception), and business/public each show 2 duplicate external titles ("↗ Public: Rozcestník", "↗ Business: Nastavení účtu").

## 6. Open questions / findings

- `bookstack-structure.json` has **53** open questions (app: all 4, Admin 24, Business 11, Public 7, mixed 7; kind: 22 gap, 16 contradiction, 7 nav_trap, 5 note, 3 typo); no exact/near duplicates.
- Master: 4 curated cross + 53 structured = 57 → `.slice(0,32)` (`:1379`) keeps 32, **drops 25** (last items #29–53: Admin 19, Admin/Business 1, Admin/Business/Public 1, Business 2, Business/Public 1, all 1; includes 5 of 7 final nav-trap/visual-token findings).
- Admin: 34 matched structured + 8 curated = 42 → 24 final, **drops 18**; Business: 22+8=30 → 24, drops 6; Public: 13+5=18 keeps all. Mock: `source.overview.open_questions.slice(0,10)` keeps only **10** (4 curated + first 6 structured), dropping 22 from master / 43 of 53 structure, independent of the demo subset. App filter uses `entryApp.includes(appLabel)`, so mixed-app findings repeat across app briefs; curated and structured overlapping findings are not merged (exact Set only). Overview sources: master 35, admin 14, business 12, public 10, mock 35 (all 29 books despite 13-book subset).

## 7. Mock demo, caps and UI-visible counts

- Mock subset: 13 books → **104 pages/screens**, 1,212 nodes (492 actions, 100 rules, 116 states, 369 API, 9 integration, 0 xref), 232 edges (229 navigation + 3 root cross edges only), 4 shelves incl. `shelf-zadani` with no book child; full 40-entity/60-relation model, full 17-task/5-wave plan, **35 overview sources (all 29 books)** despite 13-book summary; only 10 open questions; summary "13 books" correct; activity says 104 screens/1,212 nodes. Mock stats omit rules/states/api.
- Caps: `MAX_WORKSPACE_BYTES` = 8 MiB (`crates/atrium-core/src/brief.rs:38`); master 2,945,850 B (2.81 MiB), admin 1,177,292, business 1,301,153, public 545,661; mock 1,277,473 B (<4 MiB test). Wireframe HTML max 27,309 B / min 13,479 / avg 16,423 vs 45 KiB (46,080) cap — all pass. `export-mockups.mjs` validates nodes/edges/screens/1,839 highlight anchors and prints OK.
- Inconsistent UI/counts: `portfolio-root.detail` says **"388 controller akcí"** vs 384 source / 340 generated (`:745`); README says "2,300-node functional map" vs actual 2,605; README says all 1,393 image refs preserved vs 739; README "252 of 299" true but only 39 distinct Razor paths; `built.stats.bookstack.edges` = 694 vs master 697 (3 root edges added later); app `activity` still says "Načteno 299 stránek / 1393 obrázků" in 114/128/52-screen briefs; wireframe footer "N odkazů…" uses truncated ref count; mock `team_notes` "2 200+ uzlů" is stale vs 2,605.

## Recommended fixes

**P0**
- `build-actijobs-v2.mjs:351` — fix public book slug check to `registrace-a-prihlaseni-0wt` (or prefix); expected +2 real routes (`/registrace`, `/prihlaseni`), synthetic 47→45.
- `:593-596` — stop `.slice(0,4)` on `imageRefs`; keep all 1,393 refs (lightweight strings still fit 8 MiB cap) and fix README/footer count; expected 1,393/1,393 traceable images, no false counts.
- `:168-193` — robust heading parsing (line startsWith heading/glued text split); recovers 60 unmatched headings on 23 pages, unlocks 4 stuck pages (lokalizace 9, typy-dokumentu 6, inzerce-vypis 4, nedokoncena-online-platba 2) and removes 3 false template fallbacks.

**P1**
- `:346-424` — replace book-wide route defaults with per-title/per-slug mappings to specific Razor routes (inzerenti detail tabs, profese hierarchy/detail, sluzby variants, nakup-sluzeb/order, public account change/cancel, business events) and fix wrong mappings (`detail-inzerenta`, `udalosti-*`); impact: distinct routes 39→~90, collisions and wrong screen identities drop sharply.
- `:230-251`, `:558-563`, `:648-709`, `:451` — structured list/table-aware action/field extraction, derive action bars from extracted nodes/buttons, preserve explicit list actions, raise/avoid per-page 18/20 cap and 9-section cap; impact: 170 fallback bars and 145 prose actions drop, 28 pages regain headings, table noise gone.
- `:1360-1379` (+ `build-demo-v2.mjs:87`) — stop silent question truncation; keep all 53 scoped findings (dedupe curated into structured), or surface "showing X of Y"; impact: master 25 dropped and admin 18 dropped become visible, mock shows relevant subset not first 10.
- `:969-1019`, `:1414-1449` — link all `from`/`to` pages, retain same-app targets as navigation, remove 3-target cap, include incoming cross-app refs and xref nodes in app briefs (or generate bidirectional external refs); impact: 73 from + 81 to links vs 26+59; app briefs gain 24/38/12 incoming refs instead of losing them.
- `:1094`, `:1033`, `:1145-1208`, `wireframe.ts:91,291-324` — remove `.slice(0,14)` (44 actions), include all relevant projects (33 or documented subset incl. Client/Shared/Services/MongoDB/remove DatabaseSeed), preserve all 611 columns or show truncation, emit missing-target relation stubs, and feed repo palette/Open Sans/navigation/components into screens/wireframes; impact: 384 API actions, 33 projects, honest ER, token-aligned mockups.

**P2**
- `inferLayout:271-313` — add public modal/form/settings/detail layouts (replace 21 `public_shell`), fix business `udalosti` modal/detail + `pridat-profil`/`uprava-fakturacnich-udaju`, admin `nova-zprava` form, add cross layout; impact: layout distribution reflects source UI.
- `:745`, README, `:1109-1117`, activity `:1525`, `build-demo-v2.mjs:60-88` — align all visible counts/docs (388→384, 2,300→2,605, 1,393 claim, 694 vs 697 edges, app activity wording), filter mock overview.sources to the 13 demo books and trim/copy demo plan/model consistently.
- `:827-855` — reduce `sec-1` fallback anchors (537 nodes); anchor candidates to their own section when found and expose anchor quality in stats; impact: more meaningful per-node mockup snippets.

## Top 5 gaps

1. **Image traceability loss**: 654 of 1,393 refs dropped (739 kept) while README claims all preserved; footer counts are truncated too.
2. **Route mapping is brittle and partly wrong**: public auth slug typo, wrong advertiser/event mappings, 252 screens collapse onto 39 of 116 Razor paths with 77 unused.
3. **Extraction/section fragility**: 4 pages lose all headings, 60 headings unmatched, 107 screens contain template blocks, 170/299 action bars are generic fallbacks, 145 prose "actions", 537 nodes anchor to `sec-1`.
4. **Cross-app flow loss in app/mock scopes**: 47 from-links and 22 to-links dropped in master; app briefs lose all incoming cross-app refs (24/38/12) and xref nodes; mock has zero xref flows.
5. **Silent truncation and repo under-use**: master drops 25/53 open questions (admin 18, mock keeps 10); 44/384 actions, 24/33 projects, 319/611 columns omitted; repo navigation/design tokens are not represented in graph or wireframe styling.
