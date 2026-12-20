# Modální okna zpracování uchazeče

- **ID:** `business/odpovedi-8NE/modalni-okna-zpracovani-uchazece`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okna-zpracovani-uchazece
- **Důvěryhodnost:** střední (24 screenshotů detailně pokrývá celý stavový automat; text je stručný a popisky několika obrázků jsou přiřazené k jiným stavům, než co je na obrázku skutečně vidět)

## Shrnutí
Sada modálních oken pro zpracování uchazeče (odpovědi), kterými se uchazeč posouvá mezi sekcemi `Neposouzení` → `Předvybraní` → `Užší výběr` → `Vybraní` → `Nastoupil / Byl přijat` nebo `Nenastoupil / Nebyl přijat`, případně `Zamítnutí`. Každý přechod má výběrový modál (`Zpracování uchazeče`), potvrzovací modál (často s povinným checkboxem nevratnosti a u zamítnutí/nenastoupil s volbou informování/důvodu) a výsledkový (done) modál s volbou `Přejít na výpis` / `Další uchazeč` / `Zavřít`.

## Aktéři a oprávnění
- Přihlášený Business uživatel zpracovávající odpovědi (otevírá z detailu odpovědi nebo z výpisu odpovědí).
- Přechody mezi sekcemi jsou nevratné – uživatel to musí potvrdit zaškrtávacím polem (v některých variantách screenshots checkbox není – viz Rozpory).
- Informování uchazeče e-mailem je volitelné: u zamítnutí `Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`; u užšího výběru je informování součástí popisu.

## Obrazovky a stavy
Společná kostra modálů:
- Světle šedý/šedo-bílý modal se zaoblenými rohy, v hlavičce tučný název akce (např. `Zpracování uchazeče`, `Předvybraný`, `Užší výběr`, `Zamítnout uchazeče`, `Vybrat uchazeče`, `Zamítnutí uchazeče`, `Uchazeč nastoupil / Byl přijat`, `Uchazeč nenastoupil / Nebyl přijat`) a vpravo teal kruh s X (kromě done modálů bez X).
- Růžové texty = informace o e-mailu uchazeči (`Uchazeč bude informován…`, `Uchazeč bude o zamítnutí informován`).
- Oranžový text + varovný trojúhelník = `Uvědomuji si, že tato akce je nevratná` (povinný checkbox; tlačítko potvrzení je do zaškrtnutí disabled/světle teal).
- Patička potvrzení: `Zpět` (bílé) + `Přesunout` / `Označit` / `Ukončit` (teal; disabled dokud není splněna podmínka).
- Done modály: velká zelená fajfka v kruhu, text `Tento uchazeč byl přesunut do sekce "<Sekce>"` / `Tento uchazeč byl označen jako "<Stav>"`, tučně jméno `Lenka Malá`, případně růžové upřesnění, a tlačítka `Zpět na výpis` / `Zavřít` + `Přejít na výpis` / `Další uchazeč` / `Ok`.

### 1. Výběrové modály `Zpracování uchazeče` (podle aktuálního stavu)
- **Neposouzení** (obr. 2 `kfVimage.png`): tři řádky s ikonami: `Předvybrat` (hvězda outline) – `Uchazeč bude přesunut do sekce "Předvybraní"`; `Užší výběr` (plná hvězda) – `Uchazeč bude přesunut do sekce "Užší výběr"` + růžově `Uchazeč bude informován, že postoupil do užšího výběru, a v nejbližší době bude nejsplíše kontaktován s podrobnostmi o dalších náborových krocích.`; `Zamítnout` (X) – `Uchazeč bude přesunut do sekce "Zamítnutí"` + růžově `Uchazeč bude o zamítnutí informován`. Dole `Zrušit`.
- **Předvybraný** (obr. 1 `28eimage.png`): dva řádky: `Užší výběr` (plná hvězda, stejný popis + růžová informace) a `Zamítnout` (X, stejný popis + růžová informace). Dole `Zrušit`.
- **Užší výběr** (obr. 3 `djIimage.png`): dva řádky: `Vybrat` (plná hvězda) – `Uchazeč bude přesunut do sekce "Vybraní"`; `Zamítnout` (X) – `Uchazeč bude přesunut do sekce "Zamítnutí"` + růžově `Uchazeč bude o zamítnutí informován`. Dole `Zrušit`.

