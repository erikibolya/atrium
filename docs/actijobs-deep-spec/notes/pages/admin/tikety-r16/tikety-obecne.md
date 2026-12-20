# Tikety – Obecné

- **ID:** `admin/tikety-r16/tikety-obecne`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-obecne
- **Důvěryhodnost:** vysoká – text je konzistentní se 4 screenshoty (detail tiketu, detail nahlášení, parametry, Zpracovat); drobné rozpory v labelech mezi screenshoty různých stránek jsou níže označeny.

## Shrnutí
Přehledová stránka interního tiketového systému Admin portálu. Tikety jsou interní požadavky vznikající z akcí uchazeče nebo inzerenta; Admin je zpracovává ručně a mezi stavy odesílá informační e-maily dotčené straně. Stránka definuje 4 stavy tiketu, společné části detailu, parametry a způsob zpracování (schválit / zamítnout / předat k řešení) a vypisuje všech 10 typů tiketů.

## Aktéři a oprávnění
- **Interní uživatel Admin portálu (řešitel/admin)** – vidí přehled i detaily tiketů, přebírá tikety, otevírá Zpracovat/Nápověda/Parametry, mění stavy.
- **Tiket v jednu chvíli zpracovává maximálně jeden člověk** – po převzetí se tiket uzamkne uživateli, který ho převzal.
- **Uchazeč / inzerent (firma)** – tiket nezakládá přímo v Admin portálu; vzniká jeho akcí na Public/Business (nahlášení inzerátu, žádost o odblokování, ověření identity, převzetí firmy, změna fakturačních údajů, logo, název profilu) a dostává informační e-maily o změnách stavu.
- **Detail tiketu musí existovat i jako samostatná stránka kvůli možnosti share linků** (sdílení odkazu na konkrétní tiket).

## Obrazovky a stavy
### Stavy tiketu (stavový automat)
- **Nevyřízené** – tiket vytvořený, zatím ho nepřevzal žádný uživatel Admin portálu.
- **Přiřazené** – tiket přiřazený konkrétnímu řešiteli, pracuje se na něm. (Badge v detailu: modrý štítek „Přiřazený“, pole Převzal = jméno.)
- **V řešení** – tiket nelze vyřídit ihned, potřebuje procesní dobu (hodiny až dny). (Badge „V řešení“.)
- **Vyřízené** – tiket kladně nebo záporně vyřízený (v detailech příznaky „Schváleno“ zeleně / „Zamítnuto“ červeně + „Vyřízeno“).

### Detail tiketu (společná kostra)
Dokládá obr. 1 (logo tiket) a obr. 2 (nahlášený inzerát):
- Otevírá se z výpisu tiketů; na screenshotu je detail zobrazen jako bílá karta/modal se zaoblenými rohy nad šedým pozadím, vlevo nahoře název typu tiketu, vpravo nahoře tyrkysové kruhové tlačítko „X“ na zavření.
- Pod hlavičkou je popisný řádek s odrážkou (např. „Inzerent žádá o odblokování loga u jednoho z profilů“, „Nahlášený inzerát z detailu nabídky“).
- Metadata se řádkovými ikonami vlevo: **Číslo události** (formát `#0000006`, tyrkysově), **Stav** (badge), **Převzal** (jméno řešitele), popř. **Vytvořeno**.
- Blok uživatele/firmy: **Uživatel**, **Email**, **Telefon**, **Inzerent** (tyrkysový odkaz), **Název profilu** (u loga; u jiných typů Profil/Nabídka/…). V obr. 2 místo uživatele **Inzerce** (tyrkysový odkaz na nabídku) a **Historie nahlášení** (tyrkysový odkaz „60 nahlášení / 2 tikety“).
- Sekce **Logo** (obr. 1): dva náhledy vedle sebe – „Zablokované“ (červená ikona zákazu) s logem AmRest a „Nové“ (zelená ikona plus) s logem KFC.
- Šedý pruh **Další informace a nástroje** – obsahuje kontextové údaje (např. „Důvod zablokování loga: Logo obsahuje erotický symbol“; u nahlášení seznam **Nahlášení:** – karty s růžovým štítkem důvodu „Nevhodný obsah“, datem vpravo nahoře, e-mailem nahlašovatele a textem zprávy).
- Patička: kulaté bílé tlačítko s ikonou „i“ (Nápověda) a tyrkysové hlavní tlačítko **Zpracovat**.

