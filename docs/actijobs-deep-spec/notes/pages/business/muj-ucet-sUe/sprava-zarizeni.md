# Správa zařízení

- **ID:** `business/muj-ucet-sUe/sprava-zarizeni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zarizeni
- **Důvěryhodnost:** vysoká – text přesně odpovídá pěti screenshotům (2026-12), drobný rozdíl je jen v citaci hlášky „s tohoto“ vs. „z tohoto zařízení“.

## Shrnutí
Seznam zařízení/prohlížečů, na kterých je firemní účet přihlášen, s možností odhlásit jedno konkrétní zařízení nebo všechna zařízení najednou. Otevírá se v Můj účet → Nastavení účtu → Správa zařízení. Slouží k bezpečnostní správě aktivních sessions účtu.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – vidí všechna svá přihlášená zařízení, aktuální zařízení je označené štítkem „Toto zařízení“ (nelze ho odhlásit tlačítkem v řádku, má jen štítek); ostatní zařízení může odhlásit jednotlivě nebo všechny najednou.
- **Nepřihlášený** – stránka není veřejná (leží v Můj účet / Nastavení účtu).

## Obrazovky a stavy
### 1. Seznam zařízení – Business
Dokázáno obrázkem 1 (`nast-zarizeni-business.png`).
- Hlavička: logo „ActiJobs Business“ vlevo, vpravo user pill „frantisek.novak“ + hamburger.
- Breadcrumb: `ActiJobs - Můj účet - Nastavení účtu - Správa zařízení`.
- Bílá karta se seznamem zařízení (řádky oddělené linkou). Každý řádek: tučně název typu zařízení + prohlížeč + verze, pod ním šedě lokalita:
  - `Windows PC/Chrome 5.12.3` / `Praha, Česká Republika` – vpravo purpurový/magenta badge „Toto zařízení“ (bez tlačítka odhlášení).
  - `IOS 17.1 Iphone/Chrome 5.12.3` / `Praha, Česká Republika` – vpravo malé bílé čtvercové tlačítko s teal ikonou napájení (power) = odhlásit zařízení.
  - `Windows PC/Chrome 5.12.3` / `Praha, Česká Republika` – vpravo stejné tlačítko s power ikonou.
- Dole v kartě centrované bílé tlačítko s power ikonou „Odhlásit všechny“.
- Patička: „Pro firmy“ (aktivní teal), Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Kontakt; ikony Facebook, Instagram; „Copyright © 2015 ActiUnit s.r.o.“.

### 2. Odhlášení jednoho zařízení – potvrzení
Dokázáno obrázkem 2 (`nast-odhlaseni-01.png`).
- Modální okno na šedém pozadí s názvem „Odhlášení ze zařízení“, vpravo nahoře teal kruhové X pro zavření.
- Text: „Opravdu si přejete odhlásit se z tohoto zařízení ?“ a pod ním tučně název zařízení `Windows PC/Chrome 5.12.3`.
- Dole dvě tlačítka vedle sebe: „Zrušit“ (bílé s obrysem, teal text) a „Odhlásit“ (teal vyplněné, bílý text).

### 3. Odhlášení jednoho zařízení – výsledek
Dokázáno obrázkem 3 (`nast-odhlaseni-04.png`).
- Modální okno „Odhlášení ze zařízení“ s X.
- Uprostřed světlý kruh s teal fajfkou, text „Byl jste odhlášen s tohoto zařízení“ a pod ním tučně `Windows PC/Chrome 5.12.3`.
- Dole jedno široké teal tlačítko „Ok“.

### 4. Odhlášení všech zařízení – potvrzení
Dokázáno obrázkem 4 (`nast-odhlaseni-02.png`).
- Modální okno „Odhlášení ze všech zařízení“ s X.
- Text „Opravdu si přejete odhlásit se ze všech zařízení ?“ (bez názvu zařízení).
- Tlačítka „Zrušit“ a „Odhlásit“ (stejný styl jako u jednoho zařízení).

### 5. Odhlášení všech zařízení – výsledek
Dokázáno obrázkem 5 (`nast-odhlaseni-03.png`).
- Modální okno „Odhlášení ze všech zařízení“ s X, fajfka v kruhu, text „Byl jste odhlášen ze všech vašich zařízení“, dole teal tlačítko „Ok“.

## Uživatelský průběh (kroky)
1. Můj účet → Nastavení účtu → klik „Správa zařízení“ → seznam zařízení; aktuální zařízení má štítek „Toto zařízení“.
2. Klik na power tlačítko u konkrétního zařízení → modální okno „Odhlášení ze zařízení“ s textem „Opravdu si přejete odhlásit se z tohoto zařízení ?“ a názvem zařízení.
   - „Zrušit“ → modal se zavře, nic se nezmění.
   - „Odhlásit“ → systém odhlásí toto zařízení → potvrzovací okno „Byl jste odhlášen s tohoto zařízení“ + název zařízení → „Ok“ → zavřít.
3. Klik na „Odhlásit všechny“ → modální okno „Odhlášení ze všech zařízení“ s textem „Opravdu si přejete odhlásit se ze všech zařízení ?“.
   - „Zrušit“ → návrat bez akce.
   - „Odhlásit“ → systém odhlásí všechna zařízení → potvrzovací okno „Byl jste odhlášen ze všech vašich zařízení“ → „Ok“.
4. Zavření modalu křížkem X → návrat na seznam/předchozí stav.

## Formuláře, pole a tabulky
- Seznam zařízení (tabulka/karta): sloupce/atributy = název zařízení + prohlížeč + verze (např. „Windows PC/Chrome 5.12.3“, „IOS 17.1 Iphone/Chrome 5.12.3“), lokalita („Praha, Česká Republika“), příznak aktuálního zařízení („Toto zařízení“), akce = odhlásit (power ikona) / bez akce pro aktuální zařízení.
- Tlačítko celého seznamu: „Odhlásit všechny“.
- Modaly: potvrzovací (Zrušit / Odhlásit) a výsledkový (Ok), oba s X zavřením.

## Pravidla a validace
- Aktuální zařízení je rozpoznáno a označeno štítkem „Toto zařízení“; v řádku nemá tlačítko odhlášení.
- Odhlášení jednoho zařízení odhlásí session daného zařízení (název zařízení se v potvrzení i výsledku zobrazuje).
- Odhlášení všech odhlásí všechna zařízení uživatele.
- Každá destruktivní akce (odhlášení) vyžaduje potvrzení „Opravdu si přejete…“ s volbou Zrušit/Odhlásit a následně potvrzovací hlášku.
- Není popsáno, zda lze odhlásit i „Toto zařízení“ přes „Odhlásit všechny“ (screenshot tlačítko obsahuje i aktuální zařízení v seznamu).

## Navigace a vazby
- Do: Můj účet → Nastavení účtu → Správa zařízení.
- Související: Správa zasílaných e-mailů, Nastavení účtu.
- Modaly potvrzení/výsledku zůstávají nad stránkou.

## Data a entity
Zařízení/session: název zařízení (OS + typ + prohlížeč + verze), lokalita (město, stát), příznak aktuálního zařízení; uživatel/účet; operace odhlášení jednoho/všech zařízení.

## Obrázky (co na nich skutečně je)
1. **Správa zařízení – Business** – `.../2026-12/nast-zarizeni-business.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-zarizeni-business.png – seznam 3 zařízení, „Toto zařízení“, power tlačítka, „Odhlásit všechny“. Potvrzuje text.
2. **Odhlášení ze zařízení – potvrzení** – `.../2026-12/nast-odhlaseni-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-01.png – modal „Odhlášení ze zařízení“, otázka, název `Windows PC/Chrome 5.12.3`, Zrušit / Odhlásit. Potvrzuje text.
3. **Odhlášení ze zařízení – výsledek** – `.../2026-12/nast-odhlaseni-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-04.png – fajfka, „Byl jste odhlášen s tohoto zařízení“, `Windows PC/Chrome 5.12.3`, Ok. Text stránky cituje „Byl jste odhlášen z tohoto zařízení.“ – drobný rozpor „s“ vs „z“.
4. **Odhlášení ze všech zařízení – potvrzení** – `.../2026-12/nast-odhlaseni-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-02.png – modal „Odhlášení ze všech zařízení“, otázka, Zrušit/Odhlásit. Potvrzuje text.
5. **Odhlášení ze všech zařízení – výsledek** – `.../2026-12/nast-odhlaseni-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-03.png – fajfka, „Byl jste odhlášen ze všech vašich zařízení“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text: „Byl jste odhlášen **z** tohoto zařízení.“ vs. screenshot: „Byl jste odhlášen **s** tohoto zařízení“ (gramatická chyba v UI).
- Není popsáno, odkud se berou data o zařízení (User-Agent parsing OS/prohlížeč/verze) a lokalita (IP geolokace) a jak často se aktualizují.
- Není popsáno, zda „Odhlásit všechny“ odhlásí i aktuální zařízení (tedy odhlásí uživatele i z právě používaného prohlížeče) a co se stane uživateli po odhlášení aktuálního zařízení.
- Chybí popis limitů (max. počet zobrazených zařízení, stránkování) a řazení seznamu.

## Poznámka pro krokovou vizualizaci
Uzly: `Můj účet → Nastavení účtu → Správa zařízení (seznam)`; akce `Power ikona u cizího zařízení` → `Modal Odhlášení ze zařízení (potvrzení, název zařízení)` → `Zrušit → zpět` / `Odhlásit → Modal výsledek „Byl jste odhlášen s tohoto zařízení“ → Ok`; akce `Odhlásit všechny` → `Modal Odhlášení ze všech zařízení` → `Zrušit / Odhlásit → Modal výsledek „Byl jste odhlášen ze všech vašich zařízení“ → Ok`. Aktuální zařízení je slepý uzel (jen štítek „Toto zařízení“).

## Tooling potřeba v Atrium
Model seznamu zařízení (řádky s názvem, lokalitou, příznakem aktuálního zařízení), destruktivní potvrzení s názvem položky a výsledkový modal; možnost označit akci jako „není dostupná pro aktuální zařízení“.
