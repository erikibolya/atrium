# Státy – Fakturační údaje

- **ID:** `admin/nastaveni-O0t/staty-fakturacni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-fakturacni-udaje
- **Důvěryhodnost:** střední – 10 screenshotů pokrývá OSS vypnutí, přidání fakturačních údajů (chyby, potvrzení, výsledek) i úpravu s více DIČ/městy a OSS; v recap modalu je změněné město „Praha 6 - Dejvice“, které se ale v předchozím formuláři nevyskytuje, a screenshot #2 nemá viditelné potvrzovací tlačítko.

## Shrnutí
Nastavení **fakturačních údajů ActiUnit pro daný stát** – jaké údaje (firma, adresa, IČO, DIČ, města) se používají na fakturách. Otevírá se z detailu státu u sekce **Fakturační údaje ActiUnit**. Obsahuje načtení firmy z rejstříku podle IČO, validace (neexistující firma, špatný formát IČO), potvrzení a úpravu údajů včetně přepínače **Fakturace v režimu OSS (Slovenská DPH)** a možnosti více DIČ a více měst.

## Aktéři a oprávnění
- **Admin** v administraci (Detail státu → Fakturační údaje ActiUnit). Může přidat/upravit fakturační údaje, měnit DIČ a města, přepínat režim OSS.
- Firmy/uchazeči tuto obrazovku nevidí.

## Obrazovky a stavy
1. **Fakturace v režimu OSS – vypnutí** (obr. 1 `ns-st-fakt-01.png`):
   - Modal **„Fakturace v režimu OSS“** + teal ×; **„Opravdu si přejete vypnout tento režim ?“**, tučně **„Fakturace v režimu OSS“**.
   - Dole **„Ponechat“** (outline) a **„Vypnout“** (červeno-růžové).
2. **Přidat fakturační údaje – stát a IČO** (obr. 2 `ns-st-fakt-02.png`):
   - Modal **„Přidat fakturační údaje“** + ×; select **„Stát“** (`Česká Republika`); pole **„IČO“** (`27604977`) s tlačítkem ikony **obnovení (kruhové šipky)** načtení údajů firmy z rejstříku. Na screenshotu nejsou vidět žádná potvrzovací tlačítka (jen ikona obnovení spouští načtení).
3. **Přidat – firma nebyla nalezena** (obr. 3 `ns-st-fakt-05.png`):
   - Stejný modal, pod polem IČO (`27604977`) červená hláška **„Firma nebyla nalezena“**.
4. **Přidat – špatný formát IČO** (obr. 4 `ns-st-fakt-06.png`):
   - Stejný modal, pod polem IČO červená hláška **„Špatný formát IČO“**.
5. **Přidat – potvrzení** (obr. 5 `ns-st-fakt-07.png`):
   - Modal „Přidat fakturační údaje“ + ×; **„Opravdu si přejete přidat tyto fakturační údaje ?“**
   - Karta: **ACTIUNIT s.r.o.**, `Kaprova 42/14`, `110 00 Praha 1 - Staré Město`, `Česká Republika`, `IČO: 24736759`, `DIČ: CZ24736759`.
   - Dole **Zpět** / teal **Přidat**.
6. **Fakturační údaje přidány** (obr. 6 `ns-st-fakt-09.png`):
   - Modal „Přidat fakturační údaje“ + ×, zelené ✓, **„Tyto fakturační údaje byly přidány“**, rekapitulace ACTIUNIT s.r.o. / Kaprova 42/14 / 110 00 Praha 1 - Staré Město / Česká Republika / IČO: 24736759 / DIČ: CZ24736759, **Ok**.
7. **Úprava fakturačních údajů – režim OSS vypnut** (obr. 7 `ns-st-fakt-03.png`):
   - Modal **„Úprava fakturačních údajů“** + ×.
   - **Stát** (select `Česká Republika`), **IČO** (`27604977`) s ikonou obnovení.
   - **DIČ**: řádek `CZ` | `Neuvedeno` s ikonou editace (tužka).
   - **Název společnosti \***: `Google Czech Republic s.r.o.` (tužka).
   - **Ulice a číslo popisné/orientační \***: `Stroupežnického 3191/17` (tužka).
   - **Město \***: `Praha 5 - Smichov` (tužka).
   - **PSČ \***: `150 00` (tužka).
   - **Stát**: `Česká Republika` (readonly/bez tužky).
   - **„Fakturace v režimu OSS (Slovenská DPH)“** – toggle **vypnuto**.
   - Dole **Zrušit** / teal **Pokračovat**.
8. **Úprava fakturačních údajů – režim OSS zapnut** (obr. 8 `ns-st-fakt-04.png`):
   - Stejný formulář, toggle **OSS zapnutý** (teal).
   - **DIČ** má 2 řádky: `CZ` | `Neuvedeno` (tužka zešedlá) a `CZ` | `27604745` s **×** (odebrat).
   - **Město \*** má 2 řádky: `Praha 5 - Smíchov` (tužka zešedlá) a `Praha 5 - Radlice` s **×** (odebrat).
   - Ostatní pole stejná; dole Zrušit / Pokračovat.
9. **Úprava fakturačních údajů – potvrzení** (obr. 9 `ns-st-fakt-08.png`):
   - Modal „Úprava fakturačních údajů“ + ×; **„Opravdu si přejete upravit tyto údaje ?“**
   - Karta: **Google Czech Republic s.r.o.**, `Stroupežnického 3191/17`, `150 00` **`Praha 6 - Dejvice`** (magentově zvýrazněno), `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604797`.
   - Dole **Zrušit** / teal **Uložit**.
10. **Fakturační údaje upraveny** (obr. 10 `ns-st-fakt-10.png`):
    - Modal „Úprava fakturačních údajů“ + ×, zelené ✓, **„Fakturační údaje firmy byly úspěšně upraveny“**, **Ok**.

## Uživatelský průběh (kroky)
1. Admin v **Detailu státu** u sekce **Fakturační údaje ActiUnit** klikne na tužku → otevře se **Přidat fakturační údaje** (bez existujících údajů) nebo **Úprava fakturačních údajů**.
2. **Režim OSS**: admin přepne toggle Fakturace v režimu OSS → při vypínání se zobrazí potvrzení **„Opravdu si přejete vypnout tento režim ?“** s volbami **Ponechat** (zruší) / **Vypnout** (vypne).
3. **Přidání**: vybere **Stát** (Česká Republika), zadá **IČO** (`27604977`) a klikne na ikonu **obnovení** → systém načte údaje firmy z rejstříku.
   - Neexistující firma → **„Firma nebyla nalezena“**.
   - Neplatný formát → **„Špatný formát IČO“**.
   - Úspěch → potvrzení **„Opravdu si přejete přidat tyto fakturační údaje ?“** s rekapitulací firmy (ACTIUNIT s.r.o., adresa, IČO, DIČ) → **Přidat** (nebo Zpět) → **„Tyto fakturační údaje byly přidány“** + rekapitulace → **Ok**.
4. **Úprava**: modal **Úprava fakturačních údajů** → upraví pole tužkou (DIČ, Název společnosti, Ulice a číslo popisné/orientační, Město, PSČ), případně přepne **Fakturace v režimu OSS (Slovenská DPH)**:
   - Při zapnutém OSS lze přidávat další DIČ (řádek `CZ` + hodnota) a další města; další hodnoty se přidávají… (na screenshotu je vidět řádek s × pro odebrání; přidání nové hodnoty není na screenshotu zdokumentované).
   - **Pokračovat** → potvrzení **„Opravdu si přejete upravit tyto údaje ?“** s rekapitulací (změněná hodnota zvýrazněna magentově) → **Uložit** (nebo Zrušit) → **„Fakturační údaje firmy byly úspěšně upraveny“** → **Ok**.

## Formuláře, pole a tabulky
- Modal OSS: text + tlačítka Ponechat / Vypnout.
- Přidat fakturační údaje: **Stát** (select), **IČO** (text + tlačítko obnovení pro načtení z rejstříku).
- Úprava fakturačních údajů:
  - **Stát** (select), **IČO** (text + obnovení),
  - **DIČ** – řádky `CZ` | hodnota (`Neuvedeno`, `27604745`) s tužkou / ×,
  - **Název společnosti \*** – text + tužka,
  - **Ulice a číslo popisné/orientační \*** – text + tužka,
  - **Město \*** – řádky hodnot s tužkou / × (Praha 5 - Smíchov, Praha 5 - Radlice),
  - **PSČ \*** – text + tužka,
  - **Stát** – readonly text (Česká Republika),
  - **Fakturace v režimu OSS (Slovenská DPH)** – toggle,
  - tlačítka Zrušit / Pokračovat.
- Potvrzení: rekapitulace firmy (název, adresa, PSČ + město, země, IČO, DIČ) a tlačítka Zpět/Přidat nebo Zrušit/Uložit.
- Výsledek: ✓ hláška + Ok.

## Pravidla a validace
- IČO se ověřuje proti rejstříku: neexistující firma → „Firma nebyla nalezena“; neplatný formát → „Špatný formát IČO“.
- Tlačítko s ikonou obnovení načte údaje firmy z rejstříku (název, adresa, DIČ, atd.).
- Režim **Fakturace v režimu OSS (Slovenská DPH)** lze vypnout jen po potvrzení „Opravdu si přejete vypnout tento režim ?“ (Ponechat / Vypnout).
- Při zapnutém OSS lze evidovat **více DIČ** a **více měst** (další hodnoty s × pro odebrání).
- Přidání i úprava vyžadují potvrzení s rekapitulací; změněná hodnota je v potvrzení zvýrazněná (magentově).
- Výsledek úpravy: „Fakturační údaje firmy byly úspěšně upraveny“.

## Navigace a vazby
- Vstup: **Státy – Detail státu** → Fakturační údaje ActiUnit → tužka.
- Související stránky: Státy – Detail státu, Státy – Bankovní údaje, Státy – Formáty faktur, Státy – Sazby DPH.
- Výstup: návrat do detailu státu po Ok.

## Data a entity
- **Fakturační údaje ActiUnit (stát)**: stát, IČO, DIČ (více hodnot s kódem země CZ, včetně „Neuvedeno“), název společnosti, ulice a číslo popisné/orientační, město (více hodnot), PSČ, stát, příznak Fakturace v režimu OSS (Slovenská DPH).
- **Firma z rejstříku**: ACTIUNIT s.r.o. (Kaprova 42/14, 110 00 Praha 1 - Staré Město, IČO 24736759, DIČ CZ24736759), Google Czech Republic s.r.o. (Stroupežnického 3191/17, IČO 27604977, DIČ CZ27604797/27604745).

## Obrázky (co na nich skutečně je)
1. **#1 Fakturace v režimu OSS – vypnutí** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-fakt-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-01.png
   - „Opravdu si přejete vypnout tento režim ?“, Fakturace v režimu OSS, Ponechat / Vypnout (červeno-růžové). Potvrzuje text.
2. **#2 Přidat fakturační údaje – stát a IČO** – `.../2026-11/ns-st-fakt-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-02.png
   - Stát Česká Republika, IČO 27604977 + ikona obnovení, bez viditelných tlačítek. Potvrzuje text; **rozchází se** v absenci tlačítek (na ostatních modalech bývají Zpět/Pokračovat apod.).