### Detail u tiketů typu nahlášení (obr. 2)
- Zobrazuje navíc **historii nahlášení** (odkaz „60 nahlášení / 2 tikety“) a **seznam jednotlivých nahlášení** včetně důvodu, data, e-mailu a textu.

### Okno Zpracovat (obr. 4)
- Modal s hlavičkou „Název tiketu“ + podtitul „Zpracovat“ a tyrkysovým X.
- Tři řádky-akce oddělené linkami: **Schválit** / **Zamítnout** / **Předat k řešení**, každý s šedým pomocným textem (na obecném mockupu „Pomocný text“, v konkrétních typech věcný popis akce).
- Dole široké bílé tlačítko **Zpět**.

### Okno Parametry (obr. 3)
- Modal „Název tiketu“ + podtitul „Parametry“.
- Pole **Důvod zablokování nabídky** – víceřádkový textarea s placeholderem „Napiš důvod zablokování nabídky“.
- **Způsob schválení** – box se třemi radio možnostmi: „Název bankovního účtu“ (vybráno), „Doménou“, „Vlastnictvím bankovního účtu přes DPH“.
- Druhé pole **Způsob schválení** – select s placeholderem „- Vyber -“ a šipkou (pro „další způsob schválení“).
- Checkbox **Bez možnosti odblokování (smazat)**.
- Dole tlačítka **Zpět** (bílé) a **Pokračovat** (tyrkysové).
- Pozn.: obr. 3 je obecný/generický návrh parametrů; konkrétní typy tiketů mají vlastní parametry (viz jejich stránky).

### Předání k řešení
- Při předání k řešení se zobrazí souhrn s číslem tiketu a potvrzením. Po potvrzení se tiket přesune do stavu **V řešení** a odešle se informační e-mail. Později se tiket znovu otevře a po vyřešení se nastaví na **Vyřízené**.

### Navazující obrazovky
- **Výpis tiketů** – výpis, stavy, hledání a převzetí tiketu.
- **Inzerent** – detail inzerenta (firmy) navázaného na tiket.
- **Nabídka** – detail inzerované nabídky práce.
- **Historie nahlášení** – přehled nahlášení a navazujících tiketů.

## Uživatelský průběh (kroky)
1. Uživatel Admin portálu otevře **Výpis tiketů** → vybere stavovou záložku (Nevyřízené / Přiřazené / V řešení / Vyřízené) → klikne na tiket → otevře se **Detail tiketu**.
2. V detailu klikne na **Zpracovat** → otevře se okno Zpracovat s volbami Schválit / Zamítnout / Předat k řešení.
3. Volba **Schválit** → zobrazí se formulář parametrů definovaných pro daný typ tiketu (textové pole, výběr z možností, boolean přepínač) → po vyplnění souhrn s číslem tiketu → potvrzení → tiket je úspěšně schválen, stav Vyřízené (Schváleno), odešle se informační e-mail dotčené straně.
4. Volba **Zamítnout** → vyplní se parametry (důvod) → souhrn → potvrzení → tiket je úspěšně zamítnut, stav Vyřízené (Zamítnuto), odešle se informační e-mail.
5. Volba **Předat k řešení** → souhrn s číslem tiketu a potvrzením → potvrzení → tiket se přesune do **V řešení** a odešle se informační e-mail → později se tiket znovu otevře a po vyřešení nastaví na **Vyřízené**.
6. Kadeřád otevře detail → může kliknout na **Inzerent**, **Nabídka** nebo **Historie nahlášení** (u nahlášení) → přejde na navazující obrazovku.
7. Tlačítko **i** v patičce detailu → otevře Nápovědu k typu tiketu (dle ostatních stránek knihy).

## Formuláře, pole a tabulky
- **Parametry tiketu** (obr. 3): Důvod zablokování nabídky (textarea), Způsob schválení (radio: Název bankovního účtu / Doménou / Vlastnictvím bankovního účtu přes DPH), Způsob schválení (select „- Vyber -“), Bez možnosti odblokování (smazat) (checkbox).
- Parametry pro schválení/zamítnutí mohou být **textové pole, výběr z možností nebo boolean přepínač** (zadání).
- **Zpracovat** (obr. 4): 3 akce + Zpět.
- Detail tiketu: Číslo události, Stav, Převzal, Vytvořeno/Vyřízeno/Vyřídil, Uživatel, Email, Telefon, Inzerent, Název profilu / Profil / Nabídka / Nahlášení / Historie nahlášení, Logo (Zablokované/Nové), Další informace a nástroje (Důvod zablokování, Nahlášení karty).
- Karta nahlášení: štítek důvodu (např. Nevhodný obsah), datum vpravo, e-mail nahlašovatele, text zprávy.

