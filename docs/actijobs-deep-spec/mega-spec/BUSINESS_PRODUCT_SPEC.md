# ActiJobs Business — produktová specifikace (v0.1, z poznámek všech stránek knihy Business)

Toto je syntetizovaný popis fungování firemního portálu ActiJobs Business. Vychází z poznámek
128 stránek knihy Business; detailní stránkové poznámky a obrazové důkazy jsou v
`notes/pages/business/**` a `MEGA_SPEC.md`, rozpory v `CONTRADICTIONS.md`.

## 1. Účel a aktéři

- **Nepřihlášená firma / návštěvník**: vidí Předstránku, Pro firmy, Ceník (Přehled / Porovnání),
  info modály k ceníku, modální okno Speciální slevy a vstupuje do registrace firmy.
- **Registrující se firma**: zadá stát a IČO, systém dohledá firmu v rejstříku, dokončí smluvní
  dokumenty, založí první inzertní profil a administrátorský účet. Větve: společnost nalezena /
  nenalezena / již zaregistrována (tiket Převzetí firmy), proces doplnění náležitostí.
- **Přihlášený firemní účet** (administrátor účtu): spravuje peněženku, nákup služeb, objednávky,
  uživatelské podúčty, firmy a subjekty, fakturační údaje, inzertní profily, události a nastavení
  účtu. Některé sekce jsou vázané na aktivní členství a roli administrátora.
- **Běžný uživatel podúčtu**: vidí účet podle přidělených práv (ActiBony, historie objednávek,
  správa inzercí a odpovědí); bez práva administrátora jsou sekce šedé s vysvětlující hláškou.
- **Stavové režimy účtu**: aktivní členství, neaktivní členství (červený pill), pozastavené
  členství (oranžový pill), uživatel bez práv. Řídí dostupnost akcí v celém portálu.
- **Systém / Admin**: schvalovací a ověřovací tikety (logo, název profilu, fakturační údaje,
  ověření identity, převzetí firmy, odblokování nabídky) se propisují do Business → Události;
  změny v Admin → Nastavení (státy, DPH, měny, banky, profese, lokalizace) ovlivňují Business.

## 2. Moduly a obrazovky

### 2.1 Veřejná část pro firmy
- **Předstránka**: hero „Registrujte vaši firmu“ / výhody portálu, odpočet akce, výzva k registraci.
  Screenshot se rozchází s textem (chybí doporučené nabídky, odpočet „29 dní 34 hodin“).
- **Pro firmy**: vysvětlení fungování, výhody, FAQ (lorem ipsum), ukázka portálu; text zmiňuje
  blok „postup jak to funguje“, který na screenshotu není.
- **Ceník Přehled**: roční členství SOLO, TRIO, CLASSIC, PLUS, PREMIUM, MAXI, ceník inzercí
  (BRONZE/SILVER/GOLD/PLATINUM) a ActiBonů; ⓘ ikony otevírají **Info modály** k jednotlivým
  položkám; modální okno má titulek „Ceník“.
- **Ceník Porovnání**: srovnávací tabulka členství a služeb (na stránce i v modálním okně),
  ceník inzercí a ActiBonů.
- **Modální okno Speciální slevy**: automatická sleva pro subjekty státní správy, veřejné správy
  a neziskového sektoru po registraci v nákupu služeb.
- Terminologický rozpor: „sleva na zvýraznění inzerce“ vs. „sleva na zvýhodněnou inzerci“.

### 2.2 Registrace firmy
- **Registrace** (`registrace`): landing registrace firmy s výhodami a vstupem do formuláře.
- **Vyplnění státu a IČA**: výběr země a zadání IČO, validace.
- **Společnost byla nalezena**: načtení údajů z rejstříku; screenshot „Subjekt nalezen“ + odkaz
  Upravit vs. text „Společnost nalezena“; text uvádí pole (Odkaz k ověření / Poznámka k ověření),
  která na screenshotu nejsou – rozpor.
- **Společnost nebyla nalezena**: ruční doplnění údajů firmy.
- **Společnost byla nalezena – proces doplnění náležitostí**: doplnění chybějících údajů.
- **Dokončení registrace – Smluvní dokumenty**: odsouhlasení smluvních dokumentů pro zemi.
- **Dokončení registrace – Inzertní profil**: založení prvního inzertního profilu.
- **Dokončení registrace – Administrátor**: založení administrátorského uživatele účtu.
- **Společnost byla již zaregistrována**: větev nárokování již registrované firmy (tiket Převzetí
  již zaregistrované firmy) + proces pro kontaktování podpory (nápověda nedokončená).
