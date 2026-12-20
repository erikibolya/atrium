# Dokončení registrace - Inzertní profil

- **ID:** `business/registrace/dokonceni-registrace-inzertni-profil`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-inzertni-profil
- **Důvěryhodnost:** střední — 8 screenshotů detailně pokrývá formulář, všechny modaly i souhrn, ale text se v více detailech rozchází s obrázky (labely polí, texty modalu/tlačítek, názvy voleb) a obrázky mají dvě varianty layoutu (starší modal design vs. novější karta).

## Shrnutí
Krok registrace firmy, ve kterém firma vyplňuje údaje ke svému prvnímu inzertnímu profilu: typ profilu (přímý zaměstnavatel vs. personální/pracovní agentura), počet zaměstnanců a obor(y) činnosti. Před uložením se zobrazí souhrnný potvrzovací modal s rekapitulací; po potvrzení profil vzniká jako neaktivní a čeká na schválení (viz Inzertní profily).

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (`frantisek.navak` v hlavičce na novém layoutu). Vyplňuje první inzertní profil; bez vyplnění nemůže dokončit registraci (krok před administrátorem dle instrukcí v panelu).
- Profil po vytvoření není aktivní — čeká na schválení (poznámka pro vývoj; potvrzeno odkazem na Inzertní profily).
- Název profilu bude možné upravit po dokončení registrace a aktivaci činností v sekci „Inzertní profil“ (text pod polem `Název profilu`).

## Obrazovky a stavy
### 1. Nevyplněný profil (business-009-clean.png)
- **Hlavička:** logo ActiJobs vlevo; vpravo ohraničený blok burger + uživatel `frantisek.navak`.
- **Karta:** `Dokončení registrace` / `Inzertní profil`, odděleno linkou.
- **Levý instrukční panel** (světle šedá karta s teal puntíky):
  1. `Profil zaměstnavatele je` (nedokončený label / placeholder v designu)
  2. „Vyberte zda je vaše společnost přímý zaměstnavatel nebo zda se jedná o personální agenturu“
  3. „Vyberte jaký počet zaměstnanců má vaše společnost“
  4. „Vyberte kategorie společnosti“
  5. „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“
- **Pravý sloupec – formulář:**
  - `Firma` — read-only karta firmy: ikona budovy v šedém čtverci, tučně `Amrest a.s.`, pod tím `IČO: 25469874, DIČ: 25469874`.
  - `Název profilu` (s teal info ikonou „i“) — textové pole předvyplněné `Amrest a.s.` (šedé pozadí/disabled vzhled), pod ním červený pomocný text: `Název profilu bude možné upravit po dokončení registrace a aktivaci činností v sekci "Inzertní profil"`.
  - `Typ profilu *` — select s placeholderem `- Vyberte -` a šipkou.
  - `Počet zaměstnanců *` — select s placeholderem `- Vyberte -` a šipkou.
  - `Obor činnosti *` — prázdné textové pole.
  - Teal tlačítko `Pokračovat` přes celou šířku.
- **Patička:** Podmínky užívání, Obchodní podmínky, Provozovatel; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

### 2. Modal „Typ profilu“ (business-010-clean-v2.png)
- Starší layout stránky pod overlay: hlavička jen `Odhlásit` (ikona) + `Čeština` (vlaječka); breadcrumb `🏠 - Dokončení registrace`; nadpis karty `Inzertní profil`; v pozadí viditelná pole `Počet zaměstnanců *` a `Kategorie *` (starý label místo `Obor činnosti *`).
- **Modal:** název `Typ profilu` vlevo nahoře, vpravo teal kroužek s bílým X.
  - Dvě volby jako řádky oddělené linkou (bez viditelných radio kroužků):
    - `Přímý zaměstnavatel` — popis: `Zaměstnance sháníme pouze pro naši firmu jako přímý zaměstnavatel`
    - `Personální/pracovní agentura` — popis: `Zaměstnance sháníme za účelem výkonu práce pro jinou právnickou/fyzickou osobu nebo pro jiného zaměstnavatele.`

