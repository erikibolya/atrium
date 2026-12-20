# Uživatel nemá práva

- **ID:** `business/specialni-stavy/uzivatel-nema-prava`
- **Shelf:** business
- **Kniha:** Speciální stavy (`specialni-stavy`)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/uzivatel-nema-prava
- **Počet znaků textu:** 13076
- **Obrázků:** 14

## Struktura nadpisů

- H1: Uživatel nemá práva
- H2: AI shrnutí
- H3: Komponenty
- H3: UI prvky
- H3: Business pravidla
- H3: Stavy
- H3: Otevřené otázky
- H2: Obrazovky
- H3: Stránka 1
- H3: Stránka 2
- H3: Stránka 3
- H3: Stránka 4
- H3: Stránka 5
- H3: Stránka 6
- H3: Stránka 7
- H3: Stránka 8
- H3: Stránka 9
- H3: Stránka 10
- H3: Stránka 11
- H3: Stránka 12
- H3: Stránka 13
- H3: Stránka 14
- H2: Texty z Balsamiq
- H3: Účet inzerenta
- H3: Nastavení účtu
- H3: Uživatelé
- H3: Inzertní profil
- H3: Fakturační údaje
- H3: Odpovědi - Nemá pravo zobrazovat cizí
- H3: Odpovědi - Nemá právo spravovat cizí
- H3: Home - Nemá právo dobíjet AB
- H3: Peněženka
- H3: Nabídky - Nemá právo spravovat cizí inzerce
- H3: Inzerce/Zvýhodnění - Nemá právo utrácet AB
- H3: Deaktivovaný uživatel Administrátorem
- H3: Blokovaný účet ActiJobsem
- H3: Účet nemá platné členství

## Strukturované seznamy

### Seznam 1
- AuLayout (85%) — Stránky mají společnou hlavičku, patičku a obsahovou zónu.
- Menu (80%) — Levé/boční navigační menu účtu inzerenta a horní menu.
- List (80%) — Seznamy položek (nastavení, uživatelé, profily, transakce).
- Alert (85%) — Chybové a informační hlášky o nedostatečných právech a stavech účtu.
- Tag (70%) — Štítky jako Administrátor, Aktivní, SILVER/GOLD/PLATINUM.
- Button (80%) — Tlačítka Odhlásit se, Pokračovat, Ok, Zpracovat, Další, Předchozí.
- Modal (60%) — Modální hlášky při přihlášení deaktivovaného/blokovaného účtu.
- DescriptionList (60%) — Detailní údaje odpovědi, fakturační údaje, souhrny peněženky.

### Seznam 2
- Hlavička s logem ActiJobs a přepínačem jazyka
- Boční menu účtu společnosti
- Seznam položek nastavení účtu
- Seznam uživatelů s rolemi
- Karty inzertních profilů
- Fakturační údaje
- Detail odpovědi uchazeče
- Přehled nabídek a uchazečů
- Souhrn ActiBonů a transakcí
- Výběr zvýhodnění inzerce
- Přihlašovací formulář s chybovou hláškou
- Tlačítka akcí a navigace

### Seznam 3
- Sekce dostupné pouze administrátorovi zobrazují hlášku o nedostatečných právech.
- Uživatele, profily a fakturační údaje může upravovat pouze administrátor.
- Dobíjet ActiBony může pouze administrátor.
- Uživatel nemůže spravovat, zobrazovat odpovědi, ukončovat, mazat ani zvýhodňovat cizí inzerci.
- Deaktivovaný účet administrátorem znemožňuje přihlášení s informací o deaktivaci.
- Blokovaný účet ActiJobsem znemožňuje přihlášení s informací o blokaci.
- Účet bez platného členství znemožňuje přihlášení s výzvou ke kontaktování administrátora.
- Pořadí uživatelů: Admin, odkaz vypršel, čeká na potvrzení, uživatel.

