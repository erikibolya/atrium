# Digest zadani (5 stránek)

Strukturované výtahy z poznámek (shrnutí, průběh, pravidla, rozpory) pro rychlou syntézu. Plné poznámky jsou v `notes/pages/`.


## Rozcestník (`zadani/zadani-projektu/rozcestnik`)

- URL: https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/rozcestnik · důvěryhodnost: vysoká – jde o textový rozcestník dokumentace bez screenshotů; obsah je jasný, nejde o obrazovku aplikace.

**Shrnutí**
Meta-stránka zadání projektu: rozcestník kapitol a návod, jak dokumentaci číst. Není to obrazovka ActiJobs, ale klíč k pochopení celé dokumentace (tři aplikace Business/Public/Admin, konvence značení `(url)`, `(url procesu)`, `!!DOPLNIT!!`, `Refactored`, význam žlutých/modrých štítků a rámečku prohlížeče na obrázcích).


**Uživatelský průběh**
- Není uživatelský tok aplikace. Čtenář si odsud rozklikne:
  1. `Přehled a kontext` – o co jde, tři aplikace, technologie.
  2. `Pravidla spolupráce a dokumentace`.
  3. `ActiJobs.Business` – portál pro inzerenty (shelf Business).
  4. `ActiJobs.Public` – portál pro uchazeče (shelf Public).
  5. `ActiJobs.Admin` – administrace portálu (shelf Admin).
  6. `Otevřené body k doplnění`.
  7. `Inzertní profily (návrh)` – nově zpracovaná kapitola (kniha Muj účet, kapitola Inzertní profily).


**Pravidla**
Konvence čtení dokumentace:
- `(url)` = odkaz na konkrétní obrazovku nebo stránku v BookStacku.
- `(url procesu)` = odkaz na stránku s popisem celého procesu (větve, obrazovky, stavy).
- Žluté a modré štítky na obrázcích většinou popisují stav, nejsou součástí UI (není to pravidlo).
- Rámeček prohlížeče kolem screenshotu je jen mockup od designéra, není součástí designu.
- `!!DOPLNIT!!` = místo bez definované funkcionality, čeká na zadání.
- `Refactored` = jediné komponenty z Au.Net.UI, které se mají používat.
- Původní zadání bylo přeneseno z Google Docs („ActiJobs dokumentace“) 24. 11. 2026; původní dokument zůstává jako archiv; požadavky jsou rozložené přímo u stránek na policích Public, Business a Admin.
- Stav dokumentace: kapitola `Inzertní profily` je zpracovaná nově – procesy rozřezané po krocích: `Inzertní profily (návrh)`.


**Rozpory**
- Odkaz `Inzertní profily (návrh)` míří na knihu `muj-ucet-sUe/chapter/inzertni-profily`; v textu je kapitola označena jako nově zpracovaná.
- `Refactored` komponenty mají být jediné povolené z Au.Net.UI (kontext pro tooling/design system).
- Jinak bez rozporů (meta stránka).


## Přehled a kontext (`zadani/zadani-projektu/prehled-a-kontext`)

- URL: https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/prehled-a-kontext · důvěryhodnost: vysoká – čistě textová specifikace projektu a technického stacku, bez screenshotů a bez rozporů.

**Shrnutí**
Úvodní kapitola zadání: co je ActiJobs (pracovní portál), že jde o enterprise produkt do produkce s existující codebase, přehled tří aplikací (Business, Public, Admin) a technologický stack (.NET, Blazor hybrid server+WASM, Postgres, sdílená knihovna Au.Net / Au.Net.UI, lokalizace, identity).


**Uživatelský průběh**
- Není user-flow; jde o kontext. Rámcově:
  1. Uživatel hledá práci → `ActiJobs.Public`.
  2. Firma spravuje inzeráty → `ActiJobs.Business`.
  3. Administrátor spravuje veškerá data a nastavení portálu → `ActiJobs.Admin`.


