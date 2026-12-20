# Aktivní členství - pohled uživatele

- **ID:** `business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-uzivatele`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-uzivatele
- **Důvěryhodnost:** nízká–střední – screenshot `business-023-clean.png` ukazuje Home podúčtu bez peněženky/dlaždice Dobít ActiBony, ale textem popisované okno „Nová pro firmy dodat AB“ na screenshotu vůbec není.

## Shrnutí
Pohled běžného (pod)uživatele firemního účtu s aktivním členstvím, který má omezená práva – nemůže dobíjet ActiBony ani využívat některé další funkce (peněženka, správa peněženky). Home zobrazuje jen dlaždice Nová nabídka a Neposouzené odpovědi a karty Přehled nabídek a Přehled uchazečů; peněžní souhrny nejsou vidět.

## Aktéři a oprávnění
- Přihlášený **běžný (pod)uživatel** firemního účtu (`frantisek.navak`) se stavem „podúčet bez práva spravovat peněženku“.
- Nemůže dobíjet ActiBony (dle textu modálové okno s hlášením, že dobrovolné kredity může dobíjet pouze administrátor účtu), nevidí dlaždici Dobít ActiBony ani peněžní souhrny.
- Práva podúčtu se řídí nastavením v „Právech uživatele“ (odkaz `kniha muj-ucet-sUe`, stránka `prava-uzivatele`).
- Administrátor účtu: provádí dobití ActiBonů; podúčet jen vidí stav peněženky (dle textu; na screenshotu peněženka na Home chybí úplně).

## Obrazovky a stavy
### 1. Aktivní členství – Home podúčtu (obr. 1 – business-023-clean.png)
- **Hlavička**: logo „ActiJobs Business“; vpravo uživatelský pill `frantisek.navak` + hamburger. Žádný stavový pill členství (aktivní), žádný košík.
- **Hero pruh**: nahoře vlevo text **„Členství CLASSIC je platné ještě 325 dní“** (bez tečky); nadpis **„Přehled uživatele František Novák“** / „Microsoft Czech Republic a.s.“; dvě velká teal tlačítka **„Nabídky“** a **„Odpovědi“**.
- **Rychlé dlaždice** (2 řádky, bílá karta): **Nová nabídka** („Vytvořte si novou nabídku práce“ `›`); **Neposouzené odpovědi** („Odpovědi které čekají na zpracování“ | „4 Odpovědi“ `›`). **Chybí „Dobít ActiBony“**.
- **Karty 2×2** (jen 2 karty vlevo a vpravo nahoře; spodní část prázdná):
  - **Přehled nabídek**: Aktivní nabídky 8, Neaktivní nabídky 0, Koncepty nabídek 4, Zablokované nabídky 1 (bez řádku „Nová nabídka +“).
  - **Přehled uchazečů**: Neposouzení 4, Předvybraní 30, Užší výběr 12, Vybraní 12 (bez „Zamítnutí“).
  - **Chybí Souhrn ActiBonů a Souhrn placených inzercí.**
- **Patička**: „Stan se naším fanouškem“ (FB), Pro uchazeče, Obchodní podmínky, Ceník, Kontakt; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

### 2. Textem popisované okno „Nová pro firmy dodat AB“ (na screenshotu není)
- Text: „Co je vidět: okno Nová pro firmy dodat AB s hlášením, že dobrovolné kredity může dobíjet pouze administrátor účtu, a informací o částce za dobití.“
- Tento modal/okno se na dostupném screenshotu `business-023-clean.png` nevyskytuje – chybí důkaz (viz Rozpory).

## Uživatelský průběh (kroky)
1. Podúčet s aktivním členstvím se přihlásí → Home „Přehled uživatele František Novák / Microsoft Czech Republic a.s.“ s textem „Členství CLASSIC je platné ještě 325 dní“.
2. Vidí jen dlaždice Nová nabídka a Neposouzené odpovědi (4 Odpovědi) a karty Přehled nabídek + Přehled uchazečů.
3. Pokus o dobití ActiBonů (dle textu otevření okna „Nová pro firmy dodat AB“) → hlášení, že dobrovolné kredity může dobíjet pouze administrátor účtu + informace o částce za dobití; dobití provádí administrátor.
4. Klik „Nabídky“ / „Odpovědi“ / dlaždice / karty přehledů → příslušné sekce (implikováno).
5. Změna práv podúčtu se řídí nastavením v „Právech uživatele“ (odkaz).

## Formuláře, pole a tabulky
- Žádný formulář; dlaždice (2), karty přehledů (2), hero stav členství.
- Dle textu modal „Nová pro firmy dodat AB“: hlášení o oprávnění (pouze administrátor) + částka za dobití (částka není ve screenshotu/texte specifikována).

