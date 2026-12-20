# Aktivní členství - pohled administrátora

- **ID:** `business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-administratora`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-administratora
- **Důvěryhodnost:** střední – screenshot `business-021-clean.png` je čistý a detailní, ale textový popis se v názvech dlaždic, záložek a karet peněženky rozchází se screenshotem (text zřejmě popisuje starší návrh).

## Shrnutí
Domovská stránka firemního účtu (Business) ve stavu **aktivní členství**, pohled **administrátora účtu**. Ukazuje přehled uživatele/firmy, dvě hlavní záložky (Nabídky / Odpovědi), rychlé dlaždice (nová nabídka, neposouzené odpovědi, dobití ActiBonů) a čtyři souhrnné karty: přehled nabídek, přehled uchazečů, souhrn ActiBonů a souhrn placených inzercí.

## Aktéři a oprávnění
- Přihlášený **administrátor** firemního účtu (mockup `frantisek.navak`, firma Microsoft Czech Republic a.s.): vidí vše včetně dlaždice „Dobít ActiBony“ a peněžních souhrnů, může nakupovat/dobíjet a spravovat účet.
- Běžný podúčet: viz `aktivni-clenstvi-pohled-uzivatele` (bez dlaždice Dobít ActiBony a bez peněžních karet).
- Počty v kartách se počítají **pro celý účet**, ne pro přihlášeného uživatele (poznámka pro vývoj).

## Obrazovky a stavy
### 1. Aktivní členství – administrátor (obr. 1 – business-021-clean.png)
- **Hlavička**: vlevo logo „ActiJobs Business“; vpravo teal orámovaný pill s ikonou osoby a jménem `frantisek.navak` spojený s hamburger menu (svislá oddělovací linka). Žádný stavový pill členství (protože členství je aktivní).
- **Hero pruh** (světle šedozelené pozadí): nahoře vlevo malá teal tečka + text **„Členství CLASSIC vyprší za 321 dní 23.07.2025 v 1:59“**; oddělovací linka; dole uprostřed nadpis **„Přehled uživatele František Novák“** a pod ním šedý podtitul „Microsoft Czech Republic a.s.“; dvě velká teal tlačítka vedle sebe **„Nabídky“** a **„Odpovědi“**.
- **Rychlé dlaždice** (bílá karta se 3 řádky, ikona v šedém čtverci vlevo, titulek teal, popis šedý, vpravo hodnota + chevron `>`):
  - **Nová nabídka** – „Vytvořte si novou nabídku práce“ `›`.
  - **Neposouzené odpovědi** – „Odpovědi které čekají na zpracování“ | „4 Odpovědi“ `›`.
  - **Dobít ActiBony** – „Něco něco“ | „12 000 AB“ `›` (mockupový placeholder popis).
- **Karty 2×2**:
  - **Přehled nabídek**: Aktivní nabídky 8 (teal odkaz), Neaktivní nabídky 0 (ztlumené), Koncepty nabídek 4, Zablokované nabídky 1, poslední řádek „Nová nabídka“ + „+“ (přidání).
  - **Přehled uchazečů**: Neposouzení 4, Předvybraní 30, Užší výběr 12, Vybraní 12, Zamítnutí 12 (všechny jako teal odkazy s počtem vpravo).
  - **Souhrn ActiBonů**: Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, **Zůstatek 10 123 523 AB** (tučně).
  - **Souhrn placených inzercí**: SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, **Celkem 10 123 523 AB** (tučně).
- **Patička**: „Stan se naším fanouškem“ s FB ikonou; odkazy Pro uchazeče, Obchodní podmínky, Ceník, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Administrátor s aktivním členstvím se přihlásí → přistane na Home „Přehled uživatele František Novák / Microsoft Czech Republic a.s.“.
2. Vidí informaci „Členství CLASSIC vyprší za 321 dní 23.07.2025 v 1:59“ → vědomí zbývající platnosti.
3. Klik „Nabídky“ → přehled/seznam nabídek; klik „Odpovědi“ → přehled odpovědí.
4. Klik „Nová nabídka“ (dlaždice nebo řádek „+“ v Přehledu nabídek) → editor nové nabídky.
5. Klik „Neposouzené odpovědi (4 Odpovědi)“ → odpovědi čekající na zpracování.
6. Klik „Dobít ActiBony (12 000 AB)“ → Peněženka / dobití ActiBonů.
7. Klik položky v Přehledu nabídek (Aktivní / Neaktivní / Koncepty / Zablokované) → filtrovaný seznam nabídek.
8. Klik položky v Přehledu uchazečů (Neposouzení / Předvybraní / Užší výběr / Vybraní / Zamítnutí) → filtrovaný seznam odpovědí/uchazečů.
9. Klik na souhrny ActiBonů / placených inzercí → Peněženka (implikováno).
10. Klik na uživatelský pill / hamburger → menu účtu (odhlášení, nastavení…).

## Formuláře, pole a tabulky
- Žádný vstupní formulář; vše jsou dlaždice, karty a odkazy.
- **Hero**: text stavu členství (typ + relativní dny + absolutní datum/čas), nadpis uživatele, podtitul firmy, dvě primární tlačítka.
- **Karty přehledů**: název řádku vlevo (odkaz), počet vpravo; řádek „Nová nabídka +“ v Přehledu nabídek.
- **Souhrny peněženky**: 4 řádky label + hodnota v AB; poslední řádek (Zůstatek / Celkem) tučně.

## Pravidla a validace
- Aktivní členství = bez stavového pillu v hlavičce a bez varovného pruhu; zobrazuje se jen informace o expiraci.
- Počty v Přehledu nabídek, Přehledu uchazečů a souhrnech se počítají pro **celý účet**, ne pro přihlášeného uživatele.
- Administrátor má přístup k dobití ActiBonů (dlaždice Dobít ActiBony) i k peněžním souhrnům.
- Typ členství CLASSIC; expirace 23.07.2025 v 1:59; relativní zbývající čas 321 dní.

