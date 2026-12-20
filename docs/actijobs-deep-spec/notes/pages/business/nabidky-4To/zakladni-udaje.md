# Základní údaje

- **ID:** `business/nabidky-4To/zakladni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zakladni-udaje
- **Důvěryhodnost:** vysoká (text + 9 přehledných screenshotů; známé mockup překlepy a duplicitní podoby dialogu Profese)

## Shrnutí
První sekce formuláře Nová nabídka – obsahuje název pozice (povinný, limit 65 znaků) a profesi (povinná, až 5 profesí). Profese se vybírají v modálním dialogu „Profese“ buď procházením kategorie → podkategorie → profese (checkboxy), nebo fulltextovým hledáním, které zobrazuje jen profese. Zobrazené „Zařazení nabídky“ ukazuje cestu kategorií k vybrané profesi.

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nová nabídka“ (viz celý formulář).
- Bez speciálního oprávnění; výběr profesí je součástí vyplnění nabídky.

## Obrazovky a stavy
**Prázdný stav** (obr. 1):
- Karta sekce s tučným nadpisem „Základní údaje *“ (v textu zmíněn mockup překlep „Základní útaje“).
- Pole „Název pozice *“ – input s placeholderem „např. Samostatný kuchař, Programátor, Asistentka Praha atd.“, vpravo nahoře počítadlo „0/65“.
- Pole „Profese *“ – input s ikonou „+“ vlevo, placeholderem „např. Kuchař, Asistentka“, vpravo počítadlo „0/5“. Kliknutím se otevře dialog Profese.

**Vyplněný stav** (obr. 2):
- „Název pozice *“ = „Kuchař v horském hotelu“, počítadlo „23/65“.
- „Profese *“ = štítek „Kuchař/ka“ s křížkem pro odebrání, počítadlo „1/5“ a odkaz „+ Přidat další“ (v textu + Přidat další). Vpravo zvonek/ikona?
- Pod polem šedý panel „Zařazení nabídky“: cesta „Gastronomie a pohostinství › Kuchaři a Kuchařky › Kuchař/ka“ s ikonami složek.

**Dialog „Profese“ – procházení strukturou**:
- Výchozí seznam kategorií (obr. 3 a 7): modální bílé okno, titulek „Profese“, X vpravo nahoře, vyhledávací pole s placeholderem „Např. Řidič, Programátor, Hutnictví ...“. Seznam kategorií s ikonou složky a šipkou vpravo (>): Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika (další pod scroll). Dole šedý pruh s tlačítkem „Hotovo“ (teal).
- Rozbalená kategorie „Doprava“ (obr. 4): nahoře hlavička „Doprava“ (tučně, s ikonou složky/šipky „Doprava“), pod ní kategorie a profese: „Dispečeři dopravy“ (kategorie, popis „Dispečer lodní dopravy, Dispečer silni...“, šipka >), „Dozorce stanice“ (checkbox, železnice ikona), „Dozorčí přepravy/depa“ (checkbox; popis „Depař“), „Kurýr/Doručovatel/Rozvozce“ (kategorie, popis „Osobní automobil, Motocykl...“, šipka), „Manažer dopravy“ (kategorie, popis „Letecké, Lodní, Silniční, Železniční...“, šipka), „Plánovač v dopravě“ (checkbox). Dole tlačítka „Zpět“ (bílý button s ikonou šipky zpět) a „Hotovo“ (teal).
- Vnořená kategorie „Dispečeři dopravy“ (obr. 5): nadpis „Dispečeři dopravy“, profese s checkboxy: „Dispečer lodní dopravy“, „Dispečer silniční dopravy“, „Dispečer železniční dopravy“; dole Zpět / Hotovo.
- Vybraná profese (obr. 6): zaškrtnutý checkbox u „Dispečer lodní dopravy“ (fajfka), ostatní nezaškrtnuté; dole Zpět / Hotovo.

**Dialog „Profese“ – hledání** (obr. 7, 8, 9):
- Výchozí seznam = kategorie jako při procházení (obr. 7, bez tlačítka Zpět, jen Hotovo).
- Po zadání „Specia“ do vyhledávacího pole (s křížkem pro smazání vpravo) se zobrazí pouze profese s počty v závorkách a checkboxy: „Specialista arborista (0)“, „Specialista dodavatelského řetězce (0)“, „Specialista doručovacích služeb (65)“, „Specialista logistiky (0)“, „Specialista doručovacích služeb (5)“ (duplicitní řádek – mockup), „Specialista řízení kvality v dřevovýrobě (6)“, „Specialista řízení kvality v gumárenské výrobě (2)“. Dole „Hotovo“.
- Nenalezeno: text „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ (v textu „Vašemu vyhledávanému výrazu neodpovídá žádná položka“), pod tím hledaný výraz v uvozovkách („Specialistík“) a červeně orámované tlačítko „Smazat“. Dole „Hotovo“.

## Uživatelský průběh (kroky)
1. Uživatel otevře Novou nabídku → v sekci Základní údaje vyplní „Název pozice *“ (počítadlo průběžně počítá znaky do 65; při překročení limit nedovolí / neošetřeno popisem).
2. Klik do pole „Profese *“ → otevře se dialog „Profese“ se seznamem kategorií a vyhledáváním.
3. Varianta procházení: klik na kategorii (např. „Doprava“) → zobrazí se podkategorie a profese; klik na podkategorie (např. „Dispečeři dopravy“) → profese s checkboxy; zaškrtnutí profese → „Dispečer lodní dopravy“; klik „Hotovo“ → vybraná profese se přidá jako štítek do pole Profese; klik „Zpět“ → návrat na vyšší úroveň.
4. Varianta hledání: do vyhledávacího pole zadá výraz (např. „Specia“) → zobrazí se pouze profese (žádné kategorie) s počty v závorkách a checkboxy; klik „Hotovo“ → přidání vybraných profesí.
5. Hledání bez výsledku (např. „Specialistík“) → text „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ + tlačítko „Smazat“ (vymazání výrazu) + Hotovo.
6. Přidání další profese: klik „+ Přidat další“ → znovu dialog Profese; vybrané profese se zobrazují jako štítky s křížkem; klik na křížek → odebrání profese; max 5 (počítadlo 1/5).
7. Po výběru se pod polem zobrazí „Zařazení nabídky“ s cestou kategorií k profesi (např. Gastronomie a pohostinství › Kuchaři a Kuchařky › Kuchař/ka).
8. Uživatel pokračuje další sekcí („Kde se práce vykonává“).

## Formuláře, pole a tabulky
| Prvek | Label / placeholder | Pravidla / chování |
|---|---|---|
| Název pozice | „Název pozice *“, placeholder „např. Samostatný kuchař, Programátor, Asistentka Praha atd.“ | povinný; počítadlo znaků (limit 65, formát 0/65) |
| Profese | „Profese *“, ikona +, placeholder „např. Kuchař, Asistentka“, počítadlo 0/5 | povinná; max 5 profesí; štítky s křížkem; „+ Přidat další“ |
| Dialog Profese | vyhledávací pole „Např. Řidič, Programátor, Hutnictví ...“; tlačítka „Hotovo“, „Zpět“, „Smazat“ (při nenalezení) | režim průchozí struktura (kategorie s ikonou složky + šipka, profese s checkboxem) vs režim hledání (jen profese s počty) |
| Zařazení nabídky | read-only cesta kategorií | zobrazí se po výběru profese |

Dialog Profese – seznam kategorií (viditelné): Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika.
Kategorie Doprava – viditelné položky: Dispečeři dopravy, Dozorce stanice, Dozorčí přepravy/depa (alias Depař), Kurýr/Doručovatel/Rozvozce, Manažer dopravy, Plánovač v dopravě; podkategorie Dispečeři dopravy: Dispečer lodní dopravy, Dispečer silniční dopravy, Dispečer železniční dopravy.

## Pravidla a validace
- Název pozice je povinný; počítadlo ukazuje počet znaků (limit 65).
- Profese je povinná; lze vybrat až 5 profesí (počítadlo 1/5) a přidávat další tlačítkem „+ Přidat další“.
- Při procházení strukturou se zobrazují profese i kategorie, ale kategorie nelze vybrat – slouží jen k navigaci (poznámka v Originalu).
- Při hledání se zobrazují pouze profese (poznámka v Originalu).
- Zařazení nabídky zobrazuje cestu kategorií až k vybrané profesi.
- Počty v závorkách u výsledků hledání (např. 65, 5, 0) jsou vzorová data.

## Navigace a vazby
- V rámci stránky Nová nabídka – sekce Základní údaje (první).
- Související: `Nová nabídka – stránka`, `Kde se práce vykonává`, `Stavy a pravidla`.
- Modální dialog Profese (vnořené úrovně, hledání, prázdný výsledek).

## Data a entity
Nabídka: název pozice (string, max 65), profese (až 5 položek z číselníku profesí), zařazení (cesta kategorie → podkategorie → profese). Číselník: kategorie (složky), profese (checkboxy), aliasy (např. Depař), počet nabídek u profese při hledání.

## Obrázky (co na nich skutečně je)
1. **Základní údaje – prázdný stav** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-zakladni-udaje-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-default.png
   Karta „Základní údaje *“ (v textu překlep Základní útaje), prázdný Název pozice s placeholderem a 0/65, prázdné Profese s +, placeholderem a 0/5. Potvrzuje text.
2. **Základní údaje – vyplněný stav** – `…/2026-12/inzr-zakladni-udaje-vyplneno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-vyplneno.png
   Název „Kuchař v horském hotelu“ (23/65), štítek „Kuchař/ka ×“ (1/5) + „+ Přidat další“, panel „Zařazení nabídky: Gastronomie a pohostinství › Kuchaři a Kuchařky › Kuchař/ka“. Potvrzuje text.
