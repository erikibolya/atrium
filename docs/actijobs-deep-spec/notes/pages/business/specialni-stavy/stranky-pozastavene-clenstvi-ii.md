# Stránky pozastavené členství II

- **ID:** `business/specialni-stavy/stranky-pozastavene-clenstvi-ii`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-pozastavene-clenstvi-ii
- **Důvěryhodnost:** střední–vysoká – stránka obsahuje pouze H1 a 8 screenshotů (žádný textový snapshot ani pravidla), všechny obrázky jsou čitelné; textové vysvětlení stavu je pouze v samotných UI prvcích a poznámkách na obrázcích.

## Shrnutí
Sada 8 mockupů stavu **pozastaveného členství** (Business portál). Jde o analogii stránky „Stránky nemá členství“, ale s oranžovou výstražnou stylistikou (trojúhelník místo červeného křížku), hlavičkovým pillem „Členství je pozastaveno ⓘ“ a modaly s jediným tlačítkem „Ok“ / „Zpět“. Zahrnuje blokaci inzerce a zvýhodnění (s info modaly důvodu), blokaci dobití ActiBonů, správu uživatelů, okno z nabídek, inzertní profil, nákup služeb, Home a mobilní menu.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (`frantisek.navak`) s účtem, jehož členství je pozastaveno (CLASSIC) – vidí data účtu, ale akce vyžadující aktivní členství jsou blokované.
- Administrátor účtu: zobrazený v detailu uživatele/roli (badge Administrátor), výjimky v seznamu info modalu („kromě administrátora“).
- Systém/administrátor ActiJobs: důvod pozastavení (ověření identity firmy, vulgární nabídky).

## Obrazovky a stavy
### 1. Inzerovat a zvýhodnit inzerci – pozastavené členství (obr. 1)
- Žlutá poznámka: „Když klikne uživatel na odkaz této stránky a má pozastavené členství“.
- Breadcrumb `ActiJobs - Nabídka - Inzerovat`; hlavička logo „ActiJobs Business“; vpravo oranžově orámovaný pill **„⚠ Členství je pozastaveno ⓘ“** a user pill `frantisek.navak`.
- Střed: oranžová kruhová ikona s výstražným trojúhelníkem, nadpis **„Momentálně není možné inzerovat nabídky“**, podtitul „Členství je pozastaveno“; **žádné akční tlačítko** (na rozdíl od neaktivního členství).
- Dole pod obrazovkou dva **Info modaly** (odkazované z ikony ⓘ v hlavičce):
  - **Info / „Členství je pozastaveno“ – Důvod a řešení**: „Nepodařilo se automaticky ověřit identitu Vaší firmy. Ověření budeme řešit v nejbližší možné době. Po dobu ověření bude členství pozastaveno. Samozřejmostí je, že po ověření bude členství o tuto dobu prodlouženo.“ + „Pro tuto situaci jsme vytvořili událost“. Následuje „Funkce které není možné dočasně využívat“: Inzerce nabídek (v mockupu dvakrát), Vytvářet uživatelské účty, Upravovat uživatelské účty kromě administrátora, Přihlášení uživatelů kromě Administrátora, Úprava inzertního profilu.
  - **Info / „Členství je pozastaveno“ – Důvod**: „Opakované vulgarity ve vašich nabídkách.“ + stejný seznam „Funkce které není možné dočasně využívat“.
- Fialová poznámka tvůrce: „Zde se to bude muset změnit. Dáme jsem tlačítko zaslat ověřovací kód do datové schránky nebo spíš odkaz na stránku ‚O účtu‘ a tam je ověření přes datovou schránku.“

