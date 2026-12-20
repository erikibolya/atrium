# Rozpory, nejasnosti a chybějící podklady

Souhrn všech `Rozpory a otevřené otázky` z poznámek jednotlivých stránek. Slouží jako rozhodovací list před implementací.


## ActiJobs Public — Registrace

- **ID:** `public/registrace-a-prihlaseni-0wt/registrace` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/registrace
- Text: checkbox „potvrzením obchodních podmínek“ vs. screenshot „Souhlasím s obchodníma podmínkama“; screenshot navíc ukazuje zaškrtnutý stav.
- 6místný kód a výběr způsobu verifikace nejsou na žádném screenshotu – pouze poznámka pro vývoj; otázka, zda je to už implementované, nebo budoucí požadavek.
- Stránka „potvrzení účtu a výběr kam přejít“ není vyfocená; odkazuje na „dokončení firemní registrace“, což je mimo tento batch.
- Placeholder e-mailu v registraci není na screenshotu vidět (na přihlášení ano).
- Nejsou vidět validační chybové stavy (prázdné pole, neshoda hesel, neplatný e-mail, nezaškrtnutý souhlas).


## ActiJobs Public — Přihlášení

- **ID:** `public/registrace-a-prihlaseni-0wt/prihlaseni` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/prihlaseni
- Text uvádí volbu „Zapamatovat si mě“, screenshot ukazuje „Zůstat přihlášen/a“ – pravděpodobně novější UI/screenshot než text.
- Placeholder pole „Heslo“ je na screenshotu chybně „napište váš email“ (stejný jako e-mail).
- Chybí screenshot stavů: chyba validace, zapomenuté heslo, social login flow, návrat po přihlášení.
- Text říká „vlevo přehled výhod účtu“ – nadpis vlevo je „Přihlášení uchazeče“.
- V patičce přihlášení chybí tlačítko „Pro firmy“, které je na screenshotu registrace – možná nekonzistence mockupů.


## ActiJobs Public — Home

- **ID:** `public/home/home` · **URL:** https://bookstack.vpn.actijobs.com/books/home/page/home
- ActiAgent badge: text „počet nových nabídek od agenta“ vs. screenshot „0 nabídek“ (šedý neutrální badge) – není jasné, zda jde o celkový počet nabídek agenta, nebo nové nabídky.
- Text: „V hlavičce jméno uživatele místo tlačítek Přihlášení a Pro firmy“ – screenshot potvrzuje jméno + hamburger, ale neřeší, kde je přístup „Pro firmy“ pro přihlášeného.
- Mockup nekonzistence: karta „Sekretářka v ZD Pelhřimov“ má firmu „ZD Velký Rybník v.o.s“ (r různé), nečitelná loga (RWE místo Pelhřimov?), v přihlášeném screenshotu jen 3 karty místo 6; překlepy „Pělhřimov“ x „Pelhřimov“, „Okres kolín“.
- Text zmiňuje „klik na hvězdičku uloží nabídku (po přihlášení)“ – není vyfocen stav před/po přihlášení ani potvrzení uložení.
- Chybí obrazovky: detail nabídky, výpis nabídek, výpis zaměstnavatele, menu uživatele.
- Počet nabídek v hero (62 464) vs. v modalu (236 514) vs. patička stavů (56 253) – mockupová data.


## ActiJobs Public — Default

- **ID:** `public/hledani/default` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/default
- Ukázkové počty nabídek se liší mezi stránkami (236 514 zde, 56 253 na stránce Stavy tlačítek, 62 464 na Home) – mockupová data.
- V textu stránky je uvedeno „v patičce tlačítko Uložit hledání a primární tlačítko s počtem nabídek“, ale aktivita/disabled stav „Uložit hledání“ je detailněji na stránce Stavy tlačítek v patce okna.
- Není vyfocený stav „načítání počtu“ (disabled primární tlačítko během přepočtu) ani chybový stav serveru.
- Otázka: je sekce „Mzda a úvazek“ accordion (na screenshotu vypadá jako šedý nadpis nad obsahem)? Text mluví o sekcích, které se rozbalí klikem.
- Popisek prvního pole: na této stránce „- Vyberte profese nebo obory -“, na stránce Jakou hledám práci „Profese a obory“ – drobná nekonzistence mockupů.


## ActiJobs Public — Jakou hledám práci

- **ID:** `public/hledani/jakou-hledam-praci` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/jakou-hledam-praci
- Rozdíl mezi „výběrem profese“ (checkboxy u konkrétních profesí, obr. 7–10) a „výběrem oboru/kategorie“ (checkbox u celé kategorie v seznamu, obr. 11–13) není v textu vysvětlen; screenshoty jsou téměř identické.
- Počty: text přiznává, že mockup má všude (75); obr. 9 vs. 10 mění počet u Dispečera silniční dopravy z (0) na (5).
- Překlepy: „Dipečer lodní dopravy“ (obr. 8), „Znalost cizých jazyků“ (v textu poznámek, na obrázcích není), „Dozorčí přepravy/depa“ s popiskem „Depař“ vs. „alias Depař“.
- Text poznámky: „Inzerent vs Firma – v prázdném stavu + Inzerent, ve vyplněném + Firma; sjednotit“ a „Štítky bez popisků“ – potvrzeno obr. 1 vs. 2.
- Text poznámky o pořadí štítků: „u hodnot Burger King a Stravenky není vidět, který je inzerent a který klíčové slovo (pořadí odpovídá tlačítkům vpravo)“ – na obr. 2 jsou štítky Burger King, Stravenky a tlačítka „+ Klíčové slovo“, „+ Firma“; podle textu je Burger King inzerent/firma a Stravenky klíčové slovo, tedy pořadí štítků neodpovídá pořadí tlačítek – nejasné.
- Chybí stav, jak vypadá „Poslední hledání“ po odebrání položky, a chování při zaškrtnutí „Vybrat celou kategorii“ (rozbalení všech/částečné).
- Chybí ukázka vícenásobného výběru (badge > 1).


## ActiJobs Public — Inzerenti a klíčové slovo

- **ID:** `public/hledani/inzerenti-a-klicove-slovo` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/inzerenti-a-klicove-slovo
- + Inzerent (prázdný stav) vs. + Firma (vyplněný stav), dialog se jmenuje „Inzerenti“ – text sám označuje jako nekonzistenci k sjednocení.
- Výsledky pro „Trad“ obsahují položky KFC, které hledanému výrazu neodpovídají (vzorová data); položka Trade form s.r.o. má počet (0), přesto se zobrazuje.
- Text poznámky zmiňuje skrytý text „Znalost cizých jazyků“ v podkladech, který se v exportu nezobrazuje – na screenshotu není.
- Není jasné, zda klik na výsledek dialog zavře okamžitě, nebo je potřeba potvrzení (text říká „vybraný inzerent se zobrazí jako štítek v sekci“).
- Chybí chování při výběru „Značka - všichni inzerenti“ vs. konkrétní firma/pobočka (filtrování nabídek podle značky/firmy/pobočky) a maximální počet výsledků.
- Chybí validace klíčového slova (prázdné, příliš dlouhé, duplicitní).


## ActiJobs Public — Kde hledám práci

- **ID:** `public/hledani/kde-hledam-praci` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/kde-hledam-praci
- Placeholder prázdného pole: text „placeholder pro obec nebo město“ vs. screenshot „Z domova, obce, okresy a kraje“ + chybný podtext „např. Administrativa, Kuchař, Technik ve slévárenství ...“ (copy z profesí).
- Příklad vyplněné lokality: text „Velký rybník“ vs. screenshot „České Budějovice“, „Písek“ + okolí „+ 20 Km“.
- Dialog výběru: text „Celá Česká republika, Praha a okolí, jednotlivými kraji a Zahraničí“ vs. screenshot „Podle vaší polohy, Práce z domova, Práce v zahraničí“ + kraje; chybí „Celá Česká republika“ a „Praha a okolí“.
- Text u seznamu krajů tvrdí počty nabídek, screenshot je nemá.
- Varovné okno: text cituje „Změnili jste všechny filtry a rádi byste přidali 'Práce z domova'…“ vs. screenshot „Odebrání přidaných lokalit: Pokud si přejete přidat "Práce z domova" budou odebrány před tím přidané lokality.“
- Obr. 3 má alt „nabídka lokalit“, ale ukazuje vybranou položku Práce z domova.
- Není vyfocený výběr obce/okresu po rozkliknutí kraje s reálnými daty ani „Práce v zahraničí“.
- Otázka: lze kombinovat více lokalit najednou (obr. 2 ano – České Budějovice + Písek) a různé okolí pro každou; co se stane při stejném kraji/obci.


## ActiJobs Public — Další filtry

- **ID:** `public/hledani/dalsi-filtry` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/dalsi-filtry
- Název filtru: chip a hodnota „Vhodné pro“ vs. titulek dialogu „Práce vhodná i pro“.
- Text u Smluvního vztahu uvádí „pracovní poměr, dohoda, OSVČ a další“ vs. screenshot labely „Pracovní smlouva“, „IČO/Živnostenský list“, „Dohoda“.
- Ve vyplněném stavu (obr. 2) nejsou vidět žádná zbývající „+“ tlačítka pro přidání dalších hodnot v rámci stejné skupiny (jen štítky s „×“); v default modalu (dec4ad) je „+ Typ inzerenta“ chip i vedle již zobrazených rozbalených skupin? (Na stránce Vyplněné + Uložený agent je „+ Typ inzerenta“ chip vidět pod Vyplněnými skupinami.) Otázka, zda lze přidávat hodnoty do již existující skupiny.
- Není vyfocen stav po odebrání posledního štítku (návrat k chips) ani kombinace více hodnot v jednom filtru (kromě Vhodné pro).
- Nejsou popsány limity počtu voleb ani chování při nezaškrtnuté žádné hodnotě + Hotovo.
- Pořadí/design: v default modalu (default stránka) jsou všechny 4 jako chips; na této stránce je default řádek bez okolního modalu (výřez).


## ActiJobs Public — Stavy tlačítek v patce okna

- **ID:** `public/hledani/stavy-tlacitek-v-patce-okna` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/stavy-tlacitek-v-patce-okna
- Počty jsou vzorové a liší se od default screenshotu (236 514) i Home (62 464).
- Není vysvětleno, jak se uživatel dostane do stavu „lokalita nevybraná, hledání podle okolí“ (pravděpodobně zvolený režim „Zobrazit nabídky v okolí“ bez lokality / po odebrání lokality) – otevřená otázka.
- Ikona tlačítka ActiAgent je na výřezech malá/nečitelná (vypadá jako obálka), na screenshotu Vyplněné + Uložený agent má tlačítko „ActiAgent“ ikonu fajfky – drobná nekonzistence mockupů.
- Otázka, zda je klik na „ActiAgent“ při shodě stejný pro přihlášeného i nepřihlášeného (u nepřihlášeného pravděpodobně login).


## ActiJobs Public — Vyplněné + Uložený agent

- **ID:** `public/hledani/vyplnene-ulozeny-agent` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/vyplnene-ulozeny-agent
- Screenshot obsahuje dvakrát nadpis „Jakou hledám práci“ (jednou s prázdným inputem Profese a obory, podruhé se štítky) – pravděpodobně slepený mockup / chyba designu; text to nezmiňuje.
- Text odkazuje na stránky „Modální okno uloženého agenta“ a „Stavy tlačítek v patičce okna“; samotné okno nastavení agenta na této stránce není vyfoceno.
- Není vyfocen přechod (stav před potvrzením shody – serverové ověření, loading) ani návrat k „Uložit hledání“ po změně filtru.
- Otázka, zda se „ActiAgent“ tlačítko zobrazí i nepřihlášenému (nemá uložené agenty) – text řeší jen přihlášeného.
- Počet 236 514 je vzorový.


## ActiJobs Public — Uložit hledání - Přihlášený

- **ID:** `public/hledani/ulozit-hledani-prihlaseny` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-prihlaseny
- Název dialogu: text „Nastavení ActiAgenta“ vs. screenshot „Uložit ActiAgenta“.
- Tlačítka: text „Uložit / Přenastavit agenta“ vs. screenshot jen „Uložit“ (a „Zrušit“); stav „Přenastavit agenta“ není vyfocen.
- Editovatelnost názvu: text tvrdí „název se generuje z vybraných profesí a lze ho upravit“; na screenshotu je název jen tučný text bez viditelného inputu (možná contenteditable / klikací editace – není prokázáno).
- Frekvence upozornění: text „volba frekvence upozornění“; screenshot ukazuje jen dvě volby (jednou denně / nezasílat) – chybí další možné frekvence.
- Není vyfocen dialog pro nepřihlášeného uživatele (stránka Uložit hledání – nepřihlášený) ani potvrzení/Toast po uložení, ani chybový stav (nepřihlášený, limit agentů).


## ActiJobs Public — Uložit hledání - Nepřihlášený

- **ID:** `public/hledani/ulozit-hledani-neprihlaseny` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-neprihlaseny
- Placeholder u pole „Heslo *“ zní „napište váš email“ – pravděpodobně chyba návrhu; není jasné, zda je to jen v mockupu, nebo i v implementaci.
- Text říká „případnost poskytovatelé“; screenshot konkrétně ukazuje Facebook, Google, LinkedIn.
- Chybí obrazová dokumentace kroků 2 (registrace, e-mailový kód, okno uložení agenta) a přepnutí na nastavení ActiAgenta.
- Není popsáno, jaké chybové stavy vznikají při neúspěšném přihlášení/registraci a jak funguje „Zapomenuté heslo“.
- Není uvedeno, na kterém konkrétním tlačítku „Uložit hledání“ v nepřihlášeném výpisu se akce spouští (na výpisu pro přihlášené je „Uložit hledání“ pin tlačítko; pro nepřihlášené není v této sadě screenshot).


## ActiJobs Public — Modální okno uloženého agenta

- **ID:** `public/hledani/modalni-okno-ulozeneho-agenta` · **URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/modalni-okno-ulozeneho-agenta
- **Tlačítko:** text i seznam akcí říkají „Přenastavit agenta“; na obou screenshotech je „Ponechat agenta“.
- **Význam „Přenastavit agenta → uloží aktuální filtry do agenta“:** modal na screenshotech neobsahuje žádný výběr filtrů, jen upozornění; není jasné, zda „Ponechat agenta“ znamená jen uložit volbu upozornění, nebo přepsat filtry agenta aktuálními.
- **Alt popisky obrázků prohozené:** obr. 1 (alt „Nastavení ActiAgenta“) má „Nezasílat“, obr. 2 (alt „…bez upozornění“) má „Zasílat jednou denně“.
- Chybí potvrzení před nevratným smazáním (na screenshotech žádný confirm dialog).
- Text „Změna volby upozornění → projeví se po uložení“ – není explicitně řečeno, které tlačítko je „uložení“; podle UI jde pravděpodobně o „Ponechat agenta“.


## ActiJobs Public — Výpis

- **ID:** `public/nabidky/vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis
- **Obr. 1/2 vs text:** text u stavů popisuje karty, filtry, řazení a hvězdičku, ale obr. 1/2 jsou jen výřezy hlavičky hledání.
- **Obr. 4 vs text:** text „další varianta výpisu s filtry nahoře a stránkováním“ – obrázek je jen tlačítko „Uložit hledání“.
- **Obr. 9 vs text:** text „prázdný stav s vysvětlením a doporučením upravit filtry“ – screenshot nabízí „Uložit hledání jako ActiAgenta“ + „Nabídky v okolí“.
- **Obr. 11 vs text:** text „možnost jednotlivé parametry odebrat“ – na screenshotu nejsou žádné samostatné odebratelné štítky, jen textový souhrn parametrů.
- **Hvězda u nepřihlášeného (obr. 3):** 2. karta má plnou teal hvězdu, ačkoli header je nepřihlášený – nesoulad s pravidlem „hvězdička vyzývá k přihlášení“.
- **Aktuální stav agenta:** v hlavičce obr. 7/8 je „✉ Actiagent“ (notifikace zapnutá) a text „Je zapnuto upozornění na email.“; obr. 12 „✓ Actiagent“ je popsaný jako „uložený agent“ bez notifikace – text to dostatečně nerozlišuje.
- **Label řazení:** „podle agenta“ je malé „p“, ostatní „Podle …“.
- **Placeholder data:** „Velké mezíříčí“, „,řčo“, „Od 25 000,Kč“ v hlavičce parametrů – zřejmě testovací data, ne standardní formát.
- **Počty:** různé badge zvonku (10 / 24 / 64) a počty nabídek (35 697 vs 357 vs 3) napříč screenshoty – jde o různé stavy/testovací data.


## ActiJobs Public — Výběr z ActiAgenta

- **ID:** `public/nabidky/vyber-z-actiagenta` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/vyber-z-actiagenta
- Text mluví o „Zobrazit v okně ActiAgenta“; na screenshotu je jen výsledný výpis s tlačítkem „✓ Actiagent“ a odkazem „Zobrazit ActiAgenty >“. Přesná podoba a umístění tlačítka „Zobrazit“ nejsou doloženy (pravděpodobně v modálu „ActiAgenti“ / na stránce ActiAgenti).
- Počet „35 697 nabídek“ je shodný s výchozím výpisem „Všechny nabídky práce“ (obr. 3 na stránce Výpis) – není jasné, zda byly filtry agenta v screenshotu skutečně aplikované, nebo jde jen o demo data.
- Řádek parametrů obsahuje zjevně testovací text („Velké mezíříčí“, „Od 25 000,Kč“, „,řčo“) – nelze z něj odvodit standardní formátování parametrů.
- Karta „Řidič nákladního vozu“ má vyplněnou teal hvězdu – odpovídá uložené nabídce přihlášeného uživatele.


## ActiJobs Public — Stavy - Typ práce a kde se práce vykonává

- **ID:** `public/nabidky/stavy-typ-prace-a-kde-se-prace-vykonava` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/stavy-typ-prace-a-kde-se-prace-vykonava
- **Zásadní rozpor text vs screenshoty:** text popisuje štítky filtrů nad výpisem („Typ práce: …“, „Lokalita: …“, „Místo pracoviště: Praha“, „Vzdálenost 10/50 km“, „Vhodné pro“); screenshoty ukazují řádky detailu nabídky s jinými labely i hodnotami („Typ a místo výkonu práce“, „Lokality výkonu práce“, „Výjezdní místo/Pobočka/Kancelář“, „Práce na stálém pracovišti“, „Částečně z domova/online“, „Částečně vyžaduje cestování“).
- Nadpisy stavů („Práce v květině a na zahradě, Hradec Králové“, „Kombinace typu práce a místa pracoviště“) neodpovídají obsahu přiřazených obrázků.
- Pravděpodobně jde o starší screenshoty vs novější text (nebo naopak); nelze rozhodnout, která verze je aktuální.
- Text zmiňuje „doplňkové parametry vhodnosti“ a „Vhodné pro“ – na screenshotech není žádný takový prvek.
- Chybí vysvětlení, co přesně je „Typ práce“ vs „Typ a místo výkonu práce“ (dva podobné labely na různých obrazovkách).


## ActiJobs Public — Detail - v modálním okně

- **ID:** `public/nabidky/detail-v-modalnim-okne` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-v-modalnim-okne
- **Text vs screenshot:** text říká „označení významný zaměstnavatel“, štítek na screenshotu je „Významný inzerent“ (stejně na stránce Detail na stránce).
- **Inzerent v demo datech:** obr. 1 a 3 mají „KFC / Amrest a.s.“, obr. 2 „KFC / GARANT TRADING INVESTMENTS Ltd…“ – nekonzistentní testovací data.
- **History hláška:** obr. 2 „Na tuto nabídku jste odpověděl/a 15.03.2023“ vs obr. 1/3 „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“; není vysvětleno, kdy která nastane (očividně podle historie uživatele).
- **Duplicitní benefity:** „13.plat“ a „Auto i pro soukromé účely“ jsou na screenshotu v obou sloupcích.
- **Stav do 30 dnů:** text říká „s možností zobrazit další nabídky“; na obr. 3 je jen navigace Předchozí/Další (bez tlačítka „Přejít na výpis nabídek“, to je až v obr. 4). Není jasné, zda banner v obr. 3 má odkaz na výpis (na rozdíl od Detailu na stránce, kde banner odkaz „Přejít na výpis nabídek“ obsahuje).
- Není popsáno, co dělá „Odpovědět“ (formulář? přihlášení? e-mail?).


## ActiJobs Public — Detail - na stránce

- **ID:** `public/nabidky/detail-na-strance` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-na-strance
- **Označení:** text/alt „významný zaměstnavatel“ vs štítek na screenshotu „Významný inzerent“.
- **Obr. 2:** alt říká „logo a významný zaměstnavatel“, ale na obrázku chybí štítek „Významný inzerent“ (je jen „Přímý zaměstnavatel“ + tip/Horká nabídka); na obr. 3 je „Významný inzerent“ přítomen.
- **Hlavička:** obr. 3/4 mají přihlášeného uživatele bez zvonku (jen hamburger + jméno) – není vysvětleno, proč na rozdíl od výpisu chybí zvonek.
- **HTTP statusy:** text říká „správný HTTP status“, ale neuvádí konkrétní kódy (pravděpodobně 410/404 pro po 30 dnech, 200/410 pro do 30 dnů – nejasné).
- **Useknuté screenshoty:** obr. 1/2 nezobrazují spodní polovinu karty (Benefity, Popis, Inzerent a kontakt nejsou vidět) – potvrzeno jen z modálního okna / obr. 3.
- Na rozdíl od modalu nejsou na stránce vidět tlačítka „Předchozí/Další“, „…“, „Další nabídky inzerenta“ (jsou specifická pro modal).


## ActiJobs Public — Modální okno - Telefoní kontakt

- **ID:** `public/nabidky/modalni-okno-telefoni-kontakt` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-telefoni-kontakt
- Příklad poznámky v textu „Volejte ve všední dny od 9:00 do 17:00“ vs screenshot „od 9:30 do 17:00“ – jde jen o příklad, ale pro věrnou vizualizaci použít hodnotu ze screenshotu.
- Název modalu je „Telefoní kontakt“ (stejný překlep v textu i screenshotu) – ponechat přesně.
- Není popsán přesný mechanismus „anonymního requestu“ (jak se kontakt načítá – AJAX/endpoint až po otevření) – pouze poznámka pro vývoj.
- Text nezmiňuje chevron „>“ u telefonu ani tlačítko ×, na screenshotu jsou.
- Není určeno, zda se modal otevírá i z jiného místa než „Zavolat“ v detailu (např. přímo z karty).


## ActiJobs Public — Modální okno - Možnosti

- **ID:** `public/nabidky/modalni-okno-moznosti` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-moznosti
- Text „WhatsApp“ vs screenshot „Whatsapp“.
- Text neupřesňuje, kde přesně tlačítko „…“ je; podle screenshotů detailu v modálním okně je vpravo dole vedle hvězdy (za tlačítkem „Další nabídky inzerenta“).
- Není uvedeno, zda je tlačítko „…“ dostupné i na samostatné stránce detailu (na dostupných screenshotech Detailu na stránce není vidět).
- Není řečeno, zda se „Stáhnout nabídku“ chová stejně pro přihlášené i nepřihlášené (PDF print nabídky).


## ActiJobs Public — Modální okno - Sdílení nabídky

- **ID:** `public/nabidky/modalni-okno-sdileni-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-sdileni-nabidky
- Text vs screenshot labely: „Sdílet na Instagramu“ vs „Sdílet na Instagram“; „Sdílet na LinkedInu“ vs „Sdílet na Linkedin“; „Sdílet na WhatsAppu“ vs „Sdílet na Whats up“.
- Není popsáno, jak technicky probíhá sdílení na Instagram (web nemá přímé share API) – může být jen obecný odkaz; zadání neřeší.
- Není uvedeno, zda „Kopírovat odkaz“ zobrazí potvrzení (toast) – na screenshotu není.
- Text nezmiňuje tlačítko ×, na screenshotu je.


## ActiJobs Public — Modální okno - Nahlásit nabídku

- **ID:** `public/nabidky/modalni-okno-nahlasit-nabidku` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-nahlasit-nabidku
- Placeholder v Kroku 1 „Např. Vulgární slovo“ vs popis v souhrnu „Vulgární text“ – jen ilustrační hodnoty, ne rozpor v logice.
- Krok 1 má v screenshotu předvybraný „Nevhodný obsah“ – není jasné, zda je to výchozí volba, nebo jen stav po výběru uživatelem.
- Chybí chybová hláška/validační UI pro prázdný Popis (text jen říká, že je povinný).
- Není vysvětleno, zda „×“ v Kroku 1/2/3 zavře modal bez uložení, ani zda „Zpět“ v Kroku 2 zachová vyplněné hodnoty.
- Text neuvádí podtitul „Souhrn“ v hlavičce Kroku 2 ani fajfku v kruhu v Kroku 3 – doplněno screenshotem.
- Není popsáno, co se děje, když uživatel klikne „Nahlásit“ a odeslání selže (chybový stav).


## ActiJobs Public — Detail inzerenta

- **ID:** `public/nabidky/detail-inzerenta` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta
- Text uvádí záložky `Nabídky` a `O inzerentovi` (a v sekci O inzerentovi mluví o „záložce Kontakt“); na obou screenech jsou záložky pojmenované `Nabídky` a `Kontakt` (pravděpodobně starší screenshot vs. novější text).
- Text tvrdí, že na stránce je tlačítko `Načíst další` pro stránkování; na žádném screenshotu není vidět (stránka je vyfocena jen po 3. kartu nabídky, pod ní už jen prázdné místo a patička).
- Text v hlavičce zmiňuje „IČO“, ale hlavička na obrázcích IČO neobsahuje – IČ/DIČ jsou až v tabu Kontakt.
- Text popisuje „seznam nabídek“, ale nepopisuje odznaky (`tip`, `Horká nabídka`, `Přidáno dnes`), hvězdu oblíbenosti ani řádek „Vyžaduje cestování“; ty jsou jen na obrázcích.
- Název firmy je nekonzistentní: obr. 1 `KFC` / `Celta corporation a.s.`, obr. 2 `Amrest a.s.` (a v hlavičce obr. 2 `Amrest a.s.`); v `detail-odpovedi` je `Amrest a.s.` s dvojím „r“.
- Není vysvětleno, co dělá hvězda (oblíbená nabídka?) a zda vyžaduje přihlášení.
- Chybí popis, jak se načte další stránka nabídek a kolik nabídek je na stránce.


## ActiJobs Public — Výpis inzerentů (upgrade)

- **ID:** `public/nabidky/vypis-inzerentu-upgrade` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis-inzerentu-upgrade
- Explicitní `!!DOPLNIT!! Chybí zadání i obrazový podklad nového výpisu.`
- Není popsán současný stav výpisu inzerentů – nelze modelovat ani starou, ani novou obrazovku.
- Neznámé jsou filtry, řazení, stránkování, podoba karty inzerenta, prázdné/chybové stavy.
- Odkaz „Výpis nabídek“ v sekci Související směřuje na `/books/nabidky/page/vypis` (výpis nabídek, ne inzerentů) – může jít o nesouvisející odkaz.


## ActiJobs Public — Detail inzerenta - Výpis nabídek

- **ID:** `public/nabidky/detail-inzerenta-vypis-nabidek` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta-vypis-nabidek
- Text: záložky `Nabídky` a `O inzerentovi`; screenshot (`detail-inzerenta` i tento): `Nabídky` a `Kontakt`. Pravděpodobně starší screenshot vs novější text.
- Text: tlačítko `Načíst další`; na screenshotu chybí (stejný problém jako u `detail-inzerenta`).
- Není znázorněno otevření v novém tabu ani zachování rozečteného hledání.
- Screenshot je zkopírovaný z jiné stránky, takže samotná tato stránka nemá vlastní obrazový důkaz.


## ActiJobs Public — Detail odpovědi

- **ID:** `public/odpoved/detail-odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/detail-odpovedi
- Text u obr. 1 říká „odpovídá poprvé“, ale všechny 3 screenshoty mají nahoře banner `Na tuto nabídku jste odpověděl/a 15.03.2023` – buď jde o mockupový artefakt, nebo se banner zobrazuje i u první odpovědi (pak by text byl chybný).
- Text u obr. 2 zmiňuje „průběh odeslání“, ale obrázek zobrazuje jen vybrané soubory bez průběhu.
- Nepřihlášený uživatel s vyplněnými údaji (obr. 2) má read-only údaje + `Upravit`, ale zároveň výzvu `Přihlásit se nebo Registrovat`; není vysvětleno, odkud se údaje vzaly (uložené z předchozí odpovědi bez účtu?).
- Text zmiňuje modul „kontaktních údajů“ s odkazem na přihlášení, ale neřeší, zda lze odeslat odpověď nepřihlášený (na obr. 1 tlačítko `Odpovědět` je aktivní).
- Formát příloh v hintu `PDF,JPG,D` je nejasný (pravděpodobně PDF, JPG, DOC/DOCX?), velikost `do 2 MB` vs. reálné soubory 1,5 MB (konzistentní).
- V hlavičce stránky je X jen vizuální; text neřeší, zda se při zavření s rozepsanou odpovědí zobrazí potvrzení.


## ActiJobs Public — Proces odeslání odpovědi

- **ID:** `public/odpoved/proces-odeslani-odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/proces-odeslani-odpovedi
- Krok 1: text `Zrušit odeslání / Odeslat` vs. screenshot pouze `Odeslat`.
- Krok 2: text zmiňuje hlášení „Odpověď se odesílá, nezavírejte prosím toto okno“ – na screenshotu není.
- Chybový stav je zásadně nekonzistentní: text říká „Odpověď nebyla odeslána, zkuste později“ + atomický vývojový požadavek „buď projde celá, nebo se nic neuloží“, screenshot říká „firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory“ + tlačítko `Obnovit`. Která varianta je platné zadání, není jasné.
- Krok 3: text `Zajít do výpisu nabídek` vs. screenshot `Zpět na výpis nabídek`; název souboru `Můj životopis.pdf` vs. `Moje portfolio.pdf`.
- Není popsáno, co se stane po `Zrušit` (návrat do modulu Odpověď s zachovanými daty? smazání?) ani chování X v průběhu odesílání.
- Není popsáno, jaké jsou ostatní chybové stavy (např. selhání celé odpovědi vs. jen souborů) a kolik pokusů `Obnovit` je možných.


## ActiJobs Public — Modul - Kontaktní údaje

- **ID:** `public/odpoved/modul-kontaktni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje
- „Neúplné údaje“: text = chybějící údaje blokují odeslání; screenshot = vyplněná pole a chyba „e-mail je již registrovaný“ (ve skutečnosti jde o kolizi e-mailu, nikoli neúplné údaje). Chybí screenshot skutečně chybějících povinných polí.
- „Read-only stav“: text = zamčené údaje; screenshot = stále tlačítko `Upravit`, rozdíl jen v chybějícím odkazu `Přihlásit se nebo Registrovat`. Není jasné, čím se read-only stav vizuálně pozná (disabled pole? skryté Upravit?).
- Obr. 2 a 4 jsou téměř identické; není popsán rozdíl mezi „vyplněné“ a „read-only“ kromě přítomnosti přihlašovacího odkazu.
- Není vysvětleno, proč jsou u obr. 2 a 4 různé hodnoty příjmení (Omajda vs. mockup dříve Pracant v modalu) – mockup data.
- Text zmiňuje „například u odpovědi již odeslané“ pro read-only, ale chování po odeslání není na screenshotu zdokumentováno.


## ActiJobs Public — Modální okna - Upravit kontaktní údaje

- **ID:** `public/odpoved/modalni-okna-upravit-kontaktni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modalni-okna-upravit-kontaktni-udaje
- Varianta (obr. 3) vs. text: text popisuje jen „stejné okno s předvyplněnými údaji“, ale screenshot zobrazuje e-mail needitovatelný (bez hvězdičky, zašedlý) – není vysvětleno, kdy tento stav nastane (přihlášený uživatel?).
- Placeholder u pole `Heslo *` v modalu Přihlášení je `napište váš email` – zjevná chyba návrhu/textu.
- Chybí popis validace hesel (minimální délka, shoda `Heslo` a `Heslo znova`), chování `Zapomenuté heslo` a chování sociálního přihlášení (jaký provider, co se stane s rozečtenou odpovědí).
- Text neuvádí checkbox `Souhlasím s obchodníma podmínkama` u modalu na této stránce (je na navazující stránce), screenshot ho má zaškrtnutý defaultně.
- Není popsán úspěch/chyba přihlášení (chybné heslo apod.).
- Text ani screenshot neřeší, zda se modal Upravit kontaktní údaje otevírá i pro nepřihlášeného (na obr. 2 je odkaz Přihlaste se, na obr. 3 ne).


## ActiJobs Public — Modul kontaktní údaje - Přihlášení a Registrace

- **ID:** `public/odpoved/modul-kontaktni-udaje-prihlaseni-a-registrace` · **URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje-prihlaseni-a-registrace
- Text: „volba Zapamatovat si mě“ vs. screenshot: `Zůstat přihlášen/a`.
- Placeholder pole `Heslo *` je `napište váš email` – zjevná chyba v návrhu.
- Není popsána obnova hesla (`Zapomenuté heslo`), validace hesel, chybové stavy přihlášení/registrace ani chování po kliknutí na X.
- Text zmiňuje návrat po registraci do odpovědi, ale screenshot žádný návratový stav neukazuje.
- Screenshoty jsou duplicitní s jinou stránkou (`modalni-okna-upravit-kontaktni-udaje`).


## ActiJobs Public — Modul a modální okna - Přílohy a zprávy

- **ID:** `public/odpoved/modul-a-modalni-okna-prilohy-a-zpravy` · **URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-a-modalni-okna-prilohy-a-zpravy
- Text u seznamu zmiňuje „ikonami pro stažení, označení a smazání“; screenshot ukazuje jen dvě tlačítka (stáhnout, koš) – ikona „označení“ není zřetelná, není popsáno, jak se dokument vybere/označí pro použití v odpovědi.
- Není popsáno, co se stane s dokumentem po smazání, pokud je právě použitý jako příloha rozečtené odpovědi.
- Chybí screenshot samotného modulu `Přílohy a zpráva` s uploadem (je na `detail-odpovedi`).
- Dialog pro smazání i potvrzení mají stejný titulek `Smazání dokumentu`.
- Text neřeší oprávnění (zda lze mazat jen vlastní dokumenty) ani limit počtu/velikosti uložených dokumentů.


## ActiJobs Public — Výpis

- **ID:** `public/muj-ucet-oX5/vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/vypis
- Chybí screenshot skutečného **seznamu agentů** (karty s názvem, parametry, ikonami nastavení/úpravy) – text ho popisuje, ale obr. 2 a 3 jsou omylem/duplicitně `Nový ActiAgent`.
- Text „samostatná stránka“ u Úpravy agenta vs. screenshot full modalu s X.
- Přesné texty prázdného stavu se liší (text vs. screenshot) – viz obr. 1.
- Label `+ Inzerent` (Nový) vs. `+ Firma` (Úprava) – nejasné, který je platný.
- „Asistentka, Recepční, Administrativ“ – v screenshotu chybí koncové „a“ (možná jen zkrácení/typografická chyba mockupu); název agenta není vstupním polem, je odvozen z parametrů hledání.
- Text zmiňuje „volba upozornění“ a „název agenta“ ve formuláři (`Přidání agenta`) – screenshot `Nový ActiAgent` žádné pole pro název agenta nemá.
- Chybí potvrzení mazání agenta (`Smazat agenta` → potvrzovací dialog?), chování `Ponechat agenta` (uloží změnu upozornění a zavře?) a chybové stavy.
- Hlavička přihlášeného uživatele vs. patička s `Přihlášení`/`Registrace` – pravděpodobně mockup nekonzistence.


## ActiJobs Public — Přidání agenta

- **ID:** `public/muj-ucet-oX5/pridani-agenta` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/pridani-agenta
- Text: „formulář s názvem agenta“ vs. screenshot: žádné pole názvu agenta (název je odvozen z parametrů, např. `Asistentka, Recepční, Administrativ` v modalu Nastavení).
- Obrázek je duplicitní s `Výpis` obr. 3 a v dossieru `Výpis` je popsán nesprávně jako seznam/varianta seznamu.
- Není popsáno, zda jsou některá pole povinná, jak fungují našeptávače profesí/lokalit, co dělá geolokační tlačítko a jaké jsou chybové stavy.
- Není popsán důsledek kliknutí na X (zahodí rozpracované parametry?) ani co se stane s prázdným formulářem po `Uložit ActiAgenta`.


## ActiJobs Public — Nastavení agenta

- **ID:** `public/muj-ucet-oX5/nastaveni-agenta` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/nastaveni-agenta
- **Tlačítko**: text „Přenastavit agenta → uloží aktuální filtry do agenta“ vs. screenshot „Ponechat agenta“ (a odkaz „Upravit filtry“). Možná starší/novější verze UI; není jasné, zda „Ponechat agenta“ ukládá změněnou frekvenci, nebo jen zavírá modal.
- **Název agenta**: text tvrdí, že je vidět název agenta; na screenshotu není (jen seznam profesí, lokalita, úvazek, mzda).
- **Chybí potvrzení smazání** (modal / hláška) — text jen říká, že akce je nevratná.
- Chybí popis, jak přesně funguje „Ponechat agenta“ vs. uložení změny frekvence.


## ActiJobs Public — Úprava agenta

- **ID:** `public/muj-ucet-oX5/uprava-agenta` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/uprava-agenta
- **Samostatná stránka vs. modal**: text „na samostatné stránce“ vs. screenshot jasně ukazuje modal „Úprava ActiAgenta“ s křížkem.
- **Název agenta**: text uvádí „formulář s názvem agenta“, ale na screenshotu žádné pole názvu není — možná chybí v této verzi, nebo je název odvozen z profesí/filtrů.
- Není doložen stav po uložení (success hláška, přesměrování) ani chování při nevyplněných/neplatných filtrech.
- „Stravenky“ a „Burger King“ jsou na screenshotu v sekci „Jakou hledám práci“ jako chipy vedle „+ Klíčové slovo“/„+ Firma“ — není zřejmé, zda jde o klíčová slova, firmy, nebo benefity (nadpisy chipů chybí).


## ActiJobs Public — Rozcestník

- **ID:** `public/muj-ucet-oX5/rozcestnik-E4a` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-E4a
- **Chybějící „Správa zařízení“** na screenshotu vs. text (5 funkcí). Text je novější.
- **Label**: text „Notifikace (dříve „Správa e-mailů“)“ vs. screenshot „Sprava emailů“.
- Text tvrdí „dlaždice jednotlivých funkcí“ a „odkaz zpět do rozcestníku“; screenshot ukazuje svislý seznam řádků a jako cestu zpět jen breadcrumb „Můj účet“.
- Stránka `zmena-hesla` a `zmena-emailu` nemají obrázky — vzhled formulářů není doložen.


## ActiJobs Public — Změna hesla

- **ID:** `public/muj-ucet-oX5/zmena-hesla` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-hesla
- Zcela chybí screenshot i přesné labely/validace; v textu je explicitní „!!DOPLNIT!!“.
- Není jasné, zda se vyžaduje stávající heslo, jaká jsou pravidla složitosti a jaké jsou chybové/success hlášky.
- Formulace „ostatní relace by měly zůstat platné“ je nejistá (mělo by = návrh chování, ne potvrzené pravidlo).


## ActiJobs Public — Změna emailu

- **ID:** `public/muj-ucet-oX5/zmena-emailu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-emailu
- Chybí screenshot i popis potvrzovacího procesu (explicitní „!!DOPLNIT!!“).
- Není jasné, zda lze změnit e-mail jen na hlavním účtu, nebo i u jiných rolí, a co se stane, když potvrzení na jedné adrese selže/vyprší.
- Chybí labely polí, validace a hlášky.


## ActiJobs Public — Správa zasílaných e-mailů

- **ID:** `public/muj-ucet-oX5/sprava-zasilanych-e-mailu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zasilanych-e-mailu
- Text: „U jednotlivých položek jsou přepínače“ — screenshoty ale mají přepínače i u hlaviček skupin „Marketingové emaily“ a „Funkční emaily“ (master toggle); není vysvětleno, jak se master chová k položkám (na screenshotu je master OFF, přitom „Nová funkce“/„Uchazeč v užším výběru“ jsou ON).
- Text používá „Správa zasílaných e-mailů“ / „Správa e-mailů“ (na stránce Rozcestník „Notifikace“), screenshot „Správa zasíláných emailů“ / „Nastavení zasílaných emailů“ (bez diakritiky, jiné i/y).
- Není doloženo, zda se změna přepínače ukládá okamžitě, nebo tlačítkem (žádné tlačítko Uložit na screenshotu není).
- Chybí popis, co přesně dělá „Zrušit odběr emailů“ (zda vypne jen marketingové, nebo vše povolené).


## ActiJobs Public — Zrušení účtu

- **ID:** `public/muj-ucet-oX5/zruseni-uctu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zruseni-uctu
- Zcela chybí screenshot a podoba jednotlivých potvrzovacích kroků (explicitní „!!DOPLNIT!!“).
- Pojem „admin účtu“ není definován (hlavní uživatel? firemní admin? vlastník podúčtu?).
- Není jasné, co se stane po 30 dnech (definitivní výmaz? anonymizace?) ani jaké jsou dopady na přihlášení, e-maily a data.
- Chybí přesné texty hlášek a tlačítek.


## ActiJobs Public — Správa zařízení

- **ID:** `public/muj-ucet-oX5/sprava-zarizeni` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zarizeni
- Gramatická odchylka výsledku jednoho zařízení: screenshot „Byl jste odhlášen s tohoto zařízení“ vs. text „z tohoto zařízení“.
- Není doloženo, co se stane po odhlášení všech zařízení (zda je odhlášen i aktuální uživatel a přesměrován na login), ani zda aktuální zařízení lze odhlásit jinak.
- Screenshot neukazuje, jak se seznam změní po odhlášení (zda řádek zmizí), ani chování při selhání.
- V hlavičce je pořadí hamburger/uživatel prohozené oproti ostatním screenshotům (kosmetická nekonzistence).


## ActiJobs Public — Rozcestník

- **ID:** `public/muj-ucet-oX5/rozcestnik` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik
- **Chybějící položky v textu**: screenshot má navíc „Uložené nabídky“ a „Pracovní profil“; text je neuvádí.
- **Grid vs. list**: text „mřížka dlaždic“ vs. screenshot svislý seznam řádků.
- **Rozbitý text** u „Pracovního profilu“ (`?????? ?????? ??? ? ?????????`) a oranžové zvýraznění — není jasné, zda jde o chybu kódování, stav (nevyplněný profil), nebo novou/upozorněnou položku.
- **Nastavení Účtu podtitulek** na screenshotu: „Změna hesla, Změna emailu, Souhlasy, Zrušení účtu“ — zmiňuje „Souhlasy“, které v podstránce Nastavení účtu (`rozcestnik-E4a`) nejsou; tam je místo toho „Správa zařízení“ a „Notifikace“.
- Není doloženo, kam vede „Odhlásit se“ a „Uložené nabídky“ ani existence stránek `kontaktni-udaje` a `vypis` (jen odkazy).


## ActiJobs Public — Historie odpovědí

- **ID:** `public/muj-ucet-oX5/historie-odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/historie-odpovedi
- **Název modalu**: text „Stav nabídky“ vs. screenshot „Stav náboru“.
- **Volby ve výběru**: text „Nechci přijmout, Chci jít, Nechci jít, Stále jsem v náborovém procesu, Nabídku mi dosud neodpověděli“ vs. screenshot „Nastoupil jsem, Odmítl jsem, Nepřijali mě, Stále jsem v náborovém procesu, Nikdo mě dosud nekontaktoval“.
- **Text potvrzení**: text „změnit tento řádek jako ‚Nastoupil jsem‘?“ vs. screenshot „označit tento nábor jako "Nenastoupil jsem"“.
- **Text výsledku**: text „Tento řádek byl úspěšně změněn jako ‚Nevybraný jsem‘. Rádi nabídku vyřešíte.“ vs. screenshot „Tento nábor byl úspěšně označen jako "Nenastoupil jsem"“ (bez druhé věty).
- **Stav „Nenastoupil jsem“**: objevuje se v potvrzení/výsledku, ale není vidět žádný tab s tímto názvem (taby: Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem). Není jasné, do kterého tabu se takový řádek zařadí (možná „Odmítl jsem“ / „Nevybran“ nebo skrytý tab).
- **Hlavička**: obr. 1 má „Přihlášení / Registrace“, obr. 2–6 mají „Přihlášení“ + „Čeština“, přitom breadcrumb je „Můj účet“ — starší screenshoty / nekonzistence přihlášeného stavu.
- **Počty vs. obsah**: prázdný tab (0) s nenulovými počty ostatních tabů; tab „Odmítl jsem (0)“ zobrazuje 3 karty; „Nezpracováno (2)“ zobrazuje 5 karet.
- Text zmiňuje „Jak to dopadlo?“; screenshot „Jak to dopadlo s touto pracovní nabídkou ?“ + tlačítko „Dát vědět >“ (text tlačítko nezmiňuje).
- Chybí popis, co se stane po odeslání výsledku s řádkem v seznamu (přesun mezi taby) a zda jde stav měnit opakovaně.


## ActiJobs Public — Naposledy zobrazené nabídky

- **ID:** `public/muj-ucet-oX5/naposledy-zobrazene-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/naposledy-zobrazene-nabidky
- **Retence**: text „maximálně 30 dní stará – potom už se nezobrazuje“ vs. info lišta na screenshotu „Nabídky starší 60 dnů budou automaticky odstraněny“; empty state říká „40 posledních nabídek“. Není jasné, zda 30 dní platí pro vystavení nabídky (inzerát) a 60 dní pro historii zobrazení, nebo jde o starší/novější pravidlo.
- **Název modalu a texty**: text „nedávnou nabídku“ / „Nabídka byla úspěšně smazána“ vs. screenshot „neaktuální nabídku“ / „Neaktuální nabídka byla smazána“ a titulek „Smazat neaktuální nabídku“.
- **Koš vs. název položky**: modaly mluví o neaktuální nabídce, ale ukazují „Asistentka Ředitelky“ (v seznamu aktivní, „Uloženo dnes“) — nesoulad mezi příkladem v modalu a badge „Nabídka již není aktuální“ u „Obchodního zástupce“.
- **Breadcrumb**: prázdný stav „Uložené nabídky“ vs. výpis „Poslední zobrazené nabídky“; rozcestník používá „Naposledy shlédnuté nabídky“. Text popisuje „dobu zobrazení“, screenshot chipy „Uloženo …“ (uložení vs. zobrazení).
- **Hvězda vs. koš**: není popsáno, co dělá hvězda (pravděpodobně uložení nabídky) a zda lze mazat i aktivní (ne-neaktuální) položky košem; koš je na screenshotu jen u neaktuální položky.
- Text nepopisuje paginaci, loga firem, info lištu, tlačítko „Zpět na Můj účet“, detail nabídky s poli ani navigaci Předchozí/Další.


## ActiJobs Public — Zprávy – Výpis

- **ID:** `public/muj-ucet-oX5/zpravy-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-vypis
- Text popisuje tečku jen u „Nová funkce“, screenshot ji má i u „Změna podmínek užívání“ (dvě nepřečtené zprávy).
- Screenshot nemá v těle nadpis (H1) — title je pouze v breadcrumbu (`Zprávy`), přestože dossier H1 = „Zprávy – Výpis“.
- Není popsáno chování po přečtení (kdy tečka zmizí), řazení zpráv (nejnovější nahoře?), stránkování, prázdný stav ani jestli jsou zprávy per-uživatel nebo globální.
- Patička na screenshotu je odlišná od novějších screenshotů v knize Můj účet (tam je „Pro firmy / Přihlášení / Registrace / …“) → screenshot je pravděpodobně starší verze.
- Relativní čas „Před 3 hodinami“ vs. absolutní data u ostatních zpráv – není definováno pravidlo formátu.


## ActiJobs Public — Zprávy – Detail

- **ID:** `public/muj-ucet-oX5/zpravy-detail` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-detail
- Text zmiňuje „prodloužení členství“ v obsahu zprávy; screenshot ho neobsahuje.
- Datum v seznamu (`23.04.2025`) vs. datum odstávky v textu (`11.–12.12.2022`) — pravděpodobně starý vzorový text zprávy.
- Není jasné, zda je odkaz v textu (`ActiJobs`) vždy odkaz, ani zda detail obsahuje datum publikace nebo tlačítko zpět.
- Chybí popis stavu neexistující/neoprávněné zprávy.
- H1 dossier je „Zprávy – Detail“, na obrazovce je „Detail zprávy“ jen v breadcrumbu.


## ActiJobs Public — Kontaktní údaje

- **ID:** `public/muj-ucet-oX5/kontaktni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/kontaktni-udaje
- **Editovatelný E-mail v editaci (obr. 2) vs. text „e-mail je vázaný na účet – změna e-mailu patří do nastavení účtu, ne sem“.** Které chování je platné, není rozhodnuté.
- Placeholder text v levém panelu „…je dobré ho vyplnit něco něco“ je zjevně mockupový zástupný text.
- Breadcrumb je `ActiJobs · Kontaktní údaje` (bez `Můj účet`), zatímco dashboard tuto dlaždici řadí pod Můj účet.
- Není popsána validace (formát e-mailu, telefonu), chybové hlášky, chování při neuložení ani stav prázdných údajů (první vyplnění).
- Není jasné, zda po `Uložit` se rovnou přepne zpět do read-only stavu (implikováno, ale screenshot to neukazuje).
- Patička se liší od screenshotů Zprávy (starší varianta s logem ActiUnit) → různé verze UI v knize.


## ActiJobs Public — Rozcestník profilu uchazeče

- **ID:** `public/muj-ucet-oX5/rozcestnik-profilu-uchazece` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-profilu-uchazece
- **Název stránky „Rozcestník profilu uchazeče“ vs. screenshoty:** obr. 1 je dashboard „Můj účet“, obr. 2–4 jsou „Pracovní profil“ – žádná obrazovka s názvem „Profil uchazeče“ ani „Rozcestník profilu uchazeče“.
- **Text vs. obrázky:** text zmiňuje „seznam dovedností, blok Přizpůsobte si priority a tlačítko Dokončit profil“ a pruh „Vytvořte si profil“ – na žádném screenshotu nejsou.
- **Počty v dashboardu:** text říká, že Uložené nabídky mají „5 nových nabídek“; screenshot má 5 nových nabídek u ActiAgenta a Uložené nabídky 25 nabídek; text vynechává dlaždici Nastavení Účtu a nezmiňuje oranžový Pracovní profil s `??????`.
- **Význam barev pruhů:** text jen říká červený = neúplný, oranžový = varování před dokončením, bez pruhu = bez varování. Není jasné, zda jde o 3 různé stavy téhož uživatele v čase, nebo varianty designu (mockupy). Obr. 3 a 4 mají „Zde si vytvoříte nový email“ (zřejmě copy-paste chyba, správně asi „nový profil“/„novou požadovanou práci“).
- **Jak se má profil „dokončit“** (které sekce, validace, míra dokončení) není na této stránce popsáno; odkaz na `Profil uchazeče` je jen v Související.
- Chybí popis chování tlačítek `Životopis`, `Náhled profilu`, `Upravit` a `Odhlásit se` (kam přesně vedou).
- Není popsáno, co zobrazí dlaždice ActiAgent (5 nových nabídek) a zda je badge počítadlo nepřečtených/nových položek.


## ActiJobs Public — Profil uchazeče

- **ID:** `public/muj-ucet-oX5/profil-uchazece` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/profil-uchazece
- Stránka je explicitně nedodělaná: `!!DOPLNIT!! Chybí obrazový podklad samostatné stránky profilu a popis jednotlivých sekcí (dovednosti, priority, historie).`
- Není jasné, zda je „Profil uchazeče“ samostatná obrazovka, nebo jen jiný název pro „Pracovní profil“ zobrazený na screenshotech stránky Rozcestník profilu uchazeče.
- Není znám žádný layout, pole, validace, stavy ani propojení na editaci.
- Není popsán vztah mezi „profilem uchazeče“, „pracovním profilem“, „dovednostmi“, „prioritami“ a „mírou dokončení“ (doporučuje se sladit s knihou Můj účet / Odpověď).


## ActiJobs Public — FAQ

- **ID:** `public/napoveda-a-faq/faq` · **URL:** https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/faq
- Dossier sám uvádí: „Chybí text dokumentu i popis mockupu New Mockup 1 – nelze ověřit konkrétní komponenty.“
- Není jasné, zda FAQ obsahuje vyhledávání, filtrování nebo kategorie.
- Není znám zdroj dat dotazů (statický obsah vs. CMS).
- Komponenty jsou označeny jen pravděpodobnostmi (40 %) – nelze je brát jako potvrzené UI.
- Není znám vztah mezi stránkou „FAQ“ a stránkou „Nápověda“ (ta řeší ceník/ActiBony) – možná dvě různé části jedné nápovědní sekce.
- Chybí popis stavů empty/loading/error a veškerá oprávnění.


## ActiJobs Public — Nápověda

- **ID:** `public/napoveda-a-faq/napoveda` · **URL:** https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/napoveda
- Dossier sám uvádí: „Nejsou zřejmé konkrétní hodnoty u některých řádků tabulky (číselné údaje bez popisků)“; „Chybí rozlišení, které sloupce patří kterému tarifu“; „Není jasné chování tlačítka Zobrazit více“; „Chybí informace o validaci/chybových stavech“.
- **TRIO** je v textu i v pravých panelech, ale chybí jako sloupec v ceníku (MINI/STANDARD/PLUS/PREMIUM). Je TRIO jiný produkt, starší název, nebo další tarif?
- **Topování zdarma inzerce:** text „každá inzerce zdarma je topována“ vs. tabulka jen `4×` u PREMIUM.
- **Symboly ○:** není vysvětleno, zda znamenají „neobsahuje“ nebo jen nevyplněný mockup; u některých řádků (Profil zaměstnavatele, Logo, Významný zaměstnavatel, Značky, Správa inzerátů) jsou ○ ve všech sloupcích, což nedává smysl.
- **Opakované panely vpravo** (3× stejný obsah) – není jasné, zda jde o varianty layoutu, různé stavy nebo duplicitní Balsamiq artboardy; který je platný?
- Mockup 1 (texty v dossieru) není jako obrázek – chybí jeho vzhled.
- Nejsou popsány stavy empty/loading/error, oprávnění ani navigační cíle tlačítek `Přehled` a `Zobrazit více`.
- Odlišná terminologie: „Inzerce Zdarma v rámci členství: BRONZE/SILVER“ vs. text „Každá inzerce zdarma je topována“ – vztah úrovní BRONZE/SILVER k topování není popsán.


## ActiJobs Public — Projít celý systém a udělat nápovědy kromě ceníku a tiketů

- **ID:** `public/napoveda-a-faq/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu` · **URL:** https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu
- Není to produktová specifikace – chybí popis, rozsah jednotlivých nápověd, forma (tooltip, modální okno, stránka, text v UI) i cílové obrazovky.
- Není známo, co přesně znamená „kromě ceníku a tiketů“ (které moduly jsou vynechané a proč).
- Není jasné, zda úkol patří do produktové dokumentace ActiJobs (shelf public), nebo jde o omylem zařazený interní task.
- Chybí jakýkoli termín, zodpovědná osoba nebo odkaz na tiket.


## ActiJobs Business — Registrace

- **ID:** `business/registrace/registrace` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/registrace
- Chybí screenshot i přesný popis layoutu (hlavička, patička, pole, labely, tlačítko, chybové hlášky).
- Není uvedeno, zda je odkaz zasílán okamžitě, jeho platnost ani co se stane při opakované registraci stejného e-mailu.
- Není popsáno, zda formulář obsahuje potvrzení hesla, captcha, výběr jazyka apod.
- Není doloženo, kam přesně vede odkaz z e-mailu (zda na `vyplneni-statu-a-ica`).


## ActiJobs Business — Vyplnění státu a iča

- **ID:** `business/registrace/vyplneni-statu-a-ica` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/vyplneni-statu-a-ica
- **Text vs. obrázek 2 (modal):** text popisuje okno „Výběr státu“ se seznamem zemí a tlačítky `Zrušit / Vybrat`; screenshot má modal „Naše společnost je z“ s radio volbami ČR/SK a tlačítkem `Uložit`. Pravděpodobně starší screenshot vs. novější text (nebo naopak).
- **Text vs. obrázek 1 (levý panel):** text: „vlevo postup registrace (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení)“. Screenshot: levý panel obsahuje 3 instrukční odrážky, žádný seznam kroků. Není jasné, zda postup registrace existuje na jiné obrazovce.
- **Nekonzistentní layout mezi obrázky 1 a 2:** jiná hlavička (uživatel+burger vs. Odhlásit/Čeština), jiný breadcrumb, jiný nadpis karty („Dokončení registrace / Základní údaje“ vs. „Základní údaje společnosti“).
- **Chybí screenshot** stavu po odeslání a chybové hlášky při selhání API (text jen říká „Formulář vyhodí error hlášku“).
- Není popsána validace IČO ani chování při přepnutí jazyka (na starším screenshotu je přepínač „Čeština“, na nové maině není).


## ActiJobs Business — Společnost byla nalezena

- **ID:** `business/registrace/spolecnost-byla-nalezena` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena
- Text „zelené potvrzení Společnost nalezena“ vs. screenshot `Subjekt nalezen`.
- Text „údaje se předvyplňují z rejstříku, uživatel je needituje“ vs. přítomný odkaz `Upravit` na kartě firmy.
- Text nezmiňuje `Zařazení subjektu: Ziskový` ani info tooltip.
- Není doloženo, co konkrétně otevírá `Upravit` (jiná obrazovka? modal úprav? jen info?) a zda se jím mění rejstříkové nebo jen doplňované údaje.
- Chybí popis, jak se liší stav „Společnost byla nalezena“ od „Společnost byla nalezena – proces doplnění náležitostí“.


## ActiJobs Business — Společnost nebyla nalezena

- **ID:** `business/registrace/spolecnost-nebyla-nalezena` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-nebyla-nalezena
- Chybí screenshot a přesný text chybové hlášky při selhání API (text ho jen zmiňuje).
- Není popsán formát validace IČO před odesláním (zda nečíselné/špatně dlouhé IČO zachytí formulář dřív než API).
- Není jasné, zda je `Zadat znovu` jen návrat na formulář (bez modalů) — dle textu ano, screenshot to potvrzuje nepřímo.
- Dvojí použití labelu `Zadat znovu` (plné teal tlačítko zde vs. outline tlačítko ve stavu „Společnost byla nalezena“) — vizuálně odlišné, funkce stejná.


## ActiJobs Business — Dokončení registrace - Smluvní dokumenty

- **ID:** `business/registrace/dokonceni-registrace-smluvni-dokumenty` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-smluvni-dokumenty
- Label checkboxu: text vs. screenshot („Odesláním potvrzujete…“ vs. „Souhlasím se všemi výše uvedenými dokumenty“).
- „Vlevo postup registrace“ v textu je ve skutečnosti instrukční panel (stejný vzor jako v ostatních krocích registrace) — skutečný stepper kroků (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení) na žádném screenshotu registrace není.
- Není doložena obrazovka otevřeného smluvního dokumentu (jen karta se šipkou).
- Není doloženo, kolik dokumentů se v seznamu může zobrazit (screenshot má 1) a zda lze dokumenty otevřít jen odkazem nebo i celou kartou.
- Vzhled validace při nezaškrtnutém checkboxu není znám (disabled tlačítko / inline chyba / toast).
- Není vysvětleno, zda „Odesláním potvrzujete…“ patří k jinému kroku (např. vstupní registraci) nebo starší verzi designu.


## ActiJobs Business — Společnost byla nalezena - Proces doplnění náležitostí

- **ID:** `business/registrace/spolecnost-byla-nalezena-proces-doplneni-nalezitosti` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena-proces-doplneni-nalezitosti
- Chybí screenshot i popis celého procesu (co uživatel vidí, která pole doplňuje, jak se ověřují, co následuje).
- Není jasné, jaké „náležitosti“ se myslí (právní forma? adresa? DIČ? fakturační údaje? kontakt?).
- Není jasné, zda proces automaticky navazuje na „Společnost byla nalezena“ nebo je to samostatná obrazovka/validační větev.
- Odkaz na „Úpravu fakturačních údajů“ může, ale nemusí souviset s doplňováním náležitostí.
- Není jasné, zda se firma po doplnění znovu ověřuje v rejstříku nebo jen uloží doplněná data.


## ActiJobs Business — Dokončení registrace - Inzertní profil

- **ID:** `business/registrace/dokonceni-registrace-inzertni-profil` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-inzertni-profil
- **Chybějící pole z textu:** text zmiňuje „Odkaz k ověření“ a „Poznámka k ověření“ — na žádném ze 8 screenshotů nejsou; místo toho je `Název profilu` s červenou poznámkou. Nejde-li o pole na jiné obrazovce, je text zastaralý/nesprávný.
- **Labely:** text „Obory činnosti“ vs. screenshot `Obor činnosti *`; starý layout měl `Kategorie *`.
- **Souhrnný modal:** text „vytvořit / Vytvořit“ vs. screenshot „uložit … a pokračovat v registraci / Pokračovat“.
- **Název oboru:** `Gastronomie a stravování` (obr. 6, 7) vs. `Gastronomie a pohostinství` (obr. 8 souhrn) — nekonzistence v číselníku/designu.
- **Počet zaměstnanců:** rozsahy `2 000 - 2 499` a `2 499 - 2 999` se překrývají (pravděpodobně má být `2 500 - 2 999`).
- **Varianty layoutu:** modaly (010, 012, 014, 016) uses starší hlavičku s `Odhlásit`/`Čeština` a breadcrumb, zatímco základní obrazovky (009, 011, 013, 015) novější layout s uživatelem `frantisek.navak`; stránka tak míchá dvě generace designu.
- **Pořadí kroků:** text na stránce neuvádí, zda je inzertní profil před nebo po smluvních dokumentech/administrátorovi; instrukce v panelu říkají „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“, takže inzertní profil je před administrátorem, ale vztah ke smluvním dokumentům není na této stránce výslovný.
- **Levý panel:** první bod „Profil zaměstnavatele je“ je nedokončená věta (placeholder v návrhu).
- Není doložena validace při nevyplněných povinných polích ani chování tlačítka `Pokračovat` před vyplněním.
- Není doloženo, zda se v souhrnu dá editovat (jen `Zpět`), ani zda modal Typ profilu jde zavřít bez výběru (X).
- Otázka: přejmenování karty `Firma` → `Zaměstnavatel` je vázáno na výběr typu profilu (obr. 9 vs 11), i když typ `Personální/pracovní agentura` by možná měl label jiný — není doloženo.


## ActiJobs Business — Společnost byla již zaregistrována

- **ID:** `business/registrace/spolecnost-byla-jiz-zaregistrovana` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana
- Není popsán přesný mechanismus ověření vlastnictví firmy (jak podpora rozhodne) ani lhůty — navazující stránka uvádí jen tiket a obecné „do 4 pracovních dnů“ v textu (screenshot to neukazuje).
- Text zmiňuje „Admin tiket Převzetí zaregistrované firmy“ jen na navazující stránce, zde ne.
- Není jasné, zda se stav „již registrována“ váže na existující uživatelský účet, nebo na existující firmu (nebo obojí).
- Chybí informace, zda po vyřešení podporou dostane uživatel přístup k firmě, nebo si musí znovu projít registraci.


## ActiJobs Business — Dokončení registrace - Administrátor

- **ID:** `business/registrace/dokonceni-registrace-administrator` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-administrator
- Vizuální odlišení needitovatelného e-mailu není na screenshotu patrné (může být funkčně read-only, ale design to nekomunikuje).
- Chybí chybové stavy validace (prázdná pole, neplatný telefon/e-mail) a chování při odeslání.
- Není na této stránce výslovně doloženo pořadí kroků: administrátor vs. inzertní profil vs. smluvní dokumenty (obsahově je administrátor „poslední krok“, ale odkaz „Související“ míří na `Uživatelské účty`, ne na předchozí krok).
- Není vysvětleno, proč v hlavičce zůstává `frantisek.navak`, když se zakládá administrátor `Josef Šefík` (pravděpodobně zakladatelský účet z registrace vs. nový admin; po dokončení se hlavička mění na `J Šefík` dle obr. 018).
- Text píše „Administrator“ bez diakritiky (přepis v panelu na screenshotu), kosmetika.


## ActiJobs Business — Společnost byla již zaregistrována - Proces pro kontaktování podpory

- **ID:** `business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory
- **Pole formuláře:** text „předmět, zpráva, IČO a e-mail“ vs. screenshot jen e-mail (read-only zobrazení) + `Vaše telefonní číslo *`. Text je pravděpodobně ze starší verze nebo obecného zadání.
- **Potvrzení odeslání:** text zelená hláška „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ vs. screenshot text „…vytvořili tiket…“, badge `Tiket 02658941258`, odkaz `ZDE`; o 4 pracovních dnech screenshot nic neříká.
- **E-mail nekonzistentní:** v modalu `frantisek.omacka@google.com`, v odesláno `frantisek.omacka@nejlepsifirmanatrhu.cz`; hlavička uživatele `frantisek.navak`. Designové placeholdery.
- **GDPR text** zmiňuje „portálu Jobs.cz, společnost LMC“ — nesedí k ActiJobs/ActiUnit; zřejmě převzatá šablona. Text mluví o uchovávání e-mailu, ale pole je telefon.
- **Duplikované instrukce** v levém panelu na screenshotu odeslání (3× stejná věta) — chyba designu.
- **Starší vs. novější layout** (006 starý vs. 005/007 nový) a různé nadpisy (`Základní údaje společnosti` vs. `Dokončení registrace / Základní údaje`).
- **Cíl odkazu `ZDE`** není specifikován.
- **Admin tiket** „Převzetí zaregistrované firmy“ je zmíněn jen v poznámce pro vývoj; není doloženo, jaká pole tiket obsahuje (zda přebírá telefon, e-mail, firmu).
- Chybí popis validace telefonu a chování při selhání odeslání.


## ActiJobs Business — Registrace společnosti proběhla úspěšně

- **ID:** `business/registrace/registrace-spolecnosti-probehla-uspesne` · **URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/registrace-spolecnosti-probehla-uspesne
- Label druhé volby: text `Domů` vs. screenshot `Home`.
- Cíl druhé volby: text „Domů → přehled účtu“ vs. screenshot „Home → hlavní stránka portálu“.
- Forma voleb: text říká „tlačítka“ vs. screenshot velké klikací karty s popisem.
- Text neuvádí, zda jsou karty dostupné i později z účtu (pravděpodobně ano, ale není na stránce).
- Není popsán stav při selhání registrace (chybové obrazovky) — jen success stav.


## ActiJobs Business — Návratová stránka po přihlášení na soc. sítě a registraci

- **ID:** `business/specialni-stavy/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci` · **URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci
- **Kdy která varianta nastane** – stránka sama uvádí „Není jasné, kdy přesně se zobrazí která varianta (obr. 1 vs 2 vs 3)“.
- **Chybové stavy přihlášení/registrace** nejsou specifikovány.
- **Loader**: není zřejmé, zda je jen přechodný stav před zobrazením tlačítek (stránka to uvádí jako otevřenou otázku).
- **Chování při neexistující nedokončené odpovědi** není definováno.
- **Menu v hlavičce:** AI spec popisuje horní navigaci s `Přihlášení`, `Registrace`, `Pro firmy` + burger; wireframy mají v hlavičce jen uživatele + burger a uvedené odkazy jsou v patičce.
- **Text `Registrace proběhla úspěšně`** je v Balsamiq textech, ale na žádném ze 3 wireframů není; rovněž `Přihlásit se` není na obrázku.
- Hlavička ukazuje přihlášeného uživatele (`frantisek.navak`) současně s textem „Byli jste úspěšně přihlášení“ – designová zkratka (stav po přihlášení).
- Balsamiq text uvádí „Stan se naším fanouškem“ bez diakritiky, wireframe `Stan` (screenshot bez „ň“); web používá `Staň` (viz stránka Registrační odkaz).
- Adresa v browser chrome `http://www.actijobs.cz` je zjevně wireframe placeholder.
- Datum copyrightu 2015 je starý vzorek.


## ActiJobs Business — Registrační odkaz již není platný

- **ID:** `business/specialni-stavy/registracni-odkaz-jiz-neni-platny` · **URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/registracni-odkaz-jiz-neni-platny
- **Hlavička:** text popisuje dva odkazy `Přihlášení` a `Registrace`; wireframe má jediný odkaz `Přihlášení / Registrace` s ikonou napájení.
- **Menu vs. patička:** component list zmiňuje Menu s položkami v hlavičce (`Přihlášení, Registrace, Pro firmy, Kontakt`); wireframe je má v patičce.
- **Cíl tlačítka `Registrovat`:** stránka sama uvádí otevřenou otázku, zda jde o primární akci vedoucí na registrační formulář.
- **Chování při opětovné registraci:** není jasné, zda se má použít stejný e-mail.
- **Breadcrumb:** není specifikováno, zda se `Potvrzení emailu` mění podle kontextu.
- **Platnost/expirování odkazu:** není definována doba platnosti ani důvod expirace.
- **Chybějící diakritika** v textu (`platny`, `prosim`, `Stan`) — na screenshotu i v Balsamiq textu; pravděpodobně návrhová chyba k opravě.
- **Rok 2015** v copyrightu je starý vzorek; doména `http://www.actijobs.cz` je wireframe placeholder.


## ActiJobs Business — Stránky nemá členství

- **ID:** `business/specialni-stavy/stranky-nema-clenstvi` · **URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-nema-clenstvi
- **Text vs. screenshot (Home)**: textový soupis uvádí „červený pruh »Účet není aktivní« a tlačítko Aktivovat členství“ (to je ale na stránce `neaktivni-clenstvi-pohled-administratora`); zde mockupy používají „Členství je neaktivní“ / „Koupit členství“. V „Texty z Balsamiq“ se objevují oba termíny.
- **Právo upravit logo**: pravidlo „nemůže upravovat inzertní profil (logo, údaje)“ vs. obr. 5, kde je u loga „Úprava loga“ bez omezení; naopak na stránce pozastaveného členství II je logo uzamčeno „Možné pouze s aktivním členstvím“.
- **Hlavička/patička mockupů**: zobrazují „Přihlášení“, „Registrace“, „Pro firmy“ i když je uživatel přihlášený (`frantisek.navak`) a v hlavičce má stav členství – legacy Balsamiq šablona.
- **Název obr. 4** „Okno z nabídek - Nemůže koupit ActiBony“ neodpovídá obsahu (modal „Inzerce nabídky“).
- Text AI shrnutí zmiňuje menu „Jobs, Business“ a „AuLayout“, ale screenshoty ukazují logo „ActiJobs Business“, pill stavu členství a uživatelský pill s hamburgerem (bez přepínače Jobs/Business).
- Chybí: přesné texty tlačítek v jazycích, rozdíly stavů mezi typy členství, chování prohlížení bez členství, cílové URL tlačítek (jen obecně „nákup členství“).
- V mockupu peněženky je zobrazena sekce Transakce dvakrát a částka zůstatku v nadpisu (1 000 326 AB) neodpovídá kartě Zůstatek (10 123 523 AB) – mockupová data.


## ActiJobs Business — Stránky pozastavené členství II

- **ID:** `business/specialni-stavy/stranky-pozastavene-clenstvi-ii` · **URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-pozastavene-clenstvi-ii
- **Stránka nemá vůbec žádný textový obsah** kromě nadpisu – veškeré chování je nutné číst z obrázků; nejsou zde žádná pravidla ani stavový automat.
- **Home.png**: horní proužek říká „Členství CLASSIC je platné ještě 325 dní“, ale pruh i hlavička říkají „Členství je pozastaveno“ – vnitřní rozpor mockupu (pravděpodobně starší/zkopírovaný řádek).
- **Důvod pozastavení**: obr. 1 ukazuje dva různé důvody (ověření identity firmy; vulgární nabídky). Stránka „Pozastavené členství - pohled administrátora“ uvádí jako důvod „neuhrazená platba“. Není jasné, které důvody jsou skutečné a zda se liší podle typu pozastavení.
- **Odkaz na řešení**: text u Home pozastaveného členství říká „odkazem na řešení“ / „Objednávky a faktury“, obr. 1/7 ukazují ⓘ → info modal a „Více info“; fialová poznámka naznačuje, že finální řešení (datová schránka / stránka „O účtu“) ještě není rozhodnuté.
- **Seznam funkcí**: „Inzerce nabídek“ je v info modalu uvedena dvakrát (duplicita v mockupu).
- **Logo v inzertním profilu**: zde je uzamčeno i Logo („Možné pouze s aktivním členstvím“), zatímco na stránce „Stránky nemá členství“ (obr. 5) bylo Logo editovatelné („Úprava loga“).
- Oříznutý stav u Nákup služeb („Máte maximální možné členství“) není vysvětlený.
- Chybí: přesné podmínky prodloužení členství, délka pozastavení, kdo pozastavení zadává, přechody mezi stavy (pozastaveno → aktivní).


## ActiJobs Business — Uživatel nemá práva

- **ID:** `business/specialni-stavy/uzivatel-nema-prava` · **URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/uzivatel-nema-prava
- **Chybí tlačítko / modaly v textu vs. obrazovky**: text shrnuje „Tlačítka Odhlásit se, Pokračovat, Ok, Zpracovat, Další, Předchozí“; obr. 8 (Home bez práva) nemá žádný modal, jen chybí dlaždice a karty – to text nepopisuje dostatečně.
- **Přihlašovací modaly na stránce „Přihlášení uchazeče“**: obr. 12–14 používají přihlašovací stránku uchazeče (s levým sloupcem výhod pro uchazeče a „Hledáte zaměstnance? Přejděte na stránku pro firmy“), ne business login. Není jasné, zda jde o společný login nebo jen legacy mockup.
- **Nadpis Home**: obr. 8 má „Přehled firmy Microsoft Czech Republic a.s.“, ostatní Home obrázky používají „Přehled uživatele František Novák“.
- **Dvojí vysvětlení u „Správa profilu“ vs „Správa profilů“** (obr. 4): jedná se o dvě varianty mockupu (detail vs. seznam) v jednom obrázku; není vysvětleno, kdy se která použije.
- **Překlepy v hláškách** (text i obrázek): „Nemůžete uprovovat nabídky jiných uživatelů“, „Nemužete vidět odpovědi…“, „Nemůžete zvýhodńovat…“, „Nemužete ukončovat…“ – pravděpodobně chyby mockupu, pro implementaci sjednotit.
- **Zvýhodnění TOP hodnoty** (obr. 11): GOLD a PLATINUM „Automatický TOP 4x“ vs. Ceník (SILVER 4x, GOLD 6x, PLATINUM 8x).
- **Filtry odpovědí (obr. 6)**: poznámka „Nemá právo zobrazovat cizí odpovědi“ ukazuje na disabled záložku „Kontaktní osoba“; není jasné, zda zákaz zobrazovat cizí odpovědi znamená jen nemožnost filtrovat podle kontaktní osoby, nebo zda by měl být celý výpis/skupina skrytá.
- **Text AI shrnutí** mluví o „Levém/bočním navigačním menu účtu inzerenta“ a „horním menu“, ale screenshoty žádné boční menu neukazují (rozcestník je karta se seznamem).
- Text uvádí „Není jasné, zda se chybové stavy zobrazují jako modal nebo inline alert“ – screenshoty ukazují kombinaci: info pruhy inline, blokace modaly.
- U chybových stavů chybí: přesné texty validací pro všechny akce, responsivní chování, rozdíl admin vs. běžný uživatel v detailech.


## ActiJobs Business — Předstránka

- **ID:** `business/predstrankapro-firmy-a-home/predstranka` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/predstranka
- **Text vs. screenshot**: viz výše – hero tlačítko, chybějící doporučené nabídky/výpis zaměstnavatelů/ActiAgent, jiné hodnoty odpočtu. Text „Co je vidět“ pravděpodobně popisuje starší návrh nebo veřejnou homepage, ne tento screenshot.
- **Odpočet**: „29 dní 34 hodin 03 minut“ má 34 hodin (nad 24) – mockupová/ilustrativní hodnota, nebo chyba formátu; text uvádí jen příklad „24 dní do 00 hodin 00 minut“.
- **FAQ**: 6 položek s lorem ipsum a samotným slovem „Otázka“ – není vidět interakce rozbalení (text ji jen předpokládá u Pro firmy).
- **Patička vs. hlavička**: předstránka v patičce nemá odkaz „Pro firmy“ (to dává smysl, je to business předstránka), hlavička má jen Přihlášení + hamburger.
- Není specifikováno: chování po dosažení nuly (přesměrování na Home/Pro firmy?), jazyk odpočtu, přesná pravidla prodlužování členství/inzerce (jen jednou větou).


## ActiJobs Business — Aktivní členství - pohled administrátora

- **ID:** `business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-administratora` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-administratora
- **Text vs. screenshot** v názvech dlaždic, druhé záložky (Odpočet vs. Odpovědi), názvu karty uchazečů a struktuře peněžních souhrnů – viz výše. Text je pravděpodobně starší specifikace; screenshot je novější čistý render.
- Text uvádí „Odpočet“ jako záložku – možná šlo o odpočet platnosti členství v hero pruhu, který se ve screenshotu zobrazuje jako text „Členství CLASSIC vyprší za 321 dní…“.
- Mockupová data nejsou konzistentní (součet hodnot v Souhrnu ActiBonů neodpovídá zůstatku; Souhrn placených inzercí používá stejné částky v AB jako ActiBony; „Něco něco“ placeholder).
- Není specifikováno, co přesně dělá řádek „Nová nabídka +“ v kartě Přehled nabídek (pravděpodobně rychlé vytvoření).
- Chybí popis dalších dlaždic/akcí („Další faktury“, „Nezobrazená odpověď“ z textu nejsou na screenshotu).


## ActiJobs Business — Neaktivní členství - pohled administrátora

- **ID:** `business/predstrankapro-firmy-a-home/neaktivni-clenstvi-pohled-administratora` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/neaktivni-clenstvi-pohled-administratora
- **Text vs. screenshot**: název pruhu („Účet není aktivní“ vs. „Členství je neaktivní“), název tlačítka („Aktivovat členství“ vs. „Koupit členství“), nulové vs. nenulové statistiky.
- **Dobít ActiBony dlaždice**: na tomto Home je viditelná i pro neaktivní členství, ale podle `stranky-nema-clenstvi` (obr. 2) klik na dobití ActiBonů zobrazí blokující modal „Momentálně není možné dobit ActiBony, protože nemáte aktivní členství“. Není jasné, zda má být dlaždice viditelná (a jen blokovaná) nebo skrytá.
- **Styl**: screenshot je starý Balsamiq mockup v rámu prohlížeče, zatímco ostatní Home screenshoty (`business-021/022/023-clean.png`) jsou nové čisté rendery – je potřeba sjednotit vzhled a texty.
- Není specifikováno, zda se po kliknutí na „Koupit/Aktivovat členství“ otevírá nákup služeb jako stránka nebo modal, ani jaké členství lze vybrat.
- Chybí: přesný mechanismus prodloužení/aktivace po platbě, notifikace, co se stane s existujícími daty.


## ActiJobs Business — Pozastavené členství - pohled administrátora

- **ID:** `business/predstrankapro-firmy-a-home/pozastavene-clenstvi-pohled-administratora` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pozastavene-clenstvi-pohled-administratora
- **Důvod pozastavení**: text „neuhrazená platba“ vs. screenshot „Ověřuje se identita vaší firmy“ vs. mockup `stranky-pozastavene-clenstvi-ii` „Opakované vulgarity ve vašich nabídkách“. Není jasné, kolik důvodů existuje a zda se zobrazují stejně.
- **Odkaz na řešení**: text odkazuje na „Objednávky a faktury“; UI má „Více info zde“ a ⓘ → info modal (kde je v mockupu fialová poznámka, že finální řešení ověření datovou schránkou/stránkou „O účtu“ ještě není rozhodnuté).
- **Starší mockup** `home.png` v knize Speciální stavy má v horním proužku „Členství CLASSIC je platné ještě 325 dní“ a jen 3 řádky v Přehledu nabídek / 3 v Přehledu uchazečů – rozpor s tímto čistým renderem (4 řádky + Zablokované).
- Není vysvětleno, jak dlouho pozastavení trvá a jak se prodlužuje členství po ověření (řešeno v info modalu druhé stránky).
- Chybí: zda administrátor vidí tlačítko na vyřešení/platbu, či jen info.


## ActiJobs Business — Aktivní členství - pohled uživatele

- **ID:** `business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-uzivatele` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-uzivatele
- **Chybí klíčový screenshot modalu** „Nová pro firmy dodat AB“ – text ho popisuje, ale přiložený obrázek ho neobsahuje. Není jasné, kde/čím se okno otevírá (kliknutí na co, když dlaždice Dobít ActiBony na Home není?).
- **Viditelnost peněženky**: text „podúčet jen vidí stav peněženky“ vs. screenshot bez Souhrnu ActiBonů / Souhrnu placených inzercí.
- Formulace „Nová pro firmy dodat AB“ je nejasná (pravděpodobně název tlačítka/okna pro dobití ActiBonů) – chybí přesné UI labely.
- Chybí: jaké další funkce podúčet nemůže (text jen obecně „některé další funkce“), kde se nastavují práva (odkaz „Práva uživatele“), zda je rozdíl mezi „uživatelem“ a „podúčtem“.


## ActiJobs Business — Homepage a přihlášení

- **ID:** `business/predstrankapro-firmy-a-home/homepage-a-prihlaseni` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/homepage-a-prihlaseni
- **Chybí obrázek** – stránka je zcela bez screenshotů; text sám přiznává, že podklad není rozpracovaný.
- Otevřené otázky:
  - Jak vypadá business homepage po spuštění projektu (rozcestník, landing, přihlášení)?
  - Jak vypadá přihlašovací formulář pro firmy (pole, labely, zapomenuté heslo, „zůstat přihlášen“, registrace, chybové stavy)?
  - Je přihlášení pro firmy oddělené od „Přihlášení uchazeče“? (Mockupy v `uzivatel-nema-prava` obr. 12–14 používají stránku „Přihlášení uchazeče“ pro chybové stavy účtu.)
  - Kam vede přihlášení firmy (Home firemního účtu ve stavu aktivní/neaktivní/pozastavené členství)?
  - Je odpočet na business homepage totožný s Předstránkou, nebo je mezi nimi rozdíl?


## ActiJobs Business — Pro firmy

- **ID:** `business/predstrankapro-firmy-a-home/pro-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pro-firmy
- **Chybí blok „postup jak to funguje“** (text ho zmiňuje, screenshot ne).
- **FAQ** je v mockupu jen s lorem ipsum a slovem „Otázka“ – nejsou skutečné otázky/odpovědy ani vidět rozbalovací interakce; nelze ověřit chování akordeonu.
- Screenshot je téměř identický s Předstránkou (`business-020-clean.png`) – liší se jen hero (bez odpočtu, text „Roční členství s neomezenou inzerci práce již za 7 999 Kč“, tlačítko „Registrace inzerenta“ místo „Registrujte vaši firmu“) a hlavičkou (přidáno „Pro uchazeče“). Není jasné, zda jde o dvě samostatné stránky, nebo stejnou šablonu v různém stavu (před/po spuštění).
- Text zmiňuje „uživatelé“ ve mřížce výhod, ale dlaždice jsou konkrétně: Inzerce pracovních nabídek, Správa odpovědí, Roční inzerce od 999 Kč, ActiBony, Roční neomezená inzerce od 7 999 Kč, Zvýraznění/zvýhodnění, Správa inzerátů, Transparentní systém kreditů.
- Chybí skutečné texty FAQ, cílové URL tlačítek (jen obecně registrace / ceník / nákup), jazykové varianty.


## ActiJobs Business — Přehled

- **ID:** `business/cenik/prehled` · **URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/prehled
- Menší nekonzistence v názvech: v kartách členství PLUS/PREMIUM je „33% sleva na zvýraznění inzerce“ / MAXI „50% sleva na zvýraznění inzerce“, v Porovnání je řádek „Sleva na zvýhodněnou inzerci“ – terminologie zvýraznění vs. zvýhodnění.
- Ceník inzercí uvádí pro SILVER/GOLD/PLATINUM „Logo“ ✓ jen u GOLD/PLATINUM, „Grafické zvýraznění“ ✓ jen u GOLD/PLATINUM, „Horká nabídka“ jen PLATINUM 14 dní – odpovídá kartám členství? (PLUS/PREMIUM mají „Logo v inzerátech“, MAXI „Významný zaměstnavatel“; karty členství nepopisují Horkou nabídku – je jen v ceníku inzercí.)
- Cena PREMIUM: karta uvádí „33% sleva na zvýraznění inzerce“ a v ceníku inzercí jsou u PREMIUM přeškrtnuté ceny GOLD 1 000 AB (−33 %) a PLATINUM 2 000 AB (−33 %) – sedí.
- Odkaz „zde“ u slev pro státní a veřejnou správu nemá v podkladu cílovou URL.
- Odkazy „Porovnání“ a „Zavřít“ v modálu: není popsáno, zda „Porovnání“ přepne obsah modalu, nebo otevře nové okno/stránku.
- Chybí: informace o DPH sazbě, měně (Kč/AB), platnosti cen, způsobu nákupu/zvýhodnění.


## ActiJobs Business — Porovnání

- **ID:** `business/cenik/porovnani` · **URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/porovnani
- Text nazývá řádek „Sleva na zvýraznění inzerce“ (v Přehledu karty členství) vs. „Sleva na zvýhodněnou inzerci“ (tabulka Porovnání) – terminologická nekonzistence.
- Titulek modálního okna je „Ceník“ (ne „Porovnání“) – v modálu není vidět, zda je otevřený Přehled nebo Porovnání kromě obsahu (tabulka vs. karty).
- Hodnoty v tabulce jsou kombinací ✓/×/textu; text zmiňuje „odlišeny barvou“ – na screenshotu jsou převážně šedé/teal odstíny a ✓/×, bez výrazného barevného kódování (kromě přeškrtnutých cen a červených %).
- U řádku „Inzerce zdarma“ je v Porovnání u PREMIUM „Automatický top 4x“ a „Grafické zvýraznění ×“ (shodné s Přehledem); u MAXI „6x“ a ✓. Sedí s Ceníkem inzercí (SILVER 4x, GOLD 6x).
- Není popsáno chování tlačítka „Přehled“ v modálním okně (zda v modálu existuje – na obr. 2 je místo něj jen „Zavřít“).
- Cíl odkazu „zde“ není v podkladu.


## ActiJobs Business — Info a nápověda

- **ID:** `business/cenik/info-a-napoveda` · **URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/info-a-napoveda
- **Podtitul modalu č. 2**: obrázek má „Inzerce zdarma v rámci členství“, text stránky má nadpis „Inzerce zdarma – neomezené množství“ (v ceníku je tato položka u členství CLASSIC popsaná jako „Neomezený počet inzerci BRONZE zdarma“). Pravděpodobně copy-paste chyba v mockupu.
- **Drobné textové rozdíly**: „Sleva na inzerce…“ (bez čárky) vs. text „Sleva na inzerce, které…“; text u Významného zaměstnavatele používá uvozovky ‚‘ vs. obrázek „“ – kosmetické.
- **Odkazy na další témata**: v Ceníku/Porovnání jsou ikony ⓘ i u položek „Platnost členství“, „Uživatelský účet“, „Inzertní profil“, „Správa inzerátů“, „Správa odpovědí“, „Horká nabídka“, „Automatický top“, „Vystavené“, „Grafické zvýraznění“ – tato stránka obsahuje jen 6 modalů, další témata nejsou zdokumentovaná.
- Není popsáno, zda se modal dá zavřít klikem mimo okno / Esc (na obrázcích jen X).
- Chybí nadpis/podtitul „Inzerce zdarma – neomezené množství“ jako samostatný modalní podtitul.


## ActiJobs Business — Modální okno speciální slevy

- **ID:** `business/cenik/modalni-okno-specialni-slevy` · **URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/modalni-okno-specialni-slevy
- Text zkresluje právní formy: „100 (fyzická osoba)“ vs. screenshot `100. Podnikající osoba tuzemská`; text vynechává „dle živnostenského zákona“ u 101 a „zapsaný v obchodním rejstříku“ u 104.
- Text nazývá 100/101/104 „kódy na míru“, screenshot je prezentuje jako právní formy subjektů s nárokem na slevu (pravděpodobně kódy právních forem, ne slevové kupóny).
- Není uvedeno, odkud se modal otevírá (jaké tlačítko/odkaz na ceníku nebo v nákupu služeb) ani zda je dostupný nepřihlášeným.
- Chybí informace, zda se ceny SOLO/TRIO/CLASSIC vztahují k ročnímu nebo jinému období (screenshot jen částka).


## ActiJobs Business — Stránka nákup služeb v defaultním stavu

- **ID:** `business/nakup-sluzeb/stranka-nakup-sluzeb-v-defaultnim-stavu` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/stranka-nakup-sluzeb-v-defaultnim-stavu
- Text: „bloky Objednávka (balíček členství, počet ActiBonů), Fakturační údaje, Promo kód, Platební metoda a Souhrn“ vs. screenshot: karta `Objednávka` (Členství, AktiBony) + karta `Souhrn` (ceny, Fakturační subjekt, Promo kód, interní číslo, Platební metoda, Pokračovat).
- Poznámka pro vývoj říká, že fakturační subjekt se v objednávce nemění, ale screenshot u něj ukazuje ikonu úpravy (tužka).
- Text zmiňuje, že dokud visí nedokončená objednávka, musí být viditelná – v defaultním screenshotu žádný blok nedokončené objednávky není (řeší jiné stránky).
- Není popsáno, zda jsou `Členství`/`AktiBony`/`Platební metoda` povinné a jaké chybové hlášky se zobrazí při kliku na `Pokračovat` bez vyplnění.
- Není jasné, co přesně dělá ikona úpravy u fakturačního subjektu (otevírá `Fakturační údaje`?).


## ActiJobs Business — Souhrn

- **ID:** `business/nakup-sluzeb/souhrn` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn
- **Text vs. screenshot – řádky souhrnu:** text `Balíček`, `Délka`, `Cena` vs. screenshot `Členství CLASSIC`, `30 000 AB`, `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`; pole/řádek `Délka` na screenshotu není.
- **Text vs. screenshot – warning:** text „oranžové upozornění, pokud účet není aktivní“ vs. screenshot warning k ověření identity firmy u první objednávky.
- **Název firmy ve warningu:** fakturační subjekt `Google Czech Republic s.r.o.` vs. warning „Platbu proveďte z účtu patřící firmě "Microsoft Czech Republic s.r.o."“ (zjevně mockupová nekonzistence).
- **Ikona editace u fakturačního subjektu** vs. pravidlo „fakturační subjekt se bere z účtu; uživatel ho v objednávce nemění“.
- Není vysvětleno, jak se mění souhrn při uplatnění promo kódu (přidává řádek? mění cenu?) – screenshoty jiných stránek ukazují např. `+ 30 000 AB` nebo `- 1 999 Kč`.
- Chybí stav neaktivního účtu, který text zmiňuje.


## ActiJobs Business — Souhrn - Stavy summary listu

- **ID:** `business/nakup-sluzeb/souhrn-stavy-summary-listu` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-summary-listu
- **Hlavní rozpor:** text o skrývání prázdných řádků a pruzích „akce, roční členství“ vs. screenshot variant `Nabídka na míru` / `Sleva na objednávku`.
- Chybí screenshot stavu, kde je řádek skrytý (např. prázdný promo kód) – pravidlo je jen v textu.
- Není vysvětleno, co přesně spouští pruh `Sleva na objednávku` (promo kód? akce? sleva pro vybrané subjekty?) a zda lze kombinovat `Nabídka na míru` a slevu.
- Není uvedeno, zda se sleva počítá z ceny bez DPH (ve screenshotu ano, řádky jsou bez DPH).
- Výraz `summary list` vs. `Souhrn` karta – terminologie.


## ActiJobs Business — Souhrn - Nabídka na míru

- **ID:** `business/nakup-sluzeb/souhrn-nabidka-na-miru` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-nabidka-na-miru
- **50 000 AB vs. 60 000 AB:** uplatněný kód GTUDI500 má podřádek `Členství PREMIUM, 50 000 AB`, ale Nabídka na míru obsahuje `60 000 AB` (+ 5 600 AB za kompenzaci). Není jasné, jak kód do složení zasahuje (možná jen popis benefitu kódu).
- Chybí checkbox `Objednáváme službu jako veřejná správa` a oranžový warning „Pouze u první platby“, které jsou na souhrnu jinde – není jasné, zda se na nabídku na míru nevztahují, nebo jde jen o jiný stav/screenshot.
- Není popsáno, jak se nabídka na míru vytváří/konfiguruje (stránka `Nabídka na míru` mimo batch).
- Není vysvětleno, zda lze na nabídku na míru uplatnit slevu (`Sleva na objednávku` na stránce `Souhrn - Stavy summary listu`).
- Není zřejmé, proč je u fakturačního subjektu ikona editace, když se dle vývojové poznámky nemění.


## ActiJobs Business — Offline převod

- **ID:** `business/nakup-sluzeb/offline-prevod` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/offline-prevod
- **Hlavní rozpor:** text „Modální okno: stejné informace v modálním okně (číslo účtu, variabilní symbol, částka, QR)“ vs. screenshot 2 = modaly `Storno objednávky` + `Platba online` (výběr banky). Buď text popisuje starší/plánovaný modal, nebo je popis špatný.
- Text v `Zadání` zmiňuje „okno“ po zvolení offline platby, které se zavře – jaké okno to je (rekapitulace?) není na této stránce vidět.
- Není popsán důsledek `Stornovat` (zmizí nedokončená objednávka? lze pak vytvořit novou?) ani kde se stornovaná objednávka zobrazí.
- Není popsáno, co se stane po kliku `Ponechat` (jen zavření modalu) – implikováno.
- Není vysvětleno, jak přesně probíhá „spárování platby“ (automaticky párování podle VS? ručně? časový limit po splatnosti?).
- Patička ukazuje `Přihlášení`/`Registrace` i při přihlášeném uživateli – mockup nekonzistence.
- Odkaz `Detail objednávky` míří do knihy `muj-ucet-sUe` (`detail-Usw`), ale screenshot je v sekci `Nákup služeb` – vztah mezi stránkou objednávky a detailem objednávky není na stránce popsán.


## ActiJobs Business — Souhrn - Stavy fakturačního subjektu

- **ID:** `business/nakup-sluzeb/souhrn-stavy-fakturacniho-subjektu` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-fakturacniho-subjektu
- **Obsah komponenty:** text („název a adresa subjektu, IČO a DIČ, typ platby“) vs. screenshot (jen název + IČO, žádná adresa/DIČ/typ platby – ty jsou až v rekapitulaci).
- **„Subjekt se v objednávce nemění“** vs. přítomnost dropdown šipky a ikony editace na screenshotu. Možná jde o rozdíl mezi výběrem jiného subjektu z účtu a úpravou fakturačních údajů – není vysvětleno.
- **Viditelnost checkboxu jen pro firmu:** není dodán screenshot ne-firemního subjektu ani vysvětlení, proč má Stav 1 (dropdown) checkbox skrytý a Stav 2/3 viditelný (jiný subjekt? jen skrytý kvůli ukázce?).
- Chybí popis chování po kliku na šipku (seznam subjektů?) a po kliku na editaci.
- Není uvedeno, zda zaškrtnutí checkboxu mění DPH/souhrn (zůstává DPH 21 %) nebo jen textaci dokladu.


## ActiJobs Business — Souhrn - Promokody

- **ID:** `business/nakup-sluzeb/souhrn-promokody` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-promokody
- **Stejný kód GTUDI500, různý benefit:** zde `+ 30 000 AB` vs. na stránce `Souhrn - Nabídka na míru` `Členství PREMIUM, 50 000 AB`. Možná mockup nekonzistence, nebo kód mění benefit podle kontextu objednávky – není vysvětleno.
- Chybí screenshot potvrzovacích oken pro jednotlivé typy kódů (`Nepodmíněný`, `Podmíněný`, `Nabídka na míru`) – jsou jen odkazy.
- Není ukázáno, jak vypadá „seznam“ více uplatněných kódů (lze kombinovat? jeden koš na kód?).
- Není vysvětleno, co dělá validace při prázdném vstupu nebo při síťové chybě.
- Není popsáno, zda uplatnění kódu mění řádky souhrnu okamžitě nebo až po potvrzení.


## ActiJobs Business — Rekapitulace objednávky

- **ID:** `business/nakup-sluzeb/rekapitulace-objednavky` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/rekapitulace-objednavky
- **Aritmetika:** 19 999 + 45 000 = 64 999 Kč vs. uvedená cena bez DPH 45 999 Kč (rozdíl 19 000 Kč). Čísla 45 999 / 9 660 / 55 659 jsou shodná s objednávkou CLASSIC 999 Kč + 50 000 AB 45 000 Kč na stránce `Offline převod` – jde zjevně o mockupovou nekonzistenci.
- **Chybějící „doba“:** text „členství a doba“ – na screenshotu není délka/období členství.
- **Souhlas:** text obecně „zaškrtávací pole souhlasu“; screenshot konkrétně „Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.“ Není zobrazen nezaškrtnutý stav ani validační hláška.
- Není vysvětleno, zda je `Objednáváme službu jako osoba nepovinná k dani` na screenshotu jen zobrazení příznaku nebo další checkbox (vypadá jako text s fajfkou, ne jako interaktivní checkbox – na rozdíl od komponenty souhrnu).
- Text zmiňuje „Délka“ i na stránce Objednávka, ale v rekapitulaci není – nekonzistentní terminologie.
- Chybí screenshot stavu „bez zaškrtnutí souhlasu“ a chování tlačítka `Objednat a zaplatit`.
- Není popsáno, co se stane po kliku `Zrušit` (zavření modalu? návrat na Nákup služeb se zachováním rozepsané objednávky?).


## ActiJobs Business — Souhrn - stavy Platební metody

- **ID:** `business/nakup-sluzeb/souhrn-stavy-platebni-metody` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-platebni-metody
- **Terminologie a obsah:** text „karty Platba kartou, Bankovní převod a případně Splátky, u každé popis a informace o zpracování“ vs. screenshot select s hodnotami `Fio banka`, `Proforma faktura`, `Platební karta`; `Splátky` nikde.
- **Nedostupné metody:** text vyžaduje vizuálně odlišenou a neklikatelnou nedostupnou metodu – žádný screenshot takový stav neukazuje; není známo, které metody jsou za jakých podmínek (stát/členství) nedostupné.
- **Název firmy ve warningu:** `Microsoft Czech Republic s.r.o.` vs. fakturační subjekt `Google Czech Republic s.r.o.` (mockup nekonzistence).
- **Modaly `Platební metoda` vs. `Platba online`:** na této stránce modaly bez tlačítek `Zrušit`/`Zaplatit`; na stránce Offline převod je modal `Platba online` se stejnými bankami a tlačítky. Není jasné, zda jde o stejný modal s variantami, nebo dva různé.
- Není vysvětleno, jak se z modalu `Platební metoda` potvrzuje výběr (klik na řádek banky rovnou zavře modal?).
- Text zmiňuje „informace o zpracování“ u metod – na screenshotu není žádný čas zpracování ani poplatek.
- Chybí stav, kdy je `Platební karta` nedostupná (první objednávka) – na screenshotu je prostě bez warningu.


## ActiJobs Business — Nedokončená online platba

- **ID:** `business/nakup-sluzeb/nedokoncena-online-platba` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nedokoncena-online-platba
- **Hlavní rozpor:** text „modální okno s informacemi k objednávce a platebními údaji“ vs. screenshot 2 = `Storno objednávky` + `Platba online` (výběr banky). Stejný obrázek je i na stránce `Offline převod` (jen s jiným popisem) – pravděpodobně mockupová záměna/textový popis neodpovídá.
- Text „zaplatit znovu nebo pokračovat“ vs. tlačítko `Zrušit` na screenshotu.
- Platební metoda na objednávce `Online převodem ČSOB` vs. modaly s bankami bez předvýběru / s ukázkou `Air Bank` – není vysvětleno.
- Důsledek `Stornovat`: zmizí nedokončená objednávka? přejde do stavu stornováno? lze vytvořit novou? Není popsáno.
- Není popsáno, jak dlouho nedokončená objednávka blokuje novou (splatnost 20.05.2021? expirace?).
- Není popsáno, zda jde o stejný modal `Platba online` jako na stránce Offline převod (tam je popis „Platba online“, tady také; na stránce platebních metod je „Platební metoda“ bez tlačítek).
- Chybí stav po úspěšném opakovaném `Zaplatit` (přechod do `zaplaceno`).


## ActiJobs Business — Objednávka

- **ID:** `business/nakup-sluzeb/objednavka` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka
- **Obr. 1 „Základní varianta“ vs. text:** text `Balíček členství, Délka a cena` – screenshot nemá `Délku` a je vyplněný (PREMIUM −20 %, 15 000 AB).
- **Obr. 2 „Bez ActiBonů“ vs. text:** text 0 AB / cena jen členství – screenshot 120 000 AB (95 999 Kč) + členství PREMIUM `Zdarma`.
- **Obr. 3 „S ActiBony“ vs. text:** text 5 000 AB / 365 dní – screenshot aktivní PREMIUM, `Máte maximální možné členství`, prázdné `- Vyberte ActiBony -`, 321 dní.
- **MAXI jako maximum vs. aktivace vyššího členství:** obr. 5 (`Aktivní členství MAXI` → `Máte maximální možné členství`) vs. obr. 7 (`Končící členství MAXI` → info pruh `Aktivace vyššího členství`).
- **Doba/„Délka“:** text zmiňuje `Délka` a 365 dní; screenshoty ukazují jen expiraci `Vyprší za X dní <datum> v 1:59`, nikde pole pro výběr doby trvání.
- **Čas „v 1:59“** je na všech screenech stejný a datum 23.07.2025; jde o mockup data.
- **Názvy tierů:** PREMIUM / TRIO / CLASSIC / MAXI vs. na stránce speciálních slev SOLO / TRIO / CLASSIC; vztah PREMIUM vs. MAXI (které je vyšší?) není jasný – v obr. 5 je MAXI maximum, v obr. 3 je PREMIUM maximum.
- Chybí popis, jak se vybírá konkrétní členství (select hodnoty a jejich ceny), a zda lze měnit členství během aktivního.
- Chybí stav „žádné členství“ s prázdnými selecty bez banneru (možná odpovídá default stavu na stránce Nákup služeb).


## ActiJobs Business — Objednávka - Výběr actibonů

- **ID:** `business/nakup-sluzeb/objednavka-vyber-actibonu` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-actibonu
- **Hlavní rozpor:** textový popis (pole `Počet ActiBonů`, dopočet ceny, AB zdarma, přepočet) vs. screenshot (prázdný select `- Vyberte ActiBony -`, žádná cena).
- Screenshot je duplicitní s obrázkem 3 stránky `Objednávka` a na obou stránkách je textem popisován jinak, než co skutečně zobrazuje (5 000 AB / 365 dní nikde).
- Chybí screenshot vybraného balíčku ActiBonů s cenou a AB zdarma (existuje jen na stránce `Objednávka`: 15 000 AB / 14 999 Kč, 120 000 AB / 95 999 Kč + členství PREMIUM zdarma).
- Není vysvětleno, zda je `Počet ActiBonů` volný číselný vstup, nebo select balíčků (screenshot má select).
- Nejsou uvedeny konkrétní hranice balíčků ani chybová hláška při hodnotě mimo rozsah.
- Není popsáno, jak se projeví AB zdarma v souhrnu (řádek zdarma? nižší cena?).


## ActiJobs Business — Objednávka - Výběr členství

- **ID:** `business/nakup-sluzeb/objednavka-vyber-clenstvi` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-clenstvi
- **Obrázek 1 je zcela mimo téma** (ActiAgenti – uložená hledání místo akčního členství). Pravděpodobně chybně vložený obrázek v BookStacku.
- **Textem popsané stavy „Akční členství“ (žlutý pruh „Akce! Zvýhodněná cena členství“) a „Neplatný promo kód“ (červené hlášení „Zadaný promokód je neplatný“) nemají žádný screenshot.** Nelze ověřit jejich vzhled ani přesné chování.
- Text popisuje „modrý pruh Roční členství“ — na screenshotech není modrý pruh, ale černý nadpis + žlutý badge.
- Obrázek 3 má alt „Neplatný promo kód“, ale zobrazuje končící členství; obrázek 4 má alt „Přehled členství“, ale zobrazuje downgrade.
- Není popsáno, jak přesně se výběr členství potvrzuje (klik na balíček? tlačítko?) — na screenshotu 2/3 je jen „Zavřít“; na screenshotu 4 je „Vybrat“.


## ActiJobs Business — Podmíněný

- **ID:** `business/nakup-sluzeb/podmineny` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/podmineny
- **Minimum AB:** text 10 000 AB vs screenshot 18 000 AB.
- **Nejvyšší balíček:** text 100 000 AB vs screenshot 120 000 AB (a ceny v textu nejsou vůbec uvedeny).
- Text popisuje „výběr balíčku AB → potvrzení → kód se uplatní“, ale screenshot neukazuje žádné potvrzovací tlačítko ani způsob výběru řádku (jediné tlačítko je „Zrušit“).
- Screenshot neukazuje, zda lze 15 000 AB balíček (pod minimem 18 000 AB) vůbec vybrat, nebo je zašedlý/neaktivní — řádek vypadá stejně jako ostatní.


## ActiJobs Business — Nepodmíněný

- **ID:** `business/nakup-sluzeb/nepodmineny` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nepodmineny
- Text: „po uplatnění se **sleva** okamžitě projeví v souhrnu i v rekapitulaci“ vs screenshot: „10 000 AB k objednávce zdarma“ (bonus ActiBonů, ne přímá sleva).
- Kód: text „CZ-06-24-Ab-1“ vs screenshot „CZ-06-24-AB-1“.
- Chybí screenshot formuláře pro zadání kódu a screenshot souhrnu/rekapitulace po uplatnění.


## ActiJobs Business — Nabídka na míru

- **ID:** `business/nakup-sluzeb/nabidka-na-miru` · **URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nabidka-na-miru
- Drobná nekonzistence diakritiky v UI („Promokod“, „Nabídku na míru“) vs text.
- Není zdokumentován výsledný souhrn po přidání (odkaz na „Souhrn – nabídka na míru“ není v batchi).
- Není jasné, zda je kód vázán na konkrétního uživatele/firmu (z textu ani obrázku to nevyplývá).


## ActiJobs Business — Rozcestník

- **ID:** `business/muj-ucet-sUe/rozcestnik` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/rozcestnik
- Text (8 kapitol) vs screenshot (10 položek; chybí Zprávy a Nákup služeb v textu, naopak text zmiňuje jen kapitoly, které jsou na screenshotu).
- Placeholder texty v podtitulcích „Zprávy“ („Něco něco“) a „Firmy a subjekty“ („Vaše firmy a subjekty něco něco“).
- Rozdílný název/URL obrázku v BookStack odkazu (Kl8muj-ucet.png) vs lokální soubor (business-038-clean.png).
- Chování zvonku, uživatelského menu a odkazu „Zprávy“ není zdokumentováno.


## ActiJobs Business — Proces nákupu ActiBonů

- **ID:** `business/muj-ucet-sUe/proces-nakupu-actibonu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/proces-nakupu-actibonu
- **Krok 3 vs Krok 4:** text říká, že Krok 3 je „Fakturační údaje a souhrn“ (s tlačítky Zpět a Objednat a zaplatit) a Krok 4 „Potvrzení“ (rekapitulace, Zrušit / Pokračovat). Screenshoty to ukazují podobně, ale Krok 4 je editovatelná obrazovka „Objednávka“ (select balíčku, subjektu, platební metody), ne čistě read-only rekapitulace.
- **Label checkboxu:** text „Objednáváme službu jako veřejná správa“ vs screenshot 3 „Objednáváme službu jako osoba nepovinná k dani“ vs screenshot 4 „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“.
- **Čísla:** Krok 2 vybraný 30 000 AB / 29 999 Kč; Krok 3 50 000 AB / 45 000 Kč (celkem 55 659 Kč); Krok 4 25 000 AB / 22 500 Kč (ale DPH a celkem 55 659 Kč); Krok 5 18 000 AB. Screenshoty nejsou jeden konzistentní průchod.
- **Fio banka:** v Kroku 2 není v seznamu metod, ale v Kroku 3 a 4 je zobrazena jako vybraná platební metoda (Online bankovní převod); seznam metod se tedy mezi kroky liší / mock je nekonzistentní.
- **Text Kroku 3** zmiňuje „IČO“ a „potvrzení aktuálnosti fakturačních údajů“ (checkbox „Fakturační údaje jsou aktuální“), v Kroku 4 odpovídá checkbox už jen „veřejná správa“.
- Chybí obrazovka pro „Vyřídit objednávku“ a průběh po odeslání platby.


## ActiJobs Business — Hlavní stránka + výpis transakcí

- **ID:** `business/muj-ucet-sUe/hlavni-stranka-vypis-transakci` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/hlavni-stranka-vypis-transakci
- **Filtry:** text „Výpis transakcí … samostatný výpis všech transakcí s filtry“ vs screenshot bez filtrů (pouze stránkování 1 / 892).
- **Čísla v mocku:** nesedí součet Zůstatku, nesedí horní zůstatek vs Zůstatek v kartě, „Souhrn placených inzercí“ kopíruje hodnoty ActiBonů.
- **Hlavička:** bez zvonku/notifikací (jen chip uživatele a hamburger), na rozdíl od Rozcestníku (zvonek 26).
- **Patička:** bez tlačítka „Pro firmy“ (na rozdíl od stránek objednávek), obsahuje „Registrace“.
- Chybí popis, co přesně znamenají kategorie SILVER/GOLD/PLATINUM v „Souhrnu placených inzercí“ (vypadá jako zkopírované hodnoty).


## ActiJobs Business — Výpis

- **ID:** `business/muj-ucet-sUe/vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis
- Text „Výpis objednávek a faktur“ vs screenshot: tabulka obsahuje jen objednávky (číslo, datum, stav, částka), žádné faktury ani odkaz na fakturu.
- Všechny taby ukazují „(48)“ a seznam jen 3 řádky — nekonzistentní mock.
- Formát čísla objednávky na výpisu „CZ2030120234897“ vs na detailu „Objednávka 203012569“ a interní číslo „IO36985214789654123“.
- Stav „Čeká na platbu“ (výpis) vs na detailu stejný label, ale částka 55 695 Kč na výpisu vs 55 659 Kč na detailu.
- Není popsáno řazení (nejnovější nahoře? screenshot 16.03.2021 je první, další dvě 02.01.2021).


## ActiJobs Business — Detail

- **ID:** `business/muj-ucet-sUe/detail-Usw` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-Usw
- **Tlačítka storna:** text „Pokračovat a Odstranit (červené)“ vs screenshot „Ponechat“ / „Stornovat“ (červené). Text dále uvádí „klik na Stornovat“ → odpovídá.
- **Tlačítko platby:** text „Akce: klik na Zaplatit“ (pro obecný popis) vs proforma screenshot „Zaplatit online“, online screenshot „Zaplatit“.
- **Text „možnost stáhnout fakturu“** vs screenshot 3 doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad).
- **Čísla dokladů:** zaplacená „Pro forma faktura PF-203-01-2023-25“ vs čeká na platbu proforma „Pro forma faktura 40825215697“ (různé mock hodnoty).
- **Storno u zaplacené objednávky** má být blokované (poznámka pro vývoj) — chybí screenshot blokovaného stavu / chybové hlášky.
- **Stav po dokončení online platby** (přechod na Zaplacená) není vyfocen; chybí také napojení na „Nedokončená online platba“.
- Částka na výpisu objednávek „Čeká na platbu“ je 55 695 Kč, na detailu 55 659 Kč (mock nekonzistence).


## ActiJobs Business — Výpis

- **ID:** `business/muj-ucet-sUe/vypis-hBL` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL
- **Text vs screenshot běžného uživatele:** „vidí jen svůj profil“ vs read-only seznam 4 uživatelů.
- **Chybějící uživatel v běžném pohledu:** admin vidí 5 uživatelů (včetně Martiny Tahavé), běžný uživatel 4 (Martina chybí) — není vysvětleno (možná čekající uživatel se nezobrazuje).
- **Hlavička admin screenshotu:** „Přihlášení“ a „Čeština“ místo uživatelského chipu „frantisek.novak“ + hamburger; logo bez „Business“. Pravděpodobně starší/odlišná varianta UI.
- Text říká „seznam uživatelů se stavem a právy“ — screenshot zobrazuje stavové badge, ale ne přehled práv v řádku.
- Název stránky „Výpis“ vs breadcrumb „Uživatelé“ (admin) / „Uživatelské účty“ (běžný uživatel) vs H1 hero „Přehled uživatelů a jejich práv“.


## ActiJobs Business — Nový uživatel

- **ID:** `business/muj-ucet-sUe/novy-uzivatel` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel
- **Tlačítko formuláře:** text „Tlačítko Vytvořit“ vs screenshot „Uložit“ (a „Vytvořit“ je až v potvrzovacím modalu).
- **Povinnost telefonu:** text „povinné je jméno, příjmení a e-mail“ vs screenshot „Telefon *“ s hvězdičkou.
- **Počet a názvy práv:** text „ukládání ActiBonů, historie objednávek, správa inzercí, správa odpovědí“ (4) vs screenshot 5 checkboxů: „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“.
- **Validace unikátního e-mailu** a chybový stav nejsou vyfocené.
- Není popsáno, jak se liší předvolba telefonu (select s vlajkou) při jiné zemi.


## ActiJobs Business — Detail uživatele

- **ID:** `business/muj-ucet-sUe/detail-uzivatele` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele
- **Důvod pozastavení členství:** text uvádí „např. z důvodu neuhrazené platby“, jiné stránky (Proces nákupu ActiBonů, Nový uživatel - Nelze přidat) uvádějí „z důvodů ověření identity vaší firmy“.
- **Mock data:** administrátor „Vincent Šefík“ má e-mail „františk.manazirek@dobrafirma.cz“; předtím v seznamu uživatelů byl Vincent Šefík s vincent.sefik@dobrafirma.cz a František Manažírek s františk.manazirek@dobrafirma.cz.
- **Text neuvádí** tlačítka „Deaktivovat“/„Aktivovat“, modal „Možnosti“ s konkrétními položkami, štítky členství v hlavičce ani to, že admin detail nemá řádek Stav.
- **Text u „Odkaz vypršel“** opakuje „Výsledek“ dvakrát (potvrzení odeslání nového odkazu + hlášení, že nový odkaz byl odeslán) — ve skutečnosti jde o dva kroky (potvrzovací modal → success modal).
- Chybí screenshot pro potvrzení smazání uživatele, úpravu údajů a úpravu práv (jsou na samostatných stránkách).
- Stav „Čeká se na potvrzení emailu“ na seznamu vs „Čeká na potvrzení uživatele“ v nadpisu stránky.


## ActiJobs Business — Nový uživatel - Nelze přidat

- **ID:** `business/muj-ucet-sUe/novy-uzivatel-nelze-pridat` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel-nelze-pridat
- **Chybný obrázek 3:** alt i pozice odpovídají stavu „Neaktivní členství“, ale obsah je „Uprava názvu profilu“ (Amrest a.s. → Amrest) — nesouvisející obrazovka.
- **Chybí screenshot pro „Neaktivní členství“** (hlášení s tlačítky Zrušit a Objednat členství) — nelze ověřit jeho titulek, ikonu ani text.
- Text „z důvodu ověření identity vaší firmy“ vs screenshot „z důvodů ověření identity vaší firmy“; jinde na stránkách se objevuje i „ověření vaší firmy“.
- Není popsáno, jaké číslo/limit uživatelů odpovídá kterému členství (odkaz na Porovnání členství mimo batch).
- Není vyfocen stav, kdy limit není překročen (přechod na formulář Nový uživatel).


## ActiJobs Business — Editace údajů uživatele

- **ID:** `business/muj-ucet-sUe/editace-udaju-uzivatele` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/editace-udaju-uzivatele
- Stránka [Možnosti](moznosti-RVw.md) popisuje stejný modal odlišně: tlačítka „Zpět / Uložit“ (zde „Zrušit / Uložit“), potvrzení „Opravdu si přejete uložit změny základních údajů?“ (zde „…uložit úpravy základních údajů ?“), hlášení „Úprava základních údajů proběhla úspěšně“ (zde „Základní údaje byly uloženy“). Jde pravděpodobně o dvě vývojové varianty; na stránce Možnosti navíc obr. „potvrzení“ vůbec neodpovídá (viz její poznámka).
- Není doloženo, zda je Email skutečně needitovatelný, nebo jen předvyplněný (šedý vzhled).
- Chybí screenshot modulu „úprava základních údajů“ s ikonou tužky, není tedy vidět kontextový řádek/ikona na obrazovce Detailu uživatele.
- Není uvedena validace telefonu/e-mailu ani chování při nevyplnění povinného pole.


## ActiJobs Business — Práva uživatele

- **ID:** `business/muj-ucet-sUe/prava-uzivatele` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/prava-uzivatele
- Text stránky uvádí první právo jako „Může ukládat ActiBony“, screenshot (i stránka Možnosti) ukazuje „Může utrácet ActiBony“.
- Stránka říká „Otevírá se ikonou tužky v modulu práv“; stránka Možnosti a její screenshoty ukazují vstup přes menu Možnosti → „Upravit práva“. Pravděpodobně existují oba vstupy.
- Není vysvětlena hierarchie odsazení checkboxů (zda je dítě podmíněné rodičem, nebo jen vizuální seskupení).
- Není známa přesná chybová hláška při pokusu nechat účet bez administrátora.
- Text na stránce uvádí titulek „Práva uživatele“, ale modal má titulek „Úprava oprávnění“.


## ActiJobs Business — Možnosti

- **ID:** `business/muj-ucet-sUe/moznosti-RVw` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-RVw
- **Obr. 4 je špatný obsah** (modal „Kde hledám práci“ místo potvrzení „Úprava základních údajů“) — potvrzení je doloženo jen na stránce Editace údajů uživatele.
- Neshoda tlačítek/hlášek mezi stránkami Možnosti vs Editace údajů uživatele: `Zpět/Uložit` vs `Zrušit/Uložit`, „Úprava základních údajů proběhla úspěšně“ vs „Základní údaje byly uloženy“, potvrzení „změny“ vs „úpravy“, „Zpět/Uložit“ vs „Zrušit/Uložit“ u práv.
- Text deaktivačního potvrzení s nabídkami („…změnit mu přiřazení k nabídkám, aby mohl…?“) je v rozporu se screenshotem („…zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“).
- Text checkboxu u smazání: „Uvědomuji si, že smazání uživatele je nevratné!“ vs screenshot „Uvědomuji si že smazání uživatele je nevratná akce“.
- Obr. 13 (deaktivace bez nabídek hotovo) ukazuje „Martina Tahavá“, ačkoli obr. 12 potvrzuje „Norbert Makaví“; jméno je pravděpodobně jen placeholdrem v mocku.
- Na obr. 19 je checkbox „Uvědomuji si…“ nezaškrtnutý, přesto tlačítko „Smazat“ nevypadá jako disabled (na rozdíl od obr. 1 ve Smazat firmu, kde je světle růžové). Není jasné, zda je validace opravdu vynucená na klientovi.
- Chybí screenshot chybového stavu „poslední administrátor“ (blokace deaktivace/smazání).
- Obr. 16–17 ukazují u výběru převodu tlačítko „Zpět“ a u deaktivace obr. 9 „Zrušit“ — drobná nekonzistence.


## ActiJobs Business — Firmy a subjekty – Výpis

- **ID:** `business/muj-ucet-sUe/firmy-a-subjekty-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firmy-a-subjekty-vypis
- Text stránky obsahuje překlepy „Inzertního profilu“ (screenshot „inzertního profilu“) a „ZadáníPo přidání další firmy…“ (spojené nadpisy) — jde jen o formátování zdroje.
- V mocku jsou IČO firem zjevně vymyšlená (89604977, 27604977, 37604977, 61604977, 53604977) a firma „Amrest a.s.“ vs „American restaurant s.r.o.“; nejde o reálná data.
- Text popisuje stav „Firma neprošla schvalovacím procesem“, screenshot alert používá text „Firmu nebylo možné ověřit“ — tj. „neprošla“ = „nepodařilo se ověřit“.
- Není vysvětleno, kdo a kde schvaluje tiket (admin/backoffice), ani zda lze zamítnutou firmu znovu odeslat k ověření (patrně přes kontakt/support).
- Není vidět, zda je na kartu firmy možné kliknout celou plochu, nebo jen na název (detail se otevírá z výpisu firem).


## ActiJobs Business — Registrace nové firmy

- **ID:** `business/muj-ucet-sUe/registrace-nove-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/registrace-nove-firmy
- Text 3. kroku uvádí „tlačítka Upravit, Pokračovat a Zadat znovu“; ve screenshotu je `Upravit` odkaz v patičce karty (s tužkou), `Pokračovat` teal tlačítko a `Zadat znovu` outline tlačítko. Věcně souhlasí.
- Text 4. kroku zmiňuje „potvrzení vlastnictví“, screenshot má zaškrtnutý checkbox `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu`; není vidět, zda je nezaškrtnutý stav blokující.
- Krok 4/5 říká „Tlačítka Zrušit a Registrovat“ — odpovídá.
- Není doložena obrazovka pro „Upravit“ (editace načtených údajů) ani chybové stavy (neplatné IČO, firma nenalezena, nenačtení rejstříku).
- Krok 3 text: „Zařazení subjektu: Ziskový“, modal: „Zařazení: Ziskový subjekt“ — drobný rozdíl labelu.
- „Google Czech Republic s.r.o.“, IČO 27604977, adresa Stroupežnického 3191/17 jsou mock data.


## ActiJobs Business — Detail firmy

- **ID:** `business/muj-ucet-sUe/detail-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-firmy
- U „Firmy nebyla schválena“ i „Firma se schvaluje“ je vyplněné `Datum ověření 13.02.2022`, což nedává smysl (firma ještě neověřena) — pravděpodobně mock data.
- Všechny varianty ukazují stejné datum ověření i pro aktivní stav; není popsáno, kdy se datum ověření nastavuje.
- Není popsáno, kdy přesně nastane stav „Neaktivní bez alertu“ (obr. 4) vs „Neaktivní – nebyla schválena“ vs „Neaktivní – schvaluje se“ (patrně deaktivovaná dříve aktivní firma).
- Text popisuje „Detail firmy“ jako modal s akcí Možnosti; na obr. 1 chybí tlačítko Možnosti (jen Zavřít).
- Není vysvětleno, proč je u neschválené firmy dostupné Smazat, ale u rozepsané schvalované jen Zavřít.


## ActiJobs Business — Možnosti firmy

- **ID:** `business/muj-ucet-sUe/moznosti-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-firmy
- Stránka se jmenuje „Možnosti firmy“, ale modal má v hlavičce jen „Možnosti“.
- Není vidět, zda se modal otevírá jako samostatný dialog nad detailem firmy, nebo nahrazuje obsah detailu (patrně overlay).
- Není doložen stav, kdy je `Smazat` nebo `Aktivovat` nedostupné (blokace se řeší až v potvrzovacím dialogu).


## ActiJobs Business — Aktivovat firmu

- **ID:** `business/muj-ucet-sUe/aktivovat-firmu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/aktivovat-firmu
- Text uvádí hlášku s tečkou „Tato firma byla úspěšně aktivována.“, screenshot bez tečky.
- Není popsáno, zda je aktivace vázána na nějaké podmínky (např. ověření firmy, členství) — na rozdíl od deaktivace/smazání zde žádná blokace zmíněna není.
- Verze screenshotů (`-v3`, `-v4`) naznačuje opakované úpravy mocku.


## ActiJobs Business — Deaktivovat firmu

- **ID:** `business/muj-ucet-sUe/deaktivovat-firmu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/deaktivovat-firmu
- Text uvádí „Firma je přiřazená k inzertnímu profilu“ (s překlepem); screenshot v contact sheetu odpovídá textu (drobné písmo, nelze 100% rozlišit „přiřazená“ vs „přiřazená“).
- Text uvádí hlášku s tečkou „Tato firma byla úspěšně deaktivována.“, screenshot bez tečky.
- Není popsáno, zda lze deaktivovat firmu, která je `Fakturační subjekt` (hlavní firma účtu) — pravděpodobně by mohla být vázána na inzertní profil, ale není doloženo.
- Není vysvětleno, co se stane s nabídkami firmy po deaktivaci (na rozdíl od uživatele).


## ActiJobs Business — Smazat firmu

- **ID:** `business/muj-ucet-sUe/smazat-firmu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/smazat-firmu
- Text uvádí důvod „Firma je přiřazená k inzertnímu profilu“ (překlep); screenshot odpovídá (drobný text).
- Text uvádí výsledek s tečkou „Tato firma byla úspěšně smazána z účtu.“, screenshot bez tečky.
- Není popsáno, zda se smazáním firmy se mažou i její nabídky/historie, nebo jen odpojí od účtu.
- Není doloženo, zda je blokace „přiřazená k inzertnímu profilu“ stejná i pro neschválenou firmu (v Detailu neschválené firmy je tlačítko Smazat dostupné).
- Není vysvětleno, zda může uživatel smazat hlavní `Fakturační subjekt` účtu.


## ActiJobs Business — Detail

- **ID:** `business/muj-ucet-sUe/detail-TBt` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-TBt
- Text nadpisu uvádí „Nevyvěřeno“ (překlep); screenshot má `Neověřeno`.
- Text: „údaje firmy a oranžové upozornění na neověřený stav“ — screenshot 1 žádné upozornění/alert nemá, pouze žlutý badge `Neověřeno`.
- Text popisuje stav „Nepodařilo se ověřit“ jako „účet čeká na ruční ověření“, ale screenshoty i stránka Nepodařilo se ověřit ukazují samoobslužné ověření kódem z datové schránky (tlačítka Ověřit → Vložit ověřovací kód).
- Na screenshotu 2–4 je v hlavičce navíc `Členství je pozastaveno`, což text této stránky vůbec nezmiňuje.
- Screenshot 5 je starší (zachycuje browser chrome a URL `http://www.actijobs.cz`) vs čisté screenshoty 1–4, 6; obsahově ale odpovídá.
- Chybí stav „Ověřeno bankovním účtem s upravenými daty“ popsaný v textu — screenshot 5 ho zobrazuje, ale badge je stále jen `Ověřeno bankovním účtem` + barevná pole (žádný zvláštní stavový štítek).
- Není popsáno, jak se ověření bankovním účtem spouští (automaticky? uživatelem?) — na stránce není žádné tlačítko pro bankovní ověření.
- Text zmiňuje „změnová vrstva“ jen v poznámce pro vývoj; nejsou popsány důsledky pro fakturaci.


## ActiJobs Business — Úprava fakturačních údajů

- **ID:** `business/muj-ucet-sUe/uprava-fakturacnich-udaju` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/uprava-fakturacnich-udaju
- Text 2. kroku: „pole Název subjektu, Adresa, IČO, DIČ, Typ poplatníka DPH, Stát... tlačítka Zpět / Pokračovat“ vs screenshot: `Název společnosti`, `IČO`, `DIČ` (+ checkbox `Nejsme plátci DPH`), `Země sídla *`, `Ulice a číslo popisné/orientační *`, `Město *`, `PSČ *`, tlačítka `Zrušit / Pokračovat`. Žádné pole „Typ poplatníka DPH“ ani „Stát“ v tomto znění; „Adresa“ je rozdělena na Ulice/Město/PSČ.
- Text uvádí tlačítko „Zpět“ ve formuláři, screenshot má „Zrušit“.
- Text varování říká „Aktualizovali jste naposledy …“, screenshot `Aktualizováno z rejstříku 04.11.2023 - 15:35`.
- Varování o DIČ (interní kontrola až 48 h) je na screenshotu 5, ale text stránky ho vůbec nezmiňuje.
- Varianta s přidáním města `Praha 6 - Dejvice` a křížkem × není v textu popsána (pravděpodobně našeptávač/validace města proti rejstříku).
- Není popsáno, zda lze měnit i IČO (na screenshotu bez ikony tužky) a kdo schvaluje tiket `Schválení fakturačních údajů`.
- Není popsán chybový stav validace povinných polí.


## ActiJobs Business — Nepodařilo se ověřit

- **ID:** `business/muj-ucet-sUe/nepodarilo-se-overit` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nepodarilo-se-overit
- Text 2. kroku: „Výsledek: pole pro vložení kódu… Co je vidět: stejné okno s vyplněným kódem.“ Obr. 3 ukazuje **prázdné** pole, obr. 4 je stránka s tlačítkem `Vložit ověřovací kód`, ne okno s vyplněným kódem — chybí důkaz stavu s vyplněným kódem.
- Text u Kroku 2 říká „Akce: klik na Odeslat kód → pole pro vložení kódu“; není jasné, zda jde o stejný modal přepnutý na krok 2 (screenshot 3 má podtitulek `Vložení ověřovacího kódu`), nebo nové okno.
- Text o omezení pokusů je jen v poznámce pro vývoj; chybí číslo limitu, hláška po vyčerpání i UI stav.
- Není doloženo chování odkazu `Klikněte zde` (opětovné odeslání kódu? nový kód? cooldown?).
- Není popsáno, zda lze ověření dokončit i jinak (bankovním účtem) z tohoto stavu — tlačítko `Ověřit` vede na kód z datové schránky.
- Text hlášky úspěchu má neobvyklý slovosled „Ověření společnosti identity proběhlo úspěšně“ — přesně dle screenshotu.


## ActiJobs Business — Nastavení účtu

- **ID:** `business/muj-ucet-sUe/nastaveni-uctu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-uctu
- Rozpor v odkazech: tato stránka má URL `.../page/nastaveni-uctu`, ale stránky Sprava e-mailů i Sprava zařízení odkazují „Nastavení účtu“ na `.../page/rozcestnik`. Jde nejspíš o dvě různé/duplicitní stránky nebo přesunutý slug – v BookStacku je potřeba ověřit, která je kanonická.
- „Změna hesla“ a „Změna e-mailu“ nemají žádné zadání (čeká na podklad) – chybí UI, validace, chybové stavy.
- Není popsáno, kdo je „admin“ (admin účtu vs. admin portálu) a kde přesně je „správa uživatelských účtů“.
- Není popsáno, které položky vidí podúčet (jen zákaz změny e-mailu je explicitní).


## ActiJobs Business — Správa zasílaných e-mailů

- **ID:** `business/muj-ucet-sUe/sprava-zasilanych-e-mailu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zasilanych-e-mailu
- Název: stránka i nadpis tvrdí „Správa zasílaných e-mailů“, screenshot breadcrumb i veřejný nadpis mají „zasíláných emailů“ (krátké í) – sjednotit.
- Skupinový přepínač u „Informační emaily“ je na obou screenech vizuálně vypnutý (bílý obrys), ale podpoložky jsou zapnuté (teal). Není vysvětleno chování master toggle (tri-state? nezávislý? jen dekorativní?).
- Text říká, že veřejná varianta je pro „uživatele, který není přihlášen nebo je přihlášen jako jiný uživatel“ – není popsáno, jak se pozná/ověří vlastník odkazu (token v URL?) a zda lze nastavení měnit bez přihlášení.
- Chybí popis ukládání (auto-save po přepnutí? žádné tlačítko Uložit na screenshotu) a chybových stavů.
- V obrázku 1 je „Copyright © 2015 ActiUnit s.r.o.“, v obrázku 2 „©2023 ActiJobs.com“ – různé patičky (starší vs. novější screenshot).


## ActiJobs Business — Správa zařízení

- **ID:** `business/muj-ucet-sUe/sprava-zarizeni` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zarizeni
- Text: „Byl jste odhlášen **z** tohoto zařízení.“ vs. screenshot: „Byl jste odhlášen **s** tohoto zařízení“ (gramatická chyba v UI).
- Není popsáno, odkud se berou data o zařízení (User-Agent parsing OS/prohlížeč/verze) a lokalita (IP geolokace) a jak často se aktualizují.
- Není popsáno, zda „Odhlásit všechny“ odhlásí i aktuální zařízení (tedy odhlásí uživatele i z právě používaného prohlížeče) a co se stane uživateli po odhlášení aktuálního zařízení.
- Chybí popis limitů (max. počet zobrazených zařízení, stránkování) a řazení seznamu.


## ActiJobs Business — Zrušení účtu

- **ID:** `business/muj-ucet-sUe/zruseni-uctu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/zruseni-uctu
- „Stav: čeká na podklad“ – celá stránka je jen slovní koncept; chybí obrazovky, kroky několikařázového potvrzení, texty hlášek i tlačítek.
- Není dopsáno, co se stane po uplynutí 30 dnů.
- Není popsáno, co se během uspání stane s daty účtu (zda jsou viditelná pro uchazeče, zda inzeráty zmizí).
- Není popsáno oprávnění: kdo smí účet zrušit (admin vs. každý uživatel vs. podúčet).
- Text „na venek“ je překlep (správně „navenek“).


## ActiJobs Business — Výpis

- **ID:** `business/muj-ucet-sUe/vypis-2Ca` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-2Ca
- Text říká „Schvalování probíhá ve **všech** dnech“, screenshoty (056, detail 065/067/069, modal 059/061) ukazují „ve **všední** dny“ – věcný rozpor (víkendy ano/ne).
- Obrázek 2: karta „Burger King“ má v pruhu „Název "Starbucks" nebyl schválen“ a karta „????“ má „Profil nebyl schválen“ – mock data jsou záměrně promíchaná (název v pruhu neodpovídá názvu karty), je potřeba brát jako ilustraci stavů, ne dat.
- Text u varianty „Profil nebyl schválen“ říká „důvody jsou uvedeny v pruhu“, ale screenshot ukazuje v pruhu jen obecný text o nemožnosti ověření názvu + kontakty (stejný text jako u „Název … nebyl schválen“).
- Odkaz „více zde ›“ nemá v dossieru uvedený cíl.
- Není popsáno, kolik profilů může účet mít (limit) a zda lze profily řadit/stránkovat (při 5 kartách ne).
- Modal Možnosti na screenshotu je pro neaktivní profil (Aktivovat), chybí screenshot aktivního profilu s „Deaktivovat“ (text to tvrdí).


## ActiJobs Business — Přidat profil

- **ID:** `business/muj-ucet-sUe/pridat-profil` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/pridat-profil
- Doba schválení: stránka i detail (061) říkají max. 48 h, modal na screenshotu 059 říká „maximálně 24h“; text stránky Detail i Stavy a pravidla tvrdí, že 48 h je všude.
- „ve všední dny“ na screenshotu 059/061 vs. text „ve všech dnech“ (a „ve všechny dny“).
- Tlačítko „Pokračovat“ je na screenshotu 057 (prázdný formulář) teal – text tvrdí, že je aktivní až po vyplnění povinných údajů; chybí screenshot disabled stavu.
- Nekonzistentní mock data mezi krokem 2 (058), rekapitulací (059) a detailem (061): odkazy, poznámka, název profilu v Základních údajích, počet zaměstnanců, obory, label Firma vs. Zaměstnavatel.
- Není popsáno: validace formátu URL u Odkazu k ověření, limity délek, chybové hlášky, chování „+ Přidat další“ (max. počet odkazů, odebírání), co dělá info ikona u Název profilu, co je „Více info“ odkaz.
- Není popsán proces ověření „Odkazu k ověření“ a „Poznámky k ověření“ (jen že se odesílají ke schválení spolu s profilem).
- Chybí popis, co se stane při zavření X u potvrzovacího modalu (vrátí se formulář?) a u success modalu.


## ActiJobs Business — Detail

- **ID:** `business/muj-ucet-sUe/detail` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail
- Doba schvalování: stránka Stavy a pravidla i banner na detailu říkají 48 h, ale modal u zablokovaného loga (stránka Logo – úprava zablokovaného, obr. qUTimage) uvádí 24 h (a potvrzení názvu na Přidat profil též 24 h).
- Text „ve všech dnech“ vs. screenshoty „ve všední dny“.
- Breadcrumb u obrázků 12–14 je „… - Inzertní profil“ místo „… - Detail profilu“.
- Obr. 13: text říká, že u čekajícího nového loga nelze logo změnit ani smazat, ale screenshot zobrazuje ikony tužky a koše; není jasné, zda jsou disabled nebo jen vizuálně přítomné.
- „Zobrazení loga“: text mluví o „přepínačích“ V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel, ale na screenshotu jde o stavové značky ✓/✗ s info ikonou; není jasné, zda jsou klikací (a kdo je mění), ani co přesně znamenají (otevřená otázka i v textu).
- Hlavička vs. Základní údaje: v aktivním/neaktivním detailu (062/063) je v hlavičce „KFC“, ale Název profilu „Amrest a.s.“; u neschváleného názvu text tvrdí, že profil používá původní název, ale hlavička ukazuje KFC.
- Chybí screenshot Úpravy základních údajů u neaktivního profilu (v původní dokumentaci omylem screenshot Možností) – uvádí stránka Stavy a pravidla.
- Stránka Stavy a pravidla tvrdí, že chybí obrazový podklad pro „Nový název nebyl schválen“, ale tato stránka Detail už obrázek 16 (business-070) obsahuje – open question je zastaralá.
- Hlášky „po schválení profil“ (bez „u“) a „Možné až po schválení názvu profilu“ (místo „profilu“) – nekonzistence textací.
- Text stránky Detail nepopisuje interakci s kliknutím na tlačítko Možnosti u neaktivního profilu a u stavů se zablokovaným logem (jen že je dostupné).
- Otevřené otázky přímo v textu: dopad přepínačů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; co se stane s nabídkami a odpověďmi při smazání profilu.
- Odkazy na stránky, které nejsou v tomto batchi (Nastavení profilu – aktivace/deaktivace/smazání, Název profilu – změna, Firma – změna, Další údaje – úprava) – chování modalů není v dossieru doloženo.


## ActiJobs Business — Možnosti

- **ID:** `business/muj-ucet-sUe/moznosti` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti
- Text hlášky „Možné až po schválení názvu profilu“ je v rozporu s logikou (blokace kvůli schvalování profilu, ne jen názvu) – sama stránka Detail to označuje jako nekonzistenci.
- Stránka nepopisuje, zda se u zablokovaného loga / čekajícího nového loga / čekajícího nového názvu mění nabídka Možností (detail ukazuje jen běžné a „čeká na schválení profilu“ stavy).
- Není popsáno, co se stane po kliknutí na disabled položku (žádná akce?) a zda jde o tlačítko nebo jen řádek.
- Rozcestník „Procesy“ na stránce obsahuje i „Nastavení profilu – aktivace, deaktivace, smazání“ a „Stavy a pravidla (interní)“, které na screenshotu modalu nejsou – jsou to jen odkazy v dokumentaci, ne položky UI.


## ActiJobs Business — Stavy a pravidla

- **ID:** `business/muj-ucet-sUe/stavy-a-pravidla` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/stavy-a-pravidla
- **Tabulka vs. Detail u stavu Neaktivní**: tabulka zakazuje Aktivovat, Firma i Název s hláškou „až po schválení profilu“; stránka Detail ale popisuje Neaktivní (již schválený) profil s modalem Nastavení „Aktivovat“ a Možnosti dostupnými. Tabulka tak slučuje „Neaktivní“ s „ještě neschválený/čeká na schválení“, což je v rozporu s rozdělením stavů (Neaktivní × Odeslán ke schválení).
- **Chybějící řádek** „Nový název nebyl schválen“ v tabulce stavů; navíc otevřená otázka „Chybí obrazový podklad pro stav Nový název nebyl schválen“ je zastaralá – stránka Detail už obsahuje obrázek business-070 (Detail – nový název nebyl schválen).
- **48 h vs. 24 h**: stránka tvrdí 48 h u profilu, názvu i loga (a „poslední rozhodnutí má být 48 h všude“), ale screenshoty modalů (Logo – úprava zablokovaného qUTimage, Přidat profil 059) ukazují 24 h.
- **„ve všech dnech“ vs. „ve všední dny“**: stránka tvrdí všechny dny, screenshoty bannerů a modalů ukazují „ve všední dny“.
- **Chybí obrazový podklad pro Úpravu základních údajů u neaktivního profilu** – potvrzeno, na stránce Detail takový screenshot není.
- Otevřené otázky vypsané na stránce: chybí validace formuláře Nový profil (chybové hlášky, formát odkazu, limity délek); není vysvětlený dopad checkboxů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; není popsaný proces ověření u „Odkazu k ověření“ a „Poznámky k ověření“; mazání profilu nemá popsané potvrzení ani důsledky (co s nabídkami a odpověďmi); není stanoven limit počtu profilů na účet.
- Pravidlo „e-mail + hláška na portálu“ při blokaci – e-mailová notifikace není na žádném screenshotu doložena.
- „Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu“ – není doloženo UI (žádný screenshot).
- Text „Schválení profilem adminem“ je překlep (správně „profilem“? míněno „adminem“).


## ActiJobs Business — Logo – přidání

- **ID:** `business/muj-ucet-sUe/logo-pridani` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-pridani
- Minimální velikost: modal „Minimální velikost loga 300x300px“ vs. placeholder na detailu „Minimální velikost fotografie 300x300px“ (terminologie).
- Není popsána chybová hláška/UI při nevalidním souboru (špatný formát, >5 MB, <300×300 px) – jen seznam validací.
- Není popsáno, co se stane při „Zpět“ z kroku 2 (vrátí se prázdná dropzóna, nebo zůstane náhled?) a při Zrušit po nahrání souboru.
- Není popsáno, kdo/co rozhoduje o tom, že profil „má zablokované logo“ vs. „bez loga“ – plyne to ze stavu profilu.
- Vstupní bod textu „Možnosti → Logo → Upravit“ – u profilu bez loga je položka v modalu Logo stále „Upravit“ (ne „Přidat“), mírně neintuitivní.


## ActiJobs Business — Logo – úprava

- **ID:** `business/muj-ucet-sUe/logo-uprava` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava
- Otevřená otázka přímo v textu: tlačítko „Zrušit“ (screenshot) vs. „Zpět“ (původní podklady) při vstupu z okna Možnosti – potvrdit.
- Chybí popis reakce na nevalidní soubor (chybová hláška, zda lze pokračovat se starým logem).
- Není popsáno, zda „Upravit stávající logo“ jde i u loga, které bylo dříve zablokováno, nebo jen u běžného (u zablokovaného text říká, že volba není dostupná).
- Není popsáno, co přesně znamená „logo není zablokované“ v kontextu stavu profilu (Aktivní/Neaktivní/čeká na schválení).
- Stránka neuvádí, zda změna loga u profilu, který logo mění poprvé po schválení, podléhá nějaké kontrole (pravidla na stránce Stavy a pravidla: zpětná kontrola, tiket jen při nápravě po blokaci).


## ActiJobs Business — Logo – úprava zablokovaného

- **ID:** `business/muj-ucet-sUe/logo-uprava-zablokovaneho` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava-zablokovaneho
- **24 h vs. 48 h**: info box na screenshotu i text stránky uvádějí 24 h; stránky Detail / Stavy a pravidla a rozhodnutí říkají 48 h všude – sjednotit UI text.
- **Hláška „Logo bylo úspěšně uloženo“** u odeslání ke schválení – má být „Logo bylo odesláno ke schválení“ (nekonzistence k rozhodnutí).
- Stránka Detail (obr. 067) ukazuje banner „Nové logo bylo odesláno ke schválení / … 48h“, zatímco tento proces v souhrnu slibuje 24 h.
- Chybí popis chybových hlášek při nevalidním souboru.
- Není popsáno, zda lze zablokované logo smazat (tlačítko Smazat je v modalu Logo přítomné; matice ve Stavy a pravidla u „Logo zablokováno“ povoluje Logo včetně smazání; u „Nové logo čeká na schválení“ je smazání uzamčeno).
- Není popsáno, co se stane, když uživatel místo nahrání nového loga klikne na Zablokované logo (není akce) nebo na odkaz „Důvody a řešení“ v detailu.


## ActiJobs Business — Logo – smazání

- **ID:** `business/muj-ucet-sUe/logo-smazani` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-smazani
- Text popisuje tlačítko Smazat jako „červené“; na screenshotu je spíš světle červené/růžové (podobný odstín jako Neaktivní štítek) – kosmetická neshoda.
- Není popsáno, zda se při smazání loga zobrazí ještě nějaká následná ztráta (např. v inzerátech) a zda smazání loga ovlivní příznaky „Zobrazení loga“.
- Není popsán případ, kdy logo nejde smazat (blokace schvalováním) – text pouze odkazuje na Stavy a pravidla; chybí screenshot disabled stavu.
- Není popsáno, zda smazání podléhá schválení (u běžného loga ne, u zablokovaného dle matice ano je povoleno).


## ActiJobs Business — Firma – změna

- **ID:** `business/muj-ucet-sUe/firma-zmena` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firma-zmena
- Na screenshotu 3 je `Změnit` aktivní i bez zaškrtnutého checkboxu, ačkoliv text tvrdí, že bez zaškrtnutí nesmí být potvrzení možné – potvrdit, zda má být ve výchozím stavu neaktivní.
- Nekonzistentní mockup data: název profilu KFC (obr. 3) vs Restaurace Amrest (obr. 4); firma Amrest a.s. (obr. 1) vs Amrest s.r.o. (obr. 3–4); `USAREST sro.` (text) vs `USAREST sro.`/`USAREST s.r.o.`; IČO i DIČ jsou u obou firem stejné (25469874) včetně DIČ bez prefixu CZ.
- Text stránky má větu banneru s čárkou („existují aktivní nabídky, budou…“), screenshot bez čárky.
- Otázka: co se stane, když profil nemá aktivní nabídky – zobrazí se checkbox i varování? Text to nerozlišuje.


## ActiJobs Business — Název profilu – změna

- **ID:** `business/muj-ucet-sUe/nazev-profilu-zmena` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nazev-profilu-zmena
- **Obrázek 2 je chybný** – místo kroku „Dle firmy, vybráno“ ukazuje „Vybrat uchazeče / Tento uchazeč byl přesunut do sekce "Vybraní" / Lenka Malá“; chybí tak důkaz o aktivním tlačítku `Pokračovat` po výběru jiného názvu.
- Kdy nastane varianta B (přímá úprava existujícího vlastního názvu) a kdy varianta C (odeslání nového vlastního názvu ke schválení)? Z obrazovek není jednoznačné – obojí je režim `Vlastní`.
- Má se i u varianty B zobrazit informační box o schvalování? (obr. 6 ho nemá).
- Potvrdit, že změna v režimu `Dle firmy` neprochází schvalováním.
- Text info boxu uvádí „maximálně 24h“, podle rozhodnutí má být 48 h – sjednotit UI i dokumentaci.
- Nekonzistence mockup dat: potvrzení B ukazuje nový název `Restaurace Amrest`, výsledek B `Amrest`; nadpis modalu jednou `Úprava názvu profilu`, podruhé `Úprava názvu`; seznam firem obsahuje `Amrest a.s.` i `Amrest` (nejasné, zda jde o název firmy vs vlastní název profilu).
- Text info boxu mluví o tlačítku „uložit“, ale UI má tlačítko `Pokračovat`.
- Obr. 9 je duplicitní k výchozímu stavu varianty A – není z něj zřejmé, čím se liší „tvorba“ od „úpravy“.


## ActiJobs Business — Další údaje – úprava

- **ID:** `business/muj-ucet-sUe/dalsi-udaje-uprava` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/dalsi-udaje-uprava
- Jak se potvrzuje výběr typu profilu? Screenshot modalu „Typ profilu“ nemá patičku (chybí Zpět/Pokračovat/Uložit) – zda stačí klik na možnost, není jasné.
- Jsou rozsahy počtu zaměstnanců správně? Mezi `2 000 - 2 499` a `2 499 - 2 999` se překrývá hodnota 2 499 – potvrdit, zda je to chyba mockupu.
- Má se ukončení nabídek provést i při změně počtu zaměstnanců nebo oborů, nebo jen při změně typu profilu? Text uvádí jen typ profilu.
- Na screenshotu 3 je červené `Ukončit` aktivní i bez zaškrtnutého checkboxu (obdobně jako u Firmy), text přitom tvrdí, že bez souhlasu ukončení nesmí být možné.
- Neúplný seznam oborů činnosti (screenshot končí na Hutnictví; v textu je „…“).
- Nesoulad mockup dat: obr. 1 má vybraný obor Gastronomie, obr. 6 Administrativu; profil se jmenuje KFC (obr. 3–4), ale v úpravě nefiguruje název profilu.


## ActiJobs Business — Nastavení profilu – aktivace, deaktivace, smazání

- **ID:** `business/muj-ucet-sUe/nastaveni-profilu-aktivace-deaktivace-smazani` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-profilu-aktivace-deaktivace-smazani
- Není jasné, který stav zachycuje obrázek 4 (aktivace nedostupná, smazání dostupné) – pravděpodobně neschválený profil; chybí popis, jak se profil do tohoto stavu dostane a čím se liší od „čeká na schválení“.
- Potvrzení smazání je vizuálně stejné jako u aktivace (teal `Pokračovat`), přesto jde o nevratnou akci – doporučeno červené tlačítko a případně potvrzovací checkbox jako u ukončení nabídek.
- Není definováno, co se stane s nabídkami a odpověďmi navázanými na smazaný profil (soft delete vs tvrdé smazání).
- Text říká, že deaktivace neukončuje nabídky, jen se pod profilem přestanou zobrazovat nové – není jasné, zda stávající aktivní nabídky zůstanou veřejně viditelné.


## ActiJobs Business — Možnosti a základní údaje – stavy

- **ID:** `business/muj-ucet-sUe/moznosti-a-zakladni-udaje-stavy` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-a-zakladni-udaje-stavy
- Nekonzistence hlášky v okně Možnosti: „Možné až po schválení **názvu** profilu“, ale uzamčení se týká celého profilu (čeká na schválení).
- V okně Úprava základních údajů chybí koncovka: „po schválení profil“ místo „po schválení profilu“ (u obou hlášek).
- Okno Úprava základních údajů nemá between obrázky zdroj vstupu (kde přesně se otevírá) – vyplývá jen ze souvisejících stránek.
- Stránka neřeší, jak se profil dostane do stavu „aktivní“ vs „běžně neaktivní“ (řeší stránka Nastavení).


## ActiJobs Business — Události – Odblokování nabídky

- **ID:** `business/muj-ucet-sUe/udalosti-odblokovani-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-odblokovani-nabidky
- Všechny screenshoty mají jako datum „Před 3 hodinami“/stejné číslo `#0000006` a stejná data (mockup) – u detailu událostí chybí pole Datum vyřízení/Vytvořeno, které mají jiné typy událostí (Schválení loga).
- Stav „Vyřízeno“ je na obrazovkách jen jako druhý štítek vedle Schváleno/Zamítnuto, ale `Události – Výpis` ho uvádí jako samostatný stav – není jasné, zda může být událost jen ve stavu `Vyřízeno` bez Schváleno/Zamítnuto.
- Kdo a kde akci Schválit/Zamítnout provádí (admin sekce) není na této stránce popsáno.
- V oznámení se používá odkaz na `Nabídky - Blokované nabídky`, ale v UI knihy Nabídky se kategorie jmenuje `Blokované` / panel blokovaných nabídek – sjednotit název.
- Text uvádí „záložka/sekce“ v uvozovkách; screenshoty ukazují tlačítko `Blokované nabídky` jen ve stavu smazaná, v zamítnutém stavu je jen textový odkaz.


## ActiJobs Business — Události – Ověření identity firmy

- **ID:** `business/muj-ucet-sUe/udalosti-overeni-identity-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-overeni-identity-firmy
- Text u stavu Schváleno zmiňuje „datum vyřízení a řešitel“ – na screenshotu datum vyřízení chybí (na rozdíl od události Schválení loga, kde je `Vytvořeno`/`Vyřízeno`).
- Popisek důvodu se v každém stavu jmenuje jinak (`Důvod neověření identity`, `Důvod neschválení identity`, `Důvod automatického neschválení identity`) – sjednotit.
- U schváleného stavu je zobrazen „Důvod neschválení identity“, i když byla žádost schválena – pravděpodobně jde o původní důvod automatického neúspěchu; nejasné, zda má pole u schváleného stavu být.
- Chybí popis, co přesně uživatel při registraci vyplňuje a jak „platební metoda“ ověřuje identitu (mimo rozsah stránky).
- Všechny stavy mají stejné číslo `#0000006` a stejná data (mockup).


## ActiJobs Business — Události – Převzetí již zaregistrované firmy

- **ID:** `business/muj-ucet-sUe/udalosti-prevzeti-jiz-zaregistrovane-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-prevzeti-jiz-zaregistrovane-firmy
- Text uvádí, že detail zobrazuje „datum vyřízení a řešitel“ u Schváleno – screenshot datum vyřízení nemá.
- Text uvádí „ověření inzerenta“ v seznamu polí – na screenshotu není jako samostatné pole (nejspíš jde o e-mail/telefon).
- Mockup: firma k převzetí `Google Czech Republic s.r.o.` má stejnou adresu/IČO/DIČ jako Amrest v jiných událostech (Platnéřská 191/6, IČO 27604977) – mockup data.
- Není popsáno, jaké podmínky vedou ke Schválení vs Zamítnutí převzetí (jen důvod zamítnutí „má ověřenou identitu a majitele“).
- Chybí vazba na obrazovku registrace, kam se po schválení pokračuje (mimo stránku).


## ActiJobs Business — Události – Schválení fakturačních údajů

- **ID:** `business/muj-ucet-sUe/udalosti-schvaleni-fakturacnich-udaju` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-fakturacnich-udaju
- Text zmiňuje tlačítko `Zobrazit fakturační údaje` jen u stavu Schváleno, ale screenshot ho má ve všech třech stavech – sjednotit popis.
- Rozdíl mezi textem a screenshotem: text „otevře detail“ vs. tlačítko v hlavičce sekce `Upravované údaje`; cílový detail fakturačních údajů není v této stránce specifikován.
- Text uvádí „původní a nové DIČ“; screenshot ukazuje formát `- DIČ: …` / `+ DIČ: …` bez vysvětlení legendy (lze odvodit mínus=staré, plus=nové).
- Mockup: všechny stavy mají stejné číslo události `#0000006` a stejná data; chybí pole data vytvoření/vyřízení (na rozdíl od Schválení loga).
- Není popsáno, které další fakturační údaje (kromě DIČ) lze měnit a zda lze měnit více údajů najednou.


## ActiJobs Business — Události – Schválení loga

- **ID:** `business/muj-ucet-sUe/udalosti-schvaleni-loga` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-loga
- Mockup: zamítnuté logo je stejné KFC logo jako schválené, přesto je důvodem „erotický symbol“ – jen ukázková data.
- Ve stavu `Vyřizuje se` je `Vytvořeno` bez času (`01.02.2025`), v ostatních stavech s časem (`01.02.2025 - 11:32`) – sjednotit formát.
- Badge zvonku v hlavičce se liší mezi screenshoty (24 vs 26) – mockup.
- Text i screenshot potvrzují „datum vyřízení“ jen po vyřízení; nejasné, zda se datum vyřízení plní automaticky při rozhodnutí.
- Není popsána validace samotného nahrání loga (formáty, velikost) – patří k procesu nahrání loga.


## ActiJobs Business — Události – Schválení názvu inzertního profilu

- **ID:** `business/muj-ucet-sUe/udalosti-schvaleni-nazvu-inzertniho-profilu` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-nazvu-inzertniho-profilu
- Popisek sekce odkazů se liší: ve Schváleno je „Odkazy na ověření názvu profilu“, ve Vyřizuje se „Vaše odkazy na ověření názvu profilu“, v Zamítnuto „Odkazy na ověření názvu profilu“ – sjednotit.
- V zamítnutém stavu je diff otočený (`+ KFC` / `- Kentucky fried chicken`), ve schváleném `- KFC` / `+ Kentucky fried chicken` – odvoditelné jako „aktuální vs. požadovaný“, ale není to nikde popsáno; doporučit vysvětlující legendu.
- Mockup: oba odkazy mají stejnou hodnotu `www.amrest.cz/KFC` (test „Přidat další“).
- Chybí datum vytvoření/vyřízení (na rozdíl od Schválení loga) – sjednotit napříč detaily událostí.
- Není popsána lhůta schvalování (24 h vs 48 h z `Název profilu – změna`).


## ActiJobs Business — Události – Výpis

- **ID:** `business/muj-ucet-sUe/udalosti-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-vypis
- Text uvádí stav `Vyřízeno` jako samostatný stav („událost je uzavřená“), ale na screenshotu je `Vyřízeno` vždy jako druhý štítek vedle `Schváleno`/`Zamítnuto`, nikdy samostatně – není jasné, zda existuje událost jen ve stavu `Vyřízeno`.
- Relativní čas `Před 3 hodinami` vs. absolutní data `DD.MM.RRRR` – není popsáno pravidlo přepnutí formátu.
- Není popsán prázdný stav výpisu ani chování při 0 událostech.
- Není popsáno řazení (odhad: nejnovější první) ani možnost filtrovat podle typu/stavu.
- Chybí vysvětlení badge `26` u zvonku (počet neupozornění? notifikací?).
- Mockup: stránkování `1 / 892` je zřejmě převzaté z knihy Nabídky (stejné číslo 892 jako u výpisu nabídek).


## ActiJobs Business — Výpis

- **ID:** `business/nabidky-4To/vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis
- Text: „stránkováním a tlačítkem Načíst další“ vs. screenshoty: stránkování `< 1 / 892 >`, žádné `Načíst další`.
- Text: karta obsahuje „mzdové rozpětí“, „informaci o publikaci (Hotová nabídka, Vytvořeno, Aktualizováno)“ a „tři tečky pro možnosti“ – na screenshotu nic z toho není: je tam štítek balíčku (PLATINUM/BRONZE/GOLD/SILVER), štítek `do 16.12.2023 (26 dní)` / `16.12.2023` a jen lupa (bez tří teček).
- Text: „tlačítko Zrušit filtry“ – na screenshotu filtry jen jako štítky s `×`, tlačítko Zrušit filtry není.
- Text: kategorie Blokované = „seznam nabídek se stavem blokace“ – screenshot blokované ukazuje oranžový panel a běžné aktivní karty bez stavu `Blokovaná`; badge Aktivní je `1569/1` (neznámý význam, pravděpodobně 1 blokovaná navíc).
- Screenshot Koncepty: hlavička říká „4 nabídky“, ale viditelné jsou 3 karty; záložka říká 19.
- Text: Koncepty mají „akce“ (množné číslo) – screenshot má jen lupu.
- Počet „4 nabídky“ na stránce při stránkování 1/892 (892 stran × 4 = 3568, ale součet záložek 1569+569+19=2157) – mockup čísla nesedí.
- Lokalita „Německo, Belgie, Holansko“ – překlep (Holandsko) v mockupu.
- Chybí popis, jak přesně se otevírá panel blokovaných nabídek (klik na `1 nabídku`? nebo záložka?) a kde je tlačítko pro přechod na `Blokované` (na screenshotu není 4. záložka, jen oranžový panel).
- Text řadí „Blokované“ mezi kategorie vedle Aktivní/Neaktivní/Koncepty, ale UI ho řeší oranžovým panelem.


## ActiJobs Business — Náhled nabídky

- **ID:** `business/nabidky-4To/nahled-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nahled-nabidky
- Text v úvodu říká, že v hlavičce je vždy titulek „Náhled nabídky“, ale obr. 3 (koncept) má titulek „Náhled konceptu“.
- Text tabulky uvádí jazyky „Angličtina B2, Čeština B2, Němčina, Italština“, screenshoty zobrazují Čeština B2 a Angličtina B2 jako požadované (s úrovní) a Němčina/Italština jako výhodou bez úrovně.
- V náhledu jsou benefity duplicitně ve dvou sloupcích (zjevný mockup artefakt); v konceptu chybí sekce Benefity a jazyky.
- Screenshoty neukazují samotné okno „Možnosti“ (odkazují na stránku Možnosti podle stavu), ani cílovou stránku „důvody a řešení blokace“.
- Odkaz „naleznete zde“ je v textu popsán obecně; není jasné, zda vede na detail blokace, nebo na jinou stránku.
- Není popsáno, zda „Možnosti“ v patičce jsou dostupné i v konceptu (screenshoty konceptu tlačítko Možnosti mají).


## ActiJobs Business — Stavy nabídky

- **ID:** `business/nabidky-4To/stavy-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-nabidky
- Text tvrdí „Nabídka se může nacházet ve čtyřech stavech“, ale výpis má jen 3 záložky (Blokovaná není záložka, projevuje se bannerem „Blokované nabídky“ v Aktivní).
- Akce podle stavů zde: Aktivní „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit“; Neaktivní „Upravit, Inzerovat, Odpovědi, Kopírovat, Smazat“; Koncept „Upravit, Kopírovat, Smazat; Inzerovat nedostupné“; Blokovaná „Upravit, Odpovědi; Odblokovat nabídku“. To je v rozporu s tabulkou na stránce Stavy a pravidla (lišta akcí Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci a Koncept s tlačítkem Inzerovat).
- Formulace „Odblokovat nabídku“ (zde) vs „Odblokovat inzerci“ (Stavy a pravidla).
- Není vysvětleno, proč má Blokovaná jen akce Náhled/Upravit/Odpovědi a jak se liší od obrazovky úprav (na stránce Stavy a pravidla je lišta Náhled · Uložit · Odblokovat inzerci).
- Počty záložek (1569, 569, 19) a „1/892“ jsou vzorová data.


## ActiJobs Business — Filtry a hledání

- **ID:** `business/nabidky-4To/filtry-a-hledani` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/filtry-a-hledani
- Label „Inzertní profil“ je oranžový (odlišný od ostatních černých labelů) – význam není vysvětlen (možná zvýraznění/placeholder chyba mockupu).
- V modálu „Kontaktní osoba“ mají všechny tři osoby e-maily s prefixem „frantisek.“ (mockup data), přestože jména jsou Karel/Adam – pravděpodobně kopírovaný placeholder.
- Text říká „tlačítko Zobrazit nabídky“, screenshoty mají dynamický počet „Zobrazit 135 nabídek“.
- Není popsáno, jak se chová filtr „Typ úvazku“ položka „Brigáda“ (oranžová) – zda je to jen vizuální odlišení nebo speciální hodnota.
- Není jasné, zda hledání „Hledání“ je nad všemi stavy (screenshot obsahuje Aktivní, Neaktivní i Koncept) nebo jen nad aktuální záložkou – screenshot ukazuje mix stavů v jednom výsledku, tedy hledání napříč stav.
- Chybí popis chování při nula výsledcích hledání a chování po aplikaci filtrů (reset, počet stránek).


## ActiJobs Business — Nová nabídka – stránka

- **ID:** `business/nabidky-4To/nova-nabidka-stranka` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nova-nabidka-stranka
- Chybí tlačítko „VIP Plus“ na screenshotu celého formuláře (text ho uvádí jako akci); není jasné, zda je samostatné, nebo jen v jiném stavu/úpravě.
- Odlišné názvy sekcí mezi textem a screenshotem (Vzdělání a praxe vs Vzdělání a praxe uchazeče; Jazyky vs Znalost jazyků; Řidičské oprávnění a vozidlo uchazeče vs Řidičské oprávnění; Mzda a benefity vs Nabízená mzda a benefity).
- „Nová nabídka – stránka“ popisuje zároveň „úpravu“? Text řeší jen novou nabídku, ale lišta akcí se mění podle stavu (Aktivní → Zvýhodnit, Blokovaná → Odblokovat inzerci) – řešeno na stránce Stavy a pravidla.
- Na screenshotu je u „Benefity“ zkomolený placeholder („Brainstorm na prezentaci atp.“) – mockup.
- „V Inzerent a kontakt“ screenshot ukazuje selecty Inzerent/Kontaktní osoba a Způsob kontaktu; stránka „Inzerent a kontakt“ v batchi není, podrobnosti jinde.
- Chybí popis chování validace přímo v polích (inline chyby) vs jen souhrnný modál povinných položek.


## ActiJobs Business — Základní údaje

- **ID:** `business/nabidky-4To/zakladni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zakladni-udaje
- Text v poznámkách zmiňuje překlep v mockupu „Základní útaje“ (v exportu/screenshotu je vidět „Základní údaje“).
- Text v poznámkách zmiňuje překlep „Dipečer lodní dopravy“ v popisu kategorie (screenshot kategorie Doprava ukazuje drobný popis; na contact sheetu je „Dipečer“ zmíněn jen v poznámkách, obr. 4 popis nečitelný).
- Poznámka „Skrytý text – v podkladech je Znalost cizých jazyků (cizích), v exportu se nezobrazuje“ – nesouvisí přímo s obrázkem.
- Tlačítko „Smazat“ v dialogu bez výsledku vs „Přidat jako klíčové slovo“ v Hledání na Public – zadání říká sjednotit (rozpor v UX mezi Business a Public).
- V obr. 8 se dvakrát opakuje „Specialista doručovacích služeb“ s různými počty (65 / 5) – pravděpodobně mockup duplicita.
- Není popsáno, co se stane při pokusu přidat 6. profesi (limit 5) – jen počítadlo.


## ActiJobs Business — Kde se práce vykonává

- **ID:** `business/nabidky-4To/kde-se-prace-vykonava` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kde-se-prace-vykonava
- V obr. 11 je text checkboxu s „???“ („zobrazí se pouze město nebo jeho čtvrť) ???“) – nedokončené zadání.
- V obr. 11 jsou šedé nápovědné řádky (Řidič/Místo častého návratu/Obchodní zástupce…) nejasné – vypadají jako vysvětlivky/placeholder, ne finální volby.
- V příkladu 1 (obr. 12) je v „Kam bude uchazeč cestovat“ Rakousko, ale ve „Vybrané lokality a okolí“ Česká Republika (text to tak popisuje jako „vybraný stát Rakousko a lokalita Česká Republika“) – může být mockup nekonzistence.
- Text u „V okolí místa časté docházky“ říká „Volitelně lze skrýt přesnou adresu v inzerátu“; screenshot má checkbox s otazníky a odlišnou formulací než u pravidelného pracoviště („celou adresu“ vs „celou adresu (zobrazí se pouze město nebo jeho čtvrť)“).
- V obr. 13 jsou u „Vybrané lokality a okolí“ zobrazeny jen Jihomoravský a Zlínský kraj, přestože stát Rakousko je nahoře – Rakousko se v seznamu vybraných lokalit neobjevuje; není jasné, zda stát bez lokalit nestačí.
- Modul místa práce je „stejný jako na veřejné části“ – na této stránce není popsáno, jak přesně se přebírá.


## ActiJobs Business — Nastavení a parametry práce

- **ID:** `business/nabidky-4To/nastaveni-a-parametry-prace` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nastaveni-a-parametry-prace
- V plném formuláři (stránka Nová nabídka – stránka, screenshot nova-cely-formular.png) je pole nazvané „Směnnost a styl práce“ s placeholderem „Flexibilní pracovní doba, Noční provoz, Možnost napracovat hodiny, Práce o víkendu/svátcích atp.“ a „Práce vhodná i pro“ s placeholderem „Studenti, Důchodci, OZP atp.“ – tedy starší/jiné názvy a popisy než na této stránce („Směnnost a organizace práce“, přesné číselníkové hodnoty). Rozpor mezi mockupy.
- Sekce „Zajištěné ubytování“ nemá v modálu tlačítko Hotovo (radio výběr), není popsáno, zda se zavírá kliknutím na volbu nebo X.
- Text „Pravidla“ neříká, zda je pole „Směnnost a organizace práce“ povinné (v screenshotu má hvězdičku *, ale pravidla uvádějí jako povinné jen Pracovní úvazek a Smluvní vztah). Rozpor/nejasnost.
- „Práce vhodná i pro“ je označeno bez hvězdičky, ale v plném formuláři sekce „Nastavení a parametry práce *“ má hvězdičku celá – není jasné, které podpole je povinné.
- Validace čísla hodin (rozsah, max) není specifikována.


## ActiJobs Business — Vzdělání a praxe

- **ID:** `business/nabidky-4To/vzdelani-a-praxe` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vzdelani-a-praxe
- Text v nadpisu i popisu používá „Vzdělání a praxe“, screenshot karty má „Vzdělání a praxe uchazeče“ (a plný formulář také). Drobný rozpor v názvu sekce.
- Modál „Minimální vzdělání“ nemá potvrzovací tlačítko – není přímo ze screenshotu potvrzeno, zda klik na řádek rovnou vybere a zavře, nebo zda je potřeba jiná akce.
- Není popsáno, zda se výběr vzdělání dá zrušit/vymazat (žádné X v selectu na screenshotu).


## ActiJobs Business — Znalost jazyků

- **ID:** `business/nabidky-4To/znalost-jazyku` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/znalost-jazyku
- Duplicitní úroveň „A2 – Mírně pokročilý“ a „A2 – Začátečník“ – dle poznámky má být jedna A1 (mockup chyba).
- Popis volby „Jako jeden z možných jazyků“ v modálu končí „???“ (nedokončený text).
- V obr. 4 je v Požadovaných jazycích Bulharština, v obr. 6 Čeština (mockup nekonzistence); text obou variant zmiňuje.
- Text pravidla říká „Ke každému jazyku se zadává úroveň (C2 až A2)“, ale rozsah má být C2–A1 (A2 je v mockupu dvakrát).
- V náhledu (stránka Náhled nabídky) jsou „Jazyky výhodou“ zobrazeny bez úrovně (jen Němčina, Italština), zatímco zde se ke každému jazyku zadává úroveň – není jasné, zda se úroveň u výhod zobrazuje.
- Modál „Úroveň jazyku“ má tlačítko „Zpět“ místo „Hotovo“ – není popsán návrat/validace.
- Překlepy v podkladech: „Alespoń“, „cizých“ (mimo screenshoty).


## ActiJobs Business — Řidičské oprávnění a vozidlo uchazeče

- **ID:** `business/nabidky-4To/ridicske-opravneni-a-vozidlo-uchazece` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ridicske-opravneni-a-vozidlo-uchazece
- Číselník „Řidičské oprávnění“ v modálu míchá skutečné skupiny ŘP (A, B, BE) s druhy vozidel (Osobní auto Střední/Vyšší třída, Pickup, Dodávka, Pickup/Dodávka, Nákladní auto…, Kamion) – pravděpodobně mockup chyba; text to popisuje stejně jako screenshot, takže rozpor není mezi textem a obrázkem, ale v návrhu číselníku.
- Text možnosti uvádí „A – Motocykly, B – Osobní vozidla, BE – Osobní vozidla + přípojné vozidlo, Osobní auto (Střední třída)…“ stejně jako screenshot (bez interpunkce „A - Motocykly“).
- V náhledu je štítek „Skupina B / Osobní automobil“, což neodpovídá hodnotám číselníku zde („B - Osobní vozidla“) – mockup.
- Není popsáno, při které z voleb „Vlastní vozidlo uchazeče“ se pole „Možné druhy vozidla“ přesně zobrazí (screenshot vyplněného příkladu má „Požadujeme“; logicky asi Požadujeme a Může využívat vlastní vozidlo, ne Nepožadujeme).
- Modál „Vlastní vozidlo uchazeče“ bez tlačítka Hotovo (radio výběr).
- Překlep „způsobolosti“ v mockupu.


## ActiJobs Business — Modální okna

- **ID:** `business/nabidky-4To/modalni-okna` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okna
- Text u „Chyba ukládání“ popisuje nadpis „Chyba ukládání“, ale screenshot má titulek „Chyba: (0x200B)“ – rozdíl v názvu (obsahově stejné).
- Text u „Odejít ze stránky“ uvádí tlačítka „Odejít a Zůstat“ (potvrzuje screenshot); pravidlo říká, že bez změn se okno nezobrazí a přejde se rovnou na výběr inzerce – není popsáno, na jakou konkrétní akci (zda jen u Inzerovat, nebo i u jiných odchodů).
- Není uvedeno, která pole tvoří úplný seznam povinných položek před uložením vs před inzercí (screenshoty ukazují jen příklad dvou/tří položek; na stránce Stavy a pravidla se mluví i o kontrole před zvýhodněním).
- Není popsáno chování X u potvrzovacích modálů (zda = Zrušit/Zůstat).
- Chybí modál pro úspěšné uložení konceptu vs změn (screenshot „Změny byly uloženy“ je společný).
- Není popsán modál při chybě inzerce/odblokování, jen ukládání.


## ActiJobs Business — Stavy a pravidla

- **ID:** `business/nabidky-4To/stavy-a-pravidla` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-a-pravidla
- Rozpor se stránkou `Stavy nabídky`: ta uvádí pro Koncept „Akce: Náhled, Upravit, Kopírovat, Smazat; Inzerovat je nedostupné“, ale tato stránka má v tabulce pro Koncept lištu „Náhled · Uložit · Inzerovat“ s poznámkou „Povinné položky pro uložení konceptu (stačí název pozice) a pro inzerci“. Tedy zda lze z konceptu rovnou inzerovat, nebo je Inzerovat nedostupné.
- Stránka `Stavy nabídky` uvádí akce „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit / Inzerovat / Smazat / Odblokovat nabídku“; tato stránka mluví jen o liště „Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci“. Jde o dva různé modely (akce na kartě/výpisu vs lišta na stránce nabídky), ale nejsou explicitně provázané.
- Terminologie: „Odblokovat inzerci“ (zde) vs „Odblokovat nabídku“ (Stavy nabídky).
- Chybí stav „Nová“ na stránce Stavy nabídky (ta má jen 4 stavy); zde je Nová jako pátý řádek tabulky.
- Chybí konkrétní seznam povinných položek před zvýhodněním (jen odkaz na Modální okna, kde však modál pro zvýhodnění není vyfocený).
- Chybí vysvětlení, co je „přechod na zvýhodnění inzerce“ (zvýhodnění typu inzerce? VIP Plus?).
- Bez screenshotů nelze ověřit vizuální podobu lišty a banneru; odkaz na `Možnosti podle stavu` (stránka mimo batch).


## ActiJobs Business — Průvodce (upgrade)

- **ID:** `business/nabidky-4To/pruvodce-upgrade` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/pruvodce-upgrade
- Stránka je záměrně neúplná: „!!DOPLNIT!! Zadání průvodce vznikne až s upgradem.“ – chybí kompletní zadání, obrazovky, validace.
- Není jasné, zda má průvodce nahradit, nebo doplňovat současnou jednostránkovou Novou nabídku (text říká, že dnes je jednostránková a průvodce je odložen na upgrade).
- Počet/pojmenování sekcí průvodce (7) se liší od dnešních 9 sekcí (např. „Vzdělání, praxe a znalosti“ spojuje Vzdělání, praxe + Znalost jazyků; chybí samostatné „Řidičské oprávnění“ – možná součást Parametrů práce, není uvedeno).
- Není řečeno, zda průvodce bude dostupný i pro úpravu existující nabídky, nebo jen pro novou.


## ActiJobs Business — Mzda a benefity

- **ID:** `business/nabidky-4To/mzda-a-benefity` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/mzda-a-benefity
- Obr. 1 nemá hlavičku „Nabízená mzda a benefity *“, obr. 2 a 3 ji mají – pravděpodobně starší/oseknutý screenshot.
- Poznámka pro vývoj tvrdí, že v mockupu je překlep „Full screan okno benefitů“ a „příspěvky“ – v dodaných screenshotech žádný takový text není (jde o popis staršího mockupu); kategorie je vidět jako „Finanční benefity a příspěvky“.
- Není jasné, jaké jsou přesné ceny/číselníky benefitů a zda výběr benefitu vyžaduje jiné info; zadání odkazuje na číselníky.
- Chybí informace o chování při přepnutí režimu (zda se hodnoty zachovají/smažou) a o přesném formátu částky (desetinná místa, měna).


## ActiJobs Business — Inzerent a kontakt

- **ID:** `business/nabidky-4To/inzerent-a-kontakt` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerent-a-kontakt
- Nekonzistentní popisek pole: „Způsob kontaktku“ (starší stav zmíněný v textu), „Způsob kontaktu“ (obr. 2), „Způsob kontaktování“ (obr. 4, 5 a text) – sjednotit.
- Překlep v příjmení: text „Karel Procant“ vs screenshot „Karel Pracant“.
- Na obr. 2 je „Amres s.r.o.“ místo „Amrest s.r.o.“.
- Není jasné, zda lze zaškrtnout Email i Telefon současně (checkboxy vs poznámka „vždy jeden“); validace má vyžadovat alespoň jeden.
- Pole Poznámka je vidět jen u telefonu (obr. 2 a 4), u e-mailu (obr. 5) chybí – otázka, zda je vázané na kanál, nebo jen chybí v mockupu.
- Ve stavu s e-mailem je typ inzerce zobrazený jen jako read-only informace bez rádií – ověřit, zda jde o souhrn.
- Amrest s.r.o. je uveden u KFC i Burger King – ověřit vazby v číselníku.


## ActiJobs Business — Popis nabídky

- **ID:** `business/nabidky-4To/popis-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/popis-nabidky
- Chybí screenshot celoobrazovkového builderu/editoru – nelze popsat jeho pole, toolbar ani potvrzovací tlačítka.
- V ukázce se stejný seznam odrážek opakuje u všech tří nadpisů – je to placeholder, nebo ukázka reálného obsahu?
- Není popsána validace prázdného popisu (chybová hláška) ani chování při uložení/zrušení.
- Není ověřené zobrazení rich textu v náhledu a detailu nabídky (poznámka pro vývoj).


## ActiJobs Business — Možnosti podle stavu

- **ID:** `business/nabidky-4To/moznosti-podle-stavu` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/moznosti-podle-stavu
- Text u blokované bez práva říká „Upravit … nedostupné“ (souhlasí s obr. 8), ale stránka „Proces blokace“ tvrdí, že „Náhled, Upravit a Odpovědi zůstávají dostupné“ – rozpor mezi stránkami.
- Na stránce „Odblokování nabídky“ je u blokované bez práva zmínka „všechny akce jsou nedostupné“, což neodpovídá aktivnímu Náhledu a Odpovědím na obr. 8.
- Není popsáno, co přesně dělá „Zvýhodnit“ (viz samostatná stránka Zvýhodnění) a jaké jsou konkrétní texty za „…“ (zvýhodnit/kopírovat/ukončit) – v obrázcích jsou plné texty vidět.
- Chybí popis stavu „Smazat“ u aktivní nabídky (není dostupné) a chování tří teček na kartě výpisu.


## ActiJobs Business — Ukončení nabídky

- **ID:** `business/nabidky-4To/ukonceni-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ukonceni-nabidky
- **Zásadní rozpor:** text stránky uvádí „červené upozornění »Pokud ukončíte inzerci nabídku Vám vrátíme AB za zbytek doby!«“, ale screenshot ukazuje šedý info pruh s opačným textem „Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“ (a anotace „Pouze pokud je inzerce za AB“). Je třeba rozhodnout, zda se AB vracejí.
- Povinný checkbox „Uvědomuji si, že akce je nevratná“ ze zadání na žádném screenshotu není – chybí v mockupu.
- Není jasné, zda se info pruh zobrazuje jen u AB inzerce (anotace naznačuje „Pouze pokud je inzerce za AB“).
- Screenshot hotovo ukazuje jen tlačítko Ok; není popsán přesměrování po zavření.


## ActiJobs Business — Smazání nabídky

- **ID:** `business/nabidky-4To/smazani-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/smazani-nabidky
- Text v sekci „Smazání konceptu“ uvádí „Co je vidět: potvrzení »Opravdu si přejete smazat tento koncept nabídky?«“ – screenshot potvrzuje; drobná nekonzistence je jen v názvu sekce vs. titulek modalu „Smazat koncept nabídky“.
- Není popsán přesun zpět na výpis po kliknutí na Ok ani chování při smazání naposledy otevřené nabídky.
- Chybí zmínka o právu „Smazat“ pro podúčty.


## ActiJobs Business — Kopírování nabídky

- **ID:** `business/nabidky-4To/kopirovani-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kopirovani-nabidky
- Zcela chybí screenshoty – nelze ověřit vzhled potvrzení, průběh přesměrování ani výslednou předvyplněnou obrazovku.
- Není popsáno, které údaje se přesně kopírují (zda i odpovědi, statistika, inzerce, stav, datum).
- Není jasné, zda kopírování vyžaduje potvrzovací dialog, nebo rovnou přesměruje.
- Není popsána validace předvyplněného formuláře ani chování u neplatných/chybějících dat zdrojové nabídky.


## ActiJobs Business — Výpis + panel blokovaných

- **ID:** `business/nabidky-4To/vypis-panel-blokovanych` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-panel-blokovanych
- Text: „oranžový panel s počtem blokovaných nabídek a odkazem Zobrazit všechny“ vs. screenshot: „Máte k řešení 1 nabídku“ (žádný text „Zobrazit všechny“).
- Text tvrdí zobrazení „ve všech kategoriích (aktivní, neaktivní, koncepty)“ – screenshot dokládá jen Aktivní.
- Není popsán případ více blokovaných nabídek (gramatika „1 nabídku“ vs. „N nabídek“).
- Není jasné, zda panel vidí všichni uživatelé účtu, nebo jen uživatel s právem odblokovat.


## ActiJobs Business — Výpis blokovaných

- **ID:** `business/nabidky-4To/vypis-blokovanych` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-blokovanych
- Text: „u nabídky lze otevřít odblokování nebo upravit nabídku“ – na screenshotu nejsou vidět žádná taková tlačítka, pouze ikona lupy (pravděpodobně náhled/otevření). Není jasné, jak se odtud otevírá odblokování (možná přes Možnosti v náhledu).
- Překlep v odkazu „nalezneta zde“ (správně „naleznete zde“).
- Není popsáno, kdo vidí „Výpis blokovaných“ (právo odblokovat vs. bez práva) a zda se liší obsah karet.
- Stránkování 1/892 je zjevně mockupová hodnota.
- Chybí popis tlačítka lupy a chování karty po kliknutí.


## ActiJobs Business — Proces blokace

- **ID:** `business/nabidky-4To/proces-blokace` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/proces-blokace
- **Vnitřní rozpor:** úvod říká „do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat“, ale sekce „Co může uživatel“ tvrdí „Náhled, Upravit a Odpovědi zůstávají dostupné“ a screenshot Možností (stránka Možnosti podle stavu) má u blokované bez práva „Upravit“ zešedlé a u s právem aktivní. Je třeba sjednotit, zda je „Upravit“ dostupné (a pro koho).
- Stránka neobsahuje vlastní screenshot Možností blokované nabídky – odkazuje na jiné stránky.
- Není popsáno, kdo a jak blokaci zadává v Adminu, ani detail „důvody a řešení blokace“ (odkaz „nalezneta zde“).
- Není specifikováno, jak přesně funguje flag systém podobných nabídek (UI, notifikace).
- Chybí popis prodloužení inzerce o dobu blokace (jak se projeví v datech Platnost).


## ActiJobs Business — Odblokování nabídky

- **ID:** `business/nabidky-4To/odblokovani-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/odblokovani-nabidky
- Novější mockup FF Náhled nabídky má zjednodušený jedno-krokový dialog „…Odblokovat inzerci“ místo dvoukrokového procesu – zdokumentovaný rozpor, doporučeno ponechat dvoukrokový.
- Vlastní text stránky: „Výsledek: bez práva položka Odblokovat nabídku chybí a všechny akce jsou nedostupné“ vs. screenshot i text stránky Možnosti: Náhled a Odpovědi zůstávají aktivní, Upravit je nedostupné. Proces blokace naopak tvrdí, že Upravit zůstává dostupné.
- Drobné překlepy v UI: „Pro zahrání procesu…“ na obr. 3 (správně „zahájení“), „Přejít na úpravu nabídky >“; „František Omáčka“ vs. v Možnostech „Vendelín Pizděc“ (různé příklady).
- Není popsána validace/chyba při neúspěšném odeslání žádosti, ani co se stane po schválení/neschválení (viz Výpis blokovaných – stav „nebylo schváleno“).
- Není jasné, zda je pole Poznámka povinné, ani zda je vázané na změnu nabídky.
- Chybí popis administrátorského prostředí (tiket) – odkazováno jen v zadání.


## ActiJobs Business — Inzerce

- **ID:** `business/nabidky-4To/inzerce` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerce
- **Vyčerpaný limit:** text popisuje červené hlášení „Inzerce již byla vyčerpána“, nedostupné volby a nemožnost pokračovat; screenshot 073 ukazuje jen zešedlý BRONZE s oranžovým „Dosaženo limitu v rámci členství“ a ostatní typy včetně Pokračovat dostupné. Pravděpodobně starší text vs. novější mockup.
- **Omezený počet vystavení:** text říká „informace o omezení nad seznamem typů inzerce“; screenshot 072 má poznámku „(můžete využít 3x)“ přímo v řádku BRONZE.
- **Nedostatek AB:** text tvrdí „tlačítko Pokračovat je nedostupné“; na screenshotu 074 i 075 je „Pokračovat“ tyrkysové (aktivní). Není jasné, zda je aktivní, protože je vybraný dostupný typ (SILVER/BRONZE).
- Screenshot 075 má dva vizuálně vyplněné radio bodíky (BRONZE i SILVER) – chyba mockupu.
- Text uvádí „stejný stav pro běžného uživatele“ – screenshot 075 nemá tlačítko Dobít, potvrzeno.
- Chybí popis, kde se peněženka dobíjí („Dobít ActiBony“ vede kam?), a jaké jsou ceny/limity při jiných členských úrovních.
- Není popsán přesný mechanismus „omezený počet vystavení“ (proč 3×, čí je to benefit).


## ActiJobs Business — Modální okno - Rekapitulace inzerce

- **ID:** `business/nabidky-4To/modalni-okno-rekapitulace-inzerce` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-inzerce
- Text uvádí „grafické zvýraznění (✓)“ – ve skutečnosti je popisek „Grafické zvýraznění (TIP)“ a hodnota je ✓. Kosmetický rozdíl.
- Není zobrazena chybová větev (nedostatek AB mezi krokem Pokračovat a potvrzením, souběžná změna ceníku).
- Není popsána obrazovka po potvrzení (přesměrování, success hláška) – odkaz na „Potvrzující stránka inzerce“.
- Formát „3 000 AB“ vs. jinde „3 000 AB“ – konzistentní, jen „4x“ vs. „4×“.


## ActiJobs Business — Potvrzující stránka - Inzerce

- **ID:** `business/nabidky-4To/potvrzujici-stranka-inzerce` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-inzerce
- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.02.2012` vs `vystavena jako "BRONZE" do 01.03.2025`).
- Text tvrdí, že datum je datum vystavení; screenshot ukazuje `do 01.03.2025` (pravděpodobně konec inzerce, formát „do“). Není jasné, které datum se má zobrazovat.
- Screenshot nemá podtitul „Business“ pod logem, přestože jde o přihlášenou Business obrazovku (možná starší/obecný layout hlavičky).
- Text zmiňuje „režim“ v uvozovkách jako ‚PLATINUM‘, screenshot používá dvojité uvozovky `"BRONZE"` – sjednotit.


## ActiJobs Business — Zvýhodnění

- **ID:** `business/nabidky-4To/zvyhodneni` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zvyhodneni
- Text u PLATINUM uvádí hlášení „Nelze navýšit“; screenshot (obr. 3) říká `Máte maximální možnou inzerci PLATINUM`.
- Text popisuje stav „Nedostatek ActiBonů“ stejně pro admina i uživatele („stejný stav pro běžného uživatele“), ale screenshoty se liší: admin (obr. 4) má u každého režimu tlačítko `Dobít ActiBony`, běžný uživatel (obr. 5) ne.
- Ceny v režimu nedostatku AB (obr. 4–5) jsou uvedeny bez přeškrtnutí a bez kompenzace (500 / 1 500 / 3 000 AB), ačkoli v obr. 1–2 je u vyšších režimů vidět přeškrtnutá cena a dopočet kompenzace (např. BRONZE→SILVER přeškrtnuto 300 AB, ale u nedostatku 500 AB). Není jasné, zda se kompenzace v nedostatkovém stavu neodečítá, nebo jde jen o starší screenshot.
- Popisky režimů v obr. 4–6 jsou jiné než v obr. 1–2 („TOP 4x“ u všech, „Grafické zvýraznění 14 dní“ místo „jako TIP“, „Grafické zvýraznění 30 dní jako TIP“).
- Breadcrumb se liší: obr. 1–3 `ActiJobs - Nabídky - Inzerce`, obr. 4–6 `ActiJobs - Nabídky - Zvýhodnění`.
- Text uvádí „Aktuální režim“ a „Výběr nové inzerce“; screenshoty mají nadpis „Zvýhodnění inzerce“ a v PLATINUM stavu „Výběr inzerce“.
- Překlep v screenshotu: `Namáte práva na útracení AB` (správně „Nemáte práva na utrácení AB“).
- Není vysvětleno, jak se počítá 300 AB u BRONZE→SILVER (cena SILVER je jinde 500 AB); možná jde o starou cenu nebo slevu.


## ActiJobs Business — Potvrzující stránka - Zvýhodnění

- **ID:** `business/nabidky-4To/potvrzujici-stranka-zvyhodneni` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-zvyhodneni
- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.03.2022` vs `vystavena jako "PLATINUM" do 01.03.202`).
- Screenshot má uříznutý rok (`01.03.202`), pravděpodobně chyba renderu/oseknutí data – není jasné, zda je to jen screenshot, nebo reálný bug.
- Text říká „sjednotit s textem v rekapitulaci“, ale rekapitulace na screenshotu (`FSXimage.png`) mluví o „inzerovat tuto nabídku“ („Aktuální inzerát bude ukončen a znovu vystaven“), ne o zvýhodnění.
- Datum `do` vs text `od` – rozpor v interpretaci data (konec vs začátek platnosti).


## ActiJobs Business — Modální okno - Rekapitulace zvýhodnění

- **ID:** `business/nabidky-4To/modalni-okno-rekapitulace-zvyhodneni` · **URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-zvyhodneni
- Text uvádí otázku „Opravdu si přejete zvýhodnit tuto nabídku?“; screenshot má `Opravdu si přejete inzerovat tuto nabídku ?` (a nadpis `Inzerovat`).
- Text popisuje položky „délka vystavení, automatický TOP, grafické zvýraznění, horká nabídka, Cena inzerce, Kompenzace, Cena celkem“ – screenshot to potvrzuje, ale řádek se jmenuje `Horká nabídky` (překlep) a `Grafické zvýraznění (TIP)`.
- Kompenzace ve screenshotu je `- 300 AB`, na stránce Zvýhodnění je uváděna kompenzace 120 AB (12 dní × 10 AB) a přeškrtnutá cena 3 000 → 2 880 AB. Hodnoty nejsou konzistentní.
- `Automatický TOP 4x` u PLATINUM v modalu vs. `Automatický TOP 8x` u PLATINUM na stránce Zvýhodnění (obr. 1–2) a `4x` v nedostatkových screenshotech (obr. 4–5).
- Text tvrdí, že v rekapitulaci je text „zvýhodněna“, se kterým se má sjednotit potvrzovací stránka; screenshot rekapitulace ale obsahuje „inzerovat“ / „ukončen a znovu vystaven“.


## ActiJobs Business — Výpis

- **ID:** `business/odpovedi-8NE/vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/vypis
- Dossier popisky obrázků 1 a 2 jsou prohozené: `business-084-clean.png` je prázdný stav, `business-085-clean.png` je naplněný výpis.
- Text uvádí prázdný stav hlášením „Zatím zde nejsou žádné odpovědi“; screenshot má `Zatím zde nemáte žádné odpovědi`.
- Obr. 3 je označen „Výpis – rozbalené filtry“, ale zobrazuje záložku `Vybraní` s akcemi nastoupil/nenastoupil, žádné rozbalené filtry.
- Text u filtru Nabídka: „seznam nabídek; u nabídky lze zvolit termín inzerce (‚Zvolte termín nahoře‘)“ – screenshot má `- Vyberte termín -` a titulek `Termín inzerce`, ne „Zvolte termín nahoře“.
- Text u filtru Kontaktní osoba/Firma/Inzertní profil popisuje jen seznam hodnot, ale screenshoty zachycují i varianty po výběru filtru s odkazem `Náhled nabídky` a bez některých řádků v kartách.
- Text u typu „Práce s cestováním“ uvádí „Praha, 10 (okresy)“, screenshot má `Praha, Středočeský kraj`.
- Datum v naplněném výpisu je oříznuté (`25.11.2018 08:2`) – může být jen chyba screenshotu/šířky sloupce.
- Počty v záložkách jsou v ukázce nerealistické (48 u všech kategorií kromě 4) – demo data.


## ActiJobs Business — Detail - Full modální okno

- **ID:** `business/odpovedi-8NE/detail-full-modalni-okno` · **URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-full-modalni-okno
- Text tvrdí, že v detailu jsou „tlačítka pro zpracování (Užší výběr / Zamítnout)“; screenshot (obr. 1) má jediné tlačítko `Zpracovat`, které otevírá modál se seznamem možností.
- Text popisuje otevření modálu „Odpovědi na jiné nabídky“ klikem na „odkaz s počtem dalších odpovědí“; screenshot má odkaz `Zobrazit` v pruhu `Tento uchazeč již odpovídal na vaše nabídky` (bez počtu).
- Text uvádí název stavu `Vybraný`; screenshot badge má `Vybraní`.
- Překlepy v UI: `Před 21 minutam`, `Častečně vyžaduje cestování`.
- V obr. 1 jsou najednou zobrazeny tři badge stavů (`Neposouzený`, `Předvybraný`, `Užší výběr`) – není vysvětleno, zda jde o výběr cílového stavu, historii, nebo jen ukázku všech stavů v mockupu.
- U zamítnutého (obr. 5) text zmiňuje „další zpracování už není dostupné“ – screenshot to potvrzuje (žádná tlačítka).


## ActiJobs Business — Detail - Stránka

- **ID:** `business/odpovedi-8NE/detail-stranka-YrI` · **URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-stranka-YrI
- Text uvádí hlášení „K této stránce nemáte dostatečná oprávnění“; screenshot má `Nemáte dostatečné oprávnění k této odpovědi` + `Tato odpověď patří kontaktní osobě: Františka Omáčková`.
- Text u 404 tvrdí „s odkazem na výpis nabídek“; screenshot má tlačítko `Přejít na výpis odpovědí`.
- Text u detailu zmiňuje „Odpovědi uchazeče, Odpovědi uchazeče na další nabídky“; na screenshotech stránky tato sekce/pruh `Tento uchazeč již odpovídal na vaše nabídky` vůbec není (na rozdíl od full modálního okna).
- Text popisuje hlavičku s názvem nabídky, ale screenshoty hlavičku s názvem nabídky nemají – nahoře je breadcrumb `ActiJobs - Odpovědi - Detail odpovědi` a karta začíná jménem uchazeče; název nabídky je až v sekci Nabídka.
- Text uvádí stav `Vybraný`; screenshot badge má `Vybraný` (na rozdíl od modálního okna, kde je `Vybraní`).
- Text tvrdí, že „Stejný detail odpovědi jako v modálním okně“ – liší se v akčních prvcích (Zpracovat je uvnitř karty, chybí pruh dalších odpovědí, chybí X).
- Překlep v UI: `Před 21 minutam`.


## ActiJobs Business — Modální okno filtrů

- **ID:** `business/odpovedi-8NE/modalni-okno-filtru` · **URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okno-filtru
- Text k obr. 3 uvádí firmy „AmRest a.s., AmRest Restaurace a.s.“; screenshot `DtUimage.png` má `Amrest a.s.` a `Americké restaurace a.s.`.
- Text k obr. 5 uvádí „seznam firem (Pizza Hut, KFC, Burger King, AmRest)“; screenshot `wh6image.png` je záložka `Inzertní profil` s dvojicemi profil / firma (`Amrest s.r.o.` vs `Americké restaurace a.s.`).
- Text k obr. 1 uvádí příklad „Pizza Hut…“ v seznamu nabídek; screenshot nabídky má jen `Provozní v hotelové restauraci` (Pizza Hut je firma, ne název nabídky).
- Text k obr. 4 popisuje jen jako „jiná varianta seznamu nabídek“; ve skutečnosti jde o variantu s disabled záložkou `Kontaktní osoba`.
- Placeholder `Název nabídky` zůstává i na záložkách Kontaktní osoba / Inzertní profil / Firma – pravděpodobná UI nekonzistence.
- Význam barevných teček u Termínu inzerce není v textu vysvětlen (teal vs červená).
- Vztah mezi `Amrest s.r.o.` (inzertní profil) a `Amrest a.s.` (firma) není v ukázkách vysvětlen – demo data nejsou konzistentní.


## ActiJobs Business — Modální okna zpracování uchazeče

- **ID:** `business/odpovedi-8NE/modalni-okna-zpracovani-uchazece` · **URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okna-zpracovani-uchazece
- Popisky obrázků v dossieru jsou u několika záměněné:
  - obr. 5 „Předvybraný – hotovo“ (`S0Jimage.png`) je ve skutečnosti `Vybrat uchazeče` / přesun do `Vybraní`;
  - obr. 7 „Užší výběr – potvrzení s checkboxem“ (`9oRimage.png`) je ve skutečnosti `Zamítnout uchazeče` (radio 24h/ihned, bez checkboxu);
  - checkbox varianta Užší výběru (`9v9image.png`) je až na stránce Podklady/Odpovědi, ne v této sadě.
- Text tvrdí, že „Užší výběr“ potvrzení má povinné zaškrtnutí „Uvědomuji si, že tuto akce je nevratná!“ – na obr. 8 (`kpVimage.png`) checkbox není; existuje ale varianta s checkboxem na Podkladech (`9v9image.png`) s textem `Uvědomuji si, že tato akce je nevratná` (jiné znění než v textu: „tuto akce“ vs „tato akce“).
- Text tvrdí, že „Přesun do Předvybraný … hlášení … s tlačítky Zavřít a Přejít na výpis“; v této sadě je done Předvybraný jen se `Zpět na výpis` / `Další uchazeč` (`HB9image.png`), varianta `Zavřít`/`Přejít na výpis` je na Podkladech (`3BRimage.png`).
- Text popisuje „Přehled zpracování: aktuální stav (zvýrazněný)“ – na screenshotech nejsou stavy zvýrazněné, pouze seznam dostupných akcí podle aktuálního stavu.
- Některé potvrzovací modály mají checkbox nevratnosti a disabled tlačítko, jiné (varianty) bez checkboxu a tlačítko aktivní – není popsáno, na čem závisí (pravděpodobně oprávnění/role nebo starší vs. novější návrh).
- Text u Zamítnutí uvádí tlačítka `Zpět na výpis` a `Nemáte další uchazeče` (neaktivní, pokud už žádný další není) – screenshot `EaIimage.png` to potvrzuje; další varianty jsou `Zavřít`/`Přejít na výpis` a `Zpět na výpis`/`Další uchazeč`.
- Překlepy v UI: `Tento chazeč` (HB9), `nejsplíše` (kpV/28e), `Uvědomuji si, že tato akce je nevratná` vs text „tuto akce“.


## ActiJobs Business — Inzertní profil

- **ID:** `business/podklady/inzertni-profil` · **URL:** https://bookstack.vpn.actijobs.com/books/podklady/page/inzertni-profil
- Stránka nemá téměř žádný text – všechny popisy jsou jen názvy sekcí typu „Nastavení - První krok“, „Možnosti - První krok“; skutečné chování je pouze na screenshatech.
- Obr. 20 (`s0Jimage.png`) je omylem vložený screenshot z flow Odpovědi (`Vybrat uchazeče` / Lenka Malá), do Inzertního profilu nepatří.
- Demo data jsou nekonzistentní: detail profilu má v obr. 54 název `KFC`, ale pole i logo jsou `Amrest`/`Amrest a.s.`; v obr. 15–16 mají obě firmy stejné IČO i DIČ `25469874`; v obr. 25 je potvrzení `Restaurace Amrest`, ale done obr. 26 ukazuje `Amrest`; v obr. 18 je `Restaurace Amrest`.
- Obr. 35: interval `2 499 - 2 599`? přesně `2 499 - 2 999` překrývá předchozí `2 000 - 2 499` – pravděpodobný překlep v datech (správně 2 500 – 2 999).
- Text „Uprava dalších údajů“ bez diakritiky (překlep v UI).
- Není popsáno, jaké právo/role jsou potřeba pro jednotlivé akce (aktivace, změna firmy, změna typu profilu) – pouze stavy disabled podle schvalování.
- Není vysvětlen rozdíl mezi `Možnosti` (modal) a `Úprava základních údajů` (modal) – oba obsahují Firma/Název profilu/Další údaje (Možnosti navíc Logo).
- Není popsáno, kdy je profil ve stavu „čeká na schválení“ (po odeslání vlastního názvu nebo loga) a jak dlouho trvá, jen text o max. 24 h ve všední dny.
- Chybí popis, co přesně znamenají tři řádky `Zobrazení loga` (`V detailu inzerenta`, `V inzerátu`, `Jako významný zaměstnavatel`) a kdo je přepíná (v ukázce jsou needitovatelné řádky s info ikonami).


## ActiJobs Business — Odpovědi

- **ID:** `business/podklady/odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/podklady/page/odpovedi
- Stránka je duplicitní sbírka screenshotů k knize Odpovědi – většina obrázků se opakuje; unikátní jsou hlavně varianty `9v9`, `1Sq`, `25f`, `Mvw`, `3BR` (checkbox u Užšího výběru, `Nemáte další uchazeče`, `Zavřít`/`Přejít na výpis` u Předvybraného).
- Text poznámky obsahuje překlep `vyskočínám` a je nejasný: „Pokud klikneme na tlačítko zpracování na Stránce detail ( vyskočínám na konci procesů zpracování v posledním okně jsou jiné tlačítka než u detailu ve Full modalním okně“ – chybí popis, která konkrétní tlačítka se liší (podle screenshotů jde o rozdíl mezi `Zpět na výpis`/`Další uchazeč` vs. `Zavřít`/`Přejít na výpis`/`Nemáte další uchazeče`).
- Název obr. 2 „Výpis + Prázdné filtry“ je zavádějící – zobrazuje naplněný výpis s prázdnými filtry.
- Datum v kartách je oříznuté (`25.11.2018 08:2`), v `ax7nabidka` je `08:25`.
- Stejné nekonzistence jako v knize Odpovědi: text vs. screenshoty u empty state (`nejsou` vs `nemáte`), `Praha, 10 (okresy)` vs `Praha, Středočeský kraj`, popisky některých obrázků v knize Odpovědi prohozené.


## ActiJobs Admin — Homepage – login a dashboard

- **ID:** `admin/homepage/homepage-login-a-dashboard` · **URL:** https://bookstack.vpn.actijobs.com/books/homepage/page/homepage-login-a-dashboard
- Zcela chybí screenshot loginu i dashboardu.
- Není známo, jaká pole login obsahuje, jak se řeší zapomenuté heslo, jaké jsou role Admin portálu ani kdo zakládá účty.
- Obsah dashboardu (KPI, souhrny, moduly) je otevřený úkol („návrh obsahu dashboardu je zatím na tobě“).
- Není jasné, zda login je společný pro všechny interní role, ani zda existuje 2FA.


## ActiJobs Admin — Tikety – Obecné

- **ID:** `admin/tikety-r16/tikety-obecne` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-obecne
- Screenshot detailu na této stránce (obecný mockup) nese typ „odblokování loga“ a v sekci logo používá label „Zablokované“, zatímco stránka Schválení loga popisuje varianty „Námi smazané“ a „Nové“ – jde o starší/generický mockup vs. novější text.
- Text zmiňuje „Zběžná kontrola loga“ a „Zběžná kontrola názvu profilu“ jako samostatné typy tiketů, ale v seznamu odkazů této stránky chybí odkaz na „Ověření dalšího přiregistrovaného subjektu“ a stránky zběžných kontrol nejsou v batchi.
- Chybí popis, kdo konkrétně zakládá tikety (zda je vytváří systém automaticky z akcí na Public/Business, nebo pracovník).
- Není popsáno, co se stane při odhlášení/expiraci uzamčení tiketu (lease time) ani jak se tiket uvolní, když řešitel nepokračuje.
- Není přesně řečeno, zda „Vyřízené“ je jeden stav se dvěma výsledky (Schváleno/Zamítnuto) – screenshoty to potvrzují (dva badge vedle sebe), text to popisuje slovně.
- Obecný parametrový modal ukazuje dvě pole se stejným názvem „Způsob schválení“ (radio i select) – nejde z něj poznat, které patří ke kterému rozhodnutí.


## ActiJobs Admin — Tikety – Inzerent

- **ID:** `admin/tikety-r16/tikety-inzerent` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-inzerent
- Není popsán obsah tlačítek **Historie** a **Možnosti**, ani formulář pro přidání bankovního účtu a obsah detailu fakturačních údajů.
- Není vysvětleno, co se stane po odebrání účtu (validace, potvrzení).
- Text říká „Tlačítkem vpravo se otevírá detail fakturačních údajů“ – screenshot má vpravo jen ikonu „»“, bez textu.
- Není jasné, zda jsou ActiBony a Členství odkazy (šipka » naznačuje proklik).


## ActiJobs Admin — Tikety – Nabídka

- **ID:** `admin/tikety-r16/tikety-nabidka` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nabidka
- Obsah tlačítka **Možnosti** není popsán.
- Není jasné, které prvky jsou klikatelné (inzerent, kontaktní osoba, benefity).
- Screenshot obsahuje duplicitní benefit „Auto i pro soukromé účely“ (pravděpodobně mockup).
- Chybí popis, jak se detail nabídky chová, když je nabídka zablokovaná/smazaná (zda je vidět stav).


## ActiJobs Admin — Tikety – Historie nahlášení

- **ID:** `admin/tikety-r16/tikety-historie-nahlaseni` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-historie-nahlaseni
- Text tvrdí, že řádek zobrazuje „stav tiketu“; na screenshotu je stav pouze implicitní (barva/ikona data vyřízení), bez textu „Nevyřízené/Přiřazené/V řešení/Vyřízené“.
- Breadcrumb na screenshotu je `Nabídky · Detail · Historie nahlášení`, ačkoli historie je definována pro inzertní profil; není jasné, zda je vázána na nabídku, nebo na profil (text říká „konkrétního inzertního profilu“, hlavička ukazuje název nabídky „Asistentka administrativy“).
- Chybí popis, zda klik na řádek tiketu v historii otevírá detail tiketu (pravděpodobné, ale není doloženo).
- Chybí, kolik položek je na stránce (stránkování 1/3 při 2 viditelných řádcích je mockup).
- V textu je překlep „inzerentního profilu“.


## ActiJobs Admin — Tikety – Výpis tiketů

- **ID:** `admin/tikety-r16/tikety-vypis-tiketu` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-vypis-tiketu
- Na všech 4 screenech je nahoře v záložkách count „(4)“, ale řádků je 5, a nad seznamem je „4 nabídky“ – mockup nekonzistence; navíc slovo „nabídky“ místo „tikety“.
- Filtr chip „Lukáš Mára ×“ je na screenech všech stavů, přestože v Nevyřízených žádný řešitel není – není popsáno, co přesně chip filtruje (řešitele? pohled aktuálního uživatele?).
- Text popisuje Filtry dvakrát a mírně odlišně: jednou „Tlačítko Filtry otevírá filtrování seznamu“, v zadání „modální okno se searchbarem (SelectModal), kde lze vyhledávat tikety napříč stavy podle čísla tiketu, názvu firmy / profilu inzerenta, jména uchazeče, IČO a e-mailu“ – není jasné, zda je to totéž jako Hledání (lupa), nebo jiné UI.
- Text u hledání uvádí „jméno uchazeče“ jen v zadání, placeholder na screenshotu ho neuvádí.
- Click-through z výsledků hledání na detail tiketu není popsán.
- Je rozdíl mezi tím, zda klik na tiket v Nevyřízených otevře rovnou modal Převzetí (dle textu ano), nebo detail; u ostatních stavů není popsáno, co klik dělá (detail).


## ActiJobs Admin — Tikety – Nahlášený inzerát

- **ID:** `admin/tikety-r16/tikety-nahlaseny-inzerat` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nahlaseny-inzerat
- **Varianta smazání je nejednoznačná:** text ji popisuje v sekci „Zamítnutí tiketu“ (souhrn „Nabídka bude smazána…“, vyplní se Důvod smazání nabídky, potvrzení „tiket byl úspěšně zamítnut“), ale screenshot obr. 8 má v souhrnu tlačítko **Schválit** a stavový screenshot obr. 13 je „Vyřízený – **schváleno** – nabídka smazána“. Není jasné, zda je smazání výsledkem Schválit (se zaškrtnutým Bez možnosti odblokování), nebo Zamítnout.
- Jak se uživatel dostane k modalu Důvod smazání nabídky (která volba/checkbox) není na screenshotu – chybí krok mezi Zpracovat a tímto modalem.
- V modalu Zamítnutí (obr. 7) nejsou žádná pole, ačkoli text říká „Před potvrzením se zobrazí souhrn…“; kde se vyplňuje případný důvod zamítnutí bez smazání, není zřejmé.
- Tlačítko „Schválit“ u zamítacího souhrnu (obr. 8) a „Schválit“ u zamítnutí v jiných tiketech je nejednotné (viz i další stránky).
- Detailní screenshoty ukazují „Přifazený“ (bez diakritiky „Přiřazený“) a v obecném detailu „Převzal“, ve stavu V řešení „Řeší“; text používá různé názvy.
- Datum nahlášení 12.02.2023 vs. vytvoření tiketu 01.02.2025 (mockup nekonzistence).
- Není popsáno, co znamená odkaz „Všechny nahlášení (2)“ – zda otevře seznam všech nahlášení tiketu.


## ActiJobs Admin — Tikety – Odblokování nabídky

- **ID:** `admin/tikety-r16/tikety-odblokovani-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-odblokovani-nabidky
- Obr. 8 (zamítnutí se smazáním) má tlačítko **Zamítnout** správně, na rozdíl od obdobného screenshotu u Nahlášeného inzerátu (kde je „Schválit“) – mezi stránkami nekonzistentní.
- Stavový screenshot zamítnutí (obr. 13) zobrazuje současně dvě varianty výsledku (zůstala blokovaná / byla smazána) – pravděpodobně mockup obou stavů v jednom; není popsáno, jak se liší zobrazení v reálu.
- Důvod zamítnutí zůstává v souhrnu varianty smazání jako „Důvod smazání nabídky“ – není vysvětlen vztah mezi polem Důvod zamítnutí žádosti a Důvodem smazání (zda se přepíše, nebo jde o dvě pole).
- Text „Volba Bez možnosti odblokování (smazat) znamená, že firma už nebude moci požádat o odblokování; nabídka se přesune do koše a po 30 dnech se automaticky smaže“ – na screenshotu je varování „Firma xyz sro…“, což je zřejmě placeholder.
- Není popsáno, kde přesně inzerent žádost o odblokování zadává (která obrazovka Business).
- Není popsán důvod, proč po vyřízení je v patičce „Zpět“ (obr. 12/13) místo „Zavřít“ jako u Nahlášeného inzerátu.


## ActiJobs Admin — Tikety – Ověření identity firmy

- **ID:** `admin/tikety-r16/tikety-overeni-identity-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-overeni-identity-firmy
- Zamítací souhrn (obr. 7) má tlačítko **Schválit**, ačkoli jde o zamítnutí – nejednotné s Nahlášeným inzerátem/Odblokováním (tam „Zamítnout“), pravděpodobně copy chyba.
- Text detailu zmiňuje „IČ“, screenshot používá label „IČ“; popis tiketu se v obr. 1 a ostatních liší („schválit automaticky / schválit manuálně“ vs. „ověřit automaticky / ověřit manuálně“).
- Volba „Datovou schránkou (potvrzovací kod)“ – není popsáno, kde se zadává potvrzovací kód, kdo ho generuje a jak se validuje.
- Není popsán postup vystavení dobropisu a „odebrání firmy z účtu“ (jen odkaz na detail firmy).
- „Členství bude prodlouženo do 12.10.2024“ – není vysvětleno pravidlo výpočtu data prodloužení.
- Text: „Zároveň je potřeba vystavit dobropis, uhradit částku a odebrat firmu z účtu“ vs. banner „uhradit plnou částku“; formulace se mírně liší.
- Není vysvětleno, odkud se bere „Důvod neověření identity“ (text pokrývá „například podle názvu bankovního účtu nebo údajů v rejstříku“).


## ActiJobs Admin — Tikety – Převzetí již zaregistrované firmy

- **ID:** `admin/tikety-r16/tikety-prevzeti-jiz-zaregistrovane-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-prevzeti-jiz-zaregistrovane-firmy
- **Nápověda je nedokončená** (useknutý bod 1, prázdné Rozhodnutí), což potvrzuje i stránka Tikety – Obecné („chybí dokončená Nápověda“); text stránky ji ale popisuje jako hotovou.
- Obr. 1 a obr. 9 odkazují na stejný soubor (duplicitní screenshot), obr. 9 je popsaný jako „Tiket Převzetí firmy – Přiřazený“.
- V souhrnu schválení (obr. 5) chybí číslo tiketu, které mají ostatní typy; liší se i popis tiketu („Převzetí firmy“ vs. „Převzetí již zaregistrované firmy“).
- Text Nápovědy na screenshotu říká „otevři detail inzerena“ (překlep) a „postupuj …“ bez pokračování – chybí postup, jak přesně ověřit vlastnictví.
- Hodnota „Ověření inzerenta“ je „Ano / Název bankovního účtu“ – není popsáno, co znamenají obě části (zda Ano = ověřeno a způsob = název účtu).
- Není popsáno, co se stane s původním vlastníkem firmy po schválení převzetí.
- Není popsáno, kde uživatel žádá o převzetí (registrační formulář na Business/Public).


## ActiJobs Admin — Tikety – Schválení fakturačních údajů

- **ID:** `admin/tikety-r16/tikety-schvaleni-fakturacnich-udaju` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-fakturacnich-udaju
- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout (stejná nekonzistence jako u Ověření identity firmy).
- Text detailu říká „upravené údaje – původní a nové DIČ“, ale název tiketu je obecně „fakturačních údajů“ – není popsáno, zda lze měnit i jiná pole (adresa, název, IČO) a zda se zobrazují stejně (na screenshotu jen DIČ).
- Není popsáno, kde přesně firma úpravu žádá (pravděpodobně Business – fakturační údaje/inzerent, kde je tlačítko „»“).
- Není popsáno, co se stane se schválenými údaji (zda se přepíšou původní fakturační údaje firmy) – jen „bude schválena“.
- Chybí důvod zamítnutí v souhrnu zamítnutí (na rozdíl od Převzetí firmy, kde se důvod v souhrnu zobrazuje) – na screenshotu obr. 7 důvod není.


## ActiJobs Admin — Tikety – Schválení loga

- **ID:** `admin/tikety-r16/tikety-schvaleni-loga` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-loga
- **Hlavičky Nápovědy (obr. 2) a stavových obrazovek (obr. 11, 12) nesou „Odblokování loga“** místo „Schválení loga“ – pravděpodobně kopírování z tiketu Odblokování nabídky / starší verze; v rozporu s názvem tiketu i s titulkem detailu.
- **Zamítací souhrn (obr. 7)** má label „Důvod zamítnutí nového názvu inzertního profilu“ a tlačítko „Schválit“ – obojí chybně (copy-paste z tiketu Schválení názvu).
- Text stránky říká, že v sekci Logo jsou varianty „Námi smazané“ a „Nové“; starší obecný detail na stránce Tikety – Obecné (obr. 1 tam) má label „Zablokované“ – rozpor mezi stránkami.
- Podtitul „Jazyk komunikace: Němčina“ v modalu Důvod – není vysvětleno, co znamená (pravděpodobně jazyk, ve kterém se odešle e-mail inzerentovi) a jak se určuje.
- Není popsáno, co se stane s původním logem po schválení nového (zda se „Námi smazané“ jen archivuje).
- Není popsán rozdíl mezi „Zběžná kontrola loga“ a „Schválení loga“ (dvě různé typy v seznamu typů).
- U vyřízených stavů (obr. 11/12) je řádek „Převzal Lukáš Mára“ místo „Vyřídil“ – drobná nekonzistence labelu.
- Věrnost screenshotů: jde o mockupy (KFC logo na Amrest účtu).


## ActiJobs Admin — Tikety – Schválení názvu inzertního profilu

- **ID:** `admin/tikety-r16/tikety-schvaleni-nazvu-inzertniho-profilu` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-nazvu-inzertniho-profilu
- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout – stejná nekonzistence jako u Ověření identity firmy, Fakturačních údajů a Schválení loga.
- Screenshot detailu (obr. 1) obsahuje duplicitní odkazy na ověření i duplicitní poznámku inzerenta – pravděpodobně mockup; není popsáno, kolik odkazů/poznámek může inzerent zadat.
- Podtitul „Jazyk komunikace: Němčina“ není vysvětlen (pravděpodobně jazyk e-mailu inzerentovi).
- Není popsán rozdíl mezi „Zběžná kontrola názvu profilu“ a „Schválení názvu inzertního profilu“.
- Není popsáno, kde inzerent nový název zadává (která obrazovka Business), ani zda se nový název po schválení propíše do nabídek.
- Obr. 9 je duplicitní soubor s obr. 1.


## ActiJobs Admin — Tikety – Zběžná kontrola loga

- **ID:** `admin/tikety-r16/tikety-zbezna-kontrola-loga` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-loga
- **„Důvod zablokování“ vs smazání loga:** Nápověda na obr. 2 i text říkají „napiš důvod zablokování“, ale stránka sama deklaruje „Nejde o blokaci“ a mluví o smazání loga (pole „Důvod smazání loga“). Pravděpodobně starší copy.
- **Povinnost důvodu smazání:** text říká „Při zamítnutí se vyplňuje Důvod smazání loga“, ale není doložená validace prázdného pole ani chybová hláška.
- **Odkud se modal otevírá:** všechny screenshoty jsou jen modaly bez okolní stránky; není vidět řádek ve výpisu tiketů ani tlačítko na otevření (patrně z „Tikety – Výpis tiketů“).
- **Předat k řešení:** není doloženo, zda akce vyžaduje potvrzení ani zda mění řešitele; screenshot V řešení ukazuje stejného řešitele.
- **Náhled loga u zamítnutého tiketu:** na obr. 12 je logo stále zobrazené, i když text říká „Logo bylo smazáno“; není jasné, zda jde jen o historický náhled.
- **Bez okolního admin layoutu** (sidebar/header) není zřejmé, zda jde o modal nad výpisem tiketů nebo samostatnou stránku; X v pravém horním rohu.


## ActiJobs Admin — Tikety – Zběžná kontrola názvu profilu

- **ID:** `admin/tikety-r16/tikety-zbezna-kontrola-nazvu-profilu` · **URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-nazvu-profilu
- **Titulek modalu vs název stránky:** modal je „Zběžná kontrola názvu inzertního profilu“; stránka/kniha používá „Zběžná kontrola názvu profilu“. V detailu je label „Tiket“ (u loga „Číslo události“).
- **Tlačítko u zamítnutí (obr. 7):** „Schválit“ místo „Zamítnout“ – zjevná chyba mockupu.
- **Podtitulek u schváleného detailu (obr. 11):** „Logo je v pořádku“ místo „Nový název je v pořádku“.
- **Podtitulek důvodu u zamítnutého detailu (obr. 12):** „Nové logo obsahuje erotický symbol“ – zkopírováno z tiketu loga; správně by měl odpovídat zadanému důvodu („Nenašli jsme žádnou souvislost…“).
- **„Jazyk komunikace: Němčina“:** není vysvětleno, odkud se bere, zda je selectovatelný, ani zda se mění podle uživatele; v příkladu je němčina u české firmy.
- **Chybí validace prázdného důvodu** a chybí chybové stavy.
- **Náhled původního/nového názvu:** text říká „Dále obsahuje nový název profilu (původní a nový)“, screenshot ukazuje jen dva řádky s minus/plus ikonami bez vysvětlujících labelů (který je původní a který nový).
- **Odkud se modal otevírá** (výpis tiketů) není na screenshotu vidět.


## ActiJobs Admin — Inzerenti – Výpis

- **ID:** `admin/inzerenti-vap/inzerenti-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-vypis
- Placeholder v poli je „Firma, profil, ičo“ (malé ičo) vs text „Firma, profil, IČO“ – kosmetické.
- Text tvrdí, že kliknutím do pole se otevře modální okno Hledání; na tomto screenshotu žádný modal není (doloženo na stránce Hledání).
- Není jasné, co znamená datum v kartě (registrace? poslední změna?) – v mockupu všude 16.12.2023.
- Není určeno řazení karet ani velikost stránky (jen 1/3).
- „Allianz pojišťovna, a.s.“ má v mockupu stejné IČO jako Robex/Comgate (mockup data).


## ActiJobs Admin — Inzerenti – Hledání

- **ID:** `admin/inzerenti-vap/inzerenti-hledani` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hledani
- **Chybí stav „žádné výsledky“** – explicitně přiznáno v textu („V podkladech chybí stav žádné výsledky; doplnit text a obrazovku“).
- **Výsledek KFC:** v seznamu je jako samostatný řádek „KFC“ s podtitulem „Amrest a.s.“ a bez IČO – není vysvětleno, že jde o inzertní profil firmy; text na to neupozorňuje.
- **Amrestarium a.s. je Ověřeno, ale zároveň blokováno** – chip stavu „Ověřeno“ zůstává i u blokovaného inzerenta (stejně jako v seznamu Blokovaní inzerenti); stav „Blokovaný“ se ve výsledku hledání neprojeví chipem, jen oranžovým pruhem. Možný rozpor v modelu stavu (ověření vs blokace jsou oddělené atributy).
- Text uvádí „kliknutím na výsledek se otevře detail“ a „okno se zavírá křížkem“ – bez screenshotu těchto kroků.
- Není popsáno, zda hledání filtruje i smazané/blokované inzerenty (blokovaný výsledek se zobrazuje; smazaný ne).


## ActiJobs Admin — Inzerenti – Smazaní inzerenti

- **ID:** `admin/inzerenti-vap/inzerenti-smazani-inzerenti` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-smazani-inzerenti
- **Obsah dialogu Důvod smazání je chybný** (text odpovědního formuláře místo důvodu smazání účtu) – přiznáno v textu stránky; stejný text je i v dialogu „Důvod blokace“ na stránce Blokovaní inzerenti.
- **Breadcrumb „Firmy · Smazaní inzerenti“** vs levé menu „Inzerenti“ a název stránky „Inzerenti – Smazaní inzerenti“ – terminologický nesoulad (Firmy vs Inzerenti).
- **Terminologie:** titulek stránky/pruhu „Smazaní inzerenti“, v kódu/UI text „Inzerent byl smazán adminem“, počet „3 firmy“ – míchání firma/inzerent.
- **Chybí obraz ručního odstranění administrátorem** i potvrzení „definitivně smazáno“; není jasné, jak dlouhá je lhůta (jen mockup hodnoty 8 a 10 dní) ani jak se počítá.
- **„Ověřeno“ chip u smazaného inzerenta** – stav ověření zůstává zobrazený; není vysvětleno, zda je to historický stav, nebo jen mockup.
- **Chování pole Hledání** na této stránce (live filtr vs modal) není popsáno; chybí prázdný stav (0 firem), stránkování.
- Odkaz na důvody je pouze textový odkaz „naleznete zde“; chybí, zda je klikatelný na celou kartu.


## ActiJobs Admin — Inzerenti – Blokovaní inzerenti

- **ID:** `admin/inzerenti-vap/inzerenti-blokovani-inzerenti` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-blokovani-inzerenti
- **Obsah dialogu Důvod blokace je chybný** (identický s dialogem Důvod smazání – text odpovědního formuláře uchazeče).
- **Breadcrumb „Firmy · Blokovaní inzerenti“** vs levé menu „Inzerenti“ a název „Inzerenti – Blokovaní inzerenti“ – terminologie firma/inzerent.
- **Chip „Ověřeno“ u blokovaných** – není vysvětleno, zda je to historický stav ověření; v detailu stavu Zablokovaný je ale stav účtu „Blokovaný“.
- **Chybí obraz odblokování** (klik na „Odblokovat inzerenta“ v menu Možnosti / tlačítko „Odblokovat“ v detailu) – není doložen výsledek ani potvrzení.
- **Terminologie akce:** text „Odblokovat inzerenta“ vs tlačítko v detailu „Odblokovat“ (aplikace to sama přiznává v poznámkách stránky Možnosti inzerenta).
- Chybí prázdný stav, stránkování, popis chování pole Hledání.


## ActiJobs Admin — Inzerenti – Hromadné akce

- **ID:** `admin/inzerenti-vap/inzerenti-hromadne-akce` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hromadne-akce
- **Kolize názvů „Možnosti“:** měsíční menu hromadných akcí na výpisu má stejný titulek „Možnosti“ jako per-inzerent menu v detailu (stránka Možnosti inzerenta) – snadno zaměnitelné.
- **Chybí tlačítko Zpět** v patičce modalu (na rozdíl od jiných modalů).
- **Odkud přesně se modal otevírá:** text říká tlačítko Hromadné akce na výpisu; screenshot je jen modal bez pozadí.
- **Potvrzení akcí** („provedou se pro všechny inzerenty“) – není na screenshotu vidět žádné varování před spuštěním hromadné akce nad celým portálem; to řeší až potvrzovací krok na podstránkách.
- Není popsáno, zda jsou akce dostupné jen pro roli admin nebo i pro jiné role.


## ActiJobs Admin — Inzerenti – Prodloužit služby

- **ID:** `admin/inzerenti-vap/inzerenti-prodlouzit-sluzby` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-prodlouzit-sluzby
- **Validace u větve výpadek:** hvězdičky u Výpadek od/do a Členství/Inzerci naznačují povinnost, ale chybí screenshot validace prázdných dat výpadku; u výpadkové větve se důvod nevyplňuje.
- **Co dělá pole Členství/Inzerci při výpadku:** v obr. 1 je editovatelné (11) a Celkem = 11 + 3; text říká jen, že se přičtou 3 dny. Není jasné, zda jde o základní dny, které admin může měnit, nebo jen dopočet.
- **Výsledkový text:** „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“ (gramatika mockupu).
- **Popis hotovo – vlastní** v textu říká jen „bylo prodlouženo členství“ (bez inzerce) – odpovídá screenshotu, protože inzerce byla 0; není doloženo, jak vypadá hotovo při vlastním prodloužení s oběma službami > 0.
- **Důvod u výpadku:** text říká, že důvod je povinný jen při vlastním prodloužení; u výpadku se neukládá (není potvrzeno, zda se automaticky negeneruje nějaký důvod).
- **Jak se pozná „výpadek“:** admin zadává ručně datum od–do; není popsáno, zda se podle něj něco validuje (např. překryv, budoucnost) ani jaká je délka výpadku vs fixní 3 dny.
- **Po dokončení:** není doloženo, zda se modal zavře na výpis, nebo zda se stav propíše do karet inzerentů.
- **Terminologie:** „Inzerci nabídek“ (4. pád v labelu) vs „Inzerce nabídek“ v textu.


## ActiJobs Admin — Inzerenti – Přidat ActiBony

- **ID:** `admin/inzerenti-vap/inzerenti-pridat-actibony` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-pridat-actibony
- **0 AB ve formuláři vs 5 000 AB v potvrzení/hotovo** – mockup nekonzistence (přiznáno v Poznámce).
- **Hotovo zobrazuje „Členství o 183 dní“** – omylem převzato z Prodloužit služby (přiznáno v Poznámce); správně by výsledek neměl mít řádek o členství.
- **Chybí validační stav** (prázdný počet, 0, nečíselná hodnota, prázdný důvod) a chybí stav „žádní inzerenti v zemi“.
- **Měna vs AB:** text říká, že země určuje měnu, ve které se ActiBony připisují; screenshoty zobrazují jen jednotku „AB“ a částku bez měnového symbolu – není jasné, jak se měna projeví v UI (přepočet 1 AB = 1 CZK/EUR?).
- **Slovenská větev není nakreslená** (žádný screenshot s EUR/ Slovenskem ve formuláři/potvrzení).
- **Terminologie:** „Česká Republika“ (velké R) vs „České Republiky“ v potvrzení (2. pád) vs jinde „Česká republika“.
- **Co se stane po Ok** a zda se transakce propíše všem inzerentům (včetně neověřených/nedokončených) není na stránce vysvětleno.


## ActiJobs Admin — Detail inzerenta – Stavy

- **ID:** `admin/inzerenti-vap/detail-inzerenta-stavy` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-stavy
- **Tlačítko „Historie“:** text i jeden z odstavců tvrdí, že je jen u stavu Neověřený, ale screenshot „Nepodařilo se ověřit“ (obr. 3) jasně ukazuje oranžové „Historie“ vedle „Možnosti“. Text u stavu Nepodařilo se ověřit navíc říká „Dole je tlačítko Možnosti“ a Historie nezmiňuje.
- **Název počítadla:** u Ověřeného/Zablokovaného/Smazaného je „Účetnictví“, u Neověřeného/Nepodařilo se ověřit/Nedokončené registrace „Objednávky a faktury“ – může být záměr (jiná dostupná entita podle stavu), nebo terminologická nekonzistence; text to nijak nevysvětluje.
- **Šipky » u Členství/ActiBony:** u Ověřeného, Zablokovaného a Smazaného mají hodnoty „PREMIUM »“ a „25 600 AB »“, ale u Nepodařilo se ověřit „PREMIUM“ a „25 600 AB“ bez šipky (i když v menu Možnosti jsou dostupné). U Neověřeného je „Žádné“/„0“ bez šipky. Není jasné, zda jde o mockup nekonzistenci.
- **Smazaný uživatelem:** screenshot je jen výřez pruhu, chybí celý detail (chip, tlačítko Obnovit?, data, Možnosti) – nelze potvrdit, že je zbytek stejný jako u Smazaný.
- **Text u Smazaný říká „Data jsou stejná jako u ověřeného účtu“** – screenshot to potvrzuje; u „Smazaný uživatelem“ to text neříká.
- **Chybí výsledné stavy inline akcí** (Ověřit / Odblokovat / Obnovit) – nejsou doložené potvrzení, změna chipu ani e-mail.
- **Chybí obsah tlačítka Historie, tabů Nabídky/Odpovědi/Uživatelé/Subjekty/Inzertní profily** a vysvětlení, proč jsou některé počty bez odkazu (0 obyčejně, 1x/3x teal odkazy).
- **Koš u platebních účtů** naznačuje mazání účtu, ale není doloženo potvrzení ani oprávnění.
- **„Ziskový subjekt“ / „Česká Republika“** – mockup hodnoty, ne číselníky.


## ActiJobs Admin — Možnosti inzerenta

- **ID:** `admin/inzerenti-vap/moznosti-inzerenta` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/moznosti-inzerenta
- **Chybí screenshot pro „Nepodařilo se ověřit“** – tvrzení o shodné nabídce s Neověřeným je jen textové.
- **Odpovědi u Neověřeného:** poznámka „Možné až po dokončení registrace“, i když registrace je již dokončená (text to sám označuje za nesrovnalost); správně by mělo být stejně jako u ostatních „Možné až po ověření identity“.
- **Terminologie akcí:** „Zablokovat účet“ (detail/menu) vs „Odblokovat inzerenta“ vs „Obnovit inzerenta“ vs „Smazat účet“ – míchá účet/inzerent; navíc v detailu je inline tlačítko „Odblokovat“/„Obnovit“ (bez slova inzerenta).
- **Chybějící položka „Platební údaje“** v menu, i když jsou platební údaje součástí detailu.
- **Odblokovat inzerenta vs Zablokovat účet:** u Zablokovaného chybí možnost znovu zablokovat nebo ověřit; u Smazaného chybí Smazat účet.
- **Přihlásit se za firmu je dostupné i u Nedokončené registrace, Neověřeného, Zablokovaného** (šedé jen u Smazaného) – není vysvětleno, zda je impersonace bezpečná u neověřených účtů.
- **Chybí potvrzení a výsledky akcí** (Zablokovat účet, Smazat účet, Odblokovat, Obnovit, Ověřit účet, Přihlásit se za firmu) – nejsou na žádném screenshotu.
- **Chybí chování po kliknutí na dostupnou položku menu** (zda modal zmizí a otevře se tab, nebo jen změní obsah).
- **U Smazaného** je v Akcích jen Obnovit inzerenta + šedé Přihlásit se za firmu; chybí potvrzení, že Smazat účet opravdu není dostupné ani v jiné podobě.


## ActiJobs Admin — Detail inzerenta – Členství

- **ID:** `admin/inzerenti-vap/detail-inzerenta-clenstvi` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-clenstvi
- **Chybí celá obrazovka** – „soubor 02. - Detail - Členství nebyl dodán“; jde o největší mezeru této stránky.
- Nevíme: jak vypadá přehled členství a platnost, jak je řešená historie změn, jaká pole má formulář úpravy/prodloužení, jaké jsou validace, potvrzení, výsledkové obrazovky a chybové stavy.
- Není jasné, zda je tab Členství jen pro čtení, nebo zda umožňuje i ruční změnu typu členství (nejen prodloužení).
- Není doloženo, zda se úprava členství liší podle stavu účtu (ověřený vs ostatní) – menu Možnosti ukazuje Členství nedostupné u neověřených stavů, ale nebylo to ověřeno na samotné obrazovce.
- Není vazba na stránku „Detail inzerenta – Fakturační údaje“ (zmíněná v Souvisejících na stránce Stavy), která v batchi není.


## ActiJobs Admin — Detail inzerenta – ActiBony

- **ID:** `admin/inzerenti-vap/detail-inzerenta-actibony` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-actibony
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


## ActiJobs Admin — Detail inzerenta – Subjekty

- **ID:** `admin/inzerenti-vap/detail-inzerenta-subjekty` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-subjekty
- **Překlep „Ičo vs IČO“**: textová poznámka tvrdí „Ičo místo IČO“ i v červeném pruhu („Firmu nebylo moŽé ověřit … a Ičo místo IČO“), ale červený pruh na screenshotu žádné „Ičo“ neobsahuje (jen text o ověření) a v seznamu je vidět „IČO:“. Možná starší verze screenshotu/textu.
- **American restaurant s.r.o.** je Neaktivní bez vysvětlujícího pruhu, ačkoli text říká, že neaktivní firmy mají pruh červený nebo oranžový.
- Text odkazuje na „Možnosti inzerenta“ a „Detail inzerenta – Stavy“ – nejsou součástí této stránky.
- Není jasné, zda je celá karta firmy klikatelná, nebo jen název (na obrázku není hover/odkaz vidět; název je teal).
- Není popsáno, co se stane po registraci nové firmy (jaký stav dostane) ani jaké jsou podmínky pro „Fakturační subjekt“ (jen jedna firma? lze přepnout?).


## ActiJobs Admin — Detail inzerenta – Nabídky

- **ID:** `admin/inzerenti-vap/detail-inzerenta-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-nabidky
- **Koncept v Možnostech:** text „Koncept: pouze Náhled.“ vs Obr. 8, který ukazuje plné menu včetně „Odblokovat“.
- **Blokovaná v Možnostech:** text „Blokovaná: … Odblokovat.“ vs Obr. 9, který ukazuje „Obnovit“ (a „Odblokovat“ je na Obr. 8 u Konceptu – pravděpodobně záměna labelů/obrazů).
- Text uvádí „Odpovědi (56 neposouzených)“, „Historie nahlášení (2 inzerce / 60 nahlášení)“ jako obecné hodnoty – na všech modalových screenech jsou stejná čísla (mockup).
- Modal „Důvod blokace/smazání“ obsahuje text, který obsahově nesouvisí s důvodem blokace (šablona pro kandidáty) – pravděpodobně placeholder.
- Levá navigace na Obr. 1–5 je „Dashboard, Inzerenti, Inzerce, Editace, Uživatelé“, zatímco u jiných stránek knihy je vidět plná verze (Tikety, Promo kódy, Editace položek, Nastavení) – starší shell screenshotů.
- Počty v tabech a „Zobrazit 135 nabídek“ jsou vzorové.


## ActiJobs Admin — Detail inzerenta – Odpovědi

- **ID:** `admin/inzerenti-vap/detail-inzerenta-odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-odpovedi
- Text přiznává překlep v checkboxu: „Zobrazit pouze odpovědi aktivních inzerci“ (správně inzerce) – na screenshotu Obr. 1 je vidět **„Zobrazit pouze odpovědi aktivních Inzercí“** (velké I, s diakritikou), tedy mírně odlišný text než v poznámce.
- Počty u všech tabů jsou 48 (mockup) a „48 Uchazečů“ – nejde o reálná data.
- Detail odpovědi zobrazuje datum relativně („Před 21 minutami“), výpis absolutně („25.11.2018 08:2“ – oříznuté) – text sám doporučuje sjednotit.
- Obr. 10 a 11 jsou duplicitní.
- V Obr. 3 (vybraný termín) je u „od 25.11.2018 07:42“ bod, který vizuálně působí červeně, ale v modalu Obr. 5 je stejný termín se zeleným/teal bodem – může jít o barevný artefakt screenshotu; dle textu je zelený = aktuální.
- Není vysvětleno, co znamená ikona oka za jménem Luboše Zajíčka ve výpisu (pravděpodobně „zobrazeno/otevřeno“ nebo upozornění).


## ActiJobs Admin — Detail inzerenta – Uživatelé

- **ID:** `admin/inzerenti-vap/detail-inzerenta-uzivatele` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-uzivatele
- **Breadcrumb/levé menu:** screenshoty používají „Firmy · Detail firmy · Uživatelé“ a aktivní položku Firmy místo „Inzerenti · Detail inzerenta · Uživatelé“ – text na to upozorňuje v Poznámkách.
- **Jména:** v seznamu je Norbert Makaví, v potvrzení stejné jméno, ale e-mail u Norberta je „františek.makavi@…“ a u Vincenta Šefíka v detailu administrátora je e-mail/telefon Františka Manažírka – mockup nekonzistence.
- **Práva:** odsazená hierarchie, ale popisky se liší jen slovesem (spravovat / zobrazovat) – text doporučuje sjednotit.
- Text říká, že u neaktivního uživatele je červený štítek „Odkaz vypršel“ – v seznamu je „Odkaz vypršel“ označen jako stav místo „Neaktivní“; není vysvětlen rozdíl mezi stavy Neaktivní a Odkaz vypršel (které oba vedou na tlačítko Deaktivovat, resp. Aktivovat).
- V Obr. 12 je tlačítko Deaktivovat vykreslené jako aktivní, i když checkbox není zaškrtnutý (mockup).
- Není popsáno, co je „Odkaz“ (pravděpodobně aktivační/registrační odkaz s expirací) ani délka jeho platnosti.
- Chybí informace o zakládání/pozvání nového uživatele (na této stránce není žádné tlačítko Přidat uživatele).


## ActiJobs Admin — Detail inzerenta – Inzertní profily

- **ID:** `admin/inzerenti-vap/detail-inzerenta-inzertni-profily` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-inzertni-profily
- **Duplicitní breadcrumb** „Detail inzertního profilu · Detail inzertního profilu“ – přiznáno v textu i na Obr. 2–10.
- **Překlep v mockupu:** text zmiňuje název mockupu „Deatail - Profil byl odeslán ke schválení“ – na screenshotu Obr. 6 je vidět breadcrumb bez „Deatail“ (jen „… · Detail inzertního profilu · Detail inzertního profilu“); překlad/artefakt v původním mockupu.
- **Terminologie:** „V inzerátu“ (detail) vs „V inzerci“ (jiné části dokumentace) – sjednotit.
- **Pruhy v detailu jsou kratší než text:** u „Logo bylo zablokováno“ a „Název nebyl schválen“ text popisuje výzvu k nápravě / kontakt pro ověření, ale screenshoty ukazují jen titulek pruhu (kontakt je ve výpisu).
- **Smíchání dat:** hlavička „KFC“ vs Základní údaje „Amrest a.s.“; logo AmRest u KFC; v seznamu „Pizza Tagliatela“ vs La Tagliatella, „Starbucks“ vs Burger King, „????“.
- Není popsáno, co přesně zobrazuje stav s tiketem (text jen říká, že v administraci existuje varianta s aktuálním/novým názvem a stavem, kdy k profilu existuje tiket).


## ActiJobs Admin — Detail inzerenta – Fakturační údaje

- **ID:** `admin/inzerenti-vap/detail-inzerenta-fakturacni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-fakturacni-udaje
- **Na Obr. 4 (ověřeno bankovním účtem)** je vedle původního města fialově „Praha 5 - Radlice“, ale u DIČ oranžově „CZ27604977“ – dvě různé barvy pro ruční úpravu vs čekající změnu (text to takto vysvětluje: fialová = manuálně upravená, oranžová = čeká na schválení).
- **Poznámky upozorňují** na štítek „Kod odeslán“ bez diakritiky a na tvar „Opravdu si přejete upravit tyto údaje?“ bez mezery před otazníkem.
- Na screenshotu Obr. 1 je typ firmy „Ziskový subjekt“, text neuvádí konkrétní hodnoty.
- Není popsáno, kdo a jak schvaluje čekající oranžové změny (jak dlouho trvá schválení, kdo je schvaluje) – pouze legenda.
- RAW data jsou zobrazená jen schematicky (JSON na screenshotu je drobný, klíče jako Ico, Dic, DatumZapisu, StavSubjektu, Adresa…).


## ActiJobs Admin — Detail inzerenta – Platební údaje

- **ID:** `admin/inzerenti-vap/detail-inzerenta-platebni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-platebni-udaje
- Text přiznává překlep v potvrzení („firmě toto firmě“) i vzorovou firmu ABC a.s. v dialogu duplicity – screenshoty to potvrzují.
- Text popisuje „Přidání účtu – číslo účtu“ se dvěma stavy (chyba, vyplněno), IBAN obdobně; vše sedí.
- Není popsáno, kde přesně se v detailu inzerenta platební údaje zobrazují (seznam existujících účtů) – tato stránka dokumentuje jen dialogy.
- Není vysvětleno, proč se v potvrzení zobrazuje pole „Název účtu“ s hodnotou „-“ (pravděpodobně volitelné pojmenování účtu).


## ActiJobs Admin — Objednávky – Výpis a filtry

- **ID:** `admin/inzerenti-vap/objednavky-vypis-a-filtry` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-vypis-a-filtry
- Text zmiňuje filtry **Stav, Platební metoda, Datum od/do** – na screenshotech filtrů jsou jen Stát, Firma/IČO, Číslo promokódu, Datum od, Položky; chybí screenshoty pro Stav, Platební metodu, Datum do (a Promokód je pojmenován „Číslo promokódu“).
- Obr. 2 je z globálního Účetnictví (bez breadcrumbu inzerenta, s firmou v kartě), Obr. 1 je z detailu inzerenta – mírně odlišné rozvržení hlavičky i obsahu karty.
- Hledání dokladu je jen odkázáno na stránku Doklady, bez vlastního screenshots.
- Počty (16 / 125 698) a stránkování 1/3 jsou mockup.


## ActiJobs Admin — Objednávky – Stavy

- **ID:** `admin/inzerenti-vap/objednavky-stavy` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-stavy
- Text u Zaplacené zmiňuje „možnost storna“ – na screenshotu není tlačítko storna vidět, je skryté v menu Možnosti.
- Text u Čeká na platbu – Proforma popisuje „vystavená proforma faktura s platebními údaji a QR kódem“ – screenshot to potvrzuje.
- Nadpisy sekcí se drobně liší (Cena celkem s DPH vs Cena celkem, Dph 21 % vs DPH 21 %).
- Obr. 4 (nezaplacený dobropis) ukazuje K úhradě 49 608,79 Kč, což je jiná částka než souhrn objednávky 9 678,79 Kč – jde o mockupovou nekonzistenci (částka dobropisu).
- Obr. 1 a 2 mají číslo objednávky 203012569, Obr. 3 a 4 CZ2030120234897.
- Chybí popis přechodů mezi stavy (kdo/kdy mění stav) – plyne z kontextu plateb a dobropisů.


## ActiJobs Admin — Doklady

- **ID:** `admin/inzerenti-vap/doklady` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/doklady
- Text popisuje „seznam dokladů s číslem, datem, částkou a stavem“ v okně dokladů, ale screenshot Obr. 1 ukazuje modal akcí k jednomu dokladu (Zobrazit/PDF/ISDOC); seznam dokladů je v detailu objednávky (jen čísla a odkazy). Text je mírně nepřesný / zjednodušený.
- V hledání je vstup „PF70301202351“, ale výsledky jsou dvě objednávky bez zobrazené částky (jen čísla dokladů a stav) – text říká „Výsledek: nalezené doklady s částkami a stavem“; na screenshotu částky vidět nejsou (jen stav).
- Stránkování 1/3 je pod modálem, neuvnitř (mockup).
- Chybí popis „detailu dokladu“ jako samostatné obrazovky (modal jen nabízí akce).


## ActiJobs Admin — Převystavení a dobropis

- **ID:** `admin/inzerenti-vap/prevystaveni-a-dobropis` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/prevystaveni-a-dobropis
- **Obr. 8 vs text:** text popisuje „vybraný účet, banka a e-mail“, screenshot ukazuje prázdný účet a e-mail s hláškou o smazaném účtu.
- **Tlačítka dobropisu:** v kroku 1–2 dobropisového formuláře je tlačítko pojmenované „Převystavit fakturu“ (zřejmě copy chyba ze šablony převystavení), v potvrzení je „Vystavit dobropis“.
- **Potvrzení dobropisu (Obr. 9)** ukazuje „Platební brána“, i když formulář měl aktivní „Číslo účtu“ – mockup nekonzistence.
- **Částky:** K vrácení 49 608,79 Kč (Obr. 10–12) vs K úhradě −21 778,79 Kč (Obr. 9) vs souhrn objednávky 9 678,79 Kč – mockupová data.
- Text zmiňuje vrubopis jen v Možnostech, chybí jeho obrazovka.
- Překlep v podtitulu „vyrovnat se tak z odběratelem“ (správně s odběratelem).


## ActiJobs Admin — Výběr existujícího účtu

- **ID:** `admin/inzerenti-vap/vyber-existujiciho-uctu` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vyber-existujiciho-uctu
- **Popisky vs obsah screenshotů:** text oddíl „Seznam účtů“ popisuje „číslo účtu, označení (FIO) a název banky u každého účtu“ – to odpovídá Obr. 3 (modal Výběr účtu), ale Obr. 1 je prázdný formulář. Oddíl „Vybraný účet“ popisuje „číslo účtu, FIO a číslo/Kód banky (Komerční banka)“ – opět jde o řádky v modalu Obr. 3. Obr. 2 je „Vyplněný účet“ (vložený do formuláře).
- V Obr. 2 není vidět pole Kód banky (oproti Obr. 1), pravděpodobně se po vložení existujícího účtu skryje nebo je nahrazeno křížkem.
- Text zmiňuje „Vybrat z existujících účtů“ jako odkaz ve formuláři – potvrzeno na Obr. 1 a 2.


## ActiJobs Admin — Výpis účtu – Transakce

- **ID:** `admin/inzerenti-vap/vypis-uctu-transakce` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-transakce
- Číselné údaje v přepínači Příchozí/Odchozí jsou nekonzistentní mezi screenshoty (počty 4 552 365 / 695 vs částky 57 899 Kč / 695 Kč) – jde o mockup.
- Všechny karty jsou v mockupu identické (Dobra firma, stejné datum, účet, VS, částka).
- Text zmiňuje „filtr“ (`Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí`), na screenshotech je vidět jen lupa (hledání) a přepínač směru, nikoli samostatné tlačítko filtru.
- Chybí popis akcí nad transakcí (párování s objednávkou, označení jako ignorované) – na screenshotech nejsou vidět žádná akční tlačítka na kartě; pravděpodobně v modalu „Okna transakcí“ (odkaz na stránku Výpis účtu – Okna transakcí).
- Levá navigace na screenshotu neobsahuje „Inflera“/breadcrumb na Obr. 2–4 (jsou oříznuté) – drobnost.


## ActiJobs Admin — Výpis účtu – Okna transakcí

- **ID:** `admin/inzerenti-vap/vypis-uctu-okna-transakci` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-okna-transakci
- **Text vs obr. 4:** dossier píše „upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“; screenshot přesně: „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnity“ (včetně gramatické chyby „by si měl“).
- **Text vs obr. 6:** dossier mluví o „oranžovém upozornění (částečná úhrada)“; screenshot má oranžový banner „Částky nesouhlasí“ a částky 55 695 Kč vs 15 262 Kč.
- **Checkbox u přiřazení:** na obr. 5 i 6 je checkbox nezaškrtnutý, přesto je tlačítko Přiřadit vykreslené jako aktivní teal. Není jasné, zda je checkbox povinný (validace při kliknutí) nebo jen potvrzovací. Text „(AKCE JE NEVRATNÁ)“ je na screenshotu.
- **Překlep v checkboxu:** „zkontrolovat“ místo „zkontroloval“.
- **Mock data nekonzistentní:** „Dobra firma“ (obr. 1) vs „Dobra firma sro“ (obr. 5/6/9); odchozí transakce má typ pohybu „Okamžitá příchozí platba“; částka objednávky v souhrnu 55 695 Kč vs Obsah „PREMIUM, 50 000 AB“.
- **Chybí screenshoty:** přechod z kliknutí na řádek výsledku hledání do potvrzení; prázdný výsledek hledání; kde přesně končí Zpět z potvrzovací obrazovky; jak vypadá samotný Výpis účtu – Transakce a jeho sekce (Nespárované/Spárované/…); zda lze otevřít detail objednávky/firmy z teal odkazů.


## ActiJobs Admin — Uchazeči – Výpis

- **ID:** `admin/uchazeci/uchazeci-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-vypis
- Dossier říká „filtr Stát (Česká Republika), vyhledávání, řazení“ – screenshot neukazuje klasické vyhledávací pole, jen lupa jako tlačítko u filtru Stát a prázdný pruh v záhlaví karty seznamu. Není jasné, zda prázdný pruh je vyhledávání, nebo jen prázdná hlavička.
- Nejsou uvedeny možnosti selectu Stát ani chování při změně (zda se aplikuje hned, nebo až lupou).
- Není popsán prázdný stav, loading, chybový stav ani počet položek na stránce (fixed 6?).
- Mock data jsou zjevně syntetická (stejný kontakt u všech řádků, duplicitní Martin Novák).


## ActiJobs Admin — Uchazeči – Filtry a řazení

- **ID:** `admin/uchazeci/uchazeci-filtry-a-razeni` · **URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-filtry-a-razeni
- Na této stránce nejsou screenshoty pozadí (výpisu), takže není vidět, která ikona přesně otevírá který dialog; na stránce `uchazeci-vypis` je vidět jen ikona řazení (A/Z) a lupa u filtru Stát.
- Není vyobrazeno, jak se dialog Zachová po kliknutí na volbu řazení (zda se sám zavře a hned překreslí výpis) ani zda je aktuálně zvolená volba nějak zvýrazněna.
- Chybí chování při bezvýsledném hledání (prázdný stav s hláškou?), minimální délka dotazu, debounce.
- Mock kontakt je opět stejný u všech uchazečů (syntetická data).


## ActiJobs Admin — Uchazeči – Detail – Odpovědi

- **ID:** `admin/uchazeci/uchazeci-detail-odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-odpovedi
- Text uvádí jen dvě karty odpovědí; screenshot má navíc třetí částečně viditelnou kartu `Řidič nákladního vozu — Praha` (pravděpodobně stejná jako v Uložených nabídkách).
- Chybí screenshoty stavů Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem a prázdného stavu (0 odpovědí, např. Odmítl jsem (0) je aktuálně aktivní jen jako chip).
- Není vyobrazena akce ikony kopírování (potvrzení/toast) ani chování při kliknutí na kartu odpovědi (zda je klikací).
- Dossier zmiňuje „Rozdíl proti Historii odpovědí“ s odkazem na dokument, který v batchi není – přesné uživatelské chování je mimo rozsah.


## ActiJobs Admin — Uchazeči – Detail – Uložené nabídky

- **ID:** `admin/uchazeci/uchazeci-detail-ulozene-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-ulozene-nabidky
- **Duplicitní řádek `Motoran s.r.o.`** u druhé karty na screenshotu (dvě stejné řádky s ikonou budovy) – pravděpodobně chyba mocku/renderu; text uvádí jen jednu firmu.
- Dossier u druhé karty píše „cestování Německo, Belgie, Holandsko“, screenshot přesně `Vyžaduje cestování: Německo, Belgie, Holandsko`; u třetí karty text „cestování Česká Republika“, screenshot `Vyžaduje cestování: Česká Republika` (bez „Vyžaduje“ v seznamu).
- Text vyjmenovává „logem firmy“ u všech karet, ale druhá karta logo nemá (jen prázdné místo).
- Nejsou doloženy: prázdný stav, počet karet na stránce, řazení (odvozeno z dat), proklik z karty na detail nabídky, přepínání stránek.


## ActiJobs Admin — Uchazeči – Detail – ActiAgenti

- **ID:** `admin/uchazeci/uchazeci-detail-actiagenti` · **URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-actiagenti
- Dossier přepisuje parametry malými písmeny („Jihlava + 10 km, od 25 000 Kč, plný úvazek“); screenshot má každý segment s velkým začátečním písmenem (`Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek`) – kosmetický rozdíl.
- Chybí prázdný stav (uchazeč bez ActiAgentů), řazení, počet na stránce a jakýkoli proklik (např. na detail ActiAgenta nebo jeho výsledky).
- Není jasné, zda jde o aktivní či neaktivní agenty – žádný stavový indikátor na screenshotu není.


## ActiJobs Admin — Inzerce – Výpis

- **ID:** `admin/inzerce/inzerce-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-vypis
- Text popisuje štítek `tip` jako zelený a `Horká nabídka` jako fialový; na screenshotu je `tip` světle tyrkysový/modrozelený a `Horká nabídka` světle růžový štítek s fialovým plamenem/textem.
- Na 4. kartě je v levém horním rohu malá šedá ikona oka – není vysvětlená (pravděpodobně hover/„zobrazit“ prvek nebo artefakt screenshotu).
- Není vidět stránkování ani „načíst další“, přestože je 35 697 nabídek.
- Nejsou vyobrazeny možnosti řazení „Podle relevance“, prázdný stav ani stav načítání.
- Mock počty jsou nekonzistentní mezi stránkami (35 697 zde vs 236 514 na Hledání).


## ActiJobs Admin — Inzerce – Hledání

- **ID:** `admin/inzerce/inzerce-hledani` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-hledani
- Text říká „Pracovní úvazek (Nezáleží, Plný úvazek, Zkrácený úvazek/Brigáda)“ – na screenshotu jsou to radio tlačítka, potvrzeno.
- Text zmiňuje „výběr na mapě“ – na screenshotu je jen ikona cíle (zaměřovač) vedle lupy; mapa samotná není vyobrazena.
- Nejsou vyobrazeny rozbalené filtry `Klíčové slovo`, `Inzerent`, `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta` – neznáme jejich hodnoty ani validace.
- Chybí chování při nevyplnění (odeslání prázdného hledání), minimální délka klíčového slova, chování při 0 výsledcích, a zda se filtry pamatují mezi otevřeními.
- Počet 236 514 je v rozporu s 35 697 na Výpisu (mock data).


## ActiJobs Admin — Inzerce – Detail nabídky

- **ID:** `admin/inzerce/inzerce-detail-nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-detail-nabidky
- **Starší screenshot vs novější text:** text popisuje nové chování (Další nabídky inzerenta = nový tab `Inzerenti → Nabídky`, klik na inzerenta → detail inzerenta v adminu); screenshot má tlačítko `Další nabídky inzerenta` a staré okno prohlížeče.
- **Duplicita benefitů** na screenshotu (13.plat, Auto i pro soukromé účely, Příspěvek na sport vykreslené 2×).
- Text zmiňuje „červený štítek 2 inzerce / 60 nahlášení a ikony telefonu a chatu“ – na screenshotu jsou ikony v samostatných fialových čtvercích vedle červeného štítku, potvrzeno.
- Není vyobrazeno nové umístění „dalších nabídek inzerenta“ v tabu Inzerenti → Nabídky, ani detail inzerenta po kliknutí na KFC.
- Chybí chování při chybějícím kontaktu/benefitu, délka popisu, zda jsou Předchozí/Další vázány na aktuální filtrovaný výpis, a přesný vzhled nového (širokého) admin layoutu této stránky.


## ActiJobs Admin — Inzerce – Možnosti

- **ID:** `admin/inzerce/inzerce-moznosti` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-moznosti
- Text popisuje štítek `56 neposouzených` jako **červený**; na screenshotu je tmavě purpurový/plum (mauve). Obsahově jde o stejný prvek.
- Chybí screenshot samotné stránky `Inzerce – Odblokovat nabídku` (je pouze odkazovaná; v batchi není).
- Není vyobrazeno chování při kliknutí na položky (zda se modal zavře před otevřením nového tabu) ani klávesové zkratky.
- Není jasné, zda se počty v badge aktualizují živě, nebo při otevření modalu.


## ActiJobs Admin — Inzerce – Odpovědi

- **ID:** `admin/inzerce/inzerce-odpovedi` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odpovedi
- **Starší layout screenshots:** screenshot má levé menu `Dashboard, Inzerenti, Inzerce, Editace, Uživatelé` a breadcrumb pod Inzerenty; text popisuje otevření z `Možnosti` v Detailu nabídky. Nový layout (s Uchazeči, Účetnictvím, Tikety…) zde není.
- **Počty:** `3 Uchazeči` vs `Neposouzení (4)`; rovněž všechny ostatní stavy mají v mocku stejné číslo 48.
- Text říká „Otevírá se z menu Možnosti a zobrazí se v novém tabu s vybranou nabídkou ve stavu neposouzení“ – screenshot potvrzuje aktivní chip Neposouzení (4).
- Není vyobrazena akce po kliknutí na řádek uchazeče (detail odpovědi, přechod na detail uchazeče, změna stavu, poznámky), ani možnost hromadných akcí.
- Není vyobrazen prázdný stav, stránkování (3 řádky), ani chování filtru Termín inzerce (rozsah od–do?).


## ActiJobs Admin — Inzerce – Historie nahlášení

- **ID:** `admin/inzerce/inzerce-historie-nahlaseni` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-historie-nahlaseni
- **Datumy:** dossier u záznamu #0000001 uvádí „zelený štítek s datem 26.11.2018 08:26“ a u #0000006 „červený štítek s datem 27.11.2018 08:26“ (souhlasí se štítky na screenshotu), ale hlavní řádek data nahlášení je na screenshotu u obou `25.11.2018 08:25` (text ho neuvádí).
- **Starší admin layout:** screenshot má aktivní položku `Firmy` a menu bez Uchazečů/Účetnictví/Tiketů (verze se liší i od `inz-odpovedi`, kde je aktivní Inzerenti + Editace).
- **Nejednoznačný význam barevného štítku:** text jen říká „odlišují datum podle stavu nahlášení“ – přesný stav (vyřešeno/zamítnuto/ověřeno) není popsán, jen ikony fajfka vs zákaz.
- **Agregace:** není jasné, zda `#0000001` je ID nabídky nebo ID nahlášení; počty 59 a 1 naznačují agregaci po nabídce.
- Chybí neaktivní/prázdný stav, chování kliknutí na záznam (detail nahlášení?), a vysvětlení, kdo je `Lukáš Mára` / `Erik Ibolya` (uchazeč, který nahlásil, nebo admin, který vyřešil).


## ActiJobs Admin — Inzerce – Zablokovat nabídku

- **ID:** `admin/inzerce/inzerce-zablokovat-nabidku` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-zablokovat-nabidku
- **Výsledek větve B:** dossier píše „Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazání).“; screenshot má `(smazaní) ?` (překlep a otazník navíc).
- **Popisek „žluté potvrzení“:** na screenshotu je checkbox s oranžovým rámečkem a oranžovým textem (ne žluté pozadí) + oranžová výstražná ikona; obsahově shodné.
- **Validace důvodu:** není vidět, zda je důvod povinný – na obr. 1 je tlačítko Pokračovat teal aktivní i s prázdnou textareou; není vyobrazen chybový stav.
- **Chování Zpět:** není vyobrazeno, zda se vrací s zachovaným rozpracovaným důvodem nebo prázdný.
- **Firma `xyz sro`** v oranžovém upozornění je zřejmě placeholder/mock; reálně se dosadí název firmy inzerenta.
- Chybí navazující obrazovka `Inzerce – Odblokovat nabídku` (odkazovaná, není v batchi).


## ActiJobs Admin — Inzerce – Odblokovat nabídku

- **ID:** `admin/inzerce/inzerce-odblokovat-nabidku` · **URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odblokovat-nabidku
- Text sám v úvodu uvádí, že okno se otevírá „z menu Možnosti“, ale přesný název položky menu není na této stránce (je na stránce Inzerce – Možnosti).
- Text nazývá potvrzení „žluté“, na screenshotu je oranžový/amber label a checkbox (text i rámeček oranžové), po zaškrtnutí text ztmavne.
- Není popsáno, co přesně dělá „přes systém odblokování“ uživatele (kdo žádá o odblokování a kde) – jen odkaz na tiket.
- Není popsán audit/log ani zda se po odblokování mění jen stav nabídky nebo i něco dalšího.


## ActiJobs Admin — Objednávky – Výpis a filtry

- **ID:** `admin/ucetnictvi/objednavky-vypis-a-filtry` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-vypis-a-filtry
- **Chybějící screenshoty filtrů**: text vyjmenovává Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky a Promokód; screenshoty pokrývají jen Stát, Firma/IČO, Číslo promokódu, Datum od a Položky. Chybí rozcestník filtrů, Stav, Platební metoda a Datum do.
- **Starší vs novější sada**: modaly filtrů jsou z 2026-11 (bez viditelného sidebaru z nové verze), výpis z 2026-12 (nová verze sidebaru). Nelze ověřit, zda se modaly v nové verzi změnily.
- **Nekonzistentní screenshot filtru**: po aplikaci filtru „Zaplacená“ se počet objednávek nezměnil (125 698) a změnily se stavy karet; text přitom tvrdí „zúžený výsledek“.
- Text uvádí „přepínač zobrazení, řazení a filtr“ – ikony na screenshotu nejsou textově popsány; předpoklad mřížka / A–Z / trychtýř.
- Není popsán vzhled a chování nabídky při přepnutí zobrazení (seznam vs. karty) ani řazení.
- Text „u specifických firem“ apod. patří k promokódům, ne sem.


## ActiJobs Admin — Objednávky – Stavy

- **ID:** `admin/ucetnictvi/objednavky-stavy` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-stavy
- Text u **Zaplacené** zmiňuje „možnost storna“, ale žádný screenshot storno neukazuje; nabídka Možností není na této stránce vyfocená (je na stránce Převystavení a dobropis a obsahuje dobropis/vrubopis/převystavení).
- Detail objednávky na obr. 3/4 používá jiný formát čísla (CZ2030120234897) než obr. 1/2/5 (203012569) – ukázková data.
- U obr. 4 (nezaplacený dobropis) je stav Zaplacená rozšířen o druhý štítek a nad objednávkou je navíc platební box s K úhradě; text to popisuje jen větou o červeném upozornění.
- Formát „Dph 21 %“ vs „DPH 21 %“ kolísá mezi screenshoty.
- Chybí popis, jak se stavy mění (kdo přepíná na Zaplacenou/Zrušenou, zda automaticky podle platby – viz stránka Výpis účtu – párování plateb).


## ActiJobs Admin — Doklady

- **ID:** `admin/ucetnictvi/doklady` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/doklady
- Text „Okno dokladů: seznam dokladů s číslem, datem, částkou a stavem; odsud se otevírá detail dokladu a akce (převystavení, dobropis)“ vs. screenshot 1 = akční menu jednoho dokladu (Zobrazit/PDF/ISDOC) a žádný seznam s datem/částkou uvnitř modalu.
- Text u hledání slibuje výsledky „s částkami a stavem“; screenshot výsledků nemá částky.
- Screenshoty jsou ze starší iterace (2026-11): sidebar bez „Účetnictví“ a bez „Tikety/Promokody/Nastavení“, položka „Uživatelé“; detail objednávky v pozadí má jiné uspořádání (Firma/IČO/Stát místo Fakturační údaje) než novější screenshoty na stránce Objednávky – Stavy.
- Chybí popis, co dělá „Zobrazit“ (náhled v modalu vs. nový tab) a zda se PDF/ISDOC generuje na serveru.
- Není popsáno, na co vede klik na výsledek hledání a jak se chová prázdný výsledek.
- Číslo objednávky v pozadí screenshotu 1 je oříznuté (`7030120236…`).


## ActiJobs Admin — Převystavení a dobropis

- **ID:** `admin/ucetnictvi/prevystaveni-a-dobropis` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/prevystaveni-a-dobropis
- **Label primárního tlačítka** na dobropisovém formuláři je ve screenshotech 02/03/04 „Převystavit fakturu“, ale na stránce Výběr existujícího účtu (stejný formulář) je „Pokračovat“ – pravděpodobně vývojová nekonzistence; text stránky říká „tlačítko Převystavit fakturu aktivní“.
- **Obr. 8** má alt „Dobropis – vyplněný účet“, ale zobrazuje prázdný účet a pole Email * s hláškou „Byl smazán účet musíš zadat email“; text „Stav: vybraný účet, banka a e-mail“ tomu neodpovídá.
- **Částky v mock datech**: potvrzení dobropisu řeší 21 778,79 Kč (CLASSIC + 50 000 AB), výsledkové obrazovky ukazují K vrácení / K úhradě 49 608,79 Kč; v seznamu položek chybí „VIP PLUS“ apod. – ukázková data.
- **Text „Co je vidět“ u dobropisu** říká „částky členství a ActiBonů, volba maximálního odpočtu, přepínač …, číslo účtu a kód banky“ – nesnižuje se o e-mail, který je na obr. 8.
- **Vrubopis** je zmíněn jen v Možnostech; žádný formulář, validace ani výsledek nejsou na stránce.
- **Vypnutý toggle** „Zároveň s dobropisem vrátíme vybranou částku“ není vyfocený (nevysvětleno, co se stane – jen snížení částky bez vrácení peněz).
- Není vysvětlen rozdíl mezi „Vystavit dobropis“ a „Vystavit vrubopis“ z pohledu dokladů/DPH.
- V textu „Go Pay“ vs. v UI „Go Pay“ (odkaz) a „Gopay“ (popis brány) – kolísá branding.


## ActiJobs Admin — Výběr existujícího účtu

- **ID:** `admin/ucetnictvi/vyber-existujiciho-uctu` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vyber-existujiciho-uctu
- Text nadpisu **„Seznam účtů“** u obr. 1 popisuje „co je vidět: číslo účtu, označení (FIO) a název banky u každého účtu“ – to je ale na obr. 3 (modal), obr. 1 je formulář s odkazem.
- Text **„Vybraný účet: Co je vidět: číslo účtu, FIO a číslo/Kód banky (Komerční banka)“** míří zřejmě na řádky v modalu (dva účty, FIO a Komerční banka), ne na „vybraný účet“ v podobě formuláře (obr. 2).
- Primární tlačítko formuláře je zde **„Pokračovat“**, na stránce Převystavení a dobropis (stejný formulář) **„Převystavit fakturu“** – nekonzistentní label mezi iterationmi.
- Po výběru účtu z modalu se skrývá pole „Kód banky“ a checkbox „Uložit tento účet“ (na obr. 2 nejsou) – není dokumentováno, zda je to pravidlo.
- Není popsáno, kde se existující účty spravují (odkud se plní seznam) ani zda jsou vázané na firmu/odběratele.
- Chybí chování při prázdném seznamu účtů a validace vstupu.


## ActiJobs Admin — Výpis účtu – Transakce

- **ID:** `admin/ucetnictvi/vypis-uctu-transakce` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-transakce
- Text: „Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí.“ – ve skutečnosti jsou jen dvě hlavní záložky (Příchozí, Odchozí), Ignorované je podzáložka Příchozích a místo filtru je ikona **lupy** (hledání). Filtr není na screenshotu vidět.
- Všechny čtyři screenshoty mají **shodná mock data** (Dobra firma, 9 999 Kč, 4 karty) bez ohledu na režim; nelze z nich poznat skutečné vizuální rozdíly mezi nespárovanou/spárovanou/ignorovanou kartou (např. jestli je u spárovaných zobrazena objednávka – detail je až na stránce Okna transakcí).
- Text u Odchozích říká „vratky, dobropisy“ – screenshot ukazuje stejné karty jako příchozí (jen bez názvu účtu). Typ pohybu v detailu je mock „Okamžitá příchozí platba“.
- Nahoře je přepínač státu Slovensko, ale sidebar obsahuje jen „Uživatelé“ (starší/kompaktnější verze menu než u objednávek).
- Není popsáno chování tlačítka lupy (rozbalení pole? filtr?).


## ActiJobs Admin — Výpis účtu – Okna transakcí

- **ID:** `admin/ucetnictvi/vypis-uctu-okna-transakci` · **URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-okna-transakci
- Text u detailu uvádí méně polí, než je na screenshotu (chybí ID operace, ID pokynu, Reference plátce, Upřesnění, Zpráva pro příjem).
- Text: „Přiřazení platby … potvrzení a tlačítka Zpět a Přiřadit“ – checkbox s nevratností je na screenshotu nezaškrtnutý, ale tlačítko Přiřadit je vizuálně aktivní; není jasné, zda je checkbox opravdu blokující validace.
- Text: „Výsledek: … a informace, že objednávka byla označena jako zaplacena a služby spuštěny“ – odpovídá.
- Všech 13 screenshotů používá stejná mock data (55 695 Kč, CZ2030120234897, Dobra firma, Creditas) bez ohledu na režim; u odchozí transakce je „Typ pohybu“ stále „Okamžitá příchozí platba“ – zjevně mock.
- Text „Ignorování transakce … upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“ – screenshot říká „které vracíte nebo se jedná o převod prostředků ActiUnit“ (jiná formulace).
- Některé screenshoty jsou z 2026-11 a ignorované z 2026-12 (v2) – drobná změna designu (tlačítko Obnovit).
- Chybí informace o tom, zda lze spárování zrušit, a co se stane s objednávkou po obnovení transakce.


## ActiJobs Admin — Promokódy – Výpis

- **ID:** `admin/promokody/promokody-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-vypis
- **Počty vs. karty:** záložky „Aktivní (4)“ a „Ukončené (4)“, ale zobrazeno je 6 karet; na obou screenshotech stejné.
- **Typová nekonzistence:** karta `SKPROMO3000` 20 % „Jakýkoliv nákup“ má štítek **ActiBony** (karta 1), zatímco stejná karta č. 4 má štítek **Sleva**. Karta 5 `CZROBEX4000` 20 % má štítek Sleva. Pravděpodobně mock chyba.
- Text: „Typ — štítek Sleva nebo ActiBony; u specifických firem označení firmy, u vlastních kódů Na míru s cenou (např. PREMIUM 500 000 AB / 350 000 Kč).“ – screenshot karty Na míru má hodnoty „PREMIUM, 500 000 AB“ a „350 000 Kč“ (čárka místo lomítka) + štítek Robex s.r.o + Na míru.
- Starší design (2026-11, rok 2018 v datech, sidebar bez Tikety/Účetnictví/Nastavení, „Promo kody“ bez diakritiky) vs. novější stránky Tvorba/Detail (2026-11 také, ale s jiným formulářem).
- Není popsáno, co dělá select země (jaké možnosti), ani zda existuje stránkování (na screenshotu není).
- Klikatelnost karty není na screenshotu vizuálně zvýrazněná (text říká „Otevírá se kliknutím na kód ve výpisu“).


## ActiJobs Admin — Promokódy – Detail kódu

- **ID:** `admin/promokody/promokody-detail-kodu` · **URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-detail-kodu
- Text uvádí typy promokódu „(Sleva %, ActiBony, Na míru)“ – screenshot detailu ukazuje jen variantu Sleva %; detaily pro ActiBony a Na míru nejsou na této stránce vyfocené (částečně je ukazují Potvrzovací okna).
- Text u Možností u aktivního kódu: „Ukončit promokód“, screenshot potvrzuje.
- V textu je slepenec „ZadáníPromokódy jsou immutable…“ – jde jen o chybu formátování, pravidlo je jasné.
- Není popsán výsledek akce „Kopírovat promokód“ (toast?) ani přesný obsah seznamu „Využití promokódu“ (je na stránce Přidání firmy).
- Není popsáno, zda ukončení kódu ovlivní již přidělené firmy nebo probíhající nákupy.


## ActiJobs Admin — Promokódy – Tvorba kódu

- **ID:** `admin/promokody/promokody-tvorba-kodu` · **URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-tvorba-kodu
- Text zmiňuje varianty ActiBony podmíněné nákupem a balíčkem AB a „Vybraná firma“ – na stránce nejsou screenshoty (details na Potvrzovacích oknech částečně ukazují podmínky).
- Není popsáno, co se stane při odškrtnutí „Automaticky generovat název kodu“ (ruční název) – screenshoty mají vždy zaškrtnuto.
- Není popsána validace vstupů (rozsahy %, počet dní, cena, datum > dnes, minimální/maximální hodnoty).
- UI používá „kodu“ bez diakritiky v „Automaticky generovat název kodu“ / „Tvorba promo kodu“, ale jinde „kód“ – kosmetika.
- Chybí výchozí hodnoty pro „Typ“ a „Země“ – z obrazovek nelze jednoznačně určit default.


## ActiJobs Admin — Promokódy – Řady kódů

- **ID:** `admin/promokody/promokody-rady-kodu` · **URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-rady-kodu
- **Rozpor se screenshoty potvrzovacích oken** (stránka Promokódy – Potvrzovací okna): screenshoty ukazují kódy `912-09-24-PS-AB-30000`, `912-09-24-PS-20%` a `912-09-24-PS-NM-Googleczechrepublik` – tedy před `AB`/`NM` je navíc `-PS-`. To neodpovídá formátu bez `PS` pro AB/NM (`...-AB-30000`, `...-NM-Google`). Možná je `PS` ve skutečnosti pole „promo sleva/slevový“ řady nebo jde o nekonzistenci mock dat.
- **Rozpor s výpisem** (Promokódy – Výpis): karty ukazují kódy `SKPROMO3000`, `CZROBEX4000`, `SKPROMO5000` – zcela mimo dokumentovaný formát (pravděpodobně starší demo data).
- Pojem „iso státu — číselné označení země (např. 912)“ je nejasný: 912 není ISO ani standardní numerický kód ČR/SK; není vysvětleno, odkud se číslo bere.
- Chybí ošetření diakritiky/mezer v názvu firmy (screenshot `Googleczechrepublik` bez mezer a s malými písmeny vs. příklad `Google`).
- Není popsáno, co se stane při kolizi kódu (stejný stát/měsíc/rok/typ/hodnota) a zda je řada unikátní.


## ActiJobs Admin — Promokódy – Potvrzovací okna

- **ID:** `admin/promokody/promokody-potvrzovaci-okna` · **URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-potvrzovaci-okna
- **Titulek modalu je „Detail kódu“** i pro potvrzení vytvoření a výsledek – mate s detailem existujícího kódu (stránka Promokódy – Detail kódu má stejný titulek).
- **Kódy vs. Řady kódů:** screenshoty mají `912-09-24-PS-AB-30000` a `912-09-24-PS-NM-...` (s `-PS-`), dokumentovaný formát je `...-AB-30000` a `...-NM-Google` bez `PS`; u Slevy `912-09-24-PS-20%` sedí.
- **Stejný kód pro různé podmínky:** všechny tři ActiBony varianty mají identický kód `912-09-24-PS-AB-30000` a obě slevové varianty `912-09-24-PS-20%` – mock nerespektuje podmínku v kódu.
- Text u Nabídky na míru: „firma (Google Czech Republic)“ a „cena bez DPH 350 000 Kč“; screenshot: „Google Czech Republic a.s.“, IČO 569852143, název kódu `Googleczechrepublik` (bez mezer).
- Text: „ActiBony nepodmíněně: podmínka Ne a červená poznámka…“ – screenshot poznámku zobrazuje spíš magenta/růžově; popis podmínky „Ne“ vs. formulář „Nepodmíněně“ vs. výpis „Nepodmíněný“ – tři různé labely téhož.
- Chybí potvrzení pro kombinaci Nabídka na míru s Typem zaměstnavatele Vybraná firma? (zde je Firma vyplněná automaticky u Na míru) a pro ruční název kódu.


## ActiJobs Admin — Promokódy – Přidání firmy

- **ID:** `admin/promokody/promokody-pridani-firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-pridani-firmy
- **IČO firmy Amora**: v seznamu i v Nastavení `45273634`, v potvrzovacím modalu `27604977` (mock nekonzistence; v seznamu mají všechny firmy stejné IČO/DIČ).
- **Tlačítko Pokračovat**: text tvrdí „Stav: IČO je vyplněné a tlačítko Pokračovat je aktivní“ (pro obr. 2), ale na obr. 1 je Pokračovat vykreslené stejně teal jako na obr. 2 – nelze vizuálně ověřit disabled stav.
- **Hledání**: label je „Firma podle IČO“, ale obr. 3 ukazuje hledání podle začátku názvu („A“). Není popsán průběh po stisku Pokračovat s vyplněným IČO (zda rovnou najde firmu nebo přejde na seznam).
- **Odkud se modal otevírá**: text to neříká přímo, jen „Přidání konkrétní firmy k promokódu… (v tvorbě kódu volba Vybraná firma)“; obr. 5 ukazuje kartu Nastavení.
- Chybí popis validace neplatného/neexistujícího IČO a chování při více výsledcích.
- Na obr. 5 je pole „Platnost do *“ zešedlé, ačkoli je povinné – nejasné, zda se aktivuje až po jiné volbě.


## ActiJobs Admin — Zprávy k odeslání

- **ID:** `admin/zpravy/zpravy-k-odeslani` · **URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/zpravy-k-odeslani
- Text: „tlačítko Odeslat je neaktivní“ (nezaškrtnuté potvrzení) vs. screenshot #4: Odeslat je teal stejně jako v #5 (disabled stav není vizuálně odlišený).
- Počty: záložka „K odeslání (4)“, nad seznamem „125 698 zpráv“, na stránce 3 řádky, stránkování 1/3 – mock nekonzistence.
- Potvrzení zobrazuje jen stát „Česká Republika“ a počty pro firmy/uchazeče; text neříká, jak se chovají další státy ani co znamená 10 235 / 63 254 vs. 125 698.
- Text výslovně uvádí otevřený bod: **mazání/odvolání zprávy k odeslání před odesláním není dořešeno**; ve výpisu/ detailu není žádné tlačítko Smazat.
- Ikona kopírování v hlavičce detailu není v textu vysvětlená (pravděpodobně kopie zprávy).
- Není popsáno, zda výběr příjemců „Firma“/„Uchazeč“ ovlivní počty v potvrzení (screenshot potvrzuje oba najednou).


## ActiJobs Admin — Odeslané zprávy

- **ID:** `admin/zpravy/odeslane-zpravy` · **URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/odeslane-zpravy
- **Počty**: záložka „Odeslané (4)“, „125 698 zpráv“, 6 řádků, stránkování 1/3 – mock nekonzistence.
- **Ikony @ a ✉ v detailu**: nejsou v textu vysvětlené (pravděpodobně počet oslovených účtů vs. odeslaných e-mailů; hodnoty 300 / 1000 jsou shodné pro Firmy i Uchazeče).
- **Datum v seznamu odeslaných** je bez popisku, kdežto u K odeslání je „Poslední úprava“ – drobný rozdíl.
- **Filtr**: checkboxy jsou „Firmám“/„Uchazečům“, ale štítky v seznamu jsou „Uchazečům“/„Firmám“; není popsáno chování při zadání jen jednoho data nebo neplatného rozmezí.
- Není popsáno, zda detail odeslané zprávy umožňuje něco dalšího (kopírovat, přeposlat) – na screenshotu jen ikona kopírování v hlavičce.


## ActiJobs Admin — Nová zpráva

- **ID:** `admin/zpravy/nova-zprava` · **URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/nova-zprava
- **Blok „Kód“ vs. „Promo kód“**: tato stránka (text i screenshoty #5/#6) uvádí blok **Kód**; stránka Editor zpráv uvádí a zobrazuje **Promo kód**. Pravděpodobně starší/novější verze editoru.
- **Tlačítko Uložit vs. Hotovo**: zde „Uložit“, na stránce Editor zpráv „Hotovo“.
- **Proměnné**: tato stránka je nezmiňuje; Editor zpráv ukazuje vkládání proměnných `@DatumOd`, `@DatumDo`.
- Není popsána validace prázdného názvu při kliku na Vytvořit, chování × (neuložené změny) ani maximální počet bloků.
- Screenshot #7 „Náhled“ má stále dole tlačítko „Uložit“ (ne Hotovo).


## ActiJobs Admin — Editor zpráv

- **ID:** `admin/zpravy/editor-zprav` · **URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/editor-zprav
- **Lišta přidání bloku vs. existující bloky**: dole je tlačítko **Kód**, ale blok v editoru se jmenuje **Promo kód**; text stránky uvádí bloky „Text, Rich text, Seznam, Promo kód a Tlačítko“. Není vysvětleno, co blok Promo kód dělá (jaké pole obsahuje – na screenshotu prázdný).
- **Hotovo vs. Uložit**: zde Hotovo, na stránce Nová zpráva Uložit.
- **Kód vs. Promo kód**: Nová zpráva má blok Kód, Editor zpráv Promo kód.
- Screenshot #1 má URL řádek? Ne (jen vzhled editoru); v sekci Smluvní dokumenty je vidět, že editor běží na `http://www.actijobs.cz`.
- Text nepopisuje validace (povinný předmět, prázdné bloky) ani co se stane s neuloženými změnami při kliku ×.


## ActiJobs Admin — Smluvní dokumenty – Výpis a detail

- **ID:** `admin/nastaveni-O0t/smluvni-dokumenty-vypis-a-detail` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-vypis-a-detail
- **#15 výsledek**: „Česká Republika NL-BE“ – kód země neodpovídá zemi (mock chyba).
- **Checkbox „Zobrazit dokument i v odpovědi uchazeče“**: je jen v prázdném formuláři #13, chybí ve vyplněném #14, přesto ho text zmiňuje právě u vyplněného; výchozí stav Typ klienta je v #13 (Firmy off, Uchazeči on) vs. #14 (Firmy on, Uchazeči off).
- **#8 text**: „Tato země bylo úspěšně přidána“ (screenshot) vs. „Tato země byla úspěšně přidána“ (text).
- **Detail neaktivní**: text „dokument má jen země, bez dalších překladů a verzí“ vs. screenshot se sekcemi Další překlady a Verze dokumentu (prázdné s ＋).
- **Dva identické neaktivní dokumenty** „Obchodní podmínky pro zaměstnavatele / Švýcarsko“ v #1 (jeden bez chipů, druhý s DE-CH, FR-CH).
- **Tykání vs. vykání** v modalech („smažeš“, „Potvrzuji“ vs. „přejete“).
- Chybí popis, co přesně dělá „Aktivní/Neaktivní“ přechod (jak se dokument stane aktivním), a co dělá tlačítko „…“ u verze (viz stránka Verze).
- Ikona diamantu u CS-CZ/DE-CH v chipu země není v tomto textu vysvětlená (vysvětluje ji Nápověda na stránce Verze: originální jazyková verze).


## ActiJobs Admin — Smluvní dokumenty – Verze

- **ID:** `admin/nastaveni-O0t/smluvni-dokumenty-verze` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-verze
- **#6 titulek „Smazat verzi“** u výsledku vystavení („Tato verze byla úspěšně vystavena“) – zjevně starý modal.
- **„Navyplněný jazyk“** v textu („stav překladu po doplnění“) je nejasný pojem; screenshot #23 „Překlad – navyplněný“ ukazuje prázdný náhled s „＋ Vytvořit dokument“. Pravděpodobně překlep (možná „nevyplněný“ / „napůl vyplněný“).
- **Terminologie překladů**: text „Navázaný jazyk“, Nápověda „Provázaný jazyk z jiné země“, editor „automaticky převzatá z jazykové verze“.
- **Tykání v modalech** („Opravdu si přejěš…“, „Vystavit můžeš…“, „Ukládáš úpravy…“) – na screenshotu je u „přejěš“ vidět překlep („přejěš“ místo „přeješ“).
- **Tlačítko „…“ vs. lupa** v seznamu verzí: starší varianta má u řádku jen Vystavena lupu, novější „…“.
- Text „Verze čekající na platnost: Výsledek: Tato verze byla úspěšně smazána…“ je v sylabu vět uvozen matoucně (výsledek je před popsáním oken).
- Chybí popis, kdo a jak zakládá novou verzi (zda ＋ ihned vytvoří Verze N+1), a jak se počítá datum „od–do“ (validita verze).


## ActiJobs Admin — Typy dokumentu

- **ID:** `admin/nastaveni-O0t/typy-dokumentu` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/typy-dokumentu
- **Kód jazyka**: formulář používá label **CZ-CS**, výpis i ostatní stránky **CS-CZ** (pravděpodobně překlep v UI).
- **Jazyky**: výpis má chipy CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT, ale formulář edituje jen CZ-CS, SK-SK, EN-GB, DE-DE (EN-GB v chipové liště není, NL-BE/FR-BE/DE-AT ve formuláři nejsou) – vysvětleno jen částečně helperem o navázaných lokalizacích (DE-BE, DE-CH).
- **Popis prázdného stavu v textu** omylem opakuje text přehledu místo „žádný typ dokumentu“.
- **#15 gramatika**: „Toto typ dokumentu byl úspěšně smazán“.
- **#10 „Opravdu si přejěš…“** (tykání, překlep).
- Text u úpravy typu nepopisuje, co přesně znamená „…“ menu (na screenshotech Možnosti Editovat/Smazat) a zda lze měnit i přiřazení k dokumentům.


## ActiJobs Admin — Lokalizace

- **ID:** `admin/nastaveni-O0t/lokalizace` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/lokalizace
- **Label tlačítka přidání**: na výpisu „＋ Přidat jazyk“ (#1), v prázdném stavu „＋ Přidat lokalizaci“ (#2).
- **Tlačítko „Vystavit“ v kroku Výběr typu** (#21, #23, #26) místo očekávaného „Pokračovat“ / „Přidat“ – pravděpodobně copy-paste chyba z verzí; v #22 (Originál) je správně „Pokračovat“.
- **Text výsledku přidání**: #25 „Tento jazyk byl úspěšně přidán“ vs. #28 „Tato lokalizace byla úspěšně přidána“ (dva různé běhy / starší screenshot).
- **Kód jazyka FR**: v #1 „FR - FR“ s mezerami, jinde „CS-CZ“/“DE-DE“ bez mezer; v kroku přidání jsou kódy také s mezerami („CS - CZ“, „DE - AT“).
- **Počet kroků**: text popisuje průběh „výběr jazyka, navázání na originál a potvrzení vytvoření lokalizace“; screenshoty ukazují 9 očíslovaných kroků (dva různé průběhy – Originál a Navázaná přes různé validace).
- **Důvod blokace odpublikování**: screenshot uvádí stát „Švýcarsko“, ale lokalizace je Deutsch DE-DE – může jít o mock data; není vysvětleno, jak se lokalizace přiřazuje ke státům (stránka Smluvní dokumenty – detail, sekce Země).
- Text „Navyplněný“ se této stránky netýká; terminologie „Navázaná“ vs. „Provázaný jazyk“ na stránce Verze.
- Chybí popis vyhledávání v seznamu lokalizací a co přesně znamená „Převést na originál“ pro existující originály (kolik originálů může být).


## ActiJobs Admin — Státy – Výpis

- **ID:** `admin/nastaveni-O0t/staty-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vypis
- Na stránce chybí contact sheet; k dispozici je jen 1 screenshot, který je plně čitelný.
- Není vyfocené, co se stane po kliknutí na **„＋ Přidat stát“** (dialog/pole) – ani text to nepopisuje.
- Text ukazuje na stránky Státy – Bankovní údaje a Fakturační údaje, ale ne na samostatnou stránku „Státy – Formáty faktur / Sazby DPH / Platební metody / Měna“ (ty existují v knize Nastavení).
- Chybí informace o pořadí/řazení států, počtu a tom, zda lze stát smazat (na výpisu žádná akce není).


## ActiJobs Admin — Státy – Detail státu

- **ID:** `admin/nastaveni-O0t/staty-detail-statu` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-detail-statu
- **Výchozí jazyk pro ČR = Deutsch DE - CHF** ve screenshotu (mock hodnota; nesedí k České Republice).
- Text v seznamu sekcí uvádí u Fakturačních údajů „přepínač Fakturace v režimu OSS (Slovenská DPH)“ – na screenshotu je u ČR zapnutý, na stránce Fakturační údaje je v jedné variantě vypnutý.
- Text nepopisuje, zda sekce „API služby“ obsahuje i tlačítko tužky (na screenshotu není vidět) a jak se ukládají toggly (ihned vs. tlačítko Uložit – na screenshotu žádné Uložit není).
- Chybí popis, co dělá ikona × u platebních metod (okamžité odebrání bez potvrzení?) a jak se metody přidávají (viz stránka Státy – Platební metody).
- V mocku je u „Fakturační údaje ActiUnit“ tlačítko tužka i přes toggle OSS zvlášť.


## ActiJobs Admin — Státy – Bankovní údaje

- **ID:** `admin/nastaveni-O0t/staty-bankovni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-bankovni-udaje
- **#11 porovnání účtů**: původní i nový účet mají shodné hodnoty (FIO, Jobs.cz, 2900480379/2010, stejný IBAN/SWIFT) – mock; není vidět, jak vypadá skutečně odlišný nový účet.
- **#14 výsledek**: po aktualizaci tokenu se zobrazí „Bankovní účet byl změněn“ (ne „Token byl aktualizován“) – text to zmiňuje („stejné potvrzení po aktualizaci tokenu“).
- **#4 ikona**: u chyby „účet je již používán“ je růžový kruh s ✓ (podobně jako u chyb), ne ✗ jako u neplatného tokenu.
- Není popsáno, jaké banky lze v selectu Banka vybrat (na screenshotu jen FIO) ani jak se token získává.
- Není popsáno, jak se z tokenu pozná název účtu / IBAN / SWIFT (mock hodnoty).
- Není popsáno, zda lze bankovní údaje odebrat nebo změnit banku na jinou.


## ActiJobs Admin — Státy – Fakturační údaje

- **ID:** `admin/nastaveni-O0t/staty-fakturacni-udaje` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-fakturacni-udaje
- **#9 vs. #7/#8**: v potvrzení je město `Praha 6 - Dejvice` a DIČ `CZ27604797`, ale formulář ukazuje `Praha 5 - Smíchov` / `Praha 5 - Radlice` a DIČ `CZ Neuvedeno` / `CZ 27604745` – screenshoty jsou z různých běhů/mock dat.
- **#2 bez tlačítek**: modal „Přidat fakturační údaje“ nemá viditelné potvrzovací tlačítko (na rozdíl od jiných modalů); není jasné, zda akci spouští jen ikona obnovení.
- **#7/#8 popis „Přepínač Fakturace v režimu OSS (Slovenská DPH) je vypnutý/zapnutý“** sedí; na stránce Státy – Detail státu je ale OSS u ČR zobrazené jako zapnuté.
- Text: „s volbami Ponechat a Vypnout“ sedí; u OSS vypnutí není vysvětleno, co se stane s existujícími více DIČ/městy.
- Text u úpravy neříká, jak se přidává další DIČ/město (na screenshotu jen × pro odebrání).
- Nadpisy „Stát“ jsou ve formuláři dva (select nahoře + readonly pole dole) – není vysvětlen rozdíl.


## ActiJobs Admin — Státy – Formáty faktur

- **ID:** `admin/nastaveni-O0t/staty-formaty-faktur` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-formaty-faktur
- Text: „zaškrtávací pole PDF a ISDOC“ vs. screenshot: **„.PDF“** (s tečkou) a **„ISDOC“**.
- Chybí screenshot detailu státu se štítky a informace, zda musí být vybrán alespoň jeden formát, jaké jsou výchozí hodnoty a zda změna vyžaduje potvrzení.
- Není popsáno, zda klik na ✕ ukládá, nebo ruší změny.
- Není uvedeno, kdo přesně může dialog otevřít (jaká admin role).


## ActiJobs Admin — Státy – Měna

- **ID:** `admin/nastaveni-O0t/staty-mena` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-mena
- Text nadpis „Výběr měny“ vs. titulek modalu na screenshotu **„Měny“**.
- Není popsáno, co se stane po kliknutí na jiný řádek (zda se dialog rovnou zavře, nebo jen přesune fajfka) ani zda existuje potvrzení.
- Chybí screenshot detailu státu s vybranou měnou a stav bez zvolené měny.
- Text neuvádí, zda lze měnu vybrat i pro stát, který nemá žádnou lokalizaci apod.


## ActiJobs Admin — Státy – Sazby DPH

- **ID:** `admin/nastaveni-O0t/staty-sazby-dph` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-sazby-dph
- Chybí vyplněný stav, uložený výsledek, validace a chybové hlášky.
- Není popsáno, co je „Digitální produkt“ věcně (jaká služba) a zda se sazba používá i jinde.
- Není uvedeno, z koho detailu státu se dialog otevírá (jaké tlačítko/odkaz) a zda se hodnota zobrazuje v detailu státu.
- Není jasné, kdo smí sazbu měnit (role admina).


## ActiJobs Admin — Státy – Platební metody

- **ID:** `admin/nastaveni-O0t/staty-platebni-metody` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-platebni-metody
- Text: „přepínače u jednotlivých metod“ vs. screenshot: **checkboxy s fajfkou** (ne přepínače/toggle).
- Interpunkce: text „Online bankovní převod – …“ (en dash) vs. screenshot „Online bankovní převod - …“ (hyphen).
- Chybí stav po uložení, validace (min. 1 metoda), výchozí hodnoty pro nový stát.
- Není ukázáno, jak se metody zobrazují v detailu státu ani jestli jsou specifické pro stát (název stránky „Státy – Platební metody“ naznačuje vazbu na stát).


## ActiJobs Admin — Státy – API služby

- **ID:** `admin/nastaveni-O0t/staty-api-sluzby` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-api-sluzby
- Text: „s volbami Ponechat a Vypnout“ – screenshot potvrzuje.
- Chybí screenshot **detailu státu** s přepínači všech 4 služeb (jak jsou uspořádané, jak vypadá zapnutý/vypnutý stav).
- Zcela chybí průběh **zapnutí** API služby (potvrzení? hláška „Tato API služba byla úspěšně zapnuta“?).
- Není popsáno, zda je vypnutí okamžité nebo s dopadem na běžící uživatele, ani oprávnění.
- Otazník s mezerou „tuto službu ?“ je v UI screenshotů konzistentní (stejné i u jiných modals na této knize).


## ActiJobs Admin — Státy – Výchozí jazyk

- **ID:** `admin/nastaveni-O0t/staty-vychozi-jazyk` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vychozi-jazyk
- Není popsáno, **jak** se v dialogu přepíná mezi globálním seznamem (obr. 1) a seznamem lokalizací pro Švýcarsko (obr. 2) – oba mají titulek „Jazyky“, obr. 1 má „Zpět“, obr. 2 „Zavřít“; chybí vysvětlení (jiný vstup? odkaz? přepínač?).
- Text u výsledku píše „Výsledek: stejné potvrzení pro English (EN - GB)“ – myšleno výsledkový modál (obr. 6).
- Text popisuje tlačítka potvrzení jako „Přidat“ i u existující státní lokalizace Deutsch (DE - CHF), což je mírně neintuitivní, ale screenshot to potvrzuje.
- Dvojitá mezera „ke  státu“ na obr. 3 (drobnost).
- Chybí chování pro „Zpět“ u globálního seznamu (odkud se tam uživatel dostal) a validace, zda je výchozí jazyk povinný.


## ActiJobs Admin — Banky – Výpis

- **ID:** `admin/nastaveni-O0t/banky-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-vypis
- Text: „menu Možnosti … Otevírá se kliknutím na řádek banky“ – screenshot seznamu má u řádků chevron „>“, samotné menu nad konkrétní bankou není vyfoceno (nelze potvrdit, zda se otevírá klikem kamkoli na řádek).
- Select státu: nejsou vyfocené ostatní státy ani chování při jejich změně.
- Otevřený dotaz ze zadání: **databáze bank – možná tahat z nějakého API?** (zdroj číselníku není rozhodnutý).
- Chybí informace o oprávněních, stránkování, řazení či duplicitách bank.
- „Logo napis“ je zjevně placeholder v hlavičce.


## ActiJobs Admin — Banky – Přidání banky

- **ID:** `admin/nastaveni-O0t/banky-pridani-banky` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-pridani-banky
- Label na obrázcích **„Kod banky“** (bez diakritiky) vs. text **„Kód banky“**.
- Název banky: formulář **„Air bank“**, potvrzení **„Air Bank“** – text v odstavci říká „Air bank, 3030, AIRACZPP“ a potvrzení „Air Bank / 3030 / AIRACZPP“, takže text obě varianty věrně přebírá; nejde vysvětleno, zda systém mění velikost písmen.
- Tlačítko výsledku **„Ok“** vs. **„OK“** na jiných stránkách (Výchozí jazyk, API služby, Měny).
- Chybí validace (prázdná pole, formát kódu/SWIFT, duplicita) a chování tlačítka **Zrušit** / **✕** (zda se rovnou zavře).
- Není vyfocený návrat do seznamu bank s novou bankou.


## ActiJobs Admin — Banky – Úprava banky

- **ID:** `admin/nastaveni-O0t/banky-uprava-banky` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-uprava-banky
- Název banky: formulář **„Nova Bank“** vs. potvrzení **„Nova bank“**; text v odstavci „Nova Bank“ a v potvrzení „Nova bank“ – přebírá obě varianty (mock nekonzistence).
- Label **„Kod banky“** na screenshotech vs. **„Kód banky“** v textu.
- V potvrzení má název banky **vínovou/růžovou barvu** (jinde v potvrzení přidání banky je tmavý) – není vysvětleno, zda jde o zvýraznění změny, nebo mock chybu.
- Formulace „Opravdu si přejete **přidat úpravu** údajů banky ?“ je gramaticky zvláštní (šablona po přidání).
- Tlačítko **„Ok“** vs. „OK“ jinde.
- Chybí validace, chybové stavy a screenshot návratu do seznamu po uložení.
- V seznamu souvisejících odkazů je dvakrát „Banky – Výpis“ (duplicita v původní stránce).


## ActiJobs Admin — Banky – Smazání banky

- **ID:** `admin/nastaveni-O0t/banky-smazani-banky` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-smazani-banky
- Výsledkový modál má titulek **„Úprava banky“**, přestože jde o smazání (pravděpodobně zkopírovaná šablona z úpravy banky).
- Hláška **„Úprava údajů banky byla smazána“** je textově nekonzistentní (správně „Banka byla smazána“); text stránky ji ale cituje stejně.
- Název banky je v potvrzení i výsledku **„Air bank“** (malé b), zatímco v seznamu bank je **„Air Bank“**.
- Tlačítko **„Ok“** vs. „OK“ jinde.
- Chybí chování při **Zpět**, chybové stavy (vazby banky) a screenshot seznamu po smazání.
- Text: „Výsledek: potvrzení smazání s hláškou…“ – nejde o potvrzení, ale o výsledkový modál (terminologie).


## ActiJobs Admin — Měny – Výpis

- **ID:** `admin/nastaveni-O0t/meny-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-vypis
- Screenshoty výpisu měn **nezachycují select státu**, i když text říká „číselník měn pro daný stát“ (na rozdíl od Bank – Výpis, kde select státu je). Není jasné, zda výpis měn je per stát, nebo globální.
- V rozcestníku má položka **Měny** popis **„Název, Kód, SWIFT“** – měny SWIFT nemají; pravděpodobně zkopírováno z Bank.
- Otevřený dotaz ze zadání: **databáze měn – možná tahat z API?**
- Chybí oprávnění, řazení, duplicity, chování při pokusu přidat již existující měnu.
- Screenshoty jsou oříznuté (bez top baru/sidebaru) – nelze ověřit, zda je sidebar stejný jako u Bank.


## ActiJobs Admin — Měny – Přidání měny

- **ID:** `admin/nastaveni-O0t/meny-pridani-meny` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-pridani-meny
- Text nadpis „Výběr měny“ vs. titulek modalu **„Měny“**.
- Text tvrdí „potvrzení se nezobrazuje“ a „výběrem řádku se měna přidá ihned“ – screenshot zachycuje jen otevřený seznam, samotný klik a výsledek nejsou vyfocené.
- Není vysvětleno, jak se modál chová u již přidané měny (skrytá/disabled/duplicita).
- Není uvedeno, zda je přidání měny vázané na zvolený stát (na modalu není select státu).


## ActiJobs Admin — Měny – Smazání měny

- **ID:** `admin/nastaveni-O0t/meny-smazani-meny` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-smazani-meny
- Není vysvětleno, **kdy** se zobrazí chybový modál místo potvrzovacího – na prvních dvou screenshotech je stejná měna (Česká koruna CZK) jednou ne-smazatelná (obr. 1) a podruhé v potvrzovacím dialogu (obr. 2). Jde o dva různé scénáře (státy ji používají / nepoužívají), ale není řečeno, zda se využití kontroluje před potvrzením, nebo až po něm.
- Tlačítka potvrzení jsou **Zrušit / Smazat** (měny) vs. **Zpět / Smazat** (banky) – nejednotné pojmenování.
- Chybí chování po **OK** u chyby (jen zavření) a screenshot výpisu po smazání.
- Není popsáno, zda blokaci smazání způsobují jen státy (v textu ano), nebo i měnové kurzy.


## ActiJobs Admin — Měnové kurzy – Výpis

- **ID:** `admin/nastaveni-O0t/menove-kurzy-vypis` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-vypis
- Screenshot neobsahuje levé menu ani topbar, nelze z něj potvrdit aktivní položku menu ani admin shell (na rozdíl od jiných admin stránek).
- Není vyobrazeno, jak se otevírá úprava kurzu (klik na řádek vs. tlačítko tužka) – text jen odkazuje na stránku „Měnové kurzy – Úprava kurzu“.
- Není popsáno, jak funguje přepínač měny v hlavičce (dropdown seznam měn) – je vidět jen chevron.
- Text uvádí zdroj „uměle dopočítané“, screenshot „Uměle dopočítáno“; jde jen o jiný tvar slova.
- Není vysvětleno, proč má HUF 0,065 (jiné měřítko) a jak se počítá „uměle dopočítaný“ kurz.


## ActiJobs Admin — Měnové kurzy – Úprava kurzu

- **ID:** `admin/nastaveni-O0t/menove-kurzy-uprava-kurzu` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-uprava-kurzu
- Text varování: „ručně upravený kurz bude při nejbližší aktualizaci přepsán přes API“ vs. screenshot: „Pokud editujete kurz bude při nejbližším updatu přepsán přes API“ (jiná formulace, navíc gramatická chyba „Pokud editujete“).
- Chybí screenshot vstupní editace kurzu před potvrzením (odkud se dialog otevírá – z výpisu klikem na řádek? tlačítkem?).
- Není popsána validace vstupní hodnoty ani chování při nečíselném zadání.
- Není jasné, zda pole `24,50` v potvrzovacím dialogu je editable (vypadá jako input), nebo jen read-only zobrazení hodnoty.
- Není vysvětleno, co přesně znamená „Zpět“ ve výsledkovém okně (na screenshotu výsledek `OK` nemá Zpět).


## ActiJobs Admin — Profese

- **ID:** `admin/nastaveni-O0t/profese` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese
- Žádné screenshoty – veškeré vizuální detaily modulu je nutné číst z navazujících stránek.
- Text zmiňuje „kartu Profese“ na rozcestníku Datové zdroje, ale vzhled karty ani rozcestníku zde není doložen.
- Všeobecné poznámky o překlepech (`třetí úroveń`, `Uprava názvu`) a skrytých textech ukazují, že mockupy nejsou finální; je potřeba je brát jako zdroj stavu, nikoli arbitrární design.
- Odkaz `Nastavení – Datové zdroje` je v seznamu Související uveden dvakrát (duplicita).


## ActiJobs Admin — Profese – Výpis a hierarchie

- **ID:** `admin/nastaveni-O0t/profese-vypis-a-hierarchie` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vypis-a-hierarchie
- **Copy-paste chyby v datech mockupu (obr. 2):** popisky příkladů u podkategorií `Ekonomicko-administrativní práce` (Osobní bankéř…), `Management v administrativě` (Řidič autobusu…) a `Organizačně-administrativní práce` (Hutník, Kovář…) jsou zřejmě převzaté z jiných kategorií 1. úrovně; text to nezmiňuje.
- Text zmiňuje název mockupu „Výpis - třetí úroveń“ s překlepem, na screenshotu ale žádný takový nadpis není (jen breadcrumb `Profese`).
- Text uvádí, že prázdný stav používá tykání `Přidej`, jinde je `Přidat` – na screenshotu potvrzeno (`Přidej…` vs `+ Přidat položku`).
- Není vysvětlena funkce ikony lupy u každého řádku (otevře detail? filtruje? hledá?).
- Není vyobrazeno UI pro `Řazení` (drag&drop, modal, režim?) ani pro přepínač země (seznam zemí).
- Není vyobrazen průběh vyhledávání (co se stane při nenalazení) ani chování `Skrýt nepublikované` na datech (všechny viditelné položky vypadají publikovaně).
- V mockupu je vybrána země `Slovensko`, ale všechny názvy jsou česky – datová nekonzistence mockupu.
- Odlišné zobrazení ikon: kategorie mají teal outline složku, profese tmavou outline osobu.


## ActiJobs Admin — Profese – Úprava názvu

- **ID:** `admin/nastaveni-O0t/profese-uprava-nazvu` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-uprava-nazvu
- Není jasné, zda je EN povinné: prázdné pole je růžově zvýrazněné jako povinné, ale v dialogu není žádná vysvětlující hláška ani chybový stav při pokusu o uložení.
- Chybí screenshot výsledku uložení (success modal / návrat do detailu) a chování při nevalidním vstupu.
- Dialog nemá samostatný nadpis s názvem upravované entity (jen typ: profese/kategorie) – není vidět, které profesi/kategorii přesně měním (uživatel to pozná jen podle předvyplněných hodnot).
- Název mockupu „Okno - Uprava názvu“ bez diakritiky (vada mockupu, ne produktu).
- Není popsáno omezení délky ani znakové sady polí.


## ActiJobs Admin — Profese – Detail profese a aliasy

- **ID:** `admin/nastaveni-O0t/profese-detail-profese-a-aliasy` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-profese-a-aliasy
- **Rozpor názvu:** hlavička detailu a první dvě obrazovky aliasů používají `Dělník ve výrobě`, formulář/souhrn/potvrzení používají `Dělník`.
- **Překlep v potvrzení:** `Tyto aliasy by k profesi "Dělník" úspěšně uloženy` (chybí „ly“ ve slově „byly“).
- Text zmiňuje skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech – na žádném obrázku nejsou; v exportu se nezobrazují.
- Není zdokumentováno, jak přesně se dialog aliasů otevírá (tlačítko `+` v sekci Aliasy na screenshotu vyplněného detailu není vidět – je vidět jen u prázdného stavu; u vyplněného jsou tam čipy, takže `+` pravděpodobně mizí nebo je jinde).
- Není vysvětlen rozdíl mezi `Specifické vazby` a `Skryté vazby` (business význam, kde se skryté vazby používají).
- Není vyobrazen dialog pro přidání vazeb (rodič/potomek) ani důsledek odebrání `×` (okamžité vs. s potvrzením).
- Není popsáno, zda lze aliasy zadat i pro SK (v ukázce chybí) a jak se řeší duplicity.
- Chybí chování při neuložení / chybové hlášky.


## ActiJobs Admin — Profese – Detail kategorie

- **ID:** `admin/nastaveni-O0t/profese-detail-kategorie` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-kategorie
- Dialog má název v jednotném čísle `Výběr popisku kategorie`, sekce detailu `Popisek kategorie` (text to sám uvádí jako poznámku).
- V dialogu se míchají kategorie (složka) a profese (osoba) – text potvrzuje, účel mixu není vysvětlen (pravděpodobně výběr „popisků“ = reprezentativních položek kategorie).
- Dialog je otevřený pro kategorii `Doprava`, ale detail na screenshotu je `Bankovnictví` – mock data nesouvisí.
- Není vysvětleno, co dělá toggle `Hlavní kategorie` (zda odznačení z kategorie udělá podkategorii, nebo jen příznak) a zda řádek `Hlavní kategorie` je vždy přítomný.
- Text říká, že kategorie se přidávají jako hlavní kategorie, ale karta `Potomci` má tlačítko `+` se složkou (přidání podkategorie) – není popsán postup, jak se podkategorie vytvoří/zařadí.
- Není vyobrazen výsledek po `Hotovo` v dialogu popisků (jak vypadá naplněná sekce – odpovídá stavu A).
- Chybí validace (max počet popisků, povinnost) a chování při odznačení/odebrání.


## ActiJobs Admin — Profese – Přidání profese nebo kategorie

- **ID:** `admin/nastaveni-O0t/profese-pridani-profese-nebo-kategorie` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-pridani-profese-nebo-kategorie
- Názvy dialogů: tlačítko `Přidat položku` (jednotné číslo), dialog `Přidat položky` (množné), formuláře `Přidat profesi`/`Přidat kategorii`. Text na tuto nekonzistenci sám upozorňuje.
- V potvrzení je mezera před otazníkem (`... ?`), stejně jako v potvrzení výsledku.
- Výsledek u profese používá singulár `Tato profese byla úspěšně přidána…` i když lze přidat více profesí najednou – jak text vypadá pro více položek, není jasné (u kategorií je plurál `Tyto kategorie byly…`).
- Není vyobrazen validační stav prázdného pole ani duplicit; není jasné, zda prázdná odrážka na konci je jen vizuální chování textarea a při uložení se ignoruje (v ukázce zůstává).
- Není popsáno, jak se zadává název v jiných jazycích při vytvoření (pravděpodobně jen CS, ostatní `Nevyplněno` v detailu).
- Skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech, v exportu nejsou.


## ActiJobs Admin — Profese – Publikace, odpublikace a zámek

- **ID:** `admin/nastaveni-O0t/profese-publikace-odpublikace-a-zamek` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-publikace-odpublikace-a-zamek
- **Překlepy potvrzené screenshoty:** `Zároven byly zahrnuty všichni potomci` (má být „Zároveň“); u odpublikace je tlačítko `Publikovat` místo `Odpublikovat`; výsledek odemknutí profese má titulek `Zamknout profese`; výsledek odemknutí kategorie má titulek `Odemknout profese` (místo kategorie).
- Text popisuje varování/akci `Odpublikovat` v potvrzení, ale screenshot má `Publikovat` – text sám překlep přiznává v Poznámkách.
- Chybí chování při odškrtnutí checkboxu `Zahrnout v této operaci všechny potomky` – výsledkový text `Zároven byly zahrnuty všichni potomci` je zobrazen jen se zaškrtnutým polem; text říká, že se vždy zobrazí informace o zahrnutí potomků. Není vyobrazen výsledek bez potomků.
- Počet potomků `(176)` je ve všech mock uplech stejný bez ohledu na entitu (Dělník vs Bankovnictví) – mock data.
- `Defaultní stav`: v obr. 17 je oko šedé a zámek šedý odemčený; není popsáno, zda je default stav vždy „Nepublikováno – Odemčeno“ s disabled akcemi, nebo samostatný pátý stav (legenda ho uvádí jako samostatný řádek).
- V zamčeném stavu zůstává tužka (úprava) aktivní teal – není jasné, zda zámek blokuje jen publikaci, nebo má blokovat i editaci.
- Není vysvětleno, kdo/co zámek chrání (jiný admin? API? import?).
- Není popsáno, zda publikace vyžaduje vyplněné všechny povinné překlady (default stav to naznačuje, ale pravidlo není explicitní).


## ActiJobs Admin — Profese – Výběry kategorií a profesí

- **ID:** `admin/nastaveni-O0t/profese-vybery-kategorii-a-profesi` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vybery-kategorii-a-profesi
- Text používá názvy `Výběr kategorie` / `Výběr profese`, ale titulky dialogů na screenshotech jsou jen `Kategorie` a `Profese`.
- Počet vybraných položek: text říká „Počet vybraných kategorií se zobrazuje v odznaku u názvu dialogu“. U vybrané kategorie je odznak `1`; u vybrané profese (obr. 7) žádný odznak není – buď se odznak týká jen kategorií (jak text říká), nebo jde o nekonzistenci.
- Význam počtů v závorkách: text říká „počet položek v dané kategorii“, ale všechny kategorie i mezilehlé profese mají `(75)` a až nejnižší profese mají `(7)/(0)/(9)` – může jít o počet inzerátů/zařazení, není vysvětleno.
- Placeholder `Např. Řidič, Programátor, Hutnictví ...` je v dialogu `Kategorie` (kategorie podle něj vypadají jako profese) – text to sám vytýká.
- V dialogu Kategorie chybí na 1. úrovni `Zpět`, na 2. úrovni je – text přiznává jako nekonzistenci.
- Text `Znalost cizých jazyků` (překlep) je v podkladech, v exportu dialogu se nezobrazuje.
- Není vyobrazeno, zda `Hotovo` v dialogu Kategorie ukládá rovnou do detailu (pravděpodobně) a zda více vybraných kategorií najednou (odznak >1) je možné.
- Růžový podtitulek `Depař` u `Dozorčí přepravy/depa` není vysvětlen (možná štítek/upozornění).
- Není popsáno, co lze vybrat v dialogu Profese na 1. úrovni (jen vnoření, nebo i checkbox u něčeho).


## ActiJobs Admin — Seznamy

- **ID:** `admin/nastaveni-O0t/seznamy` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/seznamy
- Zcela chybí zadání: nevíme, jaké seznamy, jaké obrazovky, žádná pravidla ani vazby.
- Není jasné, zda jde o skutečnou produktovou stránku, nebo jen pomocný rozcestník v dokumentaci.
- Chybí obrázek – nelze nic vizuálního modelovat.


## ActiJobs Admin — Firmy

- **ID:** `admin/nastaveni-O0t/firmy` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/firmy
- Žádný screenshot – vzhled rozcestníku Firmy není zdokumentován.
- Chybí stránka `Obory činností` v tomto batchi (odkaz existuje, obsah neznámý).
- Sekce `Typy zaměstnavatele` je neúplná (čeká na zadání).
- Není jasné, zda je `Firmy` skutečná obrazovka v aplikaci, nebo jen kapitola/rozcestník v dokumentaci.


## ActiJobs Admin — Právní formy

- **ID:** `admin/nastaveni-O0t/pravni-formy` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/pravni-formy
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


## ActiJobs Admin — Obory činností

- **ID:** `admin/nastaveni-O0t/obory-cinnosti` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/obory-cinnosti
- **Nejasný význam dialogu `Kategorie`:** text ho popisuje jako „Výběr kategorie“ otevíraný (pravděpodobně) z `+ Přidat položku`, ale obsahuje profese v placeholderu (`Řidič, Programátor, Hutnictví`) a seznam připomíná kategorie/profese, ne obory činností. Jak přesně výběr kategorie vytvoří nový obor činnosti (a co se stane po `Hotovo`) není na screenshotu doloženo – chybí výsledkový stav přidání.
- **Terminologie:** prázdný stav říká `kategorie firem`, jinde `obor činnosti`/`kategorie`; titulek výsledku úpravy `Uprava názvu profilu` (bez diakritiky, „profilu“).
- **Překlepy v UI:** `tutento`, `zaroveń`, chybějící čárka za „kategorii“, mezera před `?` (`…činnosti ?`), `Učetnictví` v levém menu.
- **Aktivní tlačítko `Smazat` bez zaškrtnutí:** dokumentace tvrdí, že tlačítko je aktivní i bez zaškrtnutí; screenshoty ukazují stejnou růžovou barvu v obou stavech, ale není doloženo, zda klik skutečně smaže, nebo jen zobrazí chybu.
- **Chybí:** chybový stav validace prázdného `Nový název`, ošetření duplicitního názvu, výsledek přidání položky, vyhledávání výsledky v dialogu Kategorie, stránkování dlouhého seznamu (jen scroll).
- **Menší rozpor v obsahu menu:** starší screenshoty jiných admin stránek neuvádějí `Zprávy`/`Služby`; zde (a v `Levé menu – finální podoba`) menu obsahuje Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, Nastavení.


## ActiJobs Admin — Nabídky

- **ID:** `admin/nastaveni-O0t/nabidky` · **URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/nabidky
- Zcela chybí zadání, obrazovky, pravidla, vazby na konkrétní pole nabídky v Business/Admin.
- Text je zplácaný bez mezer (`benefity.Stav: čeká na zadání.Souvisí: …`) – jen důkaz raného placeholderu.
- Není jasné, zda jde o jeden číselník „Nabídky“, nebo o sadu číselníků pro vlastnosti nabídek (podobně jako Profese/Seznamy).


## ActiJobs Admin — Členství

- **ID:** `admin/sluzby/clenstvi` · **URL:** https://bookstack.vpn.actijobs.com/books/sluzby/page/clenstvi
- Chybí veškeré obrazovky, pole, pravidla i vztah k ActiBonům a Ceníkům.
- Nejasné, zda „Členství – chybí podklad 02. - Detail - Členství“ v otevřených bodech patří k tomuto modulu Služby, nebo k detailu inzerenta.


## ActiJobs Admin — ActiBony

- **ID:** `admin/sluzby/actibony` · **URL:** https://bookstack.vpn.actijobs.com/books/sluzby/page/actibony
- Zcela chybí UI, formuláře, pravidla výpočtu a vztah k peněženkám/inzerentům.
- V dokumentaci je zmínka, že `Peněženka` byla přejmenována na `ActiBony` (viz otevřené body – zastaralé zadání 6.3), ale tato stránka to nerozvádí.


## ActiJobs Admin — Typy inzercí

- **ID:** `admin/sluzby/typy-inzerci` · **URL:** https://bookstack.vpn.actijobs.com/books/sluzby/page/typy-inzerci
- Zcela chybí UI, výčet typů, jejich vlastnosti, validace, vazby na ceníky a inzerci.
- Není jasný rozdíl mezi stránkou `Typy inzercí` a `Inzerce` („Inzerce – nastavení inzerce – pravidla, druhy a parametry inzerce“).


## ActiJobs Admin — Ceníky

- **ID:** `admin/sluzby/ceniky` · **URL:** https://bookstack.vpn.actijobs.com/books/sluzby/page/ceniky
- Zcela chybí UI, struktura ceníků, měny, DPH, platnost, vazby na typy inzercí/členství.
- Není jasné, zda jde o jeden globální ceník, nebo ceníky podle zemí/typů.


## ActiJobs Admin — Inzerce

- **ID:** `admin/sluzby/inzerce` · **URL:** https://bookstack.vpn.actijobs.com/books/sluzby/page/inzerce
- Zcela chybí UI, výčet parametrů, pravidel a druhů.
- Možný překryv s `Typy inzercí` a s kapitolou `Nastavení – Datové zdroje → Nabídky` (vlastnosti nabídek); vztah není vysvětlen.
- Záměna názvu `Inzerce` (Služby vs kniha Inzerce v adminu).


## ActiJobs Admin — Levé menu – finální podoba

- **ID:** `admin/navigace-adminu/leve-menu-finalni-podoba` · **URL:** https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/leve-menu-finalni-podoba
- V levém menu je `Učetnictví` bez diakritiky (správně „Účetnictví“).
- Položka je `Promo kódy`, modul se jinde jmenuje `Promokódy` – sjednotit.
- Názvy v rozcestnících vs kapitolách knihy Nastavení: `Kurzy` vs `Měnové kurzy`, `Smluvní dokumenty` vs `Dokumenty`, `Profese a kategorie` vs `Profese`, chybějící kapitola pro `Hostované služby (CRON)`.
- Chybí dle dokumentace: hover stav, klávesová navigace, responzivita, viditelnost podle rolí, ikony/badge (nejsou v podkladech).
- V některých starších screenech (např. admin/inzerce) menu obsahovalo jen 8 položek + `Uživatelé` dole; tato finální verze má 10 položek včetně `Zprávy` a `Služby` a bez `Uživatelé`.


## ActiJobs Admin — Rozcestník Nastavení

- **ID:** `admin/navigace-adminu/rozcestnik-nastaveni` · **URL:** https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-nastaveni
- **Banky a Měny mají stejný popis `Název, Kód, SWIFT`** – SWIFT patří bankám, ne měnám (text to označuje za chybu).
- **Hostované služby (CRON)** mají v popisu placeholder `Něco, Něco atp.` a v knize Nastavení pro ně zatím není kapitola (viz Otevřené body).
- **Kurzy vs Měnové kurzy** – sjednotit název s kapitolou v knize Nastavení.
- **Smluvní dokumenty** – karta odpovídá kapitole `Dokumenty` (obsahuje stránky Smluvní dokumenty, Smluvní dokumenty – Verze, Typy dokumentu); zvážit sjednocení názvu.
- Chybí prázdný nebo chybový stav rozcestníku; v podkladech je jen plný seznam.
- Chybí hover stav karet a responzivní chování.


## ActiJobs Admin — Rozcestník Datové zdroje

- **ID:** `admin/navigace-adminu/rozcestnik-datove-zdroje` · **URL:** https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-datove-zdroje
- V popisu karty je `Nazev` bez diakritiky (správně `Název`) – potvrzeno screenshotem.
- Karta `Profese a kategorie` odpovídá kapitole `Profese` v knize Nastavení; sjednotit název.
- Skupina `Firmy` je v rozcestníku jen vizuální oddělovač, v knize Nastavení jde o stránku `Firmy` v kapitole Datové zdroje – nejednotné.
- Není doložen prázdný/chybový stav ani hover stav karet.
- Text kapitoly `Datové zdroje` v otevřených bodech zmiňuje stránky Profese, Seznamy, Firmy a Nabídky, zatímco rozcestník ukazuje jen Profese a kategorie / Firmy (Právní formy, Obory činností) – mapa stránek knihy vs karet rozcestníku si plně neodpovídá.


## Zadání projektu a nálezy — Rozcestník

- **ID:** `zadani/zadani-projektu/rozcestnik` · **URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/rozcestnik
- Odkaz `Inzertní profily (návrh)` míří na knihu `muj-ucet-sUe/chapter/inzertni-profily`; v textu je kapitola označena jako nově zpracovaná.
- `Refactored` komponenty mají být jediné povolené z Au.Net.UI (kontext pro tooling/design system).
- Jinak bez rozporů (meta stránka).


## Zadání projektu a nálezy — Přehled a kontext

- **ID:** `zadani/zadani-projektu/prehled-a-kontext` · **URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/prehled-a-kontext
- Žádné rozpory v textu.
- Otevřené: kvalita doprogramovaného rozšíření .NET identity (posoudit, zda používat); stav dokončení Au.Net.UI (dodělává se).
- Gating pravidlo pro vývojáře: custom komponenty jen výjimečně, jinak Au.Net.UI (`Refactored`), případně se zeptat.


## Zadání projektu a nálezy — Pravidla spolupráce a dokumentace

- **ID:** `zadani/zadani-projektu/pravidla-spoluprace-a-dokumentace` · **URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/pravidla-spoluprace-a-dokumentace
- AiDevBoard je v této kapitole popsán jako součást doporučení („Celkově by bylo dobré vygenerovat přehledový web“), v otevřených bodech je uvedeno, že není součástí zadání, ale je doporučený nástroj – mírný rozdíl v závaznosti.
- MCP server pro automatické promítání je jen pravděpodobný návrh, ne hotové rozhodnutí.
- Není určen konkrétní opensource nástroj pro flow.


## Zadání projektu a nálezy — Otevřené body k doplnění

- **ID:** `zadani/otevrene-body-a-nalezy/otevrene-body-k-doplneni` · **URL:** https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/otevrene-body-k-doplneni
- Stránka je sama souhrnem otevřených otázek; klíčové produktové nejasnosti k rozhodnutí:
  - Události: vzniká při zablokování nabídky z Admin tiketu `Nahlášený inzerát` samostatná Business událost, nebo se projeví jinak?
  - Zprávy: jak smazat/odvolat zprávu zařazenou k odeslání před jejím odesláním?
  - Business: tahat Banky/Měny/Kurzy z API? Obsah Admin dashboardu (KPI, souhrny, moduly) je otevřený, návrh ve vývoji; Business Homepage a přihlášení nedopracované.
  - Datové zdroje: stránky Profese, Seznamy, Firmy, Nabídky čekají na zadání (pozn.: kapitola Datové zdroje je jinde zmíněna jako „zpracováno“ pro Státy/Banky/Měny, ale Datové zdroje samotné čekají).
  - Inzerenti: zadání 6.3 je zastaralé (záložky vs jednostránkový detail s menu Možnosti; Peněženka → ActiBony; Firmy → Subjekty; chybí Odpovědi a Objednávky a faktury).
  - Rozpor v názvosloví: `Promokódy` vs `Promo kódy`; `Členství – chybí podklad 02. - Detail - Členství` – může jít o detail inzerenta, ne stránku Služby Členství.
  - Některé stránky označené jako „zpracováno“ mají přesto výslovně uvedené chybějící podklady (např. Státy, Banky, Měny).


## Zadání projektu a nálezy — Nálezy z dokumentace

- **ID:** `zadani/otevrene-body-a-nalezy/nalezy-z-dokumentace` · **URL:** https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/nalezy-z-dokumentace
- Stránka je sama soupisem rozporů; mezi nejdůležitější produktová rozhodnutí patří:
  - Business vs Public rozdílné kategorie e-mailů (Informační vs Marketingové; Slevové kódy/Nové funkce vs Nová funkce/Nový produkt) – je to záměr?
  - Bankovní údaje – dva stejné výsledky „Bankovní účet byl změněn“ (změna účtu i aktualizace tokenu) – záměr?
  - Odblokování – dva různé dialogy (dvoukrokový vs jedno potvrzení) – sjednotit.
  - Čas schvalování 24 h vs 48 h – sjednotit.
  - „Pouze pokud je inzerce za AB“ – nejasná formulace.
  - Zablokování nabídky vs Business událost (viz Otevřené body).
  - Rozdílné chování Hledání bez výsledku (Smazat vs Přidat jako klíčové slovo).
- Datované bloky obsahují i interní poznámky („v exportu se nezobrazují“, „vzorová data“), které nejsou součástí UI.
