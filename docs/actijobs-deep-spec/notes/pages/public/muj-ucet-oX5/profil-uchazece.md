# Profil uchazeče

- **ID:** `public/muj-ucet-oX5/profil-uchazece`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/profil-uchazece
- **Důvěryhodnost:** nízká (stránka je zjevně neúplný koncept – obsahuje `!!DOPLNIT!!`, nemá žádný obrázek ani popis sekcí; jediné použitelné je obecné behaviorální tvrzení)

## Shrnutí
Rozcestníková/přehledová stránka **Profil uchazeče** má popisovat dovednosti, priority a míru dokončení profilu uchazeče. Účelem profilu je řídit relevanci zobrazovaných nabídek; nedokončený profil snižuje přesnost doporučení. Konkrétní obrazovka, sekce ani interakce nejsou v zadání doloženy.

## Aktéři a oprávnění
- Dle kontextu knihy **Můj účet** jde o přihlášeného uchazeče, který spravuje svůj profil. Další oprávnění nejsou popsána.
- Firma/admin/nepřihlášený – bez informací (nedoloženo).

## Obrazovky a stavy
- **Žádný obrazový podklad.** Dossier výslovně uvádí: „Chybí obrazový podklad samostatné stránky profilu a popis jednotlivých sekcí (dovednosti, priority, historie).“
- Z textu lze pouze odvodit, že stránka má zobrazovat **dovednosti**, **priority** a **míru dokončení profilu**; layout, komponenty, barvy ani stavy nejsou známy.
- Související screenshoty (obr. 2–4 stránky „Rozcestník profilu uchazeče“) ve skutečnosti zobrazují obrazovku **Pracovní profil** s řádky „Úprava profilu / O mně, vzdělání, praxe, znalost jazyků atp.“ a „Požadovaná práce“ – nelze je vydávat za tuto stránku.

## Uživatelský průběh (kroky)
1. Přihlášený uchazeč otevře **Profil uchazeče** (zřejmě z účtu / rozcestníku) → systém zobrazí jeho profil (dovednosti, priority, míra dokončení) → konkrétní obsah neznámý (nedoloženo).
2. Uchazeč doplní/upraví profil → systém přepočítá míru dokončení → přesnější doporučení nabídek (obecné pravidlo z textu, bez kroků UI).
3. Ostatní větve (validace, chybové stavy, modaly) nejsou popsány.

## Formuláře, pole a tabulky
- Nejsou doloženy. Pouze obecně zmíněné oblasti: dovednosti, priority, míra dokončení profilu (historie zmíněna v `!!DOPLNIT!!` jako chybějící popis sekce).

## Pravidla a validace
- Profil určuje, jak relevantní nabídky se uchazeči zobrazují.
- Nedokončený profil snižuje přesnost doporučení.
- Další pravidla/validace nejsou známa.

## Navigace a vazby
- Související stránka: **Rozcestník profilu uchazeče** (`public/muj-ucet-oX5/rozcestnik-profilu-uchazece`).
- Pravděpodobně navazující obrazovky dle jiných stránek knihy: Pracovní profil, Kontaktní údaje, Nastavení účtu (na této stránce neodkazované).

## Data a entity
- **Profil uchazeče**: dovednosti, priority, míra dokončení profilu, (pravděpodobně historie).
- **Nabídka / doporučení**: relevance vůči profilu.
- Konkrétní atributy, typy hodnot a persistence nejsou doloženy.

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky (0 obrázků, žádný contact sheet).

## Rozpory a otevřené otázky
- Stránka je explicitně nedodělaná: `!!DOPLNIT!! Chybí obrazový podklad samostatné stránky profilu a popis jednotlivých sekcí (dovednosti, priority, historie).`
- Není jasné, zda je „Profil uchazeče“ samostatná obrazovka, nebo jen jiný název pro „Pracovní profil“ zobrazený na screenshotech stránky Rozcestník profilu uchazeče.
- Není znám žádný layout, pole, validace, stavy ani propojení na editaci.
- Není popsán vztah mezi „profilem uchazeče“, „pracovním profilem“, „dovednostmi“, „prioritami“ a „mírou dokončení“ (doporučuje se sladit s knihou Můj účet / Odpověď).

## Poznámka pro krokovou vizualizaci
- Zatím nelze nakreslit konkrétní flow – chybí obrazovka. Pouze obecný uzel `Profil uchazeče (neúplná spec)` s hranou `Rozcestník profilu uchazeče → Profil uchazeče` a poznámkou „obsah nedoložen“.
- Pravidlo k zobrazení: `Nedokončený profil → nižší přesnost doporučení nabídek`; `Dokončený profil → relevantnější nabídky` (ilustrativní, bez UI kroků).

## Tooling potřeba v Atrium
- Možnost označit stránku jako `TODO / chybí podklad` a zobrazit ji v přehledu mezer zadání (gap list), místo vymýšlení obrazovky.
- Vazba na doporučovací pravidlo (profil → relevance nabídek) jako business rule bez UI.
- Propojení s případnými screenshoty z příbuzné stránky (Pracovní profil) s poznámkou, že nejde o tuto obrazovku.