### 2. Potvrzení a done – Předvybraný
- Potvrzení (obr. 4 `L12image.png`): `Předvybraný`, otázka `Opravdu si přejete přesunout tohoto uchazeče do sekce "Předvybraní" ?`, jméno `Lenka Malá`, tlačítka `Zpět` / `Přesunout` (bez checkboxu).
- Done (obr. 6 `HB9image.png`): `Předvybraný`, fajfka, `Tento chazeč byl přesunut do sekce "Předvybraní"` (v screenshotu překlep „chazeč“), `Lenka Malá`, tlačítka `Zpět na výpis` / `Další uchazeč`.
- Na Podkladech navíc varianty: done se `Zavřít` / `Přejít na výpis` (`3BRimage.png`), done se `Zpět na výpis` / `Nemáte další uchazeče` disabled (`1Sqimage.png`).

### 3. Potvrzení a done – Užší výběr
- Potvrzení bez checkboxu (obr. 8 `kpVimage.png`): `Užší výběr`, otázka `Opravdu si přejete přesunout tohoto uchazeče do sekce "Užší výběr" ?`, `Lenka Malá`, růžově `Uchazeč bude informován, že postoupil do užšího výběru, a v nejbližší době bude nejsplíše kontaktován s podrobnostmi o dalších náborových krocích.`, `Zpět` / `Přesunout`.
- Potvrzení s checkboxem (na Podkladech `9v9image.png`): stejné + oranžový checkbox `Uvědomuji si, že tato akce je nevratná` + varovný trojúhelník, tlačítko `Přesunout` disabled.
- Done (obr. 9 `gF2image.png`): `Užší výběr`, fajfka, `Tento uchazeč byl přesunut do sekce "Užší výběr"`, `Lenka Malá`, růžový text informování, tlačítka `Zavřít` / `Přejít na výpis`.
- Done další (obr. 10 `waaimage.png`): stejný obsah, tlačítka `Zpět na výpis` / `Další uchazeč`.
- Na Podkladech navíc done se `Zpět na výpis` / `Nemáte další uchazeče` disabled (`25fimage.png`).

### 4. Potvrzení a done – Vybraní
- Potvrzení (obr. 11 `QGFimage.png`): `Vybrat uchazeče`, info box s ikonou „i“ `Kategorie vybraní` – `Tato kategorie je vhodná pro silné kandidáty na Vaši inzerci práce. Předpokládá se, že je budete kontaktovat s pracovní nabídkou a jejich zařazení zde zůstane pro případný budoucí recruiting.`; otázka `Opravdu si přejete přesunout tohoto uchazeče do sekce "Vybraní" ?`, `Lenka Malá`; oranžový checkbox `Uvědomuji si, že tato akce je nevratná` + varovný trojúhelník; tlačítka `Zpět` / disabled `Přesunout`.
- Potvrzení bez checkboxu (obr. 12 `Kabimage.png`): stejné bez checkboxu, tlačítko `Přesunout` aktivní.
- Done – varianta `Zavřít`/`Přejít na výpis` (dossier obr. 5 `S0Jimage.png`, omylem popsaný jako Předvybraný): nadpis `Vybrat uchazeče`, fajfka, `Tento uchazeč byl přesunut do sekce "Vybraní"`, `Lenka Malá`, tlačítka `Zpět na výpis` / `Přejít na výpis`.
- Done – varianta `Další uchazeč` (obr. 13 `kTIimage.png`): stejný obsah, tlačítka `Zpět na výpis` / `Další uchazeč`; na Podkladech `Mvwimage.png` varianta `Zpět na výpis` / `Nemáte další uchazeče` disabled.

