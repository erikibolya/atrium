# Stavy - Typ práce a kde se práce vykonává

- **ID:** `public/nabidky/stavy-typ-prace-a-kde-se-prace-vykonava`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/stavy-typ-prace-a-kde-se-prace-vykonava
- **Důvěryhodnost:** nízká — text a všechny tři screenshoty se věcně rozcházejí: text popisuje štítky filtrů výpisu („Typ práce: Práce na plný úvazek“, „Lokalita: Z domova“, „Výrobní dělník / Práce v květině a na zahradě“, „Hradec Králové“), ale screenshoty ukazují úplně jiné řádky a hodnoty (část detailu nabídky: „Typ a místo výkonu práce“, „Typ práce“, „Lokality výkonu práce“, „Výjezdní místo/Pobočka/Kancelář“, „Místo pracoviště“).

## Shrnutí
Stránka měla dokumentovat stavy výpisu pro různé kombinace vyplnění polí „Typ práce“ a „Kde se práce vykonává“ – podle textu se štítky skládají z hodnot filtrů a při změně filtru se musí přepsat text nabídky. Přiložené screenshoty však nezobrazují štítky filtrů výpisu, ale karty/řádky parametrů z detailu nabídky (typ práce, lokality výkonu, adresa pracoviště, home-office/cestování).

## Aktéři a oprávnění
- **Uchazeč (veřejný web)** – prohlíží si výpis / detail nabídky s parametry typu práce a místa výkonu; obrázky neobsahují header ani uživatelské prvky, jde o výřezy karty.
- Admin/firma nevystupují.

## Obrazovky a stavy
### Stav 1 — „Práce na plný úvazek, z domova“ (text) / řádek „Typ a místo výkonu práce“ (obr. 1)
- **Text:** štítky „Typ práce: Práce na plný úvazek“ a „Lokalita: Z domova“.
- **Obrázek 1 (`IPvimage.png`):** jediný bílý řádek na světle šedém pozadí s jemnou mřížkou: vlevo šedá ikona glóbu a šedý label „Typ a místo výkonu práce“, vpravo hodnota „Z domova“ (tmavý text). Žádné štítky „Typ práce“ / „Lokalita“ zde nejsou.

### Stav 2 — „Práce v květině a na zahradě, Hradec Králové“ (text) / karta s typem práce a lokalitami (obr. 2)
- **Text:** štítky „Typ práce: Výrobní dělník / Práce v květině a na zahradě“, „Lokalita: Hradec Králové“ a doplňkové parametry vhodnosti.
- **Obrázek 2 (`m9Mimage.png`):** bílá karta se třemi řádky (label šedě s ikonou vlevo, hodnota tmavě vpravo):
  1. ikona dokumentů – „Typ práce“ → „Vyžaduje cestování / Práce s klienty v terénu“
  2. ikona auta – „Lokality výkonu práce“ → „Praha, Středočeský kraj“
  3. ikona pin – „Výjezdní místo/Pobočka/Kancelář“ → „Vršovická 150/56, Vršovice - Praha 10“

### Stav 3 — „Kombinace typu práce a místa pracoviště“ (text) / karta „Práce na stálém pracovišti“ (obr. 3)
- **Text:** štítky „Typ práce: Práce na plný úvazek“, „Místo pracoviště: Praha“, „Vzdálenost 10/50 km“ a „Vhodné pro“.
- **Obrázek 3 (`XjAimage.png`):** bílá karta se dvěma bloky:
  1. ikona dokumentů – „Typ práce“ → „Práce na stálém pracovišti“, pod hodnotou dvě odrážky s teal tečkami: „Částečně z domova/online“ a „Částečně vyžaduje cestování“.
  2. ikona pin – „Místo pracoviště“ → „Vršovická 150/56, Vršovice - Praha 10“.

## Uživatelský průběh (kroky)
Podle textu (poznámka pro vývoj):
1. Uživatel zvolí hodnoty filtrů „Typ práce“ a „Kde se práce vykonává“ → systém sestaví štítky/řádky z hodnot filtrů → při změně filtru se odpovídajícím způsobem přepíše text nabídky.
Podle screenshotů (řádky karty/detailu):
1. Uživatel otevře nabídku / její detail → vidí řádky podle vyplněných parametrů:
   - pouze práce z domova → „Typ a místo výkonu práce: Z domova“;
   - terénní práce → „Typ práce: Vyžaduje cestování / Práce s klienty v terénu“, „Lokality výkonu práce: Praha, Středočeský kraj“, „Výjezdní místo/Pobočka/Kancelář: Vršovická 150/56, Vršovice - Praha 10“;
   - práce na stálém pracovišti → „Typ práce: Práce na stálém pracovišti“ + odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“, „Místo pracoviště: Vršovická 150/56, Vršovice - Praha 10“.
2. Při změně filtru se odpovídající text/řádky nabídky přepíší (text).

## Formuláře, pole a tabulky
Žádný formulář – jde o read-only řádky karty:
| Label (šedě, s ikonou) | Možné hodnoty na screenshotech |
|---|---|
| Typ a místo výkonu práce | Z domova |
| Typ práce | Vyžaduje cestování / Práce s klienty v terénu; Práce na stálém pracovišti (+ pod-odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“) |
| Lokality výkonu práce | Praha, Středočeský kraj |
| Výjezdní místo/Pobočka/Kancelář | Vršovická 150/56, Vršovice - Praha 10 |
| Místo pracoviště | Vršovická 150/56, Vršovice - Praha 10 |

