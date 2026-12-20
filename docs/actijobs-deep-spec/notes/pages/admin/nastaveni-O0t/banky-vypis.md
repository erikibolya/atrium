# Banky – Výpis

- **ID:** `admin/nastaveni-O0t/banky-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-vypis
- **Důvěryhodnost:** vysoká – tři screenshoty (prázdný výpis, seznam, menu Možnosti) + text sedí. Menší nejasnost: text říká, že menu Možnosti se otevírá kliknutím na řádek, ale screenshot seznamu má u řádků chevron „>“; samotné otevření menu není vyfocené v kontextu řádku.

## Shrnutí
**Banky** tvoří číselník bank pro jednotlivé státy. Otevírá se v **Nastavení → Banky**. Uživatel nejprve vybere stát (select s vlajkou), pod ním vidí seznam bank daného státu (název, kód, SWIFT) nebo prázdný stav. Tlačítkem **Přidat položku** zakládá novou banku; kliknutím na řádek banky se otevře menu **Možnosti** s akcemi **Upravit** a **Smazat**.

## Aktéři a oprávnění
- **Admin** v administraci (sidebar s aktivní položkou **Nastavení**, breadcrumb „Nastavení - Banky“). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři (firmy, uchazeči, nepřihlášení) do administrace nevstupují; číselník bank slouží pro fakturační/bankovní údaje (návaznost mimo tuto stránku).

## Obrazovky a stavy
Společný layout (obr. 1 a 2, plné screenshoty aplikace):
- **Top bar** (bílý, spodní linka): vlevo teal text **„Logo napis“** (placeholder loga), vpravo teal odkazy **„Oznámení“** a **„Odhlášení“**.
- **Levý sidebar** (bílý): položky **Dashboard** (oranžový text), **Tikety**, **Firmy**, **Inzerce**, **Promo kódy**, **Editace položek**, **Nastavení** (aktivní – celá šířka bloku teal, bílý text). Ostatní položky teal text.
- **Hlavní obsah** na světle šedém pozadí: breadcrumb **„Nastavení - Banky“** („Nastavení“ teal, „- Banky“ tmavě tučně). Pod ním bílá karta s jemným rámečkem.
- **Dole mimo kartu:** centrované teal tlačítko **„+ Přidat položku“** (bílý text, ikona plus).

1. **Prázdný výpis** (obr. 1, `banky-prazdno.png`):
   - V horní části karty select/řádek státu: ikona české vlajky, text **„Česká Republika“**, vpravo šipka dolů (chevron). Odděleno linkou.
   - Tělo karty prázdné, uprostřed šedý text **„Zatím zde není žádná banka“**.
   - Dole tlačítko **+ Přidat položku**.
2. **Seznam bank** (obr. 2, `banky-seznam.png`):
   - Stejná obrazovka, select státu „Česká Republika“.
   - V kartě 4 řádky oddělené linkami: vlevo **název banky teal tučně** a pod ním šedě **„kód, SWIFT“**, vpravo teal chevron **„>“**:
     1. **Air Bank** – `3030, AIRACZPP`
     2. **Creditas** – `2250, CTASCZ22`
     3. **Česká spořitelna** – `0800, GIBACZPX`
     4. **ČSOB** – `0300, CEKOCZPP`
   - Dole tlačítko **+ Přidat položku**.
3. **Menu Možnosti banky** (obr. 3, `banky-moznosti.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy, titulek **„Možnosti“** vlevo + teal **✕** vpravo nahoře, oddělené linkou.
   - Dva řádky oddělené linkou, každý s ikonou vlevo a textem:
     1. Ikona tužky/editace – **„Upravit“**
     2. Ikona koše – **„Smazat“**
   - Bez spodního tlačítka.

## Uživatelský průběh (kroky)
1. Admin otevře **Nastavení → Banky** (sidebar Nastavení → Banky) → systém zobrazí výpis s výběrem státu (výchozí Česká Republika) a bankami tohoto státu / prázdným stavem „Zatím zde není žádná banka“.
2. Admin změní **select státu** (vlajka + název + chevron) → seznam se přepne na banky zvoleného státu (chování odvozeno z titulku „číselník bank pro jednotlivé státy“; screenshot jen pro ČR).
3. Admin klikne na **řádek banky** (vpravo chevron „>“) → otevře se modál **Možnosti** s akcemi **Upravit** a **Smazat**.
4. Admin zvolí **Upravit** → otevře se **Banky – Úprava banky** (formulář s předvyplněnými údaji).
5. Admin zvolí **Smazat** → otevře se **Banky – Smazání banky** (potvrzení).
6. Admin klikne **✕** v menu Možnosti → zavření menu bez akce.
7. Admin klikne **+ Přidat položku** → otevře se **Banky – Přidání banky** (formulář Nová banka).

