# Modální okno - Možnosti

- **ID:** `public/nabidky/modalni-okno-moznosti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-moznosti
- **Důvěryhodnost:** vysoká — text i jediný screenshot si odpovídají (tři položky + popisky); drobný rozdíl jen v psaní „WhatsApp“ vs „Whatsapp“.

## Shrnutí
Po kliknutí na tlačítko se třemi tečkami („…“) se zobrazí modální okno „Možnosti“ s akcemi, které lze s nabídkou provést: Sdílet nabídku, Stáhnout nabídku a Nahlásit nabídku. Okno je rozcestníkem na další modaly (Sdílení, Nahlásit) a na stažení PDF.

## Aktéři a oprávnění
- **Uchazeč na veřejném webu** – otevírá tlačítkem „…“ (v detailu nabídky, konkrétně v modálním okně detailu vpravo dole mezi tlačítky „Další nabídky inzerenta“ a hvězdou).
- Stránka neřeší rozdíl přihlášený/nepřihlášený; předpokládá se dostupné oběma.

## Obrazovky a stavy
### Modal „Možnosti“ (obr. 1)
- Overlay: ztmavené šedé pozadí s jemnou čtverečkovou mřížkou; bílá karta se zaoblenými rohy.
- **Hlavička:** vlevo tučný nadpis „Možnosti“, vpravo kulaté teal tlačítko s bílým „×“.
- **Tři řádky oddělené vodorovnými linkami**, každý s tmavou ikonou vlevo a textem vpravo:
  1. Ikona sdílení (tři propojené tečky) – **„Sdílet nabídku“**, pod ním šedý podtitul „Facebook, Instagram, Whatsapp, kopírování atp.“
  2. Ikona stahování (šipka dolů do přihrádky) – **„Stáhnout nabídku“** (bez podtitulu)
  3. Ikona megafonu/vlajky – **„Nahlásit nabídku“** (bez podtitulu)

## Uživatelský průběh (kroky)
1. Uživatel v detailu nabídky klikne na tlačítko **„…“** (tři tečky) → zobrazí se modální okno **„Možnosti“**.
2. Klik **„Sdílet nabídku“** → otevře se modal „Sdílet nabídku“ (Facebook, Instagram, WhatsApp, kopírování atp.).
3. Klik **„Stáhnout nabídku“** → systém stáhne **PDF print dané nabídky**.
4. Klik **„Nahlásit nabídku“** → otevře se modal „Nahlásit nabídku“ (krok 1 – formulář).
5. Klik **„×“** → zavření modalu a návrat na detail nabídky.

## Formuláře, pole a tabulky
- Žádný formulář – seznam tří akcí (řádky s ikonami) + tlačítko ×.
- Tabulka položek:
  | Ikona | Label | Podtitul | Akce |
  |---|---|---|---|
  | sdílení | Sdílet nabídku | Facebook, Instagram, Whatsapp, kopírování atp. | → Modal Sdílení nabídky |
  | stahování | Stáhnout nabídku | — | stažení PDF printu nabídky |
  | megafon/vlajka | Nahlásit nabídku | — | → Modal Nahlásit nabídku |

## Pravidla a validace
- „Stáhnout nabídku“ = stažení PDF printu dané nabídky.
- „Sdílet nabídku“ vede na samostatný modal Sdílení nabídky.
- „Nahlásit nabídku“ vede na samostatný modal Nahlásit nabídku.

## Navigace a vazby
- Vstup: tlačítko „…“ v detailu nabídky (v modálním okně detailu vpravo dole).
- **Modální okno – Sdílení nabídky** (`/books/nabidky/page/modalni-okno-sdileni-nabidky`).
- **Modální okno – Nahlásit nabídku** (`/books/nabidky/page/modalni-okno-nahlasit-nabidku`).
- Stažení PDF souboru nabídky.

## Data a entity
- **Nabídka** – zdroj pro PDF print a sdílení (veřejná URL samostatné stránky).
- **Nahlášení** – vstup do tiketu „Nahlášený inzerát“ v Adminu.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Modální okno Možnosti“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/wWmimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wWmimage.png
  - Modal „Možnosti“ s teal X: řádky „Sdílet nabídku“ (+ podtitul „Facebook, Instagram, Whatsapp, kopírování atp.“), „Stáhnout nabídku“, „Nahlásit nabídku“ s ikonami sdílení, stahování a megafonu.
  - **Potvrzuje** text (položky i podtitul). Drobný rozdíl: text píše „WhatsApp“, screenshot „Whatsapp“.

## Rozpory a otevřené otázky
- Text „WhatsApp“ vs screenshot „Whatsapp“.
- Text neupřesňuje, kde přesně tlačítko „…“ je; podle screenshotů detailu v modálním okně je vpravo dole vedle hvězdy (za tlačítkem „Další nabídky inzerenta“).
- Není uvedeno, zda je tlačítko „…“ dostupné i na samostatné stránce detailu (na dostupných screenshotech Detailu na stránce není vidět).
- Není řečeno, zda se „Stáhnout nabídku“ chová stejně pro přihlášené i nepřihlášené (PDF print nabídky).

## Poznámka pro kroková vizualizace
- `Detail nabídky` → klik `…` → `Modal Možnosti`.
- `Modal Možnosti` → `Sdílet nabídku` → `Modal Sdílet nabídku`.
- `Modal Možnosti` → `Stáhnout nabídku` → `Stažení PDF printu nabídky`.
- `Modal Možnosti` → `Nahlásit nabídku` → `Modal Nahlásit nabídku (Krok 1 – formulář)`.
- `Modal Možnosti` → `×` → `Detail nabídky`.

## Tooling potřeba v Atrium
- Overflow/akční modal se seznamem položek (ikona + label + podtitul).
- Modelování akce „stáhnout PDF“ a přechodů na vnořené modaly (Sdílení, Nahlásit).
- Návaznost na tlačítko „…“ v detailu nabídky.
