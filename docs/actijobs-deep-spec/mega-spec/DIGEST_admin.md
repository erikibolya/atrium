# Digest admin (46 stránek)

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
5. Odblokování: admin otevře detail inzerenta (stav Zablokovaný) → tlačítko „Možnosti“ → akce „Odblokovat inzerenta“ (viz Možnosti inzerenta, obr. 4) → inzerent přestane být blokovaný (výsledný stav/通知 není na této stránce doložen).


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
- **Spárování je nevratné** – checkbox „Potvrzuji, že jsem zkontroloval všechny údaje… (AKCE JE NEVRATNÁ)“ je podmínkou; tlačítko Přiřadit je na screenshotech vizuálně aktivní i bez zaškrtnutí (checkbox nezaškrtnutý a Přidat teal), validace tedy není na screenshotu vidět – text ji nezmiňuje.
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
