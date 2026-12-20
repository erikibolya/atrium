# Podmíněný

- **ID:** `business/nakup-sluzeb/podmineny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/podmineny
- **Důvěryhodnost:** střední — text a screenshot popisují stejný stav a modal, ale liší se konkrétní hodnoty (minimální balíček 10 000 AB vs 18 000 AB, balíček 100 000 AB vs 120 000 AB) a text zmiňuje potvrzení, které na screenshotu není vidět.

## Shrnutí
Stránka popisuje chování promo kódu, který je podmíněný nákupem určitého minimálního balíčku ActiBonů. Uživatel při zadání takového kódu dostane modal „Promokód“ s informací o minimálním balíčku a se seznamem balíčků ActiBonů s cenami, ze kterých musí vybrat, aby mohl kód uplatnit.

## Aktéři a oprávnění
- Přihlášený zástupce firmy (ActiJobs Business) v procesu objednávky / nákupu ActiBonů, který zadává promo kód.
- Nepřihlášený uživatel ani uživatel bez objednávky tuto obrazovku nevidí.
- Oprávnění na úrovni rolí (admin vs běžný uživatel) stránka neřeší.

## Obrazovky a stavy
1. **Modal „Promokód“ – podmíněný kód** (obr. 1 `image.png`): nad modalem žlutý štítek „Promokod s podmíněným nákupem AB“. Vlastní modal má bílou hlavičku s názvem „Promokód“ vlevo a teal kruhovým zavíracím křížkem vpravo. Pod hlavičkou informační řádek s černou ikonou „i“: **„Promokod vyžaduje zakoupení minimálního balíčku 18 000 AB“**. Následuje seznam balíčků (řádky oddělené linkou, částka AB vlevo, cena Kč vpravo):
   - „15 000 AB“ — „14 999 Kč“
   - „30 000 AB“ — „26 999 Kč“, pod ním šedě „o 10 % výhodnější“
   - „60 000 AB“ — „50 999 Kč“, pod ním šedě „o 15 % výhodnější“
   - „120 000 AB“ — „95 999 Kč“, pod ním šedě „o 20 % výhodnější“ a červeně/magenta „+ členství MAXI zdarma“
   - Dole široké bílé tlačítko „Zrušit“.
2. **Stav po výběru balíčku / potvrzení** (pouze text): „výběr balíčku AB → potvrzení → kód se uplatní a objednávka se přepočítá“. Na screenshotu není vidět, jak výběr balíčku probíhá (klik na řádek?) ani potvrzovací tlačítko/okno.

## Uživatelský průběh (kroky)
1. Uživatel v objednávce zadá podmíněný promo kód → systém rozpozná, že kód vyžaduje zakoupení minimálního balíčku AB → otevře modal „Promokód“ s informací o minimálním balíčku a seznamem balíčků.
2. Uživatel klikne na balíček splňující minimum (na screenshotu 30 000 / 60 000 / 120 000 AB; 15 000 AB je pod minimem 18 000 AB) → systém potvrdí výběr → kód se uplatní a objednávka se přepočítá.
3. Pokud uživatel klikne „Zrušit“ (nebo křížek) → modal se zavře, kód se neuplatní, objednávka zůstane bez podmíněné výhody.
4. Větev nesplnění minima (text „Poznámka pro vývoj“): bez zakoupení minimálního balíčku nelze kód uplatnit.

## Formuláře, pole a tabulky
- Modal „Promokód“: titulek, info řádek „Promokod vyžaduje zakoupení minimálního balíčku 18 000 AB“ (text stránky uvádí 10 000 AB).
- Seznam balíčků: sloupec částka AB (15 000 / 30 000 / 60 000 / 120 000 AB dle screenshotu; text uvádí 15 000 / 30 000 / 60 000 / 100 000 AB), podtitul „o X % výhodnější“ (10 %, 15 %, 20 %), případně „+ členství MAXI zdarma“, sloupec cena Kč (14 999 / 26 999 / 50 999 / 95 999 Kč).
- Tlačítko „Zrušit“; zavírací křížek v hlavičce.

## Pravidla a validace
- Kód je podmíněný nákupem určitého balíčku ActiBonů; bez splnění minimálního balíčku nelze kód uplatnit.
- Po výběru qualifying balíčku se kód uplatní a objednávka se přepočítá.
- Minimum dle screenshotu: 18 000 AB; minimum dle textu: 10 000 AB (rozpor).
- Bonusové značení dle screenshotu: 30 000 AB „o 10 % výhodnější“, 60 000 AB „o 15 % výhodnější“, 120 000 AB „o 20 % výhodnější“ + členství MAXI zdarma.

## Navigace a vazby
- Jedná se o modal v rámci objednávky/nákupu ActiBonů (kniha Nákup služeb).
- Související stránka: **Nepodmíněný** (`https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nepodmineny`).
- Po uplatnění kódu návrat do souhrnu/rekapitulace objednávky (dle textu u Nepodmíněného).

## Data a entity
- Promo kód s podmínkou (typ podmínky = minimální balíček AB, minimální částka AB).
- Balíčky ActiBonů: počet AB, cena Kč, procento výhodnosti, bonusové členství (MAXI zdarma).
- Objednávka (přepočet po uplatnění kódu).

## Obrázky (co na nich skutečně je)
1. **Podmíněný promo kód** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/image.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/image.png
   - **Co je na obrázku:** žlutý štítek „Promokod s podmíněným nákupem AB“; modal „Promokód“ s teal křížkem; info řádek „Promokod vyžaduje zakoupení minimálního balíčku 18 000 AB“; balíčky 15 000 AB / 14 999 Kč, 30 000 AB / 26 999 Kč (o 10 % výhodnější), 60 000 AB / 50 999 Kč (o 15 % výhodnější), 120 000 AB / 95 999 Kč (o 20 % výhodnější, + členství MAXI zdarma); tlačítko „Zrušit“.
   - **Potvrzuje** existenci modalu, informace o minimálním balíčku a výběru balíčků s cenami. **Rozchází se** v konkrétních číslech: text říká „minimálně balíčku 10 000 AB“ a uvádí balíčky 15 000, 30 000, 60 000, 100 000 AB; screenshot říká 18 000 AB a balíček 120 000 AB. Na screenshotu také chybí potvrzovací akce (jen „Zrušit“).

## Rozpory a otevřené otázky
- **Minimum AB:** text 10 000 AB vs screenshot 18 000 AB.
- **Nejvyšší balíček:** text 100 000 AB vs screenshot 120 000 AB (a ceny v textu nejsou vůbec uvedeny).
- Text popisuje „výběr balíčku AB → potvrzení → kód se uplatní“, ale screenshot neukazuje žádné potvrzovací tlačítko ani způsob výběru řádku (jediné tlačítko je „Zrušit“).
- Screenshot neukazuje, zda lze 15 000 AB balíček (pod minimem 18 000 AB) vůbec vybrat, nebo je zašedlý/neaktivní — řádek vypadá stejně jako ostatní.

## Poznámka pro kroková vizualizace
- `Zadání promo kódu (objednávka) → Modal „Promokód“ (banner „Promokod s podmíněným nákupem AB“)`.
- `Modal „Promokód“ → info „Promokod vyžaduje zakoupení minimálního balíčku 18 000 AB“ → seznam balíčků (15k / 30k / 60k / 120k AB s cenami)`.
- `Výběr balíčku splňujícího minimum → potvrzení → kód uplatněn → přepočet objednávky`.
- `Zrušit / křížek → modal zavřen → kód neuplatněn`.
- `Pokus uplatnit kód bez minimálního balíčku → kód nelze uplatnit` (bez obrazovky).

## Tooling potřeba v Atrium
- Model modalu s info hláškou a selectable seznamem balíčků (částka AB, cena, % výhodnosti, bonus členství).
- Validace podmínky promo kódu vůči vybranému balíčku a přepočet objednávky.
- Zobrazení rozdílu mezi textovou specifikací a screenshotem (verzování hodnot: 10 000/18 000 AB, 100 000/120 000 AB).
