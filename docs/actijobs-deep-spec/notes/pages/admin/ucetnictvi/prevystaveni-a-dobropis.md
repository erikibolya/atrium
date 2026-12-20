# Převystavení a dobropis

- **ID:** `admin/ucetnictvi/prevystaveni-a-dobropis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/prevystaveni-a-dobropis
- **Důvěryhodnost:** vysoká – 12 screenshotů pokrývá celý tok (Možnosti → převystavení faktury → výsledek, Možnosti → vystavení dobropisu → formulář → potvrzení → odesláno/vráceno/nevráceno); drobné nekonzistence jsou v popiscích tlačítek („Převystavit fakturu“ i na dobropisovém formuláři, jinde „Pokračovat“), v názvu screenshotu „vyplněný účet“ vs. skutečný obsah (prázdný účet + required Email) a v mock datech (K vrácení 49 608,79 Kč vs. souhrn 21 778,79 Kč).

## Shrnutí
Akce nad doklady objednávky – **Vystavit dobropis** (vrácení/snížení částky), **Vystavit vrubopis** (doplatek/zvýšení částky) a **Převystavit fakturu** (oprava fakturačních údajů). Otevírají se z okna **Doklady** tlačítkem **Možnosti**. Stránka dokumentuje úpravu fakturačních údajů podle aktuálního rejstříku, vystavení dobropisu s odpočtem členství a ActiBonů, volbu vrácení peněz na účet nebo přes platební bránu, potvrzení a výsledkové stavy (odesláno, částka vrácena / nevrácena s odkazem do Go Pay).

## Aktéři a oprávnění
- **Admin / účetní** v sekci Účetnictví – otevírá Možnosti dokladu, převystavuje fakturu, vystavuje dobropis/vrubopis, zadává bankovní účet a e-mail, potvrzuje akce.
- Firma/odběratel dostane dobropis / vrácenou částku; do administrace nevidí.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Společný modalní styl: bílý modal na šedém pozadí, titulek vlevo, kulaté teal × vpravo; patička se tlačítky Zpět (bílý) a primárním teal tlačítkem.

### A. Možnosti dokladu
- **Možnosti** (obr. 1 a shodně obr. 5, `ucet-prev-okno-01.png`, `ucet-dobropis-okno-01.png`):
  - Seznam tří řádků: **„Vystavit dobropis (Vrácení/Snížení částky)“**, **„Vystavit vrubopis (Doplatek/Zvýšení částky)“**, **„Převystavit fakturu (Opravit fakturační údaje)“**. Bez patičky s tlačítky (jen ×).

### B. Převystavení faktury
- **Převystavit fakturu (Opravit fakturační údaje) – neaktivní** (obr. 2, `ucet-prev-okno-02.png`):
  - Dvě karty: **„Fakturační údaje na fakture“** (Google Czech Republic s.r.o., Stroupežnického 3191/17, 150 00 Praha 5 - Smíchov, Česká Republika, IČO: 27604977, DIČ: CZ27604977) a **„Aktuální fakturační údaje“** s ikonou refresh (aktuálně stejné údaje).
  - Pod druhou kartou šedý text **„Aktualizováno z rejstříku 04.11.2023 - 15:35“**, teal odkaz s ikonou tužky **„Upravit fakturační údaje“**.
  - Patička: **Zpět** a **neaktivní** světle tyrkysové **Převystavit fakturu**.
- **Převystavit fakturu – aktivní** (obr. 3, `ucet-prev-okno-03.png`):
  - Karta „Aktuální fakturační údaje“ se změnila: **Platnéřská 191/6**, **110 00 Praha 1 - Staré město** zvýrazněné magenta/růžově (změněné řádky), zbytek stejný (Google Czech Republic s.r.o., Česká Republika, IČO, DIČ). „Aktualizováno z rejstříku 04.11.2023 - 15:35“, odkaz Upravit fakturační údaje.
  - Tlačítko **Převystavit fakturu** aktivní (plná teal).
- **Faktura byla převystavena – výsledek** (obr. 4, `ucet-prev-okno-04.png`):
  - Titulek **„Převystavení faktury“**, zelené/tyrkysové kolečko s fajfkou, text **„Faktura byla převystavena“**.
  - Karta s novými údaji: Google Czech Republic s.r.o., Platnéřská 191/6 (magenta), 110 00 Praha 1 - Staré město (magenta), IČO: 27604977, DIČ: CZ27604977.
  - Jedno široké tlačítko **Ok**.

### C. Vystavení dobropisu
- **Formulář – vrácení na účet** (obr. 6, `ucet-dobropis-okno-02.png`):
  - Titulek **„Vystavit dobropis (Vrácení/Snížení částky)“**.
  - Sekce **Členství**: dvousloupcový box „Možný odpočet 9 678,79 Kč“ | „Původní částka 9 678,79 Kč“, pod ním input „9 678,79“ a popisek „Kč odpočítat“; checkbox **„Maximální možný odpočet“** (zaškrtnutý).
  - Sekce **ActiBony**: „Původní částka 12 100 Kč“ | „Možný odpočet 12 100 Kč“; input „12 100“ | „Kč odpočítat“; checkbox **„Maximální možný odpočet“** (zaškrtnutý).
  - Přepínač (toggle, zapnuto teal): **„Zároveň s dobropisem vrátíme vybranou částku“**.
  - Segmentovaná volba **„Číslo účtu“** (vybraná, teal rámeček) | **„Platební brána“** (neaktivní).
  - Pole **„Číslo účtu“** (prázdný input) a **„Kód banky“** (select s šipkou, prázdný); checkbox **„Uložit tento účet“**; teal odkaz **„Vybrat z existujících účtů“**.
  - Patička: **Zpět** / **Převystavit fakturu** (v screenshotu je na dobropisovém formuláři chybně/legacy label „Převystavit fakturu“ místo „Vystavit dobropis“; v sadě Výběr účtu je stejné tlačítko „Pokračovat“).
- **Formulář – vrácení platební bránou** (obr. 7, `ucet-dobropis-okno-03.png`):
  - Stejný formulář, vybraná dlaždice **„Platební brána“** (teal rámeček).
  - Místo polí účtu text: **„Částka bude vrácena skrze platební bránu Gopay pomocí platební metody zvolené při platbě“**.
  - Patička: Zpět / Převystavit fakturu.
- **Formulář s e-mailem / prázdným účtem** (obr. 8, `ucet-dobropis-okno-04.png`, alt „Dobropis – vyplněný účet“):
  - Přepínač „Zároveň s dobropisem vrátíme vybranou částku“ zapnutý, vybraná dlaždice „Číslo účtu“; pole Číslo účtu a Kód banky **prázdná**, checkbox „Uložit tento účet“ nezaškrtnutý, odkaz „Vybrat z existujících účtů“.
  - Pod oddělovačem pole **„Email *“** (povinné, input prázdný) a oranžová hláška **„Byl smazán účet musíš zadat email“**.
  - Patička: Zpět / **Převystavit fakturu** aktivní (teal).
- **Potvrzení dobropisu** (obr. 9, `ucet-dobropis-okno-05.png`):
  - Titulek „Vystavit dobropis (Vrácení/Snížení částky)“, otázka **„Opravdu si přejete vystavit dobropis ?“**, magenta text **„Zároveň s dobropisem je třeba odeslat částku do banky odběratele“** a pod ním **„Platební brána“**.
  - Sekce **„Položky (služby actijobs.com)“**: Členství CLASSIC – 7 999,00 Kč, DPH 21 %: – 1 679,79 Kč, Cena s DPH: – 9 678,79 Kč; 50 000 ActiBonů – 10 000 Kč, DPH 21 %: – 2 100,00 Kč, Cena s DPH: – 12 100,00 Kč.
  - Sekce **Souhrn**: Cena celkem bez DPH – 17 999,00 Kč; DPH 21 %: – 3 779,79 Kč; Cena celkem: – 21 778,79 Kč; **K úhradě – 21 778,79 Kč** (magenta).
  - Patička: **Zpět** / **Vystavit dobropis** (teal).
- **Dobropis odeslán – QR platba** (obr. 10, `ucet-dobropis-okno-06.png`):
  - Titulek „Vystavit dobropis (Vrácení/Snížení částky)“, fajfka v kolečku, **„Dobropis byl odeslán“**, magenta **„Je třeba uhradit částku a vyrovnat se tak z odběratelem“**.
  - Sekce **Platební údaje**: Variabilní symbol 190000096, Číslo účtu 2900480379/2010, IBAN CZ1820100000002900480379, SWIFT FIOBCZPPXXX, **K vrácení 49 608,79 Kč** (magenta).
  - Uprostřed QR kód (s bankovním symbolem), dole **Ok**.
- **Dobropis – částka nebyla vrácena (Go Pay)** (obr. 11, `ucet-dobropis-okno-07.png`):
  - Nahoře červený/pink alert pruh **„× Částka nebyla vrácena“**.
  - Fajfka, **„Dobropis byl odeslán“**, magenta „Je třeba uhradit částku a vyrovnat se tak z odběratelem“, teal odkaz s ikonou **„Přejít do administrace Go Pay“**.
  - Platební údaje: Variabilní symbol 190000096, Platební metoda **„Online banking - Fio“**, **K úhradě – 49 608,79 Kč** (magenta). Dole Ok.
- **Dobropis – částka byla vrácena** (obr. 12, `ucet-dobropis-okno-08.png`):
  - Nahoře teal alert pruh **„✓ Částka byla vrácena“**.
  - Fajfka, **„Dobropis byl odeslán“**.
  - Platební údaje: Variabilní symbol 190000096, Platební metoda „Online banking - Fio“, K úhradě – 49 608,79 Kč (magenta). Dole Ok.

## Uživatelský průběh (kroky)
1. Admin v okně **Doklady** (nad detailem objednávky) klikne na **Možnosti** → otevře se modal se třemi akcemi.
2. **Větev Převystavit fakturu:**
   1. Klik „Převystavit fakturu (Opravit fakturační údaje)“ → modal porovná „Fakturační údaje na fakture“ vs. „Aktuální fakturační údaje“ (načtené z rejstříku, čas aktualizace); tlačítko Převystavit fakturu je neaktivní, dokud se údaje nezmění.
   2. Admin klikne **Aktualizovat/refresh** (ikona u karty) nebo **Upravit fakturační údaje** → systém načte/upraví aktuální údaje → změněné řádky (adresa) se zvýrazní magenta → tlačítko **Převystavit fakturu** se aktivuje.
   3. Klik Převystavit fakturu → výsledkový modal „Převystavení faktury“: fajfka, „Faktura byla převystavena“, karta s novými údaji → **Ok** → zavření (faktura má nové fakturační údaje; v detailu objednávky pak verze Převystavená 1/2).
3. **Větev Vystavit dobropis:**
   1. Klik „Vystavit dobropis (Vrácení/Snížení částky)“ → formulář s částkami Členství a ActiBonů; výchozí checkboxy „Maximální možný odpočet“ zaškrtnuté → odpočet = plná možná částka.
   2. Admin upraví odpočet (odškrtnutím maxima a zadáním částky „Kč odpočítat“) nebo nechá maximum.
   3. Přepínač **„Zároveň s dobropisem vrátíme vybranou částku“**: zapnuto → volba způsobu vrácení:
      - **Číslo účtu**: zadat Číslo účtu + Kód banky, případně „Uložit tento účet“, nebo **Vybrat z existujících účtů** (viz stránka Výběr existujícího účtu). Při chybějícím/smazaném účtu se zobrazí pole **Email \*** a oranžová hláška „Byl smazán účet musíš zadat email“.
      - **Platební brána**: zobrazí se info „Částka bude vrácena skrze platební bránu Gopay pomocí platební metody zvolené při platbě“.
      - (Vypnuto → dobropis bez vrácení peněz; screenshot této varianty není.)
   4. Klik primárního tlačítka (v screenshotu „Převystavit fakturu“, v sadě Výběr účtu „Pokračovat“) → **potvrzovací modal** „Opravdu si přejete vystavit dobropis ?“ s rekapitulací Položky (služby actijobs.com) + Souhrn (bez DPH, DPH 21 %, celkem, K úhradě) → **Zpět** nebo **Vystavit dobropis**.
   5. Po potvrzení systém dobropis odešle → výsledkový stav:
      - **QR platba** (vrácení na účet / ruční úhrada): „Dobropis byl odeslán“, „Je třeba uhradit částku a vyrovnat se tak z odběratelem“, platební údaje + K vrácení + QR → Ok.
      - **Platební brána – částka nevrácena**: alert „Částka nebyla vrácena“, „Dobropis byl odeslán“, odkaz **Přejít do administrace Go Pay**, platební metoda Online banking - Fio, K úhradě – 49 608,79 Kč → Ok.
      - **Platební brána – částka vrácena**: alert „Částka byla vrácena“, „Dobropis byl odeslán“, platební metoda Online banking - Fio, K úhradě – 49 608,79 Kč → Ok.
4. **Větev Vystavit vrubopis (Doplatek/Zvýšení částky):** z Možností vede na analogický formulář pro zvýšení částky – na stránce není žádný screenshot ani bližší popis.

## Formuláře, pole a tabulky
- **Možnosti dokladu**: 3 akce (dobropis, vrubopis, převystavit fakturu).
- **Převystavit fakturu**:
  - Read-only karty „Fakturační údaje na fakture“ a „Aktuální fakturační údaje“ (název firmy, ulice, město + PSČ, země, IČO, DIČ), refresh ikona, text „Aktualizováno z rejstříku <datum> - <čas>“, odkaz „Upravit fakturační údaje“.
  - Tlačítka Zpět / Převystavit fakturu (disabled dokud beze změny).
- **Vystavit dobropis**:
  - Členství: Možný odpočet, Původní částka, input částky, „Kč odpočítat“, checkbox „Maximální možný odpočet“.
  - ActiBony: Původní částka, Možný odpočet, input částky, „Kč odpočítat“, checkbox „Maximální možný odpočet“.
  - Toggle „Zároveň s dobropisem vrátíme vybranou částku“.
  - Segmentovaná volba „Číslo účtu“ / „Platební brána“.
  - Číslo účtu (text), Kód banky (select), checkbox „Uložit tento účet“, odkaz „Vybrat z existujících účtů“.
  - Email * (povinné při chybějícím účtu), chybová hláška.
  - Potvrzení: Položky (služby actijobs.com) – jednotlivé položky s DPH 21 % a cenou s DPH; Souhrn – Cena celkem bez DPH, DPH 21 %, Cena celkem, K úhradě; tlačítka Zpět / Vystavit dobropis.
  - Výsledek: Platební údaje – Variabilní symbol, Číslo účtu, IBAN, SWIFT, K vrácení / K úhradě, Platební metoda, QR kód, tlačítko Ok.

## Pravidla a validace
- **Gate změny:** Převystavit fakturu je nedostupné, dokud se fakturační údaje nezmění (rozdíl mezi původními a aktuálními údaji).
- **Zvýraznění změn:** změněné řádky aktuálních údajů jsou magenta.
- **Maximální odpočet:** checkbox „Maximální možný odpočet“ nastaví odpočet na maximum; odpočet lze snížit ručně (input „Kč odpočítat“). Součet odpočtů se propíše do potvrzení (Členství 7 999 + ActiBony 10 000 = 17 999 bez DPH; DPH 21 %; celkem 21 778,79 Kč).
- **Vrácení částky:** toggle zapíná vrácení; při zapnutí je nutné zvolit způsob (účet vs. platební brána). U platební brány se částka vrací přes Gopay metodou zvolenou při platbě.
- **Povinný e-mail:** při chybějícím/smazaném účtu je Email * povinný a zobrazí se hláška „Byl smazán účet musíš zadat email“.
- **Stavové výsledky vrácení:** po odeslání dobropisu přes bránu mohou nastat dva stavy – „Částka nebyla vrácena“ (s odkazem do administrace Go Pay) nebo „Částka byla vrácena“.
- **Formát částek:** české tisíce s mezerou, desetinná čárka; DPH 21 %.
- Není popsána validace maximální výše odpočtu (co když uživatel zadá víc než „Možný odpočet“).

## Navigace a vazby
- Vstup: **Doklady** (okno Doklady / detail objednávky) → tlačítko **Možnosti**.
- Z dobropisu: **Vybrat z existujících účtů** → modal **Výběr účtu** (stránka Výběr existujícího účtu).
- Z výsledku „Částka nebyla vrácena“ → externí **administrace Go Pay**.
- Související stránky: **Doklady**, **Výběr existujícího účtu**, **Objednávky – Stavy**.
- Výsledek převystavení/dobropisu se projeví v dokladech objednávky (viz Objednávky – Stavy: VF Originál / Převystavená 1 / Převystavená 2, OD, štítek Nevrácená částka za dobropis).

## Data a entity
- **Doklad/objednávka**: číslo, fakturační údaje (firma, adresa, země, IČO, DIČ), položky (Členství CLASSIC, 50 000 ActiBonů, Členství VIP PLUS, 15 000 ActiBonů k členství), ceny, DPH.
- **Dobropis/vrubopis**: odpočet členství, odpočet ActiBonů, maximální odpočet, částka k odpočtu, K úhradě / K vrácení, položky a souhrn.
- **Bankovní účet**: číslo účtu, kód banky, uložit účet, existující účty.
- **Platba**: variabilní symbol, číslo účtu, IBAN, SWIFT, platební metoda (Online banking - Fio), QR kód, Go Pay refundace.
- **E-mail odběratele** (povinný při chybějícím účtu).

## Obrázky (co na nich skutečně je)
1. **Možnosti dokladu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-prev-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-prev-okno-01.png
   - Modal „Možnosti“: Vystavit dobropis (Vrácení/Snížení částky), Vystavit vrubopis (Doplatek/Zvýšení částky), Převystavit fakturu (Opravit fakturační údaje). Potvrzuje text.
2. **Převystavení faktury – neaktivní** – `.../2026-11/ucet-prev-okno-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-prev-okno-02.png
   - Porovnání karet „Fakturační údaje na fakture“ a „Aktuální fakturační údaje“ (shodné, Praha 5 - Smíchov), „Aktualizováno z rejstříku 04.11.2023 - 15:35“, odkaz „Upravit fakturační údaje“, Zpět + neaktivní Převystavit fakturu. Potvrzuje text.
