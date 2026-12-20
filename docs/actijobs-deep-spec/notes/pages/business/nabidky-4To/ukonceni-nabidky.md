# Ukončení nabídky

- **ID:** `business/nabidky-4To/ukonceni-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ukonceni-nabidky
- **Důvěryhodnost:** střední — průběh a tři obrazovky jsou doloženy screenshoty, ale text vs screenshot se přímo rozchází v tom, zda se při ukončení vracejí ActiBony, a chybí povinný checkbox ze zadání.

## Shrnutí
Ukončení inzerce u aktivní nabídky. Nabídka přestane být inzerovaná a přesune se do kategorie Neaktivní; odpovědi zůstávají. Otevírá se z Možností u aktivní nabídky položkou „Ukončit“ a po potvrzení ukáže dialog s typem inzerce, platností a volbou Zpět/Ukončit.

## Aktéři a oprávnění
Firma / uživatel business účtu vlastnící aktivní nabídku (s právem provést akci Ukončit – u blokované nabídky je Ukončit nedostupné, viz Možnosti podle stavu). Akce je nevratná (dle zadání).

## Obrazovky a stavy
1. **Potvrzení ukončení – běžná inzerce (BRONZE)** (obr. 1, `moz-13-ukoncit-inzerci-bronze.png`)
   - Modal na šedém pozadí, hlavička „Ukončit inzerci nabídky“ vlevo, tyrkysové kulaté X vpravo.
   - Uprostřed otázka „Opravdu si přejete ukončit inzerci této nabídky ?“ a pod ní tučně název pozice „Obchodní zástupce“.
   - Dva řádky s ikonou: „Tip inzerce“ / „BRONZE“, „Platnost“ / „Do 23.04.2025 (13 dní)“.
   - Dole tlačítka „Zpět“ (bílé s tyrkysovým textem) a „Ukončit“ (červené/korálové s bílým textem).
2. **Ukončení inzerce hrazené z ActiBonů (PLATINUM)** (obr. 2, `moz-16-ukoncit-inzerci-platinum.png`)
   - Stejný modal, nad otázkou šedý info pruh s ikonou „i“ a textem „Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“.
   - V hlavičce žlutá poznámka (sticky note) „Pouze pokud je inzerce za AB“ (anotace mockupu, ne UI prvek).
   - Tip inzerce „PLATINUM“, Platnost „Do 23.04.2025 (13 dní)“, tlačítka Zpět / Ukončit.
3. **Hotovo – potvrzení** (obr. 3, `moz-18-ukoncit-inzerci-hotovo.png`)
   - Hlavička „Ukončit inzerci nabídky“ + X; uprostřed zelený kruh s fajfkou.
   - Text „Inzerce této nabídky byla úspěšně ukončena“ a tučně název pozice „Obchodní zástupce“.
   - Dole široké tyrkysové tlačítko „Ok“.

## Uživatelský průběh (kroky)
1. Uživatel u aktivní nabídky otevře Možnosti → klikne na „Ukončit“ → otevře se potvrzovací modal „Ukončit inzerci nabídky“ s otázkou, názvem pozice, typem inzerce a platností.
2. Pokud je inzerce hrazená z ActiBonů, zobrazí se navíc info pruh („Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“).
3. Klikne „Zpět“ → modal se zavře bez změny stavu.
4. Klikne „Ukončit“ (případně po zaškrtnutí povinného checkboxu „Uvědomuji si, že akce je nevratná“ dle zadání – v UI na screenshotech není) → systém inzerci ukončí → zobrazí se potvrzení „Inzerce této nabídky byla úspěšně ukončena“ s tlačítkem Ok.
5. Klikne „Ok“ → modal se zavře; nabídka se přesune do kategorie Neaktivní; v Možnostech přibude akce „Inzerovat“; odpovědi zůstávají.

## Formuláře, pole a tabulky
- Modal „Ukončit inzerci nabídky“: otázka, název pozice, pole „Tip inzerce“ (BRONZE/SILVER/GOLD/PLATINUM), pole „Platnost“ (datum + počet dní), informační pruh (jen pro AB), tlačítka „Zpět“ / „Ukončit“.
- Dle zadání má přibýt povinný checkbox „Uvědomuji si, že akce je nevratná“ (na screenshotech chybí).
- Hotovo modal: ikona fajfky, text, název pozice, tlačítko „Ok“.

## Pravidla a validace
- Otevírá se z Možností u aktivní nabídky položkou Ukončit.
- Po ukončení: nabídka → kategorie Neaktivní, v Možnostech akce „Inzerovat“, odpovědi zachované.
- Dle zadání: povinný checkbox „Uvědomuji si, že akce je nevratná“ – bez něj nelze pokračovat.
- Dle textu stránky: u inzerce hrazené z ActiBonů se AB za zbytek doby vrací; dle screenshotu se AB NEVRACEJÍ (rozpor – viz níže).
- Ukončení je u blokované nabídky nedostupné (viz Možnosti podle stavu).

## Navigace a vazby
- Vstup: Možnosti u aktivní nabídky → „Ukončit“.
- Související: Možnosti podle stavu, Smazání nabídky, Inzerce.
- Po potvrzení návrat do výpisu / Možností s nabídkou v kategorii Neaktivní.

## Data a entity
- Nabídka – stav (aktivní → neaktivní), typ inzerce (BRONZE/PLATINUM…), platnost do data, počet zbývajících dní, příznak hrazení z ActiBonů, název pozice, odpovědi (zůstávají).

## Obrázky (co na nich skutečně je)
1. **Ukončení inzerce – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/moz-13-ukoncit-inzerci-bronze.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-13-ukoncit-inzerci-bronze.png – modal pro BRONZE, platnost „Do 23.04.2025 (13 dní)“, tlačítka Zpět/Ukončit. Potvrzuje text.
2. **Ukončení inzerce – platba z ActiBonů** – `.../moz-16-ukoncit-inzerci-platinum.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-16-ukoncit-inzerci-platinum.png – PLATINUM, info pruh „Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“, anotace „Pouze pokud je inzerce za AB“. Rozchází se s textem stránky (ten tvrdí, že AB se vrátí).
3. **Ukončení inzerce – hotovo** – `.../moz-18-ukoncit-inzerci-hotovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/moz-18-ukoncit-inzerci-hotovo.png – potvrzení „Inzerce této nabídky byla úspěšně ukončena“, tlačítko Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Zásadní rozpor:** text stránky uvádí „červené upozornění »Pokud ukončíte inzerci nabídku Vám vrátíme AB za zbytek doby!«“, ale screenshot ukazuje šedý info pruh s opačným textem „Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“ (a anotace „Pouze pokud je inzerce za AB“). Je třeba rozhodnout, zda se AB vracejí.
- Povinný checkbox „Uvědomuji si, že akce je nevratná“ ze zadání na žádném screenshotu není – chybí v mockupu.
- Není jasné, zda se info pruh zobrazuje jen u AB inzerce (anotace naznačuje „Pouze pokud je inzerce za AB“).
- Screenshot hotovo ukazuje jen tlačítko Ok; není popsán přesměrování po zavření.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Možnosti (aktivní) → Ukončit → Modal Ukončit inzerci nabídky`.
- `Modal → Zpět → Možnosti (beze změny)`.
- `Modal (AB inzerce) → info pruh „AB se nevrací“` (rozpor s textem).
- `(Zadání) Checkbox „Uvědomuji si, že akce je nevratná“ → aktivuje Ukončit`.
- `Ukončit → Hotovo modal „Inzerce této nabídky byla úspěšně ukončena“ → Ok → Výpis / Neaktivní`.
- `Neaktivní nabídka → Možnosti obsahuje Inzerovat`.

## Tooling potřeba v Atrium
Potvrzovací modaly s ikonami a barevnými tlačítky, stavový přechod aktivní → neaktivní, podmíněný info pruh podle platební metody, evidence platnosti a typu inzerce, volitelný povinný checkbox vázaný na tlačítko, success stav.