## Pravidla a validace
- Stav: přihlášený uživatel je podúčet bez práva spravovat peněženku.
- Podúčet nemůže dobíjet ActiBony; dobití provádí pouze administrátor účtu.
- Podúčet jen vidí stav peněženky (text) – na screenshotu Home nejsou peněžní karty vůbec zobrazené.
- Práva podúčtu se řídí nastavením v „Právech uživatele“.
- Aktivní členství CLASSIC, platné ještě 325 dní.

## Navigace a vazby
- Odkaz v textu: **Práva uživatele** (`kniha muj-ucet-sUe`, stránka `prava-uzivatele`).
- Hlavička: logo → Home; user pill / hamburger → menu účtu.
- Hero: Nabídky / Odpovědi; dlaždice Nová nabídka / Neposouzené odpovědi; karty Přehled nabídek / Přehled uchazečů.
- Patička: Pro uchazeče, Obchodní podmínky, Ceník, Kontakt.
- Související: Aktivní členství – pohled administrátora, Neaktivní členství – pohled administrátora, Pozastavené členství – pohled administrátora.

## Data a entity
- Firemní účet: František Novák (`frantisek.navak`), Microsoft Czech Republic a.s.
- Členství: CLASSIC, platné ještě 325 dní, aktivní.
- Nabídky: aktivní 8, neaktivní 0, koncepty 4, zablokované 1.
- Uchazeči/odpovědi: neposouzení 4, předvybraní 30, užší výběr 12, vybraní 12; neposouzené odpovědi 4.
- Práva uživatele (podúčet): právo spravovat peněženku / dobíjet ActiBony = ne; další práva dle „Práva uživatele“.
- Peněženka: na Home skrytá (dle textu vidí jen stav peněženky – rozpor).

## Obrázky (co na nich skutečně je)
1. **Pohled uživatele bez práva dobíjet AB** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-023-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-023-clean.png – čistý render Business Home: hlavička logo ActiJobs Business + user pill `frantisek.navak` + hamburger; text „Členství CLASSIC je platné ještě 325 dní“; Přehled uživatele František Novák / Microsoft Czech Republic a.s.; tlačítka Nabídky/Odpovědi; jen 2 dlaždice (Nová nabídka, Neposouzené odpovědi 4 Odpovědi); jen 2 karty (Přehled nabídek 8/0/4/1, Přehled uchazečů 4/30/12/12); patička.
   - **Rozchází se s textem**: text popisuje okno „Nová pro firmy dodat AB“ s hlášením o dobití pouze administrátorem a částkou za dobití; screenshot žádné takové okno neobsahuje a žádnou informaci o částce neukazuje. Text také tvrdí, že podúčet „jen vidí stav peněženky“, ale na screenshotu nejsou peněžní karty ani dlaždice Dobít ActiBony vidět.

## Rozpory a otevřené otázky
- **Chybí klíčový screenshot modalu** „Nová pro firmy dodat AB“ – text ho popisuje, ale přiložený obrázek ho neobsahuje. Není jasné, kde/čím se okno otevírá (kliknutí na co, když dlaždice Dobít ActiBony na Home není?).
- **Viditelnost peněženky**: text „podúčet jen vidí stav peněženky“ vs. screenshot bez Souhrnu ActiBonů / Souhrnu placených inzercí.
- Formulace „Nová pro firmy dodat AB“ je nejasná (pravděpodobně název tlačítka/okna pro dobití ActiBonů) – chybí přesné UI labely.
- Chybí: jaké další funkce podúčet nemůže (text jen obecně „některé další funkce“), kde se nastavují práva (odkaz „Práva uživatele“), zda je rozdíl mezi „uživatelem“ a „podúčtem“.

## Poznámka pro kroková vizualizace
- `Home (aktivní členství, podúčet)` → vidí jen Nová nabídka / Neposouzené odpovědi + Přehled nabídek / Přehled uchazečů (bez Dobít ActiBony a bez peněžních karet).
- `Home (podúčet)` → [pokus o dobití ActiBonů – dle textu] → `Okno Nová pro firmy dodat AB (pouze administrátor + částka)` (chybí screenshot).
- `Home (podúčet)` → [Práva uživatele] → `Nastavení práv podúčtu` (administrátor).
- `Home (podúčet)` → [Nabídky / Odpovědi / dlaždice / karty].
- Srovnávací větev: `Home (admin)` (má Dobít ActiBony + peněžní karty) vs. `Home (podúčet)` (nemá).

## Tooling potřeba v Atrium
- Role podúčtu a práva řízená „Právy uživatele“; podmíněné skrývání dlaždic (Dobít ActiBony) a peněžních karet na Home.
- Knihovna modálů s hláškou o nedostatečném oprávnění k peněžence včetně částky za dobití.
- Sdílená Home komponenta pro admin/podúčet/aktivní/neaktivní/pozastavené stavy.