3. **Výběr profese – kategorie** – `…/2026-12/inzr-zakladni-udaje-vyber-profese-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-vyber-profese-01.png
   Dialog „Profese“: vyhledávací pole, seznam kategorií se složkami a šipkami (Administrativa…Energetika), dole Hotovo. Potvrzuje text.
4. **Výběr profese – rozbalená kategorie** – `…/2026-12/inzr-zakladni-udaje-vyber-profese-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-vyber-profese-02.png
   Kategorie „Doprava“: Dispečeři dopravy (kategorie), Dozorce stanice (checkbox), Dozorčí přepravy/depa (checkbox, Depař), Kurýr/Doručovatel/Rozvozce (kategorie), Manažer dopravy (kategorie), Plánovač v dopravě (checkbox); dole Zpět / Hotovo. Potvrzuje text.
5. **Výběr profese – vnořené profese** – `…/2026-12/inzr-zakladni-udaje-vyber-profese-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-vyber-profese-03.png
   Kategorie „Dispečeři dopravy“: Dispečer lodní dopravy, Dispečer silniční dopravy, Dispečer železniční dopravy s checkboxy; Zpět / Hotovo. Potvrzuje text.
6. **Výběr profese – vybraná profese** – `…/2026-12/inzr-zakladni-udaje-vyber-profese-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-vyber-profese-04.png
   Stejný výpis, zaškrtnutý „Dispečer lodní dopravy“; Zpět / Hotovo. Potvrzuje text.
