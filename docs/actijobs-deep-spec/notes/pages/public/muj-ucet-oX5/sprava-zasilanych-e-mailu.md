# Správa zasílaných e-mailů

- **ID:** `public/muj-ucet-oX5/sprava-zasilanych-e-mailu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zasilanych-e-mailu
- **Důvěryhodnost:** vysoká — dva aktuální screenshoty (2026-12) přesně odpovídají struktuře textu (přihlášený i nepřihlášený stav); drobné rozdíly jen v diakritice/názvu a v popisu přepínačů.

## Shrnutí
Nastavení, které e-maily má uchazečský účet dostávat — rozdělené na systémové (nelze vypnout), marketingové a funkční. Otevírá se v „Můj účet → Nastavení účtu → Správa zasílaných e-mailů“. Existuje i varianta pro nepřihlášeného uživatele / odhlášený odběr.

## Aktéři a oprávnění
- **Přihlášený uchazeč** — vidí své nastavení a přepíná marketingové/funkční e-maily; systémové e-maily vypnout nemůže.
- **Nepřihlášený uživatel / po kliknutí na „Zrušit odběr emailů“ v e-mailu** — vidí stejné nastavení (adresa předvyplněná, `franta.dobrota@seznam.cz`) a nahoře tlačítko „Přejít na hlavní stránku“; může měnit přepínače bez přihlášení (odhlášený odběr).
- Systémové e-maily jsou vynucené pro oba typy uživatelů.

## Obrazovky a stavy
- **Přihlášený uživatel** (důkaz: obrázek 1 `nast-email-public-v2.png`):
  - Header s logem „ActiJobs“ vlevo, vpravo ohraničený uživatelský blok s ikonou osoby, textem „frantisek.navak“ a hamburger menu.
  - Breadcrumb: „ActiJobs - Můj účet - Nastavení účtu - Správa zasíláných emailů“ (poslední část tučně).
  - Tři bílé karty pod sebou, nadpisy tučně, řádky oddělené linkami:
    1. **Systémové emaily** — bez přepínačů, text: „Systémové emaily jsou emaily, které z vlastní povahy nejdou zakázat z důvodu funkčnosti portálu (například registrační email nebo email na změnu hesla) nebo emaily, které vás informují o ukončení některých vašich zakoupených služeb“.
    2. **Marketingové emaily** — v hlavičce přepínač (vypnuto), řádky „Nová funkce“ (přepínač zapnuto, teal) a „Nový produkt“ (přepínač vypnuto).
    3. **Funkční emaily** — v hlavičce přepínač (vypnuto), řádky „Uchazeč v užším výběru“ (přepínač zapnuto, teal) a „Nevybraný uchazeč“ (přepínač vypnuto).
  - Pozadí světle šedé, karty bílé s jemným rámečkem/stínem; dole FB odkaz „Stan se naším fanouškem“, patička „Pro firmy“ (teal tlačítko), „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“ + logo ActiUnit.
- **Nepřihlášený uživatel / odhlášený odběr** (důkaz: obrázek 2 `nast-email-public-unauthed.png`):
  - Bez hlavičky ActiJobs i bez breadcrumbu; nahoře vlevo tučný titulek „Nastavení zasílaných emailů“, pod ním šedá adresa „franta.dobrota@seznam.cz“; vpravo teal tlačítko „Přejít na hlavní stránku“.
  - Stejné tři karty a stejné stavy přepínačů jako u přihlášeného (Systémové emaily bez přepínačů; Marketingové: Nová funkce ON, Nový produkt OFF; Funkční: Uchazeč v užším výběru ON, Nevybraný uchazeč OFF).
  - Dole jen patička: „©2023 ActiJobs.com“, „ActiUnit s.r.o. Kaprova 42/14, 110 00 Praha 1, Česká republika“, „IČO: 24736759, DIČ: CZ24736759“.
- **Stav po kliknutí na přepínač**: změna se uloží (screenshot nezachycuje loading/success hlášku).

## Uživatelský průběh (kroky)
1. Přihlášený uživatel jde v „Můj účet → Nastavení účtu → Správa zasílaných e-mailů“ → systém zobrazí tři skupiny e-mailů s aktuálními přepínači.
2. Uživatel si přečte, že systémové e-maily nelze zakázat → u systémových e-mailů nejsou žádné přepínače.
3. Uživatel přepne přepínač v hlavičce „Marketingové emaily“ → přepne celou skupinu (na screenshotu hlavičkový přepínač vypnutý, i když „Nová funkce“ je zapnutá — tj. master a jednotlivé položky jsou oddělené).
4. Uživatel přepne jednotlivou položku „Nová funkce“ / „Nový produkt“ → uloží se preference odběru daného typu e-mailu.
5. Uživatel přepne přepínač v hlavičce „Funkční emaily“ nebo položky „Uchazeč v užším výběru“ / „Nevybranný uchazeč“ → uloží se preference funkčních e-mailů.
6. Uživatel (i nepřihlášený) klikne v e-mailu na „Zrušit odběr emailů“ → otevře se stejná stránka bez přihlášení s předvyplněnou adresou → může upravit přepínače; tlačítko „Přejít na hlavní stránku“ ho vrátí na hlavní stránku portálu.

## Formuláře, pole a tabulky
- **Skupiny e-mailů (karty) a přepínače (toggle):**
  - Systémové emaily — bez přepínačů (nelze zakázat).
  - Marketingové emaily — master toggle v hlavičce; „Nová funkce“; „Nový produkt“.
  - Funkční emaily — master toggle v hlavičce; „Uchazeč v užším výběru“; „Nevybranný uchazeč“.
- **Přepínač**: pill toggle, zapnuto = teal pozadí s bílým knoflíkem vpravo, vypnuto = bílý s šedým rámečkem a knoflíkem vlevo.
- **Akce**: „Přejít na hlavní stránku“ (nepřihlášený stav).

## Pravidla a validace
- Systémové e-maily nelze zakázat (registrace, změna hesla, ukončení zakoupených služeb).
- Marketingové e-maily: „Nová funkce“, „Nový produkt“.
- Funkční e-maily: „Uchazeč v užším výběru“, „Nevybraný uchazeč“.
- Nepřihlášený přístup je možný přes odkaz „Zrušit odběr emailů“ v e-mailu (bez loginu) a mění preference pro adresu uvedenou nahoře.

## Navigace a vazby
- Vstup: „Můj účet → Nastavení účtu → Správa zasílaných e-mailů“; případně odkaz „Zrušit odběr emailů“ z e-mailu.
- Související stránky: „Správa zařízení“, „Nastavení účtu“ (`rozcestnik-E4a`).
- Tlačítko „Přejít na hlavní stránku“ → hlavní stránka portálu (public).
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.

## Data a entity
- Uživatelský účet / e-mailová adresa (`franta.dobrota@seznam.cz`) a preference typů e-mailů: systémové (vždy zapnuté), marketingové (Nová funkce, Nový produkt), funkční (Uchazeč v užším výběru, Nevybraný uchazeč). Master přepínače skupin.

## Obrázky (co na nich skutečně je)
1. **Správa zasílaných e-mailů – Public** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-email-public-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-email-public-v2.png
   - Přihlášený stav s hlavičkou ActiJobs a uživatelem `frantisek.navak`, breadcrumb „ActiJobs - Můj účet - Nastavení účtu - Správa zasíláných emailů“; karty Systémové emaily (text bez přepínačů), Marketingové emaily (hlavička OFF, Nová funkce ON, Nový produkt OFF), Funkční emaily (hlavička OFF, Uchazeč v užším výběru ON, Nevybraný uchazeč OFF).
   - Potvrzuje text; navíc ukazuje master přepínače u skupin, které text nepopisuje.
2. **Správa zasílaných e-mailů – nepřihlášený** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-email-public-unauthed.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-email-public-unauthed.png
   - Bez hlavičky/breadcrumbu; titulek „Nastavení zasílaných emailů“, adresa `franta.dobrota@seznam.cz`, tlačítko „Přejít na hlavní stránku“; stejné tři karty a přepínače; patička ©2023 ActiJobs.com + ActiUnit s.r.o. Kaprova 42/14, Praha 1, IČO 24736759, DIČ CZ24736759.
   - Potvrzuje text (stejné nastavení, tlačítko Přejít na hlavní stránku); ukazuje předvyplněnou e-mailovou adresu, kterou text nezmiňuje.

## Rozpory a otevřené otázky
- Text: „U jednotlivých položek jsou přepínače“ — screenshoty ale mají přepínače i u hlaviček skupin „Marketingové emaily“ a „Funkční emaily“ (master toggle); není vysvětleno, jak se master chová k položkám (na screenshotu je master OFF, přitom „Nová funkce“/„Uchazeč v užším výběru“ jsou ON).
- Text používá „Správa zasílaných e-mailů“ / „Správa e-mailů“ (na stránce Rozcestník „Notifikace“), screenshot „Správa zasíláných emailů“ / „Nastavení zasílaných emailů“ (bez diakritiky, jiné i/y).
- Není doloženo, zda se změna přepínače ukládá okamžitě, nebo tlačítkem (žádné tlačítko Uložit na screenshotu není).
- Chybí popis, co přesně dělá „Zrušit odběr emailů“ (zda vypne jen marketingové, nebo vše povolené).

## Poznámka pro krokovou vizualizaci
- Uzly: `Můj účet` → `Nastavení účtu` → `Správa zasílaných e-mailů` → skupiny `Systémové emaily (bez přepínačů)`, `Marketingové emaily (master + Nová funkce + Nový produkt)`, `Funkční emaily (master + Uchazeč v užším výběru + Nevybraný uchazeč)` → `Přepnutí toggle` → `Uloženo`.
- Alternativní vstup: `E-mail → odkaz „Zrušit odběr emailů“` → `Nepřihlášená varianta (adresa předvyplněná)` → `Přejít na hlavní stránku` → `Home`.
- Blokovaná hrana: `Systémové emaily` → `Nelze vypnout`.

## Tooling potřeba v Atrium
- Toggle přepínače (jednotlivé + master), read-only info karty, veřejná varianta stránky bez auth s předvyplněnou identitou, success indikace ukládání, breadcrumb, veřejná patička/header varianty.
