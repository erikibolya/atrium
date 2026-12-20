# Výpis účtu – Transakce

- **ID:** `admin/inzerenti-vap/vypis-uctu-transakce`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-transakce
- **Důvěryhodnost:** střední (text je stručný + 4 screenshoty/contact sheet; detail hlavní obrazovky jsem viděl v plném rozsahu, ostatní taby z contact sheetu – jsou menší, ale čitelné)

## Shrnutí
**Výpis účtu** je druhý tab v sekci Objednávky a faktury (Účetnictví konkrétního inzerenta) a zobrazuje **výpis bankovních transakcí v administraci**. Nahoře jsou taby Objednávky a faktury / Výpis účtu a přepínač státu, dále přepínač Příchozí/Odchozí s počty, vyhledávání a záložky **Nespárované / Spárované / Ignorované** se seznamem transakcí a stránkováním. Plná dokumentace komponenty je v knize Účetnictví.

## Aktéři a oprávnění
- **Admin** – prohlíží bankovní transakce, přepíná směry a stav spárování, filtruje/hledá.
- **Inzerent** – vlastník bankovního účtu/transakcí.
- Oprávnění rolí nejsou řešena.

## Obrazovky a stavy
### Společný rámec (Obr. 1–4)
- Breadcrumb nahoře „Inzerenti · Detail inzerenta · Objednávky a faktury“ (na screenshotu Obr. 1); levé menu Dashboard, Firmy, Inzerce, Editace položek, **Objednávky a faktury** (aktivní), Uživatelé (v kontaktních sheetech varianta menu).
- **Taby:** Objednávky a faktury | **Výpis účtu** (aktivní, teal rámeček).
- **Panel přepínače směru:** **Příchozí (4 552 365)** (aktivní, teal rámeček) | **Odchozí (695)** | tlačítko s lupou (hledání).
- **Záložky spárování:** Nespárované | Spárované | Ignorované (aktivní má teal rámeček).
- **Karta transakce** (bílá karta, oddělené linkami): název firmy (teal tučně, např. „Dobra firma“), datum a čas s ikonou kalendáře (16.03.2021 - 15:22), číslo účtu s ikonou banky (230-2546123654/0100), variabilní symbol s ikonou dokumentu (VS: 2364895127), vpravo růžový/narůžovělý štítek částky **9 999 Kč**.
- **Stránkování:** „◄ 1/3 ►“ (teal tlačítko vpravo).

### 1. Příchozí – nespárované – Obr. 1 (inzr-ucet-nesparovane-v2.png)
- Aktivní Přichozí, záložka **Nespárované** (teal rámeček). 4 karty (mockup stejné: Dobra firma, 16.03.2021 - 15:22, 230-2546123654/0100, VS: 2364895127, 9 999 Kč). Text: nespárované příchozí platby, které ještě nejsou přiřazené objednávce.

### 2. Příchozí – spárované – Obr. 2 (ucet-ucet-sparovane-trim-v3.png)
- Přepínač **Přichozí (57 899 Kč) | Odchozí (695 Kč)** (částky se liší od Obr. 1 – mockup), záložka **Spárované** aktivní (dle contact sheetu jsou vidět karty Dobra firma s částkami 9 999 Kč, u některých „-9 999 Kč“). Text: platby už přiřazené objednávkám.

### 3. Odchozí – Obr. 3 (ucet-ucet-odchozi-trim-v3.png)
- Aktivní **Odchozí**, záložka **Spárované** (dle contact sheetu) – karty s účtem 230-2546123654/0100, datem 16.03.2021 - 16:22, VS: 2364895127, částky 9 999 Kč (u odchozích v záporném/odlišném zobrazení). Text: odchozí platby (vratky, dobropisy).

### 4. Ignorované – Obr. 4 (ucet-ucet-ignorovane-trim-v3.png)
- Aktivní **Přichozí**, záložka **Ignorované** (teal rámeček) – 4 karty Dobra firma, 16.03.2021 - 15:22, 230-2546123654/0100, VS: 2364895127, 9 999 Kč. Text: transakce označené jako ignorované.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Objednávky a faktury** (nebo Účetnictví) → přepne tab **Výpis účtu** → zobrazí se bankovní transakce.
2. Přepne směr **Příchozí** / **Odchozí** (s počty/částkami) → seznam se přefiltruje na příchozí/odchozí platby.
3. Přepne záložku **Nespárované / Spárované / Ignorované** → zobrazí transakce v daném stavu spárování (nespárované = nepřiřazené objednávce; spárované = přiřazené objednávkám; ignorované = označené jako ignorované).
4. Použije lupu (hledání) → vyhledání transakce (bližší popis není na stránce).
5. Listuje stránkováním „1/3“.
6. Přepne zpět tab **Objednávky a faktury** → výpis objednávek (viz Objednávky – Výpis a filtry).

