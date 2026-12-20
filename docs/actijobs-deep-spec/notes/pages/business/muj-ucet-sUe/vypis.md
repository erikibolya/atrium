# Výpis

- **ID:** `business/muj-ucet-sUe/vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis
- **Důvěryhodnost:** střední — jeden přehledný screenshot „Výpis objednávek“ sedí s textem (filtry nahoře, řádky se stavem/částkou/datem, klik na detail), ale text mluví o „objednávkách a fakturách“ (na výpisu nejsou faktury samostatně vidět), všechny taby mají stejný počet (48) a formát čísel objednávek se liší od detailu.

## Shrnutí
Výpis objednávek a faktur firemního účtu v sekci „Objednávky a faktury“. Nahoře jsou filtry podle stavu (Nezaplacená / Vše / Zaplacené / Zrušené), dole seznam objednávek s číslem, datem/časem, barevným stavovým štítkem a částkou; klik na objednávku otevře její detail.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (na screenshotu chip „frantisek.novak“).
- Vidí objednávky svého (firemního) účtu.
- Specifická role/práva (admin vs běžný uživatel) nejsou na této stránce řešeny; související stránka „Práva uživatele“ není v batchi.

## Obrazovky a stavy
1. **Výpis objednávek – aktivní filtr „Vše“** (`business-033-clean.png`):
   - **Hlavička:** logo „ActiJobs Business“ vlevo, vpravo uživatelský chip „frantisek.novak“ + hamburger (bez zvonku).
   - **Breadcrumb:** „ActiJobs - Účet společnosti - Objednávky a faktury“.
   - **Filtry (taby) v horní části bílé karty:** „Nezaplacená“ (ikona otazníku), „Vše (48)“ (aktivní – teal rámeček a světle zelené pozadí, ikona seznamu), „Zaplacené (48)“ (ikona checkboxu), „Zrušené (48)“ (ikona křížku).
   - **Seznam objednávek (3 řádky):**
     - „CZ2030120234897“ / „16.03.2021 - 15:22“ — oranžový badge „Čeká na platbu“ (ikona otazníku) — „55 695 Kč“
     - „CZ2030120234641“ / „02.01.2021 - 09:27“ — zelený badge „Zaplacená“ (ikona check) — „8 963 Kč“
     - „CZ2030120233548“ / „02.01.2021 - 09:27“ — červený badge „Zrušená“ (ikona x) — „3 853 Kč“
     - Číslo objednávky je teal tučně, datum šedě pod ním, badge a částka v šedém zaobleném boxu vpravo.
   - **Patička:** Facebook ikona + „Staň se naším fandou“; navigace „Pro firmy“ (aktivní teal pilulka), „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit.
2. **Ostatní stavy filtrů** (Nezaplacená / Zaplacené / Zrušené): na screenshotu nejsou vyfocené, jen jako neaktivní taby. Text říká, že jde o „výpis objednávek a faktur … s filtry v horní části“.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře Můj účet → Objednávky a faktury → zobrazí se výpis objednávek, aktivně „Vše (48)“.
2. Klik na tab „Nezaplacená“ / „Zaplacené (48)“ / „Zrušené (48)“ → seznam se přefiltruje podle stavu (chování odpovídá stejné komponentě jako na screenshotu, obsah jednotlivých tabů není vyfocen).
3. Klik na řádek objednávky (číslo objednávky) → přechod na **Detail objednávky** (stránka Detail).
4. Odkazy v patičce → Pro firmy / Přihlášení / Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.

## Formuláře, pole a tabulky
- Filtr/taby: „Nezaplacená“ (bez počtu), „Vše (N)“, „Zaplacené (N)“, „Zrušené (N)“ — na screenshotu N = 48 u všech.
- Řádek seznamu: číslo objednávky (např. CZ2030120234897), datum a čas (DD.MM.YYYY - HH:MM), stavový badge („Čeká na platbu“ / „Zaplacená“ / „Zrušená“), částka v Kč.
- Žádné textové inputy ani selecty (filtry jsou taby).

## Pravidla a validace
- Filtrování podle stavu objednávky: Nezaplacená / Zaplacené / Zrušené / Vše.
- Stavy a barvy badge: „Čeká na platbu“ oranžová, „Zaplacená“ zelená, „Zrušená“ červená.
- Klik na objednávku vede na detail objednávky.
- Na screenshotu jsou u všech tabů stejné počty „(48)“ a jen 3 řádky — mock data neodpovídají počtům.

## Navigace a vazby
- V rámci Můj účet → kapitola Objednávky a faktury (breadcrumb „Účet společnosti - Objednávky a faktury“).
- Klik na řádek → **Detail objednávky** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-Usw`, stránka „Detail“).
- Související stránka: **Detail objednávky**.
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Facebook „Staň se naším fandou“.

