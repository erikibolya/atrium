# Objednávky – Výpis a filtry

- **ID:** `admin/inzerenti-vap/objednavky-vypis-a-filtry`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-vypis-a-filtry
- **Důvěryhodnost:** střední (text je stručný + 7 screenshotů/contact sheet; filtry a vyhledání dokladu jsou čitelné z contact sheetu, hlavní výpis z plného screenshotu; jeden screenshot je z globálního Účetnictví, druhý z detailu inzerenta)

## Shrnutí
Účetnictví konkrétního inzerenta – obrazovka **Objednávky a faktury** (tab Objednávky a faktury / Výpis účtu) zobrazuje seznam objednávek a faktur v administraci. Nahoře je přepínač státu, vyhledávání Doklad, počet objednávek, přepínač zobrazení, řazení a filtr. Karty objednávek obsahují číslo objednávky a datum, částku, čísla dokladů (PF/VF/OD) a stav. Plná dokumentace komponenty je v samostatné knize Účetnictví; tato stránka dokumentuje kontext konkrétního inzerenta.

## Aktéři a oprávnění
- **Admin** – prohlíží objednávky a faktury inzerenta, filtruje, řadí, přepíná zobrazení, hledá doklady podle čísla.
- **Inzerent** – vlastník objednávek/faktur; zobrazení je admin sekce Účetnictví / detail inzerenta.
- Oprávnění rolí nejsou na stránce řešena.

## Obrazovky a stavy
### 1. Výpis objednávek – Obr. 1 (inzr-ucet-objednavky-vypis-v2.png)
- Hlavička „Logo napis“ / „Oznámení Odhlášení“; breadcrumb „Inzerenti · Detail inzerenta · Objednávky a faktury“; levé menu Dashboard, Tikety, **Inzerenti** (aktivní), Inzerce, Promo kódy, Editace položek, Nastavení.
- **Taby:** **Objednávky a faktury** (aktivní, teal rámeček) | **Výpis účtu**.
- **Panel Doklad:** label „Doklad“ + široký input s lupou a placeholderem „Objednávka, fakturu, dobropis atp“.
- **Řádek seznamu:** „16 objednávek“ vlevo; vpravo tři ikonová tlačítka: mřížka (přepínač zobrazení), řazení A–Z se šipkou dolů, filtr (trychtýř).
- **Karty objednávek** (bílá karta, oddělené linkami): číslo objednávky (teal tučně) + datum a čas (šedě), částka s ikonou bankovky, řádky s ikonami dokumentů (PF = proforma, VF = faktura, OD = dobropis), stav vpravo:
  - **CZ2030120234897** 16.03.2021 - 15:22, 55 695 Kč, PF-203-01-2023-512, VF-203-01-2023-6985, OD-203-01-2023-3 → zelený štítek **Zaplacená**.
  - **SK703012023696** 16.03.2021 - 13:08, 16 898 Kč, VF-203-01-2023-2356 → **Zaplacená**.
  - **CZ2030120234895** 14.03.2021 - 09:16, 7 499 Kč, PF-203-01-2023-511 → oranžový štítek **Čeká na platbu** (otazník).
  - **CZ2030120234894** 14.03.2021 - 08:34, 11 523 Kč, PF-203-01-2023-510 → červený štítek **Zrušená** (×).
  - **SK703012023695** 13.03.2021 - 16:28, 1 236 Kč, PF-203-01-2023-511, VF-203-01-2023-2355, OD-203-01-2023-3 → červený pruh/štítek **Nevrácená částka za dobropis** (vykřičník) + zelený **Zaplacená**.
- **Stránkování:** „◄ 1/3 ►“ (teal tlačítko vpravo).

### 2. Výpis s vybraným filtrem – Obr. 2 (ucet-objednavky-vypis-filtr-trim-v3.png)
- Tento screenshot je z globální sekce **Účetnictví** (levé menu Dashboard, Tikety, Firmy, Inzerce, **Účetnictví**, Promokody, Editace položek, Nastavení); bez breadcrumbu detailu inzerenta.
- Nahoře panel s přepínačem státu: řádek s vlajkou **Slovensko** a šipkou dolů. Panel Doklad + input, pod ním **aktivní filtr chip „Zaplacená ×“**.
- Počet „125 698 objednávek“, vpravo ikony zobrazení/řazení/filtru.
- Karty obsahují navíc řádek s **firmou a IČO** („Dobra firma sro, IČO 24569874“, „Taxis sro, IČO 34565487“, „Vemoland a.s., IČO 19658471“, „František Novák, IČO 25865412“, „Helias sro, IČO 45896547“); všechny viditelné mají štítek **Zaplacená**. Stránkování 1/3.

