# Souhrn - Stavy fakturačního subjektu

- **ID:** `business/nakup-sluzeb/souhrn-stavy-fakturacniho-subjektu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-fakturacniho-subjektu
- **Důvěryhodnost:** střední – screenshot ukazuje 3 varianty komponenty `Fakturační subjekt` (dropdown / checkbox nezaškrtnutý / checkbox zaškrtnutý), text ale popisuje „název a adresa subjektu, IČO a DIČ, typ platby“ (screenshot má jen název + IČO) a pravidlo „checkbox se zobrazuje pouze pokud je subjekt firma“ (na screenshotu jsou všechny 3 varianty nad stejnou firmou Google Czech Republic s.r.o.).

## Shrnutí
Komponenta souhrnu objednávky `Fakturační subjekt` zobrazuje fakturační subjekt vybraný z účtu (název + IČO) s možností otevřít výběr/úpravu (šipka / ikona tužky). Pro subjekty typu firma se zobrazuje checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`, který lze zaškrtnout; screenshot dokumentuje tři varianty této komponenty. Fakturační subjekt se dle vývojové poznámky bere z účtu a v objednávce se nemění.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v prostředí Business (komponenta souhrnu na stránce Nákup služeb).
- Fakturační subjekt se váže na účet; uživatel ho v objednávce nemění (poznámka pro vývoj), přesto komponenta obsahuje interaktivní prvky (šipka dropdownu, ikona editace).
- Checkbox veřejné správy je dostupný pouze pro subjekt typu firma (dle textu).

## Obrazovky a stavy
### Stav 1 – Varianta s dropdownem (obrázek 1, horní ukázka)
- Label `Fakturační subjekt` tučně.
- Bílý box s tenkým rámečkem: vlevo `Google Czech Republic s.r.o.` (tučně) a pod ním šedě `IČO: 27604977`; vpravo šipka dolů (dropdown) a za svislým oddělovačem ikona editace (tužka v rámečku, teal).
- Bez checkboxu.

### Stav 2 – Varianta s nezaškrtnutým checkboxem (obrázek 1, prostřední ukázka)
- Label `Fakturační subjekt`.
- Box: `Google Czech Republic s.r.o.` / `IČO: 27604977` + ikona editace vpravo (bez dropdown šipky).
- Ve stejném rámečku oddělený spodní řádek: nezaškrtnutý čtvereček checkboxu + text `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`.

### Stav 3 – Varianta se zaškrtnutým checkboxem (obrázek 1, dolní ukázka)
- Stejná struktura jako Stav 2, checkbox je zaškrtnutý (teal fajfka v čtverečku).
- Text `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`.

### Dle textu (bez odpovídajícího detailu na screenshotu)
- „Co je vidět: název a adresa subjektu, IČO a DIČ, typ platby.“ – screenshot neukazuje adresu, DIČ ani typ platby; ty se objevují až v modalu `Rekapitulace objednávky` (adresa Stroupežnického 3191/17, Praha 5 – Smíchov, DIČ CZ27604977).
- „checkbox se zobrazuje pouze pokud je subjekt firma“ – na screenshotu je firma u všech tří variant; není zobrazena varianta fyzické osoby / nefirmy.

## Uživatelský průběh (kroky)
1. Uživatel na stránce Nákup služeb vidí v souhrnu komponentu `Fakturační subjekt` s předvybraným subjektem z účtu (`Google Czech Republic s.r.o.`, `IČO: 27604977`).
2. Pokud je subjekt firma, zobrazí se checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`; uživatel ho může nechat nezaškrtnutý (Stav 2) nebo zaškrtnout (Stav 3).
3. Klik na šipku dropdownu (Stav 1) → otevře se výběr fakturačního subjektu (možnosti nejsou na screenshotu).
4. Klik na ikonu editace (tužka) → přechod na úpravu fakturačních údajů (související stránka `Fakturační údaje`).
5. Zaškrtnutí checkboxu veřejné správy → subjekt se v objednávce/rekapitulaci tváří jako osoba nepovinná k dani (v modalu `Rekapitulace objednávky` se zobrazí řádek se zaškrtnutím `Objednáváme službu jako osoba nepovinná k dani`).

## Formuláře, pole a tabulky
- `Fakturační subjekt` – karta/box s názvem subjektu a `IČO: <číslo>`; vpravo volitelně šipka dropdownu a/nebo ikona editace.
- Checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)` – podmíněně viditelný (pouze firma); stavy nezaškrtnuto / zaškrtnuto.
- Žádná textová pole (subjekt se přebírá z účtu).

