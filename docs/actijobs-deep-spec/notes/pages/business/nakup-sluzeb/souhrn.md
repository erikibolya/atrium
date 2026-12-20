# Souhrn

- **ID:** `business/nakup-sluzeb/souhrn`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn
- **Důvěryhodnost:** střední – screenshot přesně ukazuje vyplněný souhrn, ale text popisuje řádky `Balíček`, `Délka` a oranžové upozornění „pokud účet není aktivní“, což screenshot nemá (místo toho má oranžové upozornění k ověření identity firmy u první objednávky).

## Shrnutí
Komponenta/karta `Souhrn` na stránce Nákup služeb je rekapitulace objednávky: vypisuje zvolené členství, počet ActiBonů, cenu bez DPH, DPH 21 % a cenu celkem s DPH, dále fakturační subjekt (s checkboxem veřejné správy), promo kód, interní číslo objednávky a platební metodu. Text ji označuje za jediný zdroj pravdy pro částku – rekapitulace i platba musí vycházet ze souhrnu. Ukázka zachycuje vyplněný stav (Členství CLASSIC + 30 000 AB) s oranžovým upozorněním k první objednávce.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v prostředí ActiJobs Business (stránka Nákup služeb; screenshot je jen výřez karty bez hlavičky, ale logicky patří do firemního účtu).
- Fakturační subjekt je dán účtem (`Google Czech Republic s.r.o.`, `IČO: 27604977`); uživatel ho v objednávce nemění (dle poznámky pro vývoj na stránce `Souhrn - Stavy fakturačního subjektu`).
- Checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)` je dostupný jen pro subjekt typu firma (viz stránka `Souhrn - Stavy fakturačního subjektu`).

## Obrazovky a stavy
### Stav 1 – Vyplněný souhrn (obrázek 1 `souhrn-vyplneny.png`, štítek `Souhrn - Vyplněný`)
- Nahoře modrá stužka s bílým textem `Souhrn - Vyplněný` (annotace/dokumentace, ne součást UI stránky).
- Bílá karta `Souhrn`:
  - řádky položek: `Členství CLASSIC` `7 999 Kč`; `30 000 AB` `45 000 Kč`.
  - cenové řádky: `Cena bez DPH` `52 999 Kč`; `DPH 21%` `11 129,79 Kč`; `Cena celkem s DPH` `64 128,79 Kč` (tučně, světle šedý pruh).
  - `Fakturační subjekt`: box s `Google Czech Republic s.r.o.` a `IČO: 27604977`, vpravo ikona editace; pod tím oddělený řádek s nezaškrtnutým checkboxem `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`.
  - `Promo kód`: prázdný input + tlačítko `Uplatnit`.
  - `Vaše interní číslo objednávky`: prázdný input.
  - `Platební metoda`: select s ikonou bankovky, placeholder `- Vyberte platební metodu -`.
  - Oranžový (světle oranžový) warning box s oranžovým textem: `U první objednávky ověřujeme identitu Vaší firmy pomocí názvu bankovního účtu, viz Obchodní podmínky článek 8 odstavec 3. Z toho důvodu jsou povoleny pouze online a offline bankovní převody. Platbu proveďte z účtu patřící firmě "Microsoft Czech Republic s.r.o.".` (odkaz `Obchodní podmínky` teal).
  - Dole uprostřed teal tlačítko `Pokračovat`.

### Dle textu (bez screenshotu)
- Řádky `Balíček`, `Délka`, `Cena`, `Fakturační údaje`, `Promo kód`, `Platební metoda` a oranžové upozornění „pokud účet není aktivní“ – textový popis neodpovídá přesně screenshotu (viz Rozpory).
- Prázdné řádky se nezobrazují (viz stránka `Souhrn - Stavy summary listu`).

## Uživatelský průběh (kroky)
1. Uživatel na stránce Nákup služeb zvolí členství a ActiBony → karta `Souhrn` zobrazí řádky `Členství <tier>` + `<počet> AB` a přepočítá `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`.
2. Systém zobrazí fakturační subjekt z účtu (`Google Czech Republic s.r.o.`, `IČO: 27604977`); pro firmu je dostupný checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`.
3. Uživatel může zaškrtnout checkbox veřejné správy → fakturační subjekt se přepne do režimu osoby nepovinné k dani (checkbox je vidět i v rekapitulaci/objednávce).
4. Uživatel zadá promo kód a klikne `Uplatnit` → serverová validace → kód se zobrazí jako uplatněný nebo chyba (viz `Souhrn - Promokody`).
5. Uživatel vyplní `Vaše interní číslo objednávky`.
6. Uživatel zvolí `Platební metoda` ze selectu → pokud jde o první objednávku a zvolí bankovní převod, zobrazí se oranžové upozornění k ověření identity firmy a yellow label `Pouze u první platby` (viz stránka `Souhrn - stavy Platební metody`).
7. Klik na `Pokračovat` → přechod na `Rekapitulace objednávky`; částka v rekapitulaci a platbě musí vycházet ze souhrnu.

