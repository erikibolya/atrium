# Uživatel nemá práva

- **ID:** `business/specialni-stavy/uzivatel-nema-prava`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/uzivatel-nema-prava
- **Důvěryhodnost:** střední–vysoká – 14 Balsamiq screenshotů pokrývá všechny popsané obrazovky a většina sedí s textem; mockupy jsou starší (2015, „A Web Page“, `http://www.actijobs.cz`) a obsahují drobné překlepy v hláškách; několik rozporů text vs. obrázek (viz Rozpory).

## Shrnutí
Sada obrazovek a stavů Business portálu ActiJobs pro uživatele bez potřebných oprávnění: omezená práva podúčtu (nemůže spravovat peněženku, uživatele, profily, fakturaci, cizí inzerci/odpovědi), plus přihlašovací chybové stavy (deaktivovaný účet administrátorem, blokovaný účet ActiJobs, účet bez platného členství). Cílem je definovat, jak UI vypadá a jaké hlášky zobrazuje, když uživatel nemá právo akci provést.

## Aktéři a oprávnění
- Přihlášený běžný (pod)uživatel firemního účtu (`frantisek.navak`, bez admin role): vidí stránky účtu, ale sekce jen pro administrátora jsou šedé s vysvětlující poznámkou; v seznamech/peněžence nevidí akční tlačítka; u cizí inzerce má jen „Kopírovat“.
- Administrátor účtu: může měnit e-mail, spravovat uživatele, profily, fakturační údaje, dobíjet ActiBony, upravovat/zvýhodňovat/ukončovat/mazat cizí inzerci (vše, co je zde uživateli zakázáno).
- Uchazeč / přihlašovací stránka: chybové modaly při přihlášení deaktivovaného, blokovaného účtu a účtu bez členství.
- Systém/administrátor ActiJobs: deaktivace uživatele administrátorem, blokace účtu, neplatné členství.

## Obrazovky a stavy
### 1. Účet inzerenta – rozcestník účtu společnosti (obr. 1)
- Hlavička bez „Business“: logo ActiJobs, vpravo user pill `frantisek.navak` + hamburger. Breadcrumb `ActiJobs - Účet společnosti`.
- Karta se seznamem 8 řádků (ikona, titulek, popis, chevron `>`):
  - **Nákup služeb** – šedě, popis „Do této sekce má přístup pouze administrátor“ (žlutá poznámka tvůrce na tento řádek odkazuje).
  - **Objednávky a faktury** – šedě, „Pro přístup do této sekce nemáte dostatečná práva/oprávnění“ (žlutá poznámka).
  - **Peněženka** – šedě, „Pro přístup do této sekce nemáte dostatečná práva/oprávnění“.
  - **Uživatelské účty** – „Uživatelé a práva uživatelů“.
  - **Inzertní profily** – „Logo, komerční název, obory činností, počet zaměstnanců atp“.
  - **Inzerenti** – oranžový titulek, „Vaše subjekty něco něco“.
  - **Fakturační údaje** – „Sídlo, fakturační adresa, IČO atp.“
  - **Nastavení Účtu** – „Změna hesla, změna emailu, správa emailů a zrušení účtu“.
- Dole tlačítko „Odhlásit se“ s ikonou vypnutí.
- Patička: Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Stan se naším fanouškem“; Copyright © 2015 ActiUnit s.r.o.; ActiUnit.

### 2. Nastavení účtu (obr. 2)
- Breadcrumb `ActiJobs - Účet společnosti - Nastavení účtu`; seznam:
  - **Změna hesla** – „Zde si vytvoříte nové heslo“ (chevron).
  - **Změna emailu** – šedě, „Email může měnit pouze administrátor“.
  - **Správa emailů** – „Systémové, marketingové a funkční emaily“.
  - **Správa zařízení** – oranžový titulek, „Vaše přihlášená zařízení“.
  - **Zrušení účtu** – „Zde zrušíte svůj účet“.
- Bez tlačítka Odhlásit se; stejná patička.

