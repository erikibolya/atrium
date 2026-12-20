# Převystavení a dobropis

- **ID:** `admin/inzerenti-vap/prevystaveni-a-dobropis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/prevystaveni-a-dobropis
- **Důvěryhodnost:** střední (text + 12 screenshotů; obrazovky jsou čitelné, ale text je místy popisuje odlišně od screenshotů – viz Rozpory)

## Shrnutí
Akce nad doklady objednávky dostupné z okna Doklady / detailu objednávky tlačítkem **Možnosti**: **Vystavit dobropis (Vrácení/Snížení částky)**, **Vystavit vrubopis (Doplatek/Zvýšení částky)** a **Převystavit fakturu (Opravit fakturační údaje)**. Stránka dokumentuje průběh převystavení faktury (porovnání původních a aktuálních fakturačních údajů, aktivace tlačítka až po změně) a vystavení dobropisu (volba odpočtu členství/ActiBonů, způsob vrácení – bankovní účet vs platební brána GoPay, potvrzení se souhrnem, výsledek s QR kódem nebo stavem vrácení). Kontext: účetnictví konkrétního inzerenta, plná dokumentace v knize Účetnictví.

## Aktéři a oprávnění
- **Admin** – provádí převystavení faktury, vystavení dobropisu/vrubopisu, vybírá účet/platební bránu.
- **Inzerent / obchodní partner (odběratel)** – příjemce dobropisu / opravné faktury.
- Platební brána **GoPay** – zpracovává vrácení částky online platby.

## Obrazovky a stavy
### 1. Možnosti dokladu – Obr. 1 (ucet-prev-okno-01.png) / Obr. 5 (ucet-dobropis-okno-01.png)
- Modal **„Možnosti“** s X (teal kolečko): řádky **Vystavit dobropis (Vrácení/Snížení částky)**, **Vystavit vrubopis (Doplatek/Zvýšení částky)**, **Převystavit fakturu (Opravit fakturační údaje)**. (Obr. 1 a 5 jsou totožné.)

### 2. Převystavení faktury – neaktivní – Obr. 2 (ucet-prev-okno-02.png)
- Modal **„Převystavit fakturu (Opravit fakturační údaje)“** s X.
- Box **„Fakturační údaje na faktuře“**: Google Czech Republic s.r.o., Stroupežnického 3191/17, 150 00 Praha 5 - Smíchov, Česká Republika, IČO: 27604977, DIČ: CZ27604977.
- Box **„Aktuální fakturační údaje“** s ikonou refresh vpravo nahoře: stejné údaje; pod ním „Aktualizováno z rejstříku 04.11.2023 - 15:35“ a odkaz **„Upravit fakturační údaje“** (ikona tužka).
- Dole **Zpět** a **Převystavit fakturu** (bledě teal = neaktivní, dokud se údaje nezmění).

### 3. Převystavení faktury – aktivní – Obr. 3 (ucet-prev-okno-03.png)
- V boxu „Aktuální fakturační údaje“ se změnily údaje: Google Czech Republic s.r.o., **Platnéřská 191/6, 110 00 Praha 1 - Staré město**, Česká Republika, IČO 27604977, DIČ CZ27604977; „Aktualizováno z rejstříku 04.11.2023 - 15:35“; odkaz Upravit fakturační údaje; tlačítko **Převystavit fakturu** je aktivní (teal).

### 4. Faktura byla převystavena – Obr. 4 (ucet-prev-okno-04.png)
- Modal **„Převystavení faktury“** s X: zelená fajfka v kruhu, „Faktura byla převystavena“; karta s novými údaji (Google Czech Republic s.r.o., Platnéřská 191/6, 110 00 Praha 1 - Staré město, IČO 27604977, DIČ CZ27604977); tlačítko **Ok**.

### 5. Vystavení dobropisu – formulář, číslo účtu – Obr. 6 (ucet-dobropis-okno-02.png)
- Modal **„Vystavit dobropis (Vrácení/Snížení částky)“** s X.
- Sekce **Členství**: box se dvěma hlavičkami „Možný odpočet 9 678,79 Kč“ | „Původní částka 9 678,79 Kč“; řádek s inputem „9 678,79“ a popiskem „Kč odpočítat“; checkbox **„Maximální možný odpočet“** (zaškrtnutý).
- Sekce **ActiBony**: box „Původní částka 12 100 Kč“ | „Možný odpočet 12 100 Kč“; input „12 100“ + „Kč odpočítat“; checkbox „Maximální možný odpočet“.
- Toggle **„Zároveň s dobropisem vrátíme vybranou částku“** (zapnuto, teal).
- Přepínač způsobu vrácení: **Číslo účtu** (aktivní, bledě teal) | **Platební brána** (neaktivní/šedá).
- Pole **Číslo účtu** a **Kód banky** (select), checkbox „Uložit tento účet“, odkaz **„Vybrat z existujících účtů“**.
- Dole **Zpět** a **Převystavit fakturu** (teal).

### 6. Vystavení dobropisu – platební brána – Obr. 7 (ucet-dobropis-okno-03.png)
- Přepínač **Platební brána** aktivní (bledě teal), Číslo účtu neaktivní; místo polí text: **„Částka bude vrácena skrze platební bránu Gopay pomocí platební metody zvolené při platbě“**.
- Dole Zpět / Převystavit fakturu (teal).

### 7. Vystavení dobropisu – smazaný účet / e-mail – Obr. 8 (ucet-dobropis-okno-04.png)
- Přepínač Číslo účtu aktivní, prázdné Číslo účtu a Kód banky, checkbox Uložit tento účet, odkaz Vybrat z existujících účtů.
- Pod tím pole **Email \*** (prázdné) a oranžová hláška **„Byl smazán účet musíš zadat email“**; tlačítka Zpět / Převystavit fakturu (teal, aktivní).
- (Text stránky tento stav popisuje jako „vybraný účet, banka a e-mail; tlačítko Převystavit fakturu aktivní“.)

### 8. Potvrzení dobropisu – Obr. 9 (ucet-dobropis-okno-05.png)
- Modal „Vystavit dobropis (Vrácení/Snížení částky)“: „Opravdu si přejete vystavit dobropis ?“; podtitul „Zároveň s dobropisem je třeba odeslat částku do banky odběratele“ / **„Platební brána“**.
- Sekce **Položky (služby actijobs.com)**:
  - Členství CLASSIC −7 999,00 Kč, DPH 21 %: −1 679,79 Kč, Cena s DPH: −9 678,79 Kč.
  - 50 000 ActiBonů −10 000 Kč, DPH 21 %: −2 100,00 Kč, Cena s DPH: −12 100,00 Kč.
- Sekce **Souhrn**: Cena celkem bez DPH −17 999,00 Kč, DPH 21 %: −3 779,79 Kč, Cena celkem: −21 778,79 Kč, **K úhradě −21 778,79 Kč** (červeně/fialově).
- Dole **Zpět** a **Vystavit dobropis** (teal).

### 9. Dobropis odeslán – QR platba – Obr. 10 (ucet-dobropis-okno-06.png)
- Zelená fajfka, „Dobropis byl odeslán“, fialový podtitul „Je třeba uhradit částku a vyrovnat se tak z odběratelem“.
- Sekce **Platební údaje**: Variabilní symbol 1900000096, Číslo účtu 2900480379/2010, IBAN CZ1820100000002900480379, SWIFT FIОBCZPPXXX, **K vrácení 49 608,79 Kč**; velký QR kód; tlačítko **Ok**.

### 10. Dobropis – částka nebyla vrácena (GoPay) – Obr. 11 (ucet-dobropis-okno-07.png)
- Červený pruh s × **„Částka nebyla vrácena“**; zelená fajfka, „Dobropis byl odeslán“, „Je třeba uhradit částku a vyrovnat se tak z odběratelem“; odkaz **„Přejít do administrace Go Pay“** (ikona externího odkazu).
- Platební údaje: Variabilní symbol 1900000096, Platební metoda „Online banking - Fio“, **K úhradě −49 608,79 Kč**; tlačítko Ok.

### 11. Dobropis – částka byla vrácena – Obr. 12 (ucet-dobropis-okno-08.png)
- Tyrkysový pruh s fajfkou **„Částka byla vrácena“**; zelená fajfka, „Dobropis byl odeslán“; Platební údaje: Variabilní symbol 1900000096, Platební metoda „Online banking - Fio“, K úhradě −49 608,79 Kč; tlačítko Ok.

## Uživatelský průběh (kroky)
1. Admin v detailu objednávky / okně Doklady otevře **Možnosti** → vybere akci: Vystavit dobropis / Vystavit vrubopis / Převystavit fakturu.
2. **Převystavení faktury:** modal porovná „Fakturační údaje na faktuře“ vs „Aktuální fakturační údaje“ (s datem aktualizace z rejstříku). Dokud se údaje neliší, je tlačítko **Převystavit fakturu** neaktivní. Odkazem **Upravit fakturační údaje** (nebo aktualizací z rejstříku) se údaje změní → tlačítko se aktivuje → klik **Převystavit fakturu** → modal „Faktura byla převystavena“ s novými údaji → Ok. (Výsledek se propíše do Dokladů – Převystavená 1, 2.)
3. **Vystavení dobropisu:** modal Vystavit dobropis → nastaví odpočet Členství a ActiBonů (input + checkbox Maximální možný odpočet) → toggle „Zároveň s dobropisem vrátíme vybranou částku“ → zvolí **Číslo účtu** (vyplní účet + kód banky, případně Uložit tento účet nebo **Vybrat z existujících účtů**) nebo **Platební brána** (GoPay – částka vrácena metodou zvolenou při platbě) → klik **Převystavit fakturu** (pokračování).
4. **Potvrzení:** „Opravdu si přejete vystavit dobropis?“ + rozpis položek (DPH, cena s DPH) + souhrn (bez DPH, DPH, celkem, k úhradě) → **Zpět** nebo **Vystavit dobropis**.
5. **Výsledek (bankovní účet):** „Dobropis byl odeslán“ + platební údaje + QR kód + K vrácení → Ok.
6. **Výsledek (platební brána GoPay):** „Dobropis byl odeslán“ → pokud částka nebyla vrácena → červený pruh „Částka nebyla vrácena“ + odkaz „Přejít do administrace Go Pay“ + K úhradě; po vrácení → tyrkysový pruh „Částka byla vrácena“ + K úhradě → Ok.
7. Zrušení: Zpět / X.

## Formuláře, pole a tabulky
- **Možnosti:** 3 akce (dobropis, vrubopis, převystavit fakturu).
- **Převystavit fakturu:** dva read-only boxy (Fakturační údaje na faktuře / Aktuální fakturační údaje), datum aktualizace, odkaz Upravit fakturační údaje, tlačítka Zpět / Převystavit fakturu.
- **Vystavit dobropis:** Členství (Možný odpočet, Původní částka, input Kč odpočítat, checkbox Maximální možný odpočet), ActiBony (Původní částka, Možný odpočet, input Kč odpočítat, checkbox Maximální možný odpočet), toggle „Zároveň s dobropisem vrátíme vybranou částku“, přepínač Číslo účtu / Platební brána, pole Číslo účtu, Kód banky, checkbox Uložit tento účet, odkaz Vybrat z existujících účtů, pole Email *; tlačítka Zpět / Převystavit fakturu.
- **Potvrzení:** text + Položky (služby actijobs.com) s DPH + Souhrn (Cena celkem bez DPH, DPH 21 %, Cena celkem, K úhradě) + Zpět / Vystavit dobropis.
- **Výsledky:** platební údaje (Variabilní symbol, Číslo účtu / Platební metoda, IBAN, SWIFT, K vrácení / K úhradě), QR kód, Ok.

## Pravidla a validace
- Převystavení faktury: tlačítko **Převystavit fakturu je nedostupné, dokud se údaje nezmění**; po změně je aktivní; výsledek „Faktura byla převystavena“ s novými údaji.
- Dobropis snižuje částky: záporné hodnoty (−7 999, −1 679,79, −9 678,79, −10 000, −2 100, −12 100, −17 999, −3 779,79, −21 778,79).
- Odpočet lze omezit checkboxem **Maximální možný odpočet** (default zaškrtnuto) – jinak ruční částka.
- Vrácení částky: buď na **bankovní účet** (číslo + kód banky; lze uložit účet, nebo vybrat z existujících účtů), nebo přes **platební bránu GoPay** (částka vrácena metodou zvolenou při platbě).
- Při smazaném účtu je vyžadován **Email \*** s hláškou „Byl smazán účet musíš zadat email“.
- Dobropis odeslaný bankovním převodem → „K vrácení“ + QR kód; přes GoPay → „K úhradě“ + stav „Částka nebyla vrácena“ (s odkazem do administrace Go Pay) / „Částka byla vrácena“.
- Vrubopis (doplatek/zvýšení částky) je v menu jen pojmenován, jeho formulář na stránce není zdokumentován.

## Navigace a vazby
- Otevírá se z okna **Doklady** tlačítkem **Možnosti** (viz Doklady); související **Výběr existujícího účtu**, **Objednávky – Stavy**, kniha **Účetnictví**.
- Odkaz **Vybrat z existujících účtů** → modal Výběr účtu (stránka Výběr existujícího účtu).
- Odkaz **Upravit fakturační údaje** → úprava fakturačních údajů (stránka Fakturační údaje).
- Odkaz **Přejít do administrace Go Pay** → externí administrace GoPay.

## Data a entity
- **Faktura / převystavení:** původní fakturační údaje, aktuální fakturační údaje, datum aktualizace z rejstříku, nová verze faktury (Převystavená 1, 2).
- **Dobropis:** odpočet členství, odpočet ActiBonů, DPH 21 %, souhrn, K úhradě, variabilní symbol, číslo účtu / platební metoda, IBAN, SWIFT, K vrácení, QR kód, stav vrácení (vráceno / nevráceno).
- **Bankovní účet / platební brána GoPay / email** pro vrácení.

## Obrázky (co na nich skutečně je)
1. **Možnosti dokladu** — `.../2026-11/ucet-prev-okno-01.png` — modal Možnosti: Vystavit dobropis (Vrácení/Snížení částky), Vystavit vrubopis (Doplatek/Zvýšení částky), Převystavit fakturu (Opravit fakturační údaje). Potvrzuje text.
2. **Převystavení faktury – neaktivní** — `.../2026-11/ucet-prev-okno-02.png` — Fakturační údaje na faktuře vs Aktuální fakturační údaje (shodné), Aktualizováno z rejstříku 04.11.2023 - 15:35, Upravit fakturační údaje, Zpět / Převystavit fakturu (neaktivní). Potvrzuje text.
3. **Převystavení faktury – aktivní** — `.../2026-11/ucet-prev-okno-03.png` — aktuální údaje změněny na Platnéřská 191/6, 110 00 Praha 1 - Staré město; Převystavit fakturu aktivní. Potvrzuje text.
4. **Faktura byla převystavena** — `.../2026-11/ucet-prev-okno-04.png` — modal Převystavení faktury, zelená fajfka „Faktura byla převystavena“, nové údaje, Ok. Potvrzuje text.
5. **Možnosti – dobropis** — `.../2026-11/ucet-dobropis-okno-01.png` — stejný modal Možnosti jako Obr. 1. Potvrzuje text.
6. **Vystavení dobropisu – formulář** — `.../2026-11/ucet-dobropis-okno-02.png` — Členství (Možný odpočet/Původní částka, Kč odpočítat, Maximální možný odpočet), ActiBony, toggle „Zároveň s dobropisem vrátíme vybranou částku“, Číslo účtu/Platební brána, Číslo účtu + Kód banky, Uložit tento účet, Vybrat z existujících účtů, Zpět / Převystavit fakturu. Potvrzuje text (vč. tlačítka Převystavit fakturu).
7. **Dobropis – vrácení platební bránou** — `.../2026-11/ucet-dobropis-okno-03.png` — přepínač Platební brána aktivní, text „Částka bude vrácena skrze platební bránu Gopay pomocí platební metody zvolené při platbě“, Zpět / Převystavit fakturu. Potvrzuje text.
8. **Dobropis – vyplněný účet** — `.../2026-11/ucet-dobropis-okno-04.png` — ve skutečnosti ukazuje **prázdný účet** + pole Email * + oranžová hláška „Byl smazán účet musíš zadat email“, Zpět / Převystavit fakturu. **Rozchází se s popisem** v textu („vybraný účet, banka a e-mail“).
9. **Potvrzení dobropisu** — `.../2026-11/ucet-dobropis-okno-05.png` — „Opravdu si přejete vystavit dobropis?“, „…částku do banky odběratele / Platební brána“, Položky (Členství CLASSIC, 50 000 ActiBonů s DPH), Souhrn (bez DPH, DPH, celkem, K úhradě −21 778,79 Kč), Zpět / Vystavit dobropis. Potvrzuje text.
10. **Dobropis odeslán – QR platba** — `.../2026-11/ucet-dobropis-okno-06.png` — „Dobropis byl odeslán“, „Je třeba uhradit částku a vyrovnat se tak s odběratelem“ (text stránky píše „s odběratelem“ / screenshot „z odběratelem“), Platební údaje, K vrácení 49 608,79 Kč, QR kód, Ok. Potvrzuje text.
11. **Dobropis – částka nebyla vrácena** — `.../2026-11/ucet-dobropis-okno-07.png` — červený pruh „Částka nebyla vrácena“, „Dobropis byl odeslán“, odkaz „Přejít do administrace Go Pay“, Platební metoda Online banking - Fio, K úhradě −49 608,79 Kč, Ok. Potvrzuje text.
12. **Dobropis – částka byla vrácena** — `.../2026-11/ucet-dobropis-okno-08.png` — tyrkysový pruh „Částka byla vrácena“, „Dobropis byl odeslán“, Platební metoda Online banking - Fio, K úhradě −49 608,79 Kč, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Obr. 8 vs text:** text popisuje „vybraný účet, banka a e-mail“, screenshot ukazuje prázdný účet a e-mail s hláškou o smazaném účtu.
- **Tlačítka dobropisu:** v kroku 1–2 dobropisového formuláře je tlačítko pojmenované „Převystavit fakturu“ (zřejmě copy chyba ze šablony převystavení), v potvrzení je „Vystavit dobropis“.
- **Potvrzení dobropisu (Obr. 9)** ukazuje „Platební brána“, i když formulář měl aktivní „Číslo účtu“ – mockup nekonzistence.
- **Částky:** K vrácení 49 608,79 Kč (Obr. 10–12) vs K úhradě −21 778,79 Kč (Obr. 9) vs souhrn objednávky 9 678,79 Kč – mockupová data.
- Text zmiňuje vrubopis jen v Možnostech, chybí jeho obrazovka.
- Překlep v podtitulu „vyrovnat se tak z odběratelem“ (správně s odběratelem).

## Poznámka pro krokovou vizualizaci
- `Detail objednávky / Okno Doklady` → **Možnosti** → modal Možnosti (3 akce).
- `Možnosti` → `Převystavit fakturu` → `Převystavení faktury – neaktivní` (Fakturační údaje na faktuře vs Aktuální fakturační údaje; tlačítko disabled) → změna údajů (Upravit fakturační údaje) → `Převystavení faktury – aktivní` → `Převystavit fakturu` → `Faktura byla převystavena` → Ok.
- `Možnosti` → `Vystavit dobropis` → `Formulář dobropisu` (odpočty Členství/ActiBony, Maximální možný odpočet, toggle vrátit částku, Číslo účtu | Platební brána, účet/kód banky/Uložit/Vybrat z existujících účtů, případně Email) → `Převystavit fakturu` (pokračovat) →
  - větev účet → `Potvrzení dobropisu` (položky + souhrn) → `Vystavit dobropis` → `Dobropis odeslán – QR platba` (K vrácení) → Ok;
  - větev GoPay → `Dobropis odeslán` → `Částka nebyla vrácena` (odkaz Přejít do administrace Go Pay) | `Částka byla vrácena`.
- `Možnosti` → `Vystavit vrubopis` (bez dokumentace formuláře).

## Tooling potřeba v Atrium
- Kontextové menu Možnosti s 3 akcemi.
- Porovnávací dialog dvou bloků údajů (původní vs aktuální) s disabled tlačítkem do změny + odkaz na editaci.
- Formulář dobropisu s vázanými součty (možný odpočet / původní částka / Kč odpočítat / checkbox maxima), toggle, segmented přepínač způsobu vrácení, podmíněná pole účtu/platební brány/emailu.
- Potvrzovací dialog s rozpisem položek a DPH souhrnem (záporné částky) a výsledkové modaly s platebními údaji, QR kódem, stavovým pruhem (červený neúspěch / tyrkysový úspěch) a externím odkazem.
