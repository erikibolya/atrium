# Profese – Publikace, odpublikace a zámek

- **ID:** `admin/nastaveni-O0t/profese-publikace-odpublikace-a-zamek`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-publikace-odpublikace-a-zamek
- **Důvěryhodnost:** vysoká – 17 screenshotů pokrývá všech 8 operací (profese/kategorie × publikace/odpublikace/zamknout/odemknout), potvrzení, výsledky i přehled 5 stavových kombinací; text sedí včetně známých překlepů.

## Shrnutí
Akce publikace, odpublikace, zamknutí a odemknutí profese nebo kategorie se spouštějí ikonovými tlačítky v hlavičce detailu (oko = publikace, zámek = zamknutí). Každá akce má potvrzovací dialog s volitelným zaškrtnutým polem `Zahrnout v této operaci všechny potomky (176)` a výsledkové okno s informací o zahrnutí potomků. Stránka také definuje pět stavů kombinace publikace a zámku (včetně `Defaultní stav`).

## Aktéři a oprávnění
- Přihlášený admin v detailu profese nebo kategorie (`Nastavení → Datové zdroje → Profese`).
- Může publikovat/odpublikovat a zamykat/odemykat profesi nebo kategorii, volitelně hromadně včetně všech potomků. Oprávnění blíže neurčena. V default stavu jsou tlačítka publikace a zámku disabled (šedivá), úprava zůstává aktivní.

## Obrazovky a stavy
**Potvrzovací dialogy (společná kostra):**
- Bílý modal se zaoblenými rohy, hlavička s názvem operace + X (teal kruh).
- Tělo: dotaz `Opravdu si přejete <operace> tuto profesi / tuto kategorii ?` (mezera před `?`), pod ním tučně název entity (`Dělník ve výrobě` / `Bankovnictví`).
- Řádek s checkboxem: `Zahrnout v této operaci všechny potomky (176)` – vždy zaškrtnutý (teal fajfka), `(176)` růžově/magenta.
- Patička: `Zrušit` (bílé) + akční tlačítko (teal, u zamknutí červené/salmon).

**Konkrétní tituly a tlačítka (obr. 1–16):**
1. `Publikace profese` – dotaz `Opravdu si přejete publikovat tuto profesi ?` / `Dělník ve výrobě` / checkbox / `Zrušit` + `Publikovat` (teal).
2. `Publikace kategorie` – `...publikovat tuto kategorii ?` / `Bankovnictví` / `Zrušit` + `Publikovat`.
3. `Odpublikace profese` – `...odpublikovat tuto profesi ?` / `Dělník ve výrobě` / `Zrušit` + **`Publikovat`** (překlep – místo `Odpublikovat`).
4. `Odpublikace kategorie` – `...odpublikovat tuto kategorii ?` / `Bankovnictví` / `Zrušit` + **`Publikovat`**.
5. `Zamknout profese` – `...zamknout tuto profesi ?` / `Dělník ve výrobě` / `Zrušit` + `Zamknout` (červené/salmon).
6. `Zamknout kategorie` – `...zamknout tuto kategorii ?` / `Bankovnictví` / `Zrušit` + `Zamknout` (červené).
7. `Odemknout profese` – `...odemknout tuto profesi ?` / `Dělník ve výrobě` / `Zrušit` + `Odemknout` (teal).
8. `Odemknout kategorie` – `...odemknout tuto kategorii ?` / `Bankovnictví` / `Zrušit` + `Odemknout` (teal).

**Výsledkové dialogy (společná kostra):**
- Hlavička s názvem operace + X; uprostřed světle teal kruh s teal fajfkou.
- Text `Tato profese / tato kategorie byla úspěšně <publikována|odpublikována|zamknuta|odemknuta>`.
- Tučně název entity.
- Růžovo-fialový řádek `Zároven byly zahrnuty všichni potomci` (překlep `Zároven`).
- Široké teal `Ok`.
- **Odchylky v titulcích výsledků:** `Odemknout profese – hotovo` má titulek `Zamknout profese` (obr. 15); `Odemknout kategorie – hotovo` má titulek `Odemknout profese` (obr. 16).

