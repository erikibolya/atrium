# Odpovědi (Podklady)

- **ID:** `business/podklady/odpovedi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/podklady/page/odpovedi
- **Důvěryhodnost:** střední (45 screenshotů je převážně duplicitní sada k knize Odpovědi – obsahují ale několik unikátních variant, které v knize Odpovědi chybí; text stránky tvoří jen názvy sekcí a jedna poznámka o rozdílu tlačítek)

## Shrnutí
Podkladová stránka (kniha Podklady), která shromažďuje screenshoty celého flow `Odpovědi` – výpis odpovědí (default/prázdný/vybraní), typy nabídek ve výpisu, filtry a termíny inzerce, potvrzení a výsledkové stavy `Uchazeč nastoupil / byl přijat` a `Uchazeč nenastoupil / nebyl přijat` a všechna okna zpracování uchazeče. Většina obrázků se opakuje v knize Odpovědi, ale tato stránka přidává chybějící varianty (checkbox u Užšího výběru, výsledkové modály se `Nemáte další uchazeče` / `Zavřít` / `Přejít na výpis`) a poznámku, že na konci zpracování na stránce Detail jsou jiná tlačítka než v posledním okně Full modálního detailu.

## Aktéři a oprávnění
- Přihlášený Business uživatel (`ActiJobs Business`, chip `frantisek.navak`) – stejné jako v knize Odpovědi.
- Na této stránce nejde o uživatelskou obrazovku, ale o sadu podkladů/screenshotů pro vývoj a testování; oprávnění se řídí pravidly flow Odpovědi (viz kniha Odpovědi).

## Obrazovky a stavy
Text stránky (struktura):
- `Výpis`
- `Typy nabídek ve výpisu`: `Pravidelné pracoviště`, `Práce s cestováním`, `Z domova`
- `Okna ve výpisu`: `Filtry`, `Termíny`
- `Uchazeč nastoupil/byl přijat`
- `Uchazeč nenastoupil/nebyl přijat`
- `Okna detailu`: `Zpracování uchazeče`
- Poznámka: `Pokud klikneme na tlačítko zpracování na Stránce detail ( vyskočínám na konci procesů zpracování v posledním okně jsou jiné tlačítka než u detailu ve Full modalním okně`

Stavy/okna na screenshotech (rozdělení):
1. **Výpis odpovědí** – `Výpis - Default` (prázdný stav: `48 Uchazečů`, záložky `(0)`, text `Zatím zde nemáte žádné odpovědi`), `Výpis + Prázdné filtry` (naplněný výpis: `Neposouzení (4)`, ostatní `(48)`, karty František Dočkal, Veronika Omáčková, Luboš Zajíček (oko), Lukáš Kolář, paginace 1–5), `Výpis - Vybraní` (záložka Vybraní, řádek `Uchazeč nastoupil / Byl přijat` + `Uchazeč nenastoupil / Nebyl přijat`, akce fajfka/X u karet).
2. **Typy nabídek ve výpisu** – `Pravidelné pracoviště` (`Provozní v hotelové restauraci / Ferencova 156/48, Jihlava`), `Práce s cestováním` (`Řidič skupiny C / Praha, Středočeský kraj`), `Z domova` (`Programátor / Z domova / Online`).
3. **Okna ve výpisu – Filtry** – `Nabídka` (8× Provozní v hotelové restauraci), `Kontaktní osoba` (8× František Novák / +420 731 250 269, novak@superforma.cz), `Inzertní profil` (Pizza Hut / Amrest s.r.o., KFC / Americké restaurace a.s., Burger King / Amrest s.r.o.), `Firma` (Amrest a.s. / IČO 26476215, Americké restaurace a.s. / IČO 854732615), varianta s disabled záložkou `Kontaktní osoba`, `Termín inzerce` (3 termíny s tečkou, firma Amrest s.r.o., František Hlavatý).
4. **Okna ve výpisu – Filtry vybrané** – `Nabídka` (Provozní v hotelové restauraci, Pizza Hut, Termín inzerce, checkbox `Zobrazit pouze mnou vystavené nabídky (termíny)`), `Kontaktní osoba`, `Firmy` (Amrest a.s.), `Inzertní profil` (KFC).
5. **Uchazeč nastoupil / Byl přijat** – potvrzení bez checkboxu (`hylimage.png`: `Zrušit` / aktivní `Označit`), potvrzení s checkboxem nevratnosti (`SqIimage.png`: `Označit` disabled), done (`mh1image.png`: `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"` + `Ok`).
6. **Uchazeč nenastoupil / Nebyl přijat** – potvrzení s checkboxem a radiovolbou důvodu (`5zIimage.png`), varianta bez checkboxu s textem „Uchazeč nenastoupil“ (`MaVimage.png`), done (`QJJimage.png`: `…označen jako "Uchazeč nenastoupil / Nebyl přijat"` + `Ok`).
7. **Okna detailu – Zpracování uchazeče** – výběrové modály (`kfVimage.png` tři možnosti Předvybrat/Užší výběr/Zamítnout; `28eimage.png` dvě možnosti Užší výběr/Zamítnout; `djIimage.png` Vybrat/Zamítnout), potvrzení a done pro Předvybranný, Užší výběr, Vybraní a Zamítnutí (včetně unikátních variant s checkboxem u Užšího výběru a se `Nemáte další uchazeče`), `Odpovědi na jiné nabídky`.
8. **Unikátní varianty jen na Podkladech**:
   - `9v9image.png` – potvrzení `Užší výběr` **s checkboxem** `Uvědomuji si, že tato akce je nevratná` + varovný trojúhelník a disabled `Přesunout` (v knize Odpovědi chybí; text knihy Odpovědi checkbox u Užšího výběru zmiňuje).
   - `1Sqimage.png` – Předvybraný done se `Zpět na výpis` / `Nemáte další uchazeče` (disabled).
   - `25fimage.png` – Užší výběr done se `Zpět na výpis` / `Nemáte další uchazeče` (disabled).
   - `Mvwimage.png` – Vybraní done se `Zpět na výpis` / `Nemáte další uchazeče` (disabled).
   - `3BRimage.png` – Předvybraný done se `Zavřít` / `Přejít na výpis`.
   - `S0Jimage.png` – Vybraní done se `Zpět na výpis` / `Přejít na výpis` (nadpis `Vybrat uchazeče`).

## Uživatelský průběh (kroky)
1. `Výpis odpovědí` – výchozí/prázdný stav nebo naplněný výpis; přepínání záložek včetně `Vybraní` s akcemi nastoupil/nenastoupil.
2. `Filtr` – otevření modalu `Filtry` → záložky Nabídka / Kontaktní osoba / Inzertní profil / Firma → vyhledávání a výběr hodnoty; u Nabídky navíc `Termín inzerce`; disabled záložka při chybějícím oprávnění.
3. `Detail odpovědi → Zpracovat → Modál Zpracování uchazeče` → výběr cílové sekce podle aktuálního stavu (Neposouzený: Předvybrat/Užší výběr/Zamítnout; Předvybraný: Užší výběr/Zamítnout; Užší výběr: Vybrat/Zamítnout).
4. Potvrzovací modál (s checkboxem nevratnosti nebo bez; u Zamítnutí radio `Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`; u Nenastoupil radio důvodu) → `Zpět` / `Přesunout`|`Označit`.
5. Done modál s fajfkou a výsledkem → tlačítka podle varianty:
   - `Zpět na výpis` / `Další uchazeč`,
   - `Zpět na výpis` / `Nemáte další uchazeče` (disabled),
   - `Zavřít` / `Přejít na výpis`,
   - `Zpět na výpis` / `Přejít na výpis`,
   - u Nastoupil/Nenastoupil jen `Ok`.
6. Návrat na výpis / další uchazeč / detail.
7. Poznámka: při zpracování na stránce Detail (ne ve Full modálním okně) mají poslední (done) modály jiná tlačítka.

## Formuláře, pole a tabulky
- Filtry: select/placeholder `- Vyberte nabídku nebo kontaktní osobu -`, checkbox `Zobrazit pouze odpovědi aktivních inzercí`, `Zobrazit pouze mnou vystavené nabídky (termíny)`, karta vybrané nabídky/osoby/firmy/profilu s X, `Termín inzerce`.
- Modál `Filtry`: záložky `Nabídka`, `Kontaktní osoba`, `Inzertní profil`, `Firma`, vyhledávací pole `Název nabídky`, seznam hodnot.
- Modály zpracování: seznam akcí s ikonami, potvrzovací otázka + jméno `Lenka Malá`, checkbox `Uvědomuji si, že tato akce je nevratná`, radio informování (`Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`), radio důvodu (`Vybrali jsme jiného kandidáta` / `Kandidát nabídku nepřijal`), tlačítka `Zrušit`, `Zpět`, `Přesunout`, `Označit`, `Ok`, `Zavřít`, `Přejít na výpis`, `Zpět na výpis`, `Další uchazeč`, `Nemáte další uchazeče`.

## Pravidla a validace
- Stejná pravidla jako v knize Odpovědi: přechody mezi sekcemi jsou nevratné (checkbox nevratnosti, disabled potvrzovací tlačítko do zaškrtnutí), informování e-mailem volitelné (ihned / +24 h), po akci nabídnout výpis nebo dalšího uchazeče; `Nemáte další uchazeče` je disabled varianta `Další uchazeč`.
- Unikátní zjištění: checkbox nevratnosti existuje i pro `Užší výběr` (varianta `9v9image.png`), ne jen pro Vybraní, Zamítnutí, Nastoupil a Nenastoupil; zároveň existují varianty bez checkboxu (pravděpodobně podmíněné oprávněním/role).
- Na konci procesu na stránce Detail jsou jiná tlačítka než ve Full modálním okně (explicitní poznámka v textu stránky).

## Navigace a vazby
- Všechny odkazy směřují do flow knihy `Odpovědi`: `Výpis`, `Modální okno filtrů`, `Detail - Full modální okno`, `Detail - Stránka`, `Modální okna zpracování uchazeče`.
- Z modálů: `Přejít na výpis` / `Zpět na výpis` → `Výpis`; `Další uchazeč` → detail dalšího uchazeče; `Ok`/`Zavřít` → zavření modalu.

## Data a entity
- Výpis/filtry: uchazeč (jméno, datum, pozice, místo, firma, kontaktní osoba, přílohy, aktivní inzerce, oko), nabídka, termín inzerce, kontaktní osoba (telefon, e-mail), firma (IČO), inzertní profil, stavy kategorií.
- Zpracování: uchazeč `Lenka Malá`, cílová sekce (Předvybraní, Užší výběr, Vybraní, Zamítnutí), podstavy (Nastoupil / Byl přijat, Nenastoupil / Nebyl přijat), důvod nenastoupení, režim informování e-mailem, další uchazeč (existuje/neexistuje).

## Obrázky (co na nich skutečně je)
Všechny lokální soubory jsou v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/<soubor>`. Contact sheet této stránky je nečitelný, všechny obrázky byly ověřeny jednotlivě.
1. **Výpis - Default.png** – `xZevypis-default.png` – prázdný výpis (`48 Uchazečů`, záložky `(0)`, `Zatím zde nemáte žádné odpovědi`). Potvrzuje prázdný stav.
2. **Výpis + Prázdné filtry.png** – `FWNvypis-prazdne-filtry.png` – naplněný výpis s počty 4/48/48/48/48, karty a paginace 1–5. Potvrzuje naplněný výpis (název „Prázdné filtry“ = prázdný filtr, ne prázdný výsledek).
3. **Výpis - Vybraní.png** – `nWevypis-vybrani.png` – záložka Vybraní, řádek nastoupil/nenastoupil, akce u karet. Potvrzuje.
4. **Nabídka.png** – `ax7nabidka.png` – filtr Nabídka: `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava`, Pizza Hut, Termín inzerce, checkbox, zjednodušený výpis. Potvrzuje.
5. **Kontaktní osoba.png** – `gsmkontaktni-osoba.png` – filtr Kontaktní osoba: František Novák, telefon, e-mail, `Náhled nabídky`. Potvrzuje.
6. **Firmy.png** – `r7mfirmy.png` – filtr Firma: Amrest a.s. / IČO 26476215, výpis s piny míst. Potvrzuje.
7. **Inzertní profil.png** – `UwCinzertni-profil.png` – filtr Inzertní profil: KFC / Amrest a.s. Potvrzuje.
8. **image.png** – `8rzimage.png` – typ nabídky pravidelné pracoviště: `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava`. Potvrzuje.
9. **image.png** – `DNhimage.png` – typ nabídky s cestováním: `Řidič skupiny C / Praha, Středočeský kraj`. Potvrzuje (text knihy Výpis uvádí jiný příklad).
10. **image.png** – `eiXimage.png` – typ nabídky z domova: `Programátor / Z domova / Online`. Potvrzuje.
11. **image.png** – `QzRimage.png` – Filtry – Nabídka (8× Provozní v hotelové restauraci). Potvrzuje.
12. **image.png** – `1KHimage.png` – Filtry – Kontaktní osoba (8× František Novák). Potvrzuje.
13. **image.png** – `wh6image.png` – Filtry – Inzertní profil (Pizza Hut / Amrest s.r.o., KFC / Americké restaurace a.s., Burger King / Amrest s.r.o.). Potvrzuje.
14. **image.png** – `DtUimage.png` – Filtry – Firma (Amrest a.s., Americké restaurace a.s.). Potvrzuje.
15. **image.png** – `iWRimage.png` – Filtry – varianta s disabled `Kontaktní osoba`. Potvrzuje disabled filtry.
16. **image.png** – `eQYimage.png` – Termín inzerce (3 termíny, Amrest s.r.o., František Hlavatý). Potvrzuje.
17. **image.png** – `SqIimage.png` – potvrzení `Uchazeč nastoupil / Byl přijat` s checkboxem nevratnosti, disabled `Označit`. Potvrzuje.
18. **image.png** – `hylimage.png` – potvrzení `Uchazeč nastoupil / Byl přijat` bez checkboxu, aktivní `Označit`. Potvrzuje variantu bez checkboxu.
19. **image.png** – `mh1image.png` – done `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"` + `Ok`. Potvrzuje.
20. **image.png** – `5zIimage.png` – potvrzení `Uchazeč nenastoupil / Nebyl přijat` s radiovolbou důvodu a checkboxem, disabled `Označit`. Potvrzuje.
21. **image.png** – `MaVimage.png` – varianta potvrzení `Uchazeč nenastoupil` (bez „/ Nebyl přijat“), bez checkboxu, aktivní `Označit`. Potvrzuje variantu.
22. **image.png** – `QJJimage.png` – done `Tento uchazeč byl označen jako "Uchazeč nenastoupil / Nebyl přijat"` + `Ok`. Potvrzuje.
23. **image.png** – `NN2image.png` – modál `Odpovědi na jiné nabídky` (3 nabídky, 25.11.2018 07:40). Potvrzuje.
24. **image.png** – `kfVimage.png` – Zpracování uchazeče: Předvybrat / Užší výběr / Zamítnout, Zrušit. Potvrzuje.
25. **image.png** – `28eimage.png` – Zpracování uchazeče: Užší výběr / Zamítnout, Zrušit. Potvrzuje.
26. **image.png** – `djIimage.png` – Zpracování uchazeče: Vybrat / Zamítnout, Zrušit. Potvrzuje.
27. **image.png** – `L12image.png` – Předvybraný potvrzení (Lenka Malá, Zpět/Přesunout). Potvrzuje.
28. **image.png** – `HB9image.png` – Předvybraný done: `Tento chazeč byl přesunut do sekce "Předvybraní"`, Zpět na výpis / Další uchazeč. Potvrzuje.
29. **image.png** – `1Sqimage.png` – Předvybraný done: Zpět na výpis / disabled `Nemáte další uchazeče`. Potvrzuje variantu bez dalšího uchazeče.
30. **image.png** – `9v9image.png` – Užší výběr potvrzení s checkboxem `Uvědomuji si, že tato akce je nevratná` + disabled `Přesunout` (unikátní). Potvrzuje checkbox u Užšího výběru.
31. **image.png** – `kpVimage.png` – Užší výběr potvrzení bez checkboxu, aktivní `Přesunout`. Potvrzuje variantu bez checkboxu.
32. **image.png** – `waaimage.png` – Užší výběr done: Zpět na výpis / Další uchazeč. Potvrzuje.
33. **image.png** – `25fimage.png` – Užší výběr done: Zpět na výpis / disabled `Nemáte další uchazeče`. Potvrzuje variantu.
34. **image.png** – `QGFimage.png` – Vybraní potvrzení: info `Kategorie vybraní`, checkbox nevratnosti, disabled `Přesunout`. Potvrzuje.
35. **image.png** – `Kabimage.png` – Vybraní potvrzení bez checkboxu, aktivní `Přesunout`. Potvrzuje.
36. **image.png** – `kTIimage.png` – Vybraní done: Zpět na výpis / Další uchazeč. Potvrzuje.
37. **image.png** – `Mvwimage.png` – Vybraní done: Zpět na výpis / disabled `Nemáte další uchazeče`. Potvrzuje variantu.
38. **image.png** – `ogTimage.png` – Zamítnutí potvrzení: radio 24h/ihned, checkbox nevratnosti, disabled `Přesunout`. Potvrzuje.
39. **image.png** – `9oRimage.png` – Zamítnutí potvrzení bez checkboxu, aktivní `Přesunout`. Potvrzuje variantu.
40. **image.png** – `l56image.png` – Zamítnutí done (informován za 24h): Zpět na výpis / Další uchazeč. Potvrzuje.
41. **image.png** – `EaIimage.png` – Zamítnutí done: Zpět na výpis / disabled `Nemáte další uchazeče`. Potvrzuje.
42. **image.png** – `gF2image.png` – Užší výběr done: Zavřít / Přejít na výpis. Potvrzuje.
43. **image.png** – `S0Jimage.png` – Vybraní done: `Tento uchazeč byl přesunut do sekce "Vybraní"`, Zpět na výpis / Přejít na výpis (nadpis `Vybrat uchazeče`). Potvrzuje (v knize Odpovědi omylem označeno jako Předvybraný).
44. **image.png** – `fiFimage.png` – Zamítnutí done: Zavřít / Přejít na výpis. Potvrzuje.
45. **image.png** – `3BRimage.png` – Předvybraný done: `Tento chazeč byl přesunut do sekce "Předvybraní"`, Zavřít / Přejít na výpis. Potvrzuje (v knize Odpovědi chybí).

## Rozpory a otevřené otázky
- Stránka je duplicitní sbírka screenshotů k knize Odpovědi – většina obrázků se opakuje; unikátní jsou hlavně varianty `9v9`, `1Sq`, `25f`, `Mvw`, `3BR` (checkbox u Užšího výběru, `Nemáte další uchazeče`, `Zavřít`/`Přejít na výpis` u Předvybraného).
- Text poznámky obsahuje překlep `vyskočínám` a je nejasný: „Pokud klikneme na tlačítko zpracování na Stránce detail ( vyskočínám na konci procesů zpracování v posledním okně jsou jiné tlačítka než u detailu ve Full modalním okně“ – chybí popis, která konkrétní tlačítka se liší (podle screenshotů jde o rozdíl mezi `Zpět na výpis`/`Další uchazeč` vs. `Zavřít`/`Přejít na výpis`/`Nemáte další uchazeče`).
- Název obr. 2 „Výpis + Prázdné filtry“ je zavádějící – zobrazuje naplněný výpis s prázdnými filtry.
- Datum v kartách je oříznuté (`25.11.2018 08:2`), v `ax7nabidka` je `08:25`.
- Stejné nekonzistence jako v knize Odpovědi: text vs. screenshoty u empty state (`nejsou` vs `nemáte`), `Praha, 10 (okresy)` vs `Praha, Středočeský kraj`, popisky některých obrázků v knize Odpovědi prohozené.

## Poznámka pro krokovou vizualizaci
- Přehledová mapa flow (všechny uzly): `Výpis (prázdný | naplněný | Vybraní)`; `Filtry (Nabídka / Kontaktní osoba / Inzertní profil / Firma / disabled)`; `Termín inzerce`; `Detail odpovědi`; `Zpracování uchazeče (3 varianty podle stavu)`; `Potvrzení (s checkboxem | bez checkboxu | radio informování | radio důvod)`; `Done modály (5 variant tlačítek: Další uchazeč | Nemáte další uchazeče | Zavřít+Přejít na výpis | Zpět na výpis+Přejít na výpis | Ok)`; `Nastoupil / Byl přijat`; `Nenastoupil / Nebyl přijat`.
- Hrany: `Výpis → Detail → Zpracovat → výběr akce → potvrzení → Done → {Další uchazeč → Detail dalšího | Přejít na výpis → Výpis | Ok → Detail}`.
- Znázornit rozdíl „stránka Detail vs Full modální okno“ v sadě tlačítek done modálů.

## Tooling potřeba v Atrium
- Knihovní přehled všech modálních variant stavového automatu (výběr → potvrzení → done) s možností přepínat podmínky (checkbox ano/ne, další uchazeč ano/ne, modal vs. stránka).
- Katalog screenshotů/scénářů s vazbou na konkrétní obrazovky a stavy (proof sheet), včetně evidence unikátních variant.
- Stejné komponenty jako pro knihu Odpovědi (výpis, filtry, detail, modály zpracování).