### 5. Potvrzení a done – Zamítnutí
- Potvrzení (obr. 14 `ogTimage.png`): `Zamítnout uchazeče`, otázka `Opravdu si přejete přesunout tohoto uchazeče do sekce "Zamítnutí" ?`, `Lenka Malá`, růžově `Uchazeč bude o zamítnutí informován`; radio `Informovat uchazeče se zpožděním 24h` (výchozí zaškrtnuto) / `Informovat uchazeče ihned`; oranžový checkbox `Uvědomuji si, že tato akce je nevratná` + trojúhelník; `Zpět` / disabled `Přesunout`.
- Varianta bez checkboxu (dossier obr. 7 `9oRimage.png`, omylem popsaný jako Užší výběr): stejné potvrzení + radio volby, bez checkboxu, tlačítko `Přesunout` aktivní.
- Done – `Nemáte další uchazeče` (obr. 15 `EaIimage.png`): `Zamítnutí uchazeče`, fajfka, `Tento uchazeč byl přesunut do sekce "Zamítnutí"`, `Lenka Malá`, růžově `Uchazeč bude o zamítnutí informován za 24h`, tlačítka `Zpět na výpis` / `Nemáte další uchazeče` (disabled).
- Done – `Zavřít` (obr. 16 `fiFimage.png`): stejný obsah, tlačítka `Zavřít` / `Přejít na výpis`.
- Done – `Další uchazeč` (obr. 17 `l56image.png`): stejný obsah, tlačítka `Zpět na výpis` / `Další uchazeč`.

### 6. Potvrzení a done – Uchazeč nastoupil / Byl přijat (nad Vybraným)
- Potvrzení (obr. 18 `hylimage.png`): `Uchazeč nastoupil / Byl přijat`, otázka `Opravdu si přejete tohoto uchazeče označit jako "Uchazeč nastoupil / Byl přijat" ?`, `Lenka Malá`, `Zrušit` / `Označit` (aktivní).
- Potvrzení s checkboxem (obr. 19 `SqIimage.png`): stejné + oranžový checkbox `Uvědomuji si, že tato akce je nevratná` + trojúhelník, `Označit` disabled.
- Done (obr. 20 `mh1image.png`): `Uchazeč nastoupil / Byl přijat`, fajfka, `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"`, `Lenka Malá`, jediné tlačítko `Ok`.

### 7. Potvrzení a done – Uchazeč nenastoupil / Nebyl přijat (nad Vybraným)
- Potvrzení (obr. 21 `5zIimage.png`): `Uchazeč nenastoupil / Nebyl přijat`, otázka `Opravdu si přejete tohoto uchazeče označit jako "Uchazeč nenastoupil / Nebyl přijat" ?`, `Lenka Malá`, radio `Vybrali jsme jiného kandidáta` (výchozí) / `Kandidát nabídku nepřijal`, oranžový checkbox `Uvědomuji si, že tato akce je nevratná` + trojúhelník, `Zrušit` / disabled `Označit`.
- Varianta (obr. 22 `MaVimage.png`): text otázky `…označit jako "Uchazeč nenastoupil" ?` (bez „/ Nebyl přijat“), bez checkboxu, tlačítko `Označit` aktivní, stejné radio důvody.
- Done (obr. 23 `QJJimage.png`): `Uchazeč nenastoupil / Nebyl přijat`, fajfka, `Tento uchazeč byl označen jako "Uchazeč nenastoupil / Nebyl přijat"`, `Lenka Malá`, tlačítko `Ok`.

### 8. Odpovědi na jiné nabídky
- Obr. 24 `NN2image.png` (shodné s `odpovedi-jine-nabidky-dark-clean.png`): modál `Odpovědi na jiné nabídky` se třemi řádky (Asistentka ředitele / Ferencova 156/48, Jihlava – 25.11.2018 07:40; Obchodní zástupce / Praha, Středočeský kraj – 25.11.2018 07:40; Asistentka / Z domova / Online – 25.11.2018 07:40).

## Uživatelský průběh (kroky)
1. Uživatel v detailu odpovědi klikne `Zpracovat` (stav Neposouzený/Předvybraný/Užší výběr) → otevře se modál `Zpracování uchazeče` s možnostmi podle aktuálního stavu:
   - Neposouzený → Předvybrat / Užší výběr / Zamítnout
   - Předvybraný → Užší výběr / Zamítnout
   - Užší výběr → Vybrat / Zamítnout
2. Klik na možnost → potvrzovací modál s otázkou `Opravdu si přejete přesunout tohoto uchazeče do sekce "<Sekce>" ?` a jménem.
   - Pokud je vyžadován checkbox nevratnosti → tlačítko `Přesunout` je disabled, dokud uživatel nezaškrtne `Uvědomuji si, že tato akce je nevratná`.
   - U Zamítnutí navíc volba `Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`.
