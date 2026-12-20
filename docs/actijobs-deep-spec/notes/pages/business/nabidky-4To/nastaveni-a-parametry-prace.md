# Nastavení a parametry práce

- **ID:** `business/nabidky-4To/nastaveni-a-parametry-prace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nastaveni-a-parametry-prace
- **Důvěryhodnost:** vysoká (text + 7 screenshotů včetně vyplněného příkladu; odlišné názvy/labely mezi sekcí a plným formulářem)

## Shrnutí
Sekce formuláře Nová nabídka, která nastavuje pracovní úvazek (s dynamickým polem počtu hodin), smluvní vztah, směnnost a organizaci práce, vhodnost práce pro skupiny uchazečů a zajištěné ubytování. Většina voleb je vícevýběrová v modálních checkbox/radio seznamech, úvazek a ubytování jsou přímo ve formuláři.

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nová nabídka“.
- Bez zvláštního oprávnění; vše je součástí vyplnění nabídky.

## Obrazovky a stavy
**Sekce – plný úvazek** (obr. 1, nast-plny):
- Karta „Nastavení a parametry práce *“.
- „Pracovní úvazek *“ – dva velké rádiové boxy „Plný úvazek“ (vybraný, teal rámeček) a „Částečný úvazek/Brigáda“. Pole počet hodin se nezobrazuje.
- „Smluvní vztah *“ – input/placeholder „Pracovní smlouva, Živnostenský list, Dohoda atp.“ (klik otevírá modál).
- „Směnnost a organizace práce *“ – placeholder „Flexibilní pracovní doba, Noční provoz, Možnost napracovat hodiny, Práce o víkendu/svátcích atp.“
- „Práce vhodná i pro“ – placeholder „Studenti, Důchodci, OZP atp.“
- „Zajištěné ubytování“ – select s hodnotou „Ne“ a šipkou.

**Sekce – částečný úvazek** (obr. 2, nast-castecny):
- Vybraný box „Částečný úvazek/Brigáda“ (teal rámeček, teal tečka).
- Zobrazí se povinné pole „Počet odpracovaných hodin *“ – input „100“ (placeholder) + jednotka „za měsíc“ v šedém boxu.
- Ostatní pole stejná (Smluvní vztah *, Směnnost a organizace práce *, Práce vhodná i pro, Zajištěné ubytování = Ne).

**Modál „Smluvní vztah“** (obr. 3, nast-smluvni):
- Bílé okno, titulek „Smluvní vztah“, X vpravo nahoře; checkboxy „Pracovní smlouva“, „IČO/Živnostenský list“, „Dohoda“; dole šedý pruh s teal tlačítkem „Hotovo“. V mockupu je zaškrtnutá „Dohoda“. Lze vybrat více možností.

**Modál „Směnnost a organizace práce“** (obr. 4, nast-smeny):
- Titulek, X. Tři skupiny s šedými hlavičkami a checkboxy:
  - „Organizace práce“: Pružná pracovní doba, Možnost si napracovat hodiny, Vlastní organizace práce.
  - „Organizace směn“: Jednosměnný provoz, Dvousměnný provoz, Třísměnný provoz, Čtyřsměnný provoz, Krátký / Dlouhý týden, Turnusové služby.
  - „Směny“: Ranní směny, Odpolední směny, Noční směny, Dělené směny, 24hodinové směny.
- Dole teal tlačítko „Hotovo“. V mockupu zaškrtnuto „Vlastní organizace práce“ a „Třísměnný provoz“.

**Modál „Práce vhodná i pro“** (obr. 5, nast-vhodna):
- Titulek, X, checkboxy: Penzisty, Osoby na mateřské / rodičovské dovolené, Mladistvé uchazeče, Studenti, Absolventy SŠ, Absolventy VŠ, Neslyšící, Nevidomé, Mentálně postižené, Tělesně postižené, Vozíčkáře. Dole „Hotovo“. V mockupu zaškrtnuto „Mladistvé uchazeče“ a „Absolventy VŠ“.

**Modál „Zajištěné ubytování“** (obr. 6, nast-ubytovani):
- Titulek, X, radio volby: „Ne“ (vybraná), „Zajištěné a nehrazené“, „Zajištěné a hrazené“, „Zajištěné a částečně hrazené“. Bez tlačítka Hotovo (volební radio se propíše okamžitě/po kliknutí – v screenshotu není potvrzení).

**Vyplněný příklad** (obr. 7, nast-vyplneny):
- „Pracovní úvazek *“ = „Částečný úvazek/Brigáda“ (vybraný), „Počet odpracovaných hodin *“ = „100“ + „za měsíc“.
- „Smluvní vztah *“ = štítek „Dohoda ×“.
- „Směnnost a organizace práce *“ = štítky „Vlastní organizace práce ×“ a „Třísměnný provoz ×“.
- „Práce vhodná i pro“ = štítky „Mladistvé uchazeče ×“ a „Absolventy VŠ ×“.
- „Zajištěné ubytování“ = select „Ne“.

## Uživatelský průběh (kroky)
1. V Nové nabídce v sekci Nastavení a parametry práce uživatel vybere „Pracovní úvazek *“: „Plný úvazek“ → pole počtu hodin se skryje; „Částečný úvazek/Brigáda“ → objeví se povinné „Počet odpracovaných hodin *“ se suffixem „za měsíc“.
2. Klik na pole „Smluvní vztah *“ → modál „Smluvní vztah“ s checkboxy Pracovní smlouva / IČO/Živnostenský list / Dohoda → zaškrtnutí jedné/více → „Hotovo“ → vybrané hodnoty se zobrazí jako štítky s křížkem.
3. Klik na pole „Směnnost a organizace práce *“ → modál se třemi skupinami (Organizace práce / Organizace směn / Směny) → zaškrtnutí více položek → „Hotovo“ → štítky s křížkem.
4. Klik na pole „Práce vhodná i pro“ → modál s checkboxy cílových skupin → zaškrtnutí více → „Hotovo“ → štítky.
5. Klik na select „Zajištěné ubytování“ → modál s radio volbami Ne / Zajištěné a nehrazené / Zajištěné a hrazené / Zajištěné a částečně hrazené → výběr → hodnota v selectu (výchozí Ne).
6. Klik na křížek u štítku → odebrání hodnoty z výběru.
7. Uživatel pokračuje další sekcí (Vzdělání a praxe).

## Formuláře, pole a tabulky
| Pole | Label | Typ / hodnoty | Povinnost |
|---|---|---|---|
| Pracovní úvazek | „Pracovní úvazek *“ | radio boxy: Plný úvazek / Částečný úvazek/Brigáda | povinné |
| Počet hodin | „Počet odpracovaných hodin *“ + „za měsíc“ | číslo (př. 100), zobrazí se jen u částečného úvazku | povinné jen u částečného úvazku |
| Smluvní vztah | „Smluvní vztah *“ | multi-select: Pracovní smlouva, IČO/Živnostenský list, Dohoda; modál s Hotovo | povinné |
| Směnnost a organizace práce | „Směnnost a organizace práce *“ | multi-select ve 3 skupinách (viz níže) | součást nastavení |
| Práce vhodná i pro | „Práce vhodná i pro“ | multi-select: Penzisty, Osoby na mateřské / rodičovské dovolené, Mladistvé uchazeče, Studenti, Absolventy SŠ, Absolventy VŠ, Neslyšící, Nevidomé, Mentálně postižené, Tělesně postižené, Vozíčkáře | nepovinné |
| Zajištěné ubytování | „Zajištěné ubytování“ | radio/select: Ne (výchozí), Zajištěné a nehrazené, Zajištěné a hrazené, Zajištěné a částečně hrazené | nepovinné, výchozí Ne |

Skupiny směnnosti:
- Organizace práce: Pružná pracovní doba, Možnost si napracovat hodiny, Vlastní organizace práce.
- Organizace směn: Jednosměnný provoz, Dvousměnný provoz, Třísměnný provoz, Čtyřsměnný provoz, Krátký / Dlouhý týden, Turnusové služby.
- Směny: Ranní směny, Odpolední směny, Noční směny, Dělené směny, 24hodinové směny.

## Pravidla a validace
- Povinné je Pracovní úvazek a Smluvní vztah.
- Počet odpracovaných hodin je povinný pouze u částečného úvazku (dynamické zobrazení pole podle volby úvazku).
- U smluvního vztahu, směnnosti a vhodnosti lze vybrat více položek (ukládají se jako seznam hodnot – chips).
- Zajištěné ubytování je nepovinné, výchozí hodnota je Ne.
- Hodnoty musí odpovídat číselníkům (poznámka pro vývoj).

## Navigace a vazby
- Sekce Nové nabídky; související `Nová nabídka – stránka`, `Kde se práce vykonává`, `Inzerce`.
- Modály: Smluvní vztah, Směnnost a organizace práce, Práce vhodná i pro, Zajištěné ubytování.
- Zobrazení v Náhledu nabídky: řádky „Pracovní úvazek“, „Smluvní vztah“, „Směnnost“, „Vhodné i pro“, „Ubytování“ (viz Náhled nabídky).

## Data a entity
Nabídka: pracovní úvazek (Plný / Částečný-Brigáda), počet odpracovaných hodin za měsíc, smluvní vztah (seznam: Pracovní smlouva, IČO/Živnostenský list, Dohoda), směnnost a organizace práce (seznam hodnot ze 3 skupin), práce vhodná i pro (seznam cílových skupin), zajištěné ubytování (Ne / nehrazené / hrazené / částečně hrazené).

## Obrázky (co na nich skutečně je)
1. **Nastavení a parametry práce – plný úvazek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/nast-plny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-plny.png
   Karta „Nastavení a parametry práce *“: Pracovní úvazek * (Plný úvazek vybraný, Částečný úvazek/Brigáda), Smluvní vztah * (placeholder), Směnnost a organizace práce * (placeholder), Práce vhodná i pro (placeholder), Zajištěné ubytování = Ne. Bez pole počet hodin. Potvrzuje text.
2. **Nastavení a parametry práce – částečný úvazek** – `…/2026-11/nast-castecny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-castecny.png
   Vybraný „Částečný úvazek/Brigáda“ + nové povinné pole „Počet odpracovaných hodin *“ s inputem a suffixem „za měsíc“. Potvrzuje text.
