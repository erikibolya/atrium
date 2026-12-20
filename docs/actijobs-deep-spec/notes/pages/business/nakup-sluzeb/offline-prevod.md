# Offline převod

- **ID:** `business/nakup-sluzeb/offline-prevod`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/offline-prevod
- **Důvěryhodnost:** střední – screenshot 1 věrně odpovídá textu (stránka objednávky s proforma fakturou, platebními údaji a QR kódem); textová část `Modální okno` ale nesedí: popisuje modal se stejnými platebními údaji, screenshot 2 však zobrazuje modaly `Storno objednávky` a `Platba online` (výběr banky).

## Shrnutí
Objednávka s offline platbou (bankovním převodem na proforma fakturu) ve stavu `Čeká na platbu`. Stránka objednávky ukazuje metadata objednávky, souhrn položek a cen, platební údaje (variabilní symbol, číslo účtu, SWIFT, IBAN) s QR kódem k platbě, doklad `Pro forma faktura` ke stažení a akce `Stornovat` / `Zaplatit online`. Uživatel může zůstat u offline převodu, nebo přejít na online platbu přes modal `Platba online` s výběrem banky; stornování se potvrzuje modalem `Storno objednávky`. Po spárování platby se objednávka sama přepne do stavu zaplaceno.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (`frantisek.navak`, ikona osoby + hamburger v hlavičce); breadcrumb `ActiJobs - Účet společnosti - Nákup služeb`.
- Uživatel může: zobrazit detaily objednávky a platební údaje, stáhnout proforma fakturu, stornovat objednávku (s potvrzením), přejít na `Zaplatit online` (výběr banky).
- Dle textu po zvolení offline platby se okno zavře a uživatel je zpět na stránce Nákup služeb, kde mu visí nedokončená objednávka; dokud nedokončená objednávka existuje, nelze vytvořit novou (viz `Nedokončená online platba`).

## Obrazovky a stavy
### Stav 1 – Stránka objednávky s offline platbou / proforma fakturou (obrázek 1)
- Browser rám s URL `http://www.actijobs.cz`, modrá dokumentační lišta `Nákup služeb - Objednávka - Proformafaktura`.
- Hlavička: logo `ActiJobs Business` vlevo, vpravo tlačítko `frantisek.navak` + hamburger.
- Breadcrumb: `ActiJobs - Účet společnosti - Nákup služeb`.
- Karta `Objednávka 203012569`:
  - `Datum objednávky` `10.05.2021 - 15:22` (ikona kalendáře)
  - `Stav objednávky` oranžový pill `Čeká na platbu` (ikona otazníku)
  - `Interní číslo objednávky:` `IO36985214789654123`
  - `Splatnost do` `20.05.2021`
  - `Platební metoda` `Bankovním převodem - Pro forma faktura`
- Sekce `Souhrn objednávky` (ikona seznamu): `Členství CLASSIC` `999 Kč`; `50 000 AB` `45 000 Kč`; `Cena bez DPH` `45 999 Kč`; `DPH 21%` `9 660 Kč`; `Cena celkem s DPH` `55 659 Kč` (tučně, šedý pruh).
- Sekce `Platební údaje` (ikona bankovky):
  - `Variabilní symbol:` `190000096`
  - `Číslo účtu:` `2900480379/2010`
  - `SWIFT:` `FIOBCZPPXXX`
  - `IBAN:` `CZ1820100000002900480379`
  - vpravo QR kód k platbě.