3. **#3 Přidat fakturační údaje – firma nebyla nalezena** – `.../2026-11/ns-st-fakt-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-05.png
   - Červeně „Firma nebyla nalezena“ pod IČO. Potvrzuje text.
4. **#4 Přidat fakturační údaje – špatný formát IČO** – `.../2026-11/ns-st-fakt-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-06.png
   - Červeně „Špatný formát IČO“ pod IČO. Potvrzuje text.
5. **#5 Přidat fakturační údaje – potvrzení** – `.../2026-11/ns-st-fakt-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-07.png
   - „Opravdu si přejete přidat tyto fakturační údaje ?“, ACTIUNIT s.r.o., Kaprova 42/14, 110 00 Praha 1 - Staré Město, Česká Republika, IČO 24736759, DIČ CZ24736759, Zpět / Přidat. Potvrzuje text.
6. **#6 Fakturační údaje přidány** – `.../2026-11/ns-st-fakt-09.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-09.png
   - ✓ „Tyto fakturační údaje byly přidány“ + rekapitulace, Ok. Potvrzuje text.
7. **#7 Úprava fakturačních údajů – režim OSS vypnut** – `.../2026-11/ns-st-fakt-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-03.png
   - Formulář: Stát, IČO 27604977, DIČ CZ Neuvedeno, Google Czech Republic s.r.o., Stroupežnického 3191/17, Praha 5 - Smichov, 150 00, Česká Republika, OSS toggle vypnutý, Zrušit / Pokračovat. Potvrzuje text.
