# Modální okno - Telefoní kontakt

- **ID:** `public/nabidky/modalni-okno-telefoni-kontakt`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-telefoni-kontakt
- **Důvěryhodnost:** vysoká — jediný screenshot přesně odpovídá textu (layout, jméno, role, telefon, poznámka, tlačítko Zavřít); drobný rozdíl jen v ilustrativním příkladu poznámky (9:00 vs 9:30).

## Shrnutí
Modální okno „Telefoní kontakt“ zobrazuje kontakt na osobu, která zajišťuje správu nabídky (přiřazená osoba k nabídce v business prostředí). Otevírá se kvůli trackování, kolik lidí si kontakt zobrazí – data mají být anonymní i v rámci requestu, dokud uživatel na tlačítko neklikne (telefon nesmí být v HTML dostupný před kliknutím; zobrazení se loguje až po otevření okna).

## Aktéři a oprávnění
- **Uchazeč na veřejném webu** – otevře kontakt z detailu nabídky (tlačítko „Zavolat“).
- **Business prostředí** je zdrojem dat: přiřazená osoba k nabídce (kontaktní osoba).
- Admin/firma zde jako uživatelé nevystupují.

## Obrazovky a stavy
### Modal „Telefoní kontakt“ (obr. 1)
- Overlay: ztmavené šedé pozadí s jemnou čtverečkovou mřížkou, přes něj bílá karta se zaoblenými rohy.
- **Hlavička:** vlevo tučný nadpis „Telefoní kontakt“ (pozor: v screenshotu i textu je „Telefoní“ bez „n“), vpravo kulaté teal tlačítko s bílým „×“.
- **Řádek 1 – osoba:** vlevo šedý zaoblený čtverec s ikonou osoby (placeholder avatar), vpravo tučně „Evelína Šikovná“, pod jménem šedě „Kontaktní osoba“.
- **Řádek 2 – telefon:** vlevo šedý zaoblený čtverec s ikonou telefonu, vpravo teal klikací číslo „+420 732 596 854“, pod ním šedě „Telefoní kontakt“; vpravo na konci řádku teal chevron „>“.
- **Řádek 3 – poznámka:** tučný tmavý label „Poznámka“, pod ním šedý text „Volejte ve všední dny od 9:30 do 17:00“.
- Řádky jsou oddělené vodorovnými linkami.
- **Patička:** centrované bílé outlined tlačítko „Zavřít“ (teal text).

## Uživatelský průběh (kroky)
1. Uživatel v detailu nabídky klikne na **„Zavolat“** → systém otevře modální okno **„Telefoní kontakt“**.
2. Až při otevření okna se načtou kontaktní data a zaloguje se zobrazení kontaktu (request před kliknutím je anonymní, telefon není v HTML předem).
3. Uživatel vidí jméno a roli kontaktní osoby, telefonní číslo (klikací, teal) a poznámku k dostupnosti.
4. Klik na telefonní číslo → zahájí telefonní hovor (tel: odkaz).
5. Klik **„Zavřít“** nebo **„×“** → zavření modalu a návrat na detail nabídky.

## Formuláře, pole a tabulky
- Žádný formulář – read-only modal.
- **Prvky:** jméno osoby, role („Kontaktní osoba“), telefonní číslo (klikací odkaz), popisek „Telefoní kontakt“, poznámka k dostupnosti, tlačítko „Zavřít“, tlačítko ×.

## Pravidla a validace
- Zobrazení kontaktu se **loguje až po otevření okna** (trackování počtu zobrazení kontaktu).
- Data mají být **anonymní i v rámci requestu**, dokud uživatel na tlačítko neklikne.
- **Telefon nesmí být v HTML dostupný před kliknutím** (načítá se až po otevření modalu).
- Kontaktní osoba = přiřazená osoba k nabídce v business prostředí.

## Navigace a vazby
- Vstup: **Detail nabídky** (modální okno / stránka) – tlačítko „Zavolat“.
- Zavření: „Zavřít“ / „×“ → zpět na detail nabídky.
- Klik na telefon → telefonní aplikace (tel:).

## Data a entity
- **Kontaktní osoba:** jméno (Evelína Šikovná), role („Kontaktní osoba“), telefonní číslo (+420 732 596 854), poznámka k dostupnosti.
- **Nabídka:** přiřazená kontaktní osoba.
- **Telemetrie:** záznam o zobrazení kontaktu (počet lidí, kteří si kontakt zobrazili).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Telefonní kontakt“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/mLJimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/mLJimage.png
  - Modal „Telefoní kontakt“ s X vpravo nahoře; řádek s placeholder avatarem „Evelína Šikovná / Kontaktní osoba“; řádek s ikonou telefonu „+420 732 596 854 / Telefoní kontakt“ + chevron „>“; „Poznámka“ + „Volejte ve všední dny od 9:30 do 17:00“; dole outlined tlačítko „Zavřít“.
  - **Potvrzuje** text (jméno, role, klikací telefon, poznámka, tlačítko Zavřít). Drobně se liší jen ilustrativní čas v poznámce (text: „9:00 do 17:00“, screenshot: „9:30 do 17:00“) a chybí „×“ v textu (text zmiňuje jen tlačítko Zavřít).

## Rozpory a otevřené otázky
- Příklad poznámky v textu „Volejte ve všední dny od 9:00 do 17:00“ vs screenshot „od 9:30 do 17:00“ – jde jen o příklad, ale pro věrnou vizualizaci použít hodnotu ze screenshotu.
- Název modalu je „Telefoní kontakt“ (stejný překlep v textu i screenshotu) – ponechat přesně.
- Není popsán přesný mechanismus „anonymního requestu“ (jak se kontakt načítá – AJAX/endpoint až po otevření) – pouze poznámka pro vývoj.
- Text nezmiňuje chevron „>“ u telefonu ani tlačítko ×, na screenshotu jsou.
- Není určeno, zda se modal otevírá i z jiného místa než „Zavolat“ v detailu (např. přímo z karty).

## Poznámka pro kroková vizualizace
- `Detail nabídky` → klik `Zavolat` → `(request na kontakt + log zobrazení)` → `Modal Telefoní kontakt` (jméno, role, telefon, poznámka).
- `Modal Telefoní kontakt` → klik na telefon `+420 732 596 854` → `tel: hovor`.
- `Modal Telefoní kontakt` → `Zavřít` nebo `×` → `Detail nabídky`.

## Tooling potřeba v Atrium
- Modelování lazy-load modalu (data/telefon se načtou až po otevření, v DOM předem nejsou).
- Trackování zobrazení kontaktu (analytics událost) a anonymizace requestu.
- Klikací telefon (tel: link) a chevron řádek.