- Sekce `Doklady` (ikona dokumentu): řádek s ikonou souboru `Pro forma faktura 40825215697` a ikonou stažení (download) vpravo.
- Dole tlačítka: vlevo outlined `× Stornovat`, vpravo teal `Zaplatit online` s ikonou platební karty.
- Patička: FB `Stan se naším fanouškem`; teal vyplněné `Pro firmy`, dále `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; `Copyright © 2015 ActiUnit s.r.o.`; logo `ActiUnit`.

### Stav 2 – Modály nad objednávkou (obrázek 2, contact sheet)
- Šedé pozadí s jemnou mřížkou, tři samostatná okna vedle sebe:
  - **Modal `Storno objednávky`:** bílý panel, hlavička `Storno objednávky` + teal kulaté X; text `Opravdu si přejete stornovat tuto objednávku`, tučně `Objednávka 203012569`; dole vlevo outlined teal `Ponechat`, vpravo salmon/červené `Stornovat`.
  - **Modal `Platba online` (výchozí, nevybráno):** hlavička `Platba online` + teal X; seznam 6 bank s ikonou platební karty, názvem a šedým podtextem `On-line bankovní převod`: `Air Bank`, `Creditas`, `Česká spořitelna`, `ČSOB`, `Fio banka`, `MBank`; vpravo radio kruhy (žádný vybraný); dole outlined `Zrušit` a světle teal/faded `Zaplatit` (neaktivní, protože není vybrána banka).
  - **Modal `Platba online` (vybráno):** stejný seznam, u `Air Bank` radio vyplněné černým středem, tlačítko `Zaplatit` sytě teal (aktivní).

### Dle textu (modal s platebními údaji – bez screenshotu)
- Text tvrdí, že v modálním okně jsou „stejné informace (číslo účtu, variabilní symbol, částka, QR)“ – žádný takový modal na screenshotu není.

## Uživatelský průběh (kroky)
1. Uživatel v rekapitulaci objednávky zvolí offline platbu a odešle objednávku → systém vytvoří objednávku s proforma fakturou a QR kódem; modální okno se zavře a uživatel je zpět na stránce Nákup služeb, kde vidí nedokončenou objednávku (stav `Čeká na platbu`, platební metoda `Bankovním převodem - Pro forma faktura`).
2. Na stránce objednávky uživatel vidí metadata (datum, stav `Čeká na platbu`, interní číslo, splatnost do, platební metoda), souhrn objednávky (Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč, bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, celkem 55 659 Kč), platební údaje (VS 190000096, účet 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379) a QR kód.
3. Uživatel klikne na ikonu stažení u `Pro forma faktura 40825215697` → stáhne se proforma faktura.
4. Uživatel může kliknout na `Zaplatit online` → otevře se modal `Platba online` se seznamem bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank; všechny `On-line bankovní převod`, radio).
5. V modalu `Platba online` uživatel vybere banku (např. `Air Bank`) → radio se označí, tlačítko `Zaplatit` z faded přejde na aktivní teal → klik `Zaplatit` → spustí se proces online platby (přesměrování na platební bránu – viz `Rekapitulace objednávky`).
6. V modalu `Platba online` klik `Zrušit` nebo X → modal se zavře bez platby, objednávka zůstává ve stavu `Čeká na platbu`.
7. Uživatel klikne na `Stornovat` → otevře se modal `Storno objednávky` (`Opravdu si přejete stornovat tuto objednávku`, `Objednávka 203012569`): klik `Ponechat` → zavření bez storna; klik `Stornovat` (červené) → objednávka se stornuje (dle screenshotu; důsledek pro stav není na stránce popsán).
8. Offline převod: uživatel uhradí částku na účet s VS a QR kódem → po spárování platby se objednávka sama přepne do stavu `zaplaceno`; do té doby zůstává viditelná.

## Formuláře, pole a tabulky
- Hlavička objednávky (read-only): `Datum objednávky`, `Stav objednávky` (badge), `Interní číslo objednávky`, `Splatnost do`, `Platební metoda`.
- Tabulka `Souhrn objednávky`: řádky položek (Členství CLASSIC, 50 000 AB) + `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`.
- Blok `Platební údaje`: `Variabilní symbol`, `Číslo účtu`, `SWIFT`, `IBAN`, QR kód.
- Blok `Doklady`: `Pro forma faktura 40825215697` + download.
- Modal `Storno objednávky`: tlačítka `Ponechat`, `Stornovat`, X.
- Modal `Platba online`: radio seznam bank (`Air Bank`, `Creditas`, `Česká spořitelna`, `ČSOB`, `Fio banka`, `MBank`, popis `On-line bankovní převod`), tlačítka `Zrušit`, `Zaplatit` (disabled bez výběru), X.
- Akce stránky: `Stornovat`, `Zaplatit online`.

## Pravidla a validace
- Po zvolení offline platby se okno zavře a uživatel je zpět na Nákup služeb; visí mu nedokončená objednávka s offline platbou (Proforma faktura, QR kód atp.).
- Po spárování platby se objednávka sama přepne do stavu zaplaceno; do té doby zůstává viditelná.
- Dokud nedokončená objednávka existuje, nelze vytvořit novou (stejné pravidlo jako u `Nedokončená online platba`).
- V modalu `Platba online` nelze odeslat platbu bez výběru banky – tlačítko `Zaplatit` je vizuálně faded/neaktivní (obrázek 2 nahoře), po výběru banky se aktivuje (dole).
- Storno vyžaduje potvrzení v modalu `Storno objednávky` (`Ponechat` / `Stornovat`).
- Výpočet ve screenshotu: 999 + 45 000 = 45 999 Kč; 21 % = 9 659,79 → zobrazeno 9 660 Kč; celkem 55 659 Kč.

## Navigace a vazby
- Související stránka: `Detail objednávky` (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-Usw`) – kniha Můj účet.
- Dále navazuje: `Rekapitulace objednávky` (odtud se sem přichází po volbě offline platby), `Nedokončená online platba`, `Souhrn - stavy Platební metody`, `Objednávky a faktury` (`/books/muj-ucet-sUe/page/vypis`).
- `Zaplatit online` → modal `Platba online` → výběr banky → `Zaplatit` → platební brána.
- `Stornovat` → modal `Storno objednávky`.
- Patička: `Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.

## Data a entity
- **Objednávka:** číslo `203012569`, datum objednávky `10.05.2021 - 15:22`, stav `Čeká na platbu` (případně `zaplaceno`), interní číslo `IO36985214789654123`, splatnost `20.05.2021`, platební metoda `Bankovním převodem - Pro forma faktura`.
- **Položky:** Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč; cena bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, celkem 55 659 Kč.
- **Platební údaje:** variabilní symbol `190000096`, číslo účtu `2900480379/2010`, SWIFT `FIOBCZPPXXX`, IBAN `CZ1820100000002900480379`, QR kód.
- **Doklad:** Pro forma faktura `40825215697` (ke stažení).
- **Banky pro online platbu:** Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank.
- **Uživatel:** `frantisek.navak`.

## Obrázky (co na nich skutečně je)
1. **Objednávka – proforma faktura** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/nakup-sluzeb-objednavka-proformafaktura.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/nakup-sluzeb-objednavka-proformafaktura.png
   - Plná stránka v browser rámu (URL `http://www.actijobs.cz`), lišta `Nákup služeb - Objednávka - Proformafaktura`: hlavička ActiJobs Business + `frantisek.navak`, breadcrumb, karta `Objednávka 203012569` (datum 10.05.2021 - 15:22, stav `Čeká na platbu`, interní číslo IO36985214789654123, splatnost 20.05.2021, platební metoda `Bankovním převodem - Pro forma faktura`), `Souhrn objednávky` (Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč, bez DPH 45 999 Kč, DPH 21% 9 660 Kč, celkem 55 659 Kč), `Platební údaje` (VS 190000096, účet 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379, QR kód), `Doklady` (`Pro forma faktura 40825215697` + download), tlačítka `Stornovat` a `Zaplatit online`, patička.
   - Potvrzuje text „Stránka objednávky“ (stav čeká na platbu, údaje pro převod, QR kód) a doplňuje konkrétní čísla, částky, splatnost a doklad. Pozn.: patička obsahuje `Přihlášení`/`Registrace` i když je uživatel přihlášen (`frantisek.navak`).
