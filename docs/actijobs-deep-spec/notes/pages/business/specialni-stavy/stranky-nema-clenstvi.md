# Stránky nemá členství

- **ID:** `business/specialni-stavy/stranky-nema-clenstvi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-nema-clenstvi
- **Důvěryhodnost:** střední – jde o starší Balsamiq mockupy (2015, „A Web Page“, `http://www.actijobs.cz`) s poznámkami a AI shrnutím; text i screenshoty popisují stejné stavy, ale v několika detailech se rozcházejí (text tlačítek, práva k logu, hlavička s Přihlášení/Registrace).

## Shrnutí
Sada mockupů speciálních stavů firemního (Business) portálu ActiJobs pro případ, kdy přihlášený uživatel/účet **nemá aktivní členství**. Pokrývá blokaci inzerce a zvýhodnění, blokaci dobití ActiBonů, správu uživatelů, inzertní profil, domovskou stránku účtu a mobilní variantu hlavičky/menu. Ve všech případech systém místo akce zobrazí chybový stav s výzvou k nákupu/objednání členství.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (mockup `frantisek.navak`) účtu bez aktivního členství: vidí běžné stránky účtu, ale akce vyžadující členství jsou zablokované (inzerce, dobití ActiBonů, přidání uživatele, úprava inzertního profilu, nákup členství dle stavu).
- Administrátor účtu: v mocku vystupuje stejný uživatel; práva admina vs. běžného uživatele nejsou v této stránce explicitně rozlišena (mockup uživatelé mají role Administrátor / Neaktivní členství).
- Veřejnost / nepřihlášený: stránky nejsou pro něj; hlavička mockupů ale chybně zobrazuje odkazy „Přihlášení“, „Registrace“, „Pro firmy“ (zřejmě sdílená veřejná hlavička/patička).

## Obrazovky a stavy
### 1. Inzerovat – neaktivní členství (obr. 1)
- Bílá stránka s breadcrumbem `ActiJobs - Nabídka - Inzerovat`.
- Hlavička: logo „ActiJobs Business“; vpravo červeně orámovaný pill s výstražnou ikonou **„Členství je neaktivní“** + ikona košíku, vedle pill uživatele `frantisek.navak` s hamburgerem.
- Střed obrazovky: velká světle červená kruhová ikona s červeným křížkem; nadpis **„Momentálně není možné inzerovat“**; podtitul „Nemáte aktivní členství“; tyrkysové tlačítko **„Přejít na nákup členství“**.
- Žlutá poznámka tvůrce: „Když klikne uživatel na odkaz této stránky a nemá členství“.
- Patička: zelené tlačítko „Pro firmy“ + odkazy Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“ a logo ActiUnit. Uprostřed „Stan se naším fanouškem“ (FB).

### 2. Peněženka + modal „Dobití ActiBonů“ (obr. 2)
- Pozadí (ztmavené): nadpis „Aktuální zůstatek v peněžence je 1 000 326 AB“, tlačítko „+ Koupit ActiBony“ (teal), karta **Souhrn ActiBonů** (Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB), seznam **Transakce** (Nákup ActiBonů, Inzerce SILVER, ActiBony ke členství…, datum 01.03.2024 - 06:30, +/− 3 000 AB) s tlačítkem „Zobrazit vše“; sekce Transakce je v mockupu nakreslená dvakrát (duplicita).
- Modal bílý, zaoblený, vpravo nahoře X: titulek **„Dobití ActiBonů“**, červený kruh s křížkem, text **„Momentálně není možné dobit ActiBony, protože nemáte aktivní členství“**, dole dvě tlačítka: „Zrušit“ (bílé s rámečkem) a **„Objednat členství“** (teal).
- Hlavička nese červený pill „Členství je neaktivní“ + košík.

