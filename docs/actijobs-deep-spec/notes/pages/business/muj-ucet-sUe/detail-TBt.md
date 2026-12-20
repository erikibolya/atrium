# Detail

- **ID:** `business/muj-ucet-sUe/detail-TBt`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-TBt
- **Důvěryhodnost:** střední — 6 screenshotů věrně ukazuje stránku `Fakturační údaje` a její stavy ověření, ale text stránky je stručnější a v detailech se rozchází (překlep „Nevyvěřeno“, „oranžové upozornění“ vs jen žlutý badge, popis tlačítek Ověřit/Vložit ověřovací kód).

## Shrnutí
Přehled fakturačních údajů subjektu, který zaštiťuje přihlášený účet (stránka `ActiJobs · Účet společnosti · Fakturační údaje`). Zobrazuje údaje firmy načtené z rejstříku, datum aktualizace, stav ověření identity (Neověřeno / Nepodařilo se ověřit / Ověřeno bankovním účtem / Ověřeno datovou schránkou) a barevně odlišuje ručně upravená data a data čekající na schválení. Stav ověření určuje, zda je účet považován za ověřený.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (na screenshotu `frantisek.navak`), správce účtu společnosti.
- Nepřihlášený uživatel nemá přístup.
- Akce `Upravit` vede na ruční úpravu fakturačních údajů; `Ověřit` / `Vložit ověřovací kód` spouští ověření identity (viz stránka Nepodařilo se ověřit).

## Obrazovky a stavy
Společný layout: hlavička s logem `ActiJobs Business` (vlevo), vpravo zvonek a box uživatele `frantisek.navak`; v obr. 2–4 navíc oranžový chip `Členství je pozastaveno` s výstražnou ikonou a info ikonou. Breadcrumb `ActiJobs · Účet společnosti · Fakturační údaje`. Bílá karta s nadpisem firmy `Google Czech Republic s.r.o.`, pod ním seznam řádků s ikonami:
- `Stát působnosti` — `Česká Republika`
- `Datum registrace` — `11.02.2022`
- `Datum ověření` — `11.02.2022` (zobrazeno jen ve stavech ověřeno; v neověřených chybí)
- `Právní forma` — `Společnost s ručením omezeným`
- `Typ firmy` (i) — `Ziskový subjekt`
- `Stav ověření` (i) — barevný badge podle stavu

Pruh `Aktualizováno z rejstříku 04.11.2023 - 15:35` (ikona hodin). Poté (ve stavech s ručně upravenými daty / čekajícími na schválení) legenda barev: černý čtvereček `Data z rejstříku`, fialový čtvereček `Manuálně upravená data`, oranžový čtvereček `Čeká na schválení`. Následují řádky hodnot: `Název firmy` (`Google Czech Republic s.r.o.`), `Ulice a číslo popisné/orientační` (`Stroupežnického 3191/17`), `Město` (`Praha 5 - Smíchov`), `PSČ` (`150 00`), `Stát` (`Česká Republika`), `IČO` (`27604977`), `DIČ` (`Neplátce DPH`). Dole vystředěné outline tlačítko `Upravit` s ikonou tužky. Patička: `Staň se naším fanouškem` (FB), odkazy `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, `Copyright © 2015 ActiUnit s.r.o.` + logo `ActiUnit`.

Stavové varianty:
1. **Neověřeno** (obr. 1): bez alert baneru a bez chipu Členství; `Stav ověření` = žlutý badge `Neověřeno` s otazníkem; chybí řádek `Datum ověření`; žádná legenda barev; `DIČ` = `Neplátce DPH`; tlačítko `Upravit`.
2. **Nepodařilo se ověřit** (obr. 2 a 4): nahoře červený alert baner `Nepodařilo se ověřit identitu společnosti` s tlačítkem `Ověřit` (obr. 2) / `Vložit ověřovací kód` (obr. 4) vpravo; `Stav ověření` = červený badge `Nepodařilo se ověřit` + inline tlačítko `Ověřit` (obr. 2) / `Vložit ověřovací kód` (obr. 4); chip `Členství je pozastaveno`; legenda barev zobrazena; `Město` obsahuje černě `Praha 5 - Smíchov` a pod ním fialově `Praha 5 - Radlice` (manuálně upravená data); `DIČ` obsahuje černě `Neplátce DPH` a pod ním oranžově `CZ27604977` (čeká na schválení); tlačítko `Upravit`.
3. **Vložení kódu** (obr. 3): stejná stránka ve stavu `Nepodařilo se ověřit`, ale obě tlačítka mají label `Vložit ověřovací kód` (po předchozím kliknutí na `Ověřit`); vlastní okno pro vložení kódu je na stránce [Nepodařilo se ověřit](nepodarilo-se-overit.md).
4. **Ověřeno bankovním účtem** (obr. 4): bez alert baneru a bez chipu; `Datum ověření` = `11.02.2022`; `Stav ověření` = teal badge s fajfkou `Ověřeno bankovním účtem`; bez legendy barev; `Město` jen `Praha 5 - Smíchov`; `DIČ` = `Neplátce DPH`; tlačítko `Upravit`.
5. **Ověřeno bankovním účtem s upravenými daty** (obr. 5): stejný stav ověření `Ověřeno bankovním účtem` + `Datum ověření`; zobrazena legenda barev; `Město` = `Praha 5 - Smíchov` (černě) + `Praha 5 - Radlice` (fialově); `DIČ` = `Neplátce DPH` (černě) + `CZ27604977` (oranžově = čeká na schválení); tlačítko `Upravit`. Screenshot je z běžného prohlížeče (adresní řádek `http://www.actijobs.cz`, modrý pruh s popiskem „Detail - Ověřeno bankovním účtem + upravená data“).
6. **Ověřeno datovou schránkou** (obr. 6): `Datum ověření` = `11.02.2022`; `Stav ověření` = teal badge `Ověřeno datovou schránkou`; bez legendy barev; `Město` jen `Praha 5 - Smíchov`; `DIČ` = `Neplátce DPH`; tlačítko `Upravit`.