3. Klik `Přesunout` → systém přesune uchazeče a zobrazí done modál `Tento uchazeč byl přesunut do sekce "<Sekce>"` s volbou:
   - `Zavřít` / `Přejít na výpis` (nebo `Zpět na výpis` / `Přejít na výpis`),
   - `Zpět na výpis` / `Další uchazeč`,
   - `Zpět na výpis` / `Nemáte další uchazeče` (disabled, pokud není další uchazeč).
4. Větev Vybraný:
   - V detailu klik `Nastoupil / Byl přijat` → potvrzovací modál (volitelně checkbox nevratnosti) → `Označit` → done modál `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"` + `Ok`.
   - Klik `Nenastoupil / Nebyl přijat` → potvrzovací modál s volbou důvodu (`Vybrali jsme jiného kandidáta` / `Kandidát nabídku nepřijal`) a checkboxem → `Označit` → done modál `Tento uchazeč byl označen jako "Uchazeč nenastoupil / Nebyl přijat"` + `Ok`.
5. Klik `Zrušit` / `Zpět` / X → návrat bez změny stavu.
6. Klik `Ok` / `Zavřít` / `Zpět na výpis` → návrat na výpis odpovědí; `Další uchazeč` → otevře detail dalšího uchazeče; `Přejít na výpis` → výpis odpovědí.
7. Poznámka z Podkladů: na konci procesu zpracování na stránce Detail jsou v posledním okně jiná tlačítka než u detailu ve Full modálním okně.

## Formuláře, pole a tabulky
- Výběrové modály: seznam řádků s ikonou, názvem akce, popisem cílové sekce, případně růžovou informací o e-mailu; tlačítko `Zrušit`.
- Potvrzovací modály: titulek akce, otázka, jméno uchazeče, případně info box (`Kategorie vybraní`), radio volby (informování 24h/ihned; důvod nenastoupení), checkbox nevratnosti (`Uvědomuji si, že tato akce je nevratná`), tlačítka `Zpět` / `Přesunout`|`Označit`|`Ukončit`.
- Done modály: fajfka, text výsledku, jméno, případně růžová informace (`Uchazeč bude o zamítnutí informován za 24h`, informace o užším výběru), tlačítka `Zpět na výpis`/`Zavřít` + `Přejít na výpis`/`Další uchazeč`/`Nemáte další uchazeče`/`Ok`.

## Pravidla a validace
- Přechody mezi sekcemi jsou nevratné – potvrzuje se zaškrtávacím polem `Uvědomuji si, že tato akce je nevratná` (tlačítko disabled do zaškrtnutí). V některých screenshotech checkbox chybí (varianty bez checkboxu) – pravděpodobně se zobrazuje podmíněně.
- Informování uchazeče e-mailem: u zamítnutí volba ihned / se zpožděním 24 h; done modál ukazuje `Uchazeč bude o zamítnutí informován za 24h`. U užšího výběru text `Uchazeč bude informován, že postoupil do užšího výběru…`.
- Po každé akci se nabízí přechod na výpis nebo na dalšího uchazeče – tok musí zůstat plynulý; pokud není další uchazeč, tlačítko `Další uchazeč` se změní na `Nemáte další uchazeče` a je disabled.
- U nenastoupení nutný výběr důvodu (jedno radio vždy předvybrané: `Vybrali jsme jiného kandidáta`).
- U vybraní info `Kategorie vybraní` vysvětluje význam kategorie.
- Stavový automat: Neposouzení → {Předvybraní, Užší výběr, Zamítnutí}; Předvybraní → {Užší výběr, Zamítnutí}; Užší výběr → {Vybraní, Zamítnutí}; Vybraní → {Nastoupil / Byl přijat, Nenastoupil / Nebyl přijat}; Zamítnutí a konce = terminální.

## Navigace a vazby
- Otevírá se z detailu odpovědi (`Detail - Full modální okno`, `Detail - Stránka`) klikem na `Zpracovat` / `Nastoupil` / `Nenastoupil`.
- `Přejít na výpis` / `Zpět na výpis` → `Výpis odpovědí`.
- `Další uchazeč` → detail dalšího uchazeče.
- `Odpovědi na jiné nabídky` (modál).
- Odkazy v Související: `Detail odpovědi`, `Výpis odpovědí`.

