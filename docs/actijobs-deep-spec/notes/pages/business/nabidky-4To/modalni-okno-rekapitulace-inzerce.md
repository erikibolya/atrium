# Modální okno - Rekapitulace inzerce

- **ID:** `business/nabidky-4To/modalni-okno-rekapitulace-inzerce`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-inzerce
- **Důvěryhodnost:** vysoká — 1 čitelný screenshot modalu přesně odpovídá textu (až na drobné rozdíly v popisu značek).

## Shrnutí
Rekapitulace inzerce před vystavením nabídky – potvrzovací modální okno „Inzerovat“, které shrne zvolený typ inzerce, délku vystavení, doplňky (TOP, grafické zvýraznění, horká nabídka) a cenu v ActiBonech. Po potvrzení se ActiBony odečtou a nabídka se vystaví.

## Aktéři a oprávnění
Firma / uživatel business účtu, který prošel výběrem inzerce (stránka Inzerce) a má dostatek AB/právo utrácet. Admin i běžný uživatel vidí stejný potvrzovací modal; administrator u nedostatku AB mohl předtím dobít peněženku.

## Obrazovky a stavy
1. **Modál „Inzerovat“ – potvrzení** (obr. 1, `scaled-1680-/TxVimage.png`)
   - Bílý modal na šedém pozadí, hlavička „Inzerovat“ vlevo, tyrkysové kulaté X vpravo.
   - Uprostřed otázka „Opravdu si přejete inzerovat tuto nabídku ?“ a tučně název pozice „Obchodní zástupce“.
   - Řádkový přehled (label vlevo, hodnota vpravo):
     - „Typ inzerce“ – „PLATINUM“
     - „Délka vystavení“ – „30 dní“
     - „Automatický TOP“ – „4x“
     - „Grafické zvýraznění (TIP)“ – „✓“ (fajfka)
     - „Horká nabídky“ – „14 dní“
   - Oddělený řádek „Cena“ – „3 000 AB“ (tučně).
   - Dole tlačítka „Zrušit“ (bílé s tyrkysovým textem) a „Inzerovat“ (tyrkysové s bílým textem).

## Uživatelský průběh (kroky)
1. Na obrazovce Inzerce uživatel vybere typ inzerce a klikne „Pokračovat“ → otevře se modální okno „Inzerovat“ s rekapitulací.
2. Uživatel zkontroluje typ inzerce, délku vystavení, TOP, grafické zvýraznění, horkou nabídku a cenu v AB.
3. Klikne „Zrušit“ (nebo X) → modal se zavře bez vystavení, vrací se na výběr inzerce.
4. Klikne „Inzerovat“ → systém ověří cenu proti typu a ceníku, odečte ActiBony → nabídka se vystaví a přejde do aktivního/inzerovaného stavu (navazující obrazovky nejsou na této stránce).

## Formuláře, pole a tabulky
- Potvrzovací modál (žádná editovatelná pole):
  - Typ inzerce (PLATINUM)
  - Délka vystavení (30 dní)
  - Automatický TOP (4x)
  - Grafické zvýraznění (TIP) (✓)
  - Horká nabídky (14 dní)
  - Cena (3 000 AB)
- Tlačítka „Zrušit“ / „Inzerovat“, X v hlavičce.

## Pravidla a validace
- Cena musí odpovídat zvolenému typu a aktuálnímu ceníku.
- Po potvrzení se ActiBony odečtou.
- Zobrazené benefity odpovídají zvolenému typu inzerce (PLATINUM = 30 dní, TOP 4×, grafické zvýraznění/TIP, horká nabídka 14 dní, 3 000 AB – viz stránka Inzerce).

## Navigace a vazby
- Vstup: obrazovka Inzerce → „Pokračovat“.
- Související: Potvrzující stránka inzerce (page potvrzujici-stranka-inzerce), Inzerce, Zvýhodnění.
- Po potvrzení návrat na náhled/výpis s aktivní nabídkou (není na stránce).

## Data a entity
- Nabídka – název pozice („Obchodní zástupce“), zvolený typ inzerce (PLATINUM), délka vystavení, počet automatických TOP, příznak grafického zvýraznění (TIP), délka horké nabídky, cena v ActiBonech.
- Peněženka / ActiBony – odečet ceny (3 000 AB).

## Obrázky (co na nich skutečně je)
1. **Rekapitulace inzerce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/TxVimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/TxVimage.png – modál „Inzerovat“ s otázkou, názvem pozice, pěti řádky přehledu (PLATINUM, 30 dní, 4x, ✓, 14 dní), cenou 3 000 AB a tlačítky Zrušit/Inzerovat. Potvrzuje text; drobný rozdíl: text píše „grafické zvýraznění (✓)“, screenshot má label „Grafické zvýraznění (TIP)“ a hodnotu ✓; dále label „Horká nabídky“ (gramatická zvláštnost) a „Automatický TOP 4x“ (bez ×).

## Rozpory a otevřené otázky
- Text uvádí „grafické zvýraznění (✓)“ – ve skutečnosti je popisek „Grafické zvýraznění (TIP)“ a hodnota je ✓. Kosmetický rozdíl.
- Není zobrazena chybová větev (nedostatek AB mezi krokem Pokračovat a potvrzením, souběžná změna ceníku).
- Není popsána obrazovka po potvrzení (přesměrování, success hláška) – odkaz na „Potvrzující stránka inzerce“.
- Formát „3 000 AB“ vs. jinde „3 000 AB“ – konzistentní, jen „4x“ vs. „4×“.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Obrazovka Inzerce (vybraný typ) → Pokračovat → Modál Inzerovat (rekapitulace)`.
- `Modál: Typ inzerce | Délka vystavení | Automatický TOP | Grafické zvýraznění (TIP) | Horká nabídky | Cena`.
- `Zrušit / X → zpět na výběr inzerce`.
- `Inzerovat → ověření ceny a ceníku → odečet AB → aktivní nabídka / Potvrzující stránka inzerce`.

## Tooling potřeba v Atrium
Potvrzovací rekapitulační modal generovaný z vybraného balíčku a ceníku, výpočet a odečet ceny z peněženky (atomicky), success/chybové stavy po potvrzení, napojení na stavový automat nabídky (aktivace).