- **Registrace společnosti proběhla úspěšně**: výsledková obrazovka.
- **Speciální stavy**: Návratová stránka po přihlášení na soc. sítě a registraci; Registrační odkaz
  již není platný (expirovaný odkaz).

### 2.3 Přihlášení, shell a stavy členství
- **Předstránka / Homepage a přihlášení**: Business shell s hlavičkou (logo, navigace, uživatel),
  stavové pruhy členství, rozcestník účtu. Stránka `homepage-a-prihlaseni` je bez obrázků a jen
  s dvěma větami – nízká důvěryhodnost / TBD.
- **Aktivní / Neaktivní / Pozastavené členství – pohled administrátora i uživatele**: varianty
  domovské stránky účtu a dlaždic (Nabídky, Odpovědi, Peněženka, Objednávky, Uživatelé…).
  Rozpory: text uvádí jiné názvy dlaždic než screenshoty; neaktivní stav má v textu „Účet není
  aktivní“ + „Aktivovat členství“ vs. screenshot „Členství je neaktivní“ + „Koupit členství“;
  pozastavení má různé důvody (ověření identity / vulgarity / neuhrazená platba); Home screenshot
  vnitřně odporuje („platné ještě 325 dní“ vs. „pozastaveno“).
- **Speciální stavy – bez členství**: blokované akce inzerce, zvýhodnění, dobití ActiBonů, přidání
  uživatele, úprava inzertního profilu; všude výzva k nákupu/objednání členství. Mockupy jsou
  starší Balsamiq (2015) s legacy hlavičkou Přihlášení/Registrace a rozporuplnými právy k logu.
- **Speciální stavy – pozastavené členství II**: oranžové blokace akcí + info modaly s důvodem
  a řešením; po ověření se členství prodlužuje o dobu pozastavení.
- **Uživatel nemá práva**: šedé sekce jen pro administrátora, disabled filtr Kontaktní osoba,
  u cizí inzerce jen Kopírovat; chybové modaly jsou na screenshotu na uchazečském loginu – rozpor.

### 2.4 Nákup služeb
- **Stránka nákup služeb v defaultním stavu**: výběr členství (SOLO/TRIO/CLASSIC/PLUS/PREMIUM/MAXI)
  a počtu ActiBonů, fakturační subjekt, promo kód, platební metoda, souhrn a rekapitulace.
- **Objednávka / Objednávka – Výběr členství / Výběr ActiBonů**: blok objednávky s cenami a možností
  odebrat položku; pole Počet ActiBonů s dopočtem ceny; roční členství, prodloužení, downgrade.
- **Souhrn** a jeho stavy: summary list, nabídka na míru, fakturační subjekt, promokódy, platební
  metody (rozpory v částkách a názvech platebních metod; některé screenshoty jsou zaměněné).
- **Promokódy v nákupu**: podmíněný (sleva vázaná na nákup / balíček), nepodmíněný (uplatní se
  ihned), nabídka na míru (vlastní nabídka nahrazující balíček, potvrzovací modal s rekapitulací).
- **Rekapitulace objednávky**: poslední kontrola před vytvořením objednávky.
- **Objednávka**: vytvořená objednávka s platebními instrukcemi; **Offline převod** (platba
  převodem, čekání na platbu); **Nedokončená online platba** (objednávka visí na stránce Nákup
  služeb, stav Čeká na platbu, možnost znovu zaplatit / zrušit).

### 2.5 Peněženka a ActiBony
- **Hlavní stránka + výpis transakcí**: zůstatek ActiBonů, souhrny ActiBonů a placených inzercí,
  přehled posledních transakcí a samostatný výpis všech transakcí; tlačítko Koupit ActiBony.
- **Proces nákupu ActiBonů**: wizard Dobití ActiBonů: výběr balíčku → platební metoda →
  fakturační údaje/souhrn → objednávka.
- **Objednávky a faktury – Výpis**: filtry Nezaplacená / Vše / Zaplacené / Zrušené, karty objednávek
  s číslem, datem, částkou, stavovým badge a doklady.
