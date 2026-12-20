# Doklady

- **ID:** `admin/ucetnictvi/doklady`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/doklady
- **Důvěryhodnost:** střední – text popisuje „okno dokladů“ jako seznam dokladů, ale screenshot 1 ve skutečnosti ukazuje **akční menu konkrétního dokladu** (Doklad č. PF-…: Zobrazit / Stáhnout PDF / Stáhnout ISDOC) nad detailem objednávky; seznam dokladů je v detailu objednávky v sekci „Doklady“. Screenshot hledání navíc nezobrazuje částky, které text slibuje.

## Shrnutí
Doklady k objednávce – **proforma faktury (PF), faktury (VF) a dobropisy (OD)**. Otevírají se z detailu objednávky (klikem na doklad v sekci Doklady) nebo přes hledání dokladu (modal „Doklad“ v Účetnictví). Stránka dokumentuje okno dokladu s akcemi (zobrazit, stáhnout PDF/ISDOC) a vyhledávání dokladu podle objednávky, faktury nebo dobropisu.

## Aktéři a oprávnění
- **Admin / účetní** v sekci Účetnictví (sidebar: Dashboard, Firmy, Inzerce, Editace položek, Objednávky a faktury (aktivní), Uživatelé) – otevírá doklady, stahuje PDF/ISDOC, hledá doklady.
- Firma/uchazeč přístup nemá.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
1. **Okno dokladu / akce dokladu** (obr. 1, `ucet-doklady-okno-trim-v3.png`):
   - Pozadí je detail objednávky (ztmavený overlay), vlevo sidebar s aktivní položkou **Objednávky a faktury**.
   - Bílý modal vpravo nahoře nad detailem: titulek **„Doklad č. PF-203-01-2023-511“**, vpravo kulaté teal tlačítko ×.
   - Tři řádky s ikonami: **„Zobrazit“** (ikona okna/oka), **„Stáhnout ve formátu PDF“** (ikona dokumentu), **„Stáhnout ve formátu ISDOC“** (ikona kosočtverce/XML).
   - Podkladový detail objednávky (ztmavený, starší varianta layoutu): „Objednávka 7030120236…“, řádky Firma, IČO, Stát, Datum objednávky, Stav objednávky, Interní č. objednávky 15488796321; Souhrn objednávky (Členství VIP PLUS 7 999 Kč, 15 000 ActiBonů k členství 0 Kč, Cena bez DPH 7 999 Kč, Dph 21 % 1 679,79 Kč, Cena celkem 9 678,79 Kč); Platební údaje (Platební metoda „Proforma faktura - Bankovní převod“, Název účtu „Helas s.r.o.“, Variabilní symbol 190000096, Číslo účtu 2900480379/2010, SWIFT TATBCZPPXXX, IBAN SK1820100000002900480379); Doklady: Pro forma faktura č. PF-203-01-2023-511, Faktura - Daňový doklad č. VF-203-01-2023-2355, Opravný daňový doklad č. OD-203-01-2023-3.
2. **Hledání dokladu – prázdné** (obr. 2, `ucet-hledani-1-trim.png`):
   - Zatmavená obrazovka Účetnictví, přes ni velký bílý modal **„Doklad“** s kulatým teal × vpravo nahoře.
   - Nahoře široké vyhledávací pole s kurzorem (bez placeholderu), zbytek modalu prázdný (bílá plocha).
   - Za modalem prosvítá spodní stránkování výpisu (1/3, teal šipka vpravo).
3. **Hledání dokladu – výsledky** (obr. 3, `ucet-hledani-2-trim.png`):
   - Do pole zadán dotaz **„PF70301202351“**.
   - Pod polem seznam nalezených objednávek/dokladů (karty oddělené linkou):
     - `SK703012023365` 16.03.2021 - 15:22, firma **Vejmělek s.r.o, IČO 24569874**, řádky dokladů PF-203-01-2023-510, VF-203-01-2023-6985, OD-203-01-2023-3; vpravo zelený štítek **Zaplacená**.
     - `SK703012023695` 13.03.2021 - 16:28, firma **Helas s.r.o, IČO 45896547**, řádky PF-203-01-2023-511, VF-203-01-2023-2355, OD-203-01-2023-3; vpravo červený štítek **Nevrácená částka za dobropis** + zelený **Zaplacená**.
   - Modaly hledání nemají vlastní akční tlačítko (kromě ×); výsledky jsou pravděpodobně klikací (na screenshotu nezvýrazněné).

