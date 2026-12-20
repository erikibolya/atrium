# Detail - Full modální okno

- **ID:** `business/odpovedi-8NE/detail-full-modalni-okno`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-full-modalni-okno
- **Důvěryhodnost:** střední (6 screenshotů věrně ukazuje všech pět stavů a modál dalších odpovědí; text je stručný a v popisu tlačítek se částečně rozchází s obrázky)

## Shrnutí
Fullscreen modální okno `Odpověď` s detailem odpovědi uchazeče, které se otevírá kliknutím na odpověď ve výpisu. Zobrazuje kontakt na uchazeče, datum odpovědi, stav (a historii stavů), přílohy, zprávu, nabídku a tlačítka pro zpracování; v patičce lze přepínat na předchozí/další odpověď. Stavově se mění dostupné akce (Zpracovat → volby dalšího stavu; Vybraný → Nastoupil / Nenastoupil; Zamítnutý → jen čtení).

## Aktéři a oprávnění
- Přihlášený Business uživatel (full modální okno nemá vlastní hlavičku, přichází z výpisu odpovědí pod hlavičkou ActiJobs Business s chipem `frantisek.navak`).
- Vidí osobní údaje uchazeče (telefon, e-mail), přílohy (do data expirace), zprávu, nabídku a může měnit stav podle aktuálního stavu odpovědi.
- Po zamítnutí jsou přílohy nedostupné a další zpracování není možné.

## Obrazovky a stavy
Společná kostra modalu (obr. 1–5):
- Celé okno bílé, nahoře vlevo nadpis `Odpověď`, vpravo teal kruh s bílým X (zavřít).
- Horní šedý pruh: ikona „i“ + `Tento uchazeč již odpovídal na vaše nabídky`, vpravo odkaz `Zobrazit` (otevře modál Odpovědi na jiné nabídky).
- Karta uchazeče: jméno `Lenka Malá` tučně; řádky s ikonami:
  - `Telefon` – `+420 789 456 123` + ikona kopírování
  - `Email` – `lenka.mala@seznam.cz` + ikona kopírování
  - `Datum odpovědi` – `Před 21 minutam` (přesně takto, překlep „minutam“)
  - `Stav` – barevné badge (viz varianty)
- Sekce `Přílohy` (ikona): text `Přílohy budou dostupné do 12.06.2025`; řádek `Životopis` s ikonou dokumentu (teal odkaz); řádek s ikonou external link a URL `https://www.google.com/search?gs_ssp=eJzj4tLP1TcwzM0ZL0kxYPRIy05MOrywBAA-Kgavq=kab%C3%A9%C3%A1toq=kab%C3%A9%C3%A...` (dlouhý odkaz na Google vyhledávání).
- Sekce `Zpráva` (ikona obálky): odstavec textu `Už název průvodní dopis vyjadřuje, že jde o průvodce dalších dokumentů, ve kterém informujeme adresáta o svém záměru. Uvádíme v něm seznam dokumentů, případně uvádíme jejich stručný popis. Je to standartní dokument, který posíláme nejen se životopisem v oblasti trhu práce, ale i při komunikaci s ostatními institucemi a úřady. Posílat můžeme potvrzení, oznámení a jiné dokumenty, které by bez bližšího komentáře adresátovi byly na nic. Průvodní dopis je věcný, obsahuje hlavně fakta.`
- Sekce `Nabídka` (ikona dokumentu): `Obchodní zástupce`; řádky s ikonami: pin `Kocourkova 456/16, Jihlava`, info `Častečně vyžaduje cestování` (v modalu překlep „Častečně“), glóbus `Převážně z domova/online`, budova `Pizza Hut`, osoba `Vendelín Pizděč`; vpravo dole badge `PLATINUM` (magenta), šedý badge `zbývá 26 dní`, tlačítko s lupou (náhled nabídky).
- Spodní lišta (fixed footer modalu): vlevo bílé tlačítko `< Předchozí`, uprostřed akce, vpravo bílé `Další >`.

