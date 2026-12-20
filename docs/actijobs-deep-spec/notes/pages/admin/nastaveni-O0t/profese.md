# Profese

- **ID:** `admin/nastaveni-O0t/profese`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese
- **Důvěryhodnost:** střední – jde o rozcestníkovou/obsahovou stránku bez jediného obrázku; obsah je konzistentní s navazujícími stránkami, ale bez vizuálního důkazu.

## Shrnutí
Rozcestník modulu Profese – číselníku profesí a kategorií v `Nastavení → Datové zdroje → Profese`. Vypisuje části modulu (výpis/hierarchie, úprava názvu, detail profese, detail kategorie, přidání, publikace/zámek, výběry), vysvětluje základní pojmy (kategorie, profese, aliasy, publikace, zámek) a upozorňuje na známé vady mockupů.

## Aktéři a oprávnění
- Přihlášený admin v sekci Nastavení (číselník v Datových zdrojích). Konkrétní oprávnění nejsou specifikována; jde o administrační nastavení číselníku.
- Může projít na jednotlivé části modulu a na kapitolu `Nastavení – Datové zdroje`.

## Obrazovky a stavy
- Stránka je textový rozcestník (bez screenshotu): H1 `Profese`, úvodní věta „Číselník profesí a kategorií v Nastavení → Datové zdroje → Profese. Otevírá se z rozcestníku Datové zdroje kliknutím na kartu Profese.“, sekce `Části modulu`, `Základní pojmy`, `Poznámky`, `Související`.
- **Části modulu (odkazy):**
  - `Profese – Výpis a hierarchie` – první, druhá a třetí úroveň výpisu, prázdný stav.
  - `Profese – Úprava názvu` – překlady názvu profese a kategorie.
  - `Profese – Detail profese a aliasy` – vyplněný i prázdný detail profese a správa aliasů.
  - `Profese – Detail kategorie` – vyplněný i prázdný detail kategorie a výběr popisků.
  - `Profese – Přidání profese nebo kategorie` – menu a oba formuláře včetně potvrzení a výsledku.
  - `Profese – Publikace, odpublikace a zámek` – potvrzení, výsledky a přehled stavů.
  - `Profese – Výběry kategorií a profesí` – vícekrokový výběr kategorií a profesí.

## Uživatelský průběh (kroky)
1. Admin otevře `Nastavení → Datové zdroje` → na rozcestníku klikne na kartu `Profese` → otevře se `Profese – Výpis a hierarchie` (první úroveň).
2. Z výpisu lze kliknout na kategorii/profesi → detail kategorie / detail profese; tlačítkem `+ Přidat položku` → dialog Přidat položky; v hlavičce detailu → publikace/zámek/úprava názvu; tlačítky `+` v sekcích detailu → výběry kategorií/profesí.

## Formuláře, pole a tabulky
- Na této stránce žádné formuláře; pouze odkazy/seznamy.

## Pravidla a validace
**Základní pojmy (dle stránky):**
- **Kategorie** – složka v hierarchii (např. Administrativa, Bankovnictví, Doprava).
- **Profese** – položka zařazená do kategorie (např. Asistent manažera, Dělník ve výrobě).
- **Aliasy** – alternativní názvy profese podle jazyka.
- **Publikace** – zveřejnění položky; **zámek** – ochrana proti úpravám.

**Poznámky k mockupům:**
- V levém menu je `Učetnictví` bez diakritiky a `Promo kódy`.
- Některé mockupy mají v názvu překlepy (`třetí úroveń`, `Uprava názvu`) a dialogy obsahují copy-paste chyby – viz jednotlivé stránky a Nálezy.

## Navigace a vazby
- Vstup: `Nastavení → Datové zdroje → karta Profese`.
- Odkazy na všech 7 částí modulu: `Profese – Výpis a hierarchie`, `Profese – Úprava názvu`, `Profese – Detail profese a aliasy`, `Profese – Detail kategorie`, `Profese – Přidání profese nebo kategorie`, `Profese – Publikace, odpublikace a zámek`, `Profese – Výběry kategorií a profesí`.
- Související: `Nastavení – Datové zdroje` (kapitola, na stránce uvedena dvakrát).

## Data a entity
- **Kategorie** (složka hierarchie; příklady Administrativa, Bankovnictví, Doprava).
- **Profese** (položka v kategorii; příklady Asistent manažera, Dělník ve výrobě).
- **Aliasy** (alternativní názvy podle jazyka).
- **Publikace / zámek** (stav zveřejnění a ochrany proti úpravám).

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky.

## Rozpory a otevřené otázky
- Žádné screenshoty – veškeré vizuální detaily modulu je nutné číst z navazujících stránek.
- Text zmiňuje „kartu Profese“ na rozcestníku Datové zdroje, ale vzhled karty ani rozcestníku zde není doložen.
- Všeobecné poznámky o překlepech (`třetí úroveń`, `Uprava názvu`) a skrytých textech ukazují, že mockupy nejsou finální; je potřeba je brát jako zdroj stavu, nikoli arbitrární design.
- Odkaz `Nastavení – Datové zdroje` je v seznamu Související uveden dvakrát (duplicita).

## Poznámka pro krokovou vizualizaci
- `Admin – Nastavení` → `Datové zdroje` (rozcestník) → klik na kartu `Profese` → `Profese – Výpis a hierarchie (1. úroveň)`.
- Z `Profese` (rozcestník) lze odbočit na všech 7 částí modulu (`Výpis`, `Úprava názvu`, `Detail profese a aliasy`, `Detail kategorie`, `Přidání`, `Publikace/zámek`, `Výběry`).

## Tooling potřeba v Atrium
- Hierarchie/rozcestník modulu s kartami a odkazy na podstránky.
- Správa pojmů (glosář) a stavů (publikováno / zamčeno) jako metadata k číselníku.
- Evidence známých mockup vad/poznámek (ideálně odděleně od produktových pravidel).
