# Možnosti podle stavu

- **ID:** `business/nabidky-4To/moznosti-podle-stavu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/moznosti-podle-stavu
- **Důvěryhodnost:** vysoká — 8 screenshotů pokrývá všechny stavy (aktivní, max inzerce, neaktivní, bez odpovědí, koncept, blokovaná s právem i bez práva) + náhled; text a obrázky až na drobnosti sedí.

## Shrnutí
Modální okno „Možnosti“ s akcemi, které lze u nabídky provést. Sada položek a texty u nedostupných akcí se řídí stavem nabídky na serveru a právy uživatele. Otevírá se z karty ve výpisu (tlačítko se třemi tečkami) nebo tlačítkem „Možnosti“ v patičce náhledu nabídky.

## Aktéři a oprávnění
Firma / uživatel business účtu s přístupem k nabídce. U blokované nabídky se rozlišuje uživatel s právem požádat o odblokování (vidí položku „Odblokovat nabídku“) a bez tohoto práva (položka chybí). Konkrétní pravidla přidělení práva stránka neuvádí.

## Obrazovky a stavy
Společný vzhled: bílý modal na šedém pozadí, hlavička „Možnosti“ vlevo, tyrkysové kulaté tlačítko X vpravo nahoře, řádky s ikonou vlevo a názvem. Některé řádky mají vpravo ikonu (chevron „>“ nebo ikona vstupu/šipky). Nedostupné položky jsou zešedlé (šedý text/ikona) a často mají pod názvem oranžový vysvětlující text. Odpovědi mají fialový badge „56 neposouzených“.

1. **Okno Možnosti otevřené z náhledu** (obr. 1, `moznosti-v-nahledu.png`)
   - Položka „Náhled“ chybí (uživatel už v náhledu je).
   - Položky: „Upravit“, „Zvýhodnit“, „Odpovědi“ (badge 56 neposouzených), „Kopírovat“, „Ukončit“.
2. **Aktivní nabídka** (obr. 2, `wMomoz-01-moznosti-aktivni.png`)
   - „Náhled“ (chevron >), „Upravit“ (ikona vstupu), „Zvýhodnit“ (ikona vstupu), „Odpovědi“ (badge 56 neposouzených + ikona vstupu), „Kopírovat“ (>), „Ukončit“ (>).
3. **Aktivní – maximální typ inzerce (PLATINUM)** (obr. 3, `moznosti-aktivni-max-orange.png`)
   - „Zvýhodnit“ zešedlé, pod ním oranžový text „Máte maximální možnou inzerci PLATINUM“; ostatní položky aktivní.
4. **Neaktivní nabídka** (obr. 4, `moz-03-moznosti-neaktivni.png`)
   - „Náhled“, „Upravit“, „Inzerovat“ (ikona přepínače), „Odpovědi“, „Kopírovat“, „Smazat“ (ikona koše).
5. **Neaktivní bez odpovědí** (obr. 5, `moz-04-moznosti-neaktivni-bez-odpovedi.png`)
   - Položka „Odpovědi“ se vůbec nezobrazuje; ostatní stejné jako u neaktivní.
6. **Koncept** (obr. 6, `moznosti-koncept-orange.png`)
   - „Náhled“, „Upravit“, „Inzerovat“ zešedlé s oranžovým textem „Dokud nevyplníte povinné položky není možné inzerovat“, „Kopírovat“, „Smazat“. Bez „Odpovědi“.
7. **Blokovaná – uživatel s právem odblokovat** (obr. 7, `moznosti-blokovana-s-pravem-orange.png`)
   - „Odblokovat nabídku“ (ikona zaškrtnutí v kroužku), „Náhled“, „Upravit“ (aktivní), „Zvýhodnit“ zešedlé + „Dokud neobnovíte inzerci není možné ji zvýhodnit“, „Odpovědi“ (badge 56), „Kopírovat“ zešedlé + „Dokud neobnovíte inzerci není možné ji kopírovat“, „Ukončit“ zešedlé + „Dokud neobnovíte inzerci není možné ji ukončit“. Bez „Smazat“.
8. **Blokovaná – uživatel bez práva odblokovat** (obr. 8, `moznosti-blokovana-bez-prava-orange.png`)
   - „Odblokovat nabídku“ chybí. „Náhled“ aktivní, „Upravit“ zešedlé + „Dokud inzerci neschváleníme není možné ji upravit“, „Zvýhodnit“ zešedlé + „Dokud inzerci neschváleníme není možné ji zvýhodnit“, „Odpovědi“ aktivní (badge 56), „Kopírovat“ zešedlé + „…není možné ji kopírovat“, „Ukončit“ zešedlé + „…není možné ji ukončit“.

## Uživatelský průběh (kroky)
1. Uživatel na kartě nabídky ve výpisu klikne na tlačítko se třemi tečkami (nebo v náhledu nabídky na tlačítko „Možnosti“ v patičce) → otevře se modál „Možnosti“ s položkami podle stavu nabídky a práv uživatele.
2. Podle stavu:
   - Aktivní: Náhled → náhled; Upravit → editor; Zvýhodnit → zvýhodnění (u PLATINUM zešedlé s hláškou „Máte maximální možnou inzerci PLATINUM“); Odpovědi → odpovědi (badge s počtem neposouzených); Kopírovat → kopie; Ukončit → potvrzovací dialog ukončení.
   - Neaktivní: Inzerovat → znovu vystavení; Smazat → potvrzovací dialog smazání; Odpovědi chybí, pokud nejsou žádné.
   - Koncept: Inzerovat zešedlé s „Dokud nevyplníte povinné položky není možné inzerovat“; Kopírovat, Smazat.
   - Blokovaná s právem: Odblokovat nabídku → proces odblokování; Zvýhodnit/Kopírovat/Ukončit nedostupné s textem „Dokud neobnovíte inzerci není možné ji …“.
   - Blokovaná bez práva: Odblokovat nabídku chybí; Upravit/Zvýhodnit/Kopírovat/Ukončit nedostupné s textem „Dokud inzerci neschváleníme není možné ji …“; Náhled a Odpovědi dostupné.
3. Klik na X nebo mimo modal → zavření modalu.

## Formuláře, pole a tabulky
- Modál „Možnosti“ (seznam akcí):
  - Náhled, Upravit, Zvýhodnit, Odpovědi (badge „56 neposouzených“), Kopírovat, Ukončit, Smazat, Inzerovat, Odblokovat nabídku.
- Stavy akcí: aktivní / nedostupné (zešedlé) s oranžovým vysvětlujícím textem; badge odpovědí; ikony vpravo (chevron / vstup).

## Pravidla a validace
- Sada akcí i texty u nedostupných položek se řídí stavem nabídky na serveru a právy uživatele.
- Texty se liší podle důvodu: maximální typ inzerce, nevyplněné povinné položky, blokace nabídky, chybějící právo.
- „Odpovědi“ se nezobrazují, pokud nabídka nemá žádné odpovědi.
- „Náhled“ v náhledu nabídky chybí.
- Blokovaná nabídka: s právem → „Odblokovat nabídku“ přítomné, Zvýhodnit/Kopírovat/Ukončit nedostupné s hláškou „Dokud neobnovíte inzerci…“; bez práva → „Odblokovat nabídku“ chybí a Upravit/Zvýhodnit/Kopírovat/Ukončit nedostupné s hláškou „Dokud inzerci neschváleníme…“.
- Koncept: Inzerovat nedostupné do vyplnění povinných položek.
- Aktivní PLATINUM: Zvýhodnit nedostupné (maximální inzerce).

## Navigace a vazby
- Otevírá se z „výpisu“ (karta, tři tečky) a z „náhledu nabídky“ (tlačítko Možnosti v patičce).
- Vede na: „Ukončení nabídky“, „Smazání nabídky“, „Kopírování nabídky“, „Odblokování nabídky“, dále na náhled, úpravu, zvýhodnění, odpovědi, inzerci.
- Související stránky: Ukončení nabídky, Smazání nabídky, Kopírování nabídky, Odblokování nabídky.

## Data a entity
- Nabídka – stav (aktivní, neaktivní, koncept, blokovaná), typ inzerce (BRONZE/SILVER/GOLD/PLATINUM), počet neposouzených odpovědí, příznak existence odpovědí.
- Uživatel/role – právo požádat o odblokování.

## Obrázky (co na nich skutečně je)
1. **Možnosti v náhledu nabídky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/moznosti-v-nahledu.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moznosti-v-nahledu.png – modal bez „Náhled“, s Upravit/Zvýhodnit/Odpovědi(56 neposouzených)/Kopírovat/Ukončit. Potvrzuje text.
2. **Možnosti – aktivní nabídka** – `.../wMomoz-01-moznosti-aktivni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/wMomoz-01-moznosti-aktivni.png – všech 6 položek včetně Náhled, s ikonami vpravo, badge 56 neposouzených. Potvrzuje text.
3. **Možnosti – maximální inzerce** – `.../moznosti-aktivni-max-orange.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moznosti-aktivni-max-orange.png – zešedlé Zvýhodnit + oranžový text „Máte maximální možnou inzerci PLATINUM“. Potvrzuje text.
4. **Možnosti – neaktivní nabídka** – `.../moz-03-moznosti-neaktivni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-03-moznosti-neaktivni.png – Náhled, Upravit, Inzerovat, Odpovědi (bez badge), Kopírovat, Smazat. Potvrzuje text.
5. **Možnosti – neaktivní nabídka bez odpovědí** – `.../moz-04-moznosti-neaktivni-bez-odpovedi.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-04-moznosti-neaktivni-bez-odpovedi.png – bez položky Odpovědi. Potvrzuje text.
6. **Možnosti – koncept** – `.../moznosti-koncept-orange.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moznosti-koncept-orange.png – zešedlé Inzerovat + „Dokud nevyplníte povinné položky není možné inzerovat“, Náhled/Upravit/Kopírovat/Smazat. Potvrzuje text.
7. **Možnosti – blokovaná nabídka s právem** – `.../moznosti-blokovana-s-pravem-orange.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moznosti-blokovana-s-pravem-orange.png – Odblokovat nabídku, Náhled, Upravit aktivní, Zvýhodnit/Kopírovat/Ukončit zešedlé s oranžovými texty „Dokud neobnovíte inzerci není možné ji …“, Odpovědi aktivní. Potvrzuje text.
8. **Možnosti – blokovaná nabídka bez práva** – `.../moznosti-blokovana-bez-prava-orange.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moznosti-blokovana-bez-prava-orange.png – bez Odblokovat nabídku, Upravit/Zvýhodnit/Kopírovat/Ukončit zešedlé s „Dokud inzerci neschváleníme není možné ji …“, Náhled a Odpovědi aktivní. Potvrzuje text.

