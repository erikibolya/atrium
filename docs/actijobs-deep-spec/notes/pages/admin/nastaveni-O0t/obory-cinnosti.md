# Obory činností

- **ID:** `admin/nastaveni-O0t/obory-cinnosti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/obory-cinnosti
- **Důvěryhodnost:** vysoká – 12 screenshotů (výpis, prázdný stav, výběr kategorie, menu možností, celý tok úpravy i smazání) potvrzuje text včetně překlepů v UI; nejasný je jen význam „výběru kategorie“ (viz Rozpory).

## Shrnutí
Číselník **oborů činností** v administraci na cestě `Nastavení → Datové zdroje → (skupina Firmy) → Obory činností`. Stránka umí zobrazit seznam oborů (řádky s názvem a šipkou), přidat položku (otevře dialog výběru kategorie), upravit název oboru (dvoukrokový dialog s potvrzením a výsledkem) a smazat obor (potvrzení s povinným zaškrtnutím + informace o e-mailu firmám). Data jsou řízený číselník, který používá nastavení firem/inzerentů.

## Aktéři a oprávnění
- Přihlášený administrátor (admin) v sekci Nastavení – levé menu má aktivní položku **Nastavení**.
- Může procházet seznam, přidávat položky, přejmenovat obor, mazat obor (s potvrzením).
- Zobrazená role/oprávnění mimo „admin“ nejsou na stránce popsaná (viditelnost podle rolí je otevřený bod jinde v dokumentaci).

## Obrazovky a stavy
Všechny obrazovky sdílí **admin shell** (doloženo obr. 1, 2):
- Topbar bílý: vlevo teal text `Logo napis`, vpravo `Oznámení` a `Odhlášení` (teal).
- Levé menu (svislý seznam, bílé pozadí, teal text): Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, **Učetnictví** (bez diakritiky), Promo kódy, Zprávy, Služby, **Nastavení** (aktivní = plný teal pruh, bílý tučný text).
- Obsah vpravo: šedý/velmi světlý podklad, nahoře breadcrumb `Nastavení · Datové zdroje · Obory činností` (první dvě části teal, aktuální část tmavá tučná), pod ním bílá karta se seznamem, dole mimo kartu vycentrované teal tlačítko `+ Přidat položku` s bílým plusem.
- Bez přepínače země, bez vyhledávání v seznamu (obr. 1).

**1. Výpis – vyplněné položky (obr. 1):**
- Bílá karta s řádky oddělenými světlou linkou; každý řádek: vlevo teal tučný název oboru, vpravo teal šipka `>` (chevron).
- Viditelné položky (abecedně, jen prvních 8, karta je vysoká, zbytek mimo/scroll): Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika.

**2. Prázdný stav (obr. 2):**
- Stejný shell a breadcrumb; prázdná velká bílá karta s vycentrovaným šedým textem `Zatím zde není žádná kategorie firem` (terminologie „kategorie firem“ místo „obor činnosti“).
- Dole `+ Přidat položku`.

**3. Dialog Výběr kategorie (obr. 3, 4):**
- Modální dialog na šedém pozadí, bílý, zaoblený: hlavička `Kategorie` (tučně) + vpravo teal kruhové tlačítko s bílým `X`.
- Pod hlavičkou vyhledávací input s placeholderem `Např. Řidič, Programátor, Hutnictví ...` (s tečkami a mezerou před `...`).
- Scrollovatelný seznam řádků oddělených linkou: vlevo ikona složky (outline), vedle název kategorie; vpravo tenký scrollbar.
- Obr. 3 (první část): Administrativa … Energetika; obr. 4 (posunuto): Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika, Farmacie.
- Patička (šedý pruh): vycentrované teal tlačítko `Hotovo`.

**4. Menu Možnosti oboru (obr. 5):**
- Bílý modální panel `Obor činnosti` (tučný název) + pod ním šedý malý podtitul `Doprava`, vpravo teal kruhové `X`.
- Dvě řádky oddělené linkou s ikonou vlevo: tužka `Upravit`, koš `Smazat`.

**5. Úprava názvu – formulář (obr. 6, 7):**
- Dialog `Úprava názvu oboru činnosti` + `X`.
- Pole `Aktuální název` (tučný label) s inputem obsahujícím `Doprava` (read-only/vizuálně šedavé).
- Pole `Nový název *` (tučný label, teal hvězdička = povinné), prázdný input (obr. 6) / vyplněno `Doprava a logistika` (obr. 7).
- Patička: bílý outline button `Zrušit` (teal text) + teal button `Pokračovat` (bílý text).

**6. Úprava názvu – potvrzení (obr. 8):**
- Dialog `Úprava názvu oboru činnosti` + `X`; text `Opravdu si přejete upravit název u tohoto oboru činnosti ?` (mezera před `?`), tučně `Doprava`, fialové dvojité chevrony dolů, tučně `Doprava a logistika`.
- Patička: `Zpět` (outline) + `Upravit` (teal).

**7. Úprava názvu – hotovo (obr. 9):**
- Dialog s titulkem `Uprava názvu profilu` (bez diakritiky, „profilu“ místo „oboru činnosti“) + `X`.
- Světle tyrkysový kruh s teal fajfkou; text `Název tohoto oboru činnosti byl úspěšně upraven`; `Doprava` → chevrony → `Doprava a logistika`; dole jediné teal tlačítko `Ok`.

**8. Smazání – nepotvrzeno (obr. 10):**
- Dialog `Smazat obor činnosti` + `X`; text `Opravdu si přejete smazat tutento obor činnosti ?` (překlep „tutento“, mezera před `?`), tučně `Doprava`.
- Červenorůžový varovný text: `Firmám, které byly přiřazeny pod tuto kategorii zaroveń se smazaním bude zaslán informační email, aby si změnili obor činnosti` (překlep „zaroveń“, chybí čárka za „kategorii“).
- Oddělený řádek: nezaškrtnutý čtvereček s oranžovým rámečkem + oranžový label `Chci smazat obor činnosti`; vpravo oranžový výstražný trojúhelník s vykřičníkem.
- Patička: `Zrušit` (outline) + světle růžové/červené tlačítko `Smazat` (bílý text) – vizuálně aktivní i bez zaškrtnutí.

**9. Smazání – potvrzeno (obr. 11):**
- Stejný dialog; checkbox je zaškrtnutý (teal fajfka v rámečku), label tmavý, oranžový trojúhelník zmizel; `Smazat` tlačítko stejné růžové.

**10. Smazání – hotovo (obr. 12):**
- Dialog `Smazat obor činnosti` + `X`; tyrkysový kruh s fajfkou; `Tento obor činnosti byl úspěšně smazán`; tučně `Doprava`; dole teal `Ok`.

## Uživatelský průběh (kroky)
1. Admin otevře `Nastavení → Datové zdroje → Obory činností` (karta v rozcestníku Datové zdroje) → zobrazí se Výpis oborů s breadcrumbem a tlačítkem `+ Přidat položku` (obr. 1); při prázdném číselníku hláška `Zatím zde není žádná kategorie firem` (obr. 2).
2. Klik na `+ Přidat položku` → otevře se dialog `Kategorie` s vyhledáváním a seznamem kategorií s ikonou složky (obr. 3/4). (Přesný vztah k „přidání oboru“ viz Rozpory – dialog ukazuje kategorie/ profese.)
3. V dialogu `Kategorie`: zadání textu do vyhledávání filtruje seznam (placeholder `Např. Řidič, Programátor, Hutnictví ...`), scroll posouvá seznam; klik `Hotovo` nebo `X` dialog zavře (výsledek přidání není na screenshotu doložen).
4. Ve výpisu klik na řádek oboru → otevře se menu `Obor činnosti` s podtitulem názvu a akcemi `Upravit` / `Smazat` (obr. 5).
5. `Upravit` → dialog `Úprava názvu oboru činnosti`: `Aktuální název` předvyplněný, `Nový název *` povinný. Prázdné `Nový název` nelze potvrdit (validace povinného pole; obr. 6). Po vyplnění (např. `Doprava a logistika`, obr. 7) klik `Pokračovat` → potvrzovací dialog `Opravdu si přejete upravit název u tohoto oboru činnosti ?` s původním a novým názvem a tlačítky `Zpět` / `Upravit` (obr. 8). `Zpět` → návrat k formuláři; `Upravit` → výsledek `Název tohoto oboru činnosti byl úspěšně upraven` s tlačítkem `Ok` (titulek `Uprava názvu profilu`, obr. 9). `Zrušit`/`X` → zavření bez změny.
6. `Smazat` → dialog `Smazat obor činnosti` s varováním o e-mailu firmám, checkboxem `Chci smazat obor činnosti` a tlačítky `Zrušit` / `Smazat` (obr. 10 nezaškrtnuto, obr. 11 zaškrtnuto). Zaškrtnutím checkboxu zmizí oranžový výstražný trojúhelník. Potvrzení `Smazat` → výsledek `Tento obor činnosti byl úspěšně smazán` + `Ok` (obr. 12); `Zrušit`/`X` → zavření bez smazání.
7. (Dle textu pravidel) Po smazání se firmám přiřazeným pod mazanou kategorii odešle informační e-mail, aby si změnily obor činnosti.

## Formuláře, pole a tabulky
- **Výpis:** řádky `název` + šipka `>`; žádný checkbox/akce v řádku (akce až v menu po kliknutí); dole `+ Přidat položku`.
- **Dialog Kategorie:** vyhledávací input (placeholder `Např. Řidič, Programátor, Hutnictví ...`), scrollovatelný seznam s ikonou složky, tlačítko `Hotovo`, zavírací `X`.
- **Menu Obor činnosti:** podtitul = název oboru, akce `Upravit`, `Smazat`.
- **Úprava – formulář:** `Aktuální název` (předvyplněný, nelze měnit), `Nový název *` (povinný text), tlačítka `Zrušit`, `Pokračovat`.
- **Úprava – potvrzení:** text s otázkou, `původní název`, dvojitý chevron, `nový název`, tlačítka `Zpět`, `Upravit`.
- **Smazání – potvrzení:** text s otázkou, název oboru, červené varování o e-mailu, checkbox `Chci smazat obor činnosti` (povinné pro potvrzení), výstražný trojúhelník při nezaškrtnutí, tlačítka `Zrušit`, `Smazat`.
- **Výsledkové dialogy:** ikona fajfky, text výsledku, původní (+ nový) název, tlačítko `Ok`.

## Pravidla a validace
- Seznam oborů se zobrazuje bez přepínače země (na rozdíl od např. Právních forem).
- Nový název je povinný (`*`) a změna se potvrzuje potvrzovacím dialogem (dvoufázový tok formulář → potvrzení → výsledek).
- Smazání vyžaduje zaškrtnutí pole `Chci smazat obor činnosti`; checkbox je doprovázen oranžovým varováním, dokud není zaškrtnutý. Poznámka dokumentace: tlačítko `Smazat` je aktivní (vizuálně stejné růžové) i bez zaškrtnutí – tedy nejde o disabled stav.
- Firmám přiřazeným pod mazanou kategorii se posílá informační e-mail, aby si změnily obor činnosti.
- Pořadí položek je abecední (Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika, dále Farmacie…).
- Známé textové vady v UI (potvrzeno screenshoty): placeholder dialogu Kategorie obsahuje profese (`Řidič, Programátor, Hutnictví`), prázdný stav používá „kategorie firem“, potvrzení smazání obsahuje `tutento` a `zaroveń` a chybí čárka za „kategorii“, před otazníky je mezera, titulek výsledku úpravy je `Uprava názvu profilu`. Levé menu má `Učetnictví` bez diakritiky a položku `Promo kódy`.

## Navigace a vazby
- Vstup: rozcestník `Nastavení → Datové zdroje` → karta `Obory činností` (`admin/navigace-adminu/rozcestnik-datove-zdroje`).
- Breadcrumb `Nastavení · Datové zdroje · Obory činností` (umožňuje návrat).
- Levá navigace: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, Nastavení (aktivní).
- Související stránky: `Navigace adminu – Rozcestník Datové zdroje`, `Nastavení – Firmy`, `Nastavení – Právní formy`, `Nastavení – Datové zdroje`.
- Topbar: `Oznámení`, `Odhlášení`.

## Data a entity
- **Obor činnosti** (číselník): název; vazba na firmy (firmy přiřazené pod kategorii/obor – při smazání dostanou e-mail).
- **Kategorie** (dialog výběru): název, ikona složky, pořadí; použitá pro přidání položky (viz rozpory – jde o kategorie/profese, ne obory?).
- **Firma / inzerent**: přiřazený obor činnosti (měněn po informačním e-mailu).
- **E-mailová notifikace**: informační e-mail firmám při smazání oboru.

## Obrázky (co na nich skutečně je)
1. **Obory činností – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-obory-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-vypis.png – admin shell s aktivním Nastavení, breadcrumb `Nastavení · Datové zdroje · Obory činností`, bílá karta s 8 řádky (Administrativa … Energetika) s teal šipkou `>` vpravo, dole teal `+ Přidat položku`. Potvrzuje text, navíc ukazuje přesný layout a levé menu včetně `Zprávy` a `Služby`.
2. **Obory činností – prázdný stav** – `…/inzr-obory-vypis-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-vypis-default.png – stejný shell, prázdná karta s šedým textem `Zatím zde není žádná kategorie firem`, dole `+ Přidat položku`. Potvrzuje text.
3. **Výběr kategorie – první část** – `…/inzr-obory-kategorie-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-kategorie-01.png – modal `Kategorie` + teal `X`, vyhledávací input s placeholderem `Např. Řidič, Programátor, Hutnictví ...`, seznam s ikonou složky (Administrativa … Energetika), scrollbar, patička s teal `Hotovo`. Potvrzuje text.
4. **Výběr kategorie – posunutý seznam** – `…/inzr-obory-kategorie-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-kategorie-02.png – tentýž modal posunutý: Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika, Farmacie. Potvrzuje text (řazení + scroll).
5. **Obor činnosti – Možnosti** – `…/inzr-obory-menu.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-menu.png – panel `Obor činnosti` s podtitulem `Doprava`, teal `X`, akce s ikonami `Upravit` (tužka) a `Smazat` (koš). Potvrzuje text.
6. **Úprava názvu – prázdný nový název** – `…/inzr-obory-uprava-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-uprava-01.png – dialog `Úprava názvu oboru činnosti`, `Aktuální název` = `Doprava`, `Nový název *` prázdný, dole `Zrušit` a `Pokračovat`. Potvrzuje text.
7. **Úprava názvu – vyplněný nový název** – `…/inzr-obory-uprava-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-uprava-02.png – stejný dialog s `Nový název` = `Doprava a logistika`. Potvrzuje text.
8. **Úprava názvu – potvrzení** – `…/inzr-obory-uprava-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-uprava-03.png – dialog s textem `Opravdu si přejete upravit název u tohoto oboru činnosti ?`, `Doprava`, fialové dvojité chevrony, `Doprava a logistika`, tlačítka `Zpět` a `Upravit`. Potvrzuje text (mezera před `?`).
9. **Úprava názvu – hotovo** – `…/inzr-obory-uprava-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-uprava-04.png – dialog s titulkem `Uprava názvu profilu` (chyba), tyrkysovou fajfkou, textem `Název tohoto oboru činnosti byl úspěšně upraven`, `Doprava` → `Doprava a logistika`, teal `Ok`. Potvrzuje text včetně překlepu v titulku.
10. **Smazat obor činnosti – nepotvrzeno** – `…/inzr-obory-smazat-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-smazat-01.png – dialog `Smazat obor činnosti`, text `Opravdu si přejete smazat tutento obor činnosti ?`, `Doprava`, červené varování o e-mailu (`zaroveń`), nezaškrtnutý oranžový checkbox `Chci smazat obor činnosti`, oranžový výstražný trojúhelník, tlačítka `Zrušit` a růžové `Smazat`. Potvrzuje text včetně překlepů; `Smazat` není vizuálně disabled.
11. **Smazat obor činnosti – potvrzeno** – `…/inzr-obory-smazat-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-smazat-02.png – tentýž dialog se zaškrtnutým checkboxem (teal fajfka, tmavý label, bez oranžového trojúhelníku). Potvrzuje text.
12. **Smazat obor činnosti – hotovo** – `…/inzr-obory-smazat-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-obory-smazat-03.png – dialog `Smazat obor činnosti` s tyrkysovou fajfkou, `Tento obor činnosti byl úspěšně smazán`, `Doprava`, teal `Ok`. Potvrzuje text.

