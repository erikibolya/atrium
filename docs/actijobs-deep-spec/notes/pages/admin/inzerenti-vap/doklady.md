# Doklady

- **ID:** `admin/inzerenti-vap/doklady`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/doklady
- **Důvěryhodnost:** střední (text je velmi krátký + 3 screenshoty/contact sheet; okno dokladů jsem viděl v plném rozlišení, hledání dokladu z contact sheetu a jednoho plného screenshotu)

## Shrnutí
Stránka dokumentuje **doklady k objednávce** – proforma faktury (PF), faktury (VF) a dobropisy (OD) – a jejich okno/akce. Okno dokladu se otevírá z detailu objednávky (klikem na doklad v sekci Doklady) a nabízí Zobrazit / Stáhnout ve formátu PDF / Stáhnout ve formátu ISDOC. Dále dokumentuje **hledání dokladu** – modal „Doklad“ s polem pro hledání podle objednávky, faktury nebo dobropisu a seznamem nalezených dokladů. Účetnictví konkrétního inzerenta se otevírá z detailu inzerenta nebo z menu Možnosti; plná dokumentace komponenty je v knize Účetnictví.

## Aktéři a oprávnění
- **Admin** – otevírá okno dokladu, zobrazuje/stahuje PDF/ISDOC, hledá doklady podle čísla objednávky/faktury/dobropisu.
- **Inzerent** – vlastník dokladů.
- Oprávnění rolí nejsou řešena.

## Obrazovky a stavy
### 1. Okno dokladů – Obr. 1 (ucet-doklady-okno-trim-v3.png)
- Pozadí: Detail objednávky (breadcrumb „Účetnictví · Detail objednávky“, záhlaví „Objednávka 70301202369…“, metadata Firma/IČO/Stát/Datum objednávky/Stav objednávky/Interní č. objednávky, Souhrn objednávky – Členství VIP PLUS 7 999 Kč, 15 000 ActiBonů k členství 0 Kč, Cena bez DPH 7 999 Kč, Dph 21 % 1 679,79 Kč, Cena celkem 9 678,79 Kč, Platební údaje – Proforma faktura - Bankovní převod, Název účtu Helas s.r.o., Variabilní symbol 1900000096, Číslo účtu 2900480379/2010, SWIFT TATBCZPPXXX, IBAN SK1820100000002900480379, Doklady).
- **Modal „Doklad č. PF-203-01-2023-511“** s X vpravo nahoře; položky s ikonami:
  - **Zobrazit** (ikona okna/dokumentu),
  - **Stáhnout ve formátu PDF** (ikona dokumentu),
  - **Stáhnout ve formátu ISDOC** (ikona dokumentu).
- Text: „seznam dokladů s číslem, datem, částkou a stavem; odsud se otevírá detail dokladu a akce (převystavení, dobropis)“ – na screenshotu je modal akcí k jednomu dokladu; samotný „seznam dokladů“ je v sekci Doklady detailu objednávky (odkazy PF/VF/OD s verzovacími štítky).

### 2. Hledání dokladu – prázdné – Obr. 2 (ucet-hledani-1-trim.png)
- Přes tmavé pozadí (stránka Účetnictví → Objednávky a faktury; levé menu Dashboard, Firmy, Inzerce, Editace položek, **Objednávky a faktury**, Uživatelé) modal **„Doklad“** s X vpravo nahoře, nahoře široký input (prázdný), pod ním prázdná plocha.
- Dole pod modalem stránkování „1/3“ se šipkami.

### 3. Hledání dokladu – výsledky – Obr. 3 (ucet-hledani-2-trim.png)
- Do inputu zadáno „PF70301202351“ (kurzor na konci).
- **Výsledky** – karty objednávek/dokladů:
  - **SK703012023365** 16.03.2021 - 15:22, Vejmělek s.r.o., IČO 24569874; řádky PF-203-01-2023-510, VF-203-01-2023-6985, OD-203-01-2023-3; vpravo zelený štítek **Zaplacená**.
  - **SK703012023695** 13.03.2021 - 16:28, Helias s.r.o., IČO 45896547; řádky PF-203-01-2023-511, VF-203-01-2023-2355, OD-203-01-2023-3; vpravo červený štítek **Nevrácená částka za dobropis** + zelený **Zaplacená**.
- Dole stránkování „1/3“ se šipkami (mimo modal).

## Uživatelský průběh (kroky)
1. Admin otevře **Detail objednávky** (z Účetnictví → Objednávky a faktury / z detailu inzerenta) → v sekci **Doklady** vidí odkazy na PF / VF / OD (s verzovacími štítky Originál / Převystavená N).
2. Klikne na **doklad** (např. „Pro forma faktura č. PF-203-01-2023-511“) → otevře se modal **„Doklad č. PF-203-01-2023-511“** s akcemi **Zobrazit** / **Stáhnout ve formátu PDF** / **Stáhnout ve formátu ISDOC**.
3. Zvolí akci → zobrazí/stáhne doklad; X zavře modal zpět na detail objednávky.
4. V Účetnictví → **Objednávky a faktury** použije pole **Doklad** → napíše číslo objednávky/faktury/dobropisu (např. „PF70301202351“) → zobrazí se výsledky (karty s čísly objednávek, firmou, IČO, čísly dokladů a stavem) → klik na výsledek/objednávku otevře detail objednávky.
5. V detailu objednávky/Možnosti lze provést akce nad doklady – **převystavení / dobropis** (viz stránka Převystavení a dobropis).