Varianty podle stavu:
1. **Neposouzený / předvybraný / užší výběr** (obr. 1 `ym6image.png`): Stav = tři badge vedle sebe `Neposouzený` (šedý), `Předvybraný` (oranžový), `Užší výběr` (modrý) – vizuálně všechny tři najednou (pravděpodobně dostupné/absolvované stavy). V patičce uprostřed teal tlačítko s ikonou ozubených kol `Zpracovat`.
2. **Vybraný** (obr. 2 `business-093-clean.png`): Stav = jeden růžový badge `Vybraní` (v textu „Vybraný“). V patičce místo Zpracovat dvě tlačítka: `✔ Nastoupil / Byl přijat` (zelený text/ikona) a `✖ Nenastoupil / Nebyl přijat` (červený text/ikona).
3. **Vybraný – nastoupil** (obr. 3 `business-094-clean.png`): Stav = `Vybraní` (růžový) + `✔ Nastoupil / Byl přijat` (zelený badge). V patičce jen `Předchozí` / `Další`.
4. **Vybraný – nenastoupil** (obr. 4 `business-095-clean.png`): Stav = `Vybraní` (růžový) + `✖ Nenastoupil / Nebyl přijat` (červený badge). V patičce jen `Předchozí` / `Další`.
5. **Zamítnutý** (obr. 5 `business-096-clean.png`): Stav = `Zamítnutý` (červený badge). V sekci Přílohy červený text `Přílohy již nejsou dostupné`, řádky `Životopis` a URL jsou šedě přeškrtnuté/neaktivní. V patičce jen `Předchozí` / `Další`.

Modál **Odpovědi na jiné nabídky** (obr. 6 `odpovedi-jine-nabidky-dark-clean.png`, shodně `NN2image.png`):
- Tmavě šedé pozadí, bílá karta; nadpis `Odpovědi na jiné nabídky` + teal kruh X.
- Řádky (oddělené linkou): teal tučný název pozice + šedý podtitul místa vlevo, vpravo šedý zaoblený badge s datem a časem:
  - `Asistentka ředitele` / `Ferencova 156/48, Jihlava` – `25.11.2018 07:40`
  - `Obchodní zástupce` / `Praha, Středočeský kraj` – `25.11.2018 07:40`
  - `Asistentka` / `Z domova / Online` – `25.11.2018 07:40`

## Uživatelský průběh (kroky)
1. Uživatel ve výpisu klikne na odpověď → otevře se full modální okno `Odpověď` s detailem uchazeče.
2. Prohlížení: kopírování telefonu/e-mailu (ikona kopírování), otevření přílohy `Životopis` / externího odkazu, čtení zprávy, náhled nabídky (lupa).
3. Klik `Zobrazit` v pruhu `Tento uchazeč již odpovídal na vaše nabídky` → otevře se modál `Odpovědi na jiné nabídky` (seznam nabídek a datum odpovědi) → X zavře.
4. Přepínání odpovědí: `< Předchozí` / `Další >` v patičce → načte detail předchozího/dalšího uchazeče.
5. Zpracování podle stavu:
   - Stav Neposouzený/Předvybraný/Užší výběr → klik `Zpracovat` → otevře se modál `Zpracování uchazeče` s nabídkou přechodů (Předvybrat / Užší výběr / Zamítnout; pro Užší výběr Vybrat / Zamítnout) → potvrzení s checkboxem nevratnosti → hotovo (viz Modální okna zpracování uchazeče).
   - Stav Vybraný → klik `Nastoupil / Byl přijat` → potvrzovací modál (checkbox nevratnosti) → `Označit` → hotovo `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"`; nebo klik `Nenastoupil / Nebyl přijat` → potvrzovací modál s důvodem (`Vybrali jsme jiného kandidáta` / `Kandidát nabídku nepřijal`) a checkboxem → `Označit` → hotovo.
   - Stav Nastoupil / Nenastoupil / Zamítnutý → žádné akce zpracování, jen Předchozí/Další a zavření X.