## Uživatelský průběh (kroky)
1. **Vstup z detailu objednávky:** v sekci **Doklady** admin klikne na odkaz konkrétního dokladu (např. „Pro forma faktura č. PF-203-01-2023-511“) → otevře se modal **„Doklad č. <číslo>“** s akcemi.
2. V modalu dokladu admin zvolí:
   - **Zobrazit** → zobrazí náhled dokladu (bez detailu na screenshotu).
   - **Stáhnout ve formátu PDF** → stáhne PDF.
   - **Stáhnout ve formátu ISDOC** → stáhne ISDOC.
   - **×** → zavře modal.
3. **Vstup přes hledání:** admin v Účetnictví (pole „Doklad“, placeholder „Objednávka, faktura, dobropis atp.“) případně přímo otevře modal **Doklad** → zadá dotaz (číslo objednávky, faktury nebo dobropisu) → systém průběžně zobrazí seznam nalezených objednávek s jejich doklady a stavovými štítky.
4. Klik na nalezený záznam → otevře detail objednávky / doklad (z obrazovky není jednoznačné, na co klik vede).
5. Z okna dokladu lze dále přejít k akcím **převystavení / dobropis** (viz Převystavení a dobropis – otevírají se z okna Doklady tlačítkem Možnosti).

## Formuláře, pole a tabulky
- **Modal Doklad č. …**: položky menu Zobrazit / Stáhnout ve formátu PDF / Stáhnout ve formátu ISDOC.
- **Hledání dokladu**: jedno textové vyhledávací pole (bez placeholderu v modalu; v hlavním výpisu je label „Doklad“ s placeholderem „Objednávka, faktura, dobropis atp.“).
- **Výsledková karta**: číslo objednávky (SK/CZ prefix, teal), datum a čas, firma + IČO, seznam čísel dokladů (PF, VF, OD), stavové štítky (Zaplacená, Nevrácená částka za dobropis).
- **Sekce Doklady v detailu objednávky**: řádky typu „Pro forma faktura č. PF-…“, „Faktura - Daňový doklad č. VF-…“ (se štítkem Originál / Převystavená 1 / Převystavená 2), „Opravný daňový doklad č. OD-…“, „Pro forma faktura 40825215697“.

## Pravidla a validace
- Typy dokladů: **PF** = proforma faktura, **VF** = faktura (daňový doklad), **OD** = opravný daňový doklad / dobropis.
- Hledání funguje podle objednávky, faktury nebo dobropisu (fulltext/prefix na číslo).
- Doklady se otevírají z detailu objednávky nebo přes hledání dokladu.
- Akce převystavení/dobropis se otevírají z okna Doklady tlačítkem **Možnosti** (viz Převystavení a dobropis).
- Text tvrdí „Výsledek: nalezené doklady s částkami a stavem“, ale screenshot výsledků částky neobsahuje (jen čísla dokladů a stavové štítky).

## Navigace a vazby
- Vstup: **Objednávky – Výpis a filtry** (vyhledávání „Doklad“ / detail objednávky – sekce Doklady), detail objednávky (Objednávky – Stavy).
- Z modalu dokladu: Zobrazit / PDF / ISDOC.
- Související stránky: **Objednávky – Výpis a filtry**, **Převystavení a dobropis**, **Výběr existujícího účtu**.
- Akce Možnosti → Převystavení a dobropis.

