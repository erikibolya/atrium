# ActiJobs Admin — produktová specifikace (v0.1, z poznámek knihy Admin + Zadání)

Toto je syntetizovaný popis fungování interního administračního portálu ActiJobs Admin. Vychází
z poznámek stránek knih Admin, Zadání a Otevřené body; detailní stránkové poznámky a obrazové
důkazy jsou v `notes/pages/admin/**` a `notes/pages/zadani/**`, rozpory v `CONTRADICTIONS.md`.

## 1. Účel a aktéři

- **Interní administrátor / operátor / řešitel tiketu**: přihlašuje se do Admin portálu (bez
  samoobslužné registrace), řeší tikety, spravuje inzerenty, inzerci, uchazeče, účetnictví,
  promokódy, zprávy a nastavení portálu.
- **Administrátor / účetní**: pracuje s objednávkami, doklady (PF/VF/OD), bankovními transakcemi,
  převystavením a dobropisy.
- **Administrátor / správce číselníků**: spravuje státy, banky, měny, měnové kurzy, lokalizace,
  smluvní dokumenty, profese, obory činnosti, firmy, právní formy, nabídky.
- **Firma / uchazeč**: Admin obrazovky nevidí; jejich akce (nahlášení inzerátu, žádost o schválení
  loga/názvu/fakturačních údajů, ověření identity, převzetí firmy, odblokování nabídky) vytvářejí
  **tikety** a jejich vyřízení se propisuje do Business → Události a Public chování.
- **Admin shell**: horní lišta s logem, Oznámení, Odhlášení; levé menu Dashboard, Tikety,
  Inzerenti, Uchazeči, Inzerce, Účetnictví, Promo kódy, Zprávy, Služby, Nastavení (aktivní
  položka plný tyrkysový pruh s bílým textem).

## 2. Moduly a obrazovky

### 2.1 Homepage, login a navigace
- **Homepage – login a dashboard**: přihlašovací obrazovka Admin portálu a dashboard s KPI,
  souhrny a moduly. V zadání jen dvě věty a **žádný screenshot** – dashboard je otevřený návrh,
  ne hotová specifikace (nízká důvěryhodnost).
- **Levé menu – finální podoba**: svislý seznam 10 položek v pevném pořadí, aktivní položka
  tyrkysově podbarvená, dole odděleně Uživatelé; společná navigace pro všechny admin stránky
  a rozcestníky.
- **Rozcestník Nastavení**: karty Státy, Banky, Měny, Kurzy, Lokalizace, Smluvní dokumenty,
  Hostované služby (CRON), Datové zdroje.
- **Rozcestník Datové zdroje**: Profese a kategorie, skupina Firmy (Obory činností, Firmy, Právní
  formy), Nabídky (smluvní vztahy, praxe, směnnost, vhodné i pro, vzdělání, benefity, jazyky…).
- **Rozcestník Nastavení a Datové zdroje** používají starší/novější varianty menu (v některých
  screenshotech chybí Účetnictví/Promo kódy/Nastavení a je místo toho Uživatelé) – rozpor napříč
  iteracemi.

### 2.2 Tikety
- **Obecné**: přehled interního tiketového systému – tikety vznikají z akcí uchazeče nebo
  inzerenta, Admin je zpracovává ručně a mezi stavy posílá informační e-mail. Stavy: Nevyřízené,
  Přiřazené, V řešení, Vyřízené; převzetí tiketu řešitelem, předání k řešení, zamítnutí/schválení.
- **Výpis tiketů**: 4 záložky stavů s počty, filtr chip (např. Lukáš Mára ×), tlačítko Filtry
  (SelectModal se searchbarem), ikona lupy (modal Hledání napříč stavy podle čísla tiketu, firmy/
  inzerenta, IČO, e-mailu), seznam tiketů (číslo, datum, typ události, řešitel, datum převzetí /
  v řešení / vyřízení), stránkování; modal Převzetí tiketu (Ne / Převzít).
