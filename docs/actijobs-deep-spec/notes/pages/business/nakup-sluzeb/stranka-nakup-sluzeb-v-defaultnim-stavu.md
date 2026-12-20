# Stránka nákup služeb v defaultním stavu

- **ID:** `business/nakup-sluzeb/stranka-nakup-sluzeb-v-defaultnim-stavu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/stranka-nakup-sluzeb-v-defaultnim-stavu
- **Důvěryhodnost:** střední – jeden plný screenshot sedí na základní layout, ale popis v textu používá jiné názvy bloků než screenshot a zmiňuje věci (nedokončená objednávka), které na defaultním screenshotu nejsou.

## Shrnutí
Výchozí (prázdný) stav stránky `Nákup služeb` v prostředí ActiJobs Business: firma zde vybírá členství, balíček ActiBonů, kontroluje fakturační subjekt, případně zadá promo kód a interní číslo objednávky, zvolí platební metodu a vidí průběžný souhrn ceny. Tlačítkem `Pokračovat` přechází k rekapitulaci objednávky. Stránka slouží k sestavení jedné objednávky a jejímu přepočtu podle zvolených položek.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (ve screenshotu uživatel `frantisek.navak`, vpravo nahoře tlačítko s ikonou osoby a hamburger menu).
- Breadcrumb `ActiJobs - Účet společnosti - Nákup služeb` – jde o sekci firemního účtu.
- Fakturační subjekt je předvybaven z účtu (`Google Czech Republic s.r.o.`, `IČO: 27604977`); dle poznámky pro vývoj ho uživatel v objednávce nemění (přesto je u něj ikona úpravy).
- Nepřihlášený uživatel sem dle screenshotu nepatří (hlavička přihlášeného účtu).

## Obrazovky a stavy
### Stav 1 – Defaultní (prázdný) stav nákupu služeb (obrázek 1 `business-029-clean.png`)
- **Hlavička:** vlevo logo `ActiJobs Business` (teal/pink), vpravo tlačítko účtu `frantisek.navak` s ikonou osoby a odděleným hamburger menu.
- **Breadcrumb:** `ActiJobs - Účet společnosti - Nákup služeb`.
- **Karta `Objednávka`:** nadpis vlevo, vpravo teal outlined tlačítko `Ceník` s ikonou dokumentu. Obsahuje dvě pole:
  - `Členství` – select s ikonou průkazky vlevo, placeholder `- Vyberte členství -`, šipka dolů.
  - `AktiBony` – select s ikonou diamantu vlevo, placeholder `- Vyberte ActiBony -`, šipka dolů.
- Pod kartou malý šedý text s tečkou: `Ceny jsou uvedené bez DPH`.
- **Karta `Souhrn`:** obsahuje:
  - cenové řádky: `Cena bez DPH` `0 Kč`, `DPH 21%` `0 Kč`, `Cena celkem s DPH` `0 Kč` (tučně, světle šedý pruh).
  - `Fakturační subjekt`: box s `Google Czech Republic s.r.o.` a šedě `IČO: 27604977`, vpravo oddělená ikona úpravy (tužka v čtverečku).
  - `Promo kód`: prázdný input s tlačítkem `Uplatnit` (teal text) připojeným vpravo.
  - `Vaše interní číslo objednávky`: prázdný input.
  - `Platební metoda`: select s ikonou bankovky vlevo, placeholder `- Vyberte platební metodu -`.
  - Dole uprostřed široké teal tlačítko `Pokračovat` (bílý text).
- **Patička:** modrý FB odkaz `Stan se naším fanouškem`; řada teal odkazů `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; šedě `Copyright © 2015 ActiUnit s.r.o.`; logo `ActiUnit`.

