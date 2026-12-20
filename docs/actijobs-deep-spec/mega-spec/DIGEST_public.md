# Digest public (52 stránek)

Strukturované výtahy z poznámek (shrnutí, průběh, pravidla, rozpory) pro rychlou syntézu. Plné poznámky jsou v `notes/pages/`.


## Registrace (`public/registrace-a-prihlaseni-0wt/registrace`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/registrace · důvěryhodnost: vysoká – text i dva screenshoty (formulář + odesláno) si odpovídají; drobné rozpory jen ve formulaci (checkbox, 6místný kód).

**Shrnutí**
Registrace uchazeče o práci na veřejném portálu ActiJobs. Uživatel zadá e-mail, heslo (dvakrát), potvrdí obchodní podmínky a odešle registraci, případně se zaregistruje přes Google/Facebook/LinkedIn. Po odeslání systém zobrazí potvrzení, že na e-mail odeslal odkaz pro potvrzení registrace.


**Uživatelský průběh**
1. Uživatel otevře stránku Registrace → systém zobrazí formulář s levým panelem výhod a pravým panelem social loginu + e-mail/heslo.
2. Uživatel vyplní `Váš e-mail`, `Heslo`, `Heslo znovu` → hodnoty se maskují.
3. Uživatel zaškrtne „Souhlasím s obchodníma podmínkama“ (výchozí stav na obrázku je zaškrtnuto).
4. Uživatel klikne „Registrovat“ → systém odešle registraci a přepne pravý panel na stav „Registrace odeslána“ s textem „Na Váš email jsme odeslali odkaz pro potvrzení registrace“ a zobrazeným e-mailem.
5. (Podle textu) Uživatel ověří e-mail odkazem (případně 6místným kódem – poznámka pro vývoj) → dostane se na stránku s potvrzením účtu a výběrem, kam chce přejít (stejně jako u dokončení firemní registrace).
6. Větve:
   - Klik na social tlačítko f/G/in → registrace přes Google / Facebook / LinkedIn (text).
   - Uživatel již účet má → klik „Přihlásit se“ → stránka Přihlášení.
   - Firma → klik „Přejděte na stránku pro firmy“ nebo „Pro firmy“ → firemní část portálu.


**Pravidla**
- Registrace uchazeče vyžaduje e-mail, heslo, heslo znovu a souhlas s obchodními podmínkami (hvězdičky u polí; text „potvrzením obchodních podmínek“).
- Po odeslání přijde e-mail s odkazem na potvrzení v kombinaci s 6místným kódem; uživatel si může vybrat, jak se verifikuje (pouze poznámka pro vývoj, na screenshotu není).
- Po ověření e-mailu následuje stránka s potvrzením účtu a výběrem dalšího cíle (stejně jako u dokončení firemní registrace).
- Social login je alternativní cesta ke klasické registraci.


**Rozpory**
- Text: checkbox „potvrzením obchodních podmínek“ vs. screenshot „Souhlasím s obchodníma podmínkama“; screenshot navíc ukazuje zaškrtnutý stav.
- 6místný kód a výběr způsobu verifikace nejsou na žádném screenshotu – pouze poznámka pro vývoj; otázka, zda je to už implementované, nebo budoucí požadavek.
- Stránka „potvrzení účtu a výběr kam přejít“ není vyfocená; odkazuje na „dokončení firemní registrace“, což je mimo tento batch.
- Placeholder e-mailu v registraci není na screenshotu vidět (na přihlášení ano).
- Nejsou vidět validační chybové stavy (prázdné pole, neshoda hesel, neplatný e-mail, nezaškrtnutý souhlas).


## Přihlášení (`public/registrace-a-prihlaseni-0wt/prihlaseni`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/prihlaseni · důvěryhodnost: vysoká – text i jediný screenshot sedí; drobné rozpory v názvu checkboxu a placeholderu pole Heslo.

**Shrnutí**
Přihlášení uchazeče e-mailem a heslem nebo přes Google/Facebook/LinkedIn. Po přihlášení se uživatel vrací na stránku, ze které přihlášení vyvolal (return link). Stránka vlevo vysvětluje výhody účtu, vpravo obsahuje přihlašovací formulář.


**Uživatelský průběh**
1. Uživatel je přesměrován na Přihlášení (např. z Home klikem na „přihlaste“) → systém zobrazí formulář a případně si pamatuje return link.
2. Uživatel zadá „Váš e-mail“ a „Heslo“.
3. Volitelně zaškrtne „Zůstat přihlášen/a“ → prodloužená session (implikováno názvem).
4. Uživatel klikne „Přihlásit“ → při úspěchu se vrací na stránku, ze které přihlášení vyvolal (return link).
5. Větve:
   - Klik social f/G/in → přihlášení přes Google/Facebook/LinkedIn.
   - Klik „Zapomenuté heslo“ → obnova hesla (cíl není na stránce specifikován).
   - Klik „Registrace“ (tlačítko nebo odkaz v patičce) → stránka Registrace.
   - „Přejděte na stránku pro firmy“ / „Pro firmy“ → firemní portál.


**Pravidla**
- Přihlášení e-mailem a heslem; alternativně social login (Google, Facebook, LinkedIn).
- Po úspěšném přihlášení návrat na původní stránku (return link).
- Konkrétní chybové hlášky (špatné heslo, neexistující e-mail, neověřený účet) nejsou na stránce ani na screenshotu – otevřená otázka.


**Rozpory**
- Text uvádí volbu „Zapamatovat si mě“, screenshot ukazuje „Zůstat přihlášen/a“ – pravděpodobně novější UI/screenshot než text.
- Placeholder pole „Heslo“ je na screenshotu chybně „napište váš email“ (stejný jako e-mail).
- Chybí screenshot stavů: chyba validace, zapomenuté heslo, social login flow, návrat po přihlášení.
- Text říká „vlevo přehled výhod účtu“ – nadpis vlevo je „Přihlášení uchazeče“.
- V patičce přihlášení chybí tlačítko „Pro firmy“, které je na screenshotu registrace – možná nekonzistence mockupů.


## Home (`public/home/home`)

- URL: https://bookstack.vpn.actijobs.com/books/home/page/home · důvěryhodnost: střední–vysoká – text je detailní a 5 screenshotů potvrzuje většinu; rozpor v popisu badge u ActiAgenta a mockupová data karet (různé firmy/typo).

**Shrnutí**
Domovská stránka veřejného portálu pro uchazeče. Skládá se z hero sekce s počtem aktuálních nabídek a vyhledáváním, bloku rychlých funkcí (ActiAgent, Uložené nabídky, Poslední hledání, Naposledy shlédnuté nabídky), sekce Doporučené nabídky (mřížka karet) a sekce Zaměstnavatelé (mřížka log s počty nabídek).


**Uživatelský průběh**
1. Uživatel otevře Home → vidí hero s počtem nabídek („Vyberte si z 62 464 aktuálních nabídek práce“).
2. Klik „Hledat práci“ → otevře se fullscreen modální okno s hledacími filtry (`public/hledani/default`).
3. Klik „Všechny nabídky >“ → přejde na výpis nabídek bez filtrů.
4. Nepřihlášený klikne „přihlaste“ u ActiAgenta / Uložených nabídek → přihlášení s return linkem zpět na danou akci.
5. Klik na nabídku (kartu) → detail nabídky; klik na hvězdičku uloží nabídku (po přihlášení).
6. Klik „Zobrazit všechny“ pod doporučenými nabídkami → výpis nabídek (implikováno).
7. Klik na zaměstnavatele → výpis nabídek daného zaměstnavatele (text).
8. Přihlášený uživatel s historií klikne na Poslední hledání → pravděpodobně zopakuje hledání (text neříká); klik na ActiAgent → správa agentů / seznam (text neříká).


**Pravidla**
- Rychlé funkce jsou plně dostupné jen po přihlášení; nepřihlášený vidí výzvu „přihlaste“.
- Badge s počtem nabídek má tři vizuální varianty: neutrální (šedý), informativní (tyrkysový), upozornění na novinky (magenta).
- Počty se počítají proti uloženým filtrům (poslednímu hledání / uloženým nabídkám), ne proti celé databázi.
- ActiAgent badge = počet nabídek (text: „počet nových nabídek od agenta“; screenshot „0 nabídek“ šedý).
- Uložené nabídky badge = počet nových nabídek od poslední návštěvy („5 nových nabídek“).
- Hvězdička uloží nabídku pouze přihlášenému.


**Rozpory**
- ActiAgent badge: text „počet nových nabídek od agenta“ vs. screenshot „0 nabídek“ (šedý neutrální badge) – není jasné, zda jde o celkový počet nabídek agenta, nebo nové nabídky.
- Text: „V hlavičce jméno uživatele místo tlačítek Přihlášení a Pro firmy“ – screenshot potvrzuje jméno + hamburger, ale neřeší, kde je přístup „Pro firmy“ pro přihlášeného.
- Mockup nekonzistence: karta „Sekretářka v ZD Pelhřimov“ má firmu „ZD Velký Rybník v.o.s“ (r různé), nečitelná loga (RWE místo Pelhřimov?), v přihlášeném screenshotu jen 3 karty místo 6; překlepy „Pělhřimov“ x „Pelhřimov“, „Okres kolín“.
- Text zmiňuje „klik na hvězdičku uloží nabídku (po přihlášení)“ – není vyfocen stav před/po přihlášení ani potvrzení uložení.
- Chybí obrazovky: detail nabídky, výpis nabídek, výpis zaměstnavatele, menu uživatele.
- Počet nabídek v hero (62 464) vs. v modalu (236 514) vs. patička stavů (56 253) – mockupová data.


## Default (`public/hledani/default`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/default · důvěryhodnost: vysoká – text i screenshot fullscreen modalu sedí; liší se jen ukázkové počty nabídek a drobné popisky.

**Shrnutí**
Fullscreen modální okno s hledacími filtry, které se otevírá z Home tlačítkem „Hledat práci“. Okno je rozdělené na sekce „Jakou hledám práci“, „Kde hledám práci“, „Mzda a úvazek“ a „Další filtry“; v patičce jsou tlačítka pro uložení hledání a pro zobrazení výsledků. Počet nabídek v primárním tlačítku se přepočítává průběžně.


**Uživatelský průběh**
1. Uživatel na Home klikne „Hledat práci“ → otevře se fullscreen modální okno „Hledání“ ve výchozím stavu (sekce, prázdné filtry).
2. Klik na sekci (např. „Jakou hledám práci“, „Kde hledám práci“, „Další filtry“) → rozbalí se její možnosti / otevře se dílčí dialog (viz Kde hledám práci, Jakou hledám práci, Další filtry).
3. Změna libovolného filtru → systém přepočítá počet nabídek v primárním tlačítku (proti serveru); dokud výpočet běží, tlačítko nesmí být aktivní.
4. Uživatel klikne „Zobrazit X nabídek“ → přejde na výpis nabídek s aplikovanými filtry.
5. Větve:
   - „X“ vpravo nahoře → zavře modální okno (zpět na Home).
   - Klik „Uložit hledání“ → při vyplněných filtrech uložení / nastavení ActiAgenta (nepřihlášený vs přihlášený větev – viz související stránky).
   - Lokalita vybraná → primární tlačítko se změní na „Zobrazit nabídky v okolí“ (viz Stavy tlačítek v patce okna).
   - Filtry odpovídající uloženému agentovi → levé tlačítko se změní na „ActiAgent“.


**Pravidla**
- Počet nabídek v primárním tlačítku se počítá průběžně proti serveru; tlačítko nesmí být aktivní, dokud probíhá načítání.
- Při nevyplněných filtrech je „Uložit hledání“ neaktivní.
- Počet nabídek odpovídá aktuální kombinaci filtrů (v default screenshotu 236 514 = všechny nabídky; na stránce stavů 56 253).
- Při zvolené lokalitě se primární tlačítko mění na „Zobrazit nabídky v okolí“.
- Shoda filtrů s uloženým ActiAgentem se vyhodnocuje na serveru (viz Vyplněné + Uložený agent).


**Rozpory**
- Ukázkové počty nabídek se liší mezi stránkami (236 514 zde, 56 253 na stránce Stavy tlačítek, 62 464 na Home) – mockupová data.
- V textu stránky je uvedeno „v patičce tlačítko Uložit hledání a primární tlačítko s počtem nabídek“, ale aktivita/disabled stav „Uložit hledání“ je detailněji na stránce Stavy tlačítek v patce okna.
- Není vyfocený stav „načítání počtu“ (disabled primární tlačítko během přepočtu) ani chybový stav serveru.
- Otázka: je sekce „Mzda a úvazek“ accordion (na screenshotu vypadá jako šedý nadpis nad obsahem)? Text mluví o sekcích, které se rozbalí klikem.
- Popisek prvního pole: na této stránce „- Vyberte profese nebo obory -“, na stránce Jakou hledám práci „Profese a obory“ – drobná nekonzistence mockupů.


## Jakou hledám práci (`public/hledani/jakou-hledam-praci`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/jakou-hledam-praci · důvěryhodnost: vysoká – 13 screenshotů pokrývá prázdný i vyplněný stav, dialog Profese a obory, hledání, nenalezeno, poslední hledání i vnoření kategorií; mockupová data vykazují drobné nekonzistence (počty, překlepy).

**Shrnutí**
Sekce filtru „Jakou hledám práci“ v hledacím modalu určuje, jakou práci uživatel hledá – profesi nebo obor (kategorii), klíčové slovo a inzerenta (firmu). Výběr probíhá v dialogu „Profese a obory“ s stromovou strukturou kategorií, vyhledáváním, počty nabídek, posledními hledáními a možností přidat nenalezený výraz jako klíčové slovo.


**Uživatelský průběh**
1. V hledacím modalu uživatel klikne na pole „Profese a obory“ → otevře se dialog „Profese a obory“ (výchozí seznam kategorií, případně nahoře Poslední hledání).
2. Uživatel píše do vyhledávání (např. „Specia“) → seznam se filtruje, shoda se zvýrazní tyrkysově, zobrazí se počty v závorkách; složky mají „>“ pro vnoření.
3. Uživatel zaškrtne checkbox u profese (nebo u „Vybrat celou kategorii“, nebo u kategorie v seznamu) → v nadpisu dialogu se objeví badge s počtem vybraných; zaškrtnutí se projeví po potvrzení „Hotovo“ jako štítky v sekci.
4. Když výrazu nic neodpovídá („Specialistik“) → stav „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ + tlačítko „Přidat jako klíčové slovo“ → klik přidá výraz jako klíčové slovo (štítek v sekci).
5. Vnoření: klik na kategorii (např. Doprava) → zobrazí se „Vybrat celou kategorii“ + podkategorie/profese, dole „Zpět“ a „Hotovo“; klik na „Zpět“ → návrat na předchozí úroveň.
6. Klik na „Hotovo“ → dialog se zavře, vybrané položky se zobrazí jako štítky s křížkem pro odebrání; pod nimi „+ další profese nebo obory“.
7. Odebrání štítku křížkem → položka zmizí z výběru.
8. Klik na „+ Klíčové slovo“ / „+ Inzerent“ („+ Firma“) → otevře se příslušný dialog (Klíčové slovo / Inzerenti).
9. Poslední hledání: klik na historii / položku → (text: zobrazuje se nad seznamem s možností položku odebrat „×“).


**Pravidla**
- Vybrat lze profesi, obor (kategorii), případně celou kategorii.
- Vybrané položky se zobrazují jako štítky s možností odebrání křížkem.
- Hledání bez výsledku nabídne přidat výraz jako klíčové slovo.
- Poslední hledání se zobrazuje nad seznamem kategorií s možností položku odebrat.
- Počty v závorkách u položek (v mockupu všude 75, reálná data se liší – 29, 65, 0, 7, 9, 5, 6, 2).
- Shoda hledaného výrazu se v názvu zvýrazní tyrkysově.


**Rozpory**
- Rozdíl mezi „výběrem profese“ (checkboxy u konkrétních profesí, obr. 7–10) a „výběrem oboru/kategorie“ (checkbox u celé kategorie v seznamu, obr. 11–13) není v textu vysvětlen; screenshoty jsou téměř identické.
- Počty: text přiznává, že mockup má všude (75); obr. 9 vs. 10 mění počet u Dispečera silniční dopravy z (0) na (5).
- Překlepy: „Dipečer lodní dopravy“ (obr. 8), „Znalost cizých jazyků“ (v textu poznámek, na obrázcích není), „Dozorčí přepravy/depa“ s popiskem „Depař“ vs. „alias Depař“.
- Text poznámky: „Inzerent vs Firma – v prázdném stavu + Inzerent, ve vyplněném + Firma; sjednotit“ a „Štítky bez popisků“ – potvrzeno obr. 1 vs. 2.
- Text poznámky o pořadí štítků: „u hodnot Burger King a Stravenky není vidět, který je inzerent a který klíčové slovo (pořadí odpovídá tlačítkům vpravo)“ – na obr. 2 jsou štítky Burger King, Stravenky a tlačítka „+ Klíčové slovo“, „+ Firma“; podle textu je Burger King inzerent/firma a Stravenky klíčové slovo, tedy pořadí štítků neodpovídá pořadí tlačítek – nejasné.
- Chybí stav, jak vypadá „Poslední hledání“ po odebrání položky, a chování při zaškrtnutí „Vybrat celou kategorii“ (rozbalení všech/částečné).
- Chybí ukázka vícenásobného výběru (badge > 1).


## Inzerenti a klíčové slovo (`public/hledani/inzerenti-a-klicove-slovo`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/inzerenti-a-klicove-slovo · důvěryhodnost: střední–vysoká – text i 4 screenshoty sedí; text sám přiznává mockupové nesrovnalosti (výsledky „Trad“ obsahují KFC, položka s počtem 0) a nekonzistenci + Inzerent vs + Firma.

**Shrnutí**
Doplňkové vstupy sekce „Jakou hledám práci“ – výběr inzerenta (firmy/značky/pobočky) přes dialog „Inzerenti“ a zadání klíčového slova přes dialog „Klíčové slovo“. Vybrané hodnoty se zobrazí jako štítky v sekci.


**Uživatelský průběh**
1. V sekci „Jakou hledám práci“ uživatel klikne na „+ Inzerent“ (v prázdném stavu) nebo „+ Firma“ (ve vyplněném stavu) → otevře se dialog „Inzerenti“ s prázdným polem.
2. Uživatel píše (např. „Trad“) → výsledky se našeptávají průběžně při psaní; zobrazí se značky, firmy a pobočky s počty a popisem (např. KFC, KFC - Florenc, KFC - Můstek).
3. Klik na výsledek → vybraný inzerent se zobrazí jako štítek v sekci (dialog se zavře – text).
4. Když výrazu nic neodpovídá („Specia“) → hláška „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ + zobrazený výraz.
5. Klik na „+ Klíčové slovo“ → dialog „Klíčové slovo“; uživatel zadá text (placeholder „např. Stravenky“) → „Přidat“ → hodnota se zobrazí jako štítek v sekci; „Zavřít“ nebo „X“ → zavření bez přidání.
6. Větev: v dialogu Inzerenti „X“ → zavření dialogu.


**Pravidla**
- Tlačítkem + Inzerent / + Firma se otevře dialog Inzerenti; vybraný inzerent se zobrazí jako štítek v sekci.
- Tlačítkem + Klíčové slovo se otevře dialog pro zadání klíčového slova; hodnota se zobrazí jako štítek v sekci.
- Hledání inzerentů našeptává výsledky průběžně při psaní a rozlišuje značky, firmy a pobočky.
- Výsledky zahrnují i položky s počtem nabídek 0 („Trade form s.r.o. (0)“ je zobrazená).
- Prázdný stav inzerentů zobrazuje instrukci „Hledejte inzerenta nebo firmu“.
- Není popsáno, jak se u klíčového slova validuje prázdný vstup ani duplicita.


**Rozpory**
- + Inzerent (prázdný stav) vs. + Firma (vyplněný stav), dialog se jmenuje „Inzerenti“ – text sám označuje jako nekonzistenci k sjednocení.
- Výsledky pro „Trad“ obsahují položky KFC, které hledanému výrazu neodpovídají (vzorová data); položka Trade form s.r.o. má počet (0), přesto se zobrazuje.
- Text poznámky zmiňuje skrytý text „Znalost cizých jazyků“ v podkladech, který se v exportu nezobrazuje – na screenshotu není.
- Není jasné, zda klik na výsledek dialog zavře okamžitě, nebo je potřeba potvrzení (text říká „vybraný inzerent se zobrazí jako štítek v sekci“).
- Chybí chování při výběru „Značka - všichni inzerenti“ vs. konkrétní firma/pobočka (filtrování nabídek podle značky/firmy/pobočky) a maximální počet výsledků.
- Chybí validace klíčového slova (prázdné, příliš dlouhé, duplicitní).


## Kde hledám práci (`public/hledani/kde-hledam-praci`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/kde-hledam-praci · důvěryhodnost: střední – text a 6 screenshotů se v několika místech rozcházejí (placeholder, příklad lokality, popis dialogu, znění varovného okna); screenshoty jsou zjevně starší mockupy.

**Shrnutí**
Sekce filtru určuje lokalitu, ve které se má práce hledat. Lokalitu lze zadat textem, vybrat ze seznamu (podle polohy, práce z domova, zahraničí, kraj/okres/obec) nebo zvolit práci z domova; přidání práce z domova má zvláštní potvrzovací dialog.


