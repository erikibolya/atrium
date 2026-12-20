# Řidičské oprávnění a vozidlo uchazeče

- **ID:** `business/nabidky-4To/ridicske-opravneni-a-vozidlo-uchazece`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ridicske-opravneni-a-vozidlo-uchazece
- **Důvěryhodnost:** vysoká (text + 5 přehledných screenshotů; číselník ŘP míchá skupiny oprávnění a druhy vozidel = mockup)

## Shrnutí
Sekce formuláře Nová nabídka určující požadované řidičské oprávnění (více položek jako štítky), volbu „Požadujeme profesní průkaz způsobilosti řidiče“ (nezávislý checkbox) a nároky na vlastní vozidlo uchazeče (Nepožadujeme / Požadujeme / Může využívat vlastní vozidlo) včetně možných druhů vozidla. Hodnoty se vybírají v modálních seznamech s checkboxy (oprávnění, druhy vozidel) a radio seznamu (vlastní vozidlo).

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nová nabídka“.
- Bez zvláštního oprávnění.

## Obrazovky a stavy
**Prázdné** (obr. 1, rid-prazdne2):
- Karta „Řidičské oprávnění a vozidlo uchazeče“.
- „Požadované řidičské oprávnění“ – input s ikonou „+“, placeholder „A, B, C1 atp.“.
- Checkbox „Požadujeme profesní průkaz způsobolosti řidiče“ (v mockupu překlep „způsobolosti“, správně způsobilosti), nezaškrtnutý.
- „Vlastní vozidlo uchazeče“ – select s výchozí hodnotou „Nepožadujeme“ a šipkou.

**Modál „Řidičské oprávnění“** (obr. 2, rid-opravneni):
- Bílé okno, titulek „Řidičské oprávnění“, X vpravo nahoře.
- Checkboxy: „A - Motocykly“, „B - Osobní vozidla“, „BE - Osobní vozidla + přípojné vozidlo“ (v mockupu zaškrtnuté), „Osobní auto ( Střední třída )“, „Osobní auto ( Vyšší střední třída )“, „Pickup“ (zaškrtnutý), „Dodávka“, „Pickup/Dodávka“, „Nákladní auto do 7,5 tuny“, „Nákladní auto 13 tun“, „Kamion“.
- Dole šedý pruh s teal tlačítkem „Hotovo“.

**Modál „Vlastní vozidlo uchazeče“** (obr. 3, rid-vlastni-vozidlo):
- Titulek „Vlastní vozidlo uchazeče“, X; radio volby: „Nepožadujeme“ (vybraná), „Požadujeme“, „Může využívat vlastní vozidlo“. Bez tlačítka Hotovo.

**Modál „Druhy vozidel“** (obr. 4, rid-druhy-vozidel):
- Titulek „Druhy vozidel“ (text stránky nadpis „Možné druhy vozidla“), X; checkboxy: „Kolo“, „Skútr/Motocykl“, „Osobní auto ( jakékoliv )“ (zaškrtnuté), „Osobní auto ( Střední třída )“, „Osobní auto ( Vyšší střední třída )“, „Pickup“ (zaškrtnutý), „Dodávka“, „Pickup/Dodávka“, „Nákladní auto do 7,5 tuny“, „Nákladní auto 13 tun“, „Kamion“. Dole teal „Hotovo“.

**Vyplněný příklad** (obr. 5, rid-vyplnene2):
- „Požadované řidičské oprávnění“ – štítek „BE - Osobní vozidla + přípojné vozidlo ×“ + odkaz „+ Přidat další“.
- Checkbox „Požadujeme profesní průkaz způsobolosti řidiče“ nezaškrtnutý.
- „Vlastní vozidlo uchazeče“ = select „Požadujeme“.
- „Možné druhy vozidla“ – štítek „Osobní auto ( jakékoliv ) ×“ (pole se zobrazí podle zvoleného vztahu k vlastnímu vozidlu).