### 3. Profil – typ vybrán (business-011-clean.png)
- Karta `Dokončení registrace / Inzertní profil` (nový layout).
- Karta firmy změnila nadpis z `Firma` na `Zaměstnavatel` (stejná data `Amrest a.s.`, `IČO: 25469874, DIČ: 25469874`).
- `Název profilu` = `Amrest a.s.` + červená poznámka; `Typ profilu *` = `Přímý zaměstnavatel`; `Počet zaměstnanců *` = `- Vyberte -`; `Obor činnosti *` = prázdné; `Pokračovat`.

### 4. Modal „Počet zaměstnanců“ (business-012-clean-v2.png)
- Starší layout (Odhlásit/Čeština, breadcrumb, nadpis `Inzertní profil`).
- **Modal:** nadpis `Počet zaměstnanců`, X v teal kroužku; mřížka 2 sloupců tlačítek s ikonou osoby, 15 voleb:
  - řada 1: `0 - 9` | `10 - 19`
  - řada 2: `20 - 49` | `50 - 99`
  - řada 3: `100 - 249` | `250 - 499`
  - řada 4: `500 - 999` | `1 000 - 1 499`
  - řada 5: `1 500 - 1 999` | `2 000 - 2 499`
  - řada 6: `2 499 - 2 999` | `3 000 - 3 999`  ← pozor: překryv/duplicita s předchozím `2 000 - 2 499` (možná chyba designu, správně patrně `2 500 - 2 999`)
  - řada 7: `4 000 - 4 999` | `5 000 - 9 999`
  - řada 8: `10 000 +` (jen levý sloupec)
- Volby jsou outlined bílé buttony se světle šedým rámečkem a tmavým textem.

### 5. Profil – počet vybrán (business-013-clean.png)
- Nový layout; `Zaměstnavatel` karta; `Typ profilu *` = `Přímý zaměstnavatel`; `Počet zaměstnanců *` = `500 - 999`; `Obor činnosti *` prázdné; `Pokračovat`.

### 6. Modal „Obor činnosti“ (business-014-clean-v2.png)
- Starší layout; na pozadí formuláře je u pole `Obor činnosti *` vidět kurzor/ruka (otevření modalu klikem do pole).
- **Modal:** nadpis `Obor činnosti`, X v teal kroužku; scrollovatelný seznam checkboxů (řádky oddělené linkami), viditelné položky:
  `Administrativa`, `Bankovnictví`, `Bezpečnost a ochrana`, `Cestovní ruch`, `Doprava`, `Ekologie a životní prostředí`, `Ekonomika a podnikové finance`, `Elektrotechnika`, `Energetika`, `Farmacie`, `Gastronomie a stravování` (zaškrtnuto), `Hutnictví` (a další pod okrajem — seznam je dlouhý, pravděpodobně scroll).
- Dole teal tlačítko `Uložit` (centrované).

### 7. Profil – obory vybrány (business-015-clean.png)
- Nový layout; v poli `Obor činnosti *` je zobrazen tag/štítek `Gastronomie a stravování ×` (šedý chip s křížkem pro odebrání). `Počet zaměstnanců *` = `500 - 999`, `Typ profilu *` = `Přímý zaměstnavatel`, `Pokračovat`.

### 8. Modal „Inzertní profil“ – souhrn (business-016-clean-v2.png)
- Starší layout pod overlay (nadpis `Inzertní profil`, breadcrumb).
- **Modal:** nadpis `Inzertní profil`, X v teal kroužku.
  - Text: `Opravdu si přejete uložit tento inzertní profil a pokračovat v registraci?` (tučně) a pod ním červeně `Profil si později můžete upravit ve vašem účtu`.
  - Rekapitulace (řádky s ikonou kroužku vlevo, šedý label + tmavá hodnota):
    - `Zaměstnavatel` → `Amrest a.s.`
    - `Název profilu` → `Amrest a.s.`
    - `Typ profilu` → `Přímý zaměstnavatel`
    - `Počet zaměstnanců` → `500 - 999`
  - `Obor činnosti` (label) → šedý chip `Gastronomie a pohostinství` (POZOR: v předchozím kroku obr. 7 byl štítek `Gastronomie a stravování` — rozpor v názvu).
  - Dole dvě tlačítka: `Zpět` (bílý outline, teal text) a `Pokračovat` (plné teal, bílý text).

