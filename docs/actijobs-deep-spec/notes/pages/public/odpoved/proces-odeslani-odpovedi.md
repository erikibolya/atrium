# Proces odeslání odpovědi

- **ID:** `public/odpoved/proces-odeslani-odpovedi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/proces-odeslani-odpovedi
- **Důvěryhodnost:** střední – 5 přehledných screenshotů pokrývá celý tok, ale text se v několika detailech rozchází s obrázky (chybějící tlačítko Zrušit odeslání v kroku 1, text hlášení v kroku 2, protiřečící si chybový stav, jiný label tlačítka a jiný název souboru v kroku 3).

## Shrnutí
Průběh odesílání odpovědi na nabídku po kliknutí na `Odeslat` – potvrzovací dialog se shrnutím nabídky a příloh, průběh nahrávání souborů s možností zrušení, chybový stav s možností obnovení a stav úspěšného odeslání s tlačítkem zpět na výpis nabídek.

## Aktéři a oprávnění
- Uchazeč, který dokončil odpověď (viz `detail-odpovedi`) a klikl na `Odpovědět`, následně potvrdil `Odeslat`.
- Role přihlášený/nepřihlášený není v tomto toku rozlišována.

## Obrazovky a stavy
Všechny stavy jsou modální dialogy `Odeslání odpovědi` (bílá karta na šedém grid pozadí, teal kulaté X vpravo nahoře, dole akční tlačítko/tlačítka).

### Krok 1 – Potvrzení odeslání (obrázek 1)
- Hlavička `Odeslání odpovědi` + X.
- Text otázky: `Opravdu si přejete odeslat odpověď na tuto nabídku ?`
- Karta shrnutí nabídky: `Asistentka administrativy`, řádek s ikonou: `KFC` / teal tečka `Amrest s.r.o.`, řádek s ikonou osoby: `Veronika Šikovná`.
- Sekce `Přílohy a zpráva` – řádky s ikonami: `Zpráva` (obálka), `3x odkaz` (ikona odkazu), `Můj životopis.pdf` (dokument), `Průvodní dopis.pdf` (dokument).
- Dole široké teal tlačítko `Odeslat`. **Chybí** tlačítko `Zrušit odeslání` (text ho uvádí).

### Krok 2 – Průběh odesílání (obrázek 2)
- Dialog je ztlumený (obsah zbělený), přes obsah uprostřed teal kruhový spinner.
- Řádky příloh mají vpravo stav: `Zpráva` ✓, `3x odkaz` ✓, `Můj životopis.pdf` `85%`, `Průvodní dopis.pdf` `62%` (procenta světle růžová/šedá).
- Dole tlačítko `Zrušit odesílání` – bílé s jemně červeným rámečkem a červeným textem.
- Text zmiňuje hlášení „Odpověď se odesílá, nezavírejte prosím toto okno“ – na screenshotu toto hlášení není, jen spinner.

### Chybový stav (obrázek 3)
- Hlavička `Odeslání odpovědi` + X, karta shrnutí nabídky.
- Seznam `Přílohy a zpráva`: `Zpráva` ✓, `3x odkaz` ✓, `Můj životopis.pdf` ✓, `Průvodní dopis.pdf` `62%` (červeně).
- Červený/ růžový pruh s ikonou „i“ v červeném kruhu: nadpis `Odesílání souboru selhalo`; text `V tuto chvíli firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory. Prosím obnovte nahrání souboru`.
- Dole dvě tlačítka vedle sebe: `Zrušit odesílání` (bílé, červený rámeček/text) a `Obnovit` (teal, bílý text).

### Zrušení odesílání (obrázek 4)
- Samostatný potvrzovací dialog `Zrušit odeslání` + X.
- Text `Opravdu si přejete zrušit odeslání odpovědi ?`
- Dole dvě tlačítka: `Zavřít` (bílé, teal text) a `Zrušit` (červené, bílý text).

### Krok 3 – Odesláno (obrázek 5)
- Dialog `Odeslání odpovědi` + X, nahoře uprostřed světle teal kruh s teal fajfkou.
- Text `Odpověď na tuto nabídku byla odeslána`.
- Karta shrnutí nabídky (`Asistentka administrativy`, `KFC` / `Amrest s.r.o.`, `Veronika Šikovná`).
- Seznam `Přílohy a zpráva`: `Zpráva` ✓, `3x odkaz` ✓, `Moje portfolio.pdf` ✓, `Průvodní dopis.pdf` ✓ (všechny teal fajfky).
- Dole široké teal tlačítko `Zpět na výpis nabídek`.

## Uživatelský průběh (kroky)
1. Uživatel v modulu `Odpověď` klikne na `Odpovědět` → systém otevře dialog `Odeslání odpovědi` s otázkou `Opravdu si přejete odeslat odpověď na tuto nabídku ?`, shrnutím nabídky a seznamem příloh a zprávy → potvrdí tlačítkem `Odeslat` (nebo zavře X).
2. Systém přejde do průběhu odesílání: zobrazí spinner, u hotových položek fajfky, u uploadovaných souborů procenta (`85%`, `62%`) a tlačítko `Zrušit odesílání`.
3. **Větev úspěch:** všechny položky ✓ → stav `Odesláno` (`Odpověď na tuto nabídku byla odeslána`) → tlačítko `Zpět na výpis nabídek` → uživatel odejde na výpis nabídek.
4. **Větev chyba:** nahrání souboru selže → zobrazí se červené hlášení `Odesílání souboru selhalo` + `V tuto chvíli firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory. Prosím obnovte nahrání souboru` → uživatel klikne na `Obnovit` (opakuje nahrání zbývajících souborů) nebo `Zrušit odesílání`.
5. **Větev zrušení:** uživatel klikne na `Zrušit odesílání` → potvrzovací dialog `Zrušit odeslání` s otázkou `Opravdu si přejete zrušit odeslání odpovědi ?` → `Zavřít` = zpět do průběhu/okna, `Zrušit` = zruší odeslání (dle textu se neuloží nic).
6. Zavření X v kterémkoli okamžiku (v kroku 1, chybovém stavu, hotovém stavu) – chování není v textu popsáno.

## Formuláře, pole a tabulky
- Žádná vstupní pole; jen potvrzovací dialogy a seznam položek k odeslání.
- Řádky seznamu `Přílohy a zpráva`: ikona + název (`Zpráva`, `3x odkaz`, název souboru) + stav vpravo (✓ / procento / červené procento).
- Tlačítka: `Odeslat`, `Zrušit odesílání`, `Obnovit`, `Zavřít`, `Zrušit`, `Zpět na výpis nabídek`.
- Karta shrnutí nabídky: pozice, firma, město/firma (teal tečka), kontaktní osoba.

## Pravidla a validace
- Odesílá se najednou zpráva/odkazy i soubory; stavové značky ✓ znamenají dokončenou položku, procenta průběh uploadu.
- Zrušení vyžaduje potvrzení (`Opravdu si přejete zrušit odeslání odpovědi ?`).
- **Text**: „odpověď se nesmí uložit částečně – buď projde celá, nebo se nic neuloží“ (poznámka pro vývoj).
- **Text**: chybové hlášení „Odeslání souborů selhalo… Odpověď nebyla odeslána. Zkuste to prosím později.“ s možností odeslání zopakovat.
- **Screenshot chybového stavu** naopak tvrdí, že firma odpověď již dostala a jen se nedonahrály všechny soubory → uživatel může kliknout na `Obnovit` (donahrání souborů) – rozpor s „odpověď nebyla odeslána“ i s atomicitou.

## Navigace a vazby
- Vstup: modul `Odpověď` (`detail-odpovedi`) → tlačítko `Odpovědět`.
- Otevřené souvisící stránky: `Detail odpovědi`, `Přílohy a zprávy` (`modul-a-modalni-okna-prilohy-a-zpravy`).
- Výstup: `Zpět na výpis nabídek` → výpis nabídek.
- Zrušení → potvrzovací dialog `Zrušit odeslání`.

## Data a entity
- Odesílaná odpověď: zpráva, odkazy (`3x odkaz`), soubory (životopis `Můj životopis.pdf`/`Moje portfolio.pdf`, `Průvodní dopis.pdf`).
- Nabídka: `Asistentka administrativy`, `KFC` / `Amrest s.r.o.`, kontaktní osoba `Veronika Šikovná`.
- Stav odesílání: čeká / probíhá (procento) / hotovo (✓) / chyba; příznak „odpověď doručena firmě, soubory nedonahrány“.

## Obrázky (co na nich skutečně je)
1. **Odeslání odpovědi** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/SItimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/SItimage.png
   - Dialog `Odeslání odpovědi`: otázka `Opravdu si přejete odeslat odpověď na tuto nabídku ?`, karta `Asistentka administrativy` / `KFC` / `Amrest s.r.o.` / `Veronika Šikovná`, seznam `Přílohy a zpráva` (`Zpráva`, `3x odkaz`, `Můj životopis.pdf`, `Průvodní dopis.pdf`), jediné tlačítko `Odeslat`.
   - Potvrzuje text (otázka, shrnutí nabídky, seznam příloh). **Rozchází se:** text uvádí tlačítka `Zrušit odeslání / Odeslat`, na obrázku je jen `Odeslat` (+ X).
2. **Odeslání odpovědi – průběh** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/34rimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/34rimage.png
   - Ztlumený dialog se spinnerem uprostřed, ✓ u `Zpráva` a `3x odkaz`, `85%` u `Můj životopis.pdf`, `62%` u `Průvodní dopis.pdf`, dole `Zrušit odesílání`.
   - Potvrzuje text (kontrolní seznam příloh, tlačítko Zrušit odesílání). **Rozchází se:** chybí text „Odpověď se odesílá, nezavírejte prosím toto okno“.
3. **Odeslání odpovědi – chyba** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/vZUimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/vZUimage.png
   - Červené hlášení `Odesílání souboru selhalo` + `V tuto chvíli firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory. Prosím obnovte nahrání souboru`; tlačítka `Zrušit odesílání` a `Obnovit`; `Průvodní dopis.pdf 62%`.
   - **Rozchází se s textem:** text má hlášení „Odeslání souborů selhalo… Odpověď nebyla odeslána. Zkuste to prosím později.“ a tvrdí, že se nic neuloží; screenshot tvrdí, že firma odpověď už dostala a jen selhalo donahrání souborů.
4. **Zrušit odeslání** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/DZvimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/DZvimage.png
   - Dialog `Zrušit odeslání`: `Opravdu si přejete zrušit odeslání odpovědi ?`, tlačítka `Zavřít` a `Zrušit` (červené).
   - Potvrzuje text (otázka i dvojice tlačítek Zavřít/Zrušit).
5. **Odeslání odpovědi – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/jB5image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/jB5image.png
   - Zelená fajfka v kruhu, text `Odpověď na tuto nabídku byla odeslána`, karta nabídky, přílohy `Zpráva` ✓, `3x odkaz` ✓, `Moje portfolio.pdf` ✓, `Průvodní dopis.pdf` ✓, tlačítko `Zpět na výpis nabídek`.
   - Potvrzuje text (hlášení, seznam příloh). **Rozchází se:** text uvádí tlačítko `Zajít do výpisu nabídek`, screenshot má `Zpět na výpis nabídek`; v předchozích krocích je `Můj životopis.pdf`, zde `Moje portfolio.pdf` (nekonzistentní mockup data); text uvádí „Odpověď na tuto nabídku byla odeslána.“ se seznamem příloh a tlačítkem `Zajít do výpisu nabídek`.

## Rozpory a otevřené otázky
- Krok 1: text `Zrušit odeslání / Odeslat` vs. screenshot pouze `Odeslat`.
- Krok 2: text zmiňuje hlášení „Odpověď se odesílá, nezavírejte prosím toto okno“ – na screenshotu není.
- Chybový stav je zásadně nekonzistentní: text říká „Odpověď nebyla odeslána, zkuste později“ + atomický vývojový požadavek „buď projde celá, nebo se nic neuloží“, screenshot říká „firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory“ + tlačítko `Obnovit`. Která varianta je platné zadání, není jasné.
- Krok 3: text `Zajít do výpisu nabídek` vs. screenshot `Zpět na výpis nabídek`; název souboru `Můj životopis.pdf` vs. `Moje portfolio.pdf`.
- Není popsáno, co se stane po `Zrušit` (návrat do modulu Odpověď s zachovanými daty? smazání?) ani chování X v průběhu odesílání.
- Není popsáno, jaké jsou ostatní chybové stavy (např. selhání celé odpovědi vs. jen souborů) a kolik pokusů `Obnovit` je možných.

## Poznámka pro kroková vizualizace
- `Modul Odpověď → Klik „Odpovědět“ → Dialog Odeslání odpovědi (potvrzení)`.
- `Dialog Odeslání odpovědi → Klik „Odeslat“ → Stav Průběh odesílání (spinner, %, ✓)`.
- `Průběh odesílání → Vše ✓ → Stav Odesláno → Klik „Zpět na výpis nabídek“ → Výpis nabídek`.
- `Průběh odesílání → Chyba uploadu → Chybový stav „Odesílání souboru selhalo“ → Klik „Obnovit“ → Průběh odesílání` (loop).
- `Průběh odesílání / Chybový stav → Klik „Zrušit odesílání“ → Dialog Zrušit odeslání → „Zavřít“ → zpět` / `„Zrušit“ → Zrušeno`.
- `Dialog Odeslání odpovědi → Klik X → Zavření (nedefinováno)`.

## Tooling potřeba v Atrium
- Model vnořených stavů jednoho modalu (potvrzení → progress s per-item stavy ✓/% → success / error → cancel confirmation).
- Podpora progress stavů jednotlivých položek, spinner overlay a chybových bannerů s retry akcí.
- Explicitní zachycení rozporu zadání (atomické odeslání vs. donahrání souborů) jako rozhodovací bod v modelu.
