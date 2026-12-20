# Detail inzerenta

- **ID:** `public/nabidky/detail-inzerenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta
- **Důvěryhodnost:** střední – text je stručný, ale 3 screenshoty pokrývají oba taby i modal Obory; text však zmiňuje prvky, které na screenshotu nejsou (tlačítko „Načíst další“, IČO v hlavičce).

## Shrnutí
Samostatná veřejná stránka profilu inzerenta (zaměstnavatele), která ukazuje jeho nabídky práce, základní kontaktní/identifikační údaje a přehled oborů činnosti. Otevírá se z detailu nabídky tlačítkem „Další nabídky inzerenta“ a umožňuje uchazeči procházet další nabídky stejné firmy, aniž by opustil původní hledání (viz navazující stránka: otevírá se v novém tabu).

## Aktéři a oprávnění
- Veřejná stránka – vidí ji nepřihlášený i přihlášený uchazeč. Na screenshotu je v hlavičce přihlášený uživatel `frantisek.navak` s ikonou uživatele a hamburger menu.
- Text neuvádí žádná omezení přístupu ani roli firmy/admina na této stránce; jde o read-only veřejný profil.
- Akce na stránce (přepínání tabů, otevření modalu Obory, načítání dalších nabídek, hvězda u nabídky) nejsou v textu podmíněné přihlášením.

## Obrazovky a stavy
### Stav 1 – Detail inzerenta, záložka „Nabídky“ (obrázek 1)
- Bílá stránka na světle šedém pozadí, bez postranního panelu. Hlavička: logo ActiJobs (kruh s teal/černou siluetou) + text „ActiJobs“ vlevo; vpravo hamburger menu a přihlášený uživatel `frantisek.navak`.
- Breadcrumb: `ActiJobs - Detail inzerenta` (odkaz ActiJobs teal, aktuální stránka tmavá).
- Karta inzerenta: kulaté logo „AmRest“ (žlutý plamen + černý text), vedle tučně „KFC“, pod ním menším písmem „Celta corporation a.s.“, metadata řádek s ikonami: `500 - 1000 zaměstnanců`, `3 nabídky`, `Gastronomie` a teal odkaz `+3 další`.
- Záložky: `Nabídky` (ikona dokumentu) a `Kontakt` (ikona kontaktu). V tomto stavu je `Nabídky` aktivní (teal rámeček/zaoblený button), `Kontakt` neaktivní.
- Obsah záložky: karty nabídek, každá s teal nadpisem, řádky s ikonou (lokalita pin, firma/místo, případně požadavek cestování), mzdou a vpravo odznaky + hvězda oblíbených:
  1. `Asistentka Ředitelky` – pin `Veleslavínova 8, Praha`; firma `Invia a.s.`; mzda `35 000 - 45 000 Kč / měsíc`; odznaky `tip` (světle teal) a `Horká nabídka` (růžový s plamínkem); prázdná hvězda.
  2. `Řidič nákladního vozu` – pin `Praha`; `Vyžaduje cestování: Německo, Belgie, Holandsko`; firma `Česká Pošta n.p.`; mzda `35 000 - 45 000 Kč / měsíc`; `tip`, `Horká nabídka`; plná teal hvězda (oblíbené/uložené).
  3. `Kurýr pro rozvoz jídla` – pin `Praha`; `Vyžaduje cestování: Česká republika`; firma `Pizza Hut a.s.`; mzda `35 000 - 45 000 Kč / měsíc`; šedý odznak `Přidáno dnes`; prázdná hvězda.
- Patička: modrý FB odkaz „Stan se naším fanouškem“; řádky odkazů `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; `Copyright © 2015 ActiUnit s.r.o.` a logo ActiUnit.

### Stav 2 – Detail inzerenta, záložka „Kontakt“ (obrázek 2)
- Stejná hlavička, breadcrumb i karta inzerenta (zde firma `Amrest a.s.`, `500 - 1000 zaměstnanců`, `3 nabídky`, `Gastronomie`, `+3 další`).
- Aktivní je záložka `Kontakt` (teal rámeček); `Nabídky` neaktivní.
- Obsah: blok s názvem `Amrest a.s.`, adresa `Vysokošilova 1561/4a`, `586 01 Jihlava`, `Česká republika`; vpravo `IČ: 26746603` a `DIČ: CZ26746603`.
- Zbytek stránky prázdný, stejná patička.

