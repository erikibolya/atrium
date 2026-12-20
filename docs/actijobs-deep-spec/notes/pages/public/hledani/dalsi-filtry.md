# Další filtry

- **ID:** `public/hledani/dalsi-filtry`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/dalsi-filtry
- **Důvěryhodnost:** vysoká – 6 screenshotů pokrývá default, vyplněno i všechny 4 modaly s konkrétními hodnotami; drobné rozdíly v popiscích (Vhodné pro vs. Práce vhodná i pro, textové příklady).

## Shrnutí
Sekce doplňkových filtrů, které zpřesňují výsledky hledání. V defaultu jde o řadu tlačítek „+ Vzdělání“, „+ Smluvní vztah“, „+ Vhodné pro“, „+ Typ inzerenta“; každý filtr se otevírá jako samostatný modální dialog s checkboxy a tlačítkem „Hotovo“. Ve vyplněném stavu se zobrazí vybrané hodnoty jako štítky s možností odebrání.

## Aktéři a oprávnění
- Nepřihlášený i přihlášený uchazeč – veřejný filtr v hledacím modalu.
- Admin/firma – mimo tento filtr.

## Obrazovky a stavy
### 1. Defaultní nevyplněný stav (obr. 1)
- Řádek s ikonou trychtýře a nadpisem „Další filtry“.
- Pod ním 4 přerušovaně orámované chips tlačítka s „+“: „+ Vzdělání“, „+ Smluvní vztah“, „+ Vhodné pro“, „+ Typ inzerenta“.

### 2. Vyplněný stav (obr. 2)
- Sekce se zobrazí rozbaleně se skupinami a štítky (každý štítek s „×“):
  - **Smluvní vztah** – „Dohoda ×“
  - **Vhodné pro** – „Mladistvé uchazeče ×“, „Absolventy VŠ ×“
  - **Vzdělání** – „Výuční list ×“
  - **Typ inzerenta** – „Přímý zaměstnavatel ×“
- Každá skupina je v širokém orámovaném boxu přes celou šířku.

### 3. Dialog Smluvní vztah (obr. 3)
- Dialog „Smluvní vztah“ + „X“; checkboxy: „Pracovní smlouva“, „IČO/Živnostenský list“, „Dohoda“ (zaškrtnuto). Dole tyrkysové „Hotovo“.

### 4. Dialog Práce vhodná i pro (obr. 4)
- Dialog s nadpisem „Práce vhodná i pro“ + „X“; checkboxy: „Penzisté“, „Osoby na mateřské / Rodičovské dovolené“, „Mladistvé uchazeče“ (zaškrtnuto), „Studenti“, „Absolventy SŠ“, „Absolventy VŠ“ (zaškrtnuto), „Neslyšící“, „Nevidomé“, „Mentálně postižené“, „Tělesně postižené“, „Vozíčkáře“. Dole „Hotovo“.

### 5. Dialog Vzdělání (obr. 5)
- Dialog „Vzdělání“ + „X“; checkboxy: „Bez vzdělání“, „Základní“, „Výuční list“ (zaškrtnuto), „Výuční list + maturitní nástavba“, „Středoškolské s maturitou“, „Vyšší odborné studium“, „Bakalářské“, „Vysokoškolské / Univerzitní“, „Doktorandské“. Dole „Hotovo“.

### 6. Dialog Typ inzerenta (obr. 6)
- Dialog „Typ inzerenta“ + „X“; checkboxy: „Přímý zaměstnavatel“, „Personální/pracovní agentura“. Dole „Hotovo“.

## Uživatelský průběh (kroky)
1. V hledacím modalu uživatel vidí sekci „Další filtry“ se 4 chips → klik na chip (např. „+ Smluvní vztah“) → otevře se stejnojmenný dialog s checkboxy.
2. Uživatel zaškrtne jednu nebo více hodnot → klik „Hotovo“ → dialog se zavře a hodnoty se zobrazí jako štítky v rozbalené sekci (skupina „Smluvní vztah“ apod.).
3. Uživatel klikne na „×“ u štítku → hodnota se odebere z filtru.
4. Opakování pro Vzdělání, Vhodné pro (dialog „Práce vhodná i pro“), Typ inzerenta.
5. Klik „X“ v dialogu → zavření bez potvrzení (implicitně).

## Formuláře, pole a tabulky
| Filtr / dialog | Možnosti (checkboxy) |
|---|---|
| Smluvní vztah | Pracovní smlouva; IČO/Živnostenský list; Dohoda |
| Vhodné pro / Práce vhodná i pro | Penzisté; Osoby na mateřské / Rodičovské dovolené; Mladistvé uchazeče; Studenti; Absolventy SŠ; Absolventy VŠ; Neslyšící; Nevidomé; Mentálně postižené; Tělesně postižené; Vozíčkáře |
| Vzdělání | Bez vzdělání; Základní; Výuční list; Výuční list + maturitní nástavba; Středoškolské s maturitou; Vyšší odborné studium; Bakalářské; Vysokoškolské / Univerzitní; Doktorandské |
| Typ inzerenta | Přímý zaměstnavatel; Personální/pracovní agentura |

