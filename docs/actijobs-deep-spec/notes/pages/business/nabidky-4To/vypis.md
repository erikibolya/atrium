# Výpis

- **ID:** `business/nabidky-4To/vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis
- **Důvěryhodnost:** střední – 6 screenshotů je čitelných a pokrývá prázdný stav, Aktivní, Neaktivní, Koncepty, Blokované i filtry; text se však v několika detailech rozchází se screenshoty (tlačítko „Načíst další“ vs. stránkování, „mzdové rozpětí“ a „Hotová nabídka/Vytvořeno/Aktualizováno“ vs. štítky PLATINUM/BRONZE/GOLD/SILVER a „do 16.12.2023 (26 dní)“, „tři tečky“ vs. jen lupa, „Zrušit filtry“ vs. jen křížky na štítcích).

## Shrnutí
Výpis nabídek firemního účtu v Business sekci (`ActiJobs - Nabídky`). Nabídky jsou rozdělené do záložek `Aktivní`, `Neaktivní`, `Koncepty` (a speciálně `Blokované` jako oranžový panel) s počty, dají se filtrovat (aktivní filtry jako štítky s křížkem) a hledat. Karty nabídek zobrazují název pozice, lokalitu/charakteristiky, kontaktní osobu, počet neposouzených, stupeň balíčku (PLATINUM/BRONZE/GOLD/SILVER), informaci o publikaci (do data / zbývá dní) a akci náhledu (lupa). Stránka obsahuje prázdný stav „Nemáte žádné aktivní nabídky“ a tlačítko `+ Nová nabídka`.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička s logem `ActiJobs` a uživatelským boxem `frantisek.novak` + hamburger (bez zvonku, na rozdíl od sekce Události).
- Vidí nabídky svého firemního účtu ve všech kategoriích; může založit novou nabídku (`+ Nová nabídka`), filtrovat, hledat a otevírat náhled.
- Nepřihlášený uživatel nemá k výpisu přístup; patička obsahuje veřejné odkazy.

## Obrazovky a stavy
1. **Prázdný stav** (obr. 1 `pg-default.png`).
   - Hlavička `ActiJobs` + uživatelský box `frantisek.novak` + hamburger.
   - Breadcrumb `ActiJobs - Nabídky`.
   - Lišta záložek: `Aktivní 0` (aktivní, teal rámeček), `Neaktivní 0`, `Koncepty 0`, čtvercové tlačítko s lupou (hledání), teal tlačítko `+ Nová nabídka`.
   - Uprostřed stránky tučný text **„Nemáte žádné aktivní nabídky“**. Bez karty nabídek, bez `Filtry`, bez stránkování.
   - Dole nad patičkou odkaz `Stan se naším fanouškem` (FB ikona), patička: `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; `Copyright © 2015 ActiUnit s.r.o.` + logo `ActiUnit`.
2. **Aktivní** (obr. 2 `pg-aktivni.png`).
   - Záložky: `Aktivní 1569` (vybráno), `Neaktivní 569`, `Koncepty 19`, lupa, `+ Nová nabídka`.
   - Nad seznamem vlevo „4 nabídky“, vpravo tlačítko `Filtry` (ikona trychtýře).
   - Bílá karta se 4 řádky (karty) oddělenými linkami:
     - `Obchodní zástupce` – řádky: pin `Kocourkova 456/16, Jihlava`, info `Částečně vyžaduje cestování`, glóbus `Převážně z domova/online`, osoba `Vendelín Pizděc`, bublina `0 Neposouzených`; vpravo fialový štítek `PLATINUM`, šedý štítek `do 16.12.2023 (26 dní)`, tlačítko lupy.
     - `Číšník/Servírka` – pin `Kocourkova 456/16, Jihlava`, osoba `Vendelín Pizděc`, `0 Neposouzených`; vpravo šedý štítek `BRONZE`, `do 16.12.2023 (26 dní)`, lupa.
     - `Řidič MKD` – ikona auta `Německo, Belgie, Holansko`, osoba `Vendelín Pizděc`, `32 Neposouzených`; vpravo černý štítek `GOLD`, `do 16.12.2023 (26 dní)`, lupa.
     - `Programátor` – glóbus `Online/z domova`, osoba `Vendelín Pizděc`, `32 Neposouzených`; vpravo světle teal štítek `SILVER`, `do 16.12.2023 (26 dní)`, lupa.
   - Stránkování: bílé `<` (disabled), `1 / 892` teal, teal `>`.
