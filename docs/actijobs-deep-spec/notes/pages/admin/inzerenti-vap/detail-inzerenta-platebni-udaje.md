# Detail inzerenta – Platební údaje

- **ID:** `admin/inzerenti-vap/detail-inzerenta-platebni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-platebni-udaje
- **Důvěryhodnost:** vysoká (text + 12 přehledných screenshotů dialogů; text sám přiznává překlep v potvrzení a vzorovou hodnotu ABC a.s.)

## Shrnutí
Platební údaje jsou součástí detailu inzerenta; tato stránka dokumentuje **dialogy pro přidání a smazání bankovního účtu** firmy. Přidání podporuje dvě varianty zadání (Číslo účtu + Kód banky, nebo IBAN), validuje formát, kontroluje duplicitu napříč firmami, ukazuje potvrzení s dopočteným SWIFT/IBAN a výsledek. Smazání vyžaduje zaškrtnutí potvrzení.

## Aktéři a oprávnění
- **Admin** – přidává a maže bankovní účty firmy v detailu inzerenta.
- **Firma / inzerent** – vlastník bankovních účtů (účet je evidován u firmy).
- Oprávnění mezi rolemi adminu nejsou řešena.

## Obrazovky a stavy
### 1. Přidání účtu – číslo účtu (Obr. 1)
- Modal **„Přidat bankovní účet“** s kulatým teal X vpravo nahoře.
- Nahoře přepínač dvou dlaždic: **Číslo účtu** (aktivní, bledě teal) | **IBAN** (bílá).
- Pole: **Číslo účtu** (textové) a **Kód banky** (select s šipkou).
- Dole tlačítka **Zrušit** (bílé) a **Pokračovat** (teal).

### 2. Přidání účtu – chyba formátu čísla (Obr. 2)
- Červený rámeček kolem pole Číslo účtu + červený text pod polem „Číslo účtu není ve správném formátu.“

### 3. Přidání účtu – vyplněné číslo (Obr. 3)
- Číslo účtu „2900480379“, Kód banky „2010“; tlačítko Pokračovat aktivní.

### 4. Přidání účtu – IBAN (Obr. 4)
- Přepínač **IBAN** aktivní, jediné pole **IBAN** (prázdné).

### 5. Přidání účtu – neplatný IBAN (Obr. 5)
- Hodnota „CZ“ v poli IBAN, červený rámeček + červený text „IBAN není ve správném formátu.“

### 6. Přidání účtu – vyplněný IBAN (Obr. 6)
- IBAN „CZ1820100000002900480379“; Pokračovat aktivní.

### 7. Přidání účtu – duplicita (Obr. 7)
- Vyplněné číslo účtu 2900480379, kód banky 2010; pod poli červený pruh s (!) „**Účet je již používán**“ / „Tento účet je evidován u firmy ABC s.r.o.“; tlačítko Pokračovat je zesvětlené (neaktivní).

### 8. Přidání účtu – potvrzení (Obr. 8)
- Text „Opravdu chcete firmě toto firmě přidat nový bankovní účet ?“ (duplicitní „firmě toto firmě“), jméno firmy „Google Czech Republic s.r.o.“ (tučně).
- Řádky: Název účtu `-`, Číslo účtu: `2900480379/2010`, SWIFT: `TATBCZPPXXX`, IBAN: `CZ1820100000002900480379`.
- Tlačítka **Zrušit** a **Přidat** (teal).

### 9. Přidání účtu – hotovo (Obr. 9)
- Zelená fajfka v kruhu, „Této firmě byl úspěšně přidán nový bankovní účet“ / „Google Czech Republic s.r.o.“, stejné řádky účtu, tlačítko **Ok** (teal).

### 10. Smazání účtu – nepotvrzeno (Obr. 10)
- Modal **„Smazat bankovní účet“** s X: „Opravdu si přejete smazat tento bankovní účet?“.
- Řádky: Název účtu „Google Czech Republic s.r.o.“, Číslo účtu: 2900480379/2010, SWIFT: TATBCZPPXXX, IBAN: CZ1820100000002900480379.
- Žlutý checkbox „Potvrzuji, že chci smazat bankovní účet“ s oranžovým výstražným trojúhelníkem vpravo; tlačítka **Ponechat** (bílé) a **Smazat** (bledě růžové = neaktivní).

### 11. Smazání účtu – potvrzeno (Obr. 11)
- Checkbox zaškrtnutý, tlačítko **Smazat** aktivní (červené).

### 12. Smazání účtu – hotovo (Obr. 12)
- Zelená fajfka, „Tento bankovní účet byl smazán“, řádky účtu, tlačítko **Ok**.

## Uživatelský průběh (kroky)
1. Admin v detailu inzerenta otevře platební údaje → klikne na přidání bankovního účtu → modal **Přidat bankovní účet**.
2. **Větev číslo účtu:** ponechá přepínač „Číslo účtu“ → vyplní Číslo účtu a vybere Kód banky → **Pokračovat**.
   - Chyba formátu → červeně „Číslo účtu není ve správném formátu.“
   - Duplicita → červený pruh „Účet je již používán / Tento účet je evidován u firmy ABC s.r.o.“, Pokračovat neaktivní.
3. **Větev IBAN:** přepne na „IBAN“ → vyplní IBAN → **Pokračovat**.
   - Chyba formátu → červeně „IBAN není ve správném formátu.“
   - Duplicita → stejný červený pruh.
4. Validní & unikátní účet → přejde na **potvrzení** „Opravdu chcete firmě toto firmě přidat nový bankovní účet?“ s rekapitulací (Název účtu, Číslo účtu, SWIFT, IBAN) → **Přidat** → výsledek „Této firmě byl úspěšně přidán nový bankovní účet“ + **Ok**.
5. **Smazání:** u existujícího účtu klik Smazat → dialog „Opravdu si přejete smazat tento bankovní účet?“ s údaji účtu → zaškrtnout „Potvrzuji, že chci smazat bankovní účet“ (tlačítko Smazat se aktivuje) → **Smazat** → výsledek „Tento bankovní účet byl smazán“ + Ok.
6. Zrušení: **Zrušit** / **Ponechat** / X zavře dialog bez akce.

## Formuláře, pole a tabulky
- **Přepínač:** Číslo účtu | IBAN.
- **Pole (číslo účtu):** Číslo účtu, Kód banky (select).
- **Pole (IBAN):** IBAN.
- **Potvrzení přidání:** Název účtu, Číslo účtu (formát číslo/kód), SWIFT, IBAN; tlačítka Zrušit / Přidat.
- **Potvrzení smazání:** Název účtu, Číslo účtu, SWIFT, IBAN; checkbox Potvrzuji, že chci smazat bankovní účet; tlačítka Ponechat / Smazat.
- **Výsledky:** text + údaje účtu + Ok.

## Pravidla a validace
- Účet lze zadat buď **číslem účtu a kódem banky**, nebo **IBAN**.
- **Formát čísla účtu i IBAN se validuje** (chybové hlášky výše).
- **Duplicitní účet nelze přidat**; systém ukáže, u které firmy je již evidován (v mockupu ABC s.r.o.).
- **Smazání je nutné potvrdit zaškrtnutím** (tlačítko Smazat aktivní až po zaškrtnutí).
- Potvrzení přidání obsahuje překlep „firmě toto firmě“.
- Z čísla účtu + kódu banky se dopočítá SWIFT (TATBCZPPXXX) a IBAN (CZ1820100000002900480379).

## Navigace a vazby
- Související: Detail inzerenta – Stavy, **Detail inzerenta – Fakturační údaje**.
- Obrazovka je součástí detailu inzerenta (platební údaje).

## Data a entity
- **Bankovní účet:** název účtu, číslo účtu, kód banky, SWIFT, IBAN; vazba na firmu (Google Czech Republic s.r.o.); duplicita napříč firmami (ABC s.r.o.).

## Obrázky (co na nich skutečně je)
1. **Přidat bankovní účet – číslo účtu** — `.../2026-12/inzr-platebni-novy-cislo.png` — modal Přidat bankovní účet, přepínač Číslo účtu/IBAN, pole Číslo účtu + Kód banky, Zrušit / Pokračovat. Potvrzuje text.
2. **Přidat bankovní účet – neplatné číslo** — `.../2026-12/inzr-platebni-novy-chyba-cislo.png` — červený rámeček + „Číslo účtu není ve správném formátu.“ Potvrzuje text.
3. **Přidat bankovní účet – vyplněné číslo** — `.../2026-12/inzr-platebni-novy-vyplneno-cislo.png` — 2900480379 / 2010, Pokračovat aktivní. Potvrzuje text.
4. **Přidat bankovní účet – IBAN** — `.../2026-12/inzr-platebni-novy-iban.png` — přepínač IBAN, pole IBAN. Potvrzuje text.
5. **Přidat bankovní účet – neplatný IBAN** — `.../2026-12/inzr-platebni-novy-chyba-iban.png` — hodnota CZ, červený rámeček + „IBAN není ve správném formátu.“ Potvrzuje text.
6. **Přidat bankovní účet – vyplněný IBAN** — `.../2026-12/inzr-platebni-novy-vyplneno-iban.png` — CZ1820100000002900480379, Pokračovat aktivní. Potvrzuje text.
7. **Přidat bankovní účet – duplicita** — `.../2026-12/inzr-platebni-novy-duplicita.png` — červený pruh „Účet je již používán“ / „Tento účet je evidován u firmy ABC s.r.o.“, Pokračovat neaktivní. Potvrzuje text.
8. **Přidat bankovní účet – potvrzení** — `.../2026-12/inzr-platebni-novy-potvrzeni.png` — „Opravdu chcete firmě toto firmě přidat nový bankovní účet ?“, Google Czech Republic s.r.o., Název účtu -, Číslo účtu 2900480379/2010, SWIFT TATBCZPPXXX, IBAN CZ1820100000002900480379, Zrušit / Přidat. Potvrzuje text.
9. **Přidat bankovní účet – hotovo** — `.../2026-12/inzr-platebni-novy-hotovo.png` — „Této firmě byl úspěšně přidán nový bankovní účet“, údaje účtu, Ok. Potvrzuje text.
10. **Smazat bankovní účet – nepotvrzeno** — `.../2026-12/inzr-platebni-smazat-ne.png` — „Opravdu si přejete smazat tento bankovní účet?“, údaje, nezaškrtnutý checkbox „Potvrzuji, že chci smazat bankovní účet“, Ponechat / Smazat (neaktivní). Potvrzuje text.
11. **Smazat bankovní účet – potvrzeno** — `.../2026-12/inzr-platebni-smazat-ano.png` — checkbox zaškrtnutý, Smazat aktivní (červené). Potvrzuje text.
12. **Smazat bankovní účet – hotovo** — `.../2026-12/inzr-platebni-smazat-hotovo.png` — „Tento bankovní účet byl smazán“, údaje, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text přiznává překlep v potvrzení („firmě toto firmě“) i vzorovou firmu ABC a.s. v dialogu duplicity – screenshoty to potvrzují.
- Text popisuje „Přidání účtu – číslo účtu“ se dvěma stavy (chyba, vyplněno), IBAN obdobně; vše sedí.
- Není popsáno, kde přesně se v detailu inzerenta platební údaje zobrazují (seznam existujících účtů) – tato stránka dokumentuje jen dialogy.
- Není vysvětleno, proč se v potvrzení zobrazuje pole „Název účtu“ s hodnotou „-“ (pravděpodobně volitelné pojmenování účtu).

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → Platební údaje → `Přidat bankovní účet` → volba `Číslo účtu` / `IBAN`.
- `Číslo účtu` → zadat číslo + Kód banky → validace → chyba (`Číslo účtu není ve správném formátu.`) | duplicita (`Účet je již používán` – firma ABC s.r.o.) | OK → `Pokračovat`.
- `IBAN` → zadat IBAN → validace → chyba (`IBAN není ve správném formátu.`) | duplicita | OK → `Pokračovat`.
- `Pokračovat` → `Potvrzení přidání účtu` (rekapitulace vč. SWIFT/IBAN) → `Přidat` → `Hotovo: Této firmě byl úspěšně přidán nový bankovní účet` → Ok.
- `Existující účet` → `Smazat bankovní účet` → potvrzení s checkboxem (bez zaškrtnutí neaktivní) → `Smazat` → `Hotovo: Tento bankovní účet byl smazán` → Ok.
- `Zrušit` / `Ponechat` / X → zavření bez změny.

## Tooling potřeba v Atrium
- Modal s přepínačem segmentovaných dlaždic (Číslo účtu / IBAN), podmíněnými poli, inline validací (červený rámeček + text) a inline chybovým pruhem pro duplicitu.
- Potvrzovací dialog s rekapitulací (label–hodnota) a dopočtenými poli (SWIFT, IBAN).
- Destruktivní dialog s potvrzovacím checkboxem blokujícím tlačítko a výsledkový modal (fajfka + Ok).
