# Nálezy z dokumentace

- **ID:** `zadani/otevrene-body-a-nalezy/nalezy-z-dokumentace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/nalezy-z-dokumentace
- **Důvěryhodnost:** vysoká – rozsáhlý textový audit dokumentace (překlepy, nekonzistence, logické a UX vady) s datovanými bloky od 26. 11. do 18. 12. 2026, bez screenshotů; jde o meta-dokumentaci kvality UI textů, ne o obrazovku aplikace.

## Shrnutí
Katalog nalezených vad v podkladech napříč celým portálem (Business, Public, Admin) – překlepy v UI, nekonzistence textů/terminologie, logické a UX chyby, názvy mockupů – plus datované dodatky k jednotlivým modulům (Státy, Banky, Měny, Uchazeči, Inzerce, Firmy a subjekty, Zprávy, Nastavení účtu, Inzerenti, Navigace adminu, Právní formy, Obory činností, Profese, Hledání, Nová nabídka). Slouží jako seznam oprav před implementací.

## Aktéři a oprávnění
- Čtenář dokumentace / vývojář / designér / AI agent. Není to uživatelská role v aplikaci.

## Obrazovky a stavy
- Žádné screenshoty.
- Sekce: `Nálezy z dokumentace (26. 11. 2026)` (Překlepy v UI – tabulka, Nekonzistence, Logika a UX, Názvy mockupů) a datované bloky: Státy (30. 11.), Banky (30. 11.), Měny a měnové kurzy (30. 11.), Uchazeči (1. 12.), Inzerce (4. 12.), Firmy a subjekty (8. 12.), Zprávy (9. 12.), Public – Zprávy (9. 12.), Nastavení účtu – e-maily a zařízení (9. 12.), Inzerenti (11. 12.), Navigace adminu – rozcestníky (14. 12.), Právní formy (14. 12.), Obory činností (16. 12.), Profese (17. 12.), Hledání – Jakou hledám práci, Inzerenti a klíčové slovo (18. 12.), Nová nabídka – Základní údaje (18. 12.).

## Uživatelský průběh (kroky)
- Není user-flow; jde o seznam nálezů. Klíčový obsah:

**Tabulka překlepů (V podkladech → Správně → Kde)**
- Základní útaje → Základní údaje (Nová nabídka – sekce 1)
- způsobolosti → způsobilosti (Řidičské oprávnění)
- netebook → notebook (Benefity)
- pezijní připojištění → penzijní (Benefity)
- Childern friendly office → Children-friendly office (Benefity)
- Absoluventy → Absolventy (Práce vhodná i pro)
- Stravovaní → Stravování (placeholdery)
- Relax zona → Relax zóna (Benefity)
- Nadstandartní → Nadstandardní (Benefity)
- telefoního čísla → telefonního (Inzerent a kontakt)
- jednotlivích nabídek → jednotlivých (Inzerent a kontakt)
- Amres s.r.o. → Amrest s.r.o. (Personální agentura)
- 3 rok → 3 roky (Vzdělání a praxe)

**Nekonzistence (26. 11. 2026):** Amrest a.s. vs Amrest s.r.o. (Náhled vs Nová nabídka); Odblokovat inzerci vs Odblokovat nabídku (lišta vs Možnosti); „Dokud inzerci neschváleníme…“ — mluví za admina, ne za firmu; „možné jí zvýhodnit“ → ji (Náhled); Vulgární slova v textu vs Vulgární slova v textu nabídky; Uložit do konceptů vs Smazat koncept; Seznam „Práce vhodná i pro“ míchá pády (Vozíčkáře, Absoluventy…); Mezera před otazníkem v dialozích; Adresa Kocourkova vs Kocourova (Jihlava).

**Logika a UX (26. 11. 2026):** 24 h vs 48 h — různé doby schvalování; „Logo bylo úspěšně uloženo“ i po odeslání ke schválení; „po schválení názvu profilu“ vs „po schválení profil“; KFC vs Restaurace Amrest; Překryv cen 2 499 Kč v ceníku; „vystavena“ místo „zvýhodněna“ na potvrzení zvýhodnění; Zelené tlačítko Pokračovat u destruktivního smazání profilu; Úrovně jazyků mají dvakrát A2 (jedno má být A1); Odblokování: dva různé dialogy (dvoukrokový vs jedno potvrzení); „Pouze pokud je inzerce za AB“ — nejasná formulace; Účetnictví: filtr „Číslo promokódu“ u objednávek; tlačítko „Převystavit fakturu“ ve formuláři dobropisu.

**Názvy mockupů:** „Moidální okna“ (má být Modální), „Alespoň jeden j jazyků“, mockupy „New Mockup 1/2/3…“.

**Státy (30. 11.):** Detail státu – breadcrumb „Česká Republika“, ale ve výběru státu „Švýcarsko“; Formáty faktur – v dialogu nejsou zaškrtnuté PDF ani ISDOC, detail státu zobrazuje oba; Sazby DPH – dialog prázdné pole, detail státu 21 % DPH; Platební metody – v dialogu zaškrtnuto pět metod (vše kromě České spořitelny), detail státu u všech křížek (vypnuto); Výchozí jazyk – mockup míchá upozornění, že pro Švýcarsko není lokalizace (globální seznam), a nabídku švýcarských lokalizací DE-CH / FR-CH / IT-CH; Bankovní údaje – dva stejné výsledky „Bankovní účet byl změněn“ (změna účtu i aktualizace tokenu) – potvrdit záměr; Fakturace v režimu OSS – detail „Fakturace v režimu OSS (Slovenská DPH)“, dialog jen „Fakturace v režimu OSS“.

**Banky (30. 11.):** Smazání banky – titulek výsledné obrazovky zůstává „Úprava banky“ a hláška „Úprava údajů banky byla smazána“; Kod banky – chybí diakritika („Kód banky“); Potvrzení úpravy – „Opravdu si přejete přidat úpravu údajů banky ?“ přeformulovat a bez mezery před otazníkem; Mezera před otazníkem – u „Opravdu si přejete přidat tuto banku ?“; Velikost písmen – „Air Bank“ vs „Air bank“, „Nova Bank“ vs „Nova bank“; Název mockupu – „Smazání banky copy“ (dvojitá mezera a „copy“); Stát – „Česká republika“ vs „Česká Republika“; Tlačítko – v seznamu „Přidat položku“, dialog „Nová banka“; sjednotit.

**Měny a měnové kurzy (30. 11.):** Měny – rozcestník – popis „Název, Kód, SWIFT“ (SWIFT patří bankám); Rozcestník – „Hostované služby (CRON) – Něco, Něco atp.“ placeholder; „Státy – Formát faktur“ místo „Formáty faktur“; Měnové kurzy – Madarský forint – chybí diakritika („Maďarský forint“); Měnové kurzy – potvrzení – „Pokud editujete kurz bude při nejbližším updatu přepsán přes API.“ chybí čárka za „kurz“; mezera před otazníkem; Měny – potvrzení – „Opravdu si přejete smazat tuto měnu ?“ mezera před otazníkem.

**Uchazeči (1. 12.):** Uložené nabídky – u druhé nabídky dvakrát uvedeno „Motoran s.r.o.“; ActiAgenti – „Ičo“ místo „IČO“; „25 000Kč“ bez mezery; „10 Km“ s velkým K; Levé menu – „Učetnictví“ místo „Účetnictví“; Filtry – placeholder „telefoní číslo“ místo „telefonní“; Data u uložených nabídek – míchány relativní („dnes“, „včera“) a absolutní („02.03.2023“) formáty; Breadcrumb – „Výpis - Detail“ používá pomlčku místo „·“.

**Inzerce (4. 12.):** Detail a Možnosti – štítek „2 inzerce / 6o nahlášení“ má místo nuly písmeno „o“ (správně 60); Zablokování – „bez možnosti odblokovaní (smazaní)“ místo „odblokování (smazání)“; u výsledkové hlášky navíc otazník; Zablokování – mezera před otazníkem v „Opravdu si přejete zablokovat tuto nabídku ?“; Odblokování – mezera před otazníkem v „Opravdu si přejete odblokovat tuto nabídku ?“; Hledání – „Zkrácený ůvazek/Brigáda“ místo „úvazek“; Detaily – „zároveń“ místo „zároveň“; „13.plat“ místo „13. plat“; „Ano ( Zajištěné a hrazené )“ s mezerami navíc; Firma xyz.sro – chybí mezera před „s.r.o.“.

**Firmy a subjekty (8. 12.):** Detail firmy – „Firmu nebylo možé ověřit“ (možné); „Ičo“ místo „IČO“; Výpis – „Přidejte si Vaší další firmu“ („svou“), „registraci zvlášt“ („zvlášť“), „jehož jmenem“ („jménem“); Registrace – „Potvrzuji že jsem vlastníkem“ chybí čárka; „Zařazení: Ziskoví subjekt“ vs „Zařazení subjektu: Ziskový“.

**Zprávy (9. 12.):** Mazání zpráv k odeslání – chybí dořešení, jak smazat nebo odvolat zprávu zařazenou k odeslání; Ucahzečům – překlep v tabelech a seznamech (správně „Uchazečům“); Učetnictví – v levém menu chybí diakritika; Uvědomuji si že – chybí čárka před „že“; Nová zpráva – na první obrazovce je aktivní tab „Odeslané“, i když jde o vytváření nové zprávy; Nadpis emailu vs Název zprávy/Předmět emailu – sjednotit názvy polí; Filtr – „Odeslaná komu“ přeformulovat na „Odesláno komu“.

**Public – Zprávy (9. 12.):** Rozcestník Public – chybí do něj přidat položku Zprávy; Výpis zpráv – míchá relativní „Před 3 hodinami“ a absolutní data (25.04.2025); sjednotit formát.

**Nastavení účtu – e-maily a zařízení (9. 12.):** Odhlášení zařízení – v dialozích „odhlasit“ místo „odhlásit“; Hláška – „Byl jste odhlášen s tohoto zařízení“ → „z tohoto zařízení“; Poznámka v mockupu – „Odhlášení všech zařízeních“ → „ze všech zařízení“; Terminologie – míchání „emaily“ a „e-maily“; Business vs Public – rozdílné kategorie e-mailů (Informační vs Marketingové; Slevové kódy/Nové funkce vs Nová funkce/Nový produkt) – potvrdit, zda je to záměr.

**Inzerenti (11. 12.):** Breadcrumb a menu – u Smazaní, Blokování, Uživatelů, ActiBonů a Účetnictví je v podkladech Firmy · Detail firmy nebo aktivní položka Firmy místo Inzerenti · Detail inzerenta; Terminologie stavů – v seznamu Ověřeno / Neověřeno, v detailu Ověřený / Neověřený; Účetnictví vs Objednávky a faktury – v detailu se střídá název, v menu je Objednávky a faktury; Uživatelů vs Uživatelé – v detailu jednou Uživatelů 3x, jindy Uživatelé 3x; Historie – tlačítko Historie je pouze u Neověřeného, u ostatních stavů chybí; Možnosti – u Neověřeného je u Odpovědí text „Možné až po dokončení registrace“, i když registrace dokončená je; u Zablokovaného položka Odpovědi chybí; akce míchá Zablokovat účet, Odblokovat inzerenta a Obnovit inzerenta; Hromadné akce – modal má titulek Možnosti, stejně jako menu v detailu; přejmenovat na Hromadné akce; Prodloužit služby – výsledek používá „prodloužené“ místo „prodlouženo“; chybová hláška „nesmí být zrovna nula“; potvrzení s vlastním důvodem má odříznutý text; Přidat ActiBony – výsledek omylem obsahuje Členství o 183 dní; potvrzení pracuje s 5 000 AB, zatímco formulář ukazuje 0 AB; České Republiky s velkým R; Důvod smazání / blokace – dialogy zobrazují text odpovědního formuláře (životopis, pracovní pozice), nikoli důvod smazání nebo blokace účtu; Hledání – chybí stav žádné výsledky; ActiBony – breadcrumb Firmy · Detail firmy; zaškrtávací pole má i při přidávání text „Potvrzuji, že chci odebrat AB“; potvrzení mluví o „této firmě“; součty v kartách nesedí (Zakoupené + Získané − Využité ≠ Zůstatek); Nabídky – počty v tabech a v seznamu jsou vzorové a neodpovídají; tarif SILVER je v legendě šedý, ale v kartách tyrkysový; název mockupu Deatail; Odpovědi – text „aktivních inzerci“ (správně inzerce); datum relativně vs absolutně; všechny taby mají v mockupu stejný počet 48; přílohy mají expiraci do 12.06.2025; Uživatelé – breadcrumb Firmy; uživatel Norbert Makaví; práva jsou odsazená jako hierarchie, ale popisky se liší jen slovesem; Inzertní profily – duplicitní breadcrumb Detail inzertního profilu · Detail inzertního profilu; mockup Deatail; „V inzerátu“ vs „V inzerci“; Subjekty – „Firmu nebylo moŽé ověřit“ (možné) a „Ičo“ (IČO); text „Firma byla odeslána ke schválení“ a „Firma nebyla schválena“; Fakturace – „Kod odeslán“ (Kód); duplicitní „Opravdu chcete firmě toto firmě přidat nový bankovní účet?“; míchání mezer před otazníkem; Platební údaje – stejná duplicita „firmě toto firmě“; dialog s duplicitou používá vzorovou firmu ABC a.s.; Účetnictví – levé menu v podkladech zobrazuje Firmy, duplicitní Objednávky a faktury a chybějící Inzerenti; breadcrumb zůstává Objednávky a faktury i na tabu Výpis účtu.

**Navigace adminu – rozcestníky (14. 12.):** Levé menu – Učetnictví bez diakritiky; Promo kódy vs Promokódy; Rozcestník Nastavení – Banky i Měny mají stejný popis Název, Kód, SWIFT (SWIFT patří bankám); Hostované služby (CRON) mají placeholder Něco, Něco atp.; Názvy sekcí – Kurzy vs Měnové kurzy; Smluvní dokumenty vs Dokumenty; Profese a kategorie vs Profese; Rozcestník Datové zdroje – popis karty obsahuje Nazev bez diakritiky; skupina Firmy je jen oddělovač, ale v knize Nastavení je Firmy stránka; Levé menu – v podkladech nejsou ikony, badge, podpoložky, hover ani responzivita.

**Právní formy (14. 12.):** Překlepy v dialozích – v potvrzení přidání, úpravy i smazání je „prání formu“ místo „právní formu“; u úpravy navíc mezera před otazníkem; Název mockupu – „Okna - Úpráva právní formy“; Zároveň – v podkladech „zároveń“; Mazání bez potvrzení – tlačítko Smazat je aktivní i bez zaškrtnutí pole Chci smazat právní formu; Patka výsledků – po úspěšném přidání, úpravě i smazání je tlačítko Uložit místo Ok nebo Zavřít; Země – v přepínači Česká Republika s velkým R; Levé menu – Učetnictví bez diakritiky a Promo kódy.

**Obory činností (16. 12.):** Prázdný stav – hláška „Zatím zde není žádná kategorie firem“ místo obor činnosti; Potvrzení smazání – překlepy „tutento“ a „zaroveń“, chybí čárka za kategorii, mezera před otazníkem; kostrbatá věta „Firmám, které byly přiřazeny pod tuto kategorii zaroveń se smazaním bude zaslán informační email…“; Výsledek úpravy – titulek „Uprava názvu profilu“; Mazání bez potvrzení – tlačítko Smazat je aktivní i bez zaškrtnutí pole Chci smazat obor činnosti; Výběr kategorie – placeholder „Např. Řidič, Programátor, Hutnictví ...“ odkazuje na profese; Levé menu – Učetnictví bez diakritiky a Promo kódy.

**Profese (17. 12.):** Název mockupu – „Výpis - třetí úroveń“ (úroveň), „Okno - Uprava názvu“ (bez diakritiky); Aliasy – v dialozích se střídá „Dělník ve výrobě“ a „Dělník“; Zároven – ve výsledcích publikace, odpublikace, zamknutí a odemknutí je „Zároven byly zahrnuty všichni potomci“ (Zároveň); Odpublikace – tlačítko potvrzení je Publikovat místo Odpublikovat; Odemknout – výsledek profese má titulek „Zamknout profese“, výsledek kategorie „Odemknout profese“ místo „Odemknout kategorii“; Terminologie – Přidat položku (tlačítko) vs Přidat položky (dialog) vs Přidat profesi / kategorii; Popisek kategorie vs Výběr popisku kategorie; Placeholder – v dialogu Kategorie je „Např. Řidič, Programátor, Hutnictví ...“ (profese místo kategorií); v podkladech překlep „Znalost cizých jazyků“ (cizích), v exportu se nezobrazuje; Prázdný stav – tykání „Přidej jednu nebo více kategorií/profesí“; Kopírování textů – v podkladech dialogů skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“, které se v exportu nezobrazují; Levé menu – Učetnictví bez diakritiky a Promo kódy.

**Hledání – Jakou hledám práci, Inzerenti a klíčové slovo (18. 12.):** Inzerent vs Firma – v prázdném stavu tlačítko „+ Inzerent“, ve vyplněném „+ Firma“, dialog se jmenuje „Inzerenti“; sjednotit; Štítky bez popisků – u hodnot Burger King a Stravenky není vidět, která je inzerent a která klíčové slovo; pořadí odpovídá tlačítkům vpravo; Skryté texty – „Znalost cizých jazyků“ (cizích) a „Dipečer lodní dopravy“ (Dispečer); v exportu se nezobrazují; Počty v seznamech – hodnoty (75) jsou v mockupu u všech kategorií stejné (vzorová data); Inzerenti – výsledky pro „Trad“ – v seznamu i položky KFC, které hledanému výrazu neodpovídají (vzorová data); Inzerenti – nulový počet – položka Trade form s.r.o. zobrazená s počtem (0); Názvy mockupů – „Výběr oboru/kategorie“ používá lomítko; sjednotit s „Výběr kategorie“.

**Nová nabídka – Základní údaje (18. 12.):** Základní útaje – překlep místo Základní údaje; Hledání bez výsledku – tlačítko Smazat; v Hledání na Public je na stejném místě „Přidat jako klíčové slovo“ – sjednotit; Dipečer – v popisu kategorie „Dipečer lodní dopravy“ místo Dispečer; Skrytý text – Znalost cizých jazyků (cizích), v exportu se nezobrazuje; Poznámky v Clean – červené hodnoty 65/65 a 5/5 jsou v mockupu mimo kartu; chápou se jako maxima počítadel.

## Formuláře, pole a tabulky
- Žádné formuláře; tabulka překlepů (13 řádků) a strukturované seznamy nálezů po modulech.

## Pravidla a validace
- Nejde o aplikační pravidla, ale o pravidla kvality UI: jednotná terminologie (Inzerent/Firma, Ověřený/Neověřený, Účetnictví vs Objednávky a faktury), jednotné formáty dat (relativní vs absolutní), bez mezer před otazníkem, správná diakritika, konzistentní názvy tlačítek (Přidat položku vs Nová banka) a výsledkových titulků.
- Doporučené opravy: tlačítko Smazat nemá být aktivní bez zaškrtnutí potvrzovacího pole; destruktivní akce nemají mít zelené tlačítko Pokračovat; chybí chybové stavy (validace, selhání API) a prázdné stavy.

## Navigace a vazby
- Související stránky: `Otevřené body k doplnění`, konkrétní stránky modulů (Státy, Banky, Měny, Uchazeči, Inzerce, Firmy a subjekty, Zprávy, Nastavení účtu, Inzerenti, Navigace adminu, Právní formy, Obory činností, Profese, Hledání, Nová nabídka).
- Není přímý odkaz na obrazovky (jde o auditní zápis).

## Data a entity
- **Nález**: typ (překlep / nekonzistence / logika a UX / název mockupu), modul/obrazovka, původní text, správný text, datum, stav.
- Mapované moduly: Business (Nová nabídka, Hledání, Firmy a subjekty, Nastavení účtu), Public (Zprávy, Hledání, Uchazeči), Admin (Státy, Banky, Měny a kurzy, Inzerce, Inzerenti, Zprávy, Tikety, Navigace adminu, Právní formy, Obory činností, Profese, Účetnictví).

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- Stránka je sama soupisem rozporů; mezi nejdůležitější produktová rozhodnutí patří:
  - Business vs Public rozdílné kategorie e-mailů (Informační vs Marketingové; Slevové kódy/Nové funkce vs Nová funkce/Nový produkt) – je to záměr?
  - Bankovní údaje – dva stejné výsledky „Bankovní účet byl změněn“ (změna účtu i aktualizace tokenu) – záměr?
  - Odblokování – dva různé dialogy (dvoukrokový vs jedno potvrzení) – sjednotit.
  - Čas schvalování 24 h vs 48 h – sjednotit.
  - „Pouze pokud je inzerce za AB“ – nejasná formulace.
  - Zablokování nabídky vs Business událost (viz Otevřené body).
  - Rozdílné chování Hledání bez výsledku (Smazat vs Přidat jako klíčové slovo).
- Datované bloky obsahují i interní poznámky („v exportu se nezobrazují“, „vzorová data“), které nejsou součástí UI.

## Poznámka pro kroková vizualizace
- Není user-flow aplikace. V Brief workspace vhodné jako:
  - `Audit UI textů` → uzel `Nález` (typ: překlep / nekonzistence / logika / UX) → modul → původní text → navržená oprava → stav.
  - Křížové vazby: `Nález` → cílová obrazovka/modul (`Obory činností – prázdný stav`, `Banky – smazání`, `Inzerenti – Možnosti`, …).
  - Datovaná časová osa bloků 26. 11. → 18. 12. 2026.

## Tooling potřeba v Atrium
- Evidence nálezů/auditu s typem, modulem, původním a správným textem, odkazem na obrazovku a datem; možnost zobrazit v UI přesně původní (chybný) text s anotací „known issue“ a navrženou opravou.
- Filtrování podle modulu a typu nálezu; propojení s backlogem otevřených bodů.