8. **#8 Úprava fakturačních údajů – režim OSS zapnut** – `.../2026-11/ns-st-fakt-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-04.png
   - OSS zapnutý, dvě DIČ (CZ Neuvedeno, CZ 27604745) a dvě města (Praha 5 - Smíchov, Praha 5 - Radlice) s ×. Potvrzuje text.
9. **#9 Úprava fakturačních údajů – potvrzení** – `.../2026-11/ns-st-fakt-08.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-08.png
   - „Opravdu si přejete upravit tyto údaje ?“, Google Czech Republic s.r.o., Stroupežnického 3191/17, 150 00 Praha 6 - Dejvice (magentově), Česká Republika, IČO 27604977, DIČ CZ27604797, Zrušit / Uložit. **Rozchází se** s #7/#8 (město Praha 6 - Dejvice se ve formuláři neobjevuje; DIČ je jiné než 27604745/Neuvedeno).
10. **#10 Fakturační údaje upraveny** – `.../2026-11/ns-st-fakt-10.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-fakt-10.png
    - ✓ „Fakturační údaje firmy byly úspěšně upraveny“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **#9 vs. #7/#8**: v potvrzení je město `Praha 6 - Dejvice` a DIČ `CZ27604797`, ale formulář ukazuje `Praha 5 - Smíchov` / `Praha 5 - Radlice` a DIČ `CZ Neuvedeno` / `CZ 27604745` – screenshoty jsou z různých běhů/mock dat.