**Uživatelský průběh**
1. Uživatel klikne do pole „Kde hledám práci“ → otevře se dialog se hledáním, volbami „Podle vaší polohy / Práce z domova / Práce v zahraničí“, posledními lokalitami a seznamem krajů.
2. Uživatel zadá lokalitu textem (příklad textu: „Velký rybník“) a potvrdí → lokalita se zobrazí jako vybraná položka; hledání se počítá pro danou obec včetně okolí (na obr. 2 včetně dropdownu „+ 20 Km“).
3. Uživatel klikne na kraj (např. Středočeský) → zobrazí se okresy a obce daného kraje (obr. 5); „Zpět“ se vrací na předchozí úroveň.
4. Uživatel klikne na tlačítko zaměřovače „Podle vaší polohy“ → načte/doplní polohu (na obr. 5 je řádek „Předchozí hledání podle vaší polohy“).
5. Uživatel klikne na „Práce z domova“ (když už jsou přidané lokality / změněné filtry) → otevře se varovné okno „Práce z domova“ s upozorněním na odebrání přidaných lokalit → „Přidat“ potvrdí a nastaví práci z domova, „Zpět“ zruší.
6. Vybranou lokalitu lze odebrat košem; u lokality lze změnit okolí dropdownem „+ 20 Km“.


**Pravidla**
- Lokalita lze zadat textem nebo vybrat ze seznamu krajů a okresů (text).
- Vybraná lokalita se počítá včetně okolí (dropdown „+ 20 Km“).
- Přidání práce z domova má zásadní dopad na výsledky → potvrzuje se zvlášť varovným oknem; podle screenshotu přidání „Práce z domova“ odebere dříve přidané lokality.
- „Zpět“ v dialogu se vrací na předchozí úroveň (např. z okresů zpět na kraje / hlavní nabídku).
- Nejmenší jednotka: obec / okres / kraj; položka „Předchozí hledání podle vaší polohy“ umožňuje znovu použít polohu.


**Rozpory**
- Placeholder prázdného pole: text „placeholder pro obec nebo město“ vs. screenshot „Z domova, obce, okresy a kraje“ + chybný podtext „např. Administrativa, Kuchař, Technik ve slévárenství ...“ (copy z profesí).
- Příklad vyplněné lokality: text „Velký rybník“ vs. screenshot „České Budějovice“, „Písek“ + okolí „+ 20 Km“.
- Dialog výběru: text „Celá Česká republika, Praha a okolí, jednotlivými kraji a Zahraničí“ vs. screenshot „Podle vaší polohy, Práce z domova, Práce v zahraničí“ + kraje; chybí „Celá Česká republika“ a „Praha a okolí“.
- Text u seznamu krajů tvrdí počty nabídek, screenshot je nemá.
- Varovné okno: text cituje „Změnili jste všechny filtry a rádi byste přidali 'Práce z domova'…“ vs. screenshot „Odebrání přidaných lokalit: Pokud si přejete přidat "Práce z domova" budou odebrány před tím přidané lokality.“
- Obr. 3 má alt „nabídka lokalit“, ale ukazuje vybranou položku Práce z domova.
- Není vyfocený výběr obce/okresu po rozkliknutí kraje s reálnými daty ani „Práce v zahraničí“.
- Otázka: lze kombinovat více lokalit najednou (obr. 2 ano – České Budějovice + Písek) a různé okolí pro každou; co se stane při stejném kraji/obci.


## Další filtry (`public/hledani/dalsi-filtry`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/dalsi-filtry · důvěryhodnost: vysoká – 6 screenshotů pokrývá default, vyplněno i všechny 4 modaly s konkrétními hodnotami; drobné rozdíly v popiscích (Vhodné pro vs. Práce vhodná i pro, textové příklady).

**Shrnutí**
Sekce doplňkových filtrů, které zpřesňují výsledky hledání. V defaultu jde o řadu tlačítek „+ Vzdělání“, „+ Smluvní vztah“, „+ Vhodné pro“, „+ Typ inzerenta“; každý filtr se otevírá jako samostatný modální dialog s checkboxy a tlačítkem „Hotovo“. Ve vyplněném stavu se zobrazí vybrané hodnoty jako štítky s možností odebrání.


**Uživatelský průběh**
1. V hledacím modalu uživatel vidí sekci „Další filtry“ se 4 chips → klik na chip (např. „+ Smluvní vztah“) → otevře se stejnojmenný dialog s checkboxy.
2. Uživatel zaškrtne jednu nebo více hodnot → klik „Hotovo“ → dialog se zavře a hodnoty se zobrazí jako štítky v rozbalené sekci (skupina „Smluvní vztah“ apod.).
3. Uživatel klikne na „×“ u štítku → hodnota se odebere z filtru.
4. Opakování pro Vzdělání, Vhodné pro (dialog „Práce vhodná i pro“), Typ inzerenta.
5. Klik „X“ v dialogu → zavření bez potvrzení (implicitně).


**Pravidla**
- Každý filtr se otevírá jako samostatné okno s výběrem hodnot (multi-select checkboxy).
- Ve vyplněném stavu je u každého filtru vidět zvolená hodnota a možnost ji odebrat křížkem.
- Vybrané hodnoty se zobrazí jako štítky v rámci skupiny filtru.
- Filtr lze zrušit odebráním všech štítků (skupina se pravděpodobně vrátí do default stavu chips – není vyfoceno).


**Rozpory**
- Název filtru: chip a hodnota „Vhodné pro“ vs. titulek dialogu „Práce vhodná i pro“.
- Text u Smluvního vztahu uvádí „pracovní poměr, dohoda, OSVČ a další“ vs. screenshot labely „Pracovní smlouva“, „IČO/Živnostenský list“, „Dohoda“.
- Ve vyplněném stavu (obr. 2) nejsou vidět žádná zbývající „+“ tlačítka pro přidání dalších hodnot v rámci stejné skupiny (jen štítky s „×“); v default modalu (dec4ad) je „+ Typ inzerenta“ chip i vedle již zobrazených rozbalených skupin? (Na stránce Vyplněné + Uložený agent je „+ Typ inzerenta“ chip vidět pod Vyplněnými skupinami.) Otázka, zda lze přidávat hodnoty do již existující skupiny.
- Není vyfocen stav po odebrání posledního štítku (návrat k chips) ani kombinace více hodnot v jednom filtru (kromě Vhodné pro).
- Nejsou popsány limity počtu voleb ani chování při nezaškrtnuté žádné hodnotě + Hotovo.
- Pořadí/design: v default modalu (default stránka) jsou všechny 4 jako chips; na této stránce je default řádek bez okolního modalu (výřez).


## Stavy tlačítek v patce okna (`public/hledani/stavy-tlacitek-v-patce-okna`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/stavy-tlacitek-v-patce-okna · důvěryhodnost: vysoká – 7 výřezů patičky přesně odpovídá 7 popsaným stavům v textu; počty nabídek jsou vzorové.

**Shrnutí**
Patička hledacího modálního okna obsahuje dvě tlačítka: vlevo tlačítko pro uložení hledání (nebo „ActiAgent“, pokud filtry odpovídají existujícímu uloženému agentovi) a vpravo primární tlačítko pro zobrazení výsledků. Podoba, text a dostupnost (disabled) obou tlačítek se mění podle vyplněných filtrů a podle toho, zda je určená lokalita.


**Uživatelský průběh**
1. Otevření modalu bez filtrů → levá akce neaktivní „Uložit hledání“, pravá „Zobrazit X nabídek“ (všechny nabídky).
2. Uživatel vyplní filtr (bez lokality) → „Uložit hledání“ se aktivuje, pravá hodnota se přepočítá na počet odpovídajících nabídek (např. 321).
3. Uživatel zvolí lokalitu → primární tlačítko se změní z počtu na „Zobrazit nabídky v okolí“ (aktivní).
4. Stav, kdy je potřeba hledat podle okolí, ale lokalita není určená → „Zobrazit nabídky v okolí“ je neaktivní, „Uložit hledání“ zůstává aktivní.
5. Filtry odpovídají již uloženému ActiAgentovi (shoda potvrzená serverem) → levá část se změní na „ActiAgent“; klik otevře okno s nastavením ActiAgenta (uložení, úprava, smazání – viz Vyplněné + Uložený agent / Modální okno uloženého agenta).
6. Stejné varianty s vybranou lokalitou → „ActiAgent“ + aktivní „Zobrazit nabídky v okolí“; bez lokality → „ActiAgent“ + neaktivní „Zobrazit nabídky v okolí“.
7. Klik na primární tlačítko → přechod na výpis nabídek s filtry (viz Výpis nabídek).


**Pravidla**
- Bez vyplněných filtrů je „Uložit hledání“ neaktivní.
- Počet nabídek v primárním tlačítku odpovídá aktuálním filtrům (průběžný serverový přepočet).
- Pokud je zvolená lokalita, primární tlačítko neukazuje počet, ale text „Zobrazit nabídky v okolí“.
- „Zobrazit nabídky v okolí“ je neaktivní, když není určená lokalita (hledání podle okolí není možné).
- Shoda filtrů s uloženým ActiAgentem (serverové vyhodnocení) přepne levé tlačítko „Uložit hledání“ na „ActiAgent“; nesmí se překlopit dřív, než je shoda potvrzená (viz Vyplněné + Uložený agent).


**Rozpory**
- Počty jsou vzorové a liší se od default screenshotu (236 514) i Home (62 464).
- Není vysvětleno, jak se uživatel dostane do stavu „lokalita nevybraná, hledání podle okolí“ (pravděpodobně zvolený režim „Zobrazit nabídky v okolí“ bez lokality / po odebrání lokality) – otevřená otázka.
- Ikona tlačítka ActiAgent je na výřezech malá/nečitelná (vypadá jako obálka), na screenshotu Vyplněné + Uložený agent má tlačítko „ActiAgent“ ikonu fajfky – drobná nekonzistence mockupů.
- Otázka, zda je klik na „ActiAgent“ při shodě stejný pro přihlášeného i nepřihlášeného (u nepřihlášeného pravděpodobně login).


## Vyplněné + Uložený agent (`public/hledani/vyplnene-ulozeny-agent`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/vyplnene-ulozeny-agent · důvěryhodnost: střední – text je stručný, jediný screenshot ukazuje vyplněný modal s tlačítkem „ActiAgent“, ale obsahuje zjevnou duplicitu nadpisu „Jakou hledám praci“ a mockupová data.

**Shrnutí**
Stav hledacího modalu, kdy uživatel nakliká filtry, které odpovídají již uloženému ActiAgentovi. V patičce se místo tlačítka „Uložit hledání“ zobrazí tlačítko „ActiAgent“; po jeho kliknutí se zobrazí okno s nastavením ActiAgenta (uložení, úprava, smazání).


**Uživatelský průběh**
1. Přihlášený uživatel v hledacím modalu kombinací filtrů dosáhne stejné sady filtrů, jakou má některý jeho uložený ActiAgent.
2. Systém na serveru vyhodnotí shodu → teprve po potvrzení shody se levé tlačítko „Uložit hledání“ překlopí na „ActiAgent“ (text: nesmí se překlopit dřív, než je shoda potvrzená).
3. Uživatel klikne „ActiAgent“ → zobrazí se okno s nastavením ActiAgenta (uložení, úprava, smazání) – viz stránka Modální okno uloženého agenta.
4. Uživatel klikne „Zobrazit 236 514 nabídek“ → výpis nabídek s danými filtry.
5. Větev: uživatel filtr změní → shoda přestane platit → tlačítko se vrátí na „Uložit hledání“ (implicitně z logiky; není vyfoceno).


**Pravidla**
- Shoda filtrů s uloženým ActiAgentem se vyhodnocuje na serveru.
- Tlačítko se nesmí překlopit z „Uložit hledání“ na „ActiAgent“ dřív, než je shoda potvrzená.
- Při shodě otevře klik na „ActiAgent“ okno s nastavením agenta (uložení, úprava, smazání).
- Počet nabídek v primárním tlačítku se počítá průběžně proti filtrům.


**Rozpory**
- Screenshot obsahuje dvakrát nadpis „Jakou hledám práci“ (jednou s prázdným inputem Profese a obory, podruhé se štítky) – pravděpodobně slepený mockup / chyba designu; text to nezmiňuje.
- Text odkazuje na stránky „Modální okno uloženého agenta“ a „Stavy tlačítek v patičce okna“; samotné okno nastavení agenta na této stránce není vyfoceno.
- Není vyfocen přechod (stav před potvrzením shody – serverové ověření, loading) ani návrat k „Uložit hledání“ po změně filtru.
- Otázka, zda se „ActiAgent“ tlačítko zobrazí i nepřihlášenému (nemá uložené agenty) – text řeší jen přihlášeného.
- Počet 236 514 je vzorový.


## Uložit hledání - Přihlášený (`public/hledani/ulozit-hledani-prihlaseny`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-prihlaseny · důvěryhodnost: střední – text popisuje okno „Nastavení ActiAgenta“ s názvem a tlačítky „Uložit / Přenastavit agenta“, ale jediný screenshot ukazuje dialog „Uložit ActiAgenta“ bez viditelného editovatelného pole názvu a s tlačítky Zrušit/Uložit a dvěma volbami frekvence.

**Shrnutí**
Uložení hledání v přihlášeném stavu. Uživatel má již účet, takže se rovnou ukládá ActiAgent – bez přihlašování. Po kliknutí na „Uložit hledání“ se zobrazí dialog „Uložit ActiAgenta“ s vygenerovaným názvem (z vybraných profesí), shrnutím filtrů, volbou frekvence upozornění a tlačítky Zrušit/Uložit.


**Uživatelský průběh**
1. Přihlášený uživatel v hledacím modalu vyplní filtry a klikne „Uložit hledání“.
2. Systém otevře dialog „Uložit ActiAgenta“ s otázkou „Přejete si uložit toto hledání jako ActiAgenta ?“, vygenerovaným názvem z vybraných profesí (upravitelným podle textu) a shrnutím filtrů (lokalita, úvazek, mzda).
3. Uživatel zvolí frekvenci upozornění: „Zasílat upozornění jednou denně“ (výchozí) nebo „Nezasílat upozornění“.
4. Uživatel klikne „Uložit“ (v textu „Uložit / Přenastavit agenta“) → dialog se zavře a ActiAgent se uloží s aktuálními filtry; funguje jako hlídací pes nabídek a posílá upozornění podle nastavené frekvence.
5. Větev: klik „Zrušit“ nebo „X“ → dialog se zavře bez uložení.
6. (Text) Pokud filtry odpovídají existujícímu agentovi, tlačítko se jmenuje „Přenastavit agenta“ – přenastavení existujícího agenta.


**Pravidla**
- Agent se ukládá s aktuálními filtry hledání.
- Název agenta se generuje z vybraných profesí a lze ho upravit (text).
- Upozornění na nové nabídky se posílá na e-mail podle nastavené frekvence (v UI jen „jednou denně“ / „nezasílat“).
- Přihlášený uživatel ukládá rovnou bez přihlašování (rozdíl od nepřihlášeného).
- Pokud filtry odpovídají existujícímu agentovi, potvrzení znamená přenastavení (tlačítko „Přenastavit agenta“).
- Není popsáno maximum počtu agentů, validace prázdného názvu, ani jiné frekvence (např. denně vs. okamžitě vs. týdně).


**Rozpory**
- Název dialogu: text „Nastavení ActiAgenta“ vs. screenshot „Uložit ActiAgenta“.
- Tlačítka: text „Uložit / Přenastavit agenta“ vs. screenshot jen „Uložit“ (a „Zrušit“); stav „Přenastavit agenta“ není vyfocen.
- Editovatelnost názvu: text tvrdí „název se generuje z vybraných profesí a lze ho upravit“; na screenshotu je název jen tučný text bez viditelného inputu (možná contenteditable / klikací editace – není prokázáno).
- Frekvence upozornění: text „volba frekvence upozornění“; screenshot ukazuje jen dvě volby (jednou denně / nezasílat) – chybí další možné frekvence.
- Není vyfocen dialog pro nepřihlášeného uživatele (stránka Uložit hledání – nepřihlášený) ani potvrzení/Toast po uložení, ani chybový stav (nepřihlášený, limit agentů).


## Uložit hledání - Nepřihlášený (`public/hledani/ulozit-hledani-neprihlaseny`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-neprihlaseny · důvěryhodnost: střední — text popisuje dva kroky (přihlášení → nastavení ActiAgenta / registrace s 6místným kódem), ale jediný screenshot dokládá pouze modal „Přihlášení“; přepnutí na nastavení ActiAgenta, in-window registrace, krok „potvrďte e-mail“ ani okno uložení agenta na obrázku nejsou.

**Shrnutí**
Uložení hledání v nepřihlášeném stavu. Uživatele nesmíme vytrhnout z flow, proto přihlášení i registrace probíhají přímo v okně (modalu) nad stránkou. Po přihlášení se okno bez refreshnutí stránky přepne na nastavení ActiAgenta; po registraci se zobrazí okno s uložením agenta. Klíčové je zachovat kontext hledání – filtry ani otevřené okno se nesmí ztratit.


**Uživatelský průběh**
1. Nepřihlášený uživatel na výpisu nabídek klikne na **„Uložit hledání“** → systém otevře modální okno **„Přihlášení“** (obr. 1) → kontext hledání (filtry) zůstává na pozadí.
2. **Větev přihlášení:** uživatel vyplní „Váš e-mail“ a „Heslo“ (případně zvolí „Zůstat přihlášen/a“) a klikne „Přihlásit“, nebo klikne na Facebook / Google / LinkedIn → po úspěšném přihlášení se okno **bez refreshu stránky** přepne na **nastavení ActiAgenta**.
3. **Větev zapomenuté heslo:** klik na „Zapomenuté heslo“ → obnova hesla (detail mimo tuto stránku).
4. **Větev registrace:** klik na „Registrace“ → v okně se zobrazí registrační mód → uživatel vyplní registraci → krok **„potvrďte e-mail“** → zadá 6místný kód z e-mailu přímo v okně → po dokončení se zobrazí **okno s uložením agenta** → pokračuje uložením ActiAgenta.
5. Zavření okna křížkem × → návrat na původní výpis s neporušenými filtry (vyplývá z „kontext se nesmí ztratit“).


**Pravidla**
- Uložení hledání bez přihlášení nesmí uživatele vytrhnout z flow: přihlášení i registrace probíhají v okně (modalu).
- Po přihlášení se okno přepíná na nastavení ActiAgenta **bez refreshnutí stránky**.
- Registrace vyžaduje potvrzení e-mailu 6místným kódem.
- **Kontext hledání musí zůstat zachován** – filtry ani otevřené okno se nesmí ztratit.
- Konkrétní validační/chybové hlášky (špatný e-mail, špatné heslo, neplatný kód) nejsou v zadání ani na screenshotu.


**Rozpory**
- Placeholder u pole „Heslo *“ zní „napište váš email“ – pravděpodobně chyba návrhu; není jasné, zda je to jen v mockupu, nebo i v implementaci.
- Text říká „případnost poskytovatelé“; screenshot konkrétně ukazuje Facebook, Google, LinkedIn.
- Chybí obrazová dokumentace kroků 2 (registrace, e-mailový kód, okno uložení agenta) a přepnutí na nastavení ActiAgenta.
- Není popsáno, jaké chybové stavy vznikají při neúspěšném přihlášení/registraci a jak funguje „Zapomenuté heslo“.
- Není uvedeno, na kterém konkrétním tlačítku „Uložit hledání“ v nepřihlášeném výpisu se akce spouští (na výpisu pro přihlášené je „Uložit hledání“ pin tlačítko; pro nepřihlášené není v této sadě screenshot).


## Modální okno uloženého agenta (`public/hledani/modalni-okno-ulozeneho-agenta`)

- URL: https://bookstack.vpn.actijobs.com/books/hledani/page/modalni-okno-ulozeneho-agenta · důvěryhodnost: střední — vizuál modalu je doložen dvěma screenshoty (contact sheet i jednotlivé obrázky), ale text se rozchází s obrázkem v názvu hlavního tlačítka („Přenastavit agenta“ vs „Ponechat agenta“) a alt popisky obrázků jsou vůči sobě prohozené (stav „bez upozornění“ je popsán u obrázku s upozorněním zapnutým).

**Shrnutí**
Modální okno „Nastavení ActiAgenta“ pro uložené hledání (ActiAgent). Umožňuje zobrazit název a parametry agenta, změnit frekvenci e-mailových upozornění (jednou denně / nezasílat), agenta smazat nebo ponechat (uložit změny). Stav „Nezasílat upozornění“ agenta neodstraní – zůstává uložený, jen přestane posílat e-maily a v seznamu agentů je to vidět.


**Uživatelský průběh**
1. Přihlášený uživatel otevře nastavení uloženého ActiAgenta (z výpisu / modalu „ActiAgenti“ / seznamu ActiAgentů v účtu) → zobrazí se modal **„Nastavení ActiAgenta“** se souhrnem názvu a parametrů.
2. Uživatel zvolí radio **„Zasílat upozornění jednou denně“** nebo **„Nezasílat upozornění“** → změna se projeví až po uložení.
3. Klik **„Ponechat agenta“** → uloží zvolené nastavení (text tento krok popisuje jako „uložení“ / „Přenastavit agenta → uloží aktuální filtry do agenta“).
4. Klik **„Smazat agenta“** → odstraní agenta; akce je **nevratná** (na screenshotu není potvrzovací dialog).
5. Klik **„×“** v hlavičce → zavření modalu bez akce (předpoklad z UI, text neuvádí).


**Pravidla**
- Změna volby upozornění se projeví až po uložení (tlačítko „Ponechat agenta“).
- „Smazat agenta“ je nevratná akce.
- „Nezasílat upozornění“ agenta nemaže – zůstává uložený, jen neposílá e-maily; v seznamu agentů je to vidět.
- Text: „Přenastavit agenta → uloží aktuální filtry do agenta“ (sporné vůči screenshotu, viz Rozpory).


**Rozpory**
- **Tlačítko:** text i seznam akcí říkají „Přenastavit agenta“; na obou screenshotech je „Ponechat agenta“.
- **Význam „Přenastavit agenta → uloží aktuální filtry do agenta“:** modal na screenshotech neobsahuje žádný výběr filtrů, jen upozornění; není jasné, zda „Ponechat agenta“ znamená jen uložit volbu upozornění, nebo přepsat filtry agenta aktuálními.
- **Alt popisky obrázků prohozené:** obr. 1 (alt „Nastavení ActiAgenta“) má „Nezasílat“, obr. 2 (alt „…bez upozornění“) má „Zasílat jednou denně“.
- Chybí potvrzení před nevratným smazáním (na screenshotech žádný confirm dialog).
- Text „Změna volby upozornění → projeví se po uložení“ – není explicitně řečeno, které tlačítko je „uložení“; podle UI jde pravděpodobně o „Ponechat agenta“.


