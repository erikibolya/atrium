# Inzerce – Zablokovat nabídku

- **ID:** `admin/inzerce/inzerce-zablokovat-nabidku`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-zablokovat-nabidku
- **Důvěryhodnost:** vysoká – 9 čitelných screenshotů celého wizardu (2 větve × formulář → potvrzení nezaškrtnuté → potvrzení zaškrtnuté → výsledek) přesně pokrývá text; drobné textové odchylky (viz Rozpory).

## Shrnutí
Proces blokace nabídky otevíraný z menu Možnosti v Detailu nabídky (modal „Zablokovat nabídku“). Má dvě větve: **běžné zablokování** (s možností pozdějšího odblokování) a **zablokování bez možnosti odblokování = smazání** (checkbox); v obou se zadává důvod blokace, poté následuje potvrzovací obrazovka se zaškrtávacím potvrzením (bez něj je tlačítko Zablokovat neaktivní) a výsledná success obrazovka. Inzerent dostane informační e-mail.

## Aktéři a oprávnění
- Přihlášený admin/operátor (Admin → Inzerce → Detail nabídky → Možnosti → Zablokovat).
- Může zadat důvod blokace, zvolit smazání (bez možnosti odblokování), potvrdit a blokaci dokončit.
- Akce je chráněná dvojím potvrzením (vyplněný důvod → zaškrtnuté potvrzení); blokace bez možnosti odblokování je nevratná.

## Obrazovky a stavy
Všechny obrazovky jsou modální karta na šedém ztmaveném pozadí: bílý zaoblený box, hlavička s tučným titulkem **Zablokovat nabídku** vlevo a kulatým teal tlačítkem s bílým křížkem vpravo, oddělovací linka; patička světle šedý pruh s tlačítky.

### Větev A – Běžné zablokování
1. **Formulář (obr. 1, 2):** label `Důvod blokace`; velká textarea s placeholderem `Napiš důvod blokace`; pod ní nezaškrtnutý checkbox `Bez možnosti odblokování (smazat)`. Dole `Zpět` (outline, teal text) a `Pokračovat` (plná teal). Na obr. 2 je textarea vyplněná: `Opakované vulgarity v nabídce.`
2. **Potvrzení – nezaškrtnuté (obr. 3):** centrovaný dotaz `Opravdu si přejete zablokovat tuto nabídku ?`; pod ním tučně název nabídky `Obchodní zástupce`; pod ním fialovo-vínový text `Bude odeslán informační email`. Oddělovací linka. Sekce `Důvod zablokování nabídky:` + šedě opsaný důvod `Opakované vulgarity v nabídce.`. Oddělovací linka. Žlutě orámovaný nezaškrtnutý checkbox s oranžovým textem `Potvrzuji, že chci zablokovat nabídku` a vpravo oranžová výstražná trojúhelníková ikona. Dole `Zpět` (outline) a **`Zablokovat` (světle růžové/salmon disabled tlačítko)**.
3. **Potvrzení – zaškrtnuté (obr. 4):** stejné, checkbox zaškrtnutý (teal fajfka) a tlačítko `Zablokovat` aktivní (výrazně červené/salmon).
4. **Výsledek (obr. 5):** světle teal kruh s teal fajfkou, text `Tato nabídka byla úspěšně zablokována`, tučně `Obchodní zástupce`, dole plné teal tlačítko `Ok`.