3. **Neaktivní** (obr. 3 `pg-neaktivni.png`).
   - Záložka `Neaktivní 569` vybraná.
   - Stejné 4 karty a řádky jako Aktivní, ale **bez štítků balíčku** (PLATINUM/BRONZE/GOLD/SILVER) a bez „Zbývá/do … (26 dní)“; vpravo jen šedý štítek s datem `16.12.2023` + lupa.
   - Stránkování `1 / 892`.
4. **Koncepty** (obr. 4 `pg-koncepty.png`).
   - Záložka `Koncepty 19` vybraná.
   - Karty jsou zkrácené: jen teal tučný název (`Obchodní zástupce`, `Kuchař`, `Programátor`), řádek osoby `Vendelín Pizděc`, vpravo šedý štítek `16.12.2023` + lupa. Bez lokality, štítků balíčku, charakteristik a počtu neposouzených.
   - Vlevo „4 nabídky“ (nesoulad s 3 viditelnými kartami), stránkování `1 / 892`.
5. **Blokované** (obr. 5 `qc0pg-vypis-blokace.png`).
   - Záložka `Aktivní` vybraná; badge u Aktivní vypadá jako `1569/1` (oproti `1569` jinde).
   - Pod záložkami řada aktivních filtrů: štítky `František Pracant ×`, `KFC ×`, `BRONZE ×`, `Plný úvazek ×`.
   - Oranžový panel s ikonou „!”: tučně `Blokované nabídky`, pod tím `Máte k řešení 1 nabídku` (část `1 nabídku` je podtržený odkaz).
   - Pod panelem „4 nabídky“ + `Filtry` a 4 karty jako v Aktivní (stejné pozice), ale místo „do 16.12.2023 (26 dní)“ je jen `zbývá 26 dní`.
   - Stránkování `1 / 892`.
   - Dle textu má jít o „seznam nabídek se stavem blokace“ – na screenshotu nejsou karty se stavovým štítkem `Blokovaná` vidět (zobrazují se běžné aktivní karty + oranžový panel).
6. **Filtry** (obr. 6 `pg-vybran-filtry.png`).
   - Záložka `Aktivní 1569` vybraná; pod záložkami řada štítků aktivních filtrů `František Pracant ×`, `KFC ×`, `BRONZE ×`, `Plný úvazek ×`.
   - Karty 4 nabídek (Aktivní), vpravo štítky `do 16.12.2023 (26 dní)` + lupa; dole `1 / 892`.

## Uživatelský průběh (kroky)
1. Vstup do `Nabídky` → výchozí záložka `Aktivní` → pokud účet nemá aktivní nabídky, zobrazí se prázdný stav „Nemáte žádné aktivní nabídky“ (jen záložky, hledání, `+ Nová nabídka`).
2. Přepnutí záložky `Neaktivní` / `Koncepty` → výpis odpovídající kategorie (Neaktivní = ukončená inzerce; Koncepty = rozpracované nabídky s datem vytvoření a akcemi).
3. Klik `Filtry` → otevře filtrační panel (dle textu filtry Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku); po zvolení se hodnoty zobrazí jako štítky s křížkem nad výpisem; klik na `×` štítek odebere; dle textu `Zrušit filtry` (na screenshotu není vidět).
4. Klik na lupu u karty → otevře `Náhled nabídky` (dle související stránky).
5. Klik `+ Nová nabídka` → založení nové nabídky (mimo tuto stránku).
6. Klik na štítek `1 nabídku` v oranžovém panelu `Blokované nabídky` (nebo přechod do blokovaných) → `Panel blokovaných nabídek` / seznam blokovaných nabídek (související stránka `vypis-panel-blokovanych`).
7. Klik na lupu (hledání) → hledání nabídek (mimo rozsah stránky).
8. Stránkování `>` / `<` mezi stránkami (`1 / 892`).

## Formuláře, pole a tabulky
- Záložky s počty: `Aktivní <n>`, `Neaktivní <n>`, `Koncepty <n>`; tlačítko hledání (lupa); `+ Nová nabídka`.
- Řada aktivních filtrů: štítky s hodnotou a `×` (v mockupu `František Pracant`, `KFC`, `BRONZE`, `Plný úvazek`).
- Hlavička výpisu: počet `4 nabídky`, tlačítko `Filtry`.
- Karta nabídky – řádky s ikonami:
  - název pozice (teal tučný odkaz)
  - lokalita (pin ikona) – `Kocourkova 456/16, Jihlava`; nebo auto ikona `Německo, Belgie, Holansko`; nebo glóbus `Online/z domova`
  - charakteristiky (info ikona) – `Částečně vyžaduje cestování`; glóbus `Převážně z domova/online`
  - kontaktní osoba (osoba) – `Vendelín Pizděc`
  - počet neposouzených (bublina) – `0 Neposouzených` / `32 Neposouzených`
  - vpravo: štítek balíčku (`PLATINUM` fialový, `BRONZE` šedý, `GOLD` černý, `SILVER` světle teal), štítek publikace (`do 16.12.2023 (26 dní)` aktivní, `16.12.2023` neaktivní/koncepty, `zbývá 26 dní` v blokovaném náhledu), tlačítko lupy (náhled).
