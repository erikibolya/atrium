# Výpis

- **ID:** `business/odpovedi-8NE/vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/vypis
- **Důvěryhodnost:** střední (10 screenshotů věrně dokumentuje výpis i filtry; text je stručný, popisky obrázků 1 a 2 jsou prohozené a několik textů neodpovídá screenshotům – viz Rozpory)

## Shrnutí
Výpis odpovědí (uchazečů) na inzerované nabídky v Business sekci `Odpovědi`. Odpovědi jsou rozdělené do pěti kategorií podle stavu zpracování (Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí), dají se filtrovat podle nabídky / kontaktní osoby / firmy / inzertního profilu a zobrazují se jako karty uchazečů s datem odpovědi, pozicí, místem, firmou, kontaktní osobou a počtem příloh. Odtud se kliknutím na odpověď otevírá detail odpovědi (full modální okno / stránka).

## Aktéři a oprávnění
- Přihlášený uživatel Business (hlavička `ActiJobs Business`, chip `frantisek.navak`), který spravuje odpovědi na nabídky své firmy/účtu.
- Vidí odpovědi podle svých práv; pokud účet nemá právo vidět odpovědi všech uživatelů, jsou některé filtry disabled (viz stránka Modální okno filtrů) a detail odpovědi může skončit hláškou o nedostatečném oprávnění (viz Detail - Stránka).
- Přihlášený uživatel vidí v seznamu i odpovědi jiných kontaktních osob (u filtru Firma je řádek kontaktní osoby potlačen, jinde zobrazen).

## Obrazovky a stavy
Společná kostra (obr. 1–7):
- Hlavička: logo `ActiJobs` + červený podtitul `Business`, vpravo chip `frantisek.navak` s ikonou osoby a hamburger menu.
- Breadcrumb: `ActiJobs - Odpovědi`.
- Světle šedý pás `Filtry`: ovládací prvek filtru (select / vybraná hodnota s X / odkaz `Náhled nabídky` s lupou), pod ním checkbox `Zobrazit pouze odpovědi aktivních inzercí` (u filtru Nabídka místo toho `Zobrazit pouze mnou vystavené nabídky (termíny)`).
- Nad záložkami vlevo text `48 Uchazečů` (počet odpovědí v aktuálním výběru).
- Bílá karta se záložkami kategorií (každá s ikonou a počtem v závorce, aktivní záložka má teal rámeček): `Neposouzení`, `Předvybraní`, `Užší výběr`, `Vybraní`, `Zamítnutí`.
- Seznam odpovědí (karty oddělené linkou): jméno uchazeče teal tučně (u Luboše Zajíčka navíc ikona oka = pravděpodobně otevřeno/přečteno), řádky s ikonami: kalendář (datum a čas odpovědi, v některých screenshotech oříznuté `25.11.2018 08:2`, jinde `25.11.2018 08:25`), dokument (název pozice + odrážka s místem výkonu), budova (firma – Pizza Hut / KFC / Starbucks), osoba (kontaktní osoba – Karolína Nováková / František Rajnoch / Karolína Loukotová); vpravo dole šedý zaoblený badge `2 přílohy` / `1 příloha`; u aktivní inzerce zelený text `(Aktivní inzerce)` za datem.
- Paginace dole: `< 1 2 3 4 5 >` (aktivní stránka teal rámeček).
- Patička: `Stan se naším fanouškem` (Facebook), odkazy `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, `Copyright © 2015 ActiUnit s.r.o.`, logo ActiUnit.