### Stav 3 – Modal „Obory“ (obrázek 3)
- Modal na šedém pozadí (grid), bílá karta se zaobleným rohem, hlavička `Obory` vlevo a kulaté teal tlačítko se zavřením (X, bílý křížek) vpravo.
- Seznam oborů oddělených vodorovnými linkami: `Gastronomie`, `Obchod, nákup a prodej`, `Doprava`, `Reality a správa nemovitostí`.
- Žádná tlačítka v patičce modalu.

## Uživatelský průběh (kroky)
1. Uchazeč je na detailu nabídky práce → klikne na tlačítko `Další nabídky inzerenta` → otevře se stránka `Detail inzerenta` (podle navazující stránky v novém tabu, aby neztratil rozečtené hledání) → výchozí záložka `Nabídky`.
2. Na záložce `Nabídky` vidí hlavičku inzerenta a seznam jeho nabídek → může kliknout na hvězdu u nabídky (viz stav s plnou hvězdou u druhé nabídky) → označení oblíbené/uložené (chování není v textu blíže popsáno).
3. Klik na odkaz `+3 další` (počet dalších oborů) v hlavičce inzerenta → otevře se modal `Obory` se seznamem oborů činnosti → zavření křížkem (X) vpravo nahoře → zpět na detail inzerenta.
4. Klik na záložku `Kontakt` → přepne obsah karty na kontaktní/identifikační údaje (název, adresa, IČ, DIČ) → klik na `Nabídky` přepne zpět.
5. Po vyčerpání seznamu nabídek (podle textu) → tlačítko `Načíst další` načte další stránku nabídek inzerenta (na screenshotu není vidět, viz rozpory).
6. V patičce lze odejít na `Vložit nabídku`, `Podmínky užívání`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.

## Formuláře, pole a tabulky
- Žádné formuláře; jde o read-only výpis.
- Karta inzerenta (hlavička): logo, obchodní název (`KFC`, resp. `Amrest a.s.`), právní název (`Celta corporation a.s.`), počet zaměstnanců (`500 - 1000 zaměstnanců`), počet nabídek (`3 nabídky`), primární obor (`Gastronomie`), odkaz `+3 další`.
- Karta nabídky: název pozice (teal), lokalita (pin), případně řádek „Vyžaduje cestování: …“, firma (ikona), mzda (`35 000 - 45 000 Kč / měsíc`), odznaky (`tip`, `Horká nabídka`, `Přidáno dnes`), hvězda (prázdná/plná).
- Záložka Kontakt: název firmy, ulice, PSČ + město, země, `IČ`, `DIČ`.
- Modal Obory: jednořádkový seznam názvů oborů.

## Pravidla a validace
- Hlavička inzerenta zobrazuje počet nabídek a zkrácený výčet oborů: první obor + odkaz `+3 další` (celkový počet dalších oborů).
- Nabídky jsou vázané na inzerenta; v hlavičce se zobrazují odznaky stavů nabídky (`tip`, `Horká nabídka`, `Přidáno dnes`) a stav oblíbenosti (hvězda).
- Stránka je veřejná, bez validace vstupů.
- Odkaz „+3 další“ je jediná cesta k úplnému seznamu oborů.

