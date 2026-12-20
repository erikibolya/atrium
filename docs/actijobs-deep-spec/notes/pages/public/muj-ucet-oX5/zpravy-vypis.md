# Zprávy – Výpis

- **ID:** `public/muj-ucet-oX5/zpravy-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-vypis
- **Důvěryhodnost:** střední–vysoká (text je stručný, ale shoduje se se screenshotem; screenshot má starší patičku než ostatní stránky a zobrazuje 2 nepřečtené zprávy, text popisuje jen jednu)

## Shrnutí
Seznam (inbox) systémových zpráv v sekci **Můj účet → Zprávy** pro přihlášeného uchazeče. Zprávy informují o nových funkcích, změnách podmínek užívání a servisních oznámeních. Řádek se dá rozkliknout do detailu zprávy; tečka u titulku značí nepřečtenou zprávu.

## Aktéři a oprávnění
- Přihlášený uchazeč (na screenshotu uživatel `frantisek.navak` v hlavičce). Vidí pouze své zprávy/oznámení.
- Nepřihlášený uživatel se na stránku nedostane (odkaz je v účtu); konkrétní ochrana/redirect není na stránce popsán.
- Firma/admin na stránce nefigurují – jde o uchazečskou část portálu.

## Obrazovky a stavy
### Stav 1 – Výpis zpráv (výchozí)
- **Dokazuje obrázek 1.**
- Hlavička: vlevo logo ActiJobs (modro-zelený kruhový symbol + text „ActiJobs“), vpravo ohraničený chip s ikonou uživatele, jménem `frantisek.navak` a hamburger menu (oddělené svislou linkou).
- Breadcrumb pod hlavičkou: `ActiJobs · Můj účet · Zprávy` (poslední článek tučně).
- Obsah: bílá karta se 3 řádky oddělenými tenkou linkou, každý řádek má vlevo tučný nadpis zprávy a pod ním datum/relativní čas s tečkou (nepřečtená) nebo bez tečky (přečtená), vpravo zelená šipka `>` (chevron).
  1. **Nová funkce** — fialová tečka + `Před 3 hodinami` (nepřečtená).
  2. **Změna podmínek užívání** — fialová tečka + `25.04.2025` (dle screenshotu také nepřečtená, i když text to nezmiňuje).
  3. **Plánovaná odstávka služeb** — bez tečky + `23.04.2025` (přečtená), šedé datum.
- Pozadí stránky světle šedé, karta bílá se zaoblenými rohy a jemným stínem/rámečkem.
- Patička (starší varianta): odkazy `Pro uchazeče`, `Obchodní podmínky`, `Ceník`, `Kontakt`; oddělovací linka; `Copyright © 2015 ActiUnit s.r.o.` a logo ActiUnit.
- Prázdný stav / loading / error nejsou na stránce ani na screenshotu popsány.

## Uživatelský průběh (kroky)
1. Přihlášený uchazeč otevře v účtu položku **Zprávy** → systém zobrazí výpis zpráv s názvem, časem/datem a indikátorem nepřečtení → uživatel vidí seznam (obr. 1).
2. Uživatel klikne na řádek zprávy (např. `Plánovaná odstávka služeb`, nebo `Nová funkce`) → systém otevře **Detail zprávy** (`Zprávy – Detail`) → uživatel čte obsah.
3. Přečtení zprávy → dle textu tečka označuje nepřečtenou zprávu; předpoklad (nedoloženo screenshotem detailu) je, že po otevření tečka zmizí a zpráva se tím označí jako přečtená.
4. Návrat z detailu zpět na výpis (breadcrumb/odkaz `Zprávy – Výpis`).

## Formuláře, pole a tabulky
- Žádný formulář. Seznam zpráv (tabulka/karta) se sloupci: název zprávy (tučný nadpis), čas/datum (relativní „Před 3 hodinami“ nebo datum `DD.MM.YYYY`), indikátor nepřečtení (barevná tečka), akční chevron `>` na pravém okraji řádku.
- Řádky jsou klikací jako celek.

## Pravidla a validace
- Zprávy jsou určeny uchazečům; obsahují nové funkce, změny podmínek a servisní oznámení.
- Tečka = nepřečtená zpráva; bez tečky = přečtená.
- Čas se zobrazuje relativně (`Před 3 hodinami`) u čerstvé zprávy, starší zprávy absolutním datem (`25.04.2025`, `23.04.2025`). Hranice mezi relativním a absolutním formátem není v zadání uvedena.
- Klik na řádek otevře detail zprávy.

## Navigace a vazby
- Breadcrumb: `ActiJobs` (portál) → `Můj účet` → `Zprávy`.
- Klik na řádek → stránka **Zprávy – Detail** (`public/muj-ucet-oX5/zpravy-detail`).
- Hlavička: chip uživatele + hamburger menu (obsah menu na stránce není popsán; pravděpodobně navigace účtu/odhlášení).
- Patička: `Pro uchazeče`, `Obchodní podmínky`, `Ceník`, `Kontakt`.

## Data a entity
- **Zpráva (oznámení)**: název/titulek, datum publikace/čas, stav přečtení (přečtená/nepřečtená), obsah (v detailu).
- **Uživatel/uchazeč**: přihlášený účet (jméno v hlavičce), vazba uživatel–přečtení zprávy.
- Příklady záznamů: „Nová funkce“, „Změna podmínek užívání“ (25.04.2025), „Plánovaná odstávka služeb“ (23.04.2025).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — alt „Zprávy – výpis“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/public-zpravy-vypis.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/public-zpravy-vypis.png
  - Zobrazuje: hlavičku ActiJobs + uživatel `frantisek.navak` + hamburger; breadcrumb `ActiJobs · Můj účet · Zprávy`; bílou kartu se 3 řádky: „Nová funkce“ / „Před 3 hodinami“ s fialovou tečkou, „Změna podmínek užívání“ / „25.04.2025“ s fialovou tečkou, „Plánovaná odstávka služeb“ / „23.04.2025“ bez tečky; vpravo zelené chevrony `>`; patičku Pro uchazeče / Obchodní podmínky / Ceník / Kontakt + Copyright © 2015 ActiUnit s.r.o. + logo ActiUnit.
  - Potvrzuje text (3 zprávy, tečka = nepřečtená, klik na řádek). **Rozchází se** v tom, že text uvádí tečku jen u první zprávy („Nová funkce … s tečkou jako nepřečtená“), ale na screenshotu má tečku i druhá zpráva „Změna podmínek užívání“. Dále screenshot nemá vlastní nadpis stránky „Zprávy“ / „Výpis zpráv“ v těle a používá starší patičku (bez „Pro firmy“, „Přihlášení“, „Registrace“ atd.).

## Rozpory a otevřené otázky
- Text popisuje tečku jen u „Nová funkce“, screenshot ji má i u „Změna podmínek užívání“ (dvě nepřečtené zprávy).
- Screenshot nemá v těle nadpis (H1) — title je pouze v breadcrumbu (`Zprávy`), přestože dossier H1 = „Zprávy – Výpis“.
- Není popsáno chování po přečtení (kdy tečka zmizí), řazení zpráv (nejnovější nahoře?), stránkování, prázdný stav ani jestli jsou zprávy per-uživatel nebo globální.
- Patička na screenshotu je odlišná od novějších screenshotů v knize Můj účet (tam je „Pro firmy / Přihlášení / Registrace / …“) → screenshot je pravděpodobně starší verze.
- Relativní čas „Před 3 hodinami“ vs. absolutní data u ostatních zpráv – není definováno pravidlo formátu.

## Poznámka pro krokovou vizualizaci
- Uzly: `Můj účet (dashboard)` → `Zprávy – Výpis` → `Zprávy – Detail`.
- Hrany: `Můj účet → klik Zprávy → Výpis zpráv`; `Výpis zpráv → klik řádek „Nová funkce“ → Detail zprávy`; `Výpis zpráv → klik řádek „Plánovaná odstávka služeb“ → Detail zprávy`; `Detail zprávy → breadcrumb Zprávy / zpět → Výpis zpráv`.
- Stavy uvnitř uzlu `Výpis zpráv`: řádek se stavem `nepřečtená` (barevná tečka, relativní čas) vs `přečtená` (bez tečky, datum).
- Poznámka na hraně: otevření zprávy může změnit stav nepřečtená → přečtená (nutno ověřit).

## Tooling potřeba v Atrium
- Modelovat seznam zpráv s atributy (titulek, relativní/absolutní čas, unread flag) a stavovým přechodem unread→read při otevření detailu.
- Katalog obrazovek s breadcrumb navigací a možností zobrazit „starší verze screenshotu“ (rozdílná patička) jako historický stav.
- Šablona jednoduché „inbox“ obrazovky (karta s řádky, chevron, tečka) a propojení na detail.