### 3. Uživatelské účty (obr. 3)
- Breadcrumb `ActiJobs - Účet společnosti - Uživatelské účty`.
- Šedý info pruh: ikona ⓘ **„Správa uživatelských účtů“** + „Přidávat nebo upravovat uživatelské účty může pouze administrátor“.
- Seznam 4 uživatelů (bez tlačítka Přidat uživatele, bez chevronů): Vincent Šéfík (`vincent.sefik@dobrafirma.cz, +420 602 356 700`) s fialovým badge „Administrátor“; Norbert Makaví (`frantisk.makavi@dobrafirma.cz, +420 602 356 702`); František Manažírek (`frantisk.manazirek@dobrafirma.cz, +420 602 356 701`); Helmut Arbeit (`helmut.arbeit@dobrafirma.cz, +420 602 356 703`).
- Žlutá poznámka: „Řazení uživatelů. 1) Admin 2) Odkaz vypršel 3) Čeká se na potvrzení 4) Uživatel“.

### 4. Inzertní profily (obr. 4 – dvě varianty nad sebou)
- Horní varianta: breadcrumb `ActiJobs - Účet společnosti - Inzertní profily`; info pruh „Správa profilu / Upravovat profil může pouze administrátor“; karta „Restaurace Amrest“ (Amrest a.s., 1000 - 1500, Přímý zaměstnavatel, Gastronomie, Cestovní ruch a ubytování, Elektrotechnika …), logo AmRest vpravo, badge „Aktivní“ (zelené kolečko). Bez tlačítek editace.
- Spodní varianta (se žlutou poznámkou „Upgrade“): info pruh „Správa profilů / Přidávat nebo upravovat profily může pouze administrátor“; dvě karty: **Restaurace Amrest** (Amrest a.s., 1000 - 1500, Přímý zaměstnavatel, stejné obory, logo AmRest, Aktivní) a **Burger King** (Amrest a.s., 1000 - 1500, Přímý zaměstnavatel, stejné obory, logo Burger King, Aktivní).

### 5. Fakturační údaje (obr. 5)
- Breadcrumb `ActiJobs - Účet společnosti - Fakturační údaje`; info pruh „Správa fakturačních údajů / Upravovat fakturační údaje může pouze administrátor“.
- Karta „Google Czech Republic s.r.o.“: Stát působnosti Česká Republika, Datum registrace 11.02.2022, Stav ověření – oranžový badge „Neověřeno“ (s ikonou ⓘ).
- Pruh „Aktualizováno z rejstříku 04.11.2023 - 15:35“; read-only pole: Název firmy Google Czech Republic s.r.o., Ulice a číslo popisné/orientační Stroupežnického 3191/17, Město Praha 5 - Smíchov, PSČ 150 00, Stát Česká Republika, IČO 27604977, DIČ Neplátce DPH. Bez tlačítek editace.

### 6. Odpovědi – nelze zobrazovat cizí (obr. 6)
- Screenshot modalu **„Filtry“** (X vpravo nahoře) s žlutou poznámkou „Nemá právo zobrazovat cizí odpovědi“ a šipkou mířící na záložku **„Kontaktní osoba“** (šedá/neaktivní).
- Záložka „Nabídka“ je aktivní (teal rámeček), vyhledávací pole „Název nabídky“ (ikona lupy).
- Seznam 8 řádků „Provozní v hotelové restauraci / Ferencova 156/48, Jihlava“ (mockupové opakování).

### 7. Odpovědi – nelze spravovat cizí (obr. 7)
- Fullscreen modal **„Odpověď“** (X vpravo nahoře); karta uchazečky **Lenka Malá**:
  - Nabídka „Asistentka ředitele“, Místo pracoviště „Kocourkova 456/16, Jihlava“, Datum odpovědi „Před 21 minutami“, Telefon „+420 789 456 123“ (ikona kopírovat), Email „lenka.mala@seznam.cz“ (ikona kopírovat), Stav = badge „Neposouzený“.
  - **Přílohy**: „Přílohy budou dostupné do 12.06.2025“; položka „Životopis“ (ikona dokumentu) a odkaz na URL (Google search odkaz).
  - **Zpráva**: dlouhý průvodní dopis (text o průvodním dopise).
  - Dole tlačítka: „‹ Předchozí“, prostřední teal **„Zpracovat“** (ztlumené/disabled, s ikonou spinneru) a „Další ›“.
- Žlutá poznámka „Nemá právo spravovat cizí odpovědi“ míří na tlačítko Zpracovat.