## Formuláře, pole a tabulky
- **Taby:** Objednávky a faktury | Výpis účtu.
- **Přepínač směru:** Příchozí (počet/částka) | Odchozí (počet/částka) | lupa.
- **Záložky:** Nespárované | Spárované | Ignorované.
- **Karta transakce:** název firmy, datum a čas, číslo účtu, variabilní symbol (VS), částka (štítek).
- **Stránkování:** 1/3 se šipkami.

## Pravidla a validace
- Transakce se dělí na **příchozí** a **odchozí**; odchozí jsou vratky a dobropisy.
- Stav spárování: **Nespárované** (nepřiřazené objednávce), **Spárované** (přiřazené objednávkám), **Ignorované** (označené jako ignorované).
- Číselné hodnoty v hlavičce (4 552 365 / 695 vs 57 899 Kč / 695 Kč) jsou mockupová data.

## Navigace a vazby
- Kniha **Účetnictví**; **Výpis účtu – Okna transakcí**, **Objednávky – Výpis a filtry**.
- Taby přepínají mezi Objednávkami a faktury a Výpisem účtu.

## Data a entity
- **Bankovní transakce:** firma/protiúčet (Dobra firma), datum a čas, číslo účtu, variabilní symbol, částka, směr (příchozí/odchozí), stav spárování (nespárované/spárované/ignorované).

## Obrázky (co na nich skutečně je)
1. **Výpis účtu – nespárované transakce** — `.../2026-12/inzr-ucet-nesparovane-v2.png` — breadcrumb „Inzerenti · Detail inzerenta · Objednávky a faktury“, taby Objednávky a faktury / Výpis účtu (aktivní), Přichozí (4 552 365) / Odchozí (695) + lupa, záložky Nespárované (aktivní) / Spárované / Ignorované, 4 karty (Dobra firma, 16.03.2021 - 15:22, 230-2546123654/0100, VS: 2364895127, 9 999 Kč), stránkování 1/3. Potvrzuje text.
2. **Výpis účtu – spárované transakce** — `.../2026-12/ucet-ucet-sparovane-trim-v3.png` — Přichozí (57 899 Kč) / Odchozí (695 Kč), záložka Spárované aktivní, karty Dobra firma s částkami. Potvrzuje text.
3. **Výpis účtu – odchozí transakce** — `.../2026-12/ucet-ucet-odchozi-trim-v3.png` — aktivní Odchozí, karty s účtem 230-2546123654/0100, datem 16.03.2021 - 16:22, VS: 2364895127, částky 9 999 Kč. Potvrzuje text.
4. **Výpis účtu – ignorované transakce** — `.../2026-12/ucet-ucet-ignorovane-trim-v3.png` — záložka Ignorované aktivní, karty Dobra firma 16.03.2021 - 15:22, 230-2546123654/0100, VS: 2364895127, 9 999 Kč. Potvrzuje text.

## Rozpory a otevřené otázky
- Číselné údaje v přepínači Příchozí/Odchozí jsou nekonzistentní mezi screenshoty (počty 4 552 365 / 695 vs částky 57 899 Kč / 695 Kč) – jde o mockup.
- Všechny karty jsou v mockupu identické (Dobra firma, stejné datum, účet, VS, částka).
- Text zmiňuje „filtr“ (`Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí`), na screenshotech je vidět jen lupa (hledání) a přepínač směru, nikoli samostatné tlačítko filtru.
- Chybí popis akcí nad transakcí (párování s objednávkou, označení jako ignorované) – na screenshotech nejsou vidět žádná akční tlačítka na kartě; pravděpodobně v modalu „Okna transakcí“ (odkaz na stránku Výpis účtu – Okna transakcí).
- Levá navigace na screenshotu neobsahuje „Inflera“/breadcrumb na Obr. 2–4 (jsou oříznuté) – drobnost.

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta → Objednávky a faktury` → tab **Výpis účtu** → `Výpis účtu – Příchozí / Nespárované`.
- Přepínač směru: `Příchozí` ↔ `Odchozí` (s počty).
- Záložky: `Nespárované` ↔ `Spárované` ↔ `Ignorované`.
- `Výpis účtu` → tab **Objednávky a faktury** → `Objednávky – Výpis a filtry`.
- Karta transakce (firma, datum, účet, VS, částka) → případně `Okna transakcí` (párování) – dokumentováno jinde.
- Tlačítko lupa → hledání transakcí; stránkování 1/3.

## Tooling potřeba v Atrium
- Taby + segmented přepínač směru s počty/částkami + záložky stavu spárování.
- Karty transakcí s částkou jako barevným štítkem a metadaty (kalendář, banka, VS) + stránkování.
- Vazba na párování transakcí / okna transakcí a objednávky.
