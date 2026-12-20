# Rekapitulace objednávky

- **ID:** `business/nakup-sluzeb/rekapitulace-objednavky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/rekapitulace-objednavky
- **Důvěryhodnost:** střední – screenshot potvrzuje modal `Rekapitulace objednávky` s tlačítky `Zrušit` a `Objednat a zaplatit` i zaškrtávacím souhlasem, ale částky v ukázce nesedí (Členství PREMIUM 19 999 Kč + 50 000 AB 45 000 Kč ≠ Cena bez DPH 45 999 Kč) a text zmiňuje „členství a dobu“, přičemž doba na screenshotu není.

## Shrnutí
Rekapitulační modální okno před odesláním objednávky k platbě. Zobrazuje fakturační údaje subjektu (název, adresa, IČO, DIČ), položky objednávky (členství + kompenzační AB, počet AB) s cenami, součet bez DPH, DPH 21 % a celkem s DPH, příznak osoby nepovinné k dani, zvolenou platební metodu a zaškrtávací souhlas se správností fakturačních údajů. Tlačítky `Zrušit` (návrat) a `Objednat a zaplatit` (odeslání) se rozhoduje o dalším průběhu: online platba přesměruje na platební bránu, offline platba vytvoří objednávku s proforma fakturou a QR kódem.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (modal na stránce Nákup služeb).
- Uživatel musí potvrdit zaškrtávací pole souhlasu, jinak nelze objednávku odeslat (validace).
- Po odeslání už nelze fakturační údaje měnit (text souhlasu: „po uhrazení objednávky je nebude možné změnit“).

## Obrazovky a stavy
### Stav 1 – Modal `Rekapitulace objednávky` (obrázek 1 `GMsimage.png`)
- Bílý modální panel na šedém pozadí, hlavička `Rekapitulace objednávky` + teal kulaté X vpravo nahoře.
- Blok subjektu: `Google Czech Republic s.r.o.` (tučně), `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `IČO: 27604977`, `DIČ: CZ27604977`.
- Řádky objednávky:
  - `Členství PREMIUM` `19 999 Kč`; pod názvem šedé podřádky `+ 60 000 AB`, `+ 5 600 AB za kompenzaci`.
  - `50 000 AB` `45 000 Kč`.
  - `Cena bez DPH` `45 999 Kč`.
  - `DPH 21%` `9 660 Kč`.
  - `Cena celkem s DPH` `55 659 Kč` (tučně, světle šedý pruh).
- Řádek s teal fajfkou: `Objednáváme službu jako osoba nepovinná k dani`.
- Řádek platební metody: logo Fio banka, `Fio banka` / `Online bankovní převod`.
- Zaškrtnutý checkbox (teal fajfka): `Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.`
- Patička modalu: vlevo outlined teal tlačítko `Zrušit`, vpravo teal plné tlačítko `Objednat a zaplatit`.

### Stavy po odeslání (dle textu, bez screenshotu na této stránce)
- **Online platba:** přesměrování na platební bránu. Při selhání/zrušení zůstává nedokončená objednávka (viz `Nedokončená online platba`).
- **Offline platba:** vytvoří se objednávka s proforma fakturou a QR kódem (viz `Offline převod`).
- **Nezaškrtnutý souhlas:** objednávku nelze odeslat (disabled/validační stav není na screenshotu).

## Uživatelský průběh (kroky)
1. Na stránce Nákup služeb uživatel vyplní objednávku (členství, AB, promo kód, fakturační subjekt, platební metoda) a klikne `Pokračovat` → otevře se modal `Rekapitulace objednávky` s předvyplněnými údaji ze souhrnu.
2. Modal zobrazí subjekt (název, adresa, IČO, DIČ), položky (členství + kompenzační AB, AB), ceny bez DPH / DPH 21 % / celkem s DPH, příznak osoby nepovinné k dani a platební metodu.
3. Uživatel zaškrtne checkbox `Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.`
4. Větev nezaškrtnutý checkbox → klik `Objednat a zaplatit` objednávku neodešle (bez zaškrtnutí souhlasu nelze objednávku odeslat).
5. Větev online platební metoda → klik `Objednat a zaplatit` → přesměrování na platební bránu.
6. Větev offline platební metoda → klik `Objednat a zaplatit` → vytvoří se objednávka s proforma fakturou a QR kódem (stav `Čeká na platbu`).
7. Klik `Zrušit` nebo X → modal se zavře a uživatel se vrací k úpravě objednávky bez odeslání.