## Výpis (`public/nabidky/vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis · důvěryhodnost: vysoká — 15 screenshotů pokrývá většinu stavů (nepřihlášený/přihlášený, karty, řazení, prázdné stavy, ActiAgent ve výpisu, modaly ActiAgenti); text je stručný a u tří položek se s obrázky rozchází (viz Rozpory).

**Shrnutí**
Výpis a výsledky vyhledávání nabídek práce na veřejném webu ActiJobs. Po kliknutí na nabídku se ve fullscreen modálním okně zobrazí detail nabídky; ten musí fungovat i na samostatné stránce kvůli sdílení odkazů. Stránka řeší stav nepřihlášeného a přihlášeného uživatele, karty nabídek, řazení (relevance, mzda, vzdálenost, podle agenta), prázdné stavy, vybrané parametry hledání a napojení na ActiAgenta (ukládání hledání, notifikace, modaly ActiAgenti).


**Uživatelský průběh**
1. Uživatel přistane na výpisu → vidí breadcrumb „- Nabídky“, hlavičku hledání, počet nabídek, select řazení a karty nabídek.
2. **Nepřihlášený** klikne na hvězdičku u karty → systém vyzve k přihlášení (text). **Přihlášený** klikne na hvězdičku → uloží/odstraní nabídku (plná teal hvězda).
3. Klik na kartu nabídky → otevře se **fullscreen modální Detail nabídky**; URL lze sdílet na samostatné stránce (viz Detail – na stránce).
4. Klik **„Upravit hledání“** → editace filtrů hledání → návrat na přepočítaný výpis.
5. Klik **„Uložit hledání“** (přihlášený, neuložené hledání) → uložení hledání jako ActiAgent (modal nastavení ActiAgenta, viz „Modální okno uloženého agenta“).
6. Změna **selectu řazení** → přeřadí výpis: „Podle relevance“ / „Podle mzdy“ / „Podle vzdálenosti“ / „podle agenta“ (u uloženého agenta).
7. **Agent s novými nabídkami:** systém rozdělí karty do sekcí „Nové nabídky“ (badge počet) / „Starší nabídky“, dole „Další nabídky v okolí“ + „Načíst další nabídky v okolí“. **Agent bez nových:** sekce „Nové nabídky“ chybí.
8. **Žádné nabídky:** zobrazí se „Podle vašich filtrů jsme nenalezli žádnou nabídku“ + CTA karta „Uložit hledání jako ActiAgenta“ (klik → uložení agenta) a sekce „Nabídky v okolí“; tlačítko „Načíst další nabídky v okolí“ načte další karty.
9. **Málo nabídek:** zobrazí se 3 nabídky + divider „Další nabídky v okolí“ + karty okolí + „Načíst další nabídky v okolí“.
10. Klik na **„Actiagent“** / **„Zobrazit ActiAgenty >“** → modální okno „ActiAgenti“: bez agenta empty stav s CTA „Hledat práci“; s agenty seznam uložených hledání s badge (počty nových/nabídek) a odkazem „Přejít na stránku ActiAgenti >“.
11. Stránkování „< 1 / 892 >“ / „< 1 / 9 >“ → předchozí/další strana výpisu.
12. Zavření modalu křížkem ×.


**Pravidla**
- Klik na nabídku → fullscreen modální detail; detail musí fungovat i na samostatné stránce kvůli sdílení odkazů.
- Hvězdička: nepřihlášený → výzva k přihlášení; přihlášený → aktivní ukládání nabídek.
- Řazení „podle agenta“ se váže na uloženého agenta (stav „✉ Actiagent“ / „Toto hledání je uloženo jako agent. Je zapnuto upozornění na email.“).
- Notifikace: zvonek s počtem (10 / 24 / 64); u agenta s novými nabídkami sekce „Nové nabídky“ s badge počtem (165).
- „Nezasílat“/notifikace se projeví na tlačítku „Actiagent“ (obálka vs fajfka) a v modalu ActiAgenti (badge obálky u agenta).
- Stránkování: „1 / 892“ při 35 697 nabídkách, „1 / 9“ při 357 nabídkách.
- Vzdálenostní řazení přidává k lokalitě „(+ N km)“.
- Prázdný stav vs málo nabídek: při 0 → CTA na uložení ActiAgenta + nabídky v okolí; při 3 → běžný výpis + „Další nabídky v okolí“.


**Rozpory**
- **Obr. 1/2 vs text:** text u stavů popisuje karty, filtry, řazení a hvězdičku, ale obr. 1/2 jsou jen výřezy hlavičky hledání.
- **Obr. 4 vs text:** text „další varianta výpisu s filtry nahoře a stránkováním“ – obrázek je jen tlačítko „Uložit hledání“.
- **Obr. 9 vs text:** text „prázdný stav s vysvětlením a doporučením upravit filtry“ – screenshot nabízí „Uložit hledání jako ActiAgenta“ + „Nabídky v okolí“.
- **Obr. 11 vs text:** text „možnost jednotlivé parametry odebrat“ – na screenshotu nejsou žádné samostatné odebratelné štítky, jen textový souhrn parametrů.
- **Hvězda u nepřihlášeného (obr. 3):** 2. karta má plnou teal hvězdu, ačkoli header je nepřihlášený – nesoulad s pravidlem „hvězdička vyzývá k přihlášení“.
- **Aktuální stav agenta:** v hlavičce obr. 7/8 je „✉ Actiagent“ (notifikace zapnutá) a text „Je zapnuto upozornění na email.“; obr. 12 „✓ Actiagent“ je popsaný jako „uložený agent“ bez notifikace – text to dostatečně nerozlišuje.
- **Label řazení:** „podle agenta“ je malé „p“, ostatní „Podle …“.
- **Placeholder data:** „Velké mezíříčí“, „,řčo“, „Od 25 000,Kč“ v hlavičce parametrů – zřejmě testovací data, ne standardní formát.
- **Počty:** různé badge zvonku (10 / 24 / 64) a počty nabídek (35 697 vs 357 vs 3) napříč screenshoty – jde o různé stavy/testovací data.


## Výběr z ActiAgenta (`public/nabidky/vyber-z-actiagenta`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/vyber-z-actiagenta · důvěryhodnost: střední — stránka má jedinou větu textu a jeden screenshot; přesný ovládací prvek „Zobrazit v okně ActiAgenta“ na screenshotu není (screenshot zachycuje výsledný výpis s hlavičkou uloženého agenta).

**Shrnutí**
Stránka popisuje přechod z ActiAgenta do výpisu nabídek: „Po kliknutí na Zobrazit v okně ActiAgenta se uživatel přesměruje na výpis nabídek se zadanými filtry.“ Screenshot dokládá výsledný stav – výpis nabídek s hlavičkou uloženého hledání (název profesí + parametry), tlačítkem „✓ Actiagent“, tlačítkem „Upravit hledání“, informací „Toto hledání je uloženo jako agent.“ a odkazem „Zobrazit ActiAgenty >“.


**Uživatelský průběh**
1. Přihlášený uživatel otevře ActiAgenta (modální okno „ActiAgenti“ / stránka ActiAgenti) a klikne na **„Zobrazit“** (v okně ActiAgenta) → systém ho přesměruje na **výpis nabídek se zadanými filtry** daného agenta.
2. Výpis zobrazí hlavičku s názvem profesí a parametry agenta, tlačítko **„✓ Actiagent“**, tlačítko **„Upravit hledání“**, hlášku **„Toto hledání je uloženo jako agent.“** a odkaz **„Zobrazit ActiAgenty >“**.
3. Uživatel může: kliknout na kartu nabídky → detail nabídky (modal / samostatná stránka); přepnout řazení „Podle relevance“; stránkovat „< 1 / 892 >“; uložit hvězdičkou (aktivní teal hvězda); otevřít „Upravit hledání“; otevřít „Zobrazit ActiAgenty >“; otevřít zvonek (10 notifikací); otevřít uživatelské menu.


**Pravidla**
- Klik na „Zobrazit“ u ActiAgenta přesměruje na výpis se **zadanými filtry** agenta.
- Stránka je jen pro přihlášeného uživatele (zobrazený uživatel v hlavičce).
- Hlavička výpisu zobrazuje název agenta složený z profesí + parametry hledání.


**Rozpory**
- Text mluví o „Zobrazit v okně ActiAgenta“; na screenshotu je jen výsledný výpis s tlačítkem „✓ Actiagent“ a odkazem „Zobrazit ActiAgenty >“. Přesná podoba a umístění tlačítka „Zobrazit“ nejsou doloženy (pravděpodobně v modálu „ActiAgenti“ / na stránce ActiAgenti).
- Počet „35 697 nabídek“ je shodný s výchozím výpisem „Všechny nabídky práce“ (obr. 3 na stránce Výpis) – není jasné, zda byly filtry agenta v screenshotu skutečně aplikované, nebo jde jen o demo data.
- Řádek parametrů obsahuje zjevně testovací text („Velké mezíříčí“, „Od 25 000,Kč“, „,řčo“) – nelze z něj odvodit standardní formátování parametrů.
- Karta „Řidič nákladního vozu“ má vyplněnou teal hvězdu – odpovídá uložené nabídce přihlášeného uživatele.


## Stavy - Typ práce a kde se práce vykonává (`public/nabidky/stavy-typ-prace-a-kde-se-prace-vykonava`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/stavy-typ-prace-a-kde-se-prace-vykonava · důvěryhodnost: nízká — text a všechny tři screenshoty se věcně rozcházejí: text popisuje štítky filtrů výpisu („Typ práce: Práce na plný úvazek“, „Lokalita: Z domova“, „Výrobní dělník / Práce v květině a na zahradě“, „Hradec Králové“), ale screenshoty ukazují úplně jiné řádky a hodnoty (část detailu nabídky: „Typ a místo výkonu práce“, „Typ práce“, „Lokality výkonu práce“, „Výjezdní místo/Pobočka/Kancelář“, „Místo pracoviště“).

**Shrnutí**
Stránka měla dokumentovat stavy výpisu pro různé kombinace vyplnění polí „Typ práce“ a „Kde se práce vykonává“ – podle textu se štítky skládají z hodnot filtrů a při změně filtru se musí přepsat text nabídky. Přiložené screenshoty však nezobrazují štítky filtrů výpisu, ale karty/řádky parametrů z detailu nabídky (typ práce, lokality výkonu, adresa pracoviště, home-office/cestování).


**Uživatelský průběh**
Podle textu (poznámka pro vývoj):
1. Uživatel zvolí hodnoty filtrů „Typ práce“ a „Kde se práce vykonává“ → systém sestaví štítky/řádky z hodnot filtrů → při změně filtru se odpovídajícím způsobem přepíše text nabídky.
Podle screenshotů (řádky karty/detailu):
1. Uživatel otevře nabídku / její detail → vidí řádky podle vyplněných parametrů:
   - pouze práce z domova → „Typ a místo výkonu práce: Z domova“;
   - terénní práce → „Typ práce: Vyžaduje cestování / Práce s klienty v terénu“, „Lokality výkonu práce: Praha, Středočeský kraj“, „Výjezdní místo/Pobočka/Kancelář: Vršovická 150/56, Vršovice - Praha 10“;
   - práce na stálém pracovišti → „Typ práce: Práce na stálém pracovišti“ + odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“, „Místo pracoviště: Vršovická 150/56, Vršovice - Praha 10“.
2. Při změně filtru se odpovídající text/řádky nabídky přepíší (text).


**Pravidla**
- Text: „štítky se skládají z hodnot filtrů; při změně filtru se musí odpovídajícím způsobem přepsat i text nabídky.“
- Zobrazení řádků je podmíněné vyplněnými hodnotami (z domova → jiný řádek než terénní práce / stálé pracoviště).
- Konkrétní mapování hodnot filtrů na texty není v zadání kvůli rozporu se screenshoty jednoznačné.


**Rozpory**
- **Zásadní rozpor text vs screenshoty:** text popisuje štítky filtrů nad výpisem („Typ práce: …“, „Lokalita: …“, „Místo pracoviště: Praha“, „Vzdálenost 10/50 km“, „Vhodné pro“); screenshoty ukazují řádky detailu nabídky s jinými labely i hodnotami („Typ a místo výkonu práce“, „Lokality výkonu práce“, „Výjezdní místo/Pobočka/Kancelář“, „Práce na stálém pracovišti“, „Částečně z domova/online“, „Částečně vyžaduje cestování“).
- Nadpisy stavů („Práce v květině a na zahradě, Hradec Králové“, „Kombinace typu práce a místa pracoviště“) neodpovídají obsahu přiřazených obrázků.
- Pravděpodobně jde o starší screenshoty vs novější text (nebo naopak); nelze rozhodnout, která verze je aktuální.
- Text zmiňuje „doplňkové parametry vhodnosti“ a „Vhodné pro“ – na screenshotech není žádný takový prvek.
- Chybí vysvětlení, co přesně je „Typ práce“ vs „Typ a místo výkonu práce“ (dva podobné labely na různých obrazovkách).


## Detail - v modálním okně (`public/nabidky/detail-v-modalnim-okne`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-v-modalnim-okne · důvěryhodnost: vysoká — 4 screenshoty přesně pokrývají 4 deklarované stavy (bez loga, s logem, neexistující do 30 dnů, po 30 dnech); drobné nesrovnalosti v názvech („Významný inzerent“ vs text „významný zaměstnavatel“) a v demo datech inzerenta mezi obrázky.

**Shrnutí**
Detail nabídky se zobrazuje ve fullscreen modálním okně a prezentuje nabídku v grafické formě – stejně jako náhled v business prostředí. V patičce má uchazeč navigaci na předchozí/další nabídku a možnost reagovat („Zavolat“, „Odpovědět“) podle nastavení dané nabídky. Řeší stavy bez loga / s logem a označením / ukončenou nabídku do 30 dnů / ukončenou nabídku po 30 dnech.


**Uživatelský průběh**
1. Uživatel na výpisu klikne na kartu nabídky → otevře se **fullscreen modální okno „Detail nabídky“** (obr. 1/2 dle loga a štítků).
2. Prohlíží obsah (scroll): parametry, znalosti a zkušenosti, benefity, popis, inzerent a kontakt.
3. Klik **„Zavolat“** → zobrazí se telefonní kontakt (viz „Modální okno – Telefoní kontakt“).
4. Klik **„Odpovědět“** → reakce na nabídku (odeslání odpovědi; detail mimo tuto stránku).
5. Klik **„Předchozí“** / **„Další“** → přepnutí na předchozí/další nabídku v modalu.
6. Klik **„…“** → modal „Možnosti“ (Sdílet / Stáhnout / Nahlásit).
7. Klik **hvězda** → uložení nabídky (přihlášený) / výzva k přihlášení (nepřihlášený) – vztaženo k výpisu.
8. Klik **„Další nabídky inzerenta“** → přehled dalších nabídek daného inzerenta.
9. **Nabídka ukončena < 30 dnů:** při otevření se zobrazí banner „Tato nabídka už není aktuální“, obsah je vyšedlý, patička jen „Předchozí / Další“ (bez reakcí).
10. **Nabídka ukončena > 30 dnů:** obsah se nezobrazí, jen hlášení „Tato nabídka už není aktuální“ + název pozice + „Přejít na výpis nabídek“; patička „Zavřít“.
11. Klik **„×“** v hlavičce / „Zavřít“ → zavření modalu.


**Pravidla**
- Detail v modálním okně = grafická forma shodná s náhledem v business prostředí.
- „Zavolat“ a „Odpovědět“ se zobrazují **podle nastavení dané nabídky**.
- **30denní pravidlo po ukončení nabídky:** do 30 dnů → nabídka se zobrazí vyšedlá s bannerem „Tato nabídka už není aktuální“ a jen navigací Předchozí/Další; po 30 dnech → nabídka se nezobrazuje vůbec, jen obecné hlášení s názvem pozice a CTA „Přejít na výpis nabídek“ + „Zavřít“.
- History hlášky se liší: „Tuto nabídku jste zobrazil/a naposledy …“ vs „Na tuto nabídku jste odpověděl/a …“ (barevně odlišeno).
- Štítky „tip“ a „Horká nabídka“ se zobrazují jen u některých nabídek (obr. 2), logo vs placeholder podle vyplnění.


**Rozpory**
- **Text vs screenshot:** text říká „označení významný zaměstnavatel“, štítek na screenshotu je „Významný inzerent“ (stejně na stránce Detail na stránce).
- **Inzerent v demo datech:** obr. 1 a 3 mají „KFC / Amrest a.s.“, obr. 2 „KFC / GARANT TRADING INVESTMENTS Ltd…“ – nekonzistentní testovací data.
- **History hláška:** obr. 2 „Na tuto nabídku jste odpověděl/a 15.03.2023“ vs obr. 1/3 „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“; není vysvětleno, kdy která nastane (očividně podle historie uživatele).
- **Duplicitní benefity:** „13.plat“ a „Auto i pro soukromé účely“ jsou na screenshotu v obou sloupcích.
- **Stav do 30 dnů:** text říká „s možností zobrazit další nabídky“; na obr. 3 je jen navigace Předchozí/Další (bez tlačítka „Přejít na výpis nabídek“, to je až v obr. 4). Není jasné, zda banner v obr. 3 má odkaz na výpis (na rozdíl od Detailu na stránce, kde banner odkaz „Přejít na výpis nabídek“ obsahuje).
- Není popsáno, co dělá „Odpovědět“ (formulář? přihlášení? e-mail?).


## Detail - na stránce (`public/nabidky/detail-na-strance`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-na-strance · důvěryhodnost: vysoká — 4 screenshoty pokrývají všechny deklarované stavy na samostatné stránce; text je stručný, doplněn poznámkou o HTTP statusu a vyhledávačích; drobné nesrovnalosti v označení inzerenta.

**Shrnutí**
Stejný detail nabídky jako v modálním okně, ale na samostatné stránce (veřejná URL) – slouží pro sdílení odkazů. Stránka musí vracet správný HTTP status a nesmí unikat do vyhledávačů. Řeší 4 stavy: bez loga, s logem a označením, neexistující nabídka do 30 dnů, neexistující nabídka po 30 dnech.


**Uživatelský průběh**
1. Uživatel otevře sdílený odkaz / URL detailu nabídky → načte se **samostatná stránka** s breadcrumbem „ActiJobs - Nabídky - Detail nabídky“ a stejnou kartou jako v modálním okně.
2. **Aktivní nabídka (obr. 1/2):** uživatel vidí kompletní kartu a fixní lištu „Zavolat“ / „Odpovědět“; klik „Zavolat“ → telefonní kontakt; „Odpovědět“ → reakce; hvězda → uložení / přihlášení; klik na „AktiJobs“ / „Nabídky“ v breadcrumbu → homepage / výpis.
3. **Nabídka ukončena < 30 dnů (obr. 3):** zobrazí se červený banner „Tato nabídka už není aktuální“ s odkazem „Přejít na výpis nabídek“, obsah je vyšedlý, bez tlačítek Zavolat/Odpovědět; klik na „Přejít na výpis nabídek“ (v banneru nebo pod kartou) → výpis nabídek.
4. **Nabídka ukončena > 30 dnů (obr. 4):** karta se vůbec nezobrazí; zobrazí se jen hlášení „Tato nabídka už není aktuální“ + název pozice + tlačítko „Přejít na výpis nabídek“ → výpis.
5. V obou neexistujících stavech musí stránka vrátit správný HTTP status a nesmí být indexovatelná vyhledávači (text).


**Pravidla**
- Stejný obsah jako detail v modálním okně, ale na samostatné stránce (kvůli sdílení odkazů).
- **HTTP status:** obě stránky neexistující nabídky musí vracet správný HTTP status (konkrétní kódy neuvedeny).
- **SEO:** stránky nesmí unikat do vyhledávačů (noindex).
- **30denní pravidlo:** do 30 dnů od ukončení = banner + vyšedlý obsah + CTA „Přejít na výpis nabídek“ (bez Zavolat/Odpovědět); po 30 dnech = pouze obecné hlášení + název pozice + CTA „Přejít na výpis nabídek“.
- Stránka dostupná nepřihlášenému i přihlášenému (liší se jen header).


**Rozpory**
- **Označení:** text/alt „významný zaměstnavatel“ vs štítek na screenshotu „Významný inzerent“.
- **Obr. 2:** alt říká „logo a významný zaměstnavatel“, ale na obrázku chybí štítek „Významný inzerent“ (je jen „Přímý zaměstnavatel“ + tip/Horká nabídka); na obr. 3 je „Významný inzerent“ přítomen.
- **Hlavička:** obr. 3/4 mají přihlášeného uživatele bez zvonku (jen hamburger + jméno) – není vysvětleno, proč na rozdíl od výpisu chybí zvonek.
- **HTTP statusy:** text říká „správný HTTP status“, ale neuvádí konkrétní kódy (pravděpodobně 410/404 pro po 30 dnech, 200/410 pro do 30 dnů – nejasné).
- **Useknuté screenshoty:** obr. 1/2 nezobrazují spodní polovinu karty (Benefity, Popis, Inzerent a kontakt nejsou vidět) – potvrzeno jen z modálního okna / obr. 3.
- Na rozdíl od modalu nejsou na stránce vidět tlačítka „Předchozí/Další“, „…“, „Další nabídky inzerenta“ (jsou specifická pro modal).


## Modální okno - Telefoní kontakt (`public/nabidky/modalni-okno-telefoni-kontakt`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-telefoni-kontakt · důvěryhodnost: vysoká — jediný screenshot přesně odpovídá textu (layout, jméno, role, telefon, poznámka, tlačítko Zavřít); drobný rozdíl jen v ilustrativním příkladu poznámky (9:00 vs 9:30).

