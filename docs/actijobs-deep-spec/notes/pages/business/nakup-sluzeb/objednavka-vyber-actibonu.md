# Objednávka - Výběr actibonů

- **ID:** `business/nakup-sluzeb/objednavka-vyber-actibonu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-actibonu
- **Důvěryhodnost:** nízká – jediný screenshot (`2Wtimage.png`) je totožný s obrázkem 3 stránky `Objednávka` a ukazuje aktivní členství PREMIUM, stav `Máte maximální možné členství` a prázdný select `- Vyberte ActiBony -`. Text ale popisuje „pole Počet ActiBonů s hodnotou a dopočtem ceny; u balíčků se zobrazuje i počet AB zdarma“ a okamžitý přepočet ceny – nic z toho na screenshotu není.

## Shrnutí
Stránka má dokumentovat výběr počtu ActiBonů v objednávce – ActiBony jsou kredity na doplňkové služby (např. zvýraznění inzerce). Dle textu jde o pole `Počet ActiBonů` s hodnotou a dopočtem ceny, u balíčků se zobrazuje počet AB zdarma a změna počtu okamžitě přepočítá cenu v souhrnu; balíčky ActiBonů mají definované hranice a hodnota mimo rozsah musí být odmítnuta. Přiložený screenshot však zachycuje jen komponentu `AktiBony` ve výchozím stavu (placeholder `- Vyberte ActiBony -`) v situaci aktivního maximálního členství, bez zadaného počtu, ceny nebo AB zdarma.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (součást bloku `Objednávka` na stránce Nákup služeb).
- Uživatel vybírá počet/balíček ActiBonů; u aktivního maximálního členství je výběr členství zablokovaný (`Máte maximální možné členství`), ale select `AktiBony` zůstává dostupný.
- Validace rozsahu hodnot probíhá (odmítnutí hodnoty mimo rozsah balíčku).

## Obrazovky a stavy
### Stav 1 – Screenshot `2Wtimage.png` (obrázek 1)
- Růžový banner nahoře: vlevo ikona průkazky, `Aktivní členství PREMIUM` (tučně růžovo-fialově) + teal info ikona ⓘ; pod tím `Vyprší za 321 dní 23.07.2025 v 1:59`.
- Karta `Objednávka`, vpravo nahoře teal outlined tlačítko `Ceník` s ikonou dokumentu.
- `Členství`: box s ikonou smajlíka a textem `Máte maximální možné členství` (bez selectu, bez ceny).
- `AktiBony`: select s ikonou diamantu vlevo, placeholder `- Vyberte ActiBony -`, šipka dolů vpravo. Bez ceny, bez počtu AB, bez řádku „zdarma“.

### Dle textu (bez odpovídajícího screenshotu)
- Pole `Počet ActiBonů` s hodnotou a dopočtem ceny.
- U balíčků se zobrazuje i počet AB zdarma.
- Změna počtu → okamžitý přepočet ceny v souhrnu.
- Balíčky ActiBonů mají definované hranice – hodnota mimo rozsah musí být odmítnuta.
- Jiné screenshoty ze stránky `Objednávka` sice ukazují select `AktiBony` s vybranými balíčky (`15 000 AB` – `14 999 Kč`; `120 000 AB` – `95 999 Kč` s podřádkem `O 30% výhodnější, členství PREMIUM zdarma`; prázdný placeholder), ale nejde o tento obrázek.

## Uživatelský průběh (kroky)
1. Uživatel na stránce Nákup služeb v bloku `Objednávka` otevře select `AktiBony` (výchozí placeholder `- Vyberte ActiBony -`).
2. Vybere balíček/počet ActiBonů → dle textu se okamžitě dopočítá cena a přepočítá se souhrn objednávky; u balíčků se zobrazí počet AB zdarma (na screenshotu není konkrétní podoba).
3. Při zadání hodnoty mimo definované hranice balíčku → systém hodnotu odmítne (chybový stav/validace; konkrétní hláška není na stránce).
4. V případě aktivního maximálního členství (screenshot) je `Členství` pouze informativní `Máte maximální možné členství` a uživatel může měnit jen `AktiBony`.
5. Odkaz `Info – ActiBony` → vysvětlení ActiBonů (k čemu jsou, jak se používají).

## Formuláře, pole a tabulky
- `AktiBony` – select s ikonou diamantu, placeholder `- Vyberte ActiBony -`; dle textu pole `Počet ActiBonů` s hodnotou, dopočtem ceny a počtem AB zdarma (na screenshotu neukázáno).
- `Členství` – v ukázce read-only box `Máte maximální možné členství`.
- Tlačítko `Ceník` v hlavičce karty `Objednávka`.
- Banner aktivního členství `Aktivní členství <TIER>` s expirací.

## Pravidla a validace
- ActiBony = kredity na doplňkové služby (např. zvýraznění inzerce).
- Změna počtu ActiBonů → okamžitý přepočet ceny v souhrnu.
- Balíčky ActiBonů mají definované hranice; hodnota mimo rozsah musí být odmítnuta.
- U balíčků se zobrazuje počet AB zdarma.
- Cena se dopočítává včetně DPH a musí se shodovat se souhrnem i rekapitulací (viz stránka `Objednávka`).

## Navigace a vazby
- Související stránka: `Info – ActiBony` (`https://bookstack.vpn.actijobs.com/books/cenik/page/info-a-napoveda`).
- Je součástí stránky `Nákup služeb` / bloku `Objednávka`; navazuje na `Objednávka` (`/books/nakup-sluzeb/page/objednavka`) a `Souhrn`.