## Uživatelský průběh (kroky)
1. Uživatel otevře `ActiJobs → Účet společnosti → Fakturační údaje` → vidí údaje firmy a `Stav ověření`.
2. Stav `Neověřeno`: uživatel může kliknout `Upravit` → ruční úprava fakturačních údajů (stránka Úprava fakturačních údajů).
3. Stav `Nepodařilo se ověřit`: uživatel klikne `Ověřit` → otevře se modal ověření identity (stránka Nepodařilo se ověřit); po odeslání kódu se tlačítka na stránce změní na `Vložit ověřovací kód`; po úspěšném ověření kódem se stav změní na `Ověřeno datovou schránkou` a přibude `Datum ověření`.
4. Úspěšné ověření bankovním účtem → stav `Ověřeno bankovním účtem` (bez zásahu uživatele na této stránce).
5. Ruční úprava fakturačních údajů → změněné hodnoty se zobrazí fialově (`Manuálně upravená data`), hodnoty čekající na schválení oranžově (`Čeká na schválení`); originál z rejstříku zůstává zobrazen černě.
6. Klik `Upravit` → otevře se [Úprava fakturačních údajů](uprava-fakturacnich-udaju.md).

## Formuláře, pole a tabulky
- Read-only přehledové řádky: `Stát působnosti`, `Datum registrace`, `Datum ověření`, `Právní forma`, `Typ firmy`, `Stav ověření`; `Název firmy`, `Ulice a číslo popisné/orientační`, `Město`, `PSČ`, `Stát`, `IČO`, `DIČ`.
- Tlačítka: `Upravit`, `Ověřit` / `Vložit ověřovací kód` (v alert baneru i inline u Stav ověření).
- Legenda barev: `Data z rejstříku` (černá), `Manuálně upravená data` (fialová), `Čeká na schválení` (oranžová).

## Pravidla a validace
- Stav ověření určuje, zda je účet považován za ověřený.
- Tři možné výsledky ověření: `Ověřeno bankovním účtem`, `Ověřeno datovou schránkou`, případně `Nepodařilo se ověřit`; výchozí `Neověřeno`.
- `Datum ověření` se zobrazí pouze u ověřených stavů.
- Ručně upravené údaje se ukládají do **změnové vrstvy** a **nepřepisují originál z rejstříku** (originál i upravená hodnota se zobrazují obě, barevně odlišené).
- Hodnoty čekající na schválení (např. změna DIČ) jsou oranžové; změny DIČ procházejí interní kontrolou až 48 h (viz Úprava fakturačních údajů).
- Při stavu `Nepodařilo se ověřit` je v hlavičce chip `Členství je pozastaveno` (oranžový).
- Po kliknutí na `Ověřit` se tlačítko změní na `Vložit ověřovací kód` (obr. 3/4).

## Navigace a vazby
- Vstup: `ActiJobs → Účet společnosti → Fakturační údaje` (pravděpodobně z navigace účtu).
- Související: [Nepodařilo se ověřit](nepodarilo-se-overit.md), [Úprava fakturačních údajů](uprava-fakturacnich-udaju.md).
- Tlačítko `Upravit` → modal Úprava fakturačních údajů.
- Tlačítko `Ověřit` / `Vložit ověřovací kód` → ověřovací modal (Nepodařilo se ověřit).

## Data a entity
- Firma / fakturační subjekt: název, ulice a číslo, město, PSČ, stát, IČO, DIČ, stát působnosti, datum registrace, datum ověření, právní forma, typ firmy, stav ověření, datum aktualizace z rejstříku (`04.11.2023 - 15:35`).
- Změnová vrstva ručně upravených dat (barvy: fialová = manuálně upraveno, oranžová = čeká na schválení).
- Stav členství (`Členství je pozastaveno`), notifikace.

