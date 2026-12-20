# Profese – Detail kategorie

- **ID:** `admin/nastaveni-O0t/profese-detail-kategorie`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-kategorie
- **Důvěryhodnost:** vysoká – 3 screenshoty (vyplněný detail, nevyplněná pole, dialog výběru popisků) potvrzené textem; nejasné je přidání podkategorie tlačítkem složky a smysl „Hlavní kategorie“ přepínače.

## Shrnutí
Detail kategorie zobrazuje překlady názvu (CS/SK/EN), popisky kategorie, zařazení do kategorií (hlavní kategorie / nadřazená kategorie) a potomky (podkategorie + profese). V hlavičce jsou tři ikonová tlačítka publikace/zámek/úprava. Popisky se vybírají vícevýběrovým dialogem se seznamem kategorií a profesí.

## Aktéři a oprávnění
- Přihlášený admin v `Nastavení → Datové zdroje → Profese`, otevírá se kliknutím na kategorii ve výpisu.
- Může měnit překlady (tužka), publikaci/zámek (oko/zámek), vybírat popisky (`+`), přidávat/odebírat zařazení do kategorií (`+`, `×`, přepínač Hlavní kategorie), přidávat/odebírat potomky (`+` osoba/složka, `×`). Oprávnění blíže neurčena.

## Obrazovky a stavy
**Admin shell:** stejný jako u detailu profese – topbar Logo napis / Oznámení / Odhlášení, levé menu (Dashboard… Učetnictví, Promo kódy, Zprávy, Služby, aktivní Nastavení), breadcrumb `Nastavení · Datové zdroje · Profese · Detail kategorie`.

**Stav A – Detail kategorie vyplněná (obr. 1 `inzr-profese-detail-kategorie-vyplnena.png`):**
- Hlavička: `Bankovnictví` tučně; vpravo tři tlačítka: oko/přepínač (teal outline – publikováno), zámek (modrý outline – odemčeno), tužka (plné teal).
- Překlady: `CS` `Bankovnictví`, `SK` `Bankovnictvo`, `EN` `Banking`.
- Sekce `Popisek kategorie` (šedý pruh s ikonou tužky/štítku, vpravo teal `+`): řádky `Hypoteční specialista`, `Směnárník`, `Osobní bankéř`, každý vpravo se světle růžovým tlačítkem a růžovým ×.
- Sekce `Zařazení do kategorií` (šedý pruh s ikonou hierarchie, teal `+`):
  - řádek `Hlavní kategorie` s šedým outline tlačítkem přepínače vpravo (toggle).
  - řádek `Bankovnictví a pojišťovnictví` s růžovým ×.
- Samostatná karta `Potomci` (tučný nadpis): vpravo dvě teal tlačítka – ikona osoby s `+` a ikona složky s `+`.
  - řádky s odděleným sloupcem pro `×` vpravo: složka teal `Bankéři a pracovníci v bankovnictví` + ×; osoba teal `Ekonom` + ×; osoba teal `Finanční analytik` + ×; složka teal `Management v bankovnictví` + ×.

**Stav B – Detail kategorie nevyplněná pole / default (obr. 2 `inzr-profese-detail-kategorie-default.png`):**
- Hlavička `Bankovnictví`; oko a zámek šedivé (disabled), tužka teal aktivní.
- Překlady: `CS` `Bankovnictví`; `SK` `Nevyplněno` (růžově kurzívou); `EN` `Nevyplněno` (růžově kurzívou).
- `Popisek kategorie` – šedý pruh s teal `+`, bez řádků.
- `Zařazení do kategorií` – šedý pruh, text růžově/červeně, vpravo teal `+`; pod ním řádek `Hlavní kategorie` s šedým toggle tlačítkem (bez dalších kategorií).
- `Potomci` – karta s tučným nadpisem a dvěma teal tlačítky (`+` osoba, `+` složka), bez řádků.

**Stav C – Dialog Výběr popisku kategorie (obr. 3 `inzr-profese-vyber-popisku.png`):**
- Hlavička `Výběr popisku kategorie` (tučně), podtitul `Doprava` (šedý), vpravo kulaté teal X.
- Vyhledávací pole placeholder `Hledat v kategorii ...`.
- Scrollovatelný seznam položek s checkboxem vpravo: řádky mají vlevo ikonu složky nebo osoby a název:
  - složka `Dispečeři dopravy`
  - osoba `Dozorce stanice`
  - osoba `Dozorčí přepravy/depa`
  - složka `Kurýr/Doručovatel/Rozvozce`
  - složka `Manažer dopravy`
  - osoba `Plánovač v dopravě` (částečně viditelná)
