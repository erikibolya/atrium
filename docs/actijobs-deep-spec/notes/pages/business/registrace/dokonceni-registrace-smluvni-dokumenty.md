# Dokončení registrace - Smluvní dokumenty

- **ID:** `business/registrace/dokonceni-registrace-smluvni-dokumenty`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-smluvni-dokumenty
- **Důvěryhodnost:** vysoká pro obrazovku a dokument (čistý screenshot odpovídá struktuře), střední pro text checkboxu — text uvádí jiný label než screenshot.

## Shrnutí
Krok registrace firmy, ve kterém uživatel potvrzuje, že si přečetl smluvní dokumenty (Obchodní podmínky pro zaměstnavatele) a souhlasí s nimi. Bez zaškrtnutí souhlasu nelze pokračovat na poslední krok registrace (vyplnění administrátora). U dokumentů se eviduje verze a datum odsouhlasení.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (`frantisek.navak` v hlavičce). Může otevřít dokument, zaškrtnout souhlas a pokračovat.
- Bez zaškrtnutí nemůže pokračovat.
- Jiné role nejsou popsány.

## Obrazovky a stavy
### Krok „Dokončení registrace – Smluvní dokumenty“ (business-008-clean.png)
- **Hlavička:** bílá, vlevo logo ActiJobs, vpravo blok burger + uživatel `frantisek.navak`.
- **Karta:** nadpis `Dokončení registrace`, podtitul `Smluvní dokumenty` (šedý), odděleno linkou.
- **Levý panel** (světle šedá karta se třemi teal puntíky):
  1. „Přečtěte si smluvní dokumenty“
  2. „Zaškrtněte, že s dokumenty souhlasíte“
  3. „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“
- **Pravý sloupec:**
  - **Karta dokumentu** (bílá, šedý rámeček): vlevo šedá ikona dokumentu, vedle teal tučný název `Obchodní podmínky pro zaměstnavatele`, pod ním šedý text `Aktuálně platné od 01.12.2024`, vpravo teal šipka `>` (otevření detailu dokumentu).
  - **Checkbox** (prázdný čtvereček) s labelem `Souhlasím se všemi výše uvedenými dokumenty`.
  - **Tlačítko `Pokračovat`** — teal, přes celou šířku, pod checkboxem (v screenshotu nezaškrtnutý stav; validace bez zaškrtnutí dle textu blokuje pokračování).
- **Patička:** Podmínky užívání, Obchodní podmínky, Provozovatel; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

### Chybový/validní stav
- Pokus o pokračování bez zaškrtnutí checkboxu → dle textu „bez zaškrtnutí nelze pokračovat“ (způsob zobrazení — disabled tlačítko vs. chybová hláška — na screenshotu není, tlačítko je vykreslené plnou teal barvou).

## Uživatelský průběh (kroky)
1. Po stavu `Subjekt nalezen` klikne uživatel `Pokračovat` → zobrazí se krok `Dokončení registrace – Smluvní dokumenty`.
2. Uživatel klikne na kartu `Obchodní podmínky pro zaměstnavatele` (šipka >) → otevře se smluvní dokument (větev „Přečíst dokument“; přesná obrazovka dokumentu není na této stránce doložena).
3. Uživatel zaškrtne checkbox `Souhlasím se všemi výše uvedenými dokumenty`.
4. Uživatel klikne `Pokračovat` → systém zaznamená souhlas (verze dokumentu + datum odsouhlasení) → přechod na poslední krok registrace `Dokončení registrace – Administrátor`.
5. **Validace:** pokud checkbox není zaškrtnutý, pokračování není povoleno (systém zobrazí validaci / nepustí dál — přesný mechanismus není ve screenshotu).
6. Uživatel může kliknout na jiný dokument v seznamu (seznam může mít více položek; na screenshotu je jeden).

## Formuláře, pole a tabulky
- **Seznam smluvních dokumentů** (karty): ikona dokumentu, název (`Obchodní podmínky pro zaměstnavatele`), platnost (`Aktuálně platné od 01.12.2024`), šipka pro otevření.
- **Checkbox `Souhlasím se všemi výše uvedenými dokumenty`** — povinné pro pokračování (jedno zaškrtnutí pro všechny uvedené dokumenty).
- **Tlačítko `Pokračovat`** — sekundární krok po zaškrtnutí.
- Text v dosieru uvádí alternativní label „Odesláním potvrzujete, že souhlasíte s obchodními podmínkami“ — na screenshotu NENÍ, viz rozpory.

