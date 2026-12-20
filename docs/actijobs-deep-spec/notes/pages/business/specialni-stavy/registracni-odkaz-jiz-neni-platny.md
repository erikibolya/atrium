# Registrační odkaz již není platný

- **ID:** `business/specialni-stavy/registracni-odkaz-jiz-neni-platny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/registracni-odkaz-jiz-neni-platny
- **Důvěryhodnost:** střední — stránka je AI-generovaná screen-spec z PDF s jedním Balsamiq wireframem; obrázek potvrzuje obsah obrazovky a odhaluje rozdíly v hlavičce/patičce oproti component listu.

## Shrnutí
Chybová (error) speciální stránka, která se zobrazí po kliknutí na expirovaný nebo neplatný registrační/potvrzovací odkaz z e-mailu (breadcrumb „Potvrzení emailu“). Uživatel vidí vysvětlení, že odkaz vypršel nebo již není platný, a je vyzván k opětovné registraci tlačítkem `Registrovat`. Stránka je určena pro nepřihlášeného uživatele (hlavička nabízí `Přihlášení / Registrace`).

## Aktéři a oprávnění
- **Nepřihlášený uživatel** (uchazeč/firma), který otevřel neplatný nebo expirovaný odkaz z e-mailu (potvrzení e-mailu / registrace). Může kliknout na `Registrovat` a zaregistrovat se znovu; hlavička nabízí `Přihlášení / Registrace`.
- Přihlášený stav na této obrazovce není (wireframe ukazuje ikonu napájení a odkaz `Přihlášení / Registrace`, žádného uživatele).
- Žádná administrace.

## Obrazovky a stavy
### Stav `error` – „Registrační odkaz již není platný“ (EOepage-001.jpg)
- **Browser chrome wireframu:** „A Web Page“, adresa `http://www.actijobs.cz`, navigační ikony a hamburger (Balsamiq rám).
- **Hlavička:** vlevo logo ActiJobs (kopulovitá ikona + `ActiJobs`); vpravo světlý kruh s ikonou napájení (power) a teal textový odkaz `Přihlášení / Registrace`.
- **Breadcrumb** pod hlavičkou: `ActiJobs` (teal odkaz) `•` `Potvrzení emailu` (tučně tmavě); pod ním vodorovná linka přes šířku obsahu.
- **Hlavní obsah (centrovaný, světle šedé pozadí):**
  - **Nadpis** `Registrační odkaz již není platný` (velký, tučný, tmavý, centrovaný).
  - **Text** `Tento odkaz vypršel nebo již není platny. Zaregistrujte se prosim znovu` (šedý, centrovaný; pozor na chybějící diakritiku „platny“, „prosim“ — přesně tak na screenshotu i v Balsamiq textu).
  - **Tlačítko** `Registrovat` — teal, bílý text, centrované, šířka cca 245 px.
- **Spodní část obsahu:** centrovaný odkaz s modrou Facebook ikonou `Stan se naším fanouškem` (bez diakritiky ve slově „Stan“).
- **Patička (oddělená linkou):** teal vyplněný button `Pro firmy`, dále teal textové odkazy `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; pod tím šedý `Copyright © 2015 ActiUnit s.r.o.` a logo `ActiUnit` (barevná kopulovitá ikona + text).

## Uživatelský průběh (kroky)
1. Uživatel klikne v e-mailu na registrační/potvrzovací odkaz, který už vypršel nebo je neplatný → systém místo potvrzení zobrazí speciální chybovou stránku `Registrační odkaz již není platný` (stav `error`).
2. Uživatel si přečte vysvětlení „Tento odkaz vypršel nebo již není platny. Zaregistrujte se prosim znovu.“
3. **Opětovná registrace:** klik na teal tlačítko `Registrovat` → přechod na registrační formulář (pravděpodobně vstupní registrace firmy/uchazeče; na této stránce není cíl výslovně popsán, jen „výzva k opětovné registraci“).
4. **Alternativní odchod:** klik `Přihlášení / Registrace` v hlavičce → přihlášení nebo registrace; odkazy v patičce (`Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`) → příslušné stránky portálu; `Stan se naším fanouškem` → Facebook.
5. Chování při opětovné registraci (zda se použije stejný e-mail, zda vznikne nový token) není na stránce specifikováno.

## Formuláře, pole a tabulky
- Žádné formuláře, pole ani tabulky.
- **Akce / tlačítka:** `Registrovat` (primární teal tlačítko), `Přihlášení / Registrace` (hlavička), patičkové odkazy a `Pro firmy` (teal button), odkaz na Facebook.
- **Komponenty dle AI spec:** AuLayout, Title, Paragraph, Button, Menu, Icons (Facebook, logo), Image (logo ActiJobs a ActiUnit).

## Pravidla a validace
- Neplatný nebo expirovaný registrační odkaz vede na tuto chybovou stránku (stav `error`).
- Uživatel je vyzván k opětovné registraci pomocí tlačítka `Registrovat`.
- Není určeno, jaká je platnost odkazu ani co přesně ho invaliduje (použití, čas, nový odkaz).

## Navigace a vazby
- Vstup: klik na neplatný/expirovaný odkaz z e-mailu (potvrzení e-mailu / registrace) — breadcrumb `ActiJobs > Potvrzení emailu`.
- `Registrovat` → registrační formulář (cíl není na stránce výslovně určen; otevřená otázka).
- Hlavička: `Přihlášení / Registrace` (jeden kombinovaný odkaz s ikonou napájení).
- Patička: `Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.
- Externí odkaz: Facebook (`Stan se naším fanouškem`).
- Související modul: registrace / potvrzení e-mailu (`business/registrace/...`).

