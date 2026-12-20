# Rozcestník (Nastavení účtu)

- **ID:** `public/muj-ucet-oX5/rozcestnik-E4a`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-E4a
- **Důvěryhodnost:** střední — text odpovídá aktuálnějšímu stavu (5 funkcí včetně „Notifikace“ a „Správa zařízení“), ale screenshot je starší čtyřiřádková verze bez „Správa zařízení“ a s labelem „Sprava emailů“.

## Shrnutí
Druhá úroveň rozcestníku účtu — dlaždice/seznam funkcí nastavení účtu (změna hesla, změna e-mailu, notifikace/e-maily, správa zařízení, zrušení účtu). Dle textu stejné funkce jako u firemního účtu.

## Aktéři a oprávnění
- Přihlášený uživatel (uchazeč, případně firemní účet) — vidí všechny funkce nastavení účtu.
- Podúčet: dle stránky „Změna emailu“ nesmí měnit e-mail (řeší administrátor), ale tato stránka sama oprávnění podúčtu neřeší.
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
- **Stránka „Nastavení účtu“** (důkaz: obrázek 1 `page1218-clean.png`):
  - Bílý header: vlevo logo „ActiJobs“ (tealový kruh s horizontem), vpravo ohraničený uživatelský blok s ikonou osoby, textem „frantisek.navak“ a hamburger menu (svislá čára mezi jménem a menu).
  - Breadcrumb: „ActiJobs - Můj účet - Nastavení účtu“ („Nastavení účtu“ tučně).
  - Bílá karta se čtyřmi řádky oddělenými linkami, každý řádek = ikona v rámečku vlevo (šedá), teal tučný název, šedý podtitulek, vpravo teal šipka „>“:
    1. „Změna hesla“ — „Zde si vytvoříte nové heslo“ (ikona zámku)
    2. „Změna emailu“ — „Zde si vytvoříte nový email“ (ikona @)
    3. „Sprava emailů“ — „Systémové, marketingové a funkční emaily“ (ikona obálky)
    4. „Zrušení účtu“ — „Zde zrušíte svůj účet“ (ikona kruhu s křížkem)
  - Dole na stránce odkaz „Stan se naším fanouškem“ s modrou FB ikonou.
  - Patička: odkazy „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“; logo „ActiUnit“.
- Screenshot nezobrazuje dlaždici „Správa zařízení“, kterou text uvádí mezi funkcemi.

## Uživatelský průběh (kroky)
1. Uživatel se na hlavním rozcestníku „Můj účet“ dostane do „Nastavení účtu“ → systém zobrazí seznam 5 funkcí (text) / 4 funkcí (starší screenshot).
2. Uživatel klikne na „Změna hesla“ → přejde na formulář změny hesla.
3. Uživatel klikne na „Změna emailu“ / „Změna e-mailu“ → přejde na formulář změny e-mailu (u podúčtu nepovoleno, dle stránky Změna emailu).
4. Uživatel klikne na „Notifikace (dříve „Správa e-mailů“)“ / „Sprava emailů“ → přejde na správu zasílaných e-mailů (přepínače typů e-mailů).
5. Uživatel klikne na „Správa zařízení“ (text) → přejde na seznam přihlášených zařízení.
6. Uživatel klikne na „Zrušení účtu“ → přejde na stránku zrušení účtu s několikafázovým potvrzením.
7. Uživatel klikne na breadcrumb „Můj účet“ → návrat na hlavní rozcestník účtu (text popisuje „odkaz zpět do rozcestníku“).

## Formuláře, pole a tabulky
- Žádný formulář; jde o seznam navigačních řádků (karet):
  - Název | podtitulek | ikona | šipka „>“.
- Textově uváděné položky: „Změna hesla“, „Změna e-mailu“, „Notifikace (dříve „Správa e-mailů“)“, „Správa zařízení“, „Zrušení účtu“.
- Screenshot labely: „Změna hesla“, „Změna emailu“, „Sprava emailů“, „Zrušení účtu“.

## Pravidla a validace
- Dle textu jsou funkce účtu „stejné jako u firemního účtu“.
- Žádná další pravidla na této stránce.

## Navigace a vazby
- Na hlavní rozcestník: `Můj účet` (`.../page/rozcestnik`).
- Na podstránky: `zmena-hesla`, `zmena-emailu`, `sprava-zasilanych-e-mailu`, `sprava-zarizeni`, `zruseni-uctu`.
- Patička: Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt, FB „Stan se naším fanouškem“.

## Data a entity
- Uživatelský účet: jméno v hlavičce (`frantisek.navak`), odkazované sekce nastavení účtu. Žádné vlastní atributy mimo navigaci.

## Obrázky (co na nich skutečně je)
1. **Nastavení účtu** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/page1218-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/page1218-clean.png
   - Zobrazuje stránku „Nastavení účtu“ (breadcrumb ActiJobs - Můj účet - Nastavení účtu) se čtyřmi řádky: Změna hesla („Zde si vytvoříte nové heslo“), Změna emailu („Zde si vytvoříte nový email“), Sprava emailů („Systémové, marketingové a funkční emaily“), Zrušení účtu („Zde zrušíte svůj účet“), plus patička s „Stan se naším fanouškem“ a copyrightem 2015.
   - **Rozchází se s textem**: chybí řádek „Správa zařízení“ (text ho uvádí), label je „Sprava emailů“ místo „Notifikace“ a text zmiňuje „dlaždice“ (screenshot jsou řádky seznamu). Screenshot je zřejmě starší než text.

## Rozpory a otevřené otázky
- **Chybějící „Správa zařízení“** na screenshotu vs. text (5 funkcí). Text je novější.
- **Label**: text „Notifikace (dříve „Správa e-mailů“)“ vs. screenshot „Sprava emailů“.
- Text tvrdí „dlaždice jednotlivých funkcí“ a „odkaz zpět do rozcestníku“; screenshot ukazuje svislý seznam řádků a jako cestu zpět jen breadcrumb „Můj účet“.
- Stránka `zmena-hesla` a `zmena-emailu` nemají obrázky — vzhled formulářů není doložen.

## Poznámka pro krokovou vizualizaci
- Uzly: `Můj účet (Rozcestník)` → `Nastavení účtu` → větve:
  - `Změna hesla` → `Formulář změny hesla`
  - `Změna emailu` → `Formulář změny emailu` (u podúčtu blokováno)
  - `Notifikace / Správa e-mailů` → `Správa zasílaných e-mailů`
  - `Správa zařízení` → `Seznam zařízení`
  - `Zrušení účtu` → `Stránka zrušení účtu`
- Zpět: breadcrumb `Můj účet`.

## Tooling potřeba v Atrium
- Navigační seznam/řádky s ikonou, titulkem, podtitulkem a chevronem; breadcrumb; uživatelské menu v hlavičce; patička s odkazy.
