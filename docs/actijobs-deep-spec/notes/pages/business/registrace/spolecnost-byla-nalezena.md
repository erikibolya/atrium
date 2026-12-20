# Společnost byla nalezena

- **ID:** `business/registrace/spolecnost-byla-nalezena`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena
- **Důvěryhodnost:** střední — jeden čistý screenshot potvrzuje stav i údaje, ale text se v detailech rozchází (název potvrzení, editovatelnost údajů, přítomnost tlačítka Zadat znovu).

## Shrnutí
Stav po úspěšném ověření IČO v rejstříku v rámci kroku „Dokončení registrace – Základní údaje“. Zobrazí se potvrzení nalezení subjektu a údaje firmy načtené z rejstříku; uživatel potvrdí správnost tlačítkem `Pokračovat` a postoupí na smluvní dokumenty. Může také údaje upravit nebo zadat IČO znovu, pokud firma není jeho.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (`frantisek.navak` v hlavičce). Vidí údaje firmy načtené z rejstříku, může pokračovat, upravit údaje nebo zadat IČO znovu.
- Text tvrdí, že uživatel údaje „needituje“ — screenshot ale obsahuje odkaz `Upravit` (rozpor, viz níže).
- Oprávnění pro jiné role (admin, nepřihlášený) nejsou popsána.