3. **Převystavení faktury – aktivní** – `.../2026-11/ucet-prev-okno-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-prev-okno-03.png
   - Aktuální údaje změněny na Platnéřská 191/6, 110 00 Praha 1 - Staré město (magenta), tlačítko Převystavit fakturu aktivní. Potvrzuje text.
4. **Faktura byla převystavena** – `.../2026-11/ucet-prev-okno-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-prev-okno-04.png
   - Modal „Převystavení faktury“: fajfka, „Faktura byla převystavena“, karta s novými údaji, Ok. Potvrzuje text.
5. **Možnosti – dobropis** – `.../2026-11/ucet-dobropis-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-01.png
   - Identický modal „Možnosti“ jako obr. 1. Potvrzuje text.
6. **Vystavení dobropisu – formulář** – `.../2026-11/ucet-dobropis-okno-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-02.png
   - Formulář „Vystavit dobropis (Vrácení/Snížení částky)“: Členství (Možný odpočet 9 678,79 / Původní částka 9 678,79, input 9 678,79, Kč odpočítat, Maximální možný odpočet), ActiBony (12 100 / 12 100, input 12 100), toggle „Zároveň s dobropisem vrátíme vybranou částku“ ON, Číslo účtu / Platební brána, Číslo účtu + Kód banky, Uložit tento účet, Vybrat z existujících účtů, Zpět / Převystavit fakturu. Potvrzuje text; všimnout si popisku primárního tlačítka „Převystavit fakturu“.
