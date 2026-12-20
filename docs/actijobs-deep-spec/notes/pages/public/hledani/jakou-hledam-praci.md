# Jakou hledám práci

- **ID:** `public/hledani/jakou-hledam-praci`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/jakou-hledam-praci
- **Důvěryhodnost:** vysoká – 13 screenshotů pokrývá prázdný i vyplněný stav, dialog Profese a obory, hledání, nenalezeno, poslední hledání i vnoření kategorií; mockupová data vykazují drobné nekonzistence (počty, překlepy).

## Shrnutí
Sekce filtru „Jakou hledám práci“ v hledacím modalu určuje, jakou práci uživatel hledá – profesi nebo obor (kategorii), klíčové slovo a inzerenta (firmu). Výběr probíhá v dialogu „Profese a obory“ s stromovou strukturou kategorií, vyhledáváním, počty nabídek, posledními hledáními a možností přidat nenalezený výraz jako klíčové slovo.

## Aktéři a oprávnění
- Nepřihlášený i přihlášený uchazeč – filtr je veřejný; stejné UI.
- Admin/firma – mimo tento modální filtr.

## Obrazovky a stavy
### 1. Prázdný stav sekce (obr. 1)
- Bílá karta, nadpis „Jakou hledám práci“; input s ikonou kufříku vlevo, tučně „Profese a obory“, pod tím placeholder „např. Administrativa, Kuchař, Technik ve slévárenství ...“, vpravo tyrkysová lupa.
- Pod inputem dvě přerušovaně orámovaná tlačítka: „+ Klíčové slovo“ a „+ Inzerent“ (v Default screenshotu stejný název; ve vyplněném stavu „+ Firma“).

### 2. Vyplněný stav sekce (obr. 2)
- Místo inputu box s vybranými štítky (každý s ikonou, názvem, šedým popiskem a křížkem „×“ pro odebrání):
  - osoba „Specialista“ / „Specializované a odborné práce“
  - osoba „Řidič“ / „Doprava“
  - složka „Energetika“ / „Hlavní kategorie“
  - složka „Dělníci a řemeslníci v dřevařském průmyslu“ / „Dřevařský průmysl“
- Pod nimi tyrkysový odkaz „+ další profese nebo obory“.
- Druhý řádek: štítky „Burger King“ × a „Stravenky“ × (bez popisků, který je firma a který klíčové slovo), dále přerušované „+ Klíčové slovo“ a „+ Firma“ (v prázdném stavu „+ Inzerent“ – text to označuje jako nekonzistenci k sjednocení).

### 3. Dialog „Profese a obory“ – výchozí seznam (obr. 3, resp. obr. 11 obor)
- Bílý modální dialog se zaoblenými rohy a šedým okolím: nadpis „Profese a obory“ vlevo, tyrkysové kruhové „X“ vpravo.
- Vyhledávací pole s placeholderem „Např. Řidič, Programátor, Hutnictví ...“.
- Seznam kategorií s ikonou složky vlevo, názvem a šipkou „>“ vpravo (Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika; scrollbar).
- Dole široké tyrkysové tlačítko „Hotovo“.

### 4. Hledání – výsledky (obr. 4)
- Po zadání „Specia“: v poli je text a vpravo „×“ pro smazání.
- Nalezené položky zvýrazňují shodu tyrkysově; v závorce počet nabídek:
  - složka „Bankovní specialisté (29)“ + popisek „Hypoteční specialista, Investiční specialista...“ + „>“ (rozbalitelné).
  - řádky s ikonou osoby a checkboxem vpravo: „Specialista dodavatelského řetězce (0)“, „Specialista doručovacích služeb (65)“, „Specialista logistiky (0)“, „Specialista doručovacích služeb (5)“, „Specialista řízení kvality v dřevovýrobě (6)“, „Specialista řízení kvality v gumárenské výrobě (2)“.
- Dole „Hotovo“, vpravo scrollbar.

### 5. Hledání – nenalezeno (obr. 5)
- Po zadání „Specialistik“: uprostřed šedá ikona kroužku, text „Vašemu vyhledávanému výrazu neodpovídá žádná položka“, pod tím `"Specialistik"` a orámované tlačítko „Přidat jako klíčové slovo“.
- Dole „Hotovo“.

### 6. Poslední hledání (obr. 6)
- V dialogu „Profese a obory“ nahoře nad kategoriemi řádky naposledy hledaných položek: ikona historie vlevo, název + počet, vpravo checkbox a „×“: „Ekologie a životní prostředí (75)“, „Ekonomika a finance (75)“, „Zámečník (75)“.
- Pod nimi běžný seznam kategorií (Administrativa (75), Bankovnictví (75), …, Doprava (75)) a „Hotovo“.

