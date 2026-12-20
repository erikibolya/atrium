# Možnosti firmy

- **ID:** `business/muj-ucet-sUe/moznosti-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-firmy
- **Důvěryhodnost:** vysoká — text i 2 screenshoty přesně odpovídají; modal má však v hlavičce jen „Možnosti“, ne „Možnosti firmy“.

## Shrnutí
Malé modální menu `Možnosti` otevírané v Detailu firmy tlačítkem `••• Možnosti`. Nabídka akcí se řídí stavem firmy: neaktivní firma nabízí `Smazat` a `Aktivovat`; aktivní firma `Smazat` a `Deaktivovat`.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (správce účtu) otevírající detail firmy z výpisu firem.
- Akce jsou dostupné jen pro přihlášeného uživatele s právem spravovat firmy účtu (nepřihlášený modal nevidí).

## Obrazovky a stavy
1. **Neaktivní firma** (obr. 1): bílý modální dialog na šedém pozadí, hlavička `Možnosti` vlevo + teal kruhové X vpravo. Dvě položky oddělené linkou, s ikonou vlevo: `Smazat` (ikona koše), `Aktivovat` (ikona fajfky v kroužku).
2. **Aktivní firma** (obr. 2): stejný dialog; položky `Smazat` (ikona koše), `Deaktivovat` (ikona zákazu).

## Uživatelský průběh (kroky)
1. V `Detailu firmy` uživatel klikne na `••• Možnosti` → otevře se menu `Možnosti` s akcemi podle stavu firmy.
2. Neaktivní firma: klik `Aktivovat` → přechod do toku [Aktivovat firmu](aktivovat-firmu.md); klik `Smazat` → přechod do toku [Smazat firmu](smazat-firmu.md).
3. Aktivní firma: klik `Deaktivovat` → přechod do toku [Deaktivovat firmu](deaktivovat-firmu.md); klik `Smazat` → přechod do toku [Smazat firmu](smazat-firmu.md).
4. Zavření: klik X nebo mimo modal → zavření menu bez akce.

## Formuláře, pole a tabulky
- Menu položek (ikona + label):
  - neaktivní: `Smazat`, `Aktivovat`;
  - aktivní: `Smazat`, `Deaktivovat`.
- Žádná formulářová pole.

## Pravidla a validace
- Nabídka akcí závisí na stavu firmy: aktivní vs neaktivní.
- `Smazat` je dostupné v obou stavech; `Aktivovat` jen u neaktivní; `Deaktivovat` jen u aktivní.
- Vlastní pravidla (blokace při přiřazení k inzertnímu profilu, potvrzení) jsou popsána na cílových stránkách aktivace/deaktivace/smazání.

## Navigace a vazby
- Vstup: [Detail firmy](detail-firmy.md) → tlačítko `••• Možnosti`.
- Cíle: [Aktivovat firmu](aktivovat-firmu.md), [Deaktivovat firmu](deaktivovat-firmu.md), [Smazat firmu](smazat-firmu.md).
- Zpět: zavření modalu → Detail firmy.

## Data a entity
- Firma a její stav (aktivní/neaktivní).

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Možnosti firmy – neaktivní** — `subjekty-moznosti-01.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-moznosti-01.png — modal „Možnosti“ s položkami `Smazat` (koš) a `Aktivovat` (fajfka v kroužku). Potvrzuje text.
2. **Možnosti firmy – aktivní** — `subjekty-moznosti-02.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-moznosti-02.png — modal „Možnosti“ s položkami `Smazat` (koš) a `Deaktivovat` (zákaz). Potvrzuje text.

## Rozpory a otevřené otázky
- Stránka se jmenuje „Možnosti firmy“, ale modal má v hlavičce jen „Možnosti“.
- Není vidět, zda se modal otevírá jako samostatný dialog nad detailem firmy, nebo nahrazuje obsah detailu (patrně overlay).
- Není doložen stav, kdy je `Smazat` nebo `Aktivovat` nedostupné (blokace se řeší až v potvrzovacím dialogu).

## Poznámka pro kroková vizualizace
- Uzly: `Detail firmy` → `Možnosti (neaktivní firma)` / `Možnosti (aktivní firma)`.
- Hrany: neaktivní → `Aktivovat` → `Aktivovat firmu`; neaktivní → `Smazat` → `Smazat firmu`; aktivní → `Deaktivovat` → `Deaktivovat firmu`; aktivní → `Smazat` → `Smazat firmu`; X → `Detail firmy`.

## Tooling potřeba v Atrium
- Kontextové modální menu s položkami podmíněnými stavem entity a ikonami.
- Návaznost na akční toky (aktivace/deaktivace/smazání) jako samostatné uzly.