6. Zavření X → návrat na výpis odpovědí.

## Formuláře, pole a tabulky
- Detailní karta (read-only): Telefon, Email, Datum odpovědi, Stav (badge), Přílohy (seznam odkazů + expirace), Zpráva (text), Nabídka (pozice, místo, typ práce, firma, kontaktní osoba, typ inzerce, zbývající dny, lupa).
- Akční tlačítka podle stavu: `Zpracovat`; `Nastoupil / Byl přijat`; `Nenastoupil / Nebyl přijat`; `Předchozí`; `Další`; X.
- Modál `Odpovědi na jiné nabídky`: seznam řádků (pozice, místo, datum a čas).

## Pravidla a validace
- Přílohy jsou dostupné jen po omezenou dobu (`Přílohy budou dostupné do 12.06.2025`); po zamítnutí `Přílohy již nejsou dostupné` (odkazy neaktivní/přeškrtnuté).
- Stav určuje dostupné akce: Neposouzený/Předvybraný/Užší výběr → `Zpracovat`; Vybraný → `Nastoupil / Byl přijat` a `Nenastoupil / Nebyl přijat`; Nastoupil/Nenastoupil/Zamítnutý → jen navigace.
- Přechody stavů jsou nevratné (potvrzuje checkbox v navazujících modálech).
- "Tento uchazeč již odpovídal na vaše nabídky" je informační pruh s odkazem `Zobrazit` na další odpovědi uchazeče.

## Navigace a vazby
- Otevírá se z `Výpis` (klik na odpověď).
- `Modální okna zpracování uchazeče` (po `Zpracovat` / `Nastoupil` / `Nenastoupil`).
- `Odpovědi na jiné nabídky` (modál).
- `Náhled nabídky` (lupa).
- `Detail - Stránka` (alternativa pro sdílení odkazu).

## Data a entity
- Uchazeč/odpověď: jméno (`Lenka Malá`), telefon, e-mail, datum odpovědi (relativní „Před 21 minutam“), stav (Neposouzený/Předvybraný/Užší výběr/Vybraní/Zamítnutý + podstav nastoupil/nenastoupil), přílohy (životopis, odkaz, expirace), zpráva, příznak dalších odpovědí.
- Nabídka: pozice (`Obchodní zástupce`), místo (`Kocourkova 456/16, Jihlava`), typ práce (`Častečně vyžaduje cestování`, `Převážně z domova/online`), firma (`Pizza Hut`), kontaktní osoba (`Vendelín Pizděč`), typ inzerce (`PLATINUM`), zbývající dny (`zbývá 26 dní`).
- Jiné odpovědi: pozice, místo, datum a čas.

## Obrázky (co na nich skutečně je)
1. **Detail – neposouzený** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ym6image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ym6image.png
   Modal `Odpověď` s pruhem `Tento uchazeč již odpovídal na vaše nabídky – Zobrazit`, Lenka Malá, tři badge stavů (Neposouzený/Předvybraný/Užší výběr), Přílohy do 12.06.2025 (Životopis + URL), Zpráva, Nabídka Obchodní zástupce / PLATINUM / zbývá 26 dní, patička Předchozí – `Zpracovat` (ozubená kola) – Další. Potvrzuje vzhled detailu a tlačítko Zpracovat. Rozchází se s textem, který tvrdí, že v detailu jsou rovnou tlačítka „Užší výběr / Zamítnout“.
