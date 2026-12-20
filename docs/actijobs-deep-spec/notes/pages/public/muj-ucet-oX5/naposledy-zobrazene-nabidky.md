# Naposledy zobrazené nabídky

- **ID:** `public/muj-ucet-oX5/naposledy-zobrazene-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/naposledy-zobrazene-nabidky
- **Důvěryhodnost:** střední — pět screenshotů je konkrétních (empty state, detail neexistující nabídky, výpis, potvrzení a výsledek mazání), ale text se rozchází v retenční lhůtě (30 vs. 60 dnů), v textech modalu („nedávnou“ vs. „neaktuální“) i v tom, co je na kartách zobrazeno (uloženo vs. zobrazeno).

## Shrnutí
Historie prohlédnutých nabídek (obdoba historie na Redditu) s výpisem posledních zobrazených nabídek, prázdným stavem, stavem neexistující nabídky (detail s červeným bannerem) a mazáním položky z historie přes potvrzení. Dle textu je vystavená nabídka max. 30 dní stará, poté se už nezobrazuje.

## Aktéři a oprávnění
- Přihlášený uchazeč (`frantisek.navak` v hlavičce) — vidí svou historii, otevírá detail nabídky, maže položky z historie.
- Detail neexistující nabídky je dostupný přes původní odkaz i po skončení inzerce (zobrazí se varovný banner).
- Nepřihlášený nemá přístup.

## Obrazovky a stavy
- **Prázdný stav** (důkaz: obrázek 1 `ZZN3b4...-crop.png`):
  - Header s logem „ActiJobs“ a uživatelským blokem „frantisek.navak“ + hamburger.
  - Breadcrumb: „ActiJobs - Můj účet - Uložené nabídky“ (pozor: „Uložené nabídky“, ne „Poslední zobrazené nabídky“).
  - Centrovaně: velký tučný nadpis „Namáte žádné poslední zobrazené nabídky“ (překlep „Namáte“), šedý podtitulek „Najdete zde 40 posledních nabídek, které jste zobrazil/a“, teal tlačítko „Zpět na Můj účet“.
  - Dole FB odkaz „Stan se naším fanouškem“, patička standardní (Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Copyright © 2015 ActiUnit s.r.o. + ActiUnit).
- **Výpis** (důkaz: obrázek 3 `f2b2a1...-crop.png`):
  - Breadcrumb „ActiJobs - Můj účet - Poslední zobrazené nabídky“.
  - Info lišta (šedá, zaoblená, ikona „i“): „Zde najdete posledních 40 zobrazených nabídek. Nabídky starší 60 dnů budou automaticky odstraněny.“
  - Bílá karta se 4 řádky nabídek (oddělené linkami): název pozice teal tučně; řádky s ikonami (lokalita, „Vyžaduje cestování: …“, firma — u druhé karty firma „Motoran s.r.o.“ dvakrát za sebou, mzda „35 000 - 45 000 Kč / měsíc“); vpravo logo firmy (invia, Česká pošta; u 2. a 4. chybí), šedý chip „Uloženo dnes“ / „Uloženo včera“ / „Uloženo 02.03.2023“ / „Uloženo 15.01.2023“, hvězdička (outline = neuloženo? / plná teal = uloženo u 3. karty), u 4. karty červený badge „Nabídka již není aktuální“ a místo hvězdičky tlačítko s ikonou koše.
  - Karty:
    1. „Asistentka Ředitelky“ — Veleslavínova 8, Praha; Motoran s.r.o.; 35 000 - 45 000 Kč / měsíc; logo „invia“; „Uloženo dnes“; prázdná hvězda.
    2. „Řidič nákladního vozu“ — Praha; „Vyžaduje cestování: Německo, Belgie, Holandsko“; Motoran s.r.o. (2×); mzda; „Uloženo včera“; prázdná hvězda.
    3. „Řidič nákladního vozu“ — Praha; „Vyžaduje cestování: Česká Republika“; Motoran s.r.o.; mzda; logo „Česká pošta“; „Uloženo 02.03.2023“; plná teal hvězda.
    4. „Obchodní zástupce“ — Jihočeský kraj; „Vyžaduje cestování: Jihočeský kraj“; Motoran s.r.o.; mzda; červený badge „Nabídka již není aktuální“; „Uloženo 15.01.2023“; tlačítko koše.
  - Paginace dole uprostřed: „< 1 2 3 4 5 >“ (1 aktivní s teal rámečkem).
- **Neexistující nabídka – Detail nabídky** (důkaz: obrázek 2 `656651...-crop.png`):
  - Bílý overlay/modal „Detail nabídky“ s X vpravo nahoře; nahoře červený alert banner s ikonou X: „Tato nabídka už není aktuální“.
  - Pod bannerem šedý text s růžovým čtverečkem: „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“.
  - Karta nabídky: titulek „Asistentka sekretariátu generálního ředitele“ + hvězda (outline) vpravo; logo placeholder, „KFC“, „Amrest a.s.“, „Přímý zaměstnavatel“; pole: Typ práce „Práce na stálém pracovišti“ (+ odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“), Místo pracoviště „Vršovická 150/56, Vršovice - Praha 10“, Plat „30 000 - 50 000 Kč“, Pracovní úvazek „Plný úvazek“, Smluvní vztah „Pracovní smlouva“, Směnnost „Krátký/dlouhý týden, Dvousměnný provoz“, Vhodné i pro „Student, Důchodce“, Ubytování „Ano ( Zajištěné a hrazené )“, Zařazeno „Administrativa, Asistentka“.
  - Sekce „Znalosti a zkušenosti“: Vzdělání „Středoškolské“ (chip), Minimální praxe „3 měsíce“, Požadované jazyky „Čeština – Mírně pokročilá (B2)“, „Angličtina – Mírně pokročilá (B2)“, Jazyky výhodou „Němčina“, „Italština“, Požadované řidičské oprávnění „Skupina B – Osobní automobil“.
  - Sekce „Benefity“ se zaškrtávacími políčky: „13.plat“ (2×), „Auto i pro soukromé účely“ (2×), „Příspěvek na sport“.
  - Sekce „Popis nabídky“: nadpisy „Co vás čeká“ (5 odrážek) a „Co požadujeme“ (2 odrážky).
  - Sekce „Inzerent a kontakt“: „KFC / Inzerent“ a „Evelina Šikovná / Kontaktní osoba“.
  - Dole navigace „< Předchozí“ vlevo a „Další >“ vpravo.
- **Potvrzení smazání** (důkaz: obrázek 4 `YZnimage.png`):
  - Modal „Smazat neaktuální nabídku“ s X; text „Opravdu si přejete odstranit tuto neaktuální nabídku ?“; tučně „Asistentka Ředitelky“; tlačítka „Zrušit“ (bílé ohraničené) a „Odstranit“ (červené).
- **Výsledek smazání** (důkaz: obrázek 5 `0yBimage.png`):
  - Modal „Smazat neaktuální nabídku“; zelené check; text „Neaktuální nabídka byla smazána“; tučně „Asistentka Ředitelky“; teal tlačítko „Ok“.

## Uživatelský průběh (kroky)
1. Uživatel otevře „Naposledy zobrazené nabídky“ z rozcestníku Můj účet → pokud nemá historii, zobrazí se prázdný stav „Namáte žádné poslední zobrazené nabídky“ + „Najdete zde 40 posledních nabídek, které jste zobrazil/a“ + tlačítko „Zpět na Můj účet“.
2. Uživatel klikne na „Zpět na Můj účet“ → návrat na rozcestník Můj účet.
3. Při existující historii systém zobrazí info lištu (posledních 40 nabídek, starší 60 dnů se automaticky odstraní) a seznam karet s názvem, lokalitou, cestováním, firmou, mzdou, logem, „Uloženo …“, hvězdou/košem.
4. Uživatel klikne na nabídku → otevře se Detail nabídky; pokud nabídka mezitím skončila/byla smazána, zobrazí se červený banner „Tato nabídka už není aktuální“ + „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“; uživatel může listovat „Předchozí“ / „Další“ nebo zavřít X.
5. Uživatel u neaktuální/vybrané položky klikne na ikonu koše → otevře se modal „Smazat neaktuální nabídku“ s dotazem „Opravdu si přejete odstranit tuto neaktuální nabídku ?“ a názvem nabídky.
6. Uživatel klikne na „Zrušit“ nebo X → modal se zavře, položka zůstává.
7. Uživatel klikne na „Odstranit“ → zobrazí se výsledkový modal „Neaktuální nabídka byla smazána“ + název + „Ok“.
8. Uživatel klikne na „Ok“ → modal se zavře, položka zmizí z historie (předpoklad).
9. Uživatel přepíná stránky paginace „1 2 3 4 5“ / „<“ / „>“ → zobrazí se další stránka historie.
10. Uživatel klikne na hvězdu u karty → přepne uložení nabídky (plná teal hvězda = uloženo; předpoklad z ikony, text nepopisuje).

## Formuláře, pole a tabulky
- **Seznam karet nabídek**: název pozice (teal), lokalita (pin), „Vyžaduje cestování: …“, firma (budova), mzda („35 000 - 45 000 Kč / měsíc“), logo firmy (nepovinné), chip „Uloženo dnes/včera/datum“, hvězda (outline/plná), u neaktuální nabídky červený badge „Nabídka již není aktuální“ a tlačítko koše.
- **Info lišta**: „Zde najdete posledních 40 zobrazených nabídek. Nabídky starší 60 dnů budou automaticky odstraněny.“
- **Paginace**: „< 1 2 3 4 5 >“.
- **Detail nabídky**: pole Typ práce, Místo pracoviště, Plat, Pracovní úvazek, Smluvní vztah, Směnnost, Vhodné i pro, Ubytování, Zařazeno; Znalosti a zkušenosti (Vzdělání, Minimální praxe, Požadované jazyky, Jazyky výhodou, Požadované řidičské oprávnění); Benefity; Popis nabídky (Co vás čeká / Co požadujeme); Inzerent a kontakt; navigace Předchozí/Další; hvězda.
- **Modaly**: „Smazat neaktuální nabídku“ – potvrzení (Zrušit/Odstranit) a výsledek (Ok).

## Pravidla a validace
- Dle textu: vystavená nabídka práce je maximálně 30 dní stará, potom se už nezobrazuje; historie je obdoba historie na Redditu.
- Dle screenshotu (info lišta): zobrazuje se posledních 40 nabídek; nabídky starší 60 dnů se automaticky odstraní.
- Mazání z historie je jen u neaktuální nabídky (tlačítko koše místo hvězdy u řádku s badge „Nabídka již není aktuální“; modaly mluví o „neaktuální nabídce“).
- Potvrzení mazání je povinné, výsledek se hlásí modální hláškou.

## Navigace a vazby
- Vstup: rozcestník „Můj účet → Naposledy shlédnuté nabídky“ (`rozcestnik`).
- Prázdný stav: „Zpět na Můj účet“ → `rozcestnik`.
- Detail nabídky: modální okno „Detail nabídky“ s „Předchozí“ / „Další“ (listování mezi nabídkami) a X.
- Související stránka: „Rozcestník účtu“.

## Data a entity
- **Historie zobrazených nabídek** (max. 40 položek, retence 30/60 dnů): název pozice, lokalita, cestování, firma, mzda, logo, čas zobrazení/uložení („Dnes“, „Včera“, datum), příznak uložení (hvězda), příznak aktuálnosti („Nabídka již není aktuální“), možnost smazání.
- **Nabídka** (inzerát): typ práce, místo pracoviště, plat, úvazek, smluvní vztah, směnnost, vhodné pro, ubytování, zařazení, vzdělání, praxe, jazyky, řidičské oprávnění, benefity, popis, inzerent, kontaktní osoba.
- Uživatel `frantisek.navak`.

## Obrázky (co na nich skutečně je)
1. **Naposledy zobrazené – prázdné** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ZZN3b4ea39bd77db52cabf96c21-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ZZN3b4ea39bd77db52cabf96c21-crop.png
   - Prázdný stav „Namáte žádné poslední zobrazené nabídky“, „Najdete zde 40 posledních nabídek, které jste zobrazil/a“, tlačítko „Zpět na Můj účet“; breadcrumb „ActiJobs - Můj účet - Uložené nabídky“.
   - Potvrzuje prázdný stav; rozpor: breadcrumb „Uložené nabídky“ a překlep „Namáte“; text nezmiňuje tlačítko „Zpět na Můj účet“.
2. **Neexistující nabídka** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/656651d0ce8c1d892b23a10a-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/656651d0ce8c1d892b23a10a-crop.png
   - Detail nabídky „Asistentka sekretariátu generálního ředitele“ (KFC/Amrest a.s.) s červeným bannerem „Tato nabídka už není aktuální“ a textem „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“, kompletními poli nabídky, benefity, popisem a patičkou Předchozí/Další.
   - Potvrzuje text (hlášení, že nabídka už není dostupná); upřesňuje, že jde o detail nabídky s bannerem, a ukazuje datum posledního zobrazení.
3. **Naposledy zobrazené – výpis** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/f2b2a1584d64e8d2a17cb010-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/f2b2a1584d64e8d2a17cb010-crop.png
   - Info lišta „Zde najdete posledních 40 zobrazených nabídek. Nabídky starší 60 dnů budou automaticky odstraněny.“; 4 karty (Asistentka Ředitelky, 2× Řidič nákladního vozu, Obchodní zástupce) s chipy „Uloženo …“, hvězdami, logy invia/Česká pošta, u poslední badge „Nabídka již není aktuální“ + koš; paginace 1–5.
   - **Rozchází se s textem**: text říká max. 30 dní a „dobou zobrazení“; screenshot říká 60 dnů a chipy „Uloženo …“; text nezmiňuje paginaci, hvězdy, loga ani badge neaktuálnosti v seznamu.
4. **Smazat nedávnou nabídku – potvrzení** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/YZnimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/YZnimage.png
   - Modal „Smazat neaktuální nabídku“: „Opravdu si přejete odstranit tuto neaktuální nabídku ?“, „Asistentka Ředitelky“, „Zrušit“ / „Odstranit“ (červené).
   - **Rozchází se s textem**: text „Opravdu si přejete odstranit tuto nedávnou nabídku?“; screenshot „tuto neaktuální nabídku ?“; název „Asistentka Ředitelky“ je přitom v seznamu aktivní položka (ne neaktuální).
5. **Smazat nedávnou nabídku – hotovo** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/0yBimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/0yBimage.png
   - Modal „Smazat neaktuální nabídku“ s check ikonou: „Neaktuální nabídka byla smazána“, „Asistentka Ředitelky“, „Ok“.
   - **Rozchází se s textem**: text „Nabídka byla úspěšně smazána“; screenshot „Neaktuální nabídka byla smazána“ + název nabídky.

## Rozpory a otevřené otázky
- **Retence**: text „maximálně 30 dní stará – potom už se nezobrazuje“ vs. info lišta na screenshotu „Nabídky starší 60 dnů budou automaticky odstraněny“; empty state říká „40 posledních nabídek“. Není jasné, zda 30 dní platí pro vystavení nabídky (inzerát) a 60 dní pro historii zobrazení, nebo jde o starší/novější pravidlo.
- **Název modalu a texty**: text „nedávnou nabídku“ / „Nabídka byla úspěšně smazána“ vs. screenshot „neaktuální nabídku“ / „Neaktuální nabídka byla smazána“ a titulek „Smazat neaktuální nabídku“.
- **Koš vs. název položky**: modaly mluví o neaktuální nabídce, ale ukazují „Asistentka Ředitelky“ (v seznamu aktivní, „Uloženo dnes“) — nesoulad mezi příkladem v modalu a badge „Nabídka již není aktuální“ u „Obchodního zástupce“.
- **Breadcrumb**: prázdný stav „Uložené nabídky“ vs. výpis „Poslední zobrazené nabídky“; rozcestník používá „Naposledy shlédnuté nabídky“. Text popisuje „dobu zobrazení“, screenshot chipy „Uloženo …“ (uložení vs. zobrazení).
- **Hvězda vs. koš**: není popsáno, co dělá hvězda (pravděpodobně uložení nabídky) a zda lze mazat i aktivní (ne-neaktuální) položky košem; koš je na screenshotu jen u neaktuální položky.
- Text nepopisuje paginaci, loga firem, info lištu, tlačítko „Zpět na Můj účet“, detail nabídky s poli ani navigaci Předchozí/Další.

## Poznámka pro krokovou vizualizaci
- Uzly: `Můj účet (Rozcestník)` → `Naposledy zobrazené nabídky` →
  - `Prázdný stav` → `Zpět na Můj účet` → `Můj účet`.
  - `Výpis (40 položek, paginace)` → `Klik na nabídku` → `Detail nabídky`;
    - `Detail – neexistující nabídka` → banner „Tato nabídka už není aktuální“ + poslední zobrazení; `Předchozí`/`Další`, `X`.
  - `Klik na koš u neaktuální nabídky` → `Modal Smazat neaktuální nabídku – potvrzení` → `Zrušit` → zpět; `Odstranit` → `Modal výsledek (check + název)` → `Ok` → `Položka odebrána z historie`.
  - `Klik na hvězdu` → `Přepnutí uložení nabídky` (nejisté).
  - Automatická hrana: `Stáří > 60 dnů` → `Automatické odstranění z historie`.

## Tooling potřeba v Atrium
- Seznam karet s logy, chipy času, stavovými badge (červený „není aktuální“) a ikonovými akcemi (hvězda/koš), paginace, info banner, detailní modal s dlouhým číselníkem polí a patičkou Předchozí/Další, potvrzovací a success modaly, empty state.