**Stavový přehled `Stavy publikace a zámku` (obr. 17 `inzr-profese-stavy.png`):**
Pět řádků s pravou částí hlavičky karty (vždy tři tlačítka: oko/přepínač, zámek, tužka):
1. **Defaultní stav** – oko šedé (disabled, vypadá jako dva překryté kruhy / přepínač), zámek šedý odemčený (disabled), tužka plné teal.
2. **Nepublikováno – Odemčeno** – oko s růžovo-červeným rámečkem a růžovo-červeným přepínačem, zámek modrý outline odemčený, tužka teal.
3. **Publikováno – Odemčeno** – oko teal outline s teal přepínačem (zapnuto), zámek modrý outline odemčený, tužka teal.
4. **Nepublikováno – Zamčeno** – oko šedé (disabled, vypadá vypnuto), zámek červený outline se zamčeným zámkem, tužka teal.
5. **Publikováno – Zamčeno** – oko šedé (disabled, přepínač vpravo = zapnuto), zámek červený outline se zamčeným zámkem, tužka teal.
- Legenda (v Originalu): `Defaultní stav – kdy nejsou vyplněné názvy profese nebo kategorie ve všech povinných jazycích a není vybrána kategorie, do které profese nebo kategorie patří.` + čtyři kombinace výše.

## Uživatelský průběh (kroky)
1. V detailu profese/kategorie admin klikne na oko (publikace/odpublikace) nebo zámek (zamknout/odemknout) v hlavičce → otevře se potvrzovací dialog příslušné operace.
2. V dialogu je předzaškrtnuté `Zahrnout v této operaci všechny potomky (176)`; admin může checkbox odškrtnout (chování výsledku bez potomků není vyobrazeno) → klik na akční tlačítko (`Publikovat` / `Odpublikovat` [jen textově, na tlačítku je `Publikovat`] / `Zamknout` / `Odemknout`).
3. Systém zobrazí výsledkové okno s fajfkou, textem o úspěchu, názvem entity a řádkem `Zároven byly zahrnuty všichni potomci` → klik `Ok` → návrat do detailu s aktualizovanými ikonami stavu.
4. `Zrušit` nebo X → zavření dialogu bez akce.
5. Stavový automat (obr. 17): Default (nevyplněné povinné jazyky / chybějící kategorie) → po doplnění `Nepublikováno – Odemčeno`; publikace → `Publikováno – Odemčeno`; zamknutí → `Publikováno – Zamčeno`; odpublikace → `Nepublikováno – Odemčeno`; odemknutí → zpět na odpovídající odemčený stav. V zamčených stavech je oko disabled (zůstává vizuálně zapnuto/vypnuto), zámek je červený se zamčeným zámkem.

## Formuláře, pole a tabulky
- **Checkbox:** `Zahrnout v této operaci všechny potomky (176)` – výchozí zaškrtnuto, číslo v závorce je počet potomků.
- **Tlačítka dialogů:** `Zrušit`, `Publikovat` (i u odpublikace – chyba), `Zamknout` (červené), `Odemknout` (teal), `Ok`.
- **Ikony stavů:** oko/přepínač (publikace), zámek (odemčeno modře / zamčeno červeně), tužka (úprava, vždy teal).
- **Texty:** dotazy `Opravdu si přejete <sloveso> tuto profesi/tuto kategorii ?`; výsledky `Tato profese/tato kategorie byla úspěšně <tvar>`, `Zároven byly zahrnuty všichni potomci`.

## Pravidla a validace
- Volitelné pole `Zahrnout v této operaci všechny potomky` je ve výchozím stavu zaškrtnuté; v závorce je počet potomků (v mockupu 176).
- Zamknutí používá červené tlačítko; odemknutí, publikace i odpublikace tyrkysové (teal).
- Po publikaci, odpublikaci, zamknutí i odemknutí se zobrazí potvrzení s výsledkem a informací o zahrnutí potomků.
- `Defaultní stav` = nejsou vyplněné názvy ve všech povinných jazycích a není vybrána kategorie, do které profese/kategorie patří. V tomto stavu jsou publikace a zámek disabled (oko i zámek šedé).
- Stavy: Nepublikováno – Odemčeno / Publikováno – Odemčeno / Nepublikováno – Zamčeno / Publikováno – Zamčeno. Zamčení zpřístupňuje jen červený zámek; oko je v zamčených stavech disabled (nelze měnit publikaci, dokud se neodemkne).
- Tužka (úprava) zůstává aktivní (teal) ve všech stavech včetně zamčeného (na obr. 17); není popsáno, zda zámek blokuje jen publikaci, nebo i editaci (rozpor k otázce).

## Navigace a vazby
- Vstup: tlačítka v hlavičce detailu profese (`Profese – Detail profese a aliasy`) nebo kategorie (`Profese – Detail kategorie`).
- Související: `Profese`, `Profese – Detail profese a aliasy`, `Profese – Detail kategorie`.
- Po `Ok` návrat do detailu se změněným stavovým tlačítkem.

## Data a entity
- **Profese / kategorie:** název (`Dělník ve výrobě`, `Bankovnictví`), stav publikace (publikováno/nepublikováno), stav zámku (odemčeno/zamčeno), příznak default (neúplné překlady / chybějící kategorie), počet potomků (176).
- **Potomci:** zahrnování do operace (checkbox), výsledná informace o zahrnutí.

