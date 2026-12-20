# Kopírování nabídky

- **ID:** `business/nabidky-4To/kopirovani-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kopirovani-nabidky
- **Důvěryhodnost:** nízká — stránka nemá žádný screenshot (0 obrázků) a sama uvádí „!!DOPLNIT!! Chybí screenshot výsledku kopírování“; chování je popsáno jen textem.

## Shrnutí
Kopírování nabídky vytvoří novou nabídku s převzatými údaji. Akce je dostupná v Možnostech u aktivní, neaktivní nabídky i u konceptu (položka „Kopírovat“). U blokované nabídky je nedostupná s odlišnými hláškami podle toho, zda má uživatel právo odblokovat. Samotná obrazovka vytvořené kopie v podkladech chybí.

## Aktéři a oprávnění
Firma / uživatel business účtu vlastnící nabídku. Dostupnost akce závisí na stavu nabídky na serveru a právech uživatele (u blokované nabídky).

## Obrazovky a stavy
- Vlastní obrazovka kopírování není doložena screenshotem.
- **Dostupné:** položka „Kopírovat“ v Možnostech u aktivní, neaktivní nabídky i u konceptu.
- **Nedostupné u blokované nabídky:**
  - bez práva: hláška „Dokud inzerci neschváleníme není možné ji kopírovat“;
  - s právem: hláška „Dokud neobnovíte inzerci není možné ji kopírovat“.
- **Výsledek dle zadání:** „Kopírovat“ přesměruje uživatele do sekce tvorby nabídky s předvyplněnými inputy podle nabídky, ze které se kopíruje.

## Uživatelský průběh (kroky)
1. Uživatel otevře Možnosti u nabídky (aktivní / neaktivní / koncept) → klikne „Kopírovat“.
2. Systém zkontroluje stav nabídky na serveru; pokud je blokovaná, akce je nedostupná s příslušnou hláškou (bez práva / s právem).
3. Při dostupné akci → systém přesměruje uživatele do sekce tvorby nabídky (Nová nabídka) s předvyplněnými vstupy podle zdrojové nabídky.
4. Uživatel upraví/zkontroluje předvyplněná pole a uloží novou nabídku (podrobnosti obrazovky nejsou doloženy).

## Formuláře, pole a tabulky
- Formulář kopie = sekce tvorby nabídky s předvyplněnými inputy ze zdrojové nabídky (konkrétní pole nejsou na stránce vyjmenována; viz Nová nabídka - stránka).
- V Možnostech položka „Kopírovat“.

## Pravidla a validace
- Kopírování musí respektovat stav nabídky na serveru.
- Dostupnost: aktivní, neaktivní, koncept.
- Nedostupnost u blokované:
  - bez práva → „Dokud inzerci neschváleníme není možné ji kopírovat“;
  - s právem → „Dokud neobnovíte inzerci není možné ji kopírovat“.
- Výsledkem je nová nabídka s převzatými údaji (není doloženo, zda se přebírají i odpovědi, inzerce, benefity apod.).

## Navigace a vazby
- Vstup: Možnosti → „Kopírovat“.
- Přesměrování do sekce tvorby nabídky („Nová nabídka – stránka“).
- Související: Možnosti podle stavu, Nová nabídka – stránka.

## Data a entity
- Nabídka – zdrojová nabídka a nová zkopírovaná nabídka (převzaté údaje/inputy), stav nabídky na serveru, práva uživatele.

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky (0 obrázků, žádný contact sheet).
- V dossieru je poznámka: „!!DOPLNIT!! Chybí screenshot výsledku kopírování.“

## Rozpory a otevřené otázky
- Zcela chybí screenshoty – nelze ověřit vzhled potvrzení, průběh přesměrování ani výslednou předvyplněnou obrazovku.
- Není popsáno, které údaje se přesně kopírují (zda i odpovědi, statistika, inzerce, stav, datum).
- Není jasné, zda kopírování vyžaduje potvrzovací dialog, nebo rovnou přesměruje.
- Není popsána validace předvyplněného formuláře ani chování u neplatných/chybějících dat zdrojové nabídky.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Možnosti (aktivní | neaktivní | koncept) → Kopírovat → Tvorba nabídky s předvyplněnými inputy`.
- `Možnosti (blokovaná bez práva) → Kopírovat disabled „Dokud inzerci neschváleníme není možné ji kopírovat“`.
- `Možnosti (blokovaná s právem) → Kopírovat disabled „Dokud neobnovíte inzerci není možné ji kopírovat“`.
- `Tvorba nabídky (předvyplněná) → úprava → uložení nové nabídky` (detail chybí).

## Tooling potřeba v Atrium
Klonování entity nabídky do formuláře nové nabídky s předvyplněním polí, kontrola stavu/práv před akcí, disabled stavy s vysvětlujícím textem, evidence vztahu „kopie zdrojové nabídky“ (pro pozdější dohledání).