2. **Detail – vybraný** – `…/2026-11/business-093-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-093-clean.png
   Stav `Vybraní` (růžový); patička Předchozí – `Nastoupil / Byl přijat` – `Nenastoupil / Nebyl přijat` – Další. Potvrzuje, že ve stavu Vybraný přibývají akce Nastoupil/Nenastoupil.
3. **Detail – nastoupil** – `…/2026-11/business-094-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-094-clean.png
   Stav `Vybraní` + zelený `Nastoupil / Byl přijat`; patička jen Předchozí / Další. Potvrzuje vyznačení stavu nastoupil.
4. **Detail – nenastoupil** – `…/2026-11/business-095-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-095-clean.png
   Stav `Vybraní` + červený `Nenastoupil / Nebyl přijat`; patička jen Předchozí / Další. Potvrzuje vyznačení stavu nenastoupil.
5. **Detail – zamítnutý** – `…/2026-11/business-096-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-096-clean.png
   Stav `Zamítnutý`; `Přílohy již nejsou dostupné` (červeně), odkazy šedé/přeškrtnuté; patička jen Předchozí / Další. Potvrzuje, že zamítnutý už nemá akce a přílohy nejsou dostupné.
6. **Odpovědi na jiné nabídky** – `…/2026-11/odpovedi-jine-nabidky-dark-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/odpovedi-jine-nabidky-dark-clean.png
   Modál se třemi řádky: Asistentka ředitele / Ferencova 156/48, Jihlava – 25.11.2018 07:40; Obchodní zástupce / Praha, Středočeský kraj – 25.11.2018 07:40; Asistentka / Z domova / Online – 25.11.2018 07:40. Potvrzuje seznam nabídek s datem odpovědi.

## Rozpory a otevřené otázky
- Text tvrdí, že v detailu jsou „tlačítka pro zpracování (Užší výběr / Zamítnout)“; screenshot (obr. 1) má jediné tlačítko `Zpracovat`, které otevírá modál se seznamem možností.
- Text popisuje otevření modálu „Odpovědi na jiné nabídky“ klikem na „odkaz s počtem dalších odpovědí“; screenshot má odkaz `Zobrazit` v pruhu `Tento uchazeč již odpovídal na vaše nabídky` (bez počtu).
- Text uvádí název stavu `Vybraný`; screenshot badge má `Vybraní`.
- Překlepy v UI: `Před 21 minutam`, `Častečně vyžaduje cestování`.
- V obr. 1 jsou najednou zobrazeny tři badge stavů (`Neposouzený`, `Předvybraný`, `Užší výběr`) – není vysvětleno, zda jde o výběr cílového stavu, historii, nebo jen ukázku všech stavů v mockupu.
- U zamítnutého (obr. 5) text zmiňuje „další zpracování už není dostupné“ – screenshot to potvrzuje (žádná tlačítka).

## Poznámka pro krokovou vizualizaci
- `Výpis odpovědí → klik na odpověď → Full modál „Odpověď“`.
- Uvnitř: `Detail uchazeče → kopírovat telefon/e-mail | otevřít přílohu | Zobrazit → modál Odpovědi na jiné nabídky | lupa → Náhled nabídky | Předchozí / Další`.
- `Stav = Neposouzený/Předvybraný/Užší výběr → Zpracovat → Modál Zpracování uchazeče → … → Hotovo`.
- `Stav = Vybraný → [Nastoupil / Byl přijat → potvrzení → Označit → Hotovo] | [Nenastoupil / Nebyl přijat → důvod → Označit → Hotovo]`.
- `Stav = Nastoupil / Nenastoupil / Zamítnutý → jen čtení + Předchozí/Další/X`.

## Tooling potřeba v Atrium
- Fullscreen modal s vrstvenými sekcemi (pruh info, karta uchazeče, přílohy, zpráva, nabídka), copy ikonami, externími odkazy, badge stavy a fixed footer navigací.
- Stavový automat odpovědi řídící viditelnost a typ akcí v patičce.
- Vnořený modál `Odpovědi na jiné nabídky` a validace expirace příloh (šedé/přeškrtnuté odkazy).
- Vazba na modály zpracování a jejich výsledkové stavy.