### 2. Nemůže koupit ActiBony (obr. 2)
- Peněženka v pozadí (ztmavená): „Aktuální zůstatek v peněžence je 1 000 326 AB“, tlačítko „+ Koupit ActiBony“, Souhrn ActiBonů (11 500 000 / 13 000 / 1 500 000 / 10 123 523 AB), Transakce (Nákup ActiBonů, Inzerce SILVER, ActiBony ke členství…, Zobrazit vše; sekce je v mockupu dvakrát).
- Modal **„Dobití ActiBonů“** s X: oranžový trojúhelník, text **„Momentálně není možné dobit ActiBony, protože máte pozastavené členství“**, jediné teal tlačítko **„Ok“**.
- Hlavička: oranžový pill „Členství je pozastaveno ⓘ“, user pill.

### 3. Uživatelé (obr. 3 – přehled, modal Přidat uživatele, detail, modal Možnosti)
- Přehled: „Přehled uživatelů a jejich práv“, podtitul „Každý uživatel je zároveň kontaktní osoba, která se přidává k nabídce“, tlačítko „+ Přidat uživatele“; Vincent Šéfík (Administrátor), Norbert Makaví / František Manažírek / Helmut Arbeit (badge „Pozastavené členství“).
- Modal **„Přidat uživatele“**: oranžový trojúhelník, „Momentálně není možné přidat uživatele, protože máte pozastavené členství“, tlačítko „Ok“.
- Detail uživatele Martina Tahavá: Email, Telefon, Datum registrace 22.05.2022, Stav „Pozastavené členství“; Práva (✓ Může utrácet ActiBony; ✗ Může prohlížet historii objednávek; ✗ Může spravovat inzerce všech uživatelů; ✗ Může spravovat odpovědi všech uživatelů; ✗ Může zobrazovat odpovědi všech uživatelů); tlačítko „••• Možnosti“.
- Modal **„Možnosti“**: Upravit základní údaje / Upravit práva / Deaktivovat uživatele – „Možné pouze s aktivním členstvím“; Smazat uživatele.
- Hlavička: oranžový pill „Členství je pozastaveno ⓘ“.

### 4. Okno z nabídek – Nemůže koupit ActiBony (obr. 4)
- Modal **„Inzerce nabídky“** s X: oranžový trojúhelník, text „Momentálně není možné inzerovat nabídku, protože máte pozastavené členství“, jediné tlačítko **„Zpět“**.

### 5. Inzertní profil (obr. 5 + detail modalu Možnosti)
- Stejný profil „Amrest a.s.“ jako u neaktivního členství: logo AmRest, Zobrazení loga (V detailu inzerenta ✓, V inzerátu ✗, Jako významný zaměstnavatel ✗), Základní údaje (Název profilu Amrest a.s., Firma Amrest a.s., Typ profilu Přímý zaměstnavatel, Počet zaměstnanců 1 000 - 1 500, Obory Gastronomie), „••• Možnosti“.
- Modal **„Možnosti“** (celý oranžově uzamčen): Logo – „Možné pouze s aktivním členstvím“; Firma – „Možné pouze s aktivním členstvím“ + žlutá poznámka „Upgrade“; Název profilu – „Možné pouze s aktivním členstvím“; Další údaje – „Možné pouze s aktivním členstvím“.
- Hlavička: oranžový pill „Členství je pozastaveno ⓘ“.

### 6. Nákup služeb (obr. 6)
- Breadcrumb `ActiJobs - Účet společnosti - Nákup služeb`; oranžová kruhová ikona trojúhelníku; nadpis **„Momentálně není možné objednat služby“**, podtitul „Členství je pozastaveno“.
- Dole pod screenshotem je částečně vidět část dalšího stavu: nadpis „Členství“ a řádek se smajlíkem „Máte maximální možné členství“ (oříznuto).
- Hlavička: oranžový pill „Členství je pozastaveno ⓘ“; patička bez odkazu Registrace (Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt).

