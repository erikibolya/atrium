# Profese – Úprava názvu

- **ID:** `admin/nastaveni-O0t/profese-uprava-nazvu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-uprava-nazvu
- **Důvěryhodnost:** střední až vysoká – dva screenshoty dialogů sedí s textem; chybí však výsledek po uložení, validační hláška a informace, zda je EN skutečně povinné (text to sám označuje za nejasné).

## Shrnutí
Dialog pro úpravu překladů názvu profese nebo kategorie odděleně pro jazyky CS, SK a EN. Otevírá se tlačítkem pro úpravu (ikona tužky) v hlavičce detailu profese/kategorie. Prázdné povinné pole je vizuálně zvýrazněné růžově.

## Aktéři a oprávnění
- Přihlášený admin v detailu profese nebo kategorie v `Nastavení → Datové zdroje → Profese`.
- Může upravit texty pro CS/SK/EN, uložit (`Uložit`) nebo zrušit (`Zrušit` / X). Oprávnění blíže nespecifikována.

## Obrazovky a stavy
**Dialog Úprava názvu profese (obr. 1):**
- Bílý modal na šedém pozadí, hlavička `Úprava názvu profese` (tučně) + vpravo kulaté teal tlačítko X.
- Tři řádky: vlevo šedý blok s kódem jazyka (`CS`, `SK`, `EN`), vpravo bílé vstupní pole:
  - `CS` – `Dělník ve výrobě`
  - `SK` – `Dělník ve výrobě`
  - `EN` – prázdné pole; blok `EN` je růžový (světle růžové pozadí, růžový rámeček a tmavě růžový text) = zvýrazněné povinné/prázdné pole.
- Patička: `Zrušit` (bílé s rámečkem, teal text) a `Uložit` (plné teal, bílý text).

**Dialog Úprava názvu kategorie (obr. 2):**
- Hlavička `Úprava názvu kategorie` + X.
- Řádky: `CS` – `Bankovnictví`, `SK` – `Bankovnictvo`, `EN` – prázdné (blok EN růžový).
- Patička `Zrušit` / `Uložit`.

**Stav po uložení:** na této stránce není vyobrazen (žádný success screen); lze předpokládat zavření dialogu a aktualizaci hlavičky detailu (není doloženo).

## Uživatelský průběh (kroky)
1. V detailu profese/kategorie admin klikne na ikonu tužky v hlavičce (vpravo vedle publikace a zámku) → otevře se dialog `Úprava názvu profese` / `Úprava názvu kategorie` s předvyplněnými překlady (obr. 1/2).
2. Admin upraví hodnoty v polích CS, SK, EN (u kategorie CS `Bankovnictví`, SK `Bankovnictvo`).
3. Klik `Uložit` → uložení změn (jaký obrazec následuje, není na stránce zachyceno; pravděpodobně zavření a aktualizace detailu). Validace: prázdné povinné pole je růžově zvýrazněné (zda blokuje uložení, není doloženo).
4. Klik `Zrušit` nebo X → zavření dialogu bez uložení (předpoklad).

## Formuláře, pole a tabulky
- **Jazykové řádky:** `CS`, `SK`, `EN` – vždy label (kód jazyka) + textové pole s názvem.
- **Profese – příklad:** CS `Dělník ve výrobě`, SK `Dělník ve výrobě`, EN prázdné.
- **Kategorie – příklad:** CS `Bankovnictví`, SK `Bankovnictvo`, EN prázdné.
- **Tlačítka:** `Zrušit` (sekundární), `Uložit` (primární teal), X (zavřít).
- Žádné další fieldy (aliasy, kategorie, vazby jsou jinde).

## Pravidla a validace
- Název se upravuje zvlášť pro každý jazyk (CS, SK, EN).
- Prázdné povinné pole je vizuálně zvýrazněné (v obou dialozích je prázdné EN růžově).
- Změny se ukládají tlačítkem `Uložit`.
- Není vysvětleno, zda je EN povinné (v dialogu není chybová hláška, jen barevné zvýraznění) – otevřená otázka i v textu.
- V mockupu je název „Okno - Uprava názvu“ (bez diakritiky) – vada mockupu, screenshoty mají správně `Úprava názvu…`.

## Navigace a vazby
- Vstup: detail profese (`Profese – Detail profese a aliasy`) nebo detail kategorie (`Profese – Detail kategorie`) → ikona tužky v hlavičce.
- Související: `Profese`, `Profese – Detail profese a aliasy`, `Profese – Detail kategorie`.

## Data a entity
- **Překlad názvu profese/kategorie:** `cs`, `sk`, `en` (řetězce). Příklad profese: Dělník ve výrobě (CS=SK shodné, EN nevyplněno). Příklad kategorie: Bankovnictví (CS), Bankovnictvo (SK), EN nevyplněno.
- Stav vyplnění překladů ovlivňuje „Defaultní stav“ publikace (viz stránka Publikace, odpublikace a zámek: default = nevyplněné názvy ve všech povinných jazycích).

## Obrázky (co na nich skutečně je)
1. **Úprava názvu profese** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-uprava-nazvu-profese.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-uprava-nazvu-profese.png – modal `Úprava názvu profese` s X, řádky CS/SK `Dělník ve výrobě`, prázdné EN s růžovým blokem, tlačítka `Zrušit`/`Uložit`. Potvrzuje text.
2. **Úprava názvu kategorie** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-uprava-nazvu-kategorie.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-uprava-nazvu-kategorie.png – modal `Úprava názvu kategorie` s X, CS `Bankovnictví`, SK `Bankovnictvo`, prázdné EN (růžový blok), `Zrušit`/`Uložit`. Potvrzuje text.

## Rozpory a otevřené otázky
- Není jasné, zda je EN povinné: prázdné pole je růžově zvýrazněné jako povinné, ale v dialogu není žádná vysvětlující hláška ani chybový stav při pokusu o uložení.
- Chybí screenshot výsledku uložení (success modal / návrat do detailu) a chování při nevalidním vstupu.
- Dialog nemá samostatný nadpis s názvem upravované entity (jen typ: profese/kategorie) – není vidět, které profesi/kategorii přesně měním (uživatel to pozná jen podle předvyplněných hodnot).
- Název mockupu „Okno - Uprava názvu“ bez diakritiky (vada mockupu, ne produktu).
- Není popsáno omezení délky ani znakové sady polí.

## Poznámka pro krokovou vizualizaci
- `Detail profese (Dělník ve výrobě)` → klik ikona tužky → `Dialog Úprava názvu profese (CS/SK/EN)`.
- `Dialog Úprava názvu` → úprava EN (prázdné růžové) → `Uložit` → [nevyobrazeno: návrat do detailu s aktualizovanými překlady].
- `Detail kategorie (Bankovnictví)` → klik ikona tužky → `Dialog Úprava názvu kategorie (CS/SK/EN)` → `Uložit`.
- `Dialog Úprava názvu` → `Zrušit` / `X` → zpět do detailu bez uložení.

## Tooling potřeba v Atrium
- Modal s řádky label (kód jazyka) + input pro překlady.
- Stavy pole: vyplněné / prázdné povinné (růžové zvýraznění) / focus.
- Validace povinnosti po jazycích a napojení na stav „Default“ entity.
- Primární/sekundární tlačítka a zavírací X v hlavičce modalu.
