# Promokódy – Výpis

- **ID:** `admin/promokody/promokody-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-vypis
- **Důvěryhodnost:** střední – text dobře popisuje kartu kódu i ovládání, ale oba screenshoty (Aktivní i Ukončené) jsou prakticky identické mocky: záložky hlásí „Aktivní (4) / Ukončené (4)“, seznam má 6 karet, obě sady karet jsou stejné a první karta s 20 % má štítek „ActiBony“; screenshoty jsou starší (2018 data, staré menu).

## Shrnutí
Přehled **promokódů v administraci** (sekce Promo kody). Kódy jsou rozdělené na **Aktivní** a **Ukončené** (záložky s počty), seznam lze filtrovat podle země a omezit zaškrtávací volbou **„Pouze pro specifické firmy“**. Nový kód se vytváří tlačítkem **„Vytvořit kód“**. Karta kódu ukazuje kód, platnost od–do, hodnotu (sleva % nebo ActiBony), podmínku a typ (Sleva / ActiBony / Na míru, případně firmu).

## Aktéři a oprávnění
- **Admin** v administraci (sidebar s aktivní položkou Promo kody) – prohlíží a filtruje promokódy, zakládá nové kódy.
- Firmy/uchazeči přístup do adminu nemají; promokódy uplatňují v nákupním procesu (mimo tuto stránku).
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
1. **Aktivní** (obr. 1, `promo-vypis-aktivni5.png`):
   - Vlevo admin sidebar: **Dashboard, Firmy, Inzerce, Editace položek, Uživatelé, Promo kody** (aktivní teal pruh); nahoře „Logo napis“, vpravo **Oznámení**, **Odhlášení**. (Starší verze menu – bez Tikety/Účetnictví/Nastavení.)
   - V hlavní kartě nahoře dvě záložky: **„Aktivní (4)“** (aktivní, teal rámeček) a **„Ukončené (4)“**.
   - Pod nimi řádek: select **„Všechny země“** s šipkou dolů a vpravo teal tlačítko **„＋ Vytvořit kód“**.
   - Pod kartou checkbox **„Pouze pro specifické firmy“** (nezaškrtnutý).
   - Seznam 6 karet (bílá karta, oddělené linkou): kód teal nahoře, řádky s ikonami – kalendář (platnost `26.11.2018 08:25 - 26.12.2018 08:25`), procenta/štítek (hodnota), košík (podmínka); vpravo typový štítek:
     1. `SKPROMO3000` – 20 % – „Jakýkoliv nákup“ – štítek **ActiBony** (teal) [nesouhlasí: 20 % je sleva].
     2. `CZROBEX4000` – 10 000 AB – „Balíček 18 000 AB“ – štítek **ActiBony**.
     3. `SKPROMO5000` – 10 000 AB – „Nepodmíněný“ – štítek **ActiBony**.
     4. `SKPROMO3000` – 20 % – „Jakýkoliv nákup“ – štítek **Sleva** (tmavý/černý).
     5. `CZROBEX4000` – 20 % – „Balíček 18 000 AB“ – štítek **Sleva** (tmavý).
     6. `SKPROMO5000` – „PREMIUM, 500 000 AB“ – „350 000 Kč“ – štítky **Robex s.r.o** (šedý) + **Na míru** (růžový/magenta).
2. **Ukončené** (obr. 2, `promo-vypis-ukoncene6.png`):
   - Stejná obrazovka, aktivní záložka **„Ukončené (4)“**; pod ní zcela shodný seznam 6 karet jako u Aktivních (mock).

## Uživatelský průběh (kroky)
1. Admin otevře **Promo kody** v sidebaru → systém zobrazí výchozí záložku **Aktivní** se seznamem kódů a počtem.
2. Admin přepne záložku **Aktivní ↔ Ukončené** → systém zobrazí kódy s odpovídající platností (ukončené = skončila platnost).
3. Admin rozbalí select **Všechny země** → vybere zemi → seznam se filtruje podle země.
4. Admin zaškrtne **„Pouze pro specifické firmy“** → seznam zobrazí jen kódy určené konkrétním firmám.
5. Admin klikne na kartu/kód → otevře se **Detail kódu** (viz Promokódy – Detail kódu).
6. Admin klikne **„＋ Vytvořit kód“** → otevře se **Tvorba kódu** (viz Promokódy – Tvorba kódu).

## Formuláře, pole a tabulky
- Záložky **Aktivní (n)** / **Ukončené (n)** s počty.
- Select **Všechny země** (filtr země).
- Tlačítko **＋ Vytvořit kód**.
- Checkbox **Pouze pro specifické firmy**.
- Karta kódu: **kód** (teal nadpis), **platnost od–do** (datum+čas), **hodnota** (sleva v % nebo ActiBony, u Na míru balíček + cena), **podmínka** (Jakýkoliv nákup / Balíček 18 000 AB / Nepodmíněný), **typový štítek** (ActiBony / Sleva / Na míru), případně **označení firmy** (Robex s.r.o).

## Pravidla a validace
- Kódy se dělí na aktivní a ukončené podle platnosti (ukončené = skončila platnost).
- Filtr země a přepínač „Pouze pro specifické firmy“ zužují seznam.
- Typy kódu: **Sleva** (procentní sleva), **ActiBony** (počet AB), **Na míru** (vlastní kód s cenou a firmou; např. PREMIUM 500 000 AB / 350 000 Kč).
- Karta s 20 % je ve screenshotu jednou označena jako ActiBony a jednou jako Sleva (mock nekonzistence) – správně má být Sleva.
- Nový kód vzniká tlačítkem Vytvořit kód.

## Navigace a vazby
- Klik na kód → **Promokódy – Detail kódu**.
- Tlačítko **Vytvořit kód** → **Promokódy – Tvorba kódu**.
- Související stránky: Promokódy – Detail kódu, Promokódy – Tvorba kódu, dále Promokódy – Přidání firmy, Promokódy – Řady kódů, Promokódy – Potvrzovací okna.
- Sidebar: Dashboard, Firmy, Inzerce, Editace položek, Uživatelé, Promo kody.

## Data a entity
- **Promokód**: kód (SKPROMO3000, CZROBEX4000, SKPROMO5000), platnost od–do, hodnota (20 %, 10 000 AB, PREMIUM 500 000 AB, 350 000 Kč), podmínka (Jakýkoliv nákup, Balíček 18 000 AB, Nepodmíněný), typ (Sleva / ActiBony / Na míru), firma (Robex s.r.o u Na míru), země (filtr Všechny země), příznak specifická firma.
- **Čítače** aktivních a ukončených kódů v záložkách.

## Obrázky (co na nich skutečně je)
1. **Promokódy – aktivní** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/promo-vypis-aktivni5.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-vypis-aktivni5.png
   - Admin se sidebar „Promo kody“, záložky Aktivní (4) / Ukončené (4), select Všechny země, tlačítko ＋ Vytvořit kód, checkbox Pouze pro specifické firmy, 6 karet (3× ActiBony, 2× Sleva, 1× Na míru s Robex s.r.o). Potvrzuje text; **rozchází se** v počtech (4 vs. 6 karet) a v barvě/typu první karty (20 % + štítek ActiBony).
2. **Promokódy – ukončené** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/promo-vypis-ukoncene6.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-vypis-ukoncene6.png
   - Aktivní záložka Ukončené (4), ale seznam je identický se screenshotem Aktivní (stejné kódy, stejná data 26.11.–26.12.2018). **Rozchází se** s textem „kódy, kterým skončila platnost“ – mock nepřepíná obsah.

## Rozpory a otevřené otázky
- **Počty vs. karty:** záložky „Aktivní (4)“ a „Ukončené (4)“, ale zobrazeno je 6 karet; na obou screenshotech stejné.
- **Typová nekonzistence:** karta `SKPROMO3000` 20 % „Jakýkoliv nákup“ má štítek **ActiBony** (karta 1), zatímco stejná karta č. 4 má štítek **Sleva**. Karta 5 `CZROBEX4000` 20 % má štítek Sleva. Pravděpodobně mock chyba.
- Text: „Typ — štítek Sleva nebo ActiBony; u specifických firem označení firmy, u vlastních kódů Na míru s cenou (např. PREMIUM 500 000 AB / 350 000 Kč).“ – screenshot karty Na míru má hodnoty „PREMIUM, 500 000 AB“ a „350 000 Kč“ (čárka místo lomítka) + štítek Robex s.r.o + Na míru.
- Starší design (2026-11, rok 2018 v datech, sidebar bez Tikety/Účetnictví/Nastavení, „Promo kody“ bez diakritiky) vs. novější stránky Tvorba/Detail (2026-11 také, ale s jiným formulářem).
- Není popsáno, co dělá select země (jaké možnosti), ani zda existuje stránkování (na screenshotu není).
- Klikatelnost karty není na screenshotu vizuálně zvýrazněná (text říká „Otevírá se kliknutím na kód ve výpisu“).

## Poznámka pro krokovou vizualizaci
- `Admin → Sidebar Promo kody → Výpis promokódů (výchozí záložka Aktivní (4))`.
- `Přepnutí záložky Aktivní ↔ Ukončené (4)` → `Seznam podle platnosti`.
- `Select Všechny země → filtr země`; `Checkbox Pouze pro specifické firmy → jen firemní kódy`.
- `Klik karta kódu → Detail kódu`; `Klik ＋ Vytvořit kód → Tvorba kódu`.

## Tooling potřeba v Atrium
- Model promokódu (kód, typ Sleva/ActiBony/Na míru, hodnota, podmínka, platnost od–do, země, specifická firma) a stavu aktivní/ukončený.
- Seznamová obrazovka se záložkami + počty, filtrem země, checkboxem specifických firem a kartami s ikonami/štítky.
- Napojení na detail a tvorbu kódu + validace generovaného formátu (viz Řady kódů).