## Rozpory a otevřené otázky
- **Nejasný význam dialogu `Kategorie`:** text ho popisuje jako „Výběr kategorie“ otevíraný (pravděpodobně) z `+ Přidat položku`, ale obsahuje profese v placeholderu (`Řidič, Programátor, Hutnictví`) a seznam připomíná kategorie/profese, ne obory činností. Jak přesně výběr kategorie vytvoří nový obor činnosti (a co se stane po `Hotovo`) není na screenshotu doloženo – chybí výsledkový stav přidání.
- **Terminologie:** prázdný stav říká `kategorie firem`, jinde `obor činnosti`/`kategorie`; titulek výsledku úpravy `Uprava názvu profilu` (bez diakritiky, „profilu“).
- **Překlepy v UI:** `tutento`, `zaroveń`, chybějící čárka za „kategorii“, mezera před `?` (`…činnosti ?`), `Učetnictví` v levém menu.
- **Aktivní tlačítko `Smazat` bez zaškrtnutí:** dokumentace tvrdí, že tlačítko je aktivní i bez zaškrtnutí; screenshoty ukazují stejnou růžovou barvu v obou stavech, ale není doloženo, zda klik skutečně smaže, nebo jen zobrazí chybu.
- **Chybí:** chybový stav validace prázdného `Nový název`, ošetření duplicitního názvu, výsledek přidání položky, vyhledávání výsledky v dialogu Kategorie, stránkování dlouhého seznamu (jen scroll).
- **Menší rozpor v obsahu menu:** starší screenshoty jiných admin stránek neuvádějí `Zprávy`/`Služby`; zde (a v `Levé menu – finální podoba`) menu obsahuje Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, Nastavení.

