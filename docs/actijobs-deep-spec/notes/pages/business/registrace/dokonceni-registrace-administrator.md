# Dokončení registrace - Administrátor

- **ID:** `business/registrace/dokonceni-registrace-administrator`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-administrator
- **Důvěryhodnost:** střední — čistý screenshot potvrzuje pole i layout, ale text tvrdí, že e-mail nelze měnit (na screenshotu vypadá jako běžné editovatelné pole) a chybí doložení validací a chování po odeslání.

## Shrnutí
Krok registrace, ve kterém se doplňují kontaktní údaje administrátora účtu (jméno, příjmení, e-mail, telefon). Administrátor je hlavní uživatel firemního prostředí: komunikuje s provozovatelem portálu, spravuje uživatele a kontaktní osoby, nastavuje práva a objednává služby. Po odeslání `Pokračovat` registrace přechází k poslednímu potvrzení úspěšné registrace.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (`frantisek.navak` v hlavičce — přihlášený zakladatelský účet z registrace). Doplňuje údaje administrátora; e-mail zůstává z registrace.
- **Administrátor** (role vznikající tímto krokem): hlavní uživatel firemního prostředí; přidává další uživatele a kontaktní osoby, nastavuje uživatelům práva a objednává služby; může být kontaktní osobou směrem k uchazečům v inzerovaných nabídkách.
- **Provozovatel portálu**: protistrana komunikace administrátora.

## Obrazovky a stavy
### Krok „Dokončení registrace – Administrátor“ (business-017-clean.png)
- **Hlavička:** logo ActiJobs vlevo; vpravo blok burger + uživatel `frantisek.navak`.
- **Karta:** `Dokončení registrace` / `Administrátor`.
- **Levý instrukční panel** (světle šedá karta se 3 teal puntíky):
  1. „Administrátor je osoba pro komunikaci mezi Vaší společností a provozovatelem portálu“
  2. „Administrator jako hlavní uživatel spravuje firemní prostředí. Přidává další uživatele a kontaktní osoby. Dále nastavuje uživatelům práva a objednává služby.“
  3. „Zároveň může být administrátor kontaktní osobou směrem k uchazečům v inzerovaných nabídkách“
- **Pravý sloupec – formulář:**
  - `Jméno *` — textové pole, hodnota `Josef`.
  - `Příjmení *` — textové pole, hodnota `Šefík`.
  - `Email *` — textové pole, předvyplněné `josef.sefik@google.com`.
  - `Telefon *` — pole s předvolbou: vlevo šedý box s vlaječkou ČR a šipkou dolů, vpravo textové pole `602 356 700`.
  - Teal tlačítko `Pokračovat` přes celou šířku.
- **Patička:** Podmínky užívání, Obchodní podmínky, Provozovatel; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

### Navazující stav
- Po odeslání `Pokračovat` pravděpodobně přechod na krok `Registrace společnosti proběhla úspěšně` (business-018-clean.png), kde je v hlavičce už `J Šefík` — potvrzuje, že administrátor je nový hlavní uživatel.

## Uživatelský průběh (kroky)
1. Uživatel se dostane na poslední krok registrace (po inzertním profilu / smluvních dokumentech) → zobrazí se formulář `Administrátor` s předvyplněným e-mailem z registrace.
2. Uživatel vyplní `Jméno *` (`Josef`), `Příjmení *` (`Šefík`), zkontroluje `Email *` (`josef.sefik@google.com`, neměnitelný), vyplní `Telefon *` včetně předvolby země (`602 356 700`) → klik `Pokračovat`.
3. Validace: povinná pole označená `*` (Jméno, Příjmení, Email, Telefon); pokus odeslat prázdné/neplatné pole → chybová validace (konkrétní hlášky nejsou doloženy).
4. Odeslání → systém uloží administrátora účtu (kontaktní údaje, role admin) → zobrazí se potvrzení `Registrace společnosti proběhla úspěšně` s hlavičkou `J Šefík` a volbami `Objednávka služeb` / `Home`.
5. Větev změny e-mailu: dle textu e-mail zůstává z registrace a nelze ho zde měnit; jeho změna patří do správy uživatelských účtů (`Uživatelské účty`).

## Formuláře, pole a tabulky
- **Jméno \*** — text, povinné, příklad `Josef`.
- **Příjmení \*** — text, povinné, příklad `Šefík`.
- **Email \*** — e-mail, povinné, předvyplněné z registrace (`josef.sefik@google.com`), dle textu needitovatelné (na screenshotu bez zřetelně odlišného disabled stylu).
- **Telefon \*** — telefon s předvolbou země (select s vlaječkou ČR + šipka), povinné, příklad `602 356 700`.
- **Tlačítko `Pokračovat`** — odešle údaje administrátora.
- Tabulky: žádné.

