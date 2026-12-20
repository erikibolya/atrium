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
- Skupinový přepínač u „Informační emaily“ je na obou screenshotMch vizuálně vypnutý (bílý obrys), ale podpoložky jsou zapnuté (teal). Není vysvětleno chování master toggle (tri-state? nezávislý? jen dekorativní?).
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