## Poznámka pro kroková vizualizace
- `Rozcestník Datové zdroje` → klik karta `Obory činností` → `Obory činností – Výpis` (seznam / prázdný stav).
- `Obory činnosti – Výpis` → klik `+ Přidat položku` → `Dialog Kategorie (vyhledávání, seznam, Hotovo)` → (nedoloženo) přidání oboru do výpisu.
- `Obory činnosti – Výpis` → klik řádek `Doprava` → `Menu Obor činnosti (Upravit / Smazat)`.
- `Menu Obor činnosti` → `Upravit` → `Dialog Úprava názvu – formulář (Aktuální název, Nový název *)` → `Pokračovat` → `Dialog potvrzení úpravy (Zpět / Upravit)` → `Upravit` → `Výsledek úpravy (Ok)` → zpět na výpis s novým názvem; `Zpět` → zpět na formulář; `Zrušit`/`X` → zavřeno.
- `Menu Obor činnosti` → `Smazat` → `Dialog Smazat obor činnosti (varování e-mail firmám, checkbox Chci smazat obor činnosti)` → zaškrtnutí (zmizí výstražný trojúhelník) → `Smazat` → `Výsledek smazán (Ok)` → výpis bez oboru (+ odeslán e-mail firmám); `Zrušit`/`X` → zavřeno.
- Hrana napříč: `Smazání oboru` → `E-mail firmám s přiřazeným oborem`.

## Tooling potřeba v Atrium
- Admin shell (topbar + levé menu s aktivní položkou) a breadcrumb komponenta (teal odkazy + tučný aktuální díl).
- Seznamový číselník: karta s řádky (label + chevron), prázdný stav s hláškou, spodní CTA tlačítko.
- Modální dialogy: jednoduchá hlavička (`titulek` + kruhové `X`), scrollovatelný seznam s ikonou složky a vyhledávacím inputem, dvoufázový potvrzovací tok (formulář → souhrn změny staré → nové → výsledek s fajfkou), destruktivní dialog s checkboxem povinného potvrzení a varovným trojúhelníkem, barevné varianty tlačítek (teal primary, outline, růžová destructive).
- Evidence známých textových chyb UI (pro věrné zobrazení buď přesně, nebo s označením „known issue“).
- Vazba na e-mailovou notifikaci při smazání (model vedlejšího efektu).