7. **Hledání profese – výchozí seznam** – `…/2026-12/inzr-zakladni-udaje-hledani-profese-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-hledani-profese-01.png
   Dialog Profese s prázdným hledáním = seznam kategorií, dole jen Hotovo. Potvrzuje text (bez tlačítka Zpět).
8. **Hledání profese – výsledky** – `…/2026-12/inzr-zakladni-udaje-hledani-profese-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-hledani-profese-02.png
   Výraz „Specia“; pouze profese s počty: Specialista arborista (0), Specialista dodavatelského řetězce (0), Specialista doručovacích služeb (65), Specialista logistiky (0), Specialista doručovacích služeb (5), Specialista řízení kvality v dřevovýrobě (6), Specialista řízení kvality v gumárenské výrobě (2); checkboxy, Hotovo. Potvrzuje text; navíc duplicitní řádek Specialista doručovacích služeb (65) a (5) – mockup.
9. **Hledání profese – nenalezeno** – `…/2026-12/inzr-zakladni-udaje-hledani-profese-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-zakladni-udaje-hledani-profese-03.png
   Výraz „Specialistík“; „Vašemu vyhledávanému výrazu neodpovídá žádná položka“, „Specialistík“ v uvozovkách, červené tlačítko „Smazat“, dole Hotovo. Potvrzuje text.

## Rozpory a otevřené otázky
- Text v poznámkách zmiňuje překlep v mockupu „Základní útaje“ (v exportu/screenshotu je vidět „Základní údaje“).
- Text v poznámkách zmiňuje překlep „Dipečer lodní dopravy“ v popisu kategorie (screenshot kategorie Doprava ukazuje drobný popis; na contact sheetu je „Dipečer“ zmíněn jen v poznámkách, obr. 4 popis nečitelný).
- Poznámka „Skrytý text – v podkladech je Znalost cizých jazyků (cizích), v exportu se nezobrazuje“ – nesouvisí přímo s obrázkem.
- Tlačítko „Smazat“ v dialogu bez výsledku vs „Přidat jako klíčové slovo“ v Hledání na Public – zadání říká sjednotit (rozpor v UX mezi Business a Public).
- V obr. 8 se dvakrát opakuje „Specialista doručovacích služeb“ s různými počty (65 / 5) – pravděpodobně mockup duplicita.
- Není popsáno, co se stane při pokusu přidat 6. profesi (limit 5) – jen počítadlo.

## Poznámka pro kroková vizualizace
- `Nová nabídka – Základní údaje (prázdné)` → vyplnění Název pozice → `Počítadlo 0/65 → 23/65`.
- `Profese *` klik → `Dialog Profese – kategorie`.
- `Dialog Profese – kategorie` → klik Doprava → `Dialog Profese – Doprava (kategorie + profese)` → klik Dispečeři dopravy → `Dialog Profese – Dispečeři dopravy (checkboxy)` → zaškrtnutí → klik Hotovo → `Profese – štítek Kuchař/ka × + Zařazení nabídky`.
- `Dialog Profese` → zadání výrazu → `Výsledky hledání (jen profese s počty)` → [nenalezeno] → `Stav nenalezeno + Smazat`; [nalezeno] → Hotovo → štítek.
- `Profese 1/5` → klik „+ Přidat další“ → dialog Profese; klik × na štítku → odebrání.
- `Základní údaje` → další sekce → `Kde se práce vykonává`.

## Tooling potřeba v Atrium
- Formulářová pole s počítadlem znaků (limit 65) a multi-select chipy (max 5) s add/remove.
- Hierarchický číselník profesí (kategorie → podkategorie → profese) v modálu s drill-down navigací (Zpět/Hotovo) a checkboxy, včetně aliasů.
- Fulltextové hledání nad profesemi (jen profese, s počty) a empty state s tlačítkem Smazat.
- Zobrazení cesty „Zařazení nabídky“ (breadcrumb kategorií) odvozené z vybrané profese.