### Dle textu (bez odpovídajícího detailu na screenshotu)
- Dokud existuje nedokončená objednávka, musí být na stránce viditelná a nelze vytvořit další objednávku najednou (konkrétní podoba bloku není na tomto screenshotu – viz stránky `Offline převod` a `Nedokončená online platba`).
- Změna členství nebo počtu ActiBonů přepočítá cenu v souhrnu; zadání promo kódu se validuje na serveru; klik na `Pokračovat` vede na rekapitulaci objednávky.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře `Účet společnosti → Nákup služeb` → zobrazí se defaultní stav: prázdné selecty `Členství` a `AktiBony`, souhrn 0 Kč, předvyplněný fakturační subjekt `Google Czech Republic s.r.o.` (`IČO: 27604977`), prázdný promo kód a interní číslo, nevybraná platební metoda.
2. Změna `Členství` v selectu → systém přepočítá cenu v souhrnu (`Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`) → hodnoty se propíšou do souhrnu.
3. Změna `AktiBony` v selectu → systém přepočítá cenu v souhrnu → částka se aktualizuje.
4. Zadání `Promo kód` a klik `Uplatnit` → validace na serveru (podle typu kódu pak potvrzovací okno / chyba – viz stránky `Podmíněný`, `Nepodmíněný`, `Souhrn - Promokody`) → výsledek se projeví v souhrnu.
5. Volitelně vyplnění `Vaše interní číslo objednávky` (textové pole).
6. Volba `Platební metoda` (select; nabídka se řídí státem/členstvím, první platba omezuje na bankovní převody – viz stránka `Souhrn - stavy Platební metody`).
7. Klik na `Pokračovat` → přechod na `Rekapitulace objednávky` (modal s tlačítky `Zrušit` / `Objednat a zaplatit`).
8. Klik na `Ceník` v hlavičce karty `Objednávka` → přehled ceníku.
9. Klik na ikonu úpravy u `Fakturační subjekt` → úprava fakturačních údajů (detail na stránce `Fakturační údaje`).

## Formuláře, pole a tabulky
- `Členství` – povinný výběr (select), placeholder `- Vyberte členství -`; hodnoty dle dalších stránek: SOLO, TRIO, CLASSIC, PREMIUM, MAXI (zde prázdné).
- `AktiBony` – výběr balíčku/počtu ActiBonů (select), placeholder `- Vyberte ActiBony -`.
- `Ceník` – tlačítko v hlavičce karty `Objednávka`.
- `Fakturační subjekt` – read-only karta s názvem a IČO + ikona editace.
- `Promo kód` – textový input + tlačítko `Uplatnit`.
- `Vaše interní číslo objednávky` – textový input, nepovinné.
- `Platební metoda` – select, placeholder `- Vyberte platební metodu -`.
- `Pokračovat` – hlavní potvrzovací tlačítko.
- Souhrn (tabulka hodnot): `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH` (vše 0 Kč v defaultu).

## Pravidla a validace
- Ceny jsou uvedené bez DPH; DPH je 21 %, celková cena = cena bez DPH + DPH 21 % (0 Kč v defaultu).
- Změna členství nebo počtu ActiBonů okamžitě přepočítá cenu v souhrnu.
- Promo kód se validuje na serveru (ne v prohlížeči).
- Nelze vytvořit více objednávek najednou – dokud visí nedokončená objednávka, musí být viditelná (z textu).
- Fakturační subjekt se bere z účtu; v objednávce se nemění (ikona editace ale existuje – rozpor, viz níže).
- Bez vyplnění povinných voleb (členství, platební metoda) nelze reálně dokončit objednávku – explicitní validační hlášky nejsou na stránce popsány.