- **Detail tiketu a typy událostí**:
  - **Nahlášený inzerát**: vzniká na Public – Detail nabídky nahlášením; Admin posoudí závažnost,
    schválí (zablokuje / smaže nabídku) nebo zamítne (ponechá zveřejněnou), případně předá
    k řešení; důvod zablokování / důvod smazání, volba Bez možnosti odblokování (smazat),
    souhrn, informační e-mail, 30denní koš.
  - **Odblokování nabídky**: žádost inzerenta o odblokování; Admin schválí (odblokuje) nebo
    zamítne (nabídka zůstane blokovaná); dvě varianty stavu (blokovaná / smazaná).
  - **Ověření identity firmy**: ruční ověření při selhání automatického ověření (název bankovního
    účtu / rejstřík); odkazy a poznámky, schválení / zamítnutí.
  - **Převzetí již zaregistrované firmy**: nárok na již registrovanou firmu; ověření oprávnění,
    nápověda (v mocku nedokončená), rozhodnutí.
  - **Schválení fakturačních údajů**: ověření nového DIČ v ARES/DPH, schválení / zamítnutí.
  - **Schválení loga** a **Schválení názvu inzertního profilu**: posouzení nového loga / názvu
    podle pravidel, náhled Námi smazané vs. Nové, důvod zamítnutí, schválení → nasazení.
  - **Zběžná kontrola loga** a **Zběžná kontrola názvu profilu**: zpětná kontrola po přidání /
    změně (nejde o blokaci účtu), projít odkazy a poznámky, případně zamítnout s důvodem.
- **Společné prvky**: Nápověda s postupem, tlačítko Zpracovat (Schválit / Zamítnout / Předat
  k řešení), potvrzovací souhrn s číslem tiketu a informačním e-mailem, výsledkový stav.
- **Rozpory**: potvrzovací modaly zamítnutí mají tlačítko „Schválit“ místo „Zamítnout“; label
  „Důvod zamítnutí nového názvu inzertního profilu“ u loga; hlavička „Odblokování loga“; dvě pole
  „Způsob schválení“; počty v záložkách vs. řádky; mock data z různých let; chybějící popis
  přechodů „Předat k řešení → znovu otevřít → Vyřízené“ na úrovni UI.

### 2.3 Inzerenti
- **Výpis**: panel Hledání (Firma, profil, IČO) + Hromadné akce; pruhy Smazaní inzerenti
  a Blokovaní inzerenti; karty inzerentů se štítky stavu (Ověřeno, Neověřeno, Nedokončená
  registrace, Nepodařilo se ověřit), stránkování.
- **Hledání**: modální okno pro vyhledání podle názvu firmy, IČO, profilu; výsledky jako karty;
  chybí stav „žádné výsledky“ (přiznáno v textu).
- **Smazaní inzerenti**: seznam označených ke smazání (koš) s datem; po omezené době (8–10 dní)
  se inzerent smaže; bez obrazu ručního/definitivního smazání a obnovení.
- **Blokovaní inzerenti**: seznam blokovaných s oranžovým pruhem a datem blokace; v běžném výpisu
  se nezobrazují; chybí obraz odblokování.
- **Hromadné akce**: menu Možnosti s akcemi pro celý portál / vybranou zemi – Prodloužit služby
  (podle výpadku nebo vlastním počtem dní + důvod) a Přidat ActiBony (hromadně podle země);
  obě mají formulář, potvrzení, výsledek a informační e-mail všem zúčastněným; rozpor: formulář
  ActiBonů ukazuje 0 AB vs. potvrzení 5 000 AB a „Členství o 183 dní“.
