# Výpis účtu – Okna transakcí

- **ID:** `admin/ucetnictvi/vypis-uctu-okna-transakci`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/vypis-uctu-okna-transakci
- **Důvěryhodnost:** vysoká – 13 screenshotů pokrývá celý životní cyklus transakce (detail nespárované, hledání objednávky, ignorování, přiřazení včetně upozornění na neshodu částek, detail spárované, odchozí, ignorované, obnovení); text odpovídá obrazovkám, jen s drobnými nepřesnostmi v počtu polí a popiscích.

## Shrnutí
Modální okna otevíraná z **Výpisu účtu** – **Detail transakce**, **hledání objednávky**, **ignorování transakce**, **přiřazení platby k objednávce** (spárování) a **obnovení ignorované transakce**. Pokrývá nespárovanou, spárovanou, odchozí a ignorovanou transakci včetně potvrzovacích a výsledkových kroků.

## Aktéři a oprávnění
- **Admin / účetní** v sekci Účetnictví – otevírá detail transakce z Výpisu účtu, páruje platby s objednávkami, ignoruje a obnovuje transakce.
- Firma/odběratel nevidí; důsledkem spárování je označení objednávky jako zaplacené a spuštění služeb.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Všechny modaly: bílý modal na šedém pozadí, titulek **„Detail transakce“** vlevo, kulaté teal × vpravo nahoře, dole tlačítka (bílé sekundární / teal primární, případně coral pro destruktivní akci).

1. **Detail nespárované transakce** (obr. 1, `ucet-okna-nesp-okno-01.png`):
   - Tabulka label–hodnota: Číslo účtu `230-2546123654/0100`, Název účtu `Dobra firma`, Název banky `Creditas`, Částka `55 695 Kč`, Datum zaúčtování `16.03.2021 - 15:22`, Datum stažení `16.03.2021 - 15:22`, Typ pohybu `Okamžitá příchozí platba`, ID operace `2365214589745`, ID pokynu `5698471235684`, Variabilní symbol `4589653287`, Specifický symbol `25612136548`, Konstantní symbol `2561`, Reference plátce `2561`, Upřesnění `?????`, Zpráva pro příjem `?????`.
   - Patička: **Ignorovat** (bílé) a **Spárovat** (teal).
2. **Hledání objednávky – prázdné** (obr. 2, `ucet-okna-nesp-okno-02.png`):
   - Titulek zůstává „Detail transakce“, nahoře vyhledávací pole s placeholderem **„Č.objednávky, firma, ičo“**, prázdná plocha, dole **Zpět**.
3. **Hledání objednávky – výsledky** (obr. 3, `ucet-okna-nesp-okno-03.png`):
   - Do pole zadán dotaz (zobrazen je seznam výsledků): tři karty `CZ2030120234897`, `16.03.2021 - 15:22`, `Dobra firma s.r.o, IČO 24569874`, `55 695 Kč`; dole **Zpět**.
4. **Potvrzení ignorování** (obr. 4, `ucet-okna-nesp-okno-04.png`):
   - „Opravdu si přejete tuto transakci ignorovat ?“, magenta text **„Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnit“**.
   - Tlačítka **Zpět** (bílé) / **Ignorovat** (coral/červené).
5. **Transakce byla ignorována** (obr. 5, `ucet-okna-nesp-okno-07.png`):
   - Fajfka v kolečku, text **„Transakce byla úspěšně ignorována“**, tlačítko **Ok**.
6. **Přiřazení platby – souhrn** (obr. 6, `ucet-okna-nesp-okno-05.png`):
   - „Opravdu si přejete přiřadit platbu k této objednávce ?“, magenta **„Objednávka bude označena jako zaplacena a služby spuštěny“**.
   - Sekce **Objednávka**: Číslo objednávky `CZ2030120234897`, Firma `Dobra firma s.r.o`, IČO `24569874`, Částka `55 695 Kč` (modrá), Obsah `PREMIUM, 50 000 AB`.
   - Sekce **Transakce**: Číslo účtu, Název účtu, Název banky, Částka `55 695 Kč` (modrá), Datum zaúčtování, Datum stažení, Typ pohybu, ID operace, ID pokynu, Variabilní symbol, Specifický symbol, Konstantní symbol, Reference plátce, Upřesnění, Zpráva pro příjem.
   - Checkbox **„Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“**; patička **Zpět** / **Přiřadit** (teal).