### 3. Uživatelé (obr. 3 – tři obrazovky v jednom obrázku)
- **Přehled uživatelů**: breadcrumb `ActiJobs - Účet společnosti - Uživatelé`, nadpis „Přehled uživatelů a jejich práv“, podtitul „Každý uživatel je zároveň kontaktní osoba, která se přidává k nabídce“, teal tlačítko „+ Přidat uživatele“.
- Seznam: Vincent Šéfík (badge „Administrátor“ fialový), Norbert Makaví (badge „Neaktivní členství“), František Manažírek („Neaktivní členství“), Helmut Arbeit („Neaktivní členství“).
- **Modal „Přidat uživatele“**: X, červený křížek, „Momentálně není možné přidat uživatele, protože nemáte aktivní členství“, tlačítka „Zrušit“ + „Objednat členství“.
- **Detail uživatele** (Martina Tahavá): pole Email, Telefon, Datum registrace 22.05.2022, Stav = badge „Neaktivní členství“; sekce **Práva** s checklistem: ✓ Může utrácet ActiBony; ✗ Může prohlížet historii objednávek; ✗ Může spravovat inzerce všech uživatelů; ✗ Může spravovat odpovědi všech uživatelů; ✗ Může zobrazovat odpovědi všech uživatelů; dole tlačítko „••• Možnosti“.
- **Modal „Možnosti“**: Upravit základní údaje („Možné pouze s aktivním členstvím“), Upravit práva („Možné pouze s aktivním členstvím“), Deaktivovat uživatele („Možné pouze s aktivním členstvím“), Smazat uživatele (bez poznámky).

### 4. Modal „Inzerce nabídky“ (obr. 4)
- Titulek obrázku v Balsamiq: „Okno z nabídek - Nemůže koupit ActiBony“ (název je zavádějící, jde o inzerci).
- Bílý modal **„Inzerce nabídky“** s X, červeným křížem, textem **„Momentálně není možné inzerovat nabídku, protože nemáte aktivní členství“**, tlačítky **„Zpět“** (bílé) a **„Objednat členství“** (teal).

### 5. Inzertní profil (obr. 5 – obrazovka + modal Možnosti)
- Breadcrumb `ActiJobs - Účet společnosti - Inzertní profil`; karta „Amrest a.s.“.
- Blok loga: obrázek AmRest, tlačítka tužka (edit) a koš (smazat); **Zobrazení loga**: „V detailu inzerenta ✓“, „V inzerátu ✗“, „Jako významný zaměstnavatel ✗“.
- **Základní údaje**: Název profilu Amrest a.s., Firma Amrest a.s., Typ profilu Přímý zaměstnavatel, Počet zaměstnanců 1 000 - 1 500, Obory Gastronomie. Dole tlačítko „••• Možnosti“ (šipka na modal).
- **Modal „Možnosti“**: Logo / „Úprava loga“ (bez zámku); Firma / „Možné pouze s aktivním členstvím“ + žlutá poznámka „Upgrade“; Název profilu / „Možné pouze s aktivním členstvím“; Další údaje / „Typ profilu, počet zaměstnanců a obory činností“ (šipka vpravo).
- Hlavička: červený pill „Členství je neaktivní“ + košík, uživatel `frantisek.navak`.

### 6. Home – neaktivní členství (obr. 6)
- Horní proužek: červená tečka + **„Členství CLASSIC vypršelo 23.07.2025 v 1:59“**.
- Nadpis **„Přehled uživatele František Novák“**, podtitul „Microsoft Czech Republic a.s.“, dvě velká teal tlačítka **„Nabídky“** a **„Odpovědi“**.
- Červený alert pruh: výstražná ikona **„Členství je neaktivní“** + vpravo teal tlačítko s košíkem **„Koupit členství“** (samostatná poznámka vpravo tento pruh zvětšuje).
- Rychlé dlaždice: Nová nabídka („Vytvořte si novou nabídku práce“); Neposouzené odpovědi („Odpovědi které čekají na zpracování“, „4 Odpovědi“); Dobít ActiBony („Něco něco“, „12 000 AB“).
- Karty 2×2: **Přehled nabídek** (Aktivní nabídky 8, Neaktivní nabídky 0, Koncepty nabídek 4, Zablokované nabídky 1), **Přehled uchazečů** (Neposouzení 4, Předvybraní 30, Užší výběr 12, Vybraní 12), **Souhrn ActiBonů** (Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB), **Souhrn placených inzercí** (SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, Celkem 10 123 523 AB).
- Patička: „Stan se naším fanouškem“, Pro uchazeče, Obchodní podmínky, Ceník, Kontakt, Copyright, ActiUnit.

