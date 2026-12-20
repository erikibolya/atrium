# Znalost jazyků

- **ID:** `business/nabidky-4To/znalost-jazyku`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/znalost-jazyku
- **Důvěryhodnost:** vysoká (text + 6 screenshotů; v mockupu známé chyby – duplicitní A2 místo A1, otazníky v popisu, překlepy)

## Shrnutí
Sekce formuláře Nová nabídka, která určuje vztah k češtině (povinná volba: požadujeme / nepožadujeme / výhodou / jako jeden z možných jazyků) a další jazyky rozdělené do tří skupin: Požadované jazyky, Alespoň jeden z jazyků a Jazyky výhodou. Ke každému jazyku se zadává úroveň (C2–A2). Slouží k vyjádření jazykových požadavků nabídky a zobrazuje se v náhledu.

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nová nabídka“.
- Bez zvláštního oprávnění.

## Obrazovky a stavy
**Výchozí stav** (obr. 1, jaz-default):
- Karta „Znalost jazyků“; jediné pole „Čeština *“ – select s placeholderem „- Vybrat -“ a šipkou.

**Výběr vztahu k češtině** (obr. 2, jaz-cestina-status):
- Modál „Čeština“ (titulek, X vpravo nahoře) se 4 řádky – název tučně + šedý popis:
  - „Požadujeme“ – „Pro tuto práci je potřeba hovořit češtinou“
  - „Nepožadujeme“ – „Pro tuto práci není potřeba hovořit češtinou“
  - „Výhodou“ – „Pro tuto práci je výhodou hovořit češtinou“
  - „Jako jeden z možných jazyků“ – „Pro tuto práci je potřeba hovořit češtinou ???“ (otazníky v mockupu)

**Úroveň jazyka** (obr. 3, jaz-uroven):
- Modál „Úroveň jazyku“ (titulek, X), pod ním šedý pruh s názvem jazyka „Čeština“, seznam úrovní: „C2 - Rodilý mluvčí“, „C1 - Velmi pokročilý“, „B2 - Pokročilý“, „B1 - Mírně pokročilý“, „A2 - Mírně pokročilý“, „A2 - Začátečník“ (v mockupu dvakrát A2, správně má být jedna A1). Dole bílé tlačítko „Zpět“ (bez Hotovo).

**Požadované jazyky – vyplněný stav** (obr. 4, jaz-pozadovane):
- „Čeština *“ má v řádku dva selecty: vztah „Požadujeme“ a úroveň „C2 - Rodilý mluvčí“.
- Oddíl „Požadované jazyky“: štítek „Bulharština / C2 - Rodilý mluvčí“ (název + menší řádek úrovně) + placeholder „+ Angličtina, Němčina ...“.
- Oddíl „Alespoň jeden z jazyků“: prázdné pole „+ Angličtina, Němčina ...“.
- Oddíl „Jazyky výhodou“: prázdné pole „+ Angličtina, Němčina ...“.

**Výběr jazyka** (obr. 5, jaz-jazyk):
- Modál „Jazyk“ (titulek, X), nahoře prázdné vyhledávací pole, seznam jazyků: Angličtina, Arabština, Bulharština, Dánština, Finština, Francouština, Italština, Maďarština (a další).

**Alespoň jeden z jazyků – upozornění** (obr. 6, jaz-alespon):
- „Čeština *“ = Požadujeme (C2 - Rodilý mluvčí); „Požadované jazyky“ obsahuje štítek „Čeština / C2 - Rodilý mluvčí“ + placeholder „+ Angličtina, Němčina ...“; „Alespoň jeden z jazyků“ má oranžově orámované pole se štítkem „Angličtina / C2 - Rodilý mluvčí“ (X) a oranžovým varováním „Pokud nepřidáte další jazyk bude Angličtina přesunuta do požadovaných jazyků“; „Jazyky výhodou“ prázdné.

