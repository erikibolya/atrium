# Pozastavené členství - pohled administrátora

- **ID:** `business/predstrankapro-firmy-a-home/pozastavene-clenstvi-pohled-administratora`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pozastavene-clenstvi-pohled-administratora
- **Důvěryhodnost:** střední – čistý screenshot `business-022-clean.png` potvrzuje většinu textu, ale důvod pozastavení se v textu a na screenshotu (i v navazující knize Speciální stavy) liší.

## Shrnutí
Domovská stránka firemního účtu ve stavu **pozastavené členství** (pohled administrátora). Pozastavení je signalizováno oranžovým pillem v hlavičce (s ikonou ⓘ) a oranžovým alert pruhem s důvodem/odkazem na řešení. Statistiky i peněženka zůstávají viditelné. Pozastavení blokuje novou inzerci, ale nesmí smazat existující data.

## Aktéři a oprávnění
- Přihlášený administrátor firemního účtu (`frantisek.navak`, Microsoft Czech Republic a.s.) s pozastaveným členstvím CLASSIC.
- Systém/administrátor ActiJobs: důvod pozastavení (ověření identity firmy / neuhrazená platba dle textu).
- Odkaz „Více info“ a ⓘ → info modal s důvodem a seznamem omezených funkcí (viz `stranky-pozastavene-clenstvi-ii`).

## Obrazovky a stavy
### 1. Pozastavené členství – Home (obr. 1 – business-022-clean.png)
- **Hlavička**: logo „ActiJobs Business“; vpravo **oranžově orámovaný pill „⚠ Členství je pozastaveno“ + ikona ⓘ** (info), vedle uživatelský pill `frantisek.navak` + hamburger.
- **Hero pruh**: nahoře oranžová tečka + **„Členství CLASSIC je pozastaveno“**; nadpis **„Přehled uživatele František Novák“** / „Microsoft Czech Republic a.s.“; dvě teal tlačítka **„Nabídky“** a **„Odpovědi“**.
- **Oranžový alert pruh**: ikona trojúhelníku + titulek **„Členství CLASSIC je pozastaveno“**, pod ním text **„Ověřuje se identita vaší firmy“** a odkaz **„Více info zde“**.
- **Rychlé dlaždice** (3): Nová nabídka („Vytvořte si novou nabídku práce“); Neposouzené odpovědi („Odpovědi které čekají na zpracování“ | „4 Odpovědi“); Dobít ActiBony („Něco něco“ | „12 000 AB“).
- **Karty 2×2**:
  - **Přehled nabídek**: Aktivní nabídky 8, Neaktivní nabídky 0, Koncepty nabídek 4, Zablokované nabídky 1.
  - **Přehled uchazečů**: Neposouzení 4, Předvybraní 30, Užší výběr 12, Vybraní 12.
  - **Souhrn ActiBonů**: Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB.
  - **Souhrn placených inzercí**: SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, Celkem 10 123 523 AB.
- **Patička**: „Stan se naším fanouškem“ (FB), Pro uchazeče, Obchodní podmínky, Ceník, Kontakt; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Uživatel s pozastaveným členstvím se přihlásí → Home zobrazí oranžový pill v hlavičce a oranžový pruh „Členství CLASSIC je pozastaveno“ s důvodem a odkazem „Více info zde“.
2. Klik „Více info zde“ (nebo ⓘ v hlavičce) → info modal s důvodem pozastavení a seznamem funkcí, které nelze dočasně využívat (viz `stranky-pozastavene-clenstvi-ii`, obr. 1).
3. Statistiky a peněženka zůstávají viditelné (jen čtení).
4. Pokus o novou inzerci → blokováno hláškou „Momentálně není možné inzerovat nabídky / Členství je pozastaveno“ (viz navazující stránka).
5. Klik na dlaždice/karty (Nová nabídka, Neposouzené odpovědi, přehledy, souhrny) → příslušné sekce, ale akce vyžadující aktivní členství jsou blokované.

## Formuláře, pole a tabulky
- Žádný formulář; hero stavový text (typ + „je pozastaveno“), alert pruh (titulek + důvod + odkaz), 3 dlaždice, 4 souhrnné karty (stejné jako aktivní členství).

## Pravidla a validace
- Stav: členství je pozastaveno (CLASSIC).
- **Pozastavení musí blokovat novou inzerci, ale nesmí smazat existující data.**
- Text: důvodem je **neuhrazená platba**; screenshot: **„Ověřuje se identita vaší firmy“**; mockup v `stranky-pozastavene-clenstvi-ii` uvádí i „Opakované vulgarity ve vašich nabídkách“.
- Statistiky a peněženka zůstávají viditelné (na rozdíl od skrytí peněženky u podúčtu bez práva).
- Text: „odkazem na řešení“ → v UI „Více info zde“ + ⓘ.
- Poznámka pro vývoj: pozastavení blokuje novou inzerci, nemaže existující data.

