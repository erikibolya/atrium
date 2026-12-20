# Výpis účtu – Transakce

- **ID:** `admin/ucetnictvi/vypis-uctu-transakce`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-transakce
- **Důvěryhodnost:** střední – text vystihuje hlavní strukturu, ale screenshoty všech čtyř stavů používají identická mock data a ukazují drobné rozdíly proti textu (text zmiňuje „filtr“, screenshot má ikonu hledání/lupy; text „Záložky Příchozí, Odchozí a Ignorované“ – Ignorované je ve skutečnosti podzáložka u Příchozí, Odchozí vlastní podzáložky nemá).

## Shrnutí
**Výpis bankovních transakcí** v admin sekci Účetnictví. Nahoře jsou taby **Objednávky a faktury** / **Výpis účtu** a přepínač státu. Uvnitř jsou záložky **Příchozí** a **Odchozí** (s počty), vyhledávání (ikona lupy) a seznam transakcí. Příchozí transakce mají podzáložky **Nespárované / Spárované / Ignorované**; odchozí a ignorované transakce zobrazují vlastní seznam. Cílem je párovat bankovní platby s objednávkami nebo je ignorovat.

## Aktéři a oprávnění
- **Admin / účetní** v sekci Účetnictví (sidebar s aktivní položkou Účetnictví) – prohlíží transakce, páruje/ignoruje (akce v detailech na stránce Výpis účtu – Okna transakcí).
- Ostatní role nemají přístup.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Společný layout: vlevo admin sidebar **Dashboard, Firmy, Inzerce, Účetnictví (aktivní teal), Editace položek, Uživatelé**; vpravo nahoře **Oznámení**, **Odhlášení**. V obsahu taby **„Objednávky a faktury“** / **„Výpis účtu“** (aktivní s teal rámečkem). Karta přepínače státu: slovenská vlajka + **„Slovensko“** + šipka dolů. Pod ní karta se záložkami **„Příchozí (4 552 365)“** (aktivní teal rámeček) a **„Odchozí (695)“** (bílá) a čtvercové tlačítko s ikonou **lupy**. Seznam karet transakcí: teal název **„Dobra firma“**, řádek s ikonou kalendáře `16.03.2021 - 15:22`, řádek s ikonou banky `230-2546123654/0100`, řádek s ikonou dokumentu `VS: 2364895127`, vpravo světle růžový štítek s částkou **`9 999 Kč`**. Dole stránkování: neaktivní levá šipka, **1/3**, teal pravá šipka.

1. **Příchozí – nespárované** (obr. 1, `ucet-ucet-nesparovane-trim-v3.png`):
   - Nad seznamem uvnitř karty podzáložky **„Nespárované“** (aktivní teal rámeček), **„Spárované“**, **„Ignorované“**.
   - 4 ukázkové karty Dobra firma, všechny 16.03.2021 - 15:22, účet 230-2546123654/0100, VS 2364895127, 9 999 Kč.
2. **Příchozí – spárované** (obr. 2, `ucet-ucet-sparovane-trim-v3.png`):
   - Aktivní podzáložka **„Spárované“**; obsahově stejné 4 karty (mock).
3. **Odchozí** (obr. 3, `ucet-ucet-odchozi-trim-v3.png`):
   - Aktivní záložka **„Odchozí (695)“**; podzáložky Nespárované/Spárované/Ignorované **nejsou zobrazené**.
   - Karty mají jako titulek **číslo účtu** `230-2546123654/0100` (teal), datum `16.03.2021 - 15:22`, `VS: 2364895127`, štítek `9 999 Kč`.
4. **Ignorované** (obr. 4, `ucet-ucet-ignorovane-trim-v3.png`):
   - Aktivní záložka **„Příchozí (4 552 365)“** a podzáložka **„Ignorované“**; 4 karty Dobra firma jako u nespárovaných.

## Uživatelský průběh (kroky)
1. Admin otevře **Účetnictví → tab „Výpis účtu“** → systém zobrazí výpis bankovních transakcí pro zvolený stát (Slovensko).
2. Admin přepne **Příchozí (4 552 365)** / **Odchozí (695)** → systém načte odpovídající seznam; u Příchozích se zobrazí podzáložky Nespárované / Spárované / Ignorované.
3. Admin přepne podzáložku **Nespárované / Spárované / Ignorované** → systém přepne seznam (nespárované = ještě nepřiřazené objednávce; spárované = přiřazené objednávkám; ignorované = označené jako ignorované).
4. Admin klikne na kartu transakce → otevře se **Detail transakce** s akcemi Ignorovat / Spárovat / Obnovit (viz stránka Výpis účtu – Okna transakcí).
5. Tlačítko s lupou → vyhledávání v transakcích (bez detailu na této stránce).
6. Stránkování 1/3 přepíná stránky seznamu.

## Formuláře, pole a tabulky
- **Taby**: Objednávky a faktury / Výpis účtu (aktivní).
- **Přepínač státu**: Slovensko (vlajka + chevron).
- **Záložky**: Příchozí (4 552 365), Odchozí (695) + tlačítko lupa.
- **Podzáložky (jen Příchozí)**: Nespárované, Spárované, Ignorované.
- **Karta transakce**: název účtu / číslo účtu (teal), datum+čas, číslo účtu (u příchozích), VS (variabilní symbol), částka (štítek).
- **Stránkování**: ‹ 1/3 ›.