## Data a entity
- Odpověď/uchazeč: jméno (`Lenka Malá`), aktuální stav (Neposouzený/Předvybraný/Užší výběr/Vybraní/Zamítnutý), podstav (Nastoupil/Byl přijat, Nenastoupil/Nebyl přijat), důvod nenastoupení, příznak informování e-mailem (ihned / za 24h), pořadí v seznamu (další uchazeč).
- Sekce (stavy): Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí.
- Nabídky dalších odpovědí: pozice, místo, datum a čas.

## Obrázky (co na nich skutečně je)
1. **Zpracování uchazeče** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/28eimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/28eimage.png
   Modál `Zpracování uchazeče` s možnostmi `Užší výběr` (plná hvězda, popis + růžová informace) a `Zamítnout` (X, popis + růžová informace), `Zrušit`. Jde o modál pro stav Předvybraný (ne „aktuální stav zvýrazněný“).
2. **Zpracování uchazeče – varianta** – `…/2026-11/scaled-1680-/kfVimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/kfVimage.png
   Modál se třemi možnostmi `Předvybrat`, `Užší výběr`, `Zamítnout` + `Zrušit` (stav Neposouzený). Potvrzuje varianty výběrového modálu podle stavu.
3. **Rozhodnutí u užšího výběru** – `…/2026-11/scaled-1680-/djIimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/djIimage.png
   Modál `Zpracování uchazeče` s `Vybrat` (plná hvězda, přesun do Vybraní) a `Zamítnout` (X, informován), `Zrušit`. Potvrzuje akce pro Užší výběr.
4. **Předvybraný – potvrzení** – `…/2026-11/scaled-1680-/L12image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/L12image.png
   `Předvybraný`, otázka `Opravdu si přejete přesunout tohoto uchazeče do sekce "Předvybraní" ?`, Lenka Malá, `Zpět` / `Přesunout`. Potvrzuje.
5. **Předvybraný – hotovo** – `…/2026-11/scaled-1680-/S0Jimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/S0Jimage.png
   Ve skutečnosti `Vybrat uchazeče` / `Tento uchazeč byl přesunut do sekce "Vybraní"` / `Lenka Malá` / `Zpět na výpis` + `Přejít na výpis`. Nejde o Předvybraný – jde o done modál pro Vybraní (s tlačítky Zpět na výpis / Přejít na výpis).
6. **Předvybraný – hotovo, další** – `…/2026-11/scaled-1680-/HB9image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HB9image.png
   `Předvybraný`, fajfka, `Tento chazeč byl přesunut do sekce "Předvybraní"`, Lenka Malá, `Zpět na výpis` / `Další uchazeč`. Potvrzuje done modál Předvybraný (s překlepem „chazeč“).
7. **Užší výběr – potvrzení s checkboxem** – `…/2026-11/scaled-1680-/9oRimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/9oRimage.png
   Ve skutečnosti `Zamítnout uchazeče`: otázka do sekce "Zamítnutí", Lenka Malá, růžově informován, radio `Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`, bez checkboxu, `Zpět` / `Přesunout`. Nejde o Užší výběr ani o checkbox variantu.
8. **Užší výběr – potvrzení** – `…/2026-11/scaled-1680-/kpVimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/kpVimage.png
   `Užší výběr`, otázka do sekce "Užší výběr", Lenka Malá, růžová informace o kontaktování, `Zpět` / `Přesunout` (bez checkboxu). Potvrzuje.
9. **Užší výběr – hotovo** – `…/2026-11/scaled-1680-/gF2image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/gF2image.png
   `Užší výběr`, fajfka, `Tento uchazeč byl přesunut do sekce "Užší výběr"`, Lenka Malá, růžová informace, `Zavřít` / `Přejít na výpis`. Potvrzuje.