- **Detail inzerenta**:
  - **Stavy**: základní, kontaktní, fakturační a platební údaje, počty navázaných entit,
    tlačítko Možnosti; stavy Aktivní / Neaktivní / Blokovaný / Smazaný / Nepodařilo se ověřit;
    rozpor: text o dostupnosti Historie/Možností vs. screenshoty.
  - **Možnosti inzerenta**: položky odkazující na taby + akce podle stavu (Ověřit, Zablokovat /
    Odblokovat, Obnovit, impersonace); terminologie Zablokovat účet vs. Odblokovat inzerenta
    vs. Obnovit inzerenta; chybí potvrzení akcí a screenshot pro Nepodařilo se ověřit.
  - **Taby detailu**: Členství (bez obrázků, jen placeholder), ActiBony (souhrn Zakoupené / Získané
    / Využité / Zůstatek, souhrn placených inzercí, historie transakcí, editace AB s potvrzením),
    Subjekty (firmy pod účtem, stav ověření, fakturační subjekt), Nabídky (taby Aktivní /
    Neaktivní / Koncepty, pruhy Blokované a Smazané, karty s Možnostmi), Odpovědi (stavové taby
    Neposouzení → Předvybraní → Užší výběr → Vybraní → Zamítnutí, filtr Kontaktní osoba),
    Uživatelé (role, práva, deaktivace/aktivace), Inzertní profily, Fakturační údaje (stav ověření,
    změny ke schválení, akce Upravit), Platební údaje (přidání/smazání bankovního účtu – číslo +
    kód banky nebo IBAN), Objednávky, Doklady, Převystavení/dobropis, Výpis účtu.
  - Breadcrumb/menu v některých tabách používá „Firmy · Detail firmy“ místo „Inzerenti · Detail
    inzerenta“ – rozpor.

### 2.4 Inzerce (moderace nabídek)
- **Výpis**: panel Všechny nabídky práce + Upravit hledání, počet nabídek, řazení Podle
  relevance, karty nabídek (název, místo, cestování, firma, mzda, logo, datum, štítky tip / Horká
  nabídka); proti Public chybí hvězdička a ActiAgent.
- **Hledání**: formulář shodný s Public (profese/obory, klíčové slovo, inzerent, lokalita, mzda,
  úvazek, další filtry); počty nabídek 35 697 (Výpis) vs. 236 514 (Hledání) – rozpor.
- **Detail nabídky**: název, firma/inzerent, štítky, parametry, požadavky, benefity, popis,
  kontakt, historie a Možnosti (Odpovědi, Historie nahlášení, Odblokovat / Zablokovat).
- **Možnosti / Odpovědi / Historie nahlášení**: odpovědi uchazečů se stavovým chipem a počtem
  neposouzených; historie nahlášení profilu pro vybranou nabídku.
- **Zablokovat nabídku**: dvě větve – běžné zablokování (důvod, možnost pozdějšího odblokování)
  a zablokování bez možnosti odblokování = smazání (oranžové upozornění, koš, 30 dní); potvrzení
  se žlutým checkboxem „Potvrzuji, že chci zablokovat nabídku“, červený text „Bude odeslán
  informační email“, tlačítko Zablokovat aktivní až po zaškrtnutí.
- **Odblokovat nabídku**: modální okno, ruční odblokování dříve zablokované nabídky (záchranná
  akce), potvrzení.
- **Rozpory**: screenshoty z různých admin shellů (Inzerenti/Editace vs Firmy/Tikety), starší
  okno prohlížeče, počty a štítky nesedí, chybí obraz Odblokovat, překlepy „(smazaní) ?“,
  chybí validace prázdného důvodu.

### 2.5 Uchazeči
- **Výpis**: filtr Stát (výchozí Česká Republika) + lupa, tlačítko řazení, seznam řádků (jméno
  jako odkaz, datum registrace červeně, e-mail a telefon šedě), stránkování 1 / 892; read-only.
- **Filtry a řazení**: dialog Řazení (6 způsobů) a dialog Filtr (fulltext jméno, příjmení, e-mail,
  telefon); chybí stav bez výsledku.
- **Detail uchazeče**: breadcrumb Výpis – Detail, taby **Odpovědi** (stavové chipy Nezpracováno,
  Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem), **Uložené nabídky** (karty nabídek),
  **ActiAgenti** (uložená hledání a parametry); vše jen pro čtení.