### Větev B – Zablokování bez možnosti odblokování (smazání)
5. **Formulář se zaškrtnutým smazáním (obr. 6):** label se mění na `Důvod smazání`; textarea vyplněná `Opakované vulgarity v nabídce.`; zaškrtnutý checkbox `Bez možnosti odblokování (smazat)` (teal fajfka). Pod checkboxem oranžový text upozornění: `Firma xyz sro bude informována o smazání této nabídky a nebude mít již možnost, si zažádat o odblokování. Nabídka bude přesunuta do koše a po 30dnech automaticky smazána.` Dole `Zpět` / `Pokračovat` (teal).
6. **Potvrzení – nezaškrtnuté (obr. 7):** dotaz `Opravdu si přejete zablokovat tuto nabídku bez možnosti odblokování (smazání) ?`; tučně `Obchodní zástupce`; fialový text `Bude odeslán informační email`; `Důvod zablokování nabídky:` + důvod; nezaškrtnutý žlutý checkbox s oranžovým textem `Potvrzuji, že chci zablokovat (smazat) nabídku a chápu, že je akce nevratná` + oranžový výstražný trojúhelník. Dole `Zpět` a disabled salmon `Zablokovat`.
7. **Potvrzení – zaškrtnuté (obr. 8):** checkbox zaškrtnutý (teal fajfka), tlačítko `Zablokovat` aktivní (sytě červené/salmon).
8. **Výsledek (obr. 9):** fajfka v kruhu, text `Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazaní) ?` (přesně takto se „smazaní“ a otazníkem na screenshotu), tučně `Obchodní zástupce`, dole teal `Ok`.

## Uživatelský průběh (kroky)
1. Admin v Detailu nabídky otevře **Možnosti** → klik **Zablokovat** → modal **Zablokovat nabídku** – formulář (obr. 1).
2. Admin vyplní `Důvod blokace` (např. `Opakované vulgarity v nabídce.`) (obr. 2).
3. **Větev A (běžná blokace):** checkbox `Bez možnosti odblokování (smazat)` nechá nezaškrtnutý → klik **Pokračovat** → potvrzovací obrazovka (obr. 3).
4. **Větev B (smazání):** admin zaškrtne `Bez možnosti odblokování (smazat)` → zobrazí se oranžové upozornění o informování firmy, přesunu do koše a smazání po 30 dnech; label se změní na `Důvod smazání` (obr. 6) → klik **Pokračovat** → potvrzovací obrazovka se silnějším textem „…bez možnosti odblokování (smazání) ?“ a checkboxem „…(smazat) nabídku a chápu, že je akce nevratná“ (obr. 7).
5. Na potvrzovací obrazovce je tlačítko **Zablokovat** neaktivní (světle růžové, disabled), dokud admin nezaškrtne potvrzovací checkbox (obr. 3 → obr. 4, resp. obr. 7 → obr. 8).
6. **Zpět** na potvrzovací obrazovce → návrat na formulář (pravděpodobně se zachovaným důvodem); **Zpět** na formuláři → návrat do Detailu nabídky / Možností.
7. Po zaškrtnutí checkboxu se aktivuje tlačítko **Zablokovat** (výrazná červeno-salmon barva) → klik → success obrazovka (obr. 5 u větve A: `Tato nabídka byla úspěšně zablokována`; obr. 9 u větve B: `Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazaní) ?`).
8. Klik **Ok** → zavření modalu, nabídka je zablokovaná (v menu Možnosti se místo `Zablokovat` zobrazí `Odblokovat`); v větvi B je nabídka přesunuta do koše a po 30 dnech automaticky smazána.
9. Kdykoli lze modal zavřít teal X vpravo nahoře.

## Formuláře, pole a tabulky
- **Formulář blokace:** `Důvod blokace` / `Důvod smazání` (textarea, placeholder `Napiš důvod blokace`); checkbox `Bez možnosti odblokování (smazat)`; tlačítka `Zpět`, `Pokračovat`.
- **Varování při smazání (oranžový text):** `Firma xyz sro bude informována o smazání této nabídky a nebude mít již možnost, si zažádat o odblokování. Nabídka bude přesunuta do koše a po 30dnech automaticky smazána.`
- **Potvrzovací obrazovka (A):** dotaz `Opravdu si přejete zablokovat tuto nabídku ?`; název `Obchodní zástupce`; `Bude odeslán informační email`; `Důvod zablokování nabídky:` + text; checkbox `Potvrzuji, že chci zablokovat nabídku` (+ výstražná ikona); tlačítka `Zpět`, `Zablokovat`.
- **Potvrzovací obrazovka (B):** dotaz `Opravdu si přejete zablokovat tuto nabídku bez možnosti odblokování (smazání) ?`; checkbox `Potvrzuji, že chci zablokovat (smazat) nabídku a chápu, že je akce nevratná`; ostatní shodné.
- **Výsledky:** A `Tato nabídka byla úspěšně zablokována`; B `Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazaní) ?`; oba název `Obchodní zástupce`; tlačítko `Ok`.