## Formuláře, pole a tabulky
- Řádky souhrnu: `Členství <tier>` (cena), `<počet> AB` (cena), `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH` (tučně).
- `Fakturační subjekt`: název + `IČO: <číslo>`, ikona editace; checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`.
- `Promo kód`: input + tlačítko `Uplatnit`.
- `Vaše interní číslo objednávky`: input.
- `Platební metoda`: select s placeholderem `- Vyberte platební metodu -`.
- Tlačítko `Pokračovat`.

## Pravidla a validace
- Souhrn je jediný zdroj pravdy pro částku – rekapitulace i platba musí vycházet z něj.
- DPH 21 %: kontrola výpočtu ve screenshotu: 52 999 × 0,21 = 11 129,79 Kč; 52 999 + 11 129,79 = 64 128,79 Kč (sedí).
- Prázdné řádky se nezobrazují (např. promo kód, pokud není zadaný).
- U první objednávky se ověřuje identita firmy pomocí názvu bankovního účtu (Obchodní podmínky článek 8 odstavec 3) → povoleny pouze online a offline bankovní převody; platba musí být z účtu patřícího firmě (ve screenshotu chybně „Microsoft Czech Republic s.r.o.“ – viz Rozpory).
- Checkbox veřejné správy se zobrazuje pouze pokud je subjekt firma (dle stránky `Souhrn - Stavy fakturačního subjektu`).
- Bez zaškrtnutí souhlasu v rekapitulaci nelze objednávku odeslat (viz `Rekapitulace objednávky`).

## Navigace a vazby
- Je součástí stránky `Nákup služeb` (`/books/nakup-sluzeb/page/stranka-nakup-sluzeb-v-defaultnim-stavu`).
- Související stránky: `Stavy souhrnu` (`/books/nakup-sluzeb/page/souhrn-stavy-summary-listu`), `Rekapitulace objednávky` (`/books/nakup-sluzeb/page/rekapitulace-objednavky`), dále komponentní stránky `Souhrn - Promokody`, `Souhrn - Stavy fakturačního subjektu`, `Souhrn - stavy Platební metody`, `Souhrn - Nabídka na míru`.
- Odkaz `Obchodní podmínky` ve warning boxu → obchodní podmínky.

## Data a entity
- **Objednávka / souhrn:** členství (CLASSIC), ActiBony (30 000 AB), cena bez DPH (52 999 Kč), DPH 21 % (11 129,79 Kč), cena celkem s DPH (64 128,79 Kč), interní číslo objednávky, promo kód, platební metoda, příznak `osoba nepovinná k dani` / veřejná správa.
- **Fakturační subjekt:** Google Czech Republic s.r.o., IČO 27604977 (případně adresa/DIČ v rekapitulaci).
- **Podmínky první objednávky:** ověření identity podle názvu bankovního účtu, povolené metody online/offline bankovní převod, název účtu firmy.

## Obrázky (co na nich skutečně je)
1. **Souhrn objednávky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/souhrn-vyplneny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/souhrn-vyplneny.png
   - Karta `Souhrn` s nahoře modrým dokumentačním štítkem `Souhrn - Vyplněný`: `Členství CLASSIC 7 999 Kč`, `30 000 AB 45 000 Kč`, `Cena bez DPH 52 999 Kč`, `DPH 21% 11 129,79 Kč`, `Cena celkem s DPH 64 128,79 Kč`; `Fakturační subjekt` Google Czech Republic s.r.o., IČO 27604977, edit ikona, nezaškrtnutý checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`; `Promo kód` + `Uplatnit`; `Vaše interní číslo objednávky`; `Platební metoda` placeholder; oranžový warning `U první objednávky ověřujeme identitu Vaší firmy... Platbu proveďte z účtu patřící firmě "Microsoft Czech Republic s.r.o."`; tlačítko `Pokračovat`.
   - Potvrzuje vzhled karty, výpočet DPH a existenci warningu. **Rozchází se s textem:** text uvádí řádky `Balíček`, `Délka`, `Cena`, `Fakturační údaje`, `Promo kód`, `Platební metoda` – screenshot místo toho má `Členství CLASSIC` a `30 000 AB` (žádný řádek `Délka`), místo `Fakturační údaje` je label `Fakturační subjekt`. Text popisuje oranžové upozornění „pokud účet není aktivní“; screenshot má oranžové upozornění na ověření identity firmy u první objednávky a omezení platebních metod. Ve warningu je navíc rozpor v názvu firmy: fakturační subjekt `Google Czech Republic s.r.o.` vs. text warningu `Microsoft Czech Republic s.r.o.`.