### 7. Výběr profese – kategorie (obr. 7)
- Dialog „Profese a obory“ se seznamem kategorií a počtem „(75)“ u každé (Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika). „Hotovo“ dole.

### 8. Výběr profese – rozbalená kategorie Doprava (obr. 8)
- Hlavní řádek „Vybrat celou kategorii“ s ikonou a popiskem „Doprava a logistika“, vpravo checkbox.
- Položky: „Dispečeři dopravy (75)“ (složka, „>“, popisek „Dipečer lodní dopravy, Dipečer silni...“ – překlep v mockupu), „Dozorce stanice (75)“ (osoba, checkbox), „Dozorčí přepravy/depa (75)“ (osoba, popisek „Depař“), „Kurýr/Doručovatel/Rozvozce (75)“ (složka, „>“, „Osobní automobil, Motocykl...“), „Manažer dopravy (75)“ (složka, „>“, „Letecké, Lodní, Silniční, Železniční ...“), „Plánovač v dopravě (75)“ (osoba, checkbox).
- Dole dvě tlačítka: „Zpět“ (s ikonou šipky) a „Hotovo“ (tyrkysové).

### 9. Výběr profese – vnořené profese Dispečeři dopravy (obr. 9)
- Hlavní řádek „Vybrat celou kategorii“ / „Dispečeři dopravy“ + checkbox.
- Profese s checkboxem: „Dispečer lodní dopravy (7)“, „Dispečer silniční dopravy (0)“, „Dispečer železniční dopravy (9)“. Dole „Zpět“ a „Hotovo“.

### 10. Výběr profese – vybraná profese (obr. 10)
- V nadpisu dialogu „Profese a obory“ přibyl magenta čtvereček s počtem „1“.
- Zaškrtnutý „Dispečer silniční dopravy (5)“ (v obr. 9 měl stejný řádek „(0)“ – mockupová nekonzistence). Ostatní nezaškrtnuté. Dole „Zpět“ a „Hotovo“.

### 11.–13. Výběr oboru/kategorie (obr. 11 seznam, obr. 12 rozbalená kategorie, obr. 13 vybraná kategorie)
- Obr. 11: dialog „Profese a obory“ se seznamem kategorií bez počtů a s „Hotovo“; scrollbar.
- Obr. 12: po otevření Doprava jsou k dispozici „Vybrat celou kategorii / Doprava a logistika“ + checkbox, podkategorie/profese s checkboxy (stejné položky jako obr. 8, u „Dozorčí přepravy/depa“ popisek „alias Depař“ místo „Depař“), dole „Zpět“ a „Hotovo“.
- Obr. 13: seznam kategorií s badgem „1“ v nadpisu a zaškrtnutou kategorií „Doprava“ (checkbox vpravo); dole „Hotovo“. (Výběr celé kategorie na úrovni seznamu.)

## Uživatelský průběh (kroky)
1. V hledacím modalu uživatel klikne na pole „Profese a obory“ → otevře se dialog „Profese a obory“ (výchozí seznam kategorií, případně nahoře Poslední hledání).
2. Uživatel píše do vyhledávání (např. „Specia“) → seznam se filtruje, shoda se zvýrazní tyrkysově, zobrazí se počty v závorkách; složky mají „>“ pro vnoření.
3. Uživatel zaškrtne checkbox u profese (nebo u „Vybrat celou kategorii“, nebo u kategorie v seznamu) → v nadpisu dialogu se objeví badge s počtem vybraných; zaškrtnutí se projeví po potvrzení „Hotovo“ jako štítky v sekci.
4. Když výrazu nic neodpovídá („Specialistik“) → stav „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ + tlačítko „Přidat jako klíčové slovo“ → klik přidá výraz jako klíčové slovo (štítek v sekci).
5. Vnoření: klik na kategorii (např. Doprava) → zobrazí se „Vybrat celou kategorii“ + podkategorie/profese, dole „Zpět“ a „Hotovo“; klik na „Zpět“ → návrat na předchozí úroveň.
6. Klik na „Hotovo“ → dialog se zavře, vybrané položky se zobrazí jako štítky s křížkem pro odebrání; pod nimi „+ další profese nebo obory“.
7. Odebrání štítku křížkem → položka zmizí z výběru.
8. Klik na „+ Klíčové slovo“ / „+ Inzerent“ („+ Firma“) → otevře se příslušný dialog (Klíčové slovo / Inzerenti).
9. Poslední hledání: klik na historii / položku → (text: zobrazuje se nad seznamem s možností položku odebrat „×“).