## Navigace a vazby
- „Více info zde“ / ⓘ v hlavičce → Info modal „Členství je pozastaveno“ (důvod, seznam omezených funkcí).
- Související stránky (text): **Objednávky a faktury** (`kniha muj-ucet-sUe`, kapitola `objednavky-a-faktury`).
- Související v knize Speciální stavy: „Stránky pozastavené členství II“.
- Hlavička: logo → Home; user pill / hamburger → menu účtu.
- Hero: Nabídky / Odpovědi; dlaždice a karty → přehledy / Peněženka.
- Patička: Pro uchazeče, Obchodní podmínky, Ceník, Kontakt.

## Data a entity
- Firemní účet: František Novák (`frantisek.navak`), Microsoft Czech Republic a.s.
- Členství: CLASSIC, stav pozastaveno, důvod (ověření identity firmy / dle textu neuhrazená platba).
- Nabídky (8 aktivní, 0 neaktivní, 4 koncepty, 1 zablokovaná), uchazeči/odpovědi (4/30/12/12, neposouzené odpovědi 4).
- ActiBony (11 500 000 / 13 000 / 1 500 000 / 10 123 523 AB; dobití 12 000 AB), placené inzerce (SILVER/GOLD/PLATINUM + celkem).
- Omezené funkce (z info modalu): Inzerce nabídek, Vytvářet uživatelské účty, Upravovat uživatelské účty kromě administrátora, Přihlášení uživatelů kromě Administrátora, Úprava inzertního profilu.

## Obrázky (co na nich skutečně je)
1. **Pozastavené členství** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-022-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-022-clean.png – čistý render Business Home: hlavička s oranžovým pillem „Členství je pozastaveno ⓘ“ + user pill; hero pruh „Členství CLASSIC je pozastaveno“; nadpis Přehled uživatele František Novák / Microsoft Czech Republic a.s.; tlačítka Nabídky/Odpovědi; oranžový alert pruh „Členství CLASSIC je pozastaveno / Ověřuje se identita vaší firmy / Více info zde“; 3 dlaždice; 4 karty; patička.
   - **Rozchází se s textem**: text uvádí důvod „neuhrazená platba“; screenshot uvádí „Ověřuje se identita vaší firmy“. Text také zmiňuje „odkaz na řešení“ a související „Objednávky a faktury“, screenshot má „Více info zde“ (modal) a ⓘ.
   - **Potvrzuje**: oranžový pruh, viditelné statistiky a peněženka, pozastavený stav CLASSIC.

## Rozpory a otevřené otázky
- **Důvod pozastavení**: text „neuhrazená platba“ vs. screenshot „Ověřuje se identita vaší firmy“ vs. mockup `stranky-pozastavene-clenstvi-ii` „Opakované vulgarity ve vašich nabídkách“. Není jasné, kolik důvodů existuje a zda se zobrazují stejně.
- **Odkaz na řešení**: text odkazuje na „Objednávky a faktury“; UI má „Více info zde“ a ⓘ → info modal (kde je v mockupu fialová poznámka, že finální řešení ověření datovou schránkou/stránkou „O účtu“ ještě není rozhodnuté).
- **Starší mockup** `home.png` v knize Speciální stavy má v horním proužku „Členství CLASSIC je platné ještě 325 dní“ a jen 3 řádky v Přehledu nabídek / 3 v Přehledu uchazečů – rozpor s tímto čistým renderem (4 řádky + Zablokované).
- Není vysvětleno, jak dlouho pozastavení trvá a jak se prodlužuje členství po ověření (řešeno v info modalu druhé stránky).
- Chybí: zda administrátor vidí tlačítko na vyřešení/platbu, či jen info.

## Poznámka pro kroková vizualizace
- `Home (pozastavené členství)` → [Více info zde / ⓘ v hlavičce] → `Info modal Členství je pozastaveno` (důvod + omezené funkce) → [zavřít].
- `Home (pozastavené členství)` → [Nová nabídka / Inzerovat] → `Blokace: Momentálně není možné inzerovat nabídky`.
- `Home (pozastavené členství)` → [Dobít ActiBony] → `Modal Dobití ActiBonů (pozastavené členství, Ok)`.
- `Home (pozastavené členství)` → [Nabídky / Odpovědi / dlaždice / karty] → příslušné sekce (statistiky a peněženka viditelné).
- Větev vyřešení: `Info modal` → (budoucí) `Ověření identity / O účtu / Objednávky a faktury` → `Home (aktivní členství)`.

## Tooling potřeba v Atrium
- Stavová varianta Business Home pro pozastavené členství (oranžový pill s ⓘ a oranžový alert pruh s důvodem + odkazem).
- Datově řízený důvod pozastavení a seznam omezených funkcí.
- Info modal vázaný na hlavičkový pill i odkaz v pruhu.
- Zachování viditelných statistik a peněženky (read-only), blokace akcí vyžadujících aktivní členství.