## Data a entity
- **Doklady**: číslo (PF-203-01-2023-511, VF-203-01-2023-2355, OD-203-01-2023-3, Pro forma faktura 40825215697), typ (proforma faktura, faktura – daňový doklad, opravný daňový doklad/dobropis), formáty výstupu PDF a ISDOC.
- **Objednávka**: číslo (SK703012023365, SK703012023695, 7030120236…, CZ2030120234897), datum, firma, IČO, stav (Zaplacená, Nevrácená částka za dobropis), interní číslo, souhrn, platební údaje.
- **Firma**: název, IČO; **Platební údaje**: variabilní symbol, číslo účtu, SWIFT, IBAN, název účtu.

## Obrázky (co na nich skutečně je)
1. **Okno dokladů** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-doklady-okno-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-doklady-okno-trim-v3.png
   - Modal „Doklad č. PF-203-01-2023-511“ s akcemi Zobrazit, Stáhnout ve formátu PDF, Stáhnout ve formátu ISDOC nad ztmaveným detailem objednávky se sekcemi Souhrn objednávky, Platební údaje a Doklady. **Rozchází se s textem**: text popisuje „seznam dokladů s číslem, datem, částkou a stavem“, screenshot je akční menu jednoho dokladu (seznam je v podkladovém detailu).
2. **Hledání dokladu – prázdné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-hledani-1-trim.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-hledani-1-trim.png
   - Modal „Doklad“ s prázdným vyhledávacím polem a prázdnou plochou, ztmavený admin nad ním. Potvrzuje text.
3. **Hledání dokladu – výsledky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-hledani-2-trim.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-hledani-2-trim.png
   - Dotaz „PF70301202351“, dvě výsledkové karty (SK703012023365 Vejmělek s.r.o; SK703012023695 Helas s.r.o) s čísly PF/VF/OD a štítky Zaplacená / Nevrácená částka za dobropis. Potvrzuje vyhledávání; **rozchází se** v absenci částek (text slibuje „částkami a stavem“).

## Rozpory a otevřené otázky
- Text „Okno dokladů: seznam dokladů s číslem, datem, částkou a stavem; odsud se otevírá detail dokladu a akce (převystavení, dobropis)“ vs. screenshot 1 = akční menu jednoho dokladu (Zobrazit/PDF/ISDOC) a žádný seznam s datem/částkou uvnitř modalu.
- Text u hledání slibuje výsledky „s částkami a stavem“; screenshot výsledků nemá částky.
- Screenshoty jsou ze starší iterace (2026-11): sidebar bez „Účetnictví“ a bez „Tikety/Promokody/Nastavení“, položka „Uživatelé“; detail objednávky v pozadí má jiné uspořádání (Firma/IČO/Stát místo Fakturační údaje) než novější screenshoty na stránce Objednávky – Stavy.
- Chybí popis, co dělá „Zobrazit“ (náhled v modalu vs. nový tab) a zda se PDF/ISDOC generuje na serveru.
- Není popsáno, na co vede klik na výsledek hledání a jak se chová prázdný výsledek.
- Číslo objednávky v pozadí screenshotu 1 je oříznuté (`7030120236…`).

## Poznámka pro krokovou vizualizaci
- `Detail objednávky → Sekce Doklady → Klik doklad (PF/VF/OD)` → `Modal „Doklad č. …“` → větve `Zobrazit`, `Stáhnout PDF`, `Stáhnout ISDOC`, `× zavřít`.
- `Účetnictví → Hledání Doklad (pole / modal „Doklad“) → Zadání dotazu → Prázdný stav` → `Seznam výsledků (objednávka+firma+PF/VF/OD+stav)` → `Klik výsledek → Detail objednávky / doklad`.
- Napojení `Možnosti → Převystavení a dobropis`.

## Tooling potřeba v Atrium
- Model dokumentů (typ PF/VF/OD, číslo, vazba na objednávku, stavový štítek, formáty PDF/ISDOC) a jejich otevírání z detailu objednávky.
- Vyhledávací modal s live výsledky (karty objednávek s dokumenty a badge) a prázdným stavem.
- Akční modal dokumentu (Zobrazit / PDF / ISDOC) a návaznost na převystavení/dobropis.