### Seznam 4
- error – nedostatečná práva
- error – deaktivovaný účet
- error – blokovaný účet
- error – neplatné členství
- empty – žádné položky v seznamu
- disabled – akce nepovolené uživateli

### Seznam 5
- Nejsou uvedeny konkrétní texty validačních hlášek pro všechny akce.
- Není jasné, zda se chybové stavy zobrazují jako modal nebo inline alert.
- Chybí specifikace responzivního chování jednotlivých obrazovek.
- Není definováno, jak se liší zobrazení pro různé role (admin vs. běžný uživatel) v detailech.

## Plný text stránky (snapshot)

```text
Uživatel nemá práva

    

            Projekt: ActiJobs
Kniha: Speciální stránky a stavy
Modul: Speciální stránky nebo stavy
Typ: screen-spec
Stav: current
Rodina: specialni-stranky-a-stavy/uzivatel-nema-prava
Zdroj: pdf
AI shrnutí
Dokument popisuje sadu obrazovek a stavů portálu ActiJobs pro uživatele bez potřebných oprávnění (chybějící práva, deaktivace, blokace, neplatné členství). Obsahuje mockupy sekcí účtu inzerenta, nastavení, uživatelů, inzertních profilů, fakturace, odpovědí, peněženky a zvýhodnění inzerce. Cílem je definovat, jak se UI chová a jaké hlášky zobrazuje, když uživatel nemá právo akci provést.
Účel: Specifikace obrazovek a stavů omezených oprávnění a zablokovaných účtů v portálu ActiJobs.
Komponenty

AuLayout (85%) — Stránky mají společnou hlavičku, patičku a obsahovou zónu.
Menu (80%) — Levé/boční navigační menu účtu inzerenta a horní menu.
List (80%) — Seznamy položek (nastavení, uživatelé, profily, transakce).
Alert (85%) — Chybové a informační hlášky o nedostatečných právech a stavech účtu.
Tag (70%) — Štítky jako Administrátor, Aktivní, SILVER/GOLD/PLATINUM.
Button (80%) — Tlačítka Odhlásit se, Pokračovat, Ok, Zpracovat, Další, Předchozí.
Modal (60%) — Modální hlášky při přihlášení deaktivovaného/blokovaného účtu.
DescriptionList (60%) — Detailní údaje odpovědi, fakturační údaje, souhrny peněženky.

UI prvky

Hlavička s logem ActiJobs a přepínačem jazyka
Boční menu účtu společnosti
Seznam položek nastavení účtu
Seznam uživatelů s rolemi
Karty inzertních profilů
Fakturační údaje
Detail odpovědi uchazeče
Přehled nabídek a uchazečů
Souhrn ActiBonů a transakcí
Výběr zvýhodnění inzerce
Přihlašovací formulář s chybovou hláškou
Tlačítka akcí a navigace

Business pravidla

Sekce dostupné pouze administrátorovi zobrazují hlášku o nedostatečných právech.
Uživatele, profily a fakturační údaje může upravovat pouze administrátor.
Dobíjet ActiBony může pouze administrátor.
Uživatel nemůže spravovat, zobrazovat odpovědi, ukončovat, mazat ani zvýhodňovat cizí inzerci.
Deaktivovaný účet administrátorem znemožňuje přihlášení s informací o deaktivaci.
Blokovaný účet ActiJobsem znemožňuje přihlášení s informací o blokaci.
Účet bez platného členství znemožňuje přihlášení s výzvou ke kontaktování administrátora.
Pořadí uživatelů: Admin, odkaz vypršel, čeká na potvrzení, uživatel.

Stavy

error – nedostatečná práva
error – deaktivovaný účet
error – blokovaný účet
error – neplatné členství
empty – žádné položky v seznamu
disabled – akce nepovolené uživateli

Otevřené otázky

Nejsou uvedeny konkrétní texty validačních hlášek pro všechny akce.
Není jasné, zda se chybové stavy zobrazují jako modal nebo inline alert.
Chybí specifikace responzivního chování jednotlivých obrazovek.
Není definováno, jak se liší zobrazení pro různé role (admin vs. běžný uživatel) v detailech.

Obrazovky
Stránka 1

Stránka 2

Stránka 3

Stránka 4

Stránka 5

Stránka 6

Stránka 7

Stránka 8

Stránka 9

Stránka 10

Stránka 11

Stránka 12

Stránka 13

Stránka 14

Texty z Balsamiq
Účet inzerenta
A Web Page
http://www.actijobs.cz
Acti
Jobs
Copyright © 2015 ActiUnit s.r.o.
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Stan se naším fanouškem
-
ActiJobs
Účet společnosti
Nákup služeb
Objednávky a faktury
Peněženka
Uživatelské účty
Uživatelé a práva uživatelů
Fakturační údaje
Sídlo, fakturační adresa, IČO atp.
Nastavení Účtu
Změna hesla, změna emailu, správa emailů a zrušení účtu
Inzertní profily
Logo, komerční název, obory činností, počet zaměstnanců atp
Odhlásit se
frantisek.navak
Inzerenti
Vaše subjekty něco něco
Do této sekce má přístup pouze administrátor
Pro přístup do této sekce nemáte dostatečná práva/oprávnění
Účet inzerenta
Nastavení účtu
A Web Page
http://www.actijobs.cz
Acti
Jobs
Copyright © 2015 ActiUnit s.r.o.
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Stan se naším fanouškem
-
ActiJobs
Nastavení účtu
Změna hesla
Email může měnit pouze administrátor
Změna emailu
Sprava emailů
Systémové, marketingové a funkční emaily
Zrušení účtu
Zde zrušíte svůj účet
Účet společnosti
frantisek.navak
Zde si vytvoříte nové heslo
Sprava zařízení
Vaše přihlášená zařízení
Uživatelé
A Web Page
http://www.actijobs.cz
Copyright © 2015 ActiUnit s.r.o.
Acti
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Přihlášení
Registrace
Jobs
Stan se naším fanouškem
Pro firmy
Uživatelské účty
-
ActiJobs
Účet společnosti
františk.makavi@dobrafirma.cz, +420 602 356 702
Norbert Makaví
františk.manazirek@dobrafirma.cz, +420 602 356 701
František Manažírek
vincent.sefik@dobrafirma.cz, +420 602 356 700
Vincent Šéfík
Administrátor
helmut.arbeit@dobrafirma.cz, +420 602 356 703
Helmut Arbeit
Řazení uživatelů.
1) Admin
2) Odkaz vypršel
3) Čeká se na potvrzení
4) Uživatel
Správa uživatelských účtů
Přidávat nebo upravovat uživatelské účty může pouze administrátor
Uživatelé
frantisek.navak
Inzertní profil
A Web Page
http://www.actijobs.cz
Acti
Jobs
Stan se naším fanouškem
Copyright © 2015 ActiUnit s.r.o.
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Přihlášení
Registrace
Inzertní profily
ActiJobs
-
Účet společnosti
frantisek.navak
Správa profilu
Upravovat profil může pouze administrátor
Správa profilů
Přidávat nebo upravovat profily může pouze administrátor
Restaurace Amrest
Amrest a.s.
Gastronomie, Cestovní ruch a ubytování, Elektrotechnika ...
1000 - 1500
Přímý zaměstnavatel
Aktivní
Burger King
Upgrade
Inzertní profil
Fakturační údaje
A Web Page
http://www.actijobs.cz
Acti
Jobs
Copyright © 2015 ActiUnit s.r.o.
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Stan se naším fanouškem
-
ActiJobs
Účet společnosti
Google Czech Republic s.r.o.
Název firmy
Ulice a číslo popisné/orientační
Stroupežnického 3191/17
Město
Praha 5 - Smíchov
PSČ
150 00
DIČ
Neplátce DPH
IČO
27604977
Stát
Česká Republika
Stav ověření
Neověřeno
Fakturační údaje
Datum registrace
11.02.2022
Stát působnosti
Správa fakturačních údajů
Upravovat fakturační údaje může pouze administrátor
Aktualizováno z rejstříku 04.11.2023 - 15:35
frantisek.navak
Odpovědi - Nemá pravo zobrazovat cizí
Nemá právo zobrazovat cizí odpovědi
martina.tahava@dobrafirma.cz
Možnosti
Upravit základní údaje
Filtry
Název nabídky
Nabídka
Kontaktní osoba
Provozní v hotelové restauraci
Ferencova 156/48, Jihlava
Odpovědi - Nemá pravo zobrazovat cizí
Odpovědi - Nemá právo spravovat cizí
A Web Page
http://www.actijobs.cz
Odpověd
Lenka Malá
Telefon
+420 789 456 123
Datum odpovědi
Před 21 minutami
Už název průvodní dopis vyjadřuje, že jde o průvodce dalších dokumentů, ve kterém informujeme adresáta o svém záměru. Uvádíme v něm seznam dokumentů, případně uvádíme jejich stručný popis. Je to standartní dokument, který posíláme nejen se životopisem v oblasti trhu práce, ale i při komunikaci s ostatními institucemi a úřady. Posílat můžeme potvrzení, oznámení a jiné dokumenty, které by bez bližšího komentáře adresátovi byly na nic. Průvodní dopis je věcný, obsahuje hlavně fakta.
Email
lenka.mala@seznam.cz
Asistentka ředitele
Kocourkova 456/16, Jihlava
Nabídka
Místo pracoviště
Přílohy
Zpráva
Životopis
https://www.google.com/search?gs_ssp=eJzj4tLP1TcwzM02L0kxYPRiy05MOrywBAA-Kgav&q=kab%C3%A1t&oq=kab%C3%A1t&aqs=cchrome&ie=UTF-8
Zpracovat
Další
Předchozí
Stav
Neposouzený
Přílohy budou dostupné do 12.06.2025
Nemá právo spravovat cizí odpovědi
Home - Nemá právo dobíjet AB
A Web Page
http://www.actijobs.cz
Stan se naším fanouškem
Copyright © 2015 ActiUnit s.r.o.
Acti
Unit
Obchodní podmínky
Kontakt
Nabídky
Odpovědi
Přehled firmy Microsoft Czech Republic a.s.
Členství CLASSIC je platné ještě 325 dní
Pro uchazeče
Ceník
Jobs
Business
frantisek.navak
Home - Nemá právo dobíjet AB
Přehled nabídek
Aktivní nabídky
Neaktivní nabídky
Koncepty nabídek
8
4
0
Přehled uchazečů
Neposouzení
Užší výběr
12
Předvybraní
30
Vybraní
Zablokované nabídky
1
Nová nabídka
Neposouzené odpovědi
4 Odpovědi
Odpovědi které čekají na zpracování
Vytvořte si novou nabídku práce
Peněženka
A Web Page
http://www.actijobs.cz
Copyright © 2015 ActiUnit s.r.o.
Acti
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Registrace
Jobs
Business
Souhrn ActiBonů
Zakoupených
Získaných
Zůstatek
Využitých
11 500 000 AB
13 000 AB
10 123 523 AB
1 500 000 AB
Souhrn placených inzercí
SILVER
GOLD
Celkem
PLATINUM
frantisek.navak
Transakce
01.03.2024 - 06:30
Nákup ActiBonů
Inzerce SILVER
3 000 AB
ActiBony ke členství
Zobrazit vše
Peněženka
-
ActiJobs
Dobití ActiBonů
Dobíjet ActiBony může pouze administrátor
Účet
František Konopásek
Nabídky - Nemá právo spravovat cizí inzerce
Aktivní
Neaktivní
Koncept
Blokovaná
22.05.2022
+420 602 356 704
martina.tahava@dobrafirma.cz
Čeká se na potvrzení emailu
Možnosti
Upravit práva
Upravit základní údaje
Smazat uživatele
Upravit
Ukončit
Odpovědi
Kopírovat
Zvýhodnit
Nemůžete uprovovat nabídky jiných uživatelů
Nemužete vidět odpovědi jiných uživatelů
Nemůžete zvýhodńovat nabídky jiných uživatelů
Nemužete ukončovat nabídky jiných uživatelů
Inzerovat
Nemůžete inzerovat nabídky jiných uživatelů
Smazat
Nemužete mazat nabídky jiných uživatelů
Odblokovat nabídku
Nemůžete odblokovat nabídky jiných uživatelů
Nabídky - Nemá právo spravovat cizí inzerce
Inzerce/Zvýhodnění - Nemá právo utrácet AB
A Web Page
http://www.actijobs.cz
Acti
Jobs
Stan se naším fanouškem
Copyright © 2015 ActiUnit s.r.o.
Unit
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Provozovatel
Přihlášení
Registrace
frantisek.navak
Název nabídky
Zvýhodnění inzerce
Místo výkonu práce
Obchodní zástupce
-
ActiJobs
Nabídky
Zvýhodnění
Částečně vyžaduje cestování
Částečně z domova/online
Typ práce
Na pravidelném pracovišti
Kocourkova 456/16, Jihlava
Výběr nové inzerce
SILVER
- Inzerát je vystaven 30 dní
GOLD
- Automatický TOP 4x
- Grafické zvýraznění 14 dní
PLATINUM
- Grafické zvýraznění 30 dní joko TIP
- Horká nabídka 14 dní
Pokračovat
500 AB
1 500 AB
3 000 AB
Aktuální inzerce
do 09.12.2025 (12dní)
BRONZE
Při zvýhodnění inzerce Vám vykompenzujeme 10 AB za každý zbývající den stávající inzerce (celkem 120 AB)
Deaktivovaný uživatel Administrátorem
A Web Page
http://www.actijobs.cz
Přihlášení uchazeče
ActiJobs
-
Přihlásit
Váš e-mail
*
Heslo
Nebo
Vytvořit si ActiAgenty kteří za Vás hledají nabídky práce
Ukládat oblíbené nabídky práce
Máte předvyplněné údaje pro každou odpověď na pracovní nabídku
Po přihlášení můžete :
Ukládat dokumenty jako je Váš životopis
Přikládat uložené dokumenty k odpovědi na pracovní nabídku
Ukladat ActiAgenty přímo z vašeho hledání
Nechat se od ActiAgenta upozornit na nové pracovní nabídky
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Přihlášení
Registrace
Copyright © 2015 ActiUnit s.r.o.
Acti
Jobs
Zapomenuté heslo
Zůstat přihlášen/a
Pro firmy
Hledáte zaměstnance ?
Přejděte na stránku pro firmy
Nemáte ještě účet ?
františek.pracant@dobrafirma.cz
11 500 000 AB
13 000 AB
SILVER
GOLD
Momentálně není možné se přihlásit, protože byl Váš účet deaktivován administrátorem
602 356 704
Ok
Pokud si přejete zrušit Váš účet klikněte
zde
Pro více informací kontaktujte Administrátora
Deaktivovaný uživatel Administrátorem
Blokovaný účet ActiJobsem
A Web Page
http://www.actijobs.cz
Přihlášení uchazeče
ActiJobs
-
Přihlásit
Váš e-mail
*
Heslo
Nebo
Vytvořit si ActiAgenty kteří za Vás hledají nabídky práce
Ukládat oblíbené nabídky práce
Máte předvyplněné údaje pro každou odpověď na pracovní nabídku
Po přihlášení můžete :
Ukládat dokumenty jako je Váš životopis
Přikládat uložené dokumenty k odpovědi na pracovní nabídku
Ukladat ActiAgenty přímo z vašeho hledání
Nechat se od ActiAgenta upozornit na nové pracovní nabídky
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Přihlášení
Registrace
Copyright © 2015 ActiUnit s.r.o.
Acti
Jobs
Zapomenuté heslo
Zůstat přihlášen/a
Pro firmy
Hledáte zaměstnance ?
Přejděte na stránku pro firmy
Nemáte ještě účet ?
františek.pracant@dobrafirma.cz
11 500 000 AB
13 000 AB
1 500 000 AB
SILVER
GOLD
PLATINUM
Momentálně není možné se přihlásit, protože jsme Vám účet zablokovali.
602 356 704
Ok
Blokovaný účet ActiJobsem
Účet nemá platné členství
A Web Page
http://www.actijobs.cz
Přihlášení uchazeče
ActiJobs
-
Přihlásit
Váš e-mail
*
Heslo
Nebo
Vytvořit si ActiAgenty kteří za Vás hledají nabídky práce
Ukládat oblíbené nabídky práce
Máte předvyplněné údaje pro každou odpověď na pracovní nabídku
Po přihlášení můžete :
Ukládat dokumenty jako je Váš životopis
Přikládat uložené dokumenty k odpovědi na pracovní nabídku
Ukladat ActiAgenty přímo z vašeho hledání
Nechat se od ActiAgenta upozornit na nové pracovní nabídky
Podmínky užívání
Obchodní podmínky
Vložit nabídku
Kontakt
Přihlášení
Registrace
Copyright © 2015 ActiUnit s.r.o.
Acti
Jobs
Zapomenuté heslo
Zůstat přihlášen/a
Pro firmy
Hledáte zaměstnance ?
Přejděte na stránku pro firmy
Nemáte ještě účet ?
františek.pracant@dobrafirma.cz
11 500 000 AB
13 000 AB
1 500 000 AB
SILVER
GOLD
PLATINUM
Momentálně není možné se přihlásit, protože nemáte aktivní členství
Pro aktivaci členství kontaktujte Administrátora
Pokud si přejete zrušit Váš účet klikněte
zde
602 356 704
Ok
Účet nemá platné členství
```