## Uživatelský průběh (kroky)
1. V Nové nabídce v sekci Řidičské oprávnění uživatel klikne na pole „Požadované řidičské oprávnění“ („A, B, C1 atp.“) → modál „Řidičské oprávnění“ s checkboxy.
2. Zaškrtnutí jedné/více položek → „Hotovo“ → vybrané položky se zobrazí jako štítky s křížkem; tlačítkem „+ Přidat další“ lze otevřít modál znovu a přidat další.
3. Volitelně zaškrtne checkbox „Požadujeme profesní průkaz způsobilosti řidiče“ (nezávislé na skupině oprávnění).
4. Klik na select „Vlastní vozidlo uchazeče“ (výchozí Nepožadujeme) → modál s radio volbami Nepožadujeme / Požadujeme / Může využívat vlastní vozidlo → výběr.
5. Pokud je zvolen vztah k vlastnímu vozidlu (např. „Požadujeme“ / „Může využívat vlastní vozidlo“), zobrazí se pole „Možné druhy vozidla“ → klik → modál „Druhy vozidel“ s checkboxy → výběr (např. „Osobní auto (jakékoliv)“) → „Hotovo“ → štítek s křížkem.
6. Klik na X u štítku → odebrání položky.
7. Uživatel pokračuje další sekcí (Nabízená mzda a benefity).

## Formuláře, pole a tabulky
| Pole | Label | Typ / hodnoty | Pravidla |
|---|---|---|---|
| Řidičské oprávnění | „Požadované řidičské oprávnění“ (placeholder „A, B, C1 atp.“) | multi-select modál „Řidičské oprávnění“: A - Motocykly, B - Osobní vozidla, BE - Osobní vozidla + přípojné vozidlo, Osobní auto (Střední třída), Osobní auto (Vyšší střední třída), Pickup, Dodávka, Pickup/Dodávka, Nákladní auto do 7,5 tuny, Nákladní auto 13 tun, Kamion | štítky s křížkem; „+ Přidat další“ |
| Profesní průkaz | „Požadujeme profesní průkaz způsobilosti řidiče“ | checkbox | samostatná volba nezávislá na skupině oprávnění |
| Vlastní vozidlo | „Vlastní vozidlo uchazeče“ | radio modál: Nepožadujeme (výchozí), Požadujeme, Může využívat vlastní vozidlo | select; řídí zobrazení dalšího pole |
| Druhy vozidla | „Možné druhy vozidla“ (modál „Druhy vozidel“) | checkboxy: Kolo, Skútr/Motocykl, Osobní auto (jakékoliv), Osobní auto (Střední třída), Osobní auto (Vyšší střední třída), Pickup, Dodávka, Pickup/Dodávka, Nákladní auto do 7,5 tuny, Nákladní auto 13 tun, Kamion | zadávají se podle zvoleného vztahu k vlastnímu vozidlu; štítky s křížkem |

## Pravidla a validace
- Oprávnění i druhy vozidla lze kombinovat (štítky s křížkem).
- Profesní průkaz je samostatná volba nezávislá na skupině oprávnění.
- Možné druhy vozidla se zadávají podle zvoleného vztahu k vlastnímu vozidlu.
- Hodnoty oprávnění a druhů vozidel musí odpovídat číselníkům (poznámka pro vývoj).
- V mockupu je překlep „způsobolosti“ (správně „způsobilosti“).

## Navigace a vazby
- Sekce Nové nabídky; související `Nová nabídka – stránka`, `Vzdělání a praxe`, `Znalost jazyků`.
- Modály: Řidičské oprávnění, Vlastní vozidlo uchazeče, Druhy vozidel.
- Zobrazení v Náhledu nabídky: řádek „Požadované řidičské oprávnění“ se štítkem (např. „Skupina B / Osobní automobil“ – mockup náhledu používá jiné labelování než číselník).

## Data a entity
Nabídka: požadovaná řidičská oprávnění (seznam položek číselníku), příznak profesní průkaz (bool), vztah k vlastnímu vozidlu uchazeče (Nepožadujeme / Požadujeme / Může využívat vlastní vozidlo), možné druhy vozidla (seznam položek číselníku druhů vozidel).

## Obrázky (co na nich skutečně je)
1. **Řidičské oprávnění – prázdné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/rid-prazdne2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/rid-prazdne2.png
   Karta „Řidičské oprávnění a vozidlo uchazeče“: prázdné „Požadované řidičské oprávnění“ s placeholderem „A, B, C1 atp.“, nezaškrtnutý checkbox „Požadujeme profesní průkaz způsobolosti řidiče“, select „Vlastní vozidlo uchazeče“ = „Nepožadujeme“. Potvrzuje text.