### 3. Okno filtrů – Obr. 3–7 (ucet-filtr-okno-01…05.png)
- Modaly s titulkem filtru a kulatým X vpravo nahoře:
  - **Stát (Obr. 3):** radio **Všechny státy** (vybráno), **Česká Republika**, **Slovensko**.
  - **Firma/IČO (Obr. 4):** input pro zadání firmy/IČO (s kurzorem).
  - **Číslo promokódu (Obr. 5):** input pro číslo promokódu.
  - **Datum od (Obr. 6):** kalendář – měsíc **Prosinec 2022** se šipkami ‹ ›, dny v týdnu Po–Ne, mřížka dní, vybraný den **22** (teal), dole tlačítko **Vybrat**.
  - **Položky (Obr. 7):** skupina **Členství** – checkboxy Členství SOLO, Členství CLASSIC, Členství VIP, Členství VIP PLUS, Členství VIP MAX; skupina **ActiBony** – checkboxy 10 000 AB, 20 000 AB, 30 000 AB, 50 000 AB; dole tlačítko **Vybrat** (teal).
- Text uvádí kompletní sadu filtrů: **Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky (členství a ActiBony) a Promokód** – na screenshotech je zdokumentována podmnožina (Stát, Firma/IČO, Číslo promokódu, Datum od, Položky).

### 4. Hledání dokladu
- Text: hledání podle objednávky, faktury nebo dobropisu – viz stránka **Doklady** (modal „Doklad“ s inputem a výsledky). Na této stránce není samostatný screenshot hledání (Obr. 2 ho jen zmiňuje v textu).

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Objednávky a faktury** (nebo Účetnictví → Účetnictví) → vidí taby Objednávky a faktury / Výpis účtu, přepínač státu, panel Doklad, počet objednávek a karty s čísly dokladů a stavem.
2. Přepne na **Výpis účtu** → přepne se na bankovní transakce (viz stránka Výpis účtu – Transakce).
3. Do pole **Doklad** napíše číslo objednávky/faktury/dobropisu → (viz Doklady) otevře se modal Doklad s výsledky.
4. Klikne na ikonu **filtr** → vybere typ filtru (Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky, Promokód) → v dialogu zvolí hodnotu (radio/input/kalendář/checkboxy) → **Vybrat** → výpis se zúží a nad seznamem se objeví chip aktivního filtru („Zaplacená ×“); klik na × filtr odebere.
5. Klikne na ikonu **zobrazení** (mřížka) → přepne vzhled seznamu; klikne na **řazení** → změní pořadí.
6. Stránkuje **1/3** šipkami.
7. Klikne na kartu objednávky → Detail objednávky (viz Objednávky – Stavy / kniha Účetnictví).

## Formuláře, pole a tabulky
- **Taby:** Objednávky a faktury | Výpis účtu.
- **Přepínač státu:** dropdown s vlajkou (Slovensko / Česko).
- **Doklad:** input „Objednávka, fakturu, dobropis atp“.
- **Ovládací ikony:** zobrazení (mřížka), řazení (A–Z + šipka), filtr (trychtýř).
- **Karta objednávky:** číslo objednávky (CZ…/SK…), datum a čas, částka v Kč, čísla dokladů PF/VF/OD, stavový štítek; v globálním výpisu navíc firma + IČO.
- **Okna filtrů:** Stát (radio), Firma/IČO (input), Číslo promokódu (input), Datum od (kalendář + Vybrat), Položky (checkboxy Členství + ActiBony + Vybrat).
- **Stavy objednávky na kartě:** Zaplacená (zelená), Čeká na platbu (oranžová), Zrušená (červená), Nevrácená částka za dobropis (červený pruh).

## Pravidla a validace
- Filtry lze kombinovat? Z textu „aktivní filtr Zaplacená nad seznamem a zúžený výsledek“ – v mockupu jen jeden chip, kombinace není doložena.
- Datum od se vybírá v kalendáři (měsíc/rok, výběr dne, potvrzení tlačítkem Vybrat).
- Položky filtr umožňuje vybrat více členství/ActiBonů najednou (checkboxy).
- Počet objednávek se mění podle filtru (16 → 125 698 v mockupu, jde o vzorová data).
- Číselné řady dokladů: PF (proforma faktura), VF (faktura), OD (opravný/dobropis).
- Objednávky mohou být CZ i SK prefix (CZ2030…, SK7030…).

## Navigace a vazby
- Kniha **Účetnictví**; **Doklady** (hledání dokladu), **Objednávky – Stavy**, **Převystavení a dobropis**.
- Tlačítko/tab **Výpis účtu** → Výpis účtu – Transakce.
- Karta objednávky → Detail objednávky (kniha Účetnictví / stránka Objednávky – Stavy).