## Formuláře, pole a tabulky
| Prvek | Typ | Chování |
|---|---|---|
| Profese a obory (input) | výběr z dialogu | otevře dialog; vybrané štítky s ikonou, názvem, popiskem, „×“ |
| + Klíčové slovo / + Firma (Inzerent) | tlačítko | otevírá dialog Klíčové slovo / Inzerenti |
| + další profese nebo obory | odkaz | otevře dialog pro přidání dalších |
| Dialog Profese a obory – vyhledávání | text | placeholder „Např. Řidič, Programátor, Hutnictví ...“; zvýraznění shody; „×“ mazání |
| Seznam kategorií | řádky se složkou a „>“ | vnořuje na podkategorie/profese |
| Profese | řádky s osobou + checkbox + počet (N) | zaškrtnutí; badge počtu v hlavičce |
| Vybrat celou kategorii | řádek s checkboxem | vybere celou kategorii (popisek kategorie) |
| Výsledek hledání – složka | řádek se složkou, popisem, „>“ | vnoří |
| Nenalezeno | stav | „Přidat jako klíčové slovo“ |
| Poslední hledání | řádky s ikonou historie, checkboxem, „×“ | rychlý výběr / odebrání z historie |
| Hotovo / Zpět | tlačítka v patičce dialogu | potvrzení / návrat o úroveň |

## Pravidla a validace
- Vybrat lze profesi, obor (kategorii), případně celou kategorii.
- Vybrané položky se zobrazují jako štítky s možností odebrání křížkem.
- Hledání bez výsledku nabídne přidat výraz jako klíčové slovo.
- Poslední hledání se zobrazuje nad seznamem kategorií s možností položku odebrat.
- Počty v závorkách u položek (v mockupu všude 75, reálná data se liší – 29, 65, 0, 7, 9, 5, 6, 2).
- Shoda hledaného výrazu se v názvu zvýrazní tyrkysově.

## Navigace a vazby
- Součást fullscreen modalu Hledání (`public/hledani/default`).
- Dialogy: Inzerenti / Klíčové slovo (`public/hledani/inzerenti-a-klicove-slovo`), Kde hledám práci (`public/hledani/kde-hledam-praci`), Další filtry (`public/hledani/dalsi-filtry`).
- „Přidat jako klíčové slovo“ → přidá klíčové slovo do sekce (ekvivalent dialogu Klíčové slovo).
- „Hotovo“ → návrat do hledacího modalu s aktualizovanými štítky.

## Data a entity
- Kategorie/obor (název, popis, počet nabídek, nadřazená kategorie), profese (název, alias/popisek, počet nabídek, checkbox), celá kategorie.
- Klíčové slovo (text), inzerent/firma (entita Inzerent).
- Historie posledních hledání (položky s počtem, možnost odebrat).
- Počet vybraných položek v dialogu (badge).

