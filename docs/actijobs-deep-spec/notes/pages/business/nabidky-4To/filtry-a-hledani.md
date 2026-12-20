# Filtry a hledání

- **ID:** `business/nabidky-4To/filtry-a-hledani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/filtry-a-hledani
- **Důvěryhodnost:** vysoká (text + 8 přehledných screenshotů modálů; drobné rozpory v popiscích/datech mockupu)

## Shrnutí
Filtrování a hledání ve výpisu nabídek Business sekce. Filtry se otevírají modálním oknem „Filtry“ se čtyřmi filtrovacími poli (Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku) a tlačítkem „Zobrazit X nabídek“; hledání je samostatné modální okno „Hledání“ s polem pro fulltext podle pozice, adresy nebo lokality a výsledky seskupenými podle pozice se stavovými štítky.

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nabídky“ (výpis se záložkami Aktivní/Neaktivní/Koncepty, uživatel „frantisek.navak“).
- Filtry i hledání pracují nad nabídkami uživatele/firmy ve výpisu; výsledkem jsou karty/řádky se stavovým štítkem.

## Obrazovky a stavy
**Panel filtrů** (modál „Filtry“, bílá karta na šedém pozadí, kulaté teal tlačítko X vpravo nahoře; dole šedý pruh s teal tlačítkem „Zobrazit X nabídek“):
- Prázdný stav (obr. 1): 4 prázdná vstupní pole s labely „Kontaktní osoba“ (tučně), „Inzertní profil“ (label oranžový!), „Typ inzerce“ (tučně), „Typ úvazku“ (tučně). Dole „Zobrazit 135 nabídek“.
- Vyplněný stav (obr. 2): každý filtr má vybranou hodnotu jako štítek s křížkem uvnitř pole: „František Procent ×“, „KFC ×“ (u oranžového labelu Inzertní profil), „BRONZE ×“, „Plný úvazek ×“. Tlačítko „Zobrazit 135 nabídek“.
- Výběrové modály filtrů (stejná kostra: bílý modál, titulek vlevo, X vpravo nahoře, seznam řádků oddělených linkou):
  - „Kontaktní osoba“ (obr. 3): řádky jméno + menší šedý řádek e-mail, telefon: „František Procent / frantisek.procent@dobrafirma.cz, +420789456123“, „Karel Omáčka / frantisek.omacka@dobrafirma.cz, +420789456123“, „Adam Netáhlo / frantisek.netahlo@dobrafirma.cz, +420789456123“ (mockup – všechny e-maily začínají frantisek.).
  - „Inzertní profil“ (obr. 4): „KFC / Amrest a.s.“, „Pizza HUT / Amrest a.s.“, „Burger King / Amrest a.s.“.
  - „Typ inzerce“ (obr. 5): „BRONZE“, „SILVER“, „GOLD“, „PLATINUM“.
  - „Typ úvazku“ (obr. 6): „Plný úvazek“, „Zkrácený úvazek/Brigáda“, „Brigáda“ (poslední položka oranžově zvýrazněná/odlišná).
- Aplikované filtry ve výpisu (viz stránka Stavy nabídky / obr. J9Epg-vypis-blokace): štítky s křížkem v řádku pod záložkami (František Procent ×, KFC ×, BRONZE ×, Plný úvazek ×).

**Hledání** (modál „Hledání“):
- Prázdné (obr. 7): titulek „Hledání“, X vpravo nahoře, jedno vstupní pole s placeholderem „Název pozice, adresa, lokalita“.
- Výsledky (obr. 8): v poli zadáno „Kocou“; pod polem výsledky seskupené podle pozice, každá skupina má teal tučný nadpis, ikony atributů (pin lokality, info doplňku, glóbus, osoba, bublina) a vpravo dole stavový štítek:
  - „Číšník/Servírka“ – Kocourkova 456/16, Jihlava; Vendelin Pizděč; 0 Neposouzených; štítek „Aktivní“ (světle teal).
  - „Obchodní zástupce“ – Kocourkova 456/16, Jihlava; Částečně vyžaduje cestování; Převážně z domova/online; Vendelin Pizděč; 0 Neposouzených; štítek „Neaktivní“ (šedý).
  - „Kuchař“ – Vendelin Pizděč; štítek „Koncept“ (šedý).
- Text uvádí výsledky seskupené (Číšník/Servírka, Obchodní zástupce, Kuchař) a stavový štítek u každé.

## Uživatelský průběh (kroky)
1. Uživatel ve výpisu nabídek klikne na „Filtry“ → otevře se modál „Filtry“ se 4 poli a tlačítkem „Zobrazit X nabídek“.
2. Klik do pole „Kontaktní osoba“ → modál/seznam kontaktních osob (jméno, e-mail, telefon) → výběr osoby → hodnota se zobrazí jako štítek s křížkem.
3. Klik do pole „Inzertní profil“ → seznam inzertních profilů (KFC, Pizza HUT, Burger King + firma Amrest a.s.) → výběr → štítek s křížkem.
4. Klik do pole „Typ inzerce“ → seznam BRONZE / SILVER / GOLD / PLATINUM → výběr → štítek.
5. Klik do pole „Typ úvazku“ → seznam Plný úvazek / Zkrácený úvazek/Brigáda / Brigáda → výběr → štítek.
6. Klik na křížek u štítku → hodnota filtru se odebere (prázdné pole).
7. Klik na „Zobrazit X nabídek“ → aplikace filtrů na výpis; aktivní filtry se zobrazí jako štítky s křížkem v řádku pod záložkami; počet v tlačítku se mění podle výsledků („135 nabídek“).
8. Klik na lupu (hledání) ve výpisu → modál „Hledání“; zadání výrazu (např. „Kocou“) → výsledky seskupené podle pozice se stavovým štítkem (Aktivní / Neaktivní / Koncept); klik na X → zavření.

## Formuláře, pole a tabulky
| Filtr | Typ ovládání | Možnosti / hodnoty (ze screenshotů) |
|---|---|---|
| Kontaktní osoba | výběr ze seznamu osob | František Procent, Karel Omáčka, Adam Netáhlo (s e-mailem a telefonem) |
| Inzertní profil | výběr ze seznamu profilů | KFC / Amrest a.s., Pizza HUT / Amrest a.s., Burger King / Amrest a.s. |
| Typ inzerce | výběr ze seznamu | BRONZE, SILVER, GOLD, PLATINUM |
| Typ úvazku | výběr ze seznamu | Plný úvazek, Zkrácený úvazek/Brigáda, Brigáda |
| Hledání | textové pole | placeholder „Název pozice, adresa, lokalita“; hledá podle pozice, adresy, lokality |

Tlačítka: „Zobrazit X nabídek“ (modrá/teal), X (zavření modálu), štítek s křížkem (odebrání hodnoty). Výsledky hledání: skupina (pozice) + řádky atributů + stavový štítek vpravo (Aktivní / Neaktivní / Koncept).

## Pravidla a validace
- Každý filtr má nejvýše jednu vybranou hodnotu zobrazenou jako štítek s křížkem (odebratelný).
- Počet v tlačítku „Zobrazit X nabídek“ odráží počet nabídek odpovídajících filtrům (mockup 135).
- Aplikované filtry se ve výpisu zobrazují jako řádek štítků s křížkem.
- Hledání vrací výsledky seskupené podle pozice (název pozice je nadpis skupiny) a u každé je stavový štítek (Aktivní/Neaktivní/Koncept).
- Prázdné hledání zobrazí modál bez výsledků; výsledky se objeví po zadání výrazu (screenshot „Kocou“).

## Navigace a vazby
- Otevíráno z výpisu nabídek (tlačítko „Filtry“ a ikona lupy/hledání).
- Související stránky: `Výpis nabídek`, `Stavy nabídky`.
- Výsledky hledání odkazují na karty nabídek (lupa → náhled) – v mockupu znázorněny řádky se štítkem stavu.

## Data a entity
Nabídka: kontaktní osoba (jméno, e-mail, telefon), inzertní profil (název + firma), typ inzerce (BRONZE/SILVER/GOLD/PLATINUM), typ úvazku (Plný úvazek / Zkrácený úvazek/Brigáda / Brigáda), název pozice, adresa/lokalita, stav (Aktivní/Neaktivní/Koncept), počet neposouzených odpovědí, kontaktní osoba „Vendelin Pizděč“.

## Obrázky (co na nich skutečně je)
1. **Filtry – prázdné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/fil-01-filtry-prazdne.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fil-01-filtry-prazdne.png
   Modál „Filtry“ se 4 prázdnými poli (Kontaktní osoba, Inzertní profil oranžově, Typ inzerce, Typ úvazku) a tlačítkem „Zobrazit 135 nabídek“. Potvrzuje text; upřesňuje konkrétní počet v tlačítku.
2. **Filtry – vyplněné** – `…/2026-11/fil-02-filtry-vyplnene.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fil-02-filtry-vyplnene.png
   Modál s vybranými hodnotami jako štítky s křížkem: František Procent ×, KFC ×, BRONZE ×, Plný úvazek ×; dole „Zobrazit 135 nabídek“. Potvrzuje text.
