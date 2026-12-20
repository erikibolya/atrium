# Souhrn - Promokody

- **ID:** `business/nakup-sluzeb/souhrn-promokody`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-promokody
- **Důvěryhodnost:** střední – screenshot přesně ukazuje 3 stavy komponenty `Promo kód` (prázdný, neplatný, uplatněný), ale text zmiňuje potvrzovací okno podle typu kódu, které na screenshotu není, a příklad uplatněného kódu se liší od jiné stránky (`+ 30 000 AB` zde vs. `Členství PREMIUM, 50 000 AB` na stránce Nabídka na míru).

## Shrnutí
Komponenta `Promo kód` v souhrnu objednávky na stránce Nákup služeb: uživatel zadá kód do pole a klikne `Uplatnit`, server kód validuje a podle výsledku buď zobrazí chybu `Promo kód je neplatný`, nebo kód přidá mezi uplatněné (řádek se zaškrtnutím, popisem benefitu a košem na odebrání). Podle typu kódu (Nepodmíněný, Podmíněný, Nabídka na míru) se má otevřít potvrzovací okno. Kód se validuje vždy na serveru, nikdy jen v prohlížeči.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (komponenta souhrnu na stránce Nákup služeb).
- Uživatel smí zadat kód, uplatnit ho, a uplatněný kód odebrat košem.
- Validace a rozhodnutí o typu/platnosti kódu je na serveru.

## Obrazovky a stavy
### Stav 1 – Prázdné pole (obrázek 1, horní ukázka)
- Label `Promo kód` tučně.
- Prázdný textový input s tenkým rámečkem; vpravo připojené tlačítko `Uplatnit` (teal text, oddělené svislou linkou).

### Stav 2 – Neplatný kód (obrázek 1, prostřední ukázka)
- Input vyplněný `GTUDI500`, rámeček inputu červený (error stav), tlačítko `Uplatnit` vpravo.
- Pod inputem červená chybová hláška `Promo kód je neplatný`.

### Stav 3 – Uplatněný kód (obrázek 1, dolní ukázka)
- Místo inputu box s uplatněným kódem: vlevo šedý čtvereček s černou fajfkou, vedle `GTUDI500` (tučně) a pod ním šedý podřádek `+ 30 000 AB`; vpravo oddělená ikona koše (odebrat kód).

### Poznámka k dalším screenshotům
- Na stránce `Souhrn - Nabídka na míru` je uplatněný kód zobrazen jako `GTUDI500` s podřádkem `Členství PREMIUM, 50 000 AB` a košem – jiný popis benefitu než `+ 30 000 AB` zde.

### Dle textu (bez screenshotu)
- Po odeslání kódu se podle typu kódu otevře potvrzovací okno – větve: `Nepodmíněný`, `Podmíněný`, `Nabídka na míru` (stránky mimo tento batch, jen odkazy).
- „Seznamem už uplatněných kódů“ – screenshot ukazuje jeden řádek; zda lze uplatnit více kódů najednou není jasné.

## Uživatelský průběh (kroky)
1. Uživatel v souhrnu objednávky vidí prázdné pole `Promo kód` s tlačítkem `Uplatnit`.
2. Uživatel zadá kód (např. `GTUDI500`) a klikne `Uplatnit` → systém odešle požadavek na server → server validuje kód.
3. Větev neplatný kód → input zůstane s červeným rámečkem a zobrazí se hláška `Promo kód je neplatný`.
4. Větev platný kód → podle typu kódu se otevře potvrzovací okno (Nepodmíněný / Podmíněný / Nabídka na míru) → po potvrzení se kód zobrazí jako uplatněný řádek (fajfka, kód, popis benefitu např. `+ 30 000 AB` nebo `Členství PREMIUM, 50 000 AB`, koš).
5. Klik na koš u uplatněného kódu → kód se odebere a souhrn se přepočítá (implicitní chování ikony koše).
6. Uplatněný kód se promítne do karty `Souhrn` (přidá AB / členství / cenu – dle typu kódu).

## Formuláře, pole a tabulky
- `Promo kód` – textový input (prázdný / vyplněný); validace na serveru.
- Tlačítko `Uplatnit` (teal text) – odešle kód k validaci.
- Chybový stav: červený rámeček + červený text `Promo kód je neplatný`.
- Uplatněný řádek: ikona zaškrtnutí, kód (`GTUDI500`), popis benefitu (`+ 30 000 AB` / `Členství PREMIUM, 50 000 AB`), ikona koše.
- Možnost více uplatněných kódů (v textu „seznamem už uplatněných kódů“).