### 2.6 Účetnictví
- **Objednávky – výpis a filtry**: taby Objednávky a faktury / Výpis účtu, přepínač státu,
  hledání Doklad („Objednávka, faktura, dobropis atp.“), počet objednávek, přepínač zobrazení,
  řazení A Z, trychtýř filtr; karty objednávek (číslo, datum, firma + IČO, částka, doklady
  PF/VF/OD, stavové štítky Zaplacená / Čeká na platbu / Zrušená / Nevrácená částka za dobropis);
  okno filtrů: Stát, Firma/IČO, Stav, Platební metoda, Datum od/do (kalendář), Položky (členství
  SOLO–MAXI, balíčky ActiBonů), Promokód.
- **Objednávky – stavy**: Čeká na platbu (online), Čeká na platbu (proforma), Zaplacená, Zaplacená
  s nezaplaceným dobropisem, Zrušená; detail objednávky s doklady a akcemi podle stavu.
- **Doklady**: okno dokladu a akce Zobrazit / PDF / ISDOC, hledání dokladu (prázdný stav
  a výsledky); rozpor: text slibuje seznam dokladů s částkami, screenshot je akční menu.
- **Převystavení a dobropis**: Možnosti dokladu – Vystavit dobropis (vrácení/snížení), Vystavit
  vrubopis (doplatek/zvýšení, jen v menu), Převystavit fakturu (aktivní/neaktivní); formulář
  dobropisu s výběrem účtu, částkou a e-mailem; výsledek „Faktura byla převystavena“; mock částky
  nesedí, tlačítko jednou „Převystavit fakturu“, jinde „Pokračovat“.
- **Výběr existujícího účtu**: dialog Výběr účtu (seznam uložených bankovních účtů) pro vrácení
  částky u dobropisu.
- **Výpis účtu – transakce**: taby Příchozí (podzáložka Ignorované) a Odchozí, lupa místo filtru,
  transakce s akcemi Přiřadit / Ignorovat; všechny 4 stavy mají identická mock data.
- **Výpis účtu – okna transakcí**: Detail transakce, hledání objednávky (prázdné / výsledky),
  potvrzení ignorování, přiřazení platby k objednávce, obnovení ignorované transakce; banner
  „Částky nesouhlasí“ u částečné úhrady; checkbox nevratnosti nezaškrtnutý, ale tlačítko aktivní.
- Duplicita: stejné stránky existují v knize `inzerenti-vap` (Účetnictví konkrétního inzerenta)
  a v knize `ucetnictvi` (globální Účetnictví); screenshoty z různých iterací.

### 2.7 Promokódy
- **Výpis**: záložky Aktivní / Ukončené s počty, filtr Všechny země, checkbox Pouze pro specifické
  firmy, tlačítko Vytvořit kód; karty kódů (kód, platnost od–do, hodnota, podmínka, typ Sleva /
  ActiBony / Na míru, firma); rozpor: záložky (4) vs. 6 karet, aktivní a ukončené screenshoty
  identické, štítek 20 % jednou ActiBony, jednou Sleva.
- **Tvorba kódu**: společná pole (Země, Typ, Název + automatické generování, Nastavení – platnost,
  hodnota, podmínka) a část Obsah podle typu: nabídka na míru, sleva podmíněná nákupem, sleva
  podmíněná balíčkem AB, nepodmíněné ActiBony; potvrzovací okna s rekapitulací (titulek „Detail
  kódu“ i pro vytvoření – rozpor); různé labely podmínky Nepodmíněně / Ne / Nepodmíněný.
- **Detail kódu**: kód, typ, datum vytvoření a platnost, hodnota, podmínka, země, firmy; Možnosti
  u aktivního (Upravit / Ukončit s potvrzením) a ukončeného kódu (jen čtení).
- **Řady kódů**: referenční formát kódu (země, období měsíc + dvojčíslí roku, typ PS = procentní
  sleva / AB = ActiBony / NM = nabídka na míru); dokumentovaný formát `…-AB-…`/`…-NM-…` neodpovídá
  kódům na screenshotech (prefix `-PS-`), „iso státu = 912“ je nejasné.
- **Přidání firmy**: výběr firem, na které se kód váže (specifické firmy).