## Formuláře, pole a tabulky
- **Modal Doklad:** titulek s číslem dokladu; položky Zobrazit, Stáhnout ve formátu PDF, Stáhnout ve formátu ISDOC.
- **Hledání dokladu:** input (číslo objednávky / faktury / dobropisu); výsledky jako karty: číslo objednávky (SK…/CZ…), datum a čas, firma + IČO, řádky čísel dokladů PF/VF/OD, stavové štítky (Zaplacená, Nevrácená částka za dobropis).
- **Stránkování** „1/3“ se šipkami pod modálem.
- **Sekce Doklady v detailu objednávky:** řádky typu „Pro forma faktura č. PF-203-01-2023-511“, „Faktura - Daňový doklad č. VF-203-01-2023-2355“ (štítky Originál / Převystavená 1 / Převystavená 2), „Opravný daňový doklad č. OD-203-01-2023-3“.

## Pravidla a validace
- Typy dokladů: **PF** (proforma faktura), **VF** (faktura / daňový doklad), **OD** (opravný daňový doklad / dobropis).
- Doklad lze zobrazit nebo stáhnout ve formátu **PDF** a **ISDOC**.
- Hledání probíhá podle objednávky, faktury nebo dobropisu (fulltext na číslo dokladu/objednávky).
- Stahování/zobrazení je jen čtení; destruktivní akce (převystavení, dobropis) jsou jinde.

## Navigace a vazby
- Kniha **Účetnictví**; **Objednávky – Výpis a filtry**, **Převystavení a dobropis**, **Výběr existujícího účtu**.
- Otevírá se z detailu objednávky nebo přes hledání dokladu.

## Data a entity
- **Doklad:** číslo (PF-/VF-/OD-…), typ, datum, částka, stav, verze (Originál / Převystavená 1, 2), soubor (PDF / ISDOC).
- **Objednávka:** číslo, datum, firma, IČO, stav, seznam dokladů.

## Obrázky (co na nich skutečně je)
1. **Okno dokladů** — `.../2026-12/ucet-doklady-okno-trim-v3.png` — modal „Doklad č. PF-203-01-2023-511“ s položkami Zobrazit / Stáhnout ve formátu PDF / Stáhnout ve formátu ISDOC nad detailem objednávky 70301202369… (Souhrn objednávky, Platební údaje, Doklady). Potvrzuje text (modal akcí k dokladu).
2. **Hledání dokladu – prázdné** — `.../2026-11/ucet-hledani-1-trim.png` — modal „Doklad“ s prázdným inputem a prázdnou plochou; stránkování 1/3 pod ním. Potvrzuje text.
3. **Hledání dokladu – výsledky** — `.../2026-11/ucet-hledani-2-trim.png` — input „PF70301202351“, výsledky SK703012023365 (Vejmělek s.r.o., IČO 24569874, PF-203-01-2023-510, VF-203-01-2023-6985, OD-203-01-2023-3, Zaplacená) a SK703012023695 (Helias s.r.o., IČO 45896547, PF-203-01-2023-511, VF-203-01-2023-2355, OD-203-01-2023-3, Nevrácená částka za dobropis + Zaplacená). Potvrzuje text.

## Rozpory a otevřené otázky
- Text popisuje „seznam dokladů s číslem, datem, částkou a stavem“ v okně dokladů, ale screenshot Obr. 1 ukazuje modal akcí k jednomu dokladu (Zobrazit/PDF/ISDOC); seznam dokladů je v detailu objednávky (jen čísla a odkazy). Text je mírně nepřesný / zjednodušený.
- V hledání je vstup „PF70301202351“, ale výsledky jsou dvě objednávky bez zobrazené částky (jen čísla dokladů a stav) – text říká „Výsledek: nalezené doklady s částkami a stavem“; na screenshotu částky vidět nejsou (jen stav).
- Stránkování 1/3 je pod modálem, neuvnitř (mockup).
- Chybí popis „detailu dokladu“ jako samostatné obrazovky (modal jen nabízí akce).

## Poznámka pro krokovou vizualizaci
- `Detail objednávky` → sekce **Doklady** → klik doklad → `Modal Doklad č. …` → akce `Zobrazit` | `Stáhnout ve formátu PDF` | `Stáhnout ve formátu ISDOC`.
- `Účetnictví → Objednávky a faktury` → pole **Doklad** → `Modal Doklad (prázdný)` → zadání čísla → `Výsledky hledání` (karty objednávek s PF/VF/OD a stavy) → klik → `Detail objednávky`.
- `Doklady` → křížové odkazy: `Převystavení a dobropis`, `Výběr existujícího účtu`, `Objednávky – Výpis a filtry`.

## Tooling potřeba v Atrium
- Modal akcí k dokumentu (Zobrazit / PDF / ISDOC) s ikonami.
- Search modal s inputem, výsledkovými kartami (číslo, firma/IČO, seznam dokladů, stavové štítky) a stránkováním.
- Sekce Doklady v detailu objednávky s verzovacími štítky a vazbou na modal.
- Exportní akce (PDF/ISDOC) jako součást modelu dokumentů.