## Uživatelský průběh (kroky)
1. Po dokončení předchozích kroků se zobrazí `Dokončení registrace – Inzertní profil` s předvyplněnou firmou (`Amrest a.s.`), needitovatelným názvem profilu a poli `Typ profilu *`, `Počet zaměstnanců *`, `Obor činnosti *`.
2. Uživatel klikne na `Typ profilu *` → otevře se modal „Typ profilu“ → vybere `Přímý zaměstnavatel` nebo `Personální/pracovní agentura` → hodnota se propíše do formuláře; karta firmy se přejmenuje z `Firma` na `Zaměstnavatel`.
3. Uživatel klikne na `Počet zaměstnanců *` → otevře se modal „Počet zaměstnanců“ s mřížkou 15 rozsahů → výběrem rozsahu (např. `500 - 999`) se hodnota propíše do selectu; X modal zavře.
4. Uživatel klikne na `Obor činnosti *` → otevře se modal „Obor činnosti“ se seznamem checkboxů → zaškrtne jeden nebo více oborů (např. `Gastronomie a stravování`) → klik `Uložit` → vybrané obory se zobrazí jako štítky (chips) v poli; křížkem u štítku lze obor odebrat.
5. Uživatel klikne `Pokračovat` → zobrazí se potvrzovací modal `Inzertní profil` s otázkou „Opravdu si přejete uložit tento inzertní profil a pokračovat v registraci?“ a rekapitulací profilu (Zaměstnavatel, Název profilu, Typ profilu, Počet zaměstnanců, Obor činnosti).
6. V souhrnu: klik `Zpět` → zavře modal a vrátí na formulář (možnost úprav); klik `Pokračovat` (v textu „Vytvořit“) → uloží profil → pokračuje na poslední krok registrace (administrátor); profil vzniká jako neaktivní, čeká na schválení.
7. Validace: povinná pole `Typ profilu *`, `Počet zaměstnanců *`, `Obor činnosti *` — pokus pokračovat bez vyplnění pravděpodobně zablokuje/označí chybu (konkrétní validace není na screenshotu).

## Formuláře, pole a tabulky
- **Firma / Zaměstnavatel** (read-only karta): název firmy, `IČO: 25469874, DIČ: 25469874`; nadpis se mění podle typu profilu (`Firma` před výběrem → `Zaměstnavatel` po výběru typu).
- **Název profilu** (s info ikonou): předvyplněno názvem firmy (`Amrest a.s.`), šedé/needitovatelné; červená poznámka o pozdější úpravě v sekci „Inzertní profil“.
- **Typ profilu \*** (výběr z modalu): `Přímý zaměstnavatel` / `Personální/pracovní agentura` s vysvětlujícím popisem; single-select.
- **Počet zaměstnanců \*** (výběr z modalu, mřížka): `0 - 9`, `10 - 19`, `20 - 49`, `50 - 99`, `100 - 249`, `250 - 499`, `500 - 999`, `1 000 - 1 499`, `1 500 - 1 999`, `2 000 - 2 499`, `2 499 - 2 999` (možný překlep), `3 000 - 3 999`, `4 000 - 4 999`, `5 000 - 9 999`, `10 000 +`; single-select.
- **Obor činnosti \*** (výběr z modalu se zaškrtávacími políčky, multi-select): viditelný seznam začíná `Administrativa`, `Bankovnictví`, `Bezpečnost a ochrana`, `Cestovní ruch`, `Doprava`, `Ekologie a životní prostředí`, `Ekonomika a podnikové finance`, `Elektrotechnika`, `Energetika`, `Farmacie`, `Gastronomie a stravování`, `Hutnictví` (další položky mimo viditelnou část); potvrzení tlačítkem `Uložit`; vybrané obory se zobrazí jako štítky s `×`.
- **Souhrnný modal:** rekapitulace (label + hodnota), tlačítka `Zpět` / `Pokračovat`.
- Tabulky: žádné klasické tabulky; mřížka voleb u počtu zaměstnanců.

