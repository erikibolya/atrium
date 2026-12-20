# Detail inzerenta – Stavy

- **ID:** `admin/inzerenti-vap/detail-inzerenta-stavy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-stavy
- **Důvěryhodnost:** střední – 7 screenshotů pokrývá všechny stavy účtu a text je podrobně popisuje, ale našel jsem rozpor: text tvrdí, že tlačítko „Historie“ je jen u stavu Neověřený, zatímco screenshot u stavu „Nepodařilo se ověřit“ ukazuje „Historie“ i „Možnosti“. Dále se mezi stavy mění název počítadla (Účetnictví vs Objednávky a faktury) a chybí obraz „Smazaný uživatelem“ kromě pruhu.

## Shrnutí
Detail inzerenta zobrazuje základní, kontaktní, fakturační a platební údaje účtu a počty navázaných entit. Otevírá se z výpisu kliknutím na kartu inzerenta (nebo z výsledku hledání). Skladba stránky, štítek stavu, inline akční tlačítko a dostupné akce v menu Možnosti se mění podle stavu účtu: Nedokončená registrace, Neověřený, Nepodařilo se ověřit, Ověřený, Zablokovaný, Smazaný (+ varianta Smazaný uživatelem).

## Aktéři a oprávnění
- **Přihlášený administrátor** – vidí celý detail, mění stav přes inline tlačítka (Ověřit, Odblokovat, Obnovit) a menu Možnosti, rozbaluje fakturační/platební údaje, otvírá Historie, prochází odkazy na taby.
- **Inzerent** – subjekt zobrazených dat; nemá přístup k admin detailu.
- **Nepřihlášený** – bez přístupu.

## Obrazovky a stavy
**Společný layout (všech 7 screenshotů):**
- Admin shell: top bar „Logo napis“ / „Oznámení“ / „Odhlášení“; levé menu Dashboard, Tikety, Inzerenti (aktivní teal), Inzerce, Promo kódy, Editace položek, Nastavení.
- Breadcrumb: „Inzerenti · Detail inzerenta“ (Inzerenti teal odkaz).
- Bílá karta s názvem firmy (tučný) a seznamem řádků s ikonami: „Typ firmy“, „Stát“, „Datum registrace“, „Stav účtu“ (barevný chip + případně inline tlačítko), „Členství“ (hodnota + šipka » odkaz), „ActiBony“ (hodnota + » odkaz), „Nabídky“, „Odpovědi“, „Uživatelé“, „Účetnictví“ / „Objednávky a faktury“, „Subjekty“, „Inzertní profily“. Počty jsou teal odkazy.
- Sekce „Kontaktní údaje“ (šedý pruh nadpisu): „Kontaktní osoba“, „Email“ (teal odkaz), „Telefon“.
- Sekce „Fakturační údaje“ (šedý pruh s teal čtvercovým tlačítkem „»“ vpravo; rozbalení ukáže blok adresy: název firmy, ulice, město, stát, IČO, DIČ).
- Sekce „Platební údaje“ (šedý pruh s teal čtvercovým tlačítkem „+“ vpravo; rozbalení ukáže platební účty: „Název účtu“, „Číslo účtu :“, „SWIFT :“, „IBAN :“, vpravo červená ikona koše; sbalené ukazuje růžovou kurzívu „Nevyplněno“).
- Dole centrovaně tlačítka: „⋯ Možnosti“ (bílé s teal textem) a u některých stavů oranžové „↻ Historie“. Tlačítko Možnosti otevírá menu akcí podle stavu (viz Možnosti inzerenta).

**Jednotlivé stavy:**
1. **Ověřený** (obr. 1): název `Google Czech Republic s.r.o.`; Typ firmy `Ziskový subjekt`; Stát `Česká Republika`; Datum registrace `17.01.2022`; Stav účtu chip „Ověřeno“ (tyrkysový, check) bez inline tlačítka; Členství `PREMIUM »`; ActiBony `25 600 AB »`; Nabídky `36x`; Odpovědi `480x`; Uživatelé `3x`; **Účetnictví `3x`**; Subjekty `3x`; Inzertní profily `3x`; kontakt František Novák, františek.novak@seznam.cz, telefon `-`; Fakturační údaje rozbalené (Google Czech Republic s.r.o., Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika, IČO: 27604977, DIČ: CZ27604977); Platební údaje rozbalené se **dvěma účty** (Google Czech Republic s.r.o. / Google, č. účtu 2900480379/2010, SWIFT TATBCZPPXXX, IBAN CZ1820100000002900480379, koš); dole jen „⋯ Možnosti“.
2. **Neověřený** (obr. 2): stejná firma; Stav účtu chip „Neověřený“ (oranžový, otazník) + inline tlačítko „Ověřit“; Členství `Žádné`; ActiBony `0` (bez »); Nabídky `0`; Odpovědi `0`; Uživatelé `1` (teal odkaz); **Objednávky a faktury `3x`**; Subjekty `1x`; Inzertní profily `1x`; Fakturační údaje rozbalené; Platební údaje sbalené s „Nevyplněno“; dole „↻ Historie“ (oranžové) + „⋯ Možnosti“.
3. **Nepodařilo se ověřit** (obr. 3): Stav účtu chip „Nepodařilo se ověřit“ (červený, vykřičník) + inline „Ověřit“; Členství `PREMIUM` (bez »); ActiBony `25 600 AB` (bez »); Nabídky `0`; Odpovědi `0`; Uživatelé `1x`; **Objednávky a faktury `1x`**; Subjekty `1x`; Inzertní profily `1x`; Fakturační údaje rozbalené; Platební údaje rozbalené (2 účty); dole **„↻ Historie“ (oranžové) + „⋯ Možnosti“** – rozpor s textem stránky!
4. **Nedokončená registrace** (obr. 4): místo názvu firmy `frantisek.novak@seznam.cz`; Typ firmy `Nevyplněno` (růžová kurzíva), Stát `Nevyplněno`, Datum registrace `17.01.2022`, Stav účtu chip „Nedokončená registrace“ (růžový, výstražný trojúhelník); Členství `Žádné`; ActiBony `0`; Nabídky `0`; Odpovědi `0`; Uživatelé `0`; Objednávky a faktury `0`; Subjekty `0`; Inzertní profily `0`; Kontaktní osoba `Nevyplněno`, Email `frantisek.novak@seznam.cz`, Telefon `Nevyplněno`; Fakturační údaje sbalené „Nevyplněno“; Platební údaje sbalené „Nevyplněno“; dole jen „⋯ Možnosti“.
5. **Zablokovaný** (obr. 5): Stav účtu chip „Blokovaný“ (oranžový, zámek) + inline tlačítko „Odblokovat“; data stejná jako u Ověřeného (PREMIUM, 25 600 AB, Nabídky 36x, Odpovědi 480x, Uživatelé 3x, Účetnictví 3x, Subjekty 3x, Inzertní profily 3x); Fakturační i platební rozbalené (2 účty); dole jen „⋯ Možnosti“.
6. **Smazaný** (obr. 6): nad kartou červený pruh s ikonou koše: „**Inzerent byl smazán adminem 10.03.2024**“, „Důvody smazání  naleznete zde“ (teal odkaz), „Zbývá **8 dní** do definitivního smazání“; Stav účtu chip „Smazaný“ (růžovo-červený, koš) + inline tlačítko „Obnovit“; data stejná jako u Ověřeného (PREMIUM, 25 600 AB, Nabídky 36x, Odpovědi 480x, Uživatelé 3x, Účetnictví 3x, Subjekty 3x, Inzertní profily 3x); Fakturační i platební rozbalené; dole jen „⋯ Možnosti“.
7. **Smazaný uživatelem** (obr. 7 – jen výřez pruhu): červený pruh „**Inzerent byl smazán uživatelem 10.03.2024**“ / „Zbývá **8 dní** do definitivního smazání“; **chybí odkaz „Důvody smazání naleznete zde“** (oproti smazání adminem). Zbytek detailu není na tomto obrázku zachycen, text říká, že jde o variantu pruhu.

## Uživatelský průběh (kroky)
1. Admin na výpisu (nebo ve výsledku hledání) klikne na kartu inzerenta → otevře se „Inzerenti · Detail inzerenta“ ve stavu účtu daného inzerenta (jeden ze 6 stavů; větev podle stavu).
2. Admin může rozbalit/sbalit „Fakturační údaje“ (tlačítko ») a „Platební údaje“ (tlačítko +) – obsah se zobrazí/skryje („Nevyplněno“ u prázdných).
3. Admin klikne na teal počítadlo (Nabídky, Odpovědi, Uživatelé/Účetnictví/Objednávky a faktury, Subjekty, Inzertní profily) → přejde na příslušný tab detailu (na této stránce nejsou screenshoty tabů).
4. Admin klikne na „Členství“ / „ActiBony“ (šipka ») → přejde na tab Členství / ActiBony (viz samostatné stránky).
5. **Stav Neověřený / Nepodařilo se ověřit:** admin klikne na inline „Ověřit“ (nebo akci „Ověřit účet“ v menu Možnosti) → ověření účtu (výsledný stav Ověřený – logicky, potvrzení není na stránce doloženo).
6. **Stav Zablokovaný:** admin klikne na inline „Odblokovat“ nebo „Možnosti → Odblokovat inzerenta“ → odblokování (výsledný stav Ověřený/Neověřený – není doloženo).
7. **Stav Smazaný:** admin klikne na inline „Obnovit“ nebo „Možnosti → Obnovit inzerenta“ → obnovení účtu (výsledný stav – není doloženo); klik na „Důvody smazání naleznete zde“ → dialog Důvod smazání (viz Smazaní inzerenti).
8. **Stav Neověřený / Nepodařilo se ověřit (Historie):** admin klikne na „Historie“ → historie účtu (obsah není na stránce doložen).
9. Admin klikne na „⋯ Možnosti“ → otevře se menu Možnosti s položkami podle stavu účtu (viz Možnosti inzerenta).
10. Admin klikne na „Inzerenti“ v breadcrumbu → zpět na výpis.

## Formuláře, pole a tabulky
Tabulka řádků v kartě detailu (label – hodnota – chování):
- Typ firmy – text / „Nevyplněno“ (u nedokončené registrace).
- Stát – text / „Nevyplněno“.
- Datum registrace – datum `DD.MM.YYYY`.
- Stav účtu – barevný chip s ikonou + inline akční tlačítko (Ověřit / Odblokovat / Obnovit) podle stavu. Bez tlačítka u Ověřeného a Nedokončené registrace.
- Členství – hodnota (PREMIUM / Žádné), případně odkaz » na tab Členství.
- ActiBony – hodnota (25 600 AB / 0), případně odkaz » na tab ActiBony.
- Nabídky, Odpovědi, Uživatelé, Účetnictví (u Ověřeného/Zablokovaného/Smazaného) nebo Objednávky a faktury (u Neověřeného/Nepodařilo se ověřit/Nedokončené registrace), Subjekty, Inzertní profily – počty s „x“ (nebo 0), teal odkazy.
- Kontaktní údaje: Kontaktní osoba, Email (odkaz), Telefon (`-` když chybí).
- Fakturační údaje: název firmy, ulice, město, stát, IČO: …, DIČ: …; sbalitelné (»).
- Platební údaje: seznam účtů (Název účtu, Číslo účtu, SWIFT, IBAN, tlačítko koš), sbalitelné (+), prázdné = „Nevyplněno“.
- Patička: „⋯ Možnosti“ vždy; „↻ Historie“ jen u některých stavů (viz rozpor).

## Pravidla a validace
- Stavy účtu: Nedokončená registrace, Neověřený (neověřená identita před první platbou – identitu ověřujeme dle první offline platby nebo tiketem), Nepodařilo se ověřit, Ověřený, Zablokovaný, Smazaný.
- Záložky a dostupné akce se mění podle stavu účtu.
- Sekce Fakturační údaje a Platební údaje se rozbalují šipkou (») nebo plusem (+); prázdné = „Nevyplněno“ (u Nedokončené registrace a Neověřeného platební údaje).
- Počty u Nabídek, Odpovědí, Uživatelů, Účetnictví/Objednávek a faktur, Subjektů a Inzertních profilů jsou odkazy do příslušných tabů detailu.
- Tlačítko Možnosti otevírá menu akcí podle stavu účtu (viz Možnosti inzerenta).
- Smazaný účet: lhůta do definitivního smazání („Zbývá 8 dní…“), rozlišení admin vs uživatel; admin varianta má odkaz na důvody smazání, uživatelská ne.
- Zablokovaný účet si drží data jako ověřený (PREMIUM, 25 600 AB, 36 nabídek, 480 odpovědí atd.).
- Z textu: „Tlačítko Historie je v podkladech pouze u stavu Neověřený; u ostatních stavů chybí“ – viz rozpor (screenshot Nepodařilo se ověřit ho má).

## Navigace a vazby
- Otevírá se z **Inzerenti – Výpis** kliknutím na kartu inzerenta (a z **Inzerenti – Hledání** kliknutím na výsledek).
- Odkazy: **Možnosti inzerenta** (tlačítko Možnosti), **Detail inzerenta – ActiBony** (počítadlo/šipka), **Detail inzerenta – Členství** (šipka), taby Nabídky/Odpovědi/Uživatelé/Objednávky a faktury/Subjekty/Inzertní profily (nejsou na této stránce jako samostatné screenshoty), **Inzerenti – Smazaní inzerenti** (dialog Důvod smazání z odkazu v pruhu), **Inzerenti – Blokovaní inzerenti**, Detail inzerenta – Fakturační údaje.
- Breadcrumb „Inzerenti“ → výpis.
- Externí/systémové: Historie účtu, inline akce Ověřit/Odblokovat/Obnovit.

## Data a entity
- **Inzerent/firma:** název (nebo e-mail u nedokončené registrace), typ firmy, stát, datum registrace, stav účtu, kontaktní osoba, e-mail, telefon.
- **Členství:** typ (PREMIUM / Žádné), odkaz na tab Členství.
- **ActiBony:** zůstatek (25 600 AB / 0), odkaz na tab ActiBony.
- **Počty entit:** Nabídky, Odpovědi, Uživatelé, Účetnictví / Objednávky a faktury, Subjekty, Inzertní profily.
- **Fakturační údaje:** firma, adresa, IČO, DIČ.
- **Platební údaje:** seznam bankovních účtů (název účtu, číslo účtu, SWIFT, IBAN), možnost smazat účet (koš).
- **Smazání/blokace:** kdo smazal (admin/uživatel), datum, zbývající dny, důvody; u blokace datum + důvody.

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Detail inzerenta – ověřený** – `inzr-stav-overeny.png` – celý detail Google Czech Republic s.r.o., chip Ověřeno, Členství PREMIUM », ActiBony 25 600 AB », Nabídky 36x, Odpovědi 480x, Uživatelé 3x, Účetnictví 3x, Subjekty 3x, Inzertní profily 3x; Kontaktní údaje; rozbalené Fakturační údaje (Platnéřská 191/6, 110 00 Praha 1 - Staré město, IČO 27604977, DIČ CZ27604977); rozbalené Platební údaje se 2 účty (…2900480379/2010, IBAN CZ1820100000002900480379); dole jen „⋯ Možnosti“. Potvrzuje text.
2. **Detail inzerenta – neověřený** – `inzr-stav-neovereny.png` – chip Neověřený (oranžový) + tlačítko Ověřit; Členství Žádné, ActiBony 0, Nabídky 0, Odpovědi 0, Uživatelé 1, **Objednávky a faktury 3x**, Subjekty 1x, Inzertní profily 1x; Fakturační údaje rozbalené; Platební údaje sbalené s „Nevyplněno“; dole „↻ Historie“ + „⋯ Možnosti“. Potvrzuje text. Pozn.: název počítadla je „Objednávky a faktury“ (text ho v seznamu stavů uvádí správně).
3. **Detail inzerenta – nepodařilo se ověřit** – `inzr-stav-nepodarilo.png` – chip Nepodařilo se ověřit (červený) + tlačítko Ověřit; Členství PREMIUM (bez »), ActiBony 25 600 AB (bez »), Nabídky 0, Odpovědi 0, Uživatelé 1x, Objednávky a faktury 1x, Subjekty 1x, Inzertní profily 1x; Fakturační i platební údaje rozbalené (2 účty); dole **„↻ Historie“ + „⋯ Možnosti“**. **Rozchází se s textem** – text říká „Dole je tlačítko Možnosti“ a „Historie je pouze u stavu Neověřený“.
4. **Detail inzerenta – nedokončená registrace** – `inzr-stav-nedokoncena.png` – místo firmy e-mail frantisek.novak@seznam.cz; Typ firmy Nevyplněno, Stát Nevyplněno, Datum registrace 17.01.2022, chip Nedokončená registrace (růžový); Členství Žádné, všechny počty 0 (Uživatelé 0, Objednávky a faktury 0, Subjekty 0, Inzertní profily 0); Kontaktní osoba Nevyplněno, Email vyplněný, Telefon Nevyplněno; Fakturační i platební údaje sbalené „Nevyplněno“; dole jen „⋯ Možnosti“. Potvrzuje text.
5. **Detail inzerenta – zablokovaný** – `inzr-stav-zablokovany.png` – chip Blokovaný (oranžový) + tlačítko Odblokovat; data jako ověřený (PREMIUM, 25 600 AB, Nabídky 36x, Odpovědi 480x, Uživatelé 3x, Účetnictví 3x, Subjekty 3x, Inzertní profily 3x); Fakturační i platební rozbalené; dole jen „⋯ Možnosti“. Potvrzuje text.
6. **Detail inzerenta – smazaný** – `inzr-stav-smazany.png` – nahoře červený pruh „Inzerent byl smazán adminem 10.03.2024 / Důvody smazání naleznete zde / Zbývá 8 dní do definitivního smazání“; chip Smazaný + tlačítko Obnovit; data jako ověřený; Fakturační i platební rozbalené; dole jen „⋯ Možnosti“. Potvrzuje text.
7. **Detail inzerenta – smazán uživatelem** – `inzr-stav-smazany-uzivatelem.png` – výřez červeného pruhu „Inzerent byl smazán uživatelem 10.03.2024 / Zbývá 8 dní do definitivního smazání“ bez odkazu na důvody. Potvrzuje text (varianta pruhu); zbytek detailu na obrázku není.

## Rozpory a otevřené otázky
- **Tlačítko „Historie“:** text i jeden z odstavců tvrdí, že je jen u stavu Neověřený, ale screenshot „Nepodařilo se ověřit“ (obr. 3) jasně ukazuje oranžové „Historie“ vedle „Možnosti“. Text u stavu Nepodařilo se ověřit navíc říká „Dole je tlačítko Možnosti“ a Historie nezmiňuje.
- **Název počítadla:** u Ověřeného/Zablokovaného/Smazaného je „Účetnictví“, u Neověřeného/Nepodařilo se ověřit/Nedokončené registrace „Objednávky a faktury“ – může být záměr (jiná dostupná entita podle stavu), nebo terminologická nekonzistence; text to nijak nevysvětluje.
- **Šipky » u Členství/ActiBony:** u Ověřeného, Zablokovaného a Smazaného mají hodnoty „PREMIUM »“ a „25 600 AB »“, ale u Nepodařilo se ověřit „PREMIUM“ a „25 600 AB“ bez šipky (i když v menu Možnosti jsou dostupné). U Neověřeného je „Žádné“/„0“ bez šipky. Není jasné, zda jde o mockup nekonzistenci.
- **Smazaný uživatelem:** screenshot je jen výřez pruhu, chybí celý detail (chip, tlačítko Obnovit?, data, Možnosti) – nelze potvrdit, že je zbytek stejný jako u Smazaný.
- **Text u Smazaný říká „Data jsou stejná jako u ověřeného účtu“** – screenshot to potvrzuje; u „Smazaný uživatelem“ to text neříká.
- **Chybí výsledné stavy inline akcí** (Ověřit / Odblokovat / Obnovit) – nejsou doložené potvrzení, změna chipu ani e-mail.
- **Chybí obsah tlačítka Historie, tabů Nabídky/Odpovědi/Uživatelé/Subjekty/Inzertní profily** a vysvětlení, proč jsou některé počty bez odkazu (0 obyčejně, 1x/3x teal odkazy).
- **Koš u platebních účtů** naznačuje mazání účtu, ale není doloženo potvrzení ani oprávnění.
- **„Ziskový subjekt“ / „Česká Republika“** – mockup hodnoty, ne číselníky.

## Poznámka pro krokovou vizualizaci
- `Inzerenti – Výpis` / `Hledání – výsledek` → klik karta inzerenta → `Detail inzerenta – <stav>` (rozcestník podle `Stav účtu`).
- Uvnitř detailu: rozbal/sbal `Fakturační údaje` (») a `Platební údaje` (+) → expanded/collapsed (`Nevyplněno`); klik na počty (`Nabídky`, `Odpovědi`, `Uživatelé`/`Účetnictví`/`Objednávky a faktury`, `Subjekty`, `Inzertní profily`) → příslušný tab; klik `Členství »` / `ActiBony »` → tab Členství / ActiBony.
- Stavové větve detailu:
  - `Nedokončená registrace`: chip růžový, vše „Nevyplněno“, počty 0, jen `⋯ Možnosti`.
  - `Neověřený`: chip oranžový + `Ověřit`, Žádné/0, Objednávky a faktury 3x, platební „Nevyplněno“, `Historie` + `Možnosti`.
  - `Nepodařilo se ověřit`: chip červený + `Ověřit`, PREMIUM/25 600 AB/0, Objednávky a faktury 1x, platební rozbalené, `Historie` + `Možnosti` (rozpor s textem).
  - `Ověřený`: chip tyrkysový (bez tlačítka), PREMIUM/25 600 AB, 36x/480x/3x/3x/3x/3x, `Možnosti`.
  - `Zablokovaný`: chip oranžový + `Odblokovat`, data jako ověřený, `Možnosti`.
  - `Smazaný`: červený pruh (admin, odkaz na důvody, zbývá 8 dní) + chip Smazaný + `Obnovit`, data jako ověřený, `Možnosti`.
  - `Smazaný uživatelem`: červený pruh bez odkazu na důvody.
- Akce: `Ověřit` / `Ověřit účet`, `Odblokovat` / `Odblokovat inzerenta`, `Obnovit` / `Obnovit inzerenta` → cílový stav (nedoloženo, označit jako otevřené).
- `⋯ Možnosti` → menu Možnosti inzerenta (viz stránka Možnosti inzerenta).
- `Důvody smazání naleznete zde` → dialog Důvod smazání (viz Smazaní inzerenti).

## Tooling potřeba v Atrium
- Detailová karta entity s definicí řádků podle stavu (stavy účtu jako stavový automat: Nedokončená registrace, Neověřený, Nepodařilo se ověřit, Ověřený, Zablokovaný, Smazaný + varianta Smazaný uživatelem).
- Barevné stavové chipy s ikonou + inline akční tlačítko vedle chipu, podmíněná patička (Možnosti vždy, Historie podle stavu – s vyznačením rozporu).
- Collapsible sekce (Fakturační údaje s », Platební údaje s +) a seznam bankovních účtů s košem, fallback „Nevyplněno“ růžovou kurzívou.
- Klikací počty (odkazy na taby) a šipky » na Členství/ActiBony, horní banner pro smazaný účet (kdo, datum, odkaz na důvody, zbývající dny).
- Vazba na menu Možnosti a taby detailu; model „Nevyplněno“ hodnot.