## Pravidla a validace
- Fakturační subjekt se bere z účtu; uživatel ho v objednávce nemění (poznámka pro vývoj) – v rozporu s ikonou editace/dropdownem.
- Checkbox se zobrazuje pouze pokud je subjekt firma.
- Stav checkboxu se propisuje do objednávky/rekapitulace (osoba nepovinná k dani).
- Žádná validace vstupů (žádné vstupy); není definováno, co se stane při změně subjektu na nefirmu.

## Navigace a vazby
- Související stránka: `Fakturační údaje` (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-TBt`).
- Je součástí souhrnu na stránce `Nákup služeb` a promítá se do `Rekapitulace objednávky` a detailu objednávky.
- Ikona editace → úprava fakturačních údajů (kniha Můj účet).

## Data a entity
- **Fakturační subjekt:** název `Google Czech Republic s.r.o.`, `IČO: 27604977`; v rekapitulaci navíc adresa `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `DIČ: CZ27604977`.
- **Příznak veřejné správy / osoby nepovinné k dani:** checkbox (zobrazuje se jen pro firmu), hodnota true/false.
- **Typ subjektu:** firma vs. nefirma (řídí viditelnost checkboxu).

## Obrázky (co na nich skutečně je)
1. **Souhrn – fakturační subjekt** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/komponenta-souhrnu-fakturacni-subjekt.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/komponenta-souhrnu-fakturacni-subjekt.png
   - Modrá stužka `Komponenta souhrnu - Fakturační subjekt`; tři ukázky komponenty pod sebou: (1) `Fakturační subjekt` s boxem `Google Czech Republic s.r.o.` / `IČO: 27604977`, šipka dolů + ikona editace; (2) bez šipky, s editací a nezaškrtnutým checkboxem `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`; (3) stejné se zaškrtnutým checkboxem (teal fajfka).
   - Potvrzuje existenci názvu, IČA a checkboxu veřejné správy ve třech stavech. **Rozchází se s textem:** text slibuje „název a adresa subjektu, IČO a DIČ, typ platby“ – screenshot má jen název a IČO (adresa/DIČ se objevují až v rekapitulaci). Text říká „checkbox se zobrazuje pouze pokud je subjekt firma“ – všechny tři ukázky jsou nad stejnou firmou a liší se dropdownem/checkboxem, takže není vidět varianta ne-firmy. Text říká, že uživatel subjekt v objednávce nemění, ale screenshot má dropdown šipku i ikonu editace.

## Rozpory a otevřené otázky
- **Obsah komponenty:** text („název a adresa subjektu, IČO a DIČ, typ platby“) vs. screenshot (jen název + IČO, žádná adresa/DIČ/typ platby – ty jsou až v rekapitulaci).
- **„Subjekt se v objednávce nemění“** vs. přítomnost dropdown šipky a ikony editace na screenshotu. Možná jde o rozdíl mezi výběrem jiného subjektu z účtu a úpravou fakturačních údajů – není vysvětleno.
- **Viditelnost checkboxu jen pro firmu:** není dodán screenshot ne-firemního subjektu ani vysvětlení, proč má Stav 1 (dropdown) checkbox skrytý a Stav 2/3 viditelný (jiný subjekt? jen skrytý kvůli ukázce?).
- Chybí popis chování po kliku na šipku (seznam subjektů?) a po kliku na editaci.
- Není uvedeno, zda zaškrtnutí checkboxu mění DPH/souhrn (zůstává DPH 21 %) nebo jen textaci dokladu.

## Poznámka pro krokovou vizualizaci
- `Souhrn objednávky → Komponenta Fakturační subjekt (subjekt z účtu: Google Czech Republic s.r.o., IČO 27604977)`.
- `Fakturační subjekt (subjekt = firma) → Zobrazí se checkbox „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“ → Nezaškrtnutý / Zaškrtnutý`.
- `Fakturační subjekt → Klik šipka dropdownu → Výběr subjektu (nedefinováno)`.
- `Fakturační subjekt → Klik ikona editace → Fakturační údaje (úprava)`.
- `Fakturační subjekt → Klik checkbox (zaškrtnout) → Stav 3 → Propis do Rekapitulace objednávky (osoba nepovinná k dani)`.

## Tooling potřeba v Atrium
- Komponenta fakturačního subjektu s režimy: dropdown výběr / read-only s edit ikonou, a podmíněným checkboxem veřejné správy (viditelný jen pro firmu) ve stavech nezaškrtnuto/zaškrtnuto.
- Vazba na účet firmy a na úpravu fakturačních údajů (kniha Můj účet).
- Evidence rozporu „nemění se v objednávce“ vs. edit/dropdown UI a chybějícího screenshotu ne-firemního subjektu.
