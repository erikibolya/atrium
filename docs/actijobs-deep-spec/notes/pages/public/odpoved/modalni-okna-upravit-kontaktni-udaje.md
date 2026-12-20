# Modální okna - Upravit kontaktní údaje

- **ID:** `public/odpoved/modalni-okna-upravit-kontaktni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modalni-okna-upravit-kontaktni-udaje
- **Důvěryhodnost:** střední – 5 screenshotů (modal úpravy ve třech variacích + Přihlášení + Registrace) je čitelných, ale text u „Stejné okno v jiném stavu“ popisuje jen předvyplněné údaje, zatímco screenshot ukazuje odlišný stav (e-mail neoznačený jako povinný, zašedlé pole).

## Shrnutí
Sada modálních oken obsluhujících kontaktní údaje v odpovědi: `Upravit kontaktní údaje` (otevírá se z modulu kontaktních údajů tlačítkem `Upravit`), jeho chybová varianta při kolizi e-mailu, plus modaly `Přihlášení` a `Registrace` (sociální přihlášení, e-mail/heslo, obchodní podmínky).

## Aktéři a oprávnění
- Uchazeč (přihlášený i nepřihlášený) v rámci modulu `Odpověď`.
- Úprava kontaktních údajů je dostupná z modulu Kontaktní údaje tlačítkem `Upravit`; změny se propisují do profilu uchazeče (viz `modul-kontaktni-udaje`).
- Přihlášení/Registrace slouží k založení nebo přihlášení účtu uchazeče; po registraci se uživatel vrací zpět do odpovědi (viz `modul-kontaktni-udaje-prihlaseni-a-registrace`).

## Obrazovky a stavy
### 1. Modal `Upravit kontaktní údaje` (obrázek 1)
- Bílý modal na šedém grid pozadí, hlavička `Upravit kontaktní údaje` + teal kulaté X vpravo nahoře.
- Svisle řazená pole: `Jméno *` (vyplněno `František`), `Příjmení *` (vyplněno `Pracant`), `Email *` (vyplněno `frantisek.omajda@seznam.cz`), `Telefon` (výběr předvolby s českou vlajkou a šipkou + číslo `731256256`).
- Patička se dvěma tlačítky: `Zavřít` (bílé, teal text) a `Uložit` (teal, bílý text).

### 2. Stejný modal – chyba „E-mail již existuje“ (obrázek 2)
- Stejné uspořádání, hodnoty `František`, `Pracant`, `frantisek.omajda@seznam.cz`, `731256256`.
- Pole `Email *` má červený rámeček; pod ním červená zpráva `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.` (`Přihlaste se` je teal odkaz).
- Tlačítka `Zavřít` / `Uložit`.

### 3. Modal `Upravit kontaktní údaje` – varianta (obrázek 3)
- Stejný modal, ale **Email bez hvězdičky** a jeho pole je zašedlé (disabled/read-only vzhled) s hodnotou `frantisek.omajda@seznam.cz`.
- `Jméno *` = `František`, `Příjmení *` = `Pracant`, `Telefon` = `731256256` (CZ předvolba).
- Tlačítka `Zavřít` / `Uložit`.

### 4. Modal `Přihlášení` (obrázek 4)
- Hlavička `Přihlášení` + teal X.
- Nahoře tři tlačítka poskytovatelů vedle sebe: `f` (Facebook, modré), `G` (Google, červené), `in` (LinkedIn, modré); pod nimi oddělovač `Nebo`.
- Pole `Váš e-mail *` s placeholderem `napište váš email`; pole `Heslo *` s placeholderem `napište váš email` (zjevná chyba placeholderu – stejný text jako u e-mailu).
- Checkbox `Zůstat přihlášen/a` (zaškrtnutý) vlevo a teal odkaz `Zapomenuté heslo` vpravo.
- Teal tlačítko `Přihlásit` (celá šířka); oddělovač `Nemáte ještě účet ?`; bílé tlačítko `Registrace` s teal textem.

### 5. Modal `Registrace` (obrázek 5)
- Hlavička `Registrace` + teal X.
- Stejné tři sociální buttony `f`, `G`, `in`, oddělovač `Nebo`.
- Pole `Váš e-mail *` (předvyplněno `frantisek.omajda@seznam.cz`), `Heslo *`, `Heslo znova *` (prázdná).
- Zaškrtnutý checkbox `Souhlasím s obchodníma podmínkama` (teal text odkazu).
- Teal tlačítko `Registrovat`; oddělovač `Máte již účet ?`; bílé tlačítko `Přihlásit se` s teal textem.

## Uživatelský průběh (kroky)
1. V modulu `Kontaktní údaje` uživatel klikne na `Upravit` → otevře se modal `Upravit kontaktní údaje` s předvyplněnými údaji → upraví pole → `Uložit` → změna se propíše do profilu uchazeče i odpovědi → modal se zavře; `Zavřít`/X modal zavře bez uložení.
2. Uživatel zadá e-mail, který patří jinému účtu → klik `Uložit` → systém zobrazí pod polem Email červené upozornění `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.` → uživatel klikne na odkaz `Přihlaste se` (otevře Přihlášení) nebo zadá jiný e-mail → znovu `Uložit`.
3. Ve variantě s nezměnitelným e-mailem (obr. 3) je pole Email bez hvězdičky a zašedlé → lze měnit jen Jméno, Příjmení, Telefon → `Uložit`.
4. Z modulu Kontaktní údaje klik na `Přihlásit se nebo Registrovat` (nebo z okna s chybou e-mailu na `Přihlaste se`) → otevře se modal `Přihlášení`, resp. `Registrace`.
5. **Přihlášení:** volba sociálního poskytovatele (`f`/`G`/`in`) nebo e-mail + heslo + `Zůstat přihlášen/a` → `Přihlásit` → přihlášení a návrat do odpovědi. Odkaz `Zapomenuté heslo` → obnova hesla (detail není na stránce). Odkaz `Registrace` → přepne na modal Registrace.
6. **Registrace:** volba sociálního poskytovatele nebo vyplnění `Váš e-mail *`, `Heslo *`, `Heslo znova *`, zaškrtnutí `Souhlasím s obchodníma podmínkama` → `Registrovat` → registrace a návrat zpět do odpovědi (dle poznámky pro vývoj v navazující stránce). Odkaz `Přihlásit se` → přepne na modal Přihlášení.

## Formuláře, pole a tabulky
**Upravit kontaktní údaje:**
- `Jméno *` – text, povinné.
- `Příjmení *` – text, povinné.
- `Email *` – text/e-mail, povinné (v obr. 1 a 2); v obr. 3 bez hvězdičky a disabled/zašedlé.
- `Telefon` – nepovinné, předvolba (CZ vlajka + dropdown) + číslo (`731256256`).
- Tlačítka `Zavřít`, `Uložit`.

**Přihlášení:**
- Sociální tlačítka `f` (Facebook), `G` (Google), `in` (LinkedIn).
- `Váš e-mail *` (placeholder `napište váš email`), `Heslo *` (placeholder chybně `napište váš email`).
- Checkbox `Zůstat přihlášen/a` (výchozí zaškrtnuto), odkaz `Zapomenuté heslo`.
- Tlačítka `Přihlásit`, `Registrace`.

**Registrace:**
- Sociální tlačítka `f`, `G`, `in`.
- `Váš e-mail *`, `Heslo *`, `Heslo znova *`.
- Checkbox `Souhlasím s obchodníma podmínkama` (výchozí zaškrtnuto, text s teal odkazem na obchodní podmínky).
- Tlačítka `Registrovat`, `Přihlásit se`.

## Pravidla a validace
- E-mail musí být unikátní mezi účty: jinak chyba `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`
- Povinná pole označena `*`: Jméno, Příjmení, Email (když je editovatelný). Telefon bez hvězdičky.
- Registrace vyžaduje potvrzení hesla (`Heslo znova *`) a souhlas s obchodními podmínkami (checkbox).
- Po registraci se uživatel vrací do rozečtené odpovědi (aby o ni nepřišel).
- Změna kontaktních údajů se propisuje do profilu uchazeče.
- Odkaz `Zapomenuté heslo` existuje, ale jeho cíl není na stránce popsán.

## Navigace a vazby
- Vstup: `Modul – Kontaktní údaje` → tlačítko `Upravit`; odkaz `Přihlásit se nebo Registrovat`; odkaz `Přihlaste se` v chybové zprávě e-mailu.
- Přepínání mezi modaly: `Přihlášení` ↔ `Registrace` (tlačítka `Registrace` / `Přihlásit se`).
- Návrat: po přihlášení/registraci zpět do odpovědi; po uložení údajů zpět do modulu Kontaktní údaje.
- Související stránky: `Modul – Kontaktní údaje`, `Modul kontaktní údaje - Přihlášení a Registrace`, `Registrace uchazeče` (`/books/registrace-a-prihlaseni-0wt/page/registrace`).

## Data a entity
- **Uchazeč / profil:** jméno, příjmení, e-mail, telefon, přihlašovací účet (e-mail + heslo), stav `Zůstat přihlášen/a`, souhlas s obchodními podmínkami, propojení sociálního účtu (Facebook/Google/LinkedIn).
- **Odpověď:** vazba na kontaktní údaje.

## Obrázky (co na nich skutečně je)
1. **Upravit kontaktní údaje** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/7gCimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/7gCimage.png
   - Modal `Upravit kontaktní údaje` s poli Jméno* = František, Příjmení* = Pracant, Email* = frantisek.omajda@seznam.cz, Telefon = 731256256 (CZ), tlačítka `Zavřít` / `Uložit`, X v záhlaví.
   - Potvrzuje text (pole Jméno, Příjmení, E-mail, Telefon a tlačítka Zavřít / Uložit).
2. **Upravit kontaktní údaje – e-mail existuje** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/9N6image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/9N6image.png
   - Stejný modal, Email* s červeným rámečkem a chybou `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.`
   - Potvrzuje text (upozornění pod polem, že e-mail je již registrovaný a nelze ho použít).
3. **Upravit kontaktní údaje – varianta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/EVtimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/EVtimage.png
   - Stejný modal s vyplněnými údaji, ale Email **bez hvězdičky** a pole je zašedlé (disabled/read-only).
   - **Rozchází se s textem:** text říká jen „stejné okno s předvyplněnými údaji“; ve skutečnosti jde o stav s needitovatelným e-mailem (pravděpodobně přihlášený uživatel / e-mail z účtu).
4. **Přihlášení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/HZ0image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HZ0image.png
   - Modal `Přihlášení`: social `f`/`G`/`in`, `Nebo`, `Váš e-mail *`, `Heslo *` (placeholder chybně `napište váš email`), zaškrtnuté `Zůstat přihlášen/a`, `Zapomenuté heslo`, `Přihlásit`, `Nemáte ještě účet ?`, `Registrace`.
   - Potvrzuje text (e-mail + heslo, poskytovatelé, odkaz na registraci); navíc ukazuje `Zůstat přihlášen/a` a `Zapomenuté heslo` (text je uvádí jinde).
5. **Registrace** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Hjpimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Hjpimage.png
   - Modal `Registrace`: social `f`/`G`/`in`, `Nebo`, `Váš e-mail *` (předvyplněn), `Heslo *`, `Heslo znova *`, zaškrtnuté `Souhlasím s obchodníma podmínkama`, `Registrovat`, `Máte již účet ?`, `Přihlásit se`.
   - Potvrzuje text (e-mail, heslo, potvrzení hesla, odkaz na přihlášení); navíc checkbox obchodních podmínek (text ho uvádí na navazující stránce).

## Rozpory a otevřené otázky
- Varianta (obr. 3) vs. text: text popisuje jen „stejné okno s předvyplněnými údaji“, ale screenshot zobrazuje e-mail needitovatelný (bez hvězdičky, zašedlý) – není vysvětleno, kdy tento stav nastane (přihlášený uživatel?).
- Placeholder u pole `Heslo *` v modalu Přihlášení je `napište váš email` – zjevná chyba návrhu/textu.
- Chybí popis validace hesel (minimální délka, shoda `Heslo` a `Heslo znova`), chování `Zapomenuté heslo` a chování sociálního přihlášení (jaký provider, co se stane s rozečtenou odpovědí).
- Text neuvádí checkbox `Souhlasím s obchodníma podmínkama` u modalu na této stránce (je na navazující stránce), screenshot ho má zaškrtnutý defaultně.
- Není popsán úspěch/chyba přihlášení (chybné heslo apod.).
- Text ani screenshot neřeší, zda se modal Upravit kontaktní údaje otevírá i pro nepřihlášeného (na obr. 2 je odkaz Přihlaste se, na obr. 3 ne).

## Poznámka pro kroková vizualizace
- `Modul Kontaktní údaje → Klik „Upravit“ → Modal Upravit kontaktní údaje (předvyplněno) → Úprava polí → Klik „Uložit“ → Aktualizace profilu i odpovědi`.
- `Modal Upravit kontaktní údaje → Zadán existující e-mail → Klik „Uložit“ → Chybový stav „Na tento email je již registrovaný účet…“ → Klik „Přihlaste se“ → Modal Přihlášení`.
- `Modal Upravit kontaktní údaje → Varianta s needitovatelným e-mailem → Úprava Jméno/Příjmení/Telefon → Uložit`.
- `Modul Kontaktní údaje → Klik „Přihlásit se nebo Registrovat“ → Modal Přihlášení ↔ Modal Registrace`.
- `Přihlášení → Zadání e-mailu + hesla / Klik na f|G|in → Klik „Přihlásit“ → Přihlášeno → Návrat do odpovědi`.
- `Registrace → Vyplnění e-mailu, hesla, hesla znova + zaškrtnutí podmínek → Klik „Registrovat“ → Registrováno → Návrat do odpovědi`.
- `Přihlášení → Klik „Zapomenuté heslo“ → Obnova hesla (nedefinováno)`.

## Tooling potřeba v Atrium
- Knihovna modálů s jednotným rámcem (titulek, X, patička s tlačítky) pro úpravu kontaktních údajů, přihlášení a registraci.
- Formulářová validace inline (červený rám pole + chybová zpráva s odkazem) a disabled stav pole.
- Přepínání mezi Přihlášením a Registrací, sociální přihlášení (f/G/in), checkboxy a odkazy.
- Návratový mechanismus „po přihlášení/registraci zpět do rozečtené odpovědi“.
