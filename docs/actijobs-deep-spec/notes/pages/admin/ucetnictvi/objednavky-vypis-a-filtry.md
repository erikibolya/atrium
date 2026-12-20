# Objednávky – Výpis a filtry

- **ID:** `admin/ucetnictvi/objednavky-vypis-a-filtry`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-vypis-a-filtry
- **Důvěryhodnost:** střední – text stručně popisuje výpis, filtr i okno filtrů, ale screenshoty pokrývají jen část filtrů (chybí Stav, Platební metoda, Datum do a rozcestník filtrů) a dvě sady screenshotů jsou z různých iterací (2026-11 starší modaly vs 2026-12 nový výpis); screenshot „s vybraným filtrem“ navíc nekonzistentně mění stav karet a počet objednávek.

## Shrnutí
Administrativní přehled **objednávek a faktur** v sekci Účetnictví. Nahoře jsou taby **Objednávky a faktury** / **Výpis účtu**, přepínač státu (Slovensko), vyhledávání **Doklad** („Objednávka, faktura, dobropis atp.“), počet objednávek, přepínač zobrazení, řazení a filtr. Každá karta objednávky nese číslo objednávky, firmu a IČO, částku, čísla dokladů (PF/VF/OD) a stavovou značku. Stránka dokumentuje i okno filtrů s poli Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky (členství a ActiBony) a Promokód.

## Aktéři a oprávnění
- **Administrátor / účetní v admin sekci Účetnictví** – vidí a používá výpis, hledání, filtry, stránkování; přístup do sekce Účetnictví.
- Ostatní role (firma, uchazeč, nepřihlášený) výpis nevidí – jde o interní admin obrazovku.
- Konkrétní role nejsou v zadání rozlišeny.

## Obrazovky a stavy
1. **Výpis objednávek** (obr. 1, `ucet-objednavky-vypis-trim-v3.png`):
   - Layout: vlevo admin sidebar s logem „Logo napis“ nahoře; položky **Dashboard, Tikety, Firmy, Inzerce, Účetnictví (aktivní, plný teal pruh), Promokody, Editace položek, Nastavení**. Vpravo nahoře **Oznámení** a **Odhlášení**.
   - Obsah: dva velké taby **„Objednávky a faktury“** (aktivní, teal rámeček) a **„Výpis účtu“**. Pod nimi karta přepínače státu: slovenská vlajka + **„Slovensko“** + šipka dolů.
   - Sekce **„Doklad“** s vyhledávacím polem (ikona lupy, placeholder **„Objednávka, faktura, dobropis atp.“**).
   - Řádek nad seznamem: vlevo **„125 698 objednávek“**, vpravo tři ikony: mřížka (přepínač zobrazení), **A Z** se šipkou (řazení), trychtýř (filtr).
   - Seznam karet (bílé karty, oddělené linkou): číslo objednávky teal (např. `CZ2030120234897`), datum a čas (`16.03.2021 - 15:22`), ikona budovy + firma a IČO (`Dobra firma s.r.o, IČO 24569874`), ikona peněz + částka (`55 695 Kč`), ikony dokumentů + čísla dokladů (`PF-203-01-2023-512`, `VF-203-01-2023-6985`, `OD-203-01-2023-3`). Vpravo stavové štítky: zelený s fajfkou **Zaplacená**, oranžový s otazníkem **Čeká na platbu**, červený s křížkem **Zrušená**, červený s výstražným trojúhelníkem **Nevrácená částka za dobropis** (vedle Zaplacená).
   - Patička: stránkování – neaktivní levá šipka (světlá), **1/3**, teal pravá šipka.
   - Ukázkové řádky: `CZ2030120234897` Dobra firma 55 695 Kč (PF/VF/OD) Zaplacená; `SK703012023696` Taxis sro 16 898 Kč (VF) Zaplacená; `CZ2030120234895` Vermoland a.s. 7 499 Kč (PF) Čeká na platbu; `CZ2030120234894` František Novák 11 523 Kč (PF) Zrušená; `SK703012023695` Hellas s.r.o. 1 236 Kč (PF/VF/OD) Nevrácená částka za dobropis + Zaplacená.