### 7. Home – pozastavené členství (obr. 7)
- Horní proužek: oranžová tečka + **„Členství CLASSIC je platné ještě 325 dní“** (rozpor se stavem pozastaveno – viz Rozpory).
- Nadpis „Přehled uživatele František Novák“ / „Microsoft Czech Republic a.s.“, tlačítka Nabídky / Odpovědi.
- Oranžový alert pruh: **„⚠ Členství CLASSIC je pozastaveno“** + odkaz **„Více info“** (bez tlačítka).
- Dlaždice: Nová nabídka, Neposouzené odpovědi (4 Odpovědi), Dobít ActiBony (12 000 AB).
- Karty: Přehled nabídek (Aktivní nabídky 8, Neaktivní nabídky 0, Koncepty nabídek 4 – bez řádku Zablokované), Přehled uchazečů (Neposouzení 4, Předvybraní 30, Užší výběr 12 – bez Vybraní), Souhrn ActiBonů (Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB), Souhrn placených inzercí (SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, Celkem 10 123 523 AB).
- Hlavička oranžový pill „Členství je pozastaveno ⓘ“; patička „Stan se naším fanouškem“, Pro uchazeče, Obchodní podmínky, Ceník, Kontakt, Copyright, ActiUnit.

### 8. Řešení v mobilu (obr. 8)
- Desktop hlavička: oranžový pill „Členství je pozastaveno ⓘ“ + user pill; mobilní varianty: sdružený pill „⚠ frantisek.navak | ☰“ s badge 26, varianta se zvonkem (26) + pill „⚠ frantisek.navak | ☰“, kompaktní „🔔26 | ⚠ | ☰“, „🔔26 | ☰“.
- Mobilní menu: „Menu / frantisek.novak“ + X; „⚠ Členství je pozastaveno ⓘ“ (oranžově), Hlavní přehled, Nabídky, Odpovědi (badge „323 neposouzených“), Můj účet, Pro uchazeče >, Rychlý přístup: Přidat nabídku, Dobít ActiBony; dole CS a Odhlásit.

## Uživatelský průběh (kroky)
1. Uživatel s pozastaveným členstvím otevře Inzerovat (nebo klikne na odkaz stránky) → stav „Momentálně není možné inzerovat nabídky / Členství je pozastaveno“ (bez CTA).
2. Klik na ⓘ v hlavičkovém pillu „Členství je pozastaveno“ → Info modal s důvodem a řešením + seznamem dočasně nedostupných funkcí (dvě varianty: ověření identity firmy; opakované vulgarity).
3. Peněženka → klik „+ Koupit ActiBony“ → modal „Dobití ActiBonů“ s hláškou „…protože máte pozastavené členství“ → „Ok“ modal zavře.
4. Nabídky → Inzerce nabídky → modal „Inzerce nabídky“ s hláškou „…protože máte pozastavené členství“ → „Zpět“ zavře.
5. Uživatelé → „+ Přidat uživatele“ → modal s hláškou „…protože máte pozastavené členství“ → „Ok“.
6. Detail uživatele → „••• Možnosti“ → Upravit údaje/práva, Deaktivovat = „Možné pouze s aktivním členstvím“.
7. Inzertní profil → „••• Možnosti“ → všechny položky (Logo, Firma, Název profilu, Další údaje) uzamčené „Možné pouze s aktivním členstvím“; u Firmy odkaz „Upgrade“.
8. Nákup služeb → stav „Momentálně není možné objednat služby / Členství je pozastaveno“.
9. Home → oranžový pruh „Členství CLASSIC je pozastaveno / Více info“ → info modal(y) s důvodem.
10. Mobil: hamburger menu → stav „Členství je pozastaveno ⓘ“ a menu položky.

## Formuláře, pole a tabulky
- Žádné editovatelné formuláře (vše blokováno); stejné tabulky/seznamy jako u neaktivního členství: Souhrn ActiBonů, Souhrn placených inzercí, Transakce, Přehled uživatelů (jméno, e-mail, telefon, badge Administrátor/Pozastavené členství), Detail uživatele (Email, Telefon, Datum registrace, Stav, Práva checklist, Možnosti).
- Info modaly: titulek „Info“, podtitul „Členství je pozastaveno“, sekce „Důvod a řešení“ / „Důvod“, „Funkce které není možné dočasně využívat“ (bullet list), tlačítko X.