## Uživatelský průběh (kroky)
1. V Nové nabídce v sekci Znalost jazyků uživatel klikne na „Čeština *“ (výchozí „- Vybrat -“) → modál „Čeština“ s volbou vztahu.
2. Výběr vztahu: Požadujeme / Nepožadujeme / Výhodou / Jako jeden z možných jazyků → pokud je potřeba úroveň, otevře se modál „Úroveň jazyku“ s C2–A2 → výběr úrovně (tlačítko Zpět pro návrat).
3. Po nastavení češtiny se zobrazí oddíly „Požadované jazyky“, „Alespoň jeden z jazyků“ a „Jazyky výhodou“ s add-inputy „+ Angličtina, Němčina ...“.
4. Klik na add-input v oddíle → modál „Jazyk“ (vyhledávací pole + seznam jazyků) → výběr jazyka → výběr úrovně (C2–A2) → jazyk se zobrazí jako štítek s názvem a úrovní.
5. Přidání dalšího jazyka do „Alespoň jeden z jazyků“: s jediným jazykem (např. Angličtina) se zobrazí oranžové varování „Pokud nepřidáte další jazyk bude Angličtina přesunuta do požadovaných jazyků“. Po přidání druhého jazyka varování zmizí; pokud zůstane jen jeden, systém ho automaticky přesune do Požadovaných jazyků.
6. Křížek (X) na štítku → odebrání jazyka.
7. Uživatel pokračuje další sekcí (Řidičské oprávnění).

## Formuláře, pole a tabulky
| Prvek | Label / text | Hodnoty |
|---|---|---|
| Čeština – vztah | „Čeština *“ | Požadujeme, Nepožadujeme, Výhodou, Jako jeden z možných jazyků |
| Úroveň jazyka | „Úroveň jazyku“ | C2 – Rodilý mluvčí, C1 – Velmi pokročilý, B2 – Pokročilý, B1 – Mírně pokročilý, A2 – Mírně pokročilý, A2 – Začátečník (mockup; má být A1) |
| Požadované jazyky | oddíl s add-inputem „+ Angličtina, Němčina ...“ | štítek jazyk + úroveň |
| Alespoň jeden z jazyků | oddíl s add-inputem; oranžové varování při 1 jazyku | štítek jazyk + úroveň; min. 2 jazyky, jinak přesun do Požadovaných |
| Jazyky výhodou | oddíl s add-inputem | štítek jazyk + úroveň; nejsou podmínkou |
| Výběr jazyka | modál „Jazyk“ s vyhledáváním | Angličtina, Arabština, Bulharština, Dánština, Finština, Francouština, Italština, Maďarština, … |

## Pravidla a validace
- Čeština je povinná volba vztahu (požadujeme / nepožadujeme / výhodou / jeden z možných).
- Ke každému jazyku se zadává úroveň (C2 až A2).
- „Alespoň jeden z jazyků“ musí obsahovat alespoň dva jazyky, jinak se poslední přesune do požadovaných.
- Jazyky výhodou nejsou podmínkou, pouze zvýhodňují uchazeče; zadávají se stejně (výběr jazyka + úroveň).
- Poznámka pro vývoj: v mockupu je u úrovní dvakrát A2 („A2 – Mírně pokročilý“ a „A2 – Začátečník“) – jedna z hodnot má být A1; dále překlepy „Alespoń“ a „cizých“ v podkladech.

## Navigace a vazby
- Sekce Nové nabídky; související `Nová nabídka – stránka`, `Vzdělání a praxe`, `Řidičské oprávnění a vozidlo uchazeče`.
- Modály: Čeština (vztah), Úroveň jazyku, Jazyk (výběr).
- Zobrazení v Náhledu nabídky: „Požadované jazyky“ (štítky s úrovní, např. Čeština / Mírně pokročilý (B2)) a „Jazyky výhodou“ (bez úrovně v mockupu náhledu).

## Data a entity
Nabídka: vztah k češtině (enum), požadované jazyky (seznam dvojic jazyk + úroveň), jazyky „alespoň jeden z“ (seznam dvojic jazyk + úroveň, min. 2), jazyky výhodou (seznam dvojic jazyk + úroveň), číselník jazyků a úrovní.

## Obrázky (co na nich skutečně je)
1. **Znalost jazyků – výchozí stav** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/jaz-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/jaz-default.png
   Karta „Znalost jazyků“ s jediným polem „Čeština *“ = „- Vybrat -“. Potvrzuje text.
2. **Čeština – výběr vztahu** – `…/2026-11/jaz-cestina-status.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/jaz-cestina-status.png
   Modál „Čeština“: Požadujeme / Nepožadujeme / Výhodou / Jako jeden z možných jazyků s popisy; poslední popis končí „???“. Potvrzuje text; navíc otazníky v mockupu.
3. **Úroveň jazyka** – `…/2026-11/jaz-uroven.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/jaz-uroven.png
   Modál „Úroveň jazyku“ s hlavičkou Čeština a 6 úrovněmi C2, C1, B2, B1, A2 – Mírně pokročilý, A2 – Začátečník; tlačítko Zpět. Potvrzuje text včetně chyby A2/A2 (má být A1).