### 8. Home – nelze dobíjet ActiBony (obr. 8)
- Hlavička ActiJobs Business; horní proužek „Členství CLASSIC je platné ještě 325 dní“; nadpis **„Přehled firmy Microsoft Czech Republic a.s.“** (jiný nadpis než „Přehled uživatele …“!); tlačítka Nabídky / Odpovědi.
- Rychlé dlaždice jen 2: **Nová nabídka** („Vytvořte si novou nabídku práce“) a **Neposouzené odpovědi** („Odpovědi které čekají na zpracování“, „4 Odpovědi“). **Chybí dlaždice „Dobít ActiBony“**.
- Karty: **Přehled nabídek** (Aktivní nabídky 8, Neaktivní nabídky 0, Koncepty nabídek 4, Zablokované nabídky 1) a **Přehled uchazečů** (Neposouzení 4, Předvybraní 30, Užší výběr 12, Vybraní 12). **Chybí Souhrn ActiBonů a Souhrn placených inzercí**.
- Patička: Pro uchazeče, Obchodní podmínky, Ceník, Kontakt; Stan se naším fanouškem; Copyright; ActiUnit.

### 9. Peněženka (obr. 9)
- Breadcrumb `ActiJobs - Účet - Peněženka`; info pruh „Dobít ActiBonů / Dobíjet ActiBony může pouze administrátor“.
- Karty **Souhrn ActiBonů** (Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB) a **Souhrn placených inzercí** (SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, Celkem 10 123 523 AB).
- **Transakce**: 5 řádků s názvem, datem „01.03.2024 - 06:30“, jménem „František Konopásek“ a částkou: Nákup ActiBonů `+ 3 000 AB` (zelená), Inzerce SILVER `− 3 000 AB` (červená), ActiBony ke členství `+ 3 000 AB`, Inzerce SILVER `− 3 000 AB`, Inzerce SILVER `− 3 000 AB`; dole „Zobrazit vše“.
- **Chybí tlačítko „Koupit ActiBony“** (oproti admin pohledu).

### 10. Nabídky – nelze spravovat cizí inzerci (obr. 10 – 4 modaly Možnosti)
- Čtyři varianty modalu **„Možnosti“** (X vpravo nahoře) označené žlutými štítky **Aktivní**, **Neaktivní**, **Koncept**, **Blokovaná**. Dostupné (tmavé) je vždy jen **„Kopírovat“**; ostatní šedě s důvodem:
  - **Aktivní**: Upravit („Nemůžete upravovat nabídky jiných uživatelů“), Zvýhodnit („Nemůžete zvýhodňovat nabídky jiných uživatelů“), Odpovědi („Nemůžete vidět odpovědi jiných uživatelů“), **Kopírovat** (aktivní), Ukončit („Nemůžete ukončovat nabídky jiných uživatelů“).
  - **Neaktivní**: Upravit (disabled), Inzerovat (přepínač, disabled, „Nemůžete inzerovat nabídky jiných uživatelů“), Odpovědi (disabled), **Kopírovat** (aktivní), Smazat („Nemůžete mazat nabídky jiných uživatelů“).
  - **Koncept**: Upravit, Inzerovat, **Kopírovat** (aktivní), Smazat.
  - **Blokovaná**: Odblokovat nabídku („Nemůžete odblokovat nabídky jiných uživatelů“), Upravit, Zvýhodnit, Odpovědi, **Kopírovat** (aktivní), Ukončit.

### 11. Inzerce/Zvýhodnění – nelze utrácet ActiBony (obr. 11)
- Breadcrumb `ActiJobs - Nabídky - Zvýhodnění`; karta **„Zvýhodnění inzerce“**: Aktuální inzerce „BRONZE do 09.12.2025 (12dní)“, Název nabídky „Obchodní zástupce“, Typ práce „Na pravidelném pracovišti“ + magenta štítky „Částečně vyžaduje cestování“ (ikona auta) a „Částečně z domova/online“ (ikona zeměkoule), Místo výkonu práce „Kocourkova 456/16, Jihlava“.
- Sekce **„Výběr nové inzerce“**: informace „Při zvýhodnění inzerce Vám vykompenzujeme 10 AB za každý zbývající den stávající inzerce (celkem 120 AB)“.
- Radio volby (všechny šedě/disabled): **SILVER** – Inzerát je vystaven 30 dní; Automatický TOP 4x; 500 AB. **GOLD** – Inzerát je vystaven 30 dní; Automatický TOP 4x; Grafické zvýraznění 14 dní; 1 500 AB. **PLATINUM** – Inzerát je vystaven 30 dní; Automatický TOP 4x; Grafické zvýraznění 30 dní jako TIP; Horká nabídka 14 dní; 3 000 AB.
- Dole ztlumené tlačítko **„Pokračovat“** (disabled).
- Patička: Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Stan se naším fanouškem; Copyright; ActiUnit.

