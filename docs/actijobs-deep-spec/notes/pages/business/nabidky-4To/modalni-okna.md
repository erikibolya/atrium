# Modální okna

- **ID:** `business/nabidky-4To/modalni-okna`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okna
- **Důvěryhodnost:** vysoká (text + 8 přesných screenshotů všech modálů; drobné rozdíly v nadpisu/patičce mezi textem a screenshotem)

## Shrnutí
Přehled modálních oken, která se zobrazují při ukládání, inzerci, odchodu ze stránky a chybách na stránce nabídky. Všechna mají stejnou hlavičku s názvem a zavíracím tlačítkem (teal kolečko s X) a patičku s akčními tlačítky. Pokrývají potvrzovací dialogy (odejít, uložit do konceptů, inzerovat, uložit změny a pokračovat na odblokování), seznamy chybějících povinných položek, potvrzení úspěšného uložení a chybový stav ukládání.

## Aktéři a oprávnění
- Přihlášený uživatel firmy na stránce nabídky (Nová nabídka / úprava nabídky v Business sekci).
- Modál „Uložit změny a pokračovat na odblokování“ se zobrazuje jen u blokované nabídky, kdy uživatel má právo požádat o odblokování.
- Modál „Odejít ze stránky“ se zobrazuje jen při neuložených změnách.

## Obrazovky a stavy
Společná kostra všech modálů: bílé okno na šedém pozadí, hlavička s tučným titulkem vlevo a kulatým teal tlačítkem s bílým X vpravo, oddělený obsah, šedý pruh patičky s tlačítky (teal primární, bílý sekundární, červené destruktivní).

1. **Odejít ze stránky** (obr. 1, mod-odejit): titulek „Odejít ze stránky“; obsah „Opravdu si přejete odejít ze stránky ?“ a tučně „Všechna neuložená data budou ztracena“; patička dvě tlačítka: „Odejít“ (červené) a „Zůstat“ (teal).
2. **Povinné položky – před uložením** (obr. 2, mod-povinne-ulozeni): titulek „Povinné položky“; světle růžový pruh s červenou ikonou vykřičníku a textem „Pro uložení nabídky je nutné vyplnit tyto povinné položky“; číslovaný seznam „1. Název pozice“, „2. Kontaktní osoba“; patička jediné teal tlačítko „Ok“.
3. **Povinné položky – před inzercí** (obr. 3, mod-povinne-inzerce): titulek „Povinné položky“; červený pruh „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“; seznam „1. Profese“, „2. Kde se práce vykonává (Místo práce)“, „3. Mzda“; tlačítko „Ok“.
4. **Uložit do konceptů** (obr. 4, mod-ulozit-do-konceptu): titulek „Uložit do konceptů“; „Opravdu si přejete uložit tuto nabídku do konceptů ?“; patička „Zrušit“ (bílý) a „Uložit“ (teal).
5. **Uložit změny – úspěch** (obr. 5, mod-ulozit-zmeny): titulek „Uložit změny“; uprostřed zelené/teal kolečko s fajfkou a text „Změny byly uloženy“; patička „Zavřít“ (bílý) a „Přejít na výpis“ (teal).
6. **Uložit změny a pokračovat na odblokování** (obr. 6, mod-ulozit-a-odblokovat): titulek „Uložit změny“; „Opravdu si přejete uložit změny a pokračovat na odblokování nabídky ?“; patička „Zrušit“ (bílý) a „Pokračovat“ (teal).
7. **Chyba ukládání** (obr. 7, mod-chyba-ukladani): titulek „Chyba: (0x200B)“ (text stránky nadpis „Chyba ukládání“); uprostřed červené kolečko s vykřičníkem a červený text „Ukládání nabídky selhalo“; patička teal tlačítko „Opakovat“ s ikonou obnovení (refresh).
8. **Inzerovat** (obr. 8, mod-inzerovat): titulek „Inzerovat“; „Opravdu si přejete přejít na výběr inzerce ?“; patička „Zrušit“ (bílý) a „Uložit a přejít“ (teal).