3. **Smluvní vztah – výběr** – `…/2026-11/nast-smluvni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-smluvni.png
   Modál „Smluvní vztah“: checkboxy Pracovní smlouva, IČO/Živnostenský list, Dohoda (zaškrtnutá Dohoda), Hotovo. Potvrzuje text.
4. **Směnnost a organizace práce – výběr** – `…/2026-11/nast-smeny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-smeny.png
   Modál „Směnnost a organizace práce“ se 3 skupinami (Organizace práce, Organizace směn, Směny) a checkboxy; zaškrtnuté Vlastní organizace práce a Třísměnný provoz; Hotovo. Potvrzuje text.
5. **Práce vhodná i pro – výběr** – `…/2026-11/nast-vhodna.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-vhodna.png
   Modál „Práce vhodná i pro“ s 11 checkboxy (Penzisty … Vozíčkáře); zaškrtnuté Mladistvé uchazeče a Absolventy VŠ; Hotovo. Potvrzuje text.
6. **Zajištěné ubytování – výběr** – `…/2026-11/nast-ubytovani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-ubytovani.png
   Modál „Zajištěné ubytování“ s radio volbami Ne (vybraná), Zajištěné a nehrazené, Zajištěné a hrazené, Zajištěné a částečně hrazené. Potvrzuje text; bez tlačítka Hotovo (na rozdíl od checkbox modálů).