7. **Dobropis – vrácení platební bránou** – `.../2026-11/ucet-dobropis-okno-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-03.png
   - Zvolená dlaždice „Platební brána“, text „Částka bude vrácena skrze platební bránu Gopay pomocí platební metody zvolené při platbě“, Zpět / Převystavit fakturu. Potvrzuje text.
8. **Dobropis – vyplněný účet** – `.../2026-11/ucet-dobropis-okno-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-04.png
   - Formulář s prázdným Číslo účtu a Kód banky, zaškrtnutý toggle, odkaz Vybrat z existujících účtů, nově pole „Email *“ (prázdné) a oranžová hláška „Byl smazán účet musíš zadat email“, aktivní Převystavit fakturu. **Rozchází se** s alt popiskem „vyplněný účet“ (účet vyplněný není) a s textem „Stav: vybraný účet, banka a e-mail“ – screenshot ukazuje prázdný účet + required Email.
9. **Potvrzení dobropisu** – `.../2026-11/ucet-dobropis-okno-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-05.png
   - „Opravdu si přejete vystavit dobropis ?“, „Zároveň s dobropisem je třeba odeslat částku do banky odběratele“, „Platební brána“, Položky (služby actijobs.com): Členství CLASSIC – 7 999,00 Kč (DPH 1 679,79; s DPH 9 678,79), 50 000 ActiBonů – 10 000 Kč (DPH 2 100; s DPH 12 100), Souhrn: bez DPH – 17 999, DPH – 3 779,79, celkem – 21 778,79, K úhradě – 21 778,79; Zpět / Vystavit dobropis. Potvrzuje text.
10. **Dobropis odeslán – QR platba** – `.../2026-11/ucet-dobropis-okno-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-06.png
    - „Dobropis byl odeslán“, „Je třeba uhradit částku a vyrovnat se tak z odběratelem“, platební údaje VS 190000096, účet 2900480379/2010, IBAN CZ1820100000002900480379, SWIFT FIOBCZPPXXX, K vrácení 49 608,79 Kč, QR kód, Ok. Potvrzuje text (text uvádí „s platebními údaji a QR kódem“).