Stavy:
1. **Default / prázdný stav** (obr. 1 `business-084-clean.png`; shodně `xZevypis-default.png` na Podkladech): filtr `- Vyberte nabídku nebo kontaktní osobu -`, checkbox nezaškrtnutý, `48 Uchazečů`, všechny záložky s `(0)`, uprostřed bílé karty šedý text `Zatím zde nemáte žádné odpovědi`.
2. **Naplněný výpis** (obr. 2 `business-085-clean.png`, v Podkladech `FWNvypis-prazdne-filtry.png` „Výpis + Prázdné filtry“): filtr prázdný, `48 Uchazečů`, počty `Neposouzení (4)`, `Předvybraní (48)`, `Užší výběr (48)`, `Vybraní (48)`, `Zamítnutí (48)`. Karty: František Dočkal – 25.11.2018 08:2 – Řidič sk. B pro rozvoz úklidových a hygienických prostředků (Kocourkova 456/16, Jihlava) – Pizza Hut – Karolína Nováková – 2 přílohy; Veronika Omáčková – Obsluha rychlého občerstvení – KFC – Karolína Nováková – 2 přílohy; Luboš Zajíček (oko) – Řidič sk. B pro rozvoz úklidových a hygienických prostředků (Praha, Brno, Ostrava ...) – Starbucks – Karolína Nováková (bez badge příloh); Lukáš Kolář – Barista (Václavské náměstí 326/41, Praha) – Starbucks – Karolína Nováková – 2 přílohy. Paginace 1–5.
3. **Záložka Vybraní** (obr. 3 `business-086-clean.png`, v Podkladech `nWevypis-vybrani.png`): záložka `Vybraní (48)` aktivní. Pod záložkami nový řádek s legendou/akcemi: zelená fajfka `Uchazeč nastoupil / Byl přijat` a červené X `Uchazeč nenastoupil / Nebyl přijat`. Karty mají vpravo dole akční tlačítka: růžové X (zamítnout) u Františka Dočkala (`Pizzař`, 2 přílohy), zelená fajfka + růžové X u Veroniky (`Obsluha rychlého občerstvení (Aktivní inzerce)`, KFC, 2 přílohy), u Luboše jen teal fajfka (bez příloh), u Lukáše fajfka + X (`Barista`, 2 přílohy). U Veroniky je v tomto screenshotu zelený text `(Aktivní inzerce)`.
4. **Filtr Nabídka** (obr. 4 `ax7nabidka.png`): sekce `Nabídka`; vybraná karta nabídky `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava` + malý řádek s budovou `Pizza Hut`, vpravo tlačítko X (vymazat); pod tím `Termín inzerce` s selectem `- Vyberte termín -` a checkbox `Zobrazit pouze mnou vystavené nabídky (termíny)`. Výpis je zjednodušený (jen jméno, datum `25.11.2018 - 08:25`, osoba, přílohy, případně `(Aktivní inzerce)`), bez řádků pozice/firmy/místa; příklady: František Dočkal (2 přílohy), Veronika Omáčková (Aktivní inzerce), Luboš Zajíček (1 příloha, František Rajnoch), Veronika Omáčková (Karolína Loukotová). Titulek okna prohlížeče `Nabídka`.
5. **Filtr Kontaktní osoba** (obr. 5 `business-087-clean.png`, `gsmkontaktni-osoba.png`): sekce `Kontaktní osoba`, vpravo odkaz s lupou `Náhled nabídky`; vybraný řádek `František Novák / +420 731 250 269, novak@superforma.cz` + X; checkbox `Zobrazit pouze odpovědi aktivních inzercí`. Výpis bez řádku kontaktní osoby (František Dočkal – Pizza Hut – 2 přílohy; Veronika – KFC – Aktivní inzerce – 2 přílohy; Luboš s okem – Starbucks; Lukáš – Starbucks – 2 přílohy).
6. **Filtr Firma** (obr. 6 `business-088-clean.png`, `r7mfirmy.png`): sekce `Firma`, vpravo `Náhled nabídky`; vybraný řádek `Amrest a.s. / IČO 26476215` + X; výpis zobrazuje místo firmy řádek s pinem (např. `Ústecký kraj, Německo, Polsko`, `Kocourkova 456/16, Jihlava`, `Z domova/Online`) a pozice jsou jiné (Řidič sk. B…, Asistentka ředitele, Frontend developer, Řidič kamionu, Frontend developer) – jde o jiný demo dataset; u některých řádků je `(Aktivní inzerce)` a `1 příloha`.
7. **Filtr Inzertní profil** (obr. 7 `business-089-clean.png`, `UwCinzertni-profil.png`): sekce `Inzertní profil`, vpravo `Náhled nabídky`; vybraný řádek `KFC / Amrest a.s.` + X; výpis bez řádku firmy, jen pozice + místo + kontaktní osoba + přílohy (stejný dataset jako default; KFC je u Veroniky uvedeno v defaultu, u ostatních je zobrazena pozice/místo).
8. **Typy nabídek ve výpisu** (obr. 8–10): obr. 8 `8rzimage.png` – karta `Nabídka` + `Náhled nabídky`, vybraná nabídka `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava` s X (pravidelné pracoviště); obr. 9 `DNhimage.png` – `Řidič skupiny C / Praha, Středočeský kraj` (práce s cestováním); obr. 10 `eiXimage.png` – `Programátor / Z domova / Online` (práce z domova).