- Stránkování: `<` `1 / 892` `>`.
- Oranžový panel `Blokované nabídky`: `Máte k řešení 1 nabídku` (odkaz).

## Pravidla a validace
- Kategorie nabídek: Aktivní (běžící inzerce), Neaktivní (ukončená inzerce), Koncepty (rozpracované), Blokované (blokované nabídky vyžadující řešení – oranžový panel s počtem „Máte k řešení N nabídku“).
- Prázdný stav aktivní: „Nemáte žádné aktivní nabídky“.
- Aktivní nabídka nese štítek balíčku (PLATINUM/BRONZE/GOLD/SILVER) a štítek `do <datum> (<n> dní)`; neaktivní a koncepty jen datum `DD.MM.RRRR` bez balíčku; blokovaný náhled `zbývá <n> dní`.
- Vybrané filtry se zobrazují jako štítky s `×` nad výpisem; badge Aktivní se při blokaci mění (`1569/1`).
- Stránkování po 4 nabídkách na stránku (v mockupu „4 nabídky“ / karty 4).
- Kliknutím na kartu/lupu se otevře náhled nabídky.

## Navigace a vazby
- Breadcrumb `ActiJobs - Nabídky`; hlavička `frantisek.novak`.
- Související stránky: `Náhled nabídky`, `Stavy nabídky`, `Filtry a hledání`, `Panel blokovaných nabídek` (`vypis-panel-blokovanych`).
- Akce `+ Nová nabídka` → editor nové nabídky; lupa u karty → náhled; lupa v liště → hledání; odkaz `1 nabídku` / panel → blokované nabídky.
- Patička: `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, `Stan se naším fanouškem`, `ActiUnit`.

## Data a entity
- Nabídka (pozice/název, lokalita nebo země/online, charakteristiky např. cestování/práce z domova, kontaktní osoba, počet neposouzených, balíček PLATINUM/BRONZE/GOLD/SILVER, datum publikace/expirace/zbývající dny, stav: Aktivní/Neaktivní/Koncept/Blokovaná, datum vytvoření u konceptů).
- Filtry: kontaktní osoba, inzertní profil, typ inzerce (balíček BRONZE…), typ úvazku (`Plný úvazek`).
- Firemní účet (`frantisek.novak`), počty kategorií (1569/569/19), stránkování (1/892).

## Obrázky (co na nich skutečně je)
1. **Výpis nabídek – prázdný** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-default.png – prázdný stav: záložky Aktivní 0 / Neaktivní 0 / Koncepty 0, lupa, `+ Nová nabídka`, text „Nemáte žádné aktivní nabídky“, patička. Potvrzuje text.
2. **Výpis – aktivní** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-aktivni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-aktivni.png – záložka Aktivní 1569, „4 nabídky“ + Filtry, 4 karty (Obchodní zástupce/PLATINUM, Číšník/Servírka/BRONZE, Řidič MKD/GOLD, Programátor/SILVER) se štítky `do 16.12.2023 (26 dní)` a lupou, stránkování 1/892. Potvrzuje text; rozchází se: chybí „Načíst další“, „mzdové rozpětí“, „Hotová nabídka/Vytvořeno/Aktualizováno“ a „tři tečky pro možnosti“ – místo toho štítky balíčků, data publikace a jen lupa.
3. **Výpis – neaktivní** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-neaktivni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-neaktivni.png – záložka Neaktivní 569, stejné 4 karty bez štítků balíčku, jen datum `16.12.2023` + lupa, 1/892. Potvrzuje text (ukončená inzerce).
4. **Výpis – koncepty** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-koncepty.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-koncepty.png – záložka Koncepty 19, karty Obchodní zástupce, Kuchař, Programátor se jménem Vendelín Pizděc, datem `16.12.2023` a lupou; „4 nabídky“ vs 3 karty. Potvrzuje text (rozpracované nabídky s datem a akcemi).
5. **Výpis – blokované** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/qc0pg-vypis-blokace.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/qc0pg-vypis-blokace.png – záložka Aktivní s badge `1569/1`, řada filtrů (František Pracant, KFC, BRONZE, Plný úvazek), oranžový panel „Blokované nabídky / Máte k řešení 1 nabídku“, 4 karty se štítky `zbývá 26 dní`, 1/892. Částečně potvrzuje text (oranžový panel s počtem); rozchází se: v seznamu nejsou karty se stavem blokace (jen běžné aktivní nabídky), badge Aktivní `1569/1` není v textu vysvětlen.
6. **Výpis – filtry** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-vybran-filtry.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-vybran-filtry.png – záložka Aktivní 1569, řada štítků aktivních filtrů s `×` (František Pracant, KFC, BRONZE, Plný úvazek), 4 karty Aktivní se štítky `do 16.12.2023 (26 dní)`, 1/892. Potvrzuje text (štítky s křížkem); rozchází se: chybí tlačítko `Zrušit filtry`.

## Rozpory a otevřené otázky
- Text: „stránkováním a tlačítkem Načíst další“ vs. screenshoty: stránkování `< 1 / 892 >`, žádné `Načíst další`.
- Text: karta obsahuje „mzdové rozpětí“, „informaci o publikaci (Hotová nabídka, Vytvořeno, Aktualizováno)“ a „tři tečky pro možnosti“ – na screenshotu nic z toho není: je tam štítek balíčku (PLATINUM/BRONZE/GOLD/SILVER), štítek `do 16.12.2023 (26 dní)` / `16.12.2023` a jen lupa (bez tří teček).
- Text: „tlačítko Zrušit filtry“ – na screenshotu filtry jen jako štítky s `×`, tlačítko Zrušit filtry není.
- Text: kategorie Blokované = „seznam nabídek se stavem blokace“ – screenshot blokované ukazuje oranžový panel a běžné aktivní karty bez stavu `Blokovaná`; badge Aktivní je `1569/1` (neznámý význam, pravděpodobně 1 blokovaná navíc).
- Screenshot Koncepty: hlavička říká „4 nabídky“, ale viditelné jsou 3 karty; záložka říká 19.
- Text: Koncepty mají „akce“ (množné číslo) – screenshot má jen lupu.
- Počet „4 nabídky“ na stránce při stránkování 1/892 (892 stran × 4 = 3568, ale součet záložek 1569+569+19=2157) – mockup čísla nesedí.
- Lokalita „Německo, Belgie, Holansko“ – překlep (Holandsko) v mockupu.
- Chybí popis, jak přesně se otevírá panel blokovaných nabídek (klik na `1 nabídku`? nebo záložka?) a kde je tlačítko pro přechod na `Blokované` (na screenshotu není 4. záložka, jen oranžový panel).
- Text řadí „Blokované“ mezi kategorie vedle Aktivní/Neaktivní/Koncepty, ale UI ho řeší oranžovým panelem.

## Poznámka pro krokovou vizualizaci
- Uzel `Nabídky (výpis)` → větve záložek: `Aktivní` / `Neaktivní` / `Koncepty`.
- Prázdný stav: `Aktivní s 0 nabídkami` → `Nemáte žádné aktivní nabídky` (bez Filtry, bez karet).
- Aktivní: `Výpis – Aktivní (počty, 4 nabídky, Filtry, karty s balíčkem a "do data (dní)", stránkování)`.
- Hrana `Klik Filtry` → `Výběr filtrů (Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku)` → `Aktivní filtry jako štítky s × nad výpisem`; hrana `Klik ×` → `Odebrat filtr`.
- Hrana `Blokované nabídky: klik "1 nabídku"` → `Panel blokovaných nabídek` (související stránka).
- Hrana `Klik lupa na kartě` → `Náhled nabídky`; hrana `Klik + Nová nabídka` → `Editor nové nabídky`; hrana `Klik lupa v liště` → `Hledání`.
- Hrana `>` / `<` → `Další / předchozí stránka (1 / 892)`.
- Hrana `Záložka Neaktivní` → `Výpis – Neaktivní (bez balíčků, jen datum)`; `Záložka Koncepty` → `Výpis – Koncepty (zkrácené karty, datum, lupa)`.

## Tooling potřeba v Atrium
- Seznamová stránka se záložkami a počty, štítkovými filtry s odebíráním (`×`), kartami nabídek s ikonovými řádky a stavovými/balíčkovými štítky (barevná paleta PLATINUM/BRONZE/GOLD/SILVER), oranžovým informačním panelem s odkazem, stránkováním, prázdným stavem, vyhledávacím tlačítkem a CTA `+ Nová nabídka`.
- Datový model nabídky s balíčkem, datem publikace/expirace, počtem neposouzených, kategoriemi a filtry.