3. **Filtr – kontaktní osoba** – `…/2026-11/fil-03-kontaktni-osoba.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fil-03-kontaktni-osoba.png
   Modál „Kontaktní osoba“: František Procent, Karel Omáčka, Adam Netáhlo – u každého e-mail a telefon +420789456123 (všechny e-maily frantisek.*@dobrafirma.cz – mockup). Potvrzuje text.
4. **Filtr – inzertní profil** – `…/2026-11/fil-04-inzertni-profil.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fil-04-inzertni-profil.png
   Modál „Inzertní profil“: KFC / Amrest a.s., Pizza HUT / Amrest a.s., Burger King / Amrest a.s. Potvrzuje text.
5. **Filtr – typ inzerce** – `…/2026-11/fil-05-typ-inzerce.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fil-05-typ-inzerce.png
   Modál „Typ inzerce“: BRONZE, SILVER, GOLD, PLATINUM. Potvrzuje text.
6. **Filtr – typ úvazku** – `…/2026-11/fil-06-typ-uvazku.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fil-06-typ-uvazku.png
   Modál „Typ úvazku“: Plný úvazek, Zkrácený úvazek/Brigáda, Brigáda (Brigáda oranžově). Potvrzuje text.
7. **Hledání – prázdné** – `…/2026-11/hle-01-hledani-prazdne.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/hle-01-hledani-prazdne.png
   Modál „Hledání“ s prázdným polem placeholder „Název pozice, adresa, lokalita“ a X. Potvrzuje text.
8. **Hledání – výsledky** – `…/2026-11/hle-02-hledani-vysledky.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/hle-02-hledani-vysledky.png
   Modál „Hledání“ s výrazem „Kocou“; skupiny Číšník/Servírka (Aktivní), Obchodní zástupce (Neaktivní), Kuchař (Koncept) s atributy a štítkem vpravo dole. Potvrzuje text (výsledky seskupené + stavový štítek).