## Pravidla a validace
- Pozastavené členství blokuje dočasně: Inzerce nabídek, Vytvářet uživatelské účty, Upravovat uživatelské účty kromě administrátora, Přihlášení uživatelů kromě Administrátora, Úprava inzertního profilu; dále dobití ActiBonů, přidání uživatele, objednání služeb, inzerci nabídky.
- Všechny akce jsou blokované s oranžovým varováním (trojúhelník) místo červeného křížku; v modalech chybí „Objednat členství“ a je jen „Ok“ nebo „Zpět“.
- Důvody pozastavení na obrázcích: (a) nepodařilo se automaticky ověřit identitu firmy – členství bude po dobu ověření pozastaveno a po ověření prodlouženo, (b) opakované vulgarity v nabídkách.
- Všechny položky v Možnostech inzertního profilu jsou „Možné pouze s aktivním členstvím“.
- Home zůstává vidět (statistiky + peněženka), jen s oranžovým pruhem.

## Navigace a vazby
- Hlavičkový pill „Členství je pozastaveno ⓘ“ → info modal(y) „Info – Členství je pozastaveno“.
- Home alert „Více info“ → info modal s důvodem.
- Tlačítka v modalech: „Ok“, „Zpět“.
- Odkazy v patičce: Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt (u Home/Inzertní profil Pro uchazeče, Obchodní podmínky, Ceník, Kontakt).
- Související (kontext knihy Speciální stavy): „Stránky nemá členství“ (obdobné stavy pro neaktivní členství), „Pozastavené členství - pohled administrátora“ (Home popis).

## Data a entity
- Členství (typ CLASSIC, stav pozastaveno, důvod pozastavení, doba prodloužení po ověření), účet společnosti (Microsoft Czech Republic a.s.), uživatelé (jméno, e-mail, telefon, datum registrace, role, stav Pozastavené členství, práva), peněženka ActiBonů a transakce, placené inzerce (SILVER/GOLD/PLATINUM), nabídky (aktivní/neaktivní/koncepty), odpovědi/uchazeči, inzertní profil (Amrest a.s., logo, zobrazení loga, typ, počet zaměstnanců, obory), notifikace (badge 26, 323 neposouzených), událost („Pro tuto situaci jsme vytvořili událost“).