**Pravidla**
- ActiJobs je pracovní portál; většina codebase už obsahuje hotový kód (někdy kvalitnější, někdy méně kvalitní), projekt se skládá z několika na sebe navazujících aplikací.
- Jde o **enterprise produkt do produkce – vše musí být na produkční úrovni**.
- **Vývojový stack:** Postgres jako databáze; nejnovější .NET; Blazor v hybridním módu server + WASM s dynamickým přepínáním (statický prerender → Blazor Server → po stažení WASM běží aplikace v prohlížeči).
- **Sdílená knihovna Au.Net:** všechny projekty používají sdílenou knihovnu Au.Net (hotové obecné modely a funkcionality pro rodinu projektů, do budoucna i další projekty); součástí je kompletní UI knihovna Au.Net.UI (Blazor), aktuálně dodělávaná. Veškeré komponenty v projektech mají využívat moduly a UI z této knihovny – téměř žádný jiný custom kód. Když není jasné, kterou komponentu použít nebo chybí, je potřeba se zeptat (doporučení nebo společná tvorba). Staré komponenty neobsahují slovo `Refactored` – takové se již nemají používat; používají se pouze nové refaktorované komponenty. Velmi rozbitou komponentu lze opravit/navrhnout opravu.
- **Lokalizace:** celý web má být multijazyčný – přepínání jazyků a textů. Překladové balíčky textů se generují z JSON souborů pomocí Roslyn kompilátoru; překlady mají využívat cache.
- **Identita a přihlašování:** řeší se přes identity balíčky .NET, bez externího poskytovatele. Je zde dopr …


**Rozpory**
- Žádné rozpory v textu.
- Otevřené: kvalita doprogramovaného rozšíření .NET identity (posoudit, zda používat); stav dokončení Au.Net.UI (dodělává se).
- Gating pravidlo pro vývojáře: custom komponenty jen výjimečně, jinak Au.Net.UI (`Refactored`), případně se zeptat.


## Pravidla spolupráce a dokumentace (`zadani/zadani-projektu/pravidla-spoluprace-a-dokumentace`)

- URL: https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/pravidla-spoluprace-a-dokumentace · důvěryhodnost: vysoká – čistě textová procesní stránka (kapitola 3), bez screenshotů; popisuje pravidla práce s dokumentací a nástrojem AiDevBoard, ne UI aplikace.

**Shrnutí**
Procesní pravidla projektu: fázi po fázi postupovat podle plánu a opravovat codebase včetně testů (unit, integrační, E2E); BookStack je dokumentace stránek i celých procesů a je potřeba projít všechny odkázané podklady včetně obrázků; otázky klást přes OpenCode UI s uzavřenými možnostmi; zřídit přehledový web **AiDevBoard** (devboard.vpn.actijobs.com) pro vizualizaci hotových funkcí a požadavků.


**Uživatelský průběh**
Procesní tok (nejde o UI tok aplikace):
1. Z kompletního popisu projektu (shelve Business, Public, Admin) vytvořit plán postupu fázi po fázi.
2. Podle výsledného plánu opravovat aktuální codebase; součástí jsou testy – unit, integrační a E2E (některé už jsou přítomné).
3. Při čtení BookStacku projít všechny odkázané podklady (i stránku jen s nadpisem/popiskem obrázku, kapitolu/knihu), zobrazit obrázky, přečíst a zpracovat kroky a stavy – projít vše, ne jen první informaci.
4. Když není přesně jasné, jak proces funguje, vygenerovat flow graf se všemi větvemi, nechat okomentovat a vyjasnit; flow v dobrém formátu pro zobrazení a úpravu v online opensource nástroji.
5. Po zpracování direktivních odkazů projít celý BookStack (další flow, texty, obrázky, které nebyly poslány) a zařadit do funkcí webu; věci navíc konzultovat.
6. Při dotazech používat model otázek v OpenCode UI – uzavřené možnosti, poslední možnost „napiš vlastní text“.
7. Vygenerovat přehledový web AiDevBoard: flow struktura funkcí webu, všechny funkcionality, stav hotové/chybí/čeká na rozhodnutí; možnost pushovat notifikace o nových funkcích; napojení AI přes pravděpodobně MCP server.


**Pravidla**
- Plán a kvalita: podle plánu se opravuje aktuální codebase; součástí jsou testy (unit, integrační, E2E).
- BookStack = dokumentace jednotlivých stránek a stránek s celými procesy (fotografie, nadpisy, texty). Může odkazovat na stránku jen s nadpisem, stránku s více záznamy, kapitolu či knihu. Je důležité projít vše, zobrazit (computer vision), přečíst, zaznamenat a zpracovat.
- Fotky jsou občas namíchané dohromady; flow lze vygenerovat a následně komentovat/vyjasnit.
- Flow ve formátu vhodném pro zobrazení a úpravu v online opensource nástroji.
- Otázky: model otázek v OpenCode UI – uzavřené možnosti, poslední možnost „napiš vlastní text“.
- AiDevBoard: kompletní technologický dashboard pro AI vývoj – **ne pro zadávání úkolů**. Na každém projektu by mělo jít AI říct, že existuje tahle aplikace, kde může vizualizovat svoji práci, hotové věci a požadavky z chatu; ty se tam mají automaticky promítat – pravděpodobně nějaký MCP server. Bude to velká produkční aplikace – vystavit na veřejném GitHubu.
- Název: `AiDevBoard`, doména `devboard.vpn.actijobs.com`.