## Obrázky (co na nich skutečně je)
1. **Publikace profese – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-publikace-profese-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-publikace-profese-potvrzeni.png – dialog `Publikace profese`, dotaz, `Dělník ve výrobě`, zaškrtnutý checkbox `Zahrnout v této operaci všechny potomky (176)`, `Zrušit`/`Publikovat`. Potvrzuje text.
2. **Publikace kategorie – potvrzení** – `.../2026-12/inzr-profese-publikace-kategorie-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-publikace-kategorie-potvrzeni.png – `Publikace kategorie`, `Bankovnictví`, stejný checkbox a tlačítka. Potvrzuje text.
3. **Publikace profese – hotovo** – `.../2026-12/inzr-profese-publikace-profese-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-publikace-profese-hotovo.png – fajfka, `Tato profese byla úspěšně publikována`, `Dělník ve výrobě`, `Zároven byly zahrnuty všichni potomci`, `Ok`. Potvrzuje text.
4. **Publikace kategorie – hotovo** – `.../2026-12/inzr-profese-publikace-kategorie-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-publikace-kategorie-hotovo.png – `Tato kategorie byla úspěšně publikována`, `Bankovnictví`, `Zároven…`, `Ok`. Potvrzuje text.
5. **Odpublikace profese – potvrzení** – `.../2026-12/inzr-profese-odpublikace-profese-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odpublikace-profese-potvrzeni.png – `Odpublikace profese`, dotaz na odpublikování, `Dělník ve výrobě`, checkbox, `Zrušit` + `Publikovat` (překlep). Potvrzuje text a překlep.
6. **Odpublikace kategorie – potvrzení** – `.../2026-12/inzr-profese-odpublikace-kategorie-potvrzeni-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odpublikace-kategorie-potvrzeni-v2.png – `Odpublikace kategorie`, `Bankovnictví`, checkbox, `Zrušit` + `Publikovat`. Potvrzuje text.
7. **Odpublikace profese – hotovo** – `.../2026-12/inzr-profese-odpublikace-profese-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odpublikace-profese-hotovo.png – `Tato profese byla úspěšně odpublikována`, `Dělník ve výrobě`, `Zároven…`, `Ok`. Potvrzuje text.
8. **Odpublikace kategorie – hotovo** – `.../2026-12/inzr-profese-odpublikace-kategorie-hotovo-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odpublikace-kategorie-hotovo-v2.png – `Tato kategorie byla úspěšně odpublikována`, `Bankovnictví`, `Zároven…`, `Ok`. Potvrzuje text.
9. **Zamknout profesi – potvrzení** – `.../2026-12/inzr-profese-zamknout-profese-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-zamknout-profese-potvrzeni.png – `Zamknout profese`, dotaz, `Dělník ve výrobě`, checkbox, `Zrušit` + červené `Zamknout`. Potvrzuje text.
10. **Zamknout kategorii – potvrzení** – `.../2026-12/inzr-profese-zamknout-kategorie-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-zamknout-kategorie-potvrzeni.png – `Zamknout kategorie`, `Bankovnictví`, checkbox, `Zrušit` + červené `Zamknout`. Potvrzuje text.
11. **Zamknout profesi – hotovo** – `.../2026-12/inzr-profese-zamknout-profese-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-zamknout-profese-hotovo.png – `Tato profese byla úspěšně zamknuta`, `Dělník ve výrobě`, `Zároven…`, `Ok`. Potvrzuje text.
12. **Zamknout kategorii – hotovo** – `.../2026-12/inzr-profese-zamknout-kategorie-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-zamknout-kategorie-hotovo.png – `Tato kategorie byla úspěšně zamknuta`, `Bankovnictví`, `Zároven…`, `Ok`. Potvrzuje text.
13. **Odemknout profesi – potvrzení** – `.../2026-12/inzr-profese-odemknout-profese-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odemknout-profese-potvrzeni.png – `Odemknout profese`, dotaz, `Dělník ve výrobě`, checkbox, `Zrušit` + teal `Odemknout`. Potvrzuje text.
14. **Odemknout kategorii – potvrzení** – `.../2026-12/inzr-profese-odemknout-kategorie-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odemknout-kategorie-potvrzeni.png – `Odemknout kategorie`, `Bankovnictví`, checkbox, `Zrušit` + teal `Odemknout`. Potvrzuje text.
15. **Odemknout profesi – hotovo** – `.../2026-12/inzr-profese-odemknout-profese-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odemknout-profese-hotovo.png – titulek `Zamknout profese` (překlep), `Tato profese byla úspěšně odemknuta`, `Dělník ve výrobě`, `Zároven…`, `Ok`. Potvrzuje text a překlep.
16. **Odemknout kategorii – hotovo** – `.../2026-12/inzr-profese-odemknout-kategorie-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-odemknout-kategorie-hotovo.png – titulek `Odemknout profese` (překlep místo kategorie), `Tato kategorie byla úspěšně odemknuta`, `Bankovnictví`, `Zároven…`, `Ok`. Potvrzuje text a překlep.
17. **Stavy publikace a zámku** – `.../2026-12/inzr-profese-stavy.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-stavy.png – 5 řádků stavů publikace/zámku (oko, zámek, tužka): default (obě šedé), Nepublikováno–Odemčeno (oko červené, zámek modrý otevřený), Publikováno–Odemčeno (oko teal zapnuté, zámek modrý otevřený), Nepublikováno–Zamčeno (oko šedé, zámek červený zavřený), Publikováno–Zamčeno (oko šedé se zapnutým přepínačem, zámek červený zavřený). Potvrzuje text o pěti stavech a barvy tlačítek; ukazuje disabled oko při zamčení.