10. **Užší výběr – hotovo, další** – `…/2026-11/scaled-1680-/waaimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/waaimage.png
    Stejný done obsah, tlačítka `Zpět na výpis` / `Další uchazeč`. Potvrzuje variantu s dalším uchazečem.
11. **Vybraní – potvrzení** – `…/2026-11/scaled-1680-/QGFimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/QGFimage.png
    `Vybrat uchazeče`, info box `Kategorie vybraní` s vysvětlením, otázka do sekce "Vybraní", Lenka Malá, checkbox `Uvědomuji si, že tato akce je nevratná` + trojúhelník, `Zpět` / disabled `Přesunout`. Potvrzuje.
12. **Vybraní – potvrzení bez checkboxu** – `…/2026-11/scaled-1680-/Kabimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Kabimage.png
    Stejné bez checkboxu, `Přesunout` aktivní. Potvrzuje variantu bez checkboxu.
13. **Vybraní – hotovo** – `…/2026-11/scaled-1680-/kTIimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/kTIimage.png
    `Vybrat uchazeče`, fajfka, `Tento uchazeč byl přesunut do sekce "Vybraní"`, Lenka Malá, `Zpět na výpis` / `Další uchazeč`. Potvrzuje done Vybraní.
14. **Zamítnutí – potvrzení** – `…/2026-11/scaled-1680-/ogTimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ogTimage.png
    `Zamítnout uchazeče`, otázka do sekce "Zamítnutí", Lenka Malá, růžově informován, radio 24h (vybráno) / ihned, checkbox nevratnosti, `Zpět` / disabled `Přesunout`. Potvrzuje.
15. **Zamítnutí – hotovo** – `…/2026-11/scaled-1680-/EaIimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/EaIimage.png
    `Zamítnutí uchazeče`, fajfka, přesun do sekce "Zamítnutí", Lenka Malá, `Uchazeč bude o zamítnutí informován za 24h`, `Zpět na výpis` / disabled `Nemáte další uchazeče`. Potvrzuje.
16. **Zamítnutí – hotovo, zavřít** – `…/2026-11/scaled-1680-/fiFimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/fiFimage.png
    Stejný done obsah, `Zavřít` / `Přejít na výpis`. Potvrzuje variantu.
17. **Zamítnutí – hotovo, další** – `…/2026-11/scaled-1680-/l56image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/l56image.png
    Stejný done obsah, `Zpět na výpis` / `Další uchazeč`. Potvrzuje variantu.
18. **Nastoupil – potvrzení** – `…/2026-11/scaled-1680-/hylimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/hylimage.png
    `Uchazeč nastoupil / Byl přijat`, otázka na označení, Lenka Malá, `Zrušit` / `Označit`. Potvrzuje.
19. **Nastoupil – potvrzení s checkboxem** – `…/2026-11/scaled-1680-/SqIimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/SqIimage.png
    Stejné + checkbox nevratnosti + disabled `Označit`. Potvrzuje variantu s checkboxem.
20. **Nastoupil – hotovo** – `…/2026-11/scaled-1680-/mh1image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/mh1image.png
    Fajfka, `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"`, Lenka Malá, `Ok`. Potvrzuje.
21. **Nenastoupil – potvrzení** – `…/2026-11/scaled-1680-/5zIimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/5zIimage.png
    `Uchazeč nenastoupil / Nebyl přijat`, otázka, Lenka Malá, radio `Vybrali jsme jiného kandidáta` / `Kandidát nabídku nepřijal`, checkbox nevratnosti, `Zrušit` / disabled `Označit`. Potvrzuje.
22. **Nenastoupil – potvrzení varianta** – `…/2026-11/scaled-1680-/MaVimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/MaVimage.png
    Otázka `…označit jako "Uchazeč nenastoupil" ?` (bez „/ Nebyl přijat“), bez checkboxu, aktivní `Označit`, stejné radio důvody. Potvrzuje variantu bez checkboxu.
23. **Nenastoupil – hotovo** – `…/2026-11/scaled-1680-/QJJimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/QJJimage.png
    Fajfka, `Tento uchazeč byl označen jako "Uchazeč nenastoupil / Nebyl přijat"`, Lenka Malá, `Ok`. Potvrzuje.
24. **Odpovědi na jiné nabídky** – `…/2026-11/scaled-1680-/NN2image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/NN2image.png
    Modál se třemi nabídkami a daty 25.11.2018 07:40. Potvrzuje.

