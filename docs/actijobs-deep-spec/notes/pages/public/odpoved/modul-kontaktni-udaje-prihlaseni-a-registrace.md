# Modul kontaktní údaje - Přihlášení a Registrace

- **ID:** `public/odpoved/modul-kontaktni-udaje-prihlaseni-a-registrace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/modul-kontaktni-udaje-prihlaseni-a-registrace
- **Důvěryhodnost:** vysoká pro podobu modalů (2 čitelné screenshoty shodné s modalem `Upravit kontaktní údaje`), střední pro návratový tok (text zmiňuje návrat do odpovědi, screenshot to neukazuje).

## Shrnutí
Stavy modulu kontaktních údajů v odpovědi na nabídku, kdy je potřeba se přihlásit nebo zaregistrovat. Dokumentuje modaly `Přihlášení` (e-mail + heslo, `Zapamatovat si mě`, sociální poskytovatelé, odkaz na registraci) a `Registrace` (e-mail, heslo, potvrzení hesla, potvrzení obchodních podmínek, odkaz na přihlášení). Po registraci se uživatel vrací zpět do odpovědi, aby o ni nepřišel.

## Aktéři a oprávnění
- Nepřihlášený uchazeč, který vyplňuje odpověď na nabídku a klikl v modulu kontaktních údajů na `Přihlásit se nebo Registrovat`.
- Po přihlášení/registraci se stává přihlášeným uchazečem; údaje profilu se pak použijí v odpovědi.

## Obrazovky a stavy
### Stav – Přihlášení (obrázek 1)
- Bílý modal na šedém grid pozadí, hlavička `Přihlášení` + teal kulaté X vpravo nahoře.
- Řada tří tlačítek poskytovatelů: `f` (Facebook, modré), `G` (Google, červené), `in` (LinkedIn, modré), orámovaná světlým rámečkem.
- Oddělovač s textem `Nebo` (šedý, mezi linkami).
- Pole `Váš e-mail *` s placeholderem `napište váš email`.
- Pole `Heslo *` s placeholderem `napište váš email` (chybný placeholder – stejný jako u e-mailu).
- Pod heslem: vlevo zaškrtnutý checkbox `Zůstat přihlášen/a`, vpravo teal odkaz `Zapomenuté heslo`.
- Teal tlačítko `Přihlásit` přes celou šířku (bílý text).
- Oddělovač `Nemáte ještě účet ?` a bílé tlačítko `Registrace` s teal textem (přes celou šířku).

### Stav – Registrace (obrázek 2)
- Hlavička `Registrace` + teal X.
- Stejná trojice `f`, `G`, `in` a oddělovač `Nebo`.
- Pole `Váš e-mail *` – předvyplněno `frantisek.omajda@seznam.cz`.
- Pole `Heslo *` – prázdné.
- Pole `Heslo znova *` – prázdné.
- Zaškrtnutý checkbox `Souhlasím s obchodníma podmínkama` (text „obchodníma podmínkama“ je teal odkaz).
- Teal tlačítko `Registrovat` přes celou šířku.
- Oddělovač `Máte již účet ?` a bílé tlačítko `Přihlásit se` s teal textem.

## Uživatelský průběh (kroky)
1. V modulu `Kontaktní údaje` v odpovědi (nepřihlášený) klikne uživatel na `Přihlásit se` → otevře se modal `Přihlášení`.
2. **Přihlášení e-mailem:** vyplní `Váš e-mail *` a `Heslo *` → případně nechá zaškrtnuté `Zůstat přihlášen/a` → klik `Přihlásit` → přihlášení → návrat do odpovědi s předvyplněnými údaji z profilu (viz `modul-kontaktni-udaje`).
3. **Přihlášení přes poskytovatele:** klik na `f`, `G` nebo `in` → přihlášení přes externího poskytovatele → návrat do odpovědi.
4. **Zapomenuté heslo:** klik na `Zapomenuté heslo` → obnova hesla (cíl není na stránce popsán).
5. **Přechod na registraci:** v modalu Přihlášení klik na `Registrace` → otevře se modal `Registrace` (e-mail může být předvyplněný).
6. **Registrace:** vyplní `Váš e-mail *`, `Heslo *`, `Heslo znova *`, potvrdí `Souhlasím s obchodníma podmínkama` → klik `Registrovat` → účet vytvořen, uživatel přihlášen → vrací se zpět do odpovědi, aby o ni nepřišel.
7. **Přechod zpět na přihlášení:** v modalu Registrace klik na `Přihlásit se` → modal `Přihlášení`.
8. Zavření modalu křížkem X → zpět do modulu Kontaktní údaje (pravděpodobně bez přihlášení).

## Formuláře, pole a tabulky
**Přihlášení:**
- `f` / `G` / `in` – tlačítka sociálního přihlášení.
- `Váš e-mail *` – text/e-mail, povinné, placeholder `napište váš email`.
- `Heslo *` – heslo, povinné, placeholder chybně `napište váš email`.
- `Zůstat přihlášen/a` – checkbox, výchozí zaškrtnutý.
- `Zapomenuté heslo` – odkaz.
- `Přihlásit` – potvrzovací tlačítko; `Registrace` – přepnutí na registraci.

**Registrace:**
- `f` / `G` / `in` – sociální registrace/přihlášení.
- `Váš e-mail *` – povinné, předvyplněno `frantisek.omajda@seznam.cz`.
- `Heslo *` – povinné.
- `Heslo znova *` – povinné, potvrzení hesla.
- `Souhlasím s obchodníma podmínkama` – checkbox, výchozí zaškrtnutý, odkaz na obchodní podmínky.
- `Registrovat` – potvrzovací tlačítko; `Přihlásit se` – přepnutí na přihlášení.

## Pravidla a validace
- Povinná pole označená `*`: e-mail, heslo (a `Heslo znova` u registrace).
- Registrace vyžaduje potvrzení hesla a souhlas s obchodními podmínkami.
- Po registraci se uživatel vrací zpět do odpovědi (aby o ni nepřišel) – explicitní poznámka pro vývoj.
- `Zůstat přihlášen/a` je ve výchozím stavu zaškrtnuté (trvalé přihlášení).
- Validace shody hesel, síly hesla ani chybové zprávy nejsou na stránce uvedeny.

## Navigace a vazby
- Vstup: modul `Kontaktní údaje` v odpovědi (`detail-odpovedi`, `modul-kontaktni-udaje`) → odkaz `Přihlásit se nebo Registrovat`.
- Vzájemné přepínání: `Přihlášení` → `Registrace`; `Registrace` → `Přihlásit se`.
- Související stránka: `Registrace uchazeče` (`https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/registrace`).
- Po úspěchu: návrat do odpovědi na nabídku.

## Data a entity
- **Účet uchazeče:** e-mail, heslo, stav přihlášení (`Zůstat přihlášen/a`), souhlas s obchodními podmínkami, napojení na sociální sítě (Facebook, Google, LinkedIn).
- **Odpověď na nabídku:** rozečtená odpověď, do které se uživatel po registraci vrací.

## Obrázky (co na nich skutečně je)
1. **Přihlášení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/HZ0image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HZ0image.png
   - Modal `Přihlášení` se sociálními tlačítky `f`/`G`/`in`, `Nebo`, poli `Váš e-mail *` a `Heslo *`, checkboxem `Zůstat přihlášen/a`, odkazem `Zapomenuté heslo`, tlačítky `Přihlásit` a `Registrace`.
   - Potvrzuje text (e-mail + heslo, `Zapamatovat si mě` = checkbox `Zůstat přihlášen/a`, sociální poskytovatelé, odkaz na registraci). Drobnost: text používá „Zapamatovat si mě“, screenshot „Zůstat přihlášen/a“. Placeholder hesla chybně „napište váš email“.
2. **Registrace** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Hjpimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Hjpimage.png
   - Modal `Registrace` se sociálními tlačítky `f`/`G`/`in`, `Nebo`, polem `Váš e-mail *` (předvyplněno `frantisek.omajda@seznam.cz`), `Heslo *`, `Heslo znova *`, zaškrtnutým checkboxem `Souhlasím s obchodníma podmínkama`, tlačítky `Registrovat` a `Přihlásit se`.
   - Potvrzuje text (e-mail, heslo, potvrzení hesla, potvrzení obchodních podmínek, odkaz na přihlášení). Screenshoty jsou totožné s obrázky 4 a 5 stránky `modalni-okna-upravit-kontaktni-udaje`.

## Rozpory a otevřené otázky
- Text: „volba Zapamatovat si mě“ vs. screenshot: `Zůstat přihlášen/a`.
- Placeholder pole `Heslo *` je `napište váš email` – zjevná chyba v návrhu.
- Není popsána obnova hesla (`Zapomenuté heslo`), validace hesel, chybové stavy přihlášení/registrace ani chování po kliknutí na X.
- Text zmiňuje návrat po registraci do odpovědi, ale screenshot žádný návratový stav neukazuje.
- Screenshoty jsou duplicitní s jinou stránkou (`modalni-okna-upravit-kontaktni-udaje`).

## Poznámka pro kroková vizualizace
- `Modul Kontaktní údaje (nepřihlášený) → Klik „Přihlásit se“ → Modal Přihlášení`.
- `Modal Přihlášení → Vyplnit e-mail + heslo (+ Zůstat přihlášen/a) → Klik „Přihlásit“ → Přihlášeno → Návrat do odpovědi`.
- `Modal Přihlášení → Klik f|G|in → Sociální přihlášení → Návrat do odpovědi`.
- `Modal Přihlášení → Klik „Zapomenuté heslo“ → Obnova hesla`.
- `Modal Přihlášení → Klik „Registrace“ → Modal Registrace`.
- `Modal Registrace → Vyplnit e-mail, heslo, heslo znova + potvrdit podmínky → Klik „Registrovat“ → Účet vytvořen → Návrat do odpovědi`.
- `Modal Registrace → Klik „Přihlásit se“ → Modal Přihlášení`.
- `Modal Přihlášení/Registrace → Klik X → Zpět do odpovědi`.

## Tooling potřeba v Atrium
- Knihovna auth modálů (Přihlášení/Registrace) s přepínáním mezi sebou, sociálními tlačítky f/G/in, checkboxy (trvalé přihlášení, obchodní podmínky) a odkazy (zapomenuté heslo).
- Mechanismus návratu do rozečteného kontextu (odpovědi) po přihlášení/registraci.
- Placeholder/validace stavů pro formuláře.