- **Objednávky a faktury – Detail**: přehled objednávky (číslo, datum, stav, interní číslo, platební
  metoda, fakturační údaje, souhrn položek, doklady), akce podle stavu (zaplatit, stornovat…).

### 2.6 Uživatelské účty (podúčty)
- **Výpis**: pohled administrátora (seznam uživatelů se stavovými badge, počtem 5/5, tlačítkem
  „+ Přidat uživatele“ a klikacími řádky) vs. pohled běžného uživatele (jen čtení, bez práva
  přidávat/upravovat).
- **Nový uživatel**: krok 1 formulář údajů a práv, krok 2 potvrzovací modal s registračním
  odkazem; **Nelze přidat**: překročený max. počet uživatelů dle členství, pozastavené členství,
  chybějící práva.
- **Detail uživatele**: e-mail, telefon, datum registrace, stav účtu, přehled 5 práv (check/křížek),
  akce podle stavu.
- **Editace údajů uživatele**: modal Úprava základních údajů (jméno, příjmení, e-mail, telefon),
  třífázový tok.
- **Práva uživatele**: modal Úprava oprávnění (ActiBony, historie objednávek, správa inzercí
  a odpovědí + role administrátora).
- **Možnosti**: Upravit základní údaje, Upravit práva, Deaktivovat/Aktivovat, Smazat (podle stavu).

### 2.7 Firmy a subjekty
- **Výpis firem a subjektů**: karty firem navázaných na účet (název, IČO, stav Aktivní/Neaktivní,
  štítek Fakturační subjekt), tlačítko přidat další firmu.
- **Registrace nové firmy**: přidání další firmy k účtu bez nové registrace (země + IČO, načtení
  z rejstříku).
- **Detail firmy**: registrační údaje a stav včetně upozornění na schvalování.
- **Možnosti firmy**: neaktivní firma → Smazat, Aktivovat; aktivní → Smazat, Deaktivovat.
- **Aktivovat / Deaktivovat / Smazat firmu**: potvrzovací a výsledkové dialogy; deaktivace je
  blokovaná, pokud je firma přiřazená k inzertnímu profilu; smazání vyžaduje checkbox „Potvrzuji,
  že chci smazat firmu“ a je blokované při vazbě na profil.

### 2.8 Fakturační údaje
- **Detail fakturačních údajů**: údaje firmy z rejstříku, datum aktualizace, stav ověření
  (ověřeno bankovním účtem / datovou schránkou), tlačítko pro ruční úpravu.
- **Úprava fakturačních údajů**: 4 kroky (varovné upozornění → formulář → rekapitulace → odeslání
  ke schválení), vzniká tiket Schválení fakturačních údajů.
- **Nepodařilo se ověřit**: informační modal a žádost o ověření (tiket Ověření identity firmy).

### 2.9 Inzertní profily
- **Výpis profilů**: karty s názvem, firmou, počtem zaměstnanců, typem, obory, logem, stavovým
  štítkem a tlačítky; tlačítko „+ Přidat profil“.
- **Přidat profil**: full modální okno Nový profil → rekapitulace → vytvoření; nový profil čeká
  na schválení (modal potvrzení 24 h vs. text 48 h).
- **Detail profilu**: název, stavový štítek (Aktivní/Neaktivní), ozubené kolečko (Nastavení),
  stavové bannery (čeká na schválení, logo zablokováno, nový název…), základní údaje, logo.
- **Možnosti**: Logo, Firma, Název profilu, Další údaje – dostupnost podle stavu profilu.
- **Nastavení profilu (aktivace, deaktivace, smazání)**: položky podle stavu, disabled s oranžovým
  vysvětlením; 4. stav „aktivace nedostupná“ není vysvětlen.
- **Logo – přidání / úprava / úprava zablokovaného / smazání**: dropzóna → náhled s oříznutím
  (1:1 / 2:1, přiblížení) → uložení / odeslání ke schválení; destruktivní dialog Smazat logo;
  zablokované logo nelze přeoříznout, jen nahrát nové.
- **Firma – změna**: 4krokový proces (změna firmy ruší aktivní nabídky); checkbox souhlasu a
  tlačítko Změnit – na screenshotu aktivní bez zaškrtnutí (rozpor).
- **Název profilu – změna**: modal Úprava názvu profilu, větev Dle firmy (okamžitě) vs. Vlastní
  (ke schválení tiketem, 24 h vs. 48 h); jeden screenshot je chybně vložený (modal Vybrat uchazeče).