## Navigace a vazby
- Vstup: detail nabídky → tlačítko `Další nabídky inzerenta` (otevře v novém tabu – dle `detail-inzerenta-vypis-nabidek`).
- Související stránka v BookStacku: `Detail inzerenta - Výpis nabídek` (stejná stránka/rozpracovaný výpis nabídek inzerenta).
- Modaly: `Obory`.
- Patička: `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, FB „Stan se naším fanouškem“.
- Hlavička: hamburger menu, uživatelský účet `frantisek.navak`.

## Data a entity
- **Inzerent / firma:** logo, název (`KFC` / `Amrest a.s.`), právní název (`Celta corporation a.s.`), adresa, země, IČ, DIČ, počet zaměstnanců, počet nabídek, obory činnosti.
- **Nabídka práce:** název pozice, lokalita, firma, mzda (rozsah, měna, období), požadavek cestování, odznaky (`tip`, `Horká nabídka`, `Přidáno dnes`), oblíbenost (hvězda).
- **Obor činnosti:** název oboru v modalu Obory.

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – nabídky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/9a25847723e00dd67183f887-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/9a25847723e00dd67183f887-crop.png
   - Stránka Detail inzerenta (KFC, Celta corporation a.s.), aktivní tab `Nabídky`, 3 karty nabídek (Asistentka Ředitelky, Řidič nákladního vozu, Kurýr pro rozvoz jídla) s odznaky `tip`, `Horká nabídka`, `Přidáno dnes` a hvězdami (prostřední plná). Hlavička s `frantisek.navak`, patička s FB a odkazy.
   - Potvrzuje text (hlavička, záložky, seznam nabídek). **Rozchází se:** text uvádí tlačítko `Načíst další` a IČO v hlavičce – na obrázku tlačítko není vidět a IČO v hlavičce není (pouze v tabu Kontakt). Text také nepopisuje odznaky ani hvězdy.
2. **Detail inzerenta – kontakt** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/zssb273008f100438a870e1b459-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/zssb273008f100438a870e1b459-crop.png
   - Stejná stránka s jiným inzerentem (`Amrest a.s.`), aktivní tab `Kontakt`, adresa `Vysokošilova 1561/4a, 586 01 Jihlava`, `IČ: 26746603`, `DIČ: CZ26746603`.
   - Potvrzuje text (záložka Kontakt: název, IČO, DIČ, adresa). Drobnost: v hlavičce i v tabu je `Amrest a.s.` (bez druhého „r“), v obrázku 1 je v hlavičce `KFC` + `Celta corporation a.s.`.
3. **Obory inzerenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ooNimage.png` (v dossieru uvedena cesta bez `scaled-1680-/`, soubor reálně leží v `scaled-1680-/ooNimage.png`) – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ooNimage.png
   - Modal `Obory` se seznamem `Gastronomie`, `Obchod, nákup a prodej`, `Doprava`, `Reality a správa nemovitostí` a zavíracím X.
   - Potvrzuje text (okno Obory se seznamem oborů).

## Rozpory a otevřené otázky
- Text uvádí záložky `Nabídky` a `O inzerentovi` (a v sekci O inzerentovi mluví o „záložce Kontakt“); na obou screenech jsou záložky pojmenované `Nabídky` a `Kontakt` (pravděpodobně starší screenshot vs. novější text).
- Text tvrdí, že na stránce je tlačítko `Načíst další` pro stránkování; na žádném screenshotu není vidět (stránka je vyfocena jen po 3. kartu nabídky, pod ní už jen prázdné místo a patička).
- Text v hlavičce zmiňuje „IČO“, ale hlavička na obrázcích IČO neobsahuje – IČ/DIČ jsou až v tabu Kontakt.
- Text popisuje „seznam nabídek“, ale nepopisuje odznaky (`tip`, `Horká nabídka`, `Přidáno dnes`), hvězdu oblíbenosti ani řádek „Vyžaduje cestování“; ty jsou jen na obrázcích.
- Název firmy je nekonzistentní: obr. 1 `KFC` / `Celta corporation a.s.`, obr. 2 `Amrest a.s.` (a v hlavičce obr. 2 `Amrest a.s.`); v `detail-odpovedi` je `Amrest a.s.` s dvojím „r“.
- Není vysvětleno, co dělá hvězda (oblíbená nabídka?) a zda vyžaduje přihlášení.
- Chybí popis, jak se načte další stránka nabídek a kolik nabídek je na stránce.

## Poznámka pro kroková vizualizace
Uzly/hrany:
- `Detail nabídky (public) → Klik „Další nabídky inzerenta“ → Detail inzerenta – záložka Nabídky (nový tab)`.
- `Detail inzerenta – Nabídky → Klik hvězda u nabídky → Přepnutí stavu oblíbenosti (prázdná/plná hvězda)`.
- `Detail inzerenta – Nabídky → Klik „+3 další“ v hlavičce → Modal Obory → Klik X → Detail inzerenta – Nabídky`.
- `Detail inzerenta – Nabídky → Klik záložka Kontakt → Detail inzerenta – Kontakt (IČ/DIČ/adresa) → Klik Nabídky → zpět`.
- `Detail inzerenta – Seznam nabídek → Klik „Načíst další“ (dle textu, na screenshotu chybí) → Načtení dalších karet nabídek`.
- `Patička → Vložit nabídku / Podmínky užívání / Obchodní podmínky / Provozovatel / Kontakt`.

## Tooling potřeba v Atrium
- Model stránky inzerenta s hlavičkou (logo, název, právní název, počet zaměstnanců, počet nabídek, obory + odkaz `+N další`) a přepínacími taby Nabídky/Kontakt.
- Karty nabídek s odznaky (tip / Horká nabídka / Přidáno dnes), hvězdou oblíbenosti a řádkem cestování.
- Modal se seznamem oborů vázaný na odkaz `+N další`.
- Vazba na otevírání v novém tabu a paginaci `Načíst další` (i když chybí screenshot).