- Všechny checkboxy nezaškrtnuté; vpravo scrollbar.
- Patička: `Zrušit` (bílé) a `Hotovo` (teal, širší).

## Uživatelský průběh (kroky)
1. Ve výpisu admin klikne na kategorii → otevře se `Detail kategorie` (stav A/B).
2. Klik `+` v sekci `Popisek kategorie` → dialog `Výběr popisku kategorie` s podtitulem aktuální kategorie (v ukázce `Doprava`, i když detail je `Bankovnictví` – jde o jiný mock).
3. V dialogu admin píše do `Hledat v kategorii ...` → filtruje seznam; zaškrtne checkboxy u položek (míchají se kategorie i profese) → klik `Hotovo` → vybrané popisky se zobrazí v sekci `Popisek kategorie` (není vyobrazeno, ale odpovídá stavu A).
4. `Zrušit` / X → zavření dialogu bez změny.
5. Klik `×` u popisku → odebrání popisku (bez potvrzení? nevyobrazeno).
6. Klik `+` u `Zařazení do kategorií` → dialog výběru kategorie (`Profese – Výběry kategorií a profesí`), výběr nadřazené kategorie se propíše do řádků vedle `Hlavní kategorie`.
7. Klik na toggle u `Hlavní kategorie` → přepnutí příznaku hlavní kategorie (chování není blíže popsáno).
8. Klik na `+` osoba v `Potomci` → přidání profese (pravděpodobně dialog `Přidat profesi` pod tuto kategorii); klik na `+` složka → přidání podkategorie (způsob není popsán, text u Přidání kategorie říká, že kategorie se přidávají jako hlavní).
9. Klik `×` u potomka → odebrání vazby na potomka.
10. Tužka → `Úprava názvu kategorie`; oko/zámek → publikace/odpublikace/zámek (samostatné stránky).

## Formuláře, pole a tabulky
- **Hlavička:** název kategorie + 3 ikony (oko, zámek, tužka).
- **Překlady:** CS/SK/EN, `Nevyplněno` růžově.
- **Popisek kategorie:** seznam řádků s `×`; `+` pro otevření dialogu; dialog má vyhledávání `Hledat v kategorii ...`, checkboxy, `Zrušit`/`Hotovo`.
- **Zařazení do kategorií:** řádek `Hlavní kategorie` s toggle; řádky nadřazených kategorií s `×`; `+`.
- **Potomci:** řádky s ikonou složky (podkategorie) nebo osoby (profese) a `×`; dvě `+` tlačítka (osoba = profese, složka = kategorie).
- Dialog `Výběr popisku kategorie` má podtitul s názvem kategorie, vyhledávací input a checkboxy u položek.

## Pravidla a validace
- Kategorie má překlady názvu pro CS, SK a EN.
- Popisky kategorie se vybírají z dialogu se seznamem položek (vícevýběr checkboxy); v seznamu se míchají kategorie (ikona složky) a profese (ikona osoby).
- Kategorie může být hlavní (`Hlavní kategorie` toggle), zařazená pod jinou kategorii (`Zařazení do kategorií` seznam), a mít potomky (podkategorie i profese).
- Prázdné SK/EN a prázdné Zařazení do kategorií (mimo Hlavní kategorie) jsou v default stavu zvýrazněné růžově; publikace/zámek jsou disabled.
- Dialog používá jednotné číslo `Výběr popisku kategorie`, sekce `Popisek kategorie`.

## Navigace a vazby
- Vstup: klik na kategorii ve `Profese – Výpis a hierarchie` (1. nebo 2. úroveň).
- Tužka → `Profese – Úprava názvu`.
- Oko/zámek → `Profese – Publikace, odpublikace a zámek`.
- `+` u popisků → dialog `Výběr popisku kategorie` (tato stránka).
- `+` u Zařazení do kategorií → dialog Kategorie z `Profese – Výběry kategorií a profesí`.
- `+` u Potomci (osoba) → pravděpodobně `Přidat profesi` / `Výběr profese`; `+` (složka) → Přidat kategorii / výběr kategorie (nedokumentováno).
- Související: `Profese`, `Profese – Výpis a hierarchie`, `Profese – Výběry kategorií a profesí`.