## Pravidla a validace
- Povinná pole označená `*`: Typ profilu, Počet zaměstnanců, Obor činnosti.
- Typ profilu je single-choice (přímý zaměstnavatel vs. personální/pracovní agentura) s vysvětlením rozdílu.
- Počet zaměstnanců je single-choice z pevné škály (15 rozsahů).
- Obory činnosti: lze vybrat více (multi-select checkboxy), zobrazené jako štítky; křížkem lze odebrat.
- Název profilu je předvyplněný a nelze ho měnit (poznámka: úprava možná až po dokončení registrace a aktivaci činností v sekci „Inzertní profil“).
- Profil vzniká po potvrzení souhrnu jako **neaktivní** a čeká na schválení.
- Po uložení se pokračuje v registraci (poslední krok – administrátor); v modalu je poznámka, že profil lze později upravit v účtu.

## Navigace a vazby
- Předchozí krok: pravděpodobně `business/registrace/dokonceni-registrace-smluvni-dokumenty` / administrátor (pořadí kroků není na této stránce jednoznačně určeno; instrukce v panelu odkazují na „poslední krok registrace, kde vyplníte informace o administrátorovi“, takže tento krok je před administrátorem).
- Další krok: `business/registrace/dokonceni-registrace-administrator` (informace o administrátorovi).
- Související modul: [Inzertní profily](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/chapter/inzertni-profily) (`muj-ucet-sUe` – chapter inzertni-profily) — správa/aktivace profilu po registraci.
- Modaly: Typ profilu, Počet zaměstnanců, Obor činnosti, souhrn Inzertní profil.

## Data a entity
- **Inzertní profil (první profil firmy):** firma (název, IČO, DIČ), název profilu, typ profilu (`Přímý zaměstnavatel` | `Personální/pracovní agentura`), počet zaměstnanců (rozsah), obory činnosti (množina), stav (neaktivní / čeká na schválení).
- **Firma:** `Amrest a.s.`, IČO `25469874`, DIČ `25469874`.
- **Schvalovací stav profilu** (aktivní po schválení — viz Inzertní profily).

## Obrázky (co na nich skutečně je)
- **1. Inzertní profil – nevyplněný** — `local`: `.../bookstack-images/uploads/images/gallery/2026-11/business-009-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-009-clean.png
  - Nový layout (hlavička s uživatelem `frantisek.navak`), karta `Dokončení registrace / Inzertní profil`, levý instrukční panel (5 bodů, první „Profil zaměstnavatele je“ nedokončený), vpravo `Firma` karta `Amrest a.s.` (`IČO: 25469874, DIČ: 25469874`), `Název profilu` s info ikonou, hodnotou `Amrest a.s.` a červenou poznámkou, `Typ profilu *` `- Vyberte -`, `Počet zaměstnanců *` `- Vyberte -`, `Obor činnosti *` prázdné, `Pokračovat`, patička.
  - **Rozchází se s textem:** text uvádí pole „Odkaz k ověření, Poznámka k ověření, Typ profilu, Počet zaměstnanců, Obory činnosti“ — screenshot má `Firma`, `Název profilu`, `Typ profilu`, `Počet zaměstnanců`, `Obor činnosti`; žádné „Odkaz k ověření“ ani „Poznámka k ověření“ na obrazovce nejsou. Text také používá „Obory činnosti“ (množné číslo), screenshot `Obor činnosti *`.
- **2. Výběr typu profilu** — `local`: `.../2026-11/business-010-clean-v2.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-010-clean-v2.png
  - Starší layout (Odhlásit/Čeština, breadcrumb `Dokončení registrace`, nadpis `Inzertní profil`, v pozadí `Kategorie *`). Modal `Typ profilu` s dvěma volbami a vysvětleními (`Přímý zaměstnavatel` / `Personální/pracovní agentura`), X v teal kroužku.
  - **Potvrzuje text** (okno s volbou dvou typů a vysvětlením); rozchází se v tom, že na pozadí je staré pole `Kategorie *` místo `Obor činnosti *`.