### 12. Přihlášení – deaktivovaný uživatel administrátorem (obr. 12)
- Pozadí: stránka **„Přihlášení uchazeče“** (titul browseru); hlavička logo ActiJobs, tlačítko „Přihlášení“ (aktivní teal), „Pro firmy“, hamburger; formulář vpravo (e-mail, heslo, „Zapomenuté heslo“, „Přihlásit“, „Nemáte ještě účet? Registrace“, „Hledáte zaměstnance? Přejděte na stránku pro firmy“); vlevo „Po přihlášení můžete:“ checklist (Ukládat oblíbené nabídky práce; Vytvořit si ActiAgenty kteří za Vás hledají nabídky práce; Ukládat ActiAgenty přímo z vašeho hledání; Nechat se od ActiAgenta upozornit na nové pracovní nabídky; Máte předvyplněné údaje pro každou odpověď na pracovní nabídku; Ukládat dokumenty jako je Váš životopis; Přikládat uložené dokumenty k odpovědi na pracovní nabídku); dole social ikony.
- Modal **„Přihlášení“** (X, červený křížek): **„Momentálně není možné se přihlásit, protože byl Váš účet deaktivován administrátorem“**, tučně „Pro více informací kontaktujte Administrátora“, „Pokud si přejete zrušit Váš účet klikněte **zde**“ (odkaz), tlačítko **„Ok“**.

### 13. Přihlášení – blokovaný účet ActiJobs (obr. 13)
- Stejná přihlašovací obrazovka; modal „Přihlášení“ (X, červený křížek): **„Momentálně není možné se přihlásit, protože jsme Vám účet zablokovali.“**, jediné tlačítko **„Ok“** (bez dalších textů). V pozadí je zaškrtnutý checkbox „Zůstat přihlášen/a“.

### 14. Přihlášení – účet nemá platné členství (obr. 14)
- Stejná přihlašovací obrazovka; modal „Přihlášení“ (X, červený křížek): **„Momentálně není možné se přihlásit, protože nemáte aktivní členství“**, tučně „Pro aktivaci členství kontaktujte Administrátora“, „Pokud si přejete zrušit Váš účet klikněte **zde**“, tlačítko **„Ok“**.

## Uživatelský průběh (kroky)
1. Uživatel (bez admin práv) otevře Účet společnosti → Nákup služeb, Objednávky a faktury, Peněženka jsou šedé s vysvětlením („Do této sekce má přístup pouze administrátor“ / „Pro přístup do této sekce nemáte dostatečná práva/oprávnění“).
2. Otevře Nastavení účtu → Změna emailu je šedá („Email může měnit pouze administrátor“); ostatní položky jsou dostupné.
3. Otevře Uživatelské účty → vidí info pruh „Přidávat nebo upravovat uživatelské účty může pouze administrátor“ a read-only seznam uživatelů seřazený Admin → odkaz vypršel → čeká na potvrzení → uživatel.
4. Otevře Inzertní profily → info pruh „Upravovat profil může pouze administrátor“ / „Přidávat nebo upravovat profily může pouze administrátor“, vidí karty profilů read-only.
5. Otevře Fakturační údaje → info pruh „Upravovat fakturační údaje může pouze administrátor“, vidí read-only fakturační kartu + stav ověření „Neověřeno“.
6. Odpovědi: otevře Filtry → záložka „Kontaktní osoba“ je nedostupná („Nemá právo zobrazovat cizí odpovědi“); otevře detail cizí odpovědi → tlačítko „Zpracovat“ je ztlumené („Nemá právo spravovat cizí odpovědi“), lze jen listovat Předchozí/Další.
7. Home bez práva dobíjet AB: dlaždice „Dobít ActiBony“ chybí a chybí karty Souhrn ActiBonů / Souhrn placených inzercí.
8. Peněženka: vidí souhrny a transakce, ale bez tlačítka „Koupit ActiBony“ (info „Dobíjet ActiBony může pouze administrátor“).
9. Nabídky: otevře Možnosti u cizí nabídky → všechny akce kromě „Kopírovat“ jsou disabled s vysvětlující hláškou (liší se podle stavu Aktivní/Neaktivní/Koncept/Blokovaná).
10. Zvýhodnění inzerce: vidí aktuální inzerci a přehled variant SILVER/GOLD/PLATINUM, vše disabled, „Pokračovat“ ztlumené (nemůže utrácet AB).
11. Přihlášení deaktivovaného účtu → modal s hláškou o deaktivaci administrátorem + odkaz „zde“ pro zrušení účtu + Ok.
12. Přihlášení blokovaného účtu → modal „…protože jsme Vám účet zablokovali.“ + Ok.
13. Přihlášení účtu bez platného členství → modal „…protože nemáte aktivní členství“ + kontaktovat administrátora + odkaz „zde“ + Ok.