## Obrázky (co na nich skutečně je)
1. **Jakou hledám práci – prázdný stav** – `…/gallery/2026-12/inzr-hledani-jakou-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-jakou-default.png – sekce s inputem „Profese a obory“, placeholderem a tlačítky „+ Klíčové slovo“, „+ Inzerent“. Potvrzuje text.
2. **Jakou hledám práci – vyplněný stav** – `…/gallery/2026-12/inzr-hledani-jakou-vyplneno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-jakou-vyplneno.png – 4 štítky profesí/oborů, odkaz „+ další profese nebo obory“, štítky Burger King, Stravenky, tlačítka „+ Klíčové slovo“, „+ Firma“. Potvrzuje text; štítky bez popisků (rozpor textu: neví se, který je inzerent a který klíčové slovo – text sám přiznává).
3. **Hledání profesí a oborů – výchozí seznam** – `…/2026-12/inzr-hledani-hledani-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-hledani-01.png – dialog „Profese a obory“ bez počtů, kategorie se složkou a „>“, „Hotovo“. Potvrzuje text.
4. **Hledání profesí a oborů – výsledky** – `…/2026-12/inzr-hledani-hledani-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-hledani-02.png – vyhledávání „Specia“, zvýraznění, počty, checkboxy, složka Bankovní specialisté (29) s „>“, Hotovo. Potvrzuje text.
5. **Hledání profesí a oborů – nenalezeno** – `…/2026-12/inzr-hledani-hledani-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-hledani-03.png – „Specialistik“, hláška a tlačítko „Přidat jako klíčové slovo“. Potvrzuje text.
6. **Poslední hledání** – `…/2026-12/inzr-hledani-posledni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-posledni.png – tři řádky historie s checkboxem a „×“ nad kategoriemi. Potvrzuje text.
7. **Výběr profese – kategorie** – `…/2026-12/inzr-hledani-vyber-profese-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-profese-01.png – kategorie s (75). Potvrzuje text (vč. poznámky o mockupových počtech).
8. **Výběr profese – rozbalená kategorie** – `…/2026-12/inzr-hledani-vyber-profese-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-profese-02.png – Doprava rozbalená, „Vybrat celou kategorii / Doprava a logistika“, položky, „Zpět“/„Hotovo“; překlep „Dipečer“. Potvrzuje text.
9. **Výběr profese – vnořené profese** – `…/2026-12/inzr-hledani-vyber-profese-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-profese-03.png – Dispečeři dopravy: lodní (7), silniční (0), železniční (9). Potvrzuje text.
10. **Výběr profese – vybraná profese** – `…/2026-12/inzr-hledani-vyber-profese-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-profese-04.png – badge „1“, zaškrtnutý Dispečer silniční dopravy (5). Rozchází se v počtu proti obr. 9 (0 vs. 5) – mockup.
11. **Výběr oboru/kategorie – seznam** – `…/2026-12/inzr-hledani-vyber-oboru-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-oboru-01.png – seznam kategorií bez počtů, Hotovo.
12. **Výběr oboru/kategorie – rozbalená kategorie** – `…/2026-12/inzr-hledani-vyber-oboru-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-oboru-02.png – stejné jako obr. 8, ale popisek „alias Depař“.
13. **Výběr oboru/kategorie – vybraná kategorie** – `…/2026-12/inzr-hledani-vyber-oboru-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-vyber-oboru-03.png – badge „1“ v nadpisu, zaškrtnutá kategorie Doprava v seznamu.

## Rozpory a otevřené otázky
- Rozdíl mezi „výběrem profese“ (checkboxy u konkrétních profesí, obr. 7–10) a „výběrem oboru/kategorie“ (checkbox u celé kategorie v seznamu, obr. 11–13) není v textu vysvětlen; screenshoty jsou téměř identické.
- Počty: text přiznává, že mockup má všude (75); obr. 9 vs. 10 mění počet u Dispečera silniční dopravy z (0) na (5).
- Překlepy: „Dipečer lodní dopravy“ (obr. 8), „Znalost cizých jazyků“ (v textu poznámek, na obrázcích není), „Dozorčí přepravy/depa“ s popiskem „Depař“ vs. „alias Depař“.
- Text poznámky: „Inzerent vs Firma – v prázdném stavu + Inzerent, ve vyplněném + Firma; sjednotit“ a „Štítky bez popisků“ – potvrzeno obr. 1 vs. 2.
- Text poznámky o pořadí štítků: „u hodnot Burger King a Stravenky není vidět, který je inzerent a který klíčové slovo (pořadí odpovídá tlačítkům vpravo)“ – na obr. 2 jsou štítky Burger King, Stravenky a tlačítka „+ Klíčové slovo“, „+ Firma“; podle textu je Burger King inzerent/firma a Stravenky klíčové slovo, tedy pořadí štítků neodpovídá pořadí tlačítek – nejasné.
- Chybí stav, jak vypadá „Poslední hledání“ po odebrání položky, a chování při zaškrtnutí „Vybrat celou kategorii“ (rozbalení všech/částečné).
- Chybí ukázka vícenásobného výběru (badge > 1).

## Poznámka pro krokovou vizualizaci
Uzly: `Hledání – sekce Jakou hledám práci (prázdný)` → `Dialog Profese a obory` (stavy: výchozí seznam / výsledky hledání / nenalezeno / poslední hledání / kategorie / rozbalená kategorie / vnořené profese / vybraná položka) → `Sekce Jakou hledám práci (vyplněný)`; dále `Dialog Klíčové slovo`, `Dialog Inzerenti`.
Hrany: klik na pole → dialog; psaní → výsledky / nenalezeno → „Přidat jako klíčové slovo“; klik na kategorii → rozbalení → „Vybrat celou kategorii“ / profese; zaškrtnutí → badge; „Hotovo“ → štítky v sekci; „×“ na štítku → odebrání; „+ další profese nebo obory“ → dialog; „Zpět“ → předchozí úroveň.

## Tooling potřeba v Atrium
- Stromový výběr kategorií/profesí s vyhledáváním, zvýrazněním shody, počty, checkboxy, breadcrumb/„Zpět“, badge počtu, hromadný výběr kategorie.
- Poslední hledání s odebráním položky, převod nenalezeného výrazu na klíčové slovo.
- Štítky s ikonou, popiskem a odebráním; model vazeb štítek ↔ typ filtru (profese/inzerent/klíčové slovo).