## Uživatelský průběh (kroky)
1. Uživatel na stránce nabídky s neuloženými změnami opustí stránku → modál „Odejít ze stránky“ („Všechna neuložená data budou ztracena“) → „Odejít“ (opustí stránku) / „Zůstat“ (setrvá) / X (zavře). Bez změn se modál nezobrazí.
2. Uživatel klikne na „Uložit“ a chybí povinné položky → modál „Povinné položky“ s textem „Pro uložení nabídky je nutné vyplnit tyto povinné položky“ a seznamem (Název pozice, Kontaktní osoba) → „Ok“ → návrat do formuláře.
3. Uživatel klikne na „Inzerovat“ a chybí povinné položky → modál „Povinné položky“ s textem „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“ a seznamem (Profese, Kde se práce vykonává (Místo práce), Mzda) → „Ok“.
4. Uložení nové nabídky jako konceptu → modál „Uložit do konceptů“ („Opravdu si přejete uložit tuto nabídku do konceptů?“) → „Zrušit“ / „Uložit“.
5. Po úspěšném uložení → modál „Uložit změny“ se zelenou fajfkou a „Změny byly uloženy“ → „Zavřít“ (zůstane) / „Přejít na výpis“.
6. U blokované nabídky s právem na odblokování po kliknutí na uložení → modál „Uložit změny“ („Opravdu si přejete uložit změny a pokračovat na odblokování nabídky?“) → „Zrušit“ / „Pokračovat“ → Odblokování nabídky.
7. Při selhání ukládání → modál „Chyba: (0x200B)“ s „Ukládání nabídky selhalo“ → „Opakovat“ (znovu zkusí uložit).
8. Uživatel klikne na „Inzerovat“ se všemi povinnými položkami → modál „Inzerovat“ („Opravdu si přejete přejít na výběr inzerce?“) → „Zrušit“ / „Uložit a přejít“ → výběr inzerce.

## Formuláře, pole a tabulky
| Modál (titulek) | Text / obsah | Tlačítka |
|---|---|---|
| Odejít ze stránky | „Opravdu si přejete odejít ze stránky ?“ + „Všechna neuložená data budou ztracena“ | Odejít (červené), Zůstat (teal) |
| Povinné položky (uložení) | „Pro uložení nabídky je nutné vyplnit tyto povinné položky“ + číslovaný seznam (Název pozice, Kontaktní osoba) | Ok |
| Povinné položky (inzerce) | „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“ + číslovaný seznam (Profese, Kde se práce vykonává (Místo práce), Mzda) | Ok |
| Uložit do konceptů | „Opravdu si přejete uložit tuto nabídku do konceptů ?“ | Zrušit, Uložit |
| Uložit změny (úspěch) | zelená fajfka + „Změny byly uloženy“ | Zavřít, Přejít na výpis |
| Uložit změny (odblokování) | „Opravdu si přejete uložit změny a pokračovat na odblokování nabídky ?“ | Zrušit, Pokračovat |
| Chyba: (0x200B) | červený vykřičník + „Ukládání nabídky selhalo“ | Opakovat |
| Inzerovat | „Opravdu si přejete přejít na výběr inzerce ?“ | Zrušit, Uložit a přejít |

## Pravidla a validace
- Všechna modální okna mají stejnou hlavičku s názvem a zavíracím tlačítkem X.
- „Odejít ze stránky“ se nezobrazí, pokud uživatel neprovedl žádnou změnu; přejde se rovnou na výběr inzerce.
- Seznam povinných položek před uložením je jiný než před inzercí (před uložením: Název pozice, Kontaktní osoba; před inzercí: Profese, Kde se práce vykonává (Místo práce), Mzda). Povinné položky se kontrolují před každou akcí zvlášť.
- Modál „Uložit změny a pokračovat na odblokování“ jen pro blokovanou nabídku s právem požádat o odblokování.
- Po úspěšném uložení je nabídnuto pokračování „Přejít na výpis“.
- Chybový stav ukládání nese kód chyby (0x200B) a umožňuje opakování.

## Navigace a vazby
- Vyvoláno z stránky nabídky (Nová nabídka – stránka / úprava nabídky): tlačítka Uložit, Inzerovat, odchod ze stránky, uložení blokované nabídky.
- Cíle: `Výpis nabídek` (Přejít na výpis), `Výběr inzerce` (Uložit a přejít), `Odblokování nabídky` (Pokračovat), zpět do formuláře (Zrušit / Ok / Zavřít).
- Související stránky: `Nová nabídka – stránka`, `Stavy a pravidla`, `Inzerce`.

## Data a entity
Nabídka: stav (nová/koncept/aktivní/blokovaná), povinné položky (název pozice, kontaktní osoba, profese, místo práce, mzda), příznak neuložených změn, příznak blokace a právo žádat o odblokování, chybový kód ukládání (0x200B).

## Obrázky (co na nich skutečně je)
1. **Okno – odejít ze stránky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/mod-odejit.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-odejit.png
   Modál „Odejít ze stránky“ s textem „Opravdu si přejete odejít ze stránky ? / Všechna neuložená data budou ztracena“ a tlačítky Odejít (červené) / Zůstat (teal). Potvrzuje text.
2. **Povinné položky před uložením** – `…/2026-11/mod-povinne-ulozeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-povinne-ulozeni.png
   Modál „Povinné položky“ s růžovým alertem „Pro uložení nabídky je nutné vyplnit tyto povinné položky“, seznam „1. Název pozice 2. Kontaktní osoba“, tlačítko Ok. Potvrzuje text.
3. **Povinné položky před inzercí** – `…/2026-11/mod-povinne-inzerce.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-povinne-inzerce.png
   Modál „Povinné položky“ s alertem „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“, seznam „1. Profese 2. Kde se práce vykonává (Místo práce) 3. Mzda“, tlačítko Ok. Potvrzuje text.
