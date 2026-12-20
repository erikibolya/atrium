# Profese – Výpis a hierarchie

- **ID:** `admin/nastaveni-O0t/profese-vypis-a-hierarchie`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vypis-a-hierarchie
- **Důvěryhodnost:** vysoká – 4 screenshoty pokrývají první, druhou a třetí úroveň i prázdný stav a přesně odpovídají textu (včetně detailů admin shellu); drobné nejasnosti u funkce ikony lupy a mockup dat.

## Shrnutí
Výpis číselníku profesí a kategorií v `Nastavení → Datové zdroje → Profese`. Kategorie tvoří hierarchii (1. úroveň = hlavní kategorie se složkou, 2. úroveň = podkategorie, 3. úroveň = profese s ikonou osoby). Nahoře je vyhledávání `Hledat položku` a filtr `Skrýt nepublikované`, přepínač země, tlačítko `+ Přidat položku`, dole tlačítko `Řazení`.

## Aktéři a oprávnění
- Přihlášený admin v sekci Nastavení (`Nastavení · Datové zdroje · Profese`).
- Může: procházet úrovněmi klikem na řádek, filtrovat vyhledáváním, skrýt/zobrazit nepublikované, přepnout zemi, přidat položku (`+ Přidat položku` / ikona `+`), řadit (`Řazení`), kliknout na lupu u řádku. Konkrétní omezení práv nejsou uvedena.

## Obrazovky a stavy
**Společný admin shell (obr. 1–4):**
- Topbar: vlevo teal text `Logo napis`, vpravo odkazy `Oznámení` a `Odhlášení`.
- Levá navigace (bílá, teal text): Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví (bez diakritiky), Promo kódy, Zprávy, Služby, dole aktivní `Nastavení` (plný teal pruh, bílý tučný text).
- Obsah: breadcrumb `Nastavení · Datové zdroje · Profese` (Nastavení a Datové zdroje teal odkazy, Profese tučně tmavě).
- Šedý panel filtrů: bílé pole `Hledat položku` (placeholder), pod ním zaškrtnuté pole `Skrýt nepublikované` (teal fajfka).
- Bílá karta: řádek přepínače země – slovenská vlajka, text `Slovensko`, vpravo chevron dolů (dropdown).
- Dole v kartě centrované bílé outline tlačítko `Řazení` s teal ikonou šipek nahoru/dolů.

**1. úroveň (obr. 1 `inzr-profese-vypis.png`):**
- Po řádku země následuje vlevo teal tlačítko `+ Přidat položku`.
- Seznam kategorií: řádky oddělené linkou, vlevo teal outline ikona složky, teal tučný název kategorie, pod ním šedý popisek s příklady profesí (oddělené čárkou), vpravo bílé čtvercové tlačítko s teal lupou.
  - `Administrativa` – Recepční ve firmě, Asistent manažera, Pracovník back office
  - `Bankovnictví` – Osobní bankéř, Hypoteční specialista, Směnárník
  - `Doprava` – Řidič autobusu, Kurýr, Dispečer letecké dopravy
  - `Hutnictví` – Hutník, Kovář, Mistr hutní výroby

**2. úroveň (obr. 2 `inzr-profese-vypis-2.png`):**
- Nad seznamem místo tlačítka `+ Přidat položku` řada drobečkové navigace: bílé tlačítko s ikonou domu, bílé tlačítko/chip `✓ Administrativa` (s fajfkou), teal čtvercové tlačítko `+`.
- Seznam podkategorií se stejnou strukturou (ikona složky, teal název, šedý popisek příkladů, vpravo lupa):
  - `Asistenti a sekretáři ve firmách` – Recepční ve firmě, Asistent manažera, Pracovník back office
  - `Ekonomicko-administrativní práce` – Osobní bankéř, Hypoteční specialista, Směnárník
  - `Management v administrativě` – Řidič autobusu, Kurýr, Dispečer letecké dopravy
  - `Organizačně-administrativní práce` – Hutník, Kovář, Mistr hutní výroby
- Dole `Řazení`.

**3. úroveň (obr. 3 `inzr-profese-vypis-3.png`):**
- Drobečková řada: tlačítko s domem, chip `↑ Administrativa` (se šipkou nahoru/zpět), chip `✓ Asistenti a sekretáři ve firmách`, teal `+`.
- Seznam profesí: vlevo tmavá outline ikona osoby, tmavý tučný název, vpravo bílé tlačítko s teal lupou. Položky: `Asistent manažera`, `Asistent v kanceláři`, `Asistent realitního makléře`. Dole `Řazení`.