## Uživatelský průběh (kroky)
1. Přihlášený Business uživatel otevře `ActiJobs - Odpovědi` → systém zobrazí výpis odpovědí; výchozí stav může být prázdný (`Zatím zde nemáte žádné odpovědi`) nebo naplněný se seznamem uchazečů.
2. Přepnutí záložky kategorie (`Neposouzení` / `Předvybraní` / `Užší výběr` / `Vybraní` / `Zamítnutí`) → seznam se přefiltruje na odpovědi v daném stavu; u `Vybraní` se zobrazí řádek akcí `Uchazeč nastoupil / Byl přijat` / `Uchazeč nenastoupil / Nebyl přijat` a u karet akční tlačítka.
3. Klik na řádek/uchazeče → otevře se `Detail - Full modální okno` (případně `Detail - Stránka` pro sdílený odkaz).
4. Filtrování:
   - Otevření selectu `- Vyberte nabídku nebo kontaktní osobu -` / modalu `Filtry` → výběr nabídky / kontaktní osoby / inzertního profilu / firmy (viz Modální okno filtrů).
   - Po výběru nabídky → zobrazí se karta nabídky s místem a firmou + `Termín inzerce` select a checkbox `Zobrazit pouze mnou vystavené nabídky (termíny)`; výpis se zúží a zjednoduší.
   - Po výběru kontaktní osoby / firmy / inzertního profilu → zobrazí se `Náhled nabídky` (lupa) a výpis se přefiltruje.
   - Klik na X u vybraného filtru → filtr se zruší a vrátí se výchozí výpis.
   - Zaškrtnutí `Zobrazit pouze odpovědi aktivních inzercí` → skryje odpovědi na neaktivní inzerce.
5. Paginace `1 2 3 4 5` / `< >` → přechod na jinou stránku výpisu.
6. Klik na `Náhled nabídky` → náhled nabídky (public/business náhled).

## Formuláře, pole a tabulky
- Filtr combo: placeholder `- Vyberte nabídku nebo kontaktní osobu -`; vybraná hodnota zobrazí název + podřádek (místo/firma nebo e-mail/telefon nebo IČO) + tlačítko X.
- `Termín inzerce` select: `- Vyberte termín -`; aktivní jen po výběru konkrétní nabídky.
- Checkboxy: `Zobrazit pouze odpovědi aktivních inzercí`; `Zobrazit pouze mnou vystavené nabídky (termíny)` (jen u filtru Nabídka).
- Odkaz `Náhled nabídky` (lupa) vpravo v hlavičce filtru (u Nabídka/Kontaktní osoba/Firma/Inzertní profil; na obr. 4 není vidět).
- Záložky s počty: Neposouzení (ikona otazník), Předvybraní (hvězda outline), Užší výběr (hvězda), Vybraní (plná hvězda), Zamítnutí (čtverec s mínusem).
- Karta odpovědi – řádky: jméno (teal, případně ikona oka), datum/čas, pozice (+ místo odrážkou), firma (budova), kontaktní osoba (osoba), badge příloh (`X příloh`/`X příloha`), případně `(Aktivní inzerce)`; ve Vybraní akční tlačítka (fajfka = nastoupil, X = nenastoupil).
- Paginace: čísla stránek, aktivní teal rámeček, šipky `<` `>` (neaktivní šedé).