## Navigace a vazby
- Hlavička: logo → Home; user pill / hamburger → menu účtu.
- Hero: „Nabídky“ → seznam nabídek; „Odpovědi“ → seznam odpovědí.
- Dlaždice: Nová nabídka → editor nabídky; Neposouzené odpovědi → odpovědi; Dobít ActiBony → Peněženka/dobití.
- Karty: odkazy na filtrované seznamy nabídek/uchazečů; souhrny → Peněženka.
- Patička: Pro uchazeče, Obchodní podmínky, Ceník, Kontakt.
- Související stránky: Neaktivní členství – pohled administrátora, Pozastavené členství – pohled administrátora, Aktivní členství – pohled uživatele, Ceník, Nákup služeb.

## Data a entity
- Firemní účet / uživatel: František Novák (`frantisek.navak`), firma Microsoft Czech Republic a.s.
- Členství: typ CLASSIC, expirace 23.07.2025 1:59, zbývá 321 dní.
- Nabídky: aktivní 8, neaktivní 0, koncepty 4, zablokované 1.
- Uchazeči/odpovědi: neposouzení 4, předvybraní 30, užší výběr 12, vybraní 12, zamítnutí 12; neposouzené odpovědi 4.
- Peněženka ActiBonů: zakoupené 11 500 000 AB, získané 13 000 AB, využité 1 500 000 AB, zůstatek 10 123 523 AB; dobití 12 000 AB.
- Placené inzerce: SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, celkem 10 123 523 AB (mockupová čísla).

## Obrázky (co na nich skutečně je)
1. **Aktivní členství – administrátor** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-021-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-021-clean.png – čistý render Home: hlavička ActiJobs Business + uživatelský pill `frantisek.navak` + hamburger; pruh „Členství CLASSIC vyprší za 321 dní 23.07.2025 v 1:59“; „Přehled uživatele František Novák / Microsoft Czech Republic a.s.“; tlačítka Nabídky / Odpovědi; dlaždice Nová nabídka, Neposouzené odpovědi (4 Odpovědi), Dobít ActiBony (12 000 AB); karty Přehled nabídek (8/0/4/1 + Nová nabídka +), Přehled uchazečů (4/30/12/12/12 Zamítnutí), Souhrn ActiBonů, Souhrn placených inzercí; patička.
   - **Rozchází se s textem**: text uvádí záložky „Nabídky a Odpočet“ (screenshot: Nabídky a Odpovědi), dlaždice „Nová nabídka, Nezobrazená odpověď, Další faktury“ (screenshot: Nová nabídka, Neposouzené odpovědi, Dobít ActiBony), „Přehled uživatelů podle stavu zpracování odpovědí“ (screenshot: Přehled uchazečů), „Stav peněženky ActiBonů (zůstatek, zdarma, vloženo, čerpáno)“ (screenshot: Souhrn ActiBonů – Zakoupených, Získaných, Využitých, Zůstatek), a uvádí jen 4 kategorie nabídek bez řádku „Nová nabídka +“ a bez „Zamítnutí“ u uchazečů.

## Rozpory a otevřené otázky
- **Text vs. screenshot** v názvech dlaždic, druhé záložky (Odpočet vs. Odpovědi), názvu karty uchazečů a struktuře peněžních souhrnů – viz výše. Text je pravděpodobně starší specifikace; screenshot je novější čistý render.
- Text uvádí „Odpočet“ jako záložku – možná šlo o odpočet platnosti členství v hero pruhu, který se ve screenshotu zobrazuje jako text „Členství CLASSIC vyprší za 321 dní…“.
- Mockupová data nejsou konzistentní (součet hodnot v Souhrnu ActiBonů neodpovídá zůstatku; Souhrn placených inzercí používá stejné částky v AB jako ActiBony; „Něco něco“ placeholder).
- Není specifikováno, co přesně dělá řádek „Nová nabídka +“ v kartě Přehled nabídek (pravděpodobně rychlé vytvoření).
- Chybí popis dalších dlaždic/akcí („Další faktury“, „Nezobrazená odpověď“ z textu nejsou na screenshotu).

## Poznámka pro kroková vizualizace
- `Home (aktivní členství, admin)` → [Nabídky] → `Seznam nabídek`; [Odpovědi] → `Seznam odpovědí`.
- `Home` → [Nová nabídka / + v Přehledu nabídek] → `Editor nové nabídky`.
- `Home` → [Neposouzené odpovědi 4] → `Odpovědi čekající na zpracování`.
- `Home` → [Dobít ActiBony 12 000 AB] → `Peněženka / Dobití ActiBonů`.
- `Home` → [Přehled nabídek: Aktivní/Neaktivní/Koncepty/Zablokované] → `Filtrovaný seznam nabídek`.
- `Home` → [Přehled uchazečů: Neposouzení/Předvybraní/Užší výběr/Vybraní/Zamítnutí] → `Filtrovaný seznam odpovědí`.
- `Home` → [user pill / hamburger] → `Menu účtu`.

## Tooling potřeba v Atrium
- Business Home dashboard komponenta: hero se stavem členství (relativní + absolutní expirace), dvě primární tlačítka, dlaždice s hodnotami, 2×2 karty přehledů, podmíněné zobrazení podle role (admin vs. podúčet) a stavu členství (aktivní/neaktivní/pozastavené).
- Agregace počtů na úrovni celého účtu (ne přihlášeného uživatele).
- Datově řízené dlaždice a karty s odkazy na filtrované seznamy a peněženku.