- **3. Inzertní profil – typ vybrán** — `local`: `.../2026-11/business-011-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-011-clean.png
  - Nový layout; karta firmy přejmenována na `Zaměstnavatel`, `Typ profilu *` = `Přímý zaměstnavatel`.
  - **Potvrzuje text** (zvolená hodnota se propíše do formuláře).
- **4. Výběr počtu zaměstnanců** — `local`: `.../2026-11/business-012-clean-v2.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-012-clean-v2.png
  - Starší layout; modal `Počet zaměstnanců` s mřížkou 2×8 rozsahů (s ikonou osoby, `10 000 +` sám v poslední řadě). Obsahuje podezřelý rozsah `2 499 - 2 999` vedle `2 000 - 2 499` (překryv).
  - **Potvrzuje text** (okno s mřížkou rozsahů 0–9 … 10 000 +); drobný rozpor: text píše `10 000 +`, obrázek `10 000 +` (sedí), ale překryv rozsahů text nezmiňuje.
- **5. Inzertní profil – počet vybrán** — `local`: `.../2026-11/business-013-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-013-clean.png
  - Nový layout; `Počet zaměstnanců *` = `500 - 999`, ostatní beze změny.
  - **Potvrzuje text** (vybraný rozsah se propíše do formuláře).
- **6. Výběr oborů** — `local`: `.../2026-11/business-014-clean-v2.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-014-clean-v2.png
  - Starší layout; modal `Obor činnosti` se seznamem checkboxů (12 viditelných oborů od Administrativa po Hutnictví), zaškrtnuto `Gastronomie a stravování`, dole tlačítko `Uložit`.
  - **Potvrzuje text** (okno se seznamem oborů a checkboxy, lze vybrat více, potvrzení).
- **7. Inzertní profil – obory vybrány** — `local`: `.../2026-11/business-015-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-015-clean.png
  - Nový layout; v `Obor činnosti *` štítek `Gastronomie a stravování` s `×`.
  - **Potvrzuje text** (vybrané obory se zobrazí jako štítky).
- **8. Inzertní profil – souhrn** — `local`: `.../2026-11/business-016-clean-v2.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-016-clean-v2.png
  - Starší layout; modal `Inzertní profil`: „Opravdu si přejete uložit tento inzertní profil a pokračovat v registraci?“, červená poznámka „Profil si později můžete upravit ve vašem účtu“, rekapitulace (Zaměstnavatel `Amrest a.s.`, Název profilu `Amrest a.s.`, Typ profilu `Přímý zaměstnavatel`, Počet zaměstnanců `500 - 999`, Obor činnosti chip `Gastronomie a pohostinství`), tlačítka `Zpět` / `Pokračovat`.
  - **Rozchází se s textem:** text: otázka „Opravdu si přejete vytvořit tento inzertní profil?“ a tlačítka `Zpět / Vytvořit` → screenshot: „…uložit tento inzertní profil a pokračovat v registraci?“ a tlačítka `Zpět / Pokračovat`.
  - **Rozchází se s obrázkem 7:** název oboru v chipu `Gastronomie a pohostinství` vs. `Gastronomie a stravování` (v modalu i ve štítku formuláře).
- **Contact sheet:** `.../contact-sheets/business/registrace/dokonceni-registrace-inzertni-profil-contact.jpg` — všech 8 obrázků přehledně, čitelný, potvrzuje výše uvedené.