**Rozpory**
- AiDevBoard je v této kapitole popsán jako součást doporučení („Celkově by bylo dobré vygenerovat přehledový web“), v otevřených bodech je uvedeno, že není součástí zadání, ale je doporučený nástroj – mírný rozdíl v závaznosti.
- MCP server pro automatické promítání je jen pravděpodobný návrh, ne hotové rozhodnutí.
- Není určen konkrétní opensource nástroj pro flow.


## Otevřené body k doplnění (`zadani/otevrene-body-a-nalezy/otevrene-body-k-doplneni`)

- URL: https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/otevrene-body-k-doplneni · důvěryhodnost: vysoká – textový souhrn nedodělků (stav k datům 26. 11., 30. 11., 1. 12., 9. 12., 11. 12., 14. 12., 17. 12. a 18. 12. 2026), bez screenshotů; jde o meta-dokumentaci, ne obrazovku aplikace.

**Shrnutí**
Souhrnná stránka (kapitola 7) míst, která v zadání nemají definovanou funkcionalitu / chybí k nim podklady, rozdělená podle aplikací Business, Public a Admin a dále tematicky. Slouží jako backlog mezer dokumentace: co je hotové, co čeká na zadání a jaké textové vady je potřeba opravit. Není to UI.


**Uživatelský průběh**
- Není user-flow; jde o evidenci otevřených bodů. Obsah:

**ActiJobs.Business**
- Události – chybí funkcionalita.
- Zprávy – chybí funkcionalita.
- Firmy a subjekty – zpracováno; 7 stránek s 25 obrázky.
- Nastavení účtu – chybí odkazy (změna hesla, změna e-mailu, notifikace, zařízení, zrušení účtu).
- *Firmy a subjekty – zbývá opravit (texty):* „Firmu nebylo možé ověřit“ (možné), „Ičo“ (IČO), „Přidejte si Vaší další firmu“ (svou), „zvlášt“ (zvlášť), „jmenem“ (jménem), „Potvrzuji že“ (čárka), „Ziskoví subjekt“ vs „Ziskový“.

**ActiJobs.Public**
- Zadání je rozpracované přímo u jednotlivých obrazovek na polici Public – samostatná stránka se zadáním už neexistuje.
- *Public – zbývá doplnit:* Rozcestník Public – přidat položku Zprávy.