## Data a entity
- **Registrační / potvrzovací odkaz (token):** stav neplatný/expirovaný (oproti platnému, který vede na potvrzení účtu / dokončení registrace).
- **Uživatel (nepřihlášený):** bez konkrétního jména v hlavičce.
- Žádná perzistentní data se na této stránce nemění.

## Obrázky (co na nich skutečně je)
- **1. Stránka 1** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/EOepage-001.jpg`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/EOepage-001.jpg
  - Balsamiq wireframe v browser chrome (`A Web Page`, `http://www.actijobs.cz`); hlavička logo ActiJobs + světlý kruh s ikonou napájení a odkazem `Přihlášení / Registrace`; breadcrumb `ActiJobs • Potvrzení emailu` s linkou; centrovaný nadpis `Registrační odkaz již není platný`, šedý text `Tento odkaz vypršel nebo již není platny. Zaregistrujte se prosim znovu`, teal tlačítko `Registrovat`; dole Facebook odkaz `Stan se naším fanouškem`; patička `Pro firmy` (teal), `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, `Copyright © 2015 ActiUnit s.r.o.` a logo ActiUnit.
  - **Potvrzuje text** v nadpisu, textu vysvětlení, tlačítku `Registrovat`, breadcrumbu i patičkových odkazech.
  - **Rozchází se / doplňuje:** AI component list a UI prvky tvrdí „Odkazy Přihlášení a Registrace v hlavičce“ (dva samostatné odkazy) → ve wireframu je jeden kombinovaný odkaz `Přihlášení / Registrace` s ikonou napájení. Dále text uvádí „Menu (60%) — Odkazy v hlavičce a patičce (Přihlášení, Registrace, Pro firmy, Kontakt apod.)“ → ve wireframu je `Pro firmy` a ostatní odkazy jen v patičce. Balsamiq text píše „Stan se naším fanouškem“ bez diakritiky, screenshot rovněž `Stan` (oproti běžnému „Staň“ na živém webu jinde).
  - **Potvrzuje otevřené otázky:** tvar breadcrumbu a text s chybějící diakritikou (`platny`, `prosim`) jsou na screenshotu skutečně takto.

## Rozpory a otevřené otázky
- **Hlavička:** text popisuje dva odkazy `Přihlášení` a `Registrace`; wireframe má jediný odkaz `Přihlášení / Registrace` s ikonou napájení.
- **Menu vs. patička:** component list zmiňuje Menu s položkami v hlavičce (`Přihlášení, Registrace, Pro firmy, Kontakt`); wireframe je má v patičce.
- **Cíl tlačítka `Registrovat`:** stránka sama uvádí otevřenou otázku, zda jde o primární akci vedoucí na registrační formulář.
- **Chování při opětovné registraci:** není jasné, zda se má použít stejný e-mail.
- **Breadcrumb:** není specifikováno, zda se `Potvrzení emailu` mění podle kontextu.
- **Platnost/expirování odkazu:** není definována doba platnosti ani důvod expirace.
- **Chybějící diakritika** v textu (`platny`, `prosim`, `Stan`) — na screenshotu i v Balsamiq textu; pravděpodobně návrhová chyba k opravě.
- **Rok 2015** v copyrightu je starý vzorek; doména `http://www.actijobs.cz` je wireframe placeholder.

## Poznámka pro krokovou vizualizaci
- Vstup: `Klik na odkaz v e-mailu (Potvrzení emailu)` → rozhodovací uzel `Platnost odkazu`.
- Hrana `Odkaz neplatný / expirovaný` → `Chybová stránka: Registrační odkaz již není platný` (stav error).
- Z ní: hrana `Tlačítko Registrovat` → `Registrační formulář (opětovná registrace)`.
- Alternativní hrany z hlavičky/patičky: `Přihlášení`, `Registrace`, `Pro firmy`, `Kontakt`, `Vložit nabídku`, `Podmínky užívání`, `Obchodní podmínky`, `Provozovatel`, Facebook.
- Breadcrumb uzel `ActiJobs > Potvrzení emailu`.

## Tooling potřeba v Atrium
- Error-state speciální stránka s breadcrumbem, centrovaným nadpisem/textem a primárním tlačítkem.
- Model expirace/platnosti tokenu (větev platný → potvrzení účtu; neplatný → tato chybová stránka) a vazba na registrační formulář.
- Evidence wireframe (Balsamiq) původu a otevřených otázek (cíl tlačítka, chování při opakované registraci, kontext breadcrumbu) + zachycení rozdílů mezi AI component listem a wireframem.