## Obrázky (co na nich skutečně je)
1. **Inzerovat a zvýhodnit inzerci.png** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/inzerovat-a-zvyhodnit-inzerci.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/inzerovat-a-zvyhodnit-inzerci.png – blokace inzerce s oranžovým trojúhelníkem + dva Info modaly s důvody (ověření identity, vulgarity) a seznamem funkcí; žlutá a fialová poznámka tvůrce; potvrzuje stav pozastavení, přidává detaily důvodů.
2. **Nemůže koupit ActiBony.png** – `…/nemuze-koupit-actibony.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/nemuze-koupit-actibony.png – peněženka + modal „Dobití ActiBonů“ („…protože máte pozastavené členství“, „Ok“).
3. **Uživatele.png** – `…/uzivatele.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/uzivatele.png – přehled uživatelů (badge Pozastavené členství), modal Přidat uživatele (Ok), detail uživatele, modal Možnosti.
4. **Okno z nabídek - Nemůže koupit ActiBony.png** – `…/okno-z-nabidek-nemuze-koupit-actibony.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/okno-z-nabidek-nemuze-koupit-actibony.png – modal „Inzerce nabídky“ („…protože máte pozastavené členství“, „Zpět“).
5. **Inzertní profil.png** – `…/inzertni-profil.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/inzertni-profil.png – profil Amrest a.s. + modal Možnosti se všemi položkami „Možné pouze s aktivním členstvím“ (Logo, Firma+Upgrade, Název profilu, Další údaje).
6. **Nákup služeb.png** – `…/nakup-sluzeb.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/nakup-sluzeb.png – „Momentálně není možné objednat služby / Členství je pozastaveno“ + oříznutý stav „Máte maximální možné členství“.
7. **Home.png** – `…/home.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/home.png – Home s oranžovým pruhem „Členství CLASSIC je pozastaveno / Více info“ + dlaždice a 4 karty.
8. **Řešení v mobilu.png** – `…/reseni-v-mobilu.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/reseni-v-mobilu.png – mobilní hlavičky a menu se stavem „Členství je pozastaveno ⓘ“.

## Rozpory a otevřené otázky
- **Stránka nemá vůbec žádný textový obsah** kromě nadpisu – veškeré chování je nutné číst z obrázků; nejsou zde žádná pravidla ani stavový automat.
- **Home.png**: horní proužek říká „Členství CLASSIC je platné ještě 325 dní“, ale pruh i hlavička říkají „Členství je pozastaveno“ – vnitřní rozpor mockupu (pravděpodobně starší/zkopírovaný řádek).
- **Důvod pozastavení**: obr. 1 ukazuje dva různé důvody (ověření identity firmy; vulgární nabídky). Stránka „Pozastavené členství - pohled administrátora“ uvádí jako důvod „neuhrazená platba“. Není jasné, které důvody jsou skutečné a zda se liší podle typu pozastavení.
- **Odkaz na řešení**: text u Home pozastaveného členství říká „odkazem na řešení“ / „Objednávky a faktury“, obr. 1/7 ukazují ⓘ → info modal a „Více info“; fialová poznámka naznačuje, že finální řešení (datová schránka / stránka „O účtu“) ještě není rozhodnuté.
- **Seznam funkcí**: „Inzerce nabídek“ je v info modalu uvedena dvakrát (duplicita v mockupu).
- **Logo v inzertním profilu**: zde je uzamčeno i Logo („Možné pouze s aktivním členstvím“), zatímco na stránce „Stránky nemá členství“ (obr. 5) bylo Logo editovatelné („Úprava loga“).
- Oříznutý stav u Nákup služeb („Máte maximální možné členství“) není vysvětlený.
- Chybí: přesné podmínky prodloužení členství, délka pozastavení, kdo pozastavení zadává, přechody mezi stavy (pozastaveno → aktivní).

## Poznámka pro kroková vizualizace
- `Business Home (členství pozastaveno)` → [klik ⓘ v hlavičce / Více info] → `Info modal Členství je pozastaveno` (Důvod a řešení + Funkce které není možné dočasně využívat).
- `Business Home (pozastaveno)` → [Inzerovat] → `Blokace: Momentálně není možné inzerovat nabídky` (bez CTA).
- `Nabídky → Inzerce nabídky` → `Modal Inzerce nabídky (Zpět)` → zpět.
- `Peněženka → + Koupit ActiBony` → `Modal Dobití ActiBonů (Ok)` → zpět.
- `Uživatelé → + Přidat uživatele` → `Modal Přidat uživatele (Ok)`; `Detail uživatele → Možnosti` (vše jen s aktivním členstvím).
- `Inzertní profil → Možnosti` → všechny položky uzamčené (Logo, Firma+Upgrade, Název profilu, Další údaje).
- `Účet společnosti → Nákup služeb` → `Blokace: Momentálně není možné objednat služby`.
- `Mobil: hamburger` → `Menu (Členství je pozastaveno ⓘ)`.

## Tooling potřeba v Atrium
- Barevné varianty stavu členství (aktivní = zelená/teal, neaktivní = červená, pozastavené = oranžová) včetně pillu v hlavičce a banneru na Home.
- Info modal „Členství je pozastaveno“ s editovatelným důvodem a seznamem omezených funkcí (data-driven, ne hardcoded).
- Stejná knihovna blokačních modálů jako u neaktivního členství, ale s jedním tlačítkem (Ok / Zpět) a oranžovým trojúhelníkem.
- Zobrazení mockupových poznámek (poznámky tvůrců) volitelně jako anotace nad screenshoty.