## Pravidla a validace
- **Tiket může zpracovávat maximálně jeden člověk v jednu danou chvíli** → po převzetí se tiket uzamkne uživateli, který ho převzal.
- **Detail tiketu musí existovat i jako samostatná stránka kvůli share linkům.**
- Parametry definují, jak se má tiket vyhodnotit.
- U zablokování nabídky: vyplňuje se důvod zablokování, způsob schválení (název bankovního účtu, doména, vlastnictví účtu přes DPH), případně další způsob schválení.
- Volba **Bez možnosti odblokování (smazat)** znamená, že tiket nelze dodatečně odblokovat.
- Mezi stavy se odesílají informační e-maily dotčené straně.
- Při předání k řešení se po potvrzení tiket přesune do V řešení, odešle e-mail; později se znovu otevře a po vyřešení nastaví na Vyřízené.
- Stav k 26. 11. 2026: hotové typy mají vlastní stránky; zbývá doplnit „Přidání další firmy“ (čeká na podklad) a „Převzetí již zaregistrované firmy“ (chybí dokončená Nápověda) – pozn.: stránka Převzetí již zaregistrované firmy v této knize existuje, ale její Nápověda je na screenshotu nedokončená.

## Navigace a vazby
- Z detailu/výpisu na: Výpis tiketů, Inzerent, Nabídka, Historie nahlášení.
- Na jednotlivé typy tiketů: Nahlášený inzerát, Odblokování nabídky, Ověření identity firmy, Převzetí již zaregistrované firmy, Schválení fakturačních údajů, Zběžná kontrola loga, Zběžná kontrola názvu profilu, Schválení loga, Schválení názvu inzertního profilu, Ověření dalšího přiregistrovaného subjektu.
- Související externí pohled: **Business: Události** – navazující pohled firmy na události a jejich stavy (odkaz doplníme po dokončení kapitoly Události).
- Levé menu na screenech: Dashboard, Tikety (aktivní), Firmy, Inzerce, Uživatelé; topbar „Logo napis“, Oznámení, Odhlášení.

## Data a entity
- **Tiket**: číslo události (`#0000006`), typ události, stav (Nevyřízené/Přiřazené/V řešení/Vyřízené; výsledek Schváleno/Zamítnuto), datum vytvoření, řešitel (Převzal/Vyřídil), datum vyřízení, popis, parametry (důvod zablokování, způsob schválení, bez možnosti odblokování, …), historie nahlášení, seznam nahlášení.
- **Uživatel** (jméno, e-mail, telefon), **Inzerent** (firma), **Profil** (název profilu), **Nabídka** (název pozice), **Logo** (zablokované/staré vs. nové), **Nahlášení** (důvod, datum, e-mail, text).

## Obrázky (co na nich skutečně je)
1. **Detail tiketu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/admin-tikety-obecne-detail-1.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-obecne-detail-1.png
   - Detail „Název tiketu“ (mockup loga): popis „Inzerent žádá o odblokování loga u jednoho z profilů“; Číslo události #0000006; Stav Přifazený; Převzal Lukáš Mára; Uživatel František Omáčka; Email frantisek.omacka@amrest.cz; Telefon +420 752 569 852; Inzerent Amrest a.s. (odkaz); Název profilu Amrest a.s.; sekce Loga – „Zablokované“ (logo AmRest) a „Nové“ (logo KFC); Důvod zablokování loga: Logo obsahuje erotický symbol; patička i + Zpracovat. Potvrzuje společnou kostru detailu. **Rozchází se** s textem stránky Schválení loga v labelu sekce („Zablokované“ vs. text „Námi smazané“).
