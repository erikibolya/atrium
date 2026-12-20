# Modální okno - Sdílení nabídky

- **ID:** `public/nabidky/modalni-okno-sdileni-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-sdileni-nabidky
- **Důvěryhodnost:** vysoká — jediný screenshot odpovídá textu (6 položek + tlačítko Zpět); drobné rozdíly v psaní labelů (Instagram/Instagramu, Linkedin/LinkedInu, Whats up/WhatsAppu).

## Shrnutí
Okno pro sdílení nabídky. Nabídku lze zkopírovat nebo sdílet na sociálních sítích. Klíčové pravidlo: sdílený odkaz musí vést na samostatnou stránku nabídky, ne do modálního okna (proto existuje Detail – na stránce).

## Aktéři a oprávnění
- **Uchazeč na veřejném webu** – otevírá z modalu Možnosti („Sdílet nabídku“).
- Stránka neřeší přihlášení (sdílení je veřejná akce).

## Obrazovky a stavy
### Modal „Sdílet nabídku“ (obr. 1)
- Overlay: ztmavené šedé pozadí s jemnou čtverečkovou mřížkou; bílá karta se zaoblenými rohy.
- **Hlavička:** vlevo tučný nadpis „Sdílet nabídku“, vpravo kulaté teal tlačítko s bílým „×“.
- **Šest řádků oddělených vodorovnými linkami**, každý s ikonou vlevo:
  1. Ikona prohození/rozpadu (kopírování) – „Kopírovat odkaz“
  2. Ikona Facebook „f“ – „Sdílet na Facebook“
  3. Ikona X (pták) – „Sdílet na X“
  4. Ikona Instagram (kamera) – „Sdílet na Instagram“
  5. Ikona LinkedIn „in“ – „Sdílet na Linkedin“
  6. Ikona WhatsApp (bublina s telefonem) – „Sdílet na Whats up“
- **Patička:** centrované bílé outlined tlačítko **„Zpět“** (teal text).

## Uživatelský průběh (kroky)
1. Uživatel v modalu Možnosti klikne na **„Sdílet nabídku“** → otevře se modal **„Sdílet nabídku“**.
2. Klik **„Kopírovat odkaz“** → do schránky se zkopíruje URL samostatné stránky nabídky (ne odkazu do modálního okna).
3. Klik na sociální síť (Facebook / X / Instagram / LinkedIn / Whats up) → sdílení odkazu na danou síť; sdílený odkaz vede na samostatnou stránku nabídky.
4. Klik **„Zpět“** → návrat do modalu „Možnosti“.
5. Klik **„×“** → zavření modalu.

## Formuláře, pole a tabulky
- Žádný formulář – seznam akcí s ikonami + tlačítko „Zpět“ + ×.
- Položky: Kopírovat odkaz, Sdílet na Facebook, Sdílet na X, Sdílet na Instagram, Sdílet na Linkedin, Sdílet na Whats up.

## Pravidla a validace
- **Sdílený odkaz musí vést na samostatnou stránku nabídky, ne do modálního okna** (poznámka pro vývoj).
- Sdílení je možné zkopírováním odkazu nebo přes sociální sítě.
- „Zpět“ se vrací na předchozí modal (Možnosti).

## Navigace a vazby
- Vstup: **Modální okno – Možnosti** („Sdílet nabídku“).
- Cíl sdíleného odkazu: **Detail – na stránce** (veřejná URL nabídky).
- Externí sítě: Facebook, X, Instagram, LinkedIn, WhatsApp.
- „Zpět“ → Modal Možnosti.

## Data a entity
- **Nabídka** – veřejná URL samostatné stránky (sdílený odkaz).
- **Schránka uživatele** (kopírování odkazu).
- Sdílecí odkazy sociálních sítí.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Sdílení nabídky“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/bm2image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/bm2image.png
  - Modal „Sdílet nabídku“ s teal X: řádky „Kopírovat odkaz“, „Sdílet na Facebook“, „Sdílet na X“, „Sdílet na Instagram“, „Sdílet na Linkedin“, „Sdílet na Whats up“ s ikonami; dole outlined tlačítko „Zpět“.
  - **Potvrzuje** text (6 položek + Zpět v tomto pořadí). Drobné rozdíly v psaní: screenshot „Instagram“ / „Linkedin“ / „Whats up“ vs text „Instagramu“ / „LinkedInu“ / „WhatsAppu“.

## Rozpory a otevřené otázky
- Text vs screenshot labely: „Sdílet na Instagramu“ vs „Sdílet na Instagram“; „Sdílet na LinkedInu“ vs „Sdílet na Linkedin“; „Sdílet na WhatsAppu“ vs „Sdílet na Whats up“.
- Není popsáno, jak technicky probíhá sdílení na Instagram (web nemá přímé share API) – může být jen obecný odkaz; zadání neřeší.
- Není uvedeno, zda „Kopírovat odkaz“ zobrazí potvrzení (toast) – na screenshotu není.
- Text nezmiňuje tlačítko ×, na screenshotu je.

## Poznámka pro kroková vizualizace
- `Modal Možnosti` → `Sdílet nabídku` → `Modal Sdílet nabídku`.
- `Modal Sdílet nabídku` → `Kopírovat odkaz` → `URL Detail na stránce (do schránky)`.
- `Modal Sdílet nabídku` → `Facebook / X / Instagram / Linkedin / Whats up` → `externí sdílení odkazu (samostatná stránka nabídky)`.
- `Modal Sdílet nabídku` → `Zpět` → `Modal Možnosti`; `×` → zavření.

## Tooling potřeba v Atrium
- Share sheet modal se seznamem sociálních sítí a kopírováním odkazu.
- Modelování zdrojové URL (samostatná stránka nabídky vs modal) jako invariantu sdílení.
- Návratová hrana „Zpět“ na předchozí modal (stack modálů).