## Rozpory a otevřené otázky
- Popisky obrázků v dossieru jsou u několika záměněné:
  - obr. 5 „Předvybraný – hotovo“ (`S0Jimage.png`) je ve skutečnosti `Vybrat uchazeče` / přesun do `Vybraní`;
  - obr. 7 „Užší výběr – potvrzení s checkboxem“ (`9oRimage.png`) je ve skutečnosti `Zamítnout uchazeče` (radio 24h/ihned, bez checkboxu);
  - checkbox varianta Užší výběru (`9v9image.png`) je až na stránce Podklady/Odpovědi, ne v této sadě.
- Text tvrdí, že „Užší výběr“ potvrzení má povinné zaškrtnutí „Uvědomuji si, že tuto akce je nevratná!“ – na obr. 8 (`kpVimage.png`) checkbox není; existuje ale varianta s checkboxem na Podkladech (`9v9image.png`) s textem `Uvědomuji si, že tato akce je nevratná` (jiné znění než v textu: „tuto akce“ vs „tato akce“).
- Text tvrdí, že „Přesun do Předvybraný … hlášení … s tlačítky Zavřít a Přejít na výpis“; v této sadě je done Předvybraný jen se `Zpět na výpis` / `Další uchazeč` (`HB9image.png`), varianta `Zavřít`/`Přejít na výpis` je na Podkladech (`3BRimage.png`).
- Text popisuje „Přehled zpracování: aktuální stav (zvýrazněný)“ – na screenshotech nejsou stavy zvýrazněné, pouze seznam dostupných akcí podle aktuálního stavu.
- Některé potvrzovací modály mají checkbox nevratnosti a disabled tlačítko, jiné (varianty) bez checkboxu a tlačítko aktivní – není popsáno, na čem závisí (pravděpodobně oprávnění/role nebo starší vs. novější návrh).
- Text u Zamítnutí uvádí tlačítka `Zpět na výpis` a `Nemáte další uchazeče` (neaktivní, pokud už žádný další není) – screenshot `EaIimage.png` to potvrzuje; další varianty jsou `Zavřít`/`Přejít na výpis` a `Zpět na výpis`/`Další uchazeč`.
- Překlepy v UI: `Tento chazeč` (HB9), `nejsplíše` (kpV/28e), `Uvědomuji si, že tato akce je nevratná` vs text „tuto akce“.

## Poznámka pro krokovou vizualizaci
- Uzel `Detail odpovědi → Zpracovat → Modál Zpracování uchazeče` s větvemi podle stavu:
  - `Neposouzený → [Předvybrat | Užší výběr | Zamítnout]`
  - `Předvybraný → [Užší výběr | Zamítnout]`
  - `Užší výběr → [Vybrat | Zamítnout]`
- Pro každou volbu: `Potvrzovací modál (otázka + jméno + případně checkbox nevratnosti / radio 24h vs ihned / radio důvod nenastoupení) → Zpět (návrat) | Přesunout/Označit (disabled bez checkboxu)`.
- `→ Done modál (fajfka, „Tento uchazeč byl přesunut do sekce …“, jméno, případně růžová info) → [Zpět na výpis | Zavřít | Přejít na výpis | Další uchazeč | Nemáte další uchazeče (disabled) | Ok]`.
- `Vybraný → [Nastoupil / Byl přijat → potvrzení → Označit → done Ok] | [Nenastoupil / Nebyl přijat → potvrzení s důvodem → Označit → done Ok]`.
- `Done → Další uchazeč → Detail dalšího uchazeče`; `Done → Přejít na výpis / Zpět na výpis → Výpis odpovědí`.

## Tooling potřeba v Atrium
- Stavový automat odpovědi s definovanými přechody a terminálními stavy (včetně podstavů Vybraní: nastoupil / nenastoupil).
- Generické modální komponenty: výběr akce (seznam s ikonami a popisem), potvrzení (checkbox nevratnosti s vazbou na disabled CTA, radio volby, info box), done (fajfka + konfigurovatelná tlačítka podle kontextu: modal vs. stránka, existence dalšího uchazeče).
- Pravidla informování e-mailem (ihned / +24h) a důvodu nenastoupení.
- Evidence rozdílu sady tlačítek mezi full modálním oknem a stránkou detailu.
