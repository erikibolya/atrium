# Souhrn - Nabídka na míru

- **ID:** `business/nakup-sluzeb/souhrn-nabidka-na-miru`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-nabidka-na-miru
- **Důvěryhodnost:** střední – screenshot přesně zachycuje variantu souhrnu s položkou `Nabídka na míru` (a navazujícím formulářem), ale text uvádí jen „souhrn s položkou nabídky na míru a celkovou cenou“ a pravidlo o nekombinovatelnosti se standardním balíčkem; nezmíněné jsou použité AB (60 000), kompenzace +5 600 AB i uplatněný promo kód GTUDI500.

## Shrnutí
Varianta komponenty `Souhrn` na stránce Nákup služeb, kdy objednávka obsahuje položku `Nabídka na míru` místo standardního členství. Karta ukazuje jednu souhrnnou položku Nabídka na míru (49 999 Kč) s podrobnostmi (Členství PREMIUM, 60 000 AB, + 5 600 AB za kompenzaci), dopočet DPH 21 % a celkovou cenu 60 498,79 Kč. Pod souhrnem následuje blok fakturačního subjektu, uplatněného promo kódu, interního čísla objednávky, platební metody a tlačítko `Pokračovat`.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (Nákup služeb). Screenshot je výřez karty bez hlavičky, patří ale do firemního účtu.
- Nabídka na míru je speciální varianta objednávky; dle poznámky pro vývoj nahrazuje standardní balíček a nelze je kombinovat.
- Fakturační subjekt z účtu (`Google Czech Republic s.r.o.`, `IČO: 27604977`); editovatelný jen ikonou (viz rozpory na stránce `Souhrn - Stavy fakturačního subjektu`).

## Obrazovky a stavy
### Stav 1 – Souhrn s Nabídkou na míru + vyplněný formulář (obrázek 1 `souhrn-nabidka-na-miru.png`)
- Nahoře modrá dokumentační stužka `Souhrn - Nabídka na míru`.
- Bílá karta `Souhrn`:
  - řádek položky: `Nabídka na míru` `49 999 Kč`; pod názvem šedé podřádky `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`.
  - cenové řádky: `Cena bez DPH` `49 999 Kč`; `DPH 21%` `10 499,79 Kč`; `Cena celkem s DPH` `60 498,79 Kč` (tučně, světle šedý pruh).
  - `Fakturační subjekt`: box `Google Czech Republic s.r.o.` / `IČO: 27604977` + ikona editace (bez checkboxu veřejné správy v této ukázce).
  - `Promo kód`: uplatněný kód – vlevo čtvercová ikona se zaškrtnutím (fajfka), vedle `GTUDI500`, šedý podřádek `Členství PREMIUM, 50 000 AB`, vpravo ikona koše (odebrání).
  - `Vaše interní číslo objednávky`: vyplněno `IO36985214789654123`.
  - `Platební metoda`: vybráno – logo Fio banka, text `Fio banka` / `Online bankovní převod`, šipka dolů.
  - Dole uprostřed teal tlačítko `Pokračovat`.

### Poznámka k jiným screenshotům
- Stejná horní karta se žlutým pruhem `Nabídka na míru` je i na stránce `Souhrn - Stavy summary listu` (obrázek `a7zimage.png`) – tam bez okolního formuláře a bez modré stužky, jen dvě karty souhrnu.

## Uživatelský průběh (kroky)
1. Uživatel zvolí variantu `Nabídka na míru` (místo standardního balíčku členství) → v `Souhrn` se objeví jediná položka `Nabídka na míru` 49 999 Kč s podřádky `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`; nelze kombinovat se standardním balíčkem.
2. Systém dopočítá `Cena bez DPH` 49 999 Kč, `DPH 21%` 10 499,79 Kč, `Cena celkem s DPH` 60 498,79 Kč.
3. Uživatel zadá promo kód `GTUDI500` a klikne `Uplatnit` → server validuje a kód se zobrazí jako uplatněný řádek se zaškrtnutím, popisem `Členství PREMIUM, 50 000 AB` a ikonou koše pro odebrání.
4. Uživatel vyplní `Vaše interní číslo objednávky` (`IO36985214789654123`).
5. Uživatel vybere `Platební metoda` (zde `Fio banka` – `Online bankovní převod`).
6. Klik na `Pokračovat` → rekapitulace objednávky (částka musí vycházet ze souhrnu).
7. Klik na koš u uplatněného promo kódu → kód se odebere a souhrn se přepočítá (implicitní chování ikony koše).
8. Klik na ikonu editace u fakturačního subjektu → úprava fakturačních údajů.

## Formuláře, pole a tabulky
- Souhrn: položka `Nabídka na míru` (49 999 Kč) s podřádky `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`; `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`.
- `Fakturační subjekt` – název + IČO + edit ikona.
- `Promo kód` – ve stavu uplatněno: zaškrtávací ikona, kód `GTUDI500`, popis `Členství PREMIUM, 50 000 AB`, koš.
- `Vaše interní číslo objednávky` – textové pole (zde `IO36985214789654123`).
- `Platební metoda` – select s logem banky, názvem a popisem (`Fio banka` / `Online bankovní převod`).
- Tlačítko `Pokračovat`.