## Navigace a vazby
- Vstup: `Účet společnosti → Nákup služeb` (breadcrumb `ActiJobs - Účet společnosti - Nákup služeb`).
- `Ceník` → `Přehled ceníku` (`/books/cenik/page/prehled`).
- `Uplatnit` → validace promo kódu;větve `Podmíněný` (`/books/nakup-sluzeb/page/podmineny`) a `Nepodmíněný` (`/books/nakup-sluzeb/page/nepodmineny`); souhrn (`/books/nakup-sluzeb/page/souhrn`).
- `Pokračovat` → `Rekapitulace objednávky` (`/books/nakup-sluzeb/page/rekapitulace-objednavky`).
- Ikona editace u fakturačního subjektu → `Fakturační údaje` (`/books/muj-ucet-sUe/page/detail-TBt`).
- Patička: `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, FB `Stan se naším fanouškem`.

## Data a entity
- **Objednávka (rozpracovaná):** zvolené členství, zvolené ActiBony, promo kód, interní číslo objednávky, platební metoda, ceny (bez DPH, DPH 21 %, celkem s DPH), stav (nedokončená/čeká na platbu – dle dalších stránek).
- **Fakturační subjekt:** název `Google Czech Republic s.r.o.`, `IČO: 27604977` (vázán na účet firmy).
- **Uživatel:** `frantisek.navak`.
- **Číselníky:** členství (balíčky), ActiBony, platební metody, DPH 21 %.

## Obrázky (co na nich skutečně je)
1. **Nákup služeb – celý formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-029-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-029-clean.png
   - Celá stránka Business: hlavička `ActiJobs Business` + `frantisek.navak`; breadcrumb `ActiJobs - Účet společnosti - Nákup služeb`; karta `Objednávka` s tlačítkem `Ceník` a selecty `Členství` (`- Vyberte členství -`) a `AktiBony` (`- Vyberte ActiBony -`); pod ní `Ceny jsou uvedené bez DPH`; karta `Souhrn` s řádky `Cena bez DPH 0 Kč`, `DPH 21% 0 Kč`, `Cena celkem s DPH 0 Kč`, `Fakturační subjekt` (Google Czech Republic s.r.o., IČO: 27604977, ikona editace), `Promo kód` + `Uplatnit`, `Vaše interní číslo objednávky`, `Platební metoda` (`- Vyberte platební metodu -`), tlačítko `Pokračovat`; patička s `Stan se naším fanouškem`, odkazy, `Copyright © 2015 ActiUnit s.r.o.` a logem ActiUnit.
   - Potvrzuje základní layout a defaultní hodnoty. **Rozchází se s textem v názvech/lokalizaci:** text mluví o blocích `Objednávka (balíček členství, počet ActiBonů)`, `Fakturační údaje`, `Promo kód`, `Platební metoda` a `Souhrn`; screenshot má v kartě `Objednávka` labely `Členství` a `AktiBony` a vše ostatní (Fakturační subjekt, Promo kód, Interní číslo, Platební metoda, ceny) je uvnitř jedné karty `Souhrn`. Textový `balíček členství` vs. label `Členství`; `počet ActiBonů` vs. `AktiBony`; `Fakturační údaje` vs. `Fakturační subjekt`. Text navíc zmiňuje viditelnou nedokončenou objednávku, ta na tomto defaultním screenshotu není. Screenshot neobsahuje pole `Délka` (to je jen v textu stránky `Objednávka`).

## Rozpory a otevřené otázky
- Text: „bloky Objednávka (balíček členství, počet ActiBonů), Fakturační údaje, Promo kód, Platební metoda a Souhrn“ vs. screenshot: karta `Objednávka` (Členství, AktiBony) + karta `Souhrn` (ceny, Fakturační subjekt, Promo kód, interní číslo, Platební metoda, Pokračovat).
- Poznámka pro vývoj říká, že fakturační subjekt se v objednávce nemění, ale screenshot u něj ukazuje ikonu úpravy (tužka).
- Text zmiňuje, že dokud visí nedokončená objednávka, musí být viditelná – v defaultním screenshotu žádný blok nedokončené objednávky není (řeší jiné stránky).
- Není popsáno, zda jsou `Členství`/`AktiBony`/`Platební metoda` povinné a jaké chybové hlášky se zobrazí při kliku na `Pokračovat` bez vyplnění.
- Není jasné, co přesně dělá ikona úpravy u fakturačního subjektu (otevírá `Fakturační údaje`?).

## Poznámka pro krokovou vizualizaci
- `Účet společnosti → Nákup služeb (default) → Karta Objednávka + Souhrn (0 Kč)`.
- `Default → Změna selectu Členství → Přepočet Souhrnu (Cena bez DPH / DPH 21 % / Cena celkem s DPH)`.
- `Default → Změna selectu AktiBony → Přepočet Souhrnu`.
- `Default → Zadat Promo kód → Klik Uplatnit → Server validace → (úspěch: uplatněný kód / chyba: „Promo kód je neplatný“)`.
- `Default → Vybrat Platební metodu → Souhrn` (případně warning `Pouze u první platby`).
- `Default → Klik Pokračovat → Rekapitulace objednávky (modal Zrušit / Objednat a zaplatit)`.
- `Default → Klik Ceník → Přehled ceníku`.
- `Default → Klik ikona editace u Fakturačního subjektu → Fakturační údaje`.

## Tooling potřeba v Atrium
- Stránkový formulář s dvěma kartami (Objednávka / Souhrn), selecty s ikonami a placeholder textem, cenovým souhrnem (bez DPH, DPH 21 %, celkem) a tlačítkem `Pokračovat`.
- Reaktivní přepočet ceny při změně členství/ActiBonů.
- Validace promo kódu na serveru a napojení na stavy `Souhrn - Promokody`.
- Blok fakturačního subjektu s vazbou na účet + edit affordance.
- Hlavička/patička Business prostředí a breadcrumb.
- Stavy nedokončené objednávky (odkaz na stránky Offline převod / Nedokončená online platba).