2. **Výpis s vybraným filtrem** (obr. 2, `ucet-objednavky-vypis-filtr-trim-v3.png`):
   - Stejná obrazovka, nad seznamem přibyl aktivní filtr chip **„Zaplacená ×“** (šedý štítek s křížkem pro odebrání) v oblasti pod vyhledáváním.
   - Všechny zobrazené karty mají štítek **Zaplacená** (původně Čeká na platbu/Zrušená/Nevrácená byly přepsány na Zaplacená – ukázková nekonzistence).
   - Počet objednávek zůstává **125 698 objednávek** (nezužuje se).
3. **Okno filtrů – jednotlivé modaly** (obr. 3–7, starší sada 2026-11):
   - Společný vzhled: bílý modal na šedém pozadí, titulek vlevo, vpravo kulaté teal ×.
   - **Stát** (obr. 3): radio volby **Všechny státy** (vybrané), **Česká Republika**, **Slovensko**.
   - **Firma/IČO** (obr. 4): prázdné textové pole (kurzor), pod ním prázdná plocha pro výsledky/našeptávání.
   - **Číslo promokódu** (obr. 5): prázdné textové pole, prázdná plocha.
   - **Datum od** (obr. 6): kalendář – v záhlaví šipky ‹ ›, měsíc **Prosinec** a rok **2022**; dny **Po Út St Čt Pá So Ne**; mřížka dnů 1–31, vybraný den **22** (plná teal), den 19 s teal rámečkem; dole tlačítko **Vybrat**.
   - **Položky** (obr. 7): sekce **Členství** (checkboxy Členství SOLO, Členství CLASSIC, Členství VIP, Členství VIP PLUS, Členství VIP MAX) a **ActiBony** (checkboxy 10 000 AB, 20 000 AB, 30 000 AB, 50 000 AB); dole tlačítko **Vybrat**.

## Uživatelský průběh (kroky)
1. Admin otevře **Účetnictví → Objednávky a faktury** → systém načte výpis objednávek (karty + počet + stránkování).
2. Admin přepne stát přes kartu s vlajkou „Slovensko“ → rozbalí se výběr země → systém filtruje výpis podle země (v ukázce Slovensko).
3. Admin zapíše do pole **Doklad** číslo objednávky, faktury nebo dobropisu → otevře se hledání dokladů (viz stránka Doklady – modal „Doklad“).
4. Admin klikne na ikonu **trychtýř** → otevře se rozcestník/okno filtrů (na stránce není jeho screenshot) → vybere filtr:
   - Stát → radio Všechny státy / Česká Republika / Slovensko.
   - Firma/IČO → textové pole pro zadání firmy nebo IČO.
   - Stav → výběr stavu (bez screenshotu; hodnoty viz stránka Objednávky – Stavy: Čeká na platbu, Zaplacená, Zrušená, …).
   - Platební metoda → výběr metody (bez screenshotu).
   - Datum od / Datum do → kalendářní výběr data s tlačítkem Vybrat (screenshot jen pro Datum od).
   - Položky → zaškrtání členství (SOLO, CLASSIC, VIP, VIP PLUS, VIP MAX) a/nebo balíčků ActiBonů (10 000, 20 000, 30 000, 50 000 AB), potvrzení tlačítkem **Vybrat**.
   - Promokód (modal „Číslo promokódu“) → zadání čísla promokódu.
5. Po potvrzení filtru systém zobrazí aktivní filtr jako chip nad seznamem (ukázka **Zaplacená ×**), zužuje výsledek a chip lze křížkem odebrat → výpis se vrátí k nefiltrovanému stavu.
6. Ikona mřížky přepne zobrazení (karty vs. jiný layout – bez detailu), ikona **A Z** přepne řazení, šipky stránkování listují (1/3).
7. Klik na kartu objednávky → detail objednávky (viz stránky Objednávky – Stavy).

