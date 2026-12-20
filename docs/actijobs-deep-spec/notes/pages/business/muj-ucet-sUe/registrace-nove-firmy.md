# Registrace nové firmy

- **ID:** `business/muj-ucet-sUe/registrace-nove-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/registrace-nove-firmy
- **Důvěryhodnost:** vysoká — text i 5 screenshotů popisují stejný 5krokový tok (země+IČO → načtení z rejstříku → potvrzení → výsledek); drobné rozdíly v pojmenování tlačítek (text „Upravit“ jako tlačítko, screenshot odkaz v kartě).

## Shrnutí
Stránka `Dokončení registrace` slouží k přidání další firmy k existujícímu inzertnímu účtu bez nové registrace. Uživatel vybere zemi a zadá IČO, systém automaticky načte údaje firmy z rejstříku, uživatel je potvrdí a odešle firmu ke schválení (schvaluje se ve všední dny, max. 48 hodin).

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (na screenshotu `frantisek.navak`, zvonek s badge `26`), účet v sekci `Můj účet`.
- Vstup z výpisu firem tlačítkem `+ Přidat firmu`.
- Uživatel musí potvrdit, že je vlastníkem firmy nebo je oprávněn přidat firmu k účtu.

## Obrazovky a stavy
Společný layout kroků 1–3: hlavička ActiJobs Business, breadcrumb `ActiJobs · Účet · Subjekty a firmy · Registrace nové firmy`, bílá karta s nadpisem `Dokončení registrace` a podtitulem `Základní údaje`. Vlevo světlý panel s teal odrážkami:
- „Zadejte v jaké zemi Vaše společnost podniká a má sídlo“
- „Zadejte IČO Vaší společnosti a my Vám automaticky vyplníme údaje společnosti“
- „Potvrďte správnost údajů a pokračujte v dokončení registrace na druhý krok, kde vyplníte nastavení společnosti.“

1. **Krok 1 — prázdný formulář** (obr. 1): vpravo pole `Naše společnost je z *` (select s českou vlajkou, hodnota `Česká Republika`), `IČO společnosti *` (prázdný text input), teal tlačítko `Pokračovat`.
2. **Krok 2 — vyplněné IČO** (obr. 2): stejný formulář, `IČO společnosti *` = `27604977`.
3. **Krok 3 — společnost nalezena** (obr. 3): vpravo karta s teal hlavičkou `Společnost nalezena` (ikona check v kroužku) a údaji: `Google Czech Republic s.r.o.`, `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604977`; v patičce karty odkaz s tužkou `Upravit`. Pod kartou `Zařazení subjektu: Ziskový` s info ikonou. Dále teal tlačítko `Pokračovat`, text `Není to vaše společnost ? Zadejte IČO znovu` a outline tlačítko `Zadat znovu`.
4. **Krok 4 — potvrzení** (obr. 4): přes stránku modal `Registrace nové firmy` (teal X v hlavičce). Oranžový alert `Po registraci bude firma odeslána ke schválení` / `Při schvalování prověřujeme zda firma skutečně patří do vašeho portfolia firem`. Text `Opravdu si přejete potvrdit správnost základních údajů firmy a registrovat ji ?`. Rekapitulace: `Google Czech Republic s.r.o.`, `Stroupežnického 3191/17`, `150 00 Praha 5 - Smíchov`, `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604977`, `Zařazení: Ziskový subjekt`. Zaškrtnutý checkbox `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu`. Patička `Zrušit` / `Registrovat` (teal).
5. **Krok 5 — výsledek** (obr. 5): stejný modal, oranžový alert `Firma byla odeslána ke schválení` / `Firma se schvaluje ve všední dny a trvá maximálně 48h`, fajfka v kolečku, `Tato firma byla úspěšně registrována`, `Google Czech Republic s.r.o.`, tlačítko `Ok`.

## Uživatelský průběh (kroky)
1. Uživatel na `Firmy a subjekty – Výpis` klikne `+ Přidat firmu` → otevře se `Dokončení registrace` (Krok 1).
2. Vybere zemi (`Naše společnost je z *`) a zadá `IČO společnosti *` → klikne `Pokračovat`.
3. Systém vyhledá firmu v rejstříku a automaticky doplní údaje → zobrazí kartu `Společnost nalezena` (Krok 3).
   - Větev `Upravit` → otevře editaci načtených údajů (detail není na screenshotu).
   - Větev `Zadat znovu` („Není to vaše společnost ?“) → návrat na zadání IČO (Krok 1/2).
4. Uživatel klikne `Pokračovat` → systém zobrazí potvrzovací modal `Registrace nové firmy` s oranžovým upozorněním a rekapitulací (Krok 4).
5. Uživatel zaškrtne `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu` → klikne `Registrovat` → systém firmu zaregistruje, odešle ke schválení a zobrazí výsledek `Tato firma byla úspěšně registrována` + `Firma byla odeslána ke schválení` (Krok 5).
6. Klik `Ok` → modal se zavře; firma je ve výpisu jako `Neaktivní` s oranžovým alertem „Firma byla odeslána ke schválení“.
7. Větev `Zrušit` / X → zavření modalu bez registrace, návrat na Krok 3.
8. Validace: nevyplněné/povinné pole země a IČO; nenalezená společnost (chybový stav není na screenshotu).

## Formuláře, pole a tabulky
| Krok | Pole / prvek | Povinné | Typ / hodnota |
|---|---|---|---|
| 1 | `Naše společnost je z *` | ano (`*`) | select země, výchozí `Česká Republika` s vlajkou |
| 1 | `IČO společnosti *` | ano (`*`) | text/numerické, příklad `27604977` |
| 1 | `Pokračovat` | — | teal tlačítko |
| 3 | Karta společnosti | — | název, adresa, země, IČO, DIČ; odkaz `Upravit` |
| 3 | `Zařazení subjektu` | — | hodnota `Ziskový` (+ info ikona) |
| 3 | `Pokračovat` / `Zadat znovu` | — | teal tlačítko / outline tlačítko |
| 4 | Checkbox potvrzení vlastnictví | ano (označen) | `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu` |
| 4 | `Zrušit` / `Registrovat` | — | outline / teal |

## Pravidla a validace
- Údaje firmy se doplní automaticky z rejstříku podle země + IČO.
- Potvrzení vlastnictví/oprávnění je vyžadováno před registrací (checkbox je na screenshotu zaškrtnutý).
- Po registraci je firma odeslána ke schválení; schvaluje se ve všední dny, maximálně 48 hodin; při schvalování se prověřuje, zda firma skutečně patří do portfolia firem uživatele.
- Firma po registraci není okamžitě aktivní — čeká na schválení.
- Chování při neplatném IČO / firmě nenalezené v rejstříku není na stránce popsáno.

## Navigace a vazby
- Vstup: `Firmy a subjekty – Výpis` → `+ Přidat firmu`; breadcrumb zpět na `Subjekty a firmy`.
- Související: [Firmy a subjekty – Výpis](firmy-a-subjekty-vypis.md), [Detail firmy](detail-firmy.md).
- Po `Ok` návrat na výpis firem (firma ve stavu „Firma byla odeslána ke schválení“).

## Data a entity
- Firma: název, adresa (ulice, PSČ, město), země, IČO, DIČ, zařazení subjektu (Ziskový), stav schválení.
- Zdroj dat: veřejný rejstřík (automatické vyplnění).
- Tiket na schválení vazby firmy na hlavní firmu (viz stránka Výpis).
- Notifikace (badge 26), uživatel účtu.

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Registrace nové firmy – prázdný formulář** — `subjekty-reg-01-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-reg-01-v2.png — Dokončení registrace, `Naše společnost je z *` = Česká Republika, prázdné `IČO společnosti *`, tlačítko Pokračovat. Potvrzuje text.
2. **Registrace nové firmy – vyplněné IČO** — `subjekty-reg-02-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-reg-02-v2.png — stejná obrazovka s IČO `27604977` (vidět v contact sheetu). Potvrzuje text.
3. **Registrace nové firmy – společnost nalezena** — `subjekty-reg-03-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-reg-03-v2.png — karta `Společnost nalezena` s Google Czech Republic s.r.o., adresou, IČO/DIČ, `Upravit`, `Zařazení subjektu: Ziskový`, `Pokračovat`, `Zadat znovu`. Potvrzuje text.
4. **Registrace nové firmy – potvrzení** — `subjekty-reg-04-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-reg-04-v2.png — modal `Registrace nové firmy` s oranžovým alertem „Po registraci bude firma odeslána ke schválení“, rekapitulací, zaškrtnutým checkboxem vlastnictví, tlačítky Zrušit/Registrovat. Potvrzuje text.
5. **Registrace nové firmy – výsledek** — `subjekty-reg-05-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-reg-05-v2.png — modal s oranžovým alertem „Firma byla odeslána ke schválení / Firma se schvaluje ve všední dny a trvá maximálně 48h“, fajfkou, „Tato firma byla úspěšně registrována“, „Google Czech Republic s.r.o.“, tlačítko Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text 3. kroku uvádí „tlačítka Upravit, Pokračovat a Zadat znovu“; ve screenshotu je `Upravit` odkaz v patičce karty (s tužkou), `Pokračovat` teal tlačítko a `Zadat znovu` outline tlačítko. Věcně souhlasí.
- Text 4. kroku zmiňuje „potvrzení vlastnictví“, screenshot má zaškrtnutý checkbox `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu`; není vidět, zda je nezaškrtnutý stav blokující.
- Krok 4/5 říká „Tlačítka Zrušit a Registrovat“ — odpovídá.
- Není doložena obrazovka pro „Upravit“ (editace načtených údajů) ani chybové stavy (neplatné IČO, firma nenalezena, nenačtení rejstříku).
- Krok 3 text: „Zařazení subjektu: Ziskový“, modal: „Zařazení: Ziskový subjekt“ — drobný rozdíl labelu.
- „Google Czech Republic s.r.o.“, IČO 27604977, adresa Stroupežnického 3191/17 jsou mock data.

## Poznámka pro kroková vizualizace
- Uzly: `Firmy a subjekty – Výpis` → `Registrace nové firmy: země + IČO` → `Společnost nalezena` → (možnost `Upravit` / `Zadat znovu` zpět na země+IČO) → `Potvrzení registrace (modal)` → `Výsledek: firma odeslána ke schválení` → `Výpis (firma Neaktivní + oranžový alert)`.
- Hrany: `Pokračovat` → načtení z rejstříku; `Pokračovat` z karty → potvrzovací modal; `Registrovat` → výsledek; `Ok` → výpis; `Zrušit`/X → zpět na kartu společnosti; `Zadat znovu` → formulář země/IČO.
- Chybový uzel: firma nenalezena (TBD).

## Tooling potřeba v Atrium
- Vícekrokový wizard s externím načtením dat podle IČO (simulace rejstříku) a mezikrokem „Společnost nalezena“.
- Modální potvrzení s rekapitulací údajů, oranžovým info alertem a povinným checkboxem.
- Stavový automat firmy (čeká na schválení → aktivní/nebyla schválena) provázaný s výpisem.
- Zobrazení breadcrumbu, karty firmy a info panelu s instrukcemi.