**Shrnutí**
Modální okno „Telefoní kontakt“ zobrazuje kontakt na osobu, která zajišťuje správu nabídky (přiřazená osoba k nabídce v business prostředí). Otevírá se kvůli trackování, kolik lidí si kontakt zobrazí – data mají být anonymní i v rámci requestu, dokud uživatel na tlačítko neklikne (telefon nesmí být v HTML dostupný před kliknutím; zobrazení se loguje až po otevření okna).


**Uživatelský průběh**
1. Uživatel v detailu nabídky klikne na **„Zavolat“** → systém otevře modální okno **„Telefoní kontakt“**.
2. Až při otevření okna se načtou kontaktní data a zaloguje se zobrazení kontaktu (request před kliknutím je anonymní, telefon není v HTML předem).
3. Uživatel vidí jméno a roli kontaktní osoby, telefonní číslo (klikací, teal) a poznámku k dostupnosti.
4. Klik na telefonní číslo → zahájí telefonní hovor (tel: odkaz).
5. Klik **„Zavřít“** nebo **„×“** → zavření modalu a návrat na detail nabídky.


**Pravidla**
- Zobrazení kontaktu se **loguje až po otevření okna** (trackování počtu zobrazení kontaktu).
- Data mají být **anonymní i v rámci requestu**, dokud uživatel na tlačítko neklikne.
- **Telefon nesmí být v HTML dostupný před kliknutím** (načítá se až po otevření modalu).
- Kontaktní osoba = přiřazená osoba k nabídce v business prostředí.


**Rozpory**
- Příklad poznámky v textu „Volejte ve všední dny od 9:00 do 17:00“ vs screenshot „od 9:30 do 17:00“ – jde jen o příklad, ale pro věrnou vizualizaci použít hodnotu ze screenshotu.
- Název modalu je „Telefoní kontakt“ (stejný překlep v textu i screenshotu) – ponechat přesně.
- Není popsán přesný mechanismus „anonymního requestu“ (jak se kontakt načítá – AJAX/endpoint až po otevření) – pouze poznámka pro vývoj.
- Text nezmiňuje chevron „>“ u telefonu ani tlačítko ×, na screenshotu jsou.
- Není určeno, zda se modal otevírá i z jiného místa než „Zavolat“ v detailu (např. přímo z karty).


## Modální okno - Možnosti (`public/nabidky/modalni-okno-moznosti`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-moznosti · důvěryhodnost: vysoká — text i jediný screenshot si odpovídají (tři položky + popisky); drobný rozdíl jen v psaní „WhatsApp“ vs „Whatsapp“.

**Shrnutí**
Po kliknutí na tlačítko se třemi tečkami („…“) se zobrazí modální okno „Možnosti“ s akcemi, které lze s nabídkou provést: Sdílet nabídku, Stáhnout nabídku a Nahlásit nabídku. Okno je rozcestníkem na další modaly (Sdílení, Nahlásit) a na stažení PDF.


**Uživatelský průběh**
1. Uživatel v detailu nabídky klikne na tlačítko **„…“** (tři tečky) → zobrazí se modální okno **„Možnosti“**.
2. Klik **„Sdílet nabídku“** → otevře se modal „Sdílet nabídku“ (Facebook, Instagram, WhatsApp, kopírování atp.).
3. Klik **„Stáhnout nabídku“** → systém stáhne **PDF print dané nabídky**.
4. Klik **„Nahlásit nabídku“** → otevře se modal „Nahlásit nabídku“ (krok 1 – formulář).
5. Klik **„×“** → zavření modalu a návrat na detail nabídky.


**Pravidla**
- „Stáhnout nabídku“ = stažení PDF printu dané nabídky.
- „Sdílet nabídku“ vede na samostatný modal Sdílení nabídky.
- „Nahlásit nabídku“ vede na samostatný modal Nahlásit nabídku.


**Rozpory**
- Text „WhatsApp“ vs screenshot „Whatsapp“.
- Text neupřesňuje, kde přesně tlačítko „…“ je; podle screenshotů detailu v modálním okně je vpravo dole vedle hvězdy (za tlačítkem „Další nabídky inzerenta“).
- Není uvedeno, zda je tlačítko „…“ dostupné i na samostatné stránce detailu (na dostupných screenshotech Detailu na stránce není vidět).
- Není řečeno, zda se „Stáhnout nabídku“ chová stejně pro přihlášené i nepřihlášené (PDF print nabídky).


## Modální okno - Sdílení nabídky (`public/nabidky/modalni-okno-sdileni-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-sdileni-nabidky · důvěryhodnost: vysoká — jediný screenshot odpovídá textu (6 položek + tlačítko Zpět); drobné rozdíly v psaní labelů (Instagram/Instagramu, Linkedin/LinkedInu, Whats up/WhatsAppu).

**Shrnutí**
Okno pro sdílení nabídky. Nabídku lze zkopírovat nebo sdílet na sociálních sítích. Klíčové pravidlo: sdílený odkaz musí vést na samostatnou stránku nabídky, ne do modálního okna (proto existuje Detail – na stránce).


**Uživatelský průběh**
1. Uživatel v modalu Možnosti klikne na **„Sdílet nabídku“** → otevře se modal **„Sdílet nabídku“**.
2. Klik **„Kopírovat odkaz“** → do schránky se zkopíruje URL samostatné stránky nabídky (ne odkazu do modálního okna).
3. Klik na sociální síť (Facebook / X / Instagram / LinkedIn / Whats up) → sdílení odkazu na danou síť; sdílený odkaz vede na samostatnou stránku nabídky.
4. Klik **„Zpět“** → návrat do modalu „Možnosti“.
5. Klik **„×“** → zavření modalu.


**Pravidla**
- **Sdílený odkaz musí vést na samostatnou stránku nabídky, ne do modálního okna** (poznámka pro vývoj).
- Sdílení je možné zkopírováním odkazu nebo přes sociální sítě.
- „Zpět“ se vrací na předchozí modal (Možnosti).


**Rozpory**
- Text vs screenshot labely: „Sdílet na Instagramu“ vs „Sdílet na Instagram“; „Sdílet na LinkedInu“ vs „Sdílet na Linkedin“; „Sdílet na WhatsAppu“ vs „Sdílet na Whats up“.
- Není popsáno, jak technicky probíhá sdílení na Instagram (web nemá přímé share API) – může být jen obecný odkaz; zadání neřeší.
- Není uvedeno, zda „Kopírovat odkaz“ zobrazí potvrzení (toast) – na screenshotu není.
- Text nezmiňuje tlačítko ×, na screenshotu je.


## Modální okno - Nahlásit nabídku (`public/nabidky/modalni-okno-nahlasit-nabidku`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-nahlasit-nabidku · důvěryhodnost: vysoká — 3 screenshoty přesně pokrývají 3 kroky (formulář, souhrn, odesláno) a text s nimi sedí; drobnosti: placeholder/text popisu a předvybraná volba v kroku 1, chybí chybová hláška validace.

**Shrnutí**
Nahlášení nabídky ve třech krocích: (1) formulář nahlášení s výběrem důvodu a povinným popisem, (2) souhrn s potvrzením, (3) potvrzení o úspěšném odeslání. Z nahlášení vzniká v Adminu tiket „Nahlášený inzerát“.


**Uživatelský průběh**
1. Uživatel v detailu nabídky klikne na **„…“** → modal **„Možnosti“** → klik **„Nahlásit nabídku“** → otevře se **Krok 1 – Formulář nahlášení**.
2. Uživatel vybere jeden ze čtyř důvodů (Nevhodný obsah / Nevhodná nabídka práce / Podvodné jednání / Jiný důvod nahlášení) a vyplní povinné pole **Popis**.
3. Klik **„Pokračovat“** → validace (popis je povinný; přesná chybová hláška není na screenshotu) → při vyplnění přechod na **Krok 2 – Souhrn**.
4. V Kroku 2 uživatel vidí potvrzení „Opravdu si přejete nahlásit tuto nabídku?“, zvolený důvod, zadaný popis a název nabídky.
5. Klik **„Zpět“** v Kroku 2 → návrat na Krok 1 (předpoklad zachování hodnot; text neřeší).
6. Klik **„Nahlásit“** → systém odešle nahlášení → v Adminu vzniká tiket **„Nahlášený inzerát“** → zobrazí se **Krok 3 – Odesláno**.
7. Klik **„Ok“** (nebo „×“) → zavření modalu / návrat na detail.


**Pravidla**
- Popis je **povinný** – „aby se tiket dal vyřešit bez doplňování“ (validace před Krokem 2).
- Z nahlášení vzniká v Adminu tiket typu **„Nahlášený inzerát“**.
- Tříkrokový wizard: Formulář → Souhrn (potvrzení „Opravdu si přejete nahlásit tuto nabídku?“) → Odesláno.
- Souhrn zobrazuje zvolený důvod, text popisu a název nabídky.


**Rozpory**
- Placeholder v Kroku 1 „Např. Vulgární slovo“ vs popis v souhrnu „Vulgární text“ – jen ilustrační hodnoty, ne rozpor v logice.
- Krok 1 má v screenshotu předvybraný „Nevhodný obsah“ – není jasné, zda je to výchozí volba, nebo jen stav po výběru uživatelem.
- Chybí chybová hláška/validační UI pro prázdný Popis (text jen říká, že je povinný).
- Není vysvětleno, zda „×“ v Kroku 1/2/3 zavře modal bez uložení, ani zda „Zpět“ v Kroku 2 zachová vyplněné hodnoty.
- Text neuvádí podtitul „Souhrn“ v hlavičce Kroku 2 ani fajfku v kruhu v Kroku 3 – doplněno screenshotem.
- Není popsáno, co se děje, když uživatel klikne „Nahlásit“ a odeslání selže (chybový stav).


## Detail inzerenta (`public/nabidky/detail-inzerenta`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta · důvěryhodnost: střední – text je stručný, ale 3 screenshoty pokrývají oba taby i modal Obory; text však zmiňuje prvky, které na screenshotu nejsou (tlačítko „Načíst další“, IČO v hlavičce).

**Shrnutí**
Samostatná veřejná stránka profilu inzerenta (zaměstnavatele), která ukazuje jeho nabídky práce, základní kontaktní/identifikační údaje a přehled oborů činnosti. Otevírá se z detailu nabídky tlačítkem „Další nabídky inzerenta“ a umožňuje uchazeči procházet další nabídky stejné firmy, aniž by opustil původní hledání (viz navazující stránka: otevírá se v novém tabu).


**Uživatelský průběh**
1. Uchazeč je na detailu nabídky práce → klikne na tlačítko `Další nabídky inzerenta` → otevře se stránka `Detail inzerenta` (podle navazující stránky v novém tabu, aby neztratil rozečtené hledání) → výchozí záložka `Nabídky`.
2. Na záložce `Nabídky` vidí hlavičku inzerenta a seznam jeho nabídek → může kliknout na hvězdu u nabídky (viz stav s plnou hvězdou u druhé nabídky) → označení oblíbené/uložené (chování není v textu blíže popsáno).
3. Klik na odkaz `+3 další` (počet dalších oborů) v hlavičce inzerenta → otevře se modal `Obory` se seznamem oborů činnosti → zavření křížkem (X) vpravo nahoře → zpět na detail inzerenta.
4. Klik na záložku `Kontakt` → přepne obsah karty na kontaktní/identifikační údaje (název, adresa, IČ, DIČ) → klik na `Nabídky` přepne zpět.
5. Po vyčerpání seznamu nabídek (podle textu) → tlačítko `Načíst další` načte další stránku nabídek inzerenta (na screenshotu není vidět, viz rozpory).
6. V patičce lze odejít na `Vložit nabídku`, `Podmínky užívání`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.


**Pravidla**
- Hlavička inzerenta zobrazuje počet nabídek a zkrácený výčet oborů: první obor + odkaz `+3 další` (celkový počet dalších oborů).
- Nabídky jsou vázané na inzerenta; v hlavičce se zobrazují odznaky stavů nabídky (`tip`, `Horká nabídka`, `Přidáno dnes`) a stav oblíbenosti (hvězda).
- Stránka je veřejná, bez validace vstupů.
- Odkaz „+3 další“ je jediná cesta k úplnému seznamu oborů.


**Rozpory**
- Text uvádí záložky `Nabídky` a `O inzerentovi` (a v sekci O inzerentovi mluví o „záložce Kontakt“); na obou screenech jsou záložky pojmenované `Nabídky` a `Kontakt` (pravděpodobně starší screenshot vs. novější text).
- Text tvrdí, že na stránce je tlačítko `Načíst další` pro stránkování; na žádném screenshotu není vidět (stránka je vyfocena jen po 3. kartu nabídky, pod ní už jen prázdné místo a patička).
- Text v hlavičce zmiňuje „IČO“, ale hlavička na obrázcích IČO neobsahuje – IČ/DIČ jsou až v tabu Kontakt.
- Text popisuje „seznam nabídek“, ale nepopisuje odznaky (`tip`, `Horká nabídka`, `Přidáno dnes`), hvězdu oblíbenosti ani řádek „Vyžaduje cestování“; ty jsou jen na obrázcích.
- Název firmy je nekonzistentní: obr. 1 `KFC` / `Celta corporation a.s.`, obr. 2 `Amrest a.s.` (a v hlavičce obr. 2 `Amrest a.s.`); v `detail-odpovedi` je `Amrest a.s.` s dvojím „r“.
- Není vysvětleno, co dělá hvězda (oblíbená nabídka?) a zda vyžaduje přihlášení.
- Chybí popis, jak se načte další stránka nabídek a kolik nabídek je na stránce.


## Výpis inzerentů (upgrade) (`public/nabidky/vypis-inzerentu-upgrade`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis-inzerentu-upgrade · důvěryhodnost: nízká – žádné screenshoty (0 obrázků), text je jen záměr/placeholder s `!!DOPLNIT!!`; výslovně nejde o dokumentaci současného stavu a současný výpis inzerentů v podkladech chybí.

**Shrnutí**
Stránka popisuje **plánovaný upgrade** výpisu inzerentů – nové řešení seznamu zaměstnavatelů (karty inzerentů, filtry, řazení, stránkování). Nejde o popis existující obrazovky; zadání i obrazový podklad nového výpisu chybí (`!!DOPLNIT!!`). Aktuální výpis inzerentů není v podkladech zpracovaný.


**Uživatelský průběh**
- Není k dispozici. Z textu lze odvodit jen budoucí tok `Výpis inzerentů → filtrování/řazení → stránkování → karta inzerenta → Detail inzerenta`, ale nejde o dokumentovaný průběh.


**Pravidla**
- Žádná pravidla nejsou specifikována.


**Rozpory**
- Explicitní `!!DOPLNIT!! Chybí zadání i obrazový podklad nového výpisu.`
- Není popsán současný stav výpisu inzerentů – nelze modelovat ani starou, ani novou obrazovku.
- Neznámé jsou filtry, řazení, stránkování, podoba karty inzerenta, prázdné/chybové stavy.
- Odkaz „Výpis nabídek“ v sekci Související směřuje na `/books/nabidky/page/vypis` (výpis nabídek, ne inzerentů) – může jít o nesouvisející odkaz.


## Detail inzerenta - Výpis nabídek (`public/nabidky/detail-inzerenta-vypis-nabidek`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta-vypis-nabidek · důvěryhodnost: střední – text stručně popisuje chování (nový tab, tlačítko Načíst další), ale jediný screenshot je totožný s obrázkem 1 stránky `Detail inzerenta` a tlačítko `Načíst další` na něm není.

**Shrnutí**
Stránka dokumentuje konkrétní variantu/výpis nabídek inzerenta: po kliknutí na `Další nabídky inzerenta` v detailu nabídky se v **novém tabu** otevře stránka detailu inzerenta s výpisem nabídek tohoto inzerenta. Obsahuje hlavičku inzerenta, záložky `Nabídky` a `O inzerentovi`, seznam nabídek s náhledem a tlačítko `Načíst další` pro stránkování.


**Uživatelský průběh**
1. Uchazeč je na detailu nabídky → klikne na tlačítko `Další nabídky inzerenta` → systém otevře **nový tab** s detailem inzerentacy a výpisem jeho nabídek (původní rozečtené hledání zůstane zachováno v původním tabu).
2. V novém tabu vidí hlavičku inzerenta a seznam nabídek → může přepnout na záložku `O inzerentovi`/`Kontakt` (v textu stránky „O inzerentovi“, ve screenshotu a v `detail-inzerenta` je label `Kontakt`).
3. Po zobrazení první stránky nabídek → klik na `Načíst další` → načte se další část seznamu (stránkování; screenshot tlačítko nezobrazuje).
4. Zavřením nového tabu se uživatel vrací k původnímu hledání.


**Pravidla**
- Stránka se otevírá v **novém tabu** (poznámka pro vývoj: aby uživatel neztratil rozečtené hledání).
- Stránkování po dávkách přes `Načíst další`.
- Žádná validace vstupů.


**Rozpory**
- Text: záložky `Nabídky` a `O inzerentovi`; screenshot (`detail-inzerenta` i tento): `Nabídky` a `Kontakt`. Pravděpodobně starší screenshot vs novější text.
- Text: tlačítko `Načíst další`; na screenshotu chybí (stejný problém jako u `detail-inzerenta`).
- Není znázorněno otevření v novém tabu ani zachování rozečteného hledání.
- Screenshot je zkopírovaný z jiné stránky, takže samotná tato stránka nemá vlastní obrazový důkaz.


## Detail odpovědi (`public/odpoved/detail-odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/odpoved/page/detail-odpovedi · důvěryhodnost: střední – 3 screenshoty jsou detailní a čitelné, ale text je velmi stručný a v několika bodech se rozchází se screenshoty (stav „první odpověď“ vs. banner „již odpověděl/a“, vyplněné údaje už u nepřihlášeného).

**Shrnutí**
Fullscreen modální okno `Odpověď` pro reakci na nabídku práce. Otevírá se z detailu nabídky tlačítkem `Odpovědět`. Obsahuje rekapitulaci nabídky (název pozice, inzerent, kontaktní osoba), modul kontaktních údajů, modul příloh a zprávy, text zprávy, souhlasy s podmínkami používání a tlačítko `Odpovědět`.


**Uživatelský průběh**
1. Na detailu nabídky klikne uchazeč na `Odpovědět` → otevře se fullscreen modální okno `Odpověď` → načte se rekapitulace nabídky (pozice, inzerent, kontaktní osoba).
2. **Nepřihlášený + první odpověď:** v `Kontaktní údaje` vidí prázdná pole `Jméno *`, `Příjmení *`, `Email *`, `Telefon` → může vyplnit ručně, nebo kliknout na `Přihlásit se nebo Registrovat` (modal Přihlášení/Registrace – viz navazující stránky) → po registraci se vrací zpět do odpovědi.
3. **Přihlášený:** systém předvyplní kontaktní údaje z profilu → uživatel může kliknout na `Upravit` → otevře se modal `Upravit kontaktní údaje` → uložením se změní údaje v odpovědi i v profilu uchazeče (dle `modul-kontaktni-udaje`).
4. **Přílohy:** uživatel klikne na `+ Přidat životopis` / `+ Přidat přílohu` → vybere soubor z počítače (PDF/JPG, max 2 MB dle hintu; skutečná karta ukazuje PDF - 1,5 MB) → soubor se zobrazí jako karta s názvem, typem, velikostí a X pro odebrání; lze zaškrtnout `Uložit dokument na později` (uloží se do profilu) → nebo klikne na `Výběr z uložených` → otevře se modal `Uložené dokumenty` → vybere dříve uložený soubor.
5. Vyplnění/ kontrola `Zpráva` (textarea).
6. Přečtení `Souhlasy` (odkaz `podmínkami používání` + GDPR text správce a zpracovatele).
7. Klik na `Odpovědět` → otevře se potvrzovací dialog `Odeslání odpovědi` (viz `proces-odeslani-odpovedi`) → potvrzení `Odeslat` → průběh odesílání → úspěch / chyba → `Zpět na výpis nabídek`.
8. Zavření celého modalu křížkem X vpravo nahoře → návrat na detail nabídky (bez odeslání).


**Pravidla**
- `Jméno *`, `Příjmení *`, `Email *` jsou povinné (hvězdička); `Telefon` bez hvězdičky.
- Přílohy: text hintu `Přidávejte soubory do 2 MB - PDF,JPG,D`; karta souboru ukazuje formát a velikost (`PDF - 1,5 MB`).
- Dokumenty se ukládají k profilu uchazeče (`Uložit dokument na později`), ne k jednotlivé odpovědi (dle `modul-a-modalni-okna-prilohy-a-zpravy`).
- Změna kontaktních údajů v odpovědi se propisuje do profilu uchazeče (poznámka pro vývoj v `modul-kontaktni-udaje`).
- Přihlášenému se údaje předvyplní z profilu.
- Odesláním odpovědi uživatel souhlasí s podmínkami používání; správce osobních údajů je inzerující firma, zpracovatelem ActiUnit s.r.o.
- Po odeslání se odpověď nedá částečně uložit (viz `proces-odeslani-odpovedi` – v rozporu se screenshotem chyby).


**Rozpory**
- Text u obr. 1 říká „odpovídá poprvé“, ale všechny 3 screenshoty mají nahoře banner `Na tuto nabídku jste odpověděl/a 15.03.2023` – buď jde o mockupový artefakt, nebo se banner zobrazuje i u první odpovědi (pak by text byl chybný).
- Text u obr. 2 zmiňuje „průběh odeslání“, ale obrázek zobrazuje jen vybrané soubory bez průběhu.
- Nepřihlášený uživatel s vyplněnými údaji (obr. 2) má read-only údaje + `Upravit`, ale zároveň výzvu `Přihlásit se nebo Registrovat`; není vysvětleno, odkud se údaje vzaly (uložené z předchozí odpovědi bez účtu?).
- Text zmiňuje modul „kontaktních údajů“ s odkazem na přihlášení, ale neřeší, zda lze odeslat odpověď nepřihlášený (na obr. 1 tlačítko `Odpovědět` je aktivní).
- Formát příloh v hintu `PDF,JPG,D` je nejasný (pravděpodobně PDF, JPG, DOC/DOCX?), velikost `do 2 MB` vs. reálné soubory 1,5 MB (konzistentní).
- V hlavičce stránky je X jen vizuální; text neřeší, zda se při zavření s rozepsanou odpovědí zobrazí potvrzení.