## Formuláře, pole a tabulky
- **Vyhledávání Doklad**: label „Doklad“, placeholder „Objednávka, faktura, dobropis atp.“, ikona lupy; hledá podle objednávky, faktury nebo dobropisu.
- **Okno filtrů** (dle textu): Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky (členství a ActiBony), Promokód.
  - Stát: radio (Všechny státy / Česká Republika / Slovensko).
  - Firma/IČO: textové pole (název firmy nebo IČO), s našeptáváním/výsledky.
  - Číslo promokódu: textové pole.
  - Datum od/do: kalendářní picker (měsíc/rok, den, tlačítko Vybrat).
  - Položky: checkboxy ve skupinách Členství a ActiBony, tlačítko Vybrat.
- **Karta objednávky**: číslo objednávky (teal), datum+čas, firma + IČO, částka v Kč, seznam čísel dokladů (PF = proforma faktura, VF = faktura/daňový doklad, OD = opravný daňový doklad), stavové štítky.
- **Hlavní ovládání seznamu**: počet objednávek, přepínač zobrazení (mřížka), řazení (A–Z), filtr (trychtýř), stránkování ‹ 1/3 ›.

## Pravidla a validace
- Filtry se kombinují a aktivní filtr se zobrazuje jako odnímatelný chip nad seznamem.
- Datum se vybírá z kalendáře tlačítkem **Vybrat** (ne přímým zadáním textu).
- Položky filtr umožňuje vybrat více najednou (checkboxy) a potvrdit tlačítkem Vybrat.
- Stavy objednávek a jejich dostupné doklady/akce řeší stránka Objednávky – Stavy.
- Nejsou popsány limity počtu výsledků, chování prázdného výsledku ani validace rozsahu Datum od/do.

## Navigace a vazby
- Taby: **Objednávky a faktury** ↔ **Výpis účtu** (stránka Výpis účtu – Transakce / Okna transakcí).
- Hledání Doklad → modal **Doklad** (stránka Doklady).
- Klik na objednávku → detail objednávky (stránky Objednávky – Stavy, Doklady, Převystavení a dobropis).
- Související stránky: Objednávky – Stavy, Doklady, Převystavení a dobropis.
- Sidebar: Dashboard, Tikety, Firmy, Inzerce, Účetnictví, Promokody, Editace položek, Nastavení.

## Data a entity
- **Objednávka**: číslo objednávky (CZ/SK prefix + číslo), datum a čas vzniku, firma, IČO, částka, seznam navázaných dokladů (PF/VF/OD), stav (Zaplacená, Čeká na platbu, Zrušená, Nevrácená částka za dobropis).
- **Doklad**: číslo PF/VF/OD pro hledání.
- **Firma**: název + IČO pro filtr Firma/IČO.
- **Položka**: členství (SOLO, CLASSIC, VIP, VIP PLUS, VIP MAX) a balíčky ActiBonů (10 000/20 000/30 000/50 000 AB).
- **Promokód**: číslo promokódu pro filtr.
- **Stát**: Slovensko / Česká Republika / Všechny státy.

## Obrázky (co na nich skutečně je)
1. **Objednávky – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-objednavky-vypis-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-objednavky-vypis-trim-v3.png
   - Kompletní admin výpis: sidebar s aktivním Účetnictvím, taby Objednávky a faktury / Výpis účtu, přepínač Slovensko, Doklad vyhledávání, 125 698 objednávek, ikony mřížka/A-Z/filtr, 5 karet se stavy (Zaplacená, Zaplacená, Čeká na platbu, Zrušená, Nevrácená částka za dobropis + Zaplacená), stránkování 1/3. Potvrzuje text.
2. **Objednávky – vybraný filtr** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-objednavky-vypis-filtr-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-objednavky-vypis-filtr-trim-v3.png
   - Stejný výpis s chipem „Zaplacená ×“ nad seznamem a všemi pěti kartami přepnutými na Zaplacená; počet 125 698 zůstává. Potvrzuje existenci chipu filtru, ale rozchází se v „zúženém výsledku“ (počet nezměněn, změněny stavy karet).