## Formuláře, pole a tabulky
- Read-only blok fakturačních údajů: název firmy, adresa (ulice, město/PSČ), `IČO`, `DIČ`.
- Řádky objednávky: `Členství <tier>` (cena, podřádky `+ <počet> AB`, `+ <počet> AB za kompenzaci`), `<počet> AB` (cena), `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`.
- Řádek osoby nepovinné k dani (s fajfkou, pokud zaškrtnuto).
- Řádek platební metody (logo + název + popis).
- Checkbox souhlasu se specifickým textem (viz výše).
- Tlačítka `Zrušit` (outlined) a `Objednat a zaplatit` (teal).
- Zavírací X v hlavičce.

## Pravidla a validace
- Bez zaškrtnutí souhlasu nelze objednávku odeslat (validace na potvrzovacím checkboxu).
- Po uhrazení objednávky už nelze fakturační údaje změnit.
- Online platba → přesměrování na platební bránu; offline platba → objednávka s proforma fakturou a QR kódem.
- Částka v rekapitulaci musí vycházet ze souhrnu (souhrn je jediný zdroj pravdy), cena se dopočítává včetně DPH 21 %.
- **Rozpor v aritmetice screenshotu:** `19 999 + 45 000 = 64 999 Kč`, ale screenshot uvádí `Cena bez DPH 45 999 Kč`, `DPH 21% 9 660 Kč`, `Cena celkem s DPH 55 659 Kč` (což odpovídá spíš Členství CLASSIC 999 Kč + 50 000 AB 45 000 Kč).

## Navigace a vazby
- Přichází se z `Nákup služeb` tlačítkem `Pokračovat`.
- Online platba → platební brána; návazně `Nedokončená online platba` (`/books/nakup-sluzeb/page/nedokoncena-online-platba`).
- Offline platba → `Offline převod` (`/books/nakup-sluzeb/page/offline-prevod`) – objednávka s proforma fakturou a QR kódem.
- `Zrušit`/X → zpět na Nákup služeb.
- Související: `Souhrn` (`/books/nakup-sluzeb/page/souhrn`), `Souhrn - Promokody`, `Souhrn - stavy Platební metody`, `Souhrn - Stavy fakturačního subjektu`.

## Data a entity
- **Fakturační údaje:** `Google Czech Republic s.r.o.`, `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `IČO: 27604977`, `DIČ: CZ27604977`.
- **Objednávka:** `Členství PREMIUM` 19 999 Kč (+ 60 000 AB, + 5 600 AB za kompenzaci), `50 000 AB` 45 000 Kč; cena bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, celkem 55 659 Kč; příznak osoby nepovinné k dani (zaškrtnuto).
- **Platební metoda:** `Fio banka` – `Online bankovní převod`.
- **Souhlas:** potvrzení aktuálnosti fakturačních údajů a nevratnosti po uhrazení.

## Obrázky (co na nich skutečně je)
1. **Rekapitulace objednávky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/GMsimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/GMsimage.png
   - Modal `Rekapitulace objednávky` s X: subjekt `Google Czech Republic s.r.o.`, `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `IČO: 27604977`, `DIČ: CZ27604977`; `Členství PREMIUM 19 999 Kč` (`+ 60 000 AB`, `+ 5 600 AB za kompenzaci`); `50 000 AB 45 000 Kč`; `Cena bez DPH 45 999 Kč`; `DPH 21% 9 660 Kč`; `Cena celkem s DPH 55 659 Kč`; fajfka `Objednáváme službu jako osoba nepovinná k dani`; platební metoda `Fio banka / Online bankovní převod`; zaškrtnutý checkbox `Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.`; dole `Zrušit` a `Objednat a zaplatit`.
   - Potvrzuje vzhled a obsah modalu, tlačítka `Zrušit` / `Objednat a zaplatit`, souhlas i platební metodu. **Rozchází se s textem / samo se sebou:** (a) text zmiňuje „členství a doba“ – na screenshotu žádná doba trvání není; (b) text říká „fakturační údaje“ – screenshot je má vypsané včetně adresy a DIČ (na rozdíl od komponenty souhrnu); (c) matematická nekonzistence: PREMIUM 19 999 + 50 000 AB 45 000 = 64 999, ale uvedeno 45 999 / 9 660 / 55 659 Kč; (d) checkbox je v textu popsán obecně jako „souhlas“, screenshot má konkrétní text o aktuálnosti fakturačních údajů a nevratnosti po uhrazení; (e) checkbox je na screenshotu zaškrtnutý, stav bez zaškrtnutí (disabled tlačítko?) není zobrazen.