## Proces odeslání odpovědi (`public/odpoved/proces-odeslani-odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/odpoved/page/proces-odeslani-odpovedi · důvěryhodnost: střední – 5 přehledných screenshotů pokrývá celý tok, ale text se v několika detailech rozchází s obrázky (chybějící tlačítko Zrušit odeslání v kroku 1, text hlášení v kroku 2, protiřečící si chybový stav, jiný label tlačítka a jiný název souboru v kroku 3).

**Shrnutí**
Průběh odesílání odpovědi na nabídku po kliknutí na `Odeslat` – potvrzovací dialog se shrnutím nabídky a příloh, průběh nahrávání souborů s možností zrušení, chybový stav s možností obnovení a stav úspěšného odeslání s tlačítkem zpět na výpis nabídek.


**Uživatelský průběh**
1. Uživatel v modulu `Odpověď` klikne na `Odpovědět` → systém otevře dialog `Odeslání odpovědi` s otázkou `Opravdu si přejete odeslat odpověď na tuto nabídku ?`, shrnutím nabídky a seznamem příloh a zprávy → potvrdí tlačítkem `Odeslat` (nebo zavře X).
2. Systém přejde do průběhu odesílání: zobrazí spinner, u hotových položek fajfky, u uploadovaných souborů procenta (`85%`, `62%`) a tlačítko `Zrušit odesílání`.
3. **Větev úspěch:** všechny položky ✓ → stav `Odesláno` (`Odpověď na tuto nabídku byla odeslána`) → tlačítko `Zpět na výpis nabídek` → uživatel odejde na výpis nabídek.
4. **Větev chyba:** nahrání souboru selže → zobrazí se červené hlášení `Odesílání souboru selhalo` + `V tuto chvíli firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory. Prosím obnovte nahrání souboru` → uživatel klikne na `Obnovit` (opakuje nahrání zbývajících souborů) nebo `Zrušit odesílání`.
5. **Větev zrušení:** uživatel klikne na `Zrušit odesílání` → potvrzovací dialog `Zrušit odeslání` s otázkou `Opravdu si přejete zrušit odeslání odpovědi ?` → `Zavřít` = zpět do průběhu/okna, `Zrušit` = zruší odeslání (dle textu se neuloží nic).
6. Zavření X v kterémkoli okamžiku (v kroku 1, chybovém stavu, hotovém stavu) – chování není v textu popsáno.


**Pravidla**
- Odesílá se najednou zpráva/odkazy i soubory; stavové značky ✓ znamenají dokončenou položku, procenta průběh uploadu.
- Zrušení vyžaduje potvrzení (`Opravdu si přejete zrušit odeslání odpovědi ?`).
- **Text**: „odpověď se nesmí uložit částečně – buď projde celá, nebo se nic neuloží“ (poznámka pro vývoj).
- **Text**: chybové hlášení „Odeslání souborů selhalo… Odpověď nebyla odeslána. Zkuste to prosím později.“ s možností odeslání zopakovat.
- **Screenshot chybového stavu** naopak tvrdí, že firma odpověď již dostala a jen se nedonahrály všechny soubory → uživatel může kliknout na `Obnovit` (donahrání souborů) – rozpor s „odpověď nebyla odeslána“ i s atomicitou.


**Rozpory**
- Krok 1: text `Zrušit odeslání / Odeslat` vs. screenshot pouze `Odeslat`.
- Krok 2: text zmiňuje hlášení „Odpověď se odesílá, nezavírejte prosím toto okno“ – na screenshotu není.
- Chybový stav je zásadně nekonzistentní: text říká „Odpověď nebyla odeslána, zkuste později“ + atomický vývojový požadavek „buď projde celá, nebo se nic neuloží“, screenshot říká „firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory“ + tlačítko `Obnovit`. Která varianta je platné zadání, není jasné.
- Krok 3: text `Zajít do výpisu nabídek` vs. screenshot `Zpět na výpis nabídek`; název souboru `Můj životopis.pdf` vs. `Moje portfolio.pdf`.
- Není popsáno, co se stane po `Zrušit` (návrat do modulu Odpověď s zachovanými daty? smazání?) ani chování X v průběhu odesílání.
- Není popsáno, jaké jsou ostatní chybové stavy (např. selhání celé odpovědi vs. jen souborů) a kolik pokusů `Obnovit` je možných.


## Modul - Kontaktní údaje (`public/odpoved/modul-kontaktni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje · důvěryhodnost: střední – 4 screenshoty pokrývají deklarované stavy, ale stav „Neúplné údaje“ na screenshotu ukazuje něco jiného než text (chybová validace e-mailu místo chybějících polí) a „Read-only stav“ je vizuálně téměř shodný s „Vyplněné údaje“ (obojí má tlačítko `Upravit`).

**Shrnutí**
Modul kontaktních údajů uvnitř odpovědi na nabídku. Údaje se ukládají k profilu uchazeče a při dalších odpovědích se předvyplňují. Modul má stavy prázdný, vyplněný, neúplný (blokuje odeslání) a read-only (zamčený, např. u již odeslané odpovědi).


**Uživatelský průběh**
1. Uživatel otevře odpověď na nabídku → v modulu `Kontaktní údaje` vidí podle stavu buď prázdný formulář, vyplněné read-only údaje, nebo neúplné údaje.
2. **Prázdný stav:** vyplní `Jméno *`, `Příjmení *`, `Email *`, volitelně `Telefon` (s předvolbou) → nebo klikne na `Přihlásit se nebo Registrovat` → přihlášení/registrace → návrat do odpovědi.
3. **Vyplněné údaje:** klik na `Upravit` → otevře se modal `Upravit kontaktní údaje` (viz navazující stránka) → uloží změny → údaje se aktualizují v odpovědi i v profilu uchazeče.
4. **Neúplné údaje:** systém upozorní, že údaje nejsou vyplněné / e-mail je již registrovaný → nedovolí odeslat odpověď, dokud uživatel údaje nedoplní (resp. vyřeší kolizi e-mailu přihlášením nebo jiným e-mailem).
5. **Read-only stav (již odeslaná odpověď):** údaje jsou zamčené, nelze je měnit.
6. Při další odpovědi se údaje z profilu předvyplní (nemusí se vyplňovat znovu).


**Pravidla**
- Povinná pole označena `*`: Jméno, Příjmení, Email. Telefon nepovinný.
- Neúplné údaje blokují odeslání odpovědi (text).
- E-mail nesmí patřit jinému registrovanému účtu → chyba `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`
- Změna údajů v odpovědi se ukládá do profilu uchazeče a předvyplní se při dalších odpovědích.
- Read-only stav u již odeslané odpovědi (údaje nelze měnit).
- Formát telefonu se zobrazuje s mezinárodní předvolbou `+420`.


**Rozpory**
- „Neúplné údaje“: text = chybějící údaje blokují odeslání; screenshot = vyplněná pole a chyba „e-mail je již registrovaný“ (ve skutečnosti jde o kolizi e-mailu, nikoli neúplné údaje). Chybí screenshot skutečně chybějících povinných polí.
- „Read-only stav“: text = zamčené údaje; screenshot = stále tlačítko `Upravit`, rozdíl jen v chybějícím odkazu `Přihlásit se nebo Registrovat`. Není jasné, čím se read-only stav vizuálně pozná (disabled pole? skryté Upravit?).
- Obr. 2 a 4 jsou téměř identické; není popsán rozdíl mezi „vyplněné“ a „read-only“ kromě přítomnosti přihlašovacího odkazu.
- Není vysvětleno, proč jsou u obr. 2 a 4 různé hodnoty příjmení (Omajda vs. mockup dříve Pracant v modalu) – mockup data.
- Text zmiňuje „například u odpovědi již odeslané“ pro read-only, ale chování po odeslání není na screenshotu zdokumentováno.


## Modální okna - Upravit kontaktní údaje (`public/odpoved/modalni-okna-upravit-kontaktni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/odpoved/page/modalni-okna-upravit-kontaktni-udaje · důvěryhodnost: střední – 5 screenshotů (modal úpravy ve třech variacích + Přihlášení + Registrace) je čitelných, ale text u „Stejné okno v jiném stavu“ popisuje jen předvyplněné údaje, zatímco screenshot ukazuje odlišný stav (e-mail neoznačený jako povinný, zašedlé pole).

**Shrnutí**
Sada modálních oken obsluhujících kontaktní údaje v odpovědi: `Upravit kontaktní údaje` (otevírá se z modulu kontaktních údajů tlačítkem `Upravit`), jeho chybová varianta při kolizi e-mailu, plus modaly `Přihlášení` a `Registrace` (sociální přihlášení, e-mail/heslo, obchodní podmínky).


**Uživatelský průběh**
1. V modulu `Kontaktní údaje` uživatel klikne na `Upravit` → otevře se modal `Upravit kontaktní údaje` s předvyplněnými údaji → upraví pole → `Uložit` → změna se propíše do profilu uchazeče i odpovědi → modal se zavře; `Zavřít`/X modal zavře bez uložení.
2. Uživatel zadá e-mail, který patří jinému účtu → klik `Uložit` → systém zobrazí pod polem Email červené upozornění `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.` → uživatel klikne na odkaz `Přihlaste se` (otevře Přihlášení) nebo zadá jiný e-mail → znovu `Uložit`.
3. Ve variantě s nezměnitelným e-mailem (obr. 3) je pole Email bez hvězdičky a zašedlé → lze měnit jen Jméno, Příjmení, Telefon → `Uložit`.
4. Z modulu Kontaktní údaje klik na `Přihlásit se nebo Registrovat` (nebo z okna s chybou e-mailu na `Přihlaste se`) → otevře se modal `Přihlášení`, resp. `Registrace`.
5. **Přihlášení:** volba sociálního poskytovatele (`f`/`G`/`in`) nebo e-mail + heslo + `Zůstat přihlášen/a` → `Přihlásit` → přihlášení a návrat do odpovědi. Odkaz `Zapomenuté heslo` → obnova hesla (detail není na stránce). Odkaz `Registrace` → přepne na modal Registrace.
6. **Registrace:** volba sociálního poskytovatele nebo vyplnění `Váš e-mail *`, `Heslo *`, `Heslo znova *`, zaškrtnutí `Souhlasím s obchodníma podmínkama` → `Registrovat` → registrace a návrat zpět do odpovědi (dle poznámky pro vývoj v navazující stránce). Odkaz `Přihlásit se` → přepne na modal Přihlášení.


**Pravidla**
- E-mail musí být unikátní mezi účty: jinak chyba `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`
- Povinná pole označena `*`: Jméno, Příjmení, Email (když je editovatelný). Telefon bez hvězdičky.
- Registrace vyžaduje potvrzení hesla (`Heslo znova *`) a souhlas s obchodními podmínkami (checkbox).
- Po registraci se uživatel vrací do rozečtené odpovědi (aby o ni nepřišel).
- Změna kontaktních údajů se propisuje do profilu uchazeče.
- Odkaz `Zapomenuté heslo` existuje, ale jeho cíl není na stránce popsán.


**Rozpory**
- Varianta (obr. 3) vs. text: text popisuje jen „stejné okno s předvyplněnými údaji“, ale screenshot zobrazuje e-mail needitovatelný (bez hvězdičky, zašedlý) – není vysvětleno, kdy tento stav nastane (přihlášený uživatel?).
- Placeholder u pole `Heslo *` v modalu Přihlášení je `napište váš email` – zjevná chyba návrhu/textu.
- Chybí popis validace hesel (minimální délka, shoda `Heslo` a `Heslo znova`), chování `Zapomenuté heslo` a chování sociálního přihlášení (jaký provider, co se stane s rozečtenou odpovědí).
- Text neuvádí checkbox `Souhlasím s obchodníma podmínkama` u modalu na této stránce (je na navazující stránce), screenshot ho má zaškrtnutý defaultně.
- Není popsán úspěch/chyba přihlášení (chybné heslo apod.).
- Text ani screenshot neřeší, zda se modal Upravit kontaktní údaje otevírá i pro nepřihlášeného (na obr. 2 je odkaz Přihlaste se, na obr. 3 ne).


## Modul kontaktní údaje - Přihlášení a Registrace (`public/odpoved/modul-kontaktni-udaje-prihlaseni-a-registrace`)

- URL: https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje-prihlaseni-a-registrace · důvěryhodnost: vysoká pro podobu modalů (2 čitelné screenshoty shodné s modalem `Upravit kontaktní údaje`), střední pro návratový tok (text zmiňuje návrat do odpovědi, screenshot to neukazuje).

**Shrnutí**
Stavy modulu kontaktních údajů v odpovědi na nabídku, kdy je potřeba se přihlásit nebo zaregistrovat. Dokumentuje modaly `Přihlášení` (e-mail + heslo, `Zapamatovat si mě`, sociální poskytovatelé, odkaz na registraci) a `Registrace` (e-mail, heslo, potvrzení hesla, potvrzení obchodních podmínek, odkaz na přihlášení). Po registraci se uživatel vrací zpět do odpovědi, aby o ni nepřišel.


**Uživatelský průběh**
1. V modulu `Kontaktní údaje` v odpovědi (nepřihlášený) klikne uživatel na `Přihlásit se` → otevře se modal `Přihlášení`.
2. **Přihlášení e-mailem:** vyplní `Váš e-mail *` a `Heslo *` → případně nechá zaškrtnuté `Zůstat přihlášen/a` → klik `Přihlásit` → přihlášení → návrat do odpovědi s předvyplněnými údaji z profilu (viz `modul-kontaktni-udaje`).
3. **Přihlášení přes poskytovatele:** klik na `f`, `G` nebo `in` → přihlášení přes externího poskytovatele → návrat do odpovědi.
4. **Zapomenuté heslo:** klik na `Zapomenuté heslo` → obnova hesla (cíl není na stránce popsán).
5. **Přechod na registraci:** v modalu Přihlášení klik na `Registrace` → otevře se modal `Registrace` (e-mail může být předvyplněný).
6. **Registrace:** vyplní `Váš e-mail *`, `Heslo *`, `Heslo znova *`, potvrdí `Souhlasím s obchodníma podmínkama` → klik `Registrovat` → účet vytvořen, uživatel přihlášen → vrací se zpět do odpovědi, aby o ni nepřišel.
7. **Přechod zpět na přihlášení:** v modalu Registrace klik na `Přihlásit se` → modal `Přihlášení`.
8. Zavření modalu křížkem X → zpět do modulu Kontaktní údaje (pravděpodobně bez přihlášení).


**Pravidla**
- Povinná pole označená `*`: e-mail, heslo (a `Heslo znova` u registrace).
- Registrace vyžaduje potvrzení hesla a souhlas s obchodními podmínkami.
- Po registraci se uživatel vrací zpět do odpovědi (aby o ni nepřišel) – explicitní poznámka pro vývoj.
- `Zůstat přihlášen/a` je ve výchozím stavu zaškrtnuté (trvalé přihlášení).
- Validace shody hesel, síly hesla ani chybové zprávy nejsou na stránce uvedeny.


**Rozpory**
- Text: „volba Zapamatovat si mě“ vs. screenshot: `Zůstat přihlášen/a`.
- Placeholder pole `Heslo *` je `napište váš email` – zjevná chyba v návrhu.
- Není popsána obnova hesla (`Zapomenuté heslo`), validace hesel, chybové stavy přihlášení/registrace ani chování po kliknutí na X.
- Text zmiňuje návrat po registraci do odpovědi, ale screenshot žádný návratový stav neukazuje.
- Screenshoty jsou duplicitní s jinou stránkou (`modalni-okna-upravit-kontaktni-udaje`).


## Modul a modální okna - Přílohy a zprávy (`public/odpoved/modul-a-modalni-okna-prilohy-a-zpravy`)

- URL: https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-a-modalni-okna-prilohy-a-zpravy · důvěryhodnost: vysoká – 3 přehledné screenshoty (seznam uložených dokumentů, potvrzení smazání, potvrzení smazání) přesně odpovídají textu; text je stručný k detailům modulu příloh.

**Shrnutí**
Správa příloh odpovědi – uživatel může přiložit soubory z počítače nebo vybrat z dříve uložených dokumentů. Uložené dokumenty se vážou k profilu uchazeče (ne k jednotlivé odpovědi) a lze je stahovat, označovat (vybírat) a mazat s potvrzovacím dialogem.


**Uživatelský průběh**
1. V modulu příloh odpovědi uživatel klikne na `Výběr z uložených` → otevře se modal `Uložené dokumenty` se seznamem dříve uložených souborů (název, typ, velikost, ikony stáhnout / označit / smazat).
2. U dokumentu lze kliknout na ikonu stažení → soubor se stáhne (ikona šipky dolů).
3. U dokumentu klikne na ikonu koše → otevře se potvrzovací dialog `Smazání dokumentu` s otázkou `Opravdu si přejete smazat tento dokument?` a názvem souboru:
   - `Zrušit` (nebo X) → zavření dialogu, dokument zůstává.
   - `Smazat` → dokument se smaže → zobrazí se potvrzovací dialog `Tento dokument byl smazán` s názvem souboru → `Ok` → zavření a návrat do seznamu (dokument už v seznamu není).
4. Uživatel může dokument označit (ikona pro označení/vybrání – dle textu) a použít jako přílohu odpovědi.
5. Zavření modalu `Uložené dokumenty` křížkem X → zpět do odpovědi.


**Pravidla**
- Uložené dokumenty se vážou k **profilu uchazeče**, ne k jednotlivé odpovědi (poznámka pro vývoj).
- Smazání vyžaduje potvrzení (`Opravdu si přejete smazat tento dokument?`) a je nevratné (poté `Tento dokument byl smazán`).
- Dokument zobrazuje typ a velikost; přílohy mají limit 2 MB (viz `detail-odpovedi` – hint `Přidávejte soubory do 2 MB - PDF,JPG,D`), reálné dokumenty jsou 1,5 MB a 1,8 MB.


**Rozpory**
- Text u seznamu zmiňuje „ikonami pro stažení, označení a smazání“; screenshot ukazuje jen dvě tlačítka (stáhnout, koš) – ikona „označení“ není zřetelná, není popsáno, jak se dokument vybere/označí pro použití v odpovědi.
- Není popsáno, co se stane s dokumentem po smazání, pokud je právě použitý jako příloha rozečtené odpovědi.
- Chybí screenshot samotného modulu `Přílohy a zpráva` s uploadem (je na `detail-odpovedi`).
- Dialog pro smazání i potvrzení mají stejný titulek `Smazání dokumentu`.
- Text neřeší oprávnění (zda lze mazat jen vlastní dokumenty) ani limit počtu/velikosti uložených dokumentů.


## Výpis (`public/muj-ucet-oX5/vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/vypis · důvěryhodnost: nízká až střední – text popisuje seznam agentů, ale žádný ze screenshotů seznam neukazuje: obr. 2 a 3 jsou ve skutečnosti modal `Nový ActiAgent` (text je popisuje jako „Seznam agentů“ a „varianta seznamu s akcemi“), obr. 5 je modal `Úprava ActiAgenta` (text říká „samostatná stránka“). Prázdný stav (obr. 1) a Nastavení ActiAgenta (obr. 4) sedí.

**Shrnutí**
Seznam ActiAgentů (uložených hledání) v sekci Můj účet. Agent hlídá nové nabídky a posílá upozornění na e-mail. Stránka má prázdný stav s výzvou k vytvoření agenta, seznam agentů s parametry hledání a akcemi (nastavení, úprava), okno `Nastavení ActiAgenta` s frekvencí upozornění / úpravou filtrů / smazáním a obrazovku `Úprava ActiAgenta`.


**Uživatelský průběh**
1. Přihlášený uživatel otevře `Můj účet → ActiAgenti` (breadcrumb `ActiJobs - Můj účet - ActiAgenti`) → pokud nemá agenty, vidí prázdný stav `Nemáte žádné ActiAgenty` s tlačítkem `+ Přidat agenta`; pokud agenty má, vidí jejich seznam (dle textu, bez screenshotu).
2. Klik na `+ Přidat agenta` (v prázdném stavu / v seznamu) → otevře se full modal `Nový ActiAgent` → vyplní profese/obory (případně klíčová slova, inzerenta), lokalitu (nebo geolokaci), minimální mzdu a měnu/období, pracovní úvazek, další filtry (vzdělání, smluvní vztah, vhodné pro, typ inzerenta), zvolí upozornění (`Zasílat upozornění jednou denně` / `Nezasílat upozornění`) → `Uložit ActiAgenta` → agent se uloží do seznamu.
3. Agent lze alternativně vytvořit z hledacího modálu na stránce Nabídky tlačítkem `Uložit hledání` (poznámka pro vývoj: výsledek je stejný; viz `Uložit hledání – přihlášený`).
4. V seznamu agentů klik na ozubené kolečko u agenta → otevře se modal `Nastavení ActiAgenta`:
   - změna frekvence upozornění (radio `Zasílat upozornění jednou denně` / `Nezasílat upozornění`),
   - klik `Upravit filtry` → otevře se `Úprava ActiAgenta` (úprava parametrů hledání) → `Uložit ActiAgenta`,
   - klik `Ponechat agenta` → potvrzení/zavření modalu (ponechá agenta),
   - klik `Smazat agenta` → smazání agenta (potvrzení není na screenshotu popsáno),
   - klik X → zavření modalu.
