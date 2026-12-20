# Měny – Výpis

- **ID:** `admin/nastaveni-O0t/meny-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-vypis
- **Důvěryhodnost:** vysoká – tři screenshoty (prázdný výpis, seznam s Českou korunou, rozcestník Nastavení) + text sedí. Screenshoty jsou výřezy obsahu (bez sidebaru/top baru). Drobný nesmysl v rozcestníku: položka Měny má popis „Název, Kód, SWIFT“ (zkopírováno z Bank).

## Shrnutí
**Měny** jsou číselník měn pro daný stát, otevírá se v **Nastavení → Měny**. Stránka ukazuje prázdný stav („Zatím zde není žádná měna“), stav s přidanou měnou (Česká koruna / CZK s červeným křížkem pro smazání) a rozcestník Nastavení se všemi položkami (Lokalizace, Státy, Banky, Měny, Měnové kurzy, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu). Tlačítko **+ Přidat měnu** zakládá měnu.

## Aktéři a oprávnění
- **Admin** v administraci → Nastavení → Měny (breadcrumb „Nastavení - Měny“). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři (firmy, uchazeči, nepřihlášení) do administrace nevstupují.

## Obrazovky a stavy
Screenshoty 1 a 2 jsou výřezy hlavního obsahu (bez top baru a sidebaru), na světle šedém pozadí:
1. **Prázdný výpis měn** (obr. 1, `meny-prazdno-content.png`):
   - Nahoře breadcrumb **„Nastavení - Měny“** („Nastavení“ teal, „- Měny“ tmavě tučně).
   - Velká bílá karta s jemným šedým rámečkem, uvnitř prázdno s centrovaným šedým textem **„Zatím zde není žádná měna“**.
   - Dole mimo kartu (pod oddělovací linkou) centrované teal tlačítko **„+ Přidat měnu“** (bílý text s ikonou plus).
2. **Výpis měn s přidanou měnou** (obr. 2, `meny-seznam-content.png`):
   - Stejný layout (breadcrumb „Nastavení - Měny“, bílá karta, dole „+ Přidat měnu“).
   - V kartě jeden řádek: vlevo název **„Česká koruna“** (tmavý text) a pod ním šedě kód **„CZK“**; vpravo červené/růžové **✕** (křížek pro smazání). Řádek oddělen linkou.
3. **Rozcestník Nastavení** (obr. 3, `nastaveni-prehled-content.png`):
   - Výřez bílé karty se svislým seznamem 8 dlaždic oddělených linkami; každá dlaždice má tučný nadpis (teal, nebo oranžový) a pod ním šedý popis:
     1. **Lokalizace** (teal) – „Čeština, Slovenština atp.“
     2. **Státy** (teal) – „API služby, DPH, Formát faktur, Platební metody, Fakturační údaje atp.“
     3. **Banky** (teal) – „Název, Kód, SWIFT“
     4. **Měny** (teal) – „Název, Kód, SWIFT“ (pravděpodobně copy chyba – měny mají kód, ne SWIFT)
     5. **Měnové kurzy** (teal) – „CZK vs EUR, CZK vs PLN atp.“
     6. **Smluvní dokumenty** (teal) – „Obchodní podmínky, Podmínky užívání atp“
     7. **Hostované služby (CRON)** (oranžově) – „Něco, Něco atp.“
     8. **Uživatelé ActiAdminu** (oranžově) – „Jméno, Email, Práva“

## Uživatelský průběh (kroky)
1. Admin otevře **Nastavení** (rozcestník) → vidí 8 položek → klikne na **Měny** → systém zobrazí výpis měn (prázdný stav „Zatím zde není žádná měna“).
2. Admin klikne **+ Přidat měnu** → otevře se modál **Měny** (viz **Měny – Přidání měny**) → výběrem řádku se měna přidá → ve výpisu se objeví řádek (např. Česká koruna / CZK).
3. Admin klikne na **červený křížek ✕** u měny → otevře se tok **Měny – Smazání měny** (potvrzení, případně chyba „Měnu nelze smazat, protože ji využívají některé státy“).
4. Z rozcestníku Nastavení lze obdobně otevřít **Měnové kurzy** (i ostatní položky: Lokalizace, Státy, Banky, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu).

## Formuláře, pole a tabulky
- **Seznam měn** – řádky: název (Česká koruna), kód (CZK), akce **✕** (smazat).
- **Tlačítko + Přidat měnu** (dole).
- **Rozcestník Nastavení** – dlaždice: nadpis + šedý popis (viz výše).

## Pravidla a validace
- Měny jsou číselník **pro daný stát** (text: „Číselník měn pro daný stát“; na screenshotech výpisu ale není vidět select státu jako u Bank – je vyfocen jen obsah).
- Prázdný stav hlásí „Zatím zde není žádná měna“.
- Měnu lze z výpisu smazat křížkem (na rozdíl od bank, kde je modál Možnosti).
- Otázka ze zadání: „databáze měn – možná tahat z API?“ (otevřený produktový dotaz).
- Oprávnění a duplicity nejsou specifikovány.

## Navigace a vazby
- Vstup: **Nastavení** (rozcestník) → **Měny**; breadcrumb „Nastavení - Měny“.
- Odtud:
  - **+ Přidat měnu** → **Měny – Přidání měny** (modál Měny).
  - **✕** u měny → **Měny – Smazání měny**.
  - **Rozcestník Nastavení** → Lokalizace, Státy, Banky, Měny, **Měnové kurzy**, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu.
- Související stránky: Měny – Přidání měny, Měny – Smazání měny, Měnové kurzy – Výpis.

## Data a entity
- **Měna** – název (Česká koruna), kód (CZK); vazba na stát (číselník pro daný stát).
- **Rozcestník Nastavení** – 8 modulů: Lokalizace, Státy, Banky, Měny, Měnové kurzy, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu.

## Obrázky (co na nich skutečně je)
1. **Měny – prázdný výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/meny-prazdno-content.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/meny-prazdno-content.png
   - Breadcrumb „Nastavení - Měny“, bílá karta s textem „Zatím zde není žádná měna“, dole teal „+ Přidat měnu“. Potvrzuje text (prázdný seznam, tlačítko Přidat měnu).
2. **Měny – seznam s Českou korunou** – `.../2026-11/meny-seznam-content.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/meny-seznam-content.png
   - Breadcrumb „Nastavení - Měny“, karta s řádkem „Česká koruna“ / „CZK“ a červeným ✕ vpravo, dole „+ Přidat měnu“. Potvrzuje text (přidaná Česká koruna CZK, křížek pro smazání).
