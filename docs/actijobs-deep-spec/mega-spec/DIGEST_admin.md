# Digest admin (114 stránek)

Strukturované výtahy z poznámek (shrnutí, průběh, pravidla, rozpory) pro rychlou syntézu. Plné poznámky jsou v `notes/pages/`.


## Homepage – login a dashboard (`admin/homepage/homepage-login-a-dashboard`)

- URL: https://bookstack.vpn.actijobs.com/books/homepage/page/homepage-login-a-dashboard · důvěryhodnost: nízká – stránka obsahuje jen 2 věty zadání, žádný screenshot, dashboard je výslovně „čeká na podklad (dashboard)“ a jeho obsah je „zatím na tobě“.

**Shrnutí**
Zakládající stránka Admin portálu: homepage Admin portálu obsahuje přihlašovací obrazovku (login) bez možnosti samoobslužné registrace. Po přihlášení uživatel přistane na dashboardu s KPI, souhrny a moduly. Konkrétní obsah dashboardu není v dokumentaci určen.


**Uživatelský průběh**
1. Nepřihlášený interní uživatel otevře Admin homepage → zobrazí se login (bez registrace) → zadá přihlašovací údaje → po úspěšném přihlášení je přesměrován na dashboard.
2. Na dashboardu vidí KPI, souhrny a moduly (konkrétní nejsou specifikovány).
3. Větev „nemám účet“: registrace není možná z UI; účet musí být vytvořen zevnitř systému (mimo tuto obrazovku).
4. Chybové stavy přihlášení (špatné heslo, uzamčení, zapomenuté heslo) nejsou v podkladech popsány.


**Pravidla**
- Na homepage **není možnost registrace**; účty vznikají pouze zevnitř systému.
- Po přihlášení vždy následuje dashboard.
- Další pravidla ani validace nejsou uvedeny.


**Rozpory**
- Zcela chybí screenshot loginu i dashboardu.
- Není známo, jaká pole login obsahuje, jak se řeší zapomenuté heslo, jaké jsou role Admin portálu ani kdo zakládá účty.
- Obsah dashboardu (KPI, souhrny, moduly) je otevřený úkol („návrh obsahu dashboardu je zatím na tobě“).
- Není jasné, zda login je společný pro všechny interní role, ani zda existuje 2FA.


## Tikety – Obecné (`admin/tikety-r16/tikety-obecne`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-obecne · důvěryhodnost: vysoká – text je konzistentní se 4 screenshoty (detail tiketu, detail nahlášení, parametry, Zpracovat); drobné rozpory v labelech mezi screenshoty různých stránek jsou níže označeny.

**Shrnutí**
Přehledová stránka interního tiketového systému Admin portálu. Tikety jsou interní požadavky vznikající z akcí uchazeče nebo inzerenta; Admin je zpracovává ručně a mezi stavy odesílá informační e-maily dotčené straně. Stránka definuje 4 stavy tiketu, společné části detailu, parametry a způsob zpracování (schválit / zamítnout / předat k řešení) a vypisuje všech 10 typů tiketů.


**Uživatelský průběh**
1. Uživatel Admin portálu otevře **Výpis tiketů** → vybere stavovou záložku (Nevyřízené / Přiřazené / V řešení / Vyřízené) → klikne na tiket → otevře se **Detail tiketu**.
2. V detailu klikne na **Zpracovat** → otevře se okno Zpracovat s volbami Schválit / Zamítnout / Předat k řešení.
3. Volba **Schválit** → zobrazí se formulář parametrů definovaných pro daný typ tiketu (textové pole, výběr z možností, boolean přepínač) → po vyplnění souhrn s číslem tiketu → potvrzení → tiket je úspěšně schválen, stav Vyřízené (Schváleno), odešle se informační e-mail dotčené straně.
4. Volba **Zamítnout** → vyplní se parametry (důvod) → souhrn → potvrzení → tiket je úspěšně zamítnut, stav Vyřízené (Zamítnuto), odešle se informační e-mail.
5. Volba **Předat k řešení** → souhrn s číslem tiketu a potvrzením → potvrzení → tiket se přesune do **V řešení** a odešle se informační e-mail → později se tiket znovu otevře a po vyřešení nastaví na **Vyřízené**.
6. Kadeřád otevře detail → může kliknout na **Inzerent**, **Nabídka** nebo **Historie nahlášení** (u nahlášení) → přejde na navazující obrazovku.
7. Tlačítko **i** v patičce detailu → otevře Nápovědu k typu tiketu (dle ostatních stránek knihy).


**Pravidla**
- **Tiket může zpracovávat maximálně jeden člověk v jednu danou chvíli** → po převzetí se tiket uzamkne uživateli, který ho převzal.
- **Detail tiketu musí existovat i jako samostatná stránka kvůli share linkům.**
- Parametry definují, jak se má tiket vyhodnotit.
- U zablokování nabídky: vyplňuje se důvod zablokování, způsob schválení (název bankovního účtu, doména, vlastnictví účtu přes DPH), případně další způsob schválení.
- Volba **Bez možnosti odblokování (smazat)** znamená, že tiket nelze dodatečně odblokovat.
- Mezi stavy se odesílají informační e-maily dotčené straně.
- Při předání k řešení se po potvrzení tiket přesune do V řešení, odešle e-mail; později se znovu otevře a po vyřešení nastaví na Vyřízené.
- Stav k 26. 11. 2026: hotové typy mají vlastní stránky; zbývá doplnit „Přidání další firmy“ (čeká na podklad) a „Převzetí již zaregistrované firmy“ (chybí dokončená Nápověda) – pozn.: stránka Převzetí již zaregistrované firmy v této knize existuje, ale její Nápověda je na screenshotu nedokončená.


**Rozpory**
- Screenshot detailu na této stránce (obecný mockup) nese typ „odblokování loga“ a v sekci logo používá label „Zablokované“, zatímco stránka Schválení loga popisuje varianty „Námi smazané“ a „Nové“ – jde o starší/generický mockup vs. novější text.
- Text zmiňuje „Zběžná kontrola loga“ a „Zběžná kontrola názvu profilu“ jako samostatné typy tiketů, ale v seznamu odkazů této stránky chybí odkaz na „Ověření dalšího přiregistrovaného subjektu“ a stránky zběžných kontrol nejsou v batchi.
- Chybí popis, kdo konkrétně zakládá tikety (zda je vytváří systém automaticky z akcí na Public/Business, nebo pracovník).
- Není popsáno, co se stane při odhlášení/expiraci uzamčení tiketu (lease time) ani jak se tiket uvolní, když řešitel nepokračuje.
- Není přesně řečeno, zda „Vyřízené“ je jeden stav se dvěma výsledky (Schváleno/Zamítnuto) – screenshoty to potvrzují (dva badge vedle sebe), text to popisuje slovně.
- Obecný parametrový modal ukazuje dvě pole se stejným názvem „Způsob schválení“ (radio i select) – nejde z něj poznat, které patří ke kterému rozhodnutí.


## Tikety – Inzerent (`admin/tikety-r16/tikety-inzerent`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-inzerent · důvěryhodnost: vysoká – text sedí na jediný screenshot detailu inzerenta (Amrest a.s.); drobné rozdíly (placeholder e-mailu, počet nabídek) jsou jen ilustrativní.

**Shrnutí**
Detail inzerenta (firmy) v Admin portálu, otevíraný z tiketu přes odkaz na inzerenta. Zobrazuje základní údaje o firmě a stav účtu, kontaktní, fakturační a platební údaje a dole akce Historie a Možnosti. Slouží jako referenční karta firmy při posuzování tiketů.


**Uživatelský průběh**
1. V detailu tiketu klikne uživatel na odkaz inzerenta (např. „Amrest a.s.“) → otevře se `Firmy · Detail inzerenta` pro danou firmu.
2. Prohlédne základní údaje (typ, stát, datum registrace, stav účtu Ověřený, počet nabídek, členství, ActiBony).
3. Klikne na tyrkysové „»“ v řádku Fakturační údaje → otevře se detail fakturačních údajů.
4. Klikne na tyrkysové „+“ v řádku Platební údaje → přidá nový bankovní účet (formulář není na screenshotu); kliknutím na červený koš účet odebere.
5. Dole klikne na **Historie** → otevře se historie (obsah není na této stránce popsán); nebo **Možnosti** → otevře se nabídka možností (obsah není popsán).


**Pravidla**
- Základní údaje obsahují stav účtu (např. „Ověřený“), počet nabídek, členství a stav ActiBonů.
- Účty lze přidávat i odebírat.
- Fakturační údaje se needitují přímo zde; tlačítkem vpravo se otevírá jejich detail (odkud se zřejmě schvalují změny – viz Tiket Schválení fakturačních údajů).
- Ostatní validace nejsou uvedeny.


**Rozpory**
- Není popsán obsah tlačítek **Historie** a **Možnosti**, ani formulář pro přidání bankovního účtu a obsah detailu fakturačních údajů.
- Není vysvětleno, co se stane po odebrání účtu (validace, potvrzení).
- Text říká „Tlačítkem vpravo se otevírá detail fakturačních údajů“ – screenshot má vpravo jen ikonu „»“, bez textu.
- Není jasné, zda jsou ActiBony a Členství odkazy (šipka » naznačuje proklik).


## Tikety – Nabídka (`admin/tikety-r16/tikety-nabidka`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nabidka · důvěryhodnost: vysoká – text odpovídá screenshotu detailu nabídky (Amrest/KFC ukázka); screenshot je bohatší (obsahuje konkrétní hodnoty a boxy).

**Shrnutí**
Detail pracovní nabídky (inzerátu) v Admin portálu, otevíraný z tiketu přes odkaz na nabídku. Zobrazuje parametry pracovní nabídky, požadavky (znalosti a zkušenosti), benefity, popis nabídky a kontakt na inzerenta. Slouží k posouzení nabídky při řešení tiketu (nahlášení, odblokování apod.).


**Uživatelský průběh**
1. V tiketu uživatel klikne na odkaz nabídky (Inzerce) → otevře se `Detail nabídky`.
2. Prohlédne si základní parametry, znalosti a zkušenosti, benefity, popis nabídky a kontakt na inzerenta.
3. Může kliknout na inzerenta (profil firmy/nabídky dle kontextu) nebo na kontaktní osobu (zda je odkaz, není na screenshotu zřetelné – karta bez podtržení).
4. Dole klikne na **Možnosti** → otevře se nabídka možností (obsah není na této stránce popsán).


**Pravidla**
- Na této stránce nejsou explicitní validační pravidla; slouží jako referenční zobrazení nabídky pro rozhodování v tiketu (blokace/odblokování).
- Zobrazené atributy: mzda jako rozsah, ubytování jako „Ano ( Zajištěné a hrazené )“, jazyky s úrovní (B2).


**Rozpory**
- Obsah tlačítka **Možnosti** není popsán.
- Není jasné, které prvky jsou klikatelné (inzerent, kontaktní osoba, benefity).
- Screenshot obsahuje duplicitní benefit „Auto i pro soukromé účely“ (pravděpodobně mockup).
- Chybí popis, jak se detail nabídky chová, když je nabídka zablokovaná/smazaná (zda je vidět stav).


## Tikety – Historie nahlášení (`admin/tikety-r16/tikety-historie-nahlaseni`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-historie-nahlaseni · důvěryhodnost: vysoká – text odpovídá oběma screenshotům (detail tiketu s odkazem + stránka historie); drobná odchylka v breadcrumbu (viz Rozpory).

**Shrnutí**
Přehled všech nahlášení konkrétního inzertního profilu (nikoli historie změn tiketu). Říká, kolikrát byl profil nebo jeho nabídka nahlášen a jaké tikety z toho vznikly. Pomáhá rozlišit ojedinělé nahlášení od opakovaně nahlašovaného profilu.


**Uživatelský průběh**
1. Uživatel otevře detail tiketu Nahlášený inzerát → u pole **Historie nahlášení** vidí souhrn „X nahlášení / Y tikety“.
2. Klikne na tento údaj → otevře se stránka **Historie nahlášení** daného profilu.
3. V hlavičce vidí název profilu/nabídky, inzerenta a celkový počet nahlášení (60).
4. Ve stránkovaném seznamu prochází jednotlivé tikety (případy nahlášení) s číslem tiketu, datem vytvoření, počtem nahlášení v tiketu, řešitelem, datem vyřízení a stavem (barva/ikona).
5. Mezi stránkami listu se pohybuje tlačítky ← / → (zobrazeno „1/3“).


**Pravidla**
- Historie nahlášení = přehled všech nahlášení konkrétního inzertního profilu, **není to historie změn tiketu**.
- Počet nahlášení se agreguje do tiketů (jeden tiket = jeden případ nahlášení; tiket může nést více nahlášení, např. 59 + 1 = 60).
- Signál pro důkladnější kontrolu: profil s více tikety a vysokým počtem nahlášení.
- Seznam je stránkovaný.


**Rozpory**
- Text tvrdí, že řádek zobrazuje „stav tiketu“; na screenshotu je stav pouze implicitní (barva/ikona data vyřízení), bez textu „Nevyřízené/Přiřazené/V řešení/Vyřízené“.
- Breadcrumb na screenshotu je `Nabídky · Detail · Historie nahlášení`, ačkoli historie je definována pro inzertní profil; není jasné, zda je vázána na nabídku, nebo na profil (text říká „konkrétního inzertního profilu“, hlavička ukazuje název nabídky „Asistentka administrativy“).
- Chybí popis, zda klik na řádek tiketu v historii otevírá detail tiketu (pravděpodobné, ale není doloženo).
- Chybí, kolik položek je na stránce (stránkování 1/3 při 2 viditelných řádcích je mockup).
- V textu je překlep „inzerentního profilu“.


## Tikety – Výpis tiketů (`admin/tikety-r16/tikety-vypis-tiketu`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-vypis-tiketu · důvěryhodnost: vysoká – 7 screenshotů pokrývá všechny 4 stavy, modal převzetí, hledání a výsledky hledání; text odpovídá. Rozpory: filtr chip „Lukáš Mára“ a popisek „4 nabídky“ na screenech nejsou v textu vysvětleny.

**Shrnutí**
Výchozí obrazovka správy tiketů v Admin portálu. Nahoře jsou čtyři přepínače stavů, ikona hledání a seznam tiketů; vpravo nad seznamem tlačítko Filtry, dole stránkování. Kliknutím na tiket se otevře okno Převzetí tiketu; lupou se otevře modal Hledání napříč stavů.


**Uživatelský průběh**
1. Uživatel otevře **Tikety** → načte se výchozí Výpis tiketů se záložkami stavů a počty.
2. Přepne záložku stavu (Nevyřízené / Přiřazené / V řešení / Vyřízené) → seznam se přenačte pro daný stav (jiné doplňkové sloupce vpravo).
3. Klikne na tiket v seznamu (v Nevyřízených) → otevře se okno **Převzetí tiketu** s typem události a číslem → klikne **Převzít** → tiket se přiřadí aktuálnímu řešiteli (stav Přiřazené); klikne **Ne** → zavře modal bez změny.
4. Klikne na lupu → otevře se modal **Hledání** → zadá číslo tiketu / název firmy-inzerenta / IČO / e-mail → zobrazí se výsledky napříč stavy se stavem, řešitelem a datem vyřízení.
5. Klikne na **Filtry** (vpravo nad seznamem) → dle textu se otevře filtrování seznamu; dle zadání jde o modální okno se searchbarem (SelectModal) pro vyhledávání tiketů napříč stavy. Aktivní filtr se zobrazí jako chip „Lukáš Mára ×“ pod záložkami; křížkem se filtr odebere.
6. Mezi stránkami se pohybuje tlačítky ← / → (indikátor „1/3“).


**Pravidla**
- Převzetí tiketu je možné kliknutím na tiket; tiket se přiřadí aktuálnímu řešiteli.
- Převzatý tiket je uzamčen řešiteli (viz Tikety – Obecné: max. jeden člověk v danou chvíli).
- Hledání funguje podle čísla tiketu, názvu firmy/inzerenta, jména uchazeče (zadání), IČO a e-mailu, napříč stavy zpracování.
- Filtry lze aplikovat na seznam (chip s řešitelem „Lukáš Mára ×“); kombinují se s aktivní stavovou záložkou.
- Seznam je stránkovaný (ukázka 1/3).


**Rozpory**
- Na všech 4 screenech je nahoře v záložkách count „(4)“, ale řádků je 5, a nad seznamem je „4 nabídky“ – mockup nekonzistence; navíc slovo „nabídky“ místo „tikety“.
- Filtr chip „Lukáš Mára ×“ je na screenech všech stavů, přestože v Nevyřízených žádný řešitel není – není popsáno, co přesně chip filtruje (řešitele? pohled aktuálního uživatele?).
- Text popisuje Filtry dvakrát a mírně odlišně: jednou „Tlačítko Filtry otevírá filtrování seznamu“, v zadání „modální okno se searchbarem (SelectModal), kde lze vyhledávat tikety napříč stavy podle čísla tiketu, názvu firmy / profilu inzerenta, jména uchazeče, IČO a e-mailu“ – není jasné, zda je to totéž jako Hledání (lupa), nebo jiné UI.
- Text u hledání uvádí „jméno uchazeče“ jen v zadání, placeholder na screenshotu ho neuvádí.
- Click-through z výsledků hledání na detail tiketu není popsán.
- Je rozdíl mezi tím, zda klik na tiket v Nevyřízených otevře rovnou modal Převzetí (dle textu ano), nebo detail; u ostatních stavů není popsáno, co klik dělá (detail).


## Tikety – Nahlášený inzerát (`admin/tikety-r16/tikety-nahlaseny-inzerat`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nahlaseny-inzerat · důvěryhodnost: vysoká – 14 screenshotů pokrývá detail, nápovědu, Zpracovat, důvod, potvrzení, výsledky i všechny stavové varianty; text odpovídá. Rozpory: potvrzovací modaly zamítnutí mají tlačítko „Schválit“ a screenshot „Důvod smazání nabídky“ je veden jako modal souhrnu zamítnutí; text zmiňuje variantu smazání.

**Shrnutí**
Tiket Nahlášený inzerát vzniká na Public – Detail nabídky, když někdo nahlásí nevhodný inzerát. Admin posoudí závažnost; pokud je závažný, nabídku zablokuje, případně smaže. Tím vzniká událost v Business – Můj účet → Události, kde firma vidí výsledek.


**Uživatelský průběh**
1. Někdo nahlásí inzerát na Public – Detail nabídky (důvod + text) → systém založí tiket Nahlášený inzerát ve stavu Nevyřízené.
2. Řešitel ve Výpisu tiketů klikne na tiket → Převzít → tiket je Přifazený, v detailu se zobrazí Převzal = řešitel.
3. V detailu klikne na **i** → Nápověda s postupem a příklady nahlášení; vrátí se Zpět.
4. Klikne na **Zpracovat** → volby:
   - **Předat k řešení** → souhrn s číslem tiketu → potvrzení → stav V řešení (v detailu Řeší), později se v Zpracovat už jen Schválit/Zamítnout.
   - **Schválit** → modal Důvod: vyplní Důvod zablokování nabídky, případně zaškrtne Bez možnosti odblokování (smazat) → Pokračovat → Souhrn (upozornění „Nabídka bude zablokována a inzerentovi bude odeslán informační email“ + důvod) → Schválit → potvrzení „Tento tiket byl úspěšně schválen“ → Ok → tiket Vyřízený/Schváleno, nabídka zablokována (případně smazána), inzerentovi e-mail, událost v Business.
   - **Zamítnout** → Souhrn „Nabídka bude nadále zveřejněna“ → Zamítnout → potvrzení „Tento tiket byl úspěšně zamítnut“ → Ok → tiket Vyřízený/Zamítnuto, nabídka zůstává zveřejněná, e-mail inzerentovi.
   - Varianta smazání: při zamítnutí (viz obr. 8) souhrn „Nabídka bude smazána a inzerentovi bude odeslán informační email“ + Důvod smazání nabídky → potvrzení → tiket Zamítnut?/Vyřízený (dle popisu je varianta smazání vedena pod zamítnutím, ale výsledkový screenshot pro smazání je „Vyřízený – schváleno – nabídka smazána“; viz Rozpory).
5. V detailu může kliknout na odkaz Inzerce → detail nabídky, Historie nahlášení → historie profilu, „Všechny nahlášení (2)“ → seznam všech nahlášení.
6. Po vyřízení tlačítko **Zavřít**.


**Pravidla**
- Tiket vzniká nahlášením na Public – Detail nabídky.
- Schválení = zablokování nabídky (a odeslání info e-mailu inzerentovi); Volba **Bez možnosti odblokování (smazat)** určí, že nabídku nelze později odblokovat; varianta se smazáním používá Důvod smazání nabídky.
- Zamítnutí = ponechání nabídky zveřejněné; e-mail inzerentovi.
- Samostatné pole „Důvod schválení“ neexistuje – při schválení se vyplňuje Důvod zablokování nabídky.
- Po předání k řešení se již nedá znovu Předat k řešení (jen Schválit/Zamítnout).
- Vyřízením vzniká událost v Business – Můj účet → Události.
- Důvody nahlášení: Nevhodný obsah (vulgární slova, rasistické výrazy, nesnášenlivost, politika, nepravdivé informace), Nevhodná nabídka práce (multi-level marketing), Podvodné jednání, Jiný důvod.
- Přiřazený tiket = převzatý řešitelem, čeká na zpracování; V řešení = předán/odložen; Vyřízený = Schváleno/Zamítnuto + Vyřízeno.


**Rozpory**
- **Varianta smazání je nejednoznačná:** text ji popisuje v sekci „Zamítnutí tiketu“ (souhrn „Nabídka bude smazána…“, vyplní se Důvod smazání nabídky, potvrzení „tiket byl úspěšně zamítnut“), ale screenshot obr. 8 má v souhrnu tlačítko **Schválit** a stavový screenshot obr. 13 je „Vyřízený – **schváleno** – nabídka smazána“. Není jasné, zda je smazání výsledkem Schválit (se zaškrtnutým Bez možnosti odblokování), nebo Zamítnout.
- Jak se uživatel dostane k modalu Důvod smazání nabídky (která volba/checkbox) není na screenshotu – chybí krok mezi Zpracovat a tímto modalem.
- V modalu Zamítnutí (obr. 7) nejsou žádná pole, ačkoli text říká „Před potvrzením se zobrazí souhrn…“; kde se vyplňuje případný důvod zamítnutí bez smazání, není zřejmé.
- Tlačítko „Schválit“ u zamítacího souhrnu (obr. 8) a „Schválit“ u zamítnutí v jiných tiketech je nejednotné (viz i další stránky).
- Detailní screenshoty ukazují „Přifazený“ (bez diakritiky „Přiřazený“) a v obecném detailu „Převzal“, ve stavu V řešení „Řeší“; text používá různé názvy.
- Datum nahlášení 12.02.2023 vs. vytvoření tiketu 01.02.2025 (mockup nekonzistence).
- Není popsáno, co znamená odkaz „Všechny nahlášení (2)“ – zda otevře seznam všech nahlášení tiketu.


## Tikety – Odblokování nabídky (`admin/tikety-r16/tikety-odblokovani-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-odblokovani-nabidky · důvěryhodnost: vysoká – 13 screenshotů pokrývá detail, nápovědu, Zpracovat, důvod, potvrzení, výsledky i stavy; text odpovídá. Rozpory: tlačítko „Schválit“ u zamítacího souhrnu (obr. 8), stavový screenshot zamítnutí zobrazuje dvě varianty zpráv najednou.

**Shrnutí**
Tiket Odblokování nabídky vzniká, když inzerent požádá o odblokování dříve zablokované nabídky. Admin posoudí nahlášení a rozhodne, zda nabídku odblokuje (schválí), žádost zamítne (nabídka zůstane blokovaná), nebo zamítne se smazáním nabídky (přesun do koše, po 30 dnech automatické smazání).


**Uživatelský průběh**
1. Inzerent požádá o odblokování dříve zablokované nabídky → vznikne tiket Odblokování nabídky (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí důvod zablokování nabídky, poznámku od inzerenta, počet nahlášení a historii nahlášení.
3. Klikne **i** → Nápověda (postup a tři rozhodnutí) → Zpět.
4. Klikne **Zpracovat** → Schválit / Zamítnout / Předat k řešení:
   - **Předat k řešení** → souhrn + potvrzení → stav V řešení (Řeší); později už jen Schválit/Zamítnout.
   - **Schválit** → Souhrn „Nabídka bude odblokována a inzerentovi bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → stav Vyřízený/Schváleno, nabídka odblokována, e-mail inzerentovi.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí žádosti o odblokování nabídky; volitelně zaškrtne Bez možnosti odblokování (smazat) s oranžovým vysvětlením (koš + smazání po 30 dnech) → Pokračovat:
     - bez checkboxu → Souhrn „Nabídka bude nadále zablokována…“ → Zamítnout → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, nabídka zůstává blokovaná.
     - s checkboxem → Souhrn „Nabídka bude smazána…“ + Důvod smazání nabídky → Zamítnout → potvrzení → Ok → Vyřízený/Zamítnuto, nabídka přesunuta do koše a po 30 dnech smazána.
5. V detailu lze prokliknout Inzerent, Nabídka, Nahlášení, Historie nahlášení.
6. Po vyřízení tlačítko Zpět/Zavřít.


**Pravidla**
- Schválení = odblokování nabídky + info e-mail inzerentovi.
- Zamítnutí = nabídka zůstane blokovaná + info e-mail; vyplňuje se Důvod zamítnutí žádosti o odblokování nabídky.
- Zamítnutí se zaškrtnutým **Bez možnosti odblokování (smazat)**: firma už nemůže znovu požádat o odblokování; nabídka se přesune do koše a po **30 dnech** se automaticky smaže; používá se Důvod smazání nabídky.
- Tři rozhodnutí podle Nápovědy: v pořádku → schválit a odblokovat; není v pořádku → napsat důvod a zamítnout; opakovaně není v pořádku a firma několikrát žádala → zamítnout se smazáním nabídky.
- Po předání k řešení už jen Schválit/Zamítnout.
- Poznámka od inzerenta je součástí detailu; důvod zablokování nabídky z původní blokace se zobrazuje.


**Rozpory**
- Obr. 8 (zamítnutí se smazáním) má tlačítko **Zamítnout** správně, na rozdíl od obdobného screenshotu u Nahlášeného inzerátu (kde je „Schválit“) – mezi stránkami nekonzistentní.
- Stavový screenshot zamítnutí (obr. 13) zobrazuje současně dvě varianty výsledku (zůstala blokovaná / byla smazána) – pravděpodobně mockup obou stavů v jednom; není popsáno, jak se liší zobrazení v reálu.
- Důvod zamítnutí zůstává v souhrnu varianty smazání jako „Důvod smazání nabídky“ – není vysvětlen vztah mezi polem Důvod zamítnutí žádosti a Důvodem smazání (zda se přepíše, nebo jde o dvě pole).
- Text „Volba Bez možnosti odblokování (smazat) znamená, že firma už nebude moci požádat o odblokování; nabídka se přesune do koše a po 30 dnech se automaticky smaže“ – na screenshotu je varování „Firma xyz sro…“, což je zřejmě placeholder.
- Není popsáno, kde přesně inzerent žádost o odblokování zadává (která obrazovka Business).
- Není popsán důvod, proč po vyřízení je v patičce „Zpět“ (obr. 12/13) místo „Zavřít“ jako u Nahlášeného inzerátu.


## Tikety – Ověření identity firmy (`admin/tikety-r16/tikety-overeni-identity-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-overeni-identity-firmy · důvěryhodnost: vysoká – 12 screenshotů pokrývá detail, nápovědu, Zpracovat, způsob schválení, souhrn, výsledek, zamítnutí (včetně oranžového banneru) i stavové varianty; text odpovídá. Rozpory: zamítací souhrn má tlačítko „Schválit“, řádek „IČ“ vs. text „IČ“, a field „Účet“/„Název účtu“ nejsou v textu detailu výslovně zmíněny (text říká „IČ, účet a název účtu“).

**Shrnutí**
Tiket Ověření identity firmy vzniká, když se při registraci nepodařilo automaticky ověřit identitu firmy (např. podle názvu bankovního účtu nebo údajů v rejstříku). Admin musí identitu ověřit ručně: projde nápovědu, zkontroluje účet/doménu/ARES/DPH/web/datovou schránku, vybere způsob schválení a firmu buď ověří (prodlouží členství), nebo zamítne (dobropis, vrácení peněz, odebrání firmy z účtu).


**Uživatelský průběh**
1. Firma se registruje a automatické ověření identity selže → vznikne tiket Ověření identity firmy (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí IČ, účet, název účtu, důvod neověření, pomocné odkazy.
3. Může otevřít pomocné odkazy Ares / DPH / Whois / firmy.cz → ověření u externích zdrojů.
4. Klikne **i** → Nápověda (5 možností ověření, 2 rozhodnutí) → Zpět.
5. Klikne **Zpracovat** → Schválit / Zamítnout / Předat k řešení:
   - **Předat k řešení** → souhrn + potvrzení → V řešení; později jen Schválit/Zamítnout.
   - **Schválit** → Způsob schválení (radio 5 možností) → Pokračovat → Souhrn (identita bude ověřena, e-mail, členství prodlouženo do data, zvolený způsob) → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, identita ověřena, členství prodlouženo, e-mail.
   - **Zamítnout** → Souhrn (identita nebude ověřena, e-mail, oranžová instruktáž: dobropis, uhradit částku, odebrat firmu z účtu) → (Schválit dle screenshotu) → Výsledek: oranžový banner „Je třeba vystavit dobropis, uhradit plnou částku a odebrat firmu z účtu“ + odkaz „Přejít na detail firmy“, hlášení „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto.
6. Z výsledku zamítnutí lze kliknout **Přejít na detail firmy** → detail firmy v Admin portálu (zde např. odebrat firmu z účtu / dobropis).
7. Po vyřízení tlačítko **Zavřít**.


**Pravidla**
- Tiket vzniká, když se identitu firmy nepodaří ověřit automaticky (název bankovního účtu, údaje v rejstříku).
- Schválení = identita ověřena + info e-mail + prodloužení členství (v souhrnu datum „do 12.10.2024“).
- Zamítnutí = identita neověřena + info e-mail + povinnosti: vystavit dobropis, uhradit částku, odebrat firmu z účtu (výsledek ukazuje banner s odkazem na detail firmy).
- Způsoby ověření: název bankovního účtu, doména (vlastník domény z e-mailu), vlastnictví účtu přes DPH, číslo účtu na webu firmy, datová schránka (potvrzovací kód).
- Nápověda: 5 kroků ověření, rozhodnutí schválit/zamítnout; při zamítnutí dobropis a vrácení peněz za služby.
- Po předání k řešení lze jen Schválit/Zamítnout (obecné pravidlo tiketů; na této stránce text explicitně neopakuje).


**Rozpory**
- Zamítací souhrn (obr. 7) má tlačítko **Schválit**, ačkoli jde o zamítnutí – nejednotné s Nahlášeným inzerátem/Odblokováním (tam „Zamítnout“), pravděpodobně copy chyba.
- Text detailu zmiňuje „IČ“, screenshot používá label „IČ“; popis tiketu se v obr. 1 a ostatních liší („schválit automaticky / schválit manuálně“ vs. „ověřit automaticky / ověřit manuálně“).
- Volba „Datovou schránkou (potvrzovací kod)“ – není popsáno, kde se zadává potvrzovací kód, kdo ho generuje a jak se validuje.
- Není popsán postup vystavení dobropisu a „odebrání firmy z účtu“ (jen odkaz na detail firmy).
- „Členství bude prodlouženo do 12.10.2024“ – není vysvětleno pravidlo výpočtu data prodloužení.
- Text: „Zároveň je potřeba vystavit dobropis, uhradit částku a odebrat firmu z účtu“ vs. banner „uhradit plnou částku“; formulace se mírně liší.
- Není vysvětleno, odkud se bere „Důvod neověření identity“ (text pokrývá „například podle názvu bankovního účtu nebo údajů v rejstříku“).


## Tikety – Převzetí již zaregistrované firmy (`admin/tikety-r16/tikety-prevzeti-jiz-zaregistrovane-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-prevzeti-jiz-zaregistrovane-firmy · důvěryhodnost: střední – text a 12 screenshotů sedí, ale Nápověda je na screenshotech nedokončená (useknutý text „postupuj …“ a prázdné „Rozhodnutí:“) a obecná stránka Tikety – Obecné uvádí, že tomuto typu „chybí dokončená Nápověda“. Screenshoty obsahují starší/duplicitní názvy tiketu („Převzetí již zaregistrované firmy“ vs. „Převzetí firmy“).

**Shrnutí**
Tiket Převzetí již zaregistrované firmy vzniká, když si uživatel při registraci nárokuje firmu, která už je v systému zaregistrovaná, a žádá o její převzetí a přidání k účtu. Admin ověří, zda je firma už ověřená (pak zamítne) nebo neověřená (pak prověří vlastnictví v detailu inzerenta) a převzetí povolí nebo zamítne s důvodem.


**Uživatelský průběh**
1. Uživatel při registraci nárokuje již zaregistrovanou firmu → vznikne tiket Převzetí již zaregistrované firmy (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí e-mail, telefon, Firma k převzetí, Ověření inzerenta (Ano / Název bankovního účtu).
3. Klikne **i** → Nápověda (nedokončená): pokud je firma ověřená → zamítnout s důvodem „Firma je řádně zaregistrována…“; pokud není ověřená → otevřít detail inzerenta a ověřit vlastnictví.
4. Klikne na **Firma k převzetí** (nebo na detail inzerenta dle Nápovědy) → ověření vlastnictví.
5. Klikne **Zpracovat** → Schválit / Zamítnout / Předat k řešení:
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
   - **Schválit** → Souhrn „Registrace firmy bude povolena, bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, firma převzata/přidána k účtu, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod nepovolení převzetí již zaregistrované firmy → Pokračovat → Souhrn „Registrace firmy nebude povolena, bude odeslán informační email“ + důvod → Zamítnout → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto.
6. Po vyřízení tlačítko **Zpět**.


**Pravidla**
- Pokud je firma ověřená → tiket zamítnout a napsat důvod: firmu už vlastní ověřený inzerent a není možné ji předat (Nápověda uvádí vzorový text).
- Pokud firma není ověřená → otevřít detail inzerenta a ověřit, zda žadatel firmu skutečně vlastní.
- Schválení = registrace firmy povolena + info e-mail + přidání firmy k účtu uživatele.
- Zamítnutí = registrace firmy nepovolena + info e-mail + vyplněný důvod.
- Pole „Ověření inzerenta“ v detailu nabývá hodnot „Ano / Název bankovního účtu“ (ukazuje, jak byla identita ověřena).


**Rozpory**
- **Nápověda je nedokončená** (useknutý bod 1, prázdné Rozhodnutí), což potvrzuje i stránka Tikety – Obecné („chybí dokončená Nápověda“); text stránky ji ale popisuje jako hotovou.
- Obr. 1 a obr. 9 odkazují na stejný soubor (duplicitní screenshot), obr. 9 je popsaný jako „Tiket Převzetí firmy – Přiřazený“.
- V souhrnu schválení (obr. 5) chybí číslo tiketu, které mají ostatní typy; liší se i popis tiketu („Převzetí firmy“ vs. „Převzetí již zaregistrované firmy“).
- Text Nápovědy na screenshotu říká „otevři detail inzerena“ (překlep) a „postupuj …“ bez pokračování – chybí postup, jak přesně ověřit vlastnictví.
- Hodnota „Ověření inzerenta“ je „Ano / Název bankovního účtu“ – není popsáno, co znamenají obě části (zda Ano = ověřeno a způsob = název účtu).
- Není popsáno, co se stane s původním vlastníkem firmy po schválení převzetí.
- Není popsáno, kde uživatel žádá o převzetí (registrační formulář na Business/Public).


## Tikety – Schválení fakturačních údajů (`admin/tikety-r16/tikety-schvaleni-fakturacnich-udaju`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-fakturacnich-udaju · důvěryhodnost: vysoká – 12 screenshotů pokrývá detail, nápovědu, Zpracovat, důvod, souhrny, výsledky i stavy; text odpovídá. Rozpory: zamítací souhrn má tlačítko „Schválit“, text detailu uvádí „původní a nové DIČ“ (screenshot přesně tak), v popisu detailu text zmiňuje e-mail/telefon.

**Shrnutí**
Tiket Schválení fakturačních údajů vzniká, když firma požádá o schválení upravených fakturačních údajů, nejčastěji změny DIČ. Admin ověří nové DIČ v ARES/DPH; pokud je zaneseno, tiket schválí, jinak zamítne s důvodem. Po vyřízení přijde inzerentovi informační e-mail.


**Uživatelský průběh**
1. Firma požádá o schválení upravených fakturačních údajů (typicky změna DIČ) → vznikne tiket (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí původní DIČ (červeně -) a nové DIČ (zeleně +).
3. Klikne na pomocné odkazy **Ares** / **DPH** → ověří existenci nového DIČ v rejstříku.
4. Klikne **i** → Nápověda (postup + 2 rozhodnutí) → Zpět.
5. Klikne **Zpracovat**:
   - **Schválit** → Souhrn „Úprava fakturačních údajů bude schválena a bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, údaje schváleny, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí úpravy fakturačních údajů (např. „Změněné DIČ jsme nenašli v oficiálních rejstřících“) → Pokračovat → Souhrn „…bude zamítnuta a bude odeslán informační email“ → potvrdit → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, e-mail.
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
6. Po vyřízení tlačítko **Zavřít**.


**Pravidla**
- Pokud je nové DIČ zaneseno v ARESU → tiket schválit.
- Pokud není DIČ zaneseno v ARESU → tiket zamítnout a do důvodu napsat např. „Změněné DIČ jsme nenašli v oficiálních rejstřících“.
- Při schválení/zamítnutí se odesílá informační e-mail.
- Upravené údaje zobrazují původní a novou hodnotu (DIČ).
- Po předání k řešení (obecné pravidlo) už jen Schválit/Zamítnout.


**Rozpory**
- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout (stejná nekonzistence jako u Ověření identity firmy).
- Text detailu říká „upravené údaje – původní a nové DIČ“, ale název tiketu je obecně „fakturačních údajů“ – není popsáno, zda lze měnit i jiná pole (adresa, název, IČO) a zda se zobrazují stejně (na screenshotu jen DIČ).
- Není popsáno, kde přesně firma úpravu žádá (pravděpodobně Business – fakturační údaje/inzerent, kde je tlačítko „»“).
- Není popsáno, co se stane se schválenými údaji (zda se přepíšou původní fakturační údaje firmy) – jen „bude schválena“.
- Chybí důvod zamítnutí v souhrnu zamítnutí (na rozdíl od Převzetí firmy, kde se důvod v souhrnu zobrazuje) – na screenshotu obr. 7 důvod není.


## Tikety – Schválení loga (`admin/tikety-r16/tikety-schvaleni-loga`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-loga · důvěryhodnost: střední – text je úplný a 12 screenshotů pokrývá celý průběh, ale screenshoty nesou několik nekonzistencí: hlavičky Nápovědy a stavových obrazovek říkají „Odblokování loga“ místo „Schválení loga“; zamítací souhrn má label „Důvod zamítnutí nového názvu inzertního profilu“ a tlačítko „Schválit“; starší obecný detail na stránce Obecné používá label „Zablokované“ místo „Námi smazané“.

**Shrnutí**
Tiket Schválení loga vzniká, když inzerent požádá o schválení nového loga. Admin posoudí, zda logo odpovídá pravidlům portálu; podle toho tiket schválí (nové logo bude nasazeno) nebo zamítne s důvodem (např. že mezi požadovaným logem a firmou není souvislost). V detailu se porovnávají dvě varianty loga: „Námi smazané“ (původní) a „Nové“.


**Uživatelský průběh**
1. Inzerent požádá o schválení nového loga → vznikne tiket Schválení loga (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → v sekci Logo vidí „Námi smazané“ (původní) a „Nové“ (žádané) logo.
3. Klikne **i** → Nápověda (prohlédni nové logo, rozhodnutí schválit/zamítnout s důvodem) → Zpět.
4. Klikne **Zpracovat**:
   - **Schválit** → Souhrn „Nové logo bude schváleno a bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, nové logo schváleno, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí nového loga (např. „Nenašli jsme žádnou souvislost mezi požadovaným logem a vaší firmou“) → Pokračovat → Souhrn „Nové logo bude zamítnuto a bude odeslán informační email“ + důvod → potvrdit → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, logo zamítnuto, e-mail.
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
5. Po vyřízení tlačítko **Zavřít**.


**Pravidla**
- Logo v pořádku (v rámci pravidel) → tiket schválit (nové logo bude schváleno).
- Logo není v pořádku → tiket zamítnout a napsat důvod zamítnutí (Např. „mezi požadovaným logem a firmou není žádná souvislost“).
- Při schválení/zamítnutí odeslán informační e-mail inzerentovi.
- V detailu jsou vždy dvě varianty loga k porovnání (původní námi smazané vs. nové).
- Po předání k řešení (obecné pravidlo) už jen Schválit/Zamítnout.


**Rozpory**
- **Hlavičky Nápovědy (obr. 2) a stavových obrazovek (obr. 11, 12) nesou „Odblokování loga“** místo „Schválení loga“ – pravděpodobně kopírování z tiketu Odblokování nabídky / starší verze; v rozporu s názvem tiketu i s titulkem detailu.
- **Zamítací souhrn (obr. 7)** má label „Důvod zamítnutí nového názvu inzertního profilu“ a tlačítko „Schválit“ – obojí chybně (copy-paste z tiketu Schválení názvu).
- Text stránky říká, že v sekci Logo jsou varianty „Námi smazané“ a „Nové“; starší obecný detail na stránce Tikety – Obecné (obr. 1 tam) má label „Zablokované“ – rozpor mezi stránkami.
- Podtitul „Jazyk komunikace: Němčina“ v modalu Důvod – není vysvětleno, co znamená (pravděpodobně jazyk, ve kterém se odešle e-mail inzerentovi) a jak se určuje.
- Není popsáno, co se stane s původním logem po schválení nového (zda se „Námi smazané“ jen archivuje).
- Není popsán rozdíl mezi „Zběžná kontrola loga“ a „Schválení loga“ (dvě různé typy v seznamu typů).
- U vyřízených stavů (obr. 11/12) je řádek „Převzal Lukáš Mára“ místo „Vyřídil“ – drobná nekonzistence labelu.
- Věrnost screenshotů: jde o mockupy (KFC logo na Amrest účtu).


## Tikety – Schválení názvu inzertního profilu (`admin/tikety-r16/tikety-schvaleni-nazvu-inzertniho-profilu`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-nazvu-inzertniho-profilu · důvěryhodnost: vysoká – 12 screenshotů (obr. 1 a 9 jsou stejný soubor) pokrývá detail, nápovědu, Zpracovat, důvod, souhrny, výsledky i stavy; text odpovídá. Rozpory: zamítací souhrn má tlačítko „Schválit“, v detailu jsou duplicitní odkazy „www.amrest.cz/KFC“ a duplicitní poznámka, řádek „Název profilu“ je v detailu použit pro dvojici původní/nový název.

**Shrnutí**
Tiket Schválení názvu inzertního profilu vzniká, když inzerent požádá o schválení nového názvu inzertního profilu. Admin projde odkazy, poznámky a ověří, zda mezi firmou a požadovaným názvem existuje souvislost (komerční/propagační užití, franchisa, značka, e-shop, obchod/provozovna); podle toho tiket schválí nebo zamítne s důvodem.


**Uživatelský průběh**
1. Inzerent požádá o schválení nového názvu inzertního profilu → vznikne tiket (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí původní název (mínus) a nový název (plus), odkazy na ověření, poznámku inzerenta, odkaz firmy.cz.
3. Projde odkazy na ověření a poznámku, případně firmy.cz → hledá souvislost mezi firmou a názvem.
4. Klikne **i** → Nápověda (5 možností ověření, 2 rozhodnutí) → Zpět.
5. Klikne **Zpracovat**:
   - **Schválit** → Souhrn „Nový název bude schválen a bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, nový název schválen, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí nového názvu inzertního profilu (např. „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“) → Pokračovat → Souhrn „Nový název bude zamítnut a bude odeslán informační email“ + důvod → potvrdit → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, e-mail.
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
6. Po vyřízení tlačítko **Zavřít**.


**Pravidla**
- Schválení možné, pokud existuje souvislost mezi firmou a názvem profilu: firma používá název komerčně/propagačně; drží právo jako franchisant; má značku s tímto názvem; má e-shop s tímto názvem; má obchod/provozovnu služeb s tímto názvem.
- Pokud souvislost neexistuje → tiket zamítnout s důvodem (např. „mezi požadovaným názvem a firmou není žádná souvislost“).
- Při schválení/zamítnutí odeslán informační e-mail inzerentovi.
- V detailu se porovnává původní a nový název.
- Po předání k řešení (obecné pravidlo) už jen Schválit/Zamítnout.


**Rozpory**
- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout – stejná nekonzistence jako u Ověření identity firmy, Fakturačních údajů a Schválení loga.
- Screenshot detailu (obr. 1) obsahuje duplicitní odkazy na ověření i duplicitní poznámku inzerenta – pravděpodobně mockup; není popsáno, kolik odkazů/poznámek může inzerent zadat.
- Podtitul „Jazyk komunikace: Němčina“ není vysvětlen (pravděpodobně jazyk e-mailu inzerentovi).
- Není popsán rozdíl mezi „Zběžná kontrola názvu profilu“ a „Schválení názvu inzertního profilu“.
- Není popsáno, kde inzerent nový název zadává (která obrazovka Business), ani zda se nový název po schválení propíše do nabídek.
- Obr. 9 je duplicitní soubor s obr. 1.


## Tikety – Zběžná kontrola loga (`admin/tikety-r16/tikety-zbezna-kontrola-loga`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-loga · důvěryhodnost: střední – text a všech 12 mockupů jsou vzájemně konzistentní v tokách i labelech; jde ale o statické modaly bez okolní stránky (není vidět, odkud se modal otevírá) a v nápovědě je copy „důvod zablokování“, přestože stránka sama říká, že nejde o blokaci. Chybí validace prázdného důvodu smazání.

**Shrnutí**
Tiket typu „Zběžná kontrola loga“ vzniká, když inzerent přidá nebo změní logo inzertního profilu. Nejde o blokaci účtu, ale o zpětnou kontrolu, zda logo odpovídá pravidlům portálu. Administrátor (řešitel) v modálním detailu prohlédne náhled loga, přečte nápovědu a tiket buď schválí, nebo zamítne se zdůvodněním (logo se smaže a inzerentovi odejde informační e-mail), případně jej předá k pozdějšímu řešení.


**Uživatelský průběh**
1. Systém vytvoří tiket „Zběžná kontrola loga“ → tiket je přiřazen řešiteli (stav „Přiřazený“, vidět „Převzal“) → admin otevře detail tiketu (obr. 1/9).
2. Admin klikne na „i“ → Nápověda s pravidly (Řešení + Rozhodnutí) → „Zpět“ zpět na detail (obr. 2).
3. Admin klikne „Zpracovat“ → nabídka tří možností: Schválit / Zamítnout / Předat k řešení (obr. 3).
4. **Větev Schválit:** → Souhrn „Opravdu si přejete schválit tento tiket ?“ + „Logo je v pořádku“ → klik „Schválit“ → Hotovo „Tento tiket byl úspěšně schválen“ → „Ok“ → detail ve stavu Vyřízený – schváleno (chipy Schváleno + Vyřízeno, datum Vyřízeno, jen „Zavřít“) (obr. 5 → 6 → 11). „Zpět“ na souhrnu vrací o krok zpět.
5. **Větev Zamítnout:** → krok „Důvod“ s textarea „Důvod smazání loga“ → „Pokračovat“ → Souhrn „Opravdu si přejete zamítnout tento tiket ?“ + hláška „Logo bude smazáno a inzerentovi bude odeslán informační email“ + zobrazený důvod → klik „Zamítnout“ → Hotovo „Tento tiket byl úspěšně zamítnut“ → „Ok“ → detail ve stavu Vyřízený – zamítnuto (chipy Zamítnuto + Vyřízeno, podtitul „Logo bylo smazáno“ + důvod) (obr. 4 → 7 → 8 → 12). „Zpět“ na důvodu vrací na výběr akce, „Zpět“ na souhrnu na důvod.
6. **Větev Předat k řešení:** → tiket přejde do stavu „V řešení“ (chip V řešení), detail zůstává se tlačítky „i“ + „Zpracovat“ (obr. 10); později lze znovu otevřít „Zpracovat“ a dokončit schválení/zamítnutí.
7. Po vyřízení detail zobrazuje jen „Zavřít“ (obr. 11, 12); náhled loga zůstává.


**Pravidla**
- Tiket vzniká při přidání nebo změně loga inzerentem; jde o zpětnou kontrolu, ne blokaci.
- Schválení = logo je v pořádku (logo zůstává); zamítnutí = logo bude smazáno + inzerent dostane informační e-mail; předání k řešení = vyřešit později (stav „V řešení“).
- Stavový automat: Přiřazený → V řešení (nebo rovnou vyřízení akcí) → Vyřízený – schváleno / Vyřízený – zamítnuto. Vyřízené tiktety jsou readonly (jen Zavřít).
- Při zamítnutí se vyplňuje „Důvod smazání loga“ (příklad: logo obsahuje erotický symbol). Povinnost pole není v textu výslovně potvrzena ani demonstrovaná validační hláškou.
- Datum/čas formát `DD.MM.YYYY - HH:MM`; číslo tiketu `#0000006`.
- Řešitel je vidět v detailu („Převzal“).


**Rozpory**
- **„Důvod zablokování“ vs smazání loga:** Nápověda na obr. 2 i text říkají „napiš důvod zablokování“, ale stránka sama deklaruje „Nejde o blokaci“ a mluví o smazání loga (pole „Důvod smazání loga“). Pravděpodobně starší copy.
- **Povinnost důvodu smazání:** text říká „Při zamítnutí se vyplňuje Důvod smazání loga“, ale není doložená validace prázdného pole ani chybová hláška.
- **Odkud se modal otevírá:** všechny screenshoty jsou jen modaly bez okolní stránky; není vidět řádek ve výpisu tiketů ani tlačítko na otevření (patrně z „Tikety – Výpis tiketů“).
- **Předat k řešení:** není doloženo, zda akce vyžaduje potvrzení ani zda mění řešitele; screenshot V řešení ukazuje stejného řešitele.
- **Náhled loga u zamítnutého tiketu:** na obr. 12 je logo stále zobrazené, i když text říká „Logo bylo smazáno“; není jasné, zda jde jen o historický náhled.
- **Bez okolního admin layoutu** (sidebar/header) není zřejmé, zda jde o modal nad výpisem tiketů nebo samostatnou stránku; X v pravém horním rohu.


## Tikety – Zběžná kontrola názvu profilu (`admin/tikety-r16/tikety-zbezna-kontrola-nazvu-profilu`)

- URL: https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-nazvu-profilu · důvěryhodnost: střední – 12 mockupů pokrývá celý tok, ale obsahují několik prokazatelných copy chyb zkopírovaných z tiketu „Zběžná kontrola loga“ (potvrzovací tlačítko „Schválit“ u zamítnutí, podtitulek „Logo je v pořádku“, „Nové logo obsahuje erotický symbol“). Text tyto chyby neopravuje, jen je částečně obchází.

**Shrnutí**
Tiket typu „Zběžná kontrola názvu profilu“ vzniká, když inzerent přidá nebo změní název inzertního profilu. Jde o zpětnou kontrolu, zda nový název odpovídá pravidlům portálu. Administrátor projde odkazy na ověření názvu, poznámku inzerenta a pomocné odkazy (firmy.cz), posoudí souvislost mezi firmou a názvem a tiket schválí, zamítne (nový název se smaže, inzerentovi odejde informační e-mail), nebo předá k řešení.


**Uživatelský průběh**
1. Inzerent přidá/změní název inzertního profilu → vznikne tiket, přiřazen řešiteli (stav „Přiřazený“) → admin otevře detail (obr. 1/9).
2. Admin klikne „i“ → Nápověda s postupem a 5 možnostmi ověření → „Zpět“ (obr. 2).
3. Admin může otevřít odkazy na ověření názvu (www.amrest.cz/KFC) nebo pomocný odkaz firmy.cz (externí/otevření mimo modal – není na screenshotech).
4. Admin klikne „Zpracovat“ → volba Schválit / Zamítnout / Předat k řešení (obr. 3).
5. **Schválit:** → Souhrn „Opravdu si přejete schválit tento tiket ?“ + „Nový název je v pořádku“ → „Schválit“ → Hotovo „Tento tiket byl úspěšně schválen“ → „Ok“ → detail Vyřízený – schváleno (Schváleno + Vyřízeno, datum, jen Zavřít) (obr. 5 → 6 → 11).
6. **Zamítnout:** → Důvod (textarea „Důvod smazání nového názvu inzertního profilu“, podtitulek „Jazyk komunikace: Němčina“) → „Pokračovat“ → Souhrn zamítnutí (varování „Nový název bude smazán a bude odeslán informační email“ + zobrazený důvod) → „Schválit“ [sic!] → Hotovo „Tento tiket byl úspěšně zamítnut“ → „Ok“ → detail Vyřízený – zamítnuto (Zamítnuto + Vyřízeno, podtitul „Název byl smazán“ + text důvodu) (obr. 4 → 7 → 8 → 12).
7. **Předat k řešení:** → stav „V řešení“ (fialový chip), detail se i + Zpracovat (obr. 10) → později lze znovu „Zpracovat“.
8. „Zpět“ na Nápovědě vrací na detail; „Zpět“ na Důvodu vrací na výběr akce; „Zpět“ na Souhrnu vrací o krok zpět.


**Pravidla**
- Tiket vzniká při přidání/změně názvu inzertního profilu; jde o zpětnou kontrolu.
- Kritéria ověření: firma používá název komerčně/propagačně, drží právo jako franchisant, má značku, má e-shop, má obchod/provozovnu služeb s tímto názvem. Pokud existuje souvislost → lze schválit; pokud ne → zamítnout.
- Schválení = nový název je v pořádku; zamítnutí = nový název bude smazán + informační e-mail inzerentovi.
- Stavový automat: Přiřazený → V řešení → Vyřízený – schváleno / Vyřízený – zamítnuto; vyřízený detail jen Zavřít.
- „Jazyk komunikace: Němčina“ u důvodu naznačuje, že důvod se překládá/volí podle jazykové mutace inzerenta (pravidlo není na stránce vysvětleno).
- Formát dat `DD.MM.YYYY - HH:MM`, číslo tiketu `#0000006`.


**Rozpory**
- **Titulek modalu vs název stránky:** modal je „Zběžná kontrola názvu inzertního profilu“; stránka/kniha používá „Zběžná kontrola názvu profilu“. V detailu je label „Tiket“ (u loga „Číslo události“).
- **Tlačítko u zamítnutí (obr. 7):** „Schválit“ místo „Zamítnout“ – zjevná chyba mockupu.
- **Podtitulek u schváleného detailu (obr. 11):** „Logo je v pořádku“ místo „Nový název je v pořádku“.
- **Podtitulek důvodu u zamítnutého detailu (obr. 12):** „Nové logo obsahuje erotický symbol“ – zkopírováno z tiketu loga; správně by měl odpovídat zadanému důvodu („Nenašli jsme žádnou souvislost…“).
- **„Jazyk komunikace: Němčina“:** není vysvětleno, odkud se bere, zda je selectovatelný, ani zda se mění podle uživatele; v příkladu je němčina u české firmy.
- **Chybí validace prázdného důvodu** a chybí chybové stavy.
- **Náhled původního/nového názvu:** text říká „Dále obsahuje nový název profilu (původní a nový)“, screenshot ukazuje jen dva řádky s minus/plus ikonami bez vysvětlujících labelů (který je původní a který nový).
- **Odkud se modal otevírá** (výpis tiketů) není na screenshotu vidět.


## Inzerenti – Výpis (`admin/inzerenti-vap/inzerenti-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-vypis · důvěryhodnost: vysoká – text přesně odpovídá jedinému screenshotu celé admin stránky (layout, počty, štítky, stránkování). Drobná nejasnost jen v tom, že text popisuje otevírání modalu Hledání, což screenshot sám nezachycuje (doloženo na stránce Inzerenti – Hledání).

**Shrnutí**
Hlavní výpis všech inzerentů v administraci, otevíraný z levého menu položkou „Inzerenti“. Slouží jako rozcestník: hledání inzerentů, přístup do seznamů smazaných a blokovaných inzerentů, hromadné akce nad celým portálem, otevření detailu inzerenta a stránkování seznamu.


**Uživatelský průběh**
1. Admin klikne v levém menu na „Inzerenti“ → otevře se „Inzerenti – Výpis“ (tento seznam) (obr. 1).
2. Admin klikne do pole „Firma, profil, ičo“ (nebo na lupu) → otevře se modální okno „Hledání“ (viz stránka Inzerenti – Hledání, obr. zde není) → zadá dotaz → průběžné výsledky → klik na výsledek → detail inzerenta.
3. Admin klikne na „Hromadné akce“ → otevře se menu „Možnosti“ s akcemi „Prodloužit služby“ a „Přidat ActiBony“ (modal na stránce Inzerenti – Hromadné akce).
4. Admin klikne na pruh „Smazaní inzerenti“ (25) → seznam smazaných inzerentů.
5. Admin klikne na pruh „Blokovaní inzerenti“ (13) → seznam blokovaných inzerentů.
6. Admin klikne na kartu inzerenta → detail inzerenta (stav závisí na účtu).
7. Admin klikne na šipku „→“ / „←“ → stránkování seznamu (1/3; na první stránce je „←“ neaktivní).


**Pravidla**
- Zablokovaní a smazaní inzerenti se v běžném výpisu **nezobrazují**; mají vlastní seznamy (přístupy přes pruhy).
- Stavy ve výpisu: Ověřeno (účet ověřený), Neověřeno (identita zatím neověřená), Nedokončená registrace (registrace nedokončena; místo IČO „Nevyplněno“), Nepodařilo se ověřit (automatické ověření selhalo).
- Počty v pruzích jsou dynamické (25 smazaných, 13 blokovaných, celkem 10 000 inzerentů v mockupu).
- Stránkování po 3 stránkách (1/3) – velikost stránky není uvedena.


**Rozpory**
- Placeholder v poli je „Firma, profil, ičo“ (malé ičo) vs text „Firma, profil, IČO“ – kosmetické.
- Text tvrdí, že kliknutím do pole se otevře modální okno Hledání; na tomto screenshotu žádný modal není (doloženo na stránce Hledání).
- Není jasné, co znamená datum v kartě (registrace? poslední změna?) – v mockupu všude 16.12.2023.
- Není určeno řazení karet ani velikost stránky (jen 1/3).
- „Allianz pojišťovna, a.s.“ má v mockupu stejné IČO jako Robex/Comgate (mockup data).


## Inzerenti – Hledání (`admin/inzerenti-vap/inzerenti-hledani`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hledani · důvěryhodnost: střední – jediný screenshot jasně ukazuje modal s výsledky, ale stránka sama přiznává, že chybí stav „žádné výsledky“; není doloženo načítání při psaní (screenshot je statický stav s hotovým dotazem „Amres“), ani otevření detailu kliknutím.

**Shrnutí**
Modální okno hledání inzerentů, které se otevírá z výpisu inzerentů kliknutím do pole „Firma, profil, IČO“ nebo na ikonu hledání. Umožňuje rychle najít konkrétního inzerenta podle názvu firmy, IČO nebo e-mailu a přejít z výsledku na jeho detail; výsledky zobrazují i stav účtu včetně blokace.


**Uživatelský průběh**
1. Admin na výpisu inzerentů klikne do pole „Firma, profil, IČO“ nebo na ikonu hledání → otevře se modální okno „Hledání“ (obr. 1).
2. Admin zadá dotaz (v mockupu „Amres“) → výsledky se načítají průběžně při psaní → seznam se aktualizuje (řádky s názvem, IČO/DIČ nebo nadřazenou firmou, chipem stavu, datem; u blokovaného inzerenta oranžový pruh s datem blokování a odkazem „Důvody blokace naleznete zde“).
3. Admin klikne na výsledek → otevře se detail inzerenta (stránka uvádí, screenshot neukazuje).
4. Admin klikne na odkaz „naleznete zde“ v oranžovém pruhu → otevře se dialog „Důvod blokace“ (viz stránka Inzerenti – Blokovaní inzerenti; na této stránce není screenshot).
5. Admin klikne na X v pravém horním rohu modalu → modal se zavře, zůstává výpis inzerentů se stránkováním.
- **Chybí/neuvedeno:** stav bez výsledků (text to výslovně označuje jako chybějící podklad), chování při prázdném dotazu, chování při načítání.


**Pravidla**
- Hledá se podle názvu firmy, IČO a e-mailu.
- Výsledky se načítají průběžně při psaní (live search).
- Kliknutím na výsledek se otevře detail inzerenta.
- Okno se zavírá křížkem v pravém horním rohu; seznam výsledků pokračuje pod oknem (modal je vrstva nad výpisem) a stránkování zůstává viditelné.
- U blokovaného inzerenta se v výsledku zobrazí oranžový pruh s datem zablokování a odkazem „Důvody blokace naleznete zde“.
- Stav „žádné výsledky“ není definovaný (otevřená otázka).


**Rozpory**
- **Chybí stav „žádné výsledky“** – explicitně přiznáno v textu („V podkladech chybí stav žádné výsledky; doplnit text a obrazovku“).
- **Výsledek KFC:** v seznamu je jako samostatný řádek „KFC“ s podtitulem „Amrest a.s.“ a bez IČO – není vysvětleno, že jde o inzertní profil firmy; text na to neupozorňuje.
- **Amrestarium a.s. je Ověřeno, ale zároveň blokováno** – chip stavu „Ověřeno“ zůstává i u blokovaného inzerenta (stejně jako v seznamu Blokovaní inzerenti); stav „Blokovaný“ se ve výsledku hledání neprojeví chipem, jen oranžovým pruhem. Možný rozpor v modelu stavu (ověření vs blokace jsou oddělené atributy).
- Text uvádí „kliknutím na výsledek se otevře detail“ a „okno se zavírá křížkem“ – bez screenshotu těchto kroků.
- Není popsáno, zda hledání filtruje i smazané/blokované inzerenty (blokovaný výsledek se zobrazuje; smazaný ne).


## Inzerenti – Smazaní inzerenti (`admin/inzerenti-vap/inzerenti-smazani-inzerenti`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-smazani-inzerenti · důvěryhodnost: střední – seznam i dialog jsou doložené dvěma screenshoty, ale dialog „Důvod smazání“ obsahuje zjevně špatný text (text odpovědního formuláře pro uchazeče, ne důvod smazání účtu) – to přiznává i dossier. Dále chybí důkaz ručního definitivního odstranění administrátorem.

**Shrnutí**
Seznam inzerentů označených ke smazání (řádné „koš“), otevíraný z výpisu kliknutím na růžovo-červený pruh „Smazaní inzerenti“. Inzerent zůstává v seznamu omezenou dobu (v mockupu 8 a 10 dní), poté se maže definitivně; odstranit ho lze ručně administrátorem nebo automaticky po uplynutí lhůty. Karta rozlišuje, zda účet smazal sám uživatel, nebo administrátor; u administrátorského smazání lze otevřít dialog s důvody.


**Uživatelský průběh**
1. Admin na výpisu inzerentů klikne na pruh „Smazaní inzerenti“ → otevře se „Inzerenti – Smazaní inzerenti“ (seznam, breadcrumb „Firmy · Smazaní inzerenti“) (obr. 1).
2. Admin může filtrovat pomocí pole „Hledání“ (placeholder „Firma, profil, ičo“) – chování (live/modal) není na této stránce popsáno; screenshot ukazuje jen statický panel.
3. U karty smazané adminem admin klikne na odkaz „naleznete zde“ v červeném pruhu → otevře se dialog „Důvod smazání“ s textem a tlačítkem „Zavřít“ (obr. 2).
4. Admin klikne „Zavřít“ (nebo X) → dialog se zavře, zpět na seznam.
5. Automaticky / ručně administrátorem po uplynutí lhůty (8/10 dní) → inzerent se smaže definitivně (vizuál potvrzení ani akce „smazat natrvalo“ není doložen).
6. U karty smazané samotným inzerentem pruh neobsahuje odkaz na důvody → dialog nelze otevřít.


**Pravidla**
- Smazaný inzerent zůstává v seznamu po omezenou dobu (v mockupu 8 a 10 dní), poté se maže definitivně.
- Odstranění lze provést ručně administrátorem nebo automaticky po uplynutí lhůty.
- Dialog s důvodem se otevírá z odkazu v červeném pruhu (jen varianta „smazán adminem“).
- Rozlišení původce: „Inzerent byl smazán“ (sám uživatel) vs „Inzerent byl smazán adminem“ (administrátor; má odkaz na důvody).
- Smazaní inzerenti se nezobrazují v běžném výpisu (viz Inzerenti – Výpis).


**Rozpory**
- **Obsah dialogu Důvod smazání je chybný** (text odpovědního formuláře místo důvodu smazání účtu) – přiznáno v textu stránky; stejný text je i v dialogu „Důvod blokace“ na stránce Blokovaní inzerenti.
- **Breadcrumb „Firmy · Smazaní inzerenti“** vs levé menu „Inzerenti“ a název stránky „Inzerenti – Smazaní inzerenti“ – terminologický nesoulad (Firmy vs Inzerenti).
- **Terminologie:** titulek stránky/pruhu „Smazaní inzerenti“, v kódu/UI text „Inzerent byl smazán adminem“, počet „3 firmy“ – míchání firma/inzerent.
- **Chybí obraz ručního odstranění administrátorem** i potvrzení „definitivně smazáno“; není jasné, jak dlouhá je lhůta (jen mockup hodnoty 8 a 10 dní) ani jak se počítá.
- **„Ověřeno“ chip u smazaného inzerenta** – stav ověření zůstává zobrazený; není vysvětleno, zda je to historický stav, nebo jen mockup.
- **Chování pole Hledání** na této stránce (live filtr vs modal) není popsáno; chybí prázdný stav (0 firem), stránkování.
- Odkaz na důvody je pouze textový odkaz „naleznete zde“; chybí, zda je klikatelný na celou kartu.


## Inzerenti – Blokovaní inzerenti (`admin/inzerenti-vap/inzerenti-blokovani-inzerenti`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-blokovani-inzerenti · důvěryhodnost: střední – seznam i dialog jsou doložené screenshoty a text s nimi sedí, ale obsah dialogu „Důvod blokace“ je zjevně chybný placeholder (text odpovědního formuláře uchazeče), což přiznává i dossier. Chybí obraz samotného odblokování.

**Shrnutí**
Seznam zablokovaných inzerentů, otevíraný z výpisu kliknutím na oranžový pruh „Blokovaní inzerenti“. Blokovaný inzerent se nezobrazuje v běžném výpisu, jen zde, s oranžovým pruhem obsahujícím datum zablokování a odkaz na důvody blokace. K odblokování slouží akce „Odblokovat inzerenta“ v menu Možnosti v detailu inzerenta.


**Uživatelský průběh**
1. Admin na výpisu inzerentů klikne na oranžový pruh „Blokovaní inzerenti“ → otevře se seznam blokovaných (breadcrumb „Firmy · Blokovaní inzerenti“) (obr. 1).
2. Admin může použít pole Hledání (placeholder „Firma, profil, ičo“) – chování filtru není na této stránce popsáno.
3. U karty admin klikne na odkaz „naleznete zde“ v oranžovém pruhu → otevře se dialog „Důvod blokace“ s textem a tlačítkem „Zavřít“ (obr. 2).
4. Admin klikne „Zavřít“ (nebo X) → zpět na seznam.
5. Odblokování: admin otevře detail inzerenta (stav Zablokovaný) → tlačítko „Možnosti“ → akce „Odblokovat inzerenta“ (viz Možnosti inzerenta, obr. 4) → inzerent přestane být blokovaný (výsledný stav není na této stránce doložen).


**Pravidla**
- Blokovaný inzerent se nezobrazuje v běžném výpisu, ale v tomto seznamu.
- Dialog s důvodem se otevírá z odkazu v oranžovém pruhu.
- Pro odblokování se používá akce „Odblokovat inzerenta“ v menu Možnosti v detailu (v detailu je u stavu Zablokovaný i inline tlačítko „Odblokovat“ – viz Detail inzerenta – Stavy).
- Stav ověření (chip Ověřeno) je na kartě zobrazen i u blokovaného inzerenta – blokace je oddělený atribut od ověření.


**Rozpory**
- **Obsah dialogu Důvod blokace je chybný** (identický s dialogem Důvod smazání – text odpovědního formuláře uchazeče).
- **Breadcrumb „Firmy · Blokovaní inzerenti“** vs levé menu „Inzerenti“ a název „Inzerenti – Blokovaní inzerenti“ – terminologie firma/inzerent.
- **Chip „Ověřeno“ u blokovaných** – není vysvětleno, zda je to historický stav ověření; v detailu stavu Zablokovaný je ale stav účtu „Blokovaný“.
- **Chybí obraz odblokování** (klik na „Odblokovat inzerenta“ v menu Možnosti / tlačítko „Odblokovat“ v detailu) – není doložen výsledek ani potvrzení.
- **Terminologie akce:** text „Odblokovat inzerenta“ vs tlačítko v detailu „Odblokovat“ (aplikace to sama přiznává v poznámkách stránky Možnosti inzerenta).
- Chybí prázdný stav, stránkování, popis chování pole Hledání.


## Inzerenti – Hromadné akce (`admin/inzerenti-vap/inzerenti-hromadne-akce`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hromadne-akce · důvěryhodnost: střední – menu je doložené screenshotem a text popisuje obě akce a jejich společné chování; samotné formuláře/potvrzení/výsledky jsou až na samostatných podstránkách (Prodloužit služby, Přidat ActiBony).

**Shrnutí**
Tlačítko „Hromadné akce“ na výpisu inzerentů otevírá menu „Možnosti“ s akcemi, které se provedou pro všechny inzerenty na portále (ne pro jednoho inzerenta): „Prodloužit služby“ (hromadné prodloužení členství a inzerce nabídek) a „Přidat ActiBony“ (hromadné přidání ActiBonů inzerentům z vybrané země). Obě akce mají formulář, potvrzení a výsledkovou obrazovku a odesílají informační e-mail všem zúčastněným inzerentům.


**Uživatelský průběh**
1. Admin na výpisu inzerentů klikne na tlačítko „Hromadné akce“ → otevře se menu „Možnosti“ s položkami „Prodloužit služby“ a „Přidat ActiBony“ (obr. 1).
2. Admin klikne na „Prodloužit služby“ → přejde na obrazovku Inzerenti – Prodloužit služby (formulář → potvrzení → hotovo; volba výpadek vs vlastní prodloužení).
3. Admin klikne na „Přidat ActiBony“ → přejde na obrazovku Inzerenti – Přidat ActiBony (výběr země → formulář → potvrzení → hotovo).
4. Admin zavře menu X → zpět na výpis inzerentů.
- Obě akce po potvrzení odešlou informační e-mail všem zúčastněným inzerentům.


**Pravidla**
- Obě akce mají formulář, potvrzení a výsledkovou obrazovku.
- U obou se odesílá informační e-mail všem zúčastněným inzerentům.
- Akce se vztahují na celý portál, ne na jednoho inzerenta (hromadný dopad).
- Konkrétní pravidla (3 dny u výpadku, povinný důvod, měna podle země) jsou na podstránkách Prodloužit služby a Přidat ActiBony.


**Rozpory**
- **Kolize názvů „Možnosti“:** měsíční menu hromadných akcí na výpisu má stejný titulek „Možnosti“ jako per-inzerent menu v detailu (stránka Možnosti inzerenta) – snadno zaměnitelné.
- **Chybí tlačítko Zpět** v patičce modalu (na rozdíl od jiných modalů).
- **Odkud přesně se modal otevírá:** text říká tlačítko Hromadné akce na výpisu; screenshot je jen modal bez pozadí.
- **Potvrzení akcí** („provedou se pro všechny inzerenty“) – není na screenshotu vidět žádné varování před spuštěním hromadné akce nad celým portálem; to řeší až potvrzovací krok na podstránkách.
- Není popsáno, zda jsou akce dostupné jen pro roli admin nebo i pro jiné role.


## Inzerenti – Prodloužit služby (`admin/inzerenti-vap/inzerenti-prodlouzit-sluzby`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-prodlouzit-sluzby · důvěryhodnost: vysoká – 7 mockupů pokrývá obě větve (výpadek i vlastní prodloužení), potvrzení, výsledek i chybový stav formuláře; text s nimi sedí. Drobná neúplnost: chybí validace prázdných „Výpadek od/do“ a vysvětlení výpočtu Celkem kromě příkladu.

**Shrnutí**
Hromadné prodloužení členství a inzerce nabídek všem inzerentům. Otevírá se z menu Hromadné akce (modal Možnosti) položkou „Prodloužit služby“. Administrátor volí mezi prodloužením na základě výpadku (přičte 3 dny k oběma službám) nebo vlastním prodloužením (zadá počet dní pro členství/inzerci + povinný důvod). Následuje potvrzení s rekapitulací a informací o odeslání e-mailu, poté výsledková obrazovka.


**Uživatelský průběh**
1. Admin v menu Hromadné akce klikne „Prodloužit služby“ → otevře se formulář „Prodloužit služby“ (výchozí stav: přepínač výpadku zapnutý, obr. 1).
2. **Větev výpadek (přepínač ON):** admin vyplní „Výpadek od *“ a „Výpadek do *“ a počty dní Členství / Inzerci nabídek → boxy „Celkem“ dopočítají hodnotu + 3 dny (read-only) → „Pokračovat“ → potvrzení „Opravdu si přejete všem inzerentům na základě výpadku prodloužit služby ?“ s rekapitulací Členství o 14 dní / Inzerce nabídek o 3 dny + „Bude odeslán informační email“ → „Prodloužit“ → hotovo „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“ + rekapitulace → „Ok“ (obr. 1 → 3 → 5). „Zpět“ na potvrzení vrací k formuláři.
3. **Větev vlastní (přepínač OFF):** admin vypne přepínač → zmizí pole výpadku i info pruh, objeví se pole „Důvod *“ → zadá Členství / Inzerci nabídek (alespoň jedno > 0) a Důvod → „Pokračovat“ → potvrzení „Opravdu si přejete všem inzerentům prodloužit služby ?“ s rekapitulací + „Důvod prodloužení služeb:“ → „Prodloužit“ → hotovo „Všem inzerentům bylo úspěšně prodloužené členství“ + rekapitulace → „Ok“ (obr. 2 → 4 → 6).
4. **Chybová větev:** při vlastním prodloužení s Členství 0, Inzerci nabídek 0 (a prázdným důvodem) klik „Pokračovat“ → zobrazí se červená hláška „Chybně vyplněný formulář / Členství a inzerce nesmí být zároveň nula“ (lze zavřít X) → admin opraví hodnoty → pokračuje (obr. 7).
5. Klik „Zpět“ ve formuláři → návrat do menu Hromadné akce / na výpis; klik X → zavření modalu.
6. Po potvrzení systém odešle informační e-mail všem inzerentům a prodlouží služby (vedlejší efekt, v UI jen textové upozornění).


**Pravidla**
- Při prodloužení na základě výpadku se k oběma službám přičtou **3 dny**; pole „Celkem“ jsou pouze pro čtení (11 → 14, 0 → 3).
- Při vlastním prodloužení je **povinný důvod** a **alespoň jedna z hodnot musí být větší než nula**; jinak chyba „Chybně vyplněný formulář / Členství a inzerce nesmí být zároveň nula“.
- Po potvrzení se odesílá informační e-mail všem inzerentům.
- Akce je hromadná nad celým portálem.
- Výsledková obrazovka zobrazuje jen služby, které byly prodlouženy (př. vlastní s Inzerci 0 → jen Členství).
- Formát data/času není na obrazovkách použit; čísla dní jsou celá.


**Rozpory**
- **Validace u větve výpadek:** hvězdičky u Výpadek od/do a Členství/Inzerci naznačují povinnost, ale chybí screenshot validace prázdných dat výpadku; u výpadkové větve se důvod nevyplňuje.
- **Co dělá pole Členství/Inzerci při výpadku:** v obr. 1 je editovatelné (11) a Celkem = 11 + 3; text říká jen, že se přičtou 3 dny. Není jasné, zda jde o základní dny, které admin může měnit, nebo jen dopočet.
- **Výsledkový text:** „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“ (gramatika mockupu).
- **Popis hotovo – vlastní** v textu říká jen „bylo prodlouženo členství“ (bez inzerce) – odpovídá screenshotu, protože inzerce byla 0; není doloženo, jak vypadá hotovo při vlastním prodloužení s oběma službami > 0.
- **Důvod u výpadku:** text říká, že důvod je povinný jen při vlastním prodloužení; u výpadku se neukládá (není potvrzeno, zda se automaticky negeneruje nějaký důvod).
- **Jak se pozná „výpadek“:** admin zadává ručně datum od–do; není popsáno, zda se podle něj něco validuje (např. překryv, budoucnost) ani jaká je délka výpadku vs fixní 3 dny.
- **Po dokončení:** není doloženo, zda se modal zavře na výpis, nebo zda se stav propíše do karet inzerentů.
- **Terminologie:** „Inzerci nabídek“ (4. pád v labelu) vs „Inzerce nabídek“ v textu.


## Inzerenti – Přidat ActiBony (`admin/inzerenti-vap/inzerenti-pridat-actibony`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-pridat-actibony · důvěryhodnost: střední – 4 mockupy pokrývají tok (výběr země → formulář → potvrzení → hotovo) a text je popisuje, ale mockupy obsahují dvě zjevné chyby: formulář ukazuje 0 AB, potvrzení pracuje s 5 000 AB; výsledková obrazovka omylem zobrazuje „Členství o 183 dní“ z akce Prodloužit služby. Chybí chybový/validační stav.

**Shrnutí**
Hromadné přidání ActiBonů inzerentům z vybrané země, otevírané z menu Hromadné akce (modal Možnosti) položkou „Přidat ActiBony“. Administrátor nejprve vybere zemi (Česká republika – CZK, Slovensko – EUR), poté zadá počet ActiBonů (AB) a povinný důvod, potvrdí souhrn s upozorněním na informační e-mail a dostane výsledkovou obrazovku. Země určuje měnu, ve které se ActiBony připisují.


**Uživatelský průběh**
1. Admin v menu Hromadné akce klikne „Přidat ActiBony“ → otevře se dialog „Přidat ActiBony – Přidat inzerentům ze země“ se dvěma možnostmi (Česká Republika, Slovensko) a tlačítkem Zpět (obr. 1).
2. Admin klikne na řádek země → přejde na formulář se vybranou zemí → zadá „Počet ActiBonů *“ (AB) a „Důvod *“ → „Pokračovat“ (obr. 2).
3. Systém zobrazí potvrzení „Opravdu si přejete všem inzerentům z České Republiky přidat N ActiBonů ?“ + „Bude odeslán informační email“ + důvod → „Přidat“ (obr. 3).
4. Systém zobrazí hotovo „Všem inzerentům bylo úspěšně přidáno N AB“ (+ chybně Členství o 183 dní) → „Ok“ (obr. 4).
5. „Zpět“ ve formuláři → zpět na výběr země; „Zpět“ v potvrzení → zpět na formulář; X → zavření modalu.
- **Chybí:** validace prázdného počtu/důvodu (pole jsou označená * povinná, ale chybová hláška není doložena), validace nuly/záporného čísla, chování při nevybrané zemi.


**Pravidla**
- Země určuje měnu, ve které se ActiBony připisují (CZK pro Českou republiku, EUR pro Slovensko).
- Počet ActiBonů a důvod jsou povinné (hvězdička; bez doložené chybové hlášky).
- Po potvrzení se odesílá informační e-mail všem inzerentům z vybrané země.
- Akce je hromadná nad všemi inzerenty vybrané země (ne nad jednotlivcem).
- Částka se připíše jako AB (ActiBony) příjemcům; transakce se pravděpodobně propíše do historie ActiBonů (vazba na Detail inzerenta – ActiBony, na této stránce explicitně ne).


**Rozpory**
- **0 AB ve formuláři vs 5 000 AB v potvrzení/hotovo** – mockup nekonzistence (přiznáno v Poznámce).
- **Hotovo zobrazuje „Členství o 183 dní“** – omylem převzato z Prodloužit služby (přiznáno v Poznámce); správně by výsledek neměl mít řádek o členství.
- **Chybí validační stav** (prázdný počet, 0, nečíselná hodnota, prázdný důvod) a chybí stav „žádní inzerenti v zemi“.
- **Měna vs AB:** text říká, že země určuje měnu, ve které se ActiBony připisují; screenshoty zobrazují jen jednotku „AB“ a částku bez měnového symbolu – není jasné, jak se měna projeví v UI (přepočet 1 AB = 1 CZK/EUR?).
- **Slovenská větev není nakreslená** (žádný screenshot s EUR/ Slovenskem ve formuláři/potvrzení).
- **Terminologie:** „Česká Republika“ (velké R) vs „České Republiky“ v potvrzení (2. pád) vs jinde „Česká republika“.
- **Co se stane po Ok** a zda se transakce propíše všem inzerentům (včetně neověřených/nedokončených) není na stránce vysvětleno.


## Detail inzerenta – Stavy (`admin/inzerenti-vap/detail-inzerenta-stavy`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-stavy · důvěryhodnost: střední – 7 screenshotů pokrývá všechny stavy účtu a text je podrobně popisuje, ale našel jsem rozpor: text tvrdí, že tlačítko „Historie“ je jen u stavu Neověřený, zatímco screenshot u stavu „Nepodařilo se ověřit“ ukazuje „Historie“ i „Možnosti“. Dále se mezi stavy mění název počítadla (Účetnictví vs Objednávky a faktury) a chybí obraz „Smazaný uživatelem“ kromě pruhu.

**Shrnutí**
Detail inzerenta zobrazuje základní, kontaktní, fakturační a platební údaje účtu a počty navázaných entit. Otevírá se z výpisu kliknutím na kartu inzerenta (nebo z výsledku hledání). Skladba stránky, štítek stavu, inline akční tlačítko a dostupné akce v menu Možnosti se mění podle stavu účtu: Nedokončená registrace, Neověřený, Nepodařilo se ověřit, Ověřený, Zablokovaný, Smazaný (+ varianta Smazaný uživatelem).


**Uživatelský průběh**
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


**Pravidla**
- Stavy účtu: Nedokončená registrace, Neověřený (neověřená identita před první platbou – identitu ověřujeme dle první offline platby nebo tiketem), Nepodařilo se ověřit, Ověřený, Zablokovaný, Smazaný.
- Záložky a dostupné akce se mění podle stavu účtu.
- Sekce Fakturační údaje a Platební údaje se rozbalují šipkou (») nebo plusem (+); prázdné = „Nevyplněno“ (u Nedokončené registrace a Neověřeného platební údaje).
- Počty u Nabídek, Odpovědí, Uživatelů, Účetnictví/Objednávek a faktur, Subjektů a Inzertních profilů jsou odkazy do příslušných tabů detailu.
- Tlačítko Možnosti otevírá menu akcí podle stavu účtu (viz Možnosti inzerenta).
- Smazaný účet: lhůta do definitivního smazání („Zbývá 8 dní…“), rozlišení admin vs uživatel; admin varianta má odkaz na důvody smazání, uživatelská ne.
- Zablokovaný účet si drží data jako ověřený (PREMIUM, 25 600 AB, 36 nabídek, 480 odpovědí atd.).
- Z textu: „Tlačítko Historie je v podkladech pouze u stavu Neověřený; u ostatních stavů chybí“ – viz rozpor (screenshot Nepodařilo se ověřit ho má).


**Rozpory**
- **Tlačítko „Historie“:** text i jeden z odstavců tvrdí, že je jen u stavu Neověřený, ale screenshot „Nepodařilo se ověřit“ (obr. 3) jasně ukazuje oranžové „Historie“ vedle „Možnosti“. Text u stavu Nepodařilo se ověřit navíc říká „Dole je tlačítko Možnosti“ a Historie nezmiňuje.
- **Název počítadla:** u Ověřeného/Zablokovaného/Smazaného je „Účetnictví“, u Neověřeného/Nepodařilo se ověřit/Nedokončené registrace „Objednávky a faktury“ – může být záměr (jiná dostupná entita podle stavu), nebo terminologická nekonzistence; text to nijak nevysvětluje.
- **Šipky » u Členství/ActiBony:** u Ověřeného, Zablokovaného a Smazaného mají hodnoty „PREMIUM »“ a „25 600 AB »“, ale u Nepodařilo se ověřit „PREMIUM“ a „25 600 AB“ bez šipky (i když v menu Možnosti jsou dostupné). U Neověřeného je „Žádné“/„0“ bez šipky. Není jasné, zda jde o mockup nekonzistenci.
- **Smazaný uživatelem:** screenshot je jen výřez pruhu, chybí celý detail (chip, tlačítko Obnovit?, data, Možnosti) – nelze potvrdit, že je zbytek stejný jako u Smazaný.
- **Text u Smazaný říká „Data jsou stejná jako u ověřeného účtu“** – screenshot to potvrzuje; u „Smazaný uživatelem“ to text neříká.
- **Chybí výsledné stavy inline akcí** (Ověřit / Odblokovat / Obnovit) – nejsou doložené potvrzení, změna chipu ani e-mail.
- **Chybí obsah tlačítka Historie, tabů Nabídky/Odpovědi/Uživatelé/Subjekty/Inzertní profily** a vysvětlení, proč jsou některé počty bez odkazu (0 obyčejně, 1x/3x teal odkazy).
- **Koš u platebních účtů** naznačuje mazání účtu, ale není doloženo potvrzení ani oprávnění.
- **„Ziskový subjekt“ / „Česká Republika“** – mockup hodnoty, ne číselníky.


## Možnosti inzerenta (`admin/inzerenti-vap/moznosti-inzerenta`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/moznosti-inzerenta · důvěryhodnost: střední – 5 screenshotů pokrývá stavy Ověřený, Neověřený, Nedokončená registrace, Zablokovaný, Smazaný; chybí samostatný screenshot pro „Nepodařilo se ověřit“ (text tvrdí, že nabídka je stejná jako u Neověřeného). Text věrně popisuje i přiznává terminologické a logické nesrovnalosti (Odpovědi „po dokončení registrace“ u Neověřeného, chybějící položka Platební údaje).

**Shrnutí**
Menu „Možnosti“ se otevírá tlačítkem ve spodní části detailu inzerenta. Nabídka položek (odkazy na taby detailu) a akcí (změna stavu účtu, impersonace) se mění podle stavu účtu. Nedostupné položky jsou šedé s oranžovou poznámkou, která říká podmínku dostupnosti. Akce „Přihlásit se za firmu“ je impersonace: otevře business stránku s identitou daného účtu v novém tabu.


**Uživatelský průběh**
1. Admin v detailu inzerenta klikne na tlačítko „⋯ Možnosti“ → otevře se modal „Možnosti“ s nabídkou podle stavu účtu (obr. 1–5).
2. Admin klikne na dostupnou položku menu (např. Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje) → otevře se příslušný tab detailu inzerenta (modal se zavře / přejde na tab – není na screenshotech).
3. Admin klikne na nedostupnou (šedou) položku → nic se nestane (položka je disabled, ukazuje oranžovou poznámku s podmínkou).
4. **Akce podle stavu:**
   - Ověřený: Přihlásit se za firmu → otevře business stránku s identitou dané firmy v novém tabu (impersonace); Zablokovat účet → zablokuje účet (stav Zablokovaný; potvrzení není na screenshotu); Smazat účet → smaže účet (stav Smazaný; potvrzení není na screenshotu).
   - Neověřený / Nepodařilo se ověřit: Ověřit účet → ověří účet (cílový stav Ověřený – logicky); dále Přihlásit se za firmu, Zablokovat účet, Smazat účet.
   - Nedokončená registrace: Přihlásit se za firmu, Zablokovat účet, Smazat účet (bez Ověřit účet).
   - Zablokovaný: Odblokovat inzerenta → odblokuje (cílový stav není doložen); Přihlásit se za firmu; Smazat účet.
   - Smazaný: Obnovit inzerenta → obnoví účet (cílový stav není doložen); Přihlásit se za firmu je nedostupné („Možné po obnovení inzerenta“); bez Smazat účtu.
5. Admin klikne na X → modal se zavře, zpět na detail inzerenta.


**Pravidla**
- Položky menu otevírají příslušné taby detailu inzerenta.
- Nedostupné položky jsou šedé a mají oranžovou poznámku s podmínkou dostupnosti.
- Podmínky: „Možné až po ověření identity“ (Členství, ActiBony, Nabídky u Neověřeného/Nepodařilo se ověřit), „Možné až po dokončení registrace“ (Odpovědi u Neověřeného/Nepodařilo se ověřit; všechny položky u Nedokončené registrace), „Možné po obnovení inzerenta“ (Přihlásit se za firmu u Smazaného).
- Sekce Akce obsahuje akce, které mění stav účtu nebo přihlašují administrátora za firmu.
- Přihlásit se za firmu = impersonace: otevře business stránku s identitou daného účtu v novém tabu.
- Matice dostupnosti podle stavu (viz Obrazovky a stavy); u Zablokovaného a Smazaného položka Odpovědi v menu chybí úplně; u Smazaného chybí akce Smazat účet.
- Text přiznává nesrovnalosti: u Neověřeného je u Odpovědí „Možné až po dokončení registrace“, i když registrace již dokončená je; terminologie akcí není sjednocená (Zablokovat účet vs Odblokovat inzerenta vs Obnovit inzerenta); menu neobsahuje Platební údaje.


**Rozpory**
- **Chybí screenshot pro „Nepodařilo se ověřit“** – tvrzení o shodné nabídce s Neověřeným je jen textové.
- **Odpovědi u Neověřeného:** poznámka „Možné až po dokončení registrace“, i když registrace je již dokončená (text to sám označuje za nesrovnalost); správně by mělo být stejně jako u ostatních „Možné až po ověření identity“.
- **Terminologie akcí:** „Zablokovat účet“ (detail/menu) vs „Odblokovat inzerenta“ vs „Obnovit inzerenta“ vs „Smazat účet“ – míchá účet/inzerent; navíc v detailu je inline tlačítko „Odblokovat“/„Obnovit“ (bez slova inzerenta).
- **Chybějící položka „Platební údaje“** v menu, i když jsou platební údaje součástí detailu.
- **Odblokovat inzerenta vs Zablokovat účet:** u Zablokovaného chybí možnost znovu zablokovat nebo ověřit; u Smazaného chybí Smazat účet.
- **Přihlásit se za firmu je dostupné i u Nedokončené registrace, Neověřeného, Zablokovaného** (šedé jen u Smazaného) – není vysvětleno, zda je impersonace bezpečná u neověřených účtů.
- **Chybí potvrzení a výsledky akcí** (Zablokovat účet, Smazat účet, Odblokovat, Obnovit, Ověřit účet, Přihlásit se za firmu) – nejsou na žádném screenshotu.
- **Chybí chování po kliknutí na dostupnou položku menu** (zda modal zmizí a otevře se tab, nebo jen změní obsah).
- **U Smazaného** je v Akcích jen Obnovit inzerenta + šedé Přihlásit se za firmu; chybí potvrzení, že Smazat účet opravdu není dostupné ani v jiné podobě.


## Detail inzerenta – Členství (`admin/inzerenti-vap/detail-inzerenta-clenstvi`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-clenstvi · důvěryhodnost: nízká – stránka je jen placeholdera čeká na dodání mockupů („soubor 02. - Detail - Členství nebyl dodán“); 0 obrázků. Lze použít jen jako seznam toho, co má obrazovka obsahovat, ne jako popis skutečného UI.

**Shrnutí**
Stránka popisuje zamýšlený tab „Členství“ v detailu inzerenta: má zobrazovat stav a historii členství inzerenta a umožňovat členství upravit. Otevírá se z detailu inzerenta nebo z menu Možnosti (položka Členství). Žádná obrazovka ani mockup ale v podkladech není – jde o otevřené místo v zadání.


**Uživatelský průběh**
Známo jen z textu (bez obrazovek):
1. Admin otevře detail inzerenta (ze výpisu klikem na kartu) → tlačítko „⋯ Možnosti“ → položka „Členství“ (nebo přímo šipka » u řádku Členství v kartě detailu) → otevře se tab Členství (chování neověřeno).
2. Tab má zobrazit přehled aktuálního členství a jeho platnosti.
3. Tab má zobrazit historii změn členství.
4. Admin má mít možnost přes formulář členství upravit nebo prodloužit → potvrzovací obrazovka → výsledková obrazovka (vše jen zamýšlené, bez detailů).
- Všechny dílčí kroky (validace, potvrzení, chybové stavy) jsou nedoložené.


**Pravidla**
- Žádná konkrétní pravidla nejsou na stránce uvedena (jen že členství lze upravit/prodloužit přes formulář).
- Z jiných stránek kontext: v detailu inzerenta je stav členství „PREMIUM“ / „Žádné“ s odkazem » na tab Členství; hromadné prodloužení členství řeší samostatná stránka Inzerenti – Prodloužit služby (přičtení dní k členství i inzerci).


**Rozpory**
- **Chybí celá obrazovka** – „soubor 02. - Detail - Členství nebyl dodán“; jde o největší mezeru této stránky.
- Nevíme: jak vypadá přehled členství a platnost, jak je řešená historie změn, jaká pole má formulář úpravy/prodloužení, jaké jsou validace, potvrzení, výsledkové obrazovky a chybové stavy.
- Není jasné, zda je tab Členství jen pro čtení, nebo zda umožňuje i ruční změnu typu členství (nejen prodloužení).
- Není doloženo, zda se úprava členství liší podle stavu účtu (ověřený vs ostatní) – menu Možnosti ukazuje Členství nedostupné u neověřených stavů, ale nebylo to ověřeno na samotné obrazovce.
- Není vazba na stránku „Detail inzerenta – Fakturační údaje“ (zmíněná v Souvisejících na stránce Stavy), která v batchi není.


## Detail inzerenta – ActiBony (`admin/inzerenti-vap/detail-inzerenta-actibony`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-actibony · důvěryhodnost: střední – 8 mockupů pokrývá přehled i celý tok editace (formulář → potvrzení přidání/odebrání → hotovo), ale obsahuje několik přiznaných chyb: breadcrumb „Firmy · Detail firmy · ActiBony“ místo Inzerenti, checkbox „Potvrzuji, že chci odebrat AB“ i při přidávání, formulace „této firmě“ místo inzerenta a nesčítající se součty v kartách. Text to vše uvádí v Poznámkách.

**Shrnutí**
Tab „ActiBony“ v detailu inzerenta zobrazuje souhrn ActiBonů (Zakoupené, Získané, Využité, Zůstatek), souhrn placených inzercí (SILVER, GOLD, PLATINUM, Celkem) a historii transakcí s názvem, datem, uživatelem a částkou v AB (barevně odlišené přírůstky/úbytky). Tlačítkem „Editovat AB“ lze přidat nebo odebrat ActiBony přes formulář, potvrzení se zaškrtnutím a výsledkovou obrazovku. Otevírá se z detailu inzerenta nebo z menu Možnosti.


**Uživatelský průběh**
1. Admin v detailu inzerenta otevře tab ActiBony (řádek ActiBony » nebo Možnosti → ActiBony) → zobrazí se Přehled ActiBonů (karty Souhrn ActiBonů + Souhrn placených inzercí, seznam Transakce, Zobrazit vše) (obr. 1).
2. Admin klikne na „Zobrazit vše“ → rozšíří se seznam transakcí (obsah/stránkování není na screenshotu).
3. Admin klikne na „Editovat AB“ → otevře se dialog „Editace ActiBonů“ s přepínači Přidat AB / Odebrat AB, polem Počet ActiBonů (AB) a Popis transakce (obr. 2).
4. Admin zvolí režim Přidat AB nebo Odebrat AB, vyplní Počet ActiBonů a Popis transakce → „Pokračovat“ → potvrzovací obrazovka (obr. 3–6).
   - **Přidat:** „Opravdu si přejete této firmě přidat N ActiBonů ?“ + firma + popis + checkbox „Potvrzuji, že chci odebrat AB“ [sic] + varovný trojúhelník. Dokud není zaškrtnuto, tlačítko „Přidat“ je disabled; po zaškrtnutí se aktivuje → klik „Přidat“ → hotovo „Této firmě bylo přidáno N ActiBonů“ + firma → „Ok“ (obr. 3 → 4 → 7).
   - **Odebrat:** „Opravdu si přejete této firmě odebrat N ActiBonů ?“ + firma + popis + checkbox „Potvrzuji, že chci odebrat AB“ + varovný trojúhelník. Tlačítko „Odebrat“ disabled do zaškrtnutí; po zaškrtnutí aktivní (červené) → klik „Odebrat“ → hotovo „Této firmě bylo odebráno N ActiBonů“ + firma → „Ok“ (obr. 5 → 6 → 8).
5. „Zpět“ ve formuláři → návrat na přehled/tab; „Zpět“ v potvrzení → zpět na formulář; X → zavření modalu.
- **Chybí:** validace prázdného počtu/popisu, validace nečíselného nebo záporného počtu, ošetření odebrání většího počtu než je zůstatek, potvrzení po „Ok“ (refresh souhrnů).


**Pravidla**
- Režim Přidat AB / Odebrat AB určuje směr transakce.
- Počet ActiBonů a popis transakce jsou povinné (hvězdička; bez doložené chybové hlášky).
- Před provedením je nutné potvrdit zaškrtnutím; bez něj zůstává tlačítko neaktivní (disabled).
- Přidání = zelené/teal tlačítko Přidat; odebrání = červené tlačítko Odebrat; varovný trojúhelník u checkboxu.
- Transakce se zobrazí v historii jako přírůstek (+) nebo úbytek (−) s uživatelem a časem.
- Text přiznává: breadcrumb ukazuje „Firmy · Detail firmy · ActiBony“ místo „Inzerenti · Detail inzerenta · ActiBony“; checkbox má i při přidávání text „Potvrzuji, že chci odebrat AB“; potvrzení i výsledek mluví o „této firmě“, ale akce se provádí na účtu inzerenta; součty v kartách nesedí (Zakoupené + Získané − Využité ≠ Zůstatek).
- Není definováno, zda lze odebrat více AB, než je zůstatek, ani zda je počet celé číslo > 0.


**Rozpory**
- **Breadcrumb „Firmy · Detail firmy · ActiBony“** místo „Inzerenti · Detail inzerenta · ActiBony“ (přiznáno v textu).
- **Checkbox „Potvrzuji, že chci odebrat AB“ i při přidávání** (obr. 3, 4) – přiznáno v textu; správně má být u přidávání „…přidat AB“.
- **„Této firmě…“** v potvrzení a výsledku vs akce na účtu inzerenta (přiznáno v textu).
- **Nesedící součty:** Zakoupených 11 500 000 + Získaných 13 000 − Využitých 1 500 000 = 10 013 000 ≠ Zůstatek 10 123 523; Souhrn placených inzercí má stejná čísla jako ActiBony (zjevně mockup data). Přiznáno v textu.
- **Souhrn placených inzercí** používá produktové kódy SILVER/GOLD/PLATINUM bez vysvětlení a jeho „Celkem“ je stejné jako Zůstatek ActiBonů – není jasné, co karta reálně počítá.
- **Chybí validace formuláře** (prázdný/nečíselný počet, popis) a ošetření odebrání nad rámec zůstatku.
- **Chybí interakce s režimem „Odebrat AB“ ve formuláři** – screenshot formuláře ukazuje jen vybraný „Přidat AB“; není doloženo, zda se při přepnutí mění placeholder/popis nebo tlačítko.
- **Chování „Zobrazit vše“** (kolik transakcí, stránkování/filtr) není doloženo; „Editovat AB“ je jen v hlavičce karty Transakce (text říká „Nahoře“).
- **Po „Ok“** není doloženo, zda se přepočítají souhrny a přibude transakce v seznamu.
- **Uživatel u transakce** je „František Konopásek“ – není jasné, zda jde o admina, který akci provedl, nebo o inzerenta.


## Detail inzerenta – Subjekty (`admin/inzerenti-vap/detail-inzerenta-subjekty`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-subjekty · důvěryhodnost: střední (text + 1 plnohodnotný screenshot; obrazovka je čitelná, ale text v „Poznámkách“ tvrdí překlep „Ičo“, který na screenshotu nevidím – vidím „IČO:“; jeden neaktivní subjekt na screenshotu nemá žádný pruh, přestože text tvrdí, že neaktivní firmy mají vždy červený nebo oranžový pruh)

**Shrnutí**
Tab **Subjekty** v administraci inzerenta (Admin → Inzerenti → Detail inzerenta → Subjekty) zobrazuje seznam firem registrovaných pod účtem konkrétního inzerenta. Slouží k přehledu stavu ověření/schválení jednotlivých firem, označení fakturačního subjektu a k založení další firmy tlačítkem **Přidat firmu**. Otevírá se z detailu inzerenta nebo z menu **Možnosti** inzerenta.


**Uživatelský průběh**
1. Admin otevře **Inzerenti → Detail inzerenta → záložka Subjekty** (případně přes menu **Možnosti** inzerenta) → systém zobrazí breadcrumb, tlačítko „Přidat firmu“ a seznam firem pod účtem → uživatel vidí stav každé firmy (Aktivní/Neaktivní, případně pruh s důvodem/čekáním).
2. Admin klikne na **„+ Přidat firmu“** → otevře se **Registrace nové firmy** (registrace další firmy k účtu inzerenta) → po dokončení se firma objeví v seznamu subjektů (pravděpodobně jako neaktivní/čeká na schválení – text to explicitně neříká).
3. Admin klikne na **konkrétní firmu** (název „Firma“) → otevře se **Detail firmy** s možnostmi **aktivace, deaktivace nebo smazání** (shodné s knihou Firmy a subjekty).
4. V detailu firmy admin zvolí **deaktivaci / aktivaci / smazání** → chování je dokumentováno v knihách Detail firmy / Možnosti firmy (zde jen odkazy).
5. Vrácení zpět: breadcrumb „Inzerenti · Detail inzerenta · Subjekty“ vede na detail inzerenta.


**Pravidla**
- Firma může být vázána na účet inzerenta; jedna z firem může být označena jako **Fakturační subjekt** (výchozí pro fakturaci).
- Firma ve stavu „Firma byla odeslána ke schválení“ se schvaluje **ve všední dny, max. 48 h** (text pruhu).
- Firma ve stavu „Firma nebyla schválena“ nese kontakt na `overeni@actijobs.com` a telefon `+420 123 456 789`.
- V detailu firmy lze firmu aktivovat, deaktivovat nebo smazat (odkaz na dokumentaci Firmy a subjekty).
- Žádná validace vstupu na této obrazovce není.


**Rozpory**
- **Překlep „Ičo vs IČO“**: textová poznámka tvrdí „Ičo místo IČO“ i v červeném pruhu („Firmu nebylo moŽé ověřit … a Ičo místo IČO“), ale červený pruh na screenshotu žádné „Ičo“ neobsahuje (jen text o ověření) a v seznamu je vidět „IČO:“. Možná starší verze screenshotu/textu.
- **American restaurant s.r.o.** je Neaktivní bez vysvětlujícího pruhu, ačkoli text říká, že neaktivní firmy mají pruh červený nebo oranžový.
- Text odkazuje na „Možnosti inzerenta“ a „Detail inzerenta – Stavy“ – nejsou součástí této stránky.
- Není jasné, zda je celá karta firmy klikatelná, nebo jen název (na obrázku není hover/odkaz vidět; název je teal).
- Není popsáno, co se stane po registraci nové firmy (jaký stav dostane) ani jaké jsou podmínky pro „Fakturační subjekt“ (jen jedna firma? lze přepnout?).


## Detail inzerenta – Nabídky (`admin/inzerenti-vap/detail-inzerenta-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-nabidky · důvěryhodnost: vysoká (text + 14 screenshotů pokrývajících všechny stavy, modaly, filtry i hledání; drobné rozpory mezi textem a modalem „Možnosti“ jsou popsány níže)

**Shrnutí**
Tab **Nabídky** v detailu inzerenta zobrazuje pracovní nabídky (inzeráty) patřící inzerentovi. Je rozdělen na taby Aktivní / Neaktivní / Koncepty s počty, pruhy Blokované a Smazané nabídky, seznam karet nabídek s tarifem a platností, filtr dialog, fulltextové hledání a kontextové menu **Možnosti** nabídky podle stavu. Otevírá se z detailu inzerenta nebo z menu Možnosti inzerenta.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Nabídky** (nebo přes Možnosti inzerenta) → vidí taby Aktivní/Neaktivní/Koncepty s počty, případně aktivní filtry, počet nabídek a karty.
2. Přepne tab **Aktivní / Neaktivní / Koncepty** → seznam se přefiltruje na daný stav; počty v tabech zůstávají.
3. Klikne na **Filtry** → modal Filtry (Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku) → vybere hodnoty (zobrazí se jako chipy s ×) → klikne **„Zobrazit 135 nabídek“** → seznam se zúží, aktivní filtry se zobrazí jako chipy nad seznamem; odebrání filtru křížkem chip odstraní.
4. Klikne na **lupu v tab stripu** → modal Hledání → zadá text (název pozice, adresa, lokalita) → zobrazí se výsledky napříč stavy (Aktivní/Neaktivní/Koncept) s lokalitou, kontaktní osobou, počtem neposouzených odpovědí a štítkem stavu.
5. Klikne na **lupu u karty** (nebo Možnosti → Náhled) → náhled nabídky (shodný s Inzerce – Detail nabídky).
6. Otevře **Možnosti** nabídky → položky podle stavu:
   - Aktivní/Neaktivní: Náhled, Odpovědi (56 neposouzených), Historie nahlášení (u Neaktivní nedostupná s hláškou „Nabídka zatím nemá žádné nahlášení“), Zablokovat.
   - Koncept: Náhled, Odpovědi, Historie nahlášení, **Odblokovat** (viz rozpor níže).
   - Blokovaná/Smazaná: Náhled, Odpovědi, Historie nahlášení, **Obnovit**.
7. Klikne na pruh **Blokované nabídky** nebo **Smazané nabídky** → otevře se seznam s breadcrumbem „… · Blokované nabídky“ / „… · Smazané nabídky“.
8. V blokovaných/smazaných klikne na odkaz **„Důvod blokace najdete zde“** / **„Důvody smazání najdete zde“** → modal „Důvod blokace“ / „Důvod smazání“ → **Zavřít**.
9. Z detailu nabídky (přes Náhled/Odpovědi/Historii) se dostane do dokumentace knihy Inzerce.


**Pravidla**
- Platnost inzerce: „do 16.12.2023 (26 dní)“ u aktivních.
- Blokovaná nabídka: pokud odblokování nebylo schváleno → „Zbývá 10 dní do automatického ukončení inzerce“; pokud jde o neaktivní variantu → „Zbývá 60 dní do automatického smazání nabídky“.
- Schvalování odblokování trvá až **48 hodin**; do vyřízení nelze nabídku upravovat.
- Smazaná nabídka: „Zbývá 10 dní do definitivního smazání“; důvody smazání: uživatel, admin, automaticky po blokaci.
- Koncept nemá tarif ani stav; neaktivní nemá historii nahlášení dostupnou („Nabídka zatím nemá žádné nahlášení“).
- Počty v tabech (1569/569/19) a počet nabídek v seznamu (4) jsou vzorové; stejně tak „135 nabídek“ v dialogu filtrů.


**Rozpory**
- **Koncept v Možnostech:** text „Koncept: pouze Náhled.“ vs Obr. 8, který ukazuje plné menu včetně „Odblokovat“.
- **Blokovaná v Možnostech:** text „Blokovaná: … Odblokovat.“ vs Obr. 9, který ukazuje „Obnovit“ (a „Odblokovat“ je na Obr. 8 u Konceptu – pravděpodobně záměna labelů/obrazů).
- Text uvádí „Odpovědi (56 neposouzených)“, „Historie nahlášení (2 inzerce / 60 nahlášení)“ jako obecné hodnoty – na všech modalových screenech jsou stejná čísla (mockup).
- Modal „Důvod blokace/smazání“ obsahuje text, který obsahově nesouvisí s důvodem blokace (šablona pro kandidáty) – pravděpodobně placeholder.
- Levá navigace na Obr. 1–5 je „Dashboard, Inzerenti, Inzerce, Editace, Uživatelé“, zatímco u jiných stránek knihy je vidět plná verze (Tikety, Promo kódy, Editace položek, Nastavení) – starší shell screenshotů.
- Počty v tabech a „Zobrazit 135 nabídek“ jsou vzorové.


## Detail inzerenta – Odpovědi (`admin/inzerenti-vap/detail-inzerenta-odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-odpovedi · důvěryhodnost: střední (text + 17 screenshotů/contact sheet; většina dialogů je čitelná, ale detaily jako barva vybraného bodu termínu nebo přesné ikony stavů jsou na contact sheetu drobné; text sám přiznává překlep a mockupová data)

**Shrnutí**
Tab **Odpovědi** v detailu inzerenta zobrazuje odpovědi uchazečů na nabídky inzerenta. Odpovědi jsou rozdělené do stavových tabů (Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí), lze filtrovat podle nabídky/termínu inzerce, kontaktní osoby, inzertního profilu a firmy, a otevírat detail odpovědi s kontaktem, přílohami, zprávou a kartou nabídky. Otevírá se z detailu inzerenta nebo z menu Možnosti.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Odpovědi** → vidí panel Filtry (select nabídka/kontaktní osoba + checkbox „Zobrazit pouze odpovědi aktivních inzerci“), počet uchazečů a taby stavů s počty.
2. Přepne tab **Neposouzení / Předvybraní / Užší výběr / Vybraní / Zamítnutí** → zobrazí se odpovědi v daném stavu; u Vybraných navíc legenda stavů a ikona stavu u karty (zelená fajfka / červený křížek / oranžový otazník).
3. Zaškrtne **„Zobrazit pouze odpovědi aktivních inzerci“** → seznam se omezí na odpovědi aktivních inzercí.
4. Otevře **Filtry** (klik do selectu) → modal s taby Nabídka / Kontaktní osoba / Inzertní profil / Firma → hledá v inputu → vybere položku → panel filtrů zobrazí vybranou nabídku, odkaz **Náhled nabídky**, kontaktní osobu; vybranou nabídku lze vymazat ×.
5. Klikne na **Termín inzerce** → modal se seznamem termínů s barevnými body (zelený aktuální / červený ukončený, data od–do) → výběr termínu.
6. Klikne na **kartu odpovědi** → otevře se modal **Odpověď** s kontaktem (telefon, email s kopírováním), datem, stavem, přílohami (Životopis, odkaz, „Přílohy budou dostupné do 12.06.2025“), zprávou uchazeče a kartou nabídky (tarif, zbývá N dní, lupa).
7. V detailu odpovědi listuje **Předchozí / Další** mezi odpověďmi; klikne na lupu → náhled nabídky; klikne na telefon/email → zkopíruje hodnotu.
8. Zavře modal X → zpět na výpis odpovědí.


**Pravidla**
- Odpovědi se třídí do stavů **Neposouzení → Předvybraní → Užší výběr → Vybraní → Zamítnutí**.
- U stavu **Vybraní** se rozlišuje: nastoupil / byl přijat (zelená fajfka), nenastoupil / nebyl přijat (červený křížek), zatím nerozhodnuto (oranžový otazník).
- Filtrovat lze podle **nabídky (a termínu inzerce), kontaktní osoby, inzertního profilu a firmy**.
- Termín inzerce: barevný bod – zelený = aktuální, červený = ukončený.
- Přílohy mají omezenou dostupnost („Přílohy budou dostupné do 12.06.2025“).
- Mockupová data: počty 48 u všech tabů, „48 Uchazečů“, stránkování „1 / 892“, datum „25.11.2018 08:2“ (oříznuté) vs detail „Před 21 minutami“.


**Rozpory**
- Text přiznává překlep v checkboxu: „Zobrazit pouze odpovědi aktivních inzerci“ (správně inzerce) – na screenshotu Obr. 1 je vidět **„Zobrazit pouze odpovědi aktivních Inzercí“** (velké I, s diakritikou), tedy mírně odlišný text než v poznámce.
- Počty u všech tabů jsou 48 (mockup) a „48 Uchazečů“ – nejde o reálná data.
- Detail odpovědi zobrazuje datum relativně („Před 21 minutami“), výpis absolutně („25.11.2018 08:2“ – oříznuté) – text sám doporučuje sjednotit.
- Obr. 10 a 11 jsou duplicitní.
- V Obr. 3 (vybraný termín) je u „od 25.11.2018 07:42“ bod, který vizuálně působí červeně, ale v modalu Obr. 5 je stejný termín se zeleným/teal bodem – může jít o barevný artefakt screenshotu; dle textu je zelený = aktuální.
- Není vysvětleno, co znamená ikona oka za jménem Luboše Zajíčka ve výpisu (pravděpodobně „zobrazeno/otevřeno“ nebo upozornění).


## Detail inzerenta – Uživatelé (`admin/inzerenti-vap/detail-inzerenta-uzivatele`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-uzivatele · důvěryhodnost: střední (text + 15 screenshotů; contact sheet je čitelný, ale drobné texty v dialozích jsou čitelné jen zčásti; sám text upozorňuje na rozpor breadcrumbu Firmy vs Inzerenti a na podezřelá jména v mockupu)

**Shrnutí**
Tab **Uživatelé** v detailu inzerenta zobrazuje uživatele patřící k účtu inzerenta včetně role/statusu, jejich práv a možnosti je deaktivovat/aktivovat. Detail uživatele ukazuje kontakt, datum registrace, stav a seznam práv (fajfka/křížek). Deaktivace vyžaduje potvrzení zaškrtnutím a při existujících nabídkách i výběr náhradního uživatele, kterému se nabídky přiřadí. Otevírá se z detailu inzerenta nebo z menu Možnosti.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Uživatelé** (nebo Možnosti inzerenta) → seznam uživatelů s jménem, e-mailem, telefonem a štítkem role/stavu (Administrátor fialový, Odkaz vypršel červený, Čeká se na potvrzení emailu oranžový), každý řádek s chevronem.
2. Klikne na řádek uživatele → modal **Detail uživatele** (jméno, role, email, telefon, datum registrace, stav, práva s fajfkou/křížkem, tlačítko Deaktivovat/Aktivovat podle stavu).
3. **Větev aktivace (stav Neaktivní):** klik **Aktivovat** → potvrzovací modal „Opravdu si přejete aktivovat tohoto uživatele?“ → **Aktivovat** → výsledek „Tento uživatel byl aktivován“ + Ok.
4. **Větev deaktivace (bez nabídek):** klik **Deaktivovat** → potvrzovací modal „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému?“ → zaškrtnout „Potvrzuji, že chci deaktivovat uživatele“ (tlačítko Deaktivovat se zpřístupní) → **Deaktivovat** → výsledek „Tento uživatel byl deaktivován“ + Ok.
5. **Větev deaktivace (uživatel má nabídky):** klik Deaktivovat → modal s červeným upozorněním „K uživateli existují nabídky“ → vybrat radio náhradního uživatele → **Pokračovat** (aktivní až po výběru) → potvrzení „Opravdu si přejete deaktivovat tohoto uživatele a přiřadit jeho nabídky jinému uživateli?“ (původní → nový uživatel) → zaškrtnout potvrzení → **Deaktivovat** → výsledek „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“ + Ok.
6. **Administrátor:** v detailu chybí tlačítko Deaktivovat – nelze deaktivovat.
7. Zrušení: tlačítko **Zrušit** / X zavře modal bez změny.


**Pravidla**
- Deaktivace zamezí přihlášení uživatele do systému.
- Pokud má uživatel nabídky, musí se před deaktivací přiřadit jinému uživateli (nelze deaktivovat bez výběru náhradníka; tlačítko Pokračovat je aktivní až po výběru).
- Tlačítko Deaktivovat je aktivní až po zaškrtnutí potvrzovacího checkboxu.
- Administrátor nemá v detailu tlačítko pro deaktivaci (a má všechna práva).
- Stavy uživatele: Aktivní (zelený), Neaktivní (šedý), Čeká se na potvrzení emailu (oranžový), Odkaz vypršel (červený), role Administrátor (fialový).
- Práva: Může utrácet ActiBony; Může prohlížet historii objednávek; Může spravovat inzerce všech uživatelů → Může spravovat odpovědi všech uživatelů → Může zobrazovat odpovědi všech uživatelů (hierarchie odsazením).


**Rozpory**
- **Breadcrumb/levé menu:** screenshoty používají „Firmy · Detail firmy · Uživatelé“ a aktivní položku Firmy místo „Inzerenti · Detail inzerenta · Uživatelé“ – text na to upozorňuje v Poznámkách.
- **Jména:** v seznamu je Norbert Makaví, v potvrzení stejné jméno, ale e-mail u Norberta je „františek.makavi@…“ a u Vincenta Šefíka v detailu administrátora je e-mail/telefon Františka Manažírka – mockup nekonzistence.
- **Práva:** odsazená hierarchie, ale popisky se liší jen slovesem (spravovat / zobrazovat) – text doporučuje sjednotit.
- Text říká, že u neaktivního uživatele je červený štítek „Odkaz vypršel“ – v seznamu je „Odkaz vypršel“ označen jako stav místo „Neaktivní“; není vysvětlen rozdíl mezi stavy Neaktivní a Odkaz vypršel (které oba vedou na tlačítko Deaktivovat, resp. Aktivovat).
- V Obr. 12 je tlačítko Deaktivovat vykreslené jako aktivní, i když checkbox není zaškrtnutý (mockup).
- Není popsáno, co je „Odkaz“ (pravděpodobně aktivační/registrační odkaz s expirací) ani délka jeho platnosti.
- Chybí informace o zakládání/pozvání nového uživatele (na této stránce není žádné tlačítko Přidat uživatele).


## Detail inzerenta – Inzertní profily (`admin/inzerenti-vap/detail-inzerenta-inzertni-profily`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-inzertni-profily · důvěryhodnost: střední (text + 13 screenshotů/contact sheet; text sám přiznává duplicitní breadcrumb a překlep v názvu mockupu; některé texty pruhů jsou na screenshotu kratší než jejich popis v textu)

**Shrnutí**
Tab **Inzertní profily** v detailu inzerenta zobrazuje profily vytvořené pod účtem inzerenta (firmy/známky zaměstnavatele). Každý profil má název, firmu, počet zaměstnanců, typ profilu, obory, logo, stav Aktivní/Neaktivní a schvalovací stavy názvu, loga a celého profilu. Detail profilu ukazuje logo s nastavením zobrazení (V detailu inzerenta, V inzerátu, Jako významný zaměstnavatel), základní údaje a menu Možnosti (Smazat logo, Úprava názvu profilu). Otevírá se z detailu inzerenta nebo z menu Možnosti.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Inzertní profily** (nebo Možnosti inzerenta) → výpis karet profilů se stavem Aktivní/Neaktivní, případně pruhem čeká/neschváleno.
2. Klikne na **profil / jeho menu „…“** → otevře se Detail inzertního profilu (logo + Zobrazení loga, Základní údaje, Možnosti).
3. V detailu profilu zkontroluje **Zobrazení loga** (V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel – fajfka/křížek) a může upravit **Základní údaje** tlačítkem tužka.
4. Klikne na **„… Možnosti“** → modal Možnosti → **Úprava názvu profilu** → větev **Dle firmy** (výběr názvu firmy) nebo **Vlastní** (ruční název) → název se odešle ke schválení (pruh „Nový název … byl odeslán ke schválení“; v administraci varianta s aktuálním/novým názvem a existence tiketu).
5. Klikne na **„… Možnosti“** → **Smazat logo** → potvrzení „Opravdu si přejete smazat logo?“ → **Smazat** → výsledek „Logo bylo úspěšně smazáno“ + Ok (nevratné).
6. Alternativně klikne na ikonu koše u loga → stejný dialog smazání.
7. Zobrazení stavů: při odeslání názvu/loga/profilu ke schválení → oranžový pruh + 48h ve všední dny; při zamítnutí → červený pruh s kontaktem na ověření (v seznamu) nebo stručný titulek (v detailu).
8. Neaktivní profil se uživatelům nezobrazuje; při nahrání loga bez loga je místo náhledu tlačítko nahrání.


**Pravidla**
- Profil může být aktivní nebo neaktivní; **neaktivní profil se nezobrazuje uživatelům**.
- Logo lze zobrazit v **detailu inzerenta**, **v inzerátu** (text Poznámky: v jiných částech dokumentace „v inzerci“ – sjednotit terminologii) a jako **významného zaměstnavatele**.
- Změna názvu a nové logo podléhají **schválení**; schvalování názvu/profilu probíhá ve **všední dny, max. 48 h**.
- Smazání loga je **nevratné** a potvrzuje se dialogem.
- Neschválený název/profil nese kontakt `overeni@actijobs.com`, `+420 123 456 789`.
- Údaje v mockupu jsou nekonzistentní (KFC hlavička vs Amrest název; „Pizza Tagliatela“ vs La Tagliatella; „Starbucks“ vs Burger King; „????“ vs USAREST) – vzorová data.


**Rozpory**
- **Duplicitní breadcrumb** „Detail inzertního profilu · Detail inzertního profilu“ – přiznáno v textu i na Obr. 2–10.
- **Překlep v mockupu:** text zmiňuje název mockupu „Deatail - Profil byl odeslán ke schválení“ – na screenshotu Obr. 6 je vidět breadcrumb bez „Deatail“ (jen „… · Detail inzertního profilu · Detail inzertního profilu“); překlad/artefakt v původním mockupu.
- **Terminologie:** „V inzerátu“ (detail) vs „V inzerci“ (jiné části dokumentace) – sjednotit.
- **Pruhy v detailu jsou kratší než text:** u „Logo bylo zablokováno“ a „Název nebyl schválen“ text popisuje výzvu k nápravě / kontakt pro ověření, ale screenshoty ukazují jen titulek pruhu (kontakt je ve výpisu).
- **Smíchání dat:** hlavička „KFC“ vs Základní údaje „Amrest a.s.“; logo AmRest u KFC; v seznamu „Pizza Tagliatela“ vs La Tagliatella, „Starbucks“ vs Burger King, „????“.
- Není popsáno, co přesně zobrazuje stav s tiketem (text jen říká, že v administraci existuje varianta s aktuálním/novým názvem a stavem, kdy k profilu existuje tiket).


## Detail inzerenta – Fakturační údaje (`admin/inzerenti-vap/detail-inzerenta-fakturacni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-fakturacni-udaje · důvěryhodnost: střední (text + 14 screenshotů/contact sheet; formuláře a potvrzení jsou čitelné, RAW data jen z contact sheetu; text sám přiznává chybějící diakritiku a rozdílný tvar potvrzení)

**Shrnutí**
Tab **Fakturační údaje** v detailu inzerenta zobrazuje fakturační data firmy (z rejstříku i ručně upravená), stav jejich ověření (bankovním účtem / datovou schránkou) a akce v menu Možnosti: **Upravit**, **Přenačíst z rejstříku**, **RAW data**. Barevně rozlišuje data z rejstříku (černá), ruční úpravy (fialová) a čekající změny ke schválení (oranžová). Otevírá se z detailu inzerenta nebo z menu Možnosti.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Fakturační údaje** (nebo Možnosti inzerenta) → karta firmy s metadaty (stát působnosti, datum registrace, právní forma, typ firmy, stav ověření), pruhem „Aktualizováno z rejstříku <datum> <čas>“ a poli adresy/IČO/DIČ.
2. Sleduje **stav ověření**: Neověřeno → Nepodařilo se ověřit (+ případně Kod odeslán) → Ověřeno bankovním účtem / Ověřeno datovou schránkou (+ Datum ověření + legenda dat).
3. Klikne na **„… Možnosti“** → modal Možnosti (Upravit, Přenačíst z rejstříku, RAW data).
4. **Upravit:** vyplní/upraví pole (název společnosti, IČO, DIČ/Neplátce DPH, země sídla, ulice, město, PSČ), u města lze hodnotu smazat křížkem → **Pokračovat** → potvrzení „Opravdu si přejete upravit tyto údaje?“ s rekapitulací → **Uložit** → výsledek „Fakturační údaje této firmy byly úspěšně upraveny“ + Ok. (Změněná pole se zobrazí fialově, čekající změny oranžově.)
5. **Přenačíst z rejstříku:** potvrzení „Opravdu si přejete přenačíst data z rejstříku?“ → **Přenačíst** → výsledek „Fakturační údaje této firmy byly úspěšně aktualizovány“ s novou adresou + Ok. Přenačtení přepíše data aktuálními hodnotami.
6. **RAW data:** zobrazí modal s JSON daty z rejstříku → **Zpět** / **Zavřít**.
7. Zrušení: Zrušit / Zpět / X zavře modal bez změny.


**Pravidla**
- Data z rejstříku černě, ruční úpravy fialově, čekající změny oranžově.
- Ověření může proběhnout **bankovním účtem** nebo **datovou schránkou**.
- Přenačtení z rejstříku **přepíše data aktuálními hodnotami**.
- Povinná pole formuláře označena * (Země sídla, Ulice, Město, PSČ).
- Potvrzení úpravy používá tvar „Opravdu si přejete upravit tyto údaje?“ (bez mezery před otazníkem, na rozdíl od jiných dialogů).
- Štítek „Kod odeslán“ je bez diakritiky (správně „Kód odeslán“).


**Rozpory**
- **Na Obr. 4 (ověřeno bankovním účtem)** je vedle původního města fialově „Praha 5 - Radlice“, ale u DIČ oranžově „CZ27604977“ – dvě různé barvy pro ruční úpravu vs čekající změnu (text to takto vysvětluje: fialová = manuálně upravená, oranžová = čeká na schválení).
- **Poznámky upozorňují** na štítek „Kod odeslán“ bez diakritiky a na tvar „Opravdu si přejete upravit tyto údaje?“ bez mezery před otazníkem.
- Na screenshotu Obr. 1 je typ firmy „Ziskový subjekt“, text neuvádí konkrétní hodnoty.
- Není popsáno, kdo a jak schvaluje čekající oranžové změny (jak dlouho trvá schválení, kdo je schvaluje) – pouze legenda.
- RAW data jsou zobrazená jen schematicky (JSON na screenshotu je drobný, klíče jako Ico, Dic, DatumZapisu, StavSubjektu, Adresa…).


## Detail inzerenta – Platební údaje (`admin/inzerenti-vap/detail-inzerenta-platebni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-platebni-udaje · důvěryhodnost: vysoká (text + 12 přehledných screenshotů dialogů; text sám přiznává překlep v potvrzení a vzorovou hodnotu ABC a.s.)

**Shrnutí**
Platební údaje jsou součástí detailu inzerenta; tato stránka dokumentuje **dialogy pro přidání a smazání bankovního účtu** firmy. Přidání podporuje dvě varianty zadání (Číslo účtu + Kód banky, nebo IBAN), validuje formát, kontroluje duplicitu napříč firmami, ukazuje potvrzení s dopočteným SWIFT/IBAN a výsledek. Smazání vyžaduje zaškrtnutí potvrzení.


**Uživatelský průběh**
1. Admin v detailu inzerenta otevře platební údaje → klikne na přidání bankovního účtu → modal **Přidat bankovní účet**.
2. **Větev číslo účtu:** ponechá přepínač „Číslo účtu“ → vyplní Číslo účtu a vybere Kód banky → **Pokračovat**.
   - Chyba formátu → červeně „Číslo účtu není ve správném formátu.“
   - Duplicita → červený pruh „Účet je již používán / Tento účet je evidován u firmy ABC s.r.o.“, Pokračovat neaktivní.
3. **Větev IBAN:** přepne na „IBAN“ → vyplní IBAN → **Pokračovat**.
   - Chyba formátu → červeně „IBAN není ve správném formátu.“
   - Duplicita → stejný červený pruh.
4. Validní & unikátní účet → přejde na **potvrzení** „Opravdu chcete firmě toto firmě přidat nový bankovní účet?“ s rekapitulací (Název účtu, Číslo účtu, SWIFT, IBAN) → **Přidat** → výsledek „Této firmě byl úspěšně přidán nový bankovní účet“ + **Ok**.
5. **Smazání:** u existujícího účtu klik Smazat → dialog „Opravdu si přejete smazat tento bankovní účet?“ s údaji účtu → zaškrtnout „Potvrzuji, že chci smazat bankovní účet“ (tlačítko Smazat se aktivuje) → **Smazat** → výsledek „Tento bankovní účet byl smazán“ + Ok.
6. Zrušení: **Zrušit** / **Ponechat** / X zavře dialog bez akce.


**Pravidla**
- Účet lze zadat buď **číslem účtu a kódem banky**, nebo **IBAN**.
- **Formát čísla účtu i IBAN se validuje** (chybové hlášky výše).
- **Duplicitní účet nelze přidat**; systém ukáže, u které firmy je již evidován (v mockupu ABC s.r.o.).
- **Smazání je nutné potvrdit zaškrtnutím** (tlačítko Smazat aktivní až po zaškrtnutí).
- Potvrzení přidání obsahuje překlep „firmě toto firmě“.
- Z čísla účtu + kódu banky se dopočítá SWIFT (TATBCZPPXXX) a IBAN (CZ1820100000002900480379).


**Rozpory**
- Text přiznává překlep v potvrzení („firmě toto firmě“) i vzorovou firmu ABC a.s. v dialogu duplicity – screenshoty to potvrzují.
- Text popisuje „Přidání účtu – číslo účtu“ se dvěma stavy (chyba, vyplněno), IBAN obdobně; vše sedí.
- Není popsáno, kde přesně se v detailu inzerenta platební údaje zobrazují (seznam existujících účtů) – tato stránka dokumentuje jen dialogy.
- Není vysvětleno, proč se v potvrzení zobrazuje pole „Název účtu“ s hodnotou „-“ (pravděpodobně volitelné pojmenování účtu).


## Objednávky – Výpis a filtry (`admin/inzerenti-vap/objednavky-vypis-a-filtry`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-vypis-a-filtry · důvěryhodnost: střední (text je stručný + 7 screenshotů/contact sheet; filtry a vyhledání dokladu jsou čitelné z contact sheetu, hlavní výpis z plného screenshotu; jeden screenshot je z globálního Účetnictví, druhý z detailu inzerenta)

**Shrnutí**
Účetnictví konkrétního inzerenta – obrazovka **Objednávky a faktury** (tab Objednávky a faktury / Výpis účtu) zobrazuje seznam objednávek a faktur v administraci. Nahoře je přepínač státu, vyhledávání Doklad, počet objednávek, přepínač zobrazení, řazení a filtr. Karty objednávek obsahují číslo objednávky a datum, částku, čísla dokladů (PF/VF/OD) a stav. Plná dokumentace komponenty je v samostatné knize Účetnictví; tato stránka dokumentuje kontext konkrétního inzerenta.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Objednávky a faktury** (nebo Účetnictví → Účetnictví) → vidí taby Objednávky a faktury / Výpis účtu, přepínač státu, panel Doklad, počet objednávek a karty s čísly dokladů a stavem.
2. Přepne na **Výpis účtu** → přepne se na bankovní transakce (viz stránka Výpis účtu – Transakce).
3. Do pole **Doklad** napíše číslo objednávky/faktury/dobropisu → (viz Doklady) otevře se modal Doklad s výsledky.
4. Klikne na ikonu **filtr** → vybere typ filtru (Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky, Promokód) → v dialogu zvolí hodnotu (radio/input/kalendář/checkboxy) → **Vybrat** → výpis se zúží a nad seznamem se objeví chip aktivního filtru („Zaplacená ×“); klik na × filtr odebere.
5. Klikne na ikonu **zobrazení** (mřížka) → přepne vzhled seznamu; klikne na **řazení** → změní pořadí.
6. Stránkuje **1/3** šipkami.
7. Klikne na kartu objednávky → Detail objednávky (viz Objednávky – Stavy / kniha Účetnictví).


**Pravidla**
- Filtry lze kombinovat? Z textu „aktivní filtr Zaplacená nad seznamem a zúžený výsledek“ – v mockupu jen jeden chip, kombinace není doložena.
- Datum od se vybírá v kalendáři (měsíc/rok, výběr dne, potvrzení tlačítkem Vybrat).
- Položky filtr umožňuje vybrat více členství/ActiBonů najednou (checkboxy).
- Počet objednávek se mění podle filtru (16 → 125 698 v mockupu, jde o vzorová data).
- Číselné řady dokladů: PF (proforma faktura), VF (faktura), OD (opravný/dobropis).
- Objednávky mohou být CZ i SK prefix (CZ2030…, SK7030…).


**Rozpory**
- Text zmiňuje filtry **Stav, Platební metoda, Datum od/do** – na screenshotech filtrů jsou jen Stát, Firma/IČO, Číslo promokódu, Datum od, Položky; chybí screenshoty pro Stav, Platební metodu, Datum do (a Promokód je pojmenován „Číslo promokódu“).
- Obr. 2 je z globálního Účetnictví (bez breadcrumbu inzerenta, s firmou v kartě), Obr. 1 je z detailu inzerenta – mírně odlišné rozvržení hlavičky i obsahu karty.
- Hledání dokladu je jen odkázáno na stránku Doklady, bez vlastního screenshots.
- Počty (16 / 125 698) a stránkování 1/3 jsou mockup.


## Objednávky – Stavy (`admin/inzerenti-vap/objednavky-stavy`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-stavy · důvěryhodnost: střední (text je velmi stručný + 5 screenshotů/contact sheet; většina detailů pochází z contact sheetu, hlavní 4 stavy jsem ověřil na plných screenshotech; „Zrušená“ jen z contact sheetu)

**Shrnutí**
Stránka dokumentuje **stavy objednávky** v detailu objednávky (Účetnictví → Detail objednávky): Čeká na platbu – Online, Čeká na platbu – Proforma, Zaplacená, Zaplacená + nezaplacený dobropis a Zrušená. Stav určuje, jaké doklady a akce jsou u objednávky dostupné. Účetnictví konkrétního inzerenta se otevírá z detailu inzerenta nebo z menu Možnosti; plná dokumentace komponenty je v samostatné knize Účetnictví.


**Uživatelský průběh**
1. Admin otevře **Účetnictví → Objednávky a faktury** (nebo z detailu inzerenta / menu Možnosti) → klikne na objednávku → **Detail objednávky** se stavem.
2. **Čeká na platbu (Online):** vidí oranžový štítek Čeká na platbu, platební metodu Online převodem FIO, splatnost, souhrn; tlačítko Možnosti.
3. **Čeká na platbu (Proforma):** navíc doklad „Pro forma faktura“ + Platební údaje s variabilním symbolem, účtem, SWIFT, IBAN a QR kódem pro zaplacení.
4. **Zaplacená:** zelený štítek Zaplacená, seznam dokladů (PF, VF Originál/Převystavená 1/2, OD), Možnosti (vč. storna / převystavení / dobropisu dle dalších stránek).
5. **Zaplacená + nezaplacený dobropis:** nahoře červený pruh s částkou „K úhradě“ a QR kódem → admin vidí, že dobropis nebyl vrácen; po vrácení částky stav přejde na Zaplacená (bez pruhu).
6. **Zrušená:** červený štítek Zrušená, metadata + souhrn, bez dokladů.


**Pravidla**
- Stav objednávky určuje dostupné doklady a akce.
- **Čeká na platbu** = oranžový štítek; varianta Online vs Proforma (Proforma má vystavenou proformu + platební údaje s QR kódem a splatností).
- **Zaplacená** = zelený štítek; má PF/VF/OD a možnost storna; převystavená faktura se eviduje jako nová verze (Převystavená 1, Převystavená 2).
- **Nevrácená částka za dobropis** = objednávka zaplacená, ale částka za dobropis nevrátila → červené upozornění a „K úhradě“.
- **Zrušená** = červený štítek, bez dokladů.
- Mockupová čísla/částky jsou vzorová.


**Rozpory**
- Text u Zaplacené zmiňuje „možnost storna“ – na screenshotu není tlačítko storna vidět, je skryté v menu Možnosti.
- Text u Čeká na platbu – Proforma popisuje „vystavená proforma faktura s platebními údaji a QR kódem“ – screenshot to potvrzuje.
- Nadpisy sekcí se drobně liší (Cena celkem s DPH vs Cena celkem, Dph 21 % vs DPH 21 %).
- Obr. 4 (nezaplacený dobropis) ukazuje K úhradě 49 608,79 Kč, což je jiná částka než souhrn objednávky 9 678,79 Kč – jde o mockupovou nekonzistenci (částka dobropisu).
- Obr. 1 a 2 mají číslo objednávky 203012569, Obr. 3 a 4 CZ2030120234897.
- Chybí popis přechodů mezi stavy (kdo/kdy mění stav) – plyne z kontextu plateb a dobropisů.


## Doklady (`admin/inzerenti-vap/doklady`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/doklady · důvěryhodnost: střední (text je velmi krátký + 3 screenshoty/contact sheet; okno dokladů jsem viděl v plném rozlišení, hledání dokladu z contact sheetu a jednoho plného screenshotu)

**Shrnutí**
Stránka dokumentuje **doklady k objednávce** – proforma faktury (PF), faktury (VF) a dobropisy (OD) – a jejich okno/akce. Okno dokladu se otevírá z detailu objednávky (klikem na doklad v sekci Doklady) a nabízí Zobrazit / Stáhnout ve formátu PDF / Stáhnout ve formátu ISDOC. Dále dokumentuje **hledání dokladu** – modal „Doklad“ s polem pro hledání podle objednávky, faktury nebo dobropisu a seznamem nalezených dokladů. Účetnictví konkrétního inzerenta se otevírá z detailu inzerenta nebo z menu Možnosti; plná dokumentace komponenty je v knize Účetnictví.


**Uživatelský průběh**
1. Admin otevře **Detail objednávky** (z Účetnictví → Objednávky a faktury / z detailu inzerenta) → v sekci **Doklady** vidí odkazy na PF / VF / OD (s verzovacími štítky Originál / Převystavená N).
2. Klikne na **doklad** (např. „Pro forma faktura č. PF-203-01-2023-511“) → otevře se modal **„Doklad č. PF-203-01-2023-511“** s akcemi **Zobrazit** / **Stáhnout ve formátu PDF** / **Stáhnout ve formátu ISDOC**.
3. Zvolí akci → zobrazí/stáhne doklad; X zavře modal zpět na detail objednávky.
4. V Účetnictví → **Objednávky a faktury** použije pole **Doklad** → napíše číslo objednávky/faktury/dobropisu (např. „PF70301202351“) → zobrazí se výsledky (karty s čísly objednávek, firmou, IČO, čísly dokladů a stavem) → klik na výsledek/objednávku otevře detail objednávky.
5. V detailu objednávky/Možnosti lze provést akce nad doklady – **převystavení / dobropis** (viz stránka Převystavení a dobropis).


**Pravidla**
- Typy dokladů: **PF** (proforma faktura), **VF** (faktura / daňový doklad), **OD** (opravný daňový doklad / dobropis).
- Doklad lze zobrazit nebo stáhnout ve formátu **PDF** a **ISDOC**.
- Hledání probíhá podle objednávky, faktury nebo dobropisu (fulltext na číslo dokladu/objednávky).
- Stahování/zobrazení je jen čtení; destruktivní akce (převystavení, dobropis) jsou jinde.


**Rozpory**
- Text popisuje „seznam dokladů s číslem, datem, částkou a stavem“ v okně dokladů, ale screenshot Obr. 1 ukazuje modal akcí k jednomu dokladu (Zobrazit/PDF/ISDOC); seznam dokladů je v detailu objednávky (jen čísla a odkazy). Text je mírně nepřesný / zjednodušený.
- V hledání je vstup „PF70301202351“, ale výsledky jsou dvě objednávky bez zobrazené částky (jen čísla dokladů a stav) – text říká „Výsledek: nalezené doklady s částkami a stavem“; na screenshotu částky vidět nejsou (jen stav).
- Stránkování 1/3 je pod modálem, neuvnitř (mockup).
- Chybí popis „detailu dokladu“ jako samostatné obrazovky (modal jen nabízí akce).


## Převystavení a dobropis (`admin/inzerenti-vap/prevystaveni-a-dobropis`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/prevystaveni-a-dobropis · důvěryhodnost: střední (text + 12 screenshotů; obrazovky jsou čitelné, ale text je místy popisuje odlišně od screenshotů – viz Rozpory)

**Shrnutí**
Akce nad doklady objednávky dostupné z okna Doklady / detailu objednávky tlačítkem **Možnosti**: **Vystavit dobropis (Vrácení/Snížení částky)**, **Vystavit vrubopis (Doplatek/Zvýšení částky)** a **Převystavit fakturu (Opravit fakturační údaje)**. Stránka dokumentuje průběh převystavení faktury (porovnání původních a aktuálních fakturačních údajů, aktivace tlačítka až po změně) a vystavení dobropisu (volba odpočtu členství/ActiBonů, způsob vrácení – bankovní účet vs platební brána GoPay, potvrzení se souhrnem, výsledek s QR kódem nebo stavem vrácení). Kontext: účetnictví konkrétního inzerenta, plná dokumentace v knize Účetnictví.


**Uživatelský průběh**
1. Admin v detailu objednávky / okně Doklady otevře **Možnosti** → vybere akci: Vystavit dobropis / Vystavit vrubopis / Převystavit fakturu.
2. **Převystavení faktury:** modal porovná „Fakturační údaje na faktuře“ vs „Aktuální fakturační údaje“ (s datem aktualizace z rejstříku). Dokud se údaje neliší, je tlačítko **Převystavit fakturu** neaktivní. Odkazem **Upravit fakturační údaje** (nebo aktualizací z rejstříku) se údaje změní → tlačítko se aktivuje → klik **Převystavit fakturu** → modal „Faktura byla převystavena“ s novými údaji → Ok. (Výsledek se propíše do Dokladů – Převystavená 1, 2.)
3. **Vystavení dobropisu:** modal Vystavit dobropis → nastaví odpočet Členství a ActiBonů (input + checkbox Maximální možný odpočet) → toggle „Zároveň s dobropisem vrátíme vybranou částku“ → zvolí **Číslo účtu** (vyplní účet + kód banky, případně Uložit tento účet nebo **Vybrat z existujících účtů**) nebo **Platební brána** (GoPay – částka vrácena metodou zvolenou při platbě) → klik **Převystavit fakturu** (pokračování).
4. **Potvrzení:** „Opravdu si přejete vystavit dobropis?“ + rozpis položek (DPH, cena s DPH) + souhrn (bez DPH, DPH, celkem, k úhradě) → **Zpět** nebo **Vystavit dobropis**.
5. **Výsledek (bankovní účet):** „Dobropis byl odeslán“ + platební údaje + QR kód + K vrácení → Ok.
6. **Výsledek (platební brána GoPay):** „Dobropis byl odeslán“ → pokud částka nebyla vrácena → červený pruh „Částka nebyla vrácena“ + odkaz „Přejít do administrace Go Pay“ + K úhradě; po vrácení → tyrkysový pruh „Částka byla vrácena“ + K úhradě → Ok.
7. Zrušení: Zpět / X.


**Pravidla**
- Převystavení faktury: tlačítko **Převystavit fakturu je nedostupné, dokud se údaje nezmění**; po změně je aktivní; výsledek „Faktura byla převystavena“ s novými údaji.
- Dobropis snižuje částky: záporné hodnoty (−7 999, −1 679,79, −9 678,79, −10 000, −2 100, −12 100, −17 999, −3 779,79, −21 778,79).
- Odpočet lze omezit checkboxem **Maximální možný odpočet** (default zaškrtnuto) – jinak ruční částka.
- Vrácení částky: buď na **bankovní účet** (číslo + kód banky; lze uložit účet, nebo vybrat z existujících účtů), nebo přes **platební bránu GoPay** (částka vrácena metodou zvolenou při platbě).
- Při smazaném účtu je vyžadován **Email \*** s hláškou „Byl smazán účet musíš zadat email“.
- Dobropis odeslaný bankovním převodem → „K vrácení“ + QR kód; přes GoPay → „K úhradě“ + stav „Částka nebyla vrácena“ (s odkazem do administrace Go Pay) / „Částka byla vrácena“.
- Vrubopis (doplatek/zvýšení částky) je v menu jen pojmenován, jeho formulář na stránce není zdokumentován.


**Rozpory**
- **Obr. 8 vs text:** text popisuje „vybraný účet, banka a e-mail“, screenshot ukazuje prázdný účet a e-mail s hláškou o smazaném účtu.
- **Tlačítka dobropisu:** v kroku 1–2 dobropisového formuláře je tlačítko pojmenované „Převystavit fakturu“ (zřejmě copy chyba ze šablony převystavení), v potvrzení je „Vystavit dobropis“.
- **Potvrzení dobropisu (Obr. 9)** ukazuje „Platební brána“, i když formulář měl aktivní „Číslo účtu“ – mockup nekonzistence.
- **Částky:** K vrácení 49 608,79 Kč (Obr. 10–12) vs K úhradě −21 778,79 Kč (Obr. 9) vs souhrn objednávky 9 678,79 Kč – mockupová data.
- Text zmiňuje vrubopis jen v Možnostech, chybí jeho obrazovka.
- Překlep v podtitulu „vyrovnat se tak z odběratelem“ (správně s odběratelem).


## Výběr existujícího účtu (`admin/inzerenti-vap/vyber-existujiciho-uctu`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vyber-existujiciho-uctu · důvěryhodnost: střední (text je krátký + 3 screenshoty/contact sheet; popisky v textu jsou mírně posunuté vůči obsahu screenshotů)

**Shrnutí**
Stránka dokumentuje **výběr bankovního účtu pro vrácení částky u dobropisu**. Otevírá se z formuláře **Vystavení dobropisu** odkazem **„Vybrat z existujících účtů“**. Zobrazí se dialog „Výběr účtu“ se seznamem uložených účtů (číslo účtu, označení FIO, název banky); vybraný účet se vloží do formuláře dobropisu, kde jej lze odebrat křížkem. Kontext: účetnictví konkrétního inzerenta, plná dokumentace v knize Účetnictví.


**Uživatelský průběh**
1. Admin je ve formuláři **Vystavit dobropis (Vrácení/Snížení částky)** (viz Převystavení a dobropis), přepínač Číslo účtu aktivní.
2. Klikne na odkaz **„Vybrat z existujících účtů“** → otevře se modal **„Výběr účtu“** se seznamem uložených účtů (číslo + označení FIO / název Komerční banka).
3. Klikne na účet → účet se vloží do formuláře (Číslo účtu = 2021236548792041/2010) → lze jej odebrat křížkem ×.
4. Klikne **Pokračovat** → přechod na potvrzení dobropisu (viz Převystavení a dobropis).
5. Zrušení: X / Zpět.


**Pravidla**
- Vybírat lze jen z existujících (uložených) účtů; vybraný účet se vloží do pole Číslo účtu.
- Vybraný účet lze z formuláře odebrat křížkem (×).
- Číslo účtu se zobrazuje ve tvaru číslo/kód (2021236548792041/2010) nebo předčíslí - číslo/kód (100 - 236548792041/0100).
- Po výběru účtu je nutné pokračovat tlačítkem Pokračovat k potvrzení.


**Rozpory**
- **Popisky vs obsah screenshotů:** text oddíl „Seznam účtů“ popisuje „číslo účtu, označení (FIO) a název banky u každého účtu“ – to odpovídá Obr. 3 (modal Výběr účtu), ale Obr. 1 je prázdný formulář. Oddíl „Vybraný účet“ popisuje „číslo účtu, FIO a číslo/Kód banky (Komerční banka)“ – opět jde o řádky v modalu Obr. 3. Obr. 2 je „Vyplněný účet“ (vložený do formuláře).
- V Obr. 2 není vidět pole Kód banky (oproti Obr. 1), pravděpodobně se po vložení existujícího účtu skryje nebo je nahrazeno křížkem.
- Text zmiňuje „Vybrat z existujících účtů“ jako odkaz ve formuláři – potvrzeno na Obr. 1 a 2.


## Výpis účtu – Transakce (`admin/inzerenti-vap/vypis-uctu-transakce`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-transakce · důvěryhodnost: střední (text je stručný + 4 screenshoty/contact sheet; detail hlavní obrazovky jsem viděl v plném rozsahu, ostatní taby z contact sheetu – jsou menší, ale čitelné)

**Shrnutí**
**Výpis účtu** je druhý tab v sekci Objednávky a faktury (Účetnictví konkrétního inzerenta) a zobrazuje **výpis bankovních transakcí v administraci**. Nahoře jsou taby Objednávky a faktury / Výpis účtu a přepínač státu, dále přepínač Příchozí/Odchozí s počty, vyhledávání a záložky **Nespárované / Spárované / Ignorované** se seznamem transakcí a stránkováním. Plná dokumentace komponenty je v knize Účetnictví.


**Uživatelský průběh**
1. Admin otevře **Detail inzerenta → Objednávky a faktury** (nebo Účetnictví) → přepne tab **Výpis účtu** → zobrazí se bankovní transakce.
2. Přepne směr **Příchozí** / **Odchozí** (s počty/částkami) → seznam se přefiltruje na příchozí/odchozí platby.
3. Přepne záložku **Nespárované / Spárované / Ignorované** → zobrazí transakce v daném stavu spárování (nespárované = nepřiřazené objednávce; spárované = přiřazené objednávkám; ignorované = označené jako ignorované).
4. Použije lupu (hledání) → vyhledání transakce (bližší popis není na stránce).
5. Listuje stránkováním „1/3“.
6. Přepne zpět tab **Objednávky a faktury** → výpis objednávek (viz Objednávky – Výpis a filtry).


**Pravidla**
- Transakce se dělí na **příchozí** a **odchozí**; odchozí jsou vratky a dobropisy.
- Stav spárování: **Nespárované** (nepřiřazené objednávce), **Spárované** (přiřazené objednávkám), **Ignorované** (označené jako ignorované).
- Číselné hodnoty v hlavičce (4 552 365 / 695 vs 57 899 Kč / 695 Kč) jsou mockupová data.


**Rozpory**
- Číselné údaje v přepínači Příchozí/Odchozí jsou nekonzistentní mezi screenshoty (počty 4 552 365 / 695 vs částky 57 899 Kč / 695 Kč) – jde o mockup.
- Všechny karty jsou v mockupu identické (Dobra firma, stejné datum, účet, VS, částka).
- Text zmiňuje „filtr“ (`Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí`), na screenshotech je vidět jen lupa (hledání) a přepínač směru, nikoli samostatné tlačítko filtru.
- Chybí popis akcí nad transakcí (párování s objednávkou, označení jako ignorované) – na screenshotech nejsou vidět žádná akční tlačítka na kartě; pravděpodobně v modalu „Okna transakcí“ (odkaz na stránku Výpis účtu – Okna transakcí).
- Levá navigace na screenshotu neobsahuje „Inflera“/breadcrumb na Obr. 2–4 (jsou oříznuté) – drobnost.


## Výpis účtu – Okna transakcí (`admin/inzerenti-vap/vypis-uctu-okna-transakci`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-okna-transakci · důvěryhodnost: vysoká pro modaly samotné (13 čitelných renderovaných screenshotů + přesné texty); střední pro napojení na okolní obrazovky, protože stránka je jen výřez oken otevíraných z Výpisu účtu (`Výpis účtu – Transakce`) a plná dokumentace je v knize Účetnictví, kterou tento dossier neobsahuje.

**Shrnutí**
Sada modálních oken „Detail transakce“ otevíraných z Výpisu účtu konkrétního inzerenta (knihovna/účetnictví). Řeší životní cyklus bankovní transakce: detail nespárované transakce, vyhledání objednávky, potvrzení přiřazení platby k objednávce (včetně varování při neshodě částek), ignorování transakce, zobrazení spárované/odchozí/ignorované transakce a obnovení ignorované transakce zpět do sekce Nespárované. Všechna okna jsou overlaye nad stránkou (šedé ztmavení pozadí), nemění layout stránky.


**Uživatelský průběh**
### Nespárovaná transakce
1. Uživatel ve Výpisu účtu klikne na nespárovanou transakci → otevře se modal **Detail transakce** (stav 1, obr. 1).
2. **Větev Ignorovat:** klik **Ignorovat** → potvrzovací obrazovka „Opravdu si přejete tuto transakci ignorovat ?“ (obr. 4) → klik **Ignorovat** → success „Transakce byla úspěšně ignorována“ (obr. 7) → klik **Ok** → zavření modalu (transakce přejde mezi ignorované). Klik **Zpět** → návrat na detail transakce. Křížek kdykoli zavře modal.
3. **Větev Spárovat:** klik **Spárovat** → modal přepne na **Hledání objednávky** s prázdným inputem (obr. 2). Klik **Zpět** → návrat na detail nespárované transakce. Zavření křížkem → zavřeno.
4. Zadání hledaného výrazu (číslo objednávky / firma / IČO) → systém zobrazí seznam nalezených objednávek s částkou (obr. 3). Prázdný výsledek není vyobrazen.
5. Klik na nalezenou objednávku → potvrzovací modal **Přiřazení platby** (obr. 5). Pokud se částka transakce neshoduje s částkou objednávky, zobrazí se oranžový banner **Částky nesouhlasí** a obě částky červeně (obr. 6).
6. Uživatel zaškrtne „Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“ a klikne **Přiřadit** → success „K této objednávce byla přiřazena platba“, číslo objednávky, „Objednávka byla označena jako zaplacena a služby spuštěny“ (obr. 8) → **Ok** → zavření.
7. **Zpět** v potvrzovacím modalu → návrat na hledání/detail (přesný cíl není na screenshotu).

### Spárovaná / odchozí transakce
1. Klik na spárovanou transakci ve výpisu → modal s navázanou objednávkou (obr. 9), jen **Zavřít**.
2. Klik na odchozí transakci → modal bez objednávky (obr. 10), jen **Zavřít**.

### Ignorovaná transakce
1. Klik na ignorovanou transakci → modal s tlačítkem **Obnovit** (obr. 11).
2. Klik **Obnovit** → potv …


**Pravidla**
- Ignorovat lze podle varování jen transakce vrácené (vracíte) nebo převod prostředků ActiUnity (text na obrázku); dossier to parafrázuje jako „vrácené nebo nesedící na převod“ – viz Rozpory.
- Spárování je nevratné („AKCE JE NEVRATNÁ“), vyžaduje kontrolní checkbox; po přiřazení se objednávka označí jako zaplacena a spustí se služby.
- If částka transakce ≠ částka objednávky → oranžové upozornění „Částky nesouhlasí“ a obě částky červeně; spárování není tím blokované (tlačítko Přiřadit je vykreslené).
- Obnovení ignorované transakce přesune transakci do sekce „Nespárované“.
- Po úspěšné akci se nezavírá modal sám, ale zobrazí se success obrazovka s **Ok**.
- Zavření křížkem je dostupné ve všech stavech vč. potvrzovacích.
- Zda systém vyžaduje zaškrtnutí checkboxu před aktivací Přiřadit, není ze screenshotů jednoznačné (checkbox je nezaškrtnutý a tlačítko je vizuálně aktivní teal) – viz Rozpory.
- Ignorování i obnovení nemají v screenshotu u tlačítek žádný disabled stav.


**Rozpory**
- **Text vs obr. 4:** dossier píše „upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“; screenshot přesně: „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnity“ (včetně gramatické chyby „by si měl“).
- **Text vs obr. 6:** dossier mluví o „oranžovém upozornění (částečná úhrada)“; screenshot má oranžový banner „Částky nesouhlasí“ a částky 55 695 Kč vs 15 262 Kč.
- **Checkbox u přiřazení:** na obr. 5 i 6 je checkbox nezaškrtnutý, přesto je tlačítko Přiřadit vykreslené jako aktivní teal. Není jasné, zda je checkbox povinný (validace při kliknutí) nebo jen potvrzovací. Text „(AKCE JE NEVRATNÁ)“ je na screenshotu.
- **Překlep v checkboxu:** „zkontrolovat“ místo „zkontroloval“.
- **Mock data nekonzistentní:** „Dobra firma“ (obr. 1) vs „Dobra firma sro“ (obr. 5/6/9); odchozí transakce má typ pohybu „Okamžitá příchozí platba“; částka objednávky v souhrnu 55 695 Kč vs Obsah „PREMIUM, 50 000 AB“.
- **Chybí screenshoty:** přechod z kliknutí na řádek výsledku hledání do potvrzení; prázdný výsledek hledání; kde přesně končí Zpět z potvrzovací obrazovky; jak vypadá samotný Výpis účtu – Transakce a jeho sekce (Nespárované/Spárované/…); zda lze otevřít detail objednávky/firmy z teal odkazů.


## Uchazeči – Výpis (`admin/uchazeci/uchazeci-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-vypis · důvěryhodnost: vysoká – jeden plný screenshot celé obrazovky (`uchazeci-vypis-full.png`) potvrzuje text a ukazuje layout, navigaci i mock data.

**Shrnutí**
Výpis všech uchazečů (registrovaných uživatelů z Public), dostupný v administraci v sekci **Uchazeči**. Slouží k vyhledání konkrétního uchazeče, filtrování podle státu, řazení a otevření detailu uchazeče s taby Odpovědi, Uložené nabídky a ActiAgenti.


**Uživatelský průběh**
1. Admin klikne v levém menu na **Uchazeči** → načte se výpis uchazečů, výchozí filtr Stát = Česká Republika, stránka 1/892 (obr. 1).
2. Změna selectu **Stát** → výběr jiné země (možnosti nejsou na screenshotu) → klik na teal tlačítko s lupou → aplikuje filtr a obnoví seznam.
3. Klik na tlačítko řazení (A/Z) → otevře se dialog Řazení (detail na stránce `uchazeci-filtry-a-razeni`).
4. Klik na jméno uchazeče v řádku → otevře se **Detail uchazeče** s tabem Odpovědi (a dalšími taby Uložené nabídky, ActiAgenti).
5. Klik na `<` (neaktivní na str. 1) / `>` → přechod na předchozí/další stránku výpisu; indikátor `1 / 892`.


**Pravidla**
- Výchozí filtr státu je Česká Republika.
- Počet záznamů na stránce = 6 (na screenshotu); celkem 892 stránek (mock).
- Řazení a filtrování se ovládá ikonami v seznamu (viz `uchazeci-filtry-a-razeni`).
- Datum registrace formát `DD.MM.RRRR`; telefon formát `+420 789 456 123`.
- Klikací je jméno uchazeče (odkaz na detail), ostatní texty nejsou vizuálně odkazy.


**Rozpory**
- Dossier říká „filtr Stát (Česká Republika), vyhledávání, řazení“ – screenshot neukazuje klasické vyhledávací pole, jen lupa jako tlačítko u filtru Stát a prázdný pruh v záhlaví karty seznamu. Není jasné, zda prázdný pruh je vyhledávání, nebo jen prázdná hlavička.
- Nejsou uvedeny možnosti selectu Stát ani chování při změně (zda se aplikuje hned, nebo až lupou).
- Není popsán prázdný stav, loading, chybový stav ani počet položek na stránce (fixed 6?).
- Mock data jsou zjevně syntetická (stejný kontakt u všech řádků, duplicitní Martin Novák).


## Uchazeči – Filtry a řazení (`admin/uchazeci/uchazeci-filtry-a-razeni`)

- URL: https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-filtry-a-razeni · důvěryhodnost: vysoká – 3 čitelné screenshoty dialogů (řazení, prázdný filtr, výsledek filtru „Karel“) přesně odpovídají textu.

**Shrnutí**
Dva modální dialogy nad výpisem uchazečů v administraci: **Řazení** (výběr jednoho ze šesti způsobů seřazení) a **Filtry** (fulltextové hledání podle jména, příjmení, e-mailu nebo telefonu). Oba se otevírají ikonami v seznamu uchazečů a mění pořadí/obsah výpisu.


**Uživatelský průběh**
### Řazení
1. Na výpisu uchazečů admin klikne na ikonu řazení (A/Z se šipkami) → otevře se dialog **Řazení** (obr. 1).
2. Admin klikne na některou z 6 voleb → systém seřadí výpis podle zvoleného kritéria a dialog zavře (reakce není na screenshotu, jen předpoklad z UI bez potvrzovacího tlačítka).
3. Klik na teal X (nebo mimo) → zavření bez změny.

### Filtry
1. Na výpisu admin klikne na ikonu filtru/search → otevře se dialog **Filtry** s prázdným inputem (obr. 2).
2. Admin zadá hledaný výraz (např. `Karel`) → pod inputem se živě zobrazí odpovídající uchazeči (jméno, datum registrace, e-mail, telefon) – obr. 3.
3. Klik na řádek uchazeče → pravděpodobně přechod na Detail uchazeče (tab Odpovědi), dialog se zavře.
4. Vymazání textu → návrat k prázdnému seznamu výsledků; X → zavření dialogu.


**Pravidla**
- Řazení je single-choice z 6 možností; výchozí je dle výpisu `Datum registrace sestupně` (nejnovější první – odpovídá řazení mocku na výpisu).
- Fulltextové hledání matchuje jméno, příjmení, e-mail i telefonní číslo napříč polem; hledaný výraz `Karel` vrátil `Karel Havránek` a `Karel Lukeš`.
- Hledání je case-insensitive (odvozeno z běžného chování; screenshot ukazuje jen `Karel`).
- Formát data `DD.MM.RRRR`, telefon `+420 789 456 123`.


**Rozpory**
- Na této stránce nejsou screenshoty pozadí (výpisu), takže není vidět, která ikona přesně otevírá který dialog; na stránce `uchazeci-vypis` je vidět jen ikona řazení (A/Z) a lupa u filtru Stát.
- Není vyobrazeno, jak se dialog Zachová po kliknutí na volbu řazení (zda se sám zavře a hned překreslí výpis) ani zda je aktuálně zvolená volba nějak zvýrazněna.
- Chybí chování při bezvýsledném hledání (prázdný stav s hláškou?), minimální délka dotazu, debounce.
- Mock kontakt je opět stejný u všech uchazečů (syntetická data).


## Uchazeči – Detail – Odpovědi (`admin/uchazeci/uchazeci-detail-odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-odpovedi · důvěryhodnost: vysoká – plný screenshot (`uchazeci-odpovedi-full.png`) potvrzuje text, layout i stavy; chování ostatních stavových záložek je odkázáno na dokument Historie odpovědí (mimo tento dossier).

**Shrnutí**
První tab detailu uchazeče v administraci (**Odpovědi**) zobrazuje odpovědi uchazeče na inzeráty práce, rozdělené do stavových chipů (Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem). Oproti uživatelské Historii odpovědí v Můj účet zde administrátor jen pasivně vidí stav odpovědi – nemá akci „Jak to dopadlo?“ ani okno Stav nabídky a nemůže stav měnit.


**Uživatelský průběh**
1. Admin ve výpisu uchazečů klikne na jméno uchazeče → otevře se Detail uchazeče, výchozí tab **Odpovědi** (obr. 1), breadcrumb `Výpis - Detail`.
2. Admin vidí hlavní kartu s kontaktem a taby; může kliknout na ikonu kopírovat u telefonu/e-mailu → zkopíruje hodnotu (předpoklad z ikony).
3. Klik na stavový chip (např. **Nezpracováno (2)**) → zobrazí odpovědi v daném stavu; u Nezpracováno je hlavička `Čeká na zpracování` + hláška personalisty.
4. Klik na jiný chip (**Užší výběr (48)**, **Nevybrán (48)**, **Odmítl jsem (0)**, **Nastoupil jsem (3)**) → zobrazí karty odpovědí v daném stavu (stejné chování jako Historie odpovědí, bez administrátorské akce).
5. Přepnutí tabu **Uložené nabídky** → seznam uložených nabídek; **ActiAgenti** → uložená hledání.
6. Klik na `Výpis` v breadcrumbu → návrat na výpis uchazečů.
7. Admin nemůže stav odpovědi měnit – chybí akce „Jak to dopadlo?“ i okno Stav nabídky (rozdíl proti Můj účet → Historie odpovědí).


**Pravidla**
- Administrace je jen pro čtení odpovědí: **žádná akce „Jak to dopadlo?“**, **žádné okno Stav nabídky**, admin nemůže měnit stav odpovědi.
- Stavy odpovědi jsou fixní množina: Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem, s počty v závorce.
- Pro stav Nezpracováno platí zobrazení hlášky „Čeká na zpracování“ (čeká na personalistu).
- Karty v ostatních stavech se chovají shodně s dokumentem `Historie odpovědí` (Můj účet); tato administrační verze nepřidává akce.
- Datum u karet relativně (`Dnes`, `Včera`), starší data pravděpodobně absolutní (viz dokument Historie odpovědí).


**Rozpory**
- Text uvádí jen dvě karty odpovědí; screenshot má navíc třetí částečně viditelnou kartu `Řidič nákladního vozu — Praha` (pravděpodobně stejná jako v Uložených nabídkách).
- Chybí screenshoty stavů Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem a prázdného stavu (0 odpovědí, např. Odmítl jsem (0) je aktuálně aktivní jen jako chip).
- Není vyobrazena akce ikony kopírování (potvrzení/toast) ani chování při kliknutí na kartu odpovědi (zda je klikací).
- Dossier zmiňuje „Rozdíl proti Historii odpovědí“ s odkazem na dokument, který v batchi není – přesné uživatelské chování je mimo rozsah.


## Uchazeči – Detail – Uložené nabídky (`admin/uchazeci/uchazeci-detail-ulozene-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-ulozene-nabidky · důvěryhodnost: vysoká – plný screenshot (`uchazeci-ulozene-full.png`) potvrzuje text a ukazuje detaily karet včetně log firem.

**Shrnutí**
Druhý tab detailu uchazeče v administraci (**Uložené nabídky**) zobrazuje nabídky práce, které si uchazeč uložil. Každá nabídka je karta s názvem pozice, lokalitou, případným požadavkem na cestování, firmou, mzdou, logem firmy a relativním/absolutním datem uložení.


**Uživatelský průběh**
1. Admin na Detailu uchazeče klikne na tab **Uložené nabídky** → zobrazí se karty uložených nabídek (obr. 1).
2. Admin si prohlédne karty (pozice, místo, cestování, firma, mzda, logo, datum uložení).
3. Klik na tab **Odpovědi** → přepne na odpovědi uchazeče; klik na **ActiAgenti** → přepne na uložená hledání.
4. Klik na `Výpis` v breadcrumbu → návrat na výpis uchazečů.
5. Žádná další akce (ulovení/odstranění nabídky) zde není dostupná; případné prokliky na detail nabídky nejsou na screenshotu vidět.


**Pravidla**
- Zobrazení je read-only (žádné akce nad uloženými nabídkami).
- Datum uložení relativně (`dnes`, `včera`), starší absolutně `DD.MM.RRRR`.
- Karty se řadí od nejnověji uložené (dnes, včera, 02.03.2023) – odpovídá pořadí na screenshotu.
- Loga firem se zobrazují vpravo nahoře karty; u prostřední karty logo chybí (nebo není načtené) – viz Rozpory.


**Rozpory**
- **Duplicitní řádek `Motoran s.r.o.`** u druhé karty na screenshotu (dvě stejné řádky s ikonou budovy) – pravděpodobně chyba mocku/renderu; text uvádí jen jednu firmu.
- Dossier u druhé karty píše „cestování Německo, Belgie, Holandsko“, screenshot přesně `Vyžaduje cestování: Německo, Belgie, Holandsko`; u třetí karty text „cestování Česká Republika“, screenshot `Vyžaduje cestování: Česká Republika` (bez „Vyžaduje“ v seznamu).
- Text vyjmenovává „logem firmy“ u všech karet, ale druhá karta logo nemá (jen prázdné místo).
- Nejsou doloženy: prázdný stav, počet karet na stránce, řazení (odvozeno z dat), proklik z karty na detail nabídky, přepínání stránek.


## Uchazeči – Detail – ActiAgenti (`admin/uchazeci/uchazeci-detail-actiagenti`)

- URL: https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-actiagenti · důvěryhodnost: vysoká – plný screenshot (`uchazeci-actiagenti-full.png`) potvrzuje text a ukazuje přesný formát řádků.

**Shrnutí**
Třetí tab detailu uchazeče v administraci (**ActiAgenti**) zobrazuje uložená hledání (ActiAgenty) uchazeče – tedy profese/pozice a parametry hledání (lokalita, mzda, úvazek, typ smlouvy). Admin je vidí pasivně jako seznam bez dalších akcí.


**Uživatelský průběh**
1. Admin na Detailu uchazeče klikne na tab **ActiAgenti** → zobrazí se seznam uložených hledání uchazeče (obr. 1).
2. Admin si přečte název a parametry každého agenta (lokalita, mzda, úvazek, typ smlouvy, práce z domova).
3. Klik na tab **Odpovědi** / **Uložené nabídky** → přepnutí na jiný obsah detailu.
4. Klik na `Výpis` v breadcrumbu → návrat na výpis uchazečů.
5. Žádné akce (editace, aktivace, smazání agenta) nejsou v adminu dostupné.


**Pravidla**
- Read-only zobrazení.
- Jeden ActiAgent může obsahovat více profesí (řádek 2: 4 profese) i více typů smlouvy (`Pracovní smlouva, IČO`) a kombinaci práce z domova.
- Lokalita se může vázat na město s okruhem `+ N Km`, nebo být `Z domova`.
- Pořadí parametrů na screenshotu: lokalita → mzda → úvazek → (typ smlouvy).


**Rozpory**
- Dossier přepisuje parametry malými písmeny („Jihlava + 10 km, od 25 000 Kč, plný úvazek“); screenshot má každý segment s velkým začátečním písmenem (`Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek`) – kosmetický rozdíl.
- Chybí prázdný stav (uchazeč bez ActiAgentů), řazení, počet na stránce a jakýkoli proklik (např. na detail ActiAgenta nebo jeho výsledky).
- Není jasné, zda jde o aktivní či neaktivní agenty – žádný stavový indikátor na screenshotu není.


## Inzerce – Výpis (`admin/inzerce/inzerce-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-vypis · důvěryhodnost: vysoká – plný screenshot (`inz-vypis.png`) potvrzuje text, štítky i počty; drobná nejistota u prázdného místa/ikony oka na 4. kartě.

**Shrnutí**
Výpis inzerovaných pracovních nabídek v administraci (Admin → Inzerce). Nahoře je panel „Všechny nabídky práce“ s tlačítkem **Upravit hledání**, pod ním počet nabídek, řazení **Podle relevance** a karty nabídek se štítky (tip, Horká nabídka, Přidáno dnes/včera), logem firmy a datem přidání. Oproti Public verzi chybí hvězdička (uložení), ActiAgent a jeho stavy.


**Uživatelský průběh**
1. Admin klikne v levém menu na **Inzerce** → otevře se Výpis nabídek s panelem „Všechny nabídky práce“ (obr. 1).
2. Klik na **Upravit hledání** → otevře se formulář Hledání nabídek (stránka `inzerce-hledani`), kde admin upraví filtry; po odeslání se vrátí na výpis s výsledky.
3. Klik na **Podle relevance** → otevře se volba řazení (možnosti nejsou na této stránce vyobrazeny).
4. Klik na kartu nabídky → otevře se Detail nabídky (stránka `inzerce-detail-nabidky`, s tlačítky Předchozí / Možnosti / Další).
5. Scroll stránky → další nabídky (částka 35 697 nabídek; stránkování není na screenshotu vidět – pravděpodobně infinite scroll/načítání dalších, není doloženo).


**Pravidla**
- Rozdíl proti Public: v adminu nejsou tlačítka s ikonou hvězdy (uložení nabídky) ani ActiAgent a jeho související stavy.
- Štítky se kombinují (např. `tip` + `Horká nabídka`, `tip` + `Přidáno včera`); `Horká nabídka` a `Přidáno dnes` se na screenshotu nevyskytují společně.
- Výchozí řazení je `Podle relevance`.
- Počet nabídek je dynamický (na screenshotu 35 697; na stránce Hledání je tlačítko „Zobrazit 236 514 nabídek“ – jiný mock/kontext).


**Rozpory**
- Text popisuje štítek `tip` jako zelený a `Horká nabídka` jako fialový; na screenshotu je `tip` světle tyrkysový/modrozelený a `Horká nabídka` světle růžový štítek s fialovým plamenem/textem.
- Na 4. kartě je v levém horním rohu malá šedá ikona oka – není vysvětlená (pravděpodobně hover/„zobrazit“ prvek nebo artefakt screenshotu).
- Není vidět stránkování ani „načíst další“, přestože je 35 697 nabídek.
- Nejsou vyobrazeny možnosti řazení „Podle relevance“, prázdný stav ani stav načítání.
- Mock počty jsou nekonzistentní mezi stránkami (35 697 zde vs 236 514 na Hledání).


## Inzerce – Hledání (`admin/inzerce/inzerce-hledani`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-hledani · důvěryhodnost: vysoká – jeden čitelný screenshot celého modálního formuláře (`inz-hledani.png`) + přesný text; oprávnění a chování při odeslání jsou popsány jen rámcově.

**Shrnutí**
Formulář hledání pracovních nabídek v administraci (Admin → Inzerce → Upravit hledání). Chová se stejně jako hledání na Public (profese/obory, klíčové slovo, inzerent, lokalita/mapa, minimální mzda, úvazek, další filtry), ale **není zde** „Uložené hledání“ ani „ActiAgent“. Dole je tlačítko „Zobrazit 236 514 nabídek“, které výsledky zobrazí ve výpisu.


**Uživatelský průběh**
1. Admin na Výpisu inzerce klikne na **Upravit hledání** → otevře se overlay **Hledání** (obr. 1) s přednastavenými/aktuálními filtry.
2. **Jakou hledám práci:** klik do pole → výběr profesí/oborů (našeptávač/slovník); případně klik na chip `Klíčové slovo` nebo `Inzerent` → rozvine se zadání klíčového slova / výběr inzerenta (obsah chipů není na screenshotu).
3. **Kde hledám práci:** klik do pole → výběr lokality; klik na ikonu cíle → výběr na mapě / aktuální poloha.
4. **Mzda a úvazek:** klik na pill minimální mzdy (single-choice, výchozí `Nezáleží`) + volba měny `CZK` a období `Měsíc`; volba radio úvazku (`Nezáleží` / `Plný úvazek` / `Zkrácený úvazek/Brigáda`).
5. **Další filtry:** klik na chipy `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta` → rozbalí se výběr hodnot daného filtru (nevyobrazeno).
6. Klik na **Zobrazit 236 514 nabídek** → aplikace přejde na Výpis nabídek s výsledky odpovídajícími filtrům (stránka `inzerce-vypis`). Počet na tlačítku je živě vázaný na filtry (dle textu Public chování).
7. Klik na teal X → zavření bez aplikace (pravděpodobně návrat na výpis s původními filtry).


**Pravidla**
- Chování shodné s Public hledáním; záměrně chybí `Uložené hledání` a `ActiAgent` (a jeho stavy).
- Minimální mzda je single-choice (None = `Nezáleží`).
- Pracovní úvazek je single-choice radio (výchozí `Nezáleží`).
- Počet v CTA tlačítku se mění podle aktuálně zvolených filtrů (236 514 v mocku).
- Měna je omezena na `CZK` (select), období `Měsíc` (select).


**Rozpory**
- Text říká „Pracovní úvazek (Nezáleží, Plný úvazek, Zkrácený úvazek/Brigáda)“ – na screenshotu jsou to radio tlačítka, potvrzeno.
- Text zmiňuje „výběr na mapě“ – na screenshotu je jen ikona cíle (zaměřovač) vedle lupy; mapa samotná není vyobrazena.
- Nejsou vyobrazeny rozbalené filtry `Klíčové slovo`, `Inzerent`, `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta` – neznáme jejich hodnoty ani validace.
- Chybí chování při nevyplnění (odeslání prázdného hledání), minimální délka klíčového slova, chování při 0 výsledcích, a zda se filtry pamatují mezi otevřeními.
- Počet 236 514 je v rozporu s 35 697 na Výpisu (mock data).


## Inzerce – Detail nabídky (`admin/inzerce/inzerce-detail-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-detail-nabidky · důvěryhodnost: střední – text je detailní, ale jediný screenshot (`inz-detail.png`) je **starší** (okno starého prohlížeče „A Web Page“ s URL `http://www.actijobs.cz`, mobilní/narrow šířka). Některé prvky (tlačítko „Další nabídky inzerenta“ vs nový tab Inzerenti → Nabídky) se liší od popsaného nového chování.

**Shrnutí**
Detail inzerované pracovní nabídky v administraci (Admin → Inzerce → klik na nabídku). Zobrazuje název pozice, firmu/inzerenta (KFC / Amrest a.s., přímý zaměstnavatel), štítky inzerenta (počet inzercí a nahlášení) a ikony způsobu odpovědi (telefon, chat), dále strukturované údaje o pozici (typ práce, místo, plat, úvazek, smluvní vztah, směnnost, vhodné pro, ubytování, zařazení), znalosti a zkušenosti, benefity, popis nabídky, inzerenta a kontakt a další nabídky inzerenta. Dole navigace Předchozí / Možnosti / Další.


**Uživatelský průběh**
1. Admin ve Výpisu inzerce klikne na kartu nabídky → otevře se **Detail nabídky** (obr. 1).
2. Admin prohlíží údaje; klik na název inzerenta (KFC / Amrest a.s.) → přechod na detail inzerenta v adminu (dle textu).
3. Klik na štítek/ikony telefonu a chatu vysvětluje, jak lze na inzerci odpovědět (nejde o akci admina, jen indikace; dle textu).
4. Červený štítek `2 inzerce / 60 nahlášení` = počet nabídek a nahlášení inzerenta.
5. Klik na **Možnosti** → otevře se menu Možnosti (Odpovědi, Historie nahlášení, Zablokovat / Odblokovat – stránka `inzerce-moznosti`).
6. Klik na **Předchozí** / **Další** → přechod na předchozí/následující nabídku ve výpisu (detail se překreslí).
7. Klik na **Další nabídky inzerenta** (starší varianta) / tab Inzerenti → Nabídky (nová varianta) → seznam dalších nabídek téhož inzerenta.
8. Klik na X → zavření detailu, návrat na výpis.


**Pravidla**
- Admin varianta: bez ukládání nabídky (hvězda) a bez tlačítka tří teček vedle hvězdy.
- Štítek s fialovou ikonou telefonu a chatu indikuje, jak lze na inzerci odpovědět (telefon / chat).
- Červený štítek udává počet inzercí a nahlášení inzerenta (`2 inzerce / 60 nahlášení`).
- Klik na inzerenta vede na detail inzerenta v adminu; další nabídky inzerenta jsou dnes tab `Inzerenti → Nabídky`.
- Ikony/checkboxy benefitů jsou v screenshotu duplikované (mock chyba) – reálně jde o seznam benefitů.


**Rozpory**
- **Starší screenshot vs novější text:** text popisuje nové chování (Další nabídky inzerenta = nový tab `Inzerenti → Nabídky`, klik na inzerenta → detail inzerenta v adminu); screenshot má tlačítko `Další nabídky inzerenta` a staré okno prohlížeče.
- **Duplicita benefitů** na screenshotu (13.plat, Auto i pro soukromé účely, Příspěvek na sport vykreslené 2×).
- Text zmiňuje „červený štítek 2 inzerce / 60 nahlášení a ikony telefonu a chatu“ – na screenshotu jsou ikony v samostatných fialových čtvercích vedle červeného štítku, potvrzeno.
- Není vyobrazeno nové umístění „dalších nabídek inzerenta“ v tabu Inzerenti → Nabídky, ani detail inzerenta po kliknutí na KFC.
- Chybí chování při chybějícím kontaktu/benefitu, délka popisu, zda jsou Předchozí/Další vázány na aktuální filtrovaný výpis, a přesný vzhled nového (širokého) admin layoutu této stránky.


## Inzerce – Možnosti (`admin/inzerce/inzerce-moznosti`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-moznosti · důvěryhodnost: vysoká – 2 čitelné screenshoty modalu (varianta Zablokovat / Odblokovat) přesně odpovídají textu.

**Shrnutí**
Menu **Možnosti** se otevírá v Detailu nabídky (tlačítko „••• Možnosti“ v dolní liště). Obsahuje tři položky: **Odpovědi** (s počtem neposouzených odpovědí), **Historie nahlášení** (s počtem inzercí a nahlášení inzerenta) a **Zablokovat** (nebo u zablokované nabídky **Odblokovat**). Odpovědi a Historie nahlášení se otevírají v novém tabu s vybranou nabídkou.


**Uživatelský průběh**
1. Admin v Detailu nabídky klikne na tlačítko **Možnosti** (dole mezi Předchozí a Další) → otevře se modal **Možnosti** (obr. 1 nebo 2 podle stavu nabídky).
2. Klik na **Odpovědi** (štítek `56 neposouzených`) → otevře se stránka Odpovědi v **novém tabu** s vybranou nabídkou (viz `inzerce-odpovedi`), přičemž výchozí stav filtru je neposouzené odpovědi.
3. Klik na **Historie nahlášení** (štítek `2 inzerce / 60 nahlášení`) → otevře se Historie nahlášení v **novém tabu** s vybranou nabídkou (viz `inzerce-historie-nahlaseni`).
4. Klik na **Zablokovat** → otevře se proces blokace nabídky (viz `inzerce-zablokovat-nabidku`); u již zablokované nabídky klik na **Odblokovat** → otevře se odblokování (viz `inzerce-odblokovat-nabidku`).
5. Klik na teal X (nebo mimo) → zavření modalu a návrat na Detail nabídky.


**Pravidla**
- Počet v badge `Odpovědi` = počet neposouzených odpovědí (čekajících na posouzení); na mocku 56.
- Badge `Historie nahlášení` = `X inzerce / Y nahlášení` inzerenta; na mocku `2 inzerce / 60 nahlášení`.
- Položka blokace je podmíněná stavem nabídky: nezablokovaná → `Zablokovat`, zablokovaná → `Odblokovat`.
- Odpovědi a Historie nahlášení se otevírají v novém tabu (nikoli v modalu) s předvybranou nabídkou.


**Rozpory**
- Text popisuje štítek `56 neposouzených` jako **červený**; na screenshotu je tmavě purpurový/plum (mauve). Obsahově jde o stejný prvek.
- Chybí screenshot samotné stránky `Inzerce – Odblokovat nabídku` (je pouze odkazovaná; v batchi není).
- Není vyobrazeno chování při kliknutí na položky (zda se modal zavře před otevřením nového tabu) ani klávesové zkratky.
- Není jasné, zda se počty v badge aktualizují živě, nebo při otevření modalu.


## Inzerce – Odpovědi (`admin/inzerce/inzerce-odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odpovedi · důvěryhodnost: vysoká pro obsah a filtry (čitelný screenshot `inz-odpovedi.png`), ale screenshot je ze **staršího admin layoutu** (levé menu Dashboard / Inzerenti / Inzerce / Editace / Uživatelé; breadcrumb „Inzerenti - Detail inzerenta - Odpovědi“) než nový layout na Výpisu, a mock počty jsou vnitřně nekonzistentní (3 uchazeči vs 4 neposouzené).

**Shrnutí**
Stránka **Odpovědi** zobrazuje odpovědi uchazečů na konkrétní inzerovanou nabídku. Otevírá se z menu Možnosti v Detailu nabídky v novém tabu s vybranou nabídkou; výchozí stav je **Neposouzené**. Nahoře jsou filtry Nabídka (výběr inzerátu) a Termín inzerce, pod nimi stavové chipy s počty odpovědí (Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí) a seznam uchazečů s datem a časem odpovědi (případně počtem příloh).


**Uživatelský průběh**
1. V Detailu nabídky admin klikne na **Možnosti → Odpovědi** → otevře se nový tab se stránkou Odpovědi, předvybraná je konkrétní nabídka (v screenshotu `Obchodní zástupce, Ferencova 156/48, Jihlava, Pizza Hut`), výchozí chip **Neposouzení**.
2. Admin může kliknout na **Náhled nabídky** → otevře náhled inzerátu (pravděpodobně Public detail).
3. Změna selectu **Nabídka** → výběr jiné nabídky → přenačte odpovědi pro jinou nabídku; X vymaže výběr.
4. Změna **Termín inzerce** (rozsah/data od–do, v mocku `od 25.11.2018 07:42`, pod ním jméno `Karolina Nováková`) → filtruje odpovědi podle data/období inzerce; X vymaže filtr.
5. Klik na stavový chip (`Předvybraní`, `Užší výběr`, `Vybraní`, `Zamítnutí`) → zobrazí odpovědi v daném stavu.
6. Klik na řádek uchazeče → otevře se detail odpovědi uchazeče (na screenshotu není zachyceno).
7. Nový tab s vybranou nabídkou – uživatel se může vrátit na původní tab s detailem nabídky.


**Pravidla**
- Výchozí stav po otevření z menu Možnosti = neposouzené odpovědi (text: „zobrazí se v novém tabu s vybranou nabídkou ve stavu neposouzení“).
- Stavy odpovědí na inzerát (admin pohled): Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí – liší se od stavů v Můj účet (Nezpracováno / Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem) – jde o pohled firmy/inzerce vs uchazeče.
- Přílohy se zobrazují jako badge s počtem (`2 přílohy`).
- Filtry Nabídka a Termín inzerce lze vymazat tlačítkem X.
- Mock nekonzistence: nad seznamem `3 Uchazeči`, chip `Neposouzení (4)`, seznam obsahuje 3 řádky.


**Rozpory**
- **Starší layout screenshots:** screenshot má levé menu `Dashboard, Inzerenti, Inzerce, Editace, Uživatelé` a breadcrumb pod Inzerenty; text popisuje otevření z `Možnosti` v Detailu nabídky. Nový layout (s Uchazeči, Účetnictvím, Tikety…) zde není.
- **Počty:** `3 Uchazeči` vs `Neposouzení (4)`; rovněž všechny ostatní stavy mají v mocku stejné číslo 48.
- Text říká „Otevírá se z menu Možnosti a zobrazí se v novém tabu s vybranou nabídkou ve stavu neposouzení“ – screenshot potvrzuje aktivní chip Neposouzení (4).
- Není vyobrazena akce po kliknutí na řádek uchazeče (detail odpovědi, přechod na detail uchazeče, změna stavu, poznámky), ani možnost hromadných akcí.
- Není vyobrazen prázdný stav, stránkování (3 řádky), ani chování filtru Termín inzerce (rozsah od–do?).


## Inzerce – Historie nahlášení (`admin/inzerce/inzerce-historie-nahlaseni`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-historie-nahlaseni · důvěryhodnost: střední – text i screenshot (`inz-historie.png`) jsou čitelné, ale screenshot je starší admin layout (levé menu Dashboard / Tikety / Firmy / Inzerce / Uživatelé; breadcrumb „Inzerenti - Detail inzerenta - Nabídky - Historie nahlášení“), datumy v textu se liší od screenshotu a mock obsahuje vnitřní nejasnosti (25.11. vs 26./27.11.).

**Shrnutí**
Stránka **Historie nahlášení** inzerentního profilu (inzerenta) pro vybranou nabídku. Otevírá se z menu Možnosti v Detailu nabídky v novém tabu s vybranou nabídkou a jejími nahlášeními. Zobrazuje inzerenta, profil a celkový počet nahlášení (60), seznam nahlášení seskupených/počítaných po nabídkách (`#0000001` → 59 nahlášení, `#0000006` → 1 nahlášení) s datem nahlášení, jeho autorem a barevným štítkem data stavu (zelený vs červený), dole stránkování 1/3.


**Uživatelský průběh**
1. V Detailu nabídky admin klikne na **Možnosti → Historie nahlášení** (štítek `2 inzerce / 60 nahlášení`) → otevře se nový tab s Historií nahlášení vybrané nabídky (obr. 1).
2. Admin vidí souhrn inzerenta (`Amrest a.s.`), profil (`Amrest`) a celkový počet nahlášení (`60`).
3. Prochází záznamy nahlášení: číslo nabídky/ID (`#0000001`, `#0000006`), datum nahlášení (`25.11.2018 08:25`), autora nahlášení (`Lukáš Mára`, `Erik Ibolya`), počet nahlášení (`59 nahlášení`, `1 nahlášení`) a barevný štítek s datem posledního stavu/vyřešení (`26.11.2018 - 08:26` zeleně, `27.11.2018 - 08:26` červeně).
4. Klik na `→` → další stránka historie (`2/3`, `3/3`); `←` na str. 1 neaktivní.
5. Klik na breadcrumb (Inzerenti / Detail inzerenta / Nabídky) → navigace zpět na související části adminu (starší struktura).
6. Zavření tabu → návrat na Detail nabídky.


**Pravidla**
- Barevný štítek odlišuje datum podle stavu nahlášení: zelený = příznivý/vyřešený stav (fajfka), červený = negativní/zamítnutý stav (zákaz).
- Celkový počet nahlášení inzerenta (60) = součet počtů u záznamů na všech stránkách (na str. 1: 59 + 1 = 60).
- Nahlášení se zobrazují agregovaně po nabídce/ID s počtem nahlášení a autorem posledního/každého nahlášení.
- Stránkování po 2 záznamech na stránce (na screenshotu 2 řádky, celkem 3 stránky).
- Vše je read-only.


**Rozpory**
- **Datumy:** dossier u záznamu #0000001 uvádí „zelený štítek s datem 26.11.2018 08:26“ a u #0000006 „červený štítek s datem 27.11.2018 08:26“ (souhlasí se štítky na screenshotu), ale hlavní řádek data nahlášení je na screenshotu u obou `25.11.2018 08:25` (text ho neuvádí).
- **Starší admin layout:** screenshot má aktivní položku `Firmy` a menu bez Uchazečů/Účetnictví/Tiketů (verze se liší i od `inz-odpovedi`, kde je aktivní Inzerenti + Editace).
- **Nejednoznačný význam barevného štítku:** text jen říká „odlišují datum podle stavu nahlášení“ – přesný stav (vyřešeno/zamítnuto/ověřeno) není popsán, jen ikony fajfka vs zákaz.
- **Agregace:** není jasné, zda `#0000001` je ID nabídky nebo ID nahlášení; počty 59 a 1 naznačují agregaci po nabídce.
- Chybí neaktivní/prázdný stav, chování kliknutí na záznam (detail nahlášení?), a vysvětlení, kdo je `Lukáš Mára` / `Erik Ibolya` (uchazeč, který nahlásil, nebo admin, který vyřešil).


## Inzerce – Zablokovat nabídku (`admin/inzerce/inzerce-zablokovat-nabidku`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-zablokovat-nabidku · důvěryhodnost: vysoká – 9 čitelných screenshotů celého wizardu (2 větve × formulář → potvrzení nezaškrtnuté → potvrzení zaškrtnuté → výsledek) přesně pokrývá text; drobné textové odchylky (viz Rozpory).

**Shrnutí**
Proces blokace nabídky otevíraný z menu Možnosti v Detailu nabídky (modal „Zablokovat nabídku“). Má dvě větve: **běžné zablokování** (s možností pozdějšího odblokování) a **zablokování bez možnosti odblokování = smazání** (checkbox); v obou se zadává důvod blokace, poté následuje potvrzovací obrazovka se zaškrtávacím potvrzením (bez něj je tlačítko Zablokovat neaktivní) a výsledná success obrazovka. Inzerent dostane informační e-mail.


**Uživatelský průběh**
1. Admin v Detailu nabídky otevře **Možnosti** → klik **Zablokovat** → modal **Zablokovat nabídku** – formulář (obr. 1).
2. Admin vyplní `Důvod blokace` (např. `Opakované vulgarity v nabídce.`) (obr. 2).
3. **Větev A (běžná blokace):** checkbox `Bez možnosti odblokování (smazat)` nechá nezaškrtnutý → klik **Pokračovat** → potvrzovací obrazovka (obr. 3).
4. **Větev B (smazání):** admin zaškrtne `Bez možnosti odblokování (smazat)` → zobrazí se oranžové upozornění o informování firmy, přesunu do koše a smazání po 30 dnech; label se změní na `Důvod smazání` (obr. 6) → klik **Pokračovat** → potvrzovací obrazovka se silnějším textem „…bez možnosti odblokování (smazání) ?“ a checkboxem „…(smazat) nabídku a chápu, že je akce nevratná“ (obr. 7).
5. Na potvrzovací obrazovce je tlačítko **Zablokovat** neaktivní (světle růžové, disabled), dokud admin nezaškrtne potvrzovací checkbox (obr. 3 → obr. 4, resp. obr. 7 → obr. 8).
6. **Zpět** na potvrzovací obrazovce → návrat na formulář (pravděpodobně se zachovaným důvodem); **Zpět** na formuláři → návrat do Detailu nabídky / Možností.
7. Po zaškrtnutí checkboxu se aktivuje tlačítko **Zablokovat** (výrazná červeno-salmon barva) → klik → success obrazovka (obr. 5 u větve A: `Tato nabídka byla úspěšně zablokována`; obr. 9 u větve B: `Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazaní) ?`).
8. Klik **Ok** → zavření modalu, nabídka je zablokovaná (v menu Možnosti se místo `Zablokovat` zobrazí `Odblokovat`); v větvi B je nabídka přesunuta do koše a po 30 dnech automaticky smazána.
9. Kdykoli lze modal zavřít teal X vpravo nahoře.


**Pravidla**
- Bez zaškrtnutí potvrzovacího checkboxu zůstává tlačítko **Zablokovat neaktivní** (disabled, světle růžová) – nelze akci dokončit.
- Po zaškrtnutí se tlačítko aktivuje (sytě červené/salmon).
- Červený text `Bude odeslán informační email` = inzerent dostane informaci o zablokování.
- Oranžové upozornění u větve B vysvětluje nevratné smazání: firma bude informována, nabídka se přesune do koše a po 30 dnech bude automaticky smazána; bez možnosti zažádat o odblokování.
- Žluté/oranžové orámování potvrzovacího checkboxu + oranžová výstražná ikona = vizuální zdůraznění povinného potvrzení.
- Větev B mění label pole z `Důvod blokace` na `Důvod smazání` a text potvrzení i výsledku.
- Po úspěchu se v menu Možnosti nabídky objeví `Odblokovat` místo `Zablokovat` (viz stránka `inzerce-moznosti`).
- Délka důvodu ani validace prázdného pole nejsou na screenshotu vidět (tlačítko Pokračovat je aktivní i při prázdné textarea na obr. 1).


**Rozpory**
- **Výsledek větve B:** dossier píše „Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazání).“; screenshot má `(smazaní) ?` (překlep a otazník navíc).
- **Popisek „žluté potvrzení“:** na screenshotu je checkbox s oranžovým rámečkem a oranžovým textem (ne žluté pozadí) + oranžová výstražná ikona; obsahově shodné.
- **Validace důvodu:** není vidět, zda je důvod povinný – na obr. 1 je tlačítko Pokračovat teal aktivní i s prázdnou textareou; není vyobrazen chybový stav.
- **Chování Zpět:** není vyobrazeno, zda se vrací s zachovaným rozpracovaným důvodem nebo prázdný.
- **Firma `xyz sro`** v oranžovém upozornění je zřejmě placeholder/mock; reálně se dosadí název firmy inzerenta.
- Chybí navazující obrazovka `Inzerce – Odblokovat nabídku` (odkazovaná, není v batchi).


## Inzerce – Odblokovat nabídku (`admin/inzerce/inzerce-odblokovat-nabidku`)

- URL: https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odblokovat-nabidku · důvěryhodnost: vysoká – text přesně popisuje tři stavy, které odpovídají třem přiloženým screenshotům (modal před potvrzením, potvrzený, výsledek); jediná drobnost je barevné označení potvrzení (text „žluté“, screenshot oranžové).

**Shrnutí**
Modální okno **„Odblokovat nabídku“**, kterým administrátor ručně odblokuje (obnoví) dříve zablokovanou inzerátovou nabídku. Otevírá se z menu **Možnosti** u zablokované nabídky. Slouží jako záchranná cesta pro případy, kdy uživatel nešel standardním systémem odblokování a nezažádal o odblokování; pokud k odblokování existuje nevyřízený tiket, místo tohoto okna se otevře detail tiketu v novém tabu. Výsledkem je potvrzení „Tato nabídka byla úspěšně odblokována.“


**Uživatelský průběh**
1. Admin otevře zablokovanou nabídku → otevře menu **Možnosti** → zvolí položku pro odblokování nabídky (text stránky neuvádí přesný label položky v menu Možnosti; viz stránka Inzerce – Možnosti).
2. **Větev s nevyřízeným tiketem:** systém zjistí existující nevyřízený tiket k odblokování → místo modalu „Odblokovat nabídku“ otevře **detail tiketu v novém tabu** → admin pokračuje v systému odblokování / tiketu.
3. **Větev bez tiketu (běžné použití):** systém otevře modal „Odblokovat nabídku“ s nezaškrtnutým potvrzením → tlačítko **Odblokovat je neaktivní**.
4. Admin klikne na „Zpět“ nebo × → modal se zavře bez změny (nabídka zůstane zablokovaná).
5. Admin zaškrtne **„Potvrzuji, že chci obnovit nabídku“** → systém zpřístupní tlačítko **Odblokovat** (aktivní teal).
6. Admin klikne **Odblokovat** → systém nabídku obnoví (odblokuje) → zobrazí výsledkový stav s fajfkou a textem „Tato nabídka byla úspěšně odblokována“ + název nabídky.
7. Admin klikne **Ok** → modal se zavře, nabídka je odblokovaná (text stránky neuvádí, zda se stav projeví v seznamu/ detailu okamžitě).


**Pravidla**
- **Gate potvrzení:** bez zaškrtnutého „Potvrzuji, že chci obnovit nabídku“ nelze tlačítko Odblokovat použít.
- **Tiketová logika:** pokud k odblokování existuje nevyřízený tiket, okno se vůbec neotevírá – otevírá se detail tiketu v novém tabu.
- **Použití jen mimo standardní postup:** „Kdy se používá: pouze pokud uživatel nešel přes systém odblokování a nezažádal o odblokování.“
- Po úspěchu se zobrazí potvrzovací hláška s názvem nabídky; ireverzibilita/audit nejsou popsány.


**Rozpory**
- Text sám v úvodu uvádí, že okno se otevírá „z menu Možnosti“, ale přesný název položky menu není na této stránce (je na stránce Inzerce – Možnosti).
- Text nazývá potvrzení „žluté“, na screenshotu je oranžový/amber label a checkbox (text i rámeček oranžové), po zaškrtnutí text ztmavne.
- Není popsáno, co přesně dělá „přes systém odblokování“ uživatele (kdo žádá o odblokování a kde) – jen odkaz na tiket.
- Není popsán audit/log ani zda se po odblokování mění jen stav nabídky nebo i něco dalšího.


## Objednávky – Výpis a filtry (`admin/ucetnictvi/objednavky-vypis-a-filtry`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-vypis-a-filtry · důvěryhodnost: střední – text stručně popisuje výpis, filtr i okno filtrů, ale screenshoty pokrývají jen část filtrů (chybí Stav, Platební metoda, Datum do a rozcestník filtrů) a dvě sady screenshotů jsou z různých iterací (2026-11 starší modaly vs 2026-12 nový výpis); screenshot „s vybraným filtrem“ navíc nekonzistentně mění stav karet a počet objednávek.

**Shrnutí**
Administrativní přehled **objednávek a faktur** v sekci Účetnictví. Nahoře jsou taby **Objednávky a faktury** / **Výpis účtu**, přepínač státu (Slovensko), vyhledávání **Doklad** („Objednávka, faktura, dobropis atp.“), počet objednávek, přepínač zobrazení, řazení a filtr. Každá karta objednávky nese číslo objednávky, firmu a IČO, částku, čísla dokladů (PF/VF/OD) a stavovou značku. Stránka dokumentuje i okno filtrů s poli Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky (členství a ActiBony) a Promokód.


**Uživatelský průběh**
1. Admin otevře **Účetnictví → Objednávky a faktury** → systém načte výpis objednávek (karty + počet + stránkování).
2. Admin přepne stát přes kartu s vlajkou „Slovensko“ → rozbalí se výběr země → systém filtruje výpis podle země (v ukázce Slovensko).
3. Admin zapíše do pole **Doklad** číslo objednávky, faktury nebo dobropisu → otevře se hledání dokladů (viz stránka Doklady – modal „Doklad“).
4. Admin klikne na ikonu **trychtýř** → otevře se rozcestník/okno filtrů (na stránce není jeho screenshot) → vybere filtr:
   - Stát → radio Všechny státy / Česká Republika / Slovensko.
   - Firma/IČO → textové pole pro zadání firmy nebo IČO.
   - Stav → výběr stavu (bez screenshotu; hodnoty viz stránka Objednávky – Stavy: Čeká na platbu, Zaplacená, Zrušená, …).
   - Platební metoda → výběr metody (bez screenshotu).
   - Datum od / Datum do → kalendářní výběr data s tlačítkem Vybrat (screenshot jen pro Datum od).
   - Položky → zaškrtání členství (SOLO, CLASSIC, VIP, VIP PLUS, VIP MAX) a/nebo balíčků ActiBonů (10 000, 20 000, 30 000, 50 000 AB), potvrzení tlačítkem **Vybrat**.
   - Promokód (modal „Číslo promokódu“) → zadání čísla promokódu.
5. Po potvrzení filtru systém zobrazí aktivní filtr jako chip nad seznamem (ukázka **Zaplacená ×**), zužuje výsledek a chip lze křížkem odebrat → výpis se vrátí k nefiltrovanému stavu.
6. Ikona mřížky přepne zobrazení (karty vs. jiný layout – bez detailu), ikona **A Z** přepne řazení, šipky stránkování listují (1/3).
7. Klik na kartu objednávky → detail objednávky (viz stránky Objednávky – Stavy).


**Pravidla**
- Filtry se kombinují a aktivní filtr se zobrazuje jako odnímatelný chip nad seznamem.
- Datum se vybírá z kalendáře tlačítkem **Vybrat** (ne přímým zadáním textu).
- Položky filtr umožňuje vybrat více najednou (checkboxy) a potvrdit tlačítkem Vybrat.
- Stavy objednávek a jejich dostupné doklady/akce řeší stránka Objednávky – Stavy.
- Nejsou popsány limity počtu výsledků, chování prázdného výsledku ani validace rozsahu Datum od/do.


**Rozpory**
- **Chybějící screenshoty filtrů**: text vyjmenovává Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky a Promokód; screenshoty pokrývají jen Stát, Firma/IČO, Číslo promokódu, Datum od a Položky. Chybí rozcestník filtrů, Stav, Platební metoda a Datum do.
- **Starší vs novější sada**: modaly filtrů jsou z 2026-11 (bez viditelného sidebaru z nové verze), výpis z 2026-12 (nová verze sidebaru). Nelze ověřit, zda se modaly v nové verzi změnily.
- **Nekonzistentní screenshot filtru**: po aplikaci filtru „Zaplacená“ se počet objednávek nezměnil (125 698) a změnily se stavy karet; text přitom tvrdí „zúžený výsledek“.
- Text uvádí „přepínač zobrazení, řazení a filtr“ – ikony na screenshotu nejsou textově popsány; předpoklad mřížka / A–Z / trychtýř.
- Není popsán vzhled a chování nabídky při přepnutí zobrazení (seznam vs. karty) ani řazení.
- Text „u specifických firem“ apod. patří k promokódům, ne sem.


## Objednávky – Stavy (`admin/ucetnictvi/objednavky-stavy`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-stavy · důvěryhodnost: vysoká – každý z pěti stavů má vlastní screenshot detailu objednávky a text je s nimi v souladu; drobný rozdíl je u „Zaplacená“ (text zmiňuje „možnost storna“, která není na screenshotu přímo vidět) a v tom, že obr. 4 přidává k objednávce horní alert box s platebními údaji.

**Shrnutí**
Přehled **stavů objednávky** v detailu objednávky v admin sekci Účetnictví. Stav určuje, jaké doklady a akce jsou u objednávky dostupné. Stránka ukazuje pět stavů: Čeká na platbu – Online, Čeká na platbu – Proforma, Zaplacená, Zaplacená + nezaplacený dobropis a Zrušená.


**Uživatelský průběh**
1. Admin otevře objednávku z výpisu (viz Objednávky – Výpis a filtry) → systém zobrazí detail objednávky s aktuálním stavem.
2. Systém podle stavu a platební metody zobrazí dostupné sekce:
   - Čeká na platbu (Online převodem FIO) → bez dokladů a platebních údajů; dostupné Možnosti.
   - Čeká na platbu (Bankovním převodem - Pro forma faktura) → sekce Doklady s odkazem na Pro forma fakturu + Platební údaje s QR kódem.
   - Zaplacená → Doklady se štítky Originál / Převystavená 1 / Převystavená 2 + Opravný daňový doklad; Možnosti (text zmiňuje možnost storna).
   - Zaplacená + nezaplacený dobropis → nad objednávkou červený alert s výzvou k úhradě a platebními údaji + QR, stav nese oba štítky; Doklady obsahují i OD; Možnosti.
   - Zrušená → jen datum, stav, fakturační údaje a souhrn; Možnosti.
3. Klik na odkaz dokladu (např. „Pro forma faktura 40825215697“ nebo „Pro forma faktura č. PF-203-01-2023-511“) → otevře se okno/akce dokladu (viz stránka Doklady, převystavení/dobropis).
4. Klik na **Možnosti** → otevře se nabídka akcí (viz Převystavení a dobropis: Vystavit dobropis, Vystavit vrubopis, Převystavit fakturu; text u Zaplacené zmiňuje i storno).
5. U Zaplacené s nezaplaceným dobropisem je uživatel informován, že částka 49 608,79 Kč nebyla vrácena a má být uhrazena.


**Pravidla**
- Stav objednávky řídí, jaké doklady a akce jsou dostupné (text úvodu).
- **Čeká na platbu** – oranžový štítek; dvě varianty podle platební metody: online (bez dokladů) vs. proforma (vystavená proforma faktura s platebními údaji a QR kódem).
- **Zaplacená** – zelený štítek, doklady PF/VF a možnost storna.
- **Zaplacená + nezaplacený dobropis** – objednávka je zaplacená, ale částka za dobropis nebyla vrácena → zobrazuje se červené upozornění „Nevrácená částka za dobropis“ a částka K úhradě.
- **Zrušená** – červený štítek; bez dokladů a platebních údajů.
- Částky a DPH: ukázka DPH 21 %, součet položek = cena bez DPH, DPH dopočtena, cena celkem = bez DPH + DPH (u 7 999 Kč je DPH 1 679,79 Kč, celkem 9 678,79 Kč).


**Rozpory**
- Text u **Zaplacené** zmiňuje „možnost storna“, ale žádný screenshot storno neukazuje; nabídka Možností není na této stránce vyfocená (je na stránce Převystavení a dobropis a obsahuje dobropis/vrubopis/převystavení).
- Detail objednávky na obr. 3/4 používá jiný formát čísla (CZ2030120234897) než obr. 1/2/5 (203012569) – ukázková data.
- U obr. 4 (nezaplacený dobropis) je stav Zaplacená rozšířen o druhý štítek a nad objednávkou je navíc platební box s K úhradě; text to popisuje jen větou o červeném upozornění.
- Formát „Dph 21 %“ vs „DPH 21 %“ kolísá mezi screenshoty.
- Chybí popis, jak se stavy mění (kdo přepíná na Zaplacenou/Zrušenou, zda automaticky podle platby – viz stránka Výpis účtu – párování plateb).


## Doklady (`admin/ucetnictvi/doklady`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/doklady · důvěryhodnost: střední – text popisuje „okno dokladů“ jako seznam dokladů, ale screenshot 1 ve skutečnosti ukazuje **akční menu konkrétního dokladu** (Doklad č. PF-…: Zobrazit / Stáhnout PDF / Stáhnout ISDOC) nad detailem objednávky; seznam dokladů je v detailu objednávky v sekci „Doklady“. Screenshot hledání navíc nezobrazuje částky, které text slibuje.

**Shrnutí**
Doklady k objednávce – **proforma faktury (PF), faktury (VF) a dobropisy (OD)**. Otevírají se z detailu objednávky (klikem na doklad v sekci Doklady) nebo přes hledání dokladu (modal „Doklad“ v Účetnictví). Stránka dokumentuje okno dokladu s akcemi (zobrazit, stáhnout PDF/ISDOC) a vyhledávání dokladu podle objednávky, faktury nebo dobropisu.


**Uživatelský průběh**
1. **Vstup z detailu objednávky:** v sekci **Doklady** admin klikne na odkaz konkrétního dokladu (např. „Pro forma faktura č. PF-203-01-2023-511“) → otevře se modal **„Doklad č. <číslo>“** s akcemi.
2. V modalu dokladu admin zvolí:
   - **Zobrazit** → zobrazí náhled dokladu (bez detailu na screenshotu).
   - **Stáhnout ve formátu PDF** → stáhne PDF.
   - **Stáhnout ve formátu ISDOC** → stáhne ISDOC.
   - **×** → zavře modal.
3. **Vstup přes hledání:** admin v Účetnictví (pole „Doklad“, placeholder „Objednávka, faktura, dobropis atp.“) případně přímo otevře modal **Doklad** → zadá dotaz (číslo objednávky, faktury nebo dobropisu) → systém průběžně zobrazí seznam nalezených objednávek s jejich doklady a stavovými štítky.
4. Klik na nalezený záznam → otevře detail objednávky / doklad (z obrazovky není jednoznačné, na co klik vede).
5. Z okna dokladu lze dále přejít k akcím **převystavení / dobropis** (viz Převystavení a dobropis – otevírají se z okna Doklady tlačítkem Možnosti).


**Pravidla**
- Typy dokladů: **PF** = proforma faktura, **VF** = faktura (daňový doklad), **OD** = opravný daňový doklad / dobropis.
- Hledání funguje podle objednávky, faktury nebo dobropisu (fulltext/prefix na číslo).
- Doklady se otevírají z detailu objednávky nebo přes hledání dokladu.
- Akce převystavení/dobropis se otevírají z okna Doklady tlačítkem **Možnosti** (viz Převystavení a dobropis).
- Text tvrdí „Výsledek: nalezené doklady s částkami a stavem“, ale screenshot výsledků částky neobsahuje (jen čísla dokladů a stavové štítky).


**Rozpory**
- Text „Okno dokladů: seznam dokladů s číslem, datem, částkou a stavem; odsud se otevírá detail dokladu a akce (převystavení, dobropis)“ vs. screenshot 1 = akční menu jednoho dokladu (Zobrazit/PDF/ISDOC) a žádný seznam s datem/částkou uvnitř modalu.
- Text u hledání slibuje výsledky „s částkami a stavem“; screenshot výsledků nemá částky.
- Screenshoty jsou ze starší iterace (2026-11): sidebar bez „Účetnictví“ a bez „Tikety/Promokody/Nastavení“, položka „Uživatelé“; detail objednávky v pozadí má jiné uspořádání (Firma/IČO/Stát místo Fakturační údaje) než novější screenshoty na stránce Objednávky – Stavy.
- Chybí popis, co dělá „Zobrazit“ (náhled v modalu vs. nový tab) a zda se PDF/ISDOC generuje na serveru.
- Není popsáno, na co vede klik na výsledek hledání a jak se chová prázdný výsledek.
- Číslo objednávky v pozadí screenshotu 1 je oříznuté (`7030120236…`).


## Převystavení a dobropis (`admin/ucetnictvi/prevystaveni-a-dobropis`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/prevystaveni-a-dobropis · důvěryhodnost: vysoká – 12 screenshotů pokrývá celý tok (Možnosti → převystavení faktury → výsledek, Možnosti → vystavení dobropisu → formulář → potvrzení → odesláno/vráceno/nevráceno); drobné nekonzistence jsou v popiscích tlačítek („Převystavit fakturu“ i na dobropisovém formuláři, jinde „Pokračovat“), v názvu screenshotu „vyplněný účet“ vs. skutečný obsah (prázdný účet + required Email) a v mock datech (K vrácení 49 608,79 Kč vs. souhrn 21 778,79 Kč).

**Shrnutí**
Akce nad doklady objednávky – **Vystavit dobropis** (vrácení/snížení částky), **Vystavit vrubopis** (doplatek/zvýšení částky) a **Převystavit fakturu** (oprava fakturačních údajů). Otevírají se z okna **Doklady** tlačítkem **Možnosti**. Stránka dokumentuje úpravu fakturačních údajů podle aktuálního rejstříku, vystavení dobropisu s odpočtem členství a ActiBonů, volbu vrácení peněz na účet nebo přes platební bránu, potvrzení a výsledkové stavy (odesláno, částka vrácena / nevrácena s odkazem do Go Pay).


**Uživatelský průběh**
1. Admin v okně **Doklady** (nad detailem objednávky) klikne na **Možnosti** → otevře se modal se třemi akcemi.
2. **Větev Převystavit fakturu:**
   1. Klik „Převystavit fakturu (Opravit fakturační údaje)“ → modal porovná „Fakturační údaje na fakture“ vs. „Aktuální fakturační údaje“ (načtené z rejstříku, čas aktualizace); tlačítko Převystavit fakturu je neaktivní, dokud se údaje nezmění.
   2. Admin klikne **Aktualizovat/refresh** (ikona u karty) nebo **Upravit fakturační údaje** → systém načte/upraví aktuální údaje → změněné řádky (adresa) se zvýrazní magenta → tlačítko **Převystavit fakturu** se aktivuje.
   3. Klik Převystavit fakturu → výsledkový modal „Převystavení faktury“: fajfka, „Faktura byla převystavena“, karta s novými údaji → **Ok** → zavření (faktura má nové fakturační údaje; v detailu objednávky pak verze Převystavená 1/2).
3. **Větev Vystavit dobropis:**
   1. Klik „Vystavit dobropis (Vrácení/Snížení částky)“ → formulář s částkami Členství a ActiBonů; výchozí checkboxy „Maximální možný odpočet“ zaškrtnuté → odpočet = plná možná částka.
   2. Admin upraví odpočet (odškrtnutím maxima a zadáním částky „Kč odpočítat“) nebo nechá maximum.
   3. Přepínač **„Zároveň s dobropisem vrátíme vybranou částku“**: zapnuto → volba způsobu vrácení:
      - **Číslo účtu**: zadat Číslo účtu + Kód banky, případně „Uložit tento účet“, nebo **Vybrat z existujících účtů** (viz stránka Výběr existujícího účtu). Při chybějícím/smazaném účtu se zobrazí pole **Email \*** a oranžová hláška „Byl smazán účet musíš zadat email“.
      - **Platební brána**: zobrazí se info „Částka bude vrácena skrze platební bránu Gopay pomocí platební metody zvolené při platbě“.
      - (Vypnuto → dobropis bez vrácení peněz; screenshot této varianty není.)
   4. Klik primárního tlačítka (v screenshotu …


**Pravidla**
- **Gate změny:** Převystavit fakturu je nedostupné, dokud se fakturační údaje nezmění (rozdíl mezi původními a aktuálními údaji).
- **Zvýraznění změn:** změněné řádky aktuálních údajů jsou magenta.
- **Maximální odpočet:** checkbox „Maximální možný odpočet“ nastaví odpočet na maximum; odpočet lze snížit ručně (input „Kč odpočítat“). Součet odpočtů se propíše do potvrzení (Členství 7 999 + ActiBony 10 000 = 17 999 bez DPH; DPH 21 %; celkem 21 778,79 Kč).
- **Vrácení částky:** toggle zapíná vrácení; při zapnutí je nutné zvolit způsob (účet vs. platební brána). U platební brány se částka vrací přes Gopay metodou zvolenou při platbě.
- **Povinný e-mail:** při chybějícím/smazaném účtu je Email * povinný a zobrazí se hláška „Byl smazán účet musíš zadat email“.
- **Stavové výsledky vrácení:** po odeslání dobropisu přes bránu mohou nastat dva stavy – „Částka nebyla vrácena“ (s odkazem do administrace Go Pay) nebo „Částka byla vrácena“.
- **Formát částek:** české tisíce s mezerou, desetinná čárka; DPH 21 %.
- Není popsána validace maximální výše odpočtu (co když uživatel zadá víc než „Možný odpočet“).


**Rozpory**
- **Label primárního tlačítka** na dobropisovém formuláři je ve screenshotech 02/03/04 „Převystavit fakturu“, ale na stránce Výběr existujícího účtu (stejný formulář) je „Pokračovat“ – pravděpodobně vývojová nekonzistence; text stránky říká „tlačítko Převystavit fakturu aktivní“.
- **Obr. 8** má alt „Dobropis – vyplněný účet“, ale zobrazuje prázdný účet a pole Email * s hláškou „Byl smazán účet musíš zadat email“; text „Stav: vybraný účet, banka a e-mail“ tomu neodpovídá.
- **Částky v mock datech**: potvrzení dobropisu řeší 21 778,79 Kč (CLASSIC + 50 000 AB), výsledkové obrazovky ukazují K vrácení / K úhradě 49 608,79 Kč; v seznamu položek chybí „VIP PLUS“ apod. – ukázková data.
- **Text „Co je vidět“ u dobropisu** říká „částky členství a ActiBonů, volba maximálního odpočtu, přepínač …, číslo účtu a kód banky“ – nesnižuje se o e-mail, který je na obr. 8.
- **Vrubopis** je zmíněn jen v Možnostech; žádný formulář, validace ani výsledek nejsou na stránce.
- **Vypnutý toggle** „Zároveň s dobropisem vrátíme vybranou částku“ není vyfocený (nevysvětleno, co se stane – jen snížení částky bez vrácení peněz).
- Není vysvětlen rozdíl mezi „Vystavit dobropis“ a „Vystavit vrubopis“ z pohledu dokladů/DPH.
- V textu „Go Pay“ vs. v UI „Go Pay“ (odkaz) a „Gopay“ (popis brány) – kolísá branding.


## Výběr existujícího účtu (`admin/ucetnictvi/vyber-existujiciho-uctu`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vyber-existujiciho-uctu · důvěryhodnost: střední – text stručně popisuje seznam účtů, vložení účtu do formuláře a vybraný účet; screenshoty ukazují průběh (formulář s odkazem → vyplněné pole účtu s křížkem → modal Výběr účtu se dvěma účty), ale text u „Vybraný účet“ popisuje obsah, který odpovídá spíše modalu se dvěma řádky (FIO a Komerční banka), a primární tlačítko je „Pokračovat“ (oproti „Převystavit fakturu“ na stránce Převystavení a dobropis).

**Shrnutí**
**Výběr bankovního účtu** pro vrácení částky u dobropisu. Otevírá se z formuláře **Vystavení dobropisu** odkazem **„Vybrat z existujících účtů“**. Uživatel vybere uložený bankovní účet (číslo účtu, označení/název banky), systém jej vloží do pole „Číslo účtu“ ve formuláři dobropisu; vybraný účet lze z pole odebrat křížkem.


**Uživatelský průběh**
1. Admin ve formuláři **Vystavit dobropis** (sekce Číslo účtu) klikne na odkaz **„Vybrat z existujících účtů“** → otevře se modal **„Výběr účtu“** se seznamem uložených účtů (číslo + označení/název banky).
2. Admin klikne na řádek účtu (např. `2021236548792041/2010` – FIO) → systém vloží účet do pole **Číslo účtu** ve formuláři dobropisu (zobrazí se hodnota `2021236548792041/2010` s křížkem ×).
3. Pokud chce účet změnit, klikne znovu na „Vybrat z existujících účtů“ → modal se znovu otevře → vybere jiný účet (např. `100 - 236548792041/0100` – Komerční banka).
4. Pokud chce účet odebrat, klikne na **×** v poli Číslo účtu → pole se vyprázdní (a pravděpodobně se vrátí Kód banky/validace e-mailu – viz související stránka).
5. Klik **×** v modalu Výběr účtu nebo mimo → zavření bez změny.
6. Klik **Zpět** → návrat na předchozí krok dobropisu; klik **Pokračovat** → pokračuje k potvrzení dobropisu (viz Převystavení a dobropis).


**Pravidla**
- Vybírat lze pouze z předem uložených existujících účtů.
- Vybraný účet se propíše do formuláře jako číslo účtu; lze jej jedním kliknutím (×) odebrat.
- Pokud účet ve formuláři chybí/je smazán, objeví se povinné pole **Email \*** s hláškou (viz Převystavení a dobropis, obr. 8).
- Výběr existujícího účtu nahrazuje ruční zadání Číslo účtu + Kód banky.
- Není popsán zdroj/počet existujících účtů, řazení ani validace formátu čísla účtu.


**Rozpory**
- Text nadpisu **„Seznam účtů“** u obr. 1 popisuje „co je vidět: číslo účtu, označení (FIO) a název banky u každého účtu“ – to je ale na obr. 3 (modal), obr. 1 je formulář s odkazem.
- Text **„Vybraný účet: Co je vidět: číslo účtu, FIO a číslo/Kód banky (Komerční banka)“** míří zřejmě na řádky v modalu (dva účty, FIO a Komerční banka), ne na „vybraný účet“ v podobě formuláře (obr. 2).
- Primární tlačítko formuláře je zde **„Pokračovat“**, na stránce Převystavení a dobropis (stejný formulář) **„Převystavit fakturu“** – nekonzistentní label mezi iterationmi.
- Po výběru účtu z modalu se skrývá pole „Kód banky“ a checkbox „Uložit tento účet“ (na obr. 2 nejsou) – není dokumentováno, zda je to pravidlo.
- Není popsáno, kde se existující účty spravují (odkud se plní seznam) ani zda jsou vázané na firmu/odběratele.
- Chybí chování při prázdném seznamu účtů a validace vstupu.


## Výpis účtu – Transakce (`admin/ucetnictvi/vypis-uctu-transakce`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-transakce · důvěryhodnost: střední – text vystihuje hlavní strukturu, ale screenshoty všech čtyř stavů používají identická mock data a ukazují drobné rozdíly proti textu (text zmiňuje „filtr“, screenshot má ikonu hledání/lupy; text „Záložky Příchozí, Odchozí a Ignorované“ – Ignorované je ve skutečnosti podzáložka u Příchozí, Odchozí vlastní podzáložky nemá).

**Shrnutí**
**Výpis bankovních transakcí** v admin sekci Účetnictví. Nahoře jsou taby **Objednávky a faktury** / **Výpis účtu** a přepínač státu. Uvnitř jsou záložky **Příchozí** a **Odchozí** (s počty), vyhledávání (ikona lupy) a seznam transakcí. Příchozí transakce mají podzáložky **Nespárované / Spárované / Ignorované**; odchozí a ignorované transakce zobrazují vlastní seznam. Cílem je párovat bankovní platby s objednávkami nebo je ignorovat.


**Uživatelský průběh**
1. Admin otevře **Účetnictví → tab „Výpis účtu“** → systém zobrazí výpis bankovních transakcí pro zvolený stát (Slovensko).
2. Admin přepne **Příchozí (4 552 365)** / **Odchozí (695)** → systém načte odpovídající seznam; u Příchozích se zobrazí podzáložky Nespárované / Spárované / Ignorované.
3. Admin přepne podzáložku **Nespárované / Spárované / Ignorované** → systém přepne seznam (nespárované = ještě nepřiřazené objednávce; spárované = přiřazené objednávkám; ignorované = označené jako ignorované).
4. Admin klikne na kartu transakce → otevře se **Detail transakce** s akcemi Ignorovat / Spárovat / Obnovit (viz stránka Výpis účtu – Okna transakcí).
5. Tlačítko s lupou → vyhledávání v transakcích (bez detailu na této stránce).
6. Stránkování 1/3 přepíná stránky seznamu.


**Pravidla**
- Příchozí platby se dělí na nespárované (nepřiřazené objednávce), spárované (přiřazené objednávkám) a ignorované.
- Odchozí platby představují vratky/dobropisy a nemají podzáložky.
- Stránkování po 4 položkách na stránku (v ukázce 1/3).
- Pravidla párování, ignorování a obnovení jsou na stránce Výpis účtu – Okna transakcí.


**Rozpory**
- Text: „Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí.“ – ve skutečnosti jsou jen dvě hlavní záložky (Příchozí, Odchozí), Ignorované je podzáložka Příchozích a místo filtru je ikona **lupy** (hledání). Filtr není na screenshotu vidět.
- Všechny čtyři screenshoty mají **shodná mock data** (Dobra firma, 9 999 Kč, 4 karty) bez ohledu na režim; nelze z nich poznat skutečné vizuální rozdíly mezi nespárovanou/spárovanou/ignorovanou kartou (např. jestli je u spárovaných zobrazena objednávka – detail je až na stránce Okna transakcí).
- Text u Odchozích říká „vratky, dobropisy“ – screenshot ukazuje stejné karty jako příchozí (jen bez názvu účtu). Typ pohybu v detailu je mock „Okamžitá příchozí platba“.
- Nahoře je přepínač státu Slovensko, ale sidebar obsahuje jen „Uživatelé“ (starší/kompaktnější verze menu než u objednávek).
- Není popsáno chování tlačítka lupy (rozbalení pole? filtr?).


## Výpis účtu – Okna transakcí (`admin/ucetnictvi/vypis-uctu-okna-transakci`)

- URL: https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-okna-transakci · důvěryhodnost: vysoká – 13 screenshotů pokrývá celý životní cyklus transakce (detail nespárované, hledání objednávky, ignorování, přiřazení včetně upozornění na neshodu částek, detail spárované, odchozí, ignorované, obnovení); text odpovídá obrazovkám, jen s drobnými nepřesnostmi v počtu polí a popiscích.

**Shrnutí**
Modální okna otevíraná z **Výpisu účtu** – **Detail transakce**, **hledání objednávky**, **ignorování transakce**, **přiřazení platby k objednávce** (spárování) a **obnovení ignorované transakce**. Pokrývá nespárovanou, spárovanou, odchozí a ignorovanou transakci včetně potvrzovacích a výsledkových kroků.


**Uživatelský průběh**
### Nespárovaná transakce
1. Admin klikne ve Výpisu účtu na nespárovanou transakci → **Detail transakce** (pole + tlačítka Ignorovat / Spárovat).
2. **Ignorování:**
   1. Klik **Ignorovat** → potvrzení „Opravdu si přejete tuto transakci ignorovat ?“ s upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod (převod prostředků ActiUnit).
   2. **Zpět** → návrat do detailu; **Ignorovat** (coral) → transakce se přesune mezi ignorované → výsledek „Transakce byla úspěšně ignorována“ → **Ok** → zavření, transakce je v Ignorovaných.
3. **Párování:**
   1. Klik **Spárovat** → **Hledání objednávky** (pole „Č.objednávky, firma, ičo“ + Zpět).
   2. Admin zadá číslo objednávky / firmu / IČO → systém zobrazí seznam nalezených objednávek (číslo, datum, firma + IČO, částka).
   3. Admin klikne na objednávku → systém zobrazí **potvrzení přiřazení** „Opravdu si přejete přiřadit platbu k této objednávce?“ s údaji Objednávka + Transakce.
   4. Pokud částka transakce ≠ částka objednávky → nahoře oranžové upozornění **„Částky nesouhlasí“** a obě částky červeně (příklad 55 695 Kč vs. 15 262 Kč).
   5. Admin zaškrtne **„Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“** → **Přiřadit** (nebo Zpět).
   6. Systém přiřadí platbu → výsledek „K této objednávce byla přiřazena platba“ + číslo objednávky + „Objednávka byla označena jako zaplacena a služby spuštěny“ → **Ok**.
### Spárovaná transakce
4. Klik na spárovanou transakci → **Detail transakce** se sekcí Objednávka (klikací číslo objednávky a firma – teal odkazy) + Transakce → jen **Zavřít**.
### Odchozí transakce
5. Klik na odchozí transakci → **Detail transakce** bez objednávky (jen bankovní údaje) → **Zavřít**.
### Ignorovaná transakce
6. Klik na ignorovanou transakci → …


**Pravidla**
- **Ignorovat** lze jen transakce, které uživatel vrací nebo jde o převod prostředků ActiUnit (varování v potvrzení); ignorované lze kdykoli **Obnovit** a přesunout zpět do sekce Nespárované.
- **Spárování je nevratné** – checkbox „Potvrzuji, že jsem zkontroloval všechny údaje… (AKCE JE NEVRATNÁ)“ je podmínkou; tlačítko Přiřadit je na screenshotech vizuálně aktivní i bez zaškrtnutí (checkbox nezaškrtnutý a Přiřadit teal), validace tedy není na screenshotu vidět – text ji nezmiňuje.
- **Neshoda částek:** pokud částka transakce neodpovídá částce objednávky, zobrazí se oranžové upozornění „Částky nesouhlasí“ a částky červeně; přiřazení je i tak možné (částečná úhrada / jiná částka).
- **Důsledek spárování:** objednávka se označí jako zaplacená a služby se spustí.
- Ignorované transakce mají místo Ignorovat/Spárovat jen Obnovit; spárované a odchozí jen Zavřít.
- Není vysvětleno, co se stane s objednávkou při obnovení transakce (zda se zruší zaplacení) ani zda lze zrušit spárování.


**Rozpory**
- Text u detailu uvádí méně polí, než je na screenshotu (chybí ID operace, ID pokynu, Reference plátce, Upřesnění, Zpráva pro příjem).
- Text: „Přiřazení platby … potvrzení a tlačítka Zpět a Přiřadit“ – checkbox s nevratností je na screenshotu nezaškrtnutý, ale tlačítko Přiřadit je vizuálně aktivní; není jasné, zda je checkbox opravdu blokující validace.
- Text: „Výsledek: … a informace, že objednávka byla označena jako zaplacena a služby spuštěny“ – odpovídá.
- Všech 13 screenshotů používá stejná mock data (55 695 Kč, CZ2030120234897, Dobra firma, Creditas) bez ohledu na režim; u odchozí transakce je „Typ pohybu“ stále „Okamžitá příchozí platba“ – zjevně mock.
- Text „Ignorování transakce … upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“ – screenshot říká „které vracíte nebo se jedná o převod prostředků ActiUnit“ (jiná formulace).
- Některé screenshoty jsou z 2026-11 a ignorované z 2026-12 (v2) – drobná změna designu (tlačítko Obnovit).
- Chybí informace o tom, zda lze spárování zrušit, a co se stane s objednávkou po obnovení transakce.


## Promokódy – Výpis (`admin/promokody/promokody-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-vypis · důvěryhodnost: střední – text dobře popisuje kartu kódu i ovládání, ale oba screenshoty (Aktivní i Ukončené) jsou prakticky identické mocky: záložky hlásí „Aktivní (4) / Ukončené (4)“, seznam má 6 karet, obě sady karet jsou stejné a první karta s 20 % má štítek „ActiBony“; screenshoty jsou starší (2018 data, staré menu).

**Shrnutí**
Přehled **promokódů v administraci** (sekce Promo kody). Kódy jsou rozdělené na **Aktivní** a **Ukončené** (záložky s počty), seznam lze filtrovat podle země a omezit zaškrtávací volbou **„Pouze pro specifické firmy“**. Nový kód se vytváří tlačítkem **„Vytvořit kód“**. Karta kódu ukazuje kód, platnost od–do, hodnotu (sleva % nebo ActiBony), podmínku a typ (Sleva / ActiBony / Na míru, případně firmu).


**Uživatelský průběh**
1. Admin otevře **Promo kody** v sidebaru → systém zobrazí výchozí záložku **Aktivní** se seznamem kódů a počtem.
2. Admin přepne záložku **Aktivní ↔ Ukončené** → systém zobrazí kódy s odpovídající platností (ukončené = skončila platnost).
3. Admin rozbalí select **Všechny země** → vybere zemi → seznam se filtruje podle země.
4. Admin zaškrtne **„Pouze pro specifické firmy“** → seznam zobrazí jen kódy určené konkrétním firmám.
5. Admin klikne na kartu/kód → otevře se **Detail kódu** (viz Promokódy – Detail kódu).
6. Admin klikne **„＋ Vytvořit kód“** → otevře se **Tvorba kódu** (viz Promokódy – Tvorba kódu).


**Pravidla**
- Kódy se dělí na aktivní a ukončené podle platnosti (ukončené = skončila platnost).
- Filtr země a přepínač „Pouze pro specifické firmy“ zužují seznam.
- Typy kódu: **Sleva** (procentní sleva), **ActiBony** (počet AB), **Na míru** (vlastní kód s cenou a firmou; např. PREMIUM 500 000 AB / 350 000 Kč).
- Karta s 20 % je ve screenshotu jednou označena jako ActiBony a jednou jako Sleva (mock nekonzistence) – správně má být Sleva.
- Nový kód vzniká tlačítkem Vytvořit kód.


**Rozpory**
- **Počty vs. karty:** záložky „Aktivní (4)“ a „Ukončené (4)“, ale zobrazeno je 6 karet; na obou screenshotech stejné.
- **Typová nekonzistence:** karta `SKPROMO3000` 20 % „Jakýkoliv nákup“ má štítek **ActiBony** (karta 1), zatímco stejná karta č. 4 má štítek **Sleva**. Karta 5 `CZROBEX4000` 20 % má štítek Sleva. Pravděpodobně mock chyba.
- Text: „Typ — štítek Sleva nebo ActiBony; u specifických firem označení firmy, u vlastních kódů Na míru s cenou (např. PREMIUM 500 000 AB / 350 000 Kč).“ – screenshot karty Na míru má hodnoty „PREMIUM, 500 000 AB“ a „350 000 Kč“ (čárka místo lomítka) + štítek Robex s.r.o + Na míru.
- Starší design (2026-11, rok 2018 v datech, sidebar bez Tikety/Účetnictví/Nastavení, „Promo kody“ bez diakritiky) vs. novější stránky Tvorba/Detail (2026-11 také, ale s jiným formulářem).
- Není popsáno, co dělá select země (jaké možnosti), ani zda existuje stránkování (na screenshotu není).
- Klikatelnost karty není na screenshotu vizuálně zvýrazněná (text říká „Otevírá se kliknutím na kód ve výpisu“).


## Promokódy – Detail kódu (`admin/promokody/promokody-detail-kodu`)

- URL: https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-detail-kodu · důvěryhodnost: vysoká – text přesně popisuje obsah modalu Detail kódu, obě varianty Možností (aktivní vs. ukončený) i průběh ukončení; všech 5 screenshotů tomu odpovídá. Drobný textový artefakt je jen „ZadáníPromokódy jsou immutable…“ (slepené „Zadání“ + „Promokódy“).

**Shrnutí**
**Detail promokódu** zobrazuje všechny údaje o kódu a akce, které s ním lze provést. Otevírá se kliknutím na kód ve výpisu. Obsahuje kód, typ promokódu (Sleva %, ActiBony, Na míru), datum vytvoření a konce platnosti, typ zaměstnavatele, firmu, počet použití na firmu a celkem, v části Obsah výši slevy/ActiBonů a podmínku. Přes tlačítko **Možnosti** lze kód ukončit (jen aktivní), kopírovat nebo zobrazit jeho využití. Promokódy jsou immutable – po vytvoření se nedají editovat.


**Uživatelský průběh**
1. Admin klikne na kód ve **Výpisu promokódů** → systém otevře modal **Detail kódu** s údaji a tlačítkem **Možnosti**.
2. Admin klikne **Možnosti** → podle stavu kódu:
   - **Aktivní kód:** Možnosti nabídnou Ukončit promokód / Kopírovat promokód / Využití promokódu / Zpět.
   - **Ukončený kód:** Možnosti nabídnou Kopírovat promokód / Využití promokódu / Zpět.
3. **Kopírovat promokód** → zkopíruje kód do schránky (bez další obrazovky).
4. **Využití promokódu** → otevře seznam firem, kterým byl kód přidělen (viz Promokódy – Přidání firmy).
5. **Ukončit promokód** (jen aktivní):
   1. Klik → potvrzení „Opravdu si přejete ukončit tento promokód?“ s kódem a tlačítky Zpět / Ukončit.
   2. **Zpět** → návrat do Možností/detailu; **Ukončit** (coral) → systém kód ukončí → výsledek „Tento promokód byl úspěšně ukončen“ s kódem → **Ok** → kód je ukončen (přesunut do Ukončených, Možnosti už neobsahují Ukončit).
6. **Zpět** v Možnostech → návrat do Detailu kódu; × zavře modal.


**Pravidla**
- Promokódy jsou **immutable** – po vytvoření je nelze editovat (žádné tlačítko Upravit).
- **Ukončit promokód** je dostupné jen u aktivního kódu; u ukončeného se položka nezobrazuje.
- Ukončení vyžaduje potvrzení (destruktivní coral tlačítko) a končí hláškou „Tento promokód byl úspěšně ukončen“.
- **Využití promokódu** otevírá seznam firem, kterým byl kód přidělen.
- Typ promokódu je Sleva % / ActiBony / Na míru (v ukázce Sleva %, Výše slevy 20 %, Podmíněno Jakýkoliv nákup; Použití na firmu 1x, Použití celkem 1x).


**Rozpory**
- Text uvádí typy promokódu „(Sleva %, ActiBony, Na míru)“ – screenshot detailu ukazuje jen variantu Sleva %; detaily pro ActiBony a Na míru nejsou na této stránce vyfocené (částečně je ukazují Potvrzovací okna).
- Text u Možností u aktivního kódu: „Ukončit promokód“, screenshot potvrzuje.
- V textu je slepenec „ZadáníPromokódy jsou immutable…“ – jde jen o chybu formátování, pravidlo je jasné.
- Není popsán výsledek akce „Kopírovat promokód“ (toast?) ani přesný obsah seznamu „Využití promokódu“ (je na stránce Přidání firmy).
- Není popsáno, zda ukončení kódu ovlivní již přidělené firmy nebo probíhající nákupy.


## Promokódy – Tvorba kódu (`admin/promokody/promokody-tvorba-kodu`)

- URL: https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-tvorba-kodu · důvěryhodnost: vysoká – 4 screenshoty pokrývají všechny tři typy (Nabídka na míru, % sleva s podmínkou Nákupem a Balíčkem AB, ActiBony nepodmíněně) a text věrně popisuje společná pole, obsah i nastavení. Chybějící jsou jen varianty ActiBony podmíněné nákupem/balíčkem a stav pro „Vybraná firma“.

**Shrnutí**
Formulář **tvorby nového promokódu** („Tvorba promo kodu“), otevíraný z výpisu tlačítkem **„Vytvořit kód“**. Má společná pole (Země, Typ, Název + automatické generování, Nastavení), část **Obsah** měnící se podle typu (ActiBony / % sleva / Nabídka na míru) a tlačítko **Uložit**, které vede na potvrzovací okno (viz Potvrzovací okna).


**Uživatelský průběh**
1. Admin ve **Výpisu promokódů** klikne **„＋ Vytvořit kód“** → otevře se formulář Tvorba promo kodu (výchozí země Slovensko, výchozí typ dle screenshotů ActiBony nebo Nabídka na míru – není popsáno, který je default; v obrázcích jsou aktivní různé typy).
2. Admin případně přepne **zemi** (Slovensko) → měna Obsahu se řídí zemí (u Slovenska EUR).
3. Admin zvolí **Typ**:
   - **Nabídka na míru** → vyplní Členství (select) nebo zaškrtne „Bez členství“, Počet dní, ActiBony, Cenu bez DPH (EUR).
   - **% sleva** → vyplní Výši slevy %; zvolí Podmíněno: **Nákupem** (sleva na jakýkoliv nákup) nebo **Balíčkem AB** (vybere balíček z selectu).
   - **ActiBony** → vyplní Počet AB; zvolí Podmíněno: **Nákupem**, **Balíčkem AB** nebo **Nepodmíněně** (ActiBony připsány hned po uplatnění).
4. Admin zadá **Název** ručně, nebo ponechá zaškrtnuté **Automaticky generovat název kodu** → systém vygeneruje kód podle formátu (viz Promokódy – Řady kódů).
5. Admin v **Nastavení** zvolí **Typ zaměstnavatele** (Vše / Ziskové / Neziskové / Vybraná firma – u Vybrané firmy se pravděpodobně vybírá firma, na screenshotu není), zadá **Platnost do** (povinné), upraví **Počet použití na firmu** (výchozí 1) a **Celkový počet použití** (výchozí Neomezeně).
6. Admin klikne **Uložit** → systém zobrazí potvrzovací okno „Opravdu si přejete vytvořit tento promokód?“ s rekapitulací (viz Promokódy – Potvrzovací okna) → potvrzení → hláška „Tento kód byl úspěšně vytvořen“ + kód → Ok → kód je založený.


**Pravidla**
- Typ určuje, která pole se v části Obsah zobrazí.
- Typ zaměstnavatele omezuje, kdo může kód uplatnit (Vše / Ziskové / Neziskové / Vybraná firma).
- Počet použití na firmu a celkový počet použití lze omezit; výchozí hodnoty jsou **1** a **Neomezeně**.
- Automaticky generovaný název se řídí formátem z Promokódy – Řady kódů (PS/AB/NM).
- Povinná pole jsou označena hvězdičkou: Členství *, Počet dní *, ActiBony *, Cena bez DPH * (u Nabídky na míru); Výše slevy % * (u slevy); Počet AB * (u ActiBonů); Platnost do *.
- U slevy Nákupem platí „Sleva bude započtena k jakémukoliv nákupu“; u ActiBonů Nepodmíněně „ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“.
- Po vytvoření jsou promokódy immutable (viz Detail kódu).


**Rozpory**
- Text zmiňuje varianty ActiBony podmíněné nákupem a balíčkem AB a „Vybraná firma“ – na stránce nejsou screenshoty (details na Potvrzovacích oknech částečně ukazují podmínky).
- Není popsáno, co se stane při odškrtnutí „Automaticky generovat název kodu“ (ruční název) – screenshoty mají vždy zaškrtnuto.
- Není popsána validace vstupů (rozsahy %, počet dní, cena, datum > dnes, minimální/maximální hodnoty).
- UI používá „kodu“ bez diakritiky v „Automaticky generovat název kodu“ / „Tvorba promo kodu“, ale jinde „kód“ – kosmetika.
- Chybí výchozí hodnoty pro „Typ“ a „Země“ – z obrazovek nelze jednoznačně určit default.


## Promokódy – Řady kódů (`admin/promokody/promokody-rady-kodu`)

- URL: https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-rady-kodu · důvěryhodnost: střední – stránka je čistě textová bez obrázků (0 obrázků); pravidla formátu jsou jasná, ale příklady a popis „iso státu“ jsou v rozporu se screenshoty potvrzovacích oken (kódy typu `912-09-24-PS-AB-30000`, `912-09-24-PS-NM-Googleczechrepublik` obsahují navíc `-PS-`) a s výpisem (kódy `SKPROMO3000` apod.).

**Shrnutí**
Referenční stránka popisující **pevný formát generovaných promokódů** – kód nese zemi, období (měsíc + dvojčíslí roku), typ zvýhodnění (PS = procentní sleva, AB = ActiBony, NM = nabídka na míru) a hodnotu (výše slevy, počet ActiBonů nebo název firmy). Bez UI – slouží jako pravidlo pro tvorbu kódu.


**Uživatelský průběh**
1. Admin v **Tvorbě kódu** zvolí zemi, typ zvýhodnění a hodnotu (sleva %, počet AB, nebo firma/balíček) a ponechá zaškrtnuté „Automaticky generovat název kodu“.
2. Systém sestaví kód podle šablony: `iso státu` – `číslo měsíce` – `dvojčíslí roku` – `typ` – `hodnota` (např. `912-09-24-PS-20%`).
3. Kód se zobrazí v potvrzovacím okně a následně v detailu kódu i ve výpisu.
4. Při uplatnění kódu lze z jeho struktury odvodit typ zvýhodnění (PS/AB/NM), období a hodnotu.


**Pravidla**
- Formát je pevný, segmenty oddělené pomlčkou.
- Typové kódy: **PS** = sleva, **AB** = ActiBony, **NM** = nabídka na míru.
- „iso státu“ je dle textu číselné označení země (např. 912) – vnitřně rozporuplné (ISO kód země je obvykle dvoupísmenný, číselný je ISO 3166-1 numeric; 912 není standardní kód ČR/SK – ČR 203, SK 703).
- Hodnota u PS obsahuje znak `%` (`20%`), u AB je počet bez oddělovače tisíců (`30000`), u NM název firmy (v příkladu `Google`, ve screenshotu `Googleczechrepublik`).
- Dvojčíslí roku (`24`) je jen dvě číslice.


**Rozpory**
- **Rozpor se screenshoty potvrzovacích oken** (stránka Promokódy – Potvrzovací okna): screenshoty ukazují kódy `912-09-24-PS-AB-30000`, `912-09-24-PS-20%` a `912-09-24-PS-NM-Googleczechrepublik` – tedy před `AB`/`NM` je navíc `-PS-`. To neodpovídá formátu bez `PS` pro AB/NM (`...-AB-30000`, `...-NM-Google`). Možná je `PS` ve skutečnosti pole „promo sleva/slevový“ řady nebo jde o nekonzistenci mock dat.
- **Rozpor s výpisem** (Promokódy – Výpis): karty ukazují kódy `SKPROMO3000`, `CZROBEX4000`, `SKPROMO5000` – zcela mimo dokumentovaný formát (pravděpodobně starší demo data).
- Pojem „iso státu — číselné označení země (např. 912)“ je nejasný: 912 není ISO ani standardní numerický kód ČR/SK; není vysvětleno, odkud se číslo bere.
- Chybí ošetření diakritiky/mezer v názvu firmy (screenshot `Googleczechrepublik` bez mezer a s malými písmeny vs. příklad `Google`).
- Není popsáno, co se stane při kolizi kódu (stejný stát/měsíc/rok/typ/hodnota) a zda je řada unikátní.


## Promokódy – Potvrzovací okna (`admin/promokody/promokody-potvrzovaci-okna`)

- URL: https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-potvrzovaci-okna · důvěryhodnost: vysoká – 7 screenshotů pokrývá všechny typy potvrzení (ActiBony balíček/nákup/nepodmíněně, Sleva nákup/balíček, Na míru, výsledek vytvoření) a text odpovídá; drobné nekonzistence jsou v kódech (prefix `-PS-` u AB/NM vs. Řady kódů) a ve shodném kódu `...AB-30000` pro různé podmínky.

**Shrnutí**
Po odeslání formuláře tvorby kódu (tlačítko **Uložit**) se zobrazí **potvrzovací okno s rekapitulací** vytvářeného promokódu; jeho podoba se liší podle typu zvýhodnění a podmínky. Po potvrzení (**Uložit**) se zobrazí výsledkové hlášení **„Tento kód byl úspěšně vytvořen“** s kódem.


**Uživatelský průběh**
1. Admin ve formuláři **Tvorba kódu** vyplní údaje a klikne **Uložit**.
2. Systém vygeneruje kód a otevře **potvrzovací modal** (titulek „Detail kódu“) s otázkou „Opravdu si přejete vytvořit tento promokód?“ a rekapitulací podle typu:
   - **ActiBony** → Obsah: ActiBony (30 000 AB) + Podmíněno: `Balíček 18 000 AB` / `Jakýkoliv nákup` / `Ne` (+ poznámka o okamžitém připsání do peněženky u nepodmíněné varianty).
   - **Sleva %** → Obsah: Výše slevy (20 %) + Podmíněno: `Jakýkoliv nákup` / `Balíček 18 000 AB`.
   - **Na míru** → Firma (Google Czech Republic a.s., IČO 569852143) + Obsah: Členství PREMIUM, ActiBony 500 000 AB, Cena bez DPH 350 000 Kč.
3. Admin klikne **Zpět** → návrat do formuláře Tvorba kódu (oprava údajů).
4. Admin klikne **Uložit** → systém kód vytvoří → zobrazí výsledek „Tento kód byl úspěšně vytvořen“ + kód → **Ok** → zavření (kód je v seznamu aktivních promokódů / v detailu).
5. **×** v hlavičce → zavření modalu (bez vytvoření, pokud jde o potvrzení).


**Pravidla**
- Potvrzovací krok je povinný před vytvořením kódu.
- Podoba rekapitulace se řídí typem zvýhodnění (ActiBony / Sleva % / Na míru) a podmínkou.
- **Nepodmíněné ActiBony**: podmínka se zobrazí jako `Ne`, přičemž se připíše vysvětlující poznámka „ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“ (červeně/magenta).
- Mapování formulář → potvrzení: „Nepodmíněně“ → „Ne“; „Nákupem“ → „Jakýkoliv nákup“; „Balíčkem AB“ → „Balíček 18 000 AB“.
- Výsledkem je hlášení „Tento kód byl úspěšně vytvořen“ s kódem.
- Po vytvoření je kód immutable (viz Detail kódu).


**Rozpory**
- **Titulek modalu je „Detail kódu“** i pro potvrzení vytvoření a výsledek – mate s detailem existujícího kódu (stránka Promokódy – Detail kódu má stejný titulek).
- **Kódy vs. Řady kódů:** screenshoty mají `912-09-24-PS-AB-30000` a `912-09-24-PS-NM-...` (s `-PS-`), dokumentovaný formát je `...-AB-30000` a `...-NM-Google` bez `PS`; u Slevy `912-09-24-PS-20%` sedí.
- **Stejný kód pro různé podmínky:** všechny tři ActiBony varianty mají identický kód `912-09-24-PS-AB-30000` a obě slevové varianty `912-09-24-PS-20%` – mock nerespektuje podmínku v kódu.
- Text u Nabídky na míru: „firma (Google Czech Republic)“ a „cena bez DPH 350 000 Kč“; screenshot: „Google Czech Republic a.s.“, IČO 569852143, název kódu `Googleczechrepublik` (bez mezer).
- Text: „ActiBony nepodmíněně: podmínka Ne a červená poznámka…“ – screenshot poznámku zobrazuje spíš magenta/růžově; popis podmínky „Ne“ vs. formulář „Nepodmíněně“ vs. výpis „Nepodmíněný“ – tři různé labely téhož.
- Chybí potvrzení pro kombinaci Nabídka na míru s Typem zaměstnavatele Vybraná firma? (zde je Firma vyplněná automaticky u Na míru) a pro ruční název kódu.


## Promokódy – Přidání firmy (`admin/promokody/promokody-pridani-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-pridani-firmy · důvěryhodnost: střední – flow i modaly jsou na screenshotech čitelné, ale text nedodává, odkud se modal otevírá (dovozujeme z obr. 5 – Nastavení v tvorbě kódu), a jsou zde mock nekonzistence v IČO a vizuální rozdíl mezi tvrzeným a skutečným stavem tlačítka Pokračovat.

**Shrnutí**
Modální průvodce, kterým admin v tvorbě promokódu vybere **konkrétní firmu**, pro kterou má kód platit (volba **Vybraná firma** v části Nastavení). Umožňuje najít firmu podle IČO nebo vybrat ze seznamu, výběr potvrdit a firmu pak zobrazit v nastavení kódu. Slouží k vázání promokódu na jednu firmu.


**Uživatelský průběh**
1. Admin v tvorbě kódu zvolí v Nastavení **Typ zaměstnavatele = Vybraná firma** → zobrazí se pole Firma s prázdným stavem / tlačítkem pro výběr → otevře se modal **Firma**.
2. Admin zadá do pole **Firma podle IČO** IČO (placeholder „Napiš ičo“) → klikne **Pokračovat** → systém vyhledá firmu / přejde na další krok (na screenshotech není zachycen výsledek hledání podle IČO, jen seznam).
3. Alternativa: Admin klikne na odkaz **„Vybrat firmu“** (ikona lupy) → otevře se seznam firem s vyhledávacím polem; zadáním např. „A“ se zobrazí firmy začínající na A → klik na řádek firmy → pokračuje na potvrzení.
4. Systém zobrazí **„Opravdu si přejete vybrat tuto firmu ?“** s údaji o firmě → **Vybrat** firmu potvrdí (nebo **Zpět** návrat k výběru).
5. Po potvrzení se modal zavře → v části **Nastavení** je u **Firma** vybraná firma (název, IČO, DIČ) s ikonou koše pro odebrání; **Platnost do *** a **Počet použití** zůstávají k dispozici → **Uložit** uloží kód.
6. Kód s vybranou firmou se ve **výpisu promokódů** zobrazí s označením konkrétní firmy.


**Pravidla**
- Firmu lze najít podle IČO nebo vybrat ze seznamu (prefixovým hledáním podle názvu).
- Výběr se potvrzuje; teprve po potvrzení (**Vybrat**) se firma použije v nastavení kódu.
- Vybranou firmu lze z nastavení odebrat košem.
- Kód s vybranou firmou se ve výpisu zobrazí s označením konkrétní firmy.
- **Platnost do** je označena hvězdičkou (povinné pole), ale na obr. 5 je vizuálně zešedlé; **Počet použití** má placeholder „Neomezeně“ (prázdné = neomezeně).


**Rozpory**
- **IČO firmy Amora**: v seznamu i v Nastavení `45273634`, v potvrzovacím modalu `27604977` (mock nekonzistence; v seznamu mají všechny firmy stejné IČO/DIČ).
- **Tlačítko Pokračovat**: text tvrdí „Stav: IČO je vyplněné a tlačítko Pokračovat je aktivní“ (pro obr. 2), ale na obr. 1 je Pokračovat vykreslené stejně teal jako na obr. 2 – nelze vizuálně ověřit disabled stav.
- **Hledání**: label je „Firma podle IČO“, ale obr. 3 ukazuje hledání podle začátku názvu („A“). Není popsán průběh po stisku Pokračovat s vyplněným IČO (zda rovnou najde firmu nebo přejde na seznam).
- **Odkud se modal otevírá**: text to neříká přímo, jen „Přidání konkrétní firmy k promokódu… (v tvorbě kódu volba Vybraná firma)“; obr. 5 ukazuje kartu Nastavení.
- Chybí popis validace neplatného/neexistujícího IČO a chování při více výsledcích.
- Na obr. 5 je pole „Platnost do *“ zešedlé, ačkoli je povinné – nejasné, zda se aktivuje až po jiné volbě.


## Zprávy k odeslání (`admin/zpravy/zpravy-k-odeslani`)

- URL: https://bookstack.vpn.actijobs.com/books/zpravy/page/zpravy-k-odeslani · důvěryhodnost: střední – text i 6 screenshotů sedí v hlavním flow (výpis → detail → výběr příjemců → potvrzení → výsledek), ale screenshoty jsou mock s nekonzistentními počty (tab 4 vs. 125 698 zpráv vs. 3 řádky) a text tvrdí něco o neaktivním tlačítku, což screenshot nepotvrzuje.

**Shrnutí**
Administrace **fronty e-mailových zpráv připravených k odeslání** (sekce Zprávy). Admin vidí seznam rozpracovaných zpráv, jejich náhled, může zprávu upravit a spustit dvoufázové odeslání s výběrem příjemců (firmy / uchazeči) a nevratným potvrzením. Po odeslání se zpráva přesune mezi Odeslané.


**Uživatelský průběh**
1. Admin otevře **Zprávy → K odeslání** → vidí frontu s počtem zpráv, řazením A–Z a stránkováním 1/3.
2. Klik na řádek zprávy → **Detail zprávy k odeslání** s náhledem e-mailu a tlačítky **Upravit** / **Odeslat**.
3. **Upravit** → editor zprávy (viz Editor zpráv / Nová zpráva).
4. **Odeslat** → modal **Odeslat zprávu** „Komu chcete odeslat tuto zprávu ?“ → admin zaškrtne **Firma** a/nebo **Uchazeč** → **Pokračovat** (nebo **Zrušit** / ×).
5. Systém zobrazí potvrzení „Opravdu si přejete odeslat tuto zprávu ?“ s počty zpráv pro firmy a uchazeče (pro stát Česká Republika).
   - Admin nezaškrtne žluté potvrzení → tlačítko Odeslat nemá být aktivní (text; screenshot to vizuálně neprokazuje).
   - Admin zaškrtne **„Uvědomuji si že pokud zprávu odešlu je to nevratná akce“** → **Odeslat** je aktivní.
6. **Odeslat** → systém odešle a zobrazí výsledek **„Tato zpráva byla úspěšně odeslána“** + název → **Ok** → zpráva se přesune do **Odeslané** (viz Odeslané zprávy).
7. Větev **Zpět** vrací na výběr příjemců; **×**/Zrušit modal zavře bez odeslání.


**Pravidla**
- Odeslání je **nevratná akce** – vyžaduje explicitní zaškrtnutí žlutého potvrzení „Uvědomuji si že pokud zprávu odešlu je to nevratná akce“ (tlačítko Odeslat aktivní až po zaškrtnutí).
- Příjemci se volí jako firmy a/nebo uchazeči; počty zpráv se zobrazují pro stát („Česká Republika“).
- Zpráva má stav „K odeslání“ → po odeslání „Odeslaná“ s datem/časem.
- Stránkování po 3 zprávách na stránku (1/3 v mocku), řazení A–Z.
- **Otevřený bod**: mazání/odvolání zprávy zařazené k odeslání před odesláním není dořešeno.


**Rozpory**
- Text: „tlačítko Odeslat je neaktivní“ (nezaškrtnuté potvrzení) vs. screenshot #4: Odeslat je teal stejně jako v #5 (disabled stav není vizuálně odlišený).
- Počty: záložka „K odeslání (4)“, nad seznamem „125 698 zpráv“, na stránce 3 řádky, stránkování 1/3 – mock nekonzistence.
- Potvrzení zobrazuje jen stát „Česká Republika“ a počty pro firmy/uchazeče; text neříká, jak se chovají další státy ani co znamená 10 235 / 63 254 vs. 125 698.
- Text výslovně uvádí otevřený bod: **mazání/odvolání zprávy k odeslání před odesláním není dořešeno**; ve výpisu/ detailu není žádné tlačítko Smazat.
- Ikona kopírování v hlavičce detailu není v textu vysvětlená (pravděpodobně kopie zprávy).
- Není popsáno, zda výběr příjemců „Firma“/„Uchazeč“ ovlivní počty v potvrzení (screenshot potvrzuje oba najednou).


## Odeslané zprávy (`admin/zpravy/odeslane-zpravy`)

- URL: https://bookstack.vpn.actijobs.com/books/zpravy/page/odeslane-zpravy · důvěryhodnost: střední – výpis, filtr i detail jsou na screenshotech čitelné, ale počty jsou mock nekonzistentní (125 698 zpráv, 6 řádků na stránce 1/3, tab (4)) a text zjednodušuje ikony v detailu.

**Shrnutí**
Přehled **již odeslaných e-mailových zpráv** v administraci (sekce Zprávy, aktivní tab Odeslané). Admin zde vidí historii odeslaných zpráv s datem, příjemci, může filtrovat podle typu příjemce a data odeslání a otevřít detail s náhledem e-mailu, počty odeslaných zpráv a stavem odeslání.


**Uživatelský průběh**
1. Admin otevře **Zprávy → Odeslané** → zobrazí se výpis odeslaných zpráv s počtem, řazením a stránkováním.
2. Přepnutí záložky **Odeslané ↔ K odeslání** → přepne se obsah seznamu.
3. Klik na ikonu **filtru** → modal **Filtry** → admin zaškrtne **Firmám** a/nebo **Uchazečům**, zadá **Datum od** / **Datum do** → **Zobrazit** → seznam se přefiltruje (modal se zavře).
4. Zavření filtru × → návrat na výpis beze změny.
5. Klik na řádek zprávy → **Detail odeslané zprávy** se stavem Odeslána a náhledem e-mailu; zpět na výpis (breadcrumb).
6. **＋ Nová zpráva** → modal Nová zpráva (viz Nová zpráva).


**Pravidla**
- Zobrazeny jsou jen zprávy ve stavu **Odeslaná**; stav nese datum a čas odeslání (zeleně).
- Filtr kombinuje typ příjemce (Firmám / Uchazečům) a datumové rozmezí od–do.
- Řazení A–Z podle názvu, stránkování po stránkách (1/3).
- Detail odeslané zprávy je jen pro čtení (bez akcí).


**Rozpory**
- **Počty**: záložka „Odeslané (4)“, „125 698 zpráv“, 6 řádků, stránkování 1/3 – mock nekonzistence.
- **Ikony @ a ✉ v detailu**: nejsou v textu vysvětlené (pravděpodobně počet oslovených účtů vs. odeslaných e-mailů; hodnoty 300 / 1000 jsou shodné pro Firmy i Uchazeče).
- **Datum v seznamu odeslaných** je bez popisku, kdežto u K odeslání je „Poslední úprava“ – drobný rozdíl.
- **Filtr**: checkboxy jsou „Firmám“/„Uchazečům“, ale štítky v seznamu jsou „Uchazečům“/„Firmám“; není popsáno chování při zadání jen jednoho data nebo neplatného rozmezí.
- Není popsáno, zda detail odeslané zprávy umožňuje něco dalšího (kopírovat, přeposlat) – na screenshotu jen ikona kopírování v hlavičce.


## Nová zpráva (`admin/zpravy/nova-zprava`)

- URL: https://bookstack.vpn.actijobs.com/books/zpravy/page/nova-zprava · důvěryhodnost: střední – 8 screenshotů dobře dokumentuje vznik zprávy, prázdný detail, editor, náhled i detail s akcemi; rozchází se však se stránkou „Editor zpráv“ (blok „Kód“ vs. „Promo kód“, tlačítko „Uložit“ vs. „Hotovo“).

**Shrnutí**
Flow **založení nové e-mailové zprávy** v administraci: admin z výpisu zpráv otevře dialog „Nová zpráva“, zadá název/předmět, systém vytvoří zprávu ve stavu k odeslání s prázdným obsahem, admin ji vyplní v blokovém editoru, zkontroluje v náhledu a poté ji může odeslat. Pokrývá přípravu zprávy od názvu po detail s akcemi Upravit / Odeslat.


**Uživatelský průběh**
1. Admin na výpisu zpráv klikne **„＋ Nová zpráva“** → modal **Nová zpráva**.
2. Admin vyplní **Název zprávy/Předmět emailu\*** (např. „Plánovaná odstávka služeb“) → **Vytvořit** (nebo **Zrušit**/×) → systém vytvoří zprávu a otevře **Detail zprávy k odeslání** s prázdným obsahem („＋ Vyplnit zprávu“).
3. Admin klikne na **Vyplnit zprávu** → otevře se **Editor** se záložkou Editace.
4. V editoru vyplní **Nadpis emailu** a obsah bloku **Text**; další bloky přidá tlačítky **Rich text / Text / Seznam / Kód / Tlačítko** (nebo ikonami mezi bloky); nepotřebný blok odstraní ×.
5. Přepne na **Náhled** → systém vykreslí e-mail s hlavičkou a patičkou ActiJobs.
6. Klikne **Uložit** → zpráva se uloží a detail zobrazí náhled s tlačítky **Upravit** / **Odeslat**.
7. **Odeslat** → pokračuje flow odeslání (viz Zprávy k odeslání); **Upravit** → zpět do editoru.


**Pravidla**
- Název zprávy je zároveň **předmětem e-mailu** (pole „Název zprávy/Předmět emailu*“).
- Nová zpráva vzniká prázdná – v detailu se zobrazí výzva „Vyplnit zprávu“, dokud se nevyplní obsah.
- Obsah se skládá z bloků, každý blok lze odebrat (×) a mezi bloky vkládat další.
- Náhled vykresluje e-mail s hlavičkou ActiJobs a patičkou (ActiUnit s.r.o., Kaprova 42/14, 110 00 Praha 1, Česká republika, IČO 24736759, DIČ CZ24736759, ©2023 ActiJobs.com).
- Po uložení se v detailu zobrazí akce Upravit / Odeslat.


**Rozpory**
- **Blok „Kód“ vs. „Promo kód“**: tato stránka (text i screenshoty #5/#6) uvádí blok **Kód**; stránka Editor zpráv uvádí a zobrazuje **Promo kód**. Pravděpodobně starší/novější verze editoru.
- **Tlačítko Uložit vs. Hotovo**: zde „Uložit“, na stránce Editor zpráv „Hotovo“.
- **Proměnné**: tato stránka je nezmiňuje; Editor zpráv ukazuje vkládání proměnných `@DatumOd`, `@DatumDo`.
- Není popsána validace prázdného názvu při kliku na Vytvořit, chování × (neuložené změny) ani maximální počet bloků.
- Screenshot #7 „Náhled“ má stále dole tlačítko „Uložit“ (ne Hotovo).


## Editor zpráv (`admin/zpravy/editor-zprav`)

- URL: https://bookstack.vpn.actijobs.com/books/zpravy/page/editor-zprav · důvěryhodnost: střední – 2 screenshoty plně ukazují editor i náhled včetně proměnných, ale liší se od stránky „Nová zpráva“ (blok Promo kód vs. Kód, tlačítko Hotovo vs. Uložit).

**Shrnutí**
**Editor e-mailové zprávy** (blokový builder obsahu) a **náhled výsledného e-mailu** s hlavičkou a patičkou ActiJobs. Admin v něm skládá tělo zprávy z bloků (Text, Rich text, Seznam, Promo kód, Tlačítko), může vkládat proměnné jako `@DatumOd` a `@DatumDo`, přepnout na náhled a potvrdit tlačítkem Hotovo.


**Uživatelský průběh**
1. Admin otevře editor zprávy (z detailu zprávy / tlačítka Upravit) → výchozí tab **Editace**.
2. Vyplní **Nadpis emailu** (předmět e-mailu).
3. Píše obsah do bloku **Text** (nadpis + tělo) a vkládá proměnné `@DatumOd`, `@DatumDo`.
4. Tlačítky **Rich text / Text / Seznam / Kód / Tlačítko** (nebo ikonami mezi bloky) přidává další bloky; × blok odstraní; v Seznamu přidává položky „＋ přidat položky“.
5. V bloku **Tlačítko** vyplní „Text v tlačítku“ a „Odkaz“; v bloku **Promo kód** vloží promokód.
6. Přepne na **Náhled** → systém vykreslí výsledný e-mail s hlavičkou ActiJobs, textem a patičkou; proměnné jsou nahrazeny hodnotami.
7. Klikne **Hotovo** → uloží obsah zprávy.


**Pravidla**
- Tělo e-mailu je složené z bloků; každý blok lze odebrat ×.
- Do textu lze vkládat proměnné (např. `@DatumOd`, `@DatumDo`), které se v náhledu vyplní konkrétními hodnotami.
- Náhled vždy obalí obsah hlavičkou ActiJobs (logo + předmět) a patičkou firmy ActiUnit (adresa, IČO, DIČ) + odkazem „klikněte zde“.
- Potvrzení editoru tlačítkem **Hotovo**.


**Rozpory**
- **Lišta přidání bloku vs. existující bloky**: dole je tlačítko **Kód**, ale blok v editoru se jmenuje **Promo kód**; text stránky uvádí bloky „Text, Rich text, Seznam, Promo kód a Tlačítko“. Není vysvětleno, co blok Promo kód dělá (jaké pole obsahuje – na screenshotu prázdný).
- **Hotovo vs. Uložit**: zde Hotovo, na stránce Nová zpráva Uložit.
- **Kód vs. Promo kód**: Nová zpráva má blok Kód, Editor zpráv Promo kód.
- Screenshot #1 má URL řádek? Ne (jen vzhled editoru); v sekci Smluvní dokumenty je vidět, že editor běží na `http://www.actijobs.cz`.
- Text nepopisuje validace (povinný předmět, prázdné bloky) ani co se stane s neuloženými změnami při kliku ×.


## Smluvní dokumenty – Výpis a detail (`admin/nastaveni-O0t/smluvni-dokumenty-vypis-a-detail`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-vypis-a-detail · důvěryhodnost: střední – 18 screenshotů pokrývá celý životní cyklus dokumentu (výpis, prázdný stav, detail aktivní/neaktivní, země, překlady, nový dokument, smazání), text je ale místy neúplný a jedna hodnota na výsledkovém modalu nesedí (Česká Republika NL-BE).

**Shrnutí**
Administrace **smluvních dokumentů** (obchodní podmínky apod.) v sekci Nastavení → Smluvní dokumenty → Dokumenty. Umožňuje filtrovat dokumenty podle státu a typu, zobrazit detail dokumentu s přiřazenými zeměmi, dalšími jazykovými překlady a verzemi, přidávat/odebírat země a překlady, zakládat nové dokumenty (originál stát + typ + interní popisek + typ klienta) a mazat je.


**Uživatelský průběh**
1. Admin otevře **Nastavení → Smluvní dokumenty → Dokumenty** → výpis dokumentů s filtry Státy a Typ dokumentu.
2. Filtr **Státy** / **Typ dokumentu** → seznam se přefiltruje (případně prázdný stav „Zatím zde není žádný smluvní dokument“).
3. Klik na řádek dokumentu → **Detail** (aktivní dokument: Země, Další překlady, Verze dokumentu; neaktivní: jen Země, prázdné sekce).
4. **Přidání země**: v detailu klik **＋** u sekce Země → modal **Země** se seznamem (Belgie, Německo, Rakousko, Slovensko) a vyhledáváním → výběr země → potvrzení „Opravdu si přejete přidat tuto zemi ?“ + zaškrtnutí **„Uvědomuji si, ze zemi již nelze smazat“** → **Přidat** (aktivní až po zaškrtnutí) → **„Tato země bylo úspěšně přidána“** → **Ok**. Větev **Zavřít**/× zruší.
5. **Přidání překladu**: v detailu klik **＋** u sekce Další překlady → modal **Další překlady** (Deutsch (Belgien), English, Français (Belgique), Italiano (Svizzera)) → výběr → přidá se řádek s košem.
6. **Smazání překladu**: v detailu klik **koš** u překladu → modal **Smazat překlad** s upozorněním → zaškrtnout **„Potvrzuji, že chci smazat tento jazyk“** → **Smazat** → **„Tento překlad byl úspěšně smazán“** → **Ok** (větev Zpět/×).
7. **Přidání dokumentu**: výpis → **＋ Přidat dokument** → modal **Nový dokument** → vyplnit **Stát originálu\***, **Typ dokumentu\***, **Interní popisek\***, **Typ klienta\*** (toggle Firmy / Uchazeči) a případně **Zobrazit dokument i v odpovědi uchazeče** → **Uložit** (nebo Zrušit) → **„Tento dokument byl úspěšně přidán“** + název + země → **Ok**.
8. **Smazání dokumentu**: v detailu neaktivního dokumentu klik **koš** v hlavičce → modal **Smazat dokument** → zaškrtnout **„Potvrzuji, že chci smazat tento dokument“** → **Smazat** → **„Tento dokument byl úspěšně smazán“** → **Ok**.


**Pravidla**
- Dokument je **Aktivní** (má vyplněné verze/překlady) nebo **Neaktivní**; aktivní dokument v detailu nemá koš v hlavičce, neaktivní ano.
- Přidání země je **nevratné** – po zaškrtnutí potvrzení „Uvědomuji si, ze zemi již nelze smazat“; tlačítko Přidat je aktivní až po zaškrtnutí.
- Při smazání překladu platí: „Pokud smažeš překlad, nové dokumenty nebude možné vyplnit v tomto překladu. Vystavené dokumenty zůstanou nadále v tomto překladu.“ Tlačítko Smazat aktivní až po zaškrtnutí.
- Smazání dokumentu vyžaduje zaškrtnutí „Potvrzuji, že chci smazat tento dokument“.
- „Zobrazit dokument i v odpovědi uchazeče“ řídí zobrazení dokumentu v odpovědi uchazeče.
- „Typ klienta“ přepínače Firmy / Uchazeči určují cílovou skupinu dokumentu.
- „Interní popisek“ se zobrazuje pouze v adminu.
- Všechna pole formuláře Nový dokument jsou povinná (hvězdička *).


**Rozpory**
- **#15 výsledek**: „Česká Republika NL-BE“ – kód země neodpovídá zemi (mock chyba).
- **Checkbox „Zobrazit dokument i v odpovědi uchazeče“**: je jen v prázdném formuláři #13, chybí ve vyplněném #14, přesto ho text zmiňuje právě u vyplněného; výchozí stav Typ klienta je v #13 (Firmy off, Uchazeči on) vs. #14 (Firmy on, Uchazeči off).
- **#8 text**: „Tato země bylo úspěšně přidána“ (screenshot) vs. „Tato země byla úspěšně přidána“ (text).
- **Detail neaktivní**: text „dokument má jen země, bez dalších překladů a verzí“ vs. screenshot se sekcemi Další překlady a Verze dokumentu (prázdné s ＋).
- **Dva identické neaktivní dokumenty** „Obchodní podmínky pro zaměstnavatele / Švýcarsko“ v #1 (jeden bez chipů, druhý s DE-CH, FR-CH).
- **Tykání vs. vykání** v modalech („smažeš“, „Potvrzuji“ vs. „přejete“).
- Chybí popis, co přesně dělá „Aktivní/Neaktivní“ přechod (jak se dokument stane aktivním), a co dělá tlačítko „…“ u verze (viz stránka Verze).
- Ikona diamantu u CS-CZ/DE-CH v chipu země není v tomto textu vysvětlená (vysvětluje ji Nápověda na stránce Verze: originální jazyková verze).


## Smluvní dokumenty – Verze (`admin/nastaveni-O0t/smluvni-dokumenty-verze`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-verze · důvěryhodnost: střední – 25 screenshotů detailně pokrývá stavový automat verzí, vydávání, mazání, ukládání i editaci vystavené verze a stavy překladů; text místy používá nejasné termíny („Navyplněný jazyk“) a jeden výsledkový modal má starý titul.

**Shrnutí**
Správa **verzí smluvního dokumentu** a jejich překladů (jazykových lokalizací) v administraci. Verze dokumentu prochází stavy Nevyplněná → Částečně vyplněná → Připravená → Čeká na platnost (Vystavena) → Platná (Vystavena), případně Vystavena. Admin může verzi vystavit (s datem začátku platnosti a volbou vynucení potvrzení), editovat obsah po jazycích, ukládat změny (i již vystavené verze – jen formát) a mazat verze (u čekající na platnost s e-mailem o zneplatnění).


**Uživatelský průběh**
1. V detailu dokumentu u sekce **Verze dokumentu** admin klikne **＋** → založí se nová verze (Nevyplněná) / nebo otevře existující verzi.
2. U verze klikne **„…“** → modal **Možnosti** podle stavu:
   - Připravená: Vystavit, Náhled, Editovat, Smazat (Vystavit je nedostupné, pokud existuje verze ve stavu „Čeká na platnost“ – podtext „Vystavit můžeš až ve chvíli kdy neexistuje verze "Čeká na platnost"“).
   - Připravená s čekající verzí: Vystavit zešedlé, ostatní aktivní.
   - Čeká na platnost: Náhled, Editovat, Smazat.
   - Platná: Náhled, Editovat.
3. **Vystavit**: Možnosti → Vystavit → modal „Vystavit verzi“ (Opravdu si přeješ vystavit tuto verzi? + „Verze č.N“ + „Bude odeslán informační email“) → vyplnit **Datum začátku platnosti\*** a případně zapnout **Vynutit potvrzení dokumentu** → **Vystavit** → modal „Smazat verzi“ (sic) s hláškou **„Tato verze byla úspěšně vystavena“** → Ok. Verze přejde do **Čeká na platnost** (s badge Vystavena) a po datu do **Platná**.
4. **Smazat verzi (Připravená/obecná)**: Možnosti → Smazat → modal „Smazat verzi“ (Opravdu si přejěš smazat tuto verzi? + Verze č.N) → zaškrtnout **„Potvrzuji, že chci smazat tuto verzi dokumentu“** → **Smazat** → **„Tato verze byla úspěšně smazána“** → Ok.
5. **Smazat verzi (Čeká na platnost)**: Možnosti → Smazat → modal „Smazat verzi“ s oranžovým boxem **Pozor: Bude odeslán email o zneplatnění této verze podmínek z důvodu administrativní chyby** → zaškrtnout potvrzení → Smazat → **„Tato verze byla úspěšně smazána“** → Ok.
6. **Editace / Náhled**: Možnosti → Editovat → editor verzí (taby Editace | Náhled, jazykové chipy, blok „Html kód“); Náhled → render dokumentu (nebo „＋ Vytvořit dokument“ u prázdného jazyka).
7. **Uložit (nevystavená verze)**: v editoru **Uložit** → modal „Uložit dokument“ (Opravdu si přej …


**Pravidla**
- **Stavový automat verze**: Nevyplněná → Částečně vyplněná → Připravená → Čeká na platnost (+ Vystavena) → Platná (+ Vystavena); samostatný stav Vystavena.
- **Vystavit lze jen tehdy, když neexistuje verze ve stavu „Čeká na platnost“** (jinak je položka Vystavit zešedlá s vysvětlením).
- Vystavení vyžaduje **Datum začátku platnosti** (povinné *), odešle se **informační e-mail**; volba **Vynutit potvrzení dokumentu** zobrazí všem uživatelům potvrzovací stránku a bez potvrzení nemohou využívat účet.
- Smazání verze vyžaduje zaškrtnutí potvrzení; u verze ve stavu **Čeká na platnost** se navíc odešle **e-mail o zneplatnění této verze podmínek z důvodu administrativní chyby**.
- U **již vystavené verze** lze upravovat **pouze formát, nikoliv obsah**; o úpravách nebude nikdo notifikován (vyžaduje explicitní zaškrtnutí).
- Po uložení se zobrazí seznam jazyků, kde byly změny provedeny, a volba Zavřít editaci / Pokračovat v úpravě.
- **Stavy překladů (jazyků)**: Vyplněný (má obsah), Nevyplněný (bez obsahu), Navázaný/Provázaný (automaticky přebírá obsah z jiného jazyka – v editoru read-only, hláška „Jazyková verze DE-BE je automaticky převzatá z jazykové verze DE-DE“), Originální (diamant).
- Verze ve stavu „Platná“ nabízí jen Náhled a Editovat (nelze smazat/vystavit).


**Rozpory**
- **#6 titulek „Smazat verzi“** u výsledku vystavení („Tato verze byla úspěšně vystavena“) – zjevně starý modal.
- **„Navyplněný jazyk“** v textu („stav překladu po doplnění“) je nejasný pojem; screenshot #23 „Překlad – navyplněný“ ukazuje prázdný náhled s „＋ Vytvořit dokument“. Pravděpodobně překlep (možná „nevyplněný“ / „napůl vyplněný“).
- **Terminologie překladů**: text „Navázaný jazyk“, Nápověda „Provázaný jazyk z jiné země“, editor „automaticky převzatá z jazykové verze“.
- **Tykání v modalech** („Opravdu si přejěš…“, „Vystavit můžeš…“, „Ukládáš úpravy…“) – na screenshotu je u „přejěš“ vidět překlep („přejěš“ místo „přeješ“).
- **Tlačítko „…“ vs. lupa** v seznamu verzí: starší varianta má u řádku jen Vystavena lupu, novější „…“.
- Text „Verze čekající na platnost: Výsledek: Tato verze byla úspěšně smazána…“ je v sylabu vět uvozen matoucně (výsledek je před popsáním oken).
- Chybí popis, kdo a jak zakládá novou verzi (zda ＋ ihned vytvoří Verze N+1), a jak se počítá datum „od–do“ (validita verze).


## Typy dokumentu (`admin/nastaveni-O0t/typy-dokumentu`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/typy-dokumentu · důvěryhodnost: střední – 15 screenshotů pokrývá výpis, prázdný stav, přidání (včetně validace a chyby bez lokalizace), úpravu s diffem i smazání (včetně blokace při použití); drobná nekonzistence v kódech jazyků (CZ-CS vs. CS-CZ) a v popisu prázdného stavu v textu.

**Shrnutí**
Správa **typů smluvních dokumentů** (např. Obchodní podmínky pro zaměstnavatele / uchazeče) v administraci. Typ dokumentu určuje, jaké dokumenty lze vytvářet, a nese název v několika jazycích (lokalizacích). Admin typy přidává, upravuje (vidí diff změn a dopad na navázané lokalizace) a maže; použité typy (přiřazené k publikovanému smluvnímu dokumentu) smazat nelze.


**Uživatelský průběh**
1. Admin otevře **Nastavení → Smluvní dokumenty → Typy dokumentů** → seznam typů s jazykovými chipy.
2. Přepnutí jazykového chipu (CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT) → názvy typů se zobrazí v daném jazyce.
3. **Přidání typu**: **＋ Přidat typ dokumentu** → modal „Přidat typ dokumentu“ → vyplnit názvy pro CZ-CS, SK-SK, EN-GB, DE-DE (všechna pole povinná) → **Přidat**.
   - Prázdné/neúplné → validace „Všechny označené položky jsou povinné“ (červené rámečky).
   - Pokus bez jediné lokalizace → chybový modal „Typ dokumentu není možné přidat“ / Důvod: „Není přidána žádná lokalizace“ → Ok.
   - Úspěch → **„Typ dokumentu byl přidán“** → Ok.
4. **Úprava typu**: u řádku klik **„…“** → **Možnosti** → **Editovat** → modal „Upravit typ dokumentu“ (předvyplněné názvy) → úprava → **Pokračovat** → potvrzovací modal se diffem (co se mění, změna se promítne i pro navázané lokalizace DE-BE, DE-CH) → **Uložit** → **„Úpravy tohoto typu dokumentu byly úspěšně uloženy“** → Ok.
5. **Smazání typu**: **Možnosti** → **Smazat** → modal Smazat typ dokumentu s checkboxem → zaškrtnout → Smazat.
   - Je-li typ přiřazen k publikovanému smluvnímu dokumentu → chybový modal „Tento typ dokumentu není možné smazat“ / Důvod: „Tento typ dokumentu je přiřazen k publikovanému smluvnímu dokumentu“ → Ok (nelze smazat).
   - Jinak → **„Toto typ dokumentu byl úspěšně smazán“** → Ok.


**Pravidla**
- Všechny jazykové názvy (označené) jsou **povinné** („Všechny označené položky jsou povinné“).
- Typ dokumentu **nelze přidat bez lokalizace** (Důvod: „Není přidána žádná lokalizace“).
- Změna názvu se **promítne i pro navázané lokalizace** (DE-BE, DE-CH) – uvádí helper i diff modal.
- Typ **nelze smazat**, je-li přiřazen k **publikovanému smluvnímu dokumentu** (chybové hlášení s důvodem).
- Smazání vyžaduje zaškrtnutí potvrzení „Potvrzuji, že chci smazat tento typ dokumentu“ (tlačítko Smazat aktivní až po zaškrtnutí).
- Jazyky v seznamu jsou 7 (včetně NL-BE, FR-BE, DE-AT), ale formulář Přidat/Upravit edituje jen 4 (CZ-CS, SK-SK, EN-GB, DE-DE) – ostatní jsou navázané lokalizace.


**Rozpory**
- **Kód jazyka**: formulář používá label **CZ-CS**, výpis i ostatní stránky **CS-CZ** (pravděpodobně překlep v UI).
- **Jazyky**: výpis má chipy CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT, ale formulář edituje jen CZ-CS, SK-SK, EN-GB, DE-DE (EN-GB v chipové liště není, NL-BE/FR-BE/DE-AT ve formuláři nejsou) – vysvětleno jen částečně helperem o navázaných lokalizacích (DE-BE, DE-CH).
- **Popis prázdného stavu v textu** omylem opakuje text přehledu místo „žádný typ dokumentu“.
- **#15 gramatika**: „Toto typ dokumentu byl úspěšně smazán“.
- **#10 „Opravdu si přejěš…“** (tykání, překlep).
- Text u úpravy typu nepopisuje, co přesně znamená „…“ menu (na screenshotech Možnosti Editovat/Smazat) a zda lze měnit i přiřazení k dokumentům.


## Lokalizace (`admin/nastaveni-O0t/lokalizace`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/lokalizace · důvěryhodnost: střední – 28 screenshotů detailně pokrývá výpis, všechny varianty Možností, publikování/odpublikování (včetně blokací), navázání na originál, převod na originál, smazání a 9krokové přidání lokalizace; drobné nekonzistence v labelech tlačítek a v počtu kroků.

**Shrnutí**
Správa **lokalizací dokumentů** (jazykových překladů položek dokumentu) v administraci. Lokalizace je buď **Originál**, nebo **Navázaná** na jiný originál (automaticky přebírá překlady), a lze ji **Publikovat / Odpublikovat**. Admin zakládá nové lokalizace (výběr jazyka, typ Originál/Navázaná), publikuje je (jen když jsou vyplněné všechny položky), odpublikuje (jen když není přiřazená ke státům a nemá navázané lokalizace), převádí na originál, navazuje na jiný originál a maže (nevratně).


**Uživatelský průběh**
1. Admin otevře **Nastavení → Lokalizace** → výpis lokalizací se stavem (Originál / Navázaná, Publikovaná / Nepublikovaná).
2. U lokalizace klik **„…“** → **Možnosti** podle kombinace stavu:
   - Publikovaná navázaná: Odpublikovat, Navázat na jinou lokalizaci.
   - Nepublikovaná navázaná: Publikovat, Navázat na jinou lokalizaci, Smazat.
   - Publikovaná originál: Odpublikovat, Převést na originál.
   - Nepublikovaná originál: Publikovat, Převést na originál, Smazat.
3. **Publikovat**: Možnosti → Publikovat.
   - Nejsou vyplněné položky → modal „Publikovat lokalizaci“ ✗ „Tuto lokalizaci není možné publikovat, protože nejsou vyplněny některé položky“ + seznam Položky k vyplnění (Profese 150/2000, Typy zaměstnavatelů 1/3) → Ok.
   - Vyplněno → potvrzení „Opravdu si přeješ publikovat tuto lokalizaci ?“ → **Publikovat** → ✓ „Tato lokalizace byla úspěšně publikována“ → Ok.
4. **Odpublikovat**: Možnosti → Odpublikovat.
   - Je přiřazená ke státům nebo má navázané lokalizace → modal ✗ „Tuto lokalizaci není možné odpublikovat“ + Důvod (Přiřazen k těmto státům: Švýcarsko; Jsou na ni navázány jiné lokalizace: DE-BE, DE-AT) → Ok.
   - Jinak → potvrzení „Opravdu si přeješ odpublikovat tuto lokalizaci ?“ → **Odpublikovat** → ✓ „Tato lokalizace byla úspěšně odpublikována“ → Ok.
5. **Navázat na jinou lokalizaci**: Možnosti → Navázat na jinou lokalizaci → potvrzení „Opravdu si přeješ tuto lokalizaci navázat na jiný originál ?“ (DE-AT → DE-DE, upozornění že původní překlady budou smazány a převzaty z nového originálu) → **Navázat** → ✓ „Tato lokalizace byla úspěšně navázána na jiný originál“ → Ok.
6. **Převést na originál**: Možnosti → Převést na originál → potvrzení (DE-AT, „Systém vygeneruje položky z originálu a přepojí na nové položky.“) → **Převést** → ✓ „Tato lokalizace byla úspěšn …


**Pravidla**
- Lokalizace je buď **Originál** (překlady se vyplňují), nebo **Navázaná** (překlady se automaticky přebírají ze zvoleného originálu; nelze je vyplnit).
- **Publikovat** lze jen když jsou vyplněné všechny položky (jinak chybí seznam Položky k vyplnění s počty).
- **Odpublikovat** nelze, pokud je lokalizace **přiřazena ke státům** nebo na ni jsou **navázány jiné lokalizace** (uvede se důvod).
- **Navázání na jiný originál** smaže všechny původní přeložené položky a převezme je z nového originálu.
- **Převod na originál** vygeneruje položky z originálu a přepojí na nové položky (lokalizace přestane být navázaná).
- **Smazání** je nevratné a smaže všechny překlady lokalizace (vyžaduje zaškrtnutí „Chápu, že tato akce je nevratná…“).
- Lokalizace mohou být Publikované / Nepublikované.
- Při zakládání Navázané lokalizace je nutné, aby existovala jiná lokalizace, na kterou lze navázat, a musí se vybrat zdroj.


**Rozpory**
- **Label tlačítka přidání**: na výpisu „＋ Přidat jazyk“ (#1), v prázdném stavu „＋ Přidat lokalizaci“ (#2).
- **Tlačítko „Vystavit“ v kroku Výběr typu** (#21, #23, #26) místo očekávaného „Pokračovat“ / „Přidat“ – pravděpodobně copy-paste chyba z verzí; v #22 (Originál) je správně „Pokračovat“.
- **Text výsledku přidání**: #25 „Tento jazyk byl úspěšně přidán“ vs. #28 „Tato lokalizace byla úspěšně přidána“ (dva různé běhy / starší screenshot).
- **Kód jazyka FR**: v #1 „FR - FR“ s mezerami, jinde „CS-CZ“/“DE-DE“ bez mezer; v kroku přidání jsou kódy také s mezerami („CS - CZ“, „DE - AT“).
- **Počet kroků**: text popisuje průběh „výběr jazyka, navázání na originál a potvrzení vytvoření lokalizace“; screenshoty ukazují 9 očíslovaných kroků (dva různé průběhy – Originál a Navázaná přes různé validace).
- **Důvod blokace odpublikování**: screenshot uvádí stát „Švýcarsko“, ale lokalizace je Deutsch DE-DE – může jít o mock data; není vysvětleno, jak se lokalizace přiřazuje ke státům (stránka Smluvní dokumenty – detail, sekce Země).
- Text „Navyplněný“ se této stránky netýká; terminologie „Navázaná“ vs. „Provázaný jazyk“ na stránce Verze.
- Chybí popis vyhledávání v seznamu lokalizací a co přesně znamená „Převést na originál“ pro existující originály (kolik originálů může být).


## Státy – Výpis (`admin/nastaveni-O0t/staty-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vypis · důvěryhodnost: vysoká – text přesně odpovídá jedinému screenshotu (seznam dvou států s vlajkami + Přidat stát), jde o jednoduchou vstupní obrazovku do nastavení států.

**Shrnutí**
Vstupní obrazovka **nastavení států** v administraci. Určuje, pro které země lze nabízet služby a jak se chovají fakturační, bankovní a platební údaje. Admin zde vidí seznam dostupných států s vlajkou a názvem, může přidat nový stát a kliknutím na řádek se dostane do detailu státu s veškerým nastavením.


**Uživatelský průběh**
1. Admin v sidebaru klikne **Nastavení** → otevře se **Nastavení států** (výpis států).
2. Admin klikne na řádek státu (např. **Česká Republika**) → otevře se **Detail státu** s veškerým nastavením (API služby, Výchozí jazyk, Měna, Fakturační údaje ActiUnit, Formáty faktur, Bankovní údaje ActiUnit, Sazby DPH, Platební metody).
3. Admin klikne **„＋ Přidat stát“** → založí/otevře přidání nového státu (konkrétní modal na této stránce není vyfocený; navazuje na nastavení států).


**Pravidla**
- Státy určují, pro které země lze v administraci nabízet služby a jak se chovají fakturační, bankovní a platební údaje.
- Kliknutím na řádek státu se otevře jeho detail s veškerým nastavením.
- Viditelné jsou jen státy, které jsou v systému založené (v mocku Česká Republika a Slovensko).


**Rozpory**
- Na stránce chybí contact sheet; k dispozici je jen 1 screenshot, který je plně čitelný.
- Není vyfocené, co se stane po kliknutí na **„＋ Přidat stát“** (dialog/pole) – ani text to nepopisuje.
- Text ukazuje na stránky Státy – Bankovní údaje a Fakturační údaje, ale ne na samostatnou stránku „Státy – Formáty faktur / Sazby DPH / Platební metody / Měna“ (ty existují v knize Nastavení).
- Chybí informace o pořadí/řazení států, počtu a tom, zda lze stát smazat (na výpisu žádná akce není).


## Státy – Detail státu (`admin/nastaveni-O0t/staty-detail-statu`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-detail-statu · důvěryhodnost: vysoká – 2 screenshoty (sbalené a rozbalené sekce) sedí s textem a ukazují všechny sekce i jejich obsah; drobný nesoulad je jen v demo datech (Výchozí jazyk „Deutsch DE - CHF“ pro Českou Republiku a OSS zapnuto).

**Shrnutí**
**Detail státu** v administraci zobrazuje veškeré nastavení platné pro danou zemi – API služby, výchozí jazyk, měnu, fakturační údaje ActiUnit, formáty faktur, bankovní údaje ActiUnit, sazby DPH a platební metody. Slouží jako rozcestník/nastavení pro správu služeb a financí v jednotlivých zemích.


**Uživatelský průběh**
1. Admin na výpisu států klikne na stát → otevře se **Detail státu** (výchozí stav: sekce sbalené/rozbalené dle screenshotů).
2. Klik na šipku/sekci → rozbalí/zbalí obsah sekce (API služby, Výchozí jazyk, Měna, …).
3. Přepnutí **selectu státu** (vlajka + název) → načte se detail jiného státu.
4. U **API služeb** admin přepne toggle (Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce) → zapnuto/vypnuto.
5. U sekcí s tužkou (Výchozí jazyk, Měna, Fakturační údaje ActiUnit, Formáty faktur, Bankovní údaje ActiUnit, Sazby DPH, Platební metody) klik na **tužku** → otevře se odpovídající editace (např. Státy – Fakturační údaje, Státy – Bankovní údaje, Státy – Formáty faktur, Státy – Sazby DPH, Státy – Platební metody, Státy – Měna).
6. U **Platebních metod** klik na červené × odebere metodu; u **Formátů faktur** × odebere formát (PDF/ISDOC).
7. Přepínač **Fakturace v režimu OSS (Slovenská DPH)** → zapnuto/vypnuto (vypnutí má potvrzovací modal „Opravdu si přejete vypnout tento režim?“ – viz Státy – Fakturační údaje).


**Pravidla**
- Detail státu sdružuje veškeré nastavení platné pro zemi; změny se provádějí v dílčích editacích (tužka) nebo přepínači.
- API služby lze pro stát individuálně zapnout/vypnout (Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce).
- Platební metody a formáty faktur lze odebírat (×); přidávání viz samostatné stránky (Platební metody, Formáty faktur).
- Fakturace v režimu OSS (Slovenská DPH) je přepínač; jeho vypnutí vyžaduje potvrzení (viz Státy – Fakturační údaje).
- Sazba DPH se nastavuje pro „Digitální produkt“ (v mocku 21 %).
- Fakturační a bankovní údaje ActiUnit se editují přes modaly (viz Státy – Fakturační údaje / Bankovní údaje).


**Rozpory**
- **Výchozí jazyk pro ČR = Deutsch DE - CHF** ve screenshotu (mock hodnota; nesedí k České Republice).
- Text v seznamu sekcí uvádí u Fakturačních údajů „přepínač Fakturace v režimu OSS (Slovenská DPH)“ – na screenshotu je u ČR zapnutý, na stránce Fakturační údaje je v jedné variantě vypnutý.
- Text nepopisuje, zda sekce „API služby“ obsahuje i tlačítko tužky (na screenshotu není vidět) a jak se ukládají toggly (ihned vs. tlačítko Uložit – na screenshotu žádné Uložit není).
- Chybí popis, co dělá ikona × u platebních metod (okamžité odebrání bez potvrzení?) a jak se metody přidávají (viz stránka Státy – Platební metody).
- V mocku je u „Fakturační údaje ActiUnit“ tlačítko tužka i přes toggle OSS zvlášť.


## Státy – Bankovní údaje (`admin/nastaveni-O0t/staty-bankovni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-bankovni-udaje · důvěryhodnost: vysoká – 14 screenshotů pokrývá přidání i úpravu bankovních údajů včetně obou chybových stavů, potvrzení, porovnání původního/nového účtu a tokenu; drobná mock nekonzistence je v tom, že původní a nový účet mají na screenshotu shodné hodnoty.

**Shrnutí**
Správa **bankovních údajů ActiUnit pro daný stát** v administraci. Otevírá se z detailu státu tlačítkem editace (tužka) u sekce **Bankovní údaje ActiUnit**. Admin vybere banku a zadá API token, systém z tokenu načte název účtu, číslo účtu, IBAN a SWIFT, ověří platnost tokenu a jedinečnost účtu mezi státy, nechá vše potvrdit a poté umožní účet změnit nebo aktualizovat token.


**Uživatelský průběh**
1. Admin v **Detailu státu** klikne u sekce **Bankovní údaje ActiUnit** na tužku → otevře se modal **Přidat bankovní údaje** (pokud ještě nejsou) nebo **Úprava bankovních údajů**.
2. **Přidání**: vybere **Banku** (FIO) a zadá **Token** → **Pokračovat**.
   - Systém token ověří: neplatný → modal ✗ **„Tento token není platný“** (zobrazí token) → **Zpět**.
   - Účet už používá jiný stát → modal **„Tento účet je již používán pro stát "Slovensko"“** + číslo účtu → **Zpět**.
   - OK → rekapitulace **„Opravdu si přejete přidat tyto bankovní údaje ?“** (banka, název účtu, číslo účtu, IBAN, SWIFT) → **Přidat** (nebo Zpět) → **„Tyto bankovní údaje byly přidány“** + rekapitulace → **Ok**.
3. **Úprava**: modal **Úprava bankovních údajů** → vybere Banku (FIO) a zadá **Nový token** → **Pokračovat**.
   - Chybové větve stejné: „Tento token není platný“ (se zobrazeným tokenem) a „Tento účet je již používán pro stát "Slovensko"“ (s číslem účtu) → Zpět.
   - Úspěch: potvrzení **„Opravdu si přejete změnit bankovní účet ?“** s porovnáním **Původní účet** vs. **Nový účet** → **Změnit** → **„Bankovní účet byl změněn“** → **Ok**.
4. **Aktualizace tokenu u stávajícího účtu**: potvrzení **„Opravdu si přejete aktualizovat token pro tento účet ?“** s řádky účtu → **Aktualizovat** → **„Bankovní účet byl změněn“** → **Ok**.
5. Větev **Zpět** / × vrací na předchozí krok / zavírá modal.


**Pravidla**
- Token se validuje u banky: neplatný token → **„Tento token není platný“**.
- Účet lze mít přiřazený jen jednomu státu: pokud už je používán (např. pro stát „Slovensko“), zobrazí se **„Tento účet je již používán pro stát "Slovensko"“** + číslo účtu.
- Z bankovního tokenu se načte název účtu, číslo účtu, IBAN a SWIFT (zobrazí se v rekapitulaci).
- Přidání i změna účtu vyžadují potvrzení; aktualizace tokenu má vlastní potvrzení „Opravdu si přejete aktualizovat token pro tento účet ?“.
- Po úspěchu se zobrazí výsledkový modal s ✓ a tlačítkem Ok.


**Rozpory**
- **#11 porovnání účtů**: původní i nový účet mají shodné hodnoty (FIO, Jobs.cz, 2900480379/2010, stejný IBAN/SWIFT) – mock; není vidět, jak vypadá skutečně odlišný nový účet.
- **#14 výsledek**: po aktualizaci tokenu se zobrazí „Bankovní účet byl změněn“ (ne „Token byl aktualizován“) – text to zmiňuje („stejné potvrzení po aktualizaci tokenu“).
- **#4 ikona**: u chyby „účet je již používán“ je růžový kruh s ✓ (podobně jako u chyb), ne ✗ jako u neplatného tokenu.
- Není popsáno, jaké banky lze v selectu Banka vybrat (na screenshotu jen FIO) ani jak se token získává.
- Není popsáno, jak se z tokenu pozná název účtu / IBAN / SWIFT (mock hodnoty).
- Není popsáno, zda lze bankovní údaje odebrat nebo změnit banku na jinou.


## Státy – Fakturační údaje (`admin/nastaveni-O0t/staty-fakturacni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-fakturacni-udaje · důvěryhodnost: střední – 10 screenshotů pokrývá OSS vypnutí, přidání fakturačních údajů (chyby, potvrzení, výsledek) i úpravu s více DIČ/městy a OSS; v recap modalu je změněné město „Praha 6 - Dejvice“, které se ale v předchozím formuláři nevyskytuje, a screenshot #2 nemá viditelné potvrzovací tlačítko.

**Shrnutí**
Nastavení **fakturačních údajů ActiUnit pro daný stát** – jaké údaje (firma, adresa, IČO, DIČ, města) se používají na fakturách. Otevírá se z detailu státu u sekce **Fakturační údaje ActiUnit**. Obsahuje načtení firmy z rejstříku podle IČO, validace (neexistující firma, špatný formát IČO), potvrzení a úpravu údajů včetně přepínače **Fakturace v režimu OSS (Slovenská DPH)** a možnosti více DIČ a více měst.


**Uživatelský průběh**
1. Admin v **Detailu státu** u sekce **Fakturační údaje ActiUnit** klikne na tužku → otevře se **Přidat fakturační údaje** (bez existujících údajů) nebo **Úprava fakturačních údajů**.
2. **Režim OSS**: admin přepne toggle Fakturace v režimu OSS → při vypínání se zobrazí potvrzení **„Opravdu si přejete vypnout tento režim ?“** s volbami **Ponechat** (zruší) / **Vypnout** (vypne).
3. **Přidání**: vybere **Stát** (Česká Republika), zadá **IČO** (`27604977`) a klikne na ikonu **obnovení** → systém načte údaje firmy z rejstříku.
   - Neexistující firma → **„Firma nebyla nalezena“**.
   - Neplatný formát → **„Špatný formát IČO“**.
   - Úspěch → potvrzení **„Opravdu si přejete přidat tyto fakturační údaje ?“** s rekapitulací firmy (ACTIUNIT s.r.o., adresa, IČO, DIČ) → **Přidat** (nebo Zpět) → **„Tyto fakturační údaje byly přidány“** + rekapitulace → **Ok**.
4. **Úprava**: modal **Úprava fakturačních údajů** → upraví pole tužkou (DIČ, Název společnosti, Ulice a číslo popisné/orientační, Město, PSČ), případně přepne **Fakturace v režimu OSS (Slovenská DPH)**:
   - Při zapnutém OSS lze přidávat další DIČ (řádek `CZ` + hodnota) a další města; další hodnoty se přidávají… (na screenshotu je vidět řádek s × pro odebrání; přidání nové hodnoty není na screenshotu zdokumentované).
   - **Pokračovat** → potvrzení **„Opravdu si přejete upravit tyto údaje ?“** s rekapitulací (změněná hodnota zvýrazněna magentově) → **Uložit** (nebo Zrušit) → **„Fakturační údaje firmy byly úspěšně upraveny“** → **Ok**.


**Pravidla**
- IČO se ověřuje proti rejstříku: neexistující firma → „Firma nebyla nalezena“; neplatný formát → „Špatný formát IČO“.
- Tlačítko s ikonou obnovení načte údaje firmy z rejstříku (název, adresa, DIČ, atd.).
- Režim **Fakturace v režimu OSS (Slovenská DPH)** lze vypnout jen po potvrzení „Opravdu si přejete vypnout tento režim ?“ (Ponechat / Vypnout).
- Při zapnutém OSS lze evidovat **více DIČ** a **více měst** (další hodnoty s × pro odebrání).
- Přidání i úprava vyžadují potvrzení s rekapitulací; změněná hodnota je v potvrzení zvýrazněná (magentově).
- Výsledek úpravy: „Fakturační údaje firmy byly úspěšně upraveny“.


**Rozpory**
- **#9 vs. #7/#8**: v potvrzení je město `Praha 6 - Dejvice` a DIČ `CZ27604797`, ale formulář ukazuje `Praha 5 - Smíchov` / `Praha 5 - Radlice` a DIČ `CZ Neuvedeno` / `CZ 27604745` – screenshoty jsou z různých běhů/mock dat.
- **#2 bez tlačítek**: modal „Přidat fakturační údaje“ nemá viditelné potvrzovací tlačítko (na rozdíl od jiných modalů); není jasné, zda akci spouští jen ikona obnovení.
- **#7/#8 popis „Přepínač Fakturace v režimu OSS (Slovenská DPH) je vypnutý/zapnutý“** sedí; na stránce Státy – Detail státu je ale OSS u ČR zobrazené jako zapnuté.
- Text: „s volbami Ponechat a Vypnout“ sedí; u OSS vypnutí není vysvětleno, co se stane s existujícími více DIČ/městy.
- Text u úpravy neříká, jak se přidává další DIČ/město (na screenshotu jen × pro odebrání).
- Nadpisy „Stát“ jsou ve formuláři dva (select nahoře + readonly pole dole) – není vysvětlen rozdíl.


## Státy – Formáty faktur (`admin/nastaveni-O0t/staty-formaty-faktur`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-formaty-faktur · důvěryhodnost: střední – jednovětý text + jeden screenshot modalu; chybí screenshot detailu státu se štítky a popis ukládání/validace. Drobný rozpor v labelu formátu („.PDF“ na obrázku vs. „PDF“ v textu).

**Shrnutí**
Dialog **Formáty faktur** určuje, v jakých formátech se pro daný stát vystavují faktury. Otevírá se z detailu státu v sekci **Formáty faktur**. Uživatel zaškrtne povolené formáty a uloží tlačítkem **Hotovo**; zvolené formáty se pak v detailu státu zobrazují jako štítky.


**Uživatelský průběh**
1. Admin otevře **Detail státu** → najde sekci **Formáty faktur** → klikne na její otevření (odkaz/řádek) → systém otevře dialog **Formáty faktur**.
2. Admin zaškrtne/odškrtne **.PDF** a/nebo **ISDOC** → checkbox se přepne.
3. Admin klikne **Hotovo** → systém uloží zvolené formáty → dialog se zavře a v detailu státu se zobrazí vybrané formáty jako štítky. (Přesný mechanismus ukládání/zavření není na screenshotu popsán.)
4. Klik na **✕** v hlavičce → zavření dialogu bez uložení (předpoklad z běžného UI vzoru, text neuvádí).


**Pravidla**
- Formáty určují, v jakých formátech se faktury pro daný stát vystavují.
- Hodnoty jsou výběrové (checkboxy) – lze vybrat žádný, jeden nebo oba formáty (text ani obrázek neuvádí validaci „alespoň jeden“).
- Zvolené formáty se propisují do detailu státu jako štítky.
- Žádná další pravidla (limity, výchozí hodnoty) nejsou uvedena.


**Rozpory**
- Text: „zaškrtávací pole PDF a ISDOC“ vs. screenshot: **„.PDF“** (s tečkou) a **„ISDOC“**.
- Chybí screenshot detailu státu se štítky a informace, zda musí být vybrán alespoň jeden formát, jaké jsou výchozí hodnoty a zda změna vyžaduje potvrzení.
- Není popsáno, zda klik na ✕ ukládá, nebo ruší změny.
- Není uvedeno, kdo přesně může dialog otevřít (jaká admin role).


## Státy – Měna (`admin/nastaveni-O0t/staty-mena`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-mena · důvěryhodnost: vysoká – text a screenshot modalu si odpovídají; chybí jen zachycení detailu státu a průběhu po kliknutí na jinou měnu.

**Shrnutí**
Dialog **Měny** slouží k výběru měny, v jaké se pro daný stát účtují služby. Otevírá se z detailu státu v sekci **Měna**. Uživatel vybere jednu měnu ze seznamu; aktuálně zvolená měna je označená teal fajfkou. Dialog je stejný komponent jako výběr měny při **Měny – Přidání měny**.


**Uživatelský průběh**
1. Admin otevře **Detail státu** → klikne na sekci **Měna** → systém otevře dialog **Měny** se seznamem měn a fajfkou u aktuálně zvolené.
2. Admin klikne na řádek měny → systém označí měnu fajfkou / nastaví ji jako měnu státu → dialog se zavře (nebo zůstane se změněnou fajfkou; text přesně neuvádí). Aktuálně zvolená měna = Česká koruna (CZK).
3. Klik na **✕** → zavření dialogu bez změny.
4. Výchozí/počáteční stav: žádná fajfka (pokud stát nemá měnu) – není na screenshotu, jen odvozeno.


**Pravidla**
- Měna určuje, v jaké měně se pro daný stát účtují služby.
- Vždy je zvolena nejvýše jedna měna (single select, fajfka).
- Číselník obsahuje 8 měn (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).
- Validace/omezení nejsou v textu uvedena.


**Rozpory**
- Text nadpis „Výběr měny“ vs. titulek modalu na screenshotu **„Měny“**.
- Není popsáno, co se stane po kliknutí na jiný řádek (zda se dialog rovnou zavře, nebo jen přesune fajfka) ani zda existuje potvrzení.
- Chybí screenshot detailu státu s vybranou měnou a stav bez zvolené měny.
- Text neuvádí, zda lze měnu vybrat i pro stát, který nemá žádnou lokalizaci apod.


## Státy – Sazby DPH (`admin/nastaveni-O0t/staty-sazby-dph`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-sazby-dph · důvěryhodnost: střední – text a jeden screenshot modalu sedí, ale chybí vyplněný stav, validace (rozsah, desetinná místa) i návaznost na detail státu.

**Shrnutí**
Dialog **Sazby DPH** určuje výši daně pro **digitální produkt** v daném státě. Otevírá se z detailu státu v sekci **Sazby DPH**. Obsahuje jedno pole **Digitální produkt** s příponou **% DPH** a tlačítko **Uložit**.


**Uživatelský průběh**
1. Admin otevře **Detail státu** → klikne na sekci **Sazby DPH** → systém otevře dialog **Sazby DPH**.
2. Admin zadá číslo do pole **Digitální produkt** (jednotka je dána příponou **% DPH**) → hodnota se zapíše.
3. Admin klikne **Uložit** → systém uloží sazbu DPH pro digitální produkt daného státu (zavření dialogu / potvrzení není na screenshotu).
4. Klik na **✕** → zavření dialogu bez uložení (předpoklad UI vzoru, text neuvádí).


**Pravidla**
- Sazba DPH určuje výši daně pro digitální produkt v daném státě.
- Jiné sazby (např. jiné typy produktů) nejsou zmíněny – existuje jen jedno pole „Digitální produkt“.
- Rozsah (0–100 %?), počet desetinných míst a chybové hlášky nejsou specifikovány.


**Rozpory**
- Chybí vyplněný stav, uložený výsledek, validace a chybové hlášky.
- Není popsáno, co je „Digitální produkt“ věcně (jaká služba) a zda se sazba používá i jinde.
- Není uvedeno, z koho detailu státu se dialog otevírá (jaké tlačítko/odkaz) a zda se hodnota zobrazuje v detailu státu.
- Není jasné, kdo smí sazbu měnit (role admina).


## Státy – Platební metody (`admin/nastaveni-O0t/staty-platebni-metody`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-platebni-metody · důvěryhodnost: vysoká – text i screenshot modalu si odpovídají (6 metod, ikony, checkboxy, tlačítko Uložit). Drobné rozdíly: text píše „přepínače“ (checkboxy s fajfkou), pomlčka v názvech („–“ vs „-“) a velikost písmen u Apple/Google pay.

**Shrnutí**
Dialog **Platební metody** určuje, které způsoby platby lze pro daný stát použít. Otevírá se z detailu státu v sekci **Platební metody**. Uživatel zaškrtne povolené metody a uloží tlačítkem **Uložit**.


**Uživatelský průběh**
1. Admin otevře **Detail státu** → klikne na sekci **Platební metody** → systém otevře dialog **Platební metody** s aktuálním nastavením (v ukázce 5 z 6 zaškrtnuto).
2. Admin zaškrtne/odškrtne checkbox u metody → stav se přepne (např. zapnutí převodu z České spořitelny, vypnutí kreditní karty).
3. Admin klikne **Uložit** → systém uloží povolené platební metody pro daný stát (zavření dialogu / potvrzení není na screenshotu).
4. Klik na **✕** → zavření bez uložení (předpoklad UI vzoru, text neuvádí).


**Pravidla**
- Platební metody určují, které způsoby platby lze pro daný stát použít.
- Multi-select (lze povolit více metod současně; v ukázce 5 povoleno, 1 zakázaná).
- Není uvedeno, zda musí být alespoň jedna metoda zapnutá, ani zda jsou některé metody vázané na stát (např. bankovní převody jen pro CZ).


**Rozpory**
- Text: „přepínače u jednotlivých metod“ vs. screenshot: **checkboxy s fajfkou** (ne přepínače/toggle).
- Interpunkce: text „Online bankovní převod – …“ (en dash) vs. screenshot „Online bankovní převod - …“ (hyphen).
- Chybí stav po uložení, validace (min. 1 metoda), výchozí hodnoty pro nový stát.
- Není ukázáno, jak se metody zobrazují v detailu státu ani jestli jsou specifické pro stát (název stránky „Státy – Platební metody“ naznačuje vazbu na stát).


## Státy – API služby (`admin/nastaveni-O0t/staty-api-sluzby`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-api-sluzby · důvěryhodnost: střední – text popisuje 4 API služby a screenshoty dokládají vypnutí služby Registrace (potvrzení + výsledek), ale chybí screenshot přehledu služeb v detailu státu, zapínání služby a ošetření chyb.

**Shrnutí**
**API služby** zapínají nebo vypínají jednotlivé funkce portálu pro daný stát: **Registrace**, **Přihlášení**, **Nákup služeb** a **Zveřejnění inzerce**. Stav se přepíná v detailu státu. Stránka dokumentuje průběh **vypnutí** služby: potvrzovací dialog → výsledková hláška.


**Uživatelský průběh**
1. Admin otevře **Detail státu** → v sekci API služeb přepne službu (např. **Registrace**) → systém otevře potvrzovací dialog **Vypnutí API služby** s dotazem „Opravdu si přejete vypnout tuto službu ?“ a názvem služby.
2. Admin klikne **Vypnout** → systém službu vypne → zobrazí výsledkový modál „Tato API služba byla úspěšně vypnuta“ + název služby → tlačítko **OK**.
3. Admin klikne **OK** → zavření výsledkového modálu → návrat do detailu státu (služba je vypnutá).
4. V potvrzovacím dialogu admin klikne **Ponechat** → zavření dialogu bez změny stavu služby.
5. Klik na **✕** v hlavičce → zavření dialogu bez změny (předpoklad UI vzoru).
6. Zapnutí služby: text jen říká, že stav se přepíná; průběh zapnutí (potvrzení/hláška) není zdokumentován.


**Pravidla**
- API služby jsou per-stát přepínače funkcí portálu: Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce.
- Vypnutí vyžaduje potvrzení (dvoukrokový tok: potvrzení → výsledek).
- Po vypnutí se zobrazí hláška „Tato API služba byla úspěšně vypnuta“ s názvem služby.
- Není uvedeno, zda jsou některé služby závislé (např. Přihlášení vs. Registrace), zda lze vypnout všechny, ani kdo změnu uvidí.


**Rozpory**
- Text: „s volbami Ponechat a Vypnout“ – screenshot potvrzuje.
- Chybí screenshot **detailu státu** s přepínači všech 4 služeb (jak jsou uspořádané, jak vypadá zapnutý/vypnutý stav).
- Zcela chybí průběh **zapnutí** API služby (potvrzení? hláška „Tato API služba byla úspěšně zapnuta“?).
- Není popsáno, zda je vypnutí okamžité nebo s dopadem na běžící uživatele, ani oprávnění.
- Otazník s mezerou „tuto službu ?“ je v UI screenshotů konzistentní (stejné i u jiných modals na této knize).


## Státy – Výchozí jazyk (`admin/nastaveni-O0t/staty-vychozi-jazyk`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vychozi-jazyk · důvěryhodnost: vysoká – 6 screenshotů pokrývá globální seznam, seznam lokalizací pro Švýcarsko, potvrzení (včetně varování) i výsledky pro Deutsch i English; text s nimi sedí. Nejistota je jen v tom, jak se mezi oběma seznamy přepíná.

**Shrnutí**
**Výchozí jazyk** určuje lokalizaci, která se pro daný stát použije. Dialog **Jazyky** se otevírá z detailu státu v sekci **Výchozí jazyk**. Obsahuje buď lokalizace přímo pro stát (Švýcarsko: DE/FR/IT - CHF), nebo globální seznam jazyků (Čeština, English, Deutsch AT/DE, Magyar, Polski, Slovenčina) s upozorněním, pokud stát nemá vlastní lokalizaci. Volba jazyka vede na potvrzení (u cizí lokalizace s varováním „Vybíráte lokalizaci nepatřící státu Švýcarsko“) a výsledkovou hlášku.


**Uživatelský průběh**
1. Admin otevře **Detail státu** (Švýcarsko) → klikne na sekci **Výchozí jazyk** → systém otevře dialog **Jazyky**.
2. **Větev A – stát nemá vlastní lokalizaci:** dialog zobrazí globální seznam (7 jazyků) + oranžový banner „Pro stát Švýcarsko nemáte naimplementovanou žádnou lokalizaci. Vyberte nejbližší nebo globální lokalizaci.“ + tlačítko **Zpět**.
3. Admin klikne na řádek jazyka (např. **English EN - GB**) → systém otevře potvrzení s oranžovým bannerem **„Vybíráte lokalizaci nepatřící státu Švýcarsko“**, otázkou „Opravdu si přejete nastavit tento jazyk jako výchozí ke státu Švýcarsko?“ a rekapitulací English EN - GB.
   - Klik **Zpět** → návrat na seznam jazyků.
   - Klik **Přidat** → systém nastaví jazyk jako výchozí → zobrazí výsledek „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“ (English EN - GB) → klik **OK** → návrat do detailu státu.
4. **Větev B – stát má vlastní lokalizaci:** dialog zobrazí seznam lokalizací pro Švýcarsko (Deutsch DE - CHF, Français FR - CHF, Italiano IT - CHF) + tlačítko **Zavřít**.
5. Admin klikne na řádek (např. **Deutsch DE - CHF**) → potvrzení bez banneru: „Opravdu si přejete nastavit tento jazyk jako výchozí ke státu Švýcarsko?“ + Deutsch DE - CHF + **Zpět** / **Přidat**.
6. Klik **Zpět** → návrat na seznam; klik **Přidat** → výsledek „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“ (Deutsch DE - CHF) → **OK** → detail státu.
7. Klik **✕** v hlavičce → zavření dialogu (v kterémkoli kroku).


**Pravidla**
- Výchozí jazyk určuje lokalizaci použitou pro daný stát.
- Stát může mít vlastní lokalizace (Švýcarsko: DE-CHF, FR-CHF, IT-CHF) – pak se nabízí jen ty a bez varování.
- Pokud stát nemá žádnou lokalizaci, nabídne se globální seznam (7 jazyků) s upozorněním vybrat nejbližší nebo globální lokalizaci.
- Výběr lokalizace, která nepatří státu (např. English EN - GB pro Švýcarsko), je povolen, ale s varováním „Vybíráte lokalizaci nepatřící státu Švýcarsko“.
- Nastavení vyžaduje potvrzení tlačítkem **Přidat** (i pro existující lokalizaci).
- Po uložení se zobrazí hláška „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“ s názvem a kódem jazyka.


**Rozpory**
- Není popsáno, **jak** se v dialogu přepíná mezi globálním seznamem (obr. 1) a seznamem lokalizací pro Švýcarsko (obr. 2) – oba mají titulek „Jazyky“, obr. 1 má „Zpět“, obr. 2 „Zavřít“; chybí vysvětlení (jiný vstup? odkaz? přepínač?).
- Text u výsledku píše „Výsledek: stejné potvrzení pro English (EN - GB)“ – myšleno výsledkový modál (obr. 6).
- Text popisuje tlačítka potvrzení jako „Přidat“ i u existující státní lokalizace Deutsch (DE - CHF), což je mírně neintuitivní, ale screenshot to potvrzuje.
- Dvojitá mezera „ke  státu“ na obr. 3 (drobnost).
- Chybí chování pro „Zpět“ u globálního seznamu (odkud se tam uživatel dostal) a validace, zda je výchozí jazyk povinný.


## Banky – Výpis (`admin/nastaveni-O0t/banky-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-vypis · důvěryhodnost: vysoká – tři screenshoty (prázdný výpis, seznam, menu Možnosti) + text sedí. Menší nejasnost: text říká, že menu Možnosti se otevírá kliknutím na řádek, ale screenshot seznamu má u řádků chevron „>“; samotné otevření menu není vyfocené v kontextu řádku.

**Shrnutí**
**Banky** tvoří číselník bank pro jednotlivé státy. Otevírá se v **Nastavení → Banky**. Uživatel nejprve vybere stát (select s vlajkou), pod ním vidí seznam bank daného státu (název, kód, SWIFT) nebo prázdný stav. Tlačítkem **Přidat položku** zakládá novou banku; kliknutím na řádek banky se otevře menu **Možnosti** s akcemi **Upravit** a **Smazat**.


**Uživatelský průběh**
1. Admin otevře **Nastavení → Banky** (sidebar Nastavení → Banky) → systém zobrazí výpis s výběrem státu (výchozí Česká Republika) a bankami tohoto státu / prázdným stavem „Zatím zde není žádná banka“.
2. Admin změní **select státu** (vlajka + název + chevron) → seznam se přepne na banky zvoleného státu (chování odvozeno z titulku „číselník bank pro jednotlivé státy“; screenshot jen pro ČR).
3. Admin klikne na **řádek banky** (vpravo chevron „>“) → otevře se modál **Možnosti** s akcemi **Upravit** a **Smazat**.
4. Admin zvolí **Upravit** → otevře se **Banky – Úprava banky** (formulář s předvyplněnými údaji).
5. Admin zvolí **Smazat** → otevře se **Banky – Smazání banky** (potvrzení).
6. Admin klikne **✕** v menu Možnosti → zavření menu bez akce.
7. Admin klikne **+ Přidat položku** → otevře se **Banky – Přidání banky** (formulář Nová banka).


**Pravidla**
- Banky jsou číselník **per stát** (výběr státu filtruje seznam).
- Prázdný stav hlásí „Zatím zde není žádná banka“.
- Akce nad bankou jsou jen **Upravit** a **Smazat** (žádné duplikování apod.).
- Otázka ze zadání: „databáze bank – možná tahat z nějakého API?“ (tj. zda banky načítat z externího API – otevřený produktový dotaz, nikoli potvrzené chování).
- Oprávnění/validace nejsou specifikovány.


**Rozpory**
- Text: „menu Možnosti … Otevírá se kliknutím na řádek banky“ – screenshot seznamu má u řádků chevron „>“, samotné menu nad konkrétní bankou není vyfoceno (nelze potvrdit, zda se otevírá klikem kamkoli na řádek).
- Select státu: nejsou vyfocené ostatní státy ani chování při jejich změně.
- Otevřený dotaz ze zadání: **databáze bank – možná tahat z nějakého API?** (zdroj číselníku není rozhodnutý).
- Chybí informace o oprávněních, stránkování, řazení či duplicitách bank.
- „Logo napis“ je zjevně placeholder v hlavičce.


## Banky – Přidání banky (`admin/nastaveni-O0t/banky-pridani-banky`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-pridani-banky · důvěryhodnost: střední – 4 screenshoty pokrývají celý tok (prázdný formulář → vyplněný → potvrzení → výsledek), ale mají drobné nekonzistence: label „Kod banky“ bez diakritiky vs. text „Kód banky“, název „Air bank“ vs. „Air Bank“, tlačítko „Ok“ vs. jinde „OK“, a chybí chybové/validační stavy.

**Shrnutí**
**Přidání banky** se otevírá tlačítkem **Přidat položku** v seznamu bank (**Banky – Výpis**). Formulář **Nová banka** má tři povinná pole – **Název banky**, **Kod banky**, **SWIFT** – a tlačítka **Zrušit** / **Pokračovat**. Po kliknutí na Pokračovat následuje potvrzení „Opravdu si přejete přidat tuto banku?“ s rekapitulací údajů a tlačítky **Zpět** / **Uložit**, poté výsledková hláška **„Banka byla přidána“**.


**Uživatelský průběh**
1. Admin v **Banky – Výpis** klikne na **+ Přidat položku** → systém otevře modál **Nová banka** s prázdnými povinnými poli.
2. Admin vyplní **Název banky** (Air bank), **Kod banky** (3030), **SWIFT** (AIRACZPP).
   - Klik **Zrušit** → zavření formuláře bez uložení (předpoklad; text neuvádí).
   - Klik **✕** → zavření bez uložení.
3. Admin klikne **Pokračovat** → systém přejde na potvrzení **„Opravdu si přejete přidat tuto banku ?“** s rekapitulací Air Bank / 3030 / AIRACZPP.
4. V potvrzení:
   - **Zpět** → návrat na vyplněný formulář (údaje zůstávají).
   - **Uložit** → systém uloží banku → zobrazí výsledek „Banka byla přidána“.
5. Admin klikne **Ok** → zavření modalu → návrat do seznamu bank (nová banka přibude; samotný návrat není na screenshotu, jen důsledek).
6. Chybový stav (nevyplněné povinné pole / neplatný formát) není na screenshotu – nelze popsat hlášky.


**Pravidla**
- Všechna tři pole jsou povinná (hvězdička * u labelu, text „vše povinné“).
- Před uložením je vždy mezikrok potvrzení s rekapitulací.
- Po uložení hláška „Banka byla přidána“.
- Formát validace (kód banky 4 číslice? SWIFT 8/11 znaků?) není v textu ani na screenshotech popsán.
- Pozn.: v seznamu bank je „Air Bank“; na formuláři uživatel zadal „Air bank“, potvrzení zobrazuje „Air Bank“ – pravděpodobně jen nekonzistentní mock, ne automatická úprava case.


**Rozpory**
- Label na obrázcích **„Kod banky“** (bez diakritiky) vs. text **„Kód banky“**.
- Název banky: formulář **„Air bank“**, potvrzení **„Air Bank“** – text v odstavci říká „Air bank, 3030, AIRACZPP“ a potvrzení „Air Bank / 3030 / AIRACZPP“, takže text obě varianty věrně přebírá; nejde vysvětleno, zda systém mění velikost písmen.
- Tlačítko výsledku **„Ok“** vs. **„OK“** na jiných stránkách (Výchozí jazyk, API služby, Měny).
- Chybí validace (prázdná pole, formát kódu/SWIFT, duplicita) a chování tlačítka **Zrušit** / **✕** (zda se rovnou zavře).
- Není vyfocený návrat do seznamu bank s novou bankou.


## Banky – Úprava banky (`admin/nastaveni-O0t/banky-uprava-banky`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-uprava-banky · důvěryhodnost: střední – 4 screenshoty pokrývají celý tok (předvyplněný formulář → úprava → potvrzení → uloženo) a text s nimi sedí; nekonzistence: label „Kod banky“ bez diakritiky, název „Nova Bank“ vs. „Nova bank“, v potvrzení je název banky zvýrazněn růžovo-vínovou barvou, tlačítko „Ok“. Chybí validace a chybové stavy.

**Shrnutí**
**Úprava banky** se otevírá z menu **Možnosti** na řádku banky (akce **Upravit**; menu popsáno na stránce **Banky – Výpis**). Formulář **Úprava banky** je předvyplněný původními údaji (Air bank, 3030, AIRACZPP), uživatel je může změnit (Nova Bank, 3030, AIRACZPP), pokračuje na potvrzení „Opravdu si přejete přidat úpravu údajů banky?“ a po uložení vidí hlášku **„Úprava údajů banky byla uložena“**.


**Uživatelský průběh**
1. Admin v **Banky – Výpis** klikne na řádek banky → modál **Možnosti** → klikne **Upravit** → systém otevře **Úprava banky** s předvyplněnými údaji (Air bank, 3030, AIRACZPP).
2. Admin upraví pole (např. název na **Nova Bank**).
   - **Zrušit** / **✕** → zavření bez uložení (předpoklad UI vzoru, text neuvádí).
3. Admin klikne **Pokračovat** → systém zobrazí potvrzení **„Opravdu si přejete přidat úpravu údajů banky ?“** s rekapitulací Nova bank / 3030 / AIRACZPP.
4. V potvrzení:
   - **Zpět** → návrat na formulář s upravenými údaji.
   - **Uložit** → systém uloží změnu → zobrazí výsledek **„Úprava údajů banky byla uložena“**.
5. Admin klikne **Ok** → zavření modalu → návrat do seznamu bank (řádek banky nese nový název – odvozeno, screenshot návratu chybí).
6. Chybové stavy (nevyplněné pole, duplicita) nejsou zdokumentovány.


**Pravidla**
- Formulář je předvyplněn aktuálními údaji banky; měnit lze všechna tři pole (v ukázce jen název).
- Všechna pole jsou povinná (hvězdička *).
- Změna vyžaduje mezikrok potvrzení tlačítkem **Uložit**.
- Po uložení hláška „Úprava údajů banky byla uložena“.
- Validace formátu kódu/SWIFT ani duplicit nejsou uvedeny.
- Pozn.: text potvrzení říká „přidat úpravu údajů banky“ (zvláštní formulace – pravděpodobně šablona pro přidání).


**Rozpory**
- Název banky: formulář **„Nova Bank“** vs. potvrzení **„Nova bank“**; text v odstavci „Nova Bank“ a v potvrzení „Nova bank“ – přebírá obě varianty (mock nekonzistence).
- Label **„Kod banky“** na screenshotech vs. **„Kód banky“** v textu.
- V potvrzení má název banky **vínovou/růžovou barvu** (jinde v potvrzení přidání banky je tmavý) – není vysvětleno, zda jde o zvýraznění změny, nebo mock chybu.
- Formulace „Opravdu si přejete **přidat úpravu** údajů banky ?“ je gramaticky zvláštní (šablona po přidání).
- Tlačítko **„Ok“** vs. „OK“ jinde.
- Chybí validace, chybové stavy a screenshot návratu do seznamu po uložení.
- V seznamu souvisejících odkazů je dvakrát „Banky – Výpis“ (duplicita v původní stránce).


## Banky – Smazání banky (`admin/nastaveni-O0t/banky-smazani-banky`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-smazani-banky · důvěryhodnost: střední – dva screenshoty (potvrzení + výsledek) a text sedí v obsahu hlášek, ale výsledkový modál má chybný titulek **„Úprava banky“** (místo „Smazání banky“) a hlášku „Úprava údajů banky byla smazána“; chybí chybové stavy (např. vazba banky na záznamy).

**Shrnutí**
**Smazání banky** se otevírá z menu **Možnosti** na řádku banky (akce **Smazat**; menu popsáno na stránce **Banky – Výpis**). Systém zobrazí potvrzení „Opravdu si přejete smazat tuto banku?“ s názvem banky a tlačítky **Zpět** / **Smazat** (červené). Po potvrzení se zobrazí výsledek s hláškou **„Úprava údajů banky byla smazána“** a tlačítkem **Ok**.


**Uživatelský průběh**
1. Admin v **Banky – Výpis** klikne na řádek banky → modál **Možnosti** → klikne **Smazat** → systém otevře potvrzení **Smazání banky** „Opravdu si přejete smazat tuto banku?“ s názvem banky (Air bank).
2. V potvrzení:
   - **Zpět** (nebo **✕**) → zavření bez smazání (předpoklad UI vzoru).
   - **Smazat** → systém banku smaže → zobrazí výsledkový modál se světle teal fajfkou, hláškou „Úprava údajů banky byla smazána“ a názvem Air bank.
3. Admin klikne **Ok** → zavření modalu → návrat do seznamu bank, kde banka už není (odvozeno; screenshot seznamu po smazání chybí).
4. Chybový stav (např. banka použitá u fakturačních údajů) není zdokumentován.


**Pravidla**
- Smazání vyžaduje potvrzení (destruktivní akce s červeným tlačítkem Smazat).
- Po smazání se zobrazí hláška „Úprava údajů banky byla smazána“ (textově chybně – „úprava“ místo „banka“).
- Není uvedeno, zda lze smazat banku, která je použita (vazby na inzerenty/fakturační údaje) – žádné omezení není popsáno.
- Text uvádí „potvrzení smazání s hláškou“ – screenshot výsledku je modál s fajfkou.


**Rozpory**
- Výsledkový modál má titulek **„Úprava banky“**, přestože jde o smazání (pravděpodobně zkopírovaná šablona z úpravy banky).
- Hláška **„Úprava údajů banky byla smazána“** je textově nekonzistentní (správně „Banka byla smazána“); text stránky ji ale cituje stejně.
- Název banky je v potvrzení i výsledku **„Air bank“** (malé b), zatímco v seznamu bank je **„Air Bank“**.
- Tlačítko **„Ok“** vs. „OK“ jinde.
- Chybí chování při **Zpět**, chybové stavy (vazby banky) a screenshot seznamu po smazání.
- Text: „Výsledek: potvrzení smazání s hláškou…“ – nejde o potvrzení, ale o výsledkový modál (terminologie).


## Měny – Výpis (`admin/nastaveni-O0t/meny-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-vypis · důvěryhodnost: vysoká – tři screenshoty (prázdný výpis, seznam s Českou korunou, rozcestník Nastavení) + text sedí. Screenshoty jsou výřezy obsahu (bez sidebaru/top baru). Drobný nesmysl v rozcestníku: položka Měny má popis „Název, Kód, SWIFT“ (zkopírováno z Bank).

**Shrnutí**
**Měny** jsou číselník měn pro daný stát, otevírá se v **Nastavení → Měny**. Stránka ukazuje prázdný stav („Zatím zde není žádná měna“), stav s přidanou měnou (Česká koruna / CZK s červeným křížkem pro smazání) a rozcestník Nastavení se všemi položkami (Lokalizace, Státy, Banky, Měny, Měnové kurzy, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu). Tlačítko **+ Přidat měnu** zakládá měnu.


**Uživatelský průběh**
1. Admin otevře **Nastavení** (rozcestník) → vidí 8 položek → klikne na **Měny** → systém zobrazí výpis měn (prázdný stav „Zatím zde není žádná měna“).
2. Admin klikne **+ Přidat měnu** → otevře se modál **Měny** (viz **Měny – Přidání měny**) → výběrem řádku se měna přidá → ve výpisu se objeví řádek (např. Česká koruna / CZK).
3. Admin klikne na **červený křížek ✕** u měny → otevře se tok **Měny – Smazání měny** (potvrzení, případně chyba „Měnu nelze smazat, protože ji využívají některé státy“).
4. Z rozcestníku Nastavení lze obdobně otevřít **Měnové kurzy** (i ostatní položky: Lokalizace, Státy, Banky, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu).


**Pravidla**
- Měny jsou číselník **pro daný stát** (text: „Číselník měn pro daný stát“; na screenshotech výpisu ale není vidět select státu jako u Bank – je vyfocen jen obsah).
- Prázdný stav hlásí „Zatím zde není žádná měna“.
- Měnu lze z výpisu smazat křížkem (na rozdíl od bank, kde je modál Možnosti).
- Otázka ze zadání: „databáze měn – možná tahat z API?“ (otevřený produktový dotaz).
- Oprávnění a duplicity nejsou specifikovány.


**Rozpory**
- Screenshoty výpisu měn **nezachycují select státu**, i když text říká „číselník měn pro daný stát“ (na rozdíl od Bank – Výpis, kde select státu je). Není jasné, zda výpis měn je per stát, nebo globální.
- V rozcestníku má položka **Měny** popis **„Název, Kód, SWIFT“** – měny SWIFT nemají; pravděpodobně zkopírováno z Bank.
- Otevřený dotaz ze zadání: **databáze měn – možná tahat z API?**
- Chybí oprávnění, řazení, duplicity, chování při pokusu přidat již existující měnu.
- Screenshoty jsou oříznuté (bez top baru/sidebaru) – nelze ověřit, zda je sidebar stejný jako u Bank.


## Měny – Přidání měny (`admin/nastaveni-O0t/meny-pridani-meny`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-pridani-meny · důvěryhodnost: střední – text + jeden screenshot modalu „Měny“ (8 měn), ale chybí potvrzení/výsledek (text říká, že se nezobrazuje) a screenshot výpisu po přidání je jen na jiné stránce (Měny – Výpis). Titulek modalu „Měny“ vs. nadpis „Výběr měny“.

**Shrnutí**
**Přidání měny** se otevírá tlačítkem **Přidat měnu** v seznamu měn (**Měny – Výpis**). Otevře se modál **Měny** se seznamem dostupných měn (název + kód). Výběrem řádku se měna **ihned přidá** do seznamu; žádné potvrzení se nezobrazuje. Výsledek je vidět ve výpisu měn.


**Uživatelský průběh**
1. Admin v **Měny – Výpis** klikne na **+ Přidat měnu** → systém otevře modál **Měny** se seznamem 8 dostupných měn.
2. Admin klikne na řádek měny (např. **Česká koruna CZK**) → systém měnu **ihned přidá** do seznamu měn → **nezobrazí žádné potvrzení** → modál se zavře (z textu „výsledek je vidět na stránce Měny – Výpis“).
3. Klik na **✕** → zavření modalu bez přidání.
4. Pokud byla měna již přidaná / co se stane při duplicitě – není uvedeno.


**Pravidla**
- Výběrem řádku se měna přidá **ihned**, bez potvrzovacího dialogu.
- Číselník dostupných měn obsahuje 8 položek (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).
- Po přidání se měna objeví v seznamu měn (Měny – Výpis).
- Není uvedeno, zda se již přidané měny v modalu skrývají/disable, ani jiná validace.


**Rozpory**
- Text nadpis „Výběr měny“ vs. titulek modalu **„Měny“**.
- Text tvrdí „potvrzení se nezobrazuje“ a „výběrem řádku se měna přidá ihned“ – screenshot zachycuje jen otevřený seznam, samotný klik a výsledek nejsou vyfocené.
- Není vysvětleno, jak se modál chová u již přidané měny (skrytá/disabled/duplicita).
- Není uvedeno, zda je přidání měny vázané na zvolený stát (na modalu není select státu).


## Měny – Smazání měny (`admin/nastaveni-O0t/meny-smazani-meny`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-smazani-meny · důvěryhodnost: vysoká – tři screenshoty pokrývají chybový stav (měnu nelze smazat), potvrzení i výsledek a text s nimi sedí. Menší nekonzistence: potvrzovací tlačítka **Zrušit**/**Smazat** (u bank **Zpět**/**Smazat**), titulek výsledku „Smazání měny“ (u bank chybně „Úprava banky“).

**Shrnutí**
**Smazání měny** se otevírá křížkem **✕** u měny v seznamu měn (**Měny – Výpis**). Pokud měnu využívají některé státy, zobrazí se chybový modál **„Měnu nelze smazat, protože ji využívají některé státy“** a měna v seznamu zůstává. Jinak se zobrazí potvrzení „Opravdu si přejete smazat tuto měnu?“ s tlačítky **Zrušit** / **Smazat** (červené) a po potvrzení výsledek **„Tato měna byla smazána“**.


**Uživatelský průběh**
1. Admin v **Měny – Výpis** klikne na červený křížek **✕** u měny (Česká koruna CZK) → systém nejprve ověří, zda měnu využívají nějaké státy.
2. **Větev A – měna je využívána státy:** zobrazí se chybový modál „Měnu nelze smazat, protože ji využívají některé státy“ + Česká koruna CZK + **OK**; po kliknutí OK se modál zavře a měna zůstává v seznamu.
3. **Větev B – měna není využívána:** zobrazí se potvrzení „Opravdu si přejete smazat tuto měnu?“ + Česká koruna CZK + **Zrušit** / **Smazat**.
   - Klik **Zrušit** (nebo **✕**) → zavření bez smazání.
   - Klik **Smazat** → systém měnu smaže → zobrazí výsledek „Tato měna byla smazána“ + Česká koruna CZK → klik **OK** → návrat do výpisu měn bez měny (odvozeno; screenshot výpisu po smazání chybí).
4. Klik **✕** v hlavičce → zavření modalu.


**Pravidla**
- Měnu **nelze smazat, pokud ji využívají některé státy** – zobrazí se chyba „Měnu nelze smazat, protože ji využívají některé státy“ a měna zůstává v seznamu.
- Smazání nevyužívané měny vyžaduje potvrzení (destruktivní akce s červeným tlačítkem).
- Po smazání hláška „Tato měna byla smazána“.
- Není uvedeno, jaké další vazby brání smazání (např. měnové kurzy), ani oprávnění.


**Rozpory**
- Není vysvětleno, **kdy** se zobrazí chybový modál místo potvrzovacího – na prvních dvou screenshotech je stejná měna (Česká koruna CZK) jednou ne-smazatelná (obr. 1) a podruhé v potvrzovacím dialogu (obr. 2). Jde o dva různé scénáře (státy ji používají / nepoužívají), ale není řečeno, zda se využití kontroluje před potvrzením, nebo až po něm.
- Tlačítka potvrzení jsou **Zrušit / Smazat** (měny) vs. **Zpět / Smazat** (banky) – nejednotné pojmenování.
- Chybí chování po **OK** u chyby (jen zavření) a screenshot výpisu po smazání.
- Není popsáno, zda blokaci smazání způsobují jen státy (v textu ano), nebo i měnové kurzy.


## Měnové kurzy – Výpis (`admin/nastaveni-O0t/menove-kurzy-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-vypis · důvěryhodnost: vysoká – text i jediný screenshot `kurzy-vypis-content.png` se shodují v hodnotách, zdrojích i datech; screenshot je ale jen výřez obsahu bez administračního rámu (bez levého menu a topbaru).

**Shrnutí**
Přehled měnových kurzů vůči zvolené měně (v ukázce Česká koruna, CZK) v Nastavení. U každé cizí měny ukazuje kód, název, kurz v CZK a zdroj s datem poslední změny (API, uměle dopočítané, manuálně editované). Slouží jako číselník kurzů, ze kterého se otevírá úprava konkrétního kurzu.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Měnové kurzy` → zobrazí se karta se zvolenou měnou (Česká koruna / CZK) a seznam kurzů (obr. 1).
2. Klik na hlavičku měny / chevron → rozbalí/přepne volbu měny (konkrétní UI přepínače není na screenshotu; doloženo jen šipkou a textem „pro zvolenou měnu“).
3. Klik na řádek kurzu (způsob otevření není na této stránce vyobrazen) → úprava kurzu (viz stránka `Měnové kurzy – Úprava kurzu`).
4. Odkaz `Měny – Výpis` → seznam měn (jiná stránka).


**Pravidla**
- Kurzy se nastavují pro zvolenou měnu (ukázka CZK).
- U každého kurzu je vždy uveden zdroj a datum poslední změny.
- Zdroje kurzu podle ukázky: `API`, `Uměle dopočítáno`, `Manuálně editované`.
- Kurz je uváděn jako „X cizí měny = Y CZK“ (na řádku jen hodnota Y CZK).
- Otevřený dotaz ze zadání: „databáze kurzů – možná tahat z API?“ (nejde o hotové pravidlo, jen otázka).


**Rozpory**
- Screenshot neobsahuje levé menu ani topbar, nelze z něj potvrdit aktivní položku menu ani admin shell (na rozdíl od jiných admin stránek).
- Není vyobrazeno, jak se otevírá úprava kurzu (klik na řádek vs. tlačítko tužka) – text jen odkazuje na stránku „Měnové kurzy – Úprava kurzu“.
- Není popsáno, jak funguje přepínač měny v hlavičce (dropdown seznam měn) – je vidět jen chevron.
- Text uvádí zdroj „uměle dopočítané“, screenshot „Uměle dopočítáno“; jde jen o jiný tvar slova.
- Není vysvětleno, proč má HUF 0,065 (jiné měřítko) a jak se počítá „uměle dopočítaný“ kurz.


## Měnové kurzy – Úprava kurzu (`admin/nastaveni-O0t/menove-kurzy-uprava-kurzu`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-uprava-kurzu · důvěryhodnost: vysoká – dvě samostatná modální okna (potvrzení a výsledek) přesně odpovídají textu; chybí pouze screenshot vstupního formuláře/otevření úpravy.

**Shrnutí**
Dvoukrokový dialog pro ruční úpravu měnového kurzu konkrétní měny (ukázka EUR vs CZK). Nejdřív se zobrazí potvrzení s upozorněním, že ručně upravený kurz přepíše nejbližší aktualizace přes API, po uložení se zobrazí potvrzovací okno s výslednou hodnotou. Existuje kvůli bezpečné editaci kurzu s jasným varováním před přepsáním.


**Uživatelský průběh**
1. Na stránce Měnové kurzy / Úprava kurzu uživatel upraví kurz (vstupní obrazovka není vyobrazena) → otevře se potvrzení `EUR vs CZK` (obr. 1).
2. Uživatel může v potvrzení upravit hodnotu v poli `1 EUR =` (pole je editovatelné) → klik `Uložit` → zobrazí se výsledek `Tento měnový kurz byl uložen` + `1 EUR = 24,50 CZK` (obr. 2).
3. Ve výsledku klik `OK` → zavření dialogu (návrat na výpis kurzů, detail není vyobrazen).
4. V potvrzení klik `Zpět` → návrat na předchozí krok/editaci (konkrétní podoba není vyobrazena).
5. Klik na X v hlavičce → zavření dialogu bez uložení (předpoklad dle běžného chování modalu; text neuvádí).


**Pravidla**
- Ručně upravený kurz bude při nejbližší aktualizaci přepsán přes API (varování v potvrzení).
- Zadaná hodnota se ukládá pro konkrétní pár měn (ukázka 1 EUR = 24,50 CZK).
- Validační chybové stavy (nečíselná/negativní hodnota, prázdné pole) nejsou vyobrazeny ani popsány.
- Po uložení se zobrazí potvrzení s výslednou hodnotou.


**Rozpory**
- Text varování: „ručně upravený kurz bude při nejbližší aktualizaci přepsán přes API“ vs. screenshot: „Pokud editujete kurz bude při nejbližším updatu přepsán přes API“ (jiná formulace, navíc gramatická chyba „Pokud editujete“).
- Chybí screenshot vstupní editace kurzu před potvrzením (odkud se dialog otevírá – z výpisu klikem na řádek? tlačítkem?).
- Není popsána validace vstupní hodnoty ani chování při nečíselném zadání.
- Není jasné, zda pole `24,50` v potvrzovacím dialogu je editable (vypadá jako input), nebo jen read-only zobrazení hodnoty.
- Není vysvětleno, co přesně znamená „Zpět“ ve výsledkovém okně (na screenshotu výsledek `OK` nemá Zpět).


## Profese (`admin/nastaveni-O0t/profese`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese · důvěryhodnost: střední – jde o rozcestníkovou/obsahovou stránku bez jediného obrázku; obsah je konzistentní s navazujícími stránkami, ale bez vizuálního důkazu.

**Shrnutí**
Rozcestník modulu Profese – číselníku profesí a kategorií v `Nastavení → Datové zdroje → Profese`. Vypisuje části modulu (výpis/hierarchie, úprava názvu, detail profese, detail kategorie, přidání, publikace/zámek, výběry), vysvětluje základní pojmy (kategorie, profese, aliasy, publikace, zámek) a upozorňuje na známé vady mockupů.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Datové zdroje` → na rozcestníku klikne na kartu `Profese` → otevře se `Profese – Výpis a hierarchie` (první úroveň).
2. Z výpisu lze kliknout na kategorii/profesi → detail kategorie / detail profese; tlačítkem `+ Přidat položku` → dialog Přidat položky; v hlavičce detailu → publikace/zámek/úprava názvu; tlačítky `+` v sekcích detailu → výběry kategorií/profesí.


**Pravidla**
**Základní pojmy (dle stránky):**
- **Kategorie** – složka v hierarchii (např. Administrativa, Bankovnictví, Doprava).
- **Profese** – položka zařazená do kategorie (např. Asistent manažera, Dělník ve výrobě).
- **Aliasy** – alternativní názvy profese podle jazyka.
- **Publikace** – zveřejnění položky; **zámek** – ochrana proti úpravám.

**Poznámky k mockupům:**
- V levém menu je `Učetnictví` bez diakritiky a `Promo kódy`.
- Některé mockupy mají v názvu překlepy (`třetí úroveń`, `Uprava názvu`) a dialogy obsahují copy-paste chyby – viz jednotlivé stránky a Nálezy.


**Rozpory**
- Žádné screenshoty – veškeré vizuální detaily modulu je nutné číst z navazujících stránek.
- Text zmiňuje „kartu Profese“ na rozcestníku Datové zdroje, ale vzhled karty ani rozcestníku zde není doložen.
- Všeobecné poznámky o překlepech (`třetí úroveń`, `Uprava názvu`) a skrytých textech ukazují, že mockupy nejsou finální; je potřeba je brát jako zdroj stavu, nikoli arbitrární design.
- Odkaz `Nastavení – Datové zdroje` je v seznamu Související uveden dvakrát (duplicita).


## Profese – Výpis a hierarchie (`admin/nastaveni-O0t/profese-vypis-a-hierarchie`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vypis-a-hierarchie · důvěryhodnost: vysoká – 4 screenshoty pokrývají první, druhou a třetí úroveň i prázdný stav a přesně odpovídají textu (včetně detailů admin shellu); drobné nejasnosti u funkce ikony lupy a mockup dat.

**Shrnutí**
Výpis číselníku profesí a kategorií v `Nastavení → Datové zdroje → Profese`. Kategorie tvoří hierarchii (1. úroveň = hlavní kategorie se složkou, 2. úroveň = podkategorie, 3. úroveň = profese s ikonou osoby). Nahoře je vyhledávání `Hledat položku` a filtr `Skrýt nepublikované`, přepínač země, tlačítko `+ Přidat položku`, dole tlačítko `Řazení`.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Datové zdroje → karta Profese` → zobrazí se 1. úroveň výpisu (kategorie, obr. 1).
2. Do `Hledat položku` začne psát → seznam se filtruje (dle textu; konkrétní chování není na screenshotu).
3. Odškrtne/znovu zaškrtne `Skrýt nepublikované` → skryje/zobrazí nepublikované položky (výchozí stav je zaškrtnuto).
4. Klik na přepínač země (`Slovensko` + chevron) → změna jazyka/datové sady (v mockupu Slovensko).
5. Klik na řádek kategorie `Administrativa` → přechod na 2. úroveň (podkategorie) s drobečkovou navigací (obr. 2).
6. Klik na řádek podkategorie `Asistenti a sekretáři ve firmách` → přechod na 3. úroveň (profese, obr. 3).
7. Klik na chip `↑ Administrativa` nebo tlačítko s domem → návrat na vyšší úroveň / 1. úroveň.
8. Klik na tlačítko `+ Přidat položku` (1. úroveň / prázdný stav) nebo teal `+` v drobečkové řadě (2./3. úroveň) → otevře se dialog `Přidat položky` (Profese / Kategorie) – viz stránka Přidání.
9. Klik na lupu u řádku → akce není v textu vysvětlena (pravděpodobně vyhledání/otevření, nutno dohledat v jiné části zadání).
10. Klik na `Řazení` → změna pořadí položek (UI řazení není vyobrazeno).
11. Klik na profesi (3. úroveň) / kategorii → otevře se detail profese / detail kategorie (viz navazující stránky).
12. Prázdný stav: místo seznamu hláška `Přidej jednu nebo více kategorií/profesí` + `+ Přidat položku` → otevře se dialog Přidat položky.


**Pravidla**
- Kategorie tvoří hierarchii; do kategorie se vstupuje kliknutím na řádek.
- Vyhledávání `Hledat položku` filtruje seznam.
- `Skrýt nepublikované` skrývá nepublikované položky.
- Přepínač země mění jazyk/datovou sadu (v mockupu Slovensko).
- Pořadí položek lze změnit tlačítkem `Řazení`.
- 1. úroveň = hlavní kategorie (ikona složky), 2. úroveň = podkategorie (ikona složky), 3. úroveň = profese (ikona osoby).


**Rozpory**
- **Copy-paste chyby v datech mockupu (obr. 2):** popisky příkladů u podkategorií `Ekonomicko-administrativní práce` (Osobní bankéř…), `Management v administrativě` (Řidič autobusu…) a `Organizačně-administrativní práce` (Hutník, Kovář…) jsou zřejmě převzaté z jiných kategorií 1. úrovně; text to nezmiňuje.
- Text zmiňuje název mockupu „Výpis - třetí úroveń“ s překlepem, na screenshotu ale žádný takový nadpis není (jen breadcrumb `Profese`).
- Text uvádí, že prázdný stav používá tykání `Přidej`, jinde je `Přidat` – na screenshotu potvrzeno (`Přidej…` vs `+ Přidat položku`).
- Není vysvětlena funkce ikony lupy u každého řádku (otevře detail? filtruje? hledá?).
- Není vyobrazeno UI pro `Řazení` (drag&drop, modal, režim?) ani pro přepínač země (seznam zemí).
- Není vyobrazen průběh vyhledávání (co se stane při nenalazení) ani chování `Skrýt nepublikované` na datech (všechny viditelné položky vypadají publikovaně).
- V mockupu je vybrána země `Slovensko`, ale všechny názvy jsou česky – datová nekonzistence mockupu.
- Odlišné zobrazení ikon: kategorie mají teal outline složku, profese tmavou outline osobu.


## Profese – Úprava názvu (`admin/nastaveni-O0t/profese-uprava-nazvu`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-uprava-nazvu · důvěryhodnost: střední až vysoká – dva screenshoty dialogů sedí s textem; chybí však výsledek po uložení, validační hláška a informace, zda je EN skutečně povinné (text to sám označuje za nejasné).

**Shrnutí**
Dialog pro úpravu překladů názvu profese nebo kategorie odděleně pro jazyky CS, SK a EN. Otevírá se tlačítkem pro úpravu (ikona tužky) v hlavičce detailu profese/kategorie. Prázdné povinné pole je vizuálně zvýrazněné růžově.


**Uživatelský průběh**
1. V detailu profese/kategorie admin klikne na ikonu tužky v hlavičce (vpravo vedle publikace a zámku) → otevře se dialog `Úprava názvu profese` / `Úprava názvu kategorie` s předvyplněnými překlady (obr. 1/2).
2. Admin upraví hodnoty v polích CS, SK, EN (u kategorie CS `Bankovnictví`, SK `Bankovnictvo`).
3. Klik `Uložit` → uložení změn (jaký obrazec následuje, není na stránce zachyceno; pravděpodobně zavření a aktualizace detailu). Validace: prázdné povinné pole je růžově zvýrazněné (zda blokuje uložení, není doloženo).
4. Klik `Zrušit` nebo X → zavření dialogu bez uložení (předpoklad).


**Pravidla**
- Název se upravuje zvlášť pro každý jazyk (CS, SK, EN).
- Prázdné povinné pole je vizuálně zvýrazněné (v obou dialozích je prázdné EN růžově).
- Změny se ukládají tlačítkem `Uložit`.
- Není vysvětleno, zda je EN povinné (v dialogu není chybová hláška, jen barevné zvýraznění) – otevřená otázka i v textu.
- V mockupu je název „Okno - Uprava názvu“ (bez diakritiky) – vada mockupu, screenshoty mají správně `Úprava názvu…`.


**Rozpory**
- Není jasné, zda je EN povinné: prázdné pole je růžově zvýrazněné jako povinné, ale v dialogu není žádná vysvětlující hláška ani chybový stav při pokusu o uložení.
- Chybí screenshot výsledku uložení (success modal / návrat do detailu) a chování při nevalidním vstupu.
- Dialog nemá samostatný nadpis s názvem upravované entity (jen typ: profese/kategorie) – není vidět, které profesi/kategorii přesně měním (uživatel to pozná jen podle předvyplněných hodnot).
- Název mockupu „Okno - Uprava názvu“ bez diakritiky (vada mockupu, ne produktu).
- Není popsáno omezení délky ani znakové sady polí.


## Profese – Detail profese a aliasy (`admin/nastaveni-O0t/profese-detail-profese-a-aliasy`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-profese-a-aliasy · důvěryhodnost: vysoká – 7 screenshotů (vyplněný i prázdný detail, 5 kroků aliasů) přesně pokrývá text; drobné nejasnosti jsou v otevření dialogu aliasů a významu vazeb.

**Shrnutí**
Detail profese zobrazuje překlady názvu (CS/SK/EN), aliasy podle jazyků, zařazení do kategorií a vazby na jiné profese (Specifické vazby – rodič/potomek, Skryté vazby – rodič/potomek). V hlavičce jsou tři ikonová tlačítka: publikace (oko/přepínač), zámek (odznak) a úprava (tužka). Aliasy se spravují vícekrokovým dialogem (výběr jazyka → odrážkové pole → souhrn → potvrzení).


**Uživatelský průběh**
1. Ve výpisu (3. úroveň) admin klikne na profesi → otevře se `Detail profese` (stav A nebo B podle vyplnění).
2. Klik na teal `+` v sekci `Aliasy` (způsob otevření není v textu výslovně uveden, ale odpovídá tlačítku `+` v sekci) → `Dialog Aliasy – výběr jazyka` (CS - Čeština / SK - Slovenština / EN - English).
3. Výběr jazyka (ukázka `CS - Čeština`) → formulář `Aliasy - Čeština` s odrážkovým polem (stav D/E).
4. Zadání aliasů po řádcích (každá odrážka = samostatná položka) → klik `Uložit` → dialog `Aliasy – Souhrn` s dotazem a seznamem aliasů.
5. V Souhrnu klik `Uložit` → dialog `Aliasy – Potvrzení` s fajfkou a textem o úspěšném uložení → klik `Ok` → zavření dialogu a návrat do detailu (pravděpodobně s aktualizovanými čipy aliasů; není explicitně vyobrazeno).
6. V kterémkoli kroku `Zpět` → návrat na předchozí krok (Souhrn → formulář → výběr jazyka); X → zavření dialogu.
7. V detailu klik na tužku → dialog `Úprava názvu profese` (viz samostatná stránka); klik na oko/zámek → dialog publikace/odpublikace/zámku (viz samostatná stránka).
8. V detailu klik na teal `+` u `Zařazení do kategorií` → dialog výběru kategorie (viz `Profese – Výběry kategorií a profesí`); klik na `+` u vazeb → dialog výběru profese (pravděpodobně; není samostatně zdokumentováno).
9. Klik na `×` u čipu aliasu / řádku kategorie / vazby → odebrání položky (zda okamžitě, nebo s potvrzením, není doloženo).


**Pravidla**
- Překlady názvu jsou pro CS, SK a EN; nevyplněný překlad je označený `Nevyplněno` (růžově).
- Aliasy se zadávají po jazycích; každá odrážka je samostatný alias.
- Profese lze zařadit do kategorií a navázat na rodiče i potomky, včetně skrytých vazeb.
- Prázdné `Zařazení do kategorií` je v default stavu zvýrazněné růžově (spolu s nevyplněnými SK/EN) = znak „Defaultního stavu“ (viz stránka Publikace, odpublikace a zámek).
- V default stavu jsou tlačítka publikace (oko) a zámku šedivá/neaktivní; úprava zůstává aktivní.
- Validace prázdného odrážkového pole nebo duplicitních aliasů není popsána (v ukázce zůstává prázdnáposlední odrážka, která se zřejmě ignoruje).


**Rozpory**
- **Rozpor názvu:** hlavička detailu a první dvě obrazovky aliasů používají `Dělník ve výrobě`, formulář/souhrn/potvrzení používají `Dělník`.
- **Překlep v potvrzení:** `Tyto aliasy by k profesi "Dělník" úspěšně uloženy` (chybí „ly“ ve slově „byly“).
- Text zmiňuje skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech – na žádném obrázku nejsou; v exportu se nezobrazují.
- Není zdokumentováno, jak přesně se dialog aliasů otevírá (tlačítko `+` v sekci Aliasy na screenshotu vyplněného detailu není vidět – je vidět jen u prázdného stavu; u vyplněného jsou tam čipy, takže `+` pravděpodobně mizí nebo je jinde).
- Není vysvětlen rozdíl mezi `Specifické vazby` a `Skryté vazby` (business význam, kde se skryté vazby používají).
- Není vyobrazen dialog pro přidání vazeb (rodič/potomek) ani důsledek odebrání `×` (okamžité vs. s potvrzením).
- Není popsáno, zda lze aliasy zadat i pro SK (v ukázce chybí) a jak se řeší duplicity.
- Chybí chování při neuložení / chybové hlášky.


## Profese – Detail kategorie (`admin/nastaveni-O0t/profese-detail-kategorie`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-kategorie · důvěryhodnost: vysoká – 3 screenshoty (vyplněný detail, nevyplněná pole, dialog výběru popisků) potvrzené textem; nejasné je přidání podkategorie tlačítkem složky a smysl „Hlavní kategorie“ přepínače.

**Shrnutí**
Detail kategorie zobrazuje překlady názvu (CS/SK/EN), popisky kategorie, zařazení do kategorií (hlavní kategorie / nadřazená kategorie) a potomky (podkategorie + profese). V hlavičce jsou tři ikonová tlačítka publikace/zámek/úprava. Popisky se vybírají vícevýběrovým dialogem se seznamem kategorií a profesí.


**Uživatelský průběh**
1. Ve výpisu admin klikne na kategorii → otevře se `Detail kategorie` (stav A/B).
2. Klik `+` v sekci `Popisek kategorie` → dialog `Výběr popisku kategorie` s podtitulem aktuální kategorie (v ukázce `Doprava`, i když detail je `Bankovnictví` – jde o jiný mock).
3. V dialogu admin píše do `Hledat v kategorii ...` → filtruje seznam; zaškrtne checkboxy u položek (míchají se kategorie i profese) → klik `Hotovo` → vybrané popisky se zobrazí v sekci `Popisek kategorie` (není vyobrazeno, ale odpovídá stavu A).
4. `Zrušit` / X → zavření dialogu bez změny.
5. Klik `×` u popisku → odebrání popisku (bez potvrzení? nevyobrazeno).
6. Klik `+` u `Zařazení do kategorií` → dialog výběru kategorie (`Profese – Výběry kategorií a profesí`), výběr nadřazené kategorie se propíše do řádků vedle `Hlavní kategorie`.
7. Klik na toggle u `Hlavní kategorie` → přepnutí příznaku hlavní kategorie (chování není blíže popsáno).
8. Klik na `+` osoba v `Potomci` → přidání profese (pravděpodobně dialog `Přidat profesi` pod tuto kategorii); klik na `+` složka → přidání podkategorie (způsob není popsán, text u Přidání kategorie říká, že kategorie se přidávají jako hlavní).
9. Klik `×` u potomka → odebrání vazby na potomka.
10. Tužka → `Úprava názvu kategorie`; oko/zámek → publikace/odpublikace/zámek (samostatné stránky).


**Pravidla**
- Kategorie má překlady názvu pro CS, SK a EN.
- Popisky kategorie se vybírají z dialogu se seznamem položek (vícevýběr checkboxy); v seznamu se míchají kategorie (ikona složky) a profese (ikona osoby).
- Kategorie může být hlavní (`Hlavní kategorie` toggle), zařazená pod jinou kategorii (`Zařazení do kategorií` seznam), a mít potomky (podkategorie i profese).
- Prázdné SK/EN a prázdné Zařazení do kategorií (mimo Hlavní kategorie) jsou v default stavu zvýrazněné růžově; publikace/zámek jsou disabled.
- Dialog používá jednotné číslo `Výběr popisku kategorie`, sekce `Popisek kategorie`.


**Rozpory**
- Dialog má název v jednotném čísle `Výběr popisku kategorie`, sekce detailu `Popisek kategorie` (text to sám uvádí jako poznámku).
- V dialogu se míchají kategorie (složka) a profese (osoba) – text potvrzuje, účel mixu není vysvětlen (pravděpodobně výběr „popisků“ = reprezentativních položek kategorie).
- Dialog je otevřený pro kategorii `Doprava`, ale detail na screenshotu je `Bankovnictví` – mock data nesouvisí.
- Není vysvětleno, co dělá toggle `Hlavní kategorie` (zda odznačení z kategorie udělá podkategorii, nebo jen příznak) a zda řádek `Hlavní kategorie` je vždy přítomný.
- Text říká, že kategorie se přidávají jako hlavní kategorie, ale karta `Potomci` má tlačítko `+` se složkou (přidání podkategorie) – není popsán postup, jak se podkategorie vytvoří/zařadí.
- Není vyobrazen výsledek po `Hotovo` v dialogu popisků (jak vypadá naplněná sekce – odpovídá stavu A).
- Chybí validace (max počet popisků, povinnost) a chování při odznačení/odebrání.


## Profese – Přidání profese nebo kategorie (`admin/nastaveni-O0t/profese-pridani-profese-nebo-kategorie`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-pridani-profese-nebo-kategorie · důvěryhodnost: vysoká – 9 screenshotů pokrývá menu, oba formuláře (prázdný/vyplněný), potvrzení i výsledek; text přesně sedí (včetně poznámky o mezeře před otazníkem).

**Shrnutí**
Vícekrokový dialog pro hromadné přidání profesí nebo kategorií z výpisu tlačítkem `+ Přidat položku` (nebo ikonou `+` v drobečkové navigaci). Nejdřív menu `Přidat položky` (Profese / Kategorie), pak odrážkový formulář (každá odrážka = samostatná položka), potvrzení s výčtem a výsledkové okno. Profese se přidávají pod aktuálně otevřenou kategorii, kategorie vždy jako hlavní kategorie.


**Uživatelský průběh**
1. Ve výpisu admin klikne na `+ Přidat položku` (1. úroveň / prázdný stav) nebo na teal `+` v drobečkové řadě (2./3. úroveň) → otevře se `Přidat položky` (Profese / Kategorie).
2. Volba `Profese` → dialog `Přidat profesi` s podtitulem `Pod: <aktuální kategorie>` (v ukázce `Asistenti a sekretáři ve firmách`).
3. Admin zadá profese po odrážkách (každá odrážka samostatná profese, ukázka `Asistent primáře`) → klik `Pokračovat` → potvrzení s dotazem a výčtem profesí.
4. V potvrzení `Uložit` → výsledek `Tato profese byla úspěšně přidána pod kategorii "…"` + seznam → `Ok` → návrat do výpisu (pravděpodobně aktualizovaného o nové profese).
5. V potvrzení `Zpět` → zpět na formulář (data zůstanou); X → zavření dialogu.
6. Volba `Kategorie` → dialog `Přidat kategorii` s podtitulem `Jako hlavní kategorii`; odrážky (ukázka `Logistika`, `Školství a vzdělání`) → `Pokračovat` → potvrzení `Opravdu si přejete přidat tyto kategorie jako hlavní kategorie ?` → `Uložit` → výsledek `Tyto kategorie byly úspěšně přidány jako hlavní kategorie` + seznam → `Ok`.
7. Chybové/validační stavy (prázdné pole, samé prázdné odrážky, duplicity) nejsou vyobrazeny.


**Pravidla**
- Každá odrážka v poli znamená samostatnou profesi nebo kategorii (hromadné přidání).
- Profese se přidávají pod aktuálně otevřenou kategorii.
- Kategorie se přidávají jako hlavní kategorie.
- Před uložením se vždy zobrazí potvrzení s výčtem položek.
- Názvy se v tomto kroku zadávají v jednom jazyce (pravděpodobně CS); překlady SK/EN se doplňují až v detailu (`Nevyplněno`) – odvozeno z detailu, zde výslovně neuvedeno.
- Poznámky: tlačítko ve výpisu `Přidat položku`, dialog `Přidat položky`, formuláře `Přidat profesi` a `Přidat kategorii`; v potvrzení je mezera před otazníkem; texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ se vyskytují v podkladech, ale v exportu se nezobrazují.


**Rozpory**
- Názvy dialogů: tlačítko `Přidat položku` (jednotné číslo), dialog `Přidat položky` (množné), formuláře `Přidat profesi`/`Přidat kategorii`. Text na tuto nekonzistenci sám upozorňuje.
- V potvrzení je mezera před otazníkem (`... ?`), stejně jako v potvrzení výsledku.
- Výsledek u profese používá singulár `Tato profese byla úspěšně přidána…` i když lze přidat více profesí najednou – jak text vypadá pro více položek, není jasné (u kategorií je plurál `Tyto kategorie byly…`).
- Není vyobrazen validační stav prázdného pole ani duplicit; není jasné, zda prázdná odrážka na konci je jen vizuální chování textarea a při uložení se ignoruje (v ukázce zůstává).
- Není popsáno, jak se zadává název v jiných jazycích při vytvoření (pravděpodobně jen CS, ostatní `Nevyplněno` v detailu).
- Skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech, v exportu nejsou.


## Profese – Publikace, odpublikace a zámek (`admin/nastaveni-O0t/profese-publikace-odpublikace-a-zamek`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-publikace-odpublikace-a-zamek · důvěryhodnost: vysoká – 17 screenshotů pokrývá všech 8 operací (profese/kategorie × publikace/odpublikace/zamknout/odemknout), potvrzení, výsledky i přehled 5 stavových kombinací; text sedí včetně známých překlepů.

**Shrnutí**
Akce publikace, odpublikace, zamknutí a odemknutí profese nebo kategorie se spouštějí ikonovými tlačítky v hlavičce detailu (oko = publikace, zámek = zamknutí). Každá akce má potvrzovací dialog s volitelným zaškrtnutým polem `Zahrnout v této operaci všechny potomky (176)` a výsledkové okno s informací o zahrnutí potomků. Stránka také definuje pět stavů kombinace publikace a zámku (včetně `Defaultní stav`).


**Uživatelský průběh**
1. V detailu profese/kategorie admin klikne na oko (publikace/odpublikace) nebo zámek (zamknout/odemknout) v hlavičce → otevře se potvrzovací dialog příslušné operace.
2. V dialogu je předzaškrtnuté `Zahrnout v této operaci všechny potomky (176)`; admin může checkbox odškrtnout (chování výsledku bez potomků není vyobrazeno) → klik na akční tlačítko (`Publikovat` / `Odpublikovat` [jen textově, na tlačítku je `Publikovat`] / `Zamknout` / `Odemknout`).
3. Systém zobrazí výsledkové okno s fajfkou, textem o úspěchu, názvem entity a řádkem `Zároven byly zahrnuty všichni potomci` → klik `Ok` → návrat do detailu s aktualizovanými ikonami stavu.
4. `Zrušit` nebo X → zavření dialogu bez akce.
5. Stavový automat (obr. 17): Default (nevyplněné povinné jazyky / chybějící kategorie) → po doplnění `Nepublikováno – Odemčeno`; publikace → `Publikováno – Odemčeno`; zamknutí → `Publikováno – Zamčeno`; odpublikace → `Nepublikováno – Odemčeno`; odemknutí → zpět na odpovídající odemčený stav. V zamčených stavech je oko disabled (zůstává vizuálně zapnuto/vypnuto), zámek je červený se zamčeným zámkem.


**Pravidla**
- Volitelné pole `Zahrnout v této operaci všechny potomky` je ve výchozím stavu zaškrtnuté; v závorce je počet potomků (v mockupu 176).
- Zamknutí používá červené tlačítko; odemknutí, publikace i odpublikace tyrkysové (teal).
- Po publikaci, odpublikaci, zamknutí i odemknutí se zobrazí potvrzení s výsledkem a informací o zahrnutí potomků.
- `Defaultní stav` = nejsou vyplněné názvy ve všech povinných jazycích a není vybrána kategorie, do které profese/kategorie patří. V tomto stavu jsou publikace a zámek disabled (oko i zámek šedé).
- Stavy: Nepublikováno – Odemčeno / Publikováno – Odemčeno / Nepublikováno – Zamčeno / Publikováno – Zamčeno. Zamčení zpřístupňuje jen červený zámek; oko je v zamčených stavech disabled (nelze měnit publikaci, dokud se neodemkne).
- Tužka (úprava) zůstává aktivní (teal) ve všech stavech včetně zamčeného (na obr. 17); není popsáno, zda zámek blokuje jen publikaci, nebo i editaci (rozpor k otázce).


**Rozpory**
- **Překlepy potvrzené screenshoty:** `Zároven byly zahrnuty všichni potomci` (má být „Zároveň“); u odpublikace je tlačítko `Publikovat` místo `Odpublikovat`; výsledek odemknutí profese má titulek `Zamknout profese`; výsledek odemknutí kategorie má titulek `Odemknout profese` (místo kategorie).
- Text popisuje varování/akci `Odpublikovat` v potvrzení, ale screenshot má `Publikovat` – text sám překlep přiznává v Poznámkách.
- Chybí chování při odškrtnutí checkboxu `Zahrnout v této operaci všechny potomky` – výsledkový text `Zároven byly zahrnuty všichni potomci` je zobrazen jen se zaškrtnutým polem; text říká, že se vždy zobrazí informace o zahrnutí potomků. Není vyobrazen výsledek bez potomků.
- Počet potomků `(176)` je ve všech mock uplech stejný bez ohledu na entitu (Dělník vs Bankovnictví) – mock data.
- `Defaultní stav`: v obr. 17 je oko šedé a zámek šedý odemčený; není popsáno, zda je default stav vždy „Nepublikováno – Odemčeno“ s disabled akcemi, nebo samostatný pátý stav (legenda ho uvádí jako samostatný řádek).
- V zamčeném stavu zůstává tužka (úprava) aktivní teal – není jasné, zda zámek blokuje jen publikaci, nebo má blokovat i editaci.
- Není vysvětleno, kdo/co zámek chrání (jiný admin? API? import?).
- Není popsáno, zda publikace vyžaduje vyplněné všechny povinné překlady (default stav to naznačuje, ale pravidlo není explicitní).


## Profese – Výběry kategorií a profesí (`admin/nastaveni-O0t/profese-vybery-kategorii-a-profesi`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vybery-kategorii-a-profesi · důvěryhodnost: vysoká – 7 screenshotů pokrývá vícekrokový výběr kategorií i profesí (první úroveň, vnoření, výběr); drobné nejasnosti u významu počtů v závorkách a chybějícího odznaku u profesí.

**Shrnutí**
Výběrové dialogy pro přiřazení kategorií a profesí, otevírané z detailu profese nebo kategorie tlačítky `+`. Výběr je vícekrokový: nejdřív kategorie (případně podkategorie), pak profese. U kategorií lze použít `Vybrat celou kategorii`, u profesí se zaškrtávají jednotlivé položky; počet vybraných kategorií se zobrazuje v růžovém odznaku u názvu dialogu.


**Uživatelský průběh**
1. V detailu profese admin klikne na teal `+` u `Zařazení do kategorií` → otevře se dialog `Kategorie` na 1. úrovni (obr. 1).
2. Klik na kategorii `Bankovnictví` (s chevronem) → vnořená obrazovka s `Vybrat celou kategorii` a podkategoriemi (obr. 2).
3. Zaškrtnutím `Vybrat celou kategorii` nebo podkategorie (checkbox) → vybraná kategorie se označí fajfkou v seznamu a v hlavičce přibude růžový odznak `1` (obr. 3); `Hotovo` potvrdí výběr (návrat do detailu – nevyobrazeno).
4. `Zpět` ve vnořené úrovni → návrat na 1. úroveň; `Hotovo` kdykoli → potvrzení a zavření.
5. V detailu kategorie (Potomci) / profese (vazby) klik na `+` u výběru profesí → dialog `Profese` (obr. 4) → klik na kategorii `Doprava` → seznam profesí/podkategorií (obr. 5) → klik na `Dispečeři dopravy` (chevron) → seznam profesí s počty (obr. 6) → zaškrtnutí `Dispečer lodní dopravy (7)` (obr. 7) → `Hotovo`.
6. Vyhledávání: zadání textu do placeholderu `Např. Řidič, Programátor, Hutnictví ...` → filtruje seznam (chování není vyobrazeno).
7. X → zavření dialogu bez potvrzení (pravděpodobně zahodí výběr).


**Pravidla**
- Výběr je vícekrokový – nejdřív kategorie, případně podkategorie, pak profese.
- U kategorií lze použít `Vybrat celou kategorii`, u profesí se zaškrtávají jednotlivé položky.
- Počet vybraných kategorií se zobrazuje v odznaku u názvu dialogu (ukázka `1`).
- Počty v závorkách udávají počet položek v dané kategorii (v mockupu 75 u všech kategorií i mezilehlých profesí; na nejnižší úrovni u profesí 7 / 0 / 9 – pravděpodobně počet inzerátů nebo potomků, není vysvětleno).
- V dialogu `Kategorie` chybí u 1. úrovně tlačítko `Zpět`, na dalších úrovních je.
- Placeholder `Např. Řidič, Programátor, Hutnictví ...` odpovídá spíš profesím než kategoriím (poznámka zadání).
- V podkladech se objevuje text `Znalost cizých jazyků` (překlep cizích), v exportu dialogu se nezobrazuje.


**Rozpory**
- Text používá názvy `Výběr kategorie` / `Výběr profese`, ale titulky dialogů na screenshotech jsou jen `Kategorie` a `Profese`.
- Počet vybraných položek: text říká „Počet vybraných kategorií se zobrazuje v odznaku u názvu dialogu“. U vybrané kategorie je odznak `1`; u vybrané profese (obr. 7) žádný odznak není – buď se odznak týká jen kategorií (jak text říká), nebo jde o nekonzistenci.
- Význam počtů v závorkách: text říká „počet položek v dané kategorii“, ale všechny kategorie i mezilehlé profese mají `(75)` a až nejnižší profese mají `(7)/(0)/(9)` – může jít o počet inzerátů/zařazení, není vysvětleno.
- Placeholder `Např. Řidič, Programátor, Hutnictví ...` je v dialogu `Kategorie` (kategorie podle něj vypadají jako profese) – text to sám vytýká.
- V dialogu Kategorie chybí na 1. úrovni `Zpět`, na 2. úrovni je – text přiznává jako nekonzistenci.
- Text `Znalost cizých jazyků` (překlep) je v podkladech, v exportu dialogu se nezobrazuje.
- Není vyobrazeno, zda `Hotovo` v dialogu Kategorie ukládá rovnou do detailu (pravděpodobně) a zda více vybraných kategorií najednou (odznak >1) je možné.
- Růžový podtitulek `Depař` u `Dozorčí přepravy/depa` není vysvětlen (možná štítek/upozornění).
- Není popsáno, co lze vybrat v dialogu Profese na 1. úrovni (jen vnoření, nebo i checkbox u něčeho).


## Seznamy (`admin/nastaveni-O0t/seznamy`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/seznamy · důvěryhodnost: nízká – stránka je jen placeholdery „Stav: čeká na zadání“, bez obrázků a bez jakéhokoli popisu chování.

**Shrnutí**
Zastřešující/rozcestná stránka pro „Seznamy používané v nastavení“ v knize Nastavení. Zadání zatím neexistuje – jde o stub čekající na doplnění. Odkazuje na kapitolu `Nastavení – Datové zdroje`.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Seznamy` → zobrazí se zatím nespecifikovaná stránka (čeká na zadání).
2. Klik na odkaz `Nastavení – Datové zdroje` → kapitola Datové zdroje.


**Pravidla**
- Žádné zdokumentované (stav „čeká na zadání“).


**Rozpory**
- Zcela chybí zadání: nevíme, jaké seznamy, jaké obrazovky, žádná pravidla ani vazby.
- Není jasné, zda jde o skutečnou produktovou stránku, nebo jen pomocný rozcestník v dokumentaci.
- Chybí obrázek – nelze nic vizuálního modelovat.


## Firmy (`admin/nastaveni-O0t/firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/firmy · důvěryhodnost: střední – rozcestník s odkazy a stavem zpracování, ale bez jediného obrázku a bez popisu UI; obsah je stručný a odkazuje na samostatné stránky.

**Shrnutí**
Rozcestná stránka číselníků pro firmy v Nastavení, shrnující tři oblasti: Právní formy, Obory činností a Typy zaměstnavatele. U prvních dvou uvádí, že jsou zpracované (s odkazy na jejich stránky), u Typů zaměstnavatele stav „čeká na zadání“. Souvisí s kapitolou Nastavení – Datové zdroje.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Datové zdroje → Firmy` (rozcestník) → vidí tři oblasti a jejich stav.
2. Klik `Právní formy` → otevře se stránka `Právní formy` (výpis podle země, přidání, úprava, smazání).
3. Klik `Obory činností` → otevře se stránka `Obory činností` (výpis, výběr kategorie, úprava názvu, smazání oboru) – stránka není v tomto batchi.
4. Sekce `Typy zaměstnavatele` je zatím neobsazená (čeká na zadání).
5. Odkaz `Nastavení – Datové zdroje` → kapitola Datové zdroje.


**Pravidla**
- Právní formy: výpis podle země, přidání, úprava a smazání právní formy.
- Obory činností: výpis, výběr kategorie, úprava názvu a smazání oboru.
- Typy zaměstnavatele: zatím bez zadání.


**Rozpory**
- Žádný screenshot – vzhled rozcestníku Firmy není zdokumentován.
- Chybí stránka `Obory činností` v tomto batchi (odkaz existuje, obsah neznámý).
- Sekce `Typy zaměstnavatele` je neúplná (čeká na zadání).
- Není jasné, zda je `Firmy` skutečná obrazovka v aplikaci, nebo jen kapitola/rozcestník v dokumentaci.


## Právní formy (`admin/nastaveni-O0t/pravni-formy`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/pravni-formy · důvěryhodnost: vysoká – 14 screenshotů pokrývá výpis, prázdný stav, menu položky, přidání, úpravu i smazání (formuláře, potvrzení, výsledky); text sedí včetně známých překlepů.

**Shrnutí**
Číselník právních forem v `Nastavení → Datové zdroje → Firmy → Právní formy`, otevíraný z rozcestníku Datové zdroje kliknutím na kartu Právní formy. Výpis je filtrovaný podle země (ukázka Česká Republika), položka má číslo a název; kliknutím na řádek se otevře menu `Právní forma` s akcemi Upravit a Smazat. Přidání i úprava jsou vícekrokové (formulář → potvrzení → výsledek), smazání vyžaduje zaškrtnutí potvrzovacího pole.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Datové zdroje → karta Právní formy` (nebo `Firmy → Právní formy`) → zobrazí se Výpis právních forem pro zemi `Česká Republika` (stav A) nebo prázdný stav (stav B).
2. Přepnutí země (chevron u `Česká Republika`) → načte se seznam právních forem dané země (jiné země nejsou vyobrazeny).
3. Klik na řádek položky (šipka `>`) → modal `Právní forma` s `Upravit` / `Smazat` (stav C).
4. **Přidání:** klik `+ Přidat položku` → formulář `Přidat právní formu` (stav D) → vyplnění čísla, názvu, zkratek, výběr `Ziskový/Neziskový` a `Soukromý/Státní` (stav E) → `Uložit` → potvrzení s dotazem a názvem (stav F) → `Uložit` → výsledek `Tato právní forma byla úspěšně uložena` (stav G) → tlačítko v patičce (`Uložit`/`Zpět`) → návrat do výpisu (pravděpodobně; nevyobrazeno).
5. **Úprava:** v menu `Upravit` → formulář `Úprava právní formy` s předvyplněnými hodnotami (stav H) → úprava zkratek na `s.r.o.` (stav I) → `Uložit` → potvrzení `Opravdu si přejete uložit úpravu této prání formy ?` s `112. Společnost s ručením omezeným` (stav J) → `Uložit` → výsledek (stav K).
6. **Smazání:** v menu `Smazat` → dialog `Smazat právní formu` s nezaškrtnutým `Chci smazat právní formu` (oranžové upozornění, výstražný trojúhelník, stav L) → zaškrtnutí checkboxu (stav M) → `Smazat` → výsledek `Tato právní forma byla úspěšně smazána` (stav N).
7. `Zpět` v potvrzení → návrat na formulář; `Zrušit`/X → zavření bez uložení.
8. Pozn.: tlačítko `Smazat` je vizuálně aktivní i bez zaškrtnutí pole (poznámka zadání) – zda je kliknutí bez checkboxu zablokované, není na screenshotech doloženo.


**Pravidla**
- Seznam se přepíná podle země (v mockupu `Česká Republika`).
- Při přidání i úpravě jsou povinné: číslo, název, zkratky a přiřazení subjektu (`Ziskový/Neziskový`, `Soukromý/Státní`).
- Položka se upravuje nebo maže z menu `Právní forma`.
- Smazání se potvrzuje zaškrtnutím pole `Chci smazat právní formu`.
- V potvrzení přidání, úpravy i smazání je překlep `prání formu` (místo `právní formu`); u úpravy je navíc mezera před otazníkem.
- Název mockupu je `Okna - Úpráva právní formy` (správně Úprava) – vada mockupu.
- V podkladech je `zároveń` místo `zároveň` (text se v exportu nezobrazuje).
- Tlačítko `Smazat` je aktivní i bez zaškrtnutí potvrzovacího pole (vizuálně).
- Po úspěšném přidání, úpravě i smazání je v patce tlačítko `Uložit` místo `Ok` nebo `Zavřít`.
- V levém menu je `Učetnictví` bez diakritiky a `Promo kódy`.
- Validace (prázdná povinná pole, duplicitní číslo, formát zkratek) není vyobrazena; hvězdičky značí povinná pole.


**Rozpory**
- **Překlepy v potvrzeních:** `prání formu` místo `právní formu` (přidání, úprava, smazání); u úpravy a smazání navíc mezera před `?`; text je sám zmiňuje.
- **Název mockupu:** `Okna - Úpráva právní formy` (správně Úprava) – vada mockupu.
- **Tlačítko `Smazat` je aktivní i bez zaškrtnutí pole** – text to uvádí jako poznámku; zda je akce reálně povolená/blokovaná, není na screenshotu vidět (tlačítko je červené v obou stavech).
- **Patička výsledků:** po úspěšném přidání, úpravě i smazání je v patce `Zpět` a `Uložit` místo `Ok`/`Zavřít` – text to uvádí jako vadu. Není jasné, co `Zpět` ve výsledku dělá (vrací na formulář s daty?).
- V podkladech je `zároveń` místo `zároveň` (v exportu se nezobrazuje).
- Breadcrumb používá singular `Právní forma`, nadpis stránky/knihy `Právní formy`, tlačítko `+ Přidat položku` (obecné, ne `+ Přidat právní formu`).
- Není vyobrazena validace povinných polí (hvězdičky) ani chybové hlášky; nejsou zobrazeny jiné země než `Česká Republika`.
- Není vysvětleno, zda je číslo právní formy unikátní klíč a zda ho lze při úpravě měnit (v ukázce beze změny).
- Není popsán formát zkratek (`s.r.o; s r o` – středník, mezery; po úpravě `s.r.o.`).
- Vizuální rozdíl proti modulu Profese: tlačítko `+ Přidat položku` je pod kartou (zde), v Profesích uvnitř karty; potvrzovací dialogy nemají checkbox potomků.
- Text zmiňuje „V levém menu je Učetnictví bez diakritiky a Promo kódy“ – na screenshotu potvrzeno `Učetnictví`.


## Obory činností (`admin/nastaveni-O0t/obory-cinnosti`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/obory-cinnosti · důvěryhodnost: vysoká – 12 screenshotů (výpis, prázdný stav, výběr kategorie, menu možností, celý tok úpravy i smazání) potvrzuje text včetně překlepů v UI; nejasný je jen význam „výběru kategorie“ (viz Rozpory).

**Shrnutí**
Číselník **oborů činností** v administraci na cestě `Nastavení → Datové zdroje → (skupina Firmy) → Obory činností`. Stránka umí zobrazit seznam oborů (řádky s názvem a šipkou), přidat položku (otevře dialog výběru kategorie), upravit název oboru (dvoukrokový dialog s potvrzením a výsledkem) a smazat obor (potvrzení s povinným zaškrtnutím + informace o e-mailu firmám). Data jsou řízený číselník, který používá nastavení firem/inzerentů.


**Uživatelský průběh**
1. Admin otevře `Nastavení → Datové zdroje → Obory činností` (karta v rozcestníku Datové zdroje) → zobrazí se Výpis oborů s breadcrumbem a tlačítkem `+ Přidat položku` (obr. 1); při prázdném číselníku hláška `Zatím zde není žádná kategorie firem` (obr. 2).
2. Klik na `+ Přidat položku` → otevře se dialog `Kategorie` s vyhledáváním a seznamem kategorií s ikonou složky (obr. 3/4). (Přesný vztah k „přidání oboru“ viz Rozpory – dialog ukazuje kategorie/ profese.)
3. V dialogu `Kategorie`: zadání textu do vyhledávání filtruje seznam (placeholder `Např. Řidič, Programátor, Hutnictví ...`), scroll posouvá seznam; klik `Hotovo` nebo `X` dialog zavře (výsledek přidání není na screenshotu doložen).
4. Ve výpisu klik na řádek oboru → otevře se menu `Obor činnosti` s podtitulem názvu a akcemi `Upravit` / `Smazat` (obr. 5).
5. `Upravit` → dialog `Úprava názvu oboru činnosti`: `Aktuální název` předvyplněný, `Nový název *` povinný. Prázdné `Nový název` nelze potvrdit (validace povinného pole; obr. 6). Po vyplnění (např. `Doprava a logistika`, obr. 7) klik `Pokračovat` → potvrzovací dialog `Opravdu si přejete upravit název u tohoto oboru činnosti ?` s původním a novým názvem a tlačítky `Zpět` / `Upravit` (obr. 8). `Zpět` → návrat k formuláři; `Upravit` → výsledek `Název tohoto oboru činnosti byl úspěšně upraven` s tlačítkem `Ok` (titulek `Uprava názvu profilu`, obr. 9). `Zrušit`/`X` → zavření bez změny.
6. `Smazat` → dialog `Smazat obor činnosti` s varováním o e-mailu firmám, checkboxem `Chci smazat obor činnosti` a tlačítky `Zrušit` / `Smazat` (obr. 10 nezaškrtnuto, obr. 11 zaškrtnuto). Zaškrtnutím checkboxu zmizí oranžový výstražný trojúhelník. Potvrzení `Smazat` → výsledek `Tento obor činnosti byl úspěšně smazán` + `Ok` (obr. 12); `Zrušit`/`X` → zavření bez smazání.
7. (Dle textu pr …


**Pravidla**
- Seznam oborů se zobrazuje bez přepínače země (na rozdíl od např. Právních forem).
- Nový název je povinný (`*`) a změna se potvrzuje potvrzovacím dialogem (dvoufázový tok formulář → potvrzení → výsledek).
- Smazání vyžaduje zaškrtnutí pole `Chci smazat obor činnosti`; checkbox je doprovázen oranžovým varováním, dokud není zaškrtnutý. Poznámka dokumentace: tlačítko `Smazat` je aktivní (vizuálně stejné růžové) i bez zaškrtnutí – tedy nejde o disabled stav.
- Firmám přiřazeným pod mazanou kategorii se posílá informační e-mail, aby si změnily obor činnosti.
- Pořadí položek je abecední (Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a finance, Energetika, dále Farmacie…).
- Známé textové vady v UI (potvrzeno screenshoty): placeholder dialogu Kategorie obsahuje profese (`Řidič, Programátor, Hutnictví`), prázdný stav používá „kategorie firem“, potvrzení smazání obsahuje `tutento` a `zaroveń` a chybí čárka za „kategorii“, před otazníky je mezera, titulek výsledku úpravy je `Uprava názvu profilu`. Levé menu má `Učetnictví` bez diakritiky a položku `Promo kódy`.


**Rozpory**
- **Nejasný význam dialogu `Kategorie`:** text ho popisuje jako „Výběr kategorie“ otevíraný (pravděpodobně) z `+ Přidat položku`, ale obsahuje profese v placeholderu (`Řidič, Programátor, Hutnictví`) a seznam připomíná kategorie/profese, ne obory činností. Jak přesně výběr kategorie vytvoří nový obor činnosti (a co se stane po `Hotovo`) není na screenshotu doloženo – chybí výsledkový stav přidání.
- **Terminologie:** prázdný stav říká `kategorie firem`, jinde `obor činnosti`/`kategorie`; titulek výsledku úpravy `Uprava názvu profilu` (bez diakritiky, „profilu“).
- **Překlepy v UI:** `tutento`, `zaroveń`, chybějící čárka za „kategorii“, mezera před `?` (`…činnosti ?`), `Učetnictví` v levém menu.
- **Aktivní tlačítko `Smazat` bez zaškrtnutí:** dokumentace tvrdí, že tlačítko je aktivní i bez zaškrtnutí; screenshoty ukazují stejnou růžovou barvu v obou stavech, ale není doloženo, zda klik skutečně smaže, nebo jen zobrazí chybu.
- **Chybí:** chybový stav validace prázdného `Nový název`, ošetření duplicitního názvu, výsledek přidání položky, vyhledávání výsledky v dialogu Kategorie, stránkování dlouhého seznamu (jen scroll).
- **Menší rozpor v obsahu menu:** starší screenshoty jiných admin stránek neuvádějí `Zprávy`/`Služby`; zde (a v `Levé menu – finální podoba`) menu obsahuje Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, Nastavení.


## Nabídky (`admin/nastaveni-O0t/nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/nabidky · důvěryhodnost: střední – jde o explicitní placeholder („Stav: čeká na zadání“), žádný screenshot ani popis obrazovky; jisté je jen téma číselníku a jeho zařazení pod Datové zdroje.

**Shrnutí**
Zatím nerozpracovaná stránka pro číselník **Nabídky** v administraci (Nastavení → Datové zdroje). Text pouze vyjmenovává, čeho se má číselník týkat: smluvní vztahy, praxe, směnnost, vhodné i pro, vzdělání, jazyky, řidičská oprávnění a benefity. Funkcionalita čeká na zadání.


**Uživatelský průběh**
- Není doložen. Stránka je v dokumentaci označená jako `Stav: čeká na zadání` – uživatelský tok (výpis, přidání, úprava, smazání) zatím není definovaný.


**Pravidla**
- Žádná pravidla nejsou definována (`Stav: čeká na zadání`).


**Rozpory**
- Zcela chybí zadání, obrazovky, pravidla, vazby na konkrétní pole nabídky v Business/Admin.
- Text je zplácaný bez mezer (`benefity.Stav: čeká na zadání.Souvisí: …`) – jen důkaz raného placeholderu.
- Není jasné, zda jde o jeden číselník „Nabídky“, nebo o sadu číselníků pro vlastnosti nabídek (podobně jako Profese/Seznamy).


## Členství (`admin/sluzby/clenstvi`)

- URL: https://bookstack.vpn.actijobs.com/books/sluzby/page/clenstvi · důvěryhodnost: střední – explicitní placeholder („Stav: čeká na zadání“), žádný screenshot; jediné konkrétní informace jsou účel správy balíčků členství a orientační tok výpis → editace.

**Shrnutí**
Placeholder stránka v knize **Služby** administrace pro správu **balíčků členství**. Dle jedné věty má obsahovat výpis členství a po kliknutí na položku nebo na `Přidat členství` otevřít editaci. Zbytek čeká na zadání.


**Uživatelský průběh**
Dle textu (bez doložených obrazovek):
1. Admin otevře `Služby → Členství` → zobrazí se výpis členství.
2. Klik na položku členství → otevře se editace daného členství (obsah formuláře nedoložen).
3. Klik na `Přidat členství` → otevře se editace pro nové členství (nedoloženo).
- Větve, validace, potvrzení a výsledkové stavy nejsou zadány.


**Pravidla**
- Žádná pravidla nejsou uvedena (`Stav: čeká na zadání`).


**Rozpory**
- Chybí veškeré obrazovky, pole, pravidla i vztah k ActiBonům a Ceníkům.
- Nejasné, zda „Členství – chybí podklad 02. - Detail - Členství“ v otevřených bodech patří k tomuto modulu Služby, nebo k detailu inzerenta.


## ActiBony (`admin/sluzby/actibony`)

- URL: https://bookstack.vpn.actijobs.com/books/sluzby/page/actibony · důvěryhodnost: střední – explicitní placeholder („Stav: čeká na zadání“), žádný screenshot; znám jen účel a tématické okruhy.

**Shrnutí**
Placeholder stránka v knize **Služby** administrace pro správu **ActiBonů**. Dle textu má jít o přehled, pravidla a operace s ActiBony (věrnostní/peněžní kredit portálu). Konkrétní funkcionalita čeká na zadání.


**Uživatelský průběh**
- Není doložen (`Stav: čeká na zadání`).


**Pravidla**
- Žádná pravidla nejsou na této stránce uvedena (pravidla ActiBonů jsou zmíněna jen jako budoucí obsah).


**Rozpory**
- Zcela chybí UI, formuláře, pravidla výpočtu a vztah k peněženkám/inzerentům.
- V dokumentaci je zmínka, že `Peněženka` byla přejmenována na `ActiBony` (viz otevřené body – zastaralé zadání 6.3), ale tato stránka to nerozvádí.


## Typy inzercí (`admin/sluzby/typy-inzerci`)

- URL: https://bookstack.vpn.actijobs.com/books/sluzby/page/typy-inzerci · důvěryhodnost: střední – explicitní placeholder („Stav: čeká na zadání“), žádný screenshot; jediná informace je účel stránky.

**Shrnutí**
Placeholder stránka v knize **Služby** administrace, která má spravovat **typy inzercí a jejich vlastnosti**. Obsah zatím čeká na zadání.


**Uživatelský průběh**
- Není doložen (`Stav: čeká na zadání`).


**Pravidla**
- Žádná pravidla nejsou uvedena.


**Rozpory**
- Zcela chybí UI, výčet typů, jejich vlastnosti, validace, vazby na ceníky a inzerci.
- Není jasný rozdíl mezi stránkou `Typy inzercí` a `Inzerce` („Inzerce – nastavení inzerce – pravidla, druhy a parametry inzerce“).


## Ceníky (`admin/sluzby/ceniky`)

- URL: https://bookstack.vpn.actijobs.com/books/sluzby/page/ceniky · důvěryhodnost: střední – explicitní placeholder („Stav: čeká na zadání“), žádný screenshot; jediná informace je účel stránky.

**Shrnutí**
Placeholder stránka v knize **Služby** administrace pro správu **ceníků služeb a inzerce**. Obsah čeká na zadání.


**Uživatelský průběh**
- Není doložen (`Stav: čeká na zadání`).


**Pravidla**
- Žádná pravidla nejsou uvedena.


**Rozpory**
- Zcela chybí UI, struktura ceníků, měny, DPH, platnost, vazby na typy inzercí/členství.
- Není jasné, zda jde o jeden globální ceník, nebo ceníky podle zemí/typů.


## Inzerce (`admin/sluzby/inzerce`)

- URL: https://bookstack.vpn.actijobs.com/books/sluzby/page/inzerce · důvěryhodnost: střední – explicitní placeholder („Stav: čeká na zadání“), žádný screenshot; znám jen účel (nastavení inzerce – pravidla, druhy a parametry inzerce).

**Shrnutí**
Placeholder stránka v knize **Služby** administrace pro **nastavení inzerce** – pravidla, druhy a parametry inzerce. Obsah čeká na zadání. Pozor: nejde o stránky knihy `Inzerce` (výpis/detail nabídek), ale o konfiguraci v Službách.


**Uživatelský průběh**
- Není doložen (`Stav: čeká na zadání`).


**Pravidla**
- Žádná pravidla nejsou na stránce vypsána (pravidla inzerce jsou jen zmíněna jako budoucí obsah).


**Rozpory**
- Zcela chybí UI, výčet parametrů, pravidel a druhů.
- Možný překryv s `Typy inzercí` a s kapitolou `Nastavení – Datové zdroje → Nabídky` (vlastnosti nabídek); vztah není vysvětlen.
- Záměna názvu `Inzerce` (Služby vs kniha Inzerce v adminu).


## Levé menu – finální podoba (`admin/navigace-adminu/leve-menu-finalni-podoba`)

- URL: https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/leve-menu-finalni-podoba · důvěryhodnost: vysoká – screenshot `inzr-leve-menu-v3.png` přesně odpovídá textovému výčtu položek, pořadí i aktivnímu stavu `Nastavení`; hover, responzivita a role doloženy nejsou (uvedeno i v textu).

**Shrnutí**
Finální podoba **levého menu administrace**, společné pro všechny admin stránky a pro rozcestníky Nastavení a Datové zdroje. Svislý seznam 10 položek v pevném pořadí; aktivní položka je tyrkysově podbarvená s bílým textem, neaktivní mají tyrkysový text na bílém pozadí. V rozcestnících je aktivní vždy `Nastavení`.


**Uživatelský průběh**
1. Admin je kdekoli v administraci → vidí stejné levé menu s 10 položkami ve stejném pořadí.
2. Klik na neaktivní položku (např. `Inzerce`, `Služby`, `Tikety`) → přechod do příslušného modulu, položka se stane aktivní (nový stav aktivního pruhu).
3. Klik na `Nastavení` → otevře se rozcestník Nastavení; v rozcestnících je aktivní `Nastavení`.
4. V rozcestníku `Datové zdroje` → zůstává aktivní `Nastavení` (dle textu), přestože obsah patří pod Datové zdroje.
- Hover, klávesová navigace, responzivní chování ani větvení podle rolí nejsou doloženy.


**Pravidla**
- Pořadí položek je na všech obrazovkách stejné.
- Aktivní položka = tyrkysové pozadí + bílý text; neaktivní = tyrkysový text na bílém pozadí.
- V rozcestnících je aktivní vždy `Nastavení`.
- Menu je společné pro všechny admin stránky a pro rozcestníky Nastavení i Datové zdroje.


**Rozpory**
- V levém menu je `Učetnictví` bez diakritiky (správně „Účetnictví“).
- Položka je `Promo kódy`, modul se jinde jmenuje `Promokódy` – sjednotit.
- Názvy v rozcestnících vs kapitolách knihy Nastavení: `Kurzy` vs `Měnové kurzy`, `Smluvní dokumenty` vs `Dokumenty`, `Profese a kategorie` vs `Profese`, chybějící kapitola pro `Hostované služby (CRON)`.
- Chybí dle dokumentace: hover stav, klávesová navigace, responzivita, viditelnost podle rolí, ikony/badge (nejsou v podkladech).
- V některých starších screenech (např. admin/inzerce) menu obsahovalo jen 8 položek + `Uživatelé` dole; tato finální verze má 10 položek včetně `Zprávy` a `Služby` a bez `Uživatelé`.


## Rozcestník Nastavení (`admin/navigace-adminu/rozcestnik-nastaveni`)

- URL: https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-nastaveni · důvěryhodnost: vysoká – screenshot `inzr-rozcestnik-nastaveni-v3.png` přesně potvrzuje všech 8 karet, jejich popisy, šipky i levé menu; jediná nejistota je chování po kliknutí (doloženo jen textem).

**Shrnutí**
Rozcestník sekce **Nastavení** v administraci – jedna karta (řádek) na každou sekci nastavení (Státy, Banky, Měny, Kurzy, Lokalizace, Smluvní dokumenty, Hostované služby (CRON), Datové zdroje). Otevírá se položkou `Nastavení` v levém menu. Každá karta má název, krátký popis a šipku vpravo; karty jsou v jednom sloupci bez filtrů a vyhledávání.


**Uživatelský průběh**
1. Admin klikne v levém menu na `Nastavení` → otevře se Rozcestník Nastavení (aktivní pruh na `Nastavení`, karty sekcí, obr. 1).
2. Klik na kartu `Státy` → otevře se sekce Státy (API služby, DPH, Formát faktur, Platební metody, Fakturační údaje…).
3. Klik na kartu `Banky` → sekce Banky (Název, Kód, SWIFT).
4. Klik na kartu `Měny` → sekce Měny (Název, Kód, SWIFT).
5. Klik na kartu `Kurzy` → sekce Kurzy (CZK vs EUR, CZK vs PLN…).
6. Klik na kartu `Lokalizace` → sekce Lokalizace (jazyky – Čeština, Slovenština…).
7. Klik na kartu `Smluvní dokumenty` → sekce Smluvní dokumenty (Obchodní podmínky, Podmínky užívání…).
8. Klik na kartu `Hostované služby (CRON)` → sekce Hostované služby (CRON).
9. Klik na kartu `Datové zdroje` → otevře se Rozcestník Datové zdroje (`admin/navigace-adminu/rozcestnik-datove-zdroje`).
- Jiné větve (nepřihlášený, chyba, prázdný seznam) nejsou doloženy.


**Pravidla**
- Kliknutím na kartu se otevře příslušná sekce; šipka vpravo značí průchod do detailu sekce.
- Karty jsou v jednom sloupci; mezi položkami nejsou žádné filtry ani vyhledávání.
- V rozcestníku je vždy aktivní položka `Nastavení` (platí i pro Rozcestník Datové zdroje).
- Žádná validační pravidla.


**Rozpory**
- **Banky a Měny mají stejný popis `Název, Kód, SWIFT`** – SWIFT patří bankám, ne měnám (text to označuje za chybu).
- **Hostované služby (CRON)** mají v popisu placeholder `Něco, Něco atp.` a v knize Nastavení pro ně zatím není kapitola (viz Otevřené body).
- **Kurzy vs Měnové kurzy** – sjednotit název s kapitolou v knize Nastavení.
- **Smluvní dokumenty** – karta odpovídá kapitole `Dokumenty` (obsahuje stránky Smluvní dokumenty, Smluvní dokumenty – Verze, Typy dokumentu); zvážit sjednocení názvu.
- Chybí prázdný nebo chybový stav rozcestníku; v podkladech je jen plný seznam.
- Chybí hover stav karet a responzivní chování.


## Rozcestník Datové zdroje (`admin/navigace-adminu/rozcestnik-datove-zdroje`)

- URL: https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-datove-zdroje · důvěryhodnost: vysoká – screenshot `inzr-rozcestnik-datove-zdroje-v3.png` potvrzuje breadcrumb, tři karty, skupinový nadpis Firmy i levé menu; chování po kliknutí je doloženo jen textem.

**Shrnutí**
Rozcestník sekce **Nastavení → Datové zdroje**. Obsahuje breadcrumb `Nastavení · Datové zdroje`, kartu **Profese a kategorie**, skupinový nadpis **Firmy** (jen vizuální oddělovač, bez šipky a bez vlastní stránky) a pod ním karty **Právní formy** a **Obory činností**. Otevírá se z rozcestníku Nastavení kliknutím na kartu Datové zdroje.


**Uživatelský průběh**
1. V `Rozcestníku Nastavení` admin klikne na kartu `Datové zdroje` → otevře se Rozcestník Datové zdroje s breadcrumbem `Nastavení · Datové zdroje` a kartami číselníků (obr. 1).
2. Klik na kartu `Profese a kategorie` → otevře se číselník Profese (kategorie/profese; kapitola Profese v knize Nastavení).
3. Skupina `Firmy` je pouze oddělovač – klik na ni nic neotevírá.
4. Klik na kartu `Právní formy` → otevře se číselník Právních forem.
5. Klik na kartu `Obory činností` → otevře se číselník Oborů činností (`admin/nastaveni-O0t/obory-cinnosti`).
6. Klik na `Nastavení` v breadcrumbu → návrat do Rozcestníku Nastavení.
- Jiné větve (chyba, prázdný stav) nejsou doloženy.


**Pravidla**
- Kliknutím na kartu se otevře příslušný číselník.
- Breadcrumb `Nastavení · Datové zdroje` umožňuje návrat do rozcestníku Nastavení.
- Skupina `Firmy` slouží pouze k seskupení souvisejících číselníků (nemá šipku ani vlastní stránku).
- Aktivní položka levého menu je vždy `Nastavení` (i na této podstránce).
- Žádná validační pravidla.


**Rozpory**
- V popisu karty je `Nazev` bez diakritiky (správně `Název`) – potvrzeno screenshotem.
- Karta `Profese a kategorie` odpovídá kapitole `Profese` v knize Nastavení; sjednotit název.
- Skupina `Firmy` je v rozcestníku jen vizuální oddělovač, v knize Nastavení jde o stránku `Firmy` v kapitole Datové zdroje – nejednotné.
- Není doložen prázdný/chybový stav ani hover stav karet.
- Text kapitoly `Datové zdroje` v otevřených bodech zmiňuje stránky Profese, Seznamy, Firmy a Nabídky, zatímco rozcestník ukazuje jen Profese a kategorie / Firmy (Právní formy, Obory činností) – mapa stránek knihy vs karet rozcestníku si plně neodpovídá.