**Prázdný stav (obr. 4 `inzr-profese-vypis-prazdny.png`):**
- Stejný shell, panel filtrů a řádek země `Slovensko`.
- V prázdné kartě uprostřed text `Přidej jednu nebo více kategorií/profesí` a pod ním centrované teal tlačítko `+ Přidat položku`. Chybí řada drobečkové navigace i `Řazení`.

## Uživatelský průběh (kroky)
1. Admin otevře `Nastavení → Datové zdroje → karta Profese` → zobrazí se 1. úroveň výpisu (kategorie, obr. 1).
2. Do `Hledat položku` začne psát → seznam se filtruje (dle textu; konkrétní chování není na screenshotu).
3. Odškrtne/znovu zaškrtne `Skrýt nepublikované` → skryje/zobrazí nepublikované položky (výchozí stav je zaškrtnuto).
4. Klik na přepínač země (`Slovensko` + chevron) → změna jazyka/datové sady (v mockupu Slovensko).
5. Klik na řádek kategorie `Administrativa` → přechod na 2. úroveň (podkategorie) s drobečkovou navigací (obr. 2).
6. Klik na řádek podkategorie `Asistenti a sekretáři ve firmách` → přechod na 3. úroveň (profese, obr. 3).
7. Klik na chip `↑ Administrativa` nebo tlačítko s domem → návrat na vyšší úroveň / 1. úroveň.
8. Klik na tlačítko `+ Přidat položku` (1. úroveň / prázdný stav) nebo teal `+` v drobečkové řadě (2./3. úroveň) → otevře se dialog `Přidat položky` (Profese / Kategorie) – viz stránka Přidání.
9. Klik na lupu u řádku → akce není v textu vysvětlena (pravděpodobně vyhledání/otevření, nutno dohledat v jiné části zadání).
10. Klik na `Řazení` → změna pořadí položek (UI řazení není vyobrazeno).
11. Klik na profesi (3. úroveň) / kategorii → otevře se detail profese / detail kategorie (viz navazující stránky).
12. Prázdný stav: místo seznamu hláška `Přidej jednu nebo více kategorií/profesí` + `+ Přidat položku` → otevře se dialog Přidat položky.

## Formuláře, pole a tabulky
- **Vyhledávání:** `Hledat položku` (textový input, placeholder).
- **Filtr:** checkbox `Skrýt nepublikované` (výchozí zaškrtnuto).
- **Přepínač země:** dropdown s vlajkou a názvem (`Slovensko`) + chevron.
- **Drobečková navigace:** tlačítko domu, chipy úrovní (`Administrativa`, `Asistenti a sekretáři ve firmách`) s ikonami, `+`.
- **Seznam:** řádky s ikonou (složka = kategorie, osoba = profese), názvem (teal pro kategorie, tmavě pro profese), popiskem příkladů (jen kategorie), tlačítkem lupy vpravo.
- **Akce:** `+ Přidat položku` (teal), `+` (teal čtverec), `Řazení` (outline).

## Pravidla a validace
- Kategorie tvoří hierarchii; do kategorie se vstupuje kliknutím na řádek.
- Vyhledávání `Hledat položku` filtruje seznam.
- `Skrýt nepublikované` skrývá nepublikované položky.
- Přepínač země mění jazyk/datovou sadu (v mockupu Slovensko).
- Pořadí položek lze změnit tlačítkem `Řazení`.
- 1. úroveň = hlavní kategorie (ikona složky), 2. úroveň = podkategorie (ikona složky), 3. úroveň = profese (ikona osoby).

## Navigace a vazby
- Vstup: `Nastavení → Datové zdroje → karta Profese`; breadcrumb `Nastavení · Datové zdroje · Profese`.
- Klik na řádek → `Profese – Detail kategorie` / `Profese – Detail profese a aliasy`.
- `+ Přidat položku` / `+` → dialog `Přidat položky` (`Profese – Přidání profese nebo kategorie`).
- Související: `Profese`, `Profese – Detail profese a aliasy`, `Profese – Detail kategorie`, `Profese – Přidání profese nebo kategorie`.

## Data a entity
- **Kategorie / podkategorie:** název, ikona složky, seznam příkladů profesí, pořadí, stav publikace, země/jazyk.
- **Profese:** název, ikona osoby, pořadí, stav publikace, země/jazyk.
- **Země/datová sada:** Slovensko (vlajka SK) v mockupu.
- Konkrétní mock data: Administrativa → Asistenti a sekretáři ve firmách → Asistent manažera / Asistent v kanceláři / Asistent realitního makléře; Bankovnictví; Doprava; Hutnictví.