## Rozpory a otevřené otázky
- Text u blokované bez práva říká „Upravit … nedostupné“ (souhlasí s obr. 8), ale stránka „Proces blokace“ tvrdí, že „Náhled, Upravit a Odpovědi zůstávají dostupné“ – rozpor mezi stránkami.
- Na stránce „Odblokování nabídky“ je u blokované bez práva zmínka „všechny akce jsou nedostupné“, což neodpovídá aktivnímu Náhledu a Odpovědím na obr. 8.
- Není popsáno, co přesně dělá „Zvýhodnit“ (viz samostatná stránka Zvýhodnění) a jaké jsou konkrétní texty za „…“ (zvýhodnit/kopírovat/ukončit) – v obrázcích jsou plné texty vidět.
- Chybí popis stavu „Smazat“ u aktivní nabídky (není dostupné) a chování tří teček na kartě výpisu.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Výpis nabídek – karta → tři tečky` / `Náhled nabídky → Možnosti` → `Modální okno Možnosti`.
- Větvení podle stavu:
  - `Aktivní → Náhled | Upravit | Zvýhodnit | Odpovědi (badge) | Kopírovat | Ukončit`.
  - `Aktivní PLATINUM → Zvýhodnit disabled (Máte maximální možnou inzerci PLATINUM)`.
  - `Neaktivní → Náhled | Upravit | Inzerovat | Odpovědi? | Kopírovat | Smazat`.
  - `Koncept → Náhled | Upravit | Inzerovat disabled | Kopírovat | Smazat`.
  - `Blokovaná (právo) → Odblokovat nabídku | Náhled | Upravit | Zvýhodnit/Kopírovat/Ukončit disabled`.
  - `Blokovaná (bez práva) → Náhled | Upravit/Zvýhodnit/Kopírovat/Ukončit disabled | Odpovědi`.
- Hrany z položek na dialogy: Ukončit → Ukončení nabídky; Smazat → Smazání nabídky; Kopírovat → Kopírování nabídky; Odblokovat nabídku → Odblokování nabídky; Zvýhodnit → Zvýhodnění.

## Tooling potřeba v Atrium
Stavový automat nabídky (aktivní/neaktivní/koncept/blokovaná + typ inzerce + práva), kontextové menu řízené serverem s disabled položkami a vysvětlujícími texty, badge počtu neposouzených odpovědí, podmíněné skrývání položek (Odpovědi, Náhled), model oprávnění k odblokování.