## Pravidla a validace
- Text: „štítky se skládají z hodnot filtrů; při změně filtru se musí odpovídajícím způsobem přepsat i text nabídky.“
- Zobrazení řádků je podmíněné vyplněnými hodnotami (z domova → jiný řádek než terénní práce / stálé pracoviště).
- Konkrétní mapování hodnot filtrů na texty není v zadání kvůli rozporu se screenshoty jednoznačné.

## Navigace a vazby
- Související stránka: **Výpis nabídek** (`/books/nabidky/page/vypis`).
- Screenshoty odpovídají spíše **Detailu nabídky** (sekce řádků „Typ práce“, „Místo pracoviště“ apod. – viz stránky Detail v modálním okně / Detail na stránce).

## Data a entity
- **Nabídka**: typ práce (z domova / na stálém pracovišti / vyžaduje cestování / práce s klienty v terénu), možnost částečně z domova/online, částečně vyžaduje cestování, lokality výkonu práce (kraj/e okres), výjezdní místo/pobočka/kancelář (adresa), místo pracoviště.
- **Filtr hledání**: Typ práce, Kde se práce vykonává / Lokalita, Vzdálenost, Vhodné pro.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Stav – plný úvazek, z domova“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/IPvimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/IPvimage.png
  - Řádek „Typ a místo výkonu práce“ → „Z domova“.
  - **Rozchází se** s textem (ten tvrdí štítky „Typ práce: Práce na plný úvazek“ a „Lokalita: Z domova“).
- **Obrázek 2 — „Stav – práce v květině a na zahradě“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/m9Mimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/m9Mimage.png
  - Karta: „Typ práce: Vyžaduje cestování / Práce s klienty v terénu“, „Lokality výkonu práce: Praha, Středočeský kraj“, „Výjezdní místo/Pobočka/Kancelář: Vršovická 150/56, Vršovice - Praha 10“.
  - **Rozchází se** s textem („Výrobní dělník / Práce v květině a na zahradě“, „Hradec Králové“, doplňkové parametry vhodnosti).
- **Obrázek 3 — „Stav – kombinace parametrů“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/XjAimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/XjAimage.png
  - Karta: „Typ práce: Práce na stálém pracovišti“ + odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“; „Místo pracoviště: Vršovická 150/56, Vršovice - Praha 10“.
  - **Rozchází se** s textem („Práce na plný úvazek“, „Praha“, „Vzdálenost 10/50 km“, „Vhodné pro“).
- **Contact sheet:** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/public/nabidky/stavy-typ-prace-a-kde-se-prace-vykonava-contact.jpg` (titulky #1–#3 odpovídají alt textům, obsahově se ale rozcházejí s textem stránky).

## Rozpory a otevřené otázky
- **Zásadní rozpor text vs screenshoty:** text popisuje štítky filtrů nad výpisem („Typ práce: …“, „Lokalita: …“, „Místo pracoviště: Praha“, „Vzdálenost 10/50 km“, „Vhodné pro“); screenshoty ukazují řádky detailu nabídky s jinými labely i hodnotami („Typ a místo výkonu práce“, „Lokality výkonu práce“, „Výjezdní místo/Pobočka/Kancelář“, „Práce na stálém pracovišti“, „Částečně z domova/online“, „Částečně vyžaduje cestování“).
- Nadpisy stavů („Práce v květině a na zahradě, Hradec Králové“, „Kombinace typu práce a místa pracoviště“) neodpovídají obsahu přiřazených obrázků.
- Pravděpodobně jde o starší screenshoty vs novější text (nebo naopak); nelze rozhodnout, která verze je aktuální.
- Text zmiňuje „doplňkové parametry vhodnosti“ a „Vhodné pro“ – na screenshotech není žádný takový prvek.
- Chybí vysvětlení, co přesně je „Typ práce“ vs „Typ a místo výkonu práce“ (dva podobné labely na různých obrazovkách).

## Poznámka pro kroková vizualizace
- `Filtr: Kde se práce vykonává = Z domova` → řádek `Typ a místo výkonu práce: Z domova`.
- `Filtr: Typ práce = Vyžaduje cestování / Práce s klienty v terénu` + `Lokality výkonu práce: Praha, Středočeský kraj` + adresa → karta se 3 řádky (Typ práce / Lokality výkonu práce / Výjezdní místo-Pobočka-Kancelář).
- `Detail nabídky: Práce na stálém pracovišti` → řádky `Typ práce` (s pod-odrážkami Částečně z domova/online, Částečně vyžaduje cestování) + `Místo pracoviště: Vršovická 150/56, Vršovice - Praha 10`.
- Hrana `Změna filtru` → přepis textu/řádků nabídky (dle textu).

## Tooling potřeba v Atrium
- Šablonování řádků detailu/karty podle hodnot parametrů (conditional rows, pod-odrážky, ikony).
- Evidence konfliktu mezi textovou specifikací a screenshoty (verzování zdrojů v Brief workspace).
- Vazba filtr → zobrazený text nabídky (mapování hodnot na labely).