## Pravidla a validace
- Povinná pole: Jméno, Příjmení, Email, Telefon (všechna s `*`).
- E-mail je vázán na registrační účet a nelze ho v tomto kroku změnit; změna patří do správy uživatelských účtů.
- Administrátor je jediná hlavní role firemního prostředí: spravuje uživatele, kontaktní osoby, práva a objednávky služeb; může vystupovat jako kontaktní osoba k uchazečům.
- Není uvedena validace formátu telefonu/e-mailu ani pravidla pro diakritiku jména.

## Navigace a vazby
- Předchozí krok: `business/registrace/dokonceni-registrace-inzertni-profil` (případně smluvní dokumenty – pořadí kroků není na této stránce plně doloženo; instrukce v inzertním profilu říkají „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“).
- Další krok: `business/registrace/registrace-spolecnosti-probehla-uspesne` (`Registrace společnosti proběhla úspěšně`) → odtud `Objednávka služeb` (nákup služeb) nebo `Home`.
- Související stránka: [Uživatelské účty](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL) — správa uživatelů a změna e-mailu.

## Data a entity
- **Administrátor účtu (uživatel):** jméno `Josef`, příjmení `Šefík`, e-mail `josef.sefik@google.com` (z registrace), telefon `602 356 700` (+ předvolba země), role administrátor.
- **Firemní účet / registrace:** vazba administrátora na firmu; po dokončení se v hlavičce zobrazuje `J Šefík`.

## Obrázky (co na nich skutečně je)
- **1. Dokončení registrace – administrátor** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-017-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-017-clean.png
  - Zobrazuje hlavičku s `frantisek.navak`, kartu `Dokončení registrace / Administrátor`, levý instrukční panel se 3 body o roli administrátora, vpravo pole `Jméno *` = `Josef`, `Příjmení *` = `Šefík`, `Email *` = `josef.sefik@google.com`, `Telefon *` s vlaječkou ČR a hodnotou `602 356 700`, teal `Pokračovat`, patičku.
  - **Potvrzuje text** v polích Jméno, Příjmení, E-mail, Telefon, Pokračovat i v popisu role administrátora.
  - **Rozchází se / nedoloženo:** text tvrdí „E-mail (předvyplněný, nelze měnit)“ — na screenshotu má pole `Email *` stejný bílý vzhled s šedým rámečkem jako ostatní editovatelná pole, bez vizuálního znaku disabled. Text uvádí poznámku pro vývoj, ne uživatelskou hlášku.

## Rozpory a otevřené otázky
- Vizuální odlišení needitovatelného e-mailu není na screenshotu patrné (může být funkčně read-only, ale design to nekomunikuje).
- Chybí chybové stavy validace (prázdná pole, neplatný telefon/e-mail) a chování při odeslání.
- Není na této stránce výslovně doloženo pořadí kroků: administrátor vs. inzertní profil vs. smluvní dokumenty (obsahově je administrátor „poslední krok“, ale odkaz „Související“ míří na `Uživatelské účty`, ne na předchozí krok).
- Není vysvětleno, proč v hlavičce zůstává `frantisek.navak`, když se zakládá administrátor `Josef Šefík` (pravděpodobně zakladatelský účet z registrace vs. nový admin; po dokončení se hlavička mění na `J Šefík` dle obr. 018).
- Text píše „Administrator“ bez diakritiky (přepis v panelu na screenshotu), kosmetika.

## Poznámka pro krokovou vizualizaci
- `Dokončení registrace – Administrátor` (formulář: Jméno, Příjmení, Email read-only, Telefon s předvolbou) → klik `Pokračovat` → `Validace povinných polí`.
- Po úspěchu → `Registrace společnosti proběhla úspěšně` (hlavička `J Šefík`) → volba `Objednávka služeb` | `Home`.
- Vedlejší odkaz: `Uživatelské účty` (správa účtů, změna e-mailu).
- Datová vazba: vytvoření role Administrátor s kontaktními údaji a napojením na firemní účet.

## Tooling potřeba v Atrium
- Formulář se 4 poli (jméno, příjmení, read-only e-mail, telefon s předvolbou země) a povinnostmi.
- Model role Administrátor a jejích oprávnění (správa uživatelů, práv, objednávek služeb, kontaktní osoba).
- Přechod na success obrazovku s novým uživatelem v hlavičce (změna identity po dokončení registrace).