- **#2 bez tlačítek**: modal „Přidat fakturační údaje“ nemá viditelné potvrzovací tlačítko (na rozdíl od jiných modalů); není jasné, zda akci spouští jen ikona obnovení.
- **#7/#8 popis „Přepínač Fakturace v režimu OSS (Slovenská DPH) je vypnutý/zapnutý“** sedí; na stránce Státy – Detail státu je ale OSS u ČR zobrazené jako zapnuté.
- Text: „s volbami Ponechat a Vypnout“ sedí; u OSS vypnutí není vysvětleno, co se stane s existujícími více DIČ/městy.
- Text u úpravy neříká, jak se přidává další DIČ/město (na screenshotu jen × pro odebrání).
- Nadpisy „Stát“ jsou ve formuláři dva (select nahoře + readonly pole dole) – není vysvětlen rozdíl.

## Poznámka pro krokovou vizualizaci
- `Detail státu → Fakturační údaje ActiUnit → tužka → [Přidat fakturační údaje: Stát + IČO → ikona obnovení → chyba „Firma nebyla nalezena“ / „Špatný formát IČO“ | potvrzení „Opravdu si přejete přidat tyto fakturační údaje ?“ → Přidat → „Tyto fakturační údaje byly přidány“ → Ok]`.
- `Úprava fakturačních údajů [(Stát, IČO, DIČ, Název společnosti*, Ulice*, Město*, PSČ*, Stát, OSS toggle)] → Pokračovat → Potvrzení „Opravdu si přejete upravit tyto údaje ?“ (rekapitulace, změny magentově) → Uložit → „Fakturační údaje firmy byly úspěšně upraveny“ → Ok`.
- `OSS toggle → vypnutí → Modal „Fakturace v režimu OSS“ (Opravdu si přejete vypnout tento režim?) → Ponechat | Vypnout`.
- `OSS zapnuto → více DIČ / více měst (řádky s ×)`.

## Tooling potřeba v Atrium
- Entita fakturačních údajů státu s vícero DIČ a městy, vazbou na rejstřík podle IČO (validace formátu a nalezení) a příznakem OSS.
- Formulář s inline editací polí (tužka) a dynamickým seznamem hodnot, potvrzovací modal s rekapitulací a zvýrazněním změn, modaly chyb a výsledků.