## Obrazovky a stavy
### Stav „Subjekt nalezen“ (business-019-clean.png)
- **Hlavička:** bílá, vlevo logo ActiJobs, vpravo ohraničený blok burger + ikona uživatele + `frantisek.navak`.
- **Karta** na světle šedém pozadí: nadpis `Dokončení registrace`, podtitul `Základní údaje`, odděleno linkou.
- **Levý instrukční panel** (světle šedá karta se třemi teal puntíky): stejné tři instrukce jako v předchozím kroku („Zadejte v jaké zemi…“, „Zadejte IČO…“, „Potvrďte správnost údajů a pokračujte…“).
- **Pravý sloupec:**
  - **Zelené/teal potvrzení** (světle teal pruh v horní části karty): ikona zaškrtnutí v kroužku + text `Subjekt nalezen`.
  - **Karta firmy** (bílá, šedý rámeček): tučně `Google Czech Republic s.r.o.`; adresa `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `Česká Republika`; `IČO: 27604977`; `DIČ: CZ27604977`.
  - Spodní oddělený pruh karty firmy s odkazem `Upravit` (ikona tužky, teal text).
  - Pod kartou: `Zařazení subjektu: Ziskový` s teal ikonou „i“ (info tooltip).
  - Teal tlačítko `Pokračovat` přes celou šířku.
  - Text `Není to vaše společnost ? Zadejte IČO znovu` (tučně) a pod ním bílé ohraničené tlačítko `Zadat znovu` (teal text).
- **Patička:** odkazy Podmínky užívání, Obchodní podmínky, Provozovatel; copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Uživatel odešle IČO v kroku Základní údaje → systém ověří IČO v rejstříku → najde subjekt → zobrazí stav `Subjekt nalezen` s kartou firmy a potvrzením.
2. Uživatel zkontroluje údaje (název, adresa, IČO, DIČ, zařazení subjektu).
3. **Pokračování:** klik `Pokračovat` → další krok registrace = Smluvní dokumenty (`business/registrace/dokonceni-registrace-smluvni-dokumenty`).
4. **Není to moje společnost:** klik `Zadat znovu` (nebo `Upravit`) → návrat na zadání státu a IČO (upravení údajů / jiné IČO).
5. **Zobrazení vysvětlení zařazení:** klik na info ikonu u `Zařazení subjektu: Ziskový` → pravděpodobně tooltip (obsah nedoložen).
6. Úprava údajů odkazem `Upravit` → obrazovka/forma úpravy subjektu není na této stránce doložena.

## Formuláře, pole a tabulky
- Žádná editovatelná pole ve výchozím stavu (jen read-only karta firmy).
- **Karta firmy (data):** název (`Google Czech Republic s.r.o.`), ulice a číslo (`Stroupežnického 3191/17`), PSČ a město (`150 00 Praha 5 - Smíchov`), stát (`Česká Republika`), `IČO: 27604977`, `DIČ: CZ27604977`, `Zařazení subjektu: Ziskový`.
- **Akce:** `Pokračovat` (primární, teal), `Upravit` (odkaz v kartě), `Zadat znovu` (sekundární outline).

## Pravidla a validace
- Údaje firmy se načítají/ předvyplňují z rejstříku podle IČO a státu.
- Text: „uživatel je needituje“ — v rozporu s odkazem `Upravit` na screenshotu (možná jen náhled budoucí úpravy nebo úprava jiných údajů).
- Pokračovat lze jen po nalezení subjektu (tento stav je úspěch po ověření).
- Zařazení subjektu je metadata z rejstříku (příklad: `Ziskový`).

## Navigace a vazby
- Předchozí krok: `business/registrace/vyplneni-statu-a-ica` (zadání státu a IČO).
- Další krok: `business/registrace/dokonceni-registrace-smluvni-dokumenty` (smluvní dokumenty).
- Alternativní stav při nenalezení: `business/registrace/spolecnost-nebyla-nalezena`; při již registrované firmě: `business/registrace/spolecnost-byla-jiz-zaregistrovana`.
- Navazující stránka: `business/registrace/spolecnost-byla-nalezena-proces-doplneni-nalezitosti` (pro chybějící náležitosti).

## Data a entity
- **Subjekt z rejstříku (firma):** název, adresa (ulice, číslo, PSČ, město, stát), IČO, DIČ, zařazení subjektu (např. Ziskový), případně právní forma (odkaz na úpravu).
- **Registrace firmy:** vazba mezi přihlášeným uživatelem a ověřeným subjektem.

## Obrázky (co na nich skutečně je)
- **1. Společnost byla nalezena** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-019-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-019-clean.png
  - Zobrazuje vizuálně popsáno výše: zelený/teal pruh `Subjekt nalezen` (s ikonou ✓), kartu `Google Czech Republic s.r.o.` s adresou, IČO `27604977`, DIČ `CZ27604977`, odkaz `Upravit`, řádek `Zařazení subjektu: Ziskový` s info ikonou, teal `Pokračovat`, text „Není to vaše společnost ? Zadejte IČO znovu“ a outline tlačítko `Zadat znovu`, patička.
  - **Potvrzuje text** v tom, že jde o stav po úspěšném ověření s údaji firmy a tlačítkem Pokračovat vedoucím k dalšímu kroku.
  - **Rozchází se:** text říká „zelené potvrzení Společnost nalezena“ → screenshot má teal pruh s textem `Subjekt nalezen`; text neuvádí odkaz `Upravit` (a tvrdí, že údaje nejsou editovatelné) ani druhou variantu `Zadat znovu` (tu zmiňuje až stránka „Společnost byla již zaregistrována“); text neuvádí `Zařazení subjektu: Ziskový`.

## Rozpory a otevřené otázky
- Text „zelené potvrzení Společnost nalezena“ vs. screenshot `Subjekt nalezen`.
- Text „údaje se předvyplňují z rejstříku, uživatel je needituje“ vs. přítomný odkaz `Upravit` na kartě firmy.
- Text nezmiňuje `Zařazení subjektu: Ziskový` ani info tooltip.
- Není doloženo, co konkrétně otevírá `Upravit` (jiná obrazovka? modal úprav? jen info?) a zda se jím mění rejstříkové nebo jen doplňované údaje.
- Chybí popis, jak se liší stav „Společnost byla nalezena“ od „Společnost byla nalezena – proces doplnění náležitostí“.

## Poznámka pro krokovou vizualizaci
- `Ověření IČO“ → (nalezeno) → `Subjekt nalezen (karta firmy)`.
- Z `Subjekt nalezen`: hrana `Pokračovat` → `Smluvní dokumenty`.
- Z `Subjekt nalezen`: hrana `Zadat znovu` / `Upravit` → `Základní údaje (stát + IČO)`.
- Volitelný uzel `Info „Zařazení subjektu“ tooltip`.
- Větev při chybějících náležitostech → `Proces doplnění náležitostí`.

## Tooling potřeba v Atrium
- Read-only datový panel entity (firma z rejstříku) s poli název/adresa/IČO/DIČ/zařazení a akcemi (Pokračovat, Upravit, Zadat znovu).
- Barevné stavy hlášení (success teal/zelená vs. warning oranžová vs. error červená) a ikony (check/error/info).
- Evidence rozporu mezi textem a screenshotem (needituje vs. Upravit).