5. Klik na úpravu agenta (ikona tužky v seznamu dle textu) → `Úprava ActiAgenta` s předvyplněnými filtry → úpravy → `Uložit ActiAgenta`.
6. Zavření X v modalu `Nový ActiAgent` / `Úprava ActiAgenta` → návrat na seznam bez uložení.


**Pravidla**
- Agent = uložené hledání; hlídá nové nabídky a posílá upozornění na e-mail.
- Frekvence upozornění: `Zasílat upozornění jednou denně` (výchozí zaškrtnuto) nebo `Nezasílat upozornění`.
- Agenta lze vytvořit dvěma cestami se stejným výsledkem: z `Můj účet → ActiAgenti` (`+ Přidat agenta`) nebo z hledacího modálu na stránce Nabídky (`Uložit hledání`).
- Minimální mzda má předvolené `Nezáleží` (žádný filtr), měna `CZK`, období `Měsíc`.
- Mazání (`Smazat agenta`) je dostupné z modalu Nastavení ActiAgenta; text nezmiňuje potvrzovací dialog.
- V úpravě agenta se label `+ Inzerent` mění na `+ Firma` (nekonzistence).
- Validace vstupů není v textu popsána.


**Rozpory**
- Chybí screenshot skutečného **seznamu agentů** (karty s názvem, parametry, ikonami nastavení/úpravy) – text ho popisuje, ale obr. 2 a 3 jsou omylem/duplicitně `Nový ActiAgent`.
- Text „samostatná stránka“ u Úpravy agenta vs. screenshot full modalu s X.
- Přesné texty prázdného stavu se liší (text vs. screenshot) – viz obr. 1.
- Label `+ Inzerent` (Nový) vs. `+ Firma` (Úprava) – nejasné, který je platný.
- „Asistentka, Recepční, Administrativ“ – v screenshotu chybí koncové „a“ (možná jen zkrácení/typografická chyba mockupu); název agenta není vstupním polem, je odvozen z parametrů hledání.
- Text zmiňuje „volba upozornění“ a „název agenta“ ve formuláři (`Přidání agenta`) – screenshot `Nový ActiAgent` žádné pole pro název agenta nemá.
- Chybí potvrzení mazání agenta (`Smazat agenta` → potvrzovací dialog?), chování `Ponechat agenta` (uloží změnu upozornění a zavře?) a chybové stavy.
- Hlavička přihlášeného uživatele vs. patička s `Přihlášení`/`Registrace` – pravděpodobně mockup nekonzistence.


## Přidání agenta (`public/muj-ucet-oX5/pridani-agenta`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/pridani-agenta · důvěryhodnost: střední – 1 čitelný screenshot plně pokrývá formulář, ale text tvrdí, že formulář obsahuje „název agenta“, který na screenshotu není; obrázek je totožný s obrázkem 3 stránky `Výpis` (kde je chybně popsán jako varianta seznamu).

**Shrnutí**
Full modální okno `Nový ActiAgent` pro tvorbu nového ActiAgenta (uloženého hledání). Otevírá se tlačítkem `Přidat Agenta` v seznamu agentů. Obsahuje parametry hledání (profese a obory, lokalita, mzda a úvazek, další filtry) a volbu upozornění; agenta lze vytvořit i z hledacího modálu tlačítkem `Uložit hledání` – výsledek je stejný.


**Uživatelský průběh**
1. Přihlášený uživatel klikne v seznamu agentů na `+ Přidat agenta` (v prázdném stavu nebo v seznamu) → otevře se full modal `Nový ActiAgent`.
2. Alternativně: na stránce s hledáním/nabídkami klikne na `Uložit hledání` → otevře se stejný formulář s předvyplněnými parametry hledání → výsledek je stejný.
3. Ve formuláři zadá:
   - profese a obory (našeptávač / vyhledávání), případně přidá `+ Klíčové slovo` nebo `+ Inzerent`;
   - lokalitu (z domova, obec, okres, kraj; lze použít geolokaci);
   - minimální mzdu (pásmo nebo `Nezáleží`, měna `CZK`, období `Měsíc`);
   - pracovní úvazek (radio `Nezáleží` / `Plný úvazek` / `Zkrácený úvazek/Brigáda`);
   - další filtry (`+ Vzdělání`, `+ Smluvní vztah`, `+ Vhodné pro`, `+ Typ inzerenta`);
   - upozornění (`Zasílat upozornění jednou denně` / `Nezasílat upozornění`).
4. Klik na `Uložit ActiAgenta` → agent se uloží (stejný výsledek jako `Uložit hledání` z hledacího modálu) → modal se zavře a agent se objeví v seznamu ActiAgentů.
5. Klik na X vpravo nahoře → zavření modalu bez uložení (návrat na seznam).


**Pravidla**
- Agent = uložené hledání; hlídá nové nabídky a posílá upozornění na e-mail (viz `Výpis`).
- Výchozí hodnoty: minimální mzda `Nezáleží`, měna `CZK`, období `Měsíc`, pracovní úvazek `Nezáleží`, upozornění `Zasílat upozornění jednou denně`.
- Vytvoření agenta z hledacího modálu (`Uložit hledání`) i z tohoto modalu (`Přidat Agenta`) má stejný výsledek.
- Validace povinností/chybové stavy nejsou na stránce popsány; není zobrazen žádný název agenta jako pole (název se odvozuje z parametrů – viz `Nastavení ActiAgenta`: `Asistentka, Recepční, Administrativ`).


**Rozpory**
- Text: „formulář s názvem agenta“ vs. screenshot: žádné pole názvu agenta (název je odvozen z parametrů, např. `Asistentka, Recepční, Administrativ` v modalu Nastavení).
- Obrázek je duplicitní s `Výpis` obr. 3 a v dossieru `Výpis` je popsán nesprávně jako seznam/varianta seznamu.
- Není popsáno, zda jsou některá pole povinná, jak fungují našeptávače profesí/lokalit, co dělá geolokační tlačítko a jaké jsou chybové stavy.
- Není popsán důsledek kliknutí na X (zahodí rozpracované parametry?) ani co se stane s prázdným formulářem po `Uložit ActiAgenta`.


## Nastavení agenta (`public/muj-ucet-oX5/nastaveni-agenta`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/nastaveni-agenta · důvěryhodnost: střední — stránka popisuje nastavení uloženého ActiAgenta, ale screenshot modalu se v názvech tlačítek rozchází s textem („Ponechat agenta“ vs. „Přenastavit agenta“) a text zmiňuje název agenta, který na screenshotu není.

**Shrnutí**
Nastavení uloženého ActiAgenta — přehled parametrů agenta, volba frekvence e-mailových upozornění na nové nabídky, přenastavení filtrů a nevratné smazání agenta. Otevírá se nad seznamem ActiAgentů.


**Uživatelský průběh**
1. Uživatel na seznamu ActiAgentů otevře nastavení konkrétního agenta → systém zobrazí modal „Nastavení ActiAgenta“ se souhrnem profesí, lokality, úvazku a mzdy → uživatel vidí aktuální konfiguraci.
2. Uživatel přepne radio na „Zasílat upozornění jednou denně“ nebo „Nezasílat upozornění“ → dle textu se změna projeví po uložení → uzavřením/potvrzením („Ponechat agenta“ na screenshotu) se nastavení aplikuje.
3. Uživatel klikne na „Upravit filtry“ (screenshot) / „Přenastavit agenta“ (text) → dle textu se uloží aktuální filtry do agenta → vede na úpravu parametrů agenta (stránka/modal „Úprava ActiAgenta“).
4. Uživatel klikne na červené „Smazat agenta“ → dle textu systém agenta odstraní, akce je nevratná → (potvrzovací krok není na screenshotu doložen) agent zmizí ze seznamu ActiAgentů.
5. Uživatel klikne na „Ponechat agenta“ nebo na křížek v hlavičce → modal se zavře bez změny.


**Pravidla**
- „Smazat agenta“ je nevratná akce.
- Změna frekvence upozornění se projeví až po uložení.
- „Přenastavit agenta“ (text) uloží aktuální filtry do agenta.
- Nové nabídky odpovídající agentovi chodí e-mailem (jednou denně, nebo vůbec).


**Rozpory**
- **Tlačítko**: text „Přenastavit agenta → uloží aktuální filtry do agenta“ vs. screenshot „Ponechat agenta“ (a odkaz „Upravit filtry“). Možná starší/novější verze UI; není jasné, zda „Ponechat agenta“ ukládá změněnou frekvenci, nebo jen zavírá modal.
- **Název agenta**: text tvrdí, že je vidět název agenta; na screenshotu není (jen seznam profesí, lokalita, úvazek, mzda).
- **Chybí potvrzení smazání** (modal / hláška) — text jen říká, že akce je nevratná.
- Chybí popis, jak přesně funguje „Ponechat agenta“ vs. uložení změny frekvence.


## Úprava agenta (`public/muj-ucet-oX5/uprava-agenta`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/uprava-agenta · důvěryhodnost: střední — screenshot detailně ukazuje celý formulář, ale je to modal „Úprava ActiAgenta“ bez pole názvu agenta, zatímco text tvrdí „samostatná stránka“ a „formulář s názvem agenta“.

**Shrnutí**
Formulář pro úpravu parametrů uloženého ActiAgenta (profese, lokalita, mzda, úvazek, další filtry, upozornění) s jediným tlačítkem „Uložit ActiAgenta“. Dle textu mění jen uložené hledání agenta, ne výsledky aktuálního hledání.


**Uživatelský průběh**
1. Uživatel otevře úpravu existujícího ActiAgenta (ze seznamu ActiAgentů / z „Nastavení ActiAgenta“ přes „Upravit filtry“) → systém zobrazí formulář předvyplněný uloženými parametry → uživatel vidí profese, lokalitu, mzdu, úvazek, další filtry a frekvenci upozornění.
2. Uživatel přidá/odebere profesní chip (X) nebo klikne na „+ další profese nebo obory“ → seznam profesí se upraví.
3. Uživatel přidá klíčové slovo / firmu / benefitní chip („Burger King“, „Stravenky“) nebo odebere chip křížkem → změní se filtr.
4. Uživatel změní lokalitu („Práce z domova“) šipkou „>“ nebo řádek smaže košem → upraví se místo hledání.
5. Uživatel zvolí minimální mzdu (jedno z tlačítek „Nezáleží“ až „Od 100 000 Kč“), měnu „CZK“ a periodu „Měsíc“ → přepíše se filtr mzdy.
6. Uživatel zvolí pracovní úvazek (radio „Nezáleží“ / „Plný úvazek“ / „Zkrácený úvazek/Brigáda“) → přepíše se filtr úvazku.
7. Uživatel v „Další filtry“ odebere „Dohoda“ (X) nebo přidá „Vzdělání“ / „Vhodné pro“ / „Typ inzerenta“ → upraví se doplňkové filtry.
8. Uživatel zvolí frekvenci upozornění → přepíše se nastavení e-mailových notifikací.
9. Uživatel klikne na „Uložit ActiAgenta“ → dle textu se uloží změny pouze do uloženého hledání agenta, ne do výsledků aktuálního hledání → návrat na seznam/nastavení agenta.
10. Uživatel klikne na křížek (X) → zavření bez uložení (předpoklad z UI, text neuvádí).


**Pravidla**
- Úprava agenta mění jen uložené hledání (uložený ActiAgent), ne výsledky aktuálního hledání (explicitní poznámka pro vývoj).
- Výchozí stav na screenshotu: minimální mzda „Nezáleží“, úvazek „Nezáleží“, upozornění „Zasílat upozornění jednou denně“.
- Validace/chybové stavy nejsou na screenshotu ani v textu uvedeny.


**Rozpory**
- **Samostatná stránka vs. modal**: text „na samostatné stránce“ vs. screenshot jasně ukazuje modal „Úprava ActiAgenta“ s křížkem.
- **Název agenta**: text uvádí „formulář s názvem agenta“, ale na screenshotu žádné pole názvu není — možná chybí v této verzi, nebo je název odvozen z profesí/filtrů.
- Není doložen stav po uložení (success hláška, přesměrování) ani chování při nevyplněných/neplatných filtrech.
- „Stravenky“ a „Burger King“ jsou na screenshotu v sekci „Jakou hledám práci“ jako chipy vedle „+ Klíčové slovo“/„+ Firma“ — není zřejmé, zda jde o klíčová slova, firmy, nebo benefity (nadpisy chipů chybí).


## Rozcestník (`public/muj-ucet-oX5/rozcestnik-E4a`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-E4a · důvěryhodnost: střední — text odpovídá aktuálnějšímu stavu (5 funkcí včetně „Notifikace“ a „Správa zařízení“), ale screenshot je starší čtyřiřádková verze bez „Správa zařízení“ a s labelem „Sprava emailů“.

**Shrnutí**
Druhá úroveň rozcestníku účtu — dlaždice/seznam funkcí nastavení účtu (změna hesla, změna e-mailu, notifikace/e-maily, správa zařízení, zrušení účtu). Dle textu stejné funkce jako u firemního účtu.


**Uživatelský průběh**
1. Uživatel se na hlavním rozcestníku „Můj účet“ dostane do „Nastavení účtu“ → systém zobrazí seznam 5 funkcí (text) / 4 funkcí (starší screenshot).
2. Uživatel klikne na „Změna hesla“ → přejde na formulář změny hesla.
3. Uživatel klikne na „Změna emailu“ / „Změna e-mailu“ → přejde na formulář změny e-mailu (u podúčtu nepovoleno, dle stránky Změna emailu).
4. Uživatel klikne na „Notifikace (dříve „Správa e-mailů“)“ / „Sprava emailů“ → přejde na správu zasílaných e-mailů (přepínače typů e-mailů).
5. Uživatel klikne na „Správa zařízení“ (text) → přejde na seznam přihlášených zařízení.
6. Uživatel klikne na „Zrušení účtu“ → přejde na stránku zrušení účtu s několikafázovým potvrzením.
7. Uživatel klikne na breadcrumb „Můj účet“ → návrat na hlavní rozcestník účtu (text popisuje „odkaz zpět do rozcestníku“).


**Pravidla**
- Dle textu jsou funkce účtu „stejné jako u firemního účtu“.
- Žádná další pravidla na této stránce.


**Rozpory**
- **Chybějící „Správa zařízení“** na screenshotu vs. text (5 funkcí). Text je novější.
- **Label**: text „Notifikace (dříve „Správa e-mailů“)“ vs. screenshot „Sprava emailů“.
- Text tvrdí „dlaždice jednotlivých funkcí“ a „odkaz zpět do rozcestníku“; screenshot ukazuje svislý seznam řádků a jako cestu zpět jen breadcrumb „Můj účet“.
- Stránka `zmena-hesla` a `zmena-emailu` nemají obrázky — vzhled formulářů není doložen.


## Změna hesla (`public/muj-ucet-oX5/zmena-hesla`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-hesla · důvěryhodnost: nízká — text je minimální, stránka sama obsahuje „!!DOPLNIT!!“ a nemá žádný screenshot ani pravidla složitosti hesla.

**Shrnutí**
Formulář pro změnu hesla přihlášeného účtu. Uživatel zadá nové heslo a jeho potvrzení; změna se propíše okamžitě a ostatní relace by měly zůstat platné.


**Uživatelský průběh**
1. Uživatel v „Nastavení účtu“ klikne na „Změna hesla“ → systém zobrazí formulář pro změnu hesla.
2. Uživatel zadá nové heslo → systém (dle neznámých pravidel) ověří vstup.
3. Uživatel zadá potvrzení nového hesla → systém ověří shodu hesel (předpoklad, text výslovně neuvádí validaci).
4. Uživatel odešle formulář → změna se propíše okamžitě, ostatní relace by měly zůstat platné.
5. Chybové větve (neshodná hesla, slabé heslo, špatné současné heslo) nejsou doloženy.


**Pravidla**
- Změna se propíše okamžitě.
- Ostatní relace by měly zůstat platné (tj. změna hesla nemá odhlásit ostatní zařízení — na rozdíl od „Správy zařízení“, kde lze zařízení odhlásit ručně).
- Pravidla složitosti hesla výslovně chybí („!!DOPLNIT!!“).


**Rozpory**
- Zcela chybí screenshot i přesné labely/validace; v textu je explicitní „!!DOPLNIT!!“.
- Není jasné, zda se vyžaduje stávající heslo, jaká jsou pravidla složitosti a jaké jsou chybové/success hlášky.
- Formulace „ostatní relace by měly zůstat platné“ je nejistá (mělo by = návrh chování, ne potvrzené pravidlo).


## Změna emailu (`public/muj-ucet-oX5/zmena-emailu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-emailu · důvěryhodnost: nízká — text je stručný, obsahuje „!!DOPLNIT!!“ a stránka nemá žádný screenshot ani popis potvrzovacího procesu.

**Shrnutí**
Formulář pro změnu e-mailu účtu. E-mail slouží jako přihlašovací údaj, proto se změna potvrzuje na původní i novou adresu. Podúčet e-mail měnit nesmí — mění ho administrátor v správě uživatelských účtů.


**Uživatelský průběh**
1. Uživatel v „Nastavení účtu“ klikne na „Změna emailu“ → systém zobrazí formulář pro změnu e-mailu (u podúčtu dle pravidla změna není povolena).
2. Uživatel zadá nový e-mail → systém zahájí potvrzovací proces.
3. Systém odešle potvrzení na původní i novou adresu → uživatel potvrdí z obou adres (přesný mechanismus není popsán) → e-mail se změní.
4. Nejisté/neznámé: validace formátu, obsazenost e-mailu, expirace potvrzení, chybové hlášky.


**Pravidla**
- E-mail je přihlašovací údaj → změna vyžaduje potvrzení na původní I novou adresu.
- Podúčet nesmí měnit e-mail; mění ho administrátor v správě uživatelských účtů.
- Další pravidla (formát, unikátnost, expirace) v zadání chybí.


**Rozpory**
- Chybí screenshot i popis potvrzovacího procesu (explicitní „!!DOPLNIT!!“).
- Není jasné, zda lze změnit e-mail jen na hlavním účtu, nebo i u jiných rolí, a co se stane, když potvrzení na jedné adrese selže/vyprší.
- Chybí labely polí, validace a hlášky.


## Správa zasílaných e-mailů (`public/muj-ucet-oX5/sprava-zasilanych-e-mailu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zasilanych-e-mailu · důvěryhodnost: vysoká — dva aktuální screenshoty (2026-12) přesně odpovídají struktuře textu (přihlášený i nepřihlášený stav); drobné rozdíly jen v diakritice/názvu a v popisu přepínačů.

**Shrnutí**
Nastavení, které e-maily má uchazečský účet dostávat — rozdělené na systémové (nelze vypnout), marketingové a funkční. Otevírá se v „Můj účet → Nastavení účtu → Správa zasílaných e-mailů“. Existuje i varianta pro nepřihlášeného uživatele / odhlášený odběr.


**Uživatelský průběh**
1. Přihlášený uživatel jde v „Můj účet → Nastavení účtu → Správa zasílaných e-mailů“ → systém zobrazí tři skupiny e-mailů s aktuálními přepínači.
2. Uživatel si přečte, že systémové e-maily nelze zakázat → u systémových e-mailů nejsou žádné přepínače.
3. Uživatel přepne přepínač v hlavičce „Marketingové emaily“ → přepne celou skupinu (na screenshotu hlavičkový přepínač vypnutý, i když „Nová funkce“ je zapnutá — tj. master a jednotlivé položky jsou oddělené).
4. Uživatel přepne jednotlivou položku „Nová funkce“ / „Nový produkt“ → uloží se preference odběru daného typu e-mailu.
5. Uživatel přepne přepínač v hlavičce „Funkční emaily“ nebo položky „Uchazeč v užším výběru“ / „Nevybranný uchazeč“ → uloží se preference funkčních e-mailů.
6. Uživatel (i nepřihlášený) klikne v e-mailu na „Zrušit odběr emailů“ → otevře se stejná stránka bez přihlášení s předvyplněnou adresou → může upravit přepínače; tlačítko „Přejít na hlavní stránku“ ho vrátí na hlavní stránku portálu.


**Pravidla**
- Systémové e-maily nelze zakázat (registrace, změna hesla, ukončení zakoupených služeb).
- Marketingové e-maily: „Nová funkce“, „Nový produkt“.
- Funkční e-maily: „Uchazeč v užším výběru“, „Nevybraný uchazeč“.
- Nepřihlášený přístup je možný přes odkaz „Zrušit odběr emailů“ v e-mailu (bez loginu) a mění preference pro adresu uvedenou nahoře.


**Rozpory**
- Text: „U jednotlivých položek jsou přepínače“ — screenshoty ale mají přepínače i u hlaviček skupin „Marketingové emaily“ a „Funkční emaily“ (master toggle); není vysvětleno, jak se master chová k položkám (na screenshotu je master OFF, přitom „Nová funkce“/„Uchazeč v užším výběru“ jsou ON).
- Text používá „Správa zasílaných e-mailů“ / „Správa e-mailů“ (na stránce Rozcestník „Notifikace“), screenshot „Správa zasíláných emailů“ / „Nastavení zasílaných emailů“ (bez diakritiky, jiné i/y).
- Není doloženo, zda se změna přepínače ukládá okamžitě, nebo tlačítkem (žádné tlačítko Uložit na screenshotu není).
- Chybí popis, co přesně dělá „Zrušit odběr emailů“ (zda vypne jen marketingové, nebo vše povolené).


## Zrušení účtu (`public/muj-ucet-oX5/zruseni-uctu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zruseni-uctu · důvěryhodnost: nízká — text popisuje zajímavé pravidlo „uspání“ a 30denní obnovu, ale stránka nemá žádný screenshot, obsahuje „!!DOPLNIT!!“ a podoba potvrzovacích kroků není doložena.

**Shrnutí**
Stránka na zrušení účtu s několikafázovým potvrzením (přirovnáno k mazání repozitáře na GitHubu). Po „smazání“ se účet fyzicky nesmaže, pouze se uspí (na venek vypadá jako smazaný); pokud se do 30 dnů přihlásí admin účtu, účet se obnoví.