## Data a entity
- **ActiBony:** počet AB / balíček, cena, počet AB zdarma, hranice rozsahu balíčku, využití jako kredity na doplňkové služby (zvýraznění inzerce atp.).
- **Členství:** aktivní tier (`PREMIUM`), expirace `321 dní / 23.07.2025 v 1:59`, stav maximálního členství.

## Obrázky (co na nich skutečně je)
1. **Výběr ActiBonů** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/2Wtimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/2Wtimage.png
   - Růžový banner `Aktivní členství PREMIUM` ⓘ `Vyprší za 321 dní 23.07.2025 v 1:59`; karta `Objednávka` + tlačítko `Ceník`; `Členství` box `Máte maximální možné členství`; `AktiBony` select s placeholderem `- Vyberte ActiBony -`.
   - **Rozchází se s textem:** text popisuje pole `Počet ActiBonů` s hodnotou a dopočtem ceny, počet AB zdarma u balíčků a okamžitý přepočet – screenshot ukazuje prázdný select (žádná hodnota, žádná cena, žádné AB zdarma) a stav maximálního členství. Screenshot je navíc totožný s obrázkem 3 na stránce `Objednávka` (kde je textem popisován jako „S ActiBony: zvolený balíček i počet ActiBonů 5 000 AB, doba 365 dní“ – což screenshot také neukazuje).

## Rozpory a otevřené otázky
- **Hlavní rozpor:** textový popis (pole `Počet ActiBonů`, dopočet ceny, AB zdarma, přepočet) vs. screenshot (prázdný select `- Vyberte ActiBony -`, žádná cena).
- Screenshot je duplicitní s obrázkem 3 stránky `Objednávka` a na obou stránkách je textem popisován jinak, než co skutečně zobrazuje (5 000 AB / 365 dní nikde).
- Chybí screenshot vybraného balíčku ActiBonů s cenou a AB zdarma (existuje jen na stránce `Objednávka`: 15 000 AB / 14 999 Kč, 120 000 AB / 95 999 Kč + členství PREMIUM zdarma).
- Není vysvětleno, zda je `Počet ActiBonů` volný číselný vstup, nebo select balíčků (screenshot má select).
- Nejsou uvedeny konkrétní hranice balíčků ani chybová hláška při hodnotě mimo rozsah.
- Není popsáno, jak se projeví AB zdarma v souhrnu (řádek zdarma? nižší cena?).

## Poznámka pro krokovou vizualizaci
- `Nákup služeb → Blok Objednávka → Select AktiBony (placeholder „- Vyberte ActiBony -“)`.
- `Výběr balíčku ActiBonů → Dopočet ceny + počet AB zdarma (dle textu) → Okamžitý přepočet Souhrnu`.
- `Zadání hodnoty mimo rozsah balíčku → Odmítnutí / validace (bez screenshotu)`.
- `Aktivní maximální členství (banner Aktivní členství PREMIUM) → Členství jen info „Máte maximální možné členství“ → Lze měnit pouze AktiBony`.
- `Klik Info – ActiBony → Vysvětlení ActiBonů`.

## Tooling potřeba v Atrium
- Komponenta výběru ActiBonů (select balíčků / počet) s dopočtem ceny, zobrazením AB zdarma a validací rozsahu.
- Vazba na souhrn (okamžitý přepočet) a na stav aktivního členství (blokace členství, dostupné AktiBony).
- Evidence rozporu: duplicitní/neodpovídající screenshot vs. text, chybějící UI pro `Počet ActiBonů` a AB zdarma.