## Data a entity
- **Objednávka:** číslo (CZ/SK), datum a čas, částka, firma + IČO, kontakt, stav (Zaplacená, Čeká na platbu, Zrušená, + Nevrácená částka za dobropis), položky (členství, ActiBony), promokód, platební metoda, stát.
- **Doklady:** PF (proforma faktura), VF (faktura), OD (dobropis).
- **Filtr entity:** stát, firma/IČO, stav, platební metoda, datum od/do, položky členství/ActiBony, promokód.

## Obrázky (co na nich skutečně je)
1. **Objednávky – výpis** — `.../2026-12/inzr-ucet-objednavky-vypis-v2.png` — výpis v detailu inzerenta (breadcrumb „Inzerenti · Detail inzerenta · Objednávky a faktury“), taby Objednávky a faktury / Výpis účtu, panel Doklad „Objednávka, fakturu, dobropis atp“, „16 objednávek“, ikony zobrazení/řazení/filtr, 5 karet s čísly PF/VF/OD a stavy (Zaplacená, Zaplacená, Čeká na platbu, Zrušená, Nevrácená částka za dobropis + Zaplacená), stránkování 1/3. Potvrzuje text.
2. **Objednávky – vybraný filtr** — `.../2026-12/ucet-objednavky-vypis-filtr-trim-v3.png` — globální Účetnictví, přepínač státu Slovensko, chip „Zaplacená ×“, „125 698 objednávek“, karty s firmou + IČO navíc, vše Zaplacená. Potvrzuje text (jen kontext je globální místo detailu inzerenta).
3. **Filtr – stát** — `.../2026-11/ucet-filtr-okno-01.png` — modal Stát: radio Všechny státy / Česká Republika / Slovensko. Potvrzuje text.
4. **Filtr – firma/IČO** — `.../2026-11/ucet-filtr-okno-02.png` — modal Firma/IČO s inputem. Potvrzuje text.
5. **Filtr – číslo promokódu** — `.../2026-11/ucet-filtr-okno-03.png` — modal Číslo promokódu s inputem. Potvrzuje text.
6. **Filtr – datum od** — `.../2026-11/ucet-filtr-okno-04.png` — modal Datum od s kalendářem Prosinec 2022, vybraný den 22, tlačítko Vybrat. Potvrzuje text.
7. **Filtr – položky** — `.../2026-11/ucet-filtr-okno-05.png` — modal Položky: Členství SOLO/CLASSIC/VIP/VIP PLUS/VIP MAX, ActiBony 10 000/20 000/30 000/50 000 AB, tlačítko Vybrat. Potvrzuje text.

## Rozpory a otevřené otázky
- Text zmiňuje filtry **Stav, Platební metoda, Datum od/do** – na screenshotech filtrů jsou jen Stát, Firma/IČO, Číslo promokódu, Datum od, Položky; chybí screenshoty pro Stav, Platební metodu, Datum do (a Promokód je pojmenován „Číslo promokódu“).
- Obr. 2 je z globálního Účetnictví (bez breadcrumbu inzerenta, s firmou v kartě), Obr. 1 je z detailu inzerenta – mírně odlišné rozvržení hlavičky i obsahu karty.
- Hledání dokladu je jen odkázáno na stránku Doklady, bez vlastního screenshots.
- Počty (16 / 125 698) a stránkování 1/3 jsou mockup.

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → **Objednávky a faktury** → `Výpis objednávek` (taby Objednávky a faktury | Výpis účtu, přepínač státu, Doklad input, „N objednávek“, ikony zobrazení/řazení/filtr, karty s PF/VF/OD a stavovými štítky, stránkování).
- `Výpis objednávek` → klik ikona **filtr** → `Okno filtrů` (Stát | Firma/IČO | Stav | Platební metoda | Datum od/do | Položky | Promokód) → výběr → `Vybrat` → `Výpis se zúženým výsledkem` + chip filtru nad seznamem („Zaplacená ×“) → × odebrat.
- `Výpis objednávek` → pole **Doklad** → `Hledání dokladu` (modal Doklad) → výsledky.
- `Výpis objednávek` → tab **Výpis účtu** → `Výpis účtu – Transakce`.
- `Karta objednávky` → `Detail objednávky` (stavy: Čeká na platbu Online/Proforma, Zaplacená, Zaplacená + nezaplacený dobropis, Zrušená).

## Tooling potřeba v Atrium
- Taby + globální/kontextová hlavička, přepínač státu s vlajkou, search input s lupou.
- Seznam karet objednávek s číselnými řadami dokladů, částkou, firmou/IČO a stavovými štítky (zelený/oranžový/červený + warning „Nevrácená částka za dobropis“).
- Filtr modaly různých typů (radio, input, kalendář s výběrem dne, checkbox skupiny) + chip lišta aktivních filtrů.
- Stránkování, přepínač zobrazení, řazení.
