# Výběr existujícího účtu

- **ID:** `admin/ucetnictvi/vyber-existujiciho-uctu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vyber-existujiciho-uctu
- **Důvěryhodnost:** střední – text stručně popisuje seznam účtů, vložení účtu do formuláře a vybraný účet; screenshoty ukazují průběh (formulář s odkazem → vyplněné pole účtu s křížkem → modal Výběr účtu se dvěma účty), ale text u „Vybraný účet“ popisuje obsah, který odpovídá spíše modalu se dvěma řádky (FIO a Komerční banka), a primární tlačítko je „Pokračovat“ (oproti „Převystavit fakturu“ na stránce Převystavení a dobropis).

## Shrnutí
**Výběr bankovního účtu** pro vrácení částky u dobropisu. Otevírá se z formuláře **Vystavení dobropisu** odkazem **„Vybrat z existujících účtů“**. Uživatel vybere uložený bankovní účet (číslo účtu, označení/název banky), systém jej vloží do pole „Číslo účtu“ ve formuláři dobropisu; vybraný účet lze z pole odebrat křížkem.

## Aktéři a oprávnění
- **Admin / účetní** v Účetnictví, který vystavuje dobropis s vrácením částky na bankovní účet – vybírá z existujících (uložených) účtů.
- Ostatní role nemají přístup.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
1. **Formulář Vystavit dobropis – odkaz na výběr účtu** (obr. 1, `ucet-vyber-okno-01.png`):
   - Modal **„Vystavit dobropis (Vrácení/Snížení částky)“** (stejný formulář jako na stránce Převystavení a dobropis):
     - Členství: Možný odpočet 9 678,79 Kč | Původní částka 9 678,79 Kč; input 9 678,79 | Kč odpočítat; checkbox „Maximální možný odpočet“ (zaškrtnutý).
     - ActiBony: Původní částka 12 100 Kč | Možný odpočet 12 100 Kč; input 12 100 | Kč odpočítat; checkbox „Maximální možný odpočet“ (zaškrtnutý).
     - Toggle „Zároveň s dobropisem vrátíme vybranou částku“ zapnutý (teal).
     - Segmentované tlačítko **„Číslo účtu“** (vybrané) | **„Platební brána“** (neaktivní).
     - Pole **Číslo účtu** (prázdný input) a **Kód banky** (select s šipkou), checkbox **„Uložit tento účet“** (nezaškrtnutý), teal odkaz **„Vybrat z existujících účtů“**.
     - Patička: **Zpět** a **Pokračovat** (teal).
2. **Formulář s vybraným účtem** (obr. 2, `ucet-vyber-okno-02.png`):
   - Stejný formulář, ale pole **Číslo účtu** je vyplněné hodnotou **„2021236548792041/2010“** a na pravém konci pole je **křížek ×** pro odebrání účtu; pole „Kód banky“ zmizelo (je součástí čísla účtu / doplněno z výběru). Odkaz „Vybrat z existujících účtů“ zůstává. Tlačítka Zpět / Pokračovat.
3. **Modal Výběr účtu** (obr. 3, `ucet-vyber-okno-03.png`):
   - Malý bílý modal s titulkem **„Výběr účtu“** a kulatým teal × vpravo nahoře.
   - Dva řádky (klikací položky oddělené linkou):
     - **„2021236548792041/2010“** (tučněji) s šedým podtitulkem **„FIO“**.
     - **„100 - 236548792041/0100“** (tučněji) s šedým podtitulkem **„Komerční banka“**.

## Uživatelský průběh (kroky)
1. Admin ve formuláři **Vystavit dobropis** (sekce Číslo účtu) klikne na odkaz **„Vybrat z existujících účtů“** → otevře se modal **„Výběr účtu“** se seznamem uložených účtů (číslo + označení/název banky).
2. Admin klikne na řádek účtu (např. `2021236548792041/2010` – FIO) → systém vloží účet do pole **Číslo účtu** ve formuláři dobropisu (zobrazí se hodnota `2021236548792041/2010` s křížkem ×).
3. Pokud chce účet změnit, klikne znovu na „Vybrat z existujících účtů“ → modal se znovu otevře → vybere jiný účet (např. `100 - 236548792041/0100` – Komerční banka).
4. Pokud chce účet odebrat, klikne na **×** v poli Číslo účtu → pole se vyprázdní (a pravděpodobně se vrátí Kód banky/validace e-mailu – viz související stránka).
5. Klik **×** v modalu Výběr účtu nebo mimo → zavření bez změny.
6. Klik **Zpět** → návrat na předchozí krok dobropisu; klik **Pokračovat** → pokračuje k potvrzení dobropisu (viz Převystavení a dobropis).

## Formuláře, pole a tabulky
- **Modal Výběr účtu**: seznam účtů – řádky s číslem účtu (formát `číslo/kód` nebo `předčíslí - číslo/kód`) a názvem banky (FIO, Komerční banka); bez vyhledávacího pole a bez tlačítek v patičce (jen ×).
- **Pole Číslo účtu ve formuláři dobropisu**: textový input; po výběru zobrazí číslo účtu a tlačítko × pro vymazání.
- **Kód banky**: select, zobrazuje se při ručním zadání účtu (ve stavu bez vybraného existujícího účtu).
- **Checkbox „Uložit tento účet“** – uložení ručně zadaného účtu (v obr. 1 nezaškrtnutý; po výběru existujícího účtu se nezobrazuje).
- **Odkaz „Vybrat z existujících účtů“** – otevření modalu.

## Pravidla a validace
- Vybírat lze pouze z předem uložených existujících účtů.
- Vybraný účet se propíše do formuláře jako číslo účtu; lze jej jedním kliknutím (×) odebrat.
- Pokud účet ve formuláři chybí/je smazán, objeví se povinné pole **Email \*** s hláškou (viz Převystavení a dobropis, obr. 8).
- Výběr existujícího účtu nahrazuje ruční zadání Číslo účtu + Kód banky.
- Není popsán zdroj/počet existujících účtů, řazení ani validace formátu čísla účtu.

## Navigace a vazby
- Vstup: **Převystavení a dobropis** → formulář Vystavit dobropis → odkaz **Vybrat z existujících účtů**.
- Z modalu zpět do formuláře dobropisu (vybraný účet vložen).
- Související stránky: **Převystavení a dobropis**, **Doklady**.

## Data a entity
- **Existující bankovní účet**: číslo účtu (`2021236548792041/2010`, `100 - 236548792041/0100`), označení/název banky (FIO, Komerční banka).
- **Dobropis**: odpočty členství/ActiBonů, toggle vrácení částky, číslo účtu, kód banky, uložení účtu.
- **Firma/odběratel**: účet pro vrácení částky (implicitně).

## Obrázky (co na nich skutečně je)
1. **Výběr existujícího účtu – seznam** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-vyber-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-vyber-okno-01.png
   - Formulář Vystavit dobropis s prázdným polem Číslo účtu a odkazem „Vybrat z existujících účtů“, tlačítka Zpět / Pokračovat (ne „Převystavit fakturu“). Nezobrazuje samotný seznam účtů – přesnější by bylo „formulář před výběrem“. Text „Seznam účtů“ popisuje spíš obr. 3.
2. **Výběr existujícího účtu – vyplněno** – `.../2026-11/ucet-vyber-okno-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-vyber-okno-02.png
   - Pole Číslo účtu vyplněné `2021236548792041/2010` s křížkem ×, Kód banky není vidět, odkaz „Vybrat z existujících účtů“, Zpět / Pokračovat. Potvrzuje text (vložený účet lze odebrat křížkem).
