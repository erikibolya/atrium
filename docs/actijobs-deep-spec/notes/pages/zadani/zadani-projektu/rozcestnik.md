# Rozcestník (Zadání projektu)

- **ID:** `zadani/zadani-projektu/rozcestnik`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/rozcestnik
- **Důvěryhodnost:** vysoká – jde o textový rozcestník dokumentace bez screenshotů; obsah je jasný, nejde o obrazovku aplikace.

## Shrnutí
Meta-stránka zadání projektu: rozcestník kapitol a návod, jak dokumentaci číst. Není to obrazovka ActiJobs, ale klíč k pochopení celé dokumentace (tři aplikace Business/Public/Admin, konvence značení `(url)`, `(url procesu)`, `!!DOPLNIT!!`, `Refactored`, význam žlutých/modrých štítků a rámečku prohlížeče na obrázcích).

## Aktéři a oprávnění
- Čtenář dokumentace (vývojář/analytik/AI agent); nejde o roli v aplikaci.
- Žádná oprávnění se neřeší.

## Obrazovky a stavy
- Žádné screenshoty ani UI aplikace.
- Stránka má sekce: `Kapitoly`, `Jak dokument číst`, `Stav dokumentace`.

## Uživatelský průběh (kroky)
- Není uživatelský tok aplikace. Čtenář si odsud rozklikne:
  1. `Přehled a kontext` – o co jde, tři aplikace, technologie.
  2. `Pravidla spolupráce a dokumentace`.
  3. `ActiJobs.Business` – portál pro inzerenty (shelf Business).
  4. `ActiJobs.Public` – portál pro uchazeče (shelf Public).
  5. `ActiJobs.Admin` – administrace portálu (shelf Admin).
  6. `Otevřené body k doplnění`.
  7. `Inzertní profily (návrh)` – nově zpracovaná kapitola (kniha Muj účet, kapitola Inzertní profily).

## Formuláře, pole a tabulky
- Žádné formuláře. Seznam kapitol a konvencí.

## Pravidla a validace
Konvence čtení dokumentace:
- `(url)` = odkaz na konkrétní obrazovku nebo stránku v BookStacku.
- `(url procesu)` = odkaz na stránku s popisem celého procesu (větve, obrazovky, stavy).
- Žluté a modré štítky na obrázcích většinou popisují stav, nejsou součástí UI (není to pravidlo).
- Rámeček prohlížeče kolem screenshotu je jen mockup od designéra, není součástí designu.
- `!!DOPLNIT!!` = místo bez definované funkcionality, čeká na zadání.
- `Refactored` = jediné komponenty z Au.Net.UI, které se mají používat.
- Původní zadání bylo přeneseno z Google Docs („ActiJobs dokumentace“) 24. 11. 2026; původní dokument zůstává jako archiv; požadavky jsou rozložené přímo u stránek na policích Public, Business a Admin.
- Stav dokumentace: kapitola `Inzertní profily` je zpracovaná nově – procesy rozřezané po krocích: `Inzertní profily (návrh)`.

## Navigace a vazby
- Odkazy: Přehled a kontext, Pravidla spolupráce a dokumentace, shelve Business/Public/Admin, Otevřené body k doplnění, Inzertní profily (návrh).
- `Stav dokumentace` odkazuje na knihu `muj-ucet-sUe` / kapitolu `inzertni-profily`.

## Data a entity
- Dokumentační koncepty: tři aplikace (`ActiJobs.Business`, `ActiJobs.Public`, `ActiJobs.Admin`), kapitoly, štítky na obrázcích, `!!DOPLNIT!!`, `Refactored`, `url procesu`.

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- Odkaz `Inzertní profily (návrh)` míří na knihu `muj-ucet-sUe/chapter/inzertni-profily`; v textu je kapitola označena jako nově zpracovaná.
- `Refactored` komponenty mají být jediné povolené z Au.Net.UI (kontext pro tooling/design system).
- Jinak bez rozporů (meta stránka).

## Poznámka pro kroková vizualizace
- Není user-flow aplikace. Pro orientaci v Brief workspace:
  - `Rozcestník zadání` → `Přehled a kontext` / `Pravidla spolupráce a dokumentace` / shelve `Business`, `Public`, `Admin` / `Otevřené body k doplnění` / `Inzertní profily (návrh)`.

## Tooling potřeba v Atrium
- Legenda konvencí dokumentace (štítky = stav, rámeček prohlížeče = mockup, `!!DOPLNIT!!`, `Refactored`) aplikovatelná na všechny stránky/obrázky v Brief workspace.
- Rozcestníkový strom tří aplikací (Business/Public/Admin) a vazba na otevřené body a návrhové kapitoly.