## Rozpory a otevřené otázky
- **Překlepy potvrzené screenshoty:** `Zároven byly zahrnuty všichni potomci` (má být „Zároveň“); u odpublikace je tlačítko `Publikovat` místo `Odpublikovat`; výsledek odemknutí profese má titulek `Zamknout profese`; výsledek odemknutí kategorie má titulek `Odemknout profese` (místo kategorie).
- Text popisuje varování/akci `Odpublikovat` v potvrzení, ale screenshot má `Publikovat` – text sám překlep přiznává v Poznámkách.
- Chybí chování při odškrtnutí checkboxu `Zahrnout v této operaci všechny potomky` – výsledkový text `Zároven byly zahrnuty všichni potomci` je zobrazen jen se zaškrtnutým polem; text říká, že se vždy zobrazí informace o zahrnutí potomků. Není vyobrazen výsledek bez potomků.
- Počet potomků `(176)` je ve všech mock uplech stejný bez ohledu na entitu (Dělník vs Bankovnictví) – mock data.
- `Defaultní stav`: v obr. 17 je oko šedé a zámek šedý odemčený; není popsáno, zda je default stav vždy „Nepublikováno – Odemčeno“ s disabled akcemi, nebo samostatný pátý stav (legenda ho uvádí jako samostatný řádek).
- V zamčeném stavu zůstává tužka (úprava) aktivní teal – není jasné, zda zámek blokuje jen publikaci, nebo má blokovat i editaci.
- Není vysvětleno, kdo/co zámek chrání (jiný admin? API? import?).
- Není popsáno, zda publikace vyžaduje vyplněné všechny povinné překlady (default stav to naznačuje, ale pravidlo není explicitní).

## Poznámka pro krokovou vizualizaci
- `Detail profese (Dělník ve výrobě)` → klik oko → `Publikace profese – potvrzení` → `Publikovat` → `Publikace profese – hotovo` → `Ok` → `Detail profese (Publikováno – Odemčeno)`.
- `Detail kategorie (Bankovnictví)` → klik oko → `Publikace kategorie – potvrzení` → `Zrušit`/X → zpět; `Publikovat` → `Publikace kategorie – hotovo`.
- `Detail (Publikováno – Odemčeno)` → klik oko → `Odpublikace … – potvrzení` → `Publikovat` (překlep) → `Odpublikace … – hotovo` → `Ok` → `Nepublikováno – Odemčeno`.
- `Detail` → klik zámek → `Zamknout … – potvrzení` → červené `Zamknout` → `Zamknout … – hotovo` → `Ok` → `Zamčeno` (oko disabled, zámek červený).
- `Detail (Zamčeno)` → klik zámek → `Odemknout … – potvrzení` → `Odemknout` → `Odemknout … – hotovo` → `Ok` → `Odemčeno`.
- `Default (nevyplněné překlady / chybějící kategorie)` → disabled oko/zámek; po doplnění → `Nepublikováno – Odemčeno`.
- V potvrzení lze odškrtnout `Zahrnout v této operaci všechny potomky (176)` (větev bez potomků – výsledek nevyobrazen).

## Tooling potřeba v Atrium
- Stavový automat publikace/zámek s pěti vizuálními stavy (oko: disabled/red/teal; zámek: disabled/modrý otevřený/červený zavřený; tužka vždy aktivní).
- Generický potvrzovací + výsledkový modal pro 4 operace × 2 typy entity (profese/kategorie) s dynamickými texty a barvou akčního tlačítka (teal vs červená).
- Checkbox s počtem potomků (default checked) a vazba na výsledkovou informaci.
- Přesné kopie textací včetně známých překlepů (nebo jejich evidence jako mockup vady).
- Model potomků a hromadné operace nad podstromem hierarchie.