## Data a entity
- Objednávka: číslo objednávky (CZ2030120234897…), datum a čas, stav (Čeká na platbu / Zaplacená / Zrušená), částka Kč.
- Faktury (dle názvu stránky „Výpis objednávek a faktur“ / breadcrumb „Objednávky a faktury“) — na seznamu nejsou jako samostatný sloupec.

## Obrázky (co na nich skutečně je)
1. **Výpis objednávek** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-033-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-033-clean.png
   - **Co je na obrázku:** breadcrumb „ActiJobs - Účet společnosti - Objednávky a faktury“; taby „Nezaplacená“ (?), „Vše (48)“ (aktivní), „Zaplacené (48)“, „Zrušené (48)“; tři objednávky CZ2030120234897 (16.03.2021 - 15:22, „Čeká na platbu“, 55 695 Kč), CZ2030120234641 (02.01.2021 - 09:27, „Zaplacená“, 8 963 Kč), CZ2030120233548 (02.01.2021 - 09:27, „Zrušená“, 3 853 Kč); patička s aktivním „Pro firmy“, Facebookem, copyrightem a logem ActiUnit.
   - **Potvrzuje** text (seznam objednávek se stavem, částkou a datem; filtry nahoře). Drobně se rozchází v tom, že text zmiňuje „objednávky a faktury“, ale na výpisu nejsou faktury vidět; počty (48) jsou u všech tabů stejné.

## Rozpory a otevřené otázky
- Text „Výpis objednávek a faktur“ vs screenshot: tabulka obsahuje jen objednávky (číslo, datum, stav, částka), žádné faktury ani odkaz na fakturu.
- Všechny taby ukazují „(48)“ a seznam jen 3 řádky — nekonzistentní mock.
- Formát čísla objednávky na výpisu „CZ2030120234897“ vs na detailu „Objednávka 203012569“ a interní číslo „IO36985214789654123“.
- Stav „Čeká na platbu“ (výpis) vs na detailu stejný label, ale částka 55 695 Kč na výpisu vs 55 659 Kč na detailu.
- Není popsáno řazení (nejnovější nahoře? screenshot 16.03.2021 je první, další dvě 02.01.2021).

## Poznámka pro kroková vizualizace
- `Můj účet → Objednávky a faktury → Výpis objednávek (aktivní tab „Vše (48)“)`.
- `Výpis → Klik tab „Nezaplacená“ / „Zaplacené“ / „Zrušené“ → přefiltrovaný seznam`.
- `Výpis → Klik řádek objednávky → Detail objednávky`.
- `Patička → Pro firmy / Přihlášení / Registrace / …`.

## Tooling potřeba v Atrium
- Seznam objednávek s tab-filtry podle stavu, barevnými stavovými badge a částkami; klikací řádky na detail.
- Datový model objednávky (číslo, datum/čas, stav, částka) a vazba na detail objednávky.
- Rozlišení mock/realistických počtů tabů (upozornit na nekonzistenci 48).
