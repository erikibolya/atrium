# Modální okno - Nahlásit nabídku

- **ID:** `public/nabidky/modalni-okno-nahlasit-nabidku`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-nahlasit-nabidku
- **Důvěryhodnost:** vysoká — 3 screenshoty přesně pokrývají 3 kroky (formulář, souhrn, odesláno) a text s nimi sedí; drobnosti: placeholder/text popisu a předvybraná volba v kroku 1, chybí chybová hláška validace.

## Shrnutí
Nahlášení nabídky ve třech krocích: (1) formulář nahlášení s výběrem důvodu a povinným popisem, (2) souhrn s potvrzením, (3) potvrzení o úspěšném odeslání. Z nahlášení vzniká v Adminu tiket „Nahlášený inzerát“.

## Aktéři a oprávnění
- **Uchazeč na veřejném webu** (nepřihlášený i přihlášený – zadání přihlášení nevyžaduje; modal je dostupný z „Možnosti“ v detailu nabídky).
- **Admin** – zpracovatel vzniklého tiketu „Nahlášený inzerát“ (viz stránka Tikety – převzetí tiketu).
- Firma zde nevystupuje.

## Obrazovky a stavy
### Krok 1 — Formulář nahlášení (obr. 1)
- Overlay: ztmavené šedé pozadí s jemnou čtverečkovou mřížkou; bílá karta se zaoblenými rohy.
- **Hlavička:** vlevo tučný nadpis „Nahlásit nabídku“, vpravo kulaté teal tlačítko s bílým „×“.
- **Výběr důvodu (radio řádky oddělené linkami, každý s kroužkem vlevo):**
  1. „Nevhodný obsah“ – pod ním šedý popis „Nabídka obsahuje urážky/nenávistný obsah/nepravdivé informace atp.“; v screenshotu **vybráno** (teal kroužek s černým středem)
  2. „Nevhodná nabídka práce“ – šedý popis „Jedná se o práci typu multi-level marketing“
  3. „Podvodné jednání“ – bez popisu
  4. „Jiný důvod nahlášení“ – bez popisu
- **Pole Popis:** label „Popis : *“ (hvězdička teal), velká textarea s placeholderem „Např. Vulgární slovo“.
- **Patička:** vlevo bílé outlined tlačítko „Zpět“ (teal text), vpravo teal tlačítko „Pokračovat“ (bílý text).

### Krok 2 — Souhrn (obr. 2)
- **Hlavička:** „Nahlásit nabídku“ + šedý podtitul „Souhrn“, vpravo teal X.
- **Tělo:** centrovaně „Opravdu si přejete nahlásit tuto nabídku ?“ a pod ním tučně název nabídky „Asistentka sekretariátu generálního ředitele“.
- Oddělená sekce vlevo: tučně zvolený důvod „Nevhodný obsah“, pod ním šedě zadaný popis „Vulgární text“.
- **Patička:** vlevo bílé outlined „Zpět“ (teal text), vpravo teal „Nahlásit“ (bílý text).

### Krok 3 — Odesláno (obr. 3)
- **Hlavička:** „Nahlásit nabídku“ + teal X.
- **Tělo:** uprostřed světlý teal kruh s teal fajfkou; text „Nahlášení na tuto nabídku bylo úspěšně odesláno“; pod ním tučně název nabídky „Asistentka sekretariátu generálního ředitele“; pod ním maroon/růžově „Váš podnět co nejdříve prošetříme“.
- **Patička:** centrované teal tlačítko „Ok“ (bílý text).

## Uživatelský průběh (kroky)
1. Uživatel v detailu nabídky klikne na **„…“** → modal **„Možnosti“** → klik **„Nahlásit nabídku“** → otevře se **Krok 1 – Formulář nahlášení**.
2. Uživatel vybere jeden ze čtyř důvodů (Nevhodný obsah / Nevhodná nabídka práce / Podvodné jednání / Jiný důvod nahlášení) a vyplní povinné pole **Popis**.
3. Klik **„Pokračovat“** → validace (popis je povinný; přesná chybová hláška není na screenshotu) → při vyplnění přechod na **Krok 2 – Souhrn**.
4. V Kroku 2 uživatel vidí potvrzení „Opravdu si přejete nahlásit tuto nabídku?“, zvolený důvod, zadaný popis a název nabídky.
5. Klik **„Zpět“** v Kroku 2 → návrat na Krok 1 (předpoklad zachování hodnot; text neřeší).
6. Klik **„Nahlásit“** → systém odešle nahlášení → v Adminu vzniká tiket **„Nahlášený inzerát“** → zobrazí se **Krok 3 – Odesláno**.
7. Klik **„Ok“** (nebo „×“) → zavření modalu / návrat na detail.

## Formuláře, pole a tabulky
| Prvek | Typ | Povinné | Popis / hodnoty |
|---|---|---|---|
| Nevhodný obsah | radio | ano (jeden z důvodů) | sub: „Nabídka obsahuje urážky/nenávistný obsah/nepravdivé informace atp.“ |
| Nevhodná nabídka práce | radio | — | sub: „Jedná se o práci typu multi-level marketing“ |
| Podvodné jednání | radio | — | bez subtextu |
| Jiný důvod nahlášení | radio | — | bez subtextu |
| Popis : * | textarea | ano (`*`) | placeholder „Např. Vulgární slovo“ |
| Zpět | tlačítko | — | Krok 1 (návrat), Krok 2 (návrat na Krok 1) |
| Pokračovat | tlačítko (teal) | — | Krok 1 → Krok 2 |
| Nahlásit | tlačítko (teal) | — | Krok 2 → odeslání |
| Ok | tlačítko (teal) | — | Krok 3 zavření |