## Pravidla a validace
- Bez zaškrtnutí potvrzovacího checkboxu zůstává tlačítko **Zablokovat neaktivní** (disabled, světle růžová) – nelze akci dokončit.
- Po zaškrtnutí se tlačítko aktivuje (sytě červené/salmon).
- Červený text `Bude odeslán informační email` = inzerent dostane informaci o zablokování.
- Oranžové upozornění u větve B vysvětluje nevratné smazání: firma bude informována, nabídka se přesune do koše a po 30 dnech bude automaticky smazána; bez možnosti zažádat o odblokování.
- Žluté/oranžové orámování potvrzovacího checkboxu + oranžová výstražná ikona = vizuální zdůraznění povinného potvrzení.
- Větev B mění label pole z `Důvod blokace` na `Důvod smazání` a text potvrzení i výsledku.
- Po úspěchu se v menu Možnosti nabídky objeví `Odblokovat` místo `Zablokovat` (viz stránka `inzerce-moznosti`).
- Délka důvodu ani validace prázdného pole nejsou na screenshotu vidět (tlačítko Pokračovat je aktivní i při prázdné textarea na obr. 1).

## Navigace a vazby
- Vstup: `Inzerce – Detail nabídky` → `Možnosti` → `Zablokovat`.
- Po blokaci: návrat do Detailu nabídky s nabídkou ve stavu zablokovaná; `Možnosti` nabízí `Odblokovat` → `Inzerce – Odblokovat nabídku`.
- Související: `Inzerce – Detail nabídky`, `Inzerce – Možnosti`, `Inzerce – Odblokovat nabídku` (mimo batch).
- Zavření X / Zpět → Detail nabídky (přes Možnosti).

## Data a entity
- **Nabídka:** název (`Obchodní zástupce`), stav zablokovaná / zablokovaná bez možnosti odblokování (smazaná) / v koši (30 dní do automatického smazání).
- **Blokace:** důvod blokace / důvod smazání (text), příznak `bez možnosti odblokování`, potvrzení adminem, odeslání informačního e-mailu inzerentovi/firmě (`Firma xyz sro`).
- **Inzerent/firma:** příjemce informačního e-mailu o blokaci/smazání.

## Obrázky (co na nich skutečně je)
1. **Zablokovat nabídku – formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-blok-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-01.png – modal s prázdnou textareou „Napiš důvod blokace“, nezaškrtnutým checkboxem „Bez možnosti odblokování (smazat)“, Zpět/Pokračovat. Potvrzuje text.
2. **Zablokovat nabídku – vyplněný důvod** – `.../2026-12/inz-blok-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-02.png – vyplněno „Opakované vulgarity v nabídce.“. Potvrzuje text.
3. **Zablokovat nabídku – potvrzení nezaškrtnuté** – `.../2026-12/inz-blok-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-03.png – potvrzení s červeným textem „Bude odeslán informační email“, oranžovým checkboxem a disabled světle růžovým tlačítkem Zablokovat. Potvrzuje text.
4. **Zablokovat nabídku – potvrzení zaškrtnuté** – `.../2026-12/inz-blok-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-04.png – checkbox zaškrtnutý, tlačítko Zablokovat aktivní (sytě červené). Potvrzuje text.
5. **Zablokovat nabídku – výsledek** – `.../2026-12/inz-blok-05.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-05.png – „Tato nabídka byla úspěšně zablokována“, „Obchodní zástupce“, Ok. Potvrzuje text.
6. **Zablokovat bez odblokování – formulář** – `.../2026-12/inz-blok-06.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-06.png – label „Důvod smazání“, zaškrtnutý checkbox smazání, oranžové upozornění o informování firmy a přesunu do koše + smazání po 30 dnech. Potvrzuje text; navíc přesný label „Důvod smazání“.
7. **Zablokovat bez odblokování – potvrzení nezaškrtnuté** – `.../2026-12/inz-blok-07.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-07.png – dotaz „…bez možnosti odblokování (smazání) ?“, checkbox „Potvrzuji, že chci zablokovat (smazat) nabídku a chápu, že je akce nevratná“, disabled Zablokovat. Potvrzuje text.
8. **Zablokovat bez odblokování – potvrzení zaškrtnuté** – `.../2026-12/inz-blok-08.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-08.png – checkbox zaškrtnutý, tlačítko Zablokovat aktivní. Potvrzuje text.
9. **Zablokovat bez odblokování – výsledek** – `.../2026-12/inz-blok-09.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-blok-09.png – „Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazaní) ?“ , „Obchodní zástupce“, Ok. Drobný rozpor v textu výsledku (viz Rozpory).