7. **Přiřazení platby – upozornění** (obr. 7, `ucet-okna-nesp-okno-06.png`):
   - Nahoře oranžový alert pruh **„⚠ Částky nesouhlasí“**; stejné potvrzení, ale Objednávka Částka `55 695 Kč` (červeně) a Transakce Částka `15 262 Kč` (červeně); checkbox a Zpět / Přiřadit.
8. **Platba přiřazena** (obr. 8, `ucet-okna-nesp-okno-08.png`):
   - Fajfka, **„K této objednávce byla přiřazena platba“**, tučně `CZ2030120234897`, magenta **„Objednávka byla označena jako zaplacena a služby spuštěny“**; **Ok**.
9. **Detail spárované transakce** (obr. 9, `ucet-okna-spar-okno-01.png`):
   - Sekce **Objednávka**: Číslo objednávky `CZ2030120234897` (teal odkaz), Firma `Dobra firma s.r.o` (teal odkaz), IČO `24569874`, Částka `55 695 Kč`, Obsah `PREMIUM, 50 000 AB`.
   - Sekce **Transakce**: všechna pole jako v detailu; patička jen **Zavřít**.
10. **Detail odchozí transakce** (obr. 10, `ucet-okna-odch-okno-01.png`):
    - Bez sekce Objednávka; pole Číslo účtu, Částka, Datum zaúčtování, Datum stažení, Typ pohybu, ID operace, ID pokynu, Variabilní symbol, Specifický symbol, Konstantní symbol, Reference plátce, Upřesnění, Zpráva pro příjem (bez Název účtu / Název banky); patička **Zavřít**.
11. **Detail ignorované transakce** (obr. 11, `ucet-okna-ign-okno-01-v2.png`):
    - Stejný detail jako nespárovaná (včetně Název účtu, Název banky a všech polí), ale místo Ignorovat/Spárovat je jedno tlačítko **Obnovit** (bílé).
12. **Potvrzení obnovení transakce** (obr. 12, `ucet-okna-ign-okno-02-v2.png`):
    - „Opravdu si přejete obnovit tuto transakci ?“, magenta **„Transakce bude přesunuta do sekce "Nespárované"“**; tlačítka **Zpět** / **Obnovit** (teal).
13. **Transakce byla obnovena** (obr. 13, `ucet-okna-ign-okno-03-v2.png`):
    - Fajfka, **„Transakce byla úspěšně obnovena“**, tlačítko **Ok**.

## Uživatelský průběh (kroky)
### Nespárovaná transakce
1. Admin klikne ve Výpisu účtu na nespárovanou transakci → **Detail transakce** (pole + tlačítka Ignorovat / Spárovat).
2. **Ignorování:**
   1. Klik **Ignorovat** → potvrzení „Opravdu si přejete tuto transakci ignorovat ?“ s upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod (převod prostředků ActiUnit).
   2. **Zpět** → návrat do detailu; **Ignorovat** (coral) → transakce se přesune mezi ignorované → výsledek „Transakce byla úspěšně ignorována“ → **Ok** → zavření, transakce je v Ignorovaných.