## Pravidla a validace
- Kód se validuje vždy na serveru, nikdy jen v prohlížeči.
- Neplatný kód → hláška `Promo kód je neplatný` (červeně).
- Podle typu kódu se otevře potvrzovací okno: `Nepodmíněný`, `Podmíněný`, `Nabídka na míru` (detaily na samostatných stránkách).
- Uplatněný kód lze odebrat (koš).
- Příklad: `GTUDI500` – na této stránce `+ 30 000 AB`; na stránce `Souhrn - Nabídka na míru` `Členství PREMIUM, 50 000 AB` (rozpor v popisu benefitu stejného kódu – viz níže).

## Navigace a vazby
- Související stránky: `Nepodmíněný` (`/books/nakup-sluzeb/page/nepodmineny`), `Podmíněný` (`/books/nakup-sluzeb/page/podmineny`), `Nabídka na míru` (`/books/nakup-sluzeb/page/nabidka-na-miru`).
- Je součástí karty `Souhrn` na stránce `Nákup služeb`.

## Data a entity
- **Promo kód:** řetězec (např. `GTUDI500`), typ (`Nepodmíněný` / `Podmíněný` / `Nabídka na míru`), stav (prázdný / neplatný / uplatněný), popis benefitu (`+ 30 000 AB`, `Členství PREMIUM, 50 000 AB`), možnost odebrání.
- **Validace:** serverová.

## Obrázky (co na nich skutečně je)
1. **Souhrn – promo kód** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/komponenta-souhrnu-promo-kod.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/komponenta-souhrnu-promo-kod.png
   - Modrá stužka `Komponenta souhrnu - Promo kód`; tři ukázky pod sebou: (1) prázdný input `Promo kód` + `Uplatnit`; (2) input `GTUDI500` s červeným rámečkem + `Uplatnit` + červená hláška `Promo kód je neplatný`; (3) uplatněný řádek s šedým čtverečkem a fajfkou, `GTUDI500`, šedým podřádkem `+ 30 000 AB`, vpravo koš.
   - Potvrzuje text v existenci pole, tlačítka `Uplatnit`, serverové validace (chybová hláška) a uplatněného kódu. **Rozchází se / chybí:** text zmiňuje potvrzovací okno podle typu kódu – na screenshotu žádné okno není. Text říká „seznam už uplatněných kódů“ – screenshot ukazuje jen jeden řádek. Popis benefitu `+ 30 000 AB` je jiný než u stejného kódu na stránce `Souhrn - Nabídka na míru` (`Členství PREMIUM, 50 000 AB`).

## Rozpory a otevřené otázky
- **Stejný kód GTUDI500, různý benefit:** zde `+ 30 000 AB` vs. na stránce `Souhrn - Nabídka na míru` `Členství PREMIUM, 50 000 AB`. Možná mockup nekonzistence, nebo kód mění benefit podle kontextu objednávky – není vysvětleno.
- Chybí screenshot potvrzovacích oken pro jednotlivé typy kódů (`Nepodmíněný`, `Podmíněný`, `Nabídka na míru`) – jsou jen odkazy.
- Není ukázáno, jak vypadá „seznam“ více uplatněných kódů (lze kombinovat? jeden koš na kód?).
- Není vysvětleno, co dělá validace při prázdném vstupu nebo při síťové chybě.
- Není popsáno, zda uplatnění kódu mění řádky souhrnu okamžitě nebo až po potvrzení.

## Poznámka pro krokovou vizualizaci
- `Souhrn objednávky → Pole Promo kód (prázdné) + tlačítko Uplatnit`.
- `Zadat kód GTUDI500 → Klik Uplatnit → Serverová validace`.
- `Serverová validace → Neplatný kód → Červený rámeček + hláška „Promo kód je neplatný“`.
- `Serverová validace → Platný kód → Potvrzovací okno podle typu (Nepodmíněný / Podmíněný / Nabídka na míru) → Potvrzení → Uplatněný řádek (fajfka, kód, popis benefitu, koš) → Přepočet souhrnu`.
- `Uplatněný kód → Klik koš → Odebrání kódu → Přepočet souhrnu`.

## Tooling potřeba v Atrium
- Komponenta promo kódu s inputem, tlačítkem `Uplatnit`, validací na serveru, error stavem (červený rámeček + hláška) a aplikovaným řádkem (ikona fajfky, kód, popis benefitu, koš).
- Podpora typů kódu a navazujících potvrzovacích modálů (Nepodmíněný / Podmíněný / Nabídka na míru).
- Evidence nejasností: jednotný popis benefitu GTUDI500, více uplatněných kódů, prázdný vstup.