2. **Objednávka – okno proforma** – `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/nakup-sluzeb/offline-prevod-contact.jpg` (contact sheet) / `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/KOLnakup-sluzeb-okna-objednavka-proformafaktura.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/KOLnakup-sluzeb-okna-objednavka-proformafaktura.png
   - Tři modaly na šedém pozadí: `Storno objednávky` (`Opravdu si přejete stornovat tuto objednávku`, `Objednávka 203012569`, `Ponechat` / `Stornovat`), `Platba online` bez výběru (6 bank, nevybrané radio, faded `Zaplatit`, `Zrušit`) a `Platba online` s vybranou `Air Bank` (aktivní teal `Zaplatit`).
   - **Rozchází se s textem:** text v sekci `Modální okno` popisuje modal se stejnými informacemi jako stránka (číslo účtu, variabilní symbol, částka, QR). Screenshot žádný takový modal nemá – jsou zde modaly pro storno a pro výběr banky pro online platbu. Naopak potvrzuje text v `Zadání` (možnost `Zaplatit online` otevře okno s procesem online platby).

## Rozpory a otevřené otázky
- **Hlavní rozpor:** text „Modální okno: stejné informace v modálním okně (číslo účtu, variabilní symbol, částka, QR)“ vs. screenshot 2 = modaly `Storno objednávky` + `Platba online` (výběr banky). Buď text popisuje starší/plánovaný modal, nebo je popis špatný.
- Text v `Zadání` zmiňuje „okno“ po zvolení offline platby, které se zavře – jaké okno to je (rekapitulace?) není na této stránce vidět.
- Není popsán důsledek `Stornovat` (zmizí nedokončená objednávka? lze pak vytvořit novou?) ani kde se stornovaná objednávka zobrazí.
- Není popsáno, co se stane po kliku `Ponechat` (jen zavření modalu) – implikováno.
- Není vysvětleno, jak přesně probíhá „spárování platby“ (automaticky párování podle VS? ručně? časový limit po splatnosti?).
- Patička ukazuje `Přihlášení`/`Registrace` i při přihlášeném uživateli – mockup nekonzistence.
- Odkaz `Detail objednávky` míří do knihy `muj-ucet-sUe` (`detail-Usw`), ale screenshot je v sekci `Nákup služeb` – vztah mezi stránkou objednávky a detailem objednávky není na stránce popsán.

## Poznámka pro krokovou vizualizaci
- `Rekapitulace objednávky → Volba Offline platba → Objednat a zaplatit → Vytvořena objednávka s proforma fakturou a QR kódem → Modál se zavře → Nákup služeb: nedokončená objednávka`.
- `Nákup služeb (nedokončená objednávka, stav Čeká na platbu) → Stránka Objednávka 203012569 (metadata + Souhrn objednávky + Platební údaje s QR + Doklady: Pro forma faktura)`.
- `Objednávka → Klik ikona stažení u Pro forma faktura 40825215697 → Stažení PDF`.
- `Objednávka → Klik Zaplatit online → Modal Platba online (6 bank, radio) → Výběr banky (Air Bank) → Aktivace tlačítka Zaplatit → Klik Zaplatit → Online platební brána`.
- `Modal Platba online → Klik Zrušit / X → Zavřeno, objednávka zůstává Čeká na platbu`.
- `Objednávka → Klik Stornovat → Modal Storno objednávky (Ponechat / Stornovat)`; `Ponechat → Zavřeno`; `Stornovat → Storno objednávky`.
- `Offline převod uhrazen → Spárování platby → Objednávka se sama přepne do stavu zaplaceno`.

## Tooling potřeba v Atrium
- Stránka detailu objednávky s hlavičkou metadat (stavový badge `Čeká na platbu`), souhrnem položek/cen, platebním blokem (VS, účet, SWIFT, IBAN, QR) a blokem dokladů s downloadem.
- Modály: potvrzovací storno (`Ponechat` / `Stornovat`) a výběr banky pro online platbu (radio seznam, disabled `Zaplatit` do výběru).
- Stavy objednávky: `Čeká na platbu` → `zaplaceno` (auto po spárování), `stornováno`; blokace nové objednávky při existující nedokončené.
- Vazby na proforma fakturu/QR a na stránky Rekapitulace / Nedokončená online platba / Detail objednávky.
- Evidence rozporu textu (`Modální okno` s platebními údaji) vs. screenshotů (storno + banky).