2. **Výběr řidičského oprávnění** – `…/2026-11/rid-opravneni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/rid-opravneni.png
   Modál „Řidičské oprávnění“ s 11 checkboxy (A – Kamion; zaškrtnuté BE a Pickup) a Hotovo. Potvrzuje text.
3. **Vlastní vozidlo uchazeče** – `…/2026-11/rid-vlastni-vozidlo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/rid-vlastni-vozidlo.png
   Modál „Vlastní vozidlo uchazeče“: radio Nepožadujeme (vybraná), Požadujeme, Může využívat vlastní vozidlo. Potvrzuje text.
4. **Možné druhy vozidla** – `…/2026-11/rid-druhy-vozidel.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/rid-druhy-vozidel.png
   Modál „Druhy vozidel“ s 11 checkboxy (Kolo – Kamion; zaškrtnuté Osobní auto (jakékoliv) a Pickup) a Hotovo. Potvrzuje text.
5. **Řidičské oprávnění – vyplněný příklad** – `…/2026-11/rid-vyplnene2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/rid-vyplnene2.png
   Štítek „BE - Osobní vozidla + přípojné vozidlo ×“ + „+ Přidat další“; nezaškrtnutý profesní průkaz; Vlastní vozidlo uchazeče = „Požadujeme“; „Možné druhy vozidla“ = štítek „Osobní auto ( jakékoliv ) ×“. Potvrzuje text.

## Rozpory a otevřené otázky
- Číselník „Řidičské oprávnění“ v modálu míchá skutečné skupiny ŘP (A, B, BE) s druhy vozidel (Osobní auto Střední/Vyšší třída, Pickup, Dodávka, Pickup/Dodávka, Nákladní auto…, Kamion) – pravděpodobně mockup chyba; text to popisuje stejně jako screenshot, takže rozpor není mezi textem a obrázkem, ale v návrhu číselníku.
- Text možnosti uvádí „A – Motocykly, B – Osobní vozidla, BE – Osobní vozidla + přípojné vozidlo, Osobní auto (Střední třída)…“ stejně jako screenshot (bez interpunkce „A - Motocykly“).
- V náhledu je štítek „Skupina B / Osobní automobil“, což neodpovídá hodnotám číselníku zde („B - Osobní vozidla“) – mockup.
- Není popsáno, při které z voleb „Vlastní vozidlo uchazeče“ se pole „Možné druhy vozidla“ přesně zobrazí (screenshot vyplněného příkladu má „Požadujeme“; logicky asi Požadujeme a Může využívat vlastní vozidlo, ne Nepožadujeme).
- Modál „Vlastní vozidlo uchazeče“ bez tlačítka Hotovo (radio výběr).
- Překlep „způsobolosti“ v mockupu.

## Poznámka pro kroková vizualizace
- `Nová nabídka – Řidičské oprávnění (prázdné)` → klik „Požadované řidičské oprávnění“ → `Modál Řidičské oprávnění (checkboxy)` → výběr → Hotovo → `Štítek × + Přidat další`.
- `Checkbox Požadujeme profesní průkaz` → `Zapnuto (nezávislé na oprávněních)`.
- `Select Vlastní vozidlo uchazeče (Nepožadujeme)` → `Modál radio voleb` → výběr (Požadujeme / Může využívat vlastní vozidlo) → `Zobrazí se pole Možné druhy vozidla`.
- `Možné druhy vozidla` → `Modál Druhy vozidel (checkboxy)` → Hotovo → `Štítek ×`.
- `X na štítku` → odebrání.
- `Další sekce` → `Nabízená mzda a benefity`.

## Tooling potřeba v Atrium
- Multi-select checkbox modály s číselníky (řidičská oprávnění, druhy vozidel) a chip výstupem + Přidat další.
- Radio modál pro vztah k vlastnímu vozidlu, který podmíněně odemyká pole „Možné druhy vozidla“.
- Samostatný checkbox profesního průkazu.
- Datový číselník s opravou/validací hodnot (skupiny ŘP vs druhy vozidel) a mapování na náhled.