## Formuláře, pole a tabulky
- **Účet společnosti** – seznam položek (ikona, titulek, popis, chevron), stav disabled/aktivní.
- **Nastavení účtu** – seznam položek, Změna emailu disabled.
- **Uživatelské účty** – seznam: jméno, e-mail, telefon, badge role (Administrátor); řazení Admin → odkaz vypršel → čeká na potvrzení → uživatel.
- **Inzertní profily** – karta: název profilu, firma, počet zaměstnanců (1000 - 1500), typ profilu (Přímý zaměstnavatel), obory, logo, stav (Aktivní).
- **Fakturační údaje** – Název firmy, Ulice a číslo popisné/orientační, Město, PSČ, Stát, IČO, DIČ, Stát působnosti, Datum registrace, Stav ověření (Neověřeno), Aktualizováno z rejstříku.
- **Filtry odpovědí** – záložky Nabídka / Kontaktní osoba (disabled), pole Název nabídky, seznam nabídek (název + adresa).
- **Odpověď** – Nabídka, Místo pracoviště, Datum odpovědi, Telefon, Email, Stav, Přílohy (Životopis, odkaz, dostupnost do data), Zpráva, tlačítka Předchozí / Zpracovat / Další.
- **Home** – dlaždice a karty Přehled nabídek / Přehled uchazečů.
- **Peněženka** – Souhrn ActiBonů, Souhrn placených inzercí, Transakce (typ, datum, uživatel, ± AB), Zobrazit vše.
- **Možnosti nabídky** – řádky s ikonami: Upravit, Zvýhodnit/Inzerovat (přepínač), Odpovědi, Kopírovat, Ukončit, Smazat, Odblokovat nabídku – enabled/disabled + důvod.
- **Zvýhodnění inzerce** – Aktuální inzerce, Název nabídky, Typ práce, Místo výkonu práce, radio výběr SILVER/GOLD/PLATINUM, Pokračovat.
- **Přihlášení** – Váš e-mail *, Heslo, Zapomenuté heslo, Zůstat přihlášen/a, Přihlásit, Registrace; modal s Ok.

## Pravidla a validace
- „Sekce dostupné pouze administrátorovi zobrazují hlášku o nedostatečných právech.“ (v screenshotu formou šedého řádku s popisem, ne samostatná chybová stránka)
- Uživatele, profily a fakturační údaje může upravovat pouze administrátor.
- Dobíjet ActiBony může pouze administrátor (skrytá dlaždice Dobít ActiBony, skryté souhrny peněženky na Home, chybí tlačítko Koupit ActiBony v Peněžence).
- Uživatel nemůže spravovat, zobrazovat odpovědi, ukončovat, mazat ani zvýhodňovat cizí inzerci; jediná povolená akce je **Kopírovat**.
- Nemůže utrácet ActiBony (Zvýhodnění inzerce je read-only).
- Deaktivovaný účet administrátorem znemožňuje přihlášení s informací o deaktivaci.
- Blokovaný účet ActiJobsem znemožňuje přihlášení s informací o blokaci.
- Účet bez platného členství znemožňuje přihlášení s výzvou ke kontaktování administrátora.
- Pořadí uživatelů: Admin, odkaz vypršel, čeká na potvrzení, uživatel.
- Stavy dle textu: error (nedostatečná práva, deaktivovaný účet, blokovaný účet, neplatné členství), empty (žádné položky v seznamu), disabled (akce nepovolené uživateli).

