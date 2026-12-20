# Výpis + panel blokovaných

- **ID:** `business/nabidky-4To/vypis-panel-blokovanych`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-panel-blokovanych
- **Důvěryhodnost:** střední — 1 plný screenshot výpisu s panelem, ale text popisuje odkaz „Zobrazit všechny“, který na screenshotu není (je tam „Máte k řešení 1 nabídku“), a tvrdí zobrazení ve všech kategoriích, což screenshot potvrzuje jen pro Aktivní.

## Shrnutí
Panel s upozorněním na blokované nabídky, který se zobrazuje nad výpisem nabídek (ve všech kategoriích – aktivní, neaktivní, koncepty). Obsahuje počet blokovaných nabídek a odkaz pro přechod na výpis blokovaných nabídek.

## Aktéři a oprávnění
Firma / uživatel business účtu na obrazovce „Nabídky“ (výpis nabídek). Panel je viditelný jen když existuje alespoň jedna blokovaná nabídka; počet musí odpovídat skutečnému stavu. Konkrétní role (admin/podúčet) stránka neřeší.

## Obrazovky a stavy
1. **Výpis nabídek s panelem blokovaných** (obr. 1, `qc0pg-vypis-blokace.png`)
   - Hlavička: logo „ActiJobs“ (teal), vpravo tlačítko účtu „frantisek.navak“ s ikonou uživatele + hamburger menu.
   - Breadcrumb „ActiJobs - Nabídky“.
   - Záložky/kategorie: „Aktivní 1569“ (aktivní, teal rámeček), „Neaktivní 569“, „Koncepty 19“, vedle vyhledávací tlačítko s lupou a teal tlačítko „+ Nová nabídka“.
   - Řada aktivních filtrů (chips s ×): „František Procant ×“, „KFC ×“, „BRONZE ×“, „Plný úvazek ×“.
   - **Oranžový panel** (světle oranžové pozadí, oranžová ikona zákazu): nadpis „Blokované nabídky“, pod ním „Máte k řešení 1 nabídku“ (odkaz „1 nabídku“ podtržený teal).
   - Pod panelem řádek „4 nabídky“ vlevo a tlačítko „Filtry“ s ikonou filtru vpravo.
   - Seznam karet nabídek (4 karty): nadpis pozice (teal), řádky s ikonami – místo („Kocourkova 456/16, Jihlava“ / „Německo, Belgie, Holandsko“), typ práce („Částečně vyžaduje cestování“, „Převážně z domova/online“), vlastník („Vendelín Pizděc“), počet odpovědí („0 Neposouzených“, „32 Neposouzených“). Vpravo dole badge typu inzerce (PLATINUM fialový, BRONZE šedý, GOLD tmavý, SILVER světle modrý), šedý štítek „zbývá 26 dní“ a čtvercové tlačítko s lupou.
   - Stránkování: „< 1 / 892 >“ (aktivní > teal).
   - Patička: „Staň se naším fanouškem“ (Facebook ikona), odkazy Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“ a logo ActiUnit.
2. **Stavy panelu:** skrytý, když neexistuje žádná blokovaná nabídka (dle textu).

## Uživatelský průběh (kroky)
1. Uživatel otevře výpis nabídek (kategorie Aktivní / Neaktivní / Koncepty) → pokud existuje alespoň jedna blokovaná nabídka, nad výpisem se zobrazí oranžový panel „Blokované nabídky“ s počtem („Máte k řešení 1 nabídku“).
2. Uživatel klikne na odkaz „1 nabídku“ (text říká „Zobrazit všechny“) → přejde na výpis blokovaných nabídek.
3. Bez blokovaných nabídek se panel nezobrazuje.

## Formuláře, pole a tabulky
- Panel: ikona zákazu, nadpis „Blokované nabídky“, text „Máte k řešení N nabídku/nabídky“ s odkazem.
- Výpis: záložky s počty, vyhledávání, tlačítko „+ Nová nabídka“, filtr chips, řádek s počtem nabídek a tlačítkem „Filtry“, karty nabídek (pozice, lokalita, typ práce, vlastník, počet neposouzených odpovědí, badge inzerce, zbývající dny, lupa), stránkování.

## Pravidla a validace
- Panel se zobrazuje jen když existuje alespoň jedna blokovaná nabídka.
- Počet musí odpovídat skutečnému stavu.
- Zobrazuje se nad výpisem ve všech kategoriích (aktivní, neaktivní, koncepty) – dle textu.

## Navigace a vazby
- Klik na odkaz v panelu → „Výpis blokovaných“ (stránka vypis-blokovanych).
- Odtud dále na výpis (page vypis), náhled nabídky, novou nabídku, filtry, stránkování.

## Data a entity
- Nabídka – stav blokace, počet blokovaných nabídek; kategorie (aktivní/neaktivní/koncepty), počet nabídek v kategorii, typ inzerce, zbývající dny, počet neposouzených odpovědí, vlastník, lokalita, typ práce.
- Filtry: kontaktní osoba, inzerent (KFC), typ inzerce (BRONZE), úvazek (Plný úvazek).

## Obrázky (co na nich skutečně je)
1. **Panel blokovaných nabídek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/qc0pg-vypis-blokace.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/qc0pg-vypis-blokace.png – celá stránka výpisu: aktivní záložka Aktivní 1569, filtry František Procant/KFC/BRONZE/Plný úvazek, oranžový panel „Blokované nabídky / Máte k řešení 1 nabídku“, 4 karty, stránkování 1/892, patička. Potvrzuje existenci panelu, ale text odkazu je „1 nabídku“ (ne „Zobrazit všechny“) a panel je zobrazený u kategorie Aktivní.

## Rozpory a otevřené otázky
- Text: „oranžový panel s počtem blokovaných nabídek a odkazem Zobrazit všechny“ vs. screenshot: „Máte k řešení 1 nabídku“ (žádný text „Zobrazit všechny“).
- Text tvrdí zobrazení „ve všech kategoriích (aktivní, neaktivní, koncepty)“ – screenshot dokládá jen Aktivní.
- Není popsán případ více blokovaných nabídek (gramatika „1 nabídku“ vs. „N nabídek“).
- Není jasné, zda panel vidí všichni uživatelé účtu, nebo jen uživatel s právem odblokovat.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Výpis nabídek (Aktivní | Neaktivní | Koncepty)`.
- `Podmínka: počet blokovaných > 0` → `Oranžový panel „Blokované nabídky / Máte k řešení N nabídku“`.
- `Klik na odkaz v panelu → Výpis blokovaných`.
- `Počet blokovaných == 0 → panel skrytý`.

## Tooling potřeba v Atrium
Banner/alert komponenta s počtem a odkazem podmíněná daty, výpisová stránka s kategoriemi, počty, filtry (chips), kartami nabídek, badge typu inzerce a stránkováním; vazba na seznam blokovaných.

