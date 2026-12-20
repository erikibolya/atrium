# Výběr existujícího účtu

- **ID:** `admin/inzerenti-vap/vyber-existujiciho-uctu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vyber-existujiciho-uctu
- **Důvěryhodnost:** střední (text je krátký + 3 screenshoty/contact sheet; popisky v textu jsou mírně posunuté vůči obsahu screenshotů)

## Shrnutí
Stránka dokumentuje **výběr bankovního účtu pro vrácení částky u dobropisu**. Otevírá se z formuláře **Vystavení dobropisu** odkazem **„Vybrat z existujících účtů“**. Zobrazí se dialog „Výběr účtu“ se seznamem uložených účtů (číslo účtu, označení FIO, název banky); vybraný účet se vloží do formuláře dobropisu, kde jej lze odebrat křížkem. Kontext: účetnictví konkrétního inzerenta, plná dokumentace v knize Účetnictví.

## Aktéři a oprávnění
- **Admin** – vybírá existující bankovní účet pro vrácení peněz u dobropisu.
- Oprávnění rolí nejsou řešena.

## Obrazovky a stavy
### 1. Seznam účtů – Obr. 1 (ucet-vyber-okno-01.png) – kontext formuláře
- Na Obr. 1 je ve skutečnosti **formulář „Vystavit dobropis (Vrácení/Snížení částky)“** s prázdnými poli: sekce Členství (Možný odpočet 9 678,79 Kč / Původní částka 9 678,79 Kč, input 9 678,79, Kč odpočítat, checkbox Maximální možný odpočet), ActiBony (Původní částka 12 100 Kč / Možný odpočet 12 100 Kč, input 12 100, Kč odpočítat, checkbox), toggle „Zároveň s dobropisem vrátíme vybranou částku“ (zapnuto), přepínač **Číslo účtu** (aktivní) | Platební brána (neaktivní), pole Číslo účtu (prázdné) a Kód banky (select), checkbox „Uložit tento účet“, odkaz **„Vybrat z existujících účtů“**, dole **Zpět** a **Pokračovat** (teal).

### 2. Vyplněný účet – Obr. 2 (ucet-vyber-okno-02.png)
- Stejný formulář, ale pole **Číslo účtu** je vyplněné hodnotou **2021236548792041/2010** a vpravo v poli je **křížek ×** pro odebrání účtu; pole Kód banky není vidět (skryté/změněné na vyplněný účet); pod polem je odkaz „Vybrat z existujících účtů“; dole **Zpět** a **Pokračovat** (teal).

### 3. Vybraný účet / dialog Výběr účtu – Obr. 3 (ucet-vyber-okno-03.png)
- Malý modal **„Výběr účtu“** s X (teal kolečko): dva řádky účtů:
  - **2021236548792041/2010** / šedě **FIO**
  - **100 - 236548792041/0100** / šedě **Komerční banka**
- Každý řádek = číslo účtu (tučně) + označení/název banky (šedě).

## Uživatelský průběh (kroky)
1. Admin je ve formuláři **Vystavit dobropis (Vrácení/Snížení částky)** (viz Převystavení a dobropis), přepínač Číslo účtu aktivní.
2. Klikne na odkaz **„Vybrat z existujících účtů“** → otevře se modal **„Výběr účtu“** se seznamem uložených účtů (číslo + označení FIO / název Komerční banka).
3. Klikne na účet → účet se vloží do formuláře (Číslo účtu = 2021236548792041/2010) → lze jej odebrat křížkem ×.
4. Klikne **Pokračovat** → přechod na potvrzení dobropisu (viz Převystavení a dobropis).
5. Zrušení: X / Zpět.

## Formuláře, pole a tabulky
- **Formulář dobropisu (kontext):** Členství (Možný odpočet, Původní částka, Kč odpočítat, Maximální možný odpočet), ActiBony (Původní částka, Možný odpočet, Kč odpočítat, Maximální možný odpočet), toggle „Zároveň s dobropisem vrátíme vybranou částku“, přepínač Číslo účtu / Platební brána, Číslo účtu, Kód banky, checkbox Uložit tento účet, odkaz Vybrat z existujících účtů, tlačítka Zpět / Pokračovat.
- **Dialog Výběr účtu:** řádky = číslo účtu (bold) + banka/označení (FIO, Komerční banka).
- **Vyplněný stav:** hodnota účtu v poli Číslo účtu + × pro vymazání.

## Pravidla a validace
- Vybírat lze jen z existujících (uložených) účtů; vybraný účet se vloží do pole Číslo účtu.
- Vybraný účet lze z formuláře odebrat křížkem (×).
- Číslo účtu se zobrazuje ve tvaru číslo/kód (2021236548792041/2010) nebo předčíslí - číslo/kód (100 - 236548792041/0100).
- Po výběru účtu je nutné pokračovat tlačítkem Pokračovat k potvrzení.

## Navigace a vazby
- Otevírá se z formuláře **Vystavení dobropisu** odkazem **„Vybrat z existujících účtů“** (stránka Převystavení a dobropis).
- Související: **Převystavení a dobropis**, **Doklady**, kniha Účetnictví.

## Data a entity
- **Bankovní účet:** číslo účtu, označení (FIO), název banky (Komerční banka).
- **Dobropis / formulář vrácení:** vybraný účet, částka k odpočtu.

## Obrázky (co na nich skutečně je)
1. **Výběr existujícího účtu – seznam** — `.../2026-11/ucet-vyber-okno-01.png` — ve skutečnosti formulář Vystavit dobropis s prázdným Číslo účtu, Kód banky, odkazem „Vybrat z existujících účtů“, Zpět / Pokračovat. **Název obrázku vs obsah**: nejde o seznam účtů, ale o výchozí formulář.
2. **Výběr existujícího účtu – vyplněno** — `.../2026-11/ucet-vyber-okno-02.png` — formulář s vyplněným Číslem účtu „2021236548792041/2010“ a křížkem × pro odebrání, odkaz Vybrat z existujících účtů, Zpět / Pokračovat. Potvrzuje text (stav vyplněného účtu).
3. **Výběr existujícího účtu – detail** — `.../2026-11/ucet-vyber-okno-03.png` — malý modal „Výběr účtu“ s účty „2021236548792041/2010 / FIO“ a „100 - 236548792041/0100 / Komerční banka“. Potvrzuje text (seznam účtů vpravo/detail).

## Rozpory a otevřené otázky
- **Popisky vs obsah screenshotů:** text oddíl „Seznam účtů“ popisuje „číslo účtu, označení (FIO) a název banky u každého účtu“ – to odpovídá Obr. 3 (modal Výběr účtu), ale Obr. 1 je prázdný formulář. Oddíl „Vybraný účet“ popisuje „číslo účtu, FIO a číslo/Kód banky (Komerční banka)“ – opět jde o řádky v modalu Obr. 3. Obr. 2 je „Vyplněný účet“ (vložený do formuláře).
- V Obr. 2 není vidět pole Kód banky (oproti Obr. 1), pravděpodobně se po vložení existujícího účtu skryje nebo je nahrazeno křížkem.
- Text zmiňuje „Vybrat z existujících účtů“ jako odkaz ve formuláři – potvrzeno na Obr. 1 a 2.

## Poznámka pro krokovou vizualizaci
- `Formulář Vystavit dobropis (Číslo účtu)` → klik odkaz **Vybrat z existujících účtů** → `Modal Výběr účtu` (seznam: 2021236548792041/2010 – FIO; 100 - 236548792041/0100 – Komerční banka) → klik účet → `Formulář dobropisu – vyplněný účet` (číslo účtu v poli + × pro odebrání) → `Pokračovat` → potvrzení dobropisu.
- `Formulář – vyplněný účet` → × → zpět na `Formulář – prázdný účet`.
- `Modal Výběr účtu` → X → zpět na formulář.

## Tooling potřeba v Atrium
- Propojení modalu pro výběr existující entity (seznam řádků: primární hodnota + šedý podtitul) s formulářem, vkládání hodnoty do pole a clear tlačítko ×.
- Model uložených bankovních účtů firmy napojený na formulář dobropisu.