## Pravidla a validace
- Odpověď patří vždy do právě jedné z kategorií podle stavu zpracování; počty v záložkách odpovídají počtu odpovědí v kategorii (ve screenshotu ukázková čísla 4/48/48/48/48, celkem `48 Uchazečů`).
- Výchozí stav filtru = všechny odpovědi; prázdný výsledek → `Zatím zde nemáte žádné odpovědi`.
- Checkbox `Zobrazit pouze odpovědi aktivních inzercí` omezuje výpis na aktivní inzerce; u filtru Nabídka existuje varianta `Zobrazit pouze mnou vystavené nabídky (termíny)` (filtruje podle historie inzerce, ne aktuálního stavu).
- Filtr `Termín inzerce` lze vybrat jen u konkrétní nabídky.
- Některé filtry mohou být disabled, pokud účet nemá oprávnění vidět odpovědi všech uživatelů.
- Akce u karty ve stavu Vybraní: fajfka = `Uchazeč nastoupil / Byl přijat`, X = `Uchazeč nenastoupil / Nebyl přijat`.

## Navigace a vazby
- `Modální okno filtrů` (výběr hodnot filtru).
- `Zpracování uchazeče` (modální okna po otevření detailu).
- Detail odpovědi: `Detail - Full modální okno`, `Detail - Stránka`.
- `Náhled nabídky` (lupa).
- Hlavička: logo ActiJobs Business, chip uživatele, menu; patička odkazy.

## Data a entity
- Odpověď (uchazeč): jméno, datum a čas odpovědi, pozice (název nabídky), místo výkonu práce / typ práce (pravidelné pracoviště, cestování, z domova/online), firma, kontaktní osoba, počet příloh, příznak `(Aktivní inzerce)`, příznak přečtení (ikona oka), stav (Neposouzení / Předvybraní / Užší výběr / Vybraní / Zamítnutí), podstav u Vybraných (nastoupil / nenastoupil).
- Filtr: nabídka, termín inzerce, kontaktní osoba, firma, inzertní profil, pouze aktivní inzerce, pouze mnou vystavené nabídky.
- Paginace (stránka, počet na stránku, celkový počet uchazečů).

## Obrázky (co na nich skutečně je)
1. **Výpis odpovědí – default** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-084-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-084-clean.png
   Prázdný výpis: `48 Uchazečů`, záložky všechny `(0)`, uprostřed `Zatím zde nemáte žádné odpovědi`. Dossier ho označuje jako „default“, ale jde o prázdný stav.
2. **Výpis odpovědí – prázdný** – `…/2026-11/business-085-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-085-clean.png
   Naplněný výpis: `48 Uchazečů`, `Neposouzení (4)`, `Předvybraní (48)`, `Užší výběr (48)`, `Vybraní (48)`, `Zamítnutí (48)`; karty František Dočkal, Veronika Omáčková, Luboš Zajíček (oko), Lukáš Kolář; paginace 1–5. Dossier ho označuje jako „prázdný“, ale jde o naplněný výpis – popisky jsou prohozené.
3. **Výpis – rozbalené filtry** – `…/2026-11/business-086-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-086-clean.png
   Ve skutečnosti jde o záložku `Vybraní (48)`: pod záložkami řádek `Uchazeč nastoupil / Byl přijat` (zelená fajfka) a `Uchazeč nenastoupil / Nebyl přijat` (červené X); u karet akce fajfka/X, u Veroniky `(Aktivní inzerce)`. Rozchází se s popiskem „rozbalené filtry“ (žádné rozbalené filtry na obrázku nejsou).
4. **Filtr Nabídka** – `…/2026-11/scaled-1680-/ax7nabidka.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ax7nabidka.png
   Vybraná nabídka `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava` + `Pizza Hut`, select `Termín inzerce` (`- Vyberte termín -`), checkbox `Zobrazit pouze mnou vystavené nabídky (termíny)`, zjednodušený výpis s daty `25.11.2018 - 08:25` a přílohami. Potvrzuje filtr nabídky a termínu.
5. **Filtr Kontaktní osoba** – `…/2026-11/business-087-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-087-clean.png
   `Kontaktní osoba`, `František Novák / +420 731 250 269, novak@superforma.cz`, odkaz `Náhled nabídky`, výpis bez řádku kontaktní osoby. Potvrzuje text.
6. **Filtr Firma** – `…/2026-11/business-088-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-088-clean.png
   `Firma`, `Amrest a.s. / IČO 26476215`, `Náhled nabídky`; výpis s pinem místa (`Ústecký kraj, Německo, Polsko`, `Z domova/Online`, `Kocourkova 456/16, Jihlava`). Potvrzuje filtr firmy; řádky ukazují místo místo firmy.
7. **Filtr Inzertní profil** – `…/2026-11/business-089-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-089-clean.png
   `Inzertní profil`, `KFC / Amrest a.s.`, `Náhled nabídky`, výpis bez řádku firmy (pozice, místo, kontaktní osoba, přílohy). Potvrzuje filtr inzertního profilu.
