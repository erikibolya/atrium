# Profese – Výběry kategorií a profesí

- **ID:** `admin/nastaveni-O0t/profese-vybery-kategorii-a-profesi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vybery-kategorii-a-profesi
- **Důvěryhodnost:** vysoká – 7 screenshotů pokrývá vícekrokový výběr kategorií i profesí (první úroveň, vnoření, výběr); drobné nejasnosti u významu počtů v závorkách a chybějícího odznaku u profesí.

## Shrnutí
Výběrové dialogy pro přiřazení kategorií a profesí, otevírané z detailu profese nebo kategorie tlačítky `+`. Výběr je vícekrokový: nejdřív kategorie (případně podkategorie), pak profese. U kategorií lze použít `Vybrat celou kategorii`, u profesí se zaškrtávají jednotlivé položky; počet vybraných kategorií se zobrazuje v růžovém odznaku u názvu dialogu.

## Aktéři a oprávnění
- Přihlášený admin v detailu profese/kategorie v `Nastavení → Datové zdroje → Profese`.
- Může vybírat kategorie (včetně celé kategorie) a profese pro přiřazení, vyhledávat, navigovat do vnořených úrovní a potvrdit `Hotovo` nebo se vrátit `Zpět`. Oprávnění blíže neurčena.

## Obrazovky a stavy
**Dialog Kategorie – 1. úroveň (obr. 1 `inzr-profese-vyber-kategorie-01.png`):**
- Hlavička `Kategorie` + X (teal kruh).
- Vyhledávací pole placeholder `Např. Řidič, Programátor, Hutnictví ...`.
- Scrollovatelný seznam kategorií: vlevo ikona složky, název, vpravo chevron `>`: Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika (scrollbar vpravo).
- Patička: jediné široké teal tlačítko `Hotovo` (bez `Zpět`).

**Dialog Kategorie – vnořená kategorie Bankovnictví (obr. 2):**
- Hlavička `Kategorie` + X (bez odznaku).
- První řádek: ikona šipky/„↳“ + tučně `Vybrat celou kategorii`, podtitulek `Bankovnictví`, vpravo checkbox.
- Podkategorie (ikona složky, checkbox vpravo): `Bankéři a bankovní pracovníci`, `Management v bankovnictví`, `Poradci a konzultanti v bankovnictví`; poslední `Specialisté v bankovnictví` má místo checkboxu chevron `>` (vnoření).
- Patička: `Zpět` (bílé, s teal ikonou kruhové šipky) a `Hotovo` (teal).

**Dialog Kategorie – vybraná kategorie (obr. 3):**
- Hlavička `Kategorie` + růžovo-fialový odznak `1` + X.
- 1. úroveň seznamu; u `Bankovnictví` je zaškrtnutý checkbox (teal fajfka) místo chevronu.
- Patička `Hotovo` (bez Zpět).

**Dialog Profese – kategorie (obr. 4 `inzr-profese-vyber-profese-01.png`):**
- Hlavička `Profese` + X; vyhledávání se stejným placeholderem.
- Seznam kategorií se složkou, názvem a šedým počtem v závorce `(75)` u každé: Administrativa (75), Bankovnictví (75), Bezpečnost a ochrana (75), Cestovní ruch (75), Doprava (75), Ekologie a životní prostředí (75), Ekonomika a finance (75), Energetika (75); chevrony vpravo.
- Patička `Hotovo`.

**Dialog Profese – seznam profesí v kategorii Doprava (obr. 5):**
- Hlavička `Profese` + X.
- Řádek `↓ Doprava` (tučně, s ikonou šipky dolů).
- Položky: složka `Dispečeři dopravy (75)` s podtitulem `Dispečer lodní dopravy, Dispečer silni...` a chevronem; osoba `Dozorce stanice (75)` checkbox; osoba `Dozorčí přepravy/depa (75)` s růžovým podtitulem `Depař` a checkboxem; složka `Kurýr/Doručovatel/Rozvozce (75)` s podtitulem `Osobní automobil, Motocykl...` a chevronem; složka `Manažer dopravy (75)` s podtitulem `Letecké, Lodní, Silniční, Železniční ...` a chevronem; osoba `Plánovač v dopravě (75)` checkbox; další řádek `P...` částečně uříznutý dole.
- Patička `Zpět` + `Hotovo`.

**Dialog Profese – vnořená profese Dispečeři dopravy (obr. 6):**
- Hlavička `Profese` + X; řádek `↓ Dispečeři dopravy`.
- Osoby s checkboxy: `Dispečer lodní dopravy (7)`, `Dispečer silniční dopravy (0)`, `Dispečer železniční dopravy (9)`.
- Patička `Zpět` + `Hotovo`.

**Dialog Profese – vybraná profese (obr. 7):**
- Stejná vnořená obrazovka; `Dispečer lodní dopravy (7)` má zaškrtnutý checkbox (teal fajfka); ostatní ne.
- Hlavička `Profese` bez odznaku (na rozdíl od kategorie).

## Uživatelský průběh (kroky)
1. V detailu profese admin klikne na teal `+` u `Zařazení do kategorií` → otevře se dialog `Kategorie` na 1. úrovni (obr. 1).
2. Klik na kategorii `Bankovnictví` (s chevronem) → vnořená obrazovka s `Vybrat celou kategorii` a podkategoriemi (obr. 2).
3. Zaškrtnutím `Vybrat celou kategorii` nebo podkategorie (checkbox) → vybraná kategorie se označí fajfkou v seznamu a v hlavičce přibude růžový odznak `1` (obr. 3); `Hotovo` potvrdí výběr (návrat do detailu – nevyobrazeno).
4. `Zpět` ve vnořené úrovni → návrat na 1. úroveň; `Hotovo` kdykoli → potvrzení a zavření.
5. V detailu kategorie (Potomci) / profese (vazby) klik na `+` u výběru profesí → dialog `Profese` (obr. 4) → klik na kategorii `Doprava` → seznam profesí/podkategorií (obr. 5) → klik na `Dispečeři dopravy` (chevron) → seznam profesí s počty (obr. 6) → zaškrtnutí `Dispečer lodní dopravy (7)` (obr. 7) → `Hotovo`.
6. Vyhledávání: zadání textu do placeholderu `Např. Řidič, Programátor, Hutnictví ...` → filtruje seznam (chování není vyobrazeno).
7. X → zavření dialogu bez potvrzení (pravděpodobně zahodí výběr).

## Formuláře, pole a tabulky
- **Dialog `Kategorie`:** titulek s případným odznakem počtu vybraných kategorií; vyhledávací input; řádky s ikonou složky / šipkou `Vybrat celou kategorii`; checkboxy nebo chevrony; tlačítka `Hotovo`, `Zpět` (jen ve vnořené úrovni).
- **Dialog `Profese`:** titulek; vyhledávací input; řádky s ikonou složky/osoby a počtem v závorce (volitelně podtitulek s příklady / růžový `Depař`); checkbox nebo chevron; tlačítka `Hotovo`, `Zpět` (od 2. úrovně).
- **Placeholder:** `Např. Řidič, Programátor, Hutnictví ...` (společný pro oba dialogy).
- **Ikony:** složka = kategorie, osoba = profese, šipka dolů = aktuální kořen vnoření, „↳“ = Vybrat celou kategorii, teal kruhová šipka u `Zpět`.

## Pravidla a validace
- Výběr je vícekrokový – nejdřív kategorie, případně podkategorie, pak profese.
- U kategorií lze použít `Vybrat celou kategorii`, u profesí se zaškrtávají jednotlivé položky.
- Počet vybraných kategorií se zobrazuje v odznaku u názvu dialogu (ukázka `1`).
- Počty v závorkách udávají počet položek v dané kategorii (v mockupu 75 u všech kategorií i mezilehlých profesí; na nejnižší úrovni u profesí 7 / 0 / 9 – pravděpodobně počet inzerátů nebo potomků, není vysvětleno).
- V dialogu `Kategorie` chybí u 1. úrovně tlačítko `Zpět`, na dalších úrovních je.
- Placeholder `Např. Řidič, Programátor, Hutnictví ...` odpovídá spíš profesím než kategoriím (poznámka zadání).
- V podkladech se objevuje text `Znalost cizých jazyků` (překlep cizích), v exportu dialogu se nezobrazuje.

## Navigace a vazby
- Vstup: detail profese (`Profese – Detail profese a aliasy`) nebo detail kategorie (`Profese – Detail kategorie`) tlačítky `+` (Zařazení do kategorií, Specifické/Skryté vazby, Potomci).
- Dialog `Kategorie` → po `Hotovo` aktualizace sekce Zařazení do kategorií v detailu.
- Dialog `Profese` → po `Hotovo` aktualizace vazeb / potomků v detailu.
- Související: `Profese`, `Profese – Detail profese a aliasy`, `Profese – Detail kategorie`.

## Data a entity
- **Kategorie (1. úroveň):** Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika – každá s počtem (75) v dialogu Profese.
- **Podkategorie Bankovnictví:** Bankéři a bankovní pracovníci, Management v bankovnictví, Poradci a konzultanti v bankovnictví, Specialisté v bankovnictví.
- **Kategorie Doprava (dialog Profese):** Dispečeři dopravy, Dozorce stanice, Dozorčí přepravy/depa (podtitulek `Depař`), Kurýr/Doručovatel/Rozvozce, Manažer dopravy, Plánovač v dopravě + další.
- **Profese v Dispečeři dopravy:** Dispečer lodní dopravy (7), Dispečer silniční dopravy (0), Dispečer železniční dopravy (9).
- **Výběr:** příznak vybráno u kategorie/profese, počet vybraných kategorií (badge).

## Obrázky (co na nich skutečně je)
1. **Výběr kategorie – seznam** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-vyber-kategorie-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-kategorie-01.png – modal `Kategorie` se search placeholderem, 8 kategoriemi se složkou a chevronem, scrollbarem, jediným tlačítkem `Hotovo`. Potvrzuje text (bez Zpět na 1. úrovni).
2. **Výběr kategorie – vnořená kategorie** – `.../2026-12/inzr-profese-vyber-kategorie-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-kategorie-02.png – modal `Kategorie` pro Bankovnictví: `Vybrat celou kategorii` (Bankovnictví) s checkboxem, 3 podkategorie s checkboxem, 1 s chevronem, `Zpět` (s kruhovou šipkou) + `Hotovo`. Potvrzuje text; ukazuje vzor „check = list, chevron = vnoření“.
3. **Výběr kategorie – vybraná kategorie** – `.../2026-12/inzr-profese-vyber-kategorie-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-kategorie-03.png – 1. úroveň s růžovým odznakem `1` u titulku, `Bankovnictví` se zaškrtnutým checkboxem, `Hotovo`. Potvrzuje text o odznaku.
4. **Výběr profese – kategorie** – `.../2026-12/inzr-profese-vyber-profese-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-profese-01.png – modal `Profese` se search placeholderem, 8 kategorií s počty `(75)` a chevrony, `Hotovo`. Potvrzuje text.
5. **Výběr profese – seznam profesí** – `.../2026-12/inzr-profese-vyber-profese-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-profese-02.png – modal `Profese` pro `↓ Doprava`, mix složek (s podtitulky a chevronem) a osob (s checkboxem), všechny s `(75)`, `Zpět`/`Hotovo`. Potvrzuje text; ukazuje pink podtitulek `Depař`.
6. **Výběr profese – vnořená profese** – `.../2026-12/inzr-profese-vyber-profese-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-profese-03.png – modal `Profese` pro `↓ Dispečeři dopravy` s třemi profesemi (7)/(0)/(9) a checkboxy, `Zpět`/`Hotovo`. Potvrzuje text.
7. **Výběr profese – vybraná profese** – `.../2026-12/inzr-profese-vyber-profese-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-profese-04.png – stejné okno se zaškrtnutým `Dispečer lodní dopravy (7)`; titulek `Profese` bez odznaku. Potvrzuje text; ukazuje, že u profesí odznak s počtem není.

## Rozpory a otevřené otázky
- Text používá názvy `Výběr kategorie` / `Výběr profese`, ale titulky dialogů na screenshotech jsou jen `Kategorie` a `Profese`.
- Počet vybraných položek: text říká „Počet vybraných kategorií se zobrazuje v odznaku u názvu dialogu“. U vybrané kategorie je odznak `1`; u vybrané profese (obr. 7) žádný odznak není – buď se odznak týká jen kategorií (jak text říká), nebo jde o nekonzistenci.
- Význam počtů v závorkách: text říká „počet položek v dané kategorii“, ale všechny kategorie i mezilehlé profese mají `(75)` a až nejnižší profese mají `(7)/(0)/(9)` – může jít o počet inzerátů/zařazení, není vysvětleno.
- Placeholder `Např. Řidič, Programátor, Hutnictví ...` je v dialogu `Kategorie` (kategorie podle něj vypadají jako profese) – text to sám vytýká.
- V dialogu Kategorie chybí na 1. úrovni `Zpět`, na 2. úrovni je – text přiznává jako nekonzistenci.
- Text `Znalost cizých jazyků` (překlep) je v podkladech, v exportu dialogu se nezobrazuje.
- Není vyobrazeno, zda `Hotovo` v dialogu Kategorie ukládá rovnou do detailu (pravděpodobně) a zda více vybraných kategorií najednou (odznak >1) je možné.
- Růžový podtitulek `Depař` u `Dozorčí přepravy/depa` není vysvětlen (možná štítek/upozornění).
- Není popsáno, co lze vybrat v dialogu Profese na 1. úrovni (jen vnoření, nebo i checkbox u něčeho).

## Poznámka pro krokovou vizualizaci
- `Detail profese` → `+` u Zařazení do kategorií → `Dialog Kategorie (1. úroveň – jen Hotovo)`.
- `Dialog Kategorie 1. úroveň` → klik `Bankovnictví` → `Dialog Kategorie – vnořená (Vybrat celou kategorii / podkategorie, Zpět+Hotovo)`.
- `Vnořená kategorie` → zaškrtnout `Vybrat celou kategorii Bankovnictví` → `Kategorie – vybraná (badge 1)` → `Hotovo` → `Detail profese (aktualizované Zařazení do kategorií)`.
- `Vnořená kategorie` → `Zpět` → `1. úroveň`; `X` → zavřít bez uložení.
- `Detail` → `+` (vazby/potomci) → `Dialog Profese – kategorie (počty 75)` → klik `Doprava` → `Dialog Profese – seznam profesí (Doprava)` → klik `Dispečeři dopravy` → `Dialog Profese – vnořená (Dispečer lodní/silniční/železniční)` → zaškrtnout `Dispečer lodní dopravy (7)` → `Hotovo`.
- `Dialog Profese` → `Zpět` → předchozí úroveň.

## Tooling potřeba v Atrium
- Vícekrokový modal průzkumník hierarchie (kategorie/profese) s search inputem, breadcrumb/header šipkou, checkboxy (list) a chevrony (vnoření), `Vybrat celou kategorii`, `Zpět`/`Hotovo`.
- Badge počtu vybraných kategorií v hlavičce (jen pro kategorie dle screenshotu).
- Počty položek v závorce za názvem (data z modelu; sjednotit význam).
- Ikony složka/osoba, pink podtitulek/štítek (`Depař`).
- Disabled/none `Zpět` na kořenové úrovni.