## Rozpory a otevřené otázky
- **Chybějící pole z textu:** text zmiňuje „Odkaz k ověření“ a „Poznámka k ověření“ — na žádném ze 8 screenshotů nejsou; místo toho je `Název profilu` s červenou poznámkou. Nejde-li o pole na jiné obrazovce, je text zastaralý/nesprávný.
- **Labely:** text „Obory činnosti“ vs. screenshot `Obor činnosti *`; starý layout měl `Kategorie *`.
- **Souhrnný modal:** text „vytvořit / Vytvořit“ vs. screenshot „uložit … a pokračovat v registraci / Pokračovat“.
- **Název oboru:** `Gastronomie a stravování` (obr. 6, 7) vs. `Gastronomie a pohostinství` (obr. 8 souhrn) — nekonzistence v číselníku/designu.
- **Počet zaměstnanců:** rozsahy `2 000 - 2 499` a `2 499 - 2 999` se překrývají (pravděpodobně má být `2 500 - 2 999`).
- **Varianty layoutu:** modaly (010, 012, 014, 016) uses starší hlavičku s `Odhlásit`/`Čeština` a breadcrumb, zatímco základní obrazovky (009, 011, 013, 015) novější layout s uživatelem `frantisek.navak`; stránka tak míchá dvě generace designu.
- **Pořadí kroků:** text na stránce neuvádí, zda je inzertní profil před nebo po smluvních dokumentech/administrátorovi; instrukce v panelu říkají „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“, takže inzertní profil je před administrátorem, ale vztah ke smluvním dokumentům není na této stránce výslovný.
- **Levý panel:** první bod „Profil zaměstnavatele je“ je nedokončená věta (placeholder v návrhu).
- Není doložena validace při nevyplněných povinných polích ani chování tlačítka `Pokračovat` před vyplněním.
- Není doloženo, zda se v souhrnu dá editovat (jen `Zpět`), ani zda modal Typ profilu jde zavřít bez výběru (X).
- Otázka: přejmenování karty `Firma` → `Zaměstnavatel` je vázáno na výběr typu profilu (obr. 9 vs 11), i když typ `Personální/pracovní agentura` by možná měl label jiný — není doloženo.

## Poznámka pro krokovou vizualizaci
- `Dokončení registrace – Inzertní profil (nevyplněný)` → klik `Typ profilu` → `Modal Typ profilu` → výběr (`Přímý zaměstnavatel` | `Personální/pracovní agentura`) → návrat na formulář s hodnotou v `Typ profilu *` (a karta `Firma` → `Zaměstnavatel`).
- Z formuláře → klik `Počet zaměstnanců` → `Modal Počet zaměstnanců (mřížka 15 rozsahů)` → výběr `500 - 999` → hodnota v selectu.
- Z formuláře → klik `Obor činnosti` → `Modal Obor činnosti (checkboxy, multi-select)` → zaškrtnutí `Gastronomie a stravování` → `Uložit` → štítek `Gastronomie a stravování ×` v poli.
- `Pokračovat` → `Souhrnný modal Inzertní profil` (rekapitulace: Zaměstnavatel, Název profilu, Typ profilu, Počet zaměstnanců, Obor činnosti).
- Ze souhrnu: `Zpět` → formulář; `Pokračovat` → uložení neaktivního profilu (čeká na schválení) → `Dokončení registrace – Administrátor`.
- Vedlejší odkaz: `Inzertní profily` (správa profilů po registraci).

## Tooling potřeba v Atrium
- Podpora modálových výběrů: single-select seznam s popisem voleb, mřížka číselných rozsahů, multi-select checkbox seznam s dlouhým scrollovatelným číselníkem a tvorba štítků (chips) s odebíráním.
- Rekapitulační (souhrnný) modal s read-only shrnutím hodnot a dvěma akcemi Zpět/Pokračovat.
- Validace povinných polí a vazba na stav entity (profil neaktivní → čeká na schválení; pozdější editace v sekci Inzertní profil).
- Evidence rozporů/nekonzistencí v číselníku (Gastronomie a stravování vs. pohostinství; překryv rozsahů) a starší vs. novější layout screenů.