4. **Uložit do konceptů** – `…/2026-11/mod-ulozit-do-konceptu.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-ulozit-do-konceptu.png
   Modál „Uložit do konceptů“ s otázkou „Opravdu si přejete uložit tuto nabídku do konceptů ?“, tlačítka Zrušit / Uložit. Potvrzuje text.
5. **Uložit změny** – `…/2026-11/mod-ulozit-zmeny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-ulozit-zmeny.png
   Modál „Uložit změny“ se zeleným kolečkem s fajfkou, „Změny byly uloženy“, tlačítka Zavřít / Přejít na výpis. Potvrzuje text.
6. **Uložit změny a pokračovat na odblokování** – `…/2026-11/mod-ulozit-a-odblokovat.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-ulozit-a-odblokovat.png
   Modál „Uložit změny“ s textem „Opravdu si přejete uložit změny a pokračovat na odblokování nabídky ?“, tlačítka Zrušit / Pokračovat. Potvrzuje text.
7. **Chyba ukládání** – `…/2026-11/mod-chyba-ukladani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-chyba-ukladani.png
   Modál s titulkem „Chyba: (0x200B)“, červeným vykřičníkem a textem „Ukládání nabídky selhalo“, tlačítko Opakovat s ikonou refresh. Potvrzuje text; upřesňuje titulek „Chyba: (0x200B)“ (text sekci jen nazývá „Chyba ukládání“).
8. **Potvrzení inzerce** – `…/2026-11/mod-inzerovat.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mod-inzerovat.png
   Modál „Inzerovat“ s textem „Opravdu si přejete přejít na výběr inzerce ?“, tlačítka Zrušit / Uložit a přejít. Potvrzuje text.

## Rozpory a otevřené otázky
- Text u „Chyba ukládání“ popisuje nadpis „Chyba ukládání“, ale screenshot má titulek „Chyba: (0x200B)“ – rozdíl v názvu (obsahově stejné).
- Text u „Odejít ze stránky“ uvádí tlačítka „Odejít a Zůstat“ (potvrzuje screenshot); pravidlo říká, že bez změn se okno nezobrazí a přejde se rovnou na výběr inzerce – není popsáno, na jakou konkrétní akci (zda jen u Inzerovat, nebo i u jiných odchodů).
- Není uvedeno, která pole tvoří úplný seznam povinných položek před uložením vs před inzercí (screenshoty ukazují jen příklad dvou/tří položek; na stránce Stavy a pravidla se mluví i o kontrole před zvýhodněním).
- Není popsáno chování X u potvrzovacích modálů (zda = Zrušit/Zůstat).
- Chybí modál pro úspěšné uložení konceptu vs změn (screenshot „Změny byly uloženy“ je společný).
- Není popsán modál při chybě inzerce/odblokování, jen ukládání.

## Poznámka pro kroková vizualizace
- `Stránka nabídky (dirty)` → odchod → `Modál Odejít ze stránky` → Odejít → `Opustit stránku` / Zůstat → `Zpět na stránce`.
- `Stránka nabídky` → klik Uložit → [chybí povinné] → `Modál Povinné položky (před uložením)` → Ok → `Formulář`.
- `Stránka nabídky` → klik Uložit (nová) → `Modál Uložit do konceptů` → Uložit → `Modál Uložit změny (Změny byly uloženy)` → Zavřít / Přejít na výpis.
- `Uložení selže` → `Modál Chyba: (0x200B)` → Opakovat → `Pokus o uložení`.
- `Blokovaná nabídka + právo` → klik Uložit → `Modál Uložit změny a pokračovat na odblokování` → Pokračovat → `Odblokování nabídky`.
- `Stránka nabídky` → klik Inzerovat → [chybí povinné] → `Modál Povinné položky (před inzercí)` → Ok; [jinak] → `Modál Inzerovat` → Uložit a přejít → `Výběr inzerce`.
- `Modál Povinné položky` (před zvýhodněním – zmíněno ve Stavy a pravidla, bez screenshotu).

## Tooling potřeba v Atrium
- Jednotná modální komponenta (hlavička s titulkem + X, obsah, patička s variantami tlačítek: primary teal, secondary white, destructive red) včetně success/error stavů s ikonou.
- Systém potvrzovacích dialogů navázaný na akce (unsaved changes guard, save/config, publish, unlock, error retry).
- Dynamické seznamy chybějících povinných položek podle akce (save vs publish vs boost) s číslovaným výčtem.
- Napojení na navigaci (Přejít na výpis, Pokračovat na odblokování, výběr inzerce) a error kódy.