## Pravidla a validace
- Každý filtr se otevírá jako samostatné okno s výběrem hodnot (multi-select checkboxy).
- Ve vyplněném stavu je u každého filtru vidět zvolená hodnota a možnost ji odebrat křížkem.
- Vybrané hodnoty se zobrazí jako štítky v rámci skupiny filtru.
- Filtr lze zrušit odebráním všech štítků (skupina se pravděpodobně vrátí do default stavu chips – není vyfoceno).

## Navigace a vazby
- Součást hledacího modalu (`public/hledani/default`).
- Související: Hledání – modální okno, Stavy tlačítek v patičce okna.
- Modaly: Smluvní vztah, Práce vhodná i pro, Vzdělání, Typ inzerenta.

## Data a entity
- Filtr smluvní vztah (pracovní smlouva, IČO/živnostenský list, dohoda).
- Filtr vhodné pro (skupiny uchazečů).
- Filtr vzdělání (úrovně vzdělání).
- Filtr typ inzerenta (přímý zaměstnavatel / personální agentura).
- Vybrané hodnoty jako štítky.

## Obrázky (co na nich skutečně je)
1. **Další filtry – default** – `…/2026-11/scaled-1680-/72zimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/72zimage.png – řádek „Další filtry“ + 4 chips „+ Vzdělání“, „+ Smluvní vztah“, „+ Vhodné pro“, „+ Typ inzerenta“. Potvrzuje text.
2. **Další filtry – vyplněno** – `…/2026-11/scaled-1680-/529image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/529image.png – skupiny Smluvní vztah (Dohoda ×), Vhodné pro (Mladistvé uchazeče ×, Absolventy VŠ ×), Vzdělání (Výuční list ×), Typ inzerenta (Přímý zaměstnavatel ×). Potvrzuje text.
3. **Další filtry – smluvní vztah** – `…/2026-11/scaled-1680-/y4Bimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/y4Bimage.png – dialog Smluvní vztah s možnostmi Pracovní smlouva, IČO/Živnostenský list, Dohoda (zaškrtnuto). Text uvádí obecněji „pracovní poměr, dohoda, OSVČ a další“ – přesné labely jsou ze screenshotu.
4. **Další filtry – vhodné pro** – `…/2026-11/scaled-1680-/aysimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/aysimage.png – dialog „Práce vhodná i pro“ se 11 checkboxy (Mladistvé uchazeče a Absolventy VŠ zaškrtnuté). Potvrzuje text (název dialogu se liší od chipu „Vhodné pro“).
5. **Další filtry – vzdělání** – `…/2026-11/scaled-1680-/xMbimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/xMbimage.png – dialog Vzdělání s 9 checkboxy (Výuční list zaškrtnutý). Potvrzuje text.
6. **Další filtry – typ inzerenta** – `…/2026-11/scaled-1680-/Lr5image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Lr5image.png – dialog Typ inzerenta: Přímý zaměstnavatel, Personální/pracovní agentura. Potvrzuje text.

## Rozpory a otevřené otázky
- Název filtru: chip a hodnota „Vhodné pro“ vs. titulek dialogu „Práce vhodná i pro“.
- Text u Smluvního vztahu uvádí „pracovní poměr, dohoda, OSVČ a další“ vs. screenshot labely „Pracovní smlouva“, „IČO/Živnostenský list“, „Dohoda“.
- Ve vyplněném stavu (obr. 2) nejsou vidět žádná zbývající „+“ tlačítka pro přidání dalších hodnot v rámci stejné skupiny (jen štítky s „×“); v default modalu (dec4ad) je „+ Typ inzerenta“ chip i vedle již zobrazených rozbalených skupin? (Na stránce Vyplněné + Uložený agent je „+ Typ inzerenta“ chip vidět pod Vyplněnými skupinami.) Otázka, zda lze přidávat hodnoty do již existující skupiny.
- Není vyfocen stav po odebrání posledního štítku (návrat k chips) ani kombinace více hodnot v jednom filtru (kromě Vhodné pro).
- Nejsou popsány limity počtu voleb ani chování při nezaškrtnuté žádné hodnotě + Hotovo.
- Pořadí/design: v default modalu (default stránka) jsou všechny 4 jako chips; na této stránce je default řádek bez okolního modalu (výřez).

## Poznámka pro krokovou vizualizaci
Uzly: `Hledání – Další filtry (default: 4 chips)` → `Dialog Smluvní vztah` / `Dialog Práce vhodná i pro` / `Dialog Vzdělání` / `Dialog Typ inzerenta` → `Další filtry (vyplněno: štítky)` → `Hledání – přepočet počtu nabídek`.
Hrany: klik na chip → dialog; zaškrtnutí hodnot → „Hotovo“ → štítek ve skupině; „×“ na štítku → odebrání; „X“ → zavření dialogu bez změny.

## Tooling potřeba v Atrium
- Multi-select dialogy se skupinami checkboxů a tlačítkem Hotovo, render štítků po skupinách s odebráním.
- Model filtrů (smluvní vztah, vhodné pro, vzdělání, typ inzerenta) a přepočet výsledků při každé změně.