3. **Párování:**
   1. Klik **Spárovat** → **Hledání objednávky** (pole „Č.objednávky, firma, ičo“ + Zpět).
   2. Admin zadá číslo objednávky / firmu / IČO → systém zobrazí seznam nalezených objednávek (číslo, datum, firma + IČO, částka).
   3. Admin klikne na objednávku → systém zobrazí **potvrzení přiřazení** „Opravdu si přejete přiřadit platbu k této objednávce?“ s údaji Objednávka + Transakce.
   4. Pokud částka transakce ≠ částka objednávky → nahoře oranžové upozornění **„Částky nesouhlasí“** a obě částky červeně (příklad 55 695 Kč vs. 15 262 Kč).
   5. Admin zaškrtne **„Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“** → **Přiřadit** (nebo Zpět).
   6. Systém přiřadí platbu → výsledek „K této objednávce byla přiřazena platba“ + číslo objednávky + „Objednávka byla označena jako zaplacena a služby spuštěny“ → **Ok**.
### Spárovaná transakce
4. Klik na spárovanou transakci → **Detail transakce** se sekcí Objednávka (klikací číslo objednávky a firma – teal odkazy) + Transakce → jen **Zavřít**.
### Odchozí transakce
5. Klik na odchozí transakci → **Detail transakce** bez objednávky (jen bankovní údaje) → **Zavřít**.
### Ignorovaná transakce
6. Klik na ignorovanou transakci → **Detail transakce** s tlačítkem **Obnovit**.
7. Klik **Obnovit** → potvrzení „Opravdu si přejete obnovit tuto transakci?“ + „Transakce bude přesunuta do sekce "Nespárované"“ → **Zpět** nebo **Obnovit** (teal).
8. Potvrzení → výsledek **„Transakce byla úspěšně obnovena“** → **Ok** → transakce je zpět v Nespárovaných.

## Formuláře, pole a tabulky
- **Detail transakce** (label–hodnota): Číslo účtu, Název účtu, Název banky (u nespárované/spárované/ignorované; odchozí je bez těchto dvou), Částka, Datum zaúčtování, Datum stažení, Typ pohybu, ID operace, ID pokynu, Variabilní symbol, Specifický symbol, Konstantní symbol, Reference plátce, Upřesnění, Zpráva pro příjem.
- **Hledání objednávky**: input s placeholderem „Č.objednávky, firma, ičo“; výsledková karta: číslo objednávky, datum+čas, firma + IČO, částka; tlačítko Zpět.
- **Potvrzení přiřazení**: sekce Objednávka (Číslo objednávky, Firma, IČO, Částka, Obsah) a Transakce (všechna pole), checkbox potvrzení (povinný), tlačítka Zpět / Přiřadit.
- **Potvrzení ignorování/obnovení**: text otázky + varovná poznámka, tlačítka Zpět / Ignorovat (coral) nebo Zpět / Obnovit (teal).
- **Výsledkové modaly**: fajfka + text + Ok.

## Pravidla a validace
- **Ignorovat** lze jen transakce, které uživatel vrací nebo jde o převod prostředků ActiUnit (varování v potvrzení); ignorované lze kdykoli **Obnovit** a přesunout zpět do sekce Nespárované.
- **Spárování je nevratné** – checkbox „Potvrzuji, že jsem zkontroloval všechny údaje… (AKCE JE NEVRATNÁ)“ je podmínkou; tlačítko Přiřadit je na screenshotech vizuálně aktivní i bez zaškrtnutí (checkbox nezaškrtnutý a Přiřadit teal), validace tedy není na screenshotu vidět – text ji nezmiňuje.
- **Neshoda částek:** pokud částka transakce neodpovídá částce objednávky, zobrazí se oranžové upozornění „Částky nesouhlasí“ a částky červeně; přiřazení je i tak možné (částečná úhrada / jiná částka).
- **Důsledek spárování:** objednávka se označí jako zaplacená a služby se spustí.
- Ignorované transakce mají místo Ignorovat/Spárovat jen Obnovit; spárované a odchozí jen Zavřít.
- Není vysvětleno, co se stane s objednávkou při obnovení transakce (zda se zruší zaplacení) ani zda lze zrušit spárování.