## Rozpory a otevřené otázky
- Label „Inzertní profil“ je oranžový (odlišný od ostatních černých labelů) – význam není vysvětlen (možná zvýraznění/placeholder chyba mockupu).
- V modálu „Kontaktní osoba“ mají všechny tři osoby e-maily s prefixem „frantisek.“ (mockup data), přestože jména jsou Karel/Adam – pravděpodobně kopírovaný placeholder.
- Text říká „tlačítko Zobrazit nabídky“, screenshoty mají dynamický počet „Zobrazit 135 nabídek“.
- Není popsáno, jak se chová filtr „Typ úvazku“ položka „Brigáda“ (oranžová) – zda je to jen vizuální odlišení nebo speciální hodnota.
- Není jasné, zda hledání „Hledání“ je nad všemi stavy (screenshot obsahuje Aktivní, Neaktivní i Koncept) nebo jen nad aktuální záložkou – screenshot ukazuje mix stavů v jednom výsledku, tedy hledání napříč stav.
- Chybí popis chování při nula výsledcích hledání a chování po aplikaci filtrů (reset, počet stránek).

## Poznámka pro kroková vizualizace
- `Výpis nabídek` → klik „Filtry“ → `Modál Filtry (prázdný)`.
- `Modál Filtry` → klik pole → `Modál Kontaktní osoba / Inzertní profil / Typ inzerce / Typ úvazku` → výběr → `Štítek s křížkem v poli`.
- `Modál Filtry` → klik „Zobrazit 135 nabídek“ → `Výpis nabídek s aplikovanými filtry (řádek štítků)`.
- `Výpis nabídek` → klik lupa → `Modál Hledání (prázdné)` → zadání „Kocou“ → `Výsledky seskupené podle pozice se stavovým štítkem`.
- `Modál Filtry / Hledání` → klik X → `Výpis nabídek`.

## Tooling potřeba v Atrium
- Modál filtrů s poli, která otevírají výběrové seznamy, a chip UI se štítky a křížky (multi/remove) + dynamický počet výsledků v CTA.
- Filtrační engine nad nabídkami (kontaktní osoba, inzertní profil, typ inzerce, typ úvazku) a fulltextové hledání podle pozice/adresy/lokality.
- Skupinový výpis výsledků hledání se stavovými štítky (Aktivní/Neaktivní/Koncept) a ikonami atributů.
- Zobrazení aktivních filtrů jako řádku chipů nad výpisem.
