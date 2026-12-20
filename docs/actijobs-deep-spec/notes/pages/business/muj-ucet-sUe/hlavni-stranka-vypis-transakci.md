# Hlavní stránka + výpis transakcí

- **ID:** `business/muj-ucet-sUe/hlavni-stranka-vypis-transakci`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/hlavni-stranka-vypis-transakci
- **Důvěryhodnost:** střední — 3 screenshoty dobře dokládají prázdný stav, stav s daty i samostatný výpis transakcí, ale text tvrdí „výpis všech transakcí s filtry“ (žádné filtry na screenshotu nejsou, jen stránkování) a čísla v mock screenshotu si matematicky neodpovídají.

## Shrnutí
Stránka popisuje Peněženku firemního účtu: aktuální zůstatek ActiBonů, souhrny ActiBonů a placených inzercí, přehled posledních transakcí a samostatný výpis všech transakcí. Tlačítko „Koupit ActiBony“ otevírá proces vytvoření objednávky na nákup ActiBonů.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (na screenshotech chip „frantisek.novak“). Vidí peněženku svého účtu.
- Nákup ActiBonů je vázán na práva („Může utrácet ActiBony“) a blokace (pozastavené členství/objednávky) řešené na stránce Proces nákupu ActiBonů.
- Nepřihlášený uživatel tyto obrazovky nevidí.

## Obrazovky a stavy
1. **Peněženka – bez dat** (`business-030-clean.png`): breadcrumb „ActiJobs - Účet - Peněženka“. Horní pruh (světle šedozelený) s textem „Aktuální zůstatek v peněžence je 0 AB“ a teal tlačítkem „+ Koupit ActiBony“. Dvě karty vedle sebe: „Souhrn ActiBonů“ (Zakoupených 0 AB, Získaných 0 AB, Využitých 0 AB, Zůstatek 0 AB) a „Souhrn placených inzercí“ (SILVER 0 AB, GOLD 0 AB, PLATINUM 0 AB, Celkem 0 AB). Karta „Transakce“: uprostřed „Nemáte žádné transakce“ a šedý podtitul „Zde najdete jednotlivé transakce zakoupených,získaných a využitých ActiBonů“. Patička: Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit. Hlavička: logo ActiJobs Business, chip „frantisek.novak“ + hamburger (bez zvonku).
2. **Peněženka – s daty** (`business-031-clean.png`): stejný layout. Horní pruh „Aktuální zůstatek v peněžence je 1 000 326 AB“ + „+ Koupit ActiBony“. „Souhrn ActiBonů“: Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB. „Souhrn placených inzercí“: SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, Celkem 10 123 523 AB. „Transakce“: 5 řádků, každý s názvem, datem „01.03.2024 - 06:30“, jménem „František Konopásek“ (červeně/magenta), vpravo částka AB s ikonou:
   - „Nákup ActiBonů“ — zelená „+“ ikona, „3 000 AB“
   - „Inzerce SILVER“ — červená „−“ ikona, „3 000 AB“
   - „ActiBony ke členství“ — zelená „+“ ikona, „3 000 AB“
   - „Inzerce SILVER“ — červená „−“ ikona, „3 000 AB“
   - „Inzerce SILVER“ — červená „−“ ikona, „3 000 AB“
   - Dole tlačítko „Zobrazit vše“ (ikona seznamu).
3. **Výpis transakcí** (`business-032-clean.png`): breadcrumb „ActiJobs - Účet - Peněženka - Transakce“. Karta se seznamem 10 řádků (stejné typy a hodnoty jako výše, každý „01.03.2024 - 06:30“, „František Konopásek“): Nákup ActiBonů (+3 000 AB), Inzerce SILVER (−3 000 AB), ActiBony ke členství (+3 000 AB), Inzerce SILVER (−3 000 AB), Inzerce SILVER (−3 000 AB), Nákup ActiBonů (+3 000 AB), Inzerce SILVER (−3 000 AB), ActiBony ke členství (+3 000 AB), Inzerce SILVER (−3 000 AB), Inzerce SILVER (−3 000 AB). Dole stránkování: šipka vlevo (disabled), „1 / 892“, teal aktivní šipka vpravo. Žádné filtry nejsou vidět. Patička stejná.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře Můj účet → Peněženka → vidí stav „bez dat“ nebo „s daty“ podle existence ActiBonů/transakcí.
2. Klik „+ Koupit ActiBony“ → otevře se okno s procesem vytvoření objednávky na nákup ActiBonů (Proces nákupu ActiBonů: výběr balíčku → platební metoda → souhrn → objednávka → hotovo).
3. V kartě Transakce (s daty) klik „Zobrazit vše“ → přechod na samostatný výpis transakcí (breadcrumb … Peněženka - Transakce).
4. Na výpisu transakcí klik „>“ → další stránka (1 / 892); „<“ je na první stránce neaktivní.
5. Odkazy v patičce → Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.

## Formuláře, pole a tabulky
- Žádné formuláře.
- Karty souhrnů (label vlevo, hodnota AB vpravo): Souhrn ActiBonů (Zakoupených, Získaných, Využitých, Zůstatek); Souhrn placených inzercí (SILVER, GOLD, PLATINUM, Celkem).
- Seznam transakcí: název transakce, datum/čas, osoba, znaménko (+/−) a částka AB.
- Stránkování „1 / 892“ se šipkami.
- Tlačítka „+ Koupit ActiBony“, „Zobrazit vše“.