**Uživatelský průběh**
1. Uživatel v „Nastavení účtu“ klikne na „Zrušení účtu“ → systém zobrazí stránku zrušení účtu.
2. Uživatel projde několikafázovým potvrzením, že účet opravdu chce zrušit → (jednotlivé kroky neznámé) → účet se „smaže“.
3. Systém účet nesmaže, pouze ho uspí → na venek se jeví jako smazaný.
4. Pokud se do 30 dnů přihlásí admin účtu → systém účet obnoví; po přihlášení nejdřív zobrazí hlášku, že účet je smazaný, a zeptá se, jestli ho chce obnovit.
5. Pokud se admin do 30 dnů nepřihlásí → účet zůstává uspaný (další osud není popsán).


**Pravidla**
- Akce zrušení účtu je chráněná několika fázemi potvrzení.
- Účet se nemaže, ale uspí (soft-delete; navenek vypadá jako smazaný).
- Obnovovací okno: 30 dnů; obnovu spustí přihlášení admina účtu.
- Po přihlášení v tomto okně se zobrazí hláška „účet je smazaný“ + volba obnovit.
- Oprávnění: obnovu může vyvolat jen „admin účtu“ (hlavní účet).


**Rozpory**
- Zcela chybí screenshot a podoba jednotlivých potvrzovacích kroků (explicitní „!!DOPLNIT!!“).
- Pojem „admin účtu“ není definován (hlavní uživatel? firemní admin? vlastník podúčtu?).
- Není jasné, co se stane po 30 dnech (definitivní výmaz? anonymizace?) ani jaké jsou dopady na přihlášení, e-maily a data.
- Chybí přesné texty hlášek a tlačítek.


## Správa zařízení (`public/muj-ucet-oX5/sprava-zarizeni`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zarizeni · důvěryhodnost: vysoká — pět aktuálních screenshotů (2026-12) pokrývá seznam zařízení, oba potvrzovací modaly i oba výsledkové stavy a přesně odpovídá textu (drobná odchylka jen „s tohoto“ vs. „z tohoto“).

**Shrnutí**
Správa zařízení, na kterých je uchazečský účet přihlášen — seznam zařízení s prohlížečem a lokalitou, označení aktuálního zařízení a odhlášení jednoho zařízení nebo všech zařízení s potvrzením a výsledkovou hláškou. Otevírá se v „Můj účet → Nastavení účtu → Správa zařízení“.


**Uživatelský průběh**
1. Uživatel jde v „Můj účet → Nastavení účtu → Správa zařízení“ → systém zobrazí seznam přihlášených zařízení (prohlížeč + verze, lokalita) a aktuální zařízení označí štítkem „Toto zařízení“.
2. Uživatel klikne na tlačítko s ikonou napájení u konkrétního zařízení → systém otevře modal „Odhlášení ze zařízení“ s dotazem „Opravdu si přejete odhlásit se z tohoto zařízení ?“ a názvem zařízení.
3. Uživatel klikne na „Zrušit“ (nebo X) → modal se zavře, zařízení zůstává přihlášené.
4. Uživatel klikne na „Odhlásit“ → systém zařízení odhlásí a zobrazí výsledkový modal „Byl jste odhlášen s tohoto zařízení“ s názvem zařízení a tlačítkem „Ok“.
5. Uživatel klikne na „Ok“ → modal se zavře, seznam zařízení se aktualizuje (odebrané zařízení zmizí — předpoklad).
6. Uživatel klikne na „Odhlásit všechny“ → systém otevře modal „Odhlášení ze všech zařízení“ s dotazem „Opravdu si přejete odhlásit se ze všech zařízení ?“.
7. Uživatel klikne na „Zrušit“ (nebo X) → modal se zavře bez akce.
8. Uživatel klikne na „Odhlásit“ → systém odhlásí všechna zařízení a zobrazí modal „Byl jste odhlášen ze všech vašich zařízení“ s tlačítkem „Ok“ → po „Ok“ uzavření (následné přesměrování na login není doloženo).


**Pravidla**
- Aktuální zařízení je vizuálně odlišeno štítkem „Toto zařízení“ a nemá tlačítko odhlásit (nelze se odhlásit „sám ze sebe“ tímto řádkem).
- Odhlášení jednoho zařízení vyžaduje potvrzení s názvem zařízení.
- Odhlášení všech zařízení vyžaduje potvrzení bez výčtu zařízení.
- Po potvrzení vždy přijde výsledková hláška s check ikonou:
  - jedno zařízení: „Byl jste odhlášen s tohoto zařízení“ + název zařízení,
  - všechna zařízení: „Byl jste odhlášen ze všech vašich zařízení“.


**Rozpory**
- Gramatická odchylka výsledku jednoho zařízení: screenshot „Byl jste odhlášen s tohoto zařízení“ vs. text „z tohoto zařízení“.
- Není doloženo, co se stane po odhlášení všech zařízení (zda je odhlášen i aktuální uživatel a přesměrován na login), ani zda aktuální zařízení lze odhlásit jinak.
- Screenshot neukazuje, jak se seznam změní po odhlášení (zda řádek zmizí), ani chování při selhání.
- V hlavičce je pořadí hamburger/uživatel prohozené oproti ostatním screenshotům (kosmetická nekonzistence).


## Rozcestník (`public/muj-ucet-oX5/rozcestnik`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik · důvěryhodnost: střední — screenshot je konkrétní a čitelný, ale text neúplně vypočítává položky (chybí „Uložené nabídky“ a „Pracovní profil“), mluví o „mřížce dlaždic“ místo svislého seznamu a screenshot má u „Pracovního profilu“ rozbitý text (`??????`).

**Shrnutí**
Hlavní rozcestník funkcí portálu pro přihlášeného uchazeče („Můj účet“) — rychlé odkazy na historii odpovědí, poslední hledání, naposledy zhlédnuté nabídky, ActiAgenta, uložené nabídky, pracovní profil, kontaktní údaje a nastavení účtu, plus tlačítko „Odhlásit se“.


**Uživatelský průběh**
1. Přihlášený uživatel klikne na uživatelské menu / „Můj účet“ → systém zobrazí rozcestník s dlaždicemi/seznamem funkcí a počty nabídek.
2. Uživatel klikne na „Historie odpovědí“ → přejde na stránku Historie odpovědí.
3. Uživatel klikne na „Poslední hledání“ → systém přesměruje na výpis hledání s předvyplněnými filtry posledního hledání (zobrazený souhrn: „Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč“, 125 nabídek).
4. Uživatel klikne na „Naposledy shlédnuté nabídky“ → přejde na Naposledy zobrazené nabídky (25 nabídek).
5. Uživatel klikne na „ActiAgent“ → přejde na seznam ActiAgentů („Máte 3 uložené agenty“, badge „5 nových nabídek“).
6. Uživatel klikne na „Uložené nabídky“ → přejde na uložené nabídky (25 nabídek).
7. Uživatel klikne na „Pracovní profil“ → přejde na pracovní profil.
8. Uživatel klikne na „Kontaktní údaje“ → přejde na kontaktní údaje.
9. Uživatel klikne na „Nastavení Účtu“ → přejde na Nastavení účtu (Změna hesla, Změna emailu, Souhlasy, Zrušení účtu).
10. Uživatel klikne na „Odhlásit se“ → systém uživatele odhlásí (kam přesměruje, není na stránce doloženo).


**Pravidla**
- „Poslední hledání“ předvyplní filtry posledního hledání do výpisu hledání.
- Počty nabídek jsou dynamické (125 / 25 / 25; 3 uložení agenti; 5 nových nabídek).
- Žádná validace na této stránce.


**Rozpory**
- **Chybějící položky v textu**: screenshot má navíc „Uložené nabídky“ a „Pracovní profil“; text je neuvádí.
- **Grid vs. list**: text „mřížka dlaždic“ vs. screenshot svislý seznam řádků.
- **Rozbitý text** u „Pracovního profilu“ (`?????? ?????? ??? ? ?????????`) a oranžové zvýraznění — není jasné, zda jde o chybu kódování, stav (nevyplněný profil), nebo novou/upozorněnou položku.
- **Nastavení Účtu podtitulek** na screenshotu: „Změna hesla, Změna emailu, Souhlasy, Zrušení účtu“ — zmiňuje „Souhlasy“, které v podstránce Nastavení účtu (`rozcestnik-E4a`) nejsou; tam je místo toho „Správa zařízení“ a „Notifikace“.
- Není doloženo, kam vede „Odhlásit se“ a „Uložené nabídky“ ani existence stránek `kontaktni-udaje` a `vypis` (jen odkazy).


## Historie odpovědí (`public/muj-ucet-oX5/historie-odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/historie-odpovedi · důvěryhodnost: střední — devět screenshotů detailně pokrývá všech pět stavových tabů, prázdný stav i tříkrokový modal „Stav náboru“, ale text se s obrázky rozchází v názvu modalu, seznamu voleb i v textech potvrzení/výsledku (text zřejmě popisuje jinou/starší verzi).

**Shrnutí**
Přehled odpovědí uchazeče na inzeráty, rozdělený do kategorií podle stavu zpracování (Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem). U odpovědí, kde uchazeč ještě nezadal výsledek, může kliknout na „Jak to dopadlo s touto pracovní nabídkou ?“ / „Dát vědět“ a ve modalu „Stav náboru“ doplnit, jak proces dopadl.


**Uživatelský průběh**
1. Uživatel otevře „Historie odpovědí“ (z rozcestníku Můj účet) → systém zobrazí 5 tabů s počty a výchozí tab „Nezpracováno“.
2. Uživatel přepíná taby „Nezpracováno“, „Užší výběr“, „Nevybrán“, „Odmítl jsem“, „Nastoupil jsem“ → pod taby se zobrazí stavový popis (tečka + věta) a seznam odpovídajících odpovědí.
3. Pokud je tab prázdný → zobrazí se „Zatím zde nemáte žádné odpovědi“.
4. U uživatele s odpověďmi čekajícími na výsledek (starší data) se pod kartou zobrazí lišta „? Jak to dopadlo s touto pracovní nabídkou ?“; uživatel klikne na „Dát vědět >“ → otevře se modal „Stav náboru“ s pěti volbami.
5. Uživatel vybere jednu z voleb („Nastoupil jsem“ / „Odmítl jsem“ / „Nepřijali mě“ / „Stále jsem v náborovém procesu“ / „Nikdo mě dosud nekontaktoval“) → otevře se potvrzovací krok „Opravdu si přejete označit tento nábor jako "<stav>"“ s názvem pozice a tlačítky „Zpět“ / „Uložit“.
6. Uživatel klikne na „Zpět“ → návrat k výběru stavu (předpoklad).
7. Uživatel klikne na „Uložit“ → systém změní stav odpovědi a zobrazí výsledkový modal „Tento nábor byl úspěšně označen jako "<stav>"“ + název pozice + „Ok“.
8. Uživatel klikne na „Ok“ → modal se zavře, odpověď se přesune do odpovídajícího tabu (např. „Nenastoupil jsem“ — v doložených tabech není, viz rozpory).
9. Uživatel klikne na X v modalu → modal se zavře bez změny.


**Pravidla**
- Taby rozdělují odpovědi podle stavu zpracování; počty v závorkách = počet odpovědí v dané kategorii.
- „Nezpracováno“ = čeká na zpracování personalistou; uživatel může stav změnit přes „Jak to dopadlo…“.
- Po odeslání výsledku se stav odpovědi překlopí do zvolené kategorie a zmizí výzva „Jak to dopadlo…“ (na obr. 3–6 už lišta není).
- Potvrzení před uložením je povinné (mezistav s „Zpět“/„Uložit“).


**Rozpory**
- **Název modalu**: text „Stav nabídky“ vs. screenshot „Stav náboru“.
- **Volby ve výběru**: text „Nechci přijmout, Chci jít, Nechci jít, Stále jsem v náborovém procesu, Nabídku mi dosud neodpověděli“ vs. screenshot „Nastoupil jsem, Odmítl jsem, Nepřijali mě, Stále jsem v náborovém procesu, Nikdo mě dosud nekontaktoval“.
- **Text potvrzení**: text „změnit tento řádek jako ‚Nastoupil jsem‘?“ vs. screenshot „označit tento nábor jako "Nenastoupil jsem"“.
- **Text výsledku**: text „Tento řádek byl úspěšně změněn jako ‚Nevybraný jsem‘. Rádi nabídku vyřešíte.“ vs. screenshot „Tento nábor byl úspěšně označen jako "Nenastoupil jsem"“ (bez druhé věty).
- **Stav „Nenastoupil jsem“**: objevuje se v potvrzení/výsledku, ale není vidět žádný tab s tímto názvem (taby: Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem). Není jasné, do kterého tabu se takový řádek zařadí (možná „Odmítl jsem“ / „Nevybran“ nebo skrytý tab).
- **Hlavička**: obr. 1 má „Přihlášení / Registrace“, obr. 2–6 mají „Přihlášení“ + „Čeština“, přitom breadcrumb je „Můj účet“ — starší screenshoty / nekonzistence přihlášeného stavu.
- **Počty vs. obsah**: prázdný tab (0) s nenulovými počty ostatních tabů; tab „Odmítl jsem (0)“ zobrazuje 3 karty; „Nezpracováno (2)“ zobrazuje 5 karet.
- Text zmiňuje „Jak to dopadlo?“; screenshot „Jak to dopadlo s touto pracovní nabídkou ?“ + tlačítko „Dát vědět >“ (text tlačítko nezmiňuje).
- Chybí popis, co se stane po odeslání výsledku s řádkem v seznamu (přesun mezi taby) a zda jde stav měnit opakovaně.


## Naposledy zobrazené nabídky (`public/muj-ucet-oX5/naposledy-zobrazene-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/naposledy-zobrazene-nabidky · důvěryhodnost: střední — pět screenshotů je konkrétních (empty state, detail neexistující nabídky, výpis, potvrzení a výsledek mazání), ale text se rozchází v retenční lhůtě (30 vs. 60 dnů), v textech modalu („nedávnou“ vs. „neaktuální“) i v tom, co je na kartách zobrazeno (uloženo vs. zobrazeno).

**Shrnutí**
Historie prohlédnutých nabídek (obdoba historie na Redditu) s výpisem posledních zobrazených nabídek, prázdným stavem, stavem neexistující nabídky (detail s červeným bannerem) a mazáním položky z historie přes potvrzení. Dle textu je vystavená nabídka max. 30 dní stará, poté se už nezobrazuje.


**Uživatelský průběh**
1. Uživatel otevře „Naposledy zobrazené nabídky“ z rozcestníku Můj účet → pokud nemá historii, zobrazí se prázdný stav „Namáte žádné poslední zobrazené nabídky“ + „Najdete zde 40 posledních nabídek, které jste zobrazil/a“ + tlačítko „Zpět na Můj účet“.
2. Uživatel klikne na „Zpět na Můj účet“ → návrat na rozcestník Můj účet.
3. Při existující historii systém zobrazí info lištu (posledních 40 nabídek, starší 60 dnů se automaticky odstraní) a seznam karet s názvem, lokalitou, cestováním, firmou, mzdou, logem, „Uloženo …“, hvězdou/košem.
4. Uživatel klikne na nabídku → otevře se Detail nabídky; pokud nabídka mezitím skončila/byla smazána, zobrazí se červený banner „Tato nabídka už není aktuální“ + „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“; uživatel může listovat „Předchozí“ / „Další“ nebo zavřít X.
5. Uživatel u neaktuální/vybrané položky klikne na ikonu koše → otevře se modal „Smazat neaktuální nabídku“ s dotazem „Opravdu si přejete odstranit tuto neaktuální nabídku ?“ a názvem nabídky.
6. Uživatel klikne na „Zrušit“ nebo X → modal se zavře, položka zůstává.
7. Uživatel klikne na „Odstranit“ → zobrazí se výsledkový modal „Neaktuální nabídka byla smazána“ + název + „Ok“.
8. Uživatel klikne na „Ok“ → modal se zavře, položka zmizí z historie (předpoklad).
9. Uživatel přepíná stránky paginace „1 2 3 4 5“ / „<“ / „>“ → zobrazí se další stránka historie.
10. Uživatel klikne na hvězdu u karty → přepne uložení nabídky (plná teal hvězda = uloženo; předpoklad z ikony, text nepopisuje).


**Pravidla**
- Dle textu: vystavená nabídka práce je maximálně 30 dní stará, potom se už nezobrazuje; historie je obdoba historie na Redditu.
- Dle screenshotu (info lišta): zobrazuje se posledních 40 nabídek; nabídky starší 60 dnů se automaticky odstraní.
- Mazání z historie je jen u neaktuální nabídky (tlačítko koše místo hvězdy u řádku s badge „Nabídka již není aktuální“; modaly mluví o „neaktuální nabídce“).
- Potvrzení mazání je povinné, výsledek se hlásí modální hláškou.


**Rozpory**
- **Retence**: text „maximálně 30 dní stará – potom už se nezobrazuje“ vs. info lišta na screenshotu „Nabídky starší 60 dnů budou automaticky odstraněny“; empty state říká „40 posledních nabídek“. Není jasné, zda 30 dní platí pro vystavení nabídky (inzerát) a 60 dní pro historii zobrazení, nebo jde o starší/novější pravidlo.
- **Název modalu a texty**: text „nedávnou nabídku“ / „Nabídka byla úspěšně smazána“ vs. screenshot „neaktuální nabídku“ / „Neaktuální nabídka byla smazána“ a titulek „Smazat neaktuální nabídku“.
- **Koš vs. název položky**: modaly mluví o neaktuální nabídce, ale ukazují „Asistentka Ředitelky“ (v seznamu aktivní, „Uloženo dnes“) — nesoulad mezi příkladem v modalu a badge „Nabídka již není aktuální“ u „Obchodního zástupce“.
- **Breadcrumb**: prázdný stav „Uložené nabídky“ vs. výpis „Poslední zobrazené nabídky“; rozcestník používá „Naposledy shlédnuté nabídky“. Text popisuje „dobu zobrazení“, screenshot chipy „Uloženo …“ (uložení vs. zobrazení).
- **Hvězda vs. koš**: není popsáno, co dělá hvězda (pravděpodobně uložení nabídky) a zda lze mazat i aktivní (ne-neaktuální) položky košem; koš je na screenshotu jen u neaktuální položky.
- Text nepopisuje paginaci, loga firem, info lištu, tlačítko „Zpět na Můj účet“, detail nabídky s poli ani navigaci Předchozí/Další.


## Zprávy – Výpis (`public/muj-ucet-oX5/zpravy-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-vypis · důvěryhodnost: střední–vysoká (text je stručný, ale shoduje se se screenshotem; screenshot má starší patičku než ostatní stránky a zobrazuje 2 nepřečtené zprávy, text popisuje jen jednu)

**Shrnutí**
Seznam (inbox) systémových zpráv v sekci **Můj účet → Zprávy** pro přihlášeného uchazeče. Zprávy informují o nových funkcích, změnách podmínek užívání a servisních oznámeních. Řádek se dá rozkliknout do detailu zprávy; tečka u titulku značí nepřečtenou zprávu.


**Uživatelský průběh**
1. Přihlášený uchazeč otevře v účtu položku **Zprávy** → systém zobrazí výpis zpráv s názvem, časem/datem a indikátorem nepřečtení → uživatel vidí seznam (obr. 1).
2. Uživatel klikne na řádek zprávy (např. `Plánovaná odstávka služeb`, nebo `Nová funkce`) → systém otevře **Detail zprávy** (`Zprávy – Detail`) → uživatel čte obsah.
3. Přečtení zprávy → dle textu tečka označuje nepřečtenou zprávu; předpoklad (nedoloženo screenshotem detailu) je, že po otevření tečka zmizí a zpráva se tím označí jako přečtená.
4. Návrat z detailu zpět na výpis (breadcrumb/odkaz `Zprávy – Výpis`).


**Pravidla**
- Zprávy jsou určeny uchazečům; obsahují nové funkce, změny podmínek a servisní oznámení.
- Tečka = nepřečtená zpráva; bez tečky = přečtená.
- Čas se zobrazuje relativně (`Před 3 hodinami`) u čerstvé zprávy, starší zprávy absolutním datem (`25.04.2025`, `23.04.2025`). Hranice mezi relativním a absolutním formátem není v zadání uvedena.
- Klik na řádek otevře detail zprávy.


**Rozpory**
- Text popisuje tečku jen u „Nová funkce“, screenshot ji má i u „Změna podmínek užívání“ (dvě nepřečtené zprávy).
- Screenshot nemá v těle nadpis (H1) — title je pouze v breadcrumbu (`Zprávy`), přestože dossier H1 = „Zprávy – Výpis“.
- Není popsáno chování po přečtení (kdy tečka zmizí), řazení zpráv (nejnovější nahoře?), stránkování, prázdný stav ani jestli jsou zprávy per-uživatel nebo globální.
- Patička na screenshotu je odlišná od novějších screenshotů v knize Můj účet (tam je „Pro firmy / Přihlášení / Registrace / …“) → screenshot je pravděpodobně starší verze.
- Relativní čas „Před 3 hodinami“ vs. absolutní data u ostatních zpráv – není definováno pravidlo formátu.


## Zprávy – Detail (`public/muj-ucet-oX5/zpravy-detail`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-detail · důvěryhodnost: střední (text stručný, screenshot ukazuje konkrétní zprávu, ale text zmiňuje „prodloužení členství“, které na screenshotu není; datum ve screenshotu je starší než v seznamu zpráv)

**Shrnutí**
Zobrazení obsahu jedné systémové zprávy/oznámení otevřené z výpisu **Můj účet → Zprávy**. Uživatel zde vidí nadpis zprávy a její text (formát e-mailového sdělení). Slouží ke čtení servisních oznámení bez opuštění účtu.


