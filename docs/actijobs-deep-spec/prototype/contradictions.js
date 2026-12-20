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
  "text": "- Název: stránka i nadpis tvrdí „Správa zasílaných e-mailů“, screenshot breadcrumb i veřejný nadpis mají „zasíláných emailů“ (krátké í) – sjednotit.\n- Skupinový přepínač u „Informační emaily“ je na obou screenshotMch vizuálně vypnutý (bílý obrys), ale podpoložky jsou zapnuté (teal). Není vysvětleno chování master toggle (tri-state? nezávislý? jen dekorativní?).\n- Text říká, že veřejná varianta je pro „uživatele, který není přihlášen nebo je přihlášen jako jiný uživatel“ – není popsáno, jak se pozná/ověří vlastník odkazu (token v URL?) a zda lze nastavení měnit bez přihlášení.\n- Chybí popis ukládání (auto-save po přepnutí? žádné tlačítko Uložit na screenshotu) a chybových stavů.\n- V obrázku 1 je „Copyright © 2015 ActiUnit s.r.o.“, v obrázku 2 „©2023 ActiJobs.com“ – různé patičky (starší vs. novější screenshot)."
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
 }
];
