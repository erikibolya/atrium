window.PROTOTYPE_CONTRADICTIONS = [
 {
  "id": "admin/homepage/homepage-login-a-dashboard",
  "app": "admin",
  "title": "Homepage – login a dashboard",
  "book": "Homepage",
  "url": "https://bookstack.vpn.actijobs.com/books/homepage/page/homepage-login-a-dashboard",
  "text": "- Zcela chybí screenshot loginu i dashboardu.\n- Není známo, jaká pole login obsahuje, jak se řeší zapomenuté heslo, jaké jsou role Admin portálu ani kdo zakládá účty.\n- Obsah dashboardu (KPI, souhrny, moduly) je otevřený úkol („návrh obsahu dashboardu je zatím na tobě“).\n- Není jasné, zda login je společný pro všechny interní role, ani zda existuje 2FA."
 },
 {
  "id": "admin/tikety-r16/tikety-obecne",
  "app": "admin",
  "title": "Tikety – Obecné",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-obecne",
  "text": "- Screenshot detailu na této stránce (obecný mockup) nese typ „odblokování loga“ a v sekci logo používá label „Zablokované“, zatímco stránka Schválení loga popisuje varianty „Námi smazané“ a „Nové“ – jde o starší/generický mockup vs. novější text.\n- Text zmiňuje „Zběžná kontrola loga“ a „Zběžná kontrola názvu profilu“ jako samostatné typy tiketů, ale v seznamu odkazů této stránky chybí odkaz na „Ověření dalšího přiregistrovaného subjektu“ a stránky zběžných kontrol nejsou v batchi.\n- Chybí popis, kdo konkrétně zakládá tikety (zda je vytváří systém automaticky z akcí na Public/Business, nebo pracovník).\n- Není popsáno, co se stane při odhlášení/expiraci uzamčení tiketu (lease time) ani jak se tiket uvolní, když řešitel nepokračuje.\n- Není přesně řečeno, zda „Vyřízené“ je jeden stav se dvěma výsledky (Schváleno/Zamítnuto) – screenshoty to potvrzují (dva badge vedle sebe), text to popisuje slovně.\n- Obecný parametrový modal ukazuje dvě pole se stejným názvem „Způsob schválení“ (radio i select) – nejde z něj poznat, které patří ke kterému rozhodnutí."
 },
 {
  "id": "admin/tikety-r16/tikety-inzerent",
  "app": "admin",
  "title": "Tikety – Inzerent",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-inzerent",
  "text": "- Není popsán obsah tlačítek **Historie** a **Možnosti**, ani formulář pro přidání bankovního účtu a obsah detailu fakturačních údajů.\n- Není vysvětleno, co se stane po odebrání účtu (validace, potvrzení).\n- Text říká „Tlačítkem vpravo se otevírá detail fakturačních údajů“ – screenshot má vpravo jen ikonu „»“, bez textu.\n- Není jasné, zda jsou ActiBony a Členství odkazy (šipka » naznačuje proklik)."
 },
 {
  "id": "admin/tikety-r16/tikety-nabidka",
  "app": "admin",
  "title": "Tikety – Nabídka",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nabidka",
  "text": "- Obsah tlačítka **Možnosti** není popsán.\n- Není jasné, které prvky jsou klikatelné (inzerent, kontaktní osoba, benefity).\n- Screenshot obsahuje duplicitní benefit „Auto i pro soukromé účely“ (pravděpodobně mockup).\n- Chybí popis, jak se detail nabídky chová, když je nabídka zablokovaná/smazaná (zda je vidět stav)."
 },
 {
  "id": "admin/tikety-r16/tikety-historie-nahlaseni",
  "app": "admin",
  "title": "Tikety – Historie nahlášení",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-historie-nahlaseni",
  "text": "- Text tvrdí, že řádek zobrazuje „stav tiketu“; na screenshotu je stav pouze implicitní (barva/ikona data vyřízení), bez textu „Nevyřízené/Přiřazené/V řešení/Vyřízené“.\n- Breadcrumb na screenshotu je `Nabídky · Detail · Historie nahlášení`, ačkoli historie je definována pro inzertní profil; není jasné, zda je vázána na nabídku, nebo na profil (text říká „konkrétního inzertního profilu“, hlavička ukazuje název nabídky „Asistentka administrativy“).\n- Chybí popis, zda klik na řádek tiketu v historii otevírá detail tiketu (pravděpodobné, ale není doloženo).\n- Chybí, kolik položek je na stránce (stránkování 1/3 při 2 viditelných řádcích je mockup).\n- V textu je překlep „inzerentního profilu“."
 },
 {
  "id": "admin/tikety-r16/tikety-vypis-tiketu",
  "app": "admin",
  "title": "Tikety – Výpis tiketů",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-vypis-tiketu",
  "text": "- Na všech 4 screenech je nahoře v záložkách count „(4)“, ale řádků je 5, a nad seznamem je „4 nabídky“ – mockup nekonzistence; navíc slovo „nabídky“ místo „tikety“.\n- Filtr chip „Lukáš Mára ×“ je na screenech všech stavů, přestože v Nevyřízených žádný řešitel není – není popsáno, co přesně chip filtruje (řešitele? pohled aktuálního uživatele?).\n- Text popisuje Filtry dvakrát a mírně odlišně: jednou „Tlačítko Filtry otevírá filtrování seznamu“, v zadání „modální okno se searchbarem (SelectModal), kde lze vyhledávat tikety napříč stavy podle čísla tiketu, názvu firmy / profilu inzerenta, jména uchazeče, IČO a e-mailu“ – není jasné, zda je to totéž jako Hledání (lupa), nebo jiné UI.\n- Text u hledání uvádí „jméno uchazeče“ jen v zadání, placeholder na screenshotu ho neuvádí.\n- Click-through z výsledků hledání na detail tiketu není popsán.\n- Je rozdíl mezi tím, zda klik na tiket v Nevyřízených otevře rovnou modal Převzetí (dle textu ano), nebo detail; u ostatních stavů není popsáno, co klik dělá (detail)."
 },
 {
  "id": "admin/tikety-r16/tikety-nahlaseny-inzerat",
  "app": "admin",
  "title": "Tikety – Nahlášený inzerát",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nahlaseny-inzerat",
  "text": "- **Varianta smazání je nejednoznačná:** text ji popisuje v sekci „Zamítnutí tiketu“ (souhrn „Nabídka bude smazána…“, vyplní se Důvod smazání nabídky, potvrzení „tiket byl úspěšně zamítnut“), ale screenshot obr. 8 má v souhrnu tlačítko **Schválit** a stavový screenshot obr. 13 je „Vyřízený – **schváleno** – nabídka smazána“. Není jasné, zda je smazání výsledkem Schválit (se zaškrtnutým Bez možnosti odblokování), nebo Zamítnout.\n- Jak se uživatel dostane k modalu Důvod smazání nabídky (která volba/checkbox) není na screenshotu – chybí krok mezi Zpracovat a tímto modalem.\n- V modalu Zamítnutí (obr. 7) nejsou žádná pole, ačkoli text říká „Před potvrzením se zobrazí souhrn…“; kde se vyplňuje případný důvod zamítnutí bez smazání, není zřejmé.\n- Tlačítko „Schválit“ u zamítacího souhrnu (obr. 8) a „Schválit“ u zamítnutí v jiných tiketech je nejednotné (viz i další stránky).\n- Detailní screenshoty ukazují „Přifazený“ (bez diakritiky „Přiřazený“) a v obecném detailu „Převzal“, ve stavu V řešení „Řeší“; text používá různé názvy.\n- Datum nahlášení 12.02.2023 vs. vytvoření tiketu 01.02.2025 (mockup nekonzistence).\n- Není popsáno, co znamená odkaz „Všechny nahlášení (2)“ – zda otevře seznam všech nahlášení tiketu."
 },
 {
  "id": "admin/tikety-r16/tikety-odblokovani-nabidky",
  "app": "admin",
  "title": "Tikety – Odblokování nabídky",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-odblokovani-nabidky",
  "text": "- Obr. 8 (zamítnutí se smazáním) má tlačítko **Zamítnout** správně, na rozdíl od obdobného screenshotu u Nahlášeného inzerátu (kde je „Schválit“) – mezi stránkami nekonzistentní.\n- Stavový screenshot zamítnutí (obr. 13) zobrazuje současně dvě varianty výsledku (zůstala blokovaná / byla smazána) – pravděpodobně mockup obou stavů v jednom; není popsáno, jak se liší zobrazení v reálu.\n- Důvod zamítnutí zůstává v souhrnu varianty smazání jako „Důvod smazání nabídky“ – není vysvětlen vztah mezi polem Důvod zamítnutí žádosti a Důvodem smazání (zda se přepíše, nebo jde o dvě pole).\n- Text „Volba Bez možnosti odblokování (smazat) znamená, že firma už nebude moci požádat o odblokování; nabídka se přesune do koše a po 30 dnech se automaticky smaže“ – na screenshotu je varování „Firma xyz sro…“, což je zřejmě placeholder.\n- Není popsáno, kde přesně inzerent žádost o odblokování zadává (která obrazovka Business).\n- Není popsán důvod, proč po vyřízení je v patičce „Zpět“ (obr. 12/13) místo „Zavřít“ jako u Nahlášeného inzerátu."
 },
 {
  "id": "admin/tikety-r16/tikety-overeni-identity-firmy",
  "app": "admin",
  "title": "Tikety – Ověření identity firmy",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-overeni-identity-firmy",
  "text": "- Zamítací souhrn (obr. 7) má tlačítko **Schválit**, ačkoli jde o zamítnutí – nejednotné s Nahlášeným inzerátem/Odblokováním (tam „Zamítnout“), pravděpodobně copy chyba.\n- Text detailu zmiňuje „IČ“, screenshot používá label „IČ“; popis tiketu se v obr. 1 a ostatních liší („schválit automaticky / schválit manuálně“ vs. „ověřit automaticky / ověřit manuálně“).\n- Volba „Datovou schránkou (potvrzovací kod)“ – není popsáno, kde se zadává potvrzovací kód, kdo ho generuje a jak se validuje.\n- Není popsán postup vystavení dobropisu a „odebrání firmy z účtu“ (jen odkaz na detail firmy).\n- „Členství bude prodlouženo do 12.10.2024“ – není vysvětleno pravidlo výpočtu data prodloužení.\n- Text: „Zároveň je potřeba vystavit dobropis, uhradit částku a odebrat firmu z účtu“ vs. banner „uhradit plnou částku“; formulace se mírně liší.\n- Není vysvětleno, odkud se bere „Důvod neověření identity“ (text pokrývá „například podle názvu bankovního účtu nebo údajů v rejstříku“)."
 },
 {
  "id": "admin/tikety-r16/tikety-prevzeti-jiz-zaregistrovane-firmy",
  "app": "admin",
  "title": "Tikety – Převzetí již zaregistrované firmy",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-prevzeti-jiz-zaregistrovane-firmy",
  "text": "- **Nápověda je nedokončená** (useknutý bod 1, prázdné Rozhodnutí), což potvrzuje i stránka Tikety – Obecné („chybí dokončená Nápověda“); text stránky ji ale popisuje jako hotovou.\n- Obr. 1 a obr. 9 odkazují na stejný soubor (duplicitní screenshot), obr. 9 je popsaný jako „Tiket Převzetí firmy – Přiřazený“.\n- V souhrnu schválení (obr. 5) chybí číslo tiketu, které mají ostatní typy; liší se i popis tiketu („Převzetí firmy“ vs. „Převzetí již zaregistrované firmy“).\n- Text Nápovědy na screenshotu říká „otevři detail inzerena“ (překlep) a „postupuj …“ bez pokračování – chybí postup, jak přesně ověřit vlastnictví.\n- Hodnota „Ověření inzerenta“ je „Ano / Název bankovního účtu“ – není popsáno, co znamenají obě části (zda Ano = ověřeno a způsob = název účtu).\n- Není popsáno, co se stane s původním vlastníkem firmy po schválení převzetí.\n- Není popsáno, kde uživatel žádá o převzetí (registrační formulář na Business/Public)."
 },
 {
  "id": "admin/tikety-r16/tikety-schvaleni-fakturacnich-udaju",
  "app": "admin",
  "title": "Tikety – Schválení fakturačních údajů",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-fakturacnich-udaju",
  "text": "- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout (stejná nekonzistence jako u Ověření identity firmy).\n- Text detailu říká „upravené údaje – původní a nové DIČ“, ale název tiketu je obecně „fakturačních údajů“ – není popsáno, zda lze měnit i jiná pole (adresa, název, IČO) a zda se zobrazují stejně (na screenshotu jen DIČ).\n- Není popsáno, kde přesně firma úpravu žádá (pravděpodobně Business – fakturační údaje/inzerent, kde je tlačítko „»“).\n- Není popsáno, co se stane se schválenými údaji (zda se přepíšou původní fakturační údaje firmy) – jen „bude schválena“.\n- Chybí důvod zamítnutí v souhrnu zamítnutí (na rozdíl od Převzetí firmy, kde se důvod v souhrnu zobrazuje) – na screenshotu obr. 7 důvod není."
 },
 {
  "id": "admin/tikety-r16/tikety-schvaleni-loga",
  "app": "admin",
  "title": "Tikety – Schválení loga",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-loga",
  "text": "- **Hlavičky Nápovědy (obr. 2) a stavových obrazovek (obr. 11, 12) nesou „Odblokování loga“** místo „Schválení loga“ – pravděpodobně kopírování z tiketu Odblokování nabídky / starší verze; v rozporu s názvem tiketu i s titulkem detailu.\n- **Zamítací souhrn (obr. 7)** má label „Důvod zamítnutí nového názvu inzertního profilu“ a tlačítko „Schválit“ – obojí chybně (copy-paste z tiketu Schválení názvu).\n- Text stránky říká, že v sekci Logo jsou varianty „Námi smazané“ a „Nové“; starší obecný detail na stránce Tikety – Obecné (obr. 1 tam) má label „Zablokované“ – rozpor mezi stránkami.\n- Podtitul „Jazyk komunikace: Němčina“ v modalu Důvod – není vysvětleno, co znamená (pravděpodobně jazyk, ve kterém se odešle e-mail inzerentovi) a jak se určuje.\n- Není popsáno, co se stane s původním logem po schválení nového (zda se „Námi smazané“ jen archivuje).\n- Není popsán rozdíl mezi „Zběžná kontrola loga“ a „Schválení loga“ (dvě různé typy v seznamu typů).\n- U vyřízených stavů (obr. 11/12) je řádek „Převzal Lukáš Mára“ místo „Vyřídil“ – drobná nekonzistence labelu.\n- Věrnost screenshotů: jde o mockupy (KFC logo na Amrest účtu)."
 },
 {
  "id": "admin/tikety-r16/tikety-schvaleni-nazvu-inzertniho-profilu",
  "app": "admin",
  "title": "Tikety – Schválení názvu inzertního profilu",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-nazvu-inzertniho-profilu",
  "text": "- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout – stejná nekonzistence jako u Ověření identity firmy, Fakturačních údajů a Schválení loga.\n- Screenshot detailu (obr. 1) obsahuje duplicitní odkazy na ověření i duplicitní poznámku inzerenta – pravděpodobně mockup; není popsáno, kolik odkazů/poznámek může inzerent zadat.\n- Podtitul „Jazyk komunikace: Němčina“ není vysvětlen (pravděpodobně jazyk e-mailu inzerentovi).\n- Není popsán rozdíl mezi „Zběžná kontrola názvu profilu“ a „Schválení názvu inzertního profilu“.\n- Není popsáno, kde inzerent nový název zadává (která obrazovka Business), ani zda se nový název po schválení propíše do nabídek.\n- Obr. 9 je duplicitní soubor s obr. 1."
 },
 {
  "id": "admin/tikety-r16/tikety-zbezna-kontrola-loga",
  "app": "admin",
  "title": "Tikety – Zběžná kontrola loga",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-loga",
  "text": "- **„Důvod zablokování“ vs smazání loga:** Nápověda na obr. 2 i text říkají „napiš důvod zablokování“, ale stránka sama deklaruje „Nejde o blokaci“ a mluví o smazání loga (pole „Důvod smazání loga“). Pravděpodobně starší copy.\n- **Povinnost důvodu smazání:** text říká „Při zamítnutí se vyplňuje Důvod smazání loga“, ale není doložená validace prázdného pole ani chybová hláška.\n- **Odkud se modal otevírá:** všechny screenshoty jsou jen modaly bez okolní stránky; není vidět řádek ve výpisu tiketů ani tlačítko na otevření (patrně z „Tikety – Výpis tiketů“).\n- **Předat k řešení:** není doloženo, zda akce vyžaduje potvrzení ani zda mění řešitele; screenshot V řešení ukazuje stejného řešitele.\n- **Náhled loga u zamítnutého tiketu:** na obr. 12 je logo stále zobrazené, i když text říká „Logo bylo smazáno“; není jasné, zda jde jen o historický náhled.\n- **Bez okolního admin layoutu** (sidebar/header) není zřejmé, zda jde o modal nad výpisem tiketů nebo samostatnou stránku; X v pravém horním rohu."
 },
 {
  "id": "admin/tikety-r16/tikety-zbezna-kontrola-nazvu-profilu",
  "app": "admin",
  "title": "Tikety – Zběžná kontrola názvu profilu",
  "book": "Tikety",
  "url": "https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-nazvu-profilu",
  "text": "- **Titulek modalu vs název stránky:** modal je „Zběžná kontrola názvu inzertního profilu“; stránka/kniha používá „Zběžná kontrola názvu profilu“. V detailu je label „Tiket“ (u loga „Číslo události“).\n- **Tlačítko u zamítnutí (obr. 7):** „Schválit“ místo „Zamítnout“ – zjevná chyba mockupu.\n- **Podtitulek u schváleného detailu (obr. 11):** „Logo je v pořádku“ místo „Nový název je v pořádku“.\n- **Podtitulek důvodu u zamítnutého detailu (obr. 12):** „Nové logo obsahuje erotický symbol“ – zkopírováno z tiketu loga; správně by měl odpovídat zadanému důvodu („Nenašli jsme žádnou souvislost…“).\n- **„Jazyk komunikace: Němčina“:** není vysvětleno, odkud se bere, zda je selectovatelný, ani zda se mění podle uživatele; v příkladu je němčina u české firmy.\n- **Chybí validace prázdného důvodu** a chybí chybové stavy.\n- **Náhled původního/nového názvu:** text říká „Dále obsahuje nový název profilu (původní a nový)“, screenshot ukazuje jen dva řádky s minus/plus ikonami bez vysvětlujících labelů (který je původní a který nový).\n- **Odkud se modal otevírá** (výpis tiketů) není na screenshotu vidět."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-vypis",
  "app": "admin",
  "title": "Inzerenti – Výpis",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-vypis",
  "text": "- Placeholder v poli je „Firma, profil, ičo“ (malé ičo) vs text „Firma, profil, IČO“ – kosmetické.\n- Text tvrdí, že kliknutím do pole se otevře modální okno Hledání; na tomto screenshotu žádný modal není (doloženo na stránce Hledání).\n- Není jasné, co znamená datum v kartě (registrace? poslední změna?) – v mockupu všude 16.12.2023.\n- Není určeno řazení karet ani velikost stránky (jen 1/3).\n- „Allianz pojišťovna, a.s.“ má v mockupu stejné IČO jako Robex/Comgate (mockup data)."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-hledani",
  "app": "admin",
  "title": "Inzerenti – Hledání",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hledani",
  "text": "- **Chybí stav „žádné výsledky“** – explicitně přiznáno v textu („V podkladech chybí stav žádné výsledky; doplnit text a obrazovku“).\n- **Výsledek KFC:** v seznamu je jako samostatný řádek „KFC“ s podtitulem „Amrest a.s.“ a bez IČO – není vysvětleno, že jde o inzertní profil firmy; text na to neupozorňuje.\n- **Amrestarium a.s. je Ověřeno, ale zároveň blokováno** – chip stavu „Ověřeno“ zůstává i u blokovaného inzerenta (stejně jako v seznamu Blokovaní inzerenti); stav „Blokovaný“ se ve výsledku hledání neprojeví chipem, jen oranžovým pruhem. Možný rozpor v modelu stavu (ověření vs blokace jsou oddělené atributy).\n- Text uvádí „kliknutím na výsledek se otevře detail“ a „okno se zavírá křížkem“ – bez screenshotu těchto kroků.\n- Není popsáno, zda hledání filtruje i smazané/blokované inzerenty (blokovaný výsledek se zobrazuje; smazaný ne)."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-smazani-inzerenti",
  "app": "admin",
  "title": "Inzerenti – Smazaní inzerenti",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-smazani-inzerenti",
  "text": "- **Obsah dialogu Důvod smazání je chybný** (text odpovědního formuláře místo důvodu smazání účtu) – přiznáno v textu stránky; stejný text je i v dialogu „Důvod blokace“ na stránce Blokovaní inzerenti.\n- **Breadcrumb „Firmy · Smazaní inzerenti“** vs levé menu „Inzerenti“ a název stránky „Inzerenti – Smazaní inzerenti“ – terminologický nesoulad (Firmy vs Inzerenti).\n- **Terminologie:** titulek stránky/pruhu „Smazaní inzerenti“, v kódu/UI text „Inzerent byl smazán adminem“, počet „3 firmy“ – míchání firma/inzerent.\n- **Chybí obraz ručního odstranění administrátorem** i potvrzení „definitivně smazáno“; není jasné, jak dlouhá je lhůta (jen mockup hodnoty 8 a 10 dní) ani jak se počítá.\n- **„Ověřeno“ chip u smazaného inzerenta** – stav ověření zůstává zobrazený; není vysvětleno, zda je to historický stav, nebo jen mockup.\n- **Chování pole Hledání** na této stránce (live filtr vs modal) není popsáno; chybí prázdný stav (0 firem), stránkování.\n- Odkaz na důvody je pouze textový odkaz „naleznete zde“; chybí, zda je klikatelný na celou kartu."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-blokovani-inzerenti",
  "app": "admin",
  "title": "Inzerenti – Blokovaní inzerenti",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-blokovani-inzerenti",
  "text": "- **Obsah dialogu Důvod blokace je chybný** (identický s dialogem Důvod smazání – text odpovědního formuláře uchazeče).\n- **Breadcrumb „Firmy · Blokovaní inzerenti“** vs levé menu „Inzerenti“ a název „Inzerenti – Blokovaní inzerenti“ – terminologie firma/inzerent.\n- **Chip „Ověřeno“ u blokovaných** – není vysvětleno, zda je to historický stav ověření; v detailu stavu Zablokovaný je ale stav účtu „Blokovaný“.\n- **Chybí obraz odblokování** (klik na „Odblokovat inzerenta“ v menu Možnosti / tlačítko „Odblokovat“ v detailu) – není doložen výsledek ani potvrzení.\n- **Terminologie akce:** text „Odblokovat inzerenta“ vs tlačítko v detailu „Odblokovat“ (aplikace to sama přiznává v poznámkách stránky Možnosti inzerenta).\n- Chybí prázdný stav, stránkování, popis chování pole Hledání."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-hromadne-akce",
  "app": "admin",
  "title": "Inzerenti – Hromadné akce",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hromadne-akce",
  "text": "- **Kolize názvů „Možnosti“:** měsíční menu hromadných akcí na výpisu má stejný titulek „Možnosti“ jako per-inzerent menu v detailu (stránka Možnosti inzerenta) – snadno zaměnitelné.\n- **Chybí tlačítko Zpět** v patičce modalu (na rozdíl od jiných modalů).\n- **Odkud přesně se modal otevírá:** text říká tlačítko Hromadné akce na výpisu; screenshot je jen modal bez pozadí.\n- **Potvrzení akcí** („provedou se pro všechny inzerenty“) – není na screenshotu vidět žádné varování před spuštěním hromadné akce nad celým portálem; to řeší až potvrzovací krok na podstránkách.\n- Není popsáno, zda jsou akce dostupné jen pro roli admin nebo i pro jiné role."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-prodlouzit-sluzby",
  "app": "admin",
  "title": "Inzerenti – Prodloužit služby",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-prodlouzit-sluzby",
  "text": "- **Validace u větve výpadek:** hvězdičky u Výpadek od/do a Členství/Inzerci naznačují povinnost, ale chybí screenshot validace prázdných dat výpadku; u výpadkové větve se důvod nevyplňuje.\n- **Co dělá pole Členství/Inzerci při výpadku:** v obr. 1 je editovatelné (11) a Celkem = 11 + 3; text říká jen, že se přičtou 3 dny. Není jasné, zda jde o základní dny, které admin může měnit, nebo jen dopočet.\n- **Výsledkový text:** „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“ (gramatika mockupu).\n- **Popis hotovo – vlastní** v textu říká jen „bylo prodlouženo členství“ (bez inzerce) – odpovídá screenshotu, protože inzerce byla 0; není doloženo, jak vypadá hotovo při vlastním prodloužení s oběma službami > 0.\n- **Důvod u výpadku:** text říká, že důvod je povinný jen při vlastním prodloužení; u výpadku se neukládá (není potvrzeno, zda se automaticky negeneruje nějaký důvod).\n- **Jak se pozná „výpadek“:** admin zadává ručně datum od–do; není popsáno, zda se podle něj něco validuje (např. překryv, budoucnost) ani jaká je délka výpadku vs fixní 3 dny.\n- **Po dokončení:** není doloženo, zda se modal zavře na výpis, nebo zda se stav propíše do karet inzerentů.\n- **Terminologie:** „Inzerci nabídek“ (4. pád v labelu) vs „Inzerce nabídek“ v textu."
 },
 {
  "id": "admin/inzerenti-vap/inzerenti-pridat-actibony",
  "app": "admin",
  "title": "Inzerenti – Přidat ActiBony",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-pridat-actibony",
  "text": "- **0 AB ve formuláři vs 5 000 AB v potvrzení/hotovo** – mockup nekonzistence (přiznáno v Poznámce).\n- **Hotovo zobrazuje „Členství o 183 dní“** – omylem převzato z Prodloužit služby (přiznáno v Poznámce); správně by výsledek neměl mít řádek o členství.\n- **Chybí validační stav** (prázdný počet, 0, nečíselná hodnota, prázdný důvod) a chybí stav „žádní inzerenti v zemi“.\n- **Měna vs AB:** text říká, že země určuje měnu, ve které se ActiBony připisují; screenshoty zobrazují jen jednotku „AB“ a částku bez měnového symbolu – není jasné, jak se měna projeví v UI (přepočet 1 AB = 1 CZK/EUR?).\n- **Slovenská větev není nakreslená** (žádný screenshot s EUR/ Slovenskem ve formuláři/potvrzení).\n- **Terminologie:** „Česká Republika“ (velké R) vs „České Republiky“ v potvrzení (2. pád) vs jinde „Česká republika“.\n- **Co se stane po Ok** a zda se transakce propíše všem inzerentům (včetně neověřených/nedokončených) není na stránce vysvětleno."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-stavy",
  "app": "admin",
  "title": "Detail inzerenta – Stavy",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-stavy",
  "text": "- **Tlačítko „Historie“:** text i jeden z odstavců tvrdí, že je jen u stavu Neověřený, ale screenshot „Nepodařilo se ověřit“ (obr. 3) jasně ukazuje oranžové „Historie“ vedle „Možnosti“. Text u stavu Nepodařilo se ověřit navíc říká „Dole je tlačítko Možnosti“ a Historie nezmiňuje.\n- **Název počítadla:** u Ověřeného/Zablokovaného/Smazaného je „Účetnictví“, u Neověřeného/Nepodařilo se ověřit/Nedokončené registrace „Objednávky a faktury“ – může být záměr (jiná dostupná entita podle stavu), nebo terminologická nekonzistence; text to nijak nevysvětluje.\n- **Šipky » u Členství/ActiBony:** u Ověřeného, Zablokovaného a Smazaného mají hodnoty „PREMIUM »“ a „25 600 AB »“, ale u Nepodařilo se ověřit „PREMIUM“ a „25 600 AB“ bez šipky (i když v menu Možnosti jsou dostupné). U Neověřeného je „Žádné“/„0“ bez šipky. Není jasné, zda jde o mockup nekonzistenci.\n- **Smazaný uživatelem:** screenshot je jen výřez pruhu, chybí celý detail (chip, tlačítko Obnovit?, data, Možnosti) – nelze potvrdit, že je zbytek stejný jako u Smazaný.\n- **Text u Smazaný říká „Data jsou stejná jako u ověřeného účtu“** – screenshot to potvrzuje; u „Smazaný uživatelem“ to text neříká.\n- **Chybí výsledné stavy inline akcí** (Ověřit / Odblokovat / Obnovit) – nejsou doložené potvrzení, změna chipu ani e-mail.\n- **Chybí obsah tlačítka Historie, tabů Nabídky/Odpovědi/Uživatelé/Subjekty/Inzertní profily** a vysvětlení, proč jsou některé počty bez odkazu (0 obyčejně, 1x/3x teal odkazy).\n- **Koš u platebních účtů** naznačuje mazání účtu, ale není doloženo potvrzení ani oprávnění.\n- **„Ziskový subjekt“ / „Česká Republika“** – mockup hodnoty, ne číselníky."
 },
 {
  "id": "admin/inzerenti-vap/moznosti-inzerenta",
  "app": "admin",
  "title": "Možnosti inzerenta",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/moznosti-inzerenta",
  "text": "- **Chybí screenshot pro „Nepodařilo se ověřit“** – tvrzení o shodné nabídce s Neověřeným je jen textové.\n- **Odpovědi u Neověřeného:** poznámka „Možné až po dokončení registrace“, i když registrace je již dokončená (text to sám označuje za nesrovnalost); správně by mělo být stejně jako u ostatních „Možné až po ověření identity“.\n- **Terminologie akcí:** „Zablokovat účet“ (detail/menu) vs „Odblokovat inzerenta“ vs „Obnovit inzerenta“ vs „Smazat účet“ – míchá účet/inzerent; navíc v detailu je inline tlačítko „Odblokovat“/„Obnovit“ (bez slova inzerenta).\n- **Chybějící položka „Platební údaje“** v menu, i když jsou platební údaje součástí detailu.\n- **Odblokovat inzerenta vs Zablokovat účet:** u Zablokovaného chybí možnost znovu zablokovat nebo ověřit; u Smazaného chybí Smazat účet.\n- **Přihlásit se za firmu je dostupné i u Nedokončené registrace, Neověřeného, Zablokovaného** (šedé jen u Smazaného) – není vysvětleno, zda je impersonace bezpečná u neověřených účtů.\n- **Chybí potvrzení a výsledky akcí** (Zablokovat účet, Smazat účet, Odblokovat, Obnovit, Ověřit účet, Přihlásit se za firmu) – nejsou na žádném screenshotu.\n- **Chybí chování po kliknutí na dostupnou položku menu** (zda modal zmizí a otevře se tab, nebo jen změní obsah).\n- **U Smazaného** je v Akcích jen Obnovit inzerenta + šedé Přihlásit se za firmu; chybí potvrzení, že Smazat účet opravdu není dostupné ani v jiné podobě."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-clenstvi",
  "app": "admin",
  "title": "Detail inzerenta – Členství",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-clenstvi",
  "text": "- **Chybí celá obrazovka** – „soubor 02. - Detail - Členství nebyl dodán“; jde o největší mezeru této stránky.\n- Nevíme: jak vypadá přehled členství a platnost, jak je řešená historie změn, jaká pole má formulář úpravy/prodloužení, jaké jsou validace, potvrzení, výsledkové obrazovky a chybové stavy.\n- Není jasné, zda je tab Členství jen pro čtení, nebo zda umožňuje i ruční změnu typu členství (nejen prodloužení).\n- Není doloženo, zda se úprava členství liší podle stavu účtu (ověřený vs ostatní) – menu Možnosti ukazuje Členství nedostupné u neověřených stavů, ale nebylo to ověřeno na samotné obrazovce.\n- Není vazba na stránku „Detail inzerenta – Fakturační údaje“ (zmíněná v Souvisejících na stránce Stavy), která v batchi není."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-actibony",
  "app": "admin",
  "title": "Detail inzerenta – ActiBony",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-actibony",
  "text": "- **Breadcrumb „Firmy · Detail firmy · ActiBony“** místo „Inzerenti · Detail inzerenta · ActiBony“ (přiznáno v textu).\n- **Checkbox „Potvrzuji, že chci odebrat AB“ i při přidávání** (obr. 3, 4) – přiznáno v textu; správně má být u přidávání „…přidat AB“.\n- **„Této firmě…“** v potvrzení a výsledku vs akce na účtu inzerenta (přiznáno v textu).\n- **Nesedící součty:** Zakoupených 11 500 000 + Získaných 13 000 − Využitých 1 500 000 = 10 013 000 ≠ Zůstatek 10 123 523; Souhrn placených inzercí má stejná čísla jako ActiBony (zjevně mockup data). Přiznáno v textu.\n- **Souhrn placených inzercí** používá produktové kódy SILVER/GOLD/PLATINUM bez vysvětlení a jeho „Celkem“ je stejné jako Zůstatek ActiBonů – není jasné, co karta reálně počítá.\n- **Chybí validace formuláře** (prázdný/nečíselný počet, popis) a ošetření odebrání nad rámec zůstatku.\n- **Chybí interakce s režimem „Odebrat AB“ ve formuláři** – screenshot formuláře ukazuje jen vybraný „Přidat AB“; není doloženo, zda se při přepnutí mění placeholder/popis nebo tlačítko.\n- **Chování „Zobrazit vše“** (kolik transakcí, stránkování/filtr) není doloženo; „Editovat AB“ je jen v hlavičce karty Transakce (text říká „Nahoře“).\n- **Po „Ok“** není doloženo, zda se přepočítají souhrny a přibude transakce v seznamu.\n- **Uživatel u transakce** je „František Konopásek“ – není jasné, zda jde o admina, který akci provedl, nebo o inzerenta."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-subjekty",
  "app": "admin",
  "title": "Detail inzerenta – Subjekty",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-subjekty",
  "text": "- **Překlep „Ičo vs IČO“**: textová poznámka tvrdí „Ičo místo IČO“ i v červeném pruhu („Firmu nebylo moŽé ověřit … a Ičo místo IČO“), ale červený pruh na screenshotu žádné „Ičo“ neobsahuje (jen text o ověření) a v seznamu je vidět „IČO:“. Možná starší verze screenshotu/textu.\n- **American restaurant s.r.o.** je Neaktivní bez vysvětlujícího pruhu, ačkoli text říká, že neaktivní firmy mají pruh červený nebo oranžový.\n- Text odkazuje na „Možnosti inzerenta“ a „Detail inzerenta – Stavy“ – nejsou součástí této stránky.\n- Není jasné, zda je celá karta firmy klikatelná, nebo jen název (na obrázku není hover/odkaz vidět; název je teal).\n- Není popsáno, co se stane po registraci nové firmy (jaký stav dostane) ani jaké jsou podmínky pro „Fakturační subjekt“ (jen jedna firma? lze přepnout?)."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-nabidky",
  "app": "admin",
  "title": "Detail inzerenta – Nabídky",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-nabidky",
  "text": "- **Koncept v Možnostech:** text „Koncept: pouze Náhled.“ vs Obr. 8, který ukazuje plné menu včetně „Odblokovat“.\n- **Blokovaná v Možnostech:** text „Blokovaná: … Odblokovat.“ vs Obr. 9, který ukazuje „Obnovit“ (a „Odblokovat“ je na Obr. 8 u Konceptu – pravděpodobně záměna labelů/obrazů).\n- Text uvádí „Odpovědi (56 neposouzených)“, „Historie nahlášení (2 inzerce / 60 nahlášení)“ jako obecné hodnoty – na všech modalových screenech jsou stejná čísla (mockup).\n- Modal „Důvod blokace/smazání“ obsahuje text, který obsahově nesouvisí s důvodem blokace (šablona pro kandidáty) – pravděpodobně placeholder.\n- Levá navigace na Obr. 1–5 je „Dashboard, Inzerenti, Inzerce, Editace, Uživatelé“, zatímco u jiných stránek knihy je vidět plná verze (Tikety, Promo kódy, Editace položek, Nastavení) – starší shell screenshotů.\n- Počty v tabech a „Zobrazit 135 nabídek“ jsou vzorové."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-odpovedi",
  "app": "admin",
  "title": "Detail inzerenta – Odpovědi",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-odpovedi",
  "text": "- Text přiznává překlep v checkboxu: „Zobrazit pouze odpovědi aktivních inzerci“ (správně inzerce) – na screenshotu Obr. 1 je vidět **„Zobrazit pouze odpovědi aktivních Inzercí“** (velké I, s diakritikou), tedy mírně odlišný text než v poznámce.\n- Počty u všech tabů jsou 48 (mockup) a „48 Uchazečů“ – nejde o reálná data.\n- Detail odpovědi zobrazuje datum relativně („Před 21 minutami“), výpis absolutně („25.11.2018 08:2“ – oříznuté) – text sám doporučuje sjednotit.\n- Obr. 10 a 11 jsou duplicitní.\n- V Obr. 3 (vybraný termín) je u „od 25.11.2018 07:42“ bod, který vizuálně působí červeně, ale v modalu Obr. 5 je stejný termín se zeleným/teal bodem – může jít o barevný artefakt screenshotu; dle textu je zelený = aktuální.\n- Není vysvětleno, co znamená ikona oka za jménem Luboše Zajíčka ve výpisu (pravděpodobně „zobrazeno/otevřeno“ nebo upozornění)."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-uzivatele",
  "app": "admin",
  "title": "Detail inzerenta – Uživatelé",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-uzivatele",
  "text": "- **Breadcrumb/levé menu:** screenshoty používají „Firmy · Detail firmy · Uživatelé“ a aktivní položku Firmy místo „Inzerenti · Detail inzerenta · Uživatelé“ – text na to upozorňuje v Poznámkách.\n- **Jména:** v seznamu je Norbert Makaví, v potvrzení stejné jméno, ale e-mail u Norberta je „františek.makavi@…“ a u Vincenta Šefíka v detailu administrátora je e-mail/telefon Františka Manažírka – mockup nekonzistence.\n- **Práva:** odsazená hierarchie, ale popisky se liší jen slovesem (spravovat / zobrazovat) – text doporučuje sjednotit.\n- Text říká, že u neaktivního uživatele je červený štítek „Odkaz vypršel“ – v seznamu je „Odkaz vypršel“ označen jako stav místo „Neaktivní“; není vysvětlen rozdíl mezi stavy Neaktivní a Odkaz vypršel (které oba vedou na tlačítko Deaktivovat, resp. Aktivovat).\n- V Obr. 12 je tlačítko Deaktivovat vykreslené jako aktivní, i když checkbox není zaškrtnutý (mockup).\n- Není popsáno, co je „Odkaz“ (pravděpodobně aktivační/registrační odkaz s expirací) ani délka jeho platnosti.\n- Chybí informace o zakládání/pozvání nového uživatele (na této stránce není žádné tlačítko Přidat uživatele)."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-inzertni-profily",
  "app": "admin",
  "title": "Detail inzerenta – Inzertní profily",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-inzertni-profily",
  "text": "- **Duplicitní breadcrumb** „Detail inzertního profilu · Detail inzertního profilu“ – přiznáno v textu i na Obr. 2–10.\n- **Překlep v mockupu:** text zmiňuje název mockupu „Deatail - Profil byl odeslán ke schválení“ – na screenshotu Obr. 6 je vidět breadcrumb bez „Deatail“ (jen „… · Detail inzertního profilu · Detail inzertního profilu“); překlad/artefakt v původním mockupu.\n- **Terminologie:** „V inzerátu“ (detail) vs „V inzerci“ (jiné části dokumentace) – sjednotit.\n- **Pruhy v detailu jsou kratší než text:** u „Logo bylo zablokováno“ a „Název nebyl schválen“ text popisuje výzvu k nápravě / kontakt pro ověření, ale screenshoty ukazují jen titulek pruhu (kontakt je ve výpisu).\n- **Smíchání dat:** hlavička „KFC“ vs Základní údaje „Amrest a.s.“; logo AmRest u KFC; v seznamu „Pizza Tagliatela“ vs La Tagliatella, „Starbucks“ vs Burger King, „????“.\n- Není popsáno, co přesně zobrazuje stav s tiketem (text jen říká, že v administraci existuje varianta s aktuálním/novým názvem a stavem, kdy k profilu existuje tiket)."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-fakturacni-udaje",
  "app": "admin",
  "title": "Detail inzerenta – Fakturační údaje",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-fakturacni-udaje",
  "text": "- **Na Obr. 4 (ověřeno bankovním účtem)** je vedle původního města fialově „Praha 5 - Radlice“, ale u DIČ oranžově „CZ27604977“ – dvě různé barvy pro ruční úpravu vs čekající změnu (text to takto vysvětluje: fialová = manuálně upravená, oranžová = čeká na schválení).\n- **Poznámky upozorňují** na štítek „Kod odeslán“ bez diakritiky a na tvar „Opravdu si přejete upravit tyto údaje?“ bez mezery před otazníkem.\n- Na screenshotu Obr. 1 je typ firmy „Ziskový subjekt“, text neuvádí konkrétní hodnoty.\n- Není popsáno, kdo a jak schvaluje čekající oranžové změny (jak dlouho trvá schválení, kdo je schvaluje) – pouze legenda.\n- RAW data jsou zobrazená jen schematicky (JSON na screenshotu je drobný, klíče jako Ico, Dic, DatumZapisu, StavSubjektu, Adresa…)."
 },
 {
  "id": "admin/inzerenti-vap/detail-inzerenta-platebni-udaje",
  "app": "admin",
  "title": "Detail inzerenta – Platební údaje",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-platebni-udaje",
  "text": "- Text přiznává překlep v potvrzení („firmě toto firmě“) i vzorovou firmu ABC a.s. v dialogu duplicity – screenshoty to potvrzují.\n- Text popisuje „Přidání účtu – číslo účtu“ se dvěma stavy (chyba, vyplněno), IBAN obdobně; vše sedí.\n- Není popsáno, kde přesně se v detailu inzerenta platební údaje zobrazují (seznam existujících účtů) – tato stránka dokumentuje jen dialogy.\n- Není vysvětleno, proč se v potvrzení zobrazuje pole „Název účtu“ s hodnotou „-“ (pravděpodobně volitelné pojmenování účtu)."
 },
 {
  "id": "admin/inzerenti-vap/objednavky-vypis-a-filtry",
  "app": "admin",
  "title": "Objednávky – Výpis a filtry",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-vypis-a-filtry",
  "text": "- Text zmiňuje filtry **Stav, Platební metoda, Datum od/do** – na screenshotech filtrů jsou jen Stát, Firma/IČO, Číslo promokódu, Datum od, Položky; chybí screenshoty pro Stav, Platební metodu, Datum do (a Promokód je pojmenován „Číslo promokódu“).\n- Obr. 2 je z globálního Účetnictví (bez breadcrumbu inzerenta, s firmou v kartě), Obr. 1 je z detailu inzerenta – mírně odlišné rozvržení hlavičky i obsahu karty.\n- Hledání dokladu je jen odkázáno na stránku Doklady, bez vlastního screenshots.\n- Počty (16 / 125 698) a stránkování 1/3 jsou mockup."
 },
 {
  "id": "admin/inzerenti-vap/objednavky-stavy",
  "app": "admin",
  "title": "Objednávky – Stavy",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-stavy",
  "text": "- Text u Zaplacené zmiňuje „možnost storna“ – na screenshotu není tlačítko storna vidět, je skryté v menu Možnosti.\n- Text u Čeká na platbu – Proforma popisuje „vystavená proforma faktura s platebními údaji a QR kódem“ – screenshot to potvrzuje.\n- Nadpisy sekcí se drobně liší (Cena celkem s DPH vs Cena celkem, Dph 21 % vs DPH 21 %).\n- Obr. 4 (nezaplacený dobropis) ukazuje K úhradě 49 608,79 Kč, což je jiná částka než souhrn objednávky 9 678,79 Kč – jde o mockupovou nekonzistenci (částka dobropisu).\n- Obr. 1 a 2 mají číslo objednávky 203012569, Obr. 3 a 4 CZ2030120234897.\n- Chybí popis přechodů mezi stavy (kdo/kdy mění stav) – plyne z kontextu plateb a dobropisů."
 },
 {
  "id": "admin/inzerenti-vap/doklady",
  "app": "admin",
  "title": "Doklady",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/doklady",
  "text": "- Text popisuje „seznam dokladů s číslem, datem, částkou a stavem“ v okně dokladů, ale screenshot Obr. 1 ukazuje modal akcí k jednomu dokladu (Zobrazit/PDF/ISDOC); seznam dokladů je v detailu objednávky (jen čísla a odkazy). Text je mírně nepřesný / zjednodušený.\n- V hledání je vstup „PF70301202351“, ale výsledky jsou dvě objednávky bez zobrazené částky (jen čísla dokladů a stav) – text říká „Výsledek: nalezené doklady s částkami a stavem“; na screenshotu částky vidět nejsou (jen stav).\n- Stránkování 1/3 je pod modálem, neuvnitř (mockup).\n- Chybí popis „detailu dokladu“ jako samostatné obrazovky (modal jen nabízí akce)."
 },
 {
  "id": "admin/inzerenti-vap/prevystaveni-a-dobropis",
  "app": "admin",
  "title": "Převystavení a dobropis",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/prevystaveni-a-dobropis",
  "text": "- **Obr. 8 vs text:** text popisuje „vybraný účet, banka a e-mail“, screenshot ukazuje prázdný účet a e-mail s hláškou o smazaném účtu.\n- **Tlačítka dobropisu:** v kroku 1–2 dobropisového formuláře je tlačítko pojmenované „Převystavit fakturu“ (zřejmě copy chyba ze šablony převystavení), v potvrzení je „Vystavit dobropis“.\n- **Potvrzení dobropisu (Obr. 9)** ukazuje „Platební brána“, i když formulář měl aktivní „Číslo účtu“ – mockup nekonzistence.\n- **Částky:** K vrácení 49 608,79 Kč (Obr. 10–12) vs K úhradě −21 778,79 Kč (Obr. 9) vs souhrn objednávky 9 678,79 Kč – mockupová data.\n- Text zmiňuje vrubopis jen v Možnostech, chybí jeho obrazovka.\n- Překlep v podtitulu „vyrovnat se tak z odběratelem“ (správně s odběratelem)."
 },
 {
  "id": "admin/inzerenti-vap/vyber-existujiciho-uctu",
  "app": "admin",
  "title": "Výběr existujícího účtu",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vyber-existujiciho-uctu",
  "text": "- **Popisky vs obsah screenshotů:** text oddíl „Seznam účtů“ popisuje „číslo účtu, označení (FIO) a název banky u každého účtu“ – to odpovídá Obr. 3 (modal Výběr účtu), ale Obr. 1 je prázdný formulář. Oddíl „Vybraný účet“ popisuje „číslo účtu, FIO a číslo/Kód banky (Komerční banka)“ – opět jde o řádky v modalu Obr. 3. Obr. 2 je „Vyplněný účet“ (vložený do formuláře).\n- V Obr. 2 není vidět pole Kód banky (oproti Obr. 1), pravděpodobně se po vložení existujícího účtu skryje nebo je nahrazeno křížkem.\n- Text zmiňuje „Vybrat z existujících účtů“ jako odkaz ve formuláři – potvrzeno na Obr. 1 a 2."
 },
 {
  "id": "admin/inzerenti-vap/vypis-uctu-transakce",
  "app": "admin",
  "title": "Výpis účtu – Transakce",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-transakce",
  "text": "- Číselné údaje v přepínači Příchozí/Odchozí jsou nekonzistentní mezi screenshoty (počty 4 552 365 / 695 vs částky 57 899 Kč / 695 Kč) – jde o mockup.\n- Všechny karty jsou v mockupu identické (Dobra firma, stejné datum, účet, VS, částka).\n- Text zmiňuje „filtr“ (`Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí`), na screenshotech je vidět jen lupa (hledání) a přepínač směru, nikoli samostatné tlačítko filtru.\n- Chybí popis akcí nad transakcí (párování s objednávkou, označení jako ignorované) – na screenshotech nejsou vidět žádná akční tlačítka na kartě; pravděpodobně v modalu „Okna transakcí“ (odkaz na stránku Výpis účtu – Okna transakcí).\n- Levá navigace na screenshotu neobsahuje „Inflera“/breadcrumb na Obr. 2–4 (jsou oříznuté) – drobnost."
 },
 {
  "id": "admin/inzerenti-vap/vypis-uctu-okna-transakci",
  "app": "admin",
  "title": "Výpis účtu – Okna transakcí",
  "book": "Inzerenti",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-okna-transakci",
  "text": "- **Text vs obr. 4:** dossier píše „upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“; screenshot přesně: „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnity“ (včetně gramatické chyby „by si měl“).\n- **Text vs obr. 6:** dossier mluví o „oranžovém upozornění (částečná úhrada)“; screenshot má oranžový banner „Částky nesouhlasí“ a částky 55 695 Kč vs 15 262 Kč.\n- **Checkbox u přiřazení:** na obr. 5 i 6 je checkbox nezaškrtnutý, přesto je tlačítko Přiřadit vykreslené jako aktivní teal. Není jasné, zda je checkbox povinný (validace při kliknutí) nebo jen potvrzovací. Text „(AKCE JE NEVRATNÁ)“ je na screenshotu.\n- **Překlep v checkboxu:** „zkontrolovat“ místo „zkontroloval“.\n- **Mock data nekonzistentní:** „Dobra firma“ (obr. 1) vs „Dobra firma sro“ (obr. 5/6/9); odchozí transakce má typ pohybu „Okamžitá příchozí platba“; částka objednávky v souhrnu 55 695 Kč vs Obsah „PREMIUM, 50 000 AB“.\n- **Chybí screenshoty:** přechod z kliknutí na řádek výsledku hledání do potvrzení; prázdný výsledek hledání; kde přesně končí Zpět z potvrzovací obrazovky; jak vypadá samotný Výpis účtu – Transakce a jeho sekce (Nespárované/Spárované/…); zda lze otevřít detail objednávky/firmy z teal odkazů."
 },
 {
  "id": "admin/uchazeci/uchazeci-vypis",
  "app": "admin",
  "title": "Uchazeči – Výpis",
  "book": "Uchazeči",
  "url": "https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-vypis",
  "text": "- Dossier říká „filtr Stát (Česká Republika), vyhledávání, řazení“ – screenshot neukazuje klasické vyhledávací pole, jen lupa jako tlačítko u filtru Stát a prázdný pruh v záhlaví karty seznamu. Není jasné, zda prázdný pruh je vyhledávání, nebo jen prázdná hlavička.\n- Nejsou uvedeny možnosti selectu Stát ani chování při změně (zda se aplikuje hned, nebo až lupou).\n- Není popsán prázdný stav, loading, chybový stav ani počet položek na stránce (fixed 6?).\n- Mock data jsou zjevně syntetická (stejný kontakt u všech řádků, duplicitní Martin Novák)."
 },
 {
  "id": "admin/uchazeci/uchazeci-filtry-a-razeni",
  "app": "admin",
  "title": "Uchazeči – Filtry a řazení",
  "book": "Uchazeči",
  "url": "https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-filtry-a-razeni",
  "text": "- Na této stránce nejsou screenshoty pozadí (výpisu), takže není vidět, která ikona přesně otevírá který dialog; na stránce `uchazeci-vypis` je vidět jen ikona řazení (A/Z) a lupa u filtru Stát.\n- Není vyobrazeno, jak se dialog Zachová po kliknutí na volbu řazení (zda se sám zavře a hned překreslí výpis) ani zda je aktuálně zvolená volba nějak zvýrazněna.\n- Chybí chování při bezvýsledném hledání (prázdný stav s hláškou?), minimální délka dotazu, debounce.\n- Mock kontakt je opět stejný u všech uchazečů (syntetická data)."
 },
 {
  "id": "admin/uchazeci/uchazeci-detail-odpovedi",
  "app": "admin",
  "title": "Uchazeči – Detail – Odpovědi",
  "book": "Uchazeči",
  "url": "https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-odpovedi",
  "text": "- Text uvádí jen dvě karty odpovědí; screenshot má navíc třetí částečně viditelnou kartu `Řidič nákladního vozu — Praha` (pravděpodobně stejná jako v Uložených nabídkách).\n- Chybí screenshoty stavů Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem a prázdného stavu (0 odpovědí, např. Odmítl jsem (0) je aktuálně aktivní jen jako chip).\n- Není vyobrazena akce ikony kopírování (potvrzení/toast) ani chování při kliknutí na kartu odpovědi (zda je klikací).\n- Dossier zmiňuje „Rozdíl proti Historii odpovědí“ s odkazem na dokument, který v batchi není – přesné uživatelské chování je mimo rozsah."
 },
 {
  "id": "admin/uchazeci/uchazeci-detail-ulozene-nabidky",
  "app": "admin",
  "title": "Uchazeči – Detail – Uložené nabídky",
  "book": "Uchazeči",
  "url": "https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-ulozene-nabidky",
  "text": "- **Duplicitní řádek `Motoran s.r.o.`** u druhé karty na screenshotu (dvě stejné řádky s ikonou budovy) – pravděpodobně chyba mocku/renderu; text uvádí jen jednu firmu.\n- Dossier u druhé karty píše „cestování Německo, Belgie, Holandsko“, screenshot přesně `Vyžaduje cestování: Německo, Belgie, Holandsko`; u třetí karty text „cestování Česká Republika“, screenshot `Vyžaduje cestování: Česká Republika` (bez „Vyžaduje“ v seznamu).\n- Text vyjmenovává „logem firmy“ u všech karet, ale druhá karta logo nemá (jen prázdné místo).\n- Nejsou doloženy: prázdný stav, počet karet na stránce, řazení (odvozeno z dat), proklik z karty na detail nabídky, přepínání stránek."
 },
 {
  "id": "admin/uchazeci/uchazeci-detail-actiagenti",
  "app": "admin",
  "title": "Uchazeči – Detail – ActiAgenti",
  "book": "Uchazeči",
  "url": "https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-actiagenti",
  "text": "- Dossier přepisuje parametry malými písmeny („Jihlava + 10 km, od 25 000 Kč, plný úvazek“); screenshot má každý segment s velkým začátečním písmenem (`Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek`) – kosmetický rozdíl.\n- Chybí prázdný stav (uchazeč bez ActiAgentů), řazení, počet na stránce a jakýkoli proklik (např. na detail ActiAgenta nebo jeho výsledky).\n- Není jasné, zda jde o aktivní či neaktivní agenty – žádný stavový indikátor na screenshotu není."
 },
 {
  "id": "admin/inzerce/inzerce-vypis",
  "app": "admin",
  "title": "Inzerce – Výpis",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-vypis",
  "text": "- Text popisuje štítek `tip` jako zelený a `Horká nabídka` jako fialový; na screenshotu je `tip` světle tyrkysový/modrozelený a `Horká nabídka` světle růžový štítek s fialovým plamenem/textem.\n- Na 4. kartě je v levém horním rohu malá šedá ikona oka – není vysvětlená (pravděpodobně hover/„zobrazit“ prvek nebo artefakt screenshotu).\n- Není vidět stránkování ani „načíst další“, přestože je 35 697 nabídek.\n- Nejsou vyobrazeny možnosti řazení „Podle relevance“, prázdný stav ani stav načítání.\n- Mock počty jsou nekonzistentní mezi stránkami (35 697 zde vs 236 514 na Hledání)."
 },
 {
  "id": "admin/inzerce/inzerce-hledani",
  "app": "admin",
  "title": "Inzerce – Hledání",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-hledani",
  "text": "- Text říká „Pracovní úvazek (Nezáleží, Plný úvazek, Zkrácený úvazek/Brigáda)“ – na screenshotu jsou to radio tlačítka, potvrzeno.\n- Text zmiňuje „výběr na mapě“ – na screenshotu je jen ikona cíle (zaměřovač) vedle lupy; mapa samotná není vyobrazena.\n- Nejsou vyobrazeny rozbalené filtry `Klíčové slovo`, `Inzerent`, `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta` – neznáme jejich hodnoty ani validace.\n- Chybí chování při nevyplnění (odeslání prázdného hledání), minimální délka klíčového slova, chování při 0 výsledcích, a zda se filtry pamatují mezi otevřeními.\n- Počet 236 514 je v rozporu s 35 697 na Výpisu (mock data)."
 },
 {
  "id": "admin/inzerce/inzerce-detail-nabidky",
  "app": "admin",
  "title": "Inzerce – Detail nabídky",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-detail-nabidky",
  "text": "- **Starší screenshot vs novější text:** text popisuje nové chování (Další nabídky inzerenta = nový tab `Inzerenti → Nabídky`, klik na inzerenta → detail inzerenta v adminu); screenshot má tlačítko `Další nabídky inzerenta` a staré okno prohlížeče.\n- **Duplicita benefitů** na screenshotu (13.plat, Auto i pro soukromé účely, Příspěvek na sport vykreslené 2×).\n- Text zmiňuje „červený štítek 2 inzerce / 60 nahlášení a ikony telefonu a chatu“ – na screenshotu jsou ikony v samostatných fialových čtvercích vedle červeného štítku, potvrzeno.\n- Není vyobrazeno nové umístění „dalších nabídek inzerenta“ v tabu Inzerenti → Nabídky, ani detail inzerenta po kliknutí na KFC.\n- Chybí chování při chybějícím kontaktu/benefitu, délka popisu, zda jsou Předchozí/Další vázány na aktuální filtrovaný výpis, a přesný vzhled nového (širokého) admin layoutu této stránky."
 },
 {
  "id": "admin/inzerce/inzerce-moznosti",
  "app": "admin",
  "title": "Inzerce – Možnosti",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-moznosti",
  "text": "- Text popisuje štítek `56 neposouzených` jako **červený**; na screenshotu je tmavě purpurový/plum (mauve). Obsahově jde o stejný prvek.\n- Chybí screenshot samotné stránky `Inzerce – Odblokovat nabídku` (je pouze odkazovaná; v batchi není).\n- Není vyobrazeno chování při kliknutí na položky (zda se modal zavře před otevřením nového tabu) ani klávesové zkratky.\n- Není jasné, zda se počty v badge aktualizují živě, nebo při otevření modalu."
 },
 {
  "id": "admin/inzerce/inzerce-odpovedi",
  "app": "admin",
  "title": "Inzerce – Odpovědi",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odpovedi",
  "text": "- **Starší layout screenshots:** screenshot má levé menu `Dashboard, Inzerenti, Inzerce, Editace, Uživatelé` a breadcrumb pod Inzerenty; text popisuje otevření z `Možnosti` v Detailu nabídky. Nový layout (s Uchazeči, Účetnictvím, Tikety…) zde není.\n- **Počty:** `3 Uchazeči` vs `Neposouzení (4)`; rovněž všechny ostatní stavy mají v mocku stejné číslo 48.\n- Text říká „Otevírá se z menu Možnosti a zobrazí se v novém tabu s vybranou nabídkou ve stavu neposouzení“ – screenshot potvrzuje aktivní chip Neposouzení (4).\n- Není vyobrazena akce po kliknutí na řádek uchazeče (detail odpovědi, přechod na detail uchazeče, změna stavu, poznámky), ani možnost hromadných akcí.\n- Není vyobrazen prázdný stav, stránkování (3 řádky), ani chování filtru Termín inzerce (rozsah od–do?)."
 },
 {
  "id": "admin/inzerce/inzerce-historie-nahlaseni",
  "app": "admin",
  "title": "Inzerce – Historie nahlášení",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-historie-nahlaseni",
  "text": "- **Datumy:** dossier u záznamu #0000001 uvádí „zelený štítek s datem 26.11.2018 08:26“ a u #0000006 „červený štítek s datem 27.11.2018 08:26“ (souhlasí se štítky na screenshotu), ale hlavní řádek data nahlášení je na screenshotu u obou `25.11.2018 08:25` (text ho neuvádí).\n- **Starší admin layout:** screenshot má aktivní položku `Firmy` a menu bez Uchazečů/Účetnictví/Tiketů (verze se liší i od `inz-odpovedi`, kde je aktivní Inzerenti + Editace).\n- **Nejednoznačný význam barevného štítku:** text jen říká „odlišují datum podle stavu nahlášení“ – přesný stav (vyřešeno/zamítnuto/ověřeno) není popsán, jen ikony fajfka vs zákaz.\n- **Agregace:** není jasné, zda `#0000001` je ID nabídky nebo ID nahlášení; počty 59 a 1 naznačují agregaci po nabídce.\n- Chybí neaktivní/prázdný stav, chování kliknutí na záznam (detail nahlášení?), a vysvětlení, kdo je `Lukáš Mára` / `Erik Ibolya` (uchazeč, který nahlásil, nebo admin, který vyřešil)."
 },
 {
  "id": "admin/inzerce/inzerce-zablokovat-nabidku",
  "app": "admin",
  "title": "Inzerce – Zablokovat nabídku",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-zablokovat-nabidku",
  "text": "- **Výsledek větve B:** dossier píše „Tato nabídka byla úspěšně zablokována bez možnosti odblokování (smazání).“; screenshot má `(smazaní) ?` (překlep a otazník navíc).\n- **Popisek „žluté potvrzení“:** na screenshotu je checkbox s oranžovým rámečkem a oranžovým textem (ne žluté pozadí) + oranžová výstražná ikona; obsahově shodné.\n- **Validace důvodu:** není vidět, zda je důvod povinný – na obr. 1 je tlačítko Pokračovat teal aktivní i s prázdnou textareou; není vyobrazen chybový stav.\n- **Chování Zpět:** není vyobrazeno, zda se vrací s zachovaným rozpracovaným důvodem nebo prázdný.\n- **Firma `xyz sro`** v oranžovém upozornění je zřejmě placeholder/mock; reálně se dosadí název firmy inzerenta.\n- Chybí navazující obrazovka `Inzerce – Odblokovat nabídku` (odkazovaná, není v batchi)."
 },
 {
  "id": "admin/inzerce/inzerce-odblokovat-nabidku",
  "app": "admin",
  "title": "Inzerce – Odblokovat nabídku",
  "book": "Inzerce",
  "url": "https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odblokovat-nabidku",
  "text": "- Text sám v úvodu uvádí, že okno se otevírá „z menu Možnosti“, ale přesný název položky menu není na této stránce (je na stránce Inzerce – Možnosti).\n- Text nazývá potvrzení „žluté“, na screenshotu je oranžový/amber label a checkbox (text i rámeček oranžové), po zaškrtnutí text ztmavne.\n- Není popsáno, co přesně dělá „přes systém odblokování“ uživatele (kdo žádá o odblokování a kde) – jen odkaz na tiket.\n- Není popsán audit/log ani zda se po odblokování mění jen stav nabídky nebo i něco dalšího."
 },
 {
  "id": "admin/ucetnictvi/objednavky-vypis-a-filtry",
  "app": "admin",
  "title": "Objednávky – Výpis a filtry",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-vypis-a-filtry",
  "text": "- **Chybějící screenshoty filtrů**: text vyjmenovává Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky a Promokód; screenshoty pokrývají jen Stát, Firma/IČO, Číslo promokódu, Datum od a Položky. Chybí rozcestník filtrů, Stav, Platební metoda a Datum do.\n- **Starší vs novější sada**: modaly filtrů jsou z 2026-11 (bez viditelného sidebaru z nové verze), výpis z 2026-12 (nová verze sidebaru). Nelze ověřit, zda se modaly v nové verzi změnily.\n- **Nekonzistentní screenshot filtru**: po aplikaci filtru „Zaplacená“ se počet objednávek nezměnil (125 698) a změnily se stavy karet; text přitom tvrdí „zúžený výsledek“.\n- Text uvádí „přepínač zobrazení, řazení a filtr“ – ikony na screenshotu nejsou textově popsány; předpoklad mřížka / A–Z / trychtýř.\n- Není popsán vzhled a chování nabídky při přepnutí zobrazení (seznam vs. karty) ani řazení.\n- Text „u specifických firem“ apod. patří k promokódům, ne sem."
 },
 {
  "id": "admin/ucetnictvi/objednavky-stavy",
  "app": "admin",
  "title": "Objednávky – Stavy",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-stavy",
  "text": "- Text u **Zaplacené** zmiňuje „možnost storna“, ale žádný screenshot storno neukazuje; nabídka Možností není na této stránce vyfocená (je na stránce Převystavení a dobropis a obsahuje dobropis/vrubopis/převystavení).\n- Detail objednávky na obr. 3/4 používá jiný formát čísla (CZ2030120234897) než obr. 1/2/5 (203012569) – ukázková data.\n- U obr. 4 (nezaplacený dobropis) je stav Zaplacená rozšířen o druhý štítek a nad objednávkou je navíc platební box s K úhradě; text to popisuje jen větou o červeném upozornění.\n- Formát „Dph 21 %“ vs „DPH 21 %“ kolísá mezi screenshoty.\n- Chybí popis, jak se stavy mění (kdo přepíná na Zaplacenou/Zrušenou, zda automaticky podle platby – viz stránka Výpis účtu – párování plateb)."
 },
 {
  "id": "admin/ucetnictvi/doklady",
  "app": "admin",
  "title": "Doklady",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/doklady",
  "text": "- Text „Okno dokladů: seznam dokladů s číslem, datem, částkou a stavem; odsud se otevírá detail dokladu a akce (převystavení, dobropis)“ vs. screenshot 1 = akční menu jednoho dokladu (Zobrazit/PDF/ISDOC) a žádný seznam s datem/částkou uvnitř modalu.\n- Text u hledání slibuje výsledky „s částkami a stavem“; screenshot výsledků nemá částky.\n- Screenshoty jsou ze starší iterace (2026-11): sidebar bez „Účetnictví“ a bez „Tikety/Promokody/Nastavení“, položka „Uživatelé“; detail objednávky v pozadí má jiné uspořádání (Firma/IČO/Stát místo Fakturační údaje) než novější screenshoty na stránce Objednávky – Stavy.\n- Chybí popis, co dělá „Zobrazit“ (náhled v modalu vs. nový tab) a zda se PDF/ISDOC generuje na serveru.\n- Není popsáno, na co vede klik na výsledek hledání a jak se chová prázdný výsledek.\n- Číslo objednávky v pozadí screenshotu 1 je oříznuté (`7030120236…`)."
 },
 {
  "id": "admin/ucetnictvi/prevystaveni-a-dobropis",
  "app": "admin",
  "title": "Převystavení a dobropis",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/prevystaveni-a-dobropis",
  "text": "- **Label primárního tlačítka** na dobropisovém formuláři je ve screenshotech 02/03/04 „Převystavit fakturu“, ale na stránce Výběr existujícího účtu (stejný formulář) je „Pokračovat“ – pravděpodobně vývojová nekonzistence; text stránky říká „tlačítko Převystavit fakturu aktivní“.\n- **Obr. 8** má alt „Dobropis – vyplněný účet“, ale zobrazuje prázdný účet a pole Email * s hláškou „Byl smazán účet musíš zadat email“; text „Stav: vybraný účet, banka a e-mail“ tomu neodpovídá.\n- **Částky v mock datech**: potvrzení dobropisu řeší 21 778,79 Kč (CLASSIC + 50 000 AB), výsledkové obrazovky ukazují K vrácení / K úhradě 49 608,79 Kč; v seznamu položek chybí „VIP PLUS“ apod. – ukázková data.\n- **Text „Co je vidět“ u dobropisu** říká „částky členství a ActiBonů, volba maximálního odpočtu, přepínač …, číslo účtu a kód banky“ – nesnižuje se o e-mail, který je na obr. 8.\n- **Vrubopis** je zmíněn jen v Možnostech; žádný formulář, validace ani výsledek nejsou na stránce.\n- **Vypnutý toggle** „Zároveň s dobropisem vrátíme vybranou částku“ není vyfocený (nevysvětleno, co se stane – jen snížení částky bez vrácení peněz).\n- Není vysvětlen rozdíl mezi „Vystavit dobropis“ a „Vystavit vrubopis“ z pohledu dokladů/DPH.\n- V textu „Go Pay“ vs. v UI „Go Pay“ (odkaz) a „Gopay“ (popis brány) – kolísá branding."
 },
 {
  "id": "admin/ucetnictvi/vyber-existujiciho-uctu",
  "app": "admin",
  "title": "Výběr existujícího účtu",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vyber-existujiciho-uctu",
  "text": "- Text nadpisu **„Seznam účtů“** u obr. 1 popisuje „co je vidět: číslo účtu, označení (FIO) a název banky u každého účtu“ – to je ale na obr. 3 (modal), obr. 1 je formulář s odkazem.\n- Text **„Vybraný účet: Co je vidět: číslo účtu, FIO a číslo/Kód banky (Komerční banka)“** míří zřejmě na řádky v modalu (dva účty, FIO a Komerční banka), ne na „vybraný účet“ v podobě formuláře (obr. 2).\n- Primární tlačítko formuláře je zde **„Pokračovat“**, na stránce Převystavení a dobropis (stejný formulář) **„Převystavit fakturu“** – nekonzistentní label mezi iterationmi.\n- Po výběru účtu z modalu se skrývá pole „Kód banky“ a checkbox „Uložit tento účet“ (na obr. 2 nejsou) – není dokumentováno, zda je to pravidlo.\n- Není popsáno, kde se existující účty spravují (odkud se plní seznam) ani zda jsou vázané na firmu/odběratele.\n- Chybí chování při prázdném seznamu účtů a validace vstupu."
 },
 {
  "id": "admin/ucetnictvi/vypis-uctu-transakce",
  "app": "admin",
  "title": "Výpis účtu – Transakce",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-transakce",
  "text": "- Text: „Záložky Příchozí, Odchozí a Ignorované, filtr a seznam transakcí.“ – ve skutečnosti jsou jen dvě hlavní záložky (Příchozí, Odchozí), Ignorované je podzáložka Příchozích a místo filtru je ikona **lupy** (hledání). Filtr není na screenshotu vidět.\n- Všechny čtyři screenshoty mají **shodná mock data** (Dobra firma, 9 999 Kč, 4 karty) bez ohledu na režim; nelze z nich poznat skutečné vizuální rozdíly mezi nespárovanou/spárovanou/ignorovanou kartou (např. jestli je u spárovaných zobrazena objednávka – detail je až na stránce Okna transakcí).\n- Text u Odchozích říká „vratky, dobropisy“ – screenshot ukazuje stejné karty jako příchozí (jen bez názvu účtu). Typ pohybu v detailu je mock „Okamžitá příchozí platba“.\n- Nahoře je přepínač státu Slovensko, ale sidebar obsahuje jen „Uživatelé“ (starší/kompaktnější verze menu než u objednávek).\n- Není popsáno chování tlačítka lupy (rozbalení pole? filtr?)."
 },
 {
  "id": "admin/ucetnictvi/vypis-uctu-okna-transakci",
  "app": "admin",
  "title": "Výpis účtu – Okna transakcí",
  "book": "Účetnictví",
  "url": "https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-okna-transakci",
  "text": "- Text u detailu uvádí méně polí, než je na screenshotu (chybí ID operace, ID pokynu, Reference plátce, Upřesnění, Zpráva pro příjem).\n- Text: „Přiřazení platby … potvrzení a tlačítka Zpět a Přiřadit“ – checkbox s nevratností je na screenshotu nezaškrtnutý, ale tlačítko Přiřadit je vizuálně aktivní; není jasné, zda je checkbox opravdu blokující validace.\n- Text: „Výsledek: … a informace, že objednávka byla označena jako zaplacena a služby spuštěny“ – odpovídá.\n- Všech 13 screenshotů používá stejná mock data (55 695 Kč, CZ2030120234897, Dobra firma, Creditas) bez ohledu na režim; u odchozí transakce je „Typ pohybu“ stále „Okamžitá příchozí platba“ – zjevně mock.\n- Text „Ignorování transakce … upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“ – screenshot říká „které vracíte nebo se jedná o převod prostředků ActiUnit“ (jiná formulace).\n- Některé screenshoty jsou z 2026-11 a ignorované z 2026-12 (v2) – drobná změna designu (tlačítko Obnovit).\n- Chybí informace o tom, zda lze spárování zrušit, a co se stane s objednávkou po obnovení transakce."
 },
 {
  "id": "admin/promokody/promokody-vypis",
  "app": "admin",
  "title": "Promokódy – Výpis",
  "book": "Promokódy",
  "url": "https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-vypis",
  "text": "- **Počty vs. karty:** záložky „Aktivní (4)“ a „Ukončené (4)“, ale zobrazeno je 6 karet; na obou screenshotech stejné.\n- **Typová nekonzistence:** karta `SKPROMO3000` 20 % „Jakýkoliv nákup“ má štítek **ActiBony** (karta 1), zatímco stejná karta č. 4 má štítek **Sleva**. Karta 5 `CZROBEX4000` 20 % má štítek Sleva. Pravděpodobně mock chyba.\n- Text: „Typ — štítek Sleva nebo ActiBony; u specifických firem označení firmy, u vlastních kódů Na míru s cenou (např. PREMIUM 500 000 AB / 350 000 Kč).“ – screenshot karty Na míru má hodnoty „PREMIUM, 500 000 AB“ a „350 000 Kč“ (čárka místo lomítka) + štítek Robex s.r.o + Na míru.\n- Starší design (2026-11, rok 2018 v datech, sidebar bez Tikety/Účetnictví/Nastavení, „Promo kody“ bez diakritiky) vs. novější stránky Tvorba/Detail (2026-11 také, ale s jiným formulářem).\n- Není popsáno, co dělá select země (jaké možnosti), ani zda existuje stránkování (na screenshotu není).\n- Klikatelnost karty není na screenshotu vizuálně zvýrazněná (text říká „Otevírá se kliknutím na kód ve výpisu“)."
 },
 {
  "id": "admin/promokody/promokody-detail-kodu",
  "app": "admin",
  "title": "Promokódy – Detail kódu",
  "book": "Promokódy",
  "url": "https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-detail-kodu",
  "text": "- Text uvádí typy promokódu „(Sleva %, ActiBony, Na míru)“ – screenshot detailu ukazuje jen variantu Sleva %; detaily pro ActiBony a Na míru nejsou na této stránce vyfocené (částečně je ukazují Potvrzovací okna).\n- Text u Možností u aktivního kódu: „Ukončit promokód“, screenshot potvrzuje.\n- V textu je slepenec „ZadáníPromokódy jsou immutable…“ – jde jen o chybu formátování, pravidlo je jasné.\n- Není popsán výsledek akce „Kopírovat promokód“ (toast?) ani přesný obsah seznamu „Využití promokódu“ (je na stránce Přidání firmy).\n- Není popsáno, zda ukončení kódu ovlivní již přidělené firmy nebo probíhající nákupy."
 },
 {
  "id": "admin/promokody/promokody-tvorba-kodu",
  "app": "admin",
  "title": "Promokódy – Tvorba kódu",
  "book": "Promokódy",
  "url": "https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-tvorba-kodu",
  "text": "- Text zmiňuje varianty ActiBony podmíněné nákupem a balíčkem AB a „Vybraná firma“ – na stránce nejsou screenshoty (details na Potvrzovacích oknech částečně ukazují podmínky).\n- Není popsáno, co se stane při odškrtnutí „Automaticky generovat název kodu“ (ruční název) – screenshoty mají vždy zaškrtnuto.\n- Není popsána validace vstupů (rozsahy %, počet dní, cena, datum > dnes, minimální/maximální hodnoty).\n- UI používá „kodu“ bez diakritiky v „Automaticky generovat název kodu“ / „Tvorba promo kodu“, ale jinde „kód“ – kosmetika.\n- Chybí výchozí hodnoty pro „Typ“ a „Země“ – z obrazovek nelze jednoznačně určit default."
 },
 {
  "id": "admin/promokody/promokody-rady-kodu",
  "app": "admin",
  "title": "Promokódy – Řady kódů",
  "book": "Promokódy",
  "url": "https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-rady-kodu",
  "text": "- **Rozpor se screenshoty potvrzovacích oken** (stránka Promokódy – Potvrzovací okna): screenshoty ukazují kódy `912-09-24-PS-AB-30000`, `912-09-24-PS-20%` a `912-09-24-PS-NM-Googleczechrepublik` – tedy před `AB`/`NM` je navíc `-PS-`. To neodpovídá formátu bez `PS` pro AB/NM (`...-AB-30000`, `...-NM-Google`). Možná je `PS` ve skutečnosti pole „promo sleva/slevový“ řady nebo jde o nekonzistenci mock dat.\n- **Rozpor s výpisem** (Promokódy – Výpis): karty ukazují kódy `SKPROMO3000`, `CZROBEX4000`, `SKPROMO5000` – zcela mimo dokumentovaný formát (pravděpodobně starší demo data).\n- Pojem „iso státu — číselné označení země (např. 912)“ je nejasný: 912 není ISO ani standardní numerický kód ČR/SK; není vysvětleno, odkud se číslo bere.\n- Chybí ošetření diakritiky/mezer v názvu firmy (screenshot `Googleczechrepublik` bez mezer a s malými písmeny vs. příklad `Google`).\n- Není popsáno, co se stane při kolizi kódu (stejný stát/měsíc/rok/typ/hodnota) a zda je řada unikátní."
 },
 {
  "id": "admin/promokody/promokody-potvrzovaci-okna",
  "app": "admin",
  "title": "Promokódy – Potvrzovací okna",
  "book": "Promokódy",
  "url": "https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-potvrzovaci-okna",
  "text": "- **Titulek modalu je „Detail kódu“** i pro potvrzení vytvoření a výsledek – mate s detailem existujícího kódu (stránka Promokódy – Detail kódu má stejný titulek).\n- **Kódy vs. Řady kódů:** screenshoty mají `912-09-24-PS-AB-30000` a `912-09-24-PS-NM-...` (s `-PS-`), dokumentovaný formát je `...-AB-30000` a `...-NM-Google` bez `PS`; u Slevy `912-09-24-PS-20%` sedí.\n- **Stejný kód pro různé podmínky:** všechny tři ActiBony varianty mají identický kód `912-09-24-PS-AB-30000` a obě slevové varianty `912-09-24-PS-20%` – mock nerespektuje podmínku v kódu.\n- Text u Nabídky na míru: „firma (Google Czech Republic)“ a „cena bez DPH 350 000 Kč“; screenshot: „Google Czech Republic a.s.“, IČO 569852143, název kódu `Googleczechrepublik` (bez mezer).\n- Text: „ActiBony nepodmíněně: podmínka Ne a červená poznámka…“ – screenshot poznámku zobrazuje spíš magenta/růžově; popis podmínky „Ne“ vs. formulář „Nepodmíněně“ vs. výpis „Nepodmíněný“ – tři různé labely téhož.\n- Chybí potvrzení pro kombinaci Nabídka na míru s Typem zaměstnavatele Vybraná firma? (zde je Firma vyplněná automaticky u Na míru) a pro ruční název kódu."
 },
 {
  "id": "admin/promokody/promokody-pridani-firmy",
  "app": "admin",
  "title": "Promokódy – Přidání firmy",
  "book": "Promokódy",
  "url": "https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-pridani-firmy",
  "text": "- **IČO firmy Amora**: v seznamu i v Nastavení `45273634`, v potvrzovacím modalu `27604977` (mock nekonzistence; v seznamu mají všechny firmy stejné IČO/DIČ).\n- **Tlačítko Pokračovat**: text tvrdí „Stav: IČO je vyplněné a tlačítko Pokračovat je aktivní“ (pro obr. 2), ale na obr. 1 je Pokračovat vykreslené stejně teal jako na obr. 2 – nelze vizuálně ověřit disabled stav.\n- **Hledání**: label je „Firma podle IČO“, ale obr. 3 ukazuje hledání podle začátku názvu („A“). Není popsán průběh po stisku Pokračovat s vyplněným IČO (zda rovnou najde firmu nebo přejde na seznam).\n- **Odkud se modal otevírá**: text to neříká přímo, jen „Přidání konkrétní firmy k promokódu… (v tvorbě kódu volba Vybraná firma)“; obr. 5 ukazuje kartu Nastavení.\n- Chybí popis validace neplatného/neexistujícího IČO a chování při více výsledcích.\n- Na obr. 5 je pole „Platnost do *“ zešedlé, ačkoli je povinné – nejasné, zda se aktivuje až po jiné volbě."
 },
 {
  "id": "admin/zpravy/zpravy-k-odeslani",
  "app": "admin",
  "title": "Zprávy k odeslání",
  "book": "Zprávy",
  "url": "https://bookstack.vpn.actijobs.com/books/zpravy/page/zpravy-k-odeslani",
  "text": "- Text: „tlačítko Odeslat je neaktivní“ (nezaškrtnuté potvrzení) vs. screenshot #4: Odeslat je teal stejně jako v #5 (disabled stav není vizuálně odlišený).\n- Počty: záložka „K odeslání (4)“, nad seznamem „125 698 zpráv“, na stránce 3 řádky, stránkování 1/3 – mock nekonzistence.\n- Potvrzení zobrazuje jen stát „Česká Republika“ a počty pro firmy/uchazeče; text neříká, jak se chovají další státy ani co znamená 10 235 / 63 254 vs. 125 698.\n- Text výslovně uvádí otevřený bod: **mazání/odvolání zprávy k odeslání před odesláním není dořešeno**; ve výpisu/ detailu není žádné tlačítko Smazat.\n- Ikona kopírování v hlavičce detailu není v textu vysvětlená (pravděpodobně kopie zprávy).\n- Není popsáno, zda výběr příjemců „Firma“/„Uchazeč“ ovlivní počty v potvrzení (screenshot potvrzuje oba najednou)."
 },
 {
  "id": "admin/zpravy/odeslane-zpravy",
  "app": "admin",
  "title": "Odeslané zprávy",
  "book": "Zprávy",
  "url": "https://bookstack.vpn.actijobs.com/books/zpravy/page/odeslane-zpravy",
  "text": "- **Počty**: záložka „Odeslané (4)“, „125 698 zpráv“, 6 řádků, stránkování 1/3 – mock nekonzistence.\n- **Ikony @ a ✉ v detailu**: nejsou v textu vysvětlené (pravděpodobně počet oslovených účtů vs. odeslaných e-mailů; hodnoty 300 / 1000 jsou shodné pro Firmy i Uchazeče).\n- **Datum v seznamu odeslaných** je bez popisku, kdežto u K odeslání je „Poslední úprava“ – drobný rozdíl.\n- **Filtr**: checkboxy jsou „Firmám“/„Uchazečům“, ale štítky v seznamu jsou „Uchazečům“/„Firmám“; není popsáno chování při zadání jen jednoho data nebo neplatného rozmezí.\n- Není popsáno, zda detail odeslané zprávy umožňuje něco dalšího (kopírovat, přeposlat) – na screenshotu jen ikona kopírování v hlavičce."
 },
 {
  "id": "admin/zpravy/nova-zprava",
  "app": "admin",
  "title": "Nová zpráva",
  "book": "Zprávy",
  "url": "https://bookstack.vpn.actijobs.com/books/zpravy/page/nova-zprava",
  "text": "- **Blok „Kód“ vs. „Promo kód“**: tato stránka (text i screenshoty #5/#6) uvádí blok **Kód**; stránka Editor zpráv uvádí a zobrazuje **Promo kód**. Pravděpodobně starší/novější verze editoru.\n- **Tlačítko Uložit vs. Hotovo**: zde „Uložit“, na stránce Editor zpráv „Hotovo“.\n- **Proměnné**: tato stránka je nezmiňuje; Editor zpráv ukazuje vkládání proměnných `@DatumOd`, `@DatumDo`.\n- Není popsána validace prázdného názvu při kliku na Vytvořit, chování × (neuložené změny) ani maximální počet bloků.\n- Screenshot #7 „Náhled“ má stále dole tlačítko „Uložit“ (ne Hotovo)."
 },
 {
  "id": "admin/zpravy/editor-zprav",
  "app": "admin",
  "title": "Editor zpráv",
  "book": "Zprávy",
  "url": "https://bookstack.vpn.actijobs.com/books/zpravy/page/editor-zprav",
  "text": "- **Lišta přidání bloku vs. existující bloky**: dole je tlačítko **Kód**, ale blok v editoru se jmenuje **Promo kód**; text stránky uvádí bloky „Text, Rich text, Seznam, Promo kód a Tlačítko“. Není vysvětleno, co blok Promo kód dělá (jaké pole obsahuje – na screenshotu prázdný).\n- **Hotovo vs. Uložit**: zde Hotovo, na stránce Nová zpráva Uložit.\n- **Kód vs. Promo kód**: Nová zpráva má blok Kód, Editor zpráv Promo kód.\n- Screenshot #1 má URL řádek? Ne (jen vzhled editoru); v sekci Smluvní dokumenty je vidět, že editor běží na `http://www.actijobs.cz`.\n- Text nepopisuje validace (povinný předmět, prázdné bloky) ani co se stane s neuloženými změnami při kliku ×."
 },
 {
  "id": "admin/nastaveni-O0t/smluvni-dokumenty-vypis-a-detail",
  "app": "admin",
  "title": "Smluvní dokumenty – Výpis a detail",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-vypis-a-detail",
  "text": "- **#15 výsledek**: „Česká Republika NL-BE“ – kód země neodpovídá zemi (mock chyba).\n- **Checkbox „Zobrazit dokument i v odpovědi uchazeče“**: je jen v prázdném formuláři #13, chybí ve vyplněném #14, přesto ho text zmiňuje právě u vyplněného; výchozí stav Typ klienta je v #13 (Firmy off, Uchazeči on) vs. #14 (Firmy on, Uchazeči off).\n- **#8 text**: „Tato země bylo úspěšně přidána“ (screenshot) vs. „Tato země byla úspěšně přidána“ (text).\n- **Detail neaktivní**: text „dokument má jen země, bez dalších překladů a verzí“ vs. screenshot se sekcemi Další překlady a Verze dokumentu (prázdné s ＋).\n- **Dva identické neaktivní dokumenty** „Obchodní podmínky pro zaměstnavatele / Švýcarsko“ v #1 (jeden bez chipů, druhý s DE-CH, FR-CH).\n- **Tykání vs. vykání** v modalech („smažeš“, „Potvrzuji“ vs. „přejete“).\n- Chybí popis, co přesně dělá „Aktivní/Neaktivní“ přechod (jak se dokument stane aktivním), a co dělá tlačítko „…“ u verze (viz stránka Verze).\n- Ikona diamantu u CS-CZ/DE-CH v chipu země není v tomto textu vysvětlená (vysvětluje ji Nápověda na stránce Verze: originální jazyková verze)."
 },
 {
  "id": "admin/nastaveni-O0t/smluvni-dokumenty-verze",
  "app": "admin",
  "title": "Smluvní dokumenty – Verze",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-verze",
  "text": "- **#6 titulek „Smazat verzi“** u výsledku vystavení („Tato verze byla úspěšně vystavena“) – zjevně starý modal.\n- **„Navyplněný jazyk“** v textu („stav překladu po doplnění“) je nejasný pojem; screenshot #23 „Překlad – navyplněný“ ukazuje prázdný náhled s „＋ Vytvořit dokument“. Pravděpodobně překlep (možná „nevyplněný“ / „napůl vyplněný“).\n- **Terminologie překladů**: text „Navázaný jazyk“, Nápověda „Provázaný jazyk z jiné země“, editor „automaticky převzatá z jazykové verze“.\n- **Tykání v modalech** („Opravdu si přejěš…“, „Vystavit můžeš…“, „Ukládáš úpravy…“) – na screenshotu je u „přejěš“ vidět překlep („přejěš“ místo „přeješ“).\n- **Tlačítko „…“ vs. lupa** v seznamu verzí: starší varianta má u řádku jen Vystavena lupu, novější „…“.\n- Text „Verze čekající na platnost: Výsledek: Tato verze byla úspěšně smazána…“ je v sylabu vět uvozen matoucně (výsledek je před popsáním oken).\n- Chybí popis, kdo a jak zakládá novou verzi (zda ＋ ihned vytvoří Verze N+1), a jak se počítá datum „od–do“ (validita verze)."
 },
 {
  "id": "admin/nastaveni-O0t/typy-dokumentu",
  "app": "admin",
  "title": "Typy dokumentu",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/typy-dokumentu",
  "text": "- **Kód jazyka**: formulář používá label **CZ-CS**, výpis i ostatní stránky **CS-CZ** (pravděpodobně překlep v UI).\n- **Jazyky**: výpis má chipy CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT, ale formulář edituje jen CZ-CS, SK-SK, EN-GB, DE-DE (EN-GB v chipové liště není, NL-BE/FR-BE/DE-AT ve formuláři nejsou) – vysvětleno jen částečně helperem o navázaných lokalizacích (DE-BE, DE-CH).\n- **Popis prázdného stavu v textu** omylem opakuje text přehledu místo „žádný typ dokumentu“.\n- **#15 gramatika**: „Toto typ dokumentu byl úspěšně smazán“.\n- **#10 „Opravdu si přejěš…“** (tykání, překlep).\n- Text u úpravy typu nepopisuje, co přesně znamená „…“ menu (na screenshotech Možnosti Editovat/Smazat) a zda lze měnit i přiřazení k dokumentům."
 },
 {
  "id": "admin/nastaveni-O0t/lokalizace",
  "app": "admin",
  "title": "Lokalizace",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/lokalizace",
  "text": "- **Label tlačítka přidání**: na výpisu „＋ Přidat jazyk“ (#1), v prázdném stavu „＋ Přidat lokalizaci“ (#2).\n- **Tlačítko „Vystavit“ v kroku Výběr typu** (#21, #23, #26) místo očekávaného „Pokračovat“ / „Přidat“ – pravděpodobně copy-paste chyba z verzí; v #22 (Originál) je správně „Pokračovat“.\n- **Text výsledku přidání**: #25 „Tento jazyk byl úspěšně přidán“ vs. #28 „Tato lokalizace byla úspěšně přidána“ (dva různé běhy / starší screenshot).\n- **Kód jazyka FR**: v #1 „FR - FR“ s mezerami, jinde „CS-CZ“/“DE-DE“ bez mezer; v kroku přidání jsou kódy také s mezerami („CS - CZ“, „DE - AT“).\n- **Počet kroků**: text popisuje průběh „výběr jazyka, navázání na originál a potvrzení vytvoření lokalizace“; screenshoty ukazují 9 očíslovaných kroků (dva různé průběhy – Originál a Navázaná přes různé validace).\n- **Důvod blokace odpublikování**: screenshot uvádí stát „Švýcarsko“, ale lokalizace je Deutsch DE-DE – může jít o mock data; není vysvětleno, jak se lokalizace přiřazuje ke státům (stránka Smluvní dokumenty – detail, sekce Země).\n- Text „Navyplněný“ se této stránky netýká; terminologie „Navázaná“ vs. „Provázaný jazyk“ na stránce Verze.\n- Chybí popis vyhledávání v seznamu lokalizací a co přesně znamená „Převést na originál“ pro existující originály (kolik originálů může být)."
 },
 {
  "id": "admin/nastaveni-O0t/staty-vypis",
  "app": "admin",
  "title": "Státy – Výpis",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vypis",
  "text": "- Na stránce chybí contact sheet; k dispozici je jen 1 screenshot, který je plně čitelný.\n- Není vyfocené, co se stane po kliknutí na **„＋ Přidat stát“** (dialog/pole) – ani text to nepopisuje.\n- Text ukazuje na stránky Státy – Bankovní údaje a Fakturační údaje, ale ne na samostatnou stránku „Státy – Formáty faktur / Sazby DPH / Platební metody / Měna“ (ty existují v knize Nastavení).\n- Chybí informace o pořadí/řazení států, počtu a tom, zda lze stát smazat (na výpisu žádná akce není)."
 },
 {
  "id": "admin/nastaveni-O0t/staty-detail-statu",
  "app": "admin",
  "title": "Státy – Detail státu",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-detail-statu",
  "text": "- **Výchozí jazyk pro ČR = Deutsch DE - CHF** ve screenshotu (mock hodnota; nesedí k České Republice).\n- Text v seznamu sekcí uvádí u Fakturačních údajů „přepínač Fakturace v režimu OSS (Slovenská DPH)“ – na screenshotu je u ČR zapnutý, na stránce Fakturační údaje je v jedné variantě vypnutý.\n- Text nepopisuje, zda sekce „API služby“ obsahuje i tlačítko tužky (na screenshotu není vidět) a jak se ukládají toggly (ihned vs. tlačítko Uložit – na screenshotu žádné Uložit není).\n- Chybí popis, co dělá ikona × u platebních metod (okamžité odebrání bez potvrzení?) a jak se metody přidávají (viz stránka Státy – Platební metody).\n- V mocku je u „Fakturační údaje ActiUnit“ tlačítko tužka i přes toggle OSS zvlášť."
 },
 {
  "id": "admin/nastaveni-O0t/staty-bankovni-udaje",
  "app": "admin",
  "title": "Státy – Bankovní údaje",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-bankovni-udaje",
  "text": "- **#11 porovnání účtů**: původní i nový účet mají shodné hodnoty (FIO, Jobs.cz, 2900480379/2010, stejný IBAN/SWIFT) – mock; není vidět, jak vypadá skutečně odlišný nový účet.\n- **#14 výsledek**: po aktualizaci tokenu se zobrazí „Bankovní účet byl změněn“ (ne „Token byl aktualizován“) – text to zmiňuje („stejné potvrzení po aktualizaci tokenu“).\n- **#4 ikona**: u chyby „účet je již používán“ je růžový kruh s ✓ (podobně jako u chyb), ne ✗ jako u neplatného tokenu.\n- Není popsáno, jaké banky lze v selectu Banka vybrat (na screenshotu jen FIO) ani jak se token získává.\n- Není popsáno, jak se z tokenu pozná název účtu / IBAN / SWIFT (mock hodnoty).\n- Není popsáno, zda lze bankovní údaje odebrat nebo změnit banku na jinou."
 },
 {
  "id": "admin/nastaveni-O0t/staty-fakturacni-udaje",
  "app": "admin",
  "title": "Státy – Fakturační údaje",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-fakturacni-udaje",
  "text": "- **#9 vs. #7/#8**: v potvrzení je město `Praha 6 - Dejvice` a DIČ `CZ27604797`, ale formulář ukazuje `Praha 5 - Smíchov` / `Praha 5 - Radlice` a DIČ `CZ Neuvedeno` / `CZ 27604745` – screenshoty jsou z různých běhů/mock dat.\n- **#2 bez tlačítek**: modal „Přidat fakturační údaje“ nemá viditelné potvrzovací tlačítko (na rozdíl od jiných modalů); není jasné, zda akci spouští jen ikona obnovení.\n- **#7/#8 popis „Přepínač Fakturace v režimu OSS (Slovenská DPH) je vypnutý/zapnutý“** sedí; na stránce Státy – Detail státu je ale OSS u ČR zobrazené jako zapnuté.\n- Text: „s volbami Ponechat a Vypnout“ sedí; u OSS vypnutí není vysvětleno, co se stane s existujícími více DIČ/městy.\n- Text u úpravy neříká, jak se přidává další DIČ/město (na screenshotu jen × pro odebrání).\n- Nadpisy „Stát“ jsou ve formuláři dva (select nahoře + readonly pole dole) – není vysvětlen rozdíl."
 },
 {
  "id": "admin/nastaveni-O0t/staty-formaty-faktur",
  "app": "admin",
  "title": "Státy – Formáty faktur",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-formaty-faktur",
  "text": "- Text: „zaškrtávací pole PDF a ISDOC“ vs. screenshot: **„.PDF“** (s tečkou) a **„ISDOC“**.\n- Chybí screenshot detailu státu se štítky a informace, zda musí být vybrán alespoň jeden formát, jaké jsou výchozí hodnoty a zda změna vyžaduje potvrzení.\n- Není popsáno, zda klik na ✕ ukládá, nebo ruší změny.\n- Není uvedeno, kdo přesně může dialog otevřít (jaká admin role)."
 },
 {
  "id": "admin/nastaveni-O0t/staty-mena",
  "app": "admin",
  "title": "Státy – Měna",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-mena",
  "text": "- Text nadpis „Výběr měny“ vs. titulek modalu na screenshotu **„Měny“**.\n- Není popsáno, co se stane po kliknutí na jiný řádek (zda se dialog rovnou zavře, nebo jen přesune fajfka) ani zda existuje potvrzení.\n- Chybí screenshot detailu státu s vybranou měnou a stav bez zvolené měny.\n- Text neuvádí, zda lze měnu vybrat i pro stát, který nemá žádnou lokalizaci apod."
 },
 {
  "id": "admin/nastaveni-O0t/staty-sazby-dph",
  "app": "admin",
  "title": "Státy – Sazby DPH",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-sazby-dph",
  "text": "- Chybí vyplněný stav, uložený výsledek, validace a chybové hlášky.\n- Není popsáno, co je „Digitální produkt“ věcně (jaká služba) a zda se sazba používá i jinde.\n- Není uvedeno, z koho detailu státu se dialog otevírá (jaké tlačítko/odkaz) a zda se hodnota zobrazuje v detailu státu.\n- Není jasné, kdo smí sazbu měnit (role admina)."
 },
 {
  "id": "admin/nastaveni-O0t/staty-platebni-metody",
  "app": "admin",
  "title": "Státy – Platební metody",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-platebni-metody",
  "text": "- Text: „přepínače u jednotlivých metod“ vs. screenshot: **checkboxy s fajfkou** (ne přepínače/toggle).\n- Interpunkce: text „Online bankovní převod – …“ (en dash) vs. screenshot „Online bankovní převod - …“ (hyphen).\n- Chybí stav po uložení, validace (min. 1 metoda), výchozí hodnoty pro nový stát.\n- Není ukázáno, jak se metody zobrazují v detailu státu ani jestli jsou specifické pro stát (název stránky „Státy – Platební metody“ naznačuje vazbu na stát)."
 },
 {
  "id": "admin/nastaveni-O0t/staty-api-sluzby",
  "app": "admin",
  "title": "Státy – API služby",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-api-sluzby",
  "text": "- Text: „s volbami Ponechat a Vypnout“ – screenshot potvrzuje.\n- Chybí screenshot **detailu státu** s přepínači všech 4 služeb (jak jsou uspořádané, jak vypadá zapnutý/vypnutý stav).\n- Zcela chybí průběh **zapnutí** API služby (potvrzení? hláška „Tato API služba byla úspěšně zapnuta“?).\n- Není popsáno, zda je vypnutí okamžité nebo s dopadem na běžící uživatele, ani oprávnění.\n- Otazník s mezerou „tuto službu ?“ je v UI screenshotů konzistentní (stejné i u jiných modals na této knize)."
 },
 {
  "id": "admin/nastaveni-O0t/staty-vychozi-jazyk",
  "app": "admin",
  "title": "Státy – Výchozí jazyk",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vychozi-jazyk",
  "text": "- Není popsáno, **jak** se v dialogu přepíná mezi globálním seznamem (obr. 1) a seznamem lokalizací pro Švýcarsko (obr. 2) – oba mají titulek „Jazyky“, obr. 1 má „Zpět“, obr. 2 „Zavřít“; chybí vysvětlení (jiný vstup? odkaz? přepínač?).\n- Text u výsledku píše „Výsledek: stejné potvrzení pro English (EN - GB)“ – myšleno výsledkový modál (obr. 6).\n- Text popisuje tlačítka potvrzení jako „Přidat“ i u existující státní lokalizace Deutsch (DE - CHF), což je mírně neintuitivní, ale screenshot to potvrzuje.\n- Dvojitá mezera „ke  státu“ na obr. 3 (drobnost).\n- Chybí chování pro „Zpět“ u globálního seznamu (odkud se tam uživatel dostal) a validace, zda je výchozí jazyk povinný."
 },
 {
  "id": "admin/nastaveni-O0t/banky-vypis",
  "app": "admin",
  "title": "Banky – Výpis",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-vypis",
  "text": "- Text: „menu Možnosti … Otevírá se kliknutím na řádek banky“ – screenshot seznamu má u řádků chevron „>“, samotné menu nad konkrétní bankou není vyfoceno (nelze potvrdit, zda se otevírá klikem kamkoli na řádek).\n- Select státu: nejsou vyfocené ostatní státy ani chování při jejich změně.\n- Otevřený dotaz ze zadání: **databáze bank – možná tahat z nějakého API?** (zdroj číselníku není rozhodnutý).\n- Chybí informace o oprávněních, stránkování, řazení či duplicitách bank.\n- „Logo napis“ je zjevně placeholder v hlavičce."
 },
 {
  "id": "admin/nastaveni-O0t/banky-pridani-banky",
  "app": "admin",
  "title": "Banky – Přidání banky",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-pridani-banky",
  "text": "- Label na obrázcích **„Kod banky“** (bez diakritiky) vs. text **„Kód banky“**.\n- Název banky: formulář **„Air bank“**, potvrzení **„Air Bank“** – text v odstavci říká „Air bank, 3030, AIRACZPP“ a potvrzení „Air Bank / 3030 / AIRACZPP“, takže text obě varianty věrně přebírá; nejde vysvětleno, zda systém mění velikost písmen.\n- Tlačítko výsledku **„Ok“** vs. **„OK“** na jiných stránkách (Výchozí jazyk, API služby, Měny).\n- Chybí validace (prázdná pole, formát kódu/SWIFT, duplicita) a chování tlačítka **Zrušit** / **✕** (zda se rovnou zavře).\n- Není vyfocený návrat do seznamu bank s novou bankou."
 },
 {
  "id": "admin/nastaveni-O0t/banky-uprava-banky",
  "app": "admin",
  "title": "Banky – Úprava banky",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-uprava-banky",
  "text": "- Název banky: formulář **„Nova Bank“** vs. potvrzení **„Nova bank“**; text v odstavci „Nova Bank“ a v potvrzení „Nova bank“ – přebírá obě varianty (mock nekonzistence).\n- Label **„Kod banky“** na screenshotech vs. **„Kód banky“** v textu.\n- V potvrzení má název banky **vínovou/růžovou barvu** (jinde v potvrzení přidání banky je tmavý) – není vysvětleno, zda jde o zvýraznění změny, nebo mock chybu.\n- Formulace „Opravdu si přejete **přidat úpravu** údajů banky ?“ je gramaticky zvláštní (šablona po přidání).\n- Tlačítko **„Ok“** vs. „OK“ jinde.\n- Chybí validace, chybové stavy a screenshot návratu do seznamu po uložení.\n- V seznamu souvisejících odkazů je dvakrát „Banky – Výpis“ (duplicita v původní stránce)."
 },
 {
  "id": "admin/nastaveni-O0t/banky-smazani-banky",
  "app": "admin",
  "title": "Banky – Smazání banky",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-smazani-banky",
  "text": "- Výsledkový modál má titulek **„Úprava banky“**, přestože jde o smazání (pravděpodobně zkopírovaná šablona z úpravy banky).\n- Hláška **„Úprava údajů banky byla smazána“** je textově nekonzistentní (správně „Banka byla smazána“); text stránky ji ale cituje stejně.\n- Název banky je v potvrzení i výsledku **„Air bank“** (malé b), zatímco v seznamu bank je **„Air Bank“**.\n- Tlačítko **„Ok“** vs. „OK“ jinde.\n- Chybí chování při **Zpět**, chybové stavy (vazby banky) a screenshot seznamu po smazání.\n- Text: „Výsledek: potvrzení smazání s hláškou…“ – nejde o potvrzení, ale o výsledkový modál (terminologie)."
 },
 {
  "id": "admin/nastaveni-O0t/meny-vypis",
  "app": "admin",
  "title": "Měny – Výpis",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-vypis",
  "text": "- Screenshoty výpisu měn **nezachycují select státu**, i když text říká „číselník měn pro daný stát“ (na rozdíl od Bank – Výpis, kde select státu je). Není jasné, zda výpis měn je per stát, nebo globální.\n- V rozcestníku má položka **Měny** popis **„Název, Kód, SWIFT“** – měny SWIFT nemají; pravděpodobně zkopírováno z Bank.\n- Otevřený dotaz ze zadání: **databáze měn – možná tahat z API?**\n- Chybí oprávnění, řazení, duplicity, chování při pokusu přidat již existující měnu.\n- Screenshoty jsou oříznuté (bez top baru/sidebaru) – nelze ověřit, zda je sidebar stejný jako u Bank."
 },
 {
  "id": "admin/nastaveni-O0t/meny-pridani-meny",
  "app": "admin",
  "title": "Měny – Přidání měny",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-pridani-meny",
  "text": "- Text nadpis „Výběr měny“ vs. titulek modalu **„Měny“**.\n- Text tvrdí „potvrzení se nezobrazuje“ a „výběrem řádku se měna přidá ihned“ – screenshot zachycuje jen otevřený seznam, samotný klik a výsledek nejsou vyfocené.\n- Není vysvětleno, jak se modál chová u již přidané měny (skrytá/disabled/duplicita).\n- Není uvedeno, zda je přidání měny vázané na zvolený stát (na modalu není select státu)."
 },
 {
  "id": "admin/nastaveni-O0t/meny-smazani-meny",
  "app": "admin",
  "title": "Měny – Smazání měny",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-smazani-meny",
  "text": "- Není vysvětleno, **kdy** se zobrazí chybový modál místo potvrzovacího – na prvních dvou screenshotech je stejná měna (Česká koruna CZK) jednou ne-smazatelná (obr. 1) a podruhé v potvrzovacím dialogu (obr. 2). Jde o dva různé scénáře (státy ji používají / nepoužívají), ale není řečeno, zda se využití kontroluje před potvrzením, nebo až po něm.\n- Tlačítka potvrzení jsou **Zrušit / Smazat** (měny) vs. **Zpět / Smazat** (banky) – nejednotné pojmenování.\n- Chybí chování po **OK** u chyby (jen zavření) a screenshot výpisu po smazání.\n- Není popsáno, zda blokaci smazání způsobují jen státy (v textu ano), nebo i měnové kurzy."
 },
 {
  "id": "admin/nastaveni-O0t/menove-kurzy-vypis",
  "app": "admin",
  "title": "Měnové kurzy – Výpis",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-vypis",
  "text": "- Screenshot neobsahuje levé menu ani topbar, nelze z něj potvrdit aktivní položku menu ani admin shell (na rozdíl od jiných admin stránek).\n- Není vyobrazeno, jak se otevírá úprava kurzu (klik na řádek vs. tlačítko tužka) – text jen odkazuje na stránku „Měnové kurzy – Úprava kurzu“.\n- Není popsáno, jak funguje přepínač měny v hlavičce (dropdown seznam měn) – je vidět jen chevron.\n- Text uvádí zdroj „uměle dopočítané“, screenshot „Uměle dopočítáno“; jde jen o jiný tvar slova.\n- Není vysvětleno, proč má HUF 0,065 (jiné měřítko) a jak se počítá „uměle dopočítaný“ kurz."
 },
 {
  "id": "admin/nastaveni-O0t/menove-kurzy-uprava-kurzu",
  "app": "admin",
  "title": "Měnové kurzy – Úprava kurzu",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-uprava-kurzu",
  "text": "- Text varování: „ručně upravený kurz bude při nejbližší aktualizaci přepsán přes API“ vs. screenshot: „Pokud editujete kurz bude při nejbližším updatu přepsán přes API“ (jiná formulace, navíc gramatická chyba „Pokud editujete“).\n- Chybí screenshot vstupní editace kurzu před potvrzením (odkud se dialog otevírá – z výpisu klikem na řádek? tlačítkem?).\n- Není popsána validace vstupní hodnoty ani chování při nečíselném zadání.\n- Není jasné, zda pole `24,50` v potvrzovacím dialogu je editable (vypadá jako input), nebo jen read-only zobrazení hodnoty.\n- Není vysvětleno, co přesně znamená „Zpět“ ve výsledkovém okně (na screenshotu výsledek `OK` nemá Zpět)."
 },
 {
  "id": "admin/nastaveni-O0t/profese",
  "app": "admin",
  "title": "Profese",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese",
  "text": "- Žádné screenshoty – veškeré vizuální detaily modulu je nutné číst z navazujících stránek.\n- Text zmiňuje „kartu Profese“ na rozcestníku Datové zdroje, ale vzhled karty ani rozcestníku zde není doložen.\n- Všeobecné poznámky o překlepech (`třetí úroveń`, `Uprava názvu`) a skrytých textech ukazují, že mockupy nejsou finální; je potřeba je brát jako zdroj stavu, nikoli arbitrární design.\n- Odkaz `Nastavení – Datové zdroje` je v seznamu Související uveden dvakrát (duplicita)."
 },
 {
  "id": "admin/nastaveni-O0t/profese-vypis-a-hierarchie",
  "app": "admin",
  "title": "Profese – Výpis a hierarchie",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vypis-a-hierarchie",
  "text": "- **Copy-paste chyby v datech mockupu (obr. 2):** popisky příkladů u podkategorií `Ekonomicko-administrativní práce` (Osobní bankéř…), `Management v administrativě` (Řidič autobusu…) a `Organizačně-administrativní práce` (Hutník, Kovář…) jsou zřejmě převzaté z jiných kategorií 1. úrovně; text to nezmiňuje.\n- Text zmiňuje název mockupu „Výpis - třetí úroveń“ s překlepem, na screenshotu ale žádný takový nadpis není (jen breadcrumb `Profese`).\n- Text uvádí, že prázdný stav používá tykání `Přidej`, jinde je `Přidat` – na screenshotu potvrzeno (`Přidej…` vs `+ Přidat položku`).\n- Není vysvětlena funkce ikony lupy u každého řádku (otevře detail? filtruje? hledá?).\n- Není vyobrazeno UI pro `Řazení` (drag&drop, modal, režim?) ani pro přepínač země (seznam zemí).\n- Není vyobrazen průběh vyhledávání (co se stane při nenalazení) ani chování `Skrýt nepublikované` na datech (všechny viditelné položky vypadají publikovaně).\n- V mockupu je vybrána země `Slovensko`, ale všechny názvy jsou česky – datová nekonzistence mockupu.\n- Odlišné zobrazení ikon: kategorie mají teal outline složku, profese tmavou outline osobu."
 },
 {
  "id": "admin/nastaveni-O0t/profese-uprava-nazvu",
  "app": "admin",
  "title": "Profese – Úprava názvu",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-uprava-nazvu",
  "text": "- Není jasné, zda je EN povinné: prázdné pole je růžově zvýrazněné jako povinné, ale v dialogu není žádná vysvětlující hláška ani chybový stav při pokusu o uložení.\n- Chybí screenshot výsledku uložení (success modal / návrat do detailu) a chování při nevalidním vstupu.\n- Dialog nemá samostatný nadpis s názvem upravované entity (jen typ: profese/kategorie) – není vidět, které profesi/kategorii přesně měním (uživatel to pozná jen podle předvyplněných hodnot).\n- Název mockupu „Okno - Uprava názvu“ bez diakritiky (vada mockupu, ne produktu).\n- Není popsáno omezení délky ani znakové sady polí."
 },
 {
  "id": "admin/nastaveni-O0t/profese-detail-profese-a-aliasy",
  "app": "admin",
  "title": "Profese – Detail profese a aliasy",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-profese-a-aliasy",
  "text": "- **Rozpor názvu:** hlavička detailu a první dvě obrazovky aliasů používají `Dělník ve výrobě`, formulář/souhrn/potvrzení používají `Dělník`.\n- **Překlep v potvrzení:** `Tyto aliasy by k profesi \"Dělník\" úspěšně uloženy` (chybí „ly“ ve slově „byly“).\n- Text zmiňuje skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech – na žádném obrázku nejsou; v exportu se nezobrazují.\n- Není zdokumentováno, jak přesně se dialog aliasů otevírá (tlačítko `+` v sekci Aliasy na screenshotu vyplněného detailu není vidět – je vidět jen u prázdného stavu; u vyplněného jsou tam čipy, takže `+` pravděpodobně mizí nebo je jinde).\n- Není vysvětlen rozdíl mezi `Specifické vazby` a `Skryté vazby` (business význam, kde se skryté vazby používají).\n- Není vyobrazen dialog pro přidání vazeb (rodič/potomek) ani důsledek odebrání `×` (okamžité vs. s potvrzením).\n- Není popsáno, zda lze aliasy zadat i pro SK (v ukázce chybí) a jak se řeší duplicity.\n- Chybí chování při neuložení / chybové hlášky."
 },
 {
  "id": "admin/nastaveni-O0t/profese-detail-kategorie",
  "app": "admin",
  "title": "Profese – Detail kategorie",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-kategorie",
  "text": "- Dialog má název v jednotném čísle `Výběr popisku kategorie`, sekce detailu `Popisek kategorie` (text to sám uvádí jako poznámku).\n- V dialogu se míchají kategorie (složka) a profese (osoba) – text potvrzuje, účel mixu není vysvětlen (pravděpodobně výběr „popisků“ = reprezentativních položek kategorie).\n- Dialog je otevřený pro kategorii `Doprava`, ale detail na screenshotu je `Bankovnictví` – mock data nesouvisí.\n- Není vysvětleno, co dělá toggle `Hlavní kategorie` (zda odznačení z kategorie udělá podkategorii, nebo jen příznak) a zda řádek `Hlavní kategorie` je vždy přítomný.\n- Text říká, že kategorie se přidávají jako hlavní kategorie, ale karta `Potomci` má tlačítko `+` se složkou (přidání podkategorie) – není popsán postup, jak se podkategorie vytvoří/zařadí.\n- Není vyobrazen výsledek po `Hotovo` v dialogu popisků (jak vypadá naplněná sekce – odpovídá stavu A).\n- Chybí validace (max počet popisků, povinnost) a chování při odznačení/odebrání."
 },
 {
  "id": "admin/nastaveni-O0t/profese-pridani-profese-nebo-kategorie",
  "app": "admin",
  "title": "Profese – Přidání profese nebo kategorie",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-pridani-profese-nebo-kategorie",
  "text": "- Názvy dialogů: tlačítko `Přidat položku` (jednotné číslo), dialog `Přidat položky` (množné), formuláře `Přidat profesi`/`Přidat kategorii`. Text na tuto nekonzistenci sám upozorňuje.\n- V potvrzení je mezera před otazníkem (`... ?`), stejně jako v potvrzení výsledku.\n- Výsledek u profese používá singulár `Tato profese byla úspěšně přidána…` i když lze přidat více profesí najednou – jak text vypadá pro více položek, není jasné (u kategorií je plurál `Tyto kategorie byly…`).\n- Není vyobrazen validační stav prázdného pole ani duplicit; není jasné, zda prázdná odrážka na konci je jen vizuální chování textarea a při uložení se ignoruje (v ukázce zůstává).\n- Není popsáno, jak se zadává název v jiných jazycích při vytvoření (pravděpodobně jen CS, ostatní `Nevyplněno` v detailu).\n- Skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech, v exportu nejsou."
 },
 {
  "id": "admin/nastaveni-O0t/profese-publikace-odpublikace-a-zamek",
  "app": "admin",
  "title": "Profese – Publikace, odpublikace a zámek",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-publikace-odpublikace-a-zamek",
  "text": "- **Překlepy potvrzené screenshoty:** `Zároven byly zahrnuty všichni potomci` (má být „Zároveň“); u odpublikace je tlačítko `Publikovat` místo `Odpublikovat`; výsledek odemknutí profese má titulek `Zamknout profese`; výsledek odemknutí kategorie má titulek `Odemknout profese` (místo kategorie).\n- Text popisuje varování/akci `Odpublikovat` v potvrzení, ale screenshot má `Publikovat` – text sám překlep přiznává v Poznámkách.\n- Chybí chování při odškrtnutí checkboxu `Zahrnout v této operaci všechny potomky` – výsledkový text `Zároven byly zahrnuty všichni potomci` je zobrazen jen se zaškrtnutým polem; text říká, že se vždy zobrazí informace o zahrnutí potomků. Není vyobrazen výsledek bez potomků.\n- Počet potomků `(176)` je ve všech mock uplech stejný bez ohledu na entitu (Dělník vs Bankovnictví) – mock data.\n- `Defaultní stav`: v obr. 17 je oko šedé a zámek šedý odemčený; není popsáno, zda je default stav vždy „Nepublikováno – Odemčeno“ s disabled akcemi, nebo samostatný pátý stav (legenda ho uvádí jako samostatný řádek).\n- V zamčeném stavu zůstává tužka (úprava) aktivní teal – není jasné, zda zámek blokuje jen publikaci, nebo má blokovat i editaci.\n- Není vysvětleno, kdo/co zámek chrání (jiný admin? API? import?).\n- Není popsáno, zda publikace vyžaduje vyplněné všechny povinné překlady (default stav to naznačuje, ale pravidlo není explicitní)."
 },
 {
  "id": "admin/nastaveni-O0t/profese-vybery-kategorii-a-profesi",
  "app": "admin",
  "title": "Profese – Výběry kategorií a profesí",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-vybery-kategorii-a-profesi",
  "text": "- Text používá názvy `Výběr kategorie` / `Výběr profese`, ale titulky dialogů na screenshotech jsou jen `Kategorie` a `Profese`.\n- Počet vybraných položek: text říká „Počet vybraných kategorií se zobrazuje v odznaku u názvu dialogu“. U vybrané kategorie je odznak `1`; u vybrané profese (obr. 7) žádný odznak není – buď se odznak týká jen kategorií (jak text říká), nebo jde o nekonzistenci.\n- Význam počtů v závorkách: text říká „počet položek v dané kategorii“, ale všechny kategorie i mezilehlé profese mají `(75)` a až nejnižší profese mají `(7)/(0)/(9)` – může jít o počet inzerátů/zařazení, není vysvětleno.\n- Placeholder `Např. Řidič, Programátor, Hutnictví ...` je v dialogu `Kategorie` (kategorie podle něj vypadají jako profese) – text to sám vytýká.\n- V dialogu Kategorie chybí na 1. úrovni `Zpět`, na 2. úrovni je – text přiznává jako nekonzistenci.\n- Text `Znalost cizých jazyků` (překlep) je v podkladech, v exportu dialogu se nezobrazuje.\n- Není vyobrazeno, zda `Hotovo` v dialogu Kategorie ukládá rovnou do detailu (pravděpodobně) a zda více vybraných kategorií najednou (odznak >1) je možné.\n- Růžový podtitulek `Depař` u `Dozorčí přepravy/depa` není vysvětlen (možná štítek/upozornění).\n- Není popsáno, co lze vybrat v dialogu Profese na 1. úrovni (jen vnoření, nebo i checkbox u něčeho)."
 },
 {
  "id": "admin/nastaveni-O0t/seznamy",
  "app": "admin",
  "title": "Seznamy",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/seznamy",
  "text": "- Zcela chybí zadání: nevíme, jaké seznamy, jaké obrazovky, žádná pravidla ani vazby.\n- Není jasné, zda jde o skutečnou produktovou stránku, nebo jen pomocný rozcestník v dokumentaci.\n- Chybí obrázek – nelze nic vizuálního modelovat."
 },
 {
  "id": "admin/nastaveni-O0t/firmy",
  "app": "admin",
  "title": "Firmy",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/firmy",
  "text": "- Žádný screenshot – vzhled rozcestníku Firmy není zdokumentován.\n- Chybí stránka `Obory činností` v tomto batchi (odkaz existuje, obsah neznámý).\n- Sekce `Typy zaměstnavatele` je neúplná (čeká na zadání).\n- Není jasné, zda je `Firmy` skutečná obrazovka v aplikaci, nebo jen kapitola/rozcestník v dokumentaci."
 },
 {
  "id": "admin/nastaveni-O0t/pravni-formy",
  "app": "admin",
  "title": "Právní formy",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/pravni-formy",
  "text": "- **Překlepy v potvrzeních:** `prání formu` místo `právní formu` (přidání, úprava, smazání); u úpravy a smazání navíc mezera před `?`; text je sám zmiňuje.\n- **Název mockupu:** `Okna - Úpráva právní formy` (správně Úprava) – vada mockupu.\n- **Tlačítko `Smazat` je aktivní i bez zaškrtnutí pole** – text to uvádí jako poznámku; zda je akce reálně povolená/blokovaná, není na screenshotu vidět (tlačítko je červené v obou stavech).\n- **Patička výsledků:** po úspěšném přidání, úpravě i smazání je v patce `Zpět` a `Uložit` místo `Ok`/`Zavřít` – text to uvádí jako vadu. Není jasné, co `Zpět` ve výsledku dělá (vrací na formulář s daty?).\n- V podkladech je `zároveń` místo `zároveň` (v exportu se nezobrazuje).\n- Breadcrumb používá singular `Právní forma`, nadpis stránky/knihy `Právní formy`, tlačítko `+ Přidat položku` (obecné, ne `+ Přidat právní formu`).\n- Není vyobrazena validace povinných polí (hvězdičky) ani chybové hlášky; nejsou zobrazeny jiné země než `Česká Republika`.\n- Není vysvětleno, zda je číslo právní formy unikátní klíč a zda ho lze při úpravě měnit (v ukázce beze změny).\n- Není popsán formát zkratek (`s.r.o; s r o` – středník, mezery; po úpravě `s.r.o.`).\n- Vizuální rozdíl proti modulu Profese: tlačítko `+ Přidat položku` je pod kartou (zde), v Profesích uvnitř karty; potvrzovací dialogy nemají checkbox potomků.\n- Text zmiňuje „V levém menu je Učetnictví bez diakritiky a Promo kódy“ – na screenshotu potvrzeno `Učetnictví`."
 },
 {
  "id": "admin/nastaveni-O0t/obory-cinnosti",
  "app": "admin",
  "title": "Obory činností",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/obory-cinnosti",
  "text": "- **Nejasný význam dialogu `Kategorie`:** text ho popisuje jako „Výběr kategorie“ otevíraný (pravděpodobně) z `+ Přidat položku`, ale obsahuje profese v placeholderu (`Řidič, Programátor, Hutnictví`) a seznam připomíná kategorie/profese, ne obory činností. Jak přesně výběr kategorie vytvoří nový obor činnosti (a co se stane po `Hotovo`) není na screenshotu doloženo – chybí výsledkový stav přidání.\n- **Terminologie:** prázdný stav říká `kategorie firem`, jinde `obor činnosti`/`kategorie`; titulek výsledku úpravy `Uprava názvu profilu` (bez diakritiky, „profilu“).\n- **Překlepy v UI:** `tutento`, `zaroveń`, chybějící čárka za „kategorii“, mezera před `?` (`…činnosti ?`), `Učetnictví` v levém menu.\n- **Aktivní tlačítko `Smazat` bez zaškrtnutí:** dokumentace tvrdí, že tlačítko je aktivní i bez zaškrtnutí; screenshoty ukazují stejnou růžovou barvu v obou stavech, ale není doloženo, zda klik skutečně smaže, nebo jen zobrazí chybu.\n- **Chybí:** chybový stav validace prázdného `Nový název`, ošetření duplicitního názvu, výsledek přidání položky, vyhledávání výsledky v dialogu Kategorie, stránkování dlouhého seznamu (jen scroll).\n- **Menší rozpor v obsahu menu:** starší screenshoty jiných admin stránek neuvádějí `Zprávy`/`Služby`; zde (a v `Levé menu – finální podoba`) menu obsahuje Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, Nastavení."
 },
 {
  "id": "admin/nastaveni-O0t/nabidky",
  "app": "admin",
  "title": "Nabídky",
  "book": "Nastavení",
  "url": "https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/nabidky",
  "text": "- Zcela chybí zadání, obrazovky, pravidla, vazby na konkrétní pole nabídky v Business/Admin.\n- Text je zplácaný bez mezer (`benefity.Stav: čeká na zadání.Souvisí: …`) – jen důkaz raného placeholderu.\n- Není jasné, zda jde o jeden číselník „Nabídky“, nebo o sadu číselníků pro vlastnosti nabídek (podobně jako Profese/Seznamy)."
 },
 {
  "id": "admin/sluzby/clenstvi",
  "app": "admin",
  "title": "Členství",
  "book": "Služby",
  "url": "https://bookstack.vpn.actijobs.com/books/sluzby/page/clenstvi",
  "text": "- Chybí veškeré obrazovky, pole, pravidla i vztah k ActiBonům a Ceníkům.\n- Nejasné, zda „Členství – chybí podklad 02. - Detail - Členství“ v otevřených bodech patří k tomuto modulu Služby, nebo k detailu inzerenta."
 },
 {
  "id": "admin/sluzby/actibony",
  "app": "admin",
  "title": "ActiBony",
  "book": "Služby",
  "url": "https://bookstack.vpn.actijobs.com/books/sluzby/page/actibony",
  "text": "- Zcela chybí UI, formuláře, pravidla výpočtu a vztah k peněženkám/inzerentům.\n- V dokumentaci je zmínka, že `Peněženka` byla přejmenována na `ActiBony` (viz otevřené body – zastaralé zadání 6.3), ale tato stránka to nerozvádí."
 },
 {
  "id": "admin/sluzby/typy-inzerci",
  "app": "admin",
  "title": "Typy inzercí",
  "book": "Služby",
  "url": "https://bookstack.vpn.actijobs.com/books/sluzby/page/typy-inzerci",
  "text": "- Zcela chybí UI, výčet typů, jejich vlastnosti, validace, vazby na ceníky a inzerci.\n- Není jasný rozdíl mezi stránkou `Typy inzercí` a `Inzerce` („Inzerce – nastavení inzerce – pravidla, druhy a parametry inzerce“)."
 },
 {
  "id": "admin/sluzby/ceniky",
  "app": "admin",
  "title": "Ceníky",
  "book": "Služby",
  "url": "https://bookstack.vpn.actijobs.com/books/sluzby/page/ceniky",
  "text": "- Zcela chybí UI, struktura ceníků, měny, DPH, platnost, vazby na typy inzercí/členství.\n- Není jasné, zda jde o jeden globální ceník, nebo ceníky podle zemí/typů."
 },
 {
  "id": "admin/sluzby/inzerce",
  "app": "admin",
  "title": "Inzerce",
  "book": "Služby",
  "url": "https://bookstack.vpn.actijobs.com/books/sluzby/page/inzerce",
  "text": "- Zcela chybí UI, výčet parametrů, pravidel a druhů.\n- Možný překryv s `Typy inzercí` a s kapitolou `Nastavení – Datové zdroje → Nabídky` (vlastnosti nabídek); vztah není vysvětlen.\n- Záměna názvu `Inzerce` (Služby vs kniha Inzerce v adminu)."
 },
 {
  "id": "admin/navigace-adminu/leve-menu-finalni-podoba",
  "app": "admin",
  "title": "Levé menu – finální podoba",
  "book": "Navigace adminu",
  "url": "https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/leve-menu-finalni-podoba",
  "text": "- V levém menu je `Učetnictví` bez diakritiky (správně „Účetnictví“).\n- Položka je `Promo kódy`, modul se jinde jmenuje `Promokódy` – sjednotit.\n- Názvy v rozcestnících vs kapitolách knihy Nastavení: `Kurzy` vs `Měnové kurzy`, `Smluvní dokumenty` vs `Dokumenty`, `Profese a kategorie` vs `Profese`, chybějící kapitola pro `Hostované služby (CRON)`.\n- Chybí dle dokumentace: hover stav, klávesová navigace, responzivita, viditelnost podle rolí, ikony/badge (nejsou v podkladech).\n- V některých starších screenech (např. admin/inzerce) menu obsahovalo jen 8 položek + `Uživatelé` dole; tato finální verze má 10 položek včetně `Zprávy` a `Služby` a bez `Uživatelé`."
 },
 {
  "id": "admin/navigace-adminu/rozcestnik-nastaveni",
  "app": "admin",
  "title": "Rozcestník Nastavení",
  "book": "Navigace adminu",
  "url": "https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-nastaveni",
  "text": "- **Banky a Měny mají stejný popis `Název, Kód, SWIFT`** – SWIFT patří bankám, ne měnám (text to označuje za chybu).\n- **Hostované služby (CRON)** mají v popisu placeholder `Něco, Něco atp.` a v knize Nastavení pro ně zatím není kapitola (viz Otevřené body).\n- **Kurzy vs Měnové kurzy** – sjednotit název s kapitolou v knize Nastavení.\n- **Smluvní dokumenty** – karta odpovídá kapitole `Dokumenty` (obsahuje stránky Smluvní dokumenty, Smluvní dokumenty – Verze, Typy dokumentu); zvážit sjednocení názvu.\n- Chybí prázdný nebo chybový stav rozcestníku; v podkladech je jen plný seznam.\n- Chybí hover stav karet a responzivní chování."
 },
 {
  "id": "admin/navigace-adminu/rozcestnik-datove-zdroje",
  "app": "admin",
  "title": "Rozcestník Datové zdroje",
  "book": "Navigace adminu",
  "url": "https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-datove-zdroje",
  "text": "- V popisu karty je `Nazev` bez diakritiky (správně `Název`) – potvrzeno screenshotem.\n- Karta `Profese a kategorie` odpovídá kapitole `Profese` v knize Nastavení; sjednotit název.\n- Skupina `Firmy` je v rozcestníku jen vizuální oddělovač, v knize Nastavení jde o stránku `Firmy` v kapitole Datové zdroje – nejednotné.\n- Není doložen prázdný/chybový stav ani hover stav karet.\n- Text kapitoly `Datové zdroje` v otevřených bodech zmiňuje stránky Profese, Seznamy, Firmy a Nabídky, zatímco rozcestník ukazuje jen Profese a kategorie / Firmy (Právní formy, Obory činností) – mapa stránek knihy vs karet rozcestníku si plně neodpovídá."
 },
 {
  "id": "business/registrace/registrace",
  "app": "business",
  "title": "Registrace",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/registrace",
  "text": "- Chybí screenshot i přesný popis layoutu (hlavička, patička, pole, labely, tlačítko, chybové hlášky).\n- Není uvedeno, zda je odkaz zasílán okamžitě, jeho platnost ani co se stane při opakované registraci stejného e-mailu.\n- Není popsáno, zda formulář obsahuje potvrzení hesla, captcha, výběr jazyka apod.\n- Není doloženo, kam přesně vede odkaz z e-mailu (zda na `vyplneni-statu-a-ica`)."
 },
 {
  "id": "business/registrace/vyplneni-statu-a-ica",
  "app": "business",
  "title": "Vyplnění státu a iča",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/vyplneni-statu-a-ica",
  "text": "- **Text vs. obrázek 2 (modal):** text popisuje okno „Výběr státu“ se seznamem zemí a tlačítky `Zrušit / Vybrat`; screenshot má modal „Naše společnost je z“ s radio volbami ČR/SK a tlačítkem `Uložit`. Pravděpodobně starší screenshot vs. novější text (nebo naopak).\n- **Text vs. obrázek 1 (levý panel):** text: „vlevo postup registrace (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení)“. Screenshot: levý panel obsahuje 3 instrukční odrážky, žádný seznam kroků. Není jasné, zda postup registrace existuje na jiné obrazovce.\n- **Nekonzistentní layout mezi obrázky 1 a 2:** jiná hlavička (uživatel+burger vs. Odhlásit/Čeština), jiný breadcrumb, jiný nadpis karty („Dokončení registrace / Základní údaje“ vs. „Základní údaje společnosti“).\n- **Chybí screenshot** stavu po odeslání a chybové hlášky při selhání API (text jen říká „Formulář vyhodí error hlášku“).\n- Není popsána validace IČO ani chování při přepnutí jazyka (na starším screenshotu je přepínač „Čeština“, na nové maině není)."
 },
 {
  "id": "business/registrace/spolecnost-byla-nalezena",
  "app": "business",
  "title": "Společnost byla nalezena",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena",
  "text": "- Text „zelené potvrzení Společnost nalezena“ vs. screenshot `Subjekt nalezen`.\n- Text „údaje se předvyplňují z rejstříku, uživatel je needituje“ vs. přítomný odkaz `Upravit` na kartě firmy.\n- Text nezmiňuje `Zařazení subjektu: Ziskový` ani info tooltip.\n- Není doloženo, co konkrétně otevírá `Upravit` (jiná obrazovka? modal úprav? jen info?) a zda se jím mění rejstříkové nebo jen doplňované údaje.\n- Chybí popis, jak se liší stav „Společnost byla nalezena“ od „Společnost byla nalezena – proces doplnění náležitostí“."
 },
 {
  "id": "business/registrace/spolecnost-nebyla-nalezena",
  "app": "business",
  "title": "Společnost nebyla nalezena",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-nebyla-nalezena",
  "text": "- Chybí screenshot a přesný text chybové hlášky při selhání API (text ho jen zmiňuje).\n- Není popsán formát validace IČO před odesláním (zda nečíselné/špatně dlouhé IČO zachytí formulář dřív než API).\n- Není jasné, zda je `Zadat znovu` jen návrat na formulář (bez modalů) — dle textu ano, screenshot to potvrzuje nepřímo.\n- Dvojí použití labelu `Zadat znovu` (plné teal tlačítko zde vs. outline tlačítko ve stavu „Společnost byla nalezena“) — vizuálně odlišné, funkce stejná."
 },
 {
  "id": "business/registrace/dokonceni-registrace-smluvni-dokumenty",
  "app": "business",
  "title": "Dokončení registrace - Smluvní dokumenty",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-smluvni-dokumenty",
  "text": "- Label checkboxu: text vs. screenshot („Odesláním potvrzujete…“ vs. „Souhlasím se všemi výše uvedenými dokumenty“).\n- „Vlevo postup registrace“ v textu je ve skutečnosti instrukční panel (stejný vzor jako v ostatních krocích registrace) — skutečný stepper kroků (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení) na žádném screenshotu registrace není.\n- Není doložena obrazovka otevřeného smluvního dokumentu (jen karta se šipkou).\n- Není doloženo, kolik dokumentů se v seznamu může zobrazit (screenshot má 1) a zda lze dokumenty otevřít jen odkazem nebo i celou kartou.\n- Vzhled validace při nezaškrtnutém checkboxu není znám (disabled tlačítko / inline chyba / toast).\n- Není vysvětleno, zda „Odesláním potvrzujete…“ patří k jinému kroku (např. vstupní registraci) nebo starší verzi designu."
 },
 {
  "id": "business/registrace/spolecnost-byla-nalezena-proces-doplneni-nalezitosti",
  "app": "business",
  "title": "Společnost byla nalezena - Proces doplnění náležitostí",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena-proces-doplneni-nalezitosti",
  "text": "- Chybí screenshot i popis celého procesu (co uživatel vidí, která pole doplňuje, jak se ověřují, co následuje).\n- Není jasné, jaké „náležitosti“ se myslí (právní forma? adresa? DIČ? fakturační údaje? kontakt?).\n- Není jasné, zda proces automaticky navazuje na „Společnost byla nalezena“ nebo je to samostatná obrazovka/validační větev.\n- Odkaz na „Úpravu fakturačních údajů“ může, ale nemusí souviset s doplňováním náležitostí.\n- Není jasné, zda se firma po doplnění znovu ověřuje v rejstříku nebo jen uloží doplněná data."
 },
 {
  "id": "business/registrace/dokonceni-registrace-inzertni-profil",
  "app": "business",
  "title": "Dokončení registrace - Inzertní profil",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-inzertni-profil",
  "text": "- **Chybějící pole z textu:** text zmiňuje „Odkaz k ověření“ a „Poznámka k ověření“ — na žádném ze 8 screenshotů nejsou; místo toho je `Název profilu` s červenou poznámkou. Nejde-li o pole na jiné obrazovce, je text zastaralý/nesprávný.\n- **Labely:** text „Obory činnosti“ vs. screenshot `Obor činnosti *`; starý layout měl `Kategorie *`.\n- **Souhrnný modal:** text „vytvořit / Vytvořit“ vs. screenshot „uložit … a pokračovat v registraci / Pokračovat“.\n- **Název oboru:** `Gastronomie a stravování` (obr. 6, 7) vs. `Gastronomie a pohostinství` (obr. 8 souhrn) — nekonzistence v číselníku/designu.\n- **Počet zaměstnanců:** rozsahy `2 000 - 2 499` a `2 499 - 2 999` se překrývají (pravděpodobně má být `2 500 - 2 999`).\n- **Varianty layoutu:** modaly (010, 012, 014, 016) uses starší hlavičku s `Odhlásit`/`Čeština` a breadcrumb, zatímco základní obrazovky (009, 011, 013, 015) novější layout s uživatelem `frantisek.navak`; stránka tak míchá dvě generace designu.\n- **Pořadí kroků:** text na stránce neuvádí, zda je inzertní profil před nebo po smluvních dokumentech/administrátorovi; instrukce v panelu říkají „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“, takže inzertní profil je před administrátorem, ale vztah ke smluvním dokumentům není na této stránce výslovný.\n- **Levý panel:** první bod „Profil zaměstnavatele je“ je nedokončená věta (placeholder v návrhu).\n- Není doložena validace při nevyplněných povinných polích ani chování tlačítka `Pokračovat` před vyplněním.\n- Není doloženo, zda se v souhrnu dá editovat (jen `Zpět`), ani zda modal Typ profilu jde zavřít bez výběru (X).\n- Otázka: přejmenování karty `Firma` → `Zaměstnavatel` je vázáno na výběr typu profilu (obr. 9 vs 11), i když typ `Personální/pracovní agentura` by možná měl label jiný — není doloženo."
 },
 {
  "id": "business/registrace/spolecnost-byla-jiz-zaregistrovana",
  "app": "business",
  "title": "Společnost byla již zaregistrována",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana",
  "text": "- Není popsán přesný mechanismus ověření vlastnictví firmy (jak podpora rozhodne) ani lhůty — navazující stránka uvádí jen tiket a obecné „do 4 pracovních dnů“ v textu (screenshot to neukazuje).\n- Text zmiňuje „Admin tiket Převzetí zaregistrované firmy“ jen na navazující stránce, zde ne.\n- Není jasné, zda se stav „již registrována“ váže na existující uživatelský účet, nebo na existující firmu (nebo obojí).\n- Chybí informace, zda po vyřešení podporou dostane uživatel přístup k firmě, nebo si musí znovu projít registraci."
 },
 {
  "id": "business/registrace/dokonceni-registrace-administrator",
  "app": "business",
  "title": "Dokončení registrace - Administrátor",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-administrator",
  "text": "- Vizuální odlišení needitovatelného e-mailu není na screenshotu patrné (může být funkčně read-only, ale design to nekomunikuje).\n- Chybí chybové stavy validace (prázdná pole, neplatný telefon/e-mail) a chování při odeslání.\n- Není na této stránce výslovně doloženo pořadí kroků: administrátor vs. inzertní profil vs. smluvní dokumenty (obsahově je administrátor „poslední krok“, ale odkaz „Související“ míří na `Uživatelské účty`, ne na předchozí krok).\n- Není vysvětleno, proč v hlavičce zůstává `frantisek.navak`, když se zakládá administrátor `Josef Šefík` (pravděpodobně zakladatelský účet z registrace vs. nový admin; po dokončení se hlavička mění na `J Šefík` dle obr. 018).\n- Text píše „Administrator“ bez diakritiky (přepis v panelu na screenshotu), kosmetika."
 },
 {
  "id": "business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory",
  "app": "business",
  "title": "Společnost byla již zaregistrována - Proces pro kontaktování podpory",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory",
  "text": "- **Pole formuláře:** text „předmět, zpráva, IČO a e-mail“ vs. screenshot jen e-mail (read-only zobrazení) + `Vaše telefonní číslo *`. Text je pravděpodobně ze starší verze nebo obecného zadání.\n- **Potvrzení odeslání:** text zelená hláška „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ vs. screenshot text „…vytvořili tiket…“, badge `Tiket 02658941258`, odkaz `ZDE`; o 4 pracovních dnech screenshot nic neříká.\n- **E-mail nekonzistentní:** v modalu `frantisek.omacka@google.com`, v odesláno `frantisek.omacka@nejlepsifirmanatrhu.cz`; hlavička uživatele `frantisek.navak`. Designové placeholdery.\n- **GDPR text** zmiňuje „portálu Jobs.cz, společnost LMC“ — nesedí k ActiJobs/ActiUnit; zřejmě převzatá šablona. Text mluví o uchovávání e-mailu, ale pole je telefon.\n- **Duplikované instrukce** v levém panelu na screenshotu odeslání (3× stejná věta) — chyba designu.\n- **Starší vs. novější layout** (006 starý vs. 005/007 nový) a různé nadpisy (`Základní údaje společnosti` vs. `Dokončení registrace / Základní údaje`).\n- **Cíl odkazu `ZDE`** není specifikován.\n- **Admin tiket** „Převzetí zaregistrované firmy“ je zmíněn jen v poznámce pro vývoj; není doloženo, jaká pole tiket obsahuje (zda přebírá telefon, e-mail, firmu).\n- Chybí popis validace telefonu a chování při selhání odeslání."
 },
 {
  "id": "business/registrace/registrace-spolecnosti-probehla-uspesne",
  "app": "business",
  "title": "Registrace společnosti proběhla úspěšně",
  "book": "Registrace",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace/page/registrace-spolecnosti-probehla-uspesne",
  "text": "- Label druhé volby: text `Domů` vs. screenshot `Home`.\n- Cíl druhé volby: text „Domů → přehled účtu“ vs. screenshot „Home → hlavní stránka portálu“.\n- Forma voleb: text říká „tlačítka“ vs. screenshot velké klikací karty s popisem.\n- Text neuvádí, zda jsou karty dostupné i později z účtu (pravděpodobně ano, ale není na stránce).\n- Není popsán stav při selhání registrace (chybové obrazovky) — jen success stav."
 },
 {
  "id": "business/specialni-stavy/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci",
  "app": "business",
  "title": "Návratová stránka po přihlášení na soc. sítě a registraci",
  "book": "Speciální stavy",
  "url": "https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci",
  "text": "- **Kdy která varianta nastane** – stránka sama uvádí „Není jasné, kdy přesně se zobrazí která varianta (obr. 1 vs 2 vs 3)“.\n- **Chybové stavy přihlášení/registrace** nejsou specifikovány.\n- **Loader**: není zřejmé, zda je jen přechodný stav před zobrazením tlačítek (stránka to uvádí jako otevřenou otázku).\n- **Chování při neexistující nedokončené odpovědi** není definováno.\n- **Menu v hlavičce:** AI spec popisuje horní navigaci s `Přihlášení`, `Registrace`, `Pro firmy` + burger; wireframy mají v hlavičce jen uživatele + burger a uvedené odkazy jsou v patičce.\n- **Text `Registrace proběhla úspěšně`** je v Balsamiq textech, ale na žádném ze 3 wireframů není; rovněž `Přihlásit se` není na obrázku.\n- Hlavička ukazuje přihlášeného uživatele (`frantisek.navak`) současně s textem „Byli jste úspěšně přihlášení“ – designová zkratka (stav po přihlášení).\n- Balsamiq text uvádí „Stan se naším fanouškem“ bez diakritiky, wireframe `Stan` (screenshot bez „ň“); web používá `Staň` (viz stránka Registrační odkaz).\n- Adresa v browser chrome `http://www.actijobs.cz` je zjevně wireframe placeholder.\n- Datum copyrightu 2015 je starý vzorek."
 },
 {
  "id": "business/specialni-stavy/registracni-odkaz-jiz-neni-platny",
  "app": "business",
  "title": "Registrační odkaz již není platný",
  "book": "Speciální stavy",
  "url": "https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/registracni-odkaz-jiz-neni-platny",
  "text": "- **Hlavička:** text popisuje dva odkazy `Přihlášení` a `Registrace`; wireframe má jediný odkaz `Přihlášení / Registrace` s ikonou napájení.\n- **Menu vs. patička:** component list zmiňuje Menu s položkami v hlavičce (`Přihlášení, Registrace, Pro firmy, Kontakt`); wireframe je má v patičce.\n- **Cíl tlačítka `Registrovat`:** stránka sama uvádí otevřenou otázku, zda jde o primární akci vedoucí na registrační formulář.\n- **Chování při opětovné registraci:** není jasné, zda se má použít stejný e-mail.\n- **Breadcrumb:** není specifikováno, zda se `Potvrzení emailu` mění podle kontextu.\n- **Platnost/expirování odkazu:** není definována doba platnosti ani důvod expirace.\n- **Chybějící diakritika** v textu (`platny`, `prosim`, `Stan`) — na screenshotu i v Balsamiq textu; pravděpodobně návrhová chyba k opravě.\n- **Rok 2015** v copyrightu je starý vzorek; doména `http://www.actijobs.cz` je wireframe placeholder."
 },
 {
  "id": "business/specialni-stavy/stranky-nema-clenstvi",
  "app": "business",
  "title": "Stránky nemá členství",
  "book": "Speciální stavy",
  "url": "https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-nema-clenstvi",
  "text": "- **Text vs. screenshot (Home)**: textový soupis uvádí „červený pruh »Účet není aktivní« a tlačítko Aktivovat členství“ (to je ale na stránce `neaktivni-clenstvi-pohled-administratora`); zde mockupy používají „Členství je neaktivní“ / „Koupit členství“. V „Texty z Balsamiq“ se objevují oba termíny.\n- **Právo upravit logo**: pravidlo „nemůže upravovat inzertní profil (logo, údaje)“ vs. obr. 5, kde je u loga „Úprava loga“ bez omezení; naopak na stránce pozastaveného členství II je logo uzamčeno „Možné pouze s aktivním členstvím“.\n- **Hlavička/patička mockupů**: zobrazují „Přihlášení“, „Registrace“, „Pro firmy“ i když je uživatel přihlášený (`frantisek.navak`) a v hlavičce má stav členství – legacy Balsamiq šablona.\n- **Název obr. 4** „Okno z nabídek - Nemůže koupit ActiBony“ neodpovídá obsahu (modal „Inzerce nabídky“).\n- Text AI shrnutí zmiňuje menu „Jobs, Business“ a „AuLayout“, ale screenshoty ukazují logo „ActiJobs Business“, pill stavu členství a uživatelský pill s hamburgerem (bez přepínače Jobs/Business).\n- Chybí: přesné texty tlačítek v jazycích, rozdíly stavů mezi typy členství, chování prohlížení bez členství, cílové URL tlačítek (jen obecně „nákup členství“).\n- V mockupu peněženky je zobrazena sekce Transakce dvakrát a částka zůstatku v nadpisu (1 000 326 AB) neodpovídá kartě Zůstatek (10 123 523 AB) – mockupová data."
 },
 {
  "id": "business/specialni-stavy/stranky-pozastavene-clenstvi-ii",
  "app": "business",
  "title": "Stránky pozastavené členství II",
  "book": "Speciální stavy",
  "url": "https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-pozastavene-clenstvi-ii",
  "text": "- **Stránka nemá vůbec žádný textový obsah** kromě nadpisu – veškeré chování je nutné číst z obrázků; nejsou zde žádná pravidla ani stavový automat.\n- **Home.png**: horní proužek říká „Členství CLASSIC je platné ještě 325 dní“, ale pruh i hlavička říkají „Členství je pozastaveno“ – vnitřní rozpor mockupu (pravděpodobně starší/zkopírovaný řádek).\n- **Důvod pozastavení**: obr. 1 ukazuje dva různé důvody (ověření identity firmy; vulgární nabídky). Stránka „Pozastavené členství - pohled administrátora“ uvádí jako důvod „neuhrazená platba“. Není jasné, které důvody jsou skutečné a zda se liší podle typu pozastavení.\n- **Odkaz na řešení**: text u Home pozastaveného členství říká „odkazem na řešení“ / „Objednávky a faktury“, obr. 1/7 ukazují ⓘ → info modal a „Více info“; fialová poznámka naznačuje, že finální řešení (datová schránka / stránka „O účtu“) ještě není rozhodnuté.\n- **Seznam funkcí**: „Inzerce nabídek“ je v info modalu uvedena dvakrát (duplicita v mockupu).\n- **Logo v inzertním profilu**: zde je uzamčeno i Logo („Možné pouze s aktivním členstvím“), zatímco na stránce „Stránky nemá členství“ (obr. 5) bylo Logo editovatelné („Úprava loga“).\n- Oříznutý stav u Nákup služeb („Máte maximální možné členství“) není vysvětlený.\n- Chybí: přesné podmínky prodloužení členství, délka pozastavení, kdo pozastavení zadává, přechody mezi stavy (pozastaveno → aktivní)."
 },
 {
  "id": "business/specialni-stavy/uzivatel-nema-prava",
  "app": "business",
  "title": "Uživatel nemá práva",
  "book": "Speciální stavy",
  "url": "https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/uzivatel-nema-prava",
  "text": "- **Chybí tlačítko / modaly v textu vs. obrazovky**: text shrnuje „Tlačítka Odhlásit se, Pokračovat, Ok, Zpracovat, Další, Předchozí“; obr. 8 (Home bez práva) nemá žádný modal, jen chybí dlaždice a karty – to text nepopisuje dostatečně.\n- **Přihlašovací modaly na stránce „Přihlášení uchazeče“**: obr. 12–14 používají přihlašovací stránku uchazeče (s levým sloupcem výhod pro uchazeče a „Hledáte zaměstnance? Přejděte na stránku pro firmy“), ne business login. Není jasné, zda jde o společný login nebo jen legacy mockup.\n- **Nadpis Home**: obr. 8 má „Přehled firmy Microsoft Czech Republic a.s.“, ostatní Home obrázky používají „Přehled uživatele František Novák“.\n- **Dvojí vysvětlení u „Správa profilu“ vs „Správa profilů“** (obr. 4): jedná se o dvě varianty mockupu (detail vs. seznam) v jednom obrázku; není vysvětleno, kdy se která použije.\n- **Překlepy v hláškách** (text i obrázek): „Nemůžete uprovovat nabídky jiných uživatelů“, „Nemužete vidět odpovědi…“, „Nemůžete zvýhodńovat…“, „Nemužete ukončovat…“ – pravděpodobně chyby mockupu, pro implementaci sjednotit.\n- **Zvýhodnění TOP hodnoty** (obr. 11): GOLD a PLATINUM „Automatický TOP 4x“ vs. Ceník (SILVER 4x, GOLD 6x, PLATINUM 8x).\n- **Filtry odpovědí (obr. 6)**: poznámka „Nemá právo zobrazovat cizí odpovědi“ ukazuje na disabled záložku „Kontaktní osoba“; není jasné, zda zákaz zobrazovat cizí odpovědi znamená jen nemožnost filtrovat podle kontaktní osoby, nebo zda by měl být celý výpis/skupina skrytá.\n- **Text AI shrnutí** mluví o „Levém/bočním navigačním menu účtu inzerenta“ a „horním menu“, ale screenshoty žádné boční menu neukazují (rozcestník je karta se seznamem).\n- Text uvádí „Není jasné, zda se chybové stavy zobrazují jako modal nebo inline alert“ – screenshoty ukazují kombinaci: info pruhy inline, blokace modaly.\n- U chybových stavů chybí: přesné texty validací pro všechny akce, responsivní chování, rozdíl admin vs. běžný uživatel v detailech."
 },
 {
  "id": "business/predstrankapro-firmy-a-home/predstranka",
  "app": "business",
  "title": "Předstránka",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/predstranka",
  "text": "- **Text vs. screenshot**: viz výše – hero tlačítko, chybějící doporučené nabídky/výpis zaměstnavatelů/ActiAgent, jiné hodnoty odpočtu. Text „Co je vidět“ pravděpodobně popisuje starší návrh nebo veřejnou homepage, ne tento screenshot.\n- **Odpočet**: „29 dní 34 hodin 03 minut“ má 34 hodin (nad 24) – mockupová/ilustrativní hodnota, nebo chyba formátu; text uvádí jen příklad „24 dní do 00 hodin 00 minut“.\n- **FAQ**: 6 položek s lorem ipsum a samotným slovem „Otázka“ – není vidět interakce rozbalení (text ji jen předpokládá u Pro firmy).\n- **Patička vs. hlavička**: předstránka v patičce nemá odkaz „Pro firmy“ (to dává smysl, je to business předstránka), hlavička má jen Přihlášení + hamburger.\n- Není specifikováno: chování po dosažení nuly (přesměrování na Home/Pro firmy?), jazyk odpočtu, přesná pravidla prodlužování členství/inzerce (jen jednou větou)."
 },
 {
  "id": "business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-administratora",
  "app": "business",
  "title": "Aktivní členství - pohled administrátora",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-administratora",
  "text": "- **Text vs. screenshot** v názvech dlaždic, druhé záložky (Odpočet vs. Odpovědi), názvu karty uchazečů a struktuře peněžních souhrnů – viz výše. Text je pravděpodobně starší specifikace; screenshot je novější čistý render.\n- Text uvádí „Odpočet“ jako záložku – možná šlo o odpočet platnosti členství v hero pruhu, který se ve screenshotu zobrazuje jako text „Členství CLASSIC vyprší za 321 dní…“.\n- Mockupová data nejsou konzistentní (součet hodnot v Souhrnu ActiBonů neodpovídá zůstatku; Souhrn placených inzercí používá stejné částky v AB jako ActiBony; „Něco něco“ placeholder).\n- Není specifikováno, co přesně dělá řádek „Nová nabídka +“ v kartě Přehled nabídek (pravděpodobně rychlé vytvoření).\n- Chybí popis dalších dlaždic/akcí („Další faktury“, „Nezobrazená odpověď“ z textu nejsou na screenshotu)."
 },
 {
  "id": "business/predstrankapro-firmy-a-home/neaktivni-clenstvi-pohled-administratora",
  "app": "business",
  "title": "Neaktivní členství - pohled administrátora",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/neaktivni-clenstvi-pohled-administratora",
  "text": "- **Text vs. screenshot**: název pruhu („Účet není aktivní“ vs. „Členství je neaktivní“), název tlačítka („Aktivovat členství“ vs. „Koupit členství“), nulové vs. nenulové statistiky.\n- **Dobít ActiBony dlaždice**: na tomto Home je viditelná i pro neaktivní členství, ale podle `stranky-nema-clenstvi` (obr. 2) klik na dobití ActiBonů zobrazí blokující modal „Momentálně není možné dobit ActiBony, protože nemáte aktivní členství“. Není jasné, zda má být dlaždice viditelná (a jen blokovaná) nebo skrytá.\n- **Styl**: screenshot je starý Balsamiq mockup v rámu prohlížeče, zatímco ostatní Home screenshoty (`business-021/022/023-clean.png`) jsou nové čisté rendery – je potřeba sjednotit vzhled a texty.\n- Není specifikováno, zda se po kliknutí na „Koupit/Aktivovat členství“ otevírá nákup služeb jako stránka nebo modal, ani jaké členství lze vybrat.\n- Chybí: přesný mechanismus prodloužení/aktivace po platbě, notifikace, co se stane s existujícími daty."
 },
 {
  "id": "business/predstrankapro-firmy-a-home/pozastavene-clenstvi-pohled-administratora",
  "app": "business",
  "title": "Pozastavené členství - pohled administrátora",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pozastavene-clenstvi-pohled-administratora",
  "text": "- **Důvod pozastavení**: text „neuhrazená platba“ vs. screenshot „Ověřuje se identita vaší firmy“ vs. mockup `stranky-pozastavene-clenstvi-ii` „Opakované vulgarity ve vašich nabídkách“. Není jasné, kolik důvodů existuje a zda se zobrazují stejně.\n- **Odkaz na řešení**: text odkazuje na „Objednávky a faktury“; UI má „Více info zde“ a ⓘ → info modal (kde je v mockupu fialová poznámka, že finální řešení ověření datovou schránkou/stránkou „O účtu“ ještě není rozhodnuté).\n- **Starší mockup** `home.png` v knize Speciální stavy má v horním proužku „Členství CLASSIC je platné ještě 325 dní“ a jen 3 řádky v Přehledu nabídek / 3 v Přehledu uchazečů – rozpor s tímto čistým renderem (4 řádky + Zablokované).\n- Není vysvětleno, jak dlouho pozastavení trvá a jak se prodlužuje členství po ověření (řešeno v info modalu druhé stránky).\n- Chybí: zda administrátor vidí tlačítko na vyřešení/platbu, či jen info."
 },
 {
  "id": "business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-uzivatele",
  "app": "business",
  "title": "Aktivní členství - pohled uživatele",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-uzivatele",
  "text": "- **Chybí klíčový screenshot modalu** „Nová pro firmy dodat AB“ – text ho popisuje, ale přiložený obrázek ho neobsahuje. Není jasné, kde/čím se okno otevírá (kliknutí na co, když dlaždice Dobít ActiBony na Home není?).\n- **Viditelnost peněženky**: text „podúčet jen vidí stav peněženky“ vs. screenshot bez Souhrnu ActiBonů / Souhrnu placených inzercí.\n- Formulace „Nová pro firmy dodat AB“ je nejasná (pravděpodobně název tlačítka/okna pro dobití ActiBonů) – chybí přesné UI labely.\n- Chybí: jaké další funkce podúčet nemůže (text jen obecně „některé další funkce“), kde se nastavují práva (odkaz „Práva uživatele“), zda je rozdíl mezi „uživatelem“ a „podúčtem“."
 },
 {
  "id": "business/predstrankapro-firmy-a-home/homepage-a-prihlaseni",
  "app": "business",
  "title": "Homepage a přihlášení",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/homepage-a-prihlaseni",
  "text": "- **Chybí obrázek** – stránka je zcela bez screenshotů; text sám přiznává, že podklad není rozpracovaný.\n- Otevřené otázky:\n  - Jak vypadá business homepage po spuštění projektu (rozcestník, landing, přihlášení)?\n  - Jak vypadá přihlašovací formulář pro firmy (pole, labely, zapomenuté heslo, „zůstat přihlášen“, registrace, chybové stavy)?\n  - Je přihlášení pro firmy oddělené od „Přihlášení uchazeče“? (Mockupy v `uzivatel-nema-prava` obr. 12–14 používají stránku „Přihlášení uchazeče“ pro chybové stavy účtu.)\n  - Kam vede přihlášení firmy (Home firemního účtu ve stavu aktivní/neaktivní/pozastavené členství)?\n  - Je odpočet na business homepage totožný s Předstránkou, nebo je mezi nimi rozdíl?"
 },
 {
  "id": "business/predstrankapro-firmy-a-home/pro-firmy",
  "app": "business",
  "title": "Pro firmy",
  "book": "Předstránka,pro firmy a home",
  "url": "https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pro-firmy",
  "text": "- **Chybí blok „postup jak to funguje“** (text ho zmiňuje, screenshot ne).\n- **FAQ** je v mockupu jen s lorem ipsum a slovem „Otázka“ – nejsou skutečné otázky/odpovědy ani vidět rozbalovací interakce; nelze ověřit chování akordeonu.\n- Screenshot je téměř identický s Předstránkou (`business-020-clean.png`) – liší se jen hero (bez odpočtu, text „Roční členství s neomezenou inzerci práce již za 7 999 Kč“, tlačítko „Registrace inzerenta“ místo „Registrujte vaši firmu“) a hlavičkou (přidáno „Pro uchazeče“). Není jasné, zda jde o dvě samostatné stránky, nebo stejnou šablonu v různém stavu (před/po spuštění).\n- Text zmiňuje „uživatelé“ ve mřížce výhod, ale dlaždice jsou konkrétně: Inzerce pracovních nabídek, Správa odpovědí, Roční inzerce od 999 Kč, ActiBony, Roční neomezená inzerce od 7 999 Kč, Zvýraznění/zvýhodnění, Správa inzerátů, Transparentní systém kreditů.\n- Chybí skutečné texty FAQ, cílové URL tlačítek (jen obecně registrace / ceník / nákup), jazykové varianty."
 },
 {
  "id": "business/cenik/prehled",
  "app": "business",
  "title": "Přehled",
  "book": "Ceník",
  "url": "https://bookstack.vpn.actijobs.com/books/cenik/page/prehled",
  "text": "- Menší nekonzistence v názvech: v kartách členství PLUS/PREMIUM je „33% sleva na zvýraznění inzerce“ / MAXI „50% sleva na zvýraznění inzerce“, v Porovnání je řádek „Sleva na zvýhodněnou inzerci“ – terminologie zvýraznění vs. zvýhodnění.\n- Ceník inzercí uvádí pro SILVER/GOLD/PLATINUM „Logo“ ✓ jen u GOLD/PLATINUM, „Grafické zvýraznění“ ✓ jen u GOLD/PLATINUM, „Horká nabídka“ jen PLATINUM 14 dní – odpovídá kartám členství? (PLUS/PREMIUM mají „Logo v inzerátech“, MAXI „Významný zaměstnavatel“; karty členství nepopisují Horkou nabídku – je jen v ceníku inzercí.)\n- Cena PREMIUM: karta uvádí „33% sleva na zvýraznění inzerce“ a v ceníku inzercí jsou u PREMIUM přeškrtnuté ceny GOLD 1 000 AB (−33 %) a PLATINUM 2 000 AB (−33 %) – sedí.\n- Odkaz „zde“ u slev pro státní a veřejnou správu nemá v podkladu cílovou URL.\n- Odkazy „Porovnání“ a „Zavřít“ v modálu: není popsáno, zda „Porovnání“ přepne obsah modalu, nebo otevře nové okno/stránku.\n- Chybí: informace o DPH sazbě, měně (Kč/AB), platnosti cen, způsobu nákupu/zvýhodnění."
 },
 {
  "id": "business/cenik/porovnani",
  "app": "business",
  "title": "Porovnání",
  "book": "Ceník",
  "url": "https://bookstack.vpn.actijobs.com/books/cenik/page/porovnani",
  "text": "- Text nazývá řádek „Sleva na zvýraznění inzerce“ (v Přehledu karty členství) vs. „Sleva na zvýhodněnou inzerci“ (tabulka Porovnání) – terminologická nekonzistence.\n- Titulek modálního okna je „Ceník“ (ne „Porovnání“) – v modálu není vidět, zda je otevřený Přehled nebo Porovnání kromě obsahu (tabulka vs. karty).\n- Hodnoty v tabulce jsou kombinací ✓/×/textu; text zmiňuje „odlišeny barvou“ – na screenshotu jsou převážně šedé/teal odstíny a ✓/×, bez výrazného barevného kódování (kromě přeškrtnutých cen a červených %).\n- U řádku „Inzerce zdarma“ je v Porovnání u PREMIUM „Automatický top 4x“ a „Grafické zvýraznění ×“ (shodné s Přehledem); u MAXI „6x“ a ✓. Sedí s Ceníkem inzercí (SILVER 4x, GOLD 6x).\n- Není popsáno chování tlačítka „Přehled“ v modálním okně (zda v modálu existuje – na obr. 2 je místo něj jen „Zavřít“).\n- Cíl odkazu „zde“ není v podkladu."
 },
 {
  "id": "business/cenik/info-a-napoveda",
  "app": "business",
  "title": "Info a nápověda",
  "book": "Ceník",
  "url": "https://bookstack.vpn.actijobs.com/books/cenik/page/info-a-napoveda",
  "text": "- **Podtitul modalu č. 2**: obrázek má „Inzerce zdarma v rámci členství“, text stránky má nadpis „Inzerce zdarma – neomezené množství“ (v ceníku je tato položka u členství CLASSIC popsaná jako „Neomezený počet inzerci BRONZE zdarma“). Pravděpodobně copy-paste chyba v mockupu.\n- **Drobné textové rozdíly**: „Sleva na inzerce…“ (bez čárky) vs. text „Sleva na inzerce, které…“; text u Významného zaměstnavatele používá uvozovky ‚‘ vs. obrázek „“ – kosmetické.\n- **Odkazy na další témata**: v Ceníku/Porovnání jsou ikony ⓘ i u položek „Platnost členství“, „Uživatelský účet“, „Inzertní profil“, „Správa inzerátů“, „Správa odpovědí“, „Horká nabídka“, „Automatický top“, „Vystavené“, „Grafické zvýraznění“ – tato stránka obsahuje jen 6 modalů, další témata nejsou zdokumentovaná.\n- Není popsáno, zda se modal dá zavřít klikem mimo okno / Esc (na obrázcích jen X).\n- Chybí nadpis/podtitul „Inzerce zdarma – neomezené množství“ jako samostatný modalní podtitul."
 },
 {
  "id": "business/cenik/modalni-okno-specialni-slevy",
  "app": "business",
  "title": "Modální okno speciální slevy",
  "book": "Ceník",
  "url": "https://bookstack.vpn.actijobs.com/books/cenik/page/modalni-okno-specialni-slevy",
  "text": "- Text zkresluje právní formy: „100 (fyzická osoba)“ vs. screenshot `100. Podnikající osoba tuzemská`; text vynechává „dle živnostenského zákona“ u 101 a „zapsaný v obchodním rejstříku“ u 104.\n- Text nazývá 100/101/104 „kódy na míru“, screenshot je prezentuje jako právní formy subjektů s nárokem na slevu (pravděpodobně kódy právních forem, ne slevové kupóny).\n- Není uvedeno, odkud se modal otevírá (jaké tlačítko/odkaz na ceníku nebo v nákupu služeb) ani zda je dostupný nepřihlášeným.\n- Chybí informace, zda se ceny SOLO/TRIO/CLASSIC vztahují k ročnímu nebo jinému období (screenshot jen částka)."
 },
 {
  "id": "business/nakup-sluzeb/stranka-nakup-sluzeb-v-defaultnim-stavu",
  "app": "business",
  "title": "Stránka nákup služeb v defaultním stavu",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/stranka-nakup-sluzeb-v-defaultnim-stavu",
  "text": "- Text: „bloky Objednávka (balíček členství, počet ActiBonů), Fakturační údaje, Promo kód, Platební metoda a Souhrn“ vs. screenshot: karta `Objednávka` (Členství, AktiBony) + karta `Souhrn` (ceny, Fakturační subjekt, Promo kód, interní číslo, Platební metoda, Pokračovat).\n- Poznámka pro vývoj říká, že fakturační subjekt se v objednávce nemění, ale screenshot u něj ukazuje ikonu úpravy (tužka).\n- Text zmiňuje, že dokud visí nedokončená objednávka, musí být viditelná – v defaultním screenshotu žádný blok nedokončené objednávky není (řeší jiné stránky).\n- Není popsáno, zda jsou `Členství`/`AktiBony`/`Platební metoda` povinné a jaké chybové hlášky se zobrazí při kliku na `Pokračovat` bez vyplnění.\n- Není jasné, co přesně dělá ikona úpravy u fakturačního subjektu (otevírá `Fakturační údaje`?)."
 },
 {
  "id": "business/nakup-sluzeb/souhrn",
  "app": "business",
  "title": "Souhrn",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn",
  "text": "- **Text vs. screenshot – řádky souhrnu:** text `Balíček`, `Délka`, `Cena` vs. screenshot `Členství CLASSIC`, `30 000 AB`, `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`; pole/řádek `Délka` na screenshotu není.\n- **Text vs. screenshot – warning:** text „oranžové upozornění, pokud účet není aktivní“ vs. screenshot warning k ověření identity firmy u první objednávky.\n- **Název firmy ve warningu:** fakturační subjekt `Google Czech Republic s.r.o.` vs. warning „Platbu proveďte z účtu patřící firmě \"Microsoft Czech Republic s.r.o.\"“ (zjevně mockupová nekonzistence).\n- **Ikona editace u fakturačního subjektu** vs. pravidlo „fakturační subjekt se bere z účtu; uživatel ho v objednávce nemění“.\n- Není vysvětleno, jak se mění souhrn při uplatnění promo kódu (přidává řádek? mění cenu?) – screenshoty jiných stránek ukazují např. `+ 30 000 AB` nebo `- 1 999 Kč`.\n- Chybí stav neaktivního účtu, který text zmiňuje."
 },
 {
  "id": "business/nakup-sluzeb/souhrn-stavy-summary-listu",
  "app": "business",
  "title": "Souhrn - Stavy summary listu",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-summary-listu",
  "text": "- **Hlavní rozpor:** text o skrývání prázdných řádků a pruzích „akce, roční členství“ vs. screenshot variant `Nabídka na míru` / `Sleva na objednávku`.\n- Chybí screenshot stavu, kde je řádek skrytý (např. prázdný promo kód) – pravidlo je jen v textu.\n- Není vysvětleno, co přesně spouští pruh `Sleva na objednávku` (promo kód? akce? sleva pro vybrané subjekty?) a zda lze kombinovat `Nabídka na míru` a slevu.\n- Není uvedeno, zda se sleva počítá z ceny bez DPH (ve screenshotu ano, řádky jsou bez DPH).\n- Výraz `summary list` vs. `Souhrn` karta – terminologie."
 },
 {
  "id": "business/nakup-sluzeb/souhrn-nabidka-na-miru",
  "app": "business",
  "title": "Souhrn - Nabídka na míru",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-nabidka-na-miru",
  "text": "- **50 000 AB vs. 60 000 AB:** uplatněný kód GTUDI500 má podřádek `Členství PREMIUM, 50 000 AB`, ale Nabídka na míru obsahuje `60 000 AB` (+ 5 600 AB za kompenzaci). Není jasné, jak kód do složení zasahuje (možná jen popis benefitu kódu).\n- Chybí checkbox `Objednáváme službu jako veřejná správa` a oranžový warning „Pouze u první platby“, které jsou na souhrnu jinde – není jasné, zda se na nabídku na míru nevztahují, nebo jde jen o jiný stav/screenshot.\n- Není popsáno, jak se nabídka na míru vytváří/konfiguruje (stránka `Nabídka na míru` mimo batch).\n- Není vysvětleno, zda lze na nabídku na míru uplatnit slevu (`Sleva na objednávku` na stránce `Souhrn - Stavy summary listu`).\n- Není zřejmé, proč je u fakturačního subjektu ikona editace, když se dle vývojové poznámky nemění."
 },
 {
  "id": "business/nakup-sluzeb/offline-prevod",
  "app": "business",
  "title": "Offline převod",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/offline-prevod",
  "text": "- **Hlavní rozpor:** text „Modální okno: stejné informace v modálním okně (číslo účtu, variabilní symbol, částka, QR)“ vs. screenshot 2 = modaly `Storno objednávky` + `Platba online` (výběr banky). Buď text popisuje starší/plánovaný modal, nebo je popis špatný.\n- Text v `Zadání` zmiňuje „okno“ po zvolení offline platby, které se zavře – jaké okno to je (rekapitulace?) není na této stránce vidět.\n- Není popsán důsledek `Stornovat` (zmizí nedokončená objednávka? lze pak vytvořit novou?) ani kde se stornovaná objednávka zobrazí.\n- Není popsáno, co se stane po kliku `Ponechat` (jen zavření modalu) – implikováno.\n- Není vysvětleno, jak přesně probíhá „spárování platby“ (automaticky párování podle VS? ručně? časový limit po splatnosti?).\n- Patička ukazuje `Přihlášení`/`Registrace` i při přihlášeném uživateli – mockup nekonzistence.\n- Odkaz `Detail objednávky` míří do knihy `muj-ucet-sUe` (`detail-Usw`), ale screenshot je v sekci `Nákup služeb` – vztah mezi stránkou objednávky a detailem objednávky není na stránce popsán."
 },
 {
  "id": "business/nakup-sluzeb/souhrn-stavy-fakturacniho-subjektu",
  "app": "business",
  "title": "Souhrn - Stavy fakturačního subjektu",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-fakturacniho-subjektu",
  "text": "- **Obsah komponenty:** text („název a adresa subjektu, IČO a DIČ, typ platby“) vs. screenshot (jen název + IČO, žádná adresa/DIČ/typ platby – ty jsou až v rekapitulaci).\n- **„Subjekt se v objednávce nemění“** vs. přítomnost dropdown šipky a ikony editace na screenshotu. Možná jde o rozdíl mezi výběrem jiného subjektu z účtu a úpravou fakturačních údajů – není vysvětleno.\n- **Viditelnost checkboxu jen pro firmu:** není dodán screenshot ne-firemního subjektu ani vysvětlení, proč má Stav 1 (dropdown) checkbox skrytý a Stav 2/3 viditelný (jiný subjekt? jen skrytý kvůli ukázce?).\n- Chybí popis chování po kliku na šipku (seznam subjektů?) a po kliku na editaci.\n- Není uvedeno, zda zaškrtnutí checkboxu mění DPH/souhrn (zůstává DPH 21 %) nebo jen textaci dokladu."
 },
 {
  "id": "business/nakup-sluzeb/souhrn-promokody",
  "app": "business",
  "title": "Souhrn - Promokody",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-promokody",
  "text": "- **Stejný kód GTUDI500, různý benefit:** zde `+ 30 000 AB` vs. na stránce `Souhrn - Nabídka na míru` `Členství PREMIUM, 50 000 AB`. Možná mockup nekonzistence, nebo kód mění benefit podle kontextu objednávky – není vysvětleno.\n- Chybí screenshot potvrzovacích oken pro jednotlivé typy kódů (`Nepodmíněný`, `Podmíněný`, `Nabídka na míru`) – jsou jen odkazy.\n- Není ukázáno, jak vypadá „seznam“ více uplatněných kódů (lze kombinovat? jeden koš na kód?).\n- Není vysvětleno, co dělá validace při prázdném vstupu nebo při síťové chybě.\n- Není popsáno, zda uplatnění kódu mění řádky souhrnu okamžitě nebo až po potvrzení."
 },
 {
  "id": "business/nakup-sluzeb/rekapitulace-objednavky",
  "app": "business",
  "title": "Rekapitulace objednávky",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/rekapitulace-objednavky",
  "text": "- **Aritmetika:** 19 999 + 45 000 = 64 999 Kč vs. uvedená cena bez DPH 45 999 Kč (rozdíl 19 000 Kč). Čísla 45 999 / 9 660 / 55 659 jsou shodná s objednávkou CLASSIC 999 Kč + 50 000 AB 45 000 Kč na stránce `Offline převod` – jde zjevně o mockupovou nekonzistenci.\n- **Chybějící „doba“:** text „členství a doba“ – na screenshotu není délka/období členství.\n- **Souhlas:** text obecně „zaškrtávací pole souhlasu“; screenshot konkrétně „Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.“ Není zobrazen nezaškrtnutý stav ani validační hláška.\n- Není vysvětleno, zda je `Objednáváme službu jako osoba nepovinná k dani` na screenshotu jen zobrazení příznaku nebo další checkbox (vypadá jako text s fajfkou, ne jako interaktivní checkbox – na rozdíl od komponenty souhrnu).\n- Text zmiňuje „Délka“ i na stránce Objednávka, ale v rekapitulaci není – nekonzistentní terminologie.\n- Chybí screenshot stavu „bez zaškrtnutí souhlasu“ a chování tlačítka `Objednat a zaplatit`.\n- Není popsáno, co se stane po kliku `Zrušit` (zavření modalu? návrat na Nákup služeb se zachováním rozepsané objednávky?)."
 },
 {
  "id": "business/nakup-sluzeb/souhrn-stavy-platebni-metody",
  "app": "business",
  "title": "Souhrn - stavy Platební metody",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-platebni-metody",
  "text": "- **Terminologie a obsah:** text „karty Platba kartou, Bankovní převod a případně Splátky, u každé popis a informace o zpracování“ vs. screenshot select s hodnotami `Fio banka`, `Proforma faktura`, `Platební karta`; `Splátky` nikde.\n- **Nedostupné metody:** text vyžaduje vizuálně odlišenou a neklikatelnou nedostupnou metodu – žádný screenshot takový stav neukazuje; není známo, které metody jsou za jakých podmínek (stát/členství) nedostupné.\n- **Název firmy ve warningu:** `Microsoft Czech Republic s.r.o.` vs. fakturační subjekt `Google Czech Republic s.r.o.` (mockup nekonzistence).\n- **Modaly `Platební metoda` vs. `Platba online`:** na této stránce modaly bez tlačítek `Zrušit`/`Zaplatit`; na stránce Offline převod je modal `Platba online` se stejnými bankami a tlačítky. Není jasné, zda jde o stejný modal s variantami, nebo dva různé.\n- Není vysvětleno, jak se z modalu `Platební metoda` potvrzuje výběr (klik na řádek banky rovnou zavře modal?).\n- Text zmiňuje „informace o zpracování“ u metod – na screenshotu není žádný čas zpracování ani poplatek.\n- Chybí stav, kdy je `Platební karta` nedostupná (první objednávka) – na screenshotu je prostě bez warningu."
 },
 {
  "id": "business/nakup-sluzeb/nedokoncena-online-platba",
  "app": "business",
  "title": "Nedokončená online platba",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nedokoncena-online-platba",
  "text": "- **Hlavní rozpor:** text „modální okno s informacemi k objednávce a platebními údaji“ vs. screenshot 2 = `Storno objednávky` + `Platba online` (výběr banky). Stejný obrázek je i na stránce `Offline převod` (jen s jiným popisem) – pravděpodobně mockupová záměna/textový popis neodpovídá.\n- Text „zaplatit znovu nebo pokračovat“ vs. tlačítko `Zrušit` na screenshotu.\n- Platební metoda na objednávce `Online převodem ČSOB` vs. modaly s bankami bez předvýběru / s ukázkou `Air Bank` – není vysvětleno.\n- Důsledek `Stornovat`: zmizí nedokončená objednávka? přejde do stavu stornováno? lze vytvořit novou? Není popsáno.\n- Není popsáno, jak dlouho nedokončená objednávka blokuje novou (splatnost 20.05.2021? expirace?).\n- Není popsáno, zda jde o stejný modal `Platba online` jako na stránce Offline převod (tam je popis „Platba online“, tady také; na stránce platebních metod je „Platební metoda“ bez tlačítek).\n- Chybí stav po úspěšném opakovaném `Zaplatit` (přechod do `zaplaceno`)."
 },
 {
  "id": "business/nakup-sluzeb/objednavka",
  "app": "business",
  "title": "Objednávka",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka",
  "text": "- **Obr. 1 „Základní varianta“ vs. text:** text `Balíček členství, Délka a cena` – screenshot nemá `Délku` a je vyplněný (PREMIUM −20 %, 15 000 AB).\n- **Obr. 2 „Bez ActiBonů“ vs. text:** text 0 AB / cena jen členství – screenshot 120 000 AB (95 999 Kč) + členství PREMIUM `Zdarma`.\n- **Obr. 3 „S ActiBony“ vs. text:** text 5 000 AB / 365 dní – screenshot aktivní PREMIUM, `Máte maximální možné členství`, prázdné `- Vyberte ActiBony -`, 321 dní.\n- **MAXI jako maximum vs. aktivace vyššího členství:** obr. 5 (`Aktivní členství MAXI` → `Máte maximální možné členství`) vs. obr. 7 (`Končící členství MAXI` → info pruh `Aktivace vyššího členství`).\n- **Doba/„Délka“:** text zmiňuje `Délka` a 365 dní; screenshoty ukazují jen expiraci `Vyprší za X dní <datum> v 1:59`, nikde pole pro výběr doby trvání.\n- **Čas „v 1:59“** je na všech screenech stejný a datum 23.07.2025; jde o mockup data.\n- **Názvy tierů:** PREMIUM / TRIO / CLASSIC / MAXI vs. na stránce speciálních slev SOLO / TRIO / CLASSIC; vztah PREMIUM vs. MAXI (které je vyšší?) není jasný – v obr. 5 je MAXI maximum, v obr. 3 je PREMIUM maximum.\n- Chybí popis, jak se vybírá konkrétní členství (select hodnoty a jejich ceny), a zda lze měnit členství během aktivního.\n- Chybí stav „žádné členství“ s prázdnými selecty bez banneru (možná odpovídá default stavu na stránce Nákup služeb)."
 },
 {
  "id": "business/nakup-sluzeb/objednavka-vyber-actibonu",
  "app": "business",
  "title": "Objednávka - Výběr actibonů",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-actibonu",
  "text": "- **Hlavní rozpor:** textový popis (pole `Počet ActiBonů`, dopočet ceny, AB zdarma, přepočet) vs. screenshot (prázdný select `- Vyberte ActiBony -`, žádná cena).\n- Screenshot je duplicitní s obrázkem 3 stránky `Objednávka` a na obou stránkách je textem popisován jinak, než co skutečně zobrazuje (5 000 AB / 365 dní nikde).\n- Chybí screenshot vybraného balíčku ActiBonů s cenou a AB zdarma (existuje jen na stránce `Objednávka`: 15 000 AB / 14 999 Kč, 120 000 AB / 95 999 Kč + členství PREMIUM zdarma).\n- Není vysvětleno, zda je `Počet ActiBonů` volný číselný vstup, nebo select balíčků (screenshot má select).\n- Nejsou uvedeny konkrétní hranice balíčků ani chybová hláška při hodnotě mimo rozsah.\n- Není popsáno, jak se projeví AB zdarma v souhrnu (řádek zdarma? nižší cena?)."
 },
 {
  "id": "business/nakup-sluzeb/objednavka-vyber-clenstvi",
  "app": "business",
  "title": "Objednávka - Výběr členství",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-clenstvi",
  "text": "- **Obrázek 1 je zcela mimo téma** (ActiAgenti – uložená hledání místo akčního členství). Pravděpodobně chybně vložený obrázek v BookStacku.\n- **Textem popsané stavy „Akční členství“ (žlutý pruh „Akce! Zvýhodněná cena členství“) a „Neplatný promo kód“ (červené hlášení „Zadaný promokód je neplatný“) nemají žádný screenshot.** Nelze ověřit jejich vzhled ani přesné chování.\n- Text popisuje „modrý pruh Roční členství“ — na screenshotech není modrý pruh, ale černý nadpis + žlutý badge.\n- Obrázek 3 má alt „Neplatný promo kód“, ale zobrazuje končící členství; obrázek 4 má alt „Přehled členství“, ale zobrazuje downgrade.\n- Není popsáno, jak přesně se výběr členství potvrzuje (klik na balíček? tlačítko?) — na screenshotu 2/3 je jen „Zavřít“; na screenshotu 4 je „Vybrat“."
 },
 {
  "id": "business/nakup-sluzeb/podmineny",
  "app": "business",
  "title": "Podmíněný",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/podmineny",
  "text": "- **Minimum AB:** text 10 000 AB vs screenshot 18 000 AB.\n- **Nejvyšší balíček:** text 100 000 AB vs screenshot 120 000 AB (a ceny v textu nejsou vůbec uvedeny).\n- Text popisuje „výběr balíčku AB → potvrzení → kód se uplatní“, ale screenshot neukazuje žádné potvrzovací tlačítko ani způsob výběru řádku (jediné tlačítko je „Zrušit“).\n- Screenshot neukazuje, zda lze 15 000 AB balíček (pod minimem 18 000 AB) vůbec vybrat, nebo je zašedlý/neaktivní — řádek vypadá stejně jako ostatní."
 },
 {
  "id": "business/nakup-sluzeb/nepodmineny",
  "app": "business",
  "title": "Nepodmíněný",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nepodmineny",
  "text": "- Text: „po uplatnění se **sleva** okamžitě projeví v souhrnu i v rekapitulaci“ vs screenshot: „10 000 AB k objednávce zdarma“ (bonus ActiBonů, ne přímá sleva).\n- Kód: text „CZ-06-24-Ab-1“ vs screenshot „CZ-06-24-AB-1“.\n- Chybí screenshot formuláře pro zadání kódu a screenshot souhrnu/rekapitulace po uplatnění."
 },
 {
  "id": "business/nakup-sluzeb/nabidka-na-miru",
  "app": "business",
  "title": "Nabídka na míru",
  "book": "Nákup služeb",
  "url": "https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nabidka-na-miru",
  "text": "- Drobná nekonzistence diakritiky v UI („Promokod“, „Nabídku na míru“) vs text.\n- Není zdokumentován výsledný souhrn po přidání (odkaz na „Souhrn – nabídka na míru“ není v batchi).\n- Není jasné, zda je kód vázán na konkrétního uživatele/firmu (z textu ani obrázku to nevyplývá)."
 },
 {
  "id": "business/muj-ucet-sUe/rozcestnik",
  "app": "business",
  "title": "Rozcestník",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/rozcestnik",
  "text": "- Text (8 kapitol) vs screenshot (10 položek; chybí Zprávy a Nákup služeb v textu, naopak text zmiňuje jen kapitoly, které jsou na screenshotu).\n- Placeholder texty v podtitulcích „Zprávy“ („Něco něco“) a „Firmy a subjekty“ („Vaše firmy a subjekty něco něco“).\n- Rozdílný název/URL obrázku v BookStack odkazu (Kl8muj-ucet.png) vs lokální soubor (business-038-clean.png).\n- Chování zvonku, uživatelského menu a odkazu „Zprávy“ není zdokumentováno."
 },
 {
  "id": "business/muj-ucet-sUe/proces-nakupu-actibonu",
  "app": "business",
  "title": "Proces nákupu ActiBonů",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/proces-nakupu-actibonu",
  "text": "- **Krok 3 vs Krok 4:** text říká, že Krok 3 je „Fakturační údaje a souhrn“ (s tlačítky Zpět a Objednat a zaplatit) a Krok 4 „Potvrzení“ (rekapitulace, Zrušit / Pokračovat). Screenshoty to ukazují podobně, ale Krok 4 je editovatelná obrazovka „Objednávka“ (select balíčku, subjektu, platební metody), ne čistě read-only rekapitulace.\n- **Label checkboxu:** text „Objednáváme službu jako veřejná správa“ vs screenshot 3 „Objednáváme službu jako osoba nepovinná k dani“ vs screenshot 4 „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“.\n- **Čísla:** Krok 2 vybraný 30 000 AB / 29 999 Kč; Krok 3 50 000 AB / 45 000 Kč (celkem 55 659 Kč); Krok 4 25 000 AB / 22 500 Kč (ale DPH a celkem 55 659 Kč); Krok 5 18 000 AB. Screenshoty nejsou jeden konzistentní průchod.\n- **Fio banka:** v Kroku 2 není v seznamu metod, ale v Kroku 3 a 4 je zobrazena jako vybraná platební metoda (Online bankovní převod); seznam metod se tedy mezi kroky liší / mock je nekonzistentní.\n- **Text Kroku 3** zmiňuje „IČO“ a „potvrzení aktuálnosti fakturačních údajů“ (checkbox „Fakturační údaje jsou aktuální“), v Kroku 4 odpovídá checkbox už jen „veřejná správa“.\n- Chybí obrazovka pro „Vyřídit objednávku“ a průběh po odeslání platby."
 },
 {
  "id": "business/muj-ucet-sUe/hlavni-stranka-vypis-transakci",
  "app": "business",
  "title": "Hlavní stránka + výpis transakcí",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/hlavni-stranka-vypis-transakci",
  "text": "- **Filtry:** text „Výpis transakcí … samostatný výpis všech transakcí s filtry“ vs screenshot bez filtrů (pouze stránkování 1 / 892).\n- **Čísla v mocku:** nesedí součet Zůstatku, nesedí horní zůstatek vs Zůstatek v kartě, „Souhrn placených inzercí“ kopíruje hodnoty ActiBonů.\n- **Hlavička:** bez zvonku/notifikací (jen chip uživatele a hamburger), na rozdíl od Rozcestníku (zvonek 26).\n- **Patička:** bez tlačítka „Pro firmy“ (na rozdíl od stránek objednávek), obsahuje „Registrace“.\n- Chybí popis, co přesně znamenají kategorie SILVER/GOLD/PLATINUM v „Souhrnu placených inzercí“ (vypadá jako zkopírované hodnoty)."
 },
 {
  "id": "business/muj-ucet-sUe/vypis",
  "app": "business",
  "title": "Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis",
  "text": "- Text „Výpis objednávek a faktur“ vs screenshot: tabulka obsahuje jen objednávky (číslo, datum, stav, částka), žádné faktury ani odkaz na fakturu.\n- Všechny taby ukazují „(48)“ a seznam jen 3 řádky — nekonzistentní mock.\n- Formát čísla objednávky na výpisu „CZ2030120234897“ vs na detailu „Objednávka 203012569“ a interní číslo „IO36985214789654123“.\n- Stav „Čeká na platbu“ (výpis) vs na detailu stejný label, ale částka 55 695 Kč na výpisu vs 55 659 Kč na detailu.\n- Není popsáno řazení (nejnovější nahoře? screenshot 16.03.2021 je první, další dvě 02.01.2021)."
 },
 {
  "id": "business/muj-ucet-sUe/detail-Usw",
  "app": "business",
  "title": "Detail",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-Usw",
  "text": "- **Tlačítka storna:** text „Pokračovat a Odstranit (červené)“ vs screenshot „Ponechat“ / „Stornovat“ (červené). Text dále uvádí „klik na Stornovat“ → odpovídá.\n- **Tlačítko platby:** text „Akce: klik na Zaplatit“ (pro obecný popis) vs proforma screenshot „Zaplatit online“, online screenshot „Zaplatit“.\n- **Text „možnost stáhnout fakturu“** vs screenshot 3 doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad).\n- **Čísla dokladů:** zaplacená „Pro forma faktura PF-203-01-2023-25“ vs čeká na platbu proforma „Pro forma faktura 40825215697“ (různé mock hodnoty).\n- **Storno u zaplacené objednávky** má být blokované (poznámka pro vývoj) — chybí screenshot blokovaného stavu / chybové hlášky.\n- **Stav po dokončení online platby** (přechod na Zaplacená) není vyfocen; chybí také napojení na „Nedokončená online platba“.\n- Částka na výpisu objednávek „Čeká na platbu“ je 55 695 Kč, na detailu 55 659 Kč (mock nekonzistence)."
 },
 {
  "id": "business/muj-ucet-sUe/vypis-hBL",
  "app": "business",
  "title": "Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL",
  "text": "- **Text vs screenshot běžného uživatele:** „vidí jen svůj profil“ vs read-only seznam 4 uživatelů.\n- **Chybějící uživatel v běžném pohledu:** admin vidí 5 uživatelů (včetně Martiny Tahavé), běžný uživatel 4 (Martina chybí) — není vysvětleno (možná čekající uživatel se nezobrazuje).\n- **Hlavička admin screenshotu:** „Přihlášení“ a „Čeština“ místo uživatelského chipu „frantisek.novak“ + hamburger; logo bez „Business“. Pravděpodobně starší/odlišná varianta UI.\n- Text říká „seznam uživatelů se stavem a právy“ — screenshot zobrazuje stavové badge, ale ne přehled práv v řádku.\n- Název stránky „Výpis“ vs breadcrumb „Uživatelé“ (admin) / „Uživatelské účty“ (běžný uživatel) vs H1 hero „Přehled uživatelů a jejich práv“."
 },
 {
  "id": "business/muj-ucet-sUe/novy-uzivatel",
  "app": "business",
  "title": "Nový uživatel",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel",
  "text": "- **Tlačítko formuláře:** text „Tlačítko Vytvořit“ vs screenshot „Uložit“ (a „Vytvořit“ je až v potvrzovacím modalu).\n- **Povinnost telefonu:** text „povinné je jméno, příjmení a e-mail“ vs screenshot „Telefon *“ s hvězdičkou.\n- **Počet a názvy práv:** text „ukládání ActiBonů, historie objednávek, správa inzercí, správa odpovědí“ (4) vs screenshot 5 checkboxů: „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“.\n- **Validace unikátního e-mailu** a chybový stav nejsou vyfocené.\n- Není popsáno, jak se liší předvolba telefonu (select s vlajkou) při jiné zemi."
 },
 {
  "id": "business/muj-ucet-sUe/detail-uzivatele",
  "app": "business",
  "title": "Detail uživatele",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele",
  "text": "- **Důvod pozastavení členství:** text uvádí „např. z důvodu neuhrazené platby“, jiné stránky (Proces nákupu ActiBonů, Nový uživatel - Nelze přidat) uvádějí „z důvodů ověření identity vaší firmy“.\n- **Mock data:** administrátor „Vincent Šefík“ má e-mail „františk.manazirek@dobrafirma.cz“; předtím v seznamu uživatelů byl Vincent Šefík s vincent.sefik@dobrafirma.cz a František Manažírek s františk.manazirek@dobrafirma.cz.\n- **Text neuvádí** tlačítka „Deaktivovat“/„Aktivovat“, modal „Možnosti“ s konkrétními položkami, štítky členství v hlavičce ani to, že admin detail nemá řádek Stav.\n- **Text u „Odkaz vypršel“** opakuje „Výsledek“ dvakrát (potvrzení odeslání nového odkazu + hlášení, že nový odkaz byl odeslán) — ve skutečnosti jde o dva kroky (potvrzovací modal → success modal).\n- Chybí screenshot pro potvrzení smazání uživatele, úpravu údajů a úpravu práv (jsou na samostatných stránkách).\n- Stav „Čeká se na potvrzení emailu“ na seznamu vs „Čeká na potvrzení uživatele“ v nadpisu stránky."
 },
 {
  "id": "business/muj-ucet-sUe/novy-uzivatel-nelze-pridat",
  "app": "business",
  "title": "Nový uživatel - Nelze přidat",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel-nelze-pridat",
  "text": "- **Chybný obrázek 3:** alt i pozice odpovídají stavu „Neaktivní členství“, ale obsah je „Uprava názvu profilu“ (Amrest a.s. → Amrest) — nesouvisející obrazovka.\n- **Chybí screenshot pro „Neaktivní členství“** (hlášení s tlačítky Zrušit a Objednat členství) — nelze ověřit jeho titulek, ikonu ani text.\n- Text „z důvodu ověření identity vaší firmy“ vs screenshot „z důvodů ověření identity vaší firmy“; jinde na stránkách se objevuje i „ověření vaší firmy“.\n- Není popsáno, jaké číslo/limit uživatelů odpovídá kterému členství (odkaz na Porovnání členství mimo batch).\n- Není vyfocen stav, kdy limit není překročen (přechod na formulář Nový uživatel)."
 },
 {
  "id": "business/muj-ucet-sUe/editace-udaju-uzivatele",
  "app": "business",
  "title": "Editace údajů uživatele",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/editace-udaju-uzivatele",
  "text": "- Stránka [Možnosti](moznosti-RVw.md) popisuje stejný modal odlišně: tlačítka „Zpět / Uložit“ (zde „Zrušit / Uložit“), potvrzení „Opravdu si přejete uložit změny základních údajů?“ (zde „…uložit úpravy základních údajů ?“), hlášení „Úprava základních údajů proběhla úspěšně“ (zde „Základní údaje byly uloženy“). Jde pravděpodobně o dvě vývojové varianty; na stránce Možnosti navíc obr. „potvrzení“ vůbec neodpovídá (viz její poznámka).\n- Není doloženo, zda je Email skutečně needitovatelný, nebo jen předvyplněný (šedý vzhled).\n- Chybí screenshot modulu „úprava základních údajů“ s ikonou tužky, není tedy vidět kontextový řádek/ikona na obrazovce Detailu uživatele.\n- Není uvedena validace telefonu/e-mailu ani chování při nevyplnění povinného pole."
 },
 {
  "id": "business/muj-ucet-sUe/prava-uzivatele",
  "app": "business",
  "title": "Práva uživatele",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/prava-uzivatele",
  "text": "- Text stránky uvádí první právo jako „Může ukládat ActiBony“, screenshot (i stránka Možnosti) ukazuje „Může utrácet ActiBony“.\n- Stránka říká „Otevírá se ikonou tužky v modulu práv“; stránka Možnosti a její screenshoty ukazují vstup přes menu Možnosti → „Upravit práva“. Pravděpodobně existují oba vstupy.\n- Není vysvětlena hierarchie odsazení checkboxů (zda je dítě podmíněné rodičem, nebo jen vizuální seskupení).\n- Není známa přesná chybová hláška při pokusu nechat účet bez administrátora.\n- Text na stránce uvádí titulek „Práva uživatele“, ale modal má titulek „Úprava oprávnění“."
 },
 {
  "id": "business/muj-ucet-sUe/moznosti-RVw",
  "app": "business",
  "title": "Možnosti",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-RVw",
  "text": "- **Obr. 4 je špatný obsah** (modal „Kde hledám práci“ místo potvrzení „Úprava základních údajů“) — potvrzení je doloženo jen na stránce Editace údajů uživatele.\n- Neshoda tlačítek/hlášek mezi stránkami Možnosti vs Editace údajů uživatele: `Zpět/Uložit` vs `Zrušit/Uložit`, „Úprava základních údajů proběhla úspěšně“ vs „Základní údaje byly uloženy“, potvrzení „změny“ vs „úpravy“, „Zpět/Uložit“ vs „Zrušit/Uložit“ u práv.\n- Text deaktivačního potvrzení s nabídkami („…změnit mu přiřazení k nabídkám, aby mohl…?“) je v rozporu se screenshotem („…zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“).\n- Text checkboxu u smazání: „Uvědomuji si, že smazání uživatele je nevratné!“ vs screenshot „Uvědomuji si že smazání uživatele je nevratná akce“.\n- Obr. 13 (deaktivace bez nabídek hotovo) ukazuje „Martina Tahavá“, ačkoli obr. 12 potvrzuje „Norbert Makaví“; jméno je pravděpodobně jen placeholdrem v mocku.\n- Na obr. 19 je checkbox „Uvědomuji si…“ nezaškrtnutý, přesto tlačítko „Smazat“ nevypadá jako disabled (na rozdíl od obr. 1 ve Smazat firmu, kde je světle růžové). Není jasné, zda je validace opravdu vynucená na klientovi.\n- Chybí screenshot chybového stavu „poslední administrátor“ (blokace deaktivace/smazání).\n- Obr. 16–17 ukazují u výběru převodu tlačítko „Zpět“ a u deaktivace obr. 9 „Zrušit“ — drobná nekonzistence."
 },
 {
  "id": "business/muj-ucet-sUe/firmy-a-subjekty-vypis",
  "app": "business",
  "title": "Firmy a subjekty – Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firmy-a-subjekty-vypis",
  "text": "- Text stránky obsahuje překlepy „Inzertního profilu“ (screenshot „inzertního profilu“) a „ZadáníPo přidání další firmy…“ (spojené nadpisy) — jde jen o formátování zdroje.\n- V mocku jsou IČO firem zjevně vymyšlená (89604977, 27604977, 37604977, 61604977, 53604977) a firma „Amrest a.s.“ vs „American restaurant s.r.o.“; nejde o reálná data.\n- Text popisuje stav „Firma neprošla schvalovacím procesem“, screenshot alert používá text „Firmu nebylo možné ověřit“ — tj. „neprošla“ = „nepodařilo se ověřit“.\n- Není vysvětleno, kdo a kde schvaluje tiket (admin/backoffice), ani zda lze zamítnutou firmu znovu odeslat k ověření (patrně přes kontakt/support).\n- Není vidět, zda je na kartu firmy možné kliknout celou plochu, nebo jen na název (detail se otevírá z výpisu firem)."
 },
 {
  "id": "business/muj-ucet-sUe/registrace-nove-firmy",
  "app": "business",
  "title": "Registrace nové firmy",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/registrace-nove-firmy",
  "text": "- Text 3. kroku uvádí „tlačítka Upravit, Pokračovat a Zadat znovu“; ve screenshotu je `Upravit` odkaz v patičce karty (s tužkou), `Pokračovat` teal tlačítko a `Zadat znovu` outline tlačítko. Věcně souhlasí.\n- Text 4. kroku zmiňuje „potvrzení vlastnictví“, screenshot má zaškrtnutý checkbox `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu`; není vidět, zda je nezaškrtnutý stav blokující.\n- Krok 4/5 říká „Tlačítka Zrušit a Registrovat“ — odpovídá.\n- Není doložena obrazovka pro „Upravit“ (editace načtených údajů) ani chybové stavy (neplatné IČO, firma nenalezena, nenačtení rejstříku).\n- Krok 3 text: „Zařazení subjektu: Ziskový“, modal: „Zařazení: Ziskový subjekt“ — drobný rozdíl labelu.\n- „Google Czech Republic s.r.o.“, IČO 27604977, adresa Stroupežnického 3191/17 jsou mock data."
 },
 {
  "id": "business/muj-ucet-sUe/detail-firmy",
  "app": "business",
  "title": "Detail firmy",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-firmy",
  "text": "- U „Firmy nebyla schválena“ i „Firma se schvaluje“ je vyplněné `Datum ověření 13.02.2022`, což nedává smysl (firma ještě neověřena) — pravděpodobně mock data.\n- Všechny varianty ukazují stejné datum ověření i pro aktivní stav; není popsáno, kdy se datum ověření nastavuje.\n- Není popsáno, kdy přesně nastane stav „Neaktivní bez alertu“ (obr. 4) vs „Neaktivní – nebyla schválena“ vs „Neaktivní – schvaluje se“ (patrně deaktivovaná dříve aktivní firma).\n- Text popisuje „Detail firmy“ jako modal s akcí Možnosti; na obr. 1 chybí tlačítko Možnosti (jen Zavřít).\n- Není vysvětleno, proč je u neschválené firmy dostupné Smazat, ale u rozepsané schvalované jen Zavřít."
 },
 {
  "id": "business/muj-ucet-sUe/moznosti-firmy",
  "app": "business",
  "title": "Možnosti firmy",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-firmy",
  "text": "- Stránka se jmenuje „Možnosti firmy“, ale modal má v hlavičce jen „Možnosti“.\n- Není vidět, zda se modal otevírá jako samostatný dialog nad detailem firmy, nebo nahrazuje obsah detailu (patrně overlay).\n- Není doložen stav, kdy je `Smazat` nebo `Aktivovat` nedostupné (blokace se řeší až v potvrzovacím dialogu)."
 },
 {
  "id": "business/muj-ucet-sUe/aktivovat-firmu",
  "app": "business",
  "title": "Aktivovat firmu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/aktivovat-firmu",
  "text": "- Text uvádí hlášku s tečkou „Tato firma byla úspěšně aktivována.“, screenshot bez tečky.\n- Není popsáno, zda je aktivace vázána na nějaké podmínky (např. ověření firmy, členství) — na rozdíl od deaktivace/smazání zde žádná blokace zmíněna není.\n- Verze screenshotů (`-v3`, `-v4`) naznačuje opakované úpravy mocku."
 },
 {
  "id": "business/muj-ucet-sUe/deaktivovat-firmu",
  "app": "business",
  "title": "Deaktivovat firmu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/deaktivovat-firmu",
  "text": "- Text uvádí „Firma je přiřazená k inzertnímu profilu“ (s překlepem); screenshot v contact sheetu odpovídá textu (drobné písmo, nelze 100% rozlišit „přiřazená“ vs „přiřazená“).\n- Text uvádí hlášku s tečkou „Tato firma byla úspěšně deaktivována.“, screenshot bez tečky.\n- Není popsáno, zda lze deaktivovat firmu, která je `Fakturační subjekt` (hlavní firma účtu) — pravděpodobně by mohla být vázána na inzertní profil, ale není doloženo.\n- Není vysvětleno, co se stane s nabídkami firmy po deaktivaci (na rozdíl od uživatele)."
 },
 {
  "id": "business/muj-ucet-sUe/smazat-firmu",
  "app": "business",
  "title": "Smazat firmu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/smazat-firmu",
  "text": "- Text uvádí důvod „Firma je přiřazená k inzertnímu profilu“ (překlep); screenshot odpovídá (drobný text).\n- Text uvádí výsledek s tečkou „Tato firma byla úspěšně smazána z účtu.“, screenshot bez tečky.\n- Není popsáno, zda se smazáním firmy se mažou i její nabídky/historie, nebo jen odpojí od účtu.\n- Není doloženo, zda je blokace „přiřazená k inzertnímu profilu“ stejná i pro neschválenou firmu (v Detailu neschválené firmy je tlačítko Smazat dostupné).\n- Není vysvětleno, zda může uživatel smazat hlavní `Fakturační subjekt` účtu."
 },
 {
  "id": "business/muj-ucet-sUe/detail-TBt",
  "app": "business",
  "title": "Detail",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-TBt",
  "text": "- Text nadpisu uvádí „Nevyvěřeno“ (překlep); screenshot má `Neověřeno`.\n- Text: „údaje firmy a oranžové upozornění na neověřený stav“ — screenshot 1 žádné upozornění/alert nemá, pouze žlutý badge `Neověřeno`.\n- Text popisuje stav „Nepodařilo se ověřit“ jako „účet čeká na ruční ověření“, ale screenshoty i stránka Nepodařilo se ověřit ukazují samoobslužné ověření kódem z datové schránky (tlačítka Ověřit → Vložit ověřovací kód).\n- Na screenshotu 2–4 je v hlavičce navíc `Členství je pozastaveno`, což text této stránky vůbec nezmiňuje.\n- Screenshot 5 je starší (zachycuje browser chrome a URL `http://www.actijobs.cz`) vs čisté screenshoty 1–4, 6; obsahově ale odpovídá.\n- Chybí stav „Ověřeno bankovním účtem s upravenými daty“ popsaný v textu — screenshot 5 ho zobrazuje, ale badge je stále jen `Ověřeno bankovním účtem` + barevná pole (žádný zvláštní stavový štítek).\n- Není popsáno, jak se ověření bankovním účtem spouští (automaticky? uživatelem?) — na stránce není žádné tlačítko pro bankovní ověření.\n- Text zmiňuje „změnová vrstva“ jen v poznámce pro vývoj; nejsou popsány důsledky pro fakturaci."
 },
 {
  "id": "business/muj-ucet-sUe/uprava-fakturacnich-udaju",
  "app": "business",
  "title": "Úprava fakturačních údajů",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/uprava-fakturacnich-udaju",
  "text": "- Text 2. kroku: „pole Název subjektu, Adresa, IČO, DIČ, Typ poplatníka DPH, Stát... tlačítka Zpět / Pokračovat“ vs screenshot: `Název společnosti`, `IČO`, `DIČ` (+ checkbox `Nejsme plátci DPH`), `Země sídla *`, `Ulice a číslo popisné/orientační *`, `Město *`, `PSČ *`, tlačítka `Zrušit / Pokračovat`. Žádné pole „Typ poplatníka DPH“ ani „Stát“ v tomto znění; „Adresa“ je rozdělena na Ulice/Město/PSČ.\n- Text uvádí tlačítko „Zpět“ ve formuláři, screenshot má „Zrušit“.\n- Text varování říká „Aktualizovali jste naposledy …“, screenshot `Aktualizováno z rejstříku 04.11.2023 - 15:35`.\n- Varování o DIČ (interní kontrola až 48 h) je na screenshotu 5, ale text stránky ho vůbec nezmiňuje.\n- Varianta s přidáním města `Praha 6 - Dejvice` a křížkem × není v textu popsána (pravděpodobně našeptávač/validace města proti rejstříku).\n- Není popsáno, zda lze měnit i IČO (na screenshotu bez ikony tužky) a kdo schvaluje tiket `Schválení fakturačních údajů`.\n- Není popsán chybový stav validace povinných polí."
 },
 {
  "id": "business/muj-ucet-sUe/nepodarilo-se-overit",
  "app": "business",
  "title": "Nepodařilo se ověřit",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nepodarilo-se-overit",
  "text": "- Text 2. kroku: „Výsledek: pole pro vložení kódu… Co je vidět: stejné okno s vyplněným kódem.“ Obr. 3 ukazuje **prázdné** pole, obr. 4 je stránka s tlačítkem `Vložit ověřovací kód`, ne okno s vyplněným kódem — chybí důkaz stavu s vyplněným kódem.\n- Text u Kroku 2 říká „Akce: klik na Odeslat kód → pole pro vložení kódu“; není jasné, zda jde o stejný modal přepnutý na krok 2 (screenshot 3 má podtitulek `Vložení ověřovacího kódu`), nebo nové okno.\n- Text o omezení pokusů je jen v poznámce pro vývoj; chybí číslo limitu, hláška po vyčerpání i UI stav.\n- Není doloženo chování odkazu `Klikněte zde` (opětovné odeslání kódu? nový kód? cooldown?).\n- Není popsáno, zda lze ověření dokončit i jinak (bankovním účtem) z tohoto stavu — tlačítko `Ověřit` vede na kód z datové schránky.\n- Text hlášky úspěchu má neobvyklý slovosled „Ověření společnosti identity proběhlo úspěšně“ — přesně dle screenshotu."
 },
 {
  "id": "business/muj-ucet-sUe/nastaveni-uctu",
  "app": "business",
  "title": "Nastavení účtu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-uctu",
  "text": "- Rozpor v odkazech: tato stránka má URL `.../page/nastaveni-uctu`, ale stránky Sprava e-mailů i Sprava zařízení odkazují „Nastavení účtu“ na `.../page/rozcestnik`. Jde nejspíš o dvě různé/duplicitní stránky nebo přesunutý slug – v BookStacku je potřeba ověřit, která je kanonická.\n- „Změna hesla“ a „Změna e-mailu“ nemají žádné zadání (čeká na podklad) – chybí UI, validace, chybové stavy.\n- Není popsáno, kdo je „admin“ (admin účtu vs. admin portálu) a kde přesně je „správa uživatelských účtů“.\n- Není popsáno, které položky vidí podúčet (jen zákaz změny e-mailu je explicitní)."
 },
 {
  "id": "business/muj-ucet-sUe/sprava-zasilanych-e-mailu",
  "app": "business",
  "title": "Správa zasílaných e-mailů",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zasilanych-e-mailu",
  "text": "- Název: stránka i nadpis tvrdí „Správa zasílaných e-mailů“, screenshot breadcrumb i veřejný nadpis mají „zasíláných emailů“ (krátké í) – sjednotit.\n- Skupinový přepínač u „Informační emaily“ je na obou screenech vizuálně vypnutý (bílý obrys), ale podpoložky jsou zapnuté (teal). Není vysvětleno chování master toggle (tri-state? nezávislý? jen dekorativní?).\n- Text říká, že veřejná varianta je pro „uživatele, který není přihlášen nebo je přihlášen jako jiný uživatel“ – není popsáno, jak se pozná/ověří vlastník odkazu (token v URL?) a zda lze nastavení měnit bez přihlášení.\n- Chybí popis ukládání (auto-save po přepnutí? žádné tlačítko Uložit na screenshotu) a chybových stavů.\n- V obrázku 1 je „Copyright © 2015 ActiUnit s.r.o.“, v obrázku 2 „©2023 ActiJobs.com“ – různé patičky (starší vs. novější screenshot)."
 },
 {
  "id": "business/muj-ucet-sUe/sprava-zarizeni",
  "app": "business",
  "title": "Správa zařízení",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zarizeni",
  "text": "- Text: „Byl jste odhlášen **z** tohoto zařízení.“ vs. screenshot: „Byl jste odhlášen **s** tohoto zařízení“ (gramatická chyba v UI).\n- Není popsáno, odkud se berou data o zařízení (User-Agent parsing OS/prohlížeč/verze) a lokalita (IP geolokace) a jak často se aktualizují.\n- Není popsáno, zda „Odhlásit všechny“ odhlásí i aktuální zařízení (tedy odhlásí uživatele i z právě používaného prohlížeče) a co se stane uživateli po odhlášení aktuálního zařízení.\n- Chybí popis limitů (max. počet zobrazených zařízení, stránkování) a řazení seznamu."
 },
 {
  "id": "business/muj-ucet-sUe/zruseni-uctu",
  "app": "business",
  "title": "Zrušení účtu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/zruseni-uctu",
  "text": "- „Stav: čeká na podklad“ – celá stránka je jen slovní koncept; chybí obrazovky, kroky několikařázového potvrzení, texty hlášek i tlačítek.\n- Není dopsáno, co se stane po uplynutí 30 dnů.\n- Není popsáno, co se během uspání stane s daty účtu (zda jsou viditelná pro uchazeče, zda inzeráty zmizí).\n- Není popsáno oprávnění: kdo smí účet zrušit (admin vs. každý uživatel vs. podúčet).\n- Text „na venek“ je překlep (správně „navenek“)."
 },
 {
  "id": "business/muj-ucet-sUe/vypis-2Ca",
  "app": "business",
  "title": "Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-2Ca",
  "text": "- Text říká „Schvalování probíhá ve **všech** dnech“, screenshoty (056, detail 065/067/069, modal 059/061) ukazují „ve **všední** dny“ – věcný rozpor (víkendy ano/ne).\n- Obrázek 2: karta „Burger King“ má v pruhu „Název \"Starbucks\" nebyl schválen“ a karta „????“ má „Profil nebyl schválen“ – mock data jsou záměrně promíchaná (název v pruhu neodpovídá názvu karty), je potřeba brát jako ilustraci stavů, ne dat.\n- Text u varianty „Profil nebyl schválen“ říká „důvody jsou uvedeny v pruhu“, ale screenshot ukazuje v pruhu jen obecný text o nemožnosti ověření názvu + kontakty (stejný text jako u „Název … nebyl schválen“).\n- Odkaz „více zde ›“ nemá v dossieru uvedený cíl.\n- Není popsáno, kolik profilů může účet mít (limit) a zda lze profily řadit/stránkovat (při 5 kartách ne).\n- Modal Možnosti na screenshotu je pro neaktivní profil (Aktivovat), chybí screenshot aktivního profilu s „Deaktivovat“ (text to tvrdí)."
 },
 {
  "id": "business/muj-ucet-sUe/pridat-profil",
  "app": "business",
  "title": "Přidat profil",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/pridat-profil",
  "text": "- Doba schválení: stránka i detail (061) říkají max. 48 h, modal na screenshotu 059 říká „maximálně 24h“; text stránky Detail i Stavy a pravidla tvrdí, že 48 h je všude.\n- „ve všední dny“ na screenshotu 059/061 vs. text „ve všech dnech“ (a „ve všechny dny“).\n- Tlačítko „Pokračovat“ je na screenshotu 057 (prázdný formulář) teal – text tvrdí, že je aktivní až po vyplnění povinných údajů; chybí screenshot disabled stavu.\n- Nekonzistentní mock data mezi krokem 2 (058), rekapitulací (059) a detailem (061): odkazy, poznámka, název profilu v Základních údajích, počet zaměstnanců, obory, label Firma vs. Zaměstnavatel.\n- Není popsáno: validace formátu URL u Odkazu k ověření, limity délek, chybové hlášky, chování „+ Přidat další“ (max. počet odkazů, odebírání), co dělá info ikona u Název profilu, co je „Více info“ odkaz.\n- Není popsán proces ověření „Odkazu k ověření“ a „Poznámky k ověření“ (jen že se odesílají ke schválení spolu s profilem).\n- Chybí popis, co se stane při zavření X u potvrzovacího modalu (vrátí se formulář?) a u success modalu."
 },
 {
  "id": "business/muj-ucet-sUe/detail",
  "app": "business",
  "title": "Detail",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail",
  "text": "- Doba schvalování: stránka Stavy a pravidla i banner na detailu říkají 48 h, ale modal u zablokovaného loga (stránka Logo – úprava zablokovaného, obr. qUTimage) uvádí 24 h (a potvrzení názvu na Přidat profil též 24 h).\n- Text „ve všech dnech“ vs. screenshoty „ve všední dny“.\n- Breadcrumb u obrázků 12–14 je „… - Inzertní profil“ místo „… - Detail profilu“.\n- Obr. 13: text říká, že u čekajícího nového loga nelze logo změnit ani smazat, ale screenshot zobrazuje ikony tužky a koše; není jasné, zda jsou disabled nebo jen vizuálně přítomné.\n- „Zobrazení loga“: text mluví o „přepínačích“ V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel, ale na screenshotu jde o stavové značky ✓/✗ s info ikonou; není jasné, zda jsou klikací (a kdo je mění), ani co přesně znamenají (otevřená otázka i v textu).\n- Hlavička vs. Základní údaje: v aktivním/neaktivním detailu (062/063) je v hlavičce „KFC“, ale Název profilu „Amrest a.s.“; u neschváleného názvu text tvrdí, že profil používá původní název, ale hlavička ukazuje KFC.\n- Chybí screenshot Úpravy základních údajů u neaktivního profilu (v původní dokumentaci omylem screenshot Možností) – uvádí stránka Stavy a pravidla.\n- Stránka Stavy a pravidla tvrdí, že chybí obrazový podklad pro „Nový název nebyl schválen“, ale tato stránka Detail už obrázek 16 (business-070) obsahuje – open question je zastaralá.\n- Hlášky „po schválení profil“ (bez „u“) a „Možné až po schválení názvu profilu“ (místo „profilu“) – nekonzistence textací.\n- Text stránky Detail nepopisuje interakci s kliknutím na tlačítko Možnosti u neaktivního profilu a u stavů se zablokovaným logem (jen že je dostupné).\n- Otevřené otázky přímo v textu: dopad přepínačů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; co se stane s nabídkami a odpověďmi při smazání profilu.\n- Odkazy na stránky, které nejsou v tomto batchi (Nastavení profilu – aktivace/deaktivace/smazání, Název profilu – změna, Firma – změna, Další údaje – úprava) – chování modalů není v dossieru doloženo."
 },
 {
  "id": "business/muj-ucet-sUe/moznosti",
  "app": "business",
  "title": "Možnosti",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti",
  "text": "- Text hlášky „Možné až po schválení názvu profilu“ je v rozporu s logikou (blokace kvůli schvalování profilu, ne jen názvu) – sama stránka Detail to označuje jako nekonzistenci.\n- Stránka nepopisuje, zda se u zablokovaného loga / čekajícího nového loga / čekajícího nového názvu mění nabídka Možností (detail ukazuje jen běžné a „čeká na schválení profilu“ stavy).\n- Není popsáno, co se stane po kliknutí na disabled položku (žádná akce?) a zda jde o tlačítko nebo jen řádek.\n- Rozcestník „Procesy“ na stránce obsahuje i „Nastavení profilu – aktivace, deaktivace, smazání“ a „Stavy a pravidla (interní)“, které na screenshotu modalu nejsou – jsou to jen odkazy v dokumentaci, ne položky UI."
 },
 {
  "id": "business/muj-ucet-sUe/stavy-a-pravidla",
  "app": "business",
  "title": "Stavy a pravidla",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/stavy-a-pravidla",
  "text": "- **Tabulka vs. Detail u stavu Neaktivní**: tabulka zakazuje Aktivovat, Firma i Název s hláškou „až po schválení profilu“; stránka Detail ale popisuje Neaktivní (již schválený) profil s modalem Nastavení „Aktivovat“ a Možnosti dostupnými. Tabulka tak slučuje „Neaktivní“ s „ještě neschválený/čeká na schválení“, což je v rozporu s rozdělením stavů (Neaktivní × Odeslán ke schválení).\n- **Chybějící řádek** „Nový název nebyl schválen“ v tabulce stavů; navíc otevřená otázka „Chybí obrazový podklad pro stav Nový název nebyl schválen“ je zastaralá – stránka Detail už obsahuje obrázek business-070 (Detail – nový název nebyl schválen).\n- **48 h vs. 24 h**: stránka tvrdí 48 h u profilu, názvu i loga (a „poslední rozhodnutí má být 48 h všude“), ale screenshoty modalů (Logo – úprava zablokovaného qUTimage, Přidat profil 059) ukazují 24 h.\n- **„ve všech dnech“ vs. „ve všední dny“**: stránka tvrdí všechny dny, screenshoty bannerů a modalů ukazují „ve všední dny“.\n- **Chybí obrazový podklad pro Úpravu základních údajů u neaktivního profilu** – potvrzeno, na stránce Detail takový screenshot není.\n- Otevřené otázky vypsané na stránce: chybí validace formuláře Nový profil (chybové hlášky, formát odkazu, limity délek); není vysvětlený dopad checkboxů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; není popsaný proces ověření u „Odkazu k ověření“ a „Poznámky k ověření“; mazání profilu nemá popsané potvrzení ani důsledky (co s nabídkami a odpověďmi); není stanoven limit počtu profilů na účet.\n- Pravidlo „e-mail + hláška na portálu“ při blokaci – e-mailová notifikace není na žádném screenshotu doložena.\n- „Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu“ – není doloženo UI (žádný screenshot).\n- Text „Schválení profilem adminem“ je překlep (správně „profilem“? míněno „adminem“)."
 },
 {
  "id": "business/muj-ucet-sUe/logo-pridani",
  "app": "business",
  "title": "Logo – přidání",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-pridani",
  "text": "- Minimální velikost: modal „Minimální velikost loga 300x300px“ vs. placeholder na detailu „Minimální velikost fotografie 300x300px“ (terminologie).\n- Není popsána chybová hláška/UI při nevalidním souboru (špatný formát, >5 MB, <300×300 px) – jen seznam validací.\n- Není popsáno, co se stane při „Zpět“ z kroku 2 (vrátí se prázdná dropzóna, nebo zůstane náhled?) a při Zrušit po nahrání souboru.\n- Není popsáno, kdo/co rozhoduje o tom, že profil „má zablokované logo“ vs. „bez loga“ – plyne to ze stavu profilu.\n- Vstupní bod textu „Možnosti → Logo → Upravit“ – u profilu bez loga je položka v modalu Logo stále „Upravit“ (ne „Přidat“), mírně neintuitivní."
 },
 {
  "id": "business/muj-ucet-sUe/logo-uprava",
  "app": "business",
  "title": "Logo – úprava",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava",
  "text": "- Otevřená otázka přímo v textu: tlačítko „Zrušit“ (screenshot) vs. „Zpět“ (původní podklady) při vstupu z okna Možnosti – potvrdit.\n- Chybí popis reakce na nevalidní soubor (chybová hláška, zda lze pokračovat se starým logem).\n- Není popsáno, zda „Upravit stávající logo“ jde i u loga, které bylo dříve zablokováno, nebo jen u běžného (u zablokovaného text říká, že volba není dostupná).\n- Není popsáno, co přesně znamená „logo není zablokované“ v kontextu stavu profilu (Aktivní/Neaktivní/čeká na schválení).\n- Stránka neuvádí, zda změna loga u profilu, který logo mění poprvé po schválení, podléhá nějaké kontrole (pravidla na stránce Stavy a pravidla: zpětná kontrola, tiket jen při nápravě po blokaci)."
 },
 {
  "id": "business/muj-ucet-sUe/logo-uprava-zablokovaneho",
  "app": "business",
  "title": "Logo – úprava zablokovaného",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava-zablokovaneho",
  "text": "- **24 h vs. 48 h**: info box na screenshotu i text stránky uvádějí 24 h; stránky Detail / Stavy a pravidla a rozhodnutí říkají 48 h všude – sjednotit UI text.\n- **Hláška „Logo bylo úspěšně uloženo“** u odeslání ke schválení – má být „Logo bylo odesláno ke schválení“ (nekonzistence k rozhodnutí).\n- Stránka Detail (obr. 067) ukazuje banner „Nové logo bylo odesláno ke schválení / … 48h“, zatímco tento proces v souhrnu slibuje 24 h.\n- Chybí popis chybových hlášek při nevalidním souboru.\n- Není popsáno, zda lze zablokované logo smazat (tlačítko Smazat je v modalu Logo přítomné; matice ve Stavy a pravidla u „Logo zablokováno“ povoluje Logo včetně smazání; u „Nové logo čeká na schválení“ je smazání uzamčeno).\n- Není popsáno, co se stane, když uživatel místo nahrání nového loga klikne na Zablokované logo (není akce) nebo na odkaz „Důvody a řešení“ v detailu."
 },
 {
  "id": "business/muj-ucet-sUe/logo-smazani",
  "app": "business",
  "title": "Logo – smazání",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-smazani",
  "text": "- Text popisuje tlačítko Smazat jako „červené“; na screenshotu je spíš světle červené/růžové (podobný odstín jako Neaktivní štítek) – kosmetická neshoda.\n- Není popsáno, zda se při smazání loga zobrazí ještě nějaká následná ztráta (např. v inzerátech) a zda smazání loga ovlivní příznaky „Zobrazení loga“.\n- Není popsán případ, kdy logo nejde smazat (blokace schvalováním) – text pouze odkazuje na Stavy a pravidla; chybí screenshot disabled stavu.\n- Není popsáno, zda smazání podléhá schválení (u běžného loga ne, u zablokovaného dle matice ano je povoleno)."
 },
 {
  "id": "business/muj-ucet-sUe/firma-zmena",
  "app": "business",
  "title": "Firma – změna",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firma-zmena",
  "text": "- Na screenshotu 3 je `Změnit` aktivní i bez zaškrtnutého checkboxu, ačkoliv text tvrdí, že bez zaškrtnutí nesmí být potvrzení možné – potvrdit, zda má být ve výchozím stavu neaktivní.\n- Nekonzistentní mockup data: název profilu KFC (obr. 3) vs Restaurace Amrest (obr. 4); firma Amrest a.s. (obr. 1) vs Amrest s.r.o. (obr. 3–4); `USAREST sro.` (text) vs `USAREST sro.`/`USAREST s.r.o.`; IČO i DIČ jsou u obou firem stejné (25469874) včetně DIČ bez prefixu CZ.\n- Text stránky má větu banneru s čárkou („existují aktivní nabídky, budou…“), screenshot bez čárky.\n- Otázka: co se stane, když profil nemá aktivní nabídky – zobrazí se checkbox i varování? Text to nerozlišuje."
 },
 {
  "id": "business/muj-ucet-sUe/nazev-profilu-zmena",
  "app": "business",
  "title": "Název profilu – změna",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nazev-profilu-zmena",
  "text": "- **Obrázek 2 je chybný** – místo kroku „Dle firmy, vybráno“ ukazuje „Vybrat uchazeče / Tento uchazeč byl přesunut do sekce \"Vybraní\" / Lenka Malá“; chybí tak důkaz o aktivním tlačítku `Pokračovat` po výběru jiného názvu.\n- Kdy nastane varianta B (přímá úprava existujícího vlastního názvu) a kdy varianta C (odeslání nového vlastního názvu ke schválení)? Z obrazovek není jednoznačné – obojí je režim `Vlastní`.\n- Má se i u varianty B zobrazit informační box o schvalování? (obr. 6 ho nemá).\n- Potvrdit, že změna v režimu `Dle firmy` neprochází schvalováním.\n- Text info boxu uvádí „maximálně 24h“, podle rozhodnutí má být 48 h – sjednotit UI i dokumentaci.\n- Nekonzistence mockup dat: potvrzení B ukazuje nový název `Restaurace Amrest`, výsledek B `Amrest`; nadpis modalu jednou `Úprava názvu profilu`, podruhé `Úprava názvu`; seznam firem obsahuje `Amrest a.s.` i `Amrest` (nejasné, zda jde o název firmy vs vlastní název profilu).\n- Text info boxu mluví o tlačítku „uložit“, ale UI má tlačítko `Pokračovat`.\n- Obr. 9 je duplicitní k výchozímu stavu varianty A – není z něj zřejmé, čím se liší „tvorba“ od „úpravy“."
 },
 {
  "id": "business/muj-ucet-sUe/dalsi-udaje-uprava",
  "app": "business",
  "title": "Další údaje – úprava",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/dalsi-udaje-uprava",
  "text": "- Jak se potvrzuje výběr typu profilu? Screenshot modalu „Typ profilu“ nemá patičku (chybí Zpět/Pokračovat/Uložit) – zda stačí klik na možnost, není jasné.\n- Jsou rozsahy počtu zaměstnanců správně? Mezi `2 000 - 2 499` a `2 499 - 2 999` se překrývá hodnota 2 499 – potvrdit, zda je to chyba mockupu.\n- Má se ukončení nabídek provést i při změně počtu zaměstnanců nebo oborů, nebo jen při změně typu profilu? Text uvádí jen typ profilu.\n- Na screenshotu 3 je červené `Ukončit` aktivní i bez zaškrtnutého checkboxu (obdobně jako u Firmy), text přitom tvrdí, že bez souhlasu ukončení nesmí být možné.\n- Neúplný seznam oborů činnosti (screenshot končí na Hutnictví; v textu je „…“).\n- Nesoulad mockup dat: obr. 1 má vybraný obor Gastronomie, obr. 6 Administrativu; profil se jmenuje KFC (obr. 3–4), ale v úpravě nefiguruje název profilu."
 },
 {
  "id": "business/muj-ucet-sUe/nastaveni-profilu-aktivace-deaktivace-smazani",
  "app": "business",
  "title": "Nastavení profilu – aktivace, deaktivace, smazání",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-profilu-aktivace-deaktivace-smazani",
  "text": "- Není jasné, který stav zachycuje obrázek 4 (aktivace nedostupná, smazání dostupné) – pravděpodobně neschválený profil; chybí popis, jak se profil do tohoto stavu dostane a čím se liší od „čeká na schválení“.\n- Potvrzení smazání je vizuálně stejné jako u aktivace (teal `Pokračovat`), přesto jde o nevratnou akci – doporučeno červené tlačítko a případně potvrzovací checkbox jako u ukončení nabídek.\n- Není definováno, co se stane s nabídkami a odpověďmi navázanými na smazaný profil (soft delete vs tvrdé smazání).\n- Text říká, že deaktivace neukončuje nabídky, jen se pod profilem přestanou zobrazovat nové – není jasné, zda stávající aktivní nabídky zůstanou veřejně viditelné."
 },
 {
  "id": "business/muj-ucet-sUe/moznosti-a-zakladni-udaje-stavy",
  "app": "business",
  "title": "Možnosti a základní údaje – stavy",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-a-zakladni-udaje-stavy",
  "text": "- Nekonzistence hlášky v okně Možnosti: „Možné až po schválení **názvu** profilu“, ale uzamčení se týká celého profilu (čeká na schválení).\n- V okně Úprava základních údajů chybí koncovka: „po schválení profil“ místo „po schválení profilu“ (u obou hlášek).\n- Okno Úprava základních údajů nemá between obrázky zdroj vstupu (kde přesně se otevírá) – vyplývá jen ze souvisejících stránek.\n- Stránka neřeší, jak se profil dostane do stavu „aktivní“ vs „běžně neaktivní“ (řeší stránka Nastavení)."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-odblokovani-nabidky",
  "app": "business",
  "title": "Události – Odblokování nabídky",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-odblokovani-nabidky",
  "text": "- Všechny screenshoty mají jako datum „Před 3 hodinami“/stejné číslo `#0000006` a stejná data (mockup) – u detailu událostí chybí pole Datum vyřízení/Vytvořeno, které mají jiné typy událostí (Schválení loga).\n- Stav „Vyřízeno“ je na obrazovkách jen jako druhý štítek vedle Schváleno/Zamítnuto, ale `Události – Výpis` ho uvádí jako samostatný stav – není jasné, zda může být událost jen ve stavu `Vyřízeno` bez Schváleno/Zamítnuto.\n- Kdo a kde akci Schválit/Zamítnout provádí (admin sekce) není na této stránce popsáno.\n- V oznámení se používá odkaz na `Nabídky - Blokované nabídky`, ale v UI knihy Nabídky se kategorie jmenuje `Blokované` / panel blokovaných nabídek – sjednotit název.\n- Text uvádí „záložka/sekce“ v uvozovkách; screenshoty ukazují tlačítko `Blokované nabídky` jen ve stavu smazaná, v zamítnutém stavu je jen textový odkaz."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-overeni-identity-firmy",
  "app": "business",
  "title": "Události – Ověření identity firmy",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-overeni-identity-firmy",
  "text": "- Text u stavu Schváleno zmiňuje „datum vyřízení a řešitel“ – na screenshotu datum vyřízení chybí (na rozdíl od události Schválení loga, kde je `Vytvořeno`/`Vyřízeno`).\n- Popisek důvodu se v každém stavu jmenuje jinak (`Důvod neověření identity`, `Důvod neschválení identity`, `Důvod automatického neschválení identity`) – sjednotit.\n- U schváleného stavu je zobrazen „Důvod neschválení identity“, i když byla žádost schválena – pravděpodobně jde o původní důvod automatického neúspěchu; nejasné, zda má pole u schváleného stavu být.\n- Chybí popis, co přesně uživatel při registraci vyplňuje a jak „platební metoda“ ověřuje identitu (mimo rozsah stránky).\n- Všechny stavy mají stejné číslo `#0000006` a stejná data (mockup)."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-prevzeti-jiz-zaregistrovane-firmy",
  "app": "business",
  "title": "Události – Převzetí již zaregistrované firmy",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-prevzeti-jiz-zaregistrovane-firmy",
  "text": "- Text uvádí, že detail zobrazuje „datum vyřízení a řešitel“ u Schváleno – screenshot datum vyřízení nemá.\n- Text uvádí „ověření inzerenta“ v seznamu polí – na screenshotu není jako samostatné pole (nejspíš jde o e-mail/telefon).\n- Mockup: firma k převzetí `Google Czech Republic s.r.o.` má stejnou adresu/IČO/DIČ jako Amrest v jiných událostech (Platnéřská 191/6, IČO 27604977) – mockup data.\n- Není popsáno, jaké podmínky vedou ke Schválení vs Zamítnutí převzetí (jen důvod zamítnutí „má ověřenou identitu a majitele“).\n- Chybí vazba na obrazovku registrace, kam se po schválení pokračuje (mimo stránku)."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-schvaleni-fakturacnich-udaju",
  "app": "business",
  "title": "Události – Schválení fakturačních údajů",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-fakturacnich-udaju",
  "text": "- Text zmiňuje tlačítko `Zobrazit fakturační údaje` jen u stavu Schváleno, ale screenshot ho má ve všech třech stavech – sjednotit popis.\n- Rozdíl mezi textem a screenshotem: text „otevře detail“ vs. tlačítko v hlavičce sekce `Upravované údaje`; cílový detail fakturačních údajů není v této stránce specifikován.\n- Text uvádí „původní a nové DIČ“; screenshot ukazuje formát `- DIČ: …` / `+ DIČ: …` bez vysvětlení legendy (lze odvodit mínus=staré, plus=nové).\n- Mockup: všechny stavy mají stejné číslo události `#0000006` a stejná data; chybí pole data vytvoření/vyřízení (na rozdíl od Schválení loga).\n- Není popsáno, které další fakturační údaje (kromě DIČ) lze měnit a zda lze měnit více údajů najednou."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-schvaleni-loga",
  "app": "business",
  "title": "Události – Schválení loga",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-loga",
  "text": "- Mockup: zamítnuté logo je stejné KFC logo jako schválené, přesto je důvodem „erotický symbol“ – jen ukázková data.\n- Ve stavu `Vyřizuje se` je `Vytvořeno` bez času (`01.02.2025`), v ostatních stavech s časem (`01.02.2025 - 11:32`) – sjednotit formát.\n- Badge zvonku v hlavičce se liší mezi screenshoty (24 vs 26) – mockup.\n- Text i screenshot potvrzují „datum vyřízení“ jen po vyřízení; nejasné, zda se datum vyřízení plní automaticky při rozhodnutí.\n- Není popsána validace samotného nahrání loga (formáty, velikost) – patří k procesu nahrání loga."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-schvaleni-nazvu-inzertniho-profilu",
  "app": "business",
  "title": "Události – Schválení názvu inzertního profilu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-nazvu-inzertniho-profilu",
  "text": "- Popisek sekce odkazů se liší: ve Schváleno je „Odkazy na ověření názvu profilu“, ve Vyřizuje se „Vaše odkazy na ověření názvu profilu“, v Zamítnuto „Odkazy na ověření názvu profilu“ – sjednotit.\n- V zamítnutém stavu je diff otočený (`+ KFC` / `- Kentucky fried chicken`), ve schváleném `- KFC` / `+ Kentucky fried chicken` – odvoditelné jako „aktuální vs. požadovaný“, ale není to nikde popsáno; doporučit vysvětlující legendu.\n- Mockup: oba odkazy mají stejnou hodnotu `www.amrest.cz/KFC` (test „Přidat další“).\n- Chybí datum vytvoření/vyřízení (na rozdíl od Schválení loga) – sjednotit napříč detaily událostí.\n- Není popsána lhůta schvalování (24 h vs 48 h z `Název profilu – změna`)."
 },
 {
  "id": "business/muj-ucet-sUe/udalosti-vypis",
  "app": "business",
  "title": "Události – Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-vypis",
  "text": "- Text uvádí stav `Vyřízeno` jako samostatný stav („událost je uzavřená“), ale na screenshotu je `Vyřízeno` vždy jako druhý štítek vedle `Schváleno`/`Zamítnuto`, nikdy samostatně – není jasné, zda existuje událost jen ve stavu `Vyřízeno`.\n- Relativní čas `Před 3 hodinami` vs. absolutní data `DD.MM.RRRR` – není popsáno pravidlo přepnutí formátu.\n- Není popsán prázdný stav výpisu ani chování při 0 událostech.\n- Není popsáno řazení (odhad: nejnovější první) ani možnost filtrovat podle typu/stavu.\n- Chybí vysvětlení badge `26` u zvonku (počet neupozornění? notifikací?).\n- Mockup: stránkování `1 / 892` je zřejmě převzaté z knihy Nabídky (stejné číslo 892 jako u výpisu nabídek)."
 },
 {
  "id": "business/nabidky-4To/vypis",
  "app": "business",
  "title": "Výpis",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis",
  "text": "- Text: „stránkováním a tlačítkem Načíst další“ vs. screenshoty: stránkování `< 1 / 892 >`, žádné `Načíst další`.\n- Text: karta obsahuje „mzdové rozpětí“, „informaci o publikaci (Hotová nabídka, Vytvořeno, Aktualizováno)“ a „tři tečky pro možnosti“ – na screenshotu nic z toho není: je tam štítek balíčku (PLATINUM/BRONZE/GOLD/SILVER), štítek `do 16.12.2023 (26 dní)` / `16.12.2023` a jen lupa (bez tří teček).\n- Text: „tlačítko Zrušit filtry“ – na screenshotu filtry jen jako štítky s `×`, tlačítko Zrušit filtry není.\n- Text: kategorie Blokované = „seznam nabídek se stavem blokace“ – screenshot blokované ukazuje oranžový panel a běžné aktivní karty bez stavu `Blokovaná`; badge Aktivní je `1569/1` (neznámý význam, pravděpodobně 1 blokovaná navíc).\n- Screenshot Koncepty: hlavička říká „4 nabídky“, ale viditelné jsou 3 karty; záložka říká 19.\n- Text: Koncepty mají „akce“ (množné číslo) – screenshot má jen lupu.\n- Počet „4 nabídky“ na stránce při stránkování 1/892 (892 stran × 4 = 3568, ale součet záložek 1569+569+19=2157) – mockup čísla nesedí.\n- Lokalita „Německo, Belgie, Holansko“ – překlep (Holandsko) v mockupu.\n- Chybí popis, jak přesně se otevírá panel blokovaných nabídek (klik na `1 nabídku`? nebo záložka?) a kde je tlačítko pro přechod na `Blokované` (na screenshotu není 4. záložka, jen oranžový panel).\n- Text řadí „Blokované“ mezi kategorie vedle Aktivní/Neaktivní/Koncepty, ale UI ho řeší oranžovým panelem."
 },
 {
  "id": "business/nabidky-4To/nahled-nabidky",
  "app": "business",
  "title": "Náhled nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nahled-nabidky",
  "text": "- Text v úvodu říká, že v hlavičce je vždy titulek „Náhled nabídky“, ale obr. 3 (koncept) má titulek „Náhled konceptu“.\n- Text tabulky uvádí jazyky „Angličtina B2, Čeština B2, Němčina, Italština“, screenshoty zobrazují Čeština B2 a Angličtina B2 jako požadované (s úrovní) a Němčina/Italština jako výhodou bez úrovně.\n- V náhledu jsou benefity duplicitně ve dvou sloupcích (zjevný mockup artefakt); v konceptu chybí sekce Benefity a jazyky.\n- Screenshoty neukazují samotné okno „Možnosti“ (odkazují na stránku Možnosti podle stavu), ani cílovou stránku „důvody a řešení blokace“.\n- Odkaz „naleznete zde“ je v textu popsán obecně; není jasné, zda vede na detail blokace, nebo na jinou stránku.\n- Není popsáno, zda „Možnosti“ v patičce jsou dostupné i v konceptu (screenshoty konceptu tlačítko Možnosti mají)."
 },
 {
  "id": "business/nabidky-4To/stavy-nabidky",
  "app": "business",
  "title": "Stavy nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-nabidky",
  "text": "- Text tvrdí „Nabídka se může nacházet ve čtyřech stavech“, ale výpis má jen 3 záložky (Blokovaná není záložka, projevuje se bannerem „Blokované nabídky“ v Aktivní).\n- Akce podle stavů zde: Aktivní „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit“; Neaktivní „Upravit, Inzerovat, Odpovědi, Kopírovat, Smazat“; Koncept „Upravit, Kopírovat, Smazat; Inzerovat nedostupné“; Blokovaná „Upravit, Odpovědi; Odblokovat nabídku“. To je v rozporu s tabulkou na stránce Stavy a pravidla (lišta akcí Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci a Koncept s tlačítkem Inzerovat).\n- Formulace „Odblokovat nabídku“ (zde) vs „Odblokovat inzerci“ (Stavy a pravidla).\n- Není vysvětleno, proč má Blokovaná jen akce Náhled/Upravit/Odpovědi a jak se liší od obrazovky úprav (na stránce Stavy a pravidla je lišta Náhled · Uložit · Odblokovat inzerci).\n- Počty záložek (1569, 569, 19) a „1/892“ jsou vzorová data."
 },
 {
  "id": "business/nabidky-4To/filtry-a-hledani",
  "app": "business",
  "title": "Filtry a hledání",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/filtry-a-hledani",
  "text": "- Label „Inzertní profil“ je oranžový (odlišný od ostatních černých labelů) – význam není vysvětlen (možná zvýraznění/placeholder chyba mockupu).\n- V modálu „Kontaktní osoba“ mají všechny tři osoby e-maily s prefixem „frantisek.“ (mockup data), přestože jména jsou Karel/Adam – pravděpodobně kopírovaný placeholder.\n- Text říká „tlačítko Zobrazit nabídky“, screenshoty mají dynamický počet „Zobrazit 135 nabídek“.\n- Není popsáno, jak se chová filtr „Typ úvazku“ položka „Brigáda“ (oranžová) – zda je to jen vizuální odlišení nebo speciální hodnota.\n- Není jasné, zda hledání „Hledání“ je nad všemi stavy (screenshot obsahuje Aktivní, Neaktivní i Koncept) nebo jen nad aktuální záložkou – screenshot ukazuje mix stavů v jednom výsledku, tedy hledání napříč stav.\n- Chybí popis chování při nula výsledcích hledání a chování po aplikaci filtrů (reset, počet stránek)."
 },
 {
  "id": "business/nabidky-4To/nova-nabidka-stranka",
  "app": "business",
  "title": "Nová nabídka – stránka",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nova-nabidka-stranka",
  "text": "- Chybí tlačítko „VIP Plus“ na screenshotu celého formuláře (text ho uvádí jako akci); není jasné, zda je samostatné, nebo jen v jiném stavu/úpravě.\n- Odlišné názvy sekcí mezi textem a screenshotem (Vzdělání a praxe vs Vzdělání a praxe uchazeče; Jazyky vs Znalost jazyků; Řidičské oprávnění a vozidlo uchazeče vs Řidičské oprávnění; Mzda a benefity vs Nabízená mzda a benefity).\n- „Nová nabídka – stránka“ popisuje zároveň „úpravu“? Text řeší jen novou nabídku, ale lišta akcí se mění podle stavu (Aktivní → Zvýhodnit, Blokovaná → Odblokovat inzerci) – řešeno na stránce Stavy a pravidla.\n- Na screenshotu je u „Benefity“ zkomolený placeholder („Brainstorm na prezentaci atp.“) – mockup.\n- „V Inzerent a kontakt“ screenshot ukazuje selecty Inzerent/Kontaktní osoba a Způsob kontaktu; stránka „Inzerent a kontakt“ v batchi není, podrobnosti jinde.\n- Chybí popis chování validace přímo v polích (inline chyby) vs jen souhrnný modál povinných položek."
 },
 {
  "id": "business/nabidky-4To/zakladni-udaje",
  "app": "business",
  "title": "Základní údaje",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zakladni-udaje",
  "text": "- Text v poznámkách zmiňuje překlep v mockupu „Základní útaje“ (v exportu/screenshotu je vidět „Základní údaje“).\n- Text v poznámkách zmiňuje překlep „Dipečer lodní dopravy“ v popisu kategorie (screenshot kategorie Doprava ukazuje drobný popis; na contact sheetu je „Dipečer“ zmíněn jen v poznámkách, obr. 4 popis nečitelný).\n- Poznámka „Skrytý text – v podkladech je Znalost cizých jazyků (cizích), v exportu se nezobrazuje“ – nesouvisí přímo s obrázkem.\n- Tlačítko „Smazat“ v dialogu bez výsledku vs „Přidat jako klíčové slovo“ v Hledání na Public – zadání říká sjednotit (rozpor v UX mezi Business a Public).\n- V obr. 8 se dvakrát opakuje „Specialista doručovacích služeb“ s různými počty (65 / 5) – pravděpodobně mockup duplicita.\n- Není popsáno, co se stane při pokusu přidat 6. profesi (limit 5) – jen počítadlo."
 },
 {
  "id": "business/nabidky-4To/kde-se-prace-vykonava",
  "app": "business",
  "title": "Kde se práce vykonává",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kde-se-prace-vykonava",
  "text": "- V obr. 11 je text checkboxu s „???“ („zobrazí se pouze město nebo jeho čtvrť) ???“) – nedokončené zadání.\n- V obr. 11 jsou šedé nápovědné řádky (Řidič/Místo častého návratu/Obchodní zástupce…) nejasné – vypadají jako vysvětlivky/placeholder, ne finální volby.\n- V příkladu 1 (obr. 12) je v „Kam bude uchazeč cestovat“ Rakousko, ale ve „Vybrané lokality a okolí“ Česká Republika (text to tak popisuje jako „vybraný stát Rakousko a lokalita Česká Republika“) – může být mockup nekonzistence.\n- Text u „V okolí místa časté docházky“ říká „Volitelně lze skrýt přesnou adresu v inzerátu“; screenshot má checkbox s otazníky a odlišnou formulací než u pravidelného pracoviště („celou adresu“ vs „celou adresu (zobrazí se pouze město nebo jeho čtvrť)“).\n- V obr. 13 jsou u „Vybrané lokality a okolí“ zobrazeny jen Jihomoravský a Zlínský kraj, přestože stát Rakousko je nahoře – Rakousko se v seznamu vybraných lokalit neobjevuje; není jasné, zda stát bez lokalit nestačí.\n- Modul místa práce je „stejný jako na veřejné části“ – na této stránce není popsáno, jak přesně se přebírá."
 },
 {
  "id": "business/nabidky-4To/nastaveni-a-parametry-prace",
  "app": "business",
  "title": "Nastavení a parametry práce",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nastaveni-a-parametry-prace",
  "text": "- V plném formuláři (stránka Nová nabídka – stránka, screenshot nova-cely-formular.png) je pole nazvané „Směnnost a styl práce“ s placeholderem „Flexibilní pracovní doba, Noční provoz, Možnost napracovat hodiny, Práce o víkendu/svátcích atp.“ a „Práce vhodná i pro“ s placeholderem „Studenti, Důchodci, OZP atp.“ – tedy starší/jiné názvy a popisy než na této stránce („Směnnost a organizace práce“, přesné číselníkové hodnoty). Rozpor mezi mockupy.\n- Sekce „Zajištěné ubytování“ nemá v modálu tlačítko Hotovo (radio výběr), není popsáno, zda se zavírá kliknutím na volbu nebo X.\n- Text „Pravidla“ neříká, zda je pole „Směnnost a organizace práce“ povinné (v screenshotu má hvězdičku *, ale pravidla uvádějí jako povinné jen Pracovní úvazek a Smluvní vztah). Rozpor/nejasnost.\n- „Práce vhodná i pro“ je označeno bez hvězdičky, ale v plném formuláři sekce „Nastavení a parametry práce *“ má hvězdičku celá – není jasné, které podpole je povinné.\n- Validace čísla hodin (rozsah, max) není specifikována."
 },
 {
  "id": "business/nabidky-4To/vzdelani-a-praxe",
  "app": "business",
  "title": "Vzdělání a praxe",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vzdelani-a-praxe",
  "text": "- Text v nadpisu i popisu používá „Vzdělání a praxe“, screenshot karty má „Vzdělání a praxe uchazeče“ (a plný formulář také). Drobný rozpor v názvu sekce.\n- Modál „Minimální vzdělání“ nemá potvrzovací tlačítko – není přímo ze screenshotu potvrzeno, zda klik na řádek rovnou vybere a zavře, nebo zda je potřeba jiná akce.\n- Není popsáno, zda se výběr vzdělání dá zrušit/vymazat (žádné X v selectu na screenshotu)."
 },
 {
  "id": "business/nabidky-4To/znalost-jazyku",
  "app": "business",
  "title": "Znalost jazyků",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/znalost-jazyku",
  "text": "- Duplicitní úroveň „A2 – Mírně pokročilý“ a „A2 – Začátečník“ – dle poznámky má být jedna A1 (mockup chyba).\n- Popis volby „Jako jeden z možných jazyků“ v modálu končí „???“ (nedokončený text).\n- V obr. 4 je v Požadovaných jazycích Bulharština, v obr. 6 Čeština (mockup nekonzistence); text obou variant zmiňuje.\n- Text pravidla říká „Ke každému jazyku se zadává úroveň (C2 až A2)“, ale rozsah má být C2–A1 (A2 je v mockupu dvakrát).\n- V náhledu (stránka Náhled nabídky) jsou „Jazyky výhodou“ zobrazeny bez úrovně (jen Němčina, Italština), zatímco zde se ke každému jazyku zadává úroveň – není jasné, zda se úroveň u výhod zobrazuje.\n- Modál „Úroveň jazyku“ má tlačítko „Zpět“ místo „Hotovo“ – není popsán návrat/validace.\n- Překlepy v podkladech: „Alespoń“, „cizých“ (mimo screenshoty)."
 },
 {
  "id": "business/nabidky-4To/ridicske-opravneni-a-vozidlo-uchazece",
  "app": "business",
  "title": "Řidičské oprávnění a vozidlo uchazeče",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ridicske-opravneni-a-vozidlo-uchazece",
  "text": "- Číselník „Řidičské oprávnění“ v modálu míchá skutečné skupiny ŘP (A, B, BE) s druhy vozidel (Osobní auto Střední/Vyšší třída, Pickup, Dodávka, Pickup/Dodávka, Nákladní auto…, Kamion) – pravděpodobně mockup chyba; text to popisuje stejně jako screenshot, takže rozpor není mezi textem a obrázkem, ale v návrhu číselníku.\n- Text možnosti uvádí „A – Motocykly, B – Osobní vozidla, BE – Osobní vozidla + přípojné vozidlo, Osobní auto (Střední třída)…“ stejně jako screenshot (bez interpunkce „A - Motocykly“).\n- V náhledu je štítek „Skupina B / Osobní automobil“, což neodpovídá hodnotám číselníku zde („B - Osobní vozidla“) – mockup.\n- Není popsáno, při které z voleb „Vlastní vozidlo uchazeče“ se pole „Možné druhy vozidla“ přesně zobrazí (screenshot vyplněného příkladu má „Požadujeme“; logicky asi Požadujeme a Může využívat vlastní vozidlo, ne Nepožadujeme).\n- Modál „Vlastní vozidlo uchazeče“ bez tlačítka Hotovo (radio výběr).\n- Překlep „způsobolosti“ v mockupu."
 },
 {
  "id": "business/nabidky-4To/modalni-okna",
  "app": "business",
  "title": "Modální okna",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okna",
  "text": "- Text u „Chyba ukládání“ popisuje nadpis „Chyba ukládání“, ale screenshot má titulek „Chyba: (0x200B)“ – rozdíl v názvu (obsahově stejné).\n- Text u „Odejít ze stránky“ uvádí tlačítka „Odejít a Zůstat“ (potvrzuje screenshot); pravidlo říká, že bez změn se okno nezobrazí a přejde se rovnou na výběr inzerce – není popsáno, na jakou konkrétní akci (zda jen u Inzerovat, nebo i u jiných odchodů).\n- Není uvedeno, která pole tvoří úplný seznam povinných položek před uložením vs před inzercí (screenshoty ukazují jen příklad dvou/tří položek; na stránce Stavy a pravidla se mluví i o kontrole před zvýhodněním).\n- Není popsáno chování X u potvrzovacích modálů (zda = Zrušit/Zůstat).\n- Chybí modál pro úspěšné uložení konceptu vs změn (screenshot „Změny byly uloženy“ je společný).\n- Není popsán modál při chybě inzerce/odblokování, jen ukládání."
 },
 {
  "id": "business/nabidky-4To/stavy-a-pravidla",
  "app": "business",
  "title": "Stavy a pravidla",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-a-pravidla",
  "text": "- Rozpor se stránkou `Stavy nabídky`: ta uvádí pro Koncept „Akce: Náhled, Upravit, Kopírovat, Smazat; Inzerovat je nedostupné“, ale tato stránka má v tabulce pro Koncept lištu „Náhled · Uložit · Inzerovat“ s poznámkou „Povinné položky pro uložení konceptu (stačí název pozice) a pro inzerci“. Tedy zda lze z konceptu rovnou inzerovat, nebo je Inzerovat nedostupné.\n- Stránka `Stavy nabídky` uvádí akce „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit / Inzerovat / Smazat / Odblokovat nabídku“; tato stránka mluví jen o liště „Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci“. Jde o dva různé modely (akce na kartě/výpisu vs lišta na stránce nabídky), ale nejsou explicitně provázané.\n- Terminologie: „Odblokovat inzerci“ (zde) vs „Odblokovat nabídku“ (Stavy nabídky).\n- Chybí stav „Nová“ na stránce Stavy nabídky (ta má jen 4 stavy); zde je Nová jako pátý řádek tabulky.\n- Chybí konkrétní seznam povinných položek před zvýhodněním (jen odkaz na Modální okna, kde však modál pro zvýhodnění není vyfocený).\n- Chybí vysvětlení, co je „přechod na zvýhodnění inzerce“ (zvýhodnění typu inzerce? VIP Plus?).\n- Bez screenshotů nelze ověřit vizuální podobu lišty a banneru; odkaz na `Možnosti podle stavu` (stránka mimo batch)."
 },
 {
  "id": "business/nabidky-4To/pruvodce-upgrade",
  "app": "business",
  "title": "Průvodce (upgrade)",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/pruvodce-upgrade",
  "text": "- Stránka je záměrně neúplná: „!!DOPLNIT!! Zadání průvodce vznikne až s upgradem.“ – chybí kompletní zadání, obrazovky, validace.\n- Není jasné, zda má průvodce nahradit, nebo doplňovat současnou jednostránkovou Novou nabídku (text říká, že dnes je jednostránková a průvodce je odložen na upgrade).\n- Počet/pojmenování sekcí průvodce (7) se liší od dnešních 9 sekcí (např. „Vzdělání, praxe a znalosti“ spojuje Vzdělání, praxe + Znalost jazyků; chybí samostatné „Řidičské oprávnění“ – možná součást Parametrů práce, není uvedeno).\n- Není řečeno, zda průvodce bude dostupný i pro úpravu existující nabídky, nebo jen pro novou."
 },
 {
  "id": "business/nabidky-4To/mzda-a-benefity",
  "app": "business",
  "title": "Mzda a benefity",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/mzda-a-benefity",
  "text": "- Obr. 1 nemá hlavičku „Nabízená mzda a benefity *“, obr. 2 a 3 ji mají – pravděpodobně starší/oseknutý screenshot.\n- Poznámka pro vývoj tvrdí, že v mockupu je překlep „Full screan okno benefitů“ a „příspěvky“ – v dodaných screenshotech žádný takový text není (jde o popis staršího mockupu); kategorie je vidět jako „Finanční benefity a příspěvky“.\n- Není jasné, jaké jsou přesné ceny/číselníky benefitů a zda výběr benefitu vyžaduje jiné info; zadání odkazuje na číselníky.\n- Chybí informace o chování při přepnutí režimu (zda se hodnoty zachovají/smažou) a o přesném formátu částky (desetinná místa, měna)."
 },
 {
  "id": "business/nabidky-4To/inzerent-a-kontakt",
  "app": "business",
  "title": "Inzerent a kontakt",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerent-a-kontakt",
  "text": "- Nekonzistentní popisek pole: „Způsob kontaktku“ (starší stav zmíněný v textu), „Způsob kontaktu“ (obr. 2), „Způsob kontaktování“ (obr. 4, 5 a text) – sjednotit.\n- Překlep v příjmení: text „Karel Procant“ vs screenshot „Karel Pracant“.\n- Na obr. 2 je „Amres s.r.o.“ místo „Amrest s.r.o.“.\n- Není jasné, zda lze zaškrtnout Email i Telefon současně (checkboxy vs poznámka „vždy jeden“); validace má vyžadovat alespoň jeden.\n- Pole Poznámka je vidět jen u telefonu (obr. 2 a 4), u e-mailu (obr. 5) chybí – otázka, zda je vázané na kanál, nebo jen chybí v mockupu.\n- Ve stavu s e-mailem je typ inzerce zobrazený jen jako read-only informace bez rádií – ověřit, zda jde o souhrn.\n- Amrest s.r.o. je uveden u KFC i Burger King – ověřit vazby v číselníku."
 },
 {
  "id": "business/nabidky-4To/popis-nabidky",
  "app": "business",
  "title": "Popis nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/popis-nabidky",
  "text": "- Chybí screenshot celoobrazovkového builderu/editoru – nelze popsat jeho pole, toolbar ani potvrzovací tlačítka.\n- V ukázce se stejný seznam odrážek opakuje u všech tří nadpisů – je to placeholder, nebo ukázka reálného obsahu?\n- Není popsána validace prázdného popisu (chybová hláška) ani chování při uložení/zrušení.\n- Není ověřené zobrazení rich textu v náhledu a detailu nabídky (poznámka pro vývoj)."
 },
 {
  "id": "business/nabidky-4To/moznosti-podle-stavu",
  "app": "business",
  "title": "Možnosti podle stavu",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/moznosti-podle-stavu",
  "text": "- Text u blokované bez práva říká „Upravit … nedostupné“ (souhlasí s obr. 8), ale stránka „Proces blokace“ tvrdí, že „Náhled, Upravit a Odpovědi zůstávají dostupné“ – rozpor mezi stránkami.\n- Na stránce „Odblokování nabídky“ je u blokované bez práva zmínka „všechny akce jsou nedostupné“, což neodpovídá aktivnímu Náhledu a Odpovědím na obr. 8.\n- Není popsáno, co přesně dělá „Zvýhodnit“ (viz samostatná stránka Zvýhodnění) a jaké jsou konkrétní texty za „…“ (zvýhodnit/kopírovat/ukončit) – v obrázcích jsou plné texty vidět.\n- Chybí popis stavu „Smazat“ u aktivní nabídky (není dostupné) a chování tří teček na kartě výpisu."
 },
 {
  "id": "business/nabidky-4To/ukonceni-nabidky",
  "app": "business",
  "title": "Ukončení nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ukonceni-nabidky",
  "text": "- **Zásadní rozpor:** text stránky uvádí „červené upozornění »Pokud ukončíte inzerci nabídku Vám vrátíme AB za zbytek doby!«“, ale screenshot ukazuje šedý info pruh s opačným textem „Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“ (a anotace „Pouze pokud je inzerce za AB“). Je třeba rozhodnout, zda se AB vracejí.\n- Povinný checkbox „Uvědomuji si, že akce je nevratná“ ze zadání na žádném screenshotu není – chybí v mockupu.\n- Není jasné, zda se info pruh zobrazuje jen u AB inzerce (anotace naznačuje „Pouze pokud je inzerce za AB“).\n- Screenshot hotovo ukazuje jen tlačítko Ok; není popsán přesměrování po zavření."
 },
 {
  "id": "business/nabidky-4To/smazani-nabidky",
  "app": "business",
  "title": "Smazání nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/smazani-nabidky",
  "text": "- Text v sekci „Smazání konceptu“ uvádí „Co je vidět: potvrzení »Opravdu si přejete smazat tento koncept nabídky?«“ – screenshot potvrzuje; drobná nekonzistence je jen v názvu sekce vs. titulek modalu „Smazat koncept nabídky“.\n- Není popsán přesun zpět na výpis po kliknutí na Ok ani chování při smazání naposledy otevřené nabídky.\n- Chybí zmínka o právu „Smazat“ pro podúčty."
 },
 {
  "id": "business/nabidky-4To/kopirovani-nabidky",
  "app": "business",
  "title": "Kopírování nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kopirovani-nabidky",
  "text": "- Zcela chybí screenshoty – nelze ověřit vzhled potvrzení, průběh přesměrování ani výslednou předvyplněnou obrazovku.\n- Není popsáno, které údaje se přesně kopírují (zda i odpovědi, statistika, inzerce, stav, datum).\n- Není jasné, zda kopírování vyžaduje potvrzovací dialog, nebo rovnou přesměruje.\n- Není popsána validace předvyplněného formuláře ani chování u neplatných/chybějících dat zdrojové nabídky."
 },
 {
  "id": "business/nabidky-4To/vypis-panel-blokovanych",
  "app": "business",
  "title": "Výpis + panel blokovaných",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-panel-blokovanych",
  "text": "- Text: „oranžový panel s počtem blokovaných nabídek a odkazem Zobrazit všechny“ vs. screenshot: „Máte k řešení 1 nabídku“ (žádný text „Zobrazit všechny“).\n- Text tvrdí zobrazení „ve všech kategoriích (aktivní, neaktivní, koncepty)“ – screenshot dokládá jen Aktivní.\n- Není popsán případ více blokovaných nabídek (gramatika „1 nabídku“ vs. „N nabídek“).\n- Není jasné, zda panel vidí všichni uživatelé účtu, nebo jen uživatel s právem odblokovat."
 },
 {
  "id": "business/nabidky-4To/vypis-blokovanych",
  "app": "business",
  "title": "Výpis blokovaných",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-blokovanych",
  "text": "- Text: „u nabídky lze otevřít odblokování nebo upravit nabídku“ – na screenshotu nejsou vidět žádná taková tlačítka, pouze ikona lupy (pravděpodobně náhled/otevření). Není jasné, jak se odtud otevírá odblokování (možná přes Možnosti v náhledu).\n- Překlep v odkazu „nalezneta zde“ (správně „naleznete zde“).\n- Není popsáno, kdo vidí „Výpis blokovaných“ (právo odblokovat vs. bez práva) a zda se liší obsah karet.\n- Stránkování 1/892 je zjevně mockupová hodnota.\n- Chybí popis tlačítka lupy a chování karty po kliknutí."
 },
 {
  "id": "business/nabidky-4To/proces-blokace",
  "app": "business",
  "title": "Proces blokace",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/proces-blokace",
  "text": "- **Vnitřní rozpor:** úvod říká „do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat“, ale sekce „Co může uživatel“ tvrdí „Náhled, Upravit a Odpovědi zůstávají dostupné“ a screenshot Možností (stránka Možnosti podle stavu) má u blokované bez práva „Upravit“ zešedlé a u s právem aktivní. Je třeba sjednotit, zda je „Upravit“ dostupné (a pro koho).\n- Stránka neobsahuje vlastní screenshot Možností blokované nabídky – odkazuje na jiné stránky.\n- Není popsáno, kdo a jak blokaci zadává v Adminu, ani detail „důvody a řešení blokace“ (odkaz „nalezneta zde“).\n- Není specifikováno, jak přesně funguje flag systém podobných nabídek (UI, notifikace).\n- Chybí popis prodloužení inzerce o dobu blokace (jak se projeví v datech Platnost)."
 },
 {
  "id": "business/nabidky-4To/odblokovani-nabidky",
  "app": "business",
  "title": "Odblokování nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/odblokovani-nabidky",
  "text": "- Novější mockup FF Náhled nabídky má zjednodušený jedno-krokový dialog „…Odblokovat inzerci“ místo dvoukrokového procesu – zdokumentovaný rozpor, doporučeno ponechat dvoukrokový.\n- Vlastní text stránky: „Výsledek: bez práva položka Odblokovat nabídku chybí a všechny akce jsou nedostupné“ vs. screenshot i text stránky Možnosti: Náhled a Odpovědi zůstávají aktivní, Upravit je nedostupné. Proces blokace naopak tvrdí, že Upravit zůstává dostupné.\n- Drobné překlepy v UI: „Pro zahrání procesu…“ na obr. 3 (správně „zahájení“), „Přejít na úpravu nabídky >“; „František Omáčka“ vs. v Možnostech „Vendelín Pizděc“ (různé příklady).\n- Není popsána validace/chyba při neúspěšném odeslání žádosti, ani co se stane po schválení/neschválení (viz Výpis blokovaných – stav „nebylo schváleno“).\n- Není jasné, zda je pole Poznámka povinné, ani zda je vázané na změnu nabídky.\n- Chybí popis administrátorského prostředí (tiket) – odkazováno jen v zadání."
 },
 {
  "id": "business/nabidky-4To/inzerce",
  "app": "business",
  "title": "Inzerce",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerce",
  "text": "- **Vyčerpaný limit:** text popisuje červené hlášení „Inzerce již byla vyčerpána“, nedostupné volby a nemožnost pokračovat; screenshot 073 ukazuje jen zešedlý BRONZE s oranžovým „Dosaženo limitu v rámci členství“ a ostatní typy včetně Pokračovat dostupné. Pravděpodobně starší text vs. novější mockup.\n- **Omezený počet vystavení:** text říká „informace o omezení nad seznamem typů inzerce“; screenshot 072 má poznámku „(můžete využít 3x)“ přímo v řádku BRONZE.\n- **Nedostatek AB:** text tvrdí „tlačítko Pokračovat je nedostupné“; na screenshotu 074 i 075 je „Pokračovat“ tyrkysové (aktivní). Není jasné, zda je aktivní, protože je vybraný dostupný typ (SILVER/BRONZE).\n- Screenshot 075 má dva vizuálně vyplněné radio bodíky (BRONZE i SILVER) – chyba mockupu.\n- Text uvádí „stejný stav pro běžného uživatele“ – screenshot 075 nemá tlačítko Dobít, potvrzeno.\n- Chybí popis, kde se peněženka dobíjí („Dobít ActiBony“ vede kam?), a jaké jsou ceny/limity při jiných členských úrovních.\n- Není popsán přesný mechanismus „omezený počet vystavení“ (proč 3×, čí je to benefit)."
 },
 {
  "id": "business/nabidky-4To/modalni-okno-rekapitulace-inzerce",
  "app": "business",
  "title": "Modální okno - Rekapitulace inzerce",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-inzerce",
  "text": "- Text uvádí „grafické zvýraznění (✓)“ – ve skutečnosti je popisek „Grafické zvýraznění (TIP)“ a hodnota je ✓. Kosmetický rozdíl.\n- Není zobrazena chybová větev (nedostatek AB mezi krokem Pokračovat a potvrzením, souběžná změna ceníku).\n- Není popsána obrazovka po potvrzení (přesměrování, success hláška) – odkaz na „Potvrzující stránka inzerce“.\n- Formát „3 000 AB“ vs. jinde „3 000 AB“ – konzistentní, jen „4x“ vs. „4×“."
 },
 {
  "id": "business/nabidky-4To/potvrzujici-stranka-inzerce",
  "app": "business",
  "title": "Potvrzující stránka - Inzerce",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-inzerce",
  "text": "- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.02.2012` vs `vystavena jako \"BRONZE\" do 01.03.2025`).\n- Text tvrdí, že datum je datum vystavení; screenshot ukazuje `do 01.03.2025` (pravděpodobně konec inzerce, formát „do“). Není jasné, které datum se má zobrazovat.\n- Screenshot nemá podtitul „Business“ pod logem, přestože jde o přihlášenou Business obrazovku (možná starší/obecný layout hlavičky).\n- Text zmiňuje „režim“ v uvozovkách jako ‚PLATINUM‘, screenshot používá dvojité uvozovky `\"BRONZE\"` – sjednotit."
 },
 {
  "id": "business/nabidky-4To/zvyhodneni",
  "app": "business",
  "title": "Zvýhodnění",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zvyhodneni",
  "text": "- Text u PLATINUM uvádí hlášení „Nelze navýšit“; screenshot (obr. 3) říká `Máte maximální možnou inzerci PLATINUM`.\n- Text popisuje stav „Nedostatek ActiBonů“ stejně pro admina i uživatele („stejný stav pro běžného uživatele“), ale screenshoty se liší: admin (obr. 4) má u každého režimu tlačítko `Dobít ActiBony`, běžný uživatel (obr. 5) ne.\n- Ceny v režimu nedostatku AB (obr. 4–5) jsou uvedeny bez přeškrtnutí a bez kompenzace (500 / 1 500 / 3 000 AB), ačkoli v obr. 1–2 je u vyšších režimů vidět přeškrtnutá cena a dopočet kompenzace (např. BRONZE→SILVER přeškrtnuto 300 AB, ale u nedostatku 500 AB). Není jasné, zda se kompenzace v nedostatkovém stavu neodečítá, nebo jde jen o starší screenshot.\n- Popisky režimů v obr. 4–6 jsou jiné než v obr. 1–2 („TOP 4x“ u všech, „Grafické zvýraznění 14 dní“ místo „jako TIP“, „Grafické zvýraznění 30 dní jako TIP“).\n- Breadcrumb se liší: obr. 1–3 `ActiJobs - Nabídky - Inzerce`, obr. 4–6 `ActiJobs - Nabídky - Zvýhodnění`.\n- Text uvádí „Aktuální režim“ a „Výběr nové inzerce“; screenshoty mají nadpis „Zvýhodnění inzerce“ a v PLATINUM stavu „Výběr inzerce“.\n- Překlep v screenshotu: `Namáte práva na útracení AB` (správně „Nemáte práva na utrácení AB“).\n- Není vysvětleno, jak se počítá 300 AB u BRONZE→SILVER (cena SILVER je jinde 500 AB); možná jde o starou cenu nebo slevu."
 },
 {
  "id": "business/nabidky-4To/potvrzujici-stranka-zvyhodneni",
  "app": "business",
  "title": "Potvrzující stránka - Zvýhodnění",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-zvyhodneni",
  "text": "- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.03.2022` vs `vystavena jako \"PLATINUM\" do 01.03.202`).\n- Screenshot má uříznutý rok (`01.03.202`), pravděpodobně chyba renderu/oseknutí data – není jasné, zda je to jen screenshot, nebo reálný bug.\n- Text říká „sjednotit s textem v rekapitulaci“, ale rekapitulace na screenshotu (`FSXimage.png`) mluví o „inzerovat tuto nabídku“ („Aktuální inzerát bude ukončen a znovu vystaven“), ne o zvýhodnění.\n- Datum `do` vs text `od` – rozpor v interpretaci data (konec vs začátek platnosti)."
 },
 {
  "id": "business/nabidky-4To/modalni-okno-rekapitulace-zvyhodneni",
  "app": "business",
  "title": "Modální okno - Rekapitulace zvýhodnění",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-zvyhodneni",
  "text": "- Text uvádí otázku „Opravdu si přejete zvýhodnit tuto nabídku?“; screenshot má `Opravdu si přejete inzerovat tuto nabídku ?` (a nadpis `Inzerovat`).\n- Text popisuje položky „délka vystavení, automatický TOP, grafické zvýraznění, horká nabídka, Cena inzerce, Kompenzace, Cena celkem“ – screenshot to potvrzuje, ale řádek se jmenuje `Horká nabídky` (překlep) a `Grafické zvýraznění (TIP)`.\n- Kompenzace ve screenshotu je `- 300 AB`, na stránce Zvýhodnění je uváděna kompenzace 120 AB (12 dní × 10 AB) a přeškrtnutá cena 3 000 → 2 880 AB. Hodnoty nejsou konzistentní.\n- `Automatický TOP 4x` u PLATINUM v modalu vs. `Automatický TOP 8x` u PLATINUM na stránce Zvýhodnění (obr. 1–2) a `4x` v nedostatkových screenshotech (obr. 4–5).\n- Text tvrdí, že v rekapitulaci je text „zvýhodněna“, se kterým se má sjednotit potvrzovací stránka; screenshot rekapitulace ale obsahuje „inzerovat“ / „ukončen a znovu vystaven“."
 },
 {
  "id": "business/odpovedi-8NE/vypis",
  "app": "business",
  "title": "Výpis",
  "book": "Odpovědi",
  "url": "https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/vypis",
  "text": "- Dossier popisky obrázků 1 a 2 jsou prohozené: `business-084-clean.png` je prázdný stav, `business-085-clean.png` je naplněný výpis.\n- Text uvádí prázdný stav hlášením „Zatím zde nejsou žádné odpovědi“; screenshot má `Zatím zde nemáte žádné odpovědi`.\n- Obr. 3 je označen „Výpis – rozbalené filtry“, ale zobrazuje záložku `Vybraní` s akcemi nastoupil/nenastoupil, žádné rozbalené filtry.\n- Text u filtru Nabídka: „seznam nabídek; u nabídky lze zvolit termín inzerce (‚Zvolte termín nahoře‘)“ – screenshot má `- Vyberte termín -` a titulek `Termín inzerce`, ne „Zvolte termín nahoře“.\n- Text u filtru Kontaktní osoba/Firma/Inzertní profil popisuje jen seznam hodnot, ale screenshoty zachycují i varianty po výběru filtru s odkazem `Náhled nabídky` a bez některých řádků v kartách.\n- Text u typu „Práce s cestováním“ uvádí „Praha, 10 (okresy)“, screenshot má `Praha, Středočeský kraj`.\n- Datum v naplněném výpisu je oříznuté (`25.11.2018 08:2`) – může být jen chyba screenshotu/šířky sloupce.\n- Počty v záložkách jsou v ukázce nerealistické (48 u všech kategorií kromě 4) – demo data."
 },
 {
  "id": "business/odpovedi-8NE/detail-full-modalni-okno",
  "app": "business",
  "title": "Detail - Full modální okno",
  "book": "Odpovědi",
  "url": "https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-full-modalni-okno",
  "text": "- Text tvrdí, že v detailu jsou „tlačítka pro zpracování (Užší výběr / Zamítnout)“; screenshot (obr. 1) má jediné tlačítko `Zpracovat`, které otevírá modál se seznamem možností.\n- Text popisuje otevření modálu „Odpovědi na jiné nabídky“ klikem na „odkaz s počtem dalších odpovědí“; screenshot má odkaz `Zobrazit` v pruhu `Tento uchazeč již odpovídal na vaše nabídky` (bez počtu).\n- Text uvádí název stavu `Vybraný`; screenshot badge má `Vybraní`.\n- Překlepy v UI: `Před 21 minutam`, `Častečně vyžaduje cestování`.\n- V obr. 1 jsou najednou zobrazeny tři badge stavů (`Neposouzený`, `Předvybraný`, `Užší výběr`) – není vysvětleno, zda jde o výběr cílového stavu, historii, nebo jen ukázku všech stavů v mockupu.\n- U zamítnutého (obr. 5) text zmiňuje „další zpracování už není dostupné“ – screenshot to potvrzuje (žádná tlačítka)."
 },
 {
  "id": "business/odpovedi-8NE/detail-stranka-YrI",
  "app": "business",
  "title": "Detail - Stránka",
  "book": "Odpovědi",
  "url": "https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-stranka-YrI",
  "text": "- Text uvádí hlášení „K této stránce nemáte dostatečná oprávnění“; screenshot má `Nemáte dostatečné oprávnění k této odpovědi` + `Tato odpověď patří kontaktní osobě: Františka Omáčková`.\n- Text u 404 tvrdí „s odkazem na výpis nabídek“; screenshot má tlačítko `Přejít na výpis odpovědí`.\n- Text u detailu zmiňuje „Odpovědi uchazeče, Odpovědi uchazeče na další nabídky“; na screenshotech stránky tato sekce/pruh `Tento uchazeč již odpovídal na vaše nabídky` vůbec není (na rozdíl od full modálního okna).\n- Text popisuje hlavičku s názvem nabídky, ale screenshoty hlavičku s názvem nabídky nemají – nahoře je breadcrumb `ActiJobs - Odpovědi - Detail odpovědi` a karta začíná jménem uchazeče; název nabídky je až v sekci Nabídka.\n- Text uvádí stav `Vybraný`; screenshot badge má `Vybraný` (na rozdíl od modálního okna, kde je `Vybraní`).\n- Text tvrdí, že „Stejný detail odpovědi jako v modálním okně“ – liší se v akčních prvcích (Zpracovat je uvnitř karty, chybí pruh dalších odpovědí, chybí X).\n- Překlep v UI: `Před 21 minutam`."
 },
 {
  "id": "business/odpovedi-8NE/modalni-okno-filtru",
  "app": "business",
  "title": "Modální okno filtrů",
  "book": "Odpovědi",
  "url": "https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okno-filtru",
  "text": "- Text k obr. 3 uvádí firmy „AmRest a.s., AmRest Restaurace a.s.“; screenshot `DtUimage.png` má `Amrest a.s.` a `Americké restaurace a.s.`.\n- Text k obr. 5 uvádí „seznam firem (Pizza Hut, KFC, Burger King, AmRest)“; screenshot `wh6image.png` je záložka `Inzertní profil` s dvojicemi profil / firma (`Amrest s.r.o.` vs `Americké restaurace a.s.`).\n- Text k obr. 1 uvádí příklad „Pizza Hut…“ v seznamu nabídek; screenshot nabídky má jen `Provozní v hotelové restauraci` (Pizza Hut je firma, ne název nabídky).\n- Text k obr. 4 popisuje jen jako „jiná varianta seznamu nabídek“; ve skutečnosti jde o variantu s disabled záložkou `Kontaktní osoba`.\n- Placeholder `Název nabídky` zůstává i na záložkách Kontaktní osoba / Inzertní profil / Firma – pravděpodobná UI nekonzistence.\n- Význam barevných teček u Termínu inzerce není v textu vysvětlen (teal vs červená).\n- Vztah mezi `Amrest s.r.o.` (inzertní profil) a `Amrest a.s.` (firma) není v ukázkách vysvětlen – demo data nejsou konzistentní."
 },
 {
  "id": "business/odpovedi-8NE/modalni-okna-zpracovani-uchazece",
  "app": "business",
  "title": "Modální okna zpracování uchazeče",
  "book": "Odpovědi",
  "url": "https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okna-zpracovani-uchazece",
  "text": "- Popisky obrázků v dossieru jsou u několika záměněné:\n  - obr. 5 „Předvybraný – hotovo“ (`S0Jimage.png`) je ve skutečnosti `Vybrat uchazeče` / přesun do `Vybraní`;\n  - obr. 7 „Užší výběr – potvrzení s checkboxem“ (`9oRimage.png`) je ve skutečnosti `Zamítnout uchazeče` (radio 24h/ihned, bez checkboxu);\n  - checkbox varianta Užší výběru (`9v9image.png`) je až na stránce Podklady/Odpovědi, ne v této sadě.\n- Text tvrdí, že „Užší výběr“ potvrzení má povinné zaškrtnutí „Uvědomuji si, že tuto akce je nevratná!“ – na obr. 8 (`kpVimage.png`) checkbox není; existuje ale varianta s checkboxem na Podkladech (`9v9image.png`) s textem `Uvědomuji si, že tato akce je nevratná` (jiné znění než v textu: „tuto akce“ vs „tato akce“).\n- Text tvrdí, že „Přesun do Předvybraný … hlášení … s tlačítky Zavřít a Přejít na výpis“; v této sadě je done Předvybraný jen se `Zpět na výpis` / `Další uchazeč` (`HB9image.png`), varianta `Zavřít`/`Přejít na výpis` je na Podkladech (`3BRimage.png`).\n- Text popisuje „Přehled zpracování: aktuální stav (zvýrazněný)“ – na screenshotech nejsou stavy zvýrazněné, pouze seznam dostupných akcí podle aktuálního stavu.\n- Některé potvrzovací modály mají checkbox nevratnosti a disabled tlačítko, jiné (varianty) bez checkboxu a tlačítko aktivní – není popsáno, na čem závisí (pravděpodobně oprávnění/role nebo starší vs. novější návrh).\n- Text u Zamítnutí uvádí tlačítka `Zpět na výpis` a `Nemáte další uchazeče` (neaktivní, pokud už žádný další není) – screenshot `EaIimage.png` to potvrzuje; další varianty jsou `Zavřít`/`Přejít na výpis` a `Zpět na výpis`/`Další uchazeč`.\n- Překlepy v UI: `Tento chazeč` (HB9), `nejsplíše` (kpV/28e), `Uvědomuji si, že tato akce je nevratná` vs text „tuto akce“."
 },
 {
  "id": "business/podklady/inzertni-profil",
  "app": "business",
  "title": "Inzertní profil",
  "book": "Podklady",
  "url": "https://bookstack.vpn.actijobs.com/books/podklady/page/inzertni-profil",
  "text": "- Stránka nemá téměř žádný text – všechny popisy jsou jen názvy sekcí typu „Nastavení - První krok“, „Možnosti - První krok“; skutečné chování je pouze na screenshatech.\n- Obr. 20 (`s0Jimage.png`) je omylem vložený screenshot z flow Odpovědi (`Vybrat uchazeče` / Lenka Malá), do Inzertního profilu nepatří.\n- Demo data jsou nekonzistentní: detail profilu má v obr. 54 název `KFC`, ale pole i logo jsou `Amrest`/`Amrest a.s.`; v obr. 15–16 mají obě firmy stejné IČO i DIČ `25469874`; v obr. 25 je potvrzení `Restaurace Amrest`, ale done obr. 26 ukazuje `Amrest`; v obr. 18 je `Restaurace Amrest`.\n- Obr. 35: interval `2 499 - 2 599`? přesně `2 499 - 2 999` překrývá předchozí `2 000 - 2 499` – pravděpodobný překlep v datech (správně 2 500 – 2 999).\n- Text „Uprava dalších údajů“ bez diakritiky (překlep v UI).\n- Není popsáno, jaké právo/role jsou potřeba pro jednotlivé akce (aktivace, změna firmy, změna typu profilu) – pouze stavy disabled podle schvalování.\n- Není vysvětlen rozdíl mezi `Možnosti` (modal) a `Úprava základních údajů` (modal) – oba obsahují Firma/Název profilu/Další údaje (Možnosti navíc Logo).\n- Není popsáno, kdy je profil ve stavu „čeká na schválení“ (po odeslání vlastního názvu nebo loga) a jak dlouho trvá, jen text o max. 24 h ve všední dny.\n- Chybí popis, co přesně znamenají tři řádky `Zobrazení loga` (`V detailu inzerenta`, `V inzerátu`, `Jako významný zaměstnavatel`) a kdo je přepíná (v ukázce jsou needitovatelné řádky s info ikonami)."
 },
 {
  "id": "business/podklady/odpovedi",
  "app": "business",
  "title": "Odpovědi",
  "book": "Podklady",
  "url": "https://bookstack.vpn.actijobs.com/books/podklady/page/odpovedi",
  "text": "- Stránka je duplicitní sbírka screenshotů k knize Odpovědi – většina obrázků se opakuje; unikátní jsou hlavně varianty `9v9`, `1Sq`, `25f`, `Mvw`, `3BR` (checkbox u Užšího výběru, `Nemáte další uchazeče`, `Zavřít`/`Přejít na výpis` u Předvybraného).\n- Text poznámky obsahuje překlep `vyskočínám` a je nejasný: „Pokud klikneme na tlačítko zpracování na Stránce detail ( vyskočínám na konci procesů zpracování v posledním okně jsou jiné tlačítka než u detailu ve Full modalním okně“ – chybí popis, která konkrétní tlačítka se liší (podle screenshotů jde o rozdíl mezi `Zpět na výpis`/`Další uchazeč` vs. `Zavřít`/`Přejít na výpis`/`Nemáte další uchazeče`).\n- Název obr. 2 „Výpis + Prázdné filtry“ je zavádějící – zobrazuje naplněný výpis s prázdnými filtry.\n- Datum v kartách je oříznuté (`25.11.2018 08:2`), v `ax7nabidka` je `08:25`.\n- Stejné nekonzistence jako v knize Odpovědi: text vs. screenshoty u empty state (`nejsou` vs `nemáte`), `Praha, 10 (okresy)` vs `Praha, Středočeský kraj`, popisky některých obrázků v knize Odpovědi prohozené."
 },
 {
  "id": "public/registrace-a-prihlaseni-0wt/registrace",
  "app": "public",
  "title": "Registrace",
  "book": "Registrace a přihlášení",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/registrace",
  "text": "- Text: checkbox „potvrzením obchodních podmínek“ vs. screenshot „Souhlasím s obchodníma podmínkama“; screenshot navíc ukazuje zaškrtnutý stav.\n- 6místný kód a výběr způsobu verifikace nejsou na žádném screenshotu – pouze poznámka pro vývoj; otázka, zda je to už implementované, nebo budoucí požadavek.\n- Stránka „potvrzení účtu a výběr kam přejít“ není vyfocená; odkazuje na „dokončení firemní registrace“, což je mimo tento batch.\n- Placeholder e-mailu v registraci není na screenshotu vidět (na přihlášení ano).\n- Nejsou vidět validační chybové stavy (prázdné pole, neshoda hesel, neplatný e-mail, nezaškrtnutý souhlas)."
 },
 {
  "id": "public/registrace-a-prihlaseni-0wt/prihlaseni",
  "app": "public",
  "title": "Přihlášení",
  "book": "Registrace a přihlášení",
  "url": "https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/prihlaseni",
  "text": "- Text uvádí volbu „Zapamatovat si mě“, screenshot ukazuje „Zůstat přihlášen/a“ – pravděpodobně novější UI/screenshot než text.\n- Placeholder pole „Heslo“ je na screenshotu chybně „napište váš email“ (stejný jako e-mail).\n- Chybí screenshot stavů: chyba validace, zapomenuté heslo, social login flow, návrat po přihlášení.\n- Text říká „vlevo přehled výhod účtu“ – nadpis vlevo je „Přihlášení uchazeče“.\n- V patičce přihlášení chybí tlačítko „Pro firmy“, které je na screenshotu registrace – možná nekonzistence mockupů."
 },
 {
  "id": "public/home/home",
  "app": "public",
  "title": "Home",
  "book": "Home",
  "url": "https://bookstack.vpn.actijobs.com/books/home/page/home",
  "text": "- ActiAgent badge: text „počet nových nabídek od agenta“ vs. screenshot „0 nabídek“ (šedý neutrální badge) – není jasné, zda jde o celkový počet nabídek agenta, nebo nové nabídky.\n- Text: „V hlavičce jméno uživatele místo tlačítek Přihlášení a Pro firmy“ – screenshot potvrzuje jméno + hamburger, ale neřeší, kde je přístup „Pro firmy“ pro přihlášeného.\n- Mockup nekonzistence: karta „Sekretářka v ZD Pelhřimov“ má firmu „ZD Velký Rybník v.o.s“ (r různé), nečitelná loga (RWE místo Pelhřimov?), v přihlášeném screenshotu jen 3 karty místo 6; překlepy „Pělhřimov“ x „Pelhřimov“, „Okres kolín“.\n- Text zmiňuje „klik na hvězdičku uloží nabídku (po přihlášení)“ – není vyfocen stav před/po přihlášení ani potvrzení uložení.\n- Chybí obrazovky: detail nabídky, výpis nabídek, výpis zaměstnavatele, menu uživatele.\n- Počet nabídek v hero (62 464) vs. v modalu (236 514) vs. patička stavů (56 253) – mockupová data."
 },
 {
  "id": "public/hledani/default",
  "app": "public",
  "title": "Default",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/default",
  "text": "- Ukázkové počty nabídek se liší mezi stránkami (236 514 zde, 56 253 na stránce Stavy tlačítek, 62 464 na Home) – mockupová data.\n- V textu stránky je uvedeno „v patičce tlačítko Uložit hledání a primární tlačítko s počtem nabídek“, ale aktivita/disabled stav „Uložit hledání“ je detailněji na stránce Stavy tlačítek v patce okna.\n- Není vyfocený stav „načítání počtu“ (disabled primární tlačítko během přepočtu) ani chybový stav serveru.\n- Otázka: je sekce „Mzda a úvazek“ accordion (na screenshotu vypadá jako šedý nadpis nad obsahem)? Text mluví o sekcích, které se rozbalí klikem.\n- Popisek prvního pole: na této stránce „- Vyberte profese nebo obory -“, na stránce Jakou hledám práci „Profese a obory“ – drobná nekonzistence mockupů."
 },
 {
  "id": "public/hledani/jakou-hledam-praci",
  "app": "public",
  "title": "Jakou hledám práci",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/jakou-hledam-praci",
  "text": "- Rozdíl mezi „výběrem profese“ (checkboxy u konkrétních profesí, obr. 7–10) a „výběrem oboru/kategorie“ (checkbox u celé kategorie v seznamu, obr. 11–13) není v textu vysvětlen; screenshoty jsou téměř identické.\n- Počty: text přiznává, že mockup má všude (75); obr. 9 vs. 10 mění počet u Dispečera silniční dopravy z (0) na (5).\n- Překlepy: „Dipečer lodní dopravy“ (obr. 8), „Znalost cizých jazyků“ (v textu poznámek, na obrázcích není), „Dozorčí přepravy/depa“ s popiskem „Depař“ vs. „alias Depař“.\n- Text poznámky: „Inzerent vs Firma – v prázdném stavu + Inzerent, ve vyplněném + Firma; sjednotit“ a „Štítky bez popisků“ – potvrzeno obr. 1 vs. 2.\n- Text poznámky o pořadí štítků: „u hodnot Burger King a Stravenky není vidět, který je inzerent a který klíčové slovo (pořadí odpovídá tlačítkům vpravo)“ – na obr. 2 jsou štítky Burger King, Stravenky a tlačítka „+ Klíčové slovo“, „+ Firma“; podle textu je Burger King inzerent/firma a Stravenky klíčové slovo, tedy pořadí štítků neodpovídá pořadí tlačítek – nejasné.\n- Chybí stav, jak vypadá „Poslední hledání“ po odebrání položky, a chování při zaškrtnutí „Vybrat celou kategorii“ (rozbalení všech/částečné).\n- Chybí ukázka vícenásobného výběru (badge > 1)."
 },
 {
  "id": "public/hledani/inzerenti-a-klicove-slovo",
  "app": "public",
  "title": "Inzerenti a klíčové slovo",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/inzerenti-a-klicove-slovo",
  "text": "- + Inzerent (prázdný stav) vs. + Firma (vyplněný stav), dialog se jmenuje „Inzerenti“ – text sám označuje jako nekonzistenci k sjednocení.\n- Výsledky pro „Trad“ obsahují položky KFC, které hledanému výrazu neodpovídají (vzorová data); položka Trade form s.r.o. má počet (0), přesto se zobrazuje.\n- Text poznámky zmiňuje skrytý text „Znalost cizých jazyků“ v podkladech, který se v exportu nezobrazuje – na screenshotu není.\n- Není jasné, zda klik na výsledek dialog zavře okamžitě, nebo je potřeba potvrzení (text říká „vybraný inzerent se zobrazí jako štítek v sekci“).\n- Chybí chování při výběru „Značka - všichni inzerenti“ vs. konkrétní firma/pobočka (filtrování nabídek podle značky/firmy/pobočky) a maximální počet výsledků.\n- Chybí validace klíčového slova (prázdné, příliš dlouhé, duplicitní)."
 },
 {
  "id": "public/hledani/kde-hledam-praci",
  "app": "public",
  "title": "Kde hledám práci",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/kde-hledam-praci",
  "text": "- Placeholder prázdného pole: text „placeholder pro obec nebo město“ vs. screenshot „Z domova, obce, okresy a kraje“ + chybný podtext „např. Administrativa, Kuchař, Technik ve slévárenství ...“ (copy z profesí).\n- Příklad vyplněné lokality: text „Velký rybník“ vs. screenshot „České Budějovice“, „Písek“ + okolí „+ 20 Km“.\n- Dialog výběru: text „Celá Česká republika, Praha a okolí, jednotlivými kraji a Zahraničí“ vs. screenshot „Podle vaší polohy, Práce z domova, Práce v zahraničí“ + kraje; chybí „Celá Česká republika“ a „Praha a okolí“.\n- Text u seznamu krajů tvrdí počty nabídek, screenshot je nemá.\n- Varovné okno: text cituje „Změnili jste všechny filtry a rádi byste přidali 'Práce z domova'…“ vs. screenshot „Odebrání přidaných lokalit: Pokud si přejete přidat \"Práce z domova\" budou odebrány před tím přidané lokality.“\n- Obr. 3 má alt „nabídka lokalit“, ale ukazuje vybranou položku Práce z domova.\n- Není vyfocený výběr obce/okresu po rozkliknutí kraje s reálnými daty ani „Práce v zahraničí“.\n- Otázka: lze kombinovat více lokalit najednou (obr. 2 ano – České Budějovice + Písek) a různé okolí pro každou; co se stane při stejném kraji/obci."
 },
 {
  "id": "public/hledani/dalsi-filtry",
  "app": "public",
  "title": "Další filtry",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/dalsi-filtry",
  "text": "- Název filtru: chip a hodnota „Vhodné pro“ vs. titulek dialogu „Práce vhodná i pro“.\n- Text u Smluvního vztahu uvádí „pracovní poměr, dohoda, OSVČ a další“ vs. screenshot labely „Pracovní smlouva“, „IČO/Živnostenský list“, „Dohoda“.\n- Ve vyplněném stavu (obr. 2) nejsou vidět žádná zbývající „+“ tlačítka pro přidání dalších hodnot v rámci stejné skupiny (jen štítky s „×“); v default modalu (dec4ad) je „+ Typ inzerenta“ chip i vedle již zobrazených rozbalených skupin? (Na stránce Vyplněné + Uložený agent je „+ Typ inzerenta“ chip vidět pod Vyplněnými skupinami.) Otázka, zda lze přidávat hodnoty do již existující skupiny.\n- Není vyfocen stav po odebrání posledního štítku (návrat k chips) ani kombinace více hodnot v jednom filtru (kromě Vhodné pro).\n- Nejsou popsány limity počtu voleb ani chování při nezaškrtnuté žádné hodnotě + Hotovo.\n- Pořadí/design: v default modalu (default stránka) jsou všechny 4 jako chips; na této stránce je default řádek bez okolního modalu (výřez)."
 },
 {
  "id": "public/hledani/stavy-tlacitek-v-patce-okna",
  "app": "public",
  "title": "Stavy tlačítek v patce okna",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/stavy-tlacitek-v-patce-okna",
  "text": "- Počty jsou vzorové a liší se od default screenshotu (236 514) i Home (62 464).\n- Není vysvětleno, jak se uživatel dostane do stavu „lokalita nevybraná, hledání podle okolí“ (pravděpodobně zvolený režim „Zobrazit nabídky v okolí“ bez lokality / po odebrání lokality) – otevřená otázka.\n- Ikona tlačítka ActiAgent je na výřezech malá/nečitelná (vypadá jako obálka), na screenshotu Vyplněné + Uložený agent má tlačítko „ActiAgent“ ikonu fajfky – drobná nekonzistence mockupů.\n- Otázka, zda je klik na „ActiAgent“ při shodě stejný pro přihlášeného i nepřihlášeného (u nepřihlášeného pravděpodobně login)."
 },
 {
  "id": "public/hledani/vyplnene-ulozeny-agent",
  "app": "public",
  "title": "Vyplněné + Uložený agent",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/vyplnene-ulozeny-agent",
  "text": "- Screenshot obsahuje dvakrát nadpis „Jakou hledám práci“ (jednou s prázdným inputem Profese a obory, podruhé se štítky) – pravděpodobně slepený mockup / chyba designu; text to nezmiňuje.\n- Text odkazuje na stránky „Modální okno uloženého agenta“ a „Stavy tlačítek v patičce okna“; samotné okno nastavení agenta na této stránce není vyfoceno.\n- Není vyfocen přechod (stav před potvrzením shody – serverové ověření, loading) ani návrat k „Uložit hledání“ po změně filtru.\n- Otázka, zda se „ActiAgent“ tlačítko zobrazí i nepřihlášenému (nemá uložené agenty) – text řeší jen přihlášeného.\n- Počet 236 514 je vzorový."
 },
 {
  "id": "public/hledani/ulozit-hledani-prihlaseny",
  "app": "public",
  "title": "Uložit hledání - Přihlášený",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-prihlaseny",
  "text": "- Název dialogu: text „Nastavení ActiAgenta“ vs. screenshot „Uložit ActiAgenta“.\n- Tlačítka: text „Uložit / Přenastavit agenta“ vs. screenshot jen „Uložit“ (a „Zrušit“); stav „Přenastavit agenta“ není vyfocen.\n- Editovatelnost názvu: text tvrdí „název se generuje z vybraných profesí a lze ho upravit“; na screenshotu je název jen tučný text bez viditelného inputu (možná contenteditable / klikací editace – není prokázáno).\n- Frekvence upozornění: text „volba frekvence upozornění“; screenshot ukazuje jen dvě volby (jednou denně / nezasílat) – chybí další možné frekvence.\n- Není vyfocen dialog pro nepřihlášeného uživatele (stránka Uložit hledání – nepřihlášený) ani potvrzení/Toast po uložení, ani chybový stav (nepřihlášený, limit agentů)."
 },
 {
  "id": "public/hledani/ulozit-hledani-neprihlaseny",
  "app": "public",
  "title": "Uložit hledání - Nepřihlášený",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-neprihlaseny",
  "text": "- Placeholder u pole „Heslo *“ zní „napište váš email“ – pravděpodobně chyba návrhu; není jasné, zda je to jen v mockupu, nebo i v implementaci.\n- Text říká „případnost poskytovatelé“; screenshot konkrétně ukazuje Facebook, Google, LinkedIn.\n- Chybí obrazová dokumentace kroků 2 (registrace, e-mailový kód, okno uložení agenta) a přepnutí na nastavení ActiAgenta.\n- Není popsáno, jaké chybové stavy vznikají při neúspěšném přihlášení/registraci a jak funguje „Zapomenuté heslo“.\n- Není uvedeno, na kterém konkrétním tlačítku „Uložit hledání“ v nepřihlášeném výpisu se akce spouští (na výpisu pro přihlášené je „Uložit hledání“ pin tlačítko; pro nepřihlášené není v této sadě screenshot)."
 },
 {
  "id": "public/hledani/modalni-okno-ulozeneho-agenta",
  "app": "public",
  "title": "Modální okno uloženého agenta",
  "book": "Hledání",
  "url": "https://bookstack.vpn.actijobs.com/books/hledani/page/modalni-okno-ulozeneho-agenta",
  "text": "- **Tlačítko:** text i seznam akcí říkají „Přenastavit agenta“; na obou screenshotech je „Ponechat agenta“.\n- **Význam „Přenastavit agenta → uloží aktuální filtry do agenta“:** modal na screenshotech neobsahuje žádný výběr filtrů, jen upozornění; není jasné, zda „Ponechat agenta“ znamená jen uložit volbu upozornění, nebo přepsat filtry agenta aktuálními.\n- **Alt popisky obrázků prohozené:** obr. 1 (alt „Nastavení ActiAgenta“) má „Nezasílat“, obr. 2 (alt „…bez upozornění“) má „Zasílat jednou denně“.\n- Chybí potvrzení před nevratným smazáním (na screenshotech žádný confirm dialog).\n- Text „Změna volby upozornění → projeví se po uložení“ – není explicitně řečeno, které tlačítko je „uložení“; podle UI jde pravděpodobně o „Ponechat agenta“."
 },
 {
  "id": "public/nabidky/vypis",
  "app": "public",
  "title": "Výpis",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis",
  "text": "- **Obr. 1/2 vs text:** text u stavů popisuje karty, filtry, řazení a hvězdičku, ale obr. 1/2 jsou jen výřezy hlavičky hledání.\n- **Obr. 4 vs text:** text „další varianta výpisu s filtry nahoře a stránkováním“ – obrázek je jen tlačítko „Uložit hledání“.\n- **Obr. 9 vs text:** text „prázdný stav s vysvětlením a doporučením upravit filtry“ – screenshot nabízí „Uložit hledání jako ActiAgenta“ + „Nabídky v okolí“.\n- **Obr. 11 vs text:** text „možnost jednotlivé parametry odebrat“ – na screenshotu nejsou žádné samostatné odebratelné štítky, jen textový souhrn parametrů.\n- **Hvězda u nepřihlášeného (obr. 3):** 2. karta má plnou teal hvězdu, ačkoli header je nepřihlášený – nesoulad s pravidlem „hvězdička vyzývá k přihlášení“.\n- **Aktuální stav agenta:** v hlavičce obr. 7/8 je „✉ Actiagent“ (notifikace zapnutá) a text „Je zapnuto upozornění na email.“; obr. 12 „✓ Actiagent“ je popsaný jako „uložený agent“ bez notifikace – text to dostatečně nerozlišuje.\n- **Label řazení:** „podle agenta“ je malé „p“, ostatní „Podle …“.\n- **Placeholder data:** „Velké mezíříčí“, „,řčo“, „Od 25 000,Kč“ v hlavičce parametrů – zřejmě testovací data, ne standardní formát.\n- **Počty:** různé badge zvonku (10 / 24 / 64) a počty nabídek (35 697 vs 357 vs 3) napříč screenshoty – jde o různé stavy/testovací data."
 },
 {
  "id": "public/nabidky/vyber-z-actiagenta",
  "app": "public",
  "title": "Výběr z ActiAgenta",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/vyber-z-actiagenta",
  "text": "- Text mluví o „Zobrazit v okně ActiAgenta“; na screenshotu je jen výsledný výpis s tlačítkem „✓ Actiagent“ a odkazem „Zobrazit ActiAgenty >“. Přesná podoba a umístění tlačítka „Zobrazit“ nejsou doloženy (pravděpodobně v modálu „ActiAgenti“ / na stránce ActiAgenti).\n- Počet „35 697 nabídek“ je shodný s výchozím výpisem „Všechny nabídky práce“ (obr. 3 na stránce Výpis) – není jasné, zda byly filtry agenta v screenshotu skutečně aplikované, nebo jde jen o demo data.\n- Řádek parametrů obsahuje zjevně testovací text („Velké mezíříčí“, „Od 25 000,Kč“, „,řčo“) – nelze z něj odvodit standardní formátování parametrů.\n- Karta „Řidič nákladního vozu“ má vyplněnou teal hvězdu – odpovídá uložené nabídce přihlášeného uživatele."
 },
 {
  "id": "public/nabidky/stavy-typ-prace-a-kde-se-prace-vykonava",
  "app": "public",
  "title": "Stavy - Typ práce a kde se práce vykonává",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/stavy-typ-prace-a-kde-se-prace-vykonava",
  "text": "- **Zásadní rozpor text vs screenshoty:** text popisuje štítky filtrů nad výpisem („Typ práce: …“, „Lokalita: …“, „Místo pracoviště: Praha“, „Vzdálenost 10/50 km“, „Vhodné pro“); screenshoty ukazují řádky detailu nabídky s jinými labely i hodnotami („Typ a místo výkonu práce“, „Lokality výkonu práce“, „Výjezdní místo/Pobočka/Kancelář“, „Práce na stálém pracovišti“, „Částečně z domova/online“, „Částečně vyžaduje cestování“).\n- Nadpisy stavů („Práce v květině a na zahradě, Hradec Králové“, „Kombinace typu práce a místa pracoviště“) neodpovídají obsahu přiřazených obrázků.\n- Pravděpodobně jde o starší screenshoty vs novější text (nebo naopak); nelze rozhodnout, která verze je aktuální.\n- Text zmiňuje „doplňkové parametry vhodnosti“ a „Vhodné pro“ – na screenshotech není žádný takový prvek.\n- Chybí vysvětlení, co přesně je „Typ práce“ vs „Typ a místo výkonu práce“ (dva podobné labely na různých obrazovkách)."
 },
 {
  "id": "public/nabidky/detail-v-modalnim-okne",
  "app": "public",
  "title": "Detail - v modálním okně",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-v-modalnim-okne",
  "text": "- **Text vs screenshot:** text říká „označení významný zaměstnavatel“, štítek na screenshotu je „Významný inzerent“ (stejně na stránce Detail na stránce).\n- **Inzerent v demo datech:** obr. 1 a 3 mají „KFC / Amrest a.s.“, obr. 2 „KFC / GARANT TRADING INVESTMENTS Ltd…“ – nekonzistentní testovací data.\n- **History hláška:** obr. 2 „Na tuto nabídku jste odpověděl/a 15.03.2023“ vs obr. 1/3 „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“; není vysvětleno, kdy která nastane (očividně podle historie uživatele).\n- **Duplicitní benefity:** „13.plat“ a „Auto i pro soukromé účely“ jsou na screenshotu v obou sloupcích.\n- **Stav do 30 dnů:** text říká „s možností zobrazit další nabídky“; na obr. 3 je jen navigace Předchozí/Další (bez tlačítka „Přejít na výpis nabídek“, to je až v obr. 4). Není jasné, zda banner v obr. 3 má odkaz na výpis (na rozdíl od Detailu na stránce, kde banner odkaz „Přejít na výpis nabídek“ obsahuje).\n- Není popsáno, co dělá „Odpovědět“ (formulář? přihlášení? e-mail?)."
 },
 {
  "id": "public/nabidky/detail-na-strance",
  "app": "public",
  "title": "Detail - na stránce",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-na-strance",
  "text": "- **Označení:** text/alt „významný zaměstnavatel“ vs štítek na screenshotu „Významný inzerent“.\n- **Obr. 2:** alt říká „logo a významný zaměstnavatel“, ale na obrázku chybí štítek „Významný inzerent“ (je jen „Přímý zaměstnavatel“ + tip/Horká nabídka); na obr. 3 je „Významný inzerent“ přítomen.\n- **Hlavička:** obr. 3/4 mají přihlášeného uživatele bez zvonku (jen hamburger + jméno) – není vysvětleno, proč na rozdíl od výpisu chybí zvonek.\n- **HTTP statusy:** text říká „správný HTTP status“, ale neuvádí konkrétní kódy (pravděpodobně 410/404 pro po 30 dnech, 200/410 pro do 30 dnů – nejasné).\n- **Useknuté screenshoty:** obr. 1/2 nezobrazují spodní polovinu karty (Benefity, Popis, Inzerent a kontakt nejsou vidět) – potvrzeno jen z modálního okna / obr. 3.\n- Na rozdíl od modalu nejsou na stránce vidět tlačítka „Předchozí/Další“, „…“, „Další nabídky inzerenta“ (jsou specifická pro modal)."
 },
 {
  "id": "public/nabidky/modalni-okno-telefoni-kontakt",
  "app": "public",
  "title": "Modální okno - Telefoní kontakt",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-telefoni-kontakt",
  "text": "- Příklad poznámky v textu „Volejte ve všední dny od 9:00 do 17:00“ vs screenshot „od 9:30 do 17:00“ – jde jen o příklad, ale pro věrnou vizualizaci použít hodnotu ze screenshotu.\n- Název modalu je „Telefoní kontakt“ (stejný překlep v textu i screenshotu) – ponechat přesně.\n- Není popsán přesný mechanismus „anonymního requestu“ (jak se kontakt načítá – AJAX/endpoint až po otevření) – pouze poznámka pro vývoj.\n- Text nezmiňuje chevron „>“ u telefonu ani tlačítko ×, na screenshotu jsou.\n- Není určeno, zda se modal otevírá i z jiného místa než „Zavolat“ v detailu (např. přímo z karty)."
 },
 {
  "id": "public/nabidky/modalni-okno-moznosti",
  "app": "public",
  "title": "Modální okno - Možnosti",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-moznosti",
  "text": "- Text „WhatsApp“ vs screenshot „Whatsapp“.\n- Text neupřesňuje, kde přesně tlačítko „…“ je; podle screenshotů detailu v modálním okně je vpravo dole vedle hvězdy (za tlačítkem „Další nabídky inzerenta“).\n- Není uvedeno, zda je tlačítko „…“ dostupné i na samostatné stránce detailu (na dostupných screenshotech Detailu na stránce není vidět).\n- Není řečeno, zda se „Stáhnout nabídku“ chová stejně pro přihlášené i nepřihlášené (PDF print nabídky)."
 },
 {
  "id": "public/nabidky/modalni-okno-sdileni-nabidky",
  "app": "public",
  "title": "Modální okno - Sdílení nabídky",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-sdileni-nabidky",
  "text": "- Text vs screenshot labely: „Sdílet na Instagramu“ vs „Sdílet na Instagram“; „Sdílet na LinkedInu“ vs „Sdílet na Linkedin“; „Sdílet na WhatsAppu“ vs „Sdílet na Whats up“.\n- Není popsáno, jak technicky probíhá sdílení na Instagram (web nemá přímé share API) – může být jen obecný odkaz; zadání neřeší.\n- Není uvedeno, zda „Kopírovat odkaz“ zobrazí potvrzení (toast) – na screenshotu není.\n- Text nezmiňuje tlačítko ×, na screenshotu je."
 },
 {
  "id": "public/nabidky/modalni-okno-nahlasit-nabidku",
  "app": "public",
  "title": "Modální okno - Nahlásit nabídku",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/modalni-okno-nahlasit-nabidku",
  "text": "- Placeholder v Kroku 1 „Např. Vulgární slovo“ vs popis v souhrnu „Vulgární text“ – jen ilustrační hodnoty, ne rozpor v logice.\n- Krok 1 má v screenshotu předvybraný „Nevhodný obsah“ – není jasné, zda je to výchozí volba, nebo jen stav po výběru uživatelem.\n- Chybí chybová hláška/validační UI pro prázdný Popis (text jen říká, že je povinný).\n- Není vysvětleno, zda „×“ v Kroku 1/2/3 zavře modal bez uložení, ani zda „Zpět“ v Kroku 2 zachová vyplněné hodnoty.\n- Text neuvádí podtitul „Souhrn“ v hlavičce Kroku 2 ani fajfku v kruhu v Kroku 3 – doplněno screenshotem.\n- Není popsáno, co se děje, když uživatel klikne „Nahlásit“ a odeslání selže (chybový stav)."
 },
 {
  "id": "public/nabidky/detail-inzerenta",
  "app": "public",
  "title": "Detail inzerenta",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta",
  "text": "- Text uvádí záložky `Nabídky` a `O inzerentovi` (a v sekci O inzerentovi mluví o „záložce Kontakt“); na obou screenech jsou záložky pojmenované `Nabídky` a `Kontakt` (pravděpodobně starší screenshot vs. novější text).\n- Text tvrdí, že na stránce je tlačítko `Načíst další` pro stránkování; na žádném screenshotu není vidět (stránka je vyfocena jen po 3. kartu nabídky, pod ní už jen prázdné místo a patička).\n- Text v hlavičce zmiňuje „IČO“, ale hlavička na obrázcích IČO neobsahuje – IČ/DIČ jsou až v tabu Kontakt.\n- Text popisuje „seznam nabídek“, ale nepopisuje odznaky (`tip`, `Horká nabídka`, `Přidáno dnes`), hvězdu oblíbenosti ani řádek „Vyžaduje cestování“; ty jsou jen na obrázcích.\n- Název firmy je nekonzistentní: obr. 1 `KFC` / `Celta corporation a.s.`, obr. 2 `Amrest a.s.` (a v hlavičce obr. 2 `Amrest a.s.`); v `detail-odpovedi` je `Amrest a.s.` s dvojím „r“.\n- Není vysvětleno, co dělá hvězda (oblíbená nabídka?) a zda vyžaduje přihlášení.\n- Chybí popis, jak se načte další stránka nabídek a kolik nabídek je na stránce."
 },
 {
  "id": "public/nabidky/vypis-inzerentu-upgrade",
  "app": "public",
  "title": "Výpis inzerentů (upgrade)",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis-inzerentu-upgrade",
  "text": "- Explicitní `!!DOPLNIT!! Chybí zadání i obrazový podklad nového výpisu.`\n- Není popsán současný stav výpisu inzerentů – nelze modelovat ani starou, ani novou obrazovku.\n- Neznámé jsou filtry, řazení, stránkování, podoba karty inzerenta, prázdné/chybové stavy.\n- Odkaz „Výpis nabídek“ v sekci Související směřuje na `/books/nabidky/page/vypis` (výpis nabídek, ne inzerentů) – může jít o nesouvisející odkaz."
 },
 {
  "id": "public/nabidky/detail-inzerenta-vypis-nabidek",
  "app": "public",
  "title": "Detail inzerenta - Výpis nabídek",
  "book": "Nabídky",
  "url": "https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-inzerenta-vypis-nabidek",
  "text": "- Text: záložky `Nabídky` a `O inzerentovi`; screenshot (`detail-inzerenta` i tento): `Nabídky` a `Kontakt`. Pravděpodobně starší screenshot vs novější text.\n- Text: tlačítko `Načíst další`; na screenshotu chybí (stejný problém jako u `detail-inzerenta`).\n- Není znázorněno otevření v novém tabu ani zachování rozečteného hledání.\n- Screenshot je zkopírovaný z jiné stránky, takže samotná tato stránka nemá vlastní obrazový důkaz."
 },
 {
  "id": "public/odpoved/detail-odpovedi",
  "app": "public",
  "title": "Detail odpovědi",
  "book": "Odpověď",
  "url": "https://bookstack.vpn.actijobs.com/books/odpoved/page/detail-odpovedi",
  "text": "- Text u obr. 1 říká „odpovídá poprvé“, ale všechny 3 screenshoty mají nahoře banner `Na tuto nabídku jste odpověděl/a 15.03.2023` – buď jde o mockupový artefakt, nebo se banner zobrazuje i u první odpovědi (pak by text byl chybný).\n- Text u obr. 2 zmiňuje „průběh odeslání“, ale obrázek zobrazuje jen vybrané soubory bez průběhu.\n- Nepřihlášený uživatel s vyplněnými údaji (obr. 2) má read-only údaje + `Upravit`, ale zároveň výzvu `Přihlásit se nebo Registrovat`; není vysvětleno, odkud se údaje vzaly (uložené z předchozí odpovědi bez účtu?).\n- Text zmiňuje modul „kontaktních údajů“ s odkazem na přihlášení, ale neřeší, zda lze odeslat odpověď nepřihlášený (na obr. 1 tlačítko `Odpovědět` je aktivní).\n- Formát příloh v hintu `PDF,JPG,D` je nejasný (pravděpodobně PDF, JPG, DOC/DOCX?), velikost `do 2 MB` vs. reálné soubory 1,5 MB (konzistentní).\n- V hlavičce stránky je X jen vizuální; text neřeší, zda se při zavření s rozepsanou odpovědí zobrazí potvrzení."
 },
 {
  "id": "public/odpoved/proces-odeslani-odpovedi",
  "app": "public",
  "title": "Proces odeslání odpovědi",
  "book": "Odpověď",
  "url": "https://bookstack.vpn.actijobs.com/books/odpoved/page/proces-odeslani-odpovedi",
  "text": "- Krok 1: text `Zrušit odeslání / Odeslat` vs. screenshot pouze `Odeslat`.\n- Krok 2: text zmiňuje hlášení „Odpověď se odesílá, nezavírejte prosím toto okno“ – na screenshotu není.\n- Chybový stav je zásadně nekonzistentní: text říká „Odpověď nebyla odeslána, zkuste později“ + atomický vývojový požadavek „buď projde celá, nebo se nic neuloží“, screenshot říká „firma již dostala Vaši odpověď, ale nebylo možné donahrát všechny Vaše soubory“ + tlačítko `Obnovit`. Která varianta je platné zadání, není jasné.\n- Krok 3: text `Zajít do výpisu nabídek` vs. screenshot `Zpět na výpis nabídek`; název souboru `Můj životopis.pdf` vs. `Moje portfolio.pdf`.\n- Není popsáno, co se stane po `Zrušit` (návrat do modulu Odpověď s zachovanými daty? smazání?) ani chování X v průběhu odesílání.\n- Není popsáno, jaké jsou ostatní chybové stavy (např. selhání celé odpovědi vs. jen souborů) a kolik pokusů `Obnovit` je možných."
 },
 {
  "id": "public/odpoved/modul-kontaktni-udaje",
  "app": "public",
  "title": "Modul - Kontaktní údaje",
  "book": "Odpověď",
  "url": "https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje",
  "text": "- „Neúplné údaje“: text = chybějící údaje blokují odeslání; screenshot = vyplněná pole a chyba „e-mail je již registrovaný“ (ve skutečnosti jde o kolizi e-mailu, nikoli neúplné údaje). Chybí screenshot skutečně chybějících povinných polí.\n- „Read-only stav“: text = zamčené údaje; screenshot = stále tlačítko `Upravit`, rozdíl jen v chybějícím odkazu `Přihlásit se nebo Registrovat`. Není jasné, čím se read-only stav vizuálně pozná (disabled pole? skryté Upravit?).\n- Obr. 2 a 4 jsou téměř identické; není popsán rozdíl mezi „vyplněné“ a „read-only“ kromě přítomnosti přihlašovacího odkazu.\n- Není vysvětleno, proč jsou u obr. 2 a 4 různé hodnoty příjmení (Omajda vs. mockup dříve Pracant v modalu) – mockup data.\n- Text zmiňuje „například u odpovědi již odeslané“ pro read-only, ale chování po odeslání není na screenshotu zdokumentováno."
 },
 {
  "id": "public/odpoved/modalni-okna-upravit-kontaktni-udaje",
  "app": "public",
  "title": "Modální okna - Upravit kontaktní údaje",
  "book": "Odpověď",
  "url": "https://bookstack.vpn.actijobs.com/books/odpoved/page/modalni-okna-upravit-kontaktni-udaje",
  "text": "- Varianta (obr. 3) vs. text: text popisuje jen „stejné okno s předvyplněnými údaji“, ale screenshot zobrazuje e-mail needitovatelný (bez hvězdičky, zašedlý) – není vysvětleno, kdy tento stav nastane (přihlášený uživatel?).\n- Placeholder u pole `Heslo *` v modalu Přihlášení je `napište váš email` – zjevná chyba návrhu/textu.\n- Chybí popis validace hesel (minimální délka, shoda `Heslo` a `Heslo znova`), chování `Zapomenuté heslo` a chování sociálního přihlášení (jaký provider, co se stane s rozečtenou odpovědí).\n- Text neuvádí checkbox `Souhlasím s obchodníma podmínkama` u modalu na této stránce (je na navazující stránce), screenshot ho má zaškrtnutý defaultně.\n- Není popsán úspěch/chyba přihlášení (chybné heslo apod.).\n- Text ani screenshot neřeší, zda se modal Upravit kontaktní údaje otevírá i pro nepřihlášeného (na obr. 2 je odkaz Přihlaste se, na obr. 3 ne)."
 },
 {
  "id": "public/odpoved/modul-kontaktni-udaje-prihlaseni-a-registrace",
  "app": "public",
  "title": "Modul kontaktní údaje - Přihlášení a Registrace",
  "book": "Odpověď",
  "url": "https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje-prihlaseni-a-registrace",
  "text": "- Text: „volba Zapamatovat si mě“ vs. screenshot: `Zůstat přihlášen/a`.\n- Placeholder pole `Heslo *` je `napište váš email` – zjevná chyba v návrhu.\n- Není popsána obnova hesla (`Zapomenuté heslo`), validace hesel, chybové stavy přihlášení/registrace ani chování po kliknutí na X.\n- Text zmiňuje návrat po registraci do odpovědi, ale screenshot žádný návratový stav neukazuje.\n- Screenshoty jsou duplicitní s jinou stránkou (`modalni-okna-upravit-kontaktni-udaje`)."
 },
 {
  "id": "public/odpoved/modul-a-modalni-okna-prilohy-a-zpravy",
  "app": "public",
  "title": "Modul a modální okna - Přílohy a zprávy",
  "book": "Odpověď",
  "url": "https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-a-modalni-okna-prilohy-a-zpravy",
  "text": "- Text u seznamu zmiňuje „ikonami pro stažení, označení a smazání“; screenshot ukazuje jen dvě tlačítka (stáhnout, koš) – ikona „označení“ není zřetelná, není popsáno, jak se dokument vybere/označí pro použití v odpovědi.\n- Není popsáno, co se stane s dokumentem po smazání, pokud je právě použitý jako příloha rozečtené odpovědi.\n- Chybí screenshot samotného modulu `Přílohy a zpráva` s uploadem (je na `detail-odpovedi`).\n- Dialog pro smazání i potvrzení mají stejný titulek `Smazání dokumentu`.\n- Text neřeší oprávnění (zda lze mazat jen vlastní dokumenty) ani limit počtu/velikosti uložených dokumentů."
 },
 {
  "id": "public/muj-ucet-oX5/vypis",
  "app": "public",
  "title": "Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/vypis",
  "text": "- Chybí screenshot skutečného **seznamu agentů** (karty s názvem, parametry, ikonami nastavení/úpravy) – text ho popisuje, ale obr. 2 a 3 jsou omylem/duplicitně `Nový ActiAgent`.\n- Text „samostatná stránka“ u Úpravy agenta vs. screenshot full modalu s X.\n- Přesné texty prázdného stavu se liší (text vs. screenshot) – viz obr. 1.\n- Label `+ Inzerent` (Nový) vs. `+ Firma` (Úprava) – nejasné, který je platný.\n- „Asistentka, Recepční, Administrativ“ – v screenshotu chybí koncové „a“ (možná jen zkrácení/typografická chyba mockupu); název agenta není vstupním polem, je odvozen z parametrů hledání.\n- Text zmiňuje „volba upozornění“ a „název agenta“ ve formuláři (`Přidání agenta`) – screenshot `Nový ActiAgent` žádné pole pro název agenta nemá.\n- Chybí potvrzení mazání agenta (`Smazat agenta` → potvrzovací dialog?), chování `Ponechat agenta` (uloží změnu upozornění a zavře?) a chybové stavy.\n- Hlavička přihlášeného uživatele vs. patička s `Přihlášení`/`Registrace` – pravděpodobně mockup nekonzistence."
 },
 {
  "id": "public/muj-ucet-oX5/pridani-agenta",
  "app": "public",
  "title": "Přidání agenta",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/pridani-agenta",
  "text": "- Text: „formulář s názvem agenta“ vs. screenshot: žádné pole názvu agenta (název je odvozen z parametrů, např. `Asistentka, Recepční, Administrativ` v modalu Nastavení).\n- Obrázek je duplicitní s `Výpis` obr. 3 a v dossieru `Výpis` je popsán nesprávně jako seznam/varianta seznamu.\n- Není popsáno, zda jsou některá pole povinná, jak fungují našeptávače profesí/lokalit, co dělá geolokační tlačítko a jaké jsou chybové stavy.\n- Není popsán důsledek kliknutí na X (zahodí rozpracované parametry?) ani co se stane s prázdným formulářem po `Uložit ActiAgenta`."
 },
 {
  "id": "public/muj-ucet-oX5/nastaveni-agenta",
  "app": "public",
  "title": "Nastavení agenta",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/nastaveni-agenta",
  "text": "- **Tlačítko**: text „Přenastavit agenta → uloží aktuální filtry do agenta“ vs. screenshot „Ponechat agenta“ (a odkaz „Upravit filtry“). Možná starší/novější verze UI; není jasné, zda „Ponechat agenta“ ukládá změněnou frekvenci, nebo jen zavírá modal.\n- **Název agenta**: text tvrdí, že je vidět název agenta; na screenshotu není (jen seznam profesí, lokalita, úvazek, mzda).\n- **Chybí potvrzení smazání** (modal / hláška) — text jen říká, že akce je nevratná.\n- Chybí popis, jak přesně funguje „Ponechat agenta“ vs. uložení změny frekvence."
 },
 {
  "id": "public/muj-ucet-oX5/uprava-agenta",
  "app": "public",
  "title": "Úprava agenta",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/uprava-agenta",
  "text": "- **Samostatná stránka vs. modal**: text „na samostatné stránce“ vs. screenshot jasně ukazuje modal „Úprava ActiAgenta“ s křížkem.\n- **Název agenta**: text uvádí „formulář s názvem agenta“, ale na screenshotu žádné pole názvu není — možná chybí v této verzi, nebo je název odvozen z profesí/filtrů.\n- Není doložen stav po uložení (success hláška, přesměrování) ani chování při nevyplněných/neplatných filtrech.\n- „Stravenky“ a „Burger King“ jsou na screenshotu v sekci „Jakou hledám práci“ jako chipy vedle „+ Klíčové slovo“/„+ Firma“ — není zřejmé, zda jde o klíčová slova, firmy, nebo benefity (nadpisy chipů chybí)."
 },
 {
  "id": "public/muj-ucet-oX5/rozcestnik-E4a",
  "app": "public",
  "title": "Rozcestník",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-E4a",
  "text": "- **Chybějící „Správa zařízení“** na screenshotu vs. text (5 funkcí). Text je novější.\n- **Label**: text „Notifikace (dříve „Správa e-mailů“)“ vs. screenshot „Sprava emailů“.\n- Text tvrdí „dlaždice jednotlivých funkcí“ a „odkaz zpět do rozcestníku“; screenshot ukazuje svislý seznam řádků a jako cestu zpět jen breadcrumb „Můj účet“.\n- Stránka `zmena-hesla` a `zmena-emailu` nemají obrázky — vzhled formulářů není doložen."
 },
 {
  "id": "public/muj-ucet-oX5/zmena-hesla",
  "app": "public",
  "title": "Změna hesla",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-hesla",
  "text": "- Zcela chybí screenshot i přesné labely/validace; v textu je explicitní „!!DOPLNIT!!“.\n- Není jasné, zda se vyžaduje stávající heslo, jaká jsou pravidla složitosti a jaké jsou chybové/success hlášky.\n- Formulace „ostatní relace by měly zůstat platné“ je nejistá (mělo by = návrh chování, ne potvrzené pravidlo)."
 },
 {
  "id": "public/muj-ucet-oX5/zmena-emailu",
  "app": "public",
  "title": "Změna emailu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-emailu",
  "text": "- Chybí screenshot i popis potvrzovacího procesu (explicitní „!!DOPLNIT!!“).\n- Není jasné, zda lze změnit e-mail jen na hlavním účtu, nebo i u jiných rolí, a co se stane, když potvrzení na jedné adrese selže/vyprší.\n- Chybí labely polí, validace a hlášky."
 },
 {
  "id": "public/muj-ucet-oX5/sprava-zasilanych-e-mailu",
  "app": "public",
  "title": "Správa zasílaných e-mailů",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zasilanych-e-mailu",
  "text": "- Text: „U jednotlivých položek jsou přepínače“ — screenshoty ale mají přepínače i u hlaviček skupin „Marketingové emaily“ a „Funkční emaily“ (master toggle); není vysvětleno, jak se master chová k položkám (na screenshotu je master OFF, přitom „Nová funkce“/„Uchazeč v užším výběru“ jsou ON).\n- Text používá „Správa zasílaných e-mailů“ / „Správa e-mailů“ (na stránce Rozcestník „Notifikace“), screenshot „Správa zasíláných emailů“ / „Nastavení zasílaných emailů“ (bez diakritiky, jiné i/y).\n- Není doloženo, zda se změna přepínače ukládá okamžitě, nebo tlačítkem (žádné tlačítko Uložit na screenshotu není).\n- Chybí popis, co přesně dělá „Zrušit odběr emailů“ (zda vypne jen marketingové, nebo vše povolené)."
 },
 {
  "id": "public/muj-ucet-oX5/zruseni-uctu",
  "app": "public",
  "title": "Zrušení účtu",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zruseni-uctu",
  "text": "- Zcela chybí screenshot a podoba jednotlivých potvrzovacích kroků (explicitní „!!DOPLNIT!!“).\n- Pojem „admin účtu“ není definován (hlavní uživatel? firemní admin? vlastník podúčtu?).\n- Není jasné, co se stane po 30 dnech (definitivní výmaz? anonymizace?) ani jaké jsou dopady na přihlášení, e-maily a data.\n- Chybí přesné texty hlášek a tlačítek."
 },
 {
  "id": "public/muj-ucet-oX5/sprava-zarizeni",
  "app": "public",
  "title": "Správa zařízení",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zarizeni",
  "text": "- Gramatická odchylka výsledku jednoho zařízení: screenshot „Byl jste odhlášen s tohoto zařízení“ vs. text „z tohoto zařízení“.\n- Není doloženo, co se stane po odhlášení všech zařízení (zda je odhlášen i aktuální uživatel a přesměrován na login), ani zda aktuální zařízení lze odhlásit jinak.\n- Screenshot neukazuje, jak se seznam změní po odhlášení (zda řádek zmizí), ani chování při selhání.\n- V hlavičce je pořadí hamburger/uživatel prohozené oproti ostatním screenshotům (kosmetická nekonzistence)."
 },
 {
  "id": "public/muj-ucet-oX5/rozcestnik",
  "app": "public",
  "title": "Rozcestník",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik",
  "text": "- **Chybějící položky v textu**: screenshot má navíc „Uložené nabídky“ a „Pracovní profil“; text je neuvádí.\n- **Grid vs. list**: text „mřížka dlaždic“ vs. screenshot svislý seznam řádků.\n- **Rozbitý text** u „Pracovního profilu“ (`?????? ?????? ??? ? ?????????`) a oranžové zvýraznění — není jasné, zda jde o chybu kódování, stav (nevyplněný profil), nebo novou/upozorněnou položku.\n- **Nastavení Účtu podtitulek** na screenshotu: „Změna hesla, Změna emailu, Souhlasy, Zrušení účtu“ — zmiňuje „Souhlasy“, které v podstránce Nastavení účtu (`rozcestnik-E4a`) nejsou; tam je místo toho „Správa zařízení“ a „Notifikace“.\n- Není doloženo, kam vede „Odhlásit se“ a „Uložené nabídky“ ani existence stránek `kontaktni-udaje` a `vypis` (jen odkazy)."
 },
 {
  "id": "public/muj-ucet-oX5/historie-odpovedi",
  "app": "public",
  "title": "Historie odpovědí",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/historie-odpovedi",
  "text": "- **Název modalu**: text „Stav nabídky“ vs. screenshot „Stav náboru“.\n- **Volby ve výběru**: text „Nechci přijmout, Chci jít, Nechci jít, Stále jsem v náborovém procesu, Nabídku mi dosud neodpověděli“ vs. screenshot „Nastoupil jsem, Odmítl jsem, Nepřijali mě, Stále jsem v náborovém procesu, Nikdo mě dosud nekontaktoval“.\n- **Text potvrzení**: text „změnit tento řádek jako ‚Nastoupil jsem‘?“ vs. screenshot „označit tento nábor jako \"Nenastoupil jsem\"“.\n- **Text výsledku**: text „Tento řádek byl úspěšně změněn jako ‚Nevybraný jsem‘. Rádi nabídku vyřešíte.“ vs. screenshot „Tento nábor byl úspěšně označen jako \"Nenastoupil jsem\"“ (bez druhé věty).\n- **Stav „Nenastoupil jsem“**: objevuje se v potvrzení/výsledku, ale není vidět žádný tab s tímto názvem (taby: Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem). Není jasné, do kterého tabu se takový řádek zařadí (možná „Odmítl jsem“ / „Nevybran“ nebo skrytý tab).\n- **Hlavička**: obr. 1 má „Přihlášení / Registrace“, obr. 2–6 mají „Přihlášení“ + „Čeština“, přitom breadcrumb je „Můj účet“ — starší screenshoty / nekonzistence přihlášeného stavu.\n- **Počty vs. obsah**: prázdný tab (0) s nenulovými počty ostatních tabů; tab „Odmítl jsem (0)“ zobrazuje 3 karty; „Nezpracováno (2)“ zobrazuje 5 karet.\n- Text zmiňuje „Jak to dopadlo?“; screenshot „Jak to dopadlo s touto pracovní nabídkou ?“ + tlačítko „Dát vědět >“ (text tlačítko nezmiňuje).\n- Chybí popis, co se stane po odeslání výsledku s řádkem v seznamu (přesun mezi taby) a zda jde stav měnit opakovaně."
 },
 {
  "id": "public/muj-ucet-oX5/naposledy-zobrazene-nabidky",
  "app": "public",
  "title": "Naposledy zobrazené nabídky",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/naposledy-zobrazene-nabidky",
  "text": "- **Retence**: text „maximálně 30 dní stará – potom už se nezobrazuje“ vs. info lišta na screenshotu „Nabídky starší 60 dnů budou automaticky odstraněny“; empty state říká „40 posledních nabídek“. Není jasné, zda 30 dní platí pro vystavení nabídky (inzerát) a 60 dní pro historii zobrazení, nebo jde o starší/novější pravidlo.\n- **Název modalu a texty**: text „nedávnou nabídku“ / „Nabídka byla úspěšně smazána“ vs. screenshot „neaktuální nabídku“ / „Neaktuální nabídka byla smazána“ a titulek „Smazat neaktuální nabídku“.\n- **Koš vs. název položky**: modaly mluví o neaktuální nabídce, ale ukazují „Asistentka Ředitelky“ (v seznamu aktivní, „Uloženo dnes“) — nesoulad mezi příkladem v modalu a badge „Nabídka již není aktuální“ u „Obchodního zástupce“.\n- **Breadcrumb**: prázdný stav „Uložené nabídky“ vs. výpis „Poslední zobrazené nabídky“; rozcestník používá „Naposledy shlédnuté nabídky“. Text popisuje „dobu zobrazení“, screenshot chipy „Uloženo …“ (uložení vs. zobrazení).\n- **Hvězda vs. koš**: není popsáno, co dělá hvězda (pravděpodobně uložení nabídky) a zda lze mazat i aktivní (ne-neaktuální) položky košem; koš je na screenshotu jen u neaktuální položky.\n- Text nepopisuje paginaci, loga firem, info lištu, tlačítko „Zpět na Můj účet“, detail nabídky s poli ani navigaci Předchozí/Další."
 },
 {
  "id": "public/muj-ucet-oX5/zpravy-vypis",
  "app": "public",
  "title": "Zprávy – Výpis",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-vypis",
  "text": "- Text popisuje tečku jen u „Nová funkce“, screenshot ji má i u „Změna podmínek užívání“ (dvě nepřečtené zprávy).\n- Screenshot nemá v těle nadpis (H1) — title je pouze v breadcrumbu (`Zprávy`), přestože dossier H1 = „Zprávy – Výpis“.\n- Není popsáno chování po přečtení (kdy tečka zmizí), řazení zpráv (nejnovější nahoře?), stránkování, prázdný stav ani jestli jsou zprávy per-uživatel nebo globální.\n- Patička na screenshotu je odlišná od novějších screenshotů v knize Můj účet (tam je „Pro firmy / Přihlášení / Registrace / …“) → screenshot je pravděpodobně starší verze.\n- Relativní čas „Před 3 hodinami“ vs. absolutní data u ostatních zpráv – není definováno pravidlo formátu."
 },
 {
  "id": "public/muj-ucet-oX5/zpravy-detail",
  "app": "public",
  "title": "Zprávy – Detail",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zpravy-detail",
  "text": "- Text zmiňuje „prodloužení členství“ v obsahu zprávy; screenshot ho neobsahuje.\n- Datum v seznamu (`23.04.2025`) vs. datum odstávky v textu (`11.–12.12.2022`) — pravděpodobně starý vzorový text zprávy.\n- Není jasné, zda je odkaz v textu (`ActiJobs`) vždy odkaz, ani zda detail obsahuje datum publikace nebo tlačítko zpět.\n- Chybí popis stavu neexistující/neoprávněné zprávy.\n- H1 dossier je „Zprávy – Detail“, na obrazovce je „Detail zprávy“ jen v breadcrumbu."
 },
 {
  "id": "public/muj-ucet-oX5/kontaktni-udaje",
  "app": "public",
  "title": "Kontaktní údaje",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/kontaktni-udaje",
  "text": "- **Editovatelný E-mail v editaci (obr. 2) vs. text „e-mail je vázaný na účet – změna e-mailu patří do nastavení účtu, ne sem“.** Které chování je platné, není rozhodnuté.\n- Placeholder text v levém panelu „…je dobré ho vyplnit něco něco“ je zjevně mockupový zástupný text.\n- Breadcrumb je `ActiJobs · Kontaktní údaje` (bez `Můj účet`), zatímco dashboard tuto dlaždici řadí pod Můj účet.\n- Není popsána validace (formát e-mailu, telefonu), chybové hlášky, chování při neuložení ani stav prázdných údajů (první vyplnění).\n- Není jasné, zda po `Uložit` se rovnou přepne zpět do read-only stavu (implikováno, ale screenshot to neukazuje).\n- Patička se liší od screenshotů Zprávy (starší varianta s logem ActiUnit) → různé verze UI v knize."
 },
 {
  "id": "public/muj-ucet-oX5/rozcestnik-profilu-uchazece",
  "app": "public",
  "title": "Rozcestník profilu uchazeče",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-profilu-uchazece",
  "text": "- **Název stránky „Rozcestník profilu uchazeče“ vs. screenshoty:** obr. 1 je dashboard „Můj účet“, obr. 2–4 jsou „Pracovní profil“ – žádná obrazovka s názvem „Profil uchazeče“ ani „Rozcestník profilu uchazeče“.\n- **Text vs. obrázky:** text zmiňuje „seznam dovedností, blok Přizpůsobte si priority a tlačítko Dokončit profil“ a pruh „Vytvořte si profil“ – na žádném screenshotu nejsou.\n- **Počty v dashboardu:** text říká, že Uložené nabídky mají „5 nových nabídek“; screenshot má 5 nových nabídek u ActiAgenta a Uložené nabídky 25 nabídek; text vynechává dlaždici Nastavení Účtu a nezmiňuje oranžový Pracovní profil s `??????`.\n- **Význam barev pruhů:** text jen říká červený = neúplný, oranžový = varování před dokončením, bez pruhu = bez varování. Není jasné, zda jde o 3 různé stavy téhož uživatele v čase, nebo varianty designu (mockupy). Obr. 3 a 4 mají „Zde si vytvoříte nový email“ (zřejmě copy-paste chyba, správně asi „nový profil“/„novou požadovanou práci“).\n- **Jak se má profil „dokončit“** (které sekce, validace, míra dokončení) není na této stránce popsáno; odkaz na `Profil uchazeče` je jen v Související.\n- Chybí popis chování tlačítek `Životopis`, `Náhled profilu`, `Upravit` a `Odhlásit se` (kam přesně vedou).\n- Není popsáno, co zobrazí dlaždice ActiAgent (5 nových nabídek) a zda je badge počítadlo nepřečtených/nových položek."
 },
 {
  "id": "public/muj-ucet-oX5/profil-uchazece",
  "app": "public",
  "title": "Profil uchazeče",
  "book": "Můj účet",
  "url": "https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/profil-uchazece",
  "text": "- Stránka je explicitně nedodělaná: `!!DOPLNIT!! Chybí obrazový podklad samostatné stránky profilu a popis jednotlivých sekcí (dovednosti, priority, historie).`\n- Není jasné, zda je „Profil uchazeče“ samostatná obrazovka, nebo jen jiný název pro „Pracovní profil“ zobrazený na screenshotech stránky Rozcestník profilu uchazeče.\n- Není znám žádný layout, pole, validace, stavy ani propojení na editaci.\n- Není popsán vztah mezi „profilem uchazeče“, „pracovním profilem“, „dovednostmi“, „prioritami“ a „mírou dokončení“ (doporučuje se sladit s knihou Můj účet / Odpověď)."
 },
 {
  "id": "public/napoveda-a-faq/faq",
  "app": "public",
  "title": "FAQ",
  "book": "Nápověda a FAQ",
  "url": "https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/faq",
  "text": "- Dossier sám uvádí: „Chybí text dokumentu i popis mockupu New Mockup 1 – nelze ověřit konkrétní komponenty.“\n- Není jasné, zda FAQ obsahuje vyhledávání, filtrování nebo kategorie.\n- Není znám zdroj dat dotazů (statický obsah vs. CMS).\n- Komponenty jsou označeny jen pravděpodobnostmi (40 %) – nelze je brát jako potvrzené UI.\n- Není znám vztah mezi stránkou „FAQ“ a stránkou „Nápověda“ (ta řeší ceník/ActiBony) – možná dvě různé části jedné nápovědní sekce.\n- Chybí popis stavů empty/loading/error a veškerá oprávnění."
 },
 {
  "id": "public/napoveda-a-faq/napoveda",
  "app": "public",
  "title": "Nápověda",
  "book": "Nápověda a FAQ",
  "url": "https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/napoveda",
  "text": "- Dossier sám uvádí: „Nejsou zřejmé konkrétní hodnoty u některých řádků tabulky (číselné údaje bez popisků)“; „Chybí rozlišení, které sloupce patří kterému tarifu“; „Není jasné chování tlačítka Zobrazit více“; „Chybí informace o validaci/chybových stavech“.\n- **TRIO** je v textu i v pravých panelech, ale chybí jako sloupec v ceníku (MINI/STANDARD/PLUS/PREMIUM). Je TRIO jiný produkt, starší název, nebo další tarif?\n- **Topování zdarma inzerce:** text „každá inzerce zdarma je topována“ vs. tabulka jen `4×` u PREMIUM.\n- **Symboly ○:** není vysvětleno, zda znamenají „neobsahuje“ nebo jen nevyplněný mockup; u některých řádků (Profil zaměstnavatele, Logo, Významný zaměstnavatel, Značky, Správa inzerátů) jsou ○ ve všech sloupcích, což nedává smysl.\n- **Opakované panely vpravo** (3× stejný obsah) – není jasné, zda jde o varianty layoutu, různé stavy nebo duplicitní Balsamiq artboardy; který je platný?\n- Mockup 1 (texty v dossieru) není jako obrázek – chybí jeho vzhled.\n- Nejsou popsány stavy empty/loading/error, oprávnění ani navigační cíle tlačítek `Přehled` a `Zobrazit více`.\n- Odlišná terminologie: „Inzerce Zdarma v rámci členství: BRONZE/SILVER“ vs. text „Každá inzerce zdarma je topována“ – vztah úrovní BRONZE/SILVER k topování není popsán."
 },
 {
  "id": "public/napoveda-a-faq/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu",
  "app": "public",
  "title": "Projít celý systém a udělat nápovědy kromě ceníku a tiketů",
  "book": "Nápověda a FAQ",
  "url": "https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu",
  "text": "- Není to produktová specifikace – chybí popis, rozsah jednotlivých nápověd, forma (tooltip, modální okno, stránka, text v UI) i cílové obrazovky.\n- Není známo, co přesně znamená „kromě ceníku a tiketů“ (které moduly jsou vynechané a proč).\n- Není jasné, zda úkol patří do produktové dokumentace ActiJobs (shelf public), nebo jde o omylem zařazený interní task.\n- Chybí jakýkoli termín, zodpovědná osoba nebo odkaz na tiket."
 },
 {
  "id": "zadani/zadani-projektu/rozcestnik",
  "app": "zadani",
  "title": "Rozcestník",
  "book": "Zadání projektu",
  "url": "https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/rozcestnik",
  "text": "- Odkaz `Inzertní profily (návrh)` míří na knihu `muj-ucet-sUe/chapter/inzertni-profily`; v textu je kapitola označena jako nově zpracovaná.\n- `Refactored` komponenty mají být jediné povolené z Au.Net.UI (kontext pro tooling/design system).\n- Jinak bez rozporů (meta stránka)."
 },
 {
  "id": "zadani/zadani-projektu/prehled-a-kontext",
  "app": "zadani",
  "title": "Přehled a kontext",
  "book": "Zadání projektu",
  "url": "https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/prehled-a-kontext",
  "text": "- Žádné rozpory v textu.\n- Otevřené: kvalita doprogramovaného rozšíření .NET identity (posoudit, zda používat); stav dokončení Au.Net.UI (dodělává se).\n- Gating pravidlo pro vývojáře: custom komponenty jen výjimečně, jinak Au.Net.UI (`Refactored`), případně se zeptat."
 },
 {
  "id": "zadani/zadani-projektu/pravidla-spoluprace-a-dokumentace",
  "app": "zadani",
  "title": "Pravidla spolupráce a dokumentace",
  "book": "Zadání projektu",
  "url": "https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/pravidla-spoluprace-a-dokumentace",
  "text": "- AiDevBoard je v této kapitole popsán jako součást doporučení („Celkově by bylo dobré vygenerovat přehledový web“), v otevřených bodech je uvedeno, že není součástí zadání, ale je doporučený nástroj – mírný rozdíl v závaznosti.\n- MCP server pro automatické promítání je jen pravděpodobný návrh, ne hotové rozhodnutí.\n- Není určen konkrétní opensource nástroj pro flow."
 },
 {
  "id": "zadani/otevrene-body-a-nalezy/otevrene-body-k-doplneni",
  "app": "zadani",
  "title": "Otevřené body k doplnění",
  "book": "Otevřené body a nálezy",
  "url": "https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/otevrene-body-k-doplneni",
  "text": "- Stránka je sama souhrnem otevřených otázek; klíčové produktové nejasnosti k rozhodnutí:\n  - Události: vzniká při zablokování nabídky z Admin tiketu `Nahlášený inzerát` samostatná Business událost, nebo se projeví jinak?\n  - Zprávy: jak smazat/odvolat zprávu zařazenou k odeslání před jejím odesláním?\n  - Business: tahat Banky/Měny/Kurzy z API? Obsah Admin dashboardu (KPI, souhrny, moduly) je otevřený, návrh ve vývoji; Business Homepage a přihlášení nedopracované.\n  - Datové zdroje: stránky Profese, Seznamy, Firmy, Nabídky čekají na zadání (pozn.: kapitola Datové zdroje je jinde zmíněna jako „zpracováno“ pro Státy/Banky/Měny, ale Datové zdroje samotné čekají).\n  - Inzerenti: zadání 6.3 je zastaralé (záložky vs jednostránkový detail s menu Možnosti; Peněženka → ActiBony; Firmy → Subjekty; chybí Odpovědi a Objednávky a faktury).\n  - Rozpor v názvosloví: `Promokódy` vs `Promo kódy`; `Členství – chybí podklad 02. - Detail - Členství` – může jít o detail inzerenta, ne stránku Služby Členství.\n  - Některé stránky označené jako „zpracováno“ mají přesto výslovně uvedené chybějící podklady (např. Státy, Banky, Měny)."
 },
 {
  "id": "zadani/otevrene-body-a-nalezy/nalezy-z-dokumentace",
  "app": "zadani",
  "title": "Nálezy z dokumentace",
  "book": "Otevřené body a nálezy",
  "url": "https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/nalezy-z-dokumentace",
  "text": "- Stránka je sama soupisem rozporů; mezi nejdůležitější produktová rozhodnutí patří:\n  - Business vs Public rozdílné kategorie e-mailů (Informační vs Marketingové; Slevové kódy/Nové funkce vs Nová funkce/Nový produkt) – je to záměr?\n  - Bankovní údaje – dva stejné výsledky „Bankovní účet byl změněn“ (změna účtu i aktualizace tokenu) – záměr?\n  - Odblokování – dva různé dialogy (dvoukrokový vs jedno potvrzení) – sjednotit.\n  - Čas schvalování 24 h vs 48 h – sjednotit.\n  - „Pouze pokud je inzerce za AB“ – nejasná formulace.\n  - Zablokování nabídky vs Business událost (viz Otevřené body).\n  - Rozdílné chování Hledání bez výsledku (Smazat vs Přidat jako klíčové slovo).\n- Datované bloky obsahují i interní poznámky („v exportu se nezobrazují“, „vzorová data“), které nejsou součástí UI."
 }
];