- **Další údaje – úprava**: typ profilu (Přímý zaměstnavatel vs Personální/pracovní agentura),
  počet zaměstnanců, obory činnosti; překryv rozsahů počtu zaměstnanců.
- **Stavy a pravidla**: stavový automat profilu (Aktivní, Neaktivní, Odeslán ke schválení, stavy
  loga a názvu, zablokováno) a matice dostupných akcí; tabulka slučuje neaktivní a čekající profil
  a obsahuje zastaralé otevřené body – rozpor.

### 2.10 Události
- **Výpis událostí**: přehled všech událostí účtu (název, datum, stavové štítky Vyřizuje se /
  Schváleno / Zamítnuto / Vyřízeno), klik na detail.
- **Detaily událostí**: Odblokování nabídky, Ověření identity firmy, Převzetí již zaregistrované
  firmy, Schválení fakturačních údajů, Schválení loga, Schválení názvu inzertního profilu.
  Společný layout: název, oznámení/hláška, číslo události, stav, datum vytvoření/vyřízení, popis
  a akce (Zobrazit fakturační údaje, detail loga…). Rozpory: chybějící datum vyřízení u některých
  typů, tlačítko stejné ve všech stavech, různé popisky sekcí.

### 2.11 Nabídky (inzerce)
- **Výpis nabídek**: záložky Aktivní / Neaktivní / Koncepty s počty, oranžový panel Blokované
  nabídky nad výpisem, karty s balíčky (BRONZE/SILVER/GOLD/PLATINUM), datem publikace a akcemi.
  Rozpor: „Načíst další“ vs. stránkování 1 / 892, chybějící mzdové rozpahy, „4 nabídky“ vs. 3 karty.
- **Filtry a hledání**: modální okno Filtr se čtyřmi poli (Kontaktní osoba, Inzertní profil, Typ
  inzerce, Typ úvazku) + aktivní filtry jako chipy.
- **Stavy nabídky**: Aktivní, Neaktivní, Koncept, Blokovaná + přechody a dostupné akce; druhá
  stránka Stavy a pravidla přidává stav Nová a rozchází se v akcích pro Koncept.
- **Nová nabídka – stránka**: dlouhý jednostránkový formulář o 9 sekcích a lišta Náhled / Uložit /
  Inzerovat (text zmiňuje VIP Plus, které na screenshotu chybí).
  - **Základní údaje**: název pozice (povinný, max. 65 znaků), profese (povinná, až 5, dialog
    Profese s kategoriemi a vyhledáváním).
  - **Kde se práce vykonává**: Práce na pravidelném pracovišti (adresa + doplňky práce z domova /
    částečného úvazku), Práce z domova, Práce v zahraničí; skrytí adresy, cestování, lokalita.
  - **Nastavení a parametry práce**: úvazek (dynamické hodiny), smluvní vztah, směnnost a styl
    práce, vhodné pro skupiny, zajištěné ubytování.
  - **Vzdělání a praxe**: minimální vzdělání (povinné, modal), minimální praxe (nepovinné,
    segmentované tlačítko, výchozí Nezáleží).
  - **Znalost jazyků**: vztah k češtině (požadujeme / nepožadujeme / výhodou / jeden z možných),
    Požadované / Výhodné / Další jazyky s úrovněmi (zdvojená A2, „???“ v popisu).
  - **Řidičské oprávnění a vozidlo uchazeče**: více řidičských oprávnění jako štítky, profesní
    průkaz, nároky na vlastní vozidlo.
  - **Mzda a benefity**: zobrazení mzdy (Částka od / Rozpětí / Přesná částka), měna, období,
    benefity.
  - **Inzerent a kontakt**: inzerent z firem, typ (agentura vs. přímý zaměstnavatel), kontaktní
    osoba a způsob kontaktu (nesouhlasné popisky a překlepy v mocku).
  - **Popis nabídky**: povinný rich textový editor (prázdný stav / vyplněný stav s tlačítkem
    Upravit); builder popisu v zadání chybí.
  - **Modální okna**: při ukládání, inzerci, odchodu ze stránky a chybách (titulek „Chyba:
    (0x200B)“ vs. text „Chyba ukládání“).
- **Náhled nabídky**: full modální okno shodné s veřejným detailem; titulek „Náhled konceptu“,
  duplicitní benefity, chybějící jazyky.