## Pravidla a validace
- Nabídka na míru nahrazuje standardní balíček – nelze je kombinovat (poznámka pro vývoj).
- DPH 21 %: 49 999 × 0,21 = 10 499,79 Kč; celkem 60 498,79 Kč (sedí).
- Promo kód se validuje vždy na serveru (viz stránka `Souhrn - Promokody`); uplatněný kód lze odebrat košem.
- Souhrn je jediný zdroj pravdy pro částku.
- Nabídka na míru obsahuje `Členství PREMIUM`, `60 000 AB` a kompenzaci `+ 5 600 AB`.
- Pozn.: rozpor v popisu kódu – podřádek kódu říká `Členství PREMIUM, 50 000 AB`, zatímco položka nabídky na míru říká `60 000 AB` (+ 5 600 AB za kompenzaci).

## Navigace a vazby
- Související stránka: `Nabídka na míru` (`/books/nakup-sluzeb/page/nabidka-na-miru`).
- Širší kontext: `Souhrn` (`/books/nakup-sluzeb/page/souhrn`), `Souhrn - Stavy summary listu`, `Souhrn - Promokody`, `Rekapitulace objednávky`.
- Tlačítko `Pokračovat` → `Rekapitulace objednávky`.

## Data a entity
- **Objednávka / Nabídka na míru:** název položky `Nabídka na míru`, cena 49 999 Kč, podřádky Členství PREMIUM, 60 000 AB, + 5 600 AB za kompenzaci, cena bez DPH / DPH 21 % / celkem s DPH.
- **Promo kód:** kód `GTUDI500`, popis `Členství PREMIUM, 50 000 AB`, stav uplatněno, možnost odebrat.
- **Fakturační subjekt:** `Google Czech Republic s.r.o.`, `IČO: 27604977`.
- **Interní číslo objednávky:** `IO36985214789654123`.
- **Platební metoda:** `Fio banka` (`Online bankovní převod`).

## Obrázky (co na nich skutečně je)
1. **Souhrn – nabídka na míru** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/souhrn-nabidka-na-miru.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/souhrn-nabidka-na-miru.png
   - Modrá stužka `Souhrn - Nabídka na míru`; karta `Souhrn`: `Nabídka na míru 49 999 Kč` s podřádky `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`; `Cena bez DPH 49 999 Kč`, `DPH 21% 10 499,79 Kč`, `Cena celkem s DPH 60 498,79 Kč`; `Fakturační subjekt` Google Czech Republic s.r.o. / IČO 27604977 + editace; `Promo kód` uplatněný `GTUDI500` (`Členství PREMIUM, 50 000 AB`) s košem; `Vaše interní číslo objednávky` `IO36985214789654123`; `Platební metoda` `Fio banka / Online bankovní převod`; dole `Pokračovat`.
   - Potvrzuje text (souhrn s položkou nabídky na míru a celkovou cenou) a doplňuje konkrétní čísla, kompenzaci AB, uplatněný promo kód, interní číslo a platební metodu. **Rozchází se / nedostatečné v textu:** text neuvádí 60 000 AB, +5 600 AB za kompenzaci, kód GTUDI500; popis kódu (`Členství PREMIUM, 50 000 AB`) je v rozporu s 60 000 AB v položce; na rozdíl od stránky `Souhrn` (vyplněný) chybí checkbox veřejné správy i oranžový warning k první objednávce.

## Rozpory a otevřené otázky
- **50 000 AB vs. 60 000 AB:** uplatněný kód GTUDI500 má podřádek `Členství PREMIUM, 50 000 AB`, ale Nabídka na míru obsahuje `60 000 AB` (+ 5 600 AB za kompenzaci). Není jasné, jak kód do složení zasahuje (možná jen popis benefitu kódu).
- Chybí checkbox `Objednáváme službu jako veřejná správa` a oranžový warning „Pouze u první platby“, které jsou na souhrnu jinde – není jasné, zda se na nabídku na míru nevztahují, nebo jde jen o jiný stav/screenshot.
- Není popsáno, jak se nabídka na míru vytváří/konfiguruje (stránka `Nabídka na míru` mimo batch).
- Není vysvětleno, zda lze na nabídku na míru uplatnit slevu (`Sleva na objednávku` na stránce `Souhrn - Stavy summary listu`).
- Není zřejmé, proč je u fakturačního subjektu ikona editace, když se dle vývojové poznámky nemění.

## Poznámka pro krokovou vizualizaci
- `Nákup služeb → Volba Nabídka na míru (nahrazuje standardní balíček) → Souhrn: položka Nabídka na míru 49 999 Kč (Členství PREMIUM, 60 000 AB, + 5 600 AB za kompenzaci) → Cena bez DPH / DPH 21 % / Celkem 60 498,79 Kč`.
- `Souhrn (Nabídka na míru) → Zadat promo kód GTUDI500 → Uplatnit (server validace) → Řádek GTUDI500 s popisem Členství PREMIUM, 50 000 AB + koš`.
- `Souhrn (Nabídka na míru) → Vyplnit interní číslo objednávky → Vybrat Platební metodu Fio banka → Klik Pokračovat → Rekapitulace objednávky`.
- `Uplatněný promo kód → Klik koš → Odebrání kódu a přepočet souhrnu`.
- `Klik ikona editace u Fakturačního subjektu → Úprava fakturačních údajů`.

## Tooling potřeba v Atrium
- Varianta souhrnu pro Nabídku na míru (jedna souhrnná položka s podřádky: členství, AB, kompenzace AB; dopočet DPH 21 %).
- Komponenta promo kódu ve stavu uplatněno (ikona zaškrtnutí, kód, popis, koš) s napojením na serverovou validaci.
- Vyplněné interní číslo objednávky a select platební metody s logem banky.
- Pravidlo vzájemného vyloučení Nabídky na míru a standardního balíčku.
- Evidence nejasnosti 50 000 vs. 60 000 AB a chybějících stavů (checkbox veřejné správy, warning).