3. **Výběr existujícího účtu – detail** – `.../2026-11/ucet-vyber-okno-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-vyber-okno-03.png
   - Modal „Výběr účtu“ se dvěma položkami: `2021236548792041/2010` / FIO a `100 - 236548792041/0100` / Komerční banka. Potvrzuje text (číslo účtu, označení FIO, název banky).

## Rozpory a otevřené otázky
- Text nadpisu **„Seznam účtů“** u obr. 1 popisuje „co je vidět: číslo účtu, označení (FIO) a název banky u každého účtu“ – to je ale na obr. 3 (modal), obr. 1 je formulář s odkazem.
- Text **„Vybraný účet: Co je vidět: číslo účtu, FIO a číslo/Kód banky (Komerční banka)“** míří zřejmě na řádky v modalu (dva účty, FIO a Komerční banka), ne na „vybraný účet“ v podobě formuláře (obr. 2).
- Primární tlačítko formuláře je zde **„Pokračovat“**, na stránce Převystavení a dobropis (stejný formulář) **„Převystavit fakturu“** – nekonzistentní label mezi iterationmi.
- Po výběru účtu z modalu se skrývá pole „Kód banky“ a checkbox „Uložit tento účet“ (na obr. 2 nejsou) – není dokumentováno, zda je to pravidlo.
- Není popsáno, kde se existující účty spravují (odkud se plní seznam) ani zda jsou vázané na firmu/odběratele.
- Chybí chování při prázdném seznamu účtů a validace vstupu.

## Poznámka pro krokovou vizualizaci
- `Formulář Vystavit dobropis (toggle vrátíme částku ON, záložka Číslo účtu)` → `Klik „Vybrat z existujících účtů“` → `Modal Výběr účtu (seznam: 2021236548792041/2010 – FIO; 100 - 236548792041/0100 – Komerční banka)` → `Klik řádek účtu` → `Formulář s vyplněným Číslo účtu + × (Kód banky skryt)` → `Klik × → pole prázdné (zpět k ručnímu zadání / Email validaci)`; `Klik Vybrat znovu → změna účtu`; `Klik Pokračovat → Potvrzení dobropisu`.

## Tooling potřeba v Atrium
- Model uložených bankovních účtů (číslo účtu, banka/označení) a picker modal s návratem hodnoty do formuláře.
- Formulářová komponenta s polem, které umí zobrazit vybranou hodnotu + clear (×) a podmíněně skrýt související pole (Kód banky / Uložit účet / Email).
- Návaznost na validaci povinného e-mailu při chybějícím účtu a na potvrzovací krok dobropisu.
