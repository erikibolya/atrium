# Detail inzerenta - Výpis nabídek

- **ID:** `public/nabidky/detail-inzerenta-vypis-nabidek`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta-vypis-nabidek
- **Důvěryhodnost:** střední – text stručně popisuje chování (nový tab, tlačítko Načíst další), ale jediný screenshot je totožný s obrázkem 1 stránky `Detail inzerenta` a tlačítko `Načíst další` na něm není.

## Shrnutí
Stránka dokumentuje konkrétní variantu/výpis nabídek inzerenta: po kliknutí na `Další nabídky inzerenta` v detailu nabídky se v **novém tabu** otevře stránka detailu inzerenta s výpisem nabídek tohoto inzerenta. Obsahuje hlavičku inzerenta, záložky `Nabídky` a `O inzerentovi`, seznam nabídek s náhledem a tlačítko `Načíst další` pro stránkování.

## Aktéři a oprávnění
- Veřejná stránka pro uchazeče (nepřihlášený i přihlášený – na screenshotu je přihlášený `frantisek.navak`).
- Žádná specifická oprávnění nejsou uvedena.

## Obrazovky a stavy
### Stav – Detail inzerenta, výpis nabídek (obrázek 1, totožný s `detail-inzerenta` obr. 1)
- Bílá stránka na světle šedém pozadí; hlavička s logem a textem `ActiJobs` vlevo, vpravo hamburger menu a uživatel `frantisek.navak`.
- Breadcrumb `ActiJobs - Detail inzerenta`.
- Karta inzerenta: logo `AmRest`, název `KFC`, `Celta corporation a.s.`, metadata `500 - 1000 zaměstnanců`, `3 nabídky`, `Gastronomie`, odkaz `+3 další`.
- Záložky `Nabídky` (aktivní, teal rámeček) a `Kontakt`.
- Seznam nabídek s náhledem: tři karty (`Asistentka Ředitelky` – Invia a.s., `Řidič nákladního vozu` – Česká Pošta n.p., `Kurýr pro rozvoz jídla` – Pizza Hut a.s.), každá s lokalitou, mzdou `35 000 - 45 000 Kč / měsíc`, odznaky `tip` / `Horká nabídka` / `Přidáno dnes` a hvězdou.
- Patička: FB `Stan se naším fanouškem`, odkazy `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, `Copyright © 2015 ActiUnit s.r.o.`, logo ActiUnit.

## Uživatelský průběh (kroky)
1. Uchazeč je na detailu nabídky → klikne na tlačítko `Další nabídky inzerenta` → systém otevře **nový tab** s detailem inzerentacy a výpisem jeho nabídek (původní rozečtené hledání zůstane zachováno v původním tabu).
2. V novém tabu vidí hlavičku inzerenta a seznam nabídek → může přepnout na záložku `O inzerentovi`/`Kontakt` (v textu stránky „O inzerentovi“, ve screenshotu a v `detail-inzerenta` je label `Kontakt`).
3. Po zobrazení první stránky nabídek → klik na `Načíst další` → načte se další část seznamu (stránkování; screenshot tlačítko nezobrazuje).
4. Zavřením nového tabu se uživatel vrací k původnímu hledání.

## Formuláře, pole a tabulky
- Žádné formuláře.
- Seznam/karty nabídek: název pozice, lokalita, firma, mzda, odznaky, hvězda.
- Hlavička inzerenta: logo, název, informace o firmě (počet zaměstnanců, počet nabídek, obor + `+3 další`).
- Tlačítko `Načíst další` (v textu; na screenshotu neviditelné).

## Pravidla a validace
- Stránka se otevírá v **novém tabu** (poznámka pro vývoj: aby uživatel neztratil rozečtené hledání).
- Stránkování po dávkách přes `Načíst další`.
- Žádná validace vstupů.

## Navigace a vazby
- Vstup: detail nabídky → `Další nabídky inzerenta`.
- Související stránka: `Detail inzerenta`.
- Odkazy v patičce jako u veřejné části (`Vložit nabídku`, `Podmínky užívání`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`).

## Data a entity
- Inzerent (logo, název, počet zaměstnanců, počet nabídek, obory).
- Nabídka práce (pozice, lokalita, firma, mzda, odznaky, oblíbenost).

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – výpis nabídek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/f2e11413433bfd72d3aec5f1-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/f2e11413433bfd72d3aec5f1-crop.png
   - Identická kopie obrázku 1 ze stránky `Detail inzerenta`: stránka s hlavičkou `KFC / Celta corporation a.s.`, aktivní tab `Nabídky`, tři karty nabídek, patička.
   - Potvrzuje text v hlavičce, záložkách a seznamu nabídek. **Rozchází se:** text zmiňuje tlačítko `Načíst další` a záložku `O inzerentovi`; na obrázku tlačítko není a záložka se jmenuje `Kontakt`. Obrázek je duplicitní, nevznikl pro tuto stránku.

## Rozpory a otevřené otázky
- Text: záložky `Nabídky` a `O inzerentovi`; screenshot (`detail-inzerenta` i tento): `Nabídky` a `Kontakt`. Pravděpodobně starší screenshot vs novější text.
- Text: tlačítko `Načíst další`; na screenshotu chybí (stejný problém jako u `detail-inzerenta`).
- Není znázorněno otevření v novém tabu ani zachování rozečteného hledání.
- Screenshot je zkopírovaný z jiné stránky, takže samotná tato stránka nemá vlastní obrazový důkaz.

## Poznámka pro kroková vizualizace
- `Detail nabídky → Klik „Další nabídky inzerenta“ → Otevření nového tabu: Detail inzerenta – Výpis nabídek` (původní tab s hledáním zůstává).
- `Detail inzerenta – Výpis nabídek → Klik „Načíst další“ → Načtení dalších nabídek inzerenta`.
- `Detail inzerenta – Výpis nabídek → Přepnutí záložky (O inzerentovi / Kontakt) → Informace o firmě`.
- `Zavření nového tabu → Návrat do rozečteného hledání`.

## Tooling potřeba v Atrium
- Podpora otevírání odkazu do nového tabu (zachování stavu původního tabu).
- Seznam nabídek s tlačítkem `Načíst další` a záložkami inzerenta.
- Evidence duplicitních screenshotů/stránek, aby se předešlo zdvojení modelu.