2. **Historie nahlášení** – `.../2026-11/admin-tikety-obecne-detail-2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-obecne-detail-2.png
   - Detail „Nahlášený inzerát“: Tiket #0000006; Převzal Lukáš Mára; Inzerce „Asistentka administrativy“ (odkaz); Historie nahlášení „60 nahlášení / 2 tikety“ (odkaz); sekce Nahlášení: 3 karty „Nevhodný obsah“ / 12.02.2023 / frantisek.omacka@seznam.cz / „Dobrý den, vulgární slova v textu nabídky“; patička i + Zpracovat. Potvrzuje text. Pozn.: jsou zobrazeny 3 karty, přičemž odkaz říká „2 tikety“/“60 nahlášení“ (ilustrativní mockup).
3. **Parametry tiketu** – `.../2026-11/admin-tikety-obecne-parametry.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-obecne-parametry.png
   - Modal „Název tiketu / Parametry“: Důvod zablokování nabídky (textarea, placeholder „Napiš důvod zablokování nabídky“); Způsob schválení radio (Název bankovního účtu vybráno / Doménou / Vlastnictvím bankovního účtu přes DPH); Způsob schválení select „- Vyber -“; checkbox „Bez možnosti odblokování (smazat)“; tlačítka Zpět / Pokračovat. Potvrzuje text (obecný mockup).
4. **Zpracování tiketu** – `.../2026-11/admin-tikety-obecne-zpracovani-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-obecne-zpracovani-v2.png
   - Modal „Název tiketu / Zpracovat“: Schválit, Zamítnout, Předat k řešení (každé s „Pomocný text“), dole Zpět. Potvrzuje text.

## Rozpory a otevřené otázky
- Screenshot detailu na této stránce (obecný mockup) nese typ „odblokování loga“ a v sekci logo používá label „Zablokované“, zatímco stránka Schválení loga popisuje varianty „Námi smazané“ a „Nové“ – jde o starší/generický mockup vs. novější text.
- Text zmiňuje „Zběžná kontrola loga“ a „Zběžná kontrola názvu profilu“ jako samostatné typy tiketů, ale v seznamu odkazů této stránky chybí odkaz na „Ověření dalšího přiregistrovaného subjektu“ a stránky zběžných kontrol nejsou v batchi.
- Chybí popis, kdo konkrétně zakládá tikety (zda je vytváří systém automaticky z akcí na Public/Business, nebo pracovník).
- Není popsáno, co se stane při odhlášení/expiraci uzamčení tiketu (lease time) ani jak se tiket uvolní, když řešitel nepokračuje.
- Není přesně řečeno, zda „Vyřízené“ je jeden stav se dvěma výsledky (Schváleno/Zamítnuto) – screenshoty to potvrzují (dva badge vedle sebe), text to popisuje slovně.
- Obecný parametrový modal ukazuje dvě pole se stejným názvem „Způsob schválení“ (radio i select) – nejde z něj poznat, které patří ke kterému rozhodnutí.

## Poznámka pro krokovou vizualizaci
- `Výpis tiketů` → klik na tiket → `Detail tiketu (Přiřazený)` → `i` → `Nápověda (modal)`.
- `Detail tiketu` → `Zpracovat` → `Modal Zpracovat`:
  - → `Schválit` → `Parametry (modal)` → `Souhrn` → `Potvrzení` → `Úspěšně schváleno (Vyřízeno–Schváleno)`.
  - → `Zamítnout` → `Důvod (modal)` → `Souhrn` → `Potvrzení` → `Úspěšně zamítnuto (Vyřízeno–Zamítnuto)`.
  - → `Předat k řešení` → `Souhrn číslo tiketu` → `Potvrzení` → stav `V řešení` → později reopen → `Vyřízené`.
- Z detailu boční hrany: `Detail tiketu` → `Inzerent`, `Nabídka`, `Historie nahlášení`.
- Stavy jako barevné badge: Přifazený (modrý), V řešení (fialový), Schváleno (zelený), Zamítnuto (červený), Vyřízeno (šedý).

## Tooling potřeba v Atrium
- Model tiketu jako stavového automatu (4 stavy + výsledek Schváleno/Zamítnuto), přechody, uzamčení řešitelem, e-mailové notifikace jako hrany.
- Knihovna modalů: Zpracovat (akční menu), Parametry (textarea/radio/select/checkbox), Souhrn (potvrzení), Výsledek (check + Ok), Nápověda.
- Sdílený layout Admin portálu (topbar + sidebar) a komponenta detailu tiketu jako karty/stránky s odkazy na entity.