### 2.8 Zprávy
- **Zprávy k odeslání / Odeslané zprávy**: taby, tlačítko Nová zpráva, seznam zpráv s poslední
  úpravou a příjemci (Firmám / Uchazečům), detail s náhledem e-mailu a akcemi Upravit / Odeslat.
- **Nová zpráva**: dialog s názvem zprávy / předmětem e-mailu, potvrzení Vytvořit; po vytvoření
  výzva Vyplnit zprávu.
- **Editor zpráv**: skládání obsahu z bloků Text, Rich text, Seznam, Kód, Tlačítko; pole Nadpis
  e-mailu; náhled e-mailu s hlavičkou ActiJobs.
- **Odeslání zprávy**: výběr příjemců (Firma / Uchazeč) → potvrzení „Opravdu si přejete odeslat
  tuto zprávu?“ s počty zpráv → checkbox „Uvědomuji si že pokud zprávu odešlu je to nevratná
  akce“ → tlačítko Odeslat aktivní až po zaškrtnutí → výsledek „Tato zpráva byla úspěšně odeslána.“
- Otevřený bod: mazání / odvolání zprávy před odesláním není dořešené.

### 2.9 Nastavení — Státy
- **Výpis států** a **Detail státu**: seznam států s vlajkou a názvem (Česká republika, Slovensko),
  tlačítko Přidat stát; detail obsahuje sekce:
  - **Bankovní údaje**, **Fakturační údaje**, **Formáty faktur** (dialog s povolenými formáty
    PDF / ISDOC…, Uložit), **Měna** (výběr jedné měny), **Sazby DPH** (pole Digitální produkt
    v % DPH), **Platební metody** (checkboxy povolených metod), **API služby** (přepínače
    Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce), **Výchozí jazyk** (lokalizace
    pro stát / globální seznam, např. Švýcarsko DE/FR/IT).
- **Rozpory**: přepínače vs. checkboxy u platebních metod, „PDF“ vs. „.PDF“, chybí stav/flow pro
  zapnutí API služby a screenshot detailu státu, není popsáno přepínání jazyka mezi globálním
  seznamem a lokalizacemi státu.

### 2.10 Nastavení — Banky, Měny, Kurzy, Lokalizace, Smluvní dokumenty
- **Banky**: výpis bank podle zvoleného státu (select s vlajkou; název, kód, SWIFT) s prázdným
  stavem; Přidat banku (Název banky, Kod banky, SWIFT – povinná pole), Úprava banky, Smazání banky
  s potvrzením. Rozpory: „Kod banky“ vs. „Kód banky“, výsledkový modal smazání má titulek
  „Úprava banky“ a hlášku „Úprava údajů banky byla smazána“, „Ok“ vs. „OK“.
- **Měny**: výpis měn, přidání měny, smazání měny s chybou „Měnu nelze smazat, protože ji využívají
  některé státy“ vs. potvrzovací dialog; titulek „Měny“ vs. nadpis „Výběr měny“; v rozcestníku
  Nastavení chybný popis položky Měny („Název, Kód, SWIFT“).
- **Měnové kurzy**: výpis kurzů vůči zvolené měně (CZK): kód, název, kurz, zdroj (API, uměle
  dopočítané, manuálně editované) a datum poslední změny; úprava kurzu ve dvou krocích s varováním,
  že ruční úprava přepíše nejbližší aktualizaci přes API.
- **Lokalizace**: seznam lokalizací se stavem (Originál, Navázaná, Publikovaná, Nepublikovaná)
  a akcemi Publikovat / Odpublikovat, Navázat na jinou lokalizaci, Převést na originál, Smazat;
  chybové stavy (nelze publikovat bez vyplněných položek, nelze odpublikovat při vazbě na státy
  nebo navázané lokalizace), nevratné smazání s potvrzením „Chápa, že tato akce je nevratná…“.
- **Typy dokumentů** a **Smluvní dokumenty**: výpis dokumentů s překlady podle zemí, stavem
  a akcemi; prázdný stav „není žádný dokument“; detail aktivního dokumentu (země, další překlady,
  verze) a neaktivního (jen země); přidání země s potvrzením „Uvědomuji si, že zemi již nelze
  smazat“; mazání překladu s upozorněním, že vystavené dokumenty zůstávají v překladu; **Verze**
  smluvního dokumentu.