## Obrázky na stránce

### Obrázek 1: Stránka 1
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/TH2page-001.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/TH2page-001.jpg

### Obrázek 2: Stránka 2
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/akApage-002.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/akApage-002.jpg

### Obrázek 3: Stránka 3
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/DI0page-003.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/DI0page-003.jpg

### Obrázek 4: Stránka 4
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/0Gfpage-004.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/0Gfpage-004.jpg

### Obrázek 5: Stránka 5
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/YZWpage-005.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/YZWpage-005.jpg

### Obrázek 6: Stránka 6
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/iCWpage-006.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/iCWpage-006.jpg

### Obrázek 7: Stránka 7
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/aimpage-007.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/aimpage-007.jpg

### Obrázek 8: Stránka 8
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/F23page-008.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/F23page-008.jpg

### Obrázek 9: Stránka 9
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/PZIpage-009.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/PZIpage-009.jpg

### Obrázek 10: Stránka 10
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/HR6page-010.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/HR6page-010.jpg

### Obrázek 11: Stránka 11
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/mInpage-011.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mInpage-011.jpg

### Obrázek 12: Stránka 12
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/X6vpage-012.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/X6vpage-012.jpg

### Obrázek 13: Stránka 13
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/uoLpage-013.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/uoLpage-013.jpg

### Obrázek 14: Stránka 14
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/mP4page-014.jpg` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mP4page-014.jpg

- **Kontaktní list (všechny obrázky stránky):** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/specialni-stavy/uzivatel-nema-prava-contact.jpg`