## Pravidla a validace
- Zůstatek peněženky se zobrazuje v horním pruhu (0 AB nebo 1 000 326 AB).
- Transakce mají znaménko: přírůstky „+“ (Nákup ActiBonů, ActiBony ke členství) zeleně, výdeje „−“ (Inzerce SILVER) červeně.
- Text: klik na „Koupit ActiBony“ otevře proces vytvoření objednávky na nákup ActiBonů.
- **Mock data nekonzistentní:** 11 500 000 + 13 000 − 1 500 000 = 10 013 000 ≠ 10 123 523 AB (Zůstatek i Celkem); horní „Aktuální zůstatek v peněžence je 1 000 326 AB“ ≠ Zůstatek 10 123 523 AB; „Souhrn placených inzercí“ zrcadlí hodnoty ze „Souhrn ActiBonů“ (SILVER=Zakoupených, GOLD=Získaných, PLATINUM=Využitých, Celkem=Zůstatek).

## Navigace a vazby
- Z Můj účet / Rozcestník → Peněženka.
- „+ Koupit ActiBony“ → modal Proces nákupu ActiBonů.
- „Zobrazit vše“ → Výpis transakcí (samostatná stránka, breadcrumb „Transakce“).
- Související stránka: **Proces nákupu ActiBonů** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/proces-nakupu-actibonu`).
- Patička: Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.

## Data a entity
- Peněženka: aktuální zůstatek AB.
- Souhrn ActiBonů: Zakoupených, Získaných, Využitých, Zůstatek (AB).
- Souhrn placených inzercí: SILVER, GOLD, PLATINUM, Celkem (AB).
- Transakce: typ (Nákup ActiBonů, Inzerce SILVER, ActiBony ke členství), datum/čas, osoba (František Konopásek), znaménko, částka AB; stránkování (1 / 892).
- Vazba na objednávku vznikl​ou nákupem ActiBonů.

## Obrázky (co na nich skutečně je)
1. **Peněženka – bez dat** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-030-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-030-clean.png
   - Prázdná peněženka: „Aktuální zůstatek v peněžence je 0 AB“, tlačítko „+ Koupit ActiBony“, nulové souhrny, „Nemáte žádné transakce“ + vysvětlující podtitul, patička. **Potvrzuje** text (prázdný přehled a výzva k nákupu).
2. **Peněženka – s daty** — local `.../business-031-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-031-clean.png
   - Zůstatek 1 000 326 AB, souhrny s čísly, 5 posledních transakcí (+/− AB, František Konopásek, 01.03.2024 - 06:30), tlačítko „Zobrazit vše“. **Potvrzuje** text (stav peněženky a přehled posledních transakcí); čísla jsou však vnitřně nekonzistentní (viz Pravidla).
3. **Výpis transakcí** — local `.../business-032-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-032-clean.png
   - Breadcrumb „ActiJobs - Účet - Peněženka - Transakce“; 10 řádků transakcí; stránkování „< 1 / 892 >“; bez filtrů. **Částečně se rozchází s textem:** text slibuje „samostatný výpis všech transakcí s filtry“ — screenshot žádné filtry neobsahuje.

## Rozpory a otevřené otázky
- **Filtry:** text „Výpis transakcí … samostatný výpis všech transakcí s filtry“ vs screenshot bez filtrů (pouze stránkování 1 / 892).
- **Čísla v mocku:** nesedí součet Zůstatku, nesedí horní zůstatek vs Zůstatek v kartě, „Souhrn placených inzercí“ kopíruje hodnoty ActiBonů.
- **Hlavička:** bez zvonku/notifikací (jen chip uživatele a hamburger), na rozdíl od Rozcestníku (zvonek 26).
- **Patička:** bez tlačítka „Pro firmy“ (na rozdíl od stránek objednávek), obsahuje „Registrace“.
- Chybí popis, co přesně znamenají kategorie SILVER/GOLD/PLATINUM v „Souhrnu placených inzercí“ (vypadá jako zkopírované hodnoty).

## Poznámka pro kroková vizualizace
- `Můj účet → Peněženka`.
- `Peněženka (bez dat: 0 AB, „Nemáte žádné transakce“)` vs `Peněženka (s daty: zůstatek, souhrny, 5 posledních transakcí)`.
- `Peněženka → Klik „+ Koupit ActiBony“ → Proces nákupu ActiBonů (modal)`.
- `Peněženka (s daty) → Klik „Zobrazit vše“ → Výpis transakcí`.
- `Výpis transakcí → Klik „>“ → další stránka (1 / 892)`; `„<“ na první stránce neaktivní`.
- `Patička → Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt`.

## Tooling potřeba v Atrium
- Obrazovka peněženky s hero zůstatkem, dvěma souhrnnými kartami, seznamem transakcí a prázdným stavem.
- Samostatný výpis transakcí se stránkováním (a případně doplnit filtry, které text zmiňuje, ale screenshot neukazuje).
- Propojení na modální proces nákupu ActiBonů a na detail objednávky.
- Upozornění na nekonzistentní mock hodnoty (nesouhlasící součty).