## Rozpory a otevřené otázky
- **Aritmetika:** 19 999 + 45 000 = 64 999 Kč vs. uvedená cena bez DPH 45 999 Kč (rozdíl 19 000 Kč). Čísla 45 999 / 9 660 / 55 659 jsou shodná s objednávkou CLASSIC 999 Kč + 50 000 AB 45 000 Kč na stránce `Offline převod` – jde zjevně o mockupovou nekonzistenci.
- **Chybějící „doba“:** text „členství a doba“ – na screenshotu není délka/období členství.
- **Souhlas:** text obecně „zaškrtávací pole souhlasu“; screenshot konkrétně „Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.“ Není zobrazen nezaškrtnutý stav ani validační hláška.
- Není vysvětleno, zda je `Objednáváme službu jako osoba nepovinná k dani` na screenshotu jen zobrazení příznaku nebo další checkbox (vypadá jako text s fajfkou, ne jako interaktivní checkbox – na rozdíl od komponenty souhrnu).
- Text zmiňuje „Délka“ i na stránce Objednávka, ale v rekapitulaci není – nekonzistentní terminologie.
- Chybí screenshot stavu „bez zaškrtnutí souhlasu“ a chování tlačítka `Objednat a zaplatit`.
- Není popsáno, co se stane po kliku `Zrušit` (zavření modalu? návrat na Nákup služeb se zachováním rozepsané objednávky?).

## Poznámka pro krokovou vizualizaci
- `Nákup služeb (vyplněná objednávka) → Klik Pokračovat → Modal Rekapitulace objednávky`.
- `Rekapitulace objednávky → Zobrazí subjekt (název, adresa, IČO, DIČ), položky, ceny bez DPH / DPH 21 % / celkem, příznak osoby nepovinné k dani, platební metodu`.
- `Rekapitulace → Zaškrtnout „Potvrzuji, že fakturační údaje jsou aktuální...“ → Klik Objednat a zaplatit`.
- `Rekapitulace → Nezaškrtnutý souhlas → Klik Objednat a zaplatit → Validace: nelze odeslat`.
- `Rekapitulace → Objednat a zaplatit (online metoda) → Přesměrování na platební bránu (úspěch / selhání → Nedokončená online platba)`.
- `Rekapitulace → Objednat a zaplatit (offline metoda) → Vytvořena objednávka s proforma fakturou + QR (Offline převod)`.
- `Rekapitulace → Klik Zrušit / X → Zavření modalu, zpět na Nákup služeb`.

## Tooling potřeba v Atrium
- Modální rekapitulace s readonly souhrnem fakturačních údajů, řádků objednávky a dopočtem DPH, řádkem platební metody a povinným potvrzovacím checkboxem.
- Validace checkboxu před odesláním + větvení na online platební bránu vs. vytvoření offline objednávky s proforma fakturou.
- Vazby na stránky Offline převod / Nedokončená online platba a na souhrn jako zdroj částky.
- Evidence mockupových nekonzistencí (aritmetika 64 999 vs. 45 999, chybějící doba členství, rozdílné texty checkboxu).