## Rozpory a otevřené otázky
- **Výsledek větve B:** dossier píše „Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazání).“; screenshot má `(smazaní) ?` (překlep a otazník navíc).
- **Popisek „žluté potvrzení“:** na screenshotu je checkbox s oranžovým rámečkem a oranžovým textem (ne žluté pozadí) + oranžová výstražná ikona; obsahově shodné.
- **Validace důvodu:** není vidět, zda je důvod povinný – na obr. 1 je tlačítko Pokračovat teal aktivní i s prázdnou textareou; není vyobrazen chybový stav.
- **Chování Zpět:** není vyobrazeno, zda se vrací s zachovaným rozpracovaným důvodem nebo prázdný.
- **Firma `xyz sro`** v oranžovém upozornění je zřejmě placeholder/mock; reálně se dosadí název firmy inzerenta.
- Chybí navazující obrazovka `Inzerce – Odblokovat nabídku` (odkazovaná, není v batchi).

## Poznámka pro kroková vizualizace
- `Detail nabídky` → `Možnosti` → klik `Zablokovat` → `Modal Zablokovat nabídku – formulář`.
- `Formulář` → vyplnit Důvod blokace → klik `Pokračovat` (checkbox smazání nezaškrtnutý) → `Potvrzení A – nezaškrtnuté (Zablokovat disabled)` → zaškrtnout `Potvrzuji, že chci zablokovat nabídku` → `Potvrzení A – zaškrtnuté (Zablokovat aktivní)` → klik `Zablokovat` → `Success: Tato nabídka byla úspěšně zablokována` → `Ok` → `Detail nabídky (stav zablokovaná)`.
- `Formulář` → zaškrtnout `Bez možnosti odblokování (smazat)` → zobrazí se oranžové upozornění, label `Důvod smazání` → klik `Pokračovat` → `Potvrzení B – nezaškrtnuté` → zaškrtnout `Potvrzuji, že chci zablokovat (smazat) nabídku a chápu, že je akce nevratná` → `Potvrzení B – zaškrtnuté` → klik `Zablokovat` → `Success: …bez možnosti odblokování (smazaní) ?` → `Ok` → `Detail nabídky (stav smazaná, koš 30 dní)`.
- Z každého kroku: `Zpět` → předchozí krok; `X` → `Detail nabídky`.

## Tooling potřeba v Atrium
- Vícekrokový modální wizard (formulář → potvrzení → success) s větvením podle checkboxu (změna labelu, varovného textu, potvrzovacího textu a výsledku).
- Validace: disabled tlačítko Zablokovat dokud není zaškrtnuté potvrzení; aktivní/disabled styly (světle růžová vs sytě červeno-salmon), oranžové varovné bloky a výstražná ikona.
- Datový model Blokace (důvod, příznak smazání/bez odblokování, e-mail inzerentovi, koš 30 dní) a stav nabídky (zablokovaná / smazaná) promítnutý do menu Možnosti.
- Krokový model s podmíněnými větvemi a disabled stavy; evidence přesných textů a překlepů ze screenshotů.
