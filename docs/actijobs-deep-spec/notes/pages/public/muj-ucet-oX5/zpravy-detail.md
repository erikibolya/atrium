# Zprávy – Detail

- **ID:** `public/muj-ucet-oX5/zpravy-detail`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-detail
- **Důvěryhodnost:** střední (text stručný, screenshot ukazuje konkrétní zprávu, ale text zmiňuje „prodloužení členství“, které na screenshotu není; datum ve screenshotu je starší než v seznamu zpráv)

## Shrnutí
Zobrazení obsahu jedné systémové zprávy/oznámení otevřené z výpisu **Můj účet → Zprávy**. Uživatel zde vidí nadpis zprávy a její text (formát e-mailového sdělení). Slouží ke čtení servisních oznámení bez opuštění účtu.

## Aktéři a oprávnění
- Přihlášený uchazeč (na screenshotu `frantisek.navak` v hlavičce). Vidí detail zprávy.
- Nepřihlášený nemá přístup (stránka je v části Můj účet); konkrétní ochrana není popsána.
- Firma/admin se zde neobjevují.

## Obrazovky a stavy
### Stav 1 – Detail zprávy
- **Dokazuje obrázek 1.**
- Hlavička: logo ActiJobs vlevo, vpravo chip s ikonou uživatele, jménem `frantisek.navak` a hamburger menu.
- Breadcrumb: `ActiJobs · Můj účet · Zprávy · Detail zprávy` (poslední článek tučně); pod breadcrumbem je vodorovná oddělovací linka.
- Obsah: bílá karta (bez výrazného stínu, na světle šedém pozadí) vycentrovaná na střed/do šířky ~60 % stránky:
  - nadpis zprávy tučně: **Plánovaná odstávka služeb**,
  - tenká vodorovná linka pod nadpisem,
  - text zprávy v odstavcích:
    - `Dobrý den,`
    - `Dovolujeme si Vás informovat o plánované odstávce služeb portálu ActiJobs od 11.12.2022 23:00 do 12.12.2022 01:00. Omlouváme se za případné komplikace.` („ActiJobs“ zvýrazněno tučně/zeleně jako odkaz)
    - `Děkujeme za pochopení`
    - `S přáním úspěšného dne`
    - `Váš team ActiJobs`
- Patička (starší varianta): `Pro uchazeče`, `Obchodní podmínky`, `Ceník`, `Kontakt`; linka; `Copyright © 2015 ActiUnit s.r.o.` + logo ActiUnit.
- Ostatní stavy (prázdná zpráva, nenalezeno, loading, error) nejsou popsány.

## Uživatelský průběh (kroky)
1. Uživatel klikne ve výpisu zpráv na řádek `Plánovaná odstávka služeb` → systém otevře detail zprávy s nadpisem a obsahem → uživatel čte text.
2. Uživatel klikne na odkaz `Zprávy – Výpis` / breadcrumb `Zprávy` (nebo zpět) → systém vrátí výpis zpráv → řádek je označen jako přečtený (tečka zmizí; odvozeno z pravidla „tečka = nepřečtená“ na stránce Zprávy – Výpis).
3. (Neověřeno) Klik na zvýrazněný odkaz `ActiJobs` v textu zprávy → přechod na portál ActiJobs.

## Formuláře, pole a tabulky
- Žádný formulář ani tabulka. Pouze karta s nadpisem, oddělovačem a textovými odstavci.
- Text podporuje formátování (tučný/odkazový text `ActiJobs`, zalomení do odstavců) — jde o text e-mailového typu.

## Pravidla a validace
- Detail zobrazuje konkrétní zprávu (titulek + obsah).
- Otevřením detailu se zpráva čte (předpoklad: označení jako přečtená).
- Bez formulářů a validací.

## Navigace a vazby
- Breadcrumb `Zprávy` / odkaz v sekci Související → **Zprávy – Výpis** (`public/muj-ucet-oX5/zpravy-vypis`).
- Hlavička: uživatelský chip + hamburger menu.
- Patička: `Pro uchazeče`, `Obchodní podmínky`, `Ceník`, `Kontakt`.

## Data a entity
- **Zpráva**: titulek (`Plánovaná odstávka služeb`), tělo (text oznámení), datum/čas publikace (v seznamu `23.04.2025`, v textu screenshotu odstávka `11.12.2022 23:00 – 12.12.2022 01:00`), stav přečtení.
- **Uživatel**: přihlášený uchazeč.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — alt „Zprávy – detail“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/public-zpravy-detail.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/public-zpravy-detail.png
  - Zobrazuje: hlavičku s logem ActiJobs a uživatelem `frantisek.navak` + hamburger; breadcrumb `ActiJobs · Můj účet · Zprávy · Detail zprávy`; bílou kartu s nadpisem „Plánovaná odstávka služeb“, linkou a textem e-mailu o plánované odstávce portálu ActiJobs od 11.12.2022 23:00 do 12.12.2022 01:00, s poděkováním a podpisem „Váš team ActiJobs“; patičku Pro uchazeče / Obchodní podmínky / Ceník / Kontakt + Copyright © 2015 ActiUnit s.r.o. + logo ActiUnit.
  - Potvrzuje text v nadpisu a obecném popisu (nadpis + obsah e-mailu s informací o odstávce a poděkováním). **Rozchází se** v tvrzení textu „… a obsah e-mailu s informací o odstávce, **prodloužení členství** a poděkováním“ — o prodloužení členství na screenshotu nic není. Dále text říká, že jde o detail zprávy „Plánovaná odstávka služeb“ (23.04.2025 v seznamu), ale obsah hovoří o odstávce v prosinci 2022 → starší ilustrativní obsah.

## Rozpory a otevřené otázky
- Text zmiňuje „prodloužení členství“ v obsahu zprávy; screenshot ho neobsahuje.
- Datum v seznamu (`23.04.2025`) vs. datum odstávky v textu (`11.–12.12.2022`) — pravděpodobně starý vzorový text zprávy.
- Není jasné, zda je odkaz v textu (`ActiJobs`) vždy odkaz, ani zda detail obsahuje datum publikace nebo tlačítko zpět.
- Chybí popis stavu neexistující/neoprávněné zprávy.
- H1 dossier je „Zprávy – Detail“, na obrazovce je „Detail zprávy“ jen v breadcrumbu.

## Poznámka pro krokovou vizualizaci
- Uzly: `Zprávy – Výpis` → `Zprávy – Detail (Plánovaná odstávka služeb)` → zpět `Zprávy – Výpis`.
- Hrana: `Výpis zpráv → klik řádek zprávy → Detail zprávy (zobrazí nadpis + tělo)`; `Detail zprávy → klik breadcrumb Zprávy / Související → Výpis zpráv (zpráva označena jako přečtená)`.
- Volitelný poduzel: `Klik odkaz „ActiJobs“ v těle zprávy → portál ActiJobs`.

## Tooling potřeba v Atrium
- Model obsahu zprávy jako rich-text (odstavce, odkazy) s vykreslením v kartě.
- Vazba detail↔výpis včetně sdíleného stavu `přečteno` a historie/back navigace.
- Poznámka k nekonzistenci dat (datum v seznamu vs. v těle) pro audit zadání.