- **Inzerce**: výběr balíčku BRONZE / SILVER / GOLD / PLATINUM, stav peněženky, dostupné AB,
  rekapitulace Inzerce (typ, délka, doplňky TOP / grafické zvýraznění / horká nabídka, cena v AB)
  → potvrzující stránka Inzerce.
- **Zvýhodnění**: upgrade aktivní nabídky (BRONZE → SILVER/GOLD/PLATINUM) s doplatkem AB
  a kompenzací za nevyčerpanou dobu → rekapitulace zvýhodnění → potvrzující stránka Zvýhodnění.
- **Možnosti podle stavu**: sada akcí (Náhled, Upravit, Odpovědi, Zvýhodnit, Inzerovat, Ukončit,
  Smazat, Kopírovat, Odblokovat…) podle stavu na serveru a práv uživatele.
- **Ukončení nabídky**: aktivní → Neaktivní, odpovědi zůstávají; checkbox nevratnosti; rozpor
  v textu o vrácení AB (text: vracejí se; screenshot: nebudou vráceny).
- **Smazání nabídky**: nevratné, smaže i odpovědi; u konceptu bez odpovědí.
- **Kopírování nabídky**: nová nabídka s převzatými údaji; dostupné u aktivní, neaktivní i
  konceptu; u blokované nedostupné. Chybí screenshot výsledku (stránka přiznává !!DOPLNIT!!).
- **Blokace**: Proces blokace (co znamená, kde se projeví, právo upravit), Výpis + panel
  blokovaných, Výpis blokovaných (důvod, lhůta do automatického ukončení), Odblokování nabídky
  (žádost, převzetí, dvoukrok vs. novější zjednodušený dialog). Rozpory: Upravit je u blokované
  nabídky jednou dostupné, jinde šedé; barvy disabled textů se liší.

### 2.12 Odpovědi uchazečů
- **Výpis odpovědí**: stavové taby / chipy (Neposouzení, Předvybraní, Užší výběr, Vybraní,
  Zamítnutí), filtry a karty odpovědí; modal filtrů.
- **Detail odpovědi**: stránka i full modální okno; údaje uchazeče, text odpovědi, přílohy,
  historie a zpracování.
- **Modální okna zpracování uchazeče**: posun stavu odpovědi, zamítnutí s důvodem, přeřazení.

### 2.13 Nastavení účtu
- **Nastavení účtu**: rozcestník (změna hesla, změna e-mailu, správa notifikačních e-mailů, správa
  zařízení, zrušení účtu); stránka je jen koncept bez screenshotů (`nastaveni-uctu`).
- **Správa zasílaných e-mailů**: přepínače kategorií (informační, systémové…), režim přihlášeného
  uživatele i nepřihlášeného odhlášení; skupinový master toggle vizuálně vypnutý při zapnutých
  podpoložkách – rozpor.
- **Správa zařízení**: seznam přihlášených zařízení, odhlásit jedno / všechna s potvrzením;
  hláška „Byl jste odhlášen s tohoto zařízení“ vs. text „z tohoto“.
- **Zrušení účtu**: záměr – několikařázové potvrzení, účet se uspí (ne smaže) a do 30 dnů lze
  obnovit přihlášením admina; bez screenshotu (čeká na podklad).

## 3. Klíčová business pravidla

- **Stav členství a role uživatele** řídí dostupnost akcí v celém portálu; blokované akce mají
  jasné vysvětlení a nabídku řešení (nákup členství, kontakt podpory, info modal).
- **Balíčky a ceny**: členství SOLO/TRIO/CLASSIC/PLUS/PREMIUM/MAXI; inzerce BRONZE/SILVER/GOLD/
  PLATINUM; ActiBony jako kredit na doplňkové služby (TOP, grafické zvýraznění, horká nabídka).
- **Nákup služeb**: jedna nedokončená objednávka, ceny s DPH podle státu, fakturační subjekt,
  platební metoda (online / offline převod) a promo kódy (podmíněný / nepodmíněný / na míru).
- **Inzertní profil**: nový profil, změna loga a změna názvu (varianta Vlastní) podléhají schválení
  tiketem; změna firmy ruší aktivní nabídky; profil bez aktivního členství nelze upravovat.