## Navigace a vazby
- Účet společnosti → Nákup služeb / Objednávky a faktury / Peněženka / Uživatelské účty / Inzertní profily / Inzerenti / Fakturační údaje / Nastavení účtu / Odhlásit se.
- Nastavení účtu → Změna hesla / Změna emailu / Správa emailů / Správa zařízení / Zrušení účtu.
- Home → Nová nabídka, Neposouzené odpovědi, Přehled nabídek, Přehled uchazečů.
- Nabídky → Možnosti nabídky (Kopírovat); Zvýhodnění inzerce.
- Odpovědi → Filtry → detail Odpověď (Předchozí / Další).
- Přihlášení → modaly chyb; odkaz „zde“ = zrušení účtu; „Přejděte na stránku pro firmy“ → business portál.
- Související stránky: „Stránky nemá členství“, „Stránky pozastavené členství II“, „Práva uživatele“ (kniha Můj účet).

## Data a entity
- Uživatel účtu: jméno, e-mail, telefon, role (Administrátor / běžný uživatel), stav (aktivní, odkaz vypršel, čeká na potvrzení, deaktivovaný, blokovaný, bez členství), práva.
- Firma/účet: název (Google Czech Republic s.r.o., Microsoft Czech Republic a.s., Amrest a.s.), IČO, DIČ, adresa, stát působnosti, datum registrace, stav ověření (Neověřeno), aktualizace z rejstříku.
- Inzertní profily: Restaurace Amrest, Burger King, obory, počet zaměstnanců, typ, logo, aktivní stav.
- Nabídka: název (Obchodní zástupce, Provozní v hotelové restauraci, Asistentka ředitele), místo výkonu, typ práce, štítky (cestování, domova/online), stav (aktivní/neaktivní/koncept/blokovaná), aktuální inzerce BRONZE do data.
- Odpověď uchazeče: jméno (Lenka Malá), kontakt, datum, stav (Neposouzený), přílohy (Životopis, odkaz, dostupnost), zpráva.
- Peněženka: souhrny ActiBonů a placených inzercí (SILVER/GOLD/PLATINUM), transakce (typ, datum, uživatel, ±AB).
- Zvýhodnění: varianty SILVER/GOLD/PLATINUM s cenou v AB a kompenzace 10 AB/den.

## Obrázky (co na nich skutečně je)
1. **Stránka 1 – Účet inzerenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/TH2page-001.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/TH2page-001.jpg – seznam 8 sekcí účtu, 3 šedé (Nákup služeb, Objednávky a faktury, Peněženka), žluté poznámky k právům; potvrzuje text.
2. **Stránka 2 – Nastavení účtu** – `…/akApage-002.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/akApage-002.jpg – 5 položek, Změna emailu šedě („Email může měnit pouze administrátor“); potvrzuje text.
3. **Stránka 3 – Uživatelé** – `…/DI0page-003.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/DI0page-003.jpg – info pruh „Přidávat nebo upravovat uživatelské účty může pouze administrátor“, 4 uživatelé, Vincent Šéfík Administrátor; žlutá poznámka k řazení; potvrzuje text.
4. **Stránka 4 – Inzertní profil** – `…/0Gfpage-004.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/0Gfpage-004.jpg – dvě varianty (Správa profilu vs. Správa profilů) s kartami Restaurace Amrest a Burger King, read-only; potvrzuje text.
5. **Stránka 5 – Fakturační údaje** – `…/YZWpage-005.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/YZWpage-005.jpg – read-only karta Google Czech Republic s.r.o., Stav ověření Neověřeno; potvrzuje text.
6. **Stránka 6 – Odpovědi - Nemá pravo zobrazovat cizí** – `…/iCWpage-006.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/iCWpage-006.jpg – modal Filtry, neaktivní záložka Kontaktní osoba, seznam 8× Provozní v hotelové restauraci; potvrzuje text, ale obrázek je jen malý výřez modalu bez okolní stránky.
7. **Stránka 7 – Odpovědi - Nemá právo spravovat cizí** – `…/aimpage-007.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/aimpage-007.jpg – fullscreen Odpověď Lenky Malé, disabled tlačítko Zpracovat, poznámka „Nemá právo spravovat cizí odpovědi“; potvrzuje text.
8. **Stránka 8 – Home - Nemá právo dobíjet AB** – `…/F23page-008.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/F23page-008.jpg – Home bez dlaždice Dobít ActiBony a bez peněžních karet, jen 2 dlaždice + Přehled nabídek/Přehled uchazečů; potvrzuje text (nadpis „Přehled firmy“).
9. **Stránka 9 – Peněženka** – `…/PZIpage-009.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/PZIpage-009.jpg – souhrny + 5 transakcí, info pruh „Dobíjet ActiBony může pouze administrátor“, bez tlačítka Koupit ActiBony; potvrzuje text.
10. **Stránka 10 – Nabídky - Nemá právo spravovat cizí inzerce** – `…/HR6page-010.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/HR6page-010.jpg – 4 modaly Možnosti (Aktivní/Neaktivní/Koncept/Blokovaná), jen Kopírovat aktivní, ostatní disabled s hláškou; potvrzuje text (text snapshot obsahuje překlepy „uprovovat“, „Nemužete“, „zvýhodńovat“ apod.).
11. **Stránka 11 – Inzerce/Zvýhodnění - Nemá právo utrácet AB** – `…/mInpage-011.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mInpage-011.jpg – Zvýhodnění inzerce read-only, varianty SILVER/GOLD/PLATINUM, ztlumené Pokračovat; potvrzuje text; **rozpor v TOP**: GOLD i PLATINUM zde mají „Automatický TOP 4x“ (Ceník uvádí GOLD 6x, PLATINUM 8x).
12. **Stránka 12 – Deaktivovaný uživatel Administrátorem** – `…/X6vpage-012.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/X6vpage-012.jpg – modal Přihlášení s hláškou o deaktivaci administrátorem, odkaz „zde“, Ok; potvrzuje text; pozn.: jde o přihlašovací stránku „Přihlášení uchazeče“.
13. **Stránka 13 – Blokovaný účet ActiJobsem** – `…/uoLpage-013.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/uoLpage-013.jpg – modal Přihlášení s hláškou o blokaci, Ok; potvrzuje text.
14. **Stránka 14 – Účet nemá platné členství** – `…/mP4page-014.jpg` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mP4page-014.jpg – modal Přihlášení s hláškou o neaktivním členství, výzva kontaktovat administrátora, odkaz „zde“, Ok; potvrzuje text.

