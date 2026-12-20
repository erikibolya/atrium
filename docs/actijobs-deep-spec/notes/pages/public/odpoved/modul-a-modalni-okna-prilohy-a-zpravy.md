# Modul a modální okna - Přílohy a zprávy

- **ID:** `public/odpoved/modul-a-modalni-okna-prilohy-a-zpravy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-a-modalni-okna-prilohy-a-zpravy
- **Důvěryhodnost:** vysoká – 3 přehledné screenshoty (seznam uložených dokumentů, potvrzení smazání, potvrzení smazání) přesně odpovídají textu; text je stručný k detailům modulu příloh.

## Shrnutí
Správa příloh odpovědi – uživatel může přiložit soubory z počítače nebo vybrat z dříve uložených dokumentů. Uložené dokumenty se vážou k profilu uchazeče (ne k jednotlivé odpovědi) a lze je stahovat, označovat (vybírat) a mazat s potvrzovacím dialogem.

## Aktéři a oprávnění
- Přihlášený/evidovaný uchazeč, který má uložené dokumenty ve svém profilu (seznam se váže k profilu uchazeče).
- Mazání dokumentu je chráněno potvrzením; dostupné jen uživateli, kterému dokument patří (implikováno vazbou na profil).

## Obrazovky a stavy
### Stav 1 – Modal `Uložené dokumenty` (obrázek 1)
- Bílý modal na šedém grid pozadí, hlavička `Uložené dokumenty` + teal kulaté X vpravo nahoře.
- Seznam řádků oddělených linkami:
  - `Průvodní dopis.pdf`, pod názvem šedě `PDF - 1,5 MB`; vpravo dvě malá orámovaná tlačítka s ikonami: stáhnout (zelená/modro-zelená ikona šipky dolů) a smazat (červená ikona koše).
  - `Moje portfolio.pdf`, pod názvem `PDF - 1,8 MB`; vpravo stejné ikony stahování a koše.
- Žádná další tlačítka v patičce.

### Stav 2 – Potvrzovací dialog `Smazání dokumentu` (obrázek 2)
- Modal `Smazání dokumentu` + teal X.
- Text `Opravdu si přejete smazat tento dokument?` a pod ním tučně název souboru `Průvodní dopis.pdf`.
- Patička: vlevo bílé tlačítko `Zrušit` (teal text), vpravo červené tlačítko `Smazat` (bílý text).

### Stav 3 – Potvrzení smazání (obrázek 3)
- Modal `Smazání dokumentu` + teal X.
- Uprostřed světle teal kruh s teal fajfkou.
- Text `Tento dokument byl smazán` (tučně název `Průvodní dopis.pdf`).
- Patička: teal tlačítko `Ok`.

## Uživatelský průběh (kroky)
1. V modulu příloh odpovědi uživatel klikne na `Výběr z uložených` → otevře se modal `Uložené dokumenty` se seznamem dříve uložených souborů (název, typ, velikost, ikony stáhnout / označit / smazat).
2. U dokumentu lze kliknout na ikonu stažení → soubor se stáhne (ikona šipky dolů).
3. U dokumentu klikne na ikonu koše → otevře se potvrzovací dialog `Smazání dokumentu` s otázkou `Opravdu si přejete smazat tento dokument?` a názvem souboru:
   - `Zrušit` (nebo X) → zavření dialogu, dokument zůstává.
   - `Smazat` → dokument se smaže → zobrazí se potvrzovací dialog `Tento dokument byl smazán` s názvem souboru → `Ok` → zavření a návrat do seznamu (dokument už v seznamu není).
4. Uživatel může dokument označit (ikona pro označení/vybrání – dle textu) a použít jako přílohu odpovědi.
5. Zavření modalu `Uložené dokumenty` křížkem X → zpět do odpovědi.

## Formuláře, pole a tabulky
- Seznam uložených dokumentů: název souboru, typ a velikost (`PDF - 1,5 MB`, `PDF - 1,8 MB`), akce ikonami (stáhnout, označit, smazat).
- Potvrzovací dialog: text otázky, název souboru, tlačítka `Zrušit` / `Smazat`.
- Informační dialog: hlášení `Tento dokument byl smazán`, název souboru, tlačítko `Ok`.

## Pravidla a validace
- Uložené dokumenty se vážou k **profilu uchazeče**, ne k jednotlivé odpovědi (poznámka pro vývoj).
- Smazání vyžaduje potvrzení (`Opravdu si přejete smazat tento dokument?`) a je nevratné (poté `Tento dokument byl smazán`).
- Dokument zobrazuje typ a velikost; přílohy mají limit 2 MB (viz `detail-odpovedi` – hint `Přidávejte soubory do 2 MB - PDF,JPG,D`), reálné dokumenty jsou 1,5 MB a 1,8 MB.

## Navigace a vazby
- Vstup: modul `Přílohy a zpráva` v odpovědi (`detail-odpovedi`) → odkaz `Výběr z uložených`.
- Modaly: `Uložené dokumenty` → `Smazání dokumentu` (potvrzení) → `Smazání dokumentu` (hotovo).
- Související stránka: `Proces odeslání odpovědi` (`/books/odpoved/page/proces-odeslani-odpovedi`).
- Po `Ok` návrat do seznamu uložených dokumentů / do odpovědi.

## Data a entity
- **Uložený dokument:** název (`Průvodní dopis.pdf`, `Moje portfolio.pdf`), typ (`PDF`), velikost (`1,5 MB`, `1,8 MB`), vlastník (profil uchazeče), stav označení/vybrání.
- **Příloha odpovědi:** vazba na vybraný uložený dokument nebo nově nahraný soubor.

## Obrázky (co na nich skutečně je)
1. **Uložené dokumenty** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/KdVimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/KdVimage.png
   - Modal `Uložené dokumenty`: dva řádky `Průvodní dopis.pdf` (`PDF - 1,5 MB`) a `Moje portfolio.pdf` (`PDF - 1,8 MB`), u každého dvě tlačítka ikon (stáhnout, koš), X v záhlaví.
   - Potvrzuje text (seznam uložených dokumentů s názvem, velikostí a ikonami pro stažení, označení a smazání). Drobnost: na obrázku jsou vidět 2 ikony (stáhnout, smazat); ikona pro „označení“ není vizuálně zřetelná (možná klik na řádek nebo skrytá).
2. **Smazání dokumentu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/3ROimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/3ROimage.png
   - Dialog `Smazání dokumentu`: `Opravdu si přejete smazat tento dokument?`, `Průvodní dopis.pdf`, tlačítka `Zrušit` / `Smazat` (červené).
   - Potvrzuje text.
3. **Smazání dokumentu – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/yrAimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yrAimage.png
   - Dialog `Smazání dokumentu`: fajfka v kruhu, `Tento dokument byl smazán`, `Průvodní dopis.pdf`, tlačítko `Ok`.
   - Potvrzuje text.

## Rozpory a otevřené otázky
- Text u seznamu zmiňuje „ikonami pro stažení, označení a smazání“; screenshot ukazuje jen dvě tlačítka (stáhnout, koš) – ikona „označení“ není zřetelná, není popsáno, jak se dokument vybere/označí pro použití v odpovědi.
- Není popsáno, co se stane s dokumentem po smazání, pokud je právě použitý jako příloha rozečtené odpovědi.
- Chybí screenshot samotného modulu `Přílohy a zpráva` s uploadem (je na `detail-odpovedi`).
- Dialog pro smazání i potvrzení mají stejný titulek `Smazání dokumentu`.
- Text neřeší oprávnění (zda lze mazat jen vlastní dokumenty) ani limit počtu/velikosti uložených dokumentů.

## Poznámka pro kroková vizualizace
- `Odpověď → Modul Přílohy a zpráva → Klik „Výběr z uložených“ → Modal Uložené dokumenty`.
- `Uložené dokumenty → Klik ikona stáhnout → Stažení souboru`.
- `Uložené dokumenty → Klik ikona koš → Dialog Smazání dokumentu (potvrzení) → „Zrušit“ → zpět do seznamu` / `„Smazat“ → Dialog Tento dokument byl smazán → „Ok“ → Seznam bez dokumentu`.
- `Uložené dokumenty → Výběr/označení dokumentu → Použití jako příloha odpovědi`.
- `Uložené dokumenty → Klik X → Zpět do odpovědi`.

## Tooling potřeba v Atrium
- Knihovna dokumentů vázaná na profil uchazeče (název, typ, velikost, akce stažení/smazání/vybrání).
- Vícekrokový confirm flow (akce → potvrzení → success hlášení) s tlačítky Zrušit/Smazat/Ok.
- Napojení na upload a přílohy odpovědi.