## Obrázky (co na nich skutečně je)
1. **Profese – výpis první úroveň** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vypis.png – celý admin shell, breadcrumb, panel `Hledat položku` + `Skrýt nepublikované` (zaškrtnuto), karta se zemí `Slovensko`, tlačítko `+ Přidat položku`, 4 kategorie s popisky a lupou, dole `Řazení`. Potvrzuje text a přidává přesné admin menu (10 položek) a vzhled řádků.
2. **Profese – výpis druhá úroveň** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-vypis-2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vypis-2.png – drobečková řada (dům, `✓ Administrativa`, `+`), 4 podkategorie s popisky (u 2.–4. jsou popisky zkopírované z jiných kategorií) a lupy, dole `Řazení`. Potvrzuje text; navíc ukazuje tvar drobečkové navigace (chip s fajfkou) a copy-paste chyby v popiscích.
3. **Profese – výpis třetí úroveň** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-vypis-3.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vypis-3.png – drobečková řada (dům, `↑ Administrativa`, `✓ Asistenti a sekretáři ve firmách`, `+`), tři profese s ikonou osoby a lupou, `Řazení`. Potvrzuje text; neobsahuje text „Výpis - třetí úroveń“ (ten je jen v poznámce k mockupu).
4. **Profese – prázdný stav** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-vypis-prazdny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vypis-prazdny.png – prázdná karta s hláškou `Přidej jednu nebo více kategorií/profesí` a teal tlačítkem `+ Přidat položku`; bez drobečkové řady a bez `Řazení`. Potvrzuje text.

## Rozpory a otevřené otázky
- **Copy-paste chyby v datech mockupu (obr. 2):** popisky příkladů u podkategorií `Ekonomicko-administrativní práce` (Osobní bankéř…), `Management v administrativě` (Řidič autobusu…) a `Organizačně-administrativní práce` (Hutník, Kovář…) jsou zřejmě převzaté z jiných kategorií 1. úrovně; text to nezmiňuje.
- Text zmiňuje název mockupu „Výpis - třetí úroveń“ s překlepem, na screenshotu ale žádný takový nadpis není (jen breadcrumb `Profese`).
- Text uvádí, že prázdný stav používá tykání `Přidej`, jinde je `Přidat` – na screenshotu potvrzeno (`Přidej…` vs `+ Přidat položku`).
- Není vysvětlena funkce ikony lupy u každého řádku (otevře detail? filtruje? hledá?).
- Není vyobrazeno UI pro `Řazení` (drag&drop, modal, režim?) ani pro přepínač země (seznam zemí).
- Není vyobrazen průběh vyhledávání (co se stane při nenalazení) ani chování `Skrýt nepublikované` na datech (všechny viditelné položky vypadají publikovaně).
- V mockupu je vybrána země `Slovensko`, ale všechny názvy jsou česky – datová nekonzistence mockupu.
- Odlišné zobrazení ikon: kategorie mají teal outline složku, profese tmavou outline osobu.

## Poznámka pro krokovou vizualizaci
- `Datové zdroje (rozcestník)` → klik `Profese` → `Výpis 1. úroveň (kategorie)`.
- `Výpis 1. úroveň` → klik řádek `Administrativa` → `Výpis 2. úroveň (podkategorie)`.
- `Výpis 2. úroveň` → klik řádek `Asistenti a sekretáři ve firmách` → `Výpis 3. úroveň (profese)`.
- `Výpis 2./3. úroveň` → klik `↑ Administrativa` / `Dům` → `Výpis 1. úroveň`.
- `Výpis (jakákoli úroveň)` → klik `+ Přidat položku` / `+` → `Dialog Přidat položky` → `Přidat profesi` / `Přidat kategorii`.
- `Výpis 3. úroveň` → klik profese → `Detail profese a aliasy`; `Výpis 1./2. úroveň` → klik kategorie → `Detail kategorie`.
- `Výpis prázdný` → `Přidej jednu nebo více kategorií/profesí` → `+ Přidat položku` → `Dialog Přidat položky`.
- `Výpis` → přepnutí země `Slovensko` → načtení datové sady země; `Výpis` → `Řazení` → změna pořadí.

## Tooling potřeba v Atrium
- Admin shell (topbar + levé menu s aktivní položkou) a breadcrumb.
- Hierarchický seznam s ikonami typu (složka/osoba), popiskem příkladů, hover/akčním tlačítkem lupy a drobečkovou navigací (chips + home + `+`).
- Panel filtrů: textové vyhledávání, checkbox `Skrýt nepublikované`, přepínač země s vlajkou.
- Prázdný stav s CTA a samostatná varianta bez `Řazení`.
- Akční tlačítka `+ Přidat položku`, `+`, `Řazení` a jejich vazby na dialogy.
- Model hierarchie kategorií a profesí (parent/child, pořadí, publikováno, země).