## Obrázky (co na nich skutečně je)
1. **Fakturační údaje – neověřené** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-048-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-048-clean.png — stránka Fakturační údaje bez alertu, Stav ověření žlutý badge `Neověřeno`, bez data ověření, bez legendy, DIČ `Neplátce DPH`, tlačítko Upravit. Text uvádí „oranžové upozornění na neověřený stav“ — ve screenshotu žádný alert není, jen žlutý badge.
2. **Fakturační údaje – nepodařilo se ověřit** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-049-cursor-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-049-cursor-clean.png — červený baner `Nepodařilo se ověřit identitu společnosti` + tlačítko `Ověřit`; chip `Členství je pozastaveno`; Stav ověření červený badge `Nepodařilo se ověřit` + inline `Ověřit`; legenda barev; `Praha 5 - Radlice` fialově; `CZ27604977` oranžově; Upravit. Potvrzuje text.
3. **Fakturační údaje – vložit kód** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-050-cursor-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-050-cursor-clean.png — stejný stav, ale tlačítka mají label `Vložit ověřovací kód`. Text tento stav popisuje jen nepřímo („volba ověření kódem“).
4. **Fakturační údaje – ověřeno bankou** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-051-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-051-clean.png — `Datum ověření 11.02.2022`, Stav ověření teal badge `Ověřeno bankovním účtem`, bez legendy, čistá data, Upravit. Potvrzuje text.
5. **Fakturační údaje – ověřeno, upravená data** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/zgddetail-overeno-bankovnim-uctem-upravena-data.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/zgddetail-overeno-bankovnim-uctem-upravena-data.png — screenshot v prohlížeči (URL `http://www.actijobs.cz`, modrý štítek „Detail - Ověřeno bankovním účtem + upravená data“); stav `Ověřeno bankovním účtem`, legenda barev, `Praha 5 - Radlice` fialově, `CZ27604977` oranžově, Upravit. Potvrzuje text (věta o změnové vrstvě).
6. **Fakturační údaje – ověřeno datovou schránkou** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-052-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-052-clean.png — `Datum ověření 11.02.2022`, Stav ověření teal badge `Ověřeno datovou schránkou`, čistá data, bez legendy, Upravit. Potvrzuje text.

## Rozpory a otevřené otázky
- Text nadpisu uvádí „Nevyvěřeno“ (překlep); screenshot má `Neověřeno`.
- Text: „údaje firmy a oranžové upozornění na neověřený stav“ — screenshot 1 žádné upozornění/alert nemá, pouze žlutý badge `Neověřeno`.
- Text popisuje stav „Nepodařilo se ověřit“ jako „účet čeká na ruční ověření“, ale screenshoty i stránka Nepodařilo se ověřit ukazují samoobslužné ověření kódem z datové schránky (tlačítka Ověřit → Vložit ověřovací kód).
- Na screenshotu 2–4 je v hlavičce navíc `Členství je pozastaveno`, což text této stránky vůbec nezmiňuje.
- Screenshot 5 je starší (zachycuje browser chrome a URL `http://www.actijobs.cz`) vs čisté screenshoty 1–4, 6; obsahově ale odpovídá.
- Chybí stav „Ověřeno bankovním účtem s upravenými daty“ popsaný v textu — screenshot 5 ho zobrazuje, ale badge je stále jen `Ověřeno bankovním účtem` + barevná pole (žádný zvláštní stavový štítek).
- Není popsáno, jak se ověření bankovním účtem spouští (automaticky? uživatelem?) — na stránce není žádné tlačítko pro bankovní ověření.
- Text zmiňuje „změnová vrstva“ jen v poznámce pro vývoj; nejsou popsány důsledky pro fakturaci.

## Poznámka pro kroková vizualizace
- Uzly (stavový automat ověření): `Fakturační údaje – Neověřeno` → `Upravit` → `Úprava fakturačních údajů (modal)`; `Neověřeno` → (automatické selhání?) → `Nepodařilo se ověřit` → `Ověřit` → `Ověření identity (modal)` → `Vložit ověřovací kód` → `Ověřeno datovou schránkou`; `Nepodařilo se ověřit` → (ověření bankou) → `Ověřeno bankovním účtem`; `Ověřeno bankovním účtem` + ruční úprava → `Ověřeno bankovním účtem s upravenými daty` (barevná pole).
- Hrany: `Upravit` → modal úprav; `Ověřit` → ověřovací modal; změna stavu ověření aktualizuje badge, `Datum ověření` a chip `Členství je pozastaveno`.

## Tooling potřeba v Atrium
- Stránka detailu entity s read-only řádky, stavovým badge a podmíněnými alert banery + hlavičkovým chipem (stav členství).
- Vrstvení hodnot (originál z rejstříku / manuálně upraveno / čeká na schválení) s barevným kódováním a legendou.
- Stavový automat ověření firmy (Neověřeno / Nepodařilo se ověřit / Ověřeno bankou / Ověřeno datovou schránkou) a vazba na ověřovací modal a úpravu fakturačních údajů.
- Evidence datumů (registrace, ověření, aktualizace z rejstříku).