11. **Dobropis – částka nebyla vrácena** – `.../2026-11/ucet-dobropis-okno-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-07.png
    - Alert „× Částka nebyla vrácena“, „Dobropis byl odeslán“, „Je třeba uhradit částku…“, odkaz „Přejít do administrace Go Pay“, Platební údaje: VS 190000096, Platební metoda Online banking - Fio, K úhradě – 49 608,79 Kč, Ok. Potvrzuje text (Go Pay).
12. **Dobropis – částka byla vrácena** – `.../2026-11/ucet-dobropis-okno-08.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-dobropis-okno-08.png
    - Alert „✓ Částka byla vrácena“, „Dobropis byl odeslán“, VS 190000096, Online banking - Fio, K úhradě – 49 608,79 Kč, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Label primárního tlačítka** na dobropisovém formuláři je ve screenshotech 02/03/04 „Převystavit fakturu“, ale na stránce Výběr existujícího účtu (stejný formulář) je „Pokračovat“ – pravděpodobně vývojová nekonzistence; text stránky říká „tlačítko Převystavit fakturu aktivní“.
- **Obr. 8** má alt „Dobropis – vyplněný účet“, ale zobrazuje prázdný účet a pole Email * s hláškou „Byl smazán účet musíš zadat email“; text „Stav: vybraný účet, banka a e-mail“ tomu neodpovídá.
- **Částky v mock datech**: potvrzení dobropisu řeší 21 778,79 Kč (CLASSIC + 50 000 AB), výsledkové obrazovky ukazují K vrácení / K úhradě 49 608,79 Kč; v seznamu položek chybí „VIP PLUS“ apod. – ukázková data.
- **Text „Co je vidět“ u dobropisu** říká „částky členství a ActiBonů, volba maximálního odpočtu, přepínač …, číslo účtu a kód banky“ – nesnižuje se o e-mail, který je na obr. 8.
- **Vrubopis** je zmíněn jen v Možnostech; žádný formulář, validace ani výsledek nejsou na stránce.
- **Vypnutý toggle** „Zároveň s dobropisem vrátíme vybranou částku“ není vyfocený (nevysvětleno, co se stane – jen snížení částky bez vrácení peněz).
- Není vysvětlen rozdíl mezi „Vystavit dobropis“ a „Vystavit vrubopis“ z pohledu dokladů/DPH.
- V textu „Go Pay“ vs. v UI „Go Pay“ (odkaz) a „Gopay“ (popis brány) – kolísá branding.