3. **Filtr – stát** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-filtr-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-filtr-okno-01.png
   - Modal „Stát“ s radio volbami Všechny státy (vybráno), Česká Republika, Slovensko. Potvrzuje text (filtr Stát).
4. **Filtr – firma/IČO** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-filtr-okno-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-filtr-okno-02.png
   - Modal „Firma/IČO“ s prázdným textovým polem. Potvrzuje text.
5. **Filtr – číslo promokódu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-filtr-okno-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-filtr-okno-03.png
   - Modal „Číslo promokódu“ s prázdným textovým polem. Potvrzuje text (text říká „Promokód“).
6. **Filtr – datum od** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-filtr-okno-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-filtr-okno-04.png
   - Kalendář „Datum od“, Prosinec 2022, dny Po–Ne, vybrané 22, tlačítko Vybrat. Potvrzuje filtr data; chybí ekvivalent pro „Datum do“.
7. **Filtr – položky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-filtr-okno-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-filtr-okno-05.png
   - Modal „Položky“: Členství (SOLO, CLASSIC, VIP, VIP PLUS, VIP MAX) + ActiBony (10 000, 20 000, 30 000, 50 000 AB), checkboxy, tlačítko Vybrat. Potvrzuje text.

## Rozpory a otevřené otázky
- **Chybějící screenshoty filtrů**: text vyjmenovává Stát, Firma/IČO, Stav, Platební metoda, Datum od/do, Položky a Promokód; screenshoty pokrývají jen Stát, Firma/IČO, Číslo promokódu, Datum od a Položky. Chybí rozcestník filtrů, Stav, Platební metoda a Datum do.
- **Starší vs novější sada**: modaly filtrů jsou z 2026-11 (bez viditelného sidebaru z nové verze), výpis z 2026-12 (nová verze sidebaru). Nelze ověřit, zda se modaly v nové verzi změnily.
- **Nekonzistentní screenshot filtru**: po aplikaci filtru „Zaplacená“ se počet objednávek nezměnil (125 698) a změnily se stavy karet; text přitom tvrdí „zúžený výsledek“.
- Text uvádí „přepínač zobrazení, řazení a filtr“ – ikony na screenshotu nejsou textově popsány; předpoklad mřížka / A–Z / trychtýř.
- Není popsán vzhled a chování nabídky při přepnutí zobrazení (seznam vs. karty) ani řazení.
- Text „u specifických firem“ apod. patří k promokódům, ne sem.

## Poznámka pro krokovou vizualizaci
- `Admin → Účetnictví (sidebar) → Taby: Objednávky a faktury (aktivní) | Výpis účtu`.
- `Výpis objednávek → Přepínač státu → Výběr země (Slovensko)`; `Výpis → Zadání do Doklad → Hledání dokladů (modal Doklad)`.
- `Výpis → Klik ikona filtru → Okno filtrů` → větve:
  - `Stát → radio Všechny státy / Česká republika / Slovensko`.
  - `Firma/IČO → text`.
  - `Číslo promokódu → text`.
  - `Datum od → kalendář → Vybrat` (a symetricky Datum do).
  - `Položky → checkboxy Členství / ActiBony → Vybrat`.
- `Potvrzení filtru → Chip filtru nad seznamem → Zúžený výpis`; `Klik × na chipu → Zrušení filtru → Plný výpis`.
- `Klik karta objednávky → Detail objednávky`.

## Tooling potřeba v Atrium
- Model seznamu s filtry (aktivní filtry jako odnímatelné chipy), stránkováním, počtem výsledků a přepínačem zobrazení/řazením.
- Knihovna modalových filtrů: radio, textové vyhledávání, kalendářní picker, multi-select checkboxy, potvrzovací tlačítko.
- Propojení filtrů na stavové štítky objednávek a entity dokladů (PF/VF/OD) + validace/konzistence počtu výsledků v ukázkách.
