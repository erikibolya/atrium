# Rozcestník Datové zdroje

- **ID:** `admin/navigace-adminu/rozcestnik-datove-zdroje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-datove-zdroje
- **Důvěryhodnost:** vysoká – screenshot `inzr-rozcestnik-datove-zdroje-v3.png` potvrzuje breadcrumb, tři karty, skupinový nadpis Firmy i levé menu; chování po kliknutí je doloženo jen textem.

## Shrnutí
Rozcestník sekce **Nastavení → Datové zdroje**. Obsahuje breadcrumb `Nastavení · Datové zdroje`, kartu **Profese a kategorie**, skupinový nadpis **Firmy** (jen vizuální oddělovač, bez šipky a bez vlastní stránky) a pod ním karty **Právní formy** a **Obory činností**. Otevírá se z rozcestníku Nastavení kliknutím na kartu Datové zdroje.

## Aktéři a oprávnění
- Přihlášený administrátor; v levém menu je aktivní `Nastavení`.
- Může kliknout na kartu číselníku a otevřít příslušný číselník; breadcrumbem se vrací do Rozcestníku Nastavení.

## Obrazovky a stavy
**Rozcestník Datové zdroje (obr. 1):**
- Admin shell: topbar `Logo napis` vlevo (teal), `Oznámení` a `Odhlášení` vpravo (teal).
- Levé menu: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, **Nastavení** (aktivní plný teal pruh, bílý tučný text).
- Obsah na světle šedém pozadí: nahoře vlevo **breadcrumb** `Nastavení · Datové zdroje` (`Nastavení` teal odkaz, oddělovač `·`, aktuální `Datové zdroje` tmavě).
- Pod breadcrumbem bílá karta (jeden sloupec, stejná šířka jako karta v Rozcestníku Nastavení):
  1. **Profese a kategorie** – popis `Nazev, Aliasy, Kategorizace` (v screenshotu „Nazev“ bez diakritiky) + teal chevron `>`.
  2. **Firmy** – světle šedý pruhový nadpis skupiny, tučný tmavý text, **bez popisu, bez šipky**, není klikatelný jako karta.
  3. **Právní formy** – popis `Neziskové organizace, S.R.O., Národní podniky` + teal chevron `>`.
  4. **Obory činností** – popis `Administrativa, Stavebnictví, Doprava` + teal chevron `>`.
- Karta je orámovaná tenkou linkou, řádky oddělené světlými linkami.
- Prázdný/chybový stav není doložen.

## Uživatelský průběh (kroky)
1. V `Rozcestníku Nastavení` admin klikne na kartu `Datové zdroje` → otevře se Rozcestník Datové zdroje s breadcrumbem `Nastavení · Datové zdroje` a kartami číselníků (obr. 1).
2. Klik na kartu `Profese a kategorie` → otevře se číselník Profese (kategorie/profese; kapitola Profese v knize Nastavení).
3. Skupina `Firmy` je pouze oddělovač – klik na ni nic neotevírá.
4. Klik na kartu `Právní formy` → otevře se číselník Právních forem.
5. Klik na kartu `Obory činností` → otevře se číselník Oborů činností (`admin/nastaveni-O0t/obory-cinnosti`).
6. Klik na `Nastavení` v breadcrumbu → návrat do Rozcestníku Nastavení.
- Jiné větve (chyba, prázdný stav) nejsou doloženy.

## Formuláře, pole a tabulky
- Nejde o formulář; seznam karet v jednom sloupci: `název` (teal tučný), `popis` (šedý), `chevron >` (teal), plus skupinový nadpis `Firmy` (šedý pruh, tučný tmavý text, bez popisu/šipky).
- Bez filtrů, vyhledávání a stránkování.

## Pravidla a validace
- Kliknutím na kartu se otevře příslušný číselník.
- Breadcrumb `Nastavení · Datové zdroje` umožňuje návrat do rozcestníku Nastavení.
- Skupina `Firmy` slouží pouze k seskupení souvisejících číselníků (nemá šipku ani vlastní stránku).
- Aktivní položka levého menu je vždy `Nastavení` (i na této podstránce).
- Žádná validační pravidla.

## Navigace a vazby
- Vstup: `Rozcestník Nastavení` → karta `Datové zdroje`.
- Breadcrumb: `Nastavení` → `Rozcestník Nastavení`; aktuální `Datové zdroje`.
- Karty → číselníky: Profese (`Profese a kategorie`), Právní formy, Obory činností.
- Související stránky: `Rozcestník Nastavení`, `Levé menu – finální podoba`, `Nastavení – Datové zdroje`, `Nastavení – Právní formy`, `Nastavení – Firmy`, `Nastavení – Obory činností`.
- Poznámky: karta `Profese a kategorie` odpovídá kapitole `Profese` v knize Nastavení; skupina `Firmy` je v rozcestníku jen vizuální oddělovač, ale v knize Nastavení jde o stránku `Firmy` v kapitole Datové zdroje.

## Data a entity
- **Sekce/číselník**: Profese a kategorie (Název, Aliasy, Kategorizace), Právní formy (Neziskové organizace, S.R.O., Národní podniky), Obory činností (Administrativa, Stavebnictví, Doprava).
- **Skupina Firmy**: vizuální skupinový nadpis (sdružuje Právní formy a Obory činností).

## Obrázky (co na nich skutečně je)
1. **Rozcestník Datové zdroje** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-rozcestnik-datove-zdroje-v3.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-rozcestnik-datove-zdroje-v3.png – celá admin obrazovka: topbar, levé menu s aktivním `Nastavení`, breadcrumb `Nastavení · Datové zdroje`, bílá karta s řádky `Profese a kategorie` (popis `Nazev, Aliasy, Kategorizace`), šedý skupinový pruh `Firmy`, `Právní formy` (`Neziskové organizace, S.R.O., Národní podniky`), `Obory činností` (`Administrativa, Stavebnictví, Doprava`), každá karta s teal `>`. Potvrzuje text včetně chybějící diakritiky v `Nazev`.

## Rozpory a otevřené otázky
- V popisu karty je `Nazev` bez diakritiky (správně `Název`) – potvrzeno screenshotem.
- Karta `Profese a kategorie` odpovídá kapitole `Profese` v knize Nastavení; sjednotit název.
- Skupina `Firmy` je v rozcestníku jen vizuální oddělovač, v knize Nastavení jde o stránku `Firmy` v kapitole Datové zdroje – nejednotné.
- Není doložen prázdný/chybový stav ani hover stav karet.
- Text kapitoly `Datové zdroje` v otevřených bodech zmiňuje stránky Profese, Seznamy, Firmy a Nabídky, zatímco rozcestník ukazuje jen Profese a kategorie / Firmy (Právní formy, Obory činností) – mapa stránek knihy vs karet rozcestníku si plně neodpovídá.

## Poznámka pro kroková vizualizace
- `Rozcestník Nastavení` → klik `Datové zdroje` → `Rozcestník Datové zdroje (breadcrumb Nastavení · Datové zdroje, aktivní Nastavení)`.
- `Rozcestník Datové zdroje` → klik `Profese a kategorie` → `Číselník Profese`.
- `Rozcestník Datové zdroje` → klik `Právní formy` → `Číselník Právní formy`.
- `Rozcestník Datové zdroje` → klik `Obory činností` → `Číselník Obory činností`.
- `Rozcestník Datové zdroje` → klik `Nastavení` v breadcrumbu → `Rozcestník Nastavení`.
- Skupinový nadpis `Firmy` → bez akce (terminální uzel/oddělovač).

## Tooling potřeba v Atrium
- Breadcrumb komponenta (teal odkazy + `·` + tučný aktuální díl).
- Rozcestník karta se skupinovým nadpisem (neklikatelný pruh bez chevronu) a kartami s popisem + chevronem, v jednom sloupci sdílená šířka s Rozcestníkem Nastavení.
- Admin shell s aktivním `Nastavení` na podstránkách Datových zdrojů.
- Evidence mapování karet na číselníky/stránky knihy a známých odchylek (`Nazev`, Firmy jako oddělovač vs stránka).