**ActiJobs.Admin**
- Objednávky – chybí funkcionalita.
- Tikety – stránky a odkazy doplněny; zbývá Přidání další firmy (chybí podklad) a Nápověda u Převzetí již zaregistrované firmy.
- Promokódy – chybí odkazy.
- Zprávy – založena kniha a stránka, čeká na podklady.
- Inzerce – zpracováno; 8 stránek s 19 obrázky.
- Uchazeči – zpracováno; 5 stránek s 7 obrázky.
- Služby – založena kniha se stránkami Členství, ActiBony, Typy inzercí, Ceníky a Inzerce; obsah čeká na zadání.
- Nastavení → Smluvní dokumenty, Hostované služby – CRON – čeká na zadání.
- Datové zdroje – založena kapitola se stránkami Profese, Seznamy, Firmy a Nabídky; obsah čeká na zadání.
- Nastavení → Dokumenty, Lokalizace a Státy – zpracováno; u Států hotovo 10 stránek s 39 obrázky.
- Nastavení → Banky – zpracováno; 4 stránky s 13 obrázky.
- Nastavení → Měny a Měnové kurzy – zpracováno; 5 stránek s 10 obrázky.
- *Zprávy – zbývá dořešit:* Mazání zpráv k odeslání – není dořešené, jak smazat nebo odvolat zprávu zařazenou k odeslání před jejím odesláním.
- *Státy – zbývá doplnit (stav …


**Pravidla**
- Jde o seznam mezer/vad k doplnění – žádná aplikační validační pravidla. Z textu vyplývají dílčí požadavky na opravy (překlepy, mezery před otazníky, sjednocení terminologie, chybějící chybové a prázdné stavy).


**Rozpory**
- Stránka je sama souhrnem otevřených otázek; klíčové produktové nejasnosti k rozhodnutí:
  - Události: vzniká při zablokování nabídky z Admin tiketu `Nahlášený inzerát` samostatná Business událost, nebo se projeví jinak?
  - Zprávy: jak smazat/odvolat zprávu zařazenou k odeslání před jejím odesláním?
  - Business: tahat Banky/Měny/Kurzy z API? Obsah Admin dashboardu (KPI, souhrny, moduly) je otevřený, návrh ve vývoji; Business Homepage a přihlášení nedopracované.
  - Datové zdroje: stránky Profese, Seznamy, Firmy, Nabídky čekají na zadání (pozn.: kapitola Datové zdroje je jinde zmíněna jako „zpracováno“ pro Státy/Banky/Měny, ale Datové zdroje samotné čekají).
  - Inzerenti: zadání 6.3 je zastaralé (záložky vs jednostránkový detail s menu Možnosti; Peněženka → ActiBony; Firmy → Subjekty; chybí Odpovědi a Objednávky a faktury).
  - Rozpor v názvosloví: `Promokódy` vs `Promo kódy`; `Členství – chybí podklad 02. - Detail - Členství` – může jít o detail inzerenta, ne stránku Služby Členství.
  - Některé stránky označené jako „zpracováno“ mají přesto výslovně uvedené chybějící podklady (např. Státy, Banky, Měny).


## Nálezy z dokumentace (`zadani/otevrene-body-a-nalezy/nalezy-z-dokumentace`)

- URL: https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/nalezy-z-dokumentace · důvěryhodnost: vysoká – rozsáhlý textový audit dokumentace (překlepy, nekonzistence, logické a UX vady) s datovanými bloky od 26. 11. do 18. 12. 2026, bez screenshotů; jde o meta-dokumentaci kvality UI textů, ne o obrazovku aplikace.

**Shrnutí**
Katalog nalezených vad v podkladech napříč celým portálem (Business, Public, Admin) – překlepy v UI, nekonzistence textů/terminologie, logické a UX chyby, názvy mockupů – plus datované dodatky k jednotlivým modulům (Státy, Banky, Měny, Uchazeči, Inzerce, Firmy a subjekty, Zprávy, Nastavení účtu, Inzerenti, Navigace adminu, Právní formy, Obory činností, Profese, Hledání, Nová nabídka). Slouží jako seznam oprav před implementací.


**Uživatelský průběh**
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

**Logika a UX (26. 11. 2026):** 24 h vs 48 h — různé doby schvalování; „Logo bylo úspěšně uloženo“ i po odeslání ke schválení; „po schválení názvu profilu“ vs „po schválení profil“; KFC vs Restaurace Amrest; Překryv cen 2 499 Kč v ceníku; „vystavena“ místo „zvýhodněna“ na potvrzení zvýhodnění; Zelené tlačítko Pokračovat u destruktivního smazání profilu; Úrovně jazyků mají dvakrát A2 (jedno má být A1); Odblokování: dva různé dialogy (dvoukrokový vs jedno potvrzení); „Pouze pokud je inzerce za AB“ — nejasná formulace; Účetnictví: filtr „Číslo promokódu“ u objednávek; tlačít …


**Pravidla**
- Nejde o aplikační pravidla, ale o pravidla kvality UI: jednotná terminologie (Inzerent/Firma, Ověřený/Neověřený, Účetnictví vs Objednávky a faktury), jednotné formáty dat (relativní vs absolutní), bez mezer před otazníkem, správná diakritika, konzistentní názvy tlačítek (Přidat položku vs Nová banka) a výsledkových titulků.
- Doporučené opravy: tlačítko Smazat nemá být aktivní bez zaškrtnutí potvrzovacího pole; destruktivní akce nemají mít zelené tlačítko Pokračovat; chybí chybové stavy (validace, selhání API) a prázdné stavy.


**Rozpory**
- Stránka je sama soupisem rozporů; mezi nejdůležitější produktová rozhodnutí patří:
  - Business vs Public rozdílné kategorie e-mailů (Informační vs Marketingové; Slevové kódy/Nové funkce vs Nová funkce/Nový produkt) – je to záměr?
  - Bankovní údaje – dva stejné výsledky „Bankovní účet byl změněn“ (změna účtu i aktualizace tokenu) – záměr?
  - Odblokování – dva různé dialogy (dvoukrokový vs jedno potvrzení) – sjednotit.
  - Čas schvalování 24 h vs 48 h – sjednotit.
  - „Pouze pokud je inzerce za AB“ – nejasná formulace.
  - Zablokování nabídky vs Business událost (viz Otevřené body).
  - Rozdílné chování Hledání bez výsledku (Smazat vs Přidat jako klíčové slovo).
- Datované bloky obsahují i interní poznámky („v exportu se nezobrazují“, „vzorová data“), které nejsou součástí UI.
