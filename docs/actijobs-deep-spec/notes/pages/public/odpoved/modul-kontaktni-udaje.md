# Modul - Kontaktní údaje

- **ID:** `public/odpoved/modul-kontaktni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje
- **Důvěryhodnost:** střední – 4 screenshoty pokrývají deklarované stavy, ale stav „Neúplné údaje“ na screenshotu ukazuje něco jiného než text (chybová validace e-mailu místo chybějících polí) a „Read-only stav“ je vizuálně téměř shodný s „Vyplněné údaje“ (obojí má tlačítko `Upravit`).

## Shrnutí
Modul kontaktních údajů uvnitř odpovědi na nabídku. Údaje se ukládají k profilu uchazeče a při dalších odpovědích se předvyplňují. Modul má stavy prázdný, vyplněný, neúplný (blokuje odeslání) a read-only (zamčený, např. u již odeslané odpovědi).

## Aktéři a oprávnění
- Uchazeč v modulu `Odpověď` – nepřihlášený (prázdný stav s výzvou `Přihlaste se nebo se zaregistrujte`) i přihlášený (předvyplněné údaje z profilu).
- Editace údajů v odpovědi se propisuje do profilu uchazeče (poznámka pro vývoj).
- Read-only stav brání úpravám (např. u odpovědi již odeslané).

## Obrazovky a stavy
### Stav 1 – Prázdný stav (obrázek 1)
- Hlavička bloku `Kontaktní údaje` s ikonou průkazky vlevo na světle šedém pruhu.
- Dvousloupcový formulář: `Jméno *` | `Příjmení *`; `Email *` | `Telefon` (s výběrem předvolby – česká vlajka + šipka). Všechna pole prázdná. Hvězdičky u povinných polí teal.
- Pod oddělovačem dole uprostřed odkaz `Přihlásit se nebo Registrovat` (teal).
- Žádné tlačítko `Upravit`.

### Stav 2 – Vyplněné údaje (obrázek 2)
- Hlavička `Kontaktní údaje` + vpravo tlačítko `Upravit` (bílý button s teal ikonou tužky a textem).
- Read-only řádky s ikonami: `Jméno a příjmení` → `František Omajda`; `Email` → `frantisek.omajda@seznam.cz`; `Telefon` → `+420 731 2569 8452`.
- Dole stále odkaz `Přihlásit se nebo Registrovat` (to odpovídá nepřihlášenému uživateli s předvyplněnými/uloženými údaji).

### Stav 3 – Neúplné údaje (obrázek 3)
- Stejný formulář jako stav 1, ale vyplněná pole: `Jméno *` = `František`, `Příjmení *` = `Omajda`, `Email *` = `frantisek.omajda@seznam.cz`, `Telefon` = `+420 731 2569 8452` (s předvolbou `+420`).
- Pole Email má červený rámeček a pod ním červený text validace: `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.` (část „Přihlaste se“ je teal odkaz).
- Dole odkaz `Přihlásit se nebo Registrovat`.
- Text definuje tento stav jako „část údajů chybí“ s upozorněním, že údaje nejsou vyplněné, a blokací odeslání – to screenshot neukazuje (viz rozpory).

### Stav 4 – Read-only stav (obrázek 4)
- Vizuálně prakticky shodný se stavem 2: hlavička `Kontaktní údaje` + vpravo tlačítko `Upravit`; řádky `Jméno a příjmení` → `František Omajda`, `Email` → `frantisek.omajda@seznam.cz`, `Telefon` → `+420 731 2569 8452`.
- Na rozdíl od stavu 2 **chybí** dole odkaz `Přihlásit se nebo Registrovat` (to je jediný vizuální rozdíl) – odpovídá přihlášenému uživateli.
- Tlačítko `Upravit` je však stále viditelné, ačkoli text tvrdí, že údaje jsou zamčené a nelze je měnit.

## Uživatelský průběh (kroky)
1. Uživatel otevře odpověď na nabídku → v modulu `Kontaktní údaje` vidí podle stavu buď prázdný formulář, vyplněné read-only údaje, nebo neúplné údaje.
2. **Prázdný stav:** vyplní `Jméno *`, `Příjmení *`, `Email *`, volitelně `Telefon` (s předvolbou) → nebo klikne na `Přihlásit se nebo Registrovat` → přihlášení/registrace → návrat do odpovědi.
3. **Vyplněné údaje:** klik na `Upravit` → otevře se modal `Upravit kontaktní údaje` (viz navazující stránka) → uloží změny → údaje se aktualizují v odpovědi i v profilu uchazeče.
4. **Neúplné údaje:** systém upozorní, že údaje nejsou vyplněné / e-mail je již registrovaný → nedovolí odeslat odpověď, dokud uživatel údaje nedoplní (resp. vyřeší kolizi e-mailu přihlášením nebo jiným e-mailem).
5. **Read-only stav (již odeslaná odpověď):** údaje jsou zamčené, nelze je měnit.
6. Při další odpovědi se údaje z profilu předvyplní (nemusí se vyplňovat znovu).

## Formuláře, pole a tabulky
- `Jméno *` – text, povinné.
- `Příjmení *` – text, povinné.
- `Email *` – text/e-mail, povinné; validace formátu a jedinečnosti účtu.
- `Telefon` – nepovinné; výběr předvolby (vlajka CZ + dropdown) + číslo; zobrazuje se formát `+420 731 2569 8452`.
- Tlačítko `Upravit` (v read-only zobrazení), odkaz `Přihlásit se nebo Registrovat`.
- Chybová zpráva pod e-mailem: `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`

## Pravidla a validace
- Povinná pole označena `*`: Jméno, Příjmení, Email. Telefon nepovinný.
- Neúplné údaje blokují odeslání odpovědi (text).
- E-mail nesmí patřit jinému registrovanému účtu → chyba `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`
- Změna údajů v odpovědi se ukládá do profilu uchazeče a předvyplní se při dalších odpovědích.
- Read-only stav u již odeslané odpovědi (údaje nelze měnit).
- Formát telefonu se zobrazuje s mezinárodní předvolbou `+420`.

## Navigace a vazby
- Součást modulu `Odpověď` (`detail-odpovedi`).
- Modaly: `Upravit kontaktní údaje` (tlačítko `Upravit`), `Přihlášení`/`Registrace` (odkaz `Přihlásit se nebo Registrovat`).
- Související stránky: `Modální okna – Upravit kontaktní údaje`, `Modul kontaktní údaje - Přihlášení a Registrace`.

## Data a entity
- **Profil uchazeče:** jméno, příjmení, e-mail, telefon (předvolba + číslo).
- **Odpověď:** vazba na kontaktní údaje použité v odpovědi; příznak odesláno (read-only).

## Obrázky (co na nich skutečně je)
1. **Kontaktní údaje – prázdné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/AlPimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/AlPimage.png
   - Blok `Kontaktní údaje` s prázdnými poli Jméno*, Příjmení*, Email*, Telefon (CZ vlajka) a odkazem `Přihlásit se nebo Registrovat`.
   - Potvrzuje text prázdného stavu.
2. **Kontaktní údaje – vyplněné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/8J7image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/8J7image.png
   - Read-only řádky `Jméno a příjmení` / `Email` / `Telefon` s hodnotami, tlačítko `Upravit` vpravo v hlavičce, dole `Přihlásit se nebo Registrovat`.
   - Potvrzuje text (vyplněné údaje, odkaz `Upravit`). Drobnost: text uvádí jen „odkaz Upravit“, screenshot má button s ikonou.
3. **Kontaktní údaje – neúplné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/yA3image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yA3image.png
   - Vyplněný formulář (František, Omajda, frantisek.omajda@seznam.cz, +420 731 2569 8452) s červeným rámem kolem Emailu a chybou `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`, dole `Přihlásit se nebo Registrovat`.
   - **Rozchází se s textem:** text popisuje „část údajů chybí“ a upozornění na nevyplněné údaje; screenshot ukazuje vyplněná pole a chybu duplicitního e-mailu.
4. **Kontaktní údaje – read-only** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/VXKimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/VXKimage.png
   - Stejné read-only řádky jako obr. 2, tlačítko `Upravit` stále přítomné, **bez** odkazu `Přihlásit se nebo Registrovat`.
   - **Rozchází se s textem:** text říká „údaje jsou zamčené a nelze je měnit“, ale screenshot zobrazuje aktivně vypadající tlačítko `Upravit`; rozdíl proti vyplněnému stavu je jen absence odkazu na přihlášení/registraci.

## Rozpory a otevřené otázky
- „Neúplné údaje“: text = chybějící údaje blokují odeslání; screenshot = vyplněná pole a chyba „e-mail je již registrovaný“ (ve skutečnosti jde o kolizi e-mailu, nikoli neúplné údaje). Chybí screenshot skutečně chybějících povinných polí.
- „Read-only stav“: text = zamčené údaje; screenshot = stále tlačítko `Upravit`, rozdíl jen v chybějícím odkazu `Přihlásit se nebo Registrovat`. Není jasné, čím se read-only stav vizuálně pozná (disabled pole? skryté Upravit?).
- Obr. 2 a 4 jsou téměř identické; není popsán rozdíl mezi „vyplněné“ a „read-only“ kromě přítomnosti přihlašovacího odkazu.
- Není vysvětleno, proč jsou u obr. 2 a 4 různé hodnoty příjmení (Omajda vs. mockup dříve Pracant v modalu) – mockup data.
- Text zmiňuje „například u odpovědi již odeslané“ pro read-only, ale chování po odeslání není na screenshotu zdokumentováno.

## Poznámka pro kroková vizualizace
- `Odpověď (nepřihlášený) → Modul Kontaktní údaje – prázdný stav → Vyplnit Jméno/Příjmení/Email/Telefon` / `Klik „Přihlásit se nebo Registrovat“ → Přihlášení/Registrace`.
- `Modul Kontaktní údaje – vyplněný stav → Klik „Upravit“ → Modal Upravit kontaktní údaje → Uložit → Aktualizované údaje (i v profilu)`.
- `Modul Kontaktní údaje – vyplněný stav → Upravit e-mail na již existující → Chyba validace „Na tento email je již registrovaný účet…“ → Oprava/ Přihlášení`.
- `Modul Kontaktní údaje – neúplné údaje → Blokace odeslání → Doplnění údajů → Povolení odeslání` (dle textu; chybí vizuál).
- `Odpověď odeslána → Modul Kontaktní údaje – read-only (zamčeno)`.

## Tooling potřeba v Atrium
- Komponenta kontaktních údajů s více stavy (empty form / filled read-only s Upravit / validation error / read-only locked) a napojením na profil uchazeče.
- Validace povinných polí a jedinečnosti e-mailu s inline chybovou zprávou.
- Telefonní pole s výběrem předvolby (vlajka + číslo) a formátováním `+420 …`.
- Vnořené modaly pro úpravu údajů a přihlášení/registraci.