### 7. Řešení v mobilu (obr. 7)
- Hlavička desktop: červený pill „Členství je neaktivní“ + košík, pill `frantisek.navak` s hamburgerem; varianty mobilní hlavičky: sdružený pill „⚠ Členství je neaktivní | 👤 frantisek.navak | ☰“ s červeným badge „26“, dále varianta se zvonkem (badge 26) a hamburgerem, variace s oranžovým trojúhelníkem místo osoby.
- **Mobilní menu** (drawer): hlavička „Menu / frantisek.novak“ + X; řádky: „⚠ Členství je neaktivní ⓘ“ (červeně), Hlavní přehled, Nabídky, Odpovědi (magenta badge **„323 neposouzených“**), Můj účet, Pro uchazeče (chevron), sekce „Rychlý přístup“: Přidat nabídku, Dobít ActiBony; dole přepínač „CS“ s vlajkou a tlačítko „Odhlásit“.

## Uživatelský průběh (kroky)
1. Uživatel bez aktivního členství klikne na odkaz/stránku Inzerovat → místo formuláře se zobrazí stav „Momentálně není možné inzerovat / Nemáte aktivní členství“ → tlačítko „Přejít na nákup členství“ vede na nákup členství.
2. Uživatel otevře Peněženku a klikne na „+ Koupit ActiBony“ (dobití) → otevře se modal „Dobití ActiBonů“ s hláškou „…protože nemáte aktivní členství“ → „Zrušit“ modal zavře, „Objednat členství“ vede k objednání členství.
3. Uživatel v Nabídkách klikne na Inzerci nabídky → modal „Inzerce nabídky“ s hláškou „Momentálně není možné inzerovat nabídku, protože nemáte aktivní členství“ → „Zpět“ zavře modal, „Objednat členství“ vede k objednání členství.
4. Uživatel otevře Uživatelé → klikne „+ Přidat uživatele“ → modal s hláškou „…protože nemáte aktivní členství“ → Zrušit / Objednat členství.
5. Uživatel otevře Detail uživatele → „••• Možnosti“ → položky Upravit základní údaje / Upravit práva / Deaktivovat uživatele jsou označeny „Možné pouze s aktivním členstvím“ (akce nedostupné).
6. Uživatel otevře Inzertní profil → „••• Možnosti“ → Firma a Název profilu „Možné pouze s aktivním členstvím“ (u Firmy akce „Upgrade“); Logo je v tomto mockupu editovatelné (rozpor s pravidlem).
7. Uživatel na Home vidí červený pruh „Členství je neaktivní“ a tlačítko „Koupit členství“ → vede k nákupu členství.
8. Na mobilu uživatel otevře hamburger menu → vidí stav „Členství je neaktivní“ a položky menu včetně rychlého přístupu (Přidat nabídku, Dobít ActiBony).

## Formuláře, pole a tabulky
- **Tabulka Souhrn ActiBonů**: Zakoupených, Získaných, Využitých, Zůstatek (hodnoty v AB).
- **Tabulka Souhrn placených inzercí**: SILVER, GOLD, PLATINUM, Celkem (AB).
- **Seznam Transakce**: název transakce, datum/čas, částka ± AB, tlačítko „Zobrazit vše“.
- **Přehled uživatelů**: jméno, e-mail, telefon, badge role/stavu (Administrátor / Neaktivní členství).
- **Detail uživatele**: Email, Telefon, Datum registrace, Stav, Práva (checklist ✓/✗), Možnosti.
- **Inzertní profil**: Název profilu, Firma, Typ profilu, Počet zaměstnanců, Obory, Zobrazení loga (V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel).
- **Home karty**: Přehled nabídek, Přehled uchazečů, Souhrn ActiBonů, Souhrn placených inzercí (viz výše).
- **Modaly**: „Dobití ActiBonů“ (Zrušit / Objednat členství), „Přidat uživatele“ (Zrušit / Objednat členství), „Inzerce nabídky“ (Zpět / Objednat členství), „Možnosti“ (4 řádky s poznámkami), mobilní „Menu“.