7. **Nastavení a parametry práce – vyplněný příklad** – `…/2026-11/nast-vyplneny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nast-vyplneny.png
   Částečný úvazek + Počet odpracovaných hodin 100 za měsíc; Smluvní vztah štítek Dohoda ×; Směnnost štítky Vlastní organizace práce ×, Třísměnný provoz ×; Práce vhodná i pro štítky Mladistvé uchazeče ×, Absolventy VŠ ×; Zajištěné ubytování Ne. Potvrzuje text.

## Rozpory a otevřené otázky
- V plném formuláři (stránka Nová nabídka – stránka, screenshot nova-cely-formular.png) je pole nazvané „Směnnost a styl práce“ s placeholderem „Flexibilní pracovní doba, Noční provoz, Možnost napracovat hodiny, Práce o víkendu/svátcích atp.“ a „Práce vhodná i pro“ s placeholderem „Studenti, Důchodci, OZP atp.“ – tedy starší/jiné názvy a popisy než na této stránce („Směnnost a organizace práce“, přesné číselníkové hodnoty). Rozpor mezi mockupy.
- Sekce „Zajištěné ubytování“ nemá v modálu tlačítko Hotovo (radio výběr), není popsáno, zda se zavírá kliknutím na volbu nebo X.
- Text „Pravidla“ neříká, zda je pole „Směnnost a organizace práce“ povinné (v screenshotu má hvězdičku *, ale pravidla uvádějí jako povinné jen Pracovní úvazek a Smluvní vztah). Rozpor/nejasnost.
- „Práce vhodná i pro“ je označeno bez hvězdičky, ale v plném formuláři sekce „Nastavení a parametry práce *“ má hvězdičku celá – není jasné, které podpole je povinné.
- Validace čísla hodin (rozsah, max) není specifikována.

## Poznámka pro kroková vizualizace
- `Nastavení a parametry práce (výchozí)` → změna „Pracovní úvazek *“ na Částečný → `Objeví se Počet odpracovaných hodin * (za měsíc)`.
- `Klik Smluvní vztah *` → `Modál Smluvní vztah (checkboxy)` → Hotovo → `Štítky v poli`.
- `Klik Směnnost a organizace práce *` → `Modál (3 skupiny checkboxů)` → Hotovo → `Štítky`.
- `Klik Práce vhodná i pro` → `Modál Práce vhodná i pro (checkboxy)` → Hotovo → `Štítky`.
- `Klik Zajištěné ubytování (Ne)` → `Modál radio voleb` → výběr → `Hodnota v selectu`.
- `Křížek na štítku` → `Odebrání hodnoty`.
- `Další sekce` → `Vzdělání a praxe`.

## Tooling potřeba v Atrium
- Dynamický formulářový pattern: radio boxy řídící zobrazení/povinnost dalšího pole (úvazek → počet hodin).
- Multi-select modal pickery s checkboxy a skupinovými hlavičkami (3 skupiny směnnosti) + chip výstup.
- Single-select radio modal (ubytování) bez potvrzení.
- Číselníky (smluvní vztahy, organizace práce/směny, cílové skupiny, typy ubytování) jako data-driven seznamy.
- Ukládání výběrů jako pole hodnot (chips) s možností odebrání.