3. **Nastavení – rozcestník** – `.../2026-11/nastaveni-prehled-content.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nastaveni-prehled-content.png
   - 8 dlaždic s názvy a popisy (Lokalizace, Státy, Banky, Měny, Měnové kurzy, Smluvní dokumenty, Hostované služby (CRON), Uživatelé ActiAdminu); první tři/fakticky prostřední teal, poslední dvě oranžové. Potvrzuje text (seznam položek); navíc přináší popisy, které text neuvádí (a u Měny chybný popis „Název, Kód, SWIFT“).
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/meny-vypis-contact.jpg`.

## Rozpory a otevřené otázky
- Screenshoty výpisu měn **nezachycují select státu**, i když text říká „číselník měn pro daný stát“ (na rozdíl od Bank – Výpis, kde select státu je). Není jasné, zda výpis měn je per stát, nebo globální.
- V rozcestníku má položka **Měny** popis **„Název, Kód, SWIFT“** – měny SWIFT nemají; pravděpodobně zkopírováno z Bank.
- Otevřený dotaz ze zadání: **databáze měn – možná tahat z API?**
- Chybí oprávnění, řazení, duplicity, chování při pokusu přidat již existující měnu.
- Screenshoty jsou oříznuté (bez top baru/sidebaru) – nelze ověřit, zda je sidebar stejný jako u Bank.

## Poznámka pro krokovou vizualizaci
- `Admin → Nastavení (rozcestník 8 dlaždic) → Klik Měny → Měny – Výpis`.
- `Měny – Výpis (prázdný: „Zatím zde není žádná měna“) → Klik + Přidat měnu → Měny – Přidání měny (modál Měny)`.
- `Měny – Přidání měny → Výběr měny → Výpis s řádkem Česká koruna / CZK`.
- `Výpis → Klik červený ✕ → Měny – Smazání měny (potvrzení / chyba „využívají některé státy“)`.
- `Nastavení rozcestník → Klik Měnové kurzy → Měnové kurzy – Výpis`.

## Tooling potřeba v Atrium
- Admin rozcestník Nastavení s dlaždicemi (nadpis + popis, teal/oranžové zvýraznění).
- Seznamová karta s prázdným stavem a řádky název + kód + inline akce ✕; spodní primární tlačítko „+ Přidat měnu“.
- Model měny vázaný na stát a vazby na přidání/smazání měny a Měnové kurzy.