### 2.11 Nastavení — Profese a datové zdroje
- **Profese**: rozcestník modulu; **Výpis a hierarchie**: kategorie 1. úroveň (složka) → 2. úroveň
  (podkategorie) → 3. úroveň (profese s ikonou), breadcrumb, vyhledávání Hledat položku, checkbox
  Skrýt nepublikované, přepínač země, tlačítko + Přidat položku, tlačítko Řazení, prázdný stav.
- **Úprava názvu**, **Detail profese a aliasy**, **Detail kategorie**, **Přidání profese nebo
  kategorie**, **Publikace/odpublikace a zámek**, **Výběry kategorií a profesí** (multi-select
  dialog s vyhledáváním a checkboxy).
- **Obory činností**: číselník v Nastavení → Datové zdroje → Firmy; seznam řádků s názvem a šipkou,
  přidání položky.
- **Firmy**, **Právní formy**, **Nabídky** (smírné vztahy, praxe, směnnost, vhodné i pro, vzdělání,
  benefity, jazyky…) – číselníky; část je v zadání jen jako výčet nebo placeholder.
- **Sluzby** (`clenstvi`, `actibony`, `typy-inzerci`, `ceniky`, `inzerce`): **placeholder stránky**
  bez rozpracovaného obsahu – Správa členství, ActiBonů, typů inzercí, ceníků a nastavení inzerce
  čeká na zadání.
- **Zadání / Otevřené body**: stránky knihy Zadání (rozcestník, přehled a kontext, pravidla
  spolupráce a dokumentace, otevřené body k doplnění, nálezy z dokumentace) shrnují metodiku
  a seznam `!!DOPLNIT!!` položek.

## 3. Klíčová business pravidla

- **Tikety jsou stavový automat**: Nevyřízené → Přiřazené (převzetí řešitelem) → V řešení (předání
  k řešení) → Vyřízené (kladně / záporně); tiket je uzamčen řešiteli, max. jeden člověk v danou
  chvíli; mezi stavy se posílá informační e-mail.
- **Každý typ tiketu má vlastní rozhodovací slovník** (blokace nabídky, schválení loga / názvu /
  fakturačních údajů, ověření identity, převzetí firmy, odblokování nabídky, zběžná kontrola).
  Rozhodnutí vždy vyžaduje potvrzení (často důvod) a propisuje se do Business → Události.
- **Zablokování vs. smazání nabídky**: běžná blokace je vratná; varianta Bez možnosti odblokování
  = smazání (koš, automatické smazání po 30 dnech). Odblokování řeší admin ručně nebo tiketem.
- **Inzerent**: stavy Ověřeno / Neověřeno / Nedokončená registrace / Nepodařilo se ověřit /
  Blokovaný / Smazaný; zablokovaní a smazaní mají vlastní seznamy; hromadné akce (Prodloužit
  služby, Přidat ActiBony) platí pro celý portál / vybranou zemi a posílají e-mail.
- **Účetnictví**: objednávka má stavy Čeká na platbu (online/proforma), Zaplacená, Zaplacená
  s nezaplaceným dobropisem, Zrušená; doklady PF/VF/OD; bankovní transakce se párují k objednávkám
  nebo ignorují (s potvrzením); dobropis snižuje, vrubopis zvyšuje, převystavení opravuje
  fakturační údaje.
- **Promokódy**: typ Sleva / ActiBony / Na míru, podmínka (nákup / balíček AB / bez podmínky),
  platnost, země, omezení na firmy; ukončení je nevratné; formát kódu nese zemi, období a typ.
- **Zprávy**: hromadný e-mail firmám nebo uchazečům; skládaný z bloků; odeslání je nevratné
  s povinným zaškrtnutím a počty příjemců.
- **Nastavení a číselníky** jsou sdílené mezi aplikacemi: stát řídí měnu, DPH, platební metody,
  API služby, výchozí jazyk a formáty faktur; profese a obory řídí nabídky a vyhledávání; banky
  a měny jsou vázané na stát; kurzy se aktualizují přes API s možností ručního přepisu.