## Pravidla a validace
- Příchozí platby se dělí na nespárované (nepřiřazené objednávce), spárované (přiřazené objednávkám) a ignorované.
- Odchozí platby představují vratky/dobropisy a nemají podzáložky.
- Stránkování po 4 položkách na stránku (v ukázce 1/3).
- Pravidla párování, ignorování a obnovení jsou na stránce Výpis účtu – Okna transakcí.

## Navigace a vazby
- Taby přepínají na **Objednávky – Výpis a filtry**.
- Klik na kartu transakce → **Výpis účtu – Okna transakcí** (Detail transakce, párování, ignorování, obnovení).
- Související stránky: **Výpis účtu – Okna transakcí**, **Objednávky – Výpis a filtry**.
- Sidebar: Dashboard, Firmy, Inzerce, Účetnictví, Editace položek, Uživatelé.

## Data a entity
- **Bankovní transakce**: název účtu (Dobra firma), číslo účtu (230-2546123654/0100), datum a čas (16.03.2021 - 15:22), variabilní symbol (2364895127), částka (9 999 Kč), směr (Příchozí/Odchozí), stav párování (Nespárovaná/Spárovaná/Ignorovaná).
- **Počty**: Příchozí 4 552 365, Odchozí 695.
- **Stát**: Slovensko.

## Obrázky (co na nich skutečně je)
1. **Výpis účtu – nespárované transakce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-ucet-nesparovane-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-ucet-nesparovane-trim-v3.png
   - Aktivní tab Výpis účtu, Slovensko, Příchozí (4 552 365) / Odchozí (695) + lupa, podzáložky Nespárované (aktivní) / Spárované / Ignorované, 4 karty Dobra firma s 9 999 Kč, stránkování 1/3. Potvrzuje text.
2. **Výpis účtu – spárované transakce** – `.../2026-12/ucet-ucet-sparovane-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-ucet-sparovane-trim-v3.png
   - Stejná obrazovka s aktivní podzáložkou Spárované, obsah karet identický (mock). Potvrzuje text.
3. **Výpis účtu – odchozí transakce** – `.../2026-12/ucet-ucet-odchozi-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-ucet-odchozi-trim-v3.png
   - Aktivní záložka Odchozí (695), bez podzáložek, karty s číslem účtu 230-2546123654/0100 jako titulkem, datum, VS, 9 999 Kč. Potvrzuje text.
4. **Výpis účtu – ignorované transakce** – `.../2026-12/ucet-ucet-ignorovane-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-ucet-ignorovane-trim-v3.png
   - Příchozí + podzáložka Ignorované aktivní, 4 karty Dobra firma. Potvrzuje text.

## Rozpory a otevřené otázky
- Text: „Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí.“ – ve skutečnosti jsou jen dvě hlavní záložky (Příchozí, Odchozí), Ignorované je podzáložka Příchozích a místo filtru je ikona **lupy** (hledání). Filtr není na screenshotu vidět.
- Všechny čtyři screenshoty mají **shodná mock data** (Dobra firma, 9 999 Kč, 4 karty) bez ohledu na režim; nelze z nich poznat skutečné vizuální rozdíly mezi nespárovanou/spárovanou/ignorovanou kartou (např. jestli je u spárovaných zobrazena objednávka – detail je až na stránce Okna transakcí).
- Text u Odchozích říká „vratky, dobropisy“ – screenshot ukazuje stejné karty jako příchozí (jen bez názvu účtu). Typ pohybu v detailu je mock „Okamžitá příchozí platba“.
- Nahoře je přepínač státu Slovensko, ale sidebar obsahuje jen „Uživatelé“ (starší/kompaktnější verze menu než u objednávek).
- Není popsáno chování tlačítka lupy (rozbalení pole? filtr?).

## Poznámka pro krokovou vizualizaci
- `Admin → Účetnictví → Tab Výpis účtu` → `Přepínač státu (Slovensko)`.
- `Záložka Příchozí (4 552 365)` → `Podzáložky: Nespárované | Spárované | Ignorované` → `Seznam karet transakcí`.
- `Záložka Odchozí (695)` → `Seznam odchozích transakcí (bez podzáložek)`.
- `Klik karta transakce → Detail transakce` (větev Nespárovaná → Ignorovat/Spárovat; Spárovaná → Zavřít; Odchozí → Zavřít; Ignorovaná → Obnovit).
- `Klik lupa → Hledání (nedokumentováno)`.

## Tooling potřeba v Atrium
- Model bankovních transakcí se směrem (příchozí/odchozí), stavem párování (nespárovaná/spárovaná/ignorovaná) a počty pro záložky.
- Seznamová obrazovka s hlavními záložkami + podmíněnými podzáložkami, přepínačem země, vyhledáváním a stránkováním.
- Propojení karty transakce na detail/akce (párování/ignorování/obnovení).
