# Detail inzerenta – Odpovědi

- **ID:** `admin/inzerenti-vap/detail-inzerenta-odpovedi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-odpovedi
- **Důvěryhodnost:** střední (text + 17 screenshotů/contact sheet; většina dialogů je čitelná, ale detaily jako barva vybraného bodu termínu nebo přesné ikony stavů jsou na contact sheetu drobné; text sám přiznává překlep a mockupová data)

## Shrnutí
Tab **Odpovědi** v detailu inzerenta zobrazuje odpovědi uchazečů na nabídky inzerenta. Odpovědi jsou rozdělené do stavových tabů (Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí), lze filtrovat podle nabídky/termínu inzerce, kontaktní osoby, inzertního profilu a firmy, a otevírat detail odpovědi s kontaktem, přílohami, zprávou a kartou nabídky. Otevírá se z detailu inzerenta nebo z menu Možnosti.

## Aktéři a oprávnění
- **Admin** – prohlíží odpovědi všech nabídek inzerenta, filtruje, otevírá detail odpovědi (Předchozí/Další), vidí kontaktní údaje uchazeče, přílohy a stav.
- **Inzerent / kontaktní osoba** – vlastník dat; tato obrazovka je admin varianta.
- Specifická oprávnění rolí nejsou na stránce řešena.

## Obrazovky a stavy
### 1. Výpis odpovědí – Obr. 1 (inzr-odpovedi-vypis.png)
- Header: „Logo napis“ / „Inzerenti - Detail inzerenta - Odpovědi“ / „Oznámení Odhlášení“; levé menu Dashboard, **Inzerenti**, Inzerce, Editace, Uživatelé. Breadcrumb „Inzerenti · Detail inzerenta · Odpovědi“.
- **Panel Filtry** (světle šedý pruh): label „Filtry“, select „- Vyberte nabídku nebo kontaktní osobu -“, pod ním checkbox **„Zobrazit pouze odpovědi aktivních inzerci“**.
- **Přepínač stavů:** „48 Uchazečů“ vlevo; taby s ikonami: **Neposouzení (4)** (aktivní, teal rámeček, ikona ?), **Předvybraní (48)** (hvězda), **Užší výběr (48)** (hvězda), **Vybraní (48)** (vyplněná hvězda), **Zamítnutí (48)** (ikona mínus v obdélníku).
- **Karta odpovědi:** jméno uchazeče (teal tučně; u Luboše Zajíčka je za jménem ikona oka), řádek s kalendářem „25.11.2018 08:2“ (oříznutý čas), řádek s dokumentem – název pozice, pod ním odrážka s lokalitou („• Kocourkova 456/16, Jihlava“ / „• Praha, Brno, Ostrava …“), řádek s budovou – firma (Pizza Hut / KFC / Starbucks), řádek s osobou – kontaktní osoba (Karolína Nováková), vpravo šedý štítek „2 přílohy“ (u některých karet chybí).
- **Stránkování dole:** „< 1 / 892 >“ (teal tlačítko vpravo).

### 2. Vybraní – Obr. 2 (inzr-odpovedi-vybrani.png)
- Tab **Vybraní (48)** aktivní. Pod taby **legenda**: zelená fajfka „Uchazeč nastoupil / Byl přijat“, červený křížek „Uchazeč nenastoupil / Nebyl přijat“, oranžový otazník „Zatím nerozhodnuto“.
- Stav je u karty zobrazen ikonou vpravo (u Františka Dočkala červený ×, u Veroniky Omáčkové oranžový ?, u Luboše Zajíčka zelená fajfka). U Veroniky je za názvem pozice zeleně „(Aktivní inzerce)“.

### 3. Filtr nabídky a termínu – Obr. 3 (inzr-odpovedi-filtry-termin.png)
- Panel Filtry rozšířený: label **Nabídka** + odkaz „Náhled nabídky“ (lupa) vpravo; velký select s vybranou nabídkou: „Provozní v hotelové restauraci“ / „Ferencova 156/48, Jihlava“ / řádek s ikonou budovy „Pizza Hut“, vpravo dropdown šipka a tlačítko × (vymazat); pod selectem šedý pruh s kontaktní osobou.
- Label **Termín inzerce**: select „• od 25.11.2018 07:42“ (barevný bod), pod ním „Karolina Nováková“, vpravo šipka a ×.
- Dole „3 Uchazeči“ a taby; karty zkrácené jen na jméno + datum (František Dočkal 25.11.2018 - 08:25, Veronika Omáčková 25.11.2018 - 07:40 / 2 přílohy, Luboš Zajíček 25.11.2018 - 07:15) – v tomto mockupu bez pozice/firmy.

### 4. Výběr nabídky – Obr. 4 (inzr-odpovedi-typ-nabidek.png)
- Tři varianty pole Nabídka s odkazem „Náhled nabídky“ vpravo a ×: (1) „Provozní v hotelové restauraci / Ferencova 156/48, Jihlava“, (2) „Řidič skupiny C / Praha, Středočeský kraj“, (3) „Programátor / Z domova / Online“. Každá varianta na žlutě podtrženém řádku (mockup tří stavů).

### 5. Výběr termínu – Obr. 5 (inzr-odpovedi-okno-terminu.png)
- Modal **„Termín inzerce“** s X:
  - zelený/teal bod: „od 25.11.2018 07:42“,
  - červený bod: „od 13.08.2018 09:31 - do 13.09.2018 09:31“,
  - červený bod: „od 02.03.2018 07:11 - do 02.03.2018 07:11“.
- Dle textu: zelený = aktuální, červený = ukončený termín.

### 6. Okno filtrů – Obr. 6–9
- Modal **„Filtry“** s X, taby **Nabídka** (aktivní teal), **Kontaktní osoba**, **Inzertní profil**, **Firma**, pod nimi vyhledávací input s placeholderem „Název nabídky“ (u ostatních tabů obdoba) a seznam položek (řádky s názvem a šedým podtitulkem).
  - Nabídka (Obr. 6): „Provozní v hotelové restauraci / Ferencova 156/48, Jihlava“ (mockup 8× stejná).
  - Kontaktní osoba (Obr. 7): seznam osob (mockup „František Novák“ s e-mailem/telefonem).
  - Inzertní profil (Obr. 8): „Pizza Hut“, „KFC“, „Burger King“ s podtitulkem.
  - Firma (Obr. 9): „Amrest a.s.“, „American restaurant s.r.o.“ s IČO.

### 7. Detail odpovědi – Obr. 10–16
- Modal **„Odpověď“** s X; karta se jménem uchazeče („Lenka Malá“), řádky s ikonami: **Telefon** (+420 789 456 123, ikona kopírování), **Email** (lenka.mala@seznam.cz, kopírování), **Datum odpovědi** („Před 21 minutami“), **Stav** (štítek).
- Sekce **Přílohy** (ikona): text „Přílohy budou dostupné do 12.06.2025“, řádek „Životopis“ s ikonou dokumentu, řádek s odkazem (URL Google vyhledávání v mockupu).
- Sekce **Zpráva**: text zprávy uchazeče.
- Sekce **Nabídka**: název pozice („Obchodní zástupce“), lokalita, „Částečně vyžaduje cestování“, „Převážně z domova/online“, firma „Pizza Hut“, kontaktní osoba „Vendelín Pizděč“, vpravo tarif **PLATINUM**, „zbývá 26 dní“, lupa (náhled nabídky).
- Dole tlačítka **Předchozí** (vlevo) a **Další** (vpravo).
- Stavové varianty štítků (Obr. 10–16):
  - **Neposouzený** – šedý štítek „Neposouzený“.
  - **Předvybraný** – štítek „Předvybraný“ (oranžový text na světlém podkladu).
  - **Užší výběr** – štítek „Užší výběr“.
  - **Vybraný – nastoupil / byl přijat** – štítek „Vybraný“ + zelený „Nastoupil / Byl přijat“.
  - **Vybraný – nenastoupil / nebyl přijat** – štítek „Vybraný“ + červený „Nenastoupil / Nebyl přijat“.
  - **Zamítnutý** – štítek „Zamítnutý“.
- Obr. 10 a 11 jsou duplicitní soubor (inzr-odpovedi-detail-neposouzeny.png je uveden dvakrát).

### 8. Odpovědi na jiné nabídky – Obr. 17 (inzr-odpovedi-jine-nabidky.png)
- Tri varianty zobrazení odpovědi (mockup jednoho uchazeče Lenka Malá):
  1. pouze kontakt (Lenka Malá, Telefon, Email, Datum odpovědi, Stav),
  2. kontakt + nabídka + inzerent (sekce Nabídka: Asistentka administrativy, Kocourkova 456/16, Jihlava; Inzerent: Pizza Hut, Amrest a.s.),
  3. kontakt + nabídka + inzerent + kontaktní osoba (Karolína Nováková).

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Odpovědi** → vidí panel Filtry (select nabídka/kontaktní osoba + checkbox „Zobrazit pouze odpovědi aktivních inzerci“), počet uchazečů a taby stavů s počty.
2. Přepne tab **Neposouzení / Předvybraní / Užší výběr / Vybraní / Zamítnutí** → zobrazí se odpovědi v daném stavu; u Vybraných navíc legenda stavů a ikona stavu u karty (zelená fajfka / červený křížek / oranžový otazník).
3. Zaškrtne **„Zobrazit pouze odpovědi aktivních inzerci“** → seznam se omezí na odpovědi aktivních inzercí.
4. Otevře **Filtry** (klik do selectu) → modal s taby Nabídka / Kontaktní osoba / Inzertní profil / Firma → hledá v inputu → vybere položku → panel filtrů zobrazí vybranou nabídku, odkaz **Náhled nabídky**, kontaktní osobu; vybranou nabídku lze vymazat ×.
5. Klikne na **Termín inzerce** → modal se seznamem termínů s barevnými body (zelený aktuální / červený ukončený, data od–do) → výběr termínu.
6. Klikne na **kartu odpovědi** → otevře se modal **Odpověď** s kontaktem (telefon, email s kopírováním), datem, stavem, přílohami (Životopis, odkaz, „Přílohy budou dostupné do 12.06.2025“), zprávou uchazeče a kartou nabídky (tarif, zbývá N dní, lupa).
7. V detailu odpovědi listuje **Předchozí / Další** mezi odpověďmi; klikne na lupu → náhled nabídky; klikne na telefon/email → zkopíruje hodnotu.
8. Zavře modal X → zpět na výpis odpovědí.

## Formuláře, pole a tabulky
- **Select nahoře:** „- Vyberte nabídku nebo kontaktní osobu -“ (spouští filtr dialog / výběr).
- **Checkbox:** „Zobrazit pouze odpovědi aktivních inzerci“ [sic].
- **Taby stavů:** Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí – každý s počtem; ikony: ? / ☆ / ☆ / ★ / mínus-box.
- **Filtry modal – taby:** Nabídka, Kontaktní osoba, Inzertní profil, Firma; hledání (placeholder „Název nabídky“); seznam položek.
- **Termín inzerce modal:** řádky s barevným bodem a datem od / od–do.
- **Karta odpovědi:** jméno, datum, pozice, lokalita, firma, kontaktní osoba, počet příloh; případně ikona oka u jména.
- **Detail odpovědi:** Telefon, Email, Datum odpovědi, Stav; Přílohy (Životopis, odkaz), Zpráva, Nabídka (pozice, lokalita, cestování, režim, firma, kontaktní osoba, tarif, zbývá dní, lupa); Předchozí/Další.

## Pravidla a validace
- Odpovědi se třídí do stavů **Neposouzení → Předvybraní → Užší výběr → Vybraní → Zamítnutí**.
- U stavu **Vybraní** se rozlišuje: nastoupil / byl přijat (zelená fajfka), nenastoupil / nebyl přijat (červený křížek), zatím nerozhodnuto (oranžový otazník).
- Filtrovat lze podle **nabídky (a termínu inzerce), kontaktní osoby, inzertního profilu a firmy**.
- Termín inzerce: barevný bod – zelený = aktuální, červený = ukončený.
- Přílohy mají omezenou dostupnost („Přílohy budou dostupné do 12.06.2025“).
- Mockupová data: počty 48 u všech tabů, „48 Uchazečů“, stránkování „1 / 892“, datum „25.11.2018 08:2“ (oříznuté) vs detail „Před 21 minutami“.

## Navigace a vazby
- Otevírá se z **Detail inzerenta** nebo z menu **Možnosti** inzerenta.
- Související: Detail inzerenta – Stavy, Možnosti inzerenta.
- V rámci obrazovky: modal Filtry (4 taby), modal Termín inzerce, modal Odpověď, odkaz **Náhled nabídky**.

## Data a entity
- **Odpověď (uchazeč na nabídku):** jméno, telefon, email, datum odpovědi, stav (Neposouzený, Předvybraný, Užší výběr, Vybraný + sub-stav nastoupil/nenastoupil/nerozhodnuto, Zamítnutý), přílohy (životopis, odkaz, expirace), zpráva.
- **Nabídka:** název pozice, lokalita, režim/cestování, firma, kontaktní osoba, tarif, zbývající dny.
- **Termín inzerce:** od / do, aktuální vs ukončený.
- **Inzertní profil**, **Firma**, **Kontaktní osoba** (filtry).

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – Odpovědi** — `.../2026-12/inzr-odpovedi-vypis.png` — výpis s filtrem, checkboxem, „48 Uchazečů“, taby (4/48/48/48/48), 4 karty (František Dočkal, Veronika Omáčková, Luboš Zajíček s ikonou oka, Lukáš Kolář), „2 přílohy“, stránkování 1/892. Potvrzuje text.
2. **Odpovědi – vybraní** — `.../2026-12/inzr-odpovedi-vybrani.png` — tab Vybraní + legenda (zelená fajfka / červený křížek / oranžový otazník), ikony stavů u karet, „(Aktivní inzerce)“. Potvrzuje text.
3. **Odpovědi – filtr nabídky a termínu** — `.../2026-12/inzr-odpovedi-filtry-termin.png` — panel s vybranou nabídkou (Provozní v hotelové restauraci / Ferencova 156/48, Jihlava / Pizza Hut), odkazem Náhled nabídky, polem Termín inzerce „od 25.11.2018 07:42“ + Karolina Nováková, ×; „3 Uchazeči“. Potvrzuje text.
4. **Odpovědi – výběr nabídky** — `.../2026-12/inzr-odpovedi-typ-nabidek.png` — 3 varianty pole Nabídka (Provozní v hotelové restauraci / Jihlava; Řidič skupiny C / Praha, Středočeský kraj; Programátor / Z domova / Online) s Náhled nabídky a ×. Potvrzuje text.
5. **Odpovědi – výběr termínu** — `.../2026-12/inzr-odpovedi-okno-terminu.png` — modal Termín inzerce: zelený bod od 25.11.2018 07:42; červené body od–do 13.08.–13.09.2018 a 02.03.2018. Potvrzuje text (zelený=aktuální, červený=ukončený).
6. **Filtry – nabídka** — `.../2026-12/inzr-odpovedi-filtr-nabidka.png` — modal Filtry, taby Nabídka/Kontaktní osoba/Inzertní profil/Firma, hledání „Název nabídky“, seznam nabídek. Potvrzuje text.
7. **Filtry – kontaktní osoba** — `.../2026-12/inzr-odpovedi-filtr-kontakt.png` — stejný modal, tab Kontaktní osoba, seznam osob. Potvrzuje text.
8. **Filtry – inzertní profil** — `.../2026-12/inzr-odpovedi-filtr-profil.png` — tab Inzertní profil (Pizza Hut, KFC, Burger King). Potvrzuje text.
9. **Filtry – firma** — `.../2026-12/inzr-odpovedi-filtr-firma.png` — tab Firma (Amrest a.s., American restaurant s.r.o.). Potvrzuje text.
10. **Odpověď – neposouzený** — `.../2026-12/inzr-odpovedi-detail-neposouzeny.png` — modal Odpověď (Lenka Malá, Před 21 minutami, Neposouzený, Přílohy do 12.06.2025, Životopis, URL, Zpráva, Nabídka Obchodní zástupce PLATINUM zbývá 26 dní, Předchozí/Další). Potvrzuje text.
11. **Odpověď – neposouzený (duplicita)** — `.../2026-12/inzr-odpovedi-detail-neposouzeny.png` — stejný soubor jako Obr. 10.
12. **Odpověď – předvybraný** — `.../2026-12/inzr-odpovedi-detail-predvybrany.png` — stejný modal, štítek Předvybraný. Potvrzuje text.
13. **Odpověď – užší výběr** — `.../2026-12/inzr-odpovedi-detail-uzsi-vyber.png` — štítek Užší výběr. Potvrzuje text.
14. **Odpověď – nastoupil** — `.../2026-12/inzr-odpovedi-detail-nastoupil.png` — štítek Vybraný + zelený Nastoupil / Byl přijat. Potvrzuje text.
15. **Odpověď – nenastoupil** — `.../2026-12/inzr-odpovedi-detail-nenastoupil.png` — štítek Vybraný + červený Nenastoupil / Nebyl přijat. Potvrzuje text.
16. **Odpověď – zamítnutý** — `.../2026-12/inzr-odpovedi-detail-zamitnuty.png` — štítek Zamítnutý. Potvrzuje text.
17. **Odpovědi na jiné nabídky** — `.../2026-12/inzr-odpovedi-jine-nabidky.png` — tři varianty zobrazení (kontakt; + Nabídka/Inzerent; + Kontaktní osoba). Potvrzuje text.

## Rozpory a otevřené otázky
- Text přiznává překlep v checkboxu: „Zobrazit pouze odpovědi aktivních inzerci“ (správně inzerce) – na screenshotu Obr. 1 je vidět **„Zobrazit pouze odpovědi aktivních Inzercí“** (velké I, s diakritikou), tedy mírně odlišný text než v poznámce.
- Počty u všech tabů jsou 48 (mockup) a „48 Uchazečů“ – nejde o reálná data.
- Detail odpovědi zobrazuje datum relativně („Před 21 minutami“), výpis absolutně („25.11.2018 08:2“ – oříznuté) – text sám doporučuje sjednotit.
- Obr. 10 a 11 jsou duplicitní.
- V Obr. 3 (vybraný termín) je u „od 25.11.2018 07:42“ bod, který vizuálně působí červeně, ale v modalu Obr. 5 je stejný termín se zeleným/teal bodem – může jít o barevný artefakt screenshotu; dle textu je zelený = aktuální.
- Není vysvětleno, co znamená ikona oka za jménem Luboše Zajíčka ve výpisu (pravděpodobně „zobrazeno/otevřeno“ nebo upozornění).

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → tab **Odpovědi** → `Výpis odpovědí` (panel Filtry, checkbox aktivní inzerce, „N Uchazečů“, taby Neposouzení/Předvybraní/Užší výběr/Vybraní/Zamítnutí s počty, karty odpovědí, stránkování).
- `Výpis odpovědí` → přepnutí tabu **Vybraní** → `Vybraní` (legenda + ikony stavu u karet: zelená fajfka / červený křížek / oranžový otazník).
- `Výpis odpovědí` → otevřít **Filtry** → `Modal Filtry` (taby Nabídka / Kontaktní osoba / Inzertní profil / Firma + hledání) → výběr položky → `Výpis s aplikovaným filtrem` (vybraná nabídka + odkaz Náhled nabídky + ×, termín inzerce + ×).
- `Panel Filtry` → klik **Termín inzerce** → `Modal Termín inzerce` (zelený bod = aktuální, červený = ukončený, data od/do) → výběr.
- `Karta odpovědi` → klik → `Modal Odpověď` (kontakt s kopírováním, datum, stav, Přílohy + expirace, Zpráva, karta Nabídky s tarifem a lupou) → **Předchozí / Další** mezi odpověďmi.
- Větve stavu v detailu: Neposouzený → Předvybraný → Užší výběr → Vybraný (+ Nastoupil/Byl přijat | Nenastoupil/Nebyl přijat) | Zamítnutý.

## Tooling potřeba v Atrium
- Panel filtrů s velkým selectem (nabídka + podtitulky), chipem/× pro vymazání, odkazem Náhled nabídky a selectem termínu s barevnými tečkami.
- Modaly s taby a vyhledáváním (Filtry) a seznamem voleb.
- Stavové taby s počty a ikonami, legenda stavů, štítky stavů odpovědi (šedý/oranžový/zelený/červený).
- Detailní modal odpovědi s kopírovacími ikonami, sekcemi Přílohy/Zpráva/Nabídka, kartou nabídky (tarif, expirace, lupa) a navigací Předchozí/Další.
- Vazby na dokumentaci nabídky (kniha Inzerce) a stavy inzerenta.