## Navigace a vazby
- Vstup: **Výpis účtu – Transakce** (klik na kartu transakce v sekci Nespárované/Spárované/Odchozí/Ignorované).
- Po spárování se mění stav **Objednávky** (Zaplacená, viz Objednávky – Stavy).
- Související stránky: **Výpis účtu – Transakce**, **Objednávky – Stavy**.
- Klikací odkazy v detailu spárované transakce směřují na objednávku/firmu v adminu (bez detailu).

## Data a entity
- **Transakce**: číslo účtu, název účtu, název banky, částka, datum zaúčtování, datum stažení, typ pohybu, ID operace, ID pokynu, variabilní/specifický/konstantní symbol, reference plátce, upřesnění, zpráva pro příjem; stav (nespárovaná/spárovaná/ignorovaná/odchozí).
- **Objednávka**: číslo (CZ2030120234897), firma, IČO, částka, obsah (PREMIUM, 50 000 AB), stav po přiřazení (zaplacená, služby spuštěny).
- **Akce**: Ignorovat, Obnovit, Spárovat/Přiřadit.

## Obrázky (co na nich skutečně je)
1. **Detail nespárované transakce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-01.png
   - Detail transakce se všemi 15 řádky, tlačítka Ignorovat / Spárovat. Potvrzuje text.
2. **Hledání objednávky – prázdné** – `.../2026-11/ucet-okna-nesp-okno-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-02.png
   - Pole „Č.objednávky, firma, ičo“, prázdné, tlačítko Zpět. Potvrzuje text.
3. **Hledání objednávky – výsledky** – `.../2026-11/ucet-okna-nesp-okno-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-03.png
   - Tři karty CZ2030120234897, 16.03.2021 - 15:22, Dobra firma s.r.o, IČO 24569874, 55 695 Kč, Zpět. Potvrzuje text (seznam nalezených objednávek s částkou).
4. **Potvrzení ignorování transakce** – `.../2026-11/ucet-okna-nesp-okno-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-04.png
   - „Opravdu si přejete tuto transakci ignorovat ?“, upozornění „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnit“, Zpět / Ignorovat (coral). Potvrzuje text.
5. **Transakce byla ignorována** – `.../2026-11/ucet-okna-nesp-okno-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-07.png
   - Fajfka, „Transakce byla úspěšně ignorována“, Ok. Potvrzuje text.
6. **Přiřazení platby – souhrn** – `.../2026-11/ucet-okna-nesp-okno-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-05.png
   - Potvrzení „Opravdu si přejete přiřadit platbu k této objednávce ?“, info „Objednávka bude označena jako zaplacena a služby spuštěny“, sekce Objednávka (CZ2030120234897, Dobra firma s.r.o, 24569874, 55 695 Kč, PREMIUM 50 000 AB), Transakce (stejná pole, částka 55 695 Kč modrá), checkbox „…(AKCE JE NEVRATNÁ)“, Zpět / Přiřadit. Potvrzuje text.
7. **Přiřazení platby – upozornění** – `.../2026-11/ucet-okna-nesp-okno-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-06.png
   - Oranžový alert „⚠ Částky nesouhlasí“, objednávka 55 695 Kč (červeně) vs. transakce 15 262 Kč (červeně), checkbox, Zpět / Přiřadit. Potvrzuje text (oranžové upozornění, jiná částka transakce).
8. **Platba přiřazena** – `.../2026-11/ucet-okna-nesp-okno-08.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-08.png
   - „K této objednávce byla přiřazena platba“, CZ2030120234897, „Objednávka byla označena jako zaplacena a služby spuštěny“, Ok. Potvrzuje text.
9. **Detail spárované transakce** – `.../2026-11/ucet-okna-spar-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-spar-okno-01.png
   - Sekce Objednávka (číslo a firma jako teal odkazy, IČO, částka, obsah) + Transakce, tlačítko Zavřít. Potvrzuje text.