## Pravidla a validace
- Bez aktivního členství nelze: inzerovat nabídku, dobít ActiBony, přidat uživatele, upravovat vybrané části inzertního profilu (Firma, Název profilu; text tvrdí celý profil včetně loga), upravit práva / deaktivovat uživatele (v detailu uživatele).
- Text pravidla: „Systém zobrazuje výzvu k nákupu členství v místech, kde je členství vyžadováno.“
- Stav je signalizován dvakrát: pill v hlavičce „Členství je neaktivní“ (+ košík) a banner/pruh na Home „Členství je neaktivní“ s tlačítkem „Koupit členství“.
- Na Home je uvedeno „Členství CLASSIC vypršelo 23.07.2025 v 1:59“ (expirace členství = neaktivní stav).
- V právu uživatele jsou neaktivní (✗) práva na cizí inzerci/odpovědi a historii objednávek; aktivní zůstává „Může utrácet ActiBony“.
- Otevřené otázky dle textu: přesné texty tlačítek ve všech jazycích, rozdíly mezi typy členství, zda jsou některé akce dostupné i bez členství (např. prohlížení).

## Navigace a vazby
- Na nákup/objednání členství: tlačítka „Přejít na nákup členství“, „Objednat členství“, „Koupit členství“ (cíl = nákup členství / Nákup služeb).
- Z Home dlaždice „Dobít ActiBony“ → Peněženka; „Nová nabídka“ → inzerce; „Neposouzené odpovědi“ → Odpovědi; karty přehledů → příslušné seznamy.
- Z uživatelů: „+ Přidat uživatele“, řádek uživatele → Detail uživatele → Možnosti.
- Z inzertního profilu: „••• Možnosti“ → Logo / Firma (Upgrade) / Název profilu / Další údaje.
- Mobilní menu: Hlavní přehled, Nabídky, Odpovědi, Můj účet, Pro uchazeče, Přidat nabídku, Dobít ActiBony, CS, Odhlásit.
- Související stránky (kniha Speciální stavy): „Stránky pozastavené členství II“ (obdobné stavy pro pozastavené členství).

## Data a entity
- Účet společnosti (firma, IČO apod. – kontext), členství (typ CLASSIC, datum expirace, stav aktivní/neaktivní), uživatelé účtu (jméno, e-mail, telefon, datum registrace, role Administrátor, stav Neaktivní členství, práva), peněženka ActiBonů (zakoupené, získané, využité, zůstatek), transakce (typ, datum, částka), placené inzerce (SILVER/GOLD/PLATINUM, počet), nabídky (aktivní/neaktivní/koncepty/zablokované), odpovědi/uchazeči (neposouzení/předvybraní/užší výběr/vybraní), inzertní profil (název, firma, typ, počet zaměstnanců, obory, logo, zobrazení loga), notifikace (badge 26, 323 neposouzených).

## Obrázky (co na nich skutečně je)
1. **Stránka 1 – Inzerovat a zvýhodnit inzerci** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/8Dupage-001.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/8Dupage-001.jpg – Balsamiq obrazovka „Momentálně není možné inzerovat“ s tlačítkem „Přejít na nákup členství“, červený pill „Členství je neaktivní“; potvrzuje text, navíc žlutá poznámka „Když klikne uživatel na odkaz této stránky a nemá členství“.
2. **Stránka 2 – Nemůže koupit ActiBony** – `…/SI0page-002.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/SI0page-002.jpg – peněženka + modal „Dobití ActiBonů“ s hláškou o chybějícím aktivním členství, tlačítka Zrušit / Objednat členství; potvrzuje text; duplicitní sekce Transakce je artifact mockupu.
3. **Stránka 3 – Uživatelé** – `…/Htapage-003.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/Htapage-003.jpg – přehled uživatelů, modal „Přidat uživatele“, detail uživatele s právy a modal „Možnosti“; potvrzuje text.
4. **Stránka 4 – Okno z nabídek - Nemůže koupit ActiBony** – `…/CnBpage-004.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/CnBpage-004.jpg – modal „Inzerce nabídky“ s hláškou „…nemáte aktivní členství“ a tlačítky Zpět / Objednat členství; titulek obrázku je zavádějící (řeší inzerci, ne ActiBony).
5. **Stránka 5 – Inzertní profil** – `…/PeCpage-005.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/PeCpage-005.jpg – profil Amrest a.s. + modal Možnosti; rozpor s pravidlem: Logo je editovatelné („Úprava loga“), zatímco Firma/Název profilu jsou „Možné pouze s aktivním členstvím“; v mockupu je u Firmy poznámka „Upgrade“.
6. **Stránka 6 – Home** – `…/ncrpage-006.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ncrpage-006.jpg – Home „Přehled uživatele František Novák“ s červeným pruhem „Členství je neaktivní“ + „Koupit členství“, dlaždice a 4 souhrnné karty; potvrzuje text (text ale jmenuje tlačítko „Aktivovat členství“, zde je „Koupit členství“).
7. **Stránka 7 – Řešení v mobilu** – `…/AQypage-007.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/AQypage-007.jpg – varianty mobilní hlavičky a otevřené menu se stavem „Členství je neaktivní“; potvrzuje text.