## Data a entity
- **Kategorie:** název CS/SK/EN (`Bankovnictví` / `Bankovnictvo` / `Banking`), popisky (`Hypoteční specialista`, `Směnárník`, `Osobní bankéř`), zařazení (Hlavní kategorie, `Bankovnictví a pojišťovnictví`), potomci – podkategorie (`Bankéři a pracovníci v bankovnictví`, `Management v bankovnictví`) a profese (`Ekonom`, `Finanční analytik`), stav publikace/zámku.
- **Dialog pro Dopravu:** položky `Dispečeři dopravy` (složka), `Dozorce stanice` (osoba), `Dozorčí přepravy/depa` (osoba), `Kurýr/Doručovatel/Rozvozce` (složka), `Manažer dopravy` (složka), `Plánovač v dopravě` (osoba).

## Obrázky (co na nich skutečně je)
1. **Detail kategorie – vyplněná** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-detail-kategorie-vyplnena.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-detail-kategorie-vyplnena.png – admin detail `Bankovnictví` s aktivními ikonami, překlady CS/SK/EN, popisky Hypoteční specialista / Směnárník / Osobní bankéř, Zařazením do kategorií (Hlavní kategorie toggle + Bankovnictví a pojišťovnictví) a Potomci (2 složky + 2 osoby). Potvrzuje text; ukazuje pořadí a ikony potomků a toggle Hlavní kategorie.
2. **Detail kategorie – nevyplněná pole** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-detail-kategorie-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-detail-kategorie-default.png – detail `Bankovnictví` s disabled okem/zámkem, SK/EN `Nevyplněno`, prázdným Popiskem, růžově zvýrazněným Zařazením do kategorií, řádkem Hlavní kategorie s toggle a prázdnými Potomky se dvěma `+` tlačítky. Potvrzuje text.
3. **Výběr popisků kategorie** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-vyber-popisku.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-vyber-popisku.png – modal `Výběr popisku kategorie` s podtitulem `Doprava`, vyhledáváním `Hledat v kategorii ...`, seznamem kategorií a profesí s checkboxy, tlačítky `Zrušit`/`Hotovo`. Potvrzuje text a ukazuje mix ikon složka/osoba i scrollbar.

## Rozpory a otevřené otázky
- Dialog má název v jednotném čísle `Výběr popisku kategorie`, sekce detailu `Popisek kategorie` (text to sám uvádí jako poznámku).
- V dialogu se míchají kategorie (složka) a profese (osoba) – text potvrzuje, účel mixu není vysvětlen (pravděpodobně výběr „popisků“ = reprezentativních položek kategorie).
- Dialog je otevřený pro kategorii `Doprava`, ale detail na screenshotu je `Bankovnictví` – mock data nesouvisí.
- Není vysvětleno, co dělá toggle `Hlavní kategorie` (zda odznačení z kategorie udělá podkategorii, nebo jen příznak) a zda řádek `Hlavní kategorie` je vždy přítomný.
- Text říká, že kategorie se přidávají jako hlavní kategorie, ale karta `Potomci` má tlačítko `+` se složkou (přidání podkategorie) – není popsán postup, jak se podkategorie vytvoří/zařadí.
- Není vyobrazen výsledek po `Hotovo` v dialogu popisků (jak vypadá naplněná sekce – odpovídá stavu A).
- Chybí validace (max počet popisků, povinnost) a chování při odznačení/odebrání.

## Poznámka pro krokovou vizualizaci
- `Výpis 1./2. úroveň` → klik `Bankovnictví` → `Detail kategorie (Bankovnictví)`.
- `Detail kategorie` → `+` u Popisku → `Výběr popisku kategorie (Doprava)` → hledání / zaškrtnutí položek → `Hotovo` → `Detail kategorie (popisky vyplněné)`.
- `Výběr popisku` → `Zrušit`/`X` → zpět do detailu; `Detail` → `×` u popisku → odebrání.
- `Detail kategorie` → `+` u Zařazení do kategorií → `Výběr kategorie` → vybraná kategorie v seznamu; toggle `Hlavní kategorie`.
- `Detail kategorie` → `+` osoba u Potomci → `Přidat profesi / Výběr profese`; `+` složka → `Přidat kategorii / Výběr kategorie`.
- `Detail kategorie` → tužka → `Úprava názvu kategorie`; oko/zámek → `Publikace/Odpublikace/Zámek`.

## Tooling potřeba v Atrium
- Detail kategorie se sekcemi: překlady, popisky, zařazení (včetně toggle hlavní kategorie), potomci s typem (složka/osoba) a akcemi.
- Multi-select modal se search inputem, ikonami typu, checkboxy, scrollbarem a tlačítky Zrušit/Hotovo.
- Tlačítka `+` s variantou ikony (osoba/složka), `×` mazání řádků, disabled stavy publikace/zámku.
- Model hierarchie kategorií (rodič/potomek, hlavní kategorie) a popisků.
