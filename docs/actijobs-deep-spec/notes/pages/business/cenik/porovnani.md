# Porovnání

- **ID:** `business/cenik/porovnani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/porovnani
- **Důvěryhodnost:** vysoká – text sedí s oběma čistými screenshoty (`business-027-clean.png` na stránce, `business-028-clean.png` v okně); tabulky jsou plně čitelné.

## Shrnutí
Porovnávací tabulka členství a služeb ActiJobs. Zobrazuje se na stránce (s hlavičkou/patičkou) i v modálním okně (stejná tabulka). Nad srovnáním členství (SOLO–MAXI) obsahuje i ceník inzercí a ceník ActiBonů. Hodnoty jsou odlišeny ikonami (✓ / ×) a počtem; řádky i sloupce se generují z definice členství (nemají být napevno v šabloně).

## Aktéři a oprávnění
- Veřejnost / nepřihlášený návštěvník: vidí srovnání jako stránku.
- Přihlášený firemní uživatel (`frantisek.navak`): vidí hlavičku s uživatelským pillem + hamburger; v modálním okně (např. z nákupu) může srovnání otevřít bez opuštění objednávky.
- Bez rozdílu oprávnění na obsah (veřejné ceny).

## Obrazovky a stavy
### 1. Porovnání – na stránce (obr. 1 – business-027-clean.png)
- **Hlavička**: logo „ActiJobs Business“; vpravo teal orámovaný pill `frantisek.navak` + hamburger. Breadcrumb `ActiJobs - Ceník`.
- **Karta „Ceník ročního členství“**: vpravo nahoře tlačítko **„Přehled“** (ikona seznamu).
- **Srovnávací tabulka** – sloupce: Členství | SOLO | TRIO | CLASSIC | PLUS | PREMIUM | MAXI. Řádky:
  - **Cena členství za 1 rok**: 999 Kč | 3 999 Kč | 7 999 Kč (−20 % 9 999 Kč) | 15 999 Kč (−20 % 19 999 Kč) | 29 999 Kč (−25 % 39 999 Kč) | 49 999 Kč (−28 % 69 999 Kč).
  - **Platnost členství**: 365 dní | 365 dní | 365 dní | 365 dní | 365 dní | 365 dní.
  - **Inzerce zdarma**: BRONZE | BRONZE | BRONZE | SILVER | SILVER | GOLD; podřádky: **Počet**: Souběžně 1x | Souběžně 3x | Neomezeně | Neomezeně | Neomezeně | Neomezeně; **Automatický „top“**: × | × | × | 4x | 4x | 6x; **Grafické zvýraznění**: × | × | × | × | × | ✓; **Vystavena**: 30 dní | 30 dní | 30 dní | 30 dní | 30 dní | 30 dní.
  - **ActiBony**: × | 3 000 | 6 000 | 15 000 | 30 000 | 60 000.
  - **Sleva na zvýhodněnou inzerci**: × | × | × | × | 33% | 50%.
  - **Logo v inzerátech**: × | × | × | ✓ | ✓ | ✓.
  - **Významný zaměstnavatel**: × | × | × | × | × | ✓.
  - **Uživatelský účet**: × | × | 3x | 5x | 10x | Neomezeně.
  - **Inzertní profil**: ✓ | ✓ | ✓ | ✓ | ✓ | ✓.
  - **Správa inzerátů**: ✓ | ✓ | ✓ | ✓ | ✓ | ✓.
  - **Správa odpovědí**: ✓ | ✓ | ✓ | ✓ | ✓ | ✓.
  - Poznámka: „Ceny jsou uvedené bez DPH • Slevy pro subjekty státní a veřejné správy naleznete **zde**“.
- **Karta „Ceník inzercí“** a **„Ceník ActiBonů“**: stejné tabulky jako na stránce Přehled (BRONZE/SILVER/GOLD/PLATINUM: vystavení 30 dní, top ×/4x/6x/8x, logo, grafické zvýraznění, horká nabídka 14 dní; ceny v AB dle členství SOLO–MAXI; balíčky ActiBonů 500 AB 499 Kč … 120 000 AB 95 999 Kč).
- **Patička**: Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit.

### 2. Porovnání – v okně (obr. 2 – business-028-clean.png)
- Modální okno: nahoře **„Ceník“** vlevo + teal kruhové **X** vpravo; stejný obsah (tabulka Porovnání, Ceník inzercí, Ceník ActiBonů, poznámky); dole široké orámované tlačítko **„Zavřít“**.

## Uživatelský průběh (kroky)
1. Návštěvník klikne v Ceníku na „Porovnání“ → zobrazí se Porovnání jako stránka.
2. V Porovnání klikne na „Přehled“ → přepne zpět na Přehled ceníku (`business/cenik/prehled`).
3. V modálním okně (např. z nákupu služeb) otevře Porovnání → stejná tabulka v modálním okně „Ceník“.
4. Klik „Zavřít“ / X → návrat na předchozí obrazovku.
5. Klik na ikonu ⓘ u řádků (Platnost členství, Inzerce zdarma, ActiBony, Sleva na zvýhodněnou inzerci, Logo v inzerátech, Významný zaměstnavatel, Uživatelský účet, Inzertní profil, Správa inzerátů, Správa odpovědí) → info okno s vysvětlením (viz Info a nápověda).
6. Odkaz „zde“ (slevy pro státní a veřejnou správu) → info/stránka o slevách (URL není uvedena).
7. Patička → Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.

## Formuláře, pole a tabulky
- **Srovnávací tabulka členství**: 6 sloupců členství (SOLO, TRIO, CLASSIC, PLUS, PREMIUM, MAXI) × cca 12 řádků (cena, platnost, inzerce zdarma vč. podřádků Počet/Automatický top/Grafické zvýraznění/Vystavena, ActiBony, sleva na zvýhodněnou inzerci, logo, významný zaměstnavatel, uživatelský účet, inzertní profil, správa inzerátů, správa odpovědí).
- Hodnoty: číslo/cena, ✓ (check), × (křížek), text (Neomezeně, 30 dní, Souběžně 1x/3x, BRONZE/SILVER/GOLD, % slevy), přeškrtnutá původní cena.
- **Ceník inzercí** a **Ceník ActiBonů**: identické matice jako v Přehledu.
- Tlačítka: „Přehled“ (na stránce), „Zavřít“ + X (v modálu).

## Pravidla a validace
- Stejná pravidla jako Přehled: ceny bez DPH; slevy pro státní a veřejné správce; platnost členství 365 dní u všech úrovní.
- **Řádky i sloupce se generují z definice členství – napevno v šabloně být nemají.**
- Stejná tabulka na stránce i v modálním okně.
- Hodnoty odlišeny barvou a ikonami: zaškrtnutí ✓, křížek ×, počet.

## Navigace a vazby
- „Přehled“ (na stránce) → `business/cenik/prehled`.
- Ikonky ⓘ u řádků → info modaly (`business/cenik/info-a-napoveda`).
- Modální varianta se otevírá v kontextu nákupu/ceníku (viz `business/cenik/prehled`, Nákup služeb).
- „zde“ (slevy) → stránka/info o slevách (blíže neurčeno).
- Patička: Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.
- Související: Přehled ceníku (`business/cenik/prehled`), Info a nápověda.

## Data a entity
- Členství (SOLO, TRIO, CLASSIC, PLUS, PREMIUM, MAXI): cena za rok, původní cena, % slevy, platnost 365 dní, inzerce zdarma (typ BRONZE/SILVER/GOLD, počet, automatický top, grafické zvýraznění, doba vystavení 30 dní), ActiBony, sleva na zvýhodněnou inzerci (33 % / 50 %), logo v inzerátech, významný zaměstnavatel, uživatelský účet, inzertní profil, správa inzerátů, správa odpovědí.
- Typy inzerce a ceny v AB, balíčky ActiBonů (stejné jako Přehled).

## Obrázky (co na nich skutečně je)
1. **Porovnání – na stránce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-027-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-027-clean.png – plná stránka: hlavička ActiJobs Business + user pill, breadcrumb `ActiJobs - Ceník`, karta Ceník ročního členství s tlačítkem „Přehled“ a srovnávací tabulkou (6 členství × cca 12 řádků), Ceník inzercí, Ceník ActiBonů, patička. Potvrzuje text.
2. **Porovnání – v okně** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-028-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-028-clean.png – modální okno „Ceník“ s X, stejnou tabulkou, tlačítkem „Zavřít“ dole; bez hlavičky/patičky. Potvrzuje text.

## Rozpory a otevřené otázky
- Text nazývá řádek „Sleva na zvýraznění inzerce“ (v Přehledu karty členství) vs. „Sleva na zvýhodněnou inzerci“ (tabulka Porovnání) – terminologická nekonzistence.
- Titulek modálního okna je „Ceník“ (ne „Porovnání“) – v modálu není vidět, zda je otevřený Přehled nebo Porovnání kromě obsahu (tabulka vs. karty).
- Hodnoty v tabulce jsou kombinací ✓/×/textu; text zmiňuje „odlišeny barvou“ – na screenshotu jsou převážně šedé/teal odstíny a ✓/×, bez výrazného barevného kódování (kromě přeškrtnutých cen a červených %).
- U řádku „Inzerce zdarma“ je v Porovnání u PREMIUM „Automatický top 4x“ a „Grafické zvýraznění ×“ (shodné s Přehledem); u MAXI „6x“ a ✓. Sedí s Ceníkem inzercí (SILVER 4x, GOLD 6x).
- Není popsáno chování tlačítka „Přehled“ v modálním okně (zda v modálu existuje – na obr. 2 je místo něj jen „Zavřít“).
- Cíl odkazu „zde“ není v podkladu.

## Poznámka pro kroková vizualizace
- `Ceník (Přehled) – stránka` → [Porovnání] → `Ceník (Porovnání) – stránka`.
- `Ceník (Porovnání) – stránka` → [Přehled] → `Ceník (Přehled) – stránka`.
- `Ceník (Přehled) – modál` → [Porovnání] → `Ceník (Porovnání) – modál`.
- `Ceník (Porovnání) – modál` → [Zavřít / X] → zpět na předchozí obrazovku.
- `Ceník (Porovnání)` → [ⓘ u řádku] → `Info modal`.

## Tooling potřeba v Atrium
- Generování srovnávací matice z definice členství (datový model úrovní a jejich vlastností) – řádky/sloupce datově, ne napevno.
- Render hodnot typu ✓/×/počet/text, přeškrtnuté původní ceny a % slev.
- Sdílená komponenta ceníku v režimu stránka/modál včetně přepínání Přehled ↔ Porovnání.
- Ikony ⓘ s vazbou na info modaly.