10. **Detail odchozí transakce** – `.../2026-11/ucet-okna-odch-okno-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-odch-okno-01.png
    - Pole bez objednávky, bez Název účtu/Banky, tlačítko Zavřít. Potvrzuje text.
11. **Detail ignorované transakce** – `.../2026-12/ucet-okna-ign-okno-01-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-okna-ign-okno-01-v2.png
    - Detail transakce s tlačítkem Obnovit. Potvrzuje text.
12. **Potvrzení obnovení transakce** – `.../2026-12/ucet-okna-ign-okno-02-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-okna-ign-okno-02-v2.png
    - „Opravdu si přejete obnovit tuto transakci ?“, „Transakce bude přesunuta do sekce "Nespárované"“, Zpět / Obnovit. Potvrzuje text.
13. **Transakce byla obnovena** – `.../2026-12/ucet-okna-ign-okno-03-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-okna-ign-okno-03-v2.png
    - „Transakce byla úspěšně obnovena“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text u detailu uvádí méně polí, než je na screenshotu (chybí ID operace, ID pokynu, Reference plátce, Upřesnění, Zpráva pro příjem).
- Text: „Přiřazení platby … potvrzení a tlačítka Zpět a Přiřadit“ – checkbox s nevratností je na screenshotu nezaškrtnutý, ale tlačítko Přiřadit je vizuálně aktivní; není jasné, zda je checkbox opravdu blokující validace.
- Text: „Výsledek: … a informace, že objednávka byla označena jako zaplacena a služby spuštěny“ – odpovídá.
- Všech 13 screenshotů používá stejná mock data (55 695 Kč, CZ2030120234897, Dobra firma, Creditas) bez ohledu na režim; u odchozí transakce je „Typ pohybu“ stále „Okamžitá příchozí platba“ – zjevně mock.
- Text „Ignorování transakce … upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“ – screenshot říká „které vracíte nebo se jedná o převod prostředků ActiUnit“ (jiná formulace).
- Některé screenshoty jsou z 2026-11 a ignorované z 2026-12 (v2) – drobná změna designu (tlačítko Obnovit).
- Chybí informace o tom, zda lze spárování zrušit, a co se stane s objednávkou po obnovení transakce.

## Poznámka pro krokovou vizualizaci
- `Výpis účtu → Klik nespárovaná transakce → Detail transakce (Ignorovat | Spárovat)`:
  - `Ignorovat → Potvrzení ignorování (varování ActiUnit) → Zpět | Ignorovat → Výsledek „Transakce byla úspěšně ignorována“ → Ok → Ignorované`.
  - `Spárovat → Hledání objednávky (prázdné) → Zadání dotazu → Výsledky (karty objednávek) → Klik objednávka → Potvrzení přiřazení` → `částky souhlasí` / `částky nesouhlasí (alert Částky nesouhlasí)` → `Zaškrtnout checkbox nevratnosti → Přiřadit → Výsledek „K této objednávce byla přiřazena platba“ → Ok → Spárované`.
- `Klik spárovaná transakce → Detail (Objednávka odkazy + Transakce) → Zavřít`.
- `Klik odchozí transakce → Detail (bez objednávky) → Zavřít`.
- `Klik ignorovaná transakce → Detail → Obnovit → Potvrzení obnovení (přesun do Nespárované) → Zpět | Obnovit → Výsledek „Transakce byla úspěšně obnovena“ → Ok → Nespárované`.

## Tooling potřeba v Atrium
- Model transakcí a stavového automatu nespárovaná ↔ spárovaná / ignorovaná (+ odchozí) s vazbou na objednávku.
- Vícekrokový flow: detail → vyhledání objednávky → souhrnné potvrzení (side-by-side objednávka vs. transakce, diff částek s alertem, checkbox nevratnosti) → výsledek.
- Modaly s destruktivní (coral) vs. primární (teal) akcí, success výsledky, varovné pruhy.
- Validace částek a důsledek spárování (objednávka → Zaplacená, spuštění služeb).