- **Nevratné akce** (smazání dokumentu/lokalizace, odeslání zprávy, smazání banky/měny, blokace
  bez odblokování) mají potvrzení nebo checkbox; v mockupech občas chybí validace.

## 4. Hlavní průběhy (kroková mapa)

1. **Vyřízení tiketu**: Tikety → výpis (stav, filtr/hledání) → Převzít tiket → detail (nápověda,
  odkazy, poznámky) → Zpracovat (Schválit / Zamítnout / Předat k řešení) → důvod / souhrn →
  potvrzení → výsledek; dopad do Business Událostí a Public.
2. **Moderace nabídky**: Inzerce → výpis / hledání → detail nabídky → Možnosti → Zablokovat
  nabídku (důvod, volba smazání) → potvrzení → výsledek / odblokování; alternativa přes tiket
  Nahlášený inzerát.
3. **Správa inzerenta**: Inzerenti → výpis / hledání → detail inzerenta (taby) → Možnosti (akce
  podle stavu) → Členství / ActiBony / Subjekty / Nabídky / Odpovědi / Uživatelé / profily /
  fakturační a platební údaje / objednávky / doklady / výpis účtu; hromadné akce pro celý portál.
4. **Účetnictví**: Objednávky a faktury → filtry / hledání dokladu → detail objednávky → doklady
  (Zobrazit / PDF / ISDOC) → Možnosti (dobropis / vrubopis / převystavení); Výpis účtu → transakce
  → přiřazení / ignorování → obnovení.
5. **Promokódy**: výpis → Vytvořit kód (typ, podmínka, hodnota, země, firmy) → potvrzení →
  detail → Ukončit.
6. **Hromadné zprávy**: Zprávy → Nová zpráva → Editor bloků → náhled → výběr příjemců →
  potvrzení s počty → odeslání (nevratné).
7. **Nastavení**: Nastavení → Státy (bankovní, fakturační, formáty, měna, DPH, platební metody,
   API, jazyk) / Banky / Měny / Kurzy / Lokalizace / Smluvní dokumenty / Datové zdroje (Profese,
   Obory, Firmy, Právní formy, Nabídky) / Služby (placeholder).
8. **Uchazeči**: Uchazeči → filtr / řazení → detail (Odpovědi / Uložené nabídky / ActiAgenti),
   read-only.

## 5. Otevřené rozpory (top)

- **Admin homepage / dashboard**: 0 screenshotů, jen dvě věty – chybí celá specifikace.
- **Tlačítko „Schválit“ v zamítacích souhrnech** u tiketů (Ověření identity, Fakturační údaje,
  Logo, Název profilu, Nahlášený inzerát) a chybné labely důvodů.
- **Duplicitní a nekonzistentní sady screenshotů** z různých iterací (staré menu, starší admin
  shell, různé počty a mock data, aktivní/ukončené promokódy identické).
- **Chybějící screenshoty**: Admin dashboard, Detail inzerenta – Členství, Odblokovat nabídku,
  detail státu, přidání měny, potvrzení akcí u Možností inzerenta, stav „žádné výsledky“ u hledání
  inzerentů a uchazečů.
- **Sluzby a několik číselníků** jsou jen placeholder bez obsahu.
- **Validace**: chybí u prázdného důvodu, checkboxů nevratnosti (tlačítka jsou aktivní i bez nich),
  formulářů bank/měn a API služeb.
- **Terminologie**: Inzerenti vs. Firmy, Zablokovat účet vs. Odblokovat inzerenta vs. Obnovit
  inzerenta; „Možnosti“ kolize (hromadné vs. per-inzerent); breadcrumb „Firmy“ v detailu inzerenta.
- **Zadání**: otevřené body k doplnění a nálezy z dokumentace jsou vedené v knize Zadání; řada
  `!!DOPLNIT!!` zůstává neuzavřená.

Plný seznam všech rozporů a odkazů na screenshoty: `CONTRADICTIONS.md`, `notes/pages/admin/**`.