## Pravidla a validace
- Popis je **povinný** – „aby se tiket dal vyřešit bez doplňování“ (validace před Krokem 2).
- Z nahlášení vzniká v Adminu tiket typu **„Nahlášený inzerát“**.
- Tříkrokový wizard: Formulář → Souhrn (potvrzení „Opravdu si přejete nahlásit tuto nabídku?“) → Odesláno.
- Souhrn zobrazuje zvolený důvod, text popisu a název nabídky.

## Navigace a vazby
- Vstup: **Modální okno – Možnosti** (`/books/nabidky/page/modalni-okno-moznosti`) → „Nahlásit nabídku“.
- Admin zpracování: **Tikety – převzetí tiketu** (`/books/tikety/page/prevzeti-tiketu`) – tiket „Nahlášený inzerát“.
- Detail nabídky (návrat po „Ok“/„×“).

## Data a entity
- **Nabídka:** název („Asistentka sekretariátu generálního ředitele“), odkazovaná nabídka.
- **Nahlášení:** důvod (Nevhodný obsah / Nevhodná nabídka práce / Podvodné jednání / Jiný důvod nahlášení), popis, časová značka (impl.), stav odesláno.
- **Tiket v Adminu:** typ „Nahlášený inzerát“ vzniklý z nahlášení.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Nahlásit nabídku – formulář“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/srhimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/srhimage.png
  - Modal „Nahlásit nabídku“: radio „Nevhodný obsah“ (vybráno) s popisem, „Nevhodná nabídka práce“ s popisem, „Podvodné jednání“, „Jiný důvod nahlášení“; „Popis : *“ + textarea placeholder „Např. Vulgární slovo“; tlačítka „Zpět“ a „Pokračovat“. **Potvrzuje** text kroku 1 a doplňuje podpopisy důvodů.
- **Obrázek 2 — „Nahlásit nabídku – souhrn“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/qX2image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/qX2image.png
  - Hlavička „Nahlásit nabídku“ + „Souhrn“; „Opravdu si přejete nahlásit tuto nabídku ?“; „Asistentka sekretariátu generálního ředitele“; „Nevhodný obsah“ + „Vulgární text“; tlačítka „Zpět“ a „Nahlásit“. **Potvrzuje** text kroku 2.
- **Obrázek 3 — „Nahlásit nabídku – odesláno“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/tddimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/tddimage.png
  - Fajfka v teal kruhu, „Nahlášení na tuto nabídku bylo úspěšně odesláno“, tučně název nabídky, maroon „Váš podnět co nejdříve prošetříme“, tlačítko „Ok“. **Potvrzuje** text kroku 3.
- **Contact sheet:** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/public/nabidky/modalni-okno-nahlasit-nabidku-contact.jpg`.

## Rozpory a otevřené otázky
- Placeholder v Kroku 1 „Např. Vulgární slovo“ vs popis v souhrnu „Vulgární text“ – jen ilustrační hodnoty, ne rozpor v logice.
- Krok 1 má v screenshotu předvybraný „Nevhodný obsah“ – není jasné, zda je to výchozí volba, nebo jen stav po výběru uživatelem.
- Chybí chybová hláška/validační UI pro prázdný Popis (text jen říká, že je povinný).
- Není vysvětleno, zda „×“ v Kroku 1/2/3 zavře modal bez uložení, ani zda „Zpět“ v Kroku 2 zachová vyplněné hodnoty.
- Text neuvádí podtitul „Souhrn“ v hlavičce Kroku 2 ani fajfku v kruhu v Kroku 3 – doplněno screenshotem.
- Není popsáno, co se děje, když uživatel klikne „Nahlásit“ a odeslání selže (chybový stav).

## Poznámka pro kroková vizualizace
- `Detail nabídky` → `…` → `Modal Možnosti` → `Nahlásit nabídku` → `Krok 1 Formulář nahlášení`.
- `Krok 1` → výběr důvodu + `Popis *` → klik `Pokračovat` → validace (prázdný popis = chyba, detailně nedoloženo) → `Krok 2 Souhrn`.
- `Krok 2` → `Zpět` → `Krok 1`.
- `Krok 2` → `Nahlásit` → `(vznik tiketu Nahlášený inzerát v Adminu)` → `Krok 3 Odesláno`.
- `Krok 3` → `Ok` / `×` → `Detail nabídky`.
- Admin větev: `Tiket Nahlášený inzerát` → `Tikety – převzetí tiketu`.

## Tooling potřeba v Atrium
- Multi-step wizard modal (3 kroky) se stavem formuláře mezi kroky, radio volbami s podtituly a povinným textarea.
- Validační stav a chybová hláška, souhrnný krok s potvrzením, success stav s fajfkou.
- Handoff na Admin tiket („Nahlášený inzerát“) a evidence vzniku tiketu.