## Rozpory a otevřené otázky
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

## Poznámka pro kroková vizualizace
- `Účet společnosti (běžný uživatel)` → [klik Nákup služeb / Objednávky a faktury / Peněženka] → `Disabled řádek s hláškou (pouze administrátor / nemáte dostatečná práva)`.
- `Účet společnosti` → `Nastavení účtu` → [Změna emailu disabled: Email může měnit pouze administrátor].
- `Účet společnosti` → `Uživatelské účty` → `Read-only seznam uživatelů (Admin → odkaz vypršel → čeká na potvrzení → uživatel)`.
- `Účet společnosti` → `Inzertní profily` → `Read-only karty profilů (Aktivní)`.
- `Účet společnosti` → `Fakturační údaje` → `Read-only fakturační karta (Stav ověření Neověřeno)`.
- `Odpovědi` → [Filtry] → `Modal Filtry (Kontaktní osoba disabled)`; `Odpověď` → `Detail odpovědi (Zpracovat disabled; Předchozí/Další)`.
- `Home (bez práva dobíjet AB)` → dlaždice jen Nová nabídka + Neposouzené odpovědi, karty jen Přehled nabídek + Přehled uchazečů.
- `Peněženka (bez práva dobíjet)` → souhrny + transakce, bez tlačítka Koupit ActiBony.
- `Nabídky` → [Možnosti] → `Modal Možnosti (Aktivní/Neaktivní/Koncept/Blokovaná)` → enabled jen Kopírovat.
- `Nabídky → Zvýhodnění` → `Zvýhodnění inzerce read-only (SILVER/GOLD/PLATINUM disabled, Pokračovat disabled)`.
- `Přihlášení (uchazeč)` → [špatné heslo? / přihlásit] → větve: `Deaktivován administrátorem` | `Blokován ActiJobs` | `Bez platného členství` → všechny modal s Ok (a případně odkaz „zde“ na zrušení účtu).

## Tooling potřeba v Atrium
- Model oprávnění (role Admin vs. běžný uživatel) a data-driven disabled stavy/seznamy s vysvětlujícími texty (info pruhy, šedé řádky, disabled modaly).
- Knihovna modálů „Možnosti“ s konfigurací povolených akcí podle stavu nabídky a oprávnění.
- Simulace přihlašovacích chybových stavů (deaktivovaný / blokovaný / bez členství) jako větve přihlašovací obrazovky.
- Zobrazení read-only fakturačních a profilových karet a peněženky s podmíněným skrytím akcí podle práv.
- Validátor textů hlášek (překlepy) a možnost poznámek tvůrců (žluté sticky notes) jako overlay.