## Rozpory a otevřené otázky
- **Text vs. screenshot – řádky souhrnu:** text `Balíček`, `Délka`, `Cena` vs. screenshot `Členství CLASSIC`, `30 000 AB`, `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`; pole/řádek `Délka` na screenshotu není.
- **Text vs. screenshot – warning:** text „oranžové upozornění, pokud účet není aktivní“ vs. screenshot warning k ověření identity firmy u první objednávky.
- **Název firmy ve warningu:** fakturační subjekt `Google Czech Republic s.r.o.` vs. warning „Platbu proveďte z účtu patřící firmě "Microsoft Czech Republic s.r.o."“ (zjevně mockupová nekonzistence).
- **Ikona editace u fakturačního subjektu** vs. pravidlo „fakturační subjekt se bere z účtu; uživatel ho v objednávce nemění“.
- Není vysvětleno, jak se mění souhrn při uplatnění promo kódu (přidává řádek? mění cenu?) – screenshoty jiných stránek ukazují např. `+ 30 000 AB` nebo `- 1 999 Kč`.
- Chybí stav neaktivního účtu, který text zmiňuje.

## Poznámka pro krokovou vizualizaci
- `Nákup služeb → Výběr členství/ActiBonů → Karta Souhrn (řádky Členství + AB + Cena bez DPH + DPH 21 % + Celkem s DPH)`.
- `Souhrn → Fakturační subjekt z účtu (Google Czech Republic s.r.o.) → Volitelně checkbox „Objednáváme službu jako veřejná správa“`.
- `Souhrn → Zadat Promo kód → Uplatnit → Validace na serveru → Uplatněný kód / chyba`.
- `Souhrn → Vybrat Platební metodu → První objednávka? → Ano: oranžový warning + Pouze u první platby`.
- `Souhrn → Klik Pokračovat → Rekapitulace objednávky (částka ze souhrnu)`.

## Tooling potřeba v Atrium
- Komponenta souhrnu jako jediný zdroj částky (stav objednávky) s dopočtem DPH 21 %, skrytím prázdných řádků a vazbou na rekapitulaci/platbu.
- Blok fakturačního subjektu s checkboxem viditelným jen pro firmu a warning boxem s odkazem na obchodní podmínky.
- Nástroj na evidenci mockupových nekonzistencí (Google vs. Microsoft, chybějící řádek Délka, text vs. screenshot popis warningu).