4. **Znalost jazyků – požadované jazyky** – `…/2026-11/jaz-pozadovane.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/jaz-pozadovane.png
   Čeština Požadujeme + C2 - Rodilý mluvčí; Požadované jazyky: štítek Bulharština / C2 - Rodilý mluvčí + „+ Angličtina, Němčina ...“; prázdné Alespoň jeden z jazyků a Jazyky výhodou. Potvrzuje text.
5. **Výběr jazyka** – `…/2026-11/jaz-jazyk.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/jaz-jazyk.png
   Modál „Jazyk“ s vyhledávacím polem a seznamem Angličtina, Arabština, Bulharština, Dánština, Finština, Francouština, Italština, Maďarština. Potvrzuje text.
6. **Alespoň jeden z jazyků – upozornění** – `…/2026-11/jaz-alespon.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/jaz-alespon.png
   Čeština Požadujeme (C2); Požadované jazyky obsahují štítek Čeština / C2; Alespoň jeden z jazyků oranžově orámováno se štítkem Angličtina / C2 - Rodilý mluvčí a varováním „Pokud nepřidáte další jazyk bude Angličtina přesunuta do požadovaných jazyků“; Jazyky výhodou prázdné. Potvrzuje text; liší se od obr. 4 (tam je v Požadovaných Bulharština, zde Čeština).

## Rozpory a otevřené otázky
- Duplicitní úroveň „A2 – Mírně pokročilý“ a „A2 – Začátečník“ – dle poznámky má být jedna A1 (mockup chyba).
- Popis volby „Jako jeden z možných jazyků“ v modálu končí „???“ (nedokončený text).
- V obr. 4 je v Požadovaných jazycích Bulharština, v obr. 6 Čeština (mockup nekonzistence); text obou variant zmiňuje.
- Text pravidla říká „Ke každému jazyku se zadává úroveň (C2 až A2)“, ale rozsah má být C2–A1 (A2 je v mockupu dvakrát).
- V náhledu (stránka Náhled nabídky) jsou „Jazyky výhodou“ zobrazeny bez úrovně (jen Němčina, Italština), zatímco zde se ke každému jazyku zadává úroveň – není jasné, zda se úroveň u výhod zobrazuje.
- Modál „Úroveň jazyku“ má tlačítko „Zpět“ místo „Hotovo“ – není popsán návrat/validace.
- Překlepy v podkladech: „Alespoń“, „cizých“ (mimo screenshoty).

## Poznámka pro kroková vizualizace
- `Nová nabídka – Znalost jazyků (výchozí)` → klik „Čeština *“ → `Modál Čeština (4 vztahy)` → výběr (např. Požadujeme) → `Modál Úroveň jazyku (C2–A2)` → výběr → `Čeština: Požadujeme + úroveň`.
- `Požadované jazyky` → klik „+ Angličtina, Němčina ...“ → `Modál Jazyk (vyhledávání + seznam)` → výběr → `Modál Úroveň jazyku` → `Štítek jazyk / úroveň`.
- `Alespoň jeden z jazyků` → přidání 1 jazyka → `Oranžové varování: Pokud nepřidáte další jazyk bude X přesunuta do požadovaných jazyků` → přidání 2. jazyka → varování zmizí; nebo automatický přesun posledního do Požadovaných.
- `Jazyky výhodou` → stejný tok výběr jazyka + úroveň (nepodmíněné).
- `X na štítku` → odebrání jazyka.
- `Další sekce` → `Řidičské oprávnění`.

## Tooling potřeba v Atrium
- Speciální třístupňový výběr jazyků (kategorie vztahu → jazyk → úroveň) s číselníky a modály.
- Dynamické oddíly (Požadované / Alespoň jeden z / Výhodou) s chipy a add-inputem, které se zobrazí po volbě češtiny.
- Validační pravidlo min. 2 jazyků v „Alespoň jeden z“ s oranžovým inline varováním a automatickým přesunem.
- Sdílený číselník jazyků s vyhledáváním a úrovní (C2–A1; oprava mockup duplicity A2).