8. **Typ nabídky – pravidelné pracoviště** – `…/2026-11/scaled-1680-/8rzimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/8rzimage.png
   Karta `Nabídka` + `Náhled nabídky`, hodnota `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava`. Potvrzuje pravidelnou lokalitu.
9. **Typ nabídky – cestování** – `…/2026-11/scaled-1680-/DNhimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/DNhimage.png
   Hodnota `Řidič skupiny C / Praha, Středočeský kraj`. Text uvádí příklad „Praha, 10 (okresy)“ – rozchází se s aktuálním screenshotem.
10. **Typ nabídky – z domova** – `…/2026-11/scaled-1680-/eiXimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/eiXimage.png
    Hodnota `Programátor / Z domova / Online`. Potvrzuje typ práce z domova.

## Rozpory a otevřené otázky
- Dossier popisky obrázků 1 a 2 jsou prohozené: `business-084-clean.png` je prázdný stav, `business-085-clean.png` je naplněný výpis.
- Text uvádí prázdný stav hlášením „Zatím zde nejsou žádné odpovědi“; screenshot má `Zatím zde nemáte žádné odpovědi`.
- Obr. 3 je označen „Výpis – rozbalené filtry“, ale zobrazuje záložku `Vybraní` s akcemi nastoupil/nenastoupil, žádné rozbalené filtry.
- Text u filtru Nabídka: „seznam nabídek; u nabídky lze zvolit termín inzerce (‚Zvolte termín nahoře‘)“ – screenshot má `- Vyberte termín -` a titulek `Termín inzerce`, ne „Zvolte termín nahoře“.
- Text u filtru Kontaktní osoba/Firma/Inzertní profil popisuje jen seznam hodnot, ale screenshoty zachycují i varianty po výběru filtru s odkazem `Náhled nabídky` a bez některých řádků v kartách.
- Text u typu „Práce s cestováním“ uvádí „Praha, 10 (okresy)“, screenshot má `Praha, Středočeský kraj`.
- Datum v naplněném výpisu je oříznuté (`25.11.2018 08:2`) – může být jen chyba screenshotu/šířky sloupce.
- Počty v záložkách jsou v ukázce nerealistické (48 u všech kategorií kromě 4) – demo data.

## Poznámka pro krokovou vizualizaci
- `Business → Odpovědi (výpis)`.
- Uzly: `Výpis – prázdný stav (0)`; `Výpis – naplněný (záložky s počty)`; `Záložka Neposouzení / Předvybraní / Užší výběr / Vybraní / Zamítnutí`; `Panel Filtry` (select nabídka/kontaktní osoba → modál Filtry); `Filtrovaný výpis – Nabídka (+ Termín inzerce)` / `Kontaktní osoba` / `Firma` / `Inzertní profil`; `Checkbox pouze aktivní inzerce`; `Paginace`.
- Hrany: `Výpis → přepnutí záložky → výpis kategorie`; `Výpis → klik na uchazeče → Detail odpovědi (Full modální okno)`; `Výpis → Filtry → výběr hodnoty → filtrovaný výpis`; `Filtrovaný výpis → X → výchozí výpis`; `Vybraní → akce fajfka/X → modály Nastoupil/Nenastoupil`; `Výpis → Náhled nabídky`.

## Tooling potřeba v Atrium
- Katalog stavů odpovědi (5 kategorií + podstavy Vybraní: nastoupil/nenastoupil) a počítadla v záložkách.
- Karty odpovědí s ikonovou mřížkou (datum, pozice+místo, firma, kontaktní osoba, přílohy, aktivní inzerce, oko) a kontextovými akcemi podle stavu.
- Filtrační lišta (select s vybranou hodnotou + X, checkboxy, odkaz Náhled nabídky, podmíněný Termín inzerce) a modál Filtry.
- Paginace a empty state.
- Vazba na detail odpovědi (modal i stránka) a modály zpracování.