## Rozpory a otevřené otázky
- **Text vs. screenshot (Home)**: textový soupis uvádí „červený pruh »Účet není aktivní« a tlačítko Aktivovat členství“ (to je ale na stránce `neaktivni-clenstvi-pohled-administratora`); zde mockupy používají „Členství je neaktivní“ / „Koupit členství“. V „Texty z Balsamiq“ se objevují oba termíny.
- **Právo upravit logo**: pravidlo „nemůže upravovat inzertní profil (logo, údaje)“ vs. obr. 5, kde je u loga „Úprava loga“ bez omezení; naopak na stránce pozastaveného členství II je logo uzamčeno „Možné pouze s aktivním členstvím“.
- **Hlavička/patička mockupů**: zobrazují „Přihlášení“, „Registrace“, „Pro firmy“ i když je uživatel přihlášený (`frantisek.navak`) a v hlavičce má stav členství – legacy Balsamiq šablona.
- **Název obr. 4** „Okno z nabídek - Nemůže koupit ActiBony“ neodpovídá obsahu (modal „Inzerce nabídky“).
- Text AI shrnutí zmiňuje menu „Jobs, Business“ a „AuLayout“, ale screenshoty ukazují logo „ActiJobs Business“, pill stavu členství a uživatelský pill s hamburgerem (bez přepínače Jobs/Business).
- Chybí: přesné texty tlačítek v jazycích, rozdíly stavů mezi typy členství, chování prohlížení bez členství, cílové URL tlačítek (jen obecně „nákup členství“).
- V mockupu peněženky je zobrazena sekce Transakce dvakrát a částka zůstatku v nadpisu (1 000 326 AB) neodpovídá kartě Zůstatek (10 123 523 AB) – mockupová data.

## Poznámka pro kroková vizualizace
Uzly/hrany:
- `Business Home (neaktivní členství)` → [klik Inzerovat / Nová nabídka] → `Blokace: Momentálně není možné inzerovat` → [Přejít na nákup členství] → `Nákup členství`.
- `Business Home (neaktivní členství)` → [Dobít ActiBony / Peněženka → + Koupit ActiBony] → `Modal Dobití ActiBonů (chyba)` → [Zrušit] → zpět na Peněženku; [Objednat členství] → `Nákup členství`.
- `Nabídky` → [Inzerce nabídky] → `Modal Inzerce nabídky (chyba)` → [Zpět] → zpět; [Objednat členství] → `Nákup členství`.
- `Uživatelé` → [Přidat uživatele] → `Modal Přidat uživatele (chyba)` → [Zrušit] / [Objednat členství].
- `Uživatelé → Detail uživatele` → [Možnosti] → `Modal Možnosti` (Upravit údaje/práva, Deaktivovat = jen s aktivním členstvím; Smazat).
- `Inzertní profil` → [Možnosti] → `Modal Možnosti` (Logo editovatelné; Firma/Název profilu jen s aktivním členstvím, Upgrade).
- `Business Home (neaktivní členství)` → [Koupit členství v banneru] → `Nákup členství`.
- `Mobil: hamburger` → `Menu (stav Členství je neaktivní, badge 323 neposouzených, Rychlý přístup Přidat nabídku / Dobít ActiBony, CS, Odhlásit)`.

## Tooling potřeba v Atrium
- Modelování více stavů členství (aktivní / neaktivní / pozastavené) jako vlastnosti účtu a odvozování stavů obrazovek (blokované akce, bannery, modaly).
- Knihovna modálových chybových stavů s variantami tlačítek (Zrušit/Objednat členství, Zpět/Objednat členství, Ok) a vazbou na nákup členství.
- Šablona Business layoutu (hlavička s user pill + hamburger, stavový pill hlavičky, breadcrumb, patička, mobilní menu drawer s badge).
- Simulace oprávnění uživatelů účtu (checklist práv ✓/✗, role Administrátor) a vazba na detail uživatele.
- Správa mock dat peněženky/transakcí a souhrnných karet pro věrné zobrazení screenshotů.