- **Nabídka**: aktivní / neaktivní / koncept / blokovaná; inzerce a zvýhodnění spotřebovávají
  ActiBony; ukončení je nevratné; smazání nevratné; blokace je administrátorská a lze o ni
  požádat tiketem Odblokování nabídky.
- **Schvalovací doba** 24 h vs. 48 h a „ve všech dnech“ vs. „ve všední dny“ – sjednotit před
  implementací.
- **Události** jsou zrcadlem Admin tiketů; každá změna schvalovacího tiketu se projeví v účtu.
- **Firmy a subjekty**: deaktivace/smazání firmy je blokované, pokud je firma přiřazená
  k inzertnímu profilu.
- **Bezpečnostní potvrzení**: nevratné akce (smazání, ukončení, změna firmy, zrušení účtu) mají
  checkbox / potvrzovací modal; v mockupech někdy chybí validace (tlačítko aktivní bez checkboxu).

## 4. Hlavní průběhy (kroková mapa)

1. **Registrace firmy**: Předstránka → Registrace → stát + IČO → společnost nalezena / nenalezena /
   již zaregistrována (tiket Převzetí firmy) → smluvní dokumenty → inzertní profil → administrátor
   → hotovo; větve: doplnění náležitostí, expirovaný odkaz, návrat ze sociální sítě.
2. **Nákup služeb / ActiBonů**: Účet → Nákup služeb → výběr členství a ActiBonů → promo kód
   (podmíněný / nepodmíněný / na míru) → fakturační subjekt → platební metoda → rekapitulace →
   objednávka → online platba / offline převod / nedokončená platba → objednávka v přehledu.
3. **Nová nabídka a inzerce**: Nabídky → Nová nabídka (9 sekcí) → Náhled → Uložit / Inzerovat →
   výběr balíčku (Inzerce) → rekapitulace → potvrzovací stránka; větve: zvětšení/zvýhodnění,
   koncept, chyby ukládání. Po vystavení: Možnosti podle stavu → Úprava / Ukončení / Smazání /
   Kopírování / Zvýhodnění; blokace adminem → panel blokovaných → žádost o odblokování.
4. **Správa účtu firmy**: Můj účet → Události (schválení / ověření / odblokování) → Peněženka →
   Objednávky a faktury → Uživatelské účty (přidání podúčtu, práva, deaktivace) → Firmy a subjekty
   (přidání firmy, aktivace/deaktivace/smazání) → Fakturační údaje (úprava → schválení) →
   Inzertní profily (logo, název, firma, další údaje, aktivace/deaktivace/smazání) → Nastavení účtu
   (e-maily, zařízení, zrušení účtu).
5. **Zpracování odpovědí**: Odpovědi → výpis podle stavů → detail odpovědi → zpracování uchazeče
   (posun stavu, zamítnutí).
6. **Stavové větve**: bez členství / pozastavené členství / uživatel bez práv – blokované akce
   s vysvětlením a nabídkou řešení.

## 5. Otevřené rozpory (top)

- Schvalovací doba 24 h vs. 48 h a „ve všech dnech“ vs. „ve všední dny“.
- Ukončení nabídky: text tvrdí návrat AB za zbytek doby, screenshot „nebudou Vám vráceny AB“.
- Blokovaná nabídka: „Upravit“ někde dostupné, jinde šedé; barvy disabled textů nejednotné.
- Stavy nabídky: 4 stavy vs. 5 stavů (Nová), různé akce pro Koncept, „Odblokovat“ vs. „Obnovit“.
- Ceník a členství: různé názvy balíčků a počty zvýhodnění mezi Ceníkem, Info modaly a screenshoty.
- Nelze přidat uživatele: různé důvody a hlášky mezi stránkami.
- Různé názvy dlaždic a stavových hlášek (aktivní / neaktivní / pozastavené členství).
- Chybějící screenshoty: Nastavení účtu, Zrušení účtu, Kopírování nabídky, builder Popisu nabídky,
  Průvodce upgrade (jen odložené zadání), aktivní modal Možnosti s Deaktivovat, disabled stavy.
- Chybně vložené screenshoty: „Vybrat uchazeče“ v Název profilu – změna, Storno objednávky místo
  modálního okna, modal Inzerce nabídky u stránky o ActiBonech.
- Nekonzistentní mock data (částky, názvy firem, počty směn, duplicitní benefity).

Plný seznam všech rozporů a odkazů na screenshoty: `CONTRADICTIONS.md`, `notes/pages/business/**`.