## Poznámka pro krokovou vizualizaci
- `Okno Doklady → Klik Možnosti → Modal Možnosti` → tři hrany:
  - **A. Převystavit fakturu** → `Modal porovnání údajů (Převystavit disabled)` → `Refresh / Upravit fakturační údaje → změna (magenta) → Převystavit aktivní` → `Klik Převystavit fakturu → Výsledek „Faktura byla převystavena“ → Ok`.
  - **B. Vystavit dobropis** → `Formulář dobropisu (odpočty Členství/ActiBony, Maximální odpočet, toggle vrátíme částku)` → větve `Číslo účtu (zadat / Vybrat z existujících účtů / Email při chybějícím účtu)` | `Platební brána (info Gopay)` | `toggle OFF (bez vrácení)` → `Klik Pokračovat/Převystavit fakturu → Potvrzení „Opravdu si přejete vystavit dobropis?“ (Položky + Souhrn)` → `Zpět` nebo `Vystavit dobropis` → výsledek:
    - `Dobropis odeslán – QR platba (K vrácení + QR) → Ok`
    - `Částka nebyla vrácena → odkaz Administrace Go Pay → Ok`
    - `Částka byla vrácena → Ok`.
  - **C. Vystavit vrubopis** → `Formulář vrubopisu (nedokumentováno)`.

## Tooling potřeba v Atrium
- Model dokladových akcí (dobropis / vrubopis / převystavení) s vstupními formuláři, výpočtem odpočtů/DPH a potvrzovacím rekapitulačním krokem.
- Podpora porovnávacích karet (původní vs. aktuální údaje, diff highlight, disabled primary do změny).
- Stavový automat refundace (QR / platební brána → vráceno / nevráceno s externím odkazem) a vazba na existující bankovní účty a e-mail.
- Šablony výsledkových modalů (success/error alert + platební údaje + QR).