## Formuláře, pole a tabulky
- **Select státu**: vlajka + název („Česká Republika“) + šipka dolů. V ukázce jen ČR; ostatní možnosti nevyfocené.
- **Seznam bank** – řádky s: název banky (teal), kód + SWIFT („3030, AIRACZPP“), chevron „>“.
- **Tlačítko + Přidat položku** (dole).
- **Menu Možnosti**: položky **Upravit** (ikona tužky), **Smazat** (ikona koše).

## Pravidla a validace
- Banky jsou číselník **per stát** (výběr státu filtruje seznam).
- Prázdný stav hlásí „Zatím zde není žádná banka“.
- Akce nad bankou jsou jen **Upravit** a **Smazat** (žádné duplikování apod.).
- Otázka ze zadání: „databáze bank – možná tahat z nějakého API?“ (tj. zda banky načítat z externího API – otevřený produktový dotaz, nikoli potvrzené chování).
- Oprávnění/validace nejsou specifikovány.

## Navigace a vazby
- Vstup: **Nastavení → Banky** (sidebar **Nastavení**; rozcestník Nastavení → Banky – položka „Banky / Název, Kód, SWIFT“).
- Odtud:
  - **+ Přidat položku** → **Banky – Přidání banky**.
  - **Možnosti → Upravit** → **Banky – Úprava banky**.
  - **Možnosti → Smazat** → **Banky – Smazání banky**.
- Související stránky: Banky – Přidání banky, Banky – Úprava banky, Banky – Smazání banky.
- Top bar: Oznámení, Odhlášení; sidebar: Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Editace položek, Nastavení.

## Data a entity
- **Stát** – výběr (Česká Republika) s vlajkou.
- **Banka** – název (Air Bank, Creditas, Česká spořitelna, ČSOB), kód (3030, 2250, 0800, 0300), SWIFT (AIRACZPP, CTASCZ22, GIBACZPX, CEKOCZPP), vazba na stát.

## Obrázky (co na nich skutečně je)
1. **Banky – prázdný výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/banky-prazdno.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-prazdno.png
   - Plná obrazovka adminu: top bar „Logo napis / Oznámení / Odhlášení“, sidebar (Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Editace položek, Nastavení aktivní), breadcrumb „Nastavení - Banky“, select „Česká Republika“ s vlajkou, prázdná karta s textem „Zatím zde není žádná banka“, dole tlačítko „+ Přidat položku“. Potvrzuje text.
2. **Banky – seznam** – `.../2026-11/banky-seznam.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-seznam.png
   - Stejná obrazovka, v kartě 4 banky: Air Bank (3030, AIRACZPP), Creditas (2250, CTASCZ22), Česká spořitelna (0800, GIBACZPX), ČSOB (0300, CEKOCZPP), každá s chevronem „>“ vpravo, dole „+ Přidat položku“. Potvrzuje text.
3. **Možnosti banky** – `.../2026-11/banky-moznosti.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-moznosti.png
   - Modál „Možnosti“ s teal ✕, řádky „Upravit“ (ikona tužky) a „Smazat“ (ikona koše). Potvrzuje text (akce Upravit a Smazat).
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/banky-vypis-contact.jpg`.

## Rozpory a otevřené otázky
- Text: „menu Možnosti … Otevírá se kliknutím na řádek banky“ – screenshot seznamu má u řádků chevron „>“, samotné menu nad konkrétní bankou není vyfoceno (nelze potvrdit, zda se otevírá klikem kamkoli na řádek).
- Select státu: nejsou vyfocené ostatní státy ani chování při jejich změně.
- Otevřený dotaz ze zadání: **databáze bank – možná tahat z nějakého API?** (zdroj číselníku není rozhodnutý).
- Chybí informace o oprávněních, stránkování, řazení či duplicitách bank.
- „Logo napis“ je zjevně placeholder v hlavičce.

## Poznámka pro krokovou vizualizaci
- `Admin → Sidebar Nastavení → Banky (výpis; select státu Česká Republika)`.
- `Prázdný stav („Zatím zde není žádná banka“) → Klik + Přidat položku → Banky – Přidání banky`.
- `Seznam bank (Air Bank, Creditas, Česká spořitelna, ČSOB) → Klik řádek banky → Modál Možnosti`.
- `Možnosti → Upravit → Banky – Úprava banky`; `Možnosti → Smazat → Banky – Smazání banky`; `Možnosti → ✕ → zavřeno`.
- `Select státu → Přepnutí seznamu bank daného státu`.

## Tooling potřeba v Atrium
- Admin layout (top bar, levý sidebar s aktivní položkou, breadcrumb) a model obrazovky číselníku vázaného na stát (select s vlajkou).
- Seznamová karta s prázdným stavem, řádky s názvem + kódem + SWIFT a kontextové menu (modál Možnosti).
- Vazby na přidání/úpravu/smazání banky a evidence otevřeného produktového dotazu (externí API pro banky).
