# Smazání nabídky

- **ID:** `business/nabidky-4To/smazani-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/smazani-nabidky
- **Důvěryhodnost:** vysoká — 4 screenshoty pokrývají potvrzení i hotovo pro nabídku i koncept, text s nimi sedí.

## Shrnutí
Smazání nabídky nebo konceptu. Akce je nevratná. U neaktivní nabídky je v Možnostech dostupná položka „Smazat“; u konceptu se maže koncept, který nemá odpovědi. Smazáním nabídky se smažou i všechny její odpovědi. Potvrzuje se modálem a končí hláškou o úspěšném smazání.

## Aktéři a oprávnění
Firma / uživatel business účtu vlastnící nabídku/koncept. Smazat lze nabídku v neaktivním stavu nebo koncept (dle Možnosti podle stavu); u aktivní a blokované nabídky položka Smazat není. Konkrétní role/práva stránka neřeší.

## Obrazovky a stavy
1. **Smazání nabídky – potvrzení** (obr. 1, `moz-08-smazat-nabidku.png`)
   - Modal na šedém pozadí, hlavička „Smazat nabídku“ vlevo, tyrkysové kulaté X vpravo.
   - Šedý info pruh s ikonou „i“: „Pokud smažete nabídku budou smazány i všechny její odpovědi“.
   - Otázka „Opravdu si přejete smazat tuto nabídku ?“ a tučně název pozice „Obchodní zástupce“.
   - Dole tlačítka „Zpět“ (bílé s tyrkysovým textem) a „Smazat“ (červené/korálové).
2. **Smazání konceptu – potvrzení** (obr. 2, `moz-09-smazat-koncept.png`)
   - Hlavička „Smazat koncept nabídky“ + X.
   - Otázka „Opravdu si přejete smazat tento koncept nabídky ?“ a tučně „Obchodní zástupce“ (bez info pruhu).
   - Tlačítka „Zpět“ / „Smazat“.
3. **Smazání konceptu – hotovo** (obr. 3, `moz-11-smazat-koncept-hotovo.png`)
   - Hlavička „Smazat koncept nabídky“ + X, zelený kruh s fajfkou, text „Tento koncept nabídky byl úspěšně smazán“, tučně „Obchodní zástupce“, dole tyrkysové tlačítko „Ok“.
4. **Smazání nabídky – hotovo** (obr. 4, `moz-12-smazat-nabidku-hotovo.png`)
   - Hlavička „Smazat nabídku“ + X, zelený kruh s fajfkou, text „Tato nabídka byla úspěšně smazána“, tučně „Obchodní zástupce“, tlačítko „Ok“.

## Uživatelský průběh (kroky)
1. Uživatel u neaktivní nabídky nebo konceptu otevře Možnosti → klikne na „Smazat“ → otevře se potvrzovací modal.
2. Varianta nabídka: modal „Smazat nabídku“ s varováním „Pokud smažete nabídku budou smazány i všechny její odpovědi“ → uživatel klikne „Zpět“ (zavření bez akce) nebo „Smazat“ → systém smaže nabídku i všechny odpovědi → modal přepne na hotovo „Tato nabídka byla úspěšně smazána“.
3. Varianta koncept: modal „Smazat koncept nabídky“ s otázkou „Opravdu si přejete smazat tento koncept nabídky ?“ → „Zpět“ nebo „Smazat“ → hotovo „Tento koncept nabídky byl úspěšně smazán“.
4. Klik na „Ok“ → modal se zavře, nabídka/koncept zmizí z výpisu.

## Formuláře, pole a tabulky
- Modal „Smazat nabídku“: info pruh, otázka, název pozice, tlačítka Zpět/Smazat; hotovo stav s tlačítkem Ok.
- Modal „Smazat koncept nabídky“: otázka, název pozice, tlačítka Zpět/Smazat; hotovo stav s tlačítkem Ok.
- Žádná textová pole ani checkboxy.

## Pravidla a validace
- Smazání je nevratné.
- Smazáním nabídky se smažou i všechny její odpovědi; koncept odpovědi neobsahuje (proto bez varování o odpovědích).
- „Smazat“ je dostupné u neaktivní nabídky a konceptu (viz Možnosti podle stavu – aktivní/blokovaná Smazat nemá).
- X v hlavičce modalu zavírá dialog (ekvivalent Zpět).

## Navigace a vazby
- Vstup: Možnosti → „Smazat“.
- Související: Možnosti podle stavu, Ukončení nabídky, Výpis nabídek.
- Po smazání návrat na Výpis nabídek (příslušná kategorie).

## Data a entity
- Nabídka / koncept – název pozice, stav, vazba na odpovědi (kaskádové smazání), příznak smazání (mimo tuto stránku).

## Obrázky (co na nich skutečně je)
1. **Smazání nabídky – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/moz-08-smazat-nabidku.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-08-smazat-nabidku.png – info pruh o smazání odpovědí, otázka, „Obchodní zástupce“, Zpět/Smazat. Potvrzuje text.
2. **Smazání konceptu – potvrzení** – `.../moz-09-smazat-koncept.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-09-smazat-koncept.png – „Smazat koncept nabídky“, otázka, Zpět/Smazat. Potvrzuje text.
3. **Smazání konceptu – hotovo** – `.../moz-11-smazat-koncept-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-11-smazat-koncept-hotovo.png – „Tento koncept nabídky byl úspěšně smazán“, Ok. Potvrzuje text.
4. **Smazání nabídky – hotovo** – `.../moz-12-smazat-nabidku-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-12-smazat-nabidku-hotovo.png – „Tato nabídka byla úspěšně smazána“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text v sekci „Smazání konceptu“ uvádí „Co je vidět: potvrzení »Opravdu si přejete smazat tento koncept nabídky?«“ – screenshot potvrzuje; drobná nekonzistence je jen v názvu sekce vs. titulek modalu „Smazat koncept nabídky“.
- Není popsán přesun zpět na výpis po kliknutí na Ok ani chování při smazání naposledy otevřené nabídky.
- Chybí zmínka o právu „Smazat“ pro podúčty.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Možnosti (neaktivní / koncept) → Smazat → Modal potvrzení`.
- `Modal nabídka: varování o odpovědích → Zpět (zavřít) | Smazat → Hotovo „Tato nabídka byla úspěšně smazána“ → Ok → Výpis`.
- `Modal koncept: otázka → Zpět | Smazat → Hotovo „Tento koncept nabídky byl úspěšně smazán“ → Ok → Výpis`.
- Větev „Smazat“ u aktivní/blokované nabídky neexistuje.

## Tooling potřeba v Atrium
Destruktivní potvrzovací dialog s varováním na kaskádové smazání, dvě varianty (nabídka vs koncept), success modal, evidence mazání odpovědí, refresh výpisu po akci.

