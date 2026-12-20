# Detail inzerenta – Fakturační údaje

- **ID:** `admin/inzerenti-vap/detail-inzerenta-fakturacni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-fakturacni-udaje
- **Důvěryhodnost:** střední (text + 14 screenshotů/contact sheet; formuláře a potvrzení jsou čitelné, RAW data jen z contact sheetu; text sám přiznává chybějící diakritiku a rozdílný tvar potvrzení)

## Shrnutí
Tab **Fakturační údaje** v detailu inzerenta zobrazuje fakturační data firmy (z rejstříku i ručně upravená), stav jejich ověření (bankovním účtem / datovou schránkou) a akce v menu Možnosti: **Upravit**, **Přenačíst z rejstříku**, **RAW data**. Barevně rozlišuje data z rejstříku (černá), ruční úpravy (fialová) a čekající změny ke schválení (oranžová). Otevírá se z detailu inzerenta nebo z menu Možnosti.

## Aktéři a oprávnění
- **Admin** – prohlíží fakturační údaje, upravuje je (formulář + potvrzení), přenačítá z rejstříku, zobrazuje RAW JSON data z rejstříku.
- **Inzerent / firma** – vlastník fakturačních dat; ověření probíhá bankovním účtem nebo datovou schránkou.
- Ověření staví na datech z rejstříku (Aktualizováno z rejstříku s datem a časem).

## Obrazovky a stavy
### 1. Přehled – neověřeno – Obr. 1 (inzr-fakturace-neovereno.png)
- Header „Logo napis“, breadcrumb „Inzerenti · Detail inzerenta · Fakturační údaje“, „Oznámení Odhlášení“; levé menu Dashboard, Tikety, **Inzerenti**, Inzerce, Promo kódy, Editace položek, Nastavení.
- Karta firmy **„Google Czech Republic s.r.o.“**:
  - Horní metadata (ikona + label vlevo, hodnota vpravo): Stát působnosti (Česká Republika), Datum registrace (11.02.2022), Právní forma (Společnost s ručením omezeným), Typ firmy (i) – Živnostenský subjekt? – na screenshotu „Ziskový subjekt“, Stav ověření (i) – oranžový štítek **Neověřeno**.
  - Pruh „Aktualizováno z rejstříku 04.11.2023 - 15:35“ s ikonou hodin.
  - Pole (label nad hodnotou, oddělená linkami): Název firmy (Google Czech Republic s.r.o.), Ulice a číslo popisné/orientační (Stroupežnického 3191/17), Město (Praha 5 - Smíchov), PSČ (150 00), Stát (Česká Republika), IČO (27604977), DIČ (Neplátce DPH).
- Dole široké tlačítko **„… Možnosti“**.

### 2. Stavy ověření – Obr. 2–5
- **Nepodařilo se ověřit (Obr. 2)** – červený štítek **Nepodařilo se ověřit** (s ikonou), jinak stejná pole.
- **Ověřovací kód odeslán (Obr. 3)** – červený štítek Nepodařilo se ověřit + vedle tyrkysový štítek **Kod odeslán** (bez diakritiky).
- **Ověřeno bankovním účtem (Obr. 4)** – tyrkytový štítek **Ověřeno bankovním účtem**; přibývá řádek **Datum ověření** (11.02.2022); pod pruhem aktualizace je **legenda dat**: černý čtvereček „Data z rejstříku“, fialový „Manuálně upravená data“, oranžový „Čeká na schválení“. U města je původní černé „Praha 5 - Smíchov“ a pod ním fialově „Praha 5 - Radlice“; u DIČ je černé „Neplátce DPH“ a pod ním oranžově „CZ27604977“ (čeká na schválení).
- **Ověřeno datovou schránkou (Obr. 5)** – tyrkysový štítek **Ověřeno datovou schránkou** + Datum ověření; bez barevných úprav.

### 3. Legenda dat
- Černá – data z rejstříku.
- Fialová – manuálně upravená data.
- Oranžová – čeká na schválení.

### 4. Možnosti – Obr. 6 (inzr-fakturace-menu.png)
- Modal „Možnosti“ s X: **Upravit** (ikona tužka), **Přenačíst z rejstříku** (ikona refresh), **RAW data** (ikona dokument).

### 5. Úprava fakturačních údajů – Obr. 7–11
- **Formulář (Obr. 7):** modal „Úprava fakturačních údajů“ s X, pole: Název společnosti (Google Czech Republic s.r.o.), IČO (27604977), DIČ (prefix CZ + 27604977, checkbox ☐ Neplátce DPH), Země sídla * (select s vlajkou – Česká Republika), Ulice a číslo popisné/orientační * (Stroupežnického 3191/17), Město * (Praha 5 - Smíchov), PSČ * (150 00). Některá pole mají vpravo malou ikonu tužky. Dole **Zrušit** a **Pokračovat** (teal).
- **Ruční změna (Obr. 8):** změněné město na „Praha 6 - Dejvice“; u pole město je křížek pro vymazání hodnoty.
- **Prázdné město (Obr. 9):** pole Město prázdné, křížek aktivní; ostatní hodnoty vyplněné.
- **Potvrzení (Obr. 10):** modal „Úprava fakturačních údajů“: „Opravdu si přejete upravit tyto údaje?“ + rekapitulace (Google Czech Republic s.r.o., Stroupežnického 3191/17, 150 00 Praha 6 - Dejvice, Česká Republika, IČO 27604977, DIČ CZ27604977), tlačítka **Zrušit** a **Uložit**.
- **Hotovo (Obr. 11):** zelená fajfka, „Fakturační údaje této firmy byly úspěšně upraveny“, tlačítko **Ok**.

### 6. Přenačíst z rejstříku – Obr. 12–13
- **Potvrzení (Obr. 12):** modal „Přenačíst z rejstříku“: „Opravdu si přejete přenačíst data z rejstříku?“; tlačítka **Zpět** a **Přenačíst** (teal).
- **Hotovo (Obr. 13):** zelená fajfka, „Fakturační údaje této firmy byly úspěšně aktualizovány“ + nová adresa (Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika, IČO 27604977, DIČ CZ27604977), tlačítko Ok.

### 7. RAW data – Obr. 14 (inzr-fakturace-raw.png)
- Modal „RAW data“ s X, v těle JSON data z rejstříku (formátovaný JSON s klíči jako Ico, Dic, DatumZapisu, DatumVzniku, StavSubjektu, Adresa…), dole tlačítka **Zpět** a **Zavřít**.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Fakturační údaje** (nebo Možnosti inzerenta) → karta firmy s metadaty (stát působnosti, datum registrace, právní forma, typ firmy, stav ověření), pruhem „Aktualizováno z rejstříku <datum> <čas>“ a poli adresy/IČO/DIČ.
2. Sleduje **stav ověření**: Neověřeno → Nepodařilo se ověřit (+ případně Kod odeslán) → Ověřeno bankovním účtem / Ověřeno datovou schránkou (+ Datum ověření + legenda dat).
3. Klikne na **„… Možnosti“** → modal Možnosti (Upravit, Přenačíst z rejstříku, RAW data).
4. **Upravit:** vyplní/upraví pole (název společnosti, IČO, DIČ/Neplátce DPH, země sídla, ulice, město, PSČ), u města lze hodnotu smazat křížkem → **Pokračovat** → potvrzení „Opravdu si přejete upravit tyto údaje?“ s rekapitulací → **Uložit** → výsledek „Fakturační údaje této firmy byly úspěšně upraveny“ + Ok. (Změněná pole se zobrazí fialově, čekající změny oranžově.)
5. **Přenačíst z rejstříku:** potvrzení „Opravdu si přejete přenačíst data z rejstříku?“ → **Přenačíst** → výsledek „Fakturační údaje této firmy byly úspěšně aktualizovány“ s novou adresou + Ok. Přenačtení přepíše data aktuálními hodnotami.
6. **RAW data:** zobrazí modal s JSON daty z rejstříku → **Zpět** / **Zavřít**.
7. Zrušení: Zrušit / Zpět / X zavře modal bez změny.

## Formuláře, pole a tabulky
- **Přehled firmy:** Stát působnosti, Datum registrace, Právní forma, Typ firmy (i), Stav ověření (i), Aktualizováno z rejstříku, Název firmy, Ulice a číslo popisné/orientační, Město, PSČ, Stát, IČO, DIČ.
- **Formulář Úprava fakturačních údajů:** Název společnosti, IČO, DIČ (prefix + číslo), checkbox Neplátce DPH, Země sídla * (select s vlajkou), Ulice a číslo popisné/orientační *, Město *, PSČ *; povinná pole označena *; tlačítka Zrušit / Pokračovat.
- **Potvrzení úpravy:** text + rekapitulace firmy/adresy + IČO/DIČ + Zrušit / Uložit.
- **Přenačíst z rejstříku:** text + Zpět / Přenačíst.
- **RAW data:** JSON + Zpět / Zavřít.

## Pravidla a validace
- Data z rejstříku černě, ruční úpravy fialově, čekající změny oranžově.
- Ověření může proběhnout **bankovním účtem** nebo **datovou schránkou**.
- Přenačtení z rejstříku **přepíše data aktuálními hodnotami**.
- Povinná pole formuláře označena * (Země sídla, Ulice, Město, PSČ).
- Potvrzení úpravy používá tvar „Opravdu si přejete upravit tyto údaje?“ (bez mezery před otazníkem, na rozdíl od jiných dialogů).
- Štítek „Kod odeslán“ je bez diakritiky (správně „Kód odeslán“).

## Navigace a vazby
- Související: Detail inzerenta – Stavy, **Detail inzerenta – Platební údaje**.
- Otevírá se z detailu inzerenta nebo z menu Možnosti.
- Modaly: Možnosti, Úprava fakturačních údajů (formulář / potvrzení / hotovo), Přenačíst z rejstříku (potvrzení / hotovo), RAW data.

## Data a entity
- **Fakturační údaje firmy:** název firmy/společnosti, IČO, DIČ (s příznakem Neplátce DPH), ulice a číslo, město, PSČ, stát, země sídla, stát působnosti, datum registrace, právní forma, typ firmy, datum ověření, stav ověření (Neověřeno / Nepodařilo se ověřit / Kod odeslán / Ověřeno bankovním účtem / Ověřeno datovou schránkou), datum aktualizace z rejstříku, zdroj dat (rejstřík / manuální / čeká na schválení), RAW JSON z rejstříku.

## Obrázky (co na nich skutečně je)
1. **Fakturační údaje – neověřeno** — `.../2026-12/inzr-fakturace-neovereno.png` — karta Google Czech Republic s.r.o., metadata (Stát působnosti, Datum registrace 11.02.2022, Právní forma Společnost s ručením omezeným, Typ firmy Ziskový subjekt, Stav ověření Neověřeno oranžově), Aktualizováno z rejstříku 04.11.2023 - 15:35, pole (Stroupežnického 3191/17, Praha 5 - Smíchov, 150 00, Česká Republika, IČO 27604977, DIČ Neplátce DPH), Možnosti. Potvrzuje text.
2. **Fakturační údaje – nepodařilo se ověřit** — `.../2026-12/inzr-fakturace-nepodarilo.png` — červený štítek Nepodařilo se ověřit, stejná pole. Potvrzuje text.
3. **Fakturační údaje – ověřovací kód odeslán** — `.../2026-12/inzr-fakturace-kod-odeslan.png` — červený štítek Nepodařilo se ověřit + tyrkysový Kod odeslán. Potvrzuje text (vč. chybějící diakritiky).
4. **Fakturační údaje – ověřeno bankovním účtem** — `.../2026-12/inzr-fakturace-bankovni-ucet.png` — štítek Ověřeno bankovním účtem, Datum ověření 11.02.2022, legenda dat (černá/fialová/oranžová), Praha 5 - Smíchov černě + Praha 5 - Radlice fialově, DIČ Neplátce DPH + CZ27604977 oranžově. Potvrzuje text.
5. **Fakturační údaje – ověřeno datovou schránkou** — `.../2026-12/inzr-fakturace-datova-schranka.png` — štítek Ověřeno datovou schránkou + Datum ověření. Potvrzuje text.
6. **Fakturační údaje – možnosti** — `.../2026-12/inzr-fakturace-menu.png` — modal Možnosti: Upravit, Přenačíst z rejstříku, RAW data. Potvrzuje text.
7. **Úprava fakturačních údajů – formulář** — `.../2026-12/inzr-fakturace-upravit-formular.png` — modal s poli Název společnosti, IČO, DIČ (CZ + číslo, checkbox Neplátce DPH), Země sídla *, Ulice *, Město *, PSČ *, Zrušit / Pokračovat. Potvrzuje text.
8. **Úprava fakturačních údajů – ruční změna** — `.../2026-12/inzr-fakturace-upravit-editace.png` — Město Praha 6 - Dejvice + křížek pro vymazání. Potvrzuje text.
9. **Úprava fakturačních údajů – prázdné město** — `.../2026-12/inzr-fakturace-upravit-prazdny.png` — prázdné Město, aktivní křížek. Potvrzuje text.
10. **Úprava fakturačních údajů – potvrzení** — `.../2026-12/inzr-fakturace-upravit-potvrzeni.png` — „Opravdu si přejete upravit tyto údaje?“, rekapitulace, Zrušit / Uložit. Potvrzuje text.
11. **Úprava fakturačních údajů – hotovo** — `.../2026-12/inzr-fakturace-upravit-hotovo.png` — „Fakturační údaje této firmy byly úspěšně upraveny“, Ok. Potvrzuje text.
12. **Přenačíst z rejstříku – potvrzení** — `.../2026-12/inzr-fakturace-prenacist-potvrzeni.png` — „Opravdu si přejete přenačíst data z rejstříku?“, Zpět / Přenačíst. Potvrzuje text.
13. **Přenačíst z rejstříku – hotovo** — `.../2026-12/inzr-fakturace-prenacist-hotovo.png` — „Fakturační údaje této firmy byly úspěšně aktualizovány“ + nová adresa (Platnéřská 191/6, 110 00 Praha 1 - Staré město, IČO 27604977, DIČ CZ27604977), Ok. Potvrzuje text.
14. **Fakturační údaje – RAW data** — `.../2026-12/inzr-fakturace-raw.png` — modal RAW data s JSON z rejstříku, Zpět / Zavřít. Potvrzuje text.

## Rozpory a otevřené otázky
- **Na Obr. 4 (ověřeno bankovním účtem)** je vedle původního města fialově „Praha 5 - Radlice“, ale u DIČ oranžově „CZ27604977“ – dvě různé barvy pro ruční úpravu vs čekající změnu (text to takto vysvětluje: fialová = manuálně upravená, oranžová = čeká na schválení).
- **Poznámky upozorňují** na štítek „Kod odeslán“ bez diakritiky a na tvar „Opravdu si přejete upravit tyto údaje?“ bez mezery před otazníkem.
- Na screenshotu Obr. 1 je typ firmy „Ziskový subjekt“, text neuvádí konkrétní hodnoty.
- Není popsáno, kdo a jak schvaluje čekající oranžové změny (jak dlouho trvá schválení, kdo je schvaluje) – pouze legenda.
- RAW data jsou zobrazená jen schematicky (JSON na screenshotu je drobný, klíče jako Ico, Dic, DatumZapisu, StavSubjektu, Adresa…).

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → tab **Fakturační údaje** → `Přehled – Neověřeno` (metadata firmy, pruh Aktualizováno z rejstříku, pole adresy/IČO/DIČ, Možnosti).
- Větve stavu ověření: `Neověřeno` → `Nepodařilo se ověřit` → `Kod odeslán` → `Ověřeno bankovním účtem` | `Ověřeno datovou schránkou` (Datum ověření + legenda dat).
- `Přehled` → **Možnosti** → `Modal Možnosti`:
  - `Upravit` → `Formulář Úprava fakturačních údajů` → úprava pole / vymazání města křížkem → `Pokračovat` → `Potvrzení úpravy` (rekapitulace) → `Uložit` → `Hotovo: …byly úspěšně upraveny`.
  - `Přenačíst z rejstříku` → `Potvrzení přenačtení` → `Přenačíst` → `Hotovo: …byly úspěšně aktualizovány` (nová adresa).
  - `RAW data` → `Modal RAW data (JSON)` → `Zpět` / `Zavřít`.
- Barevné kódování hodnot: černá = rejstřík, fialová = manuální úprava, oranžová = čeká na schválení.
- Křížové odkazy: `Detail inzerenta – Platební údaje`, `Detail inzerenta – Stavy`.

## Tooling potřeba v Atrium
- Karta s hlavičkou firmy, meta gridem (label–hodnota + info tooltipy), stavovým štítkem a inline legendou barev (3barevné tečky).
- Editovatelný formulář v modalu (validace povinných polí *, select se státem, checkbox, clear křížek v poli) + potvrzovací rekapitulační dialog.
- Zobrazení dvouřádkové hodnoty (původní + upravená barevně) a JSON viewer v modalu.
- Napojení na rejstříkový refresh (přenačtení) a stavový automat ověření.