## Pravidla a validace
- Bez zaškrtnutí checkboxu nelze pokračovat.
- U dokumentů se eviduje verze a datum odsouhlasení („Aktuálně platné od 01.12.2024“ na kartě dokumentu).
- Souhlas je jednotný pro všechny výše uvedené dokumenty (checkbox je společný).
- Není uvedeno, zda se při změně verze dokumentu musí uživatel znovu odsouhlasit (pouze poznámka pro vývoj evidovat verzi a datum).

## Navigace a vazby
- Předchozí krok: `business/registrace/spolecnost-byla-nalezena` (`Subjekt nalezen` → `Pokračovat`).
- Další krok: `business/registrace/dokonceni-registrace-administrator` (poslední krok registrace – informace o administrátorovi).
- Související: `business/registrace/dokonceni-registrace-inzertni-profil` (inzertní profil – dle odkazu „Související“ na stránce; pravděpodobně krok po administrátorovi).
- Detail dokumentu se otevírá z karty dokumentu (šipka `>`).

## Data a entity
- **Smluvní dokument:** název (`Obchodní podmínky pro zaměstnavatele`), platnost od (`01.12.2024`), verze, obsah.
- **Souhlas uživatele/firmy:** příznak zaškrtnutí, datum a čas odsouhlasení, verze odsouhlaseného dokumentu, vazba na uživatele/registraci.

## Obrázky (co na nich skutečně je)
- **1. Smluvní dokumenty** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-008-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-008-clean.png
  - Zobrazuje hlavičku s `frantisek.navak`, kartu `Dokončení registrace / Smluvní dokumenty`, levý instrukční panel se 3 body (Přečtěte si smluvní dokumenty / Zaškrtněte, že s dokumenty souhlasíte / Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi), vpravo kartu `Obchodní podmínky pro zaměstnavatele` s textem `Aktuálně platné od 01.12.2024` a šipkou, nezaškrtnutý checkbox `Souhlasím se všemi výše uvedenými dokumenty`, teal tlačítko `Pokračovat` a patičku.
  - **Potvrzuje text** v rozsahu: krok registrace, seznam dokumentů, checkbox, tlačítko Pokračovat.
  - **Rozchází se:** text uvádí checkbox „Odesláním potvrzujete, že souhlasíte s obchodními podmínkami“ → na obrázku je `Souhlasím se všemi výše uvedenými dokumenty`. Text říká „vlevo postup registrace“ → na obrázku je instrukční panel se 3 odrážkami, ne stepper.

## Rozpory a otevřené otázky
- Label checkboxu: text vs. screenshot („Odesláním potvrzujete…“ vs. „Souhlasím se všemi výše uvedenými dokumenty“).
- „Vlevo postup registrace“ v textu je ve skutečnosti instrukční panel (stejný vzor jako v ostatních krocích registrace) — skutečný stepper kroků (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení) na žádném screenshotu registrace není.
- Není doložena obrazovka otevřeného smluvního dokumentu (jen karta se šipkou).
- Není doloženo, kolik dokumentů se v seznamu může zobrazit (screenshot má 1) a zda lze dokumenty otevřít jen odkazem nebo i celou kartou.
- Vzhled validace při nezaškrtnutém checkboxu není znám (disabled tlačítko / inline chyba / toast).
- Není vysvětleno, zda „Odesláním potvrzujete…“ patří k jinému kroku (např. vstupní registraci) nebo starší verzi designu.

## Poznámka pro krokovou vizualizaci
- `Subjekt nalezen` → `Pokračovat` → `Smluvní dokumenty (krok registrace)`.
- Z uzlů `Smluvní dokumenty`: hrana „Klik na kartu dokumentu“ → `Detail smluvního dokumentu` (větev čtení).
- Uzel `Souhlas checkbox` → zaškrtnout → `Pokračovat` povoleno → `Dokončení registrace – Administrátor`.
- Hrana `Pokračovat bez zaškrtnutí` → `Validace: bez souhlasu nelze pokračovat` (stav chyby, mechanismus TBD).
- Evidence na uzlu: dokument + verze/platnost od + datum odsouhlasení.

## Tooling potřeba v Atrium
- Krok s dokumentovou kartou (název, platnost/verze, odkaz na detail) a povinným checkboxem blokujícím přechod.
- Model evidence souhlasu (verze dokumentu + timestamp odsouhlasení) a vazba na uživatele/firmu.
- Validace blokující Pokračovat a zobrazení chybového stavu (i když není na screenshotu).