**Uživatelský průběh**
1. Uživatel klikne ve výpisu zpráv na řádek `Plánovaná odstávka služeb` → systém otevře detail zprávy s nadpisem a obsahem → uživatel čte text.
2. Uživatel klikne na odkaz `Zprávy – Výpis` / breadcrumb `Zprávy` (nebo zpět) → systém vrátí výpis zpráv → řádek je označen jako přečtený (tečka zmizí; odvozeno z pravidla „tečka = nepřečtená“ na stránce Zprávy – Výpis).
3. (Neověřeno) Klik na zvýrazněný odkaz `ActiJobs` v textu zprávy → přechod na portál ActiJobs.


**Pravidla**
- Detail zobrazuje konkrétní zprávu (titulek + obsah).
- Otevřením detailu se zpráva čte (předpoklad: označení jako přečtená).
- Bez formulářů a validací.


**Rozpory**
- Text zmiňuje „prodloužení členství“ v obsahu zprávy; screenshot ho neobsahuje.
- Datum v seznamu (`23.04.2025`) vs. datum odstávky v textu (`11.–12.12.2022`) — pravděpodobně starý vzorový text zprávy.
- Není jasné, zda je odkaz v textu (`ActiJobs`) vždy odkaz, ani zda detail obsahuje datum publikace nebo tlačítko zpět.
- Chybí popis stavu neexistující/neoprávněné zprávy.
- H1 dossier je „Zprávy – Detail“, na obrazovce je „Detail zprávy“ jen v breadcrumbu.


## Kontaktní údaje (`public/muj-ucet-oX5/kontaktni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/kontaktni-udaje · důvěryhodnost: střední–vysoká (dva screenshoty přesně odpovídají popsaným stavům; rozpor je v tom, že screenshot v editaci ukazuje editovatelný E-mail, zatímco text uvádí, že e-mail je vázaný na účet a změna patří do nastavení účtu)

**Shrnutí**
Formulář s kontaktními údaji uchazeče (Jméno, Příjmení, E-mail, Telefon). Po prvním vyplnění v odpovědi na nabídku se údaje uloží a uchazeč si je zde může zobrazit a upravit, aby je nemusel zadávat znovu. Obrazovka má klidový (read-only) režim a režim úprav.


**Uživatelský průběh**
1. Přihlášený uchazeč otevře **Kontaktní údaje** (z účtu) → systém zobrazí vyplněné údaje v read-only režimu (Jméno, Příjmení, Email, Telefon + tlačítko Upravit) → uživatel vidí své uložené kontaktní údaje (obr. 1).
2. Uchazeč klikne na **Upravit** → pole se odemknou (edit mode), u povinných polí se zobrazí modré `*` (Jméno, Příjmení, Email), telefon je nepovinný a získá select předvolby s vlajkou a dropdownem; tlačítko se změní na plné **Uložit** (obr. 2).
3. Uchazeč přepíše údaje (např. e-mail na `frantisek.omajda@seznam.cz`, telefon `745 745 745`).
4. Klik na **Uložit** → systém změnu uloží k profilu uchazeče → údaje se propíšou do budoucích odpovědí na nabídky (dle textu v levém panelu „Vyplněné kontaktní údaje budou propsány do odpovědi“).
   - Validace: povinná pole Jméno/Příjmení/Email nemohou zůstat prázdná (hvězdička); přesná chybová hláška není na stránce ani na screenshotu.
5. Poznámka: změna e-mailu je dle textu vázaná na účet a patří do **Změna e-mailu** / nastavení účtu, ne sem (rozpor s editovatelným polem Email na obr. 2).


**Pravidla**
- Po prvním vyplnění kontaktních údajů v odpovědi se kontaktní informace uloží; tato stránka je místo pro jejich pozdější úpravu (bez opakovaného zadávání).
- Vyplněné kontaktní údaje se propisují do odpovědi.
- Telefon je nepovinný údaj (nicméně doporučený).
- Povinná pole v editaci: Jméno, Příjmení, Email (označeno `*`).
- E-mail je vázán na účet; změna e-mailu patří do nastavení účtu (poznámka pro vývoj) – koliduje s editovatelným polem Email ve screenshotu.
- Změna se ukládá k profilu uchazeče (trvalá persistence).


**Rozpory**
- **Editovatelný E-mail v editaci (obr. 2) vs. text „e-mail je vázaný na účet – změna e-mailu patří do nastavení účtu, ne sem“.** Které chování je platné, není rozhodnuté.
- Placeholder text v levém panelu „…je dobré ho vyplnit něco něco“ je zjevně mockupový zástupný text.
- Breadcrumb je `ActiJobs · Kontaktní údaje` (bez `Můj účet`), zatímco dashboard tuto dlaždici řadí pod Můj účet.
- Není popsána validace (formát e-mailu, telefonu), chybové hlášky, chování při neuložení ani stav prázdných údajů (první vyplnění).
- Není jasné, zda po `Uložit` se rovnou přepne zpět do read-only stavu (implikováno, ale screenshot to neukazuje).
- Patička se liší od screenshotů Zprávy (starší varianta s logem ActiUnit) → různé verze UI v knize.


## Rozcestník profilu uchazeče (`public/muj-ucet-oX5/rozcestnik-profilu-uchazece`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-profilu-uchazece · důvěryhodnost: nízká–střední (text je výrazně nekonzistentní se screenshoty: popisuje dlaždice a stavy, které na obrázcích nejsou, a naopak； screenshoty ukazují dvě různé obrazovky – dashboard „Můj účet“ a „Pracovní profil“)

**Shrnutí**
Stránka má popisovat přehled účtu uchazeče a stav jeho profilu. Screenshoty ale ve skutečnosti dokumentují (a) dashboard **Můj účet** s dlaždicemi rychlého přístupu a (b) obrazovku **Pracovní profil** ve třech variantách varovného pruhu při neúplném profilu. Slouží jako rozcestí k částem účtu a k dokončení pracovního profilu, aby ho bylo možné vystavit zaměstnavatelům.


**Uživatelský průběh**
1. Přihlášený uchazeč otevře **Můj účet** → systém zobrazí dashboard s dlaždicemi (Historie odpovědí, Poslední hledání, Naposledy shlédnuté nabídky, ActiAgent, Uložené nabídky, Pracovní profil, Kontaktní údaje, Nastavení Účtu) a tlačítkem Odhlásit se (obr. 1).
2. Klik na dlaždici (např. `Pracovní profil`) → přechod na příslušnou sekci účtu.
3. Na **Pracovní profil** systém vyhodnotí stav profilu:
   - neúplný profil → zobrazí varovný pruh „Pracovní profil není možné vystavit zaměstnavatelům“ s výzvou vyplnit/dokončit profil a požadovanou práci (obr. 2 červený, obr. 3 oranžový se zavíracím `×`); řádek je „Tvorba profilu“ (dosud nevytvořeno) nebo „Úprava profilu“ (rozpracováno) a „Požadovaná práce“ s vykřičníkem.
   - vyřešený/varování skryté → pruh zmizí (obr. 4), zůstane „Úprava profilu“ + „Požadovaná práce“.
4. Uchazeč klikne na `Upravit` u hlavičky „Hledám práci - Nástup ihned“ → může nastavit, zda chce zobrazit profil zaměstnavatelům a povolit oslovení nabídkou práce / nezobrazovat personálním agenturám a vybraným firmám (modal/stránka není na stránce popsána).
5. Uchazeč klikne na `Úprava profilu`/`Tvorba profilu` → přechod do editace profilu (O mně, vzdělání, praxe, znalost jazyků atp.).
6. Uchazeč klikne na `Požadovaná práce` → přechod k vytvoření/úpravě požadované práce.
7. Uchazeč klikne na `Životopis` → přechod k životopisu; `Náhled profilu` → náhled veřejného profilu.
8. Klik na `Odhlásit se` na dashboardu → odhlášení uživatele (návrat na veřejnou část).
9. Zavření varovného pruhu křížkem `×` (oranžová varianta, obr. 3) → pruh se skryje (obr. 4).


**Pravidla**
- Pracovní profil nelze vystavit zaměstnavatelům, dokud není vyplněn profil a požadovaná práce (podmínka zobrazená ve varovném pruhu).
- Profil může být nastaven tak, aby se zobrazoval zaměstnavatelům a povolil oslovení nabídkou práce, a zároveň „Nezobrazovat personálním agenturám a vybraným firmám“ (dvě věty v horní kartě).
- Červený pruh = nový/nevyplněný stav („nutné vyplnit profil a požadovanou práci“, řádek „Tvorba profilu“); oranžový pruh = varianta s možností zavřít `×` („nutné vytvořit profil a vyplnit požadovanou práci“); bez pruhu = varování není zobrazeno.
- Dashboard zobrazuje počty: Poslední hledání 125 nabídek, Naposledy shlédnuté 25 nabídek, Uložené nabídky 25 nabídek, ActiAgent „Máte 3 uložené agenty“ + badge 5 nových nabídek.
- (Dle textu, ale bez obrazového důkazu) profil určuje relevanci nabídek; nedokončený profil snižuje přesnost doporučení.


**Rozpory**
- **Název stránky „Rozcestník profilu uchazeče“ vs. screenshoty:** obr. 1 je dashboard „Můj účet“, obr. 2–4 jsou „Pracovní profil“ – žádná obrazovka s názvem „Profil uchazeče“ ani „Rozcestník profilu uchazeče“.
- **Text vs. obrázky:** text zmiňuje „seznam dovedností, blok Přizpůsobte si priority a tlačítko Dokončit profil“ a pruh „Vytvořte si profil“ – na žádném screenshotu nejsou.
- **Počty v dashboardu:** text říká, že Uložené nabídky mají „5 nových nabídek“; screenshot má 5 nových nabídek u ActiAgenta a Uložené nabídky 25 nabídek; text vynechává dlaždici Nastavení Účtu a nezmiňuje oranžový Pracovní profil s `??????`.
- **Význam barev pruhů:** text jen říká červený = neúplný, oranžový = varování před dokončením, bez pruhu = bez varování. Není jasné, zda jde o 3 různé stavy téhož uživatele v čase, nebo varianty designu (mockupy). Obr. 3 a 4 mají „Zde si vytvoříte nový email“ (zřejmě copy-paste chyba, správně asi „nový profil“/„novou požadovanou práci“).
- **Jak se má profil „dokončit“** (které sekce, validace, míra dokončení) není na této stránce popsáno; odkaz na `Profil uchazeče` je jen v Související.
- Chybí popis chování tlačítek `Životopis`, `Náhled profilu`, `Upravit` a `Odhlásit se` (kam přesně vedou).
- Není popsáno, co zobrazí dlaždice ActiAgent (5 nových nabídek) a zda je badge počítadlo nepřečtených/nových položek.


## Profil uchazeče (`public/muj-ucet-oX5/profil-uchazece`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/profil-uchazece · důvěryhodnost: nízká (stránka je zjevně neúplný koncept – obsahuje `!!DOPLNIT!!`, nemá žádný obrázek ani popis sekcí; jediné použitelné je obecné behaviorální tvrzení)

**Shrnutí**
Rozcestníková/přehledová stránka **Profil uchazeče** má popisovat dovednosti, priority a míru dokončení profilu uchazeče. Účelem profilu je řídit relevanci zobrazovaných nabídek; nedokončený profil snižuje přesnost doporučení. Konkrétní obrazovka, sekce ani interakce nejsou v zadání doloženy.


**Uživatelský průběh**
1. Přihlášený uchazeč otevře **Profil uchazeče** (zřejmě z účtu / rozcestníku) → systém zobrazí jeho profil (dovednosti, priority, míra dokončení) → konkrétní obsah neznámý (nedoloženo).
2. Uchazeč doplní/upraví profil → systém přepočítá míru dokončení → přesnější doporučení nabídek (obecné pravidlo z textu, bez kroků UI).
3. Ostatní větve (validace, chybové stavy, modaly) nejsou popsány.


**Pravidla**
- Profil určuje, jak relevantní nabídky se uchazeči zobrazují.
- Nedokončený profil snižuje přesnost doporučení.
- Další pravidla/validace nejsou známa.


**Rozpory**
- Stránka je explicitně nedodělaná: `!!DOPLNIT!! Chybí obrazový podklad samostatné stránky profilu a popis jednotlivých sekcí (dovednosti, priority, historie).`
- Není jasné, zda je „Profil uchazeče“ samostatná obrazovka, nebo jen jiný název pro „Pracovní profil“ zobrazený na screenshotech stránky Rozcestník profilu uchazeče.
- Není znám žádný layout, pole, validace, stavy ani propojení na editaci.
- Není popsán vztah mezi „profilem uchazeče“, „pracovním profilem“, „dovednostmi“, „prioritami“ a „mírou dokončení“ (doporučuje se sladit s knihou Můj účet / Odpověď).


## FAQ (`public/napoveda-a-faq/faq`)

- URL: https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/faq · důvěryhodnost: nízká (jde o automaticky generovaný „screen-spec“ z Balsamiq mockupu bez dostupného textu i bez obrázku; obsah obrazovky je jen odhadovaný, stránka sama přiznává otevřené otázky)

**Shrnutí**
Stránka má specifikovat obrazovku **FAQ / nápovědy** v portálu ActiJobs (časté dotazy). Reálný text dokumentu ani popis mockupu „New Mockup 1“ ale chybí, takže konkrétní obsah, komponenty a chování nelze ověřit. Jde o screen-spec aktuálního stavu (stav: current, zdroj: bmpr / Balsamiq) bez PDF stran a bez obrázků.


**Uživatelský průběh**
1. Uživatel otevře **FAQ / nápovědu** → systém zobrazí nadpis stránky a seznam dotazů a odpovědí (pravděpodobně) → uživatel čte odpovědi.
2. (Pravděpodobné, neověřené) Uživatel zadá dotaz do vyhledávání v nápovědě → systém filtruje dotazy/odpovědě → zobrazí výsledky.
3. Stavy `empty` / `loading` / `error`: při načítání, bez výsledků, při chybě – konkrétní reakce systému nejsou specifikovány.
4. Validace, modaly, větve pro nepřihlášeného vs. přihlášeného: nejsou popsány.


**Pravidla**
- Žádná business pravidla nejsou v zadání dostupná (text dokumentu chybí).
- Není znám zdroj dat dotazů (statický obsah vs. CMS).


**Rozpory**
- Dossier sám uvádí: „Chybí text dokumentu i popis mockupu New Mockup 1 – nelze ověřit konkrétní komponenty.“
- Není jasné, zda FAQ obsahuje vyhledávání, filtrování nebo kategorie.
- Není znám zdroj dat dotazů (statický obsah vs. CMS).
- Komponenty jsou označeny jen pravděpodobnostmi (40 %) – nelze je brát jako potvrzené UI.
- Není znám vztah mezi stránkou „FAQ“ a stránkou „Nápověda“ (ta řeší ceník/ActiBony) – možná dvě různé části jedné nápovědní sekce.
- Chybí popis stavů empty/loading/error a veškerá oprávnění.


## Nápověda (`public/napoveda-a-faq/napoveda`)

- URL: https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/napoveda · důvěryhodnost: nízká–střední (jde o Balsamiq mockup s lorem ipsum a opakovanými panely; text dossieru je automatické AI shrnutí, místy si protiřečí se screenshotem – např. chybí tarif TRIO, „každá inzerce zdarma je topována“ neodpovídá tabulce, částky/počty jsou v textu pomíchané)

**Shrnutí**
Obrazovka **Nápověda** k ActiBonům a členstvím portálu ActiJobs, jejíž hlavní částí je **Ceník ročního členství**. Mockup (obr. 1, „New Mockup 2“) ukazuje srovnávací tabulku tarifů MINI, STANDARD, PLUS, PREMIUM pro segment „Firmy a agentury“ / „Nonprofit“ a k ní připojené textové panely s vysvětlením „Inzerce zdarma v rámci členství“, „Postup“, „Možnosti“, „Nápověda“ a „Příklad“. Slouží uživateli k pochopení benefitů členství a kreditů ActiBony.


**Uživatelský průběh**
1. Uživatel otevře **Nápověda / Ceník ročního členství** → systém zobrazí srovnávací tabulku tarifů (MINI, STANDARD, PLUS, PREMIUM) pro zvolený segment (obr. 1).
2. Uživatel přepne segment `Firmy a agentury` ↔ `Nonprofit` → systém přepne zobrazení tabulky/cen pro danou kategorii (na mockupu je vybraný Nonprofit s popisem a odkazem Zobrazit více; chování přepnutí není na obrázku doslova zachyceno).
3. Uživatel klikne na `Zobrazit více` u kategorie Nonprofit → pravděpodobně rozbalení dalšího popisu kategorie (chování není popsáno).
4. Uživatel čte sekce `Postup`, `Možnosti`, `Nápověda`, `Příklad` vysvětlující ActiBony a inzerci zdarma.
5. Uživatel klikne na `Přehled` (tlačítko v hlavičce ceníku) → přechod na přehled (cíl není na stránce specifikován).
6. Validace ani chybové stavy nejsou popsány (dossier uvádí stavy empty/loading/error jen obecně, bez detailu).


**Pravidla**
- ActiBony jsou kredity, za které lze zvýraznit a zvýhodnit inzerci nebo zakoupit příplatkové služby.
- Členství TRIO poskytuje 3 000 ActiBonů (dle textu, ale TRIO není sloupec v tabulce na screenshotu).
- Roční členství má platnost 365 dní.
- Sleva na zvýraznění a zvýhodnění inzerce dle tarifu (text uvádí např. 20 %, 50 %; tabulka na screenshotu ukazuje 50 % jen u PREMIUM; −20 % je sleva z ceny 19 999 → 15 999 Kč u PREMIUM).
- **Text:** „Každá inzerce zdarma je topována“ – na screenshotu je `Každá inzerce zdarma je topována` splněna jen u PREMIUM (`4×`), u ostatních je `○`. Rozpor.
- Kategorie Nonprofit je pro úřady, ministerstva, státní školy, státní podniky, neziskové organizace.
- Každá inzerce zdarma je vystavena 30 dní.
- Počet inzercí zdarma: MINI „Souběžně 5×“, STANDARD/PLUS/PREMIUM „Neomezeně“.
- Inzerce Zdarma v rámci členství: MINI/STANDARD/PLUS „BRONZE“, PREMIUM „SILVER“ (štítky úrovní).
- ActiBony: MINI `○`, STANDARD `○`, PLUS `6 000`, PREMIUM `30 000`.
- Kontaktní osoba (uživatelský účet): 5× / 10× / 30× / 50×.


**Rozpory**
- Dossier sám uvádí: „Nejsou zřejmé konkrétní hodnoty u některých řádků tabulky (číselné údaje bez popisků)“; „Chybí rozlišení, které sloupce patří kterému tarifu“; „Není jasné chování tlačítka Zobrazit více“; „Chybí informace o validaci/chybových stavech“.
- **TRIO** je v textu i v pravých panelech, ale chybí jako sloupec v ceníku (MINI/STANDARD/PLUS/PREMIUM). Je TRIO jiný produkt, starší název, nebo další tarif?
- **Topování zdarma inzerce:** text „každá inzerce zdarma je topována“ vs. tabulka jen `4×` u PREMIUM.
- **Symboly ○:** není vysvětleno, zda znamenají „neobsahuje“ nebo jen nevyplněný mockup; u některých řádků (Profil zaměstnavatele, Logo, Významný zaměstnavatel, Značky, Správa inzerátů) jsou ○ ve všech sloupcích, což nedává smysl.
- **Opakované panely vpravo** (3× stejný obsah) – není jasné, zda jde o varianty layoutu, různé stavy nebo duplicitní Balsamiq artboardy; který je platný?
- Mockup 1 (texty v dossieru) není jako obrázek – chybí jeho vzhled.
- Nejsou popsány stavy empty/loading/error, oprávnění ani navigační cíle tlačítek `Přehled` a `Zobrazit více`.
- Odlišná terminologie: „Inzerce Zdarma v rámci členství: BRONZE/SILVER“ vs. text „Každá inzerce zdarma je topována“ – vztah úrovní BRONZE/SILVER k topování není popsán.


## Projít celý systém a udělat nápovědy kromě ceníku a tiketů (`public/napoveda-a-faq/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu`)

- URL: https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu · důvěryhodnost: vysoká co do obsahu stránky (je krátká a jednoznačná), ale **nízká jako produktová specifikace** – nejde o obrazovku aplikace, nýbrž o interní úkolový záznam bez popisu, bez obrazovky a bez uživatelského chování

**Shrnutí**
Toto není obrazovka aplikace ActiJobs, ale interní úkol/issue: „Projít celý systém a udělat nápovědy kromě ceníku a tiketů“ z projektu **ActiJobs / Lukáš úkoly**, stav **otevřeno**, bez popisu, migrováno z Vikunji (task ID 178). Z produktového hlediska pouze naznačuje, že v systému mají být doplněny nápovědy napříč systémem s výjimkou ceníku a tiketů.


**Uživatelský průběh**
- Není uživatelský průběh aplikace. Jediný „tok“ je interní úkolový stav: `otevřeno` (založeno migrací z Vikunji, task ID 178), bez dalších kroků.
- Z názvu lze odvodit budoucí pracovní náplň: projít celý systém a vytvořit nápovědy ke všem částem kromě ceníku a tiketů (bez dalších detailů).


**Pravidla**
- Žádná business pravidla.
- Z názvu vyplývá rozsah: nápovědy se mají udělat pro celý systém **kromě ceníku a tiketů** (ceník a tikety jsou vyjmuty – pravděpodobně mají vlastní nápovědu nebo se neřeší).


**Rozpory**
- Není to produktová specifikace – chybí popis, rozsah jednotlivých nápověd, forma (tooltip, modální okno, stránka, text v UI) i cílové obrazovky.
- Není známo, co přesně znamená „kromě ceníku a tiketů“ (které moduly jsou vynechané a proč).
- Není jasné, zda úkol patří do produktové dokumentace ActiJobs (shelf public), nebo jde o omylem zařazený interní task.
- Chybí jakýkoli termín, zodpovědná osoba nebo odkaz na tiket.
