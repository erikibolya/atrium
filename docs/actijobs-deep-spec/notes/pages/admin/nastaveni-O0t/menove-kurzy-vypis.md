# Měnové kurzy – Výpis

- **ID:** `admin/nastaveni-O0t/menove-kurzy-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-vypis
- **Důvěryhodnost:** vysoká – text i jediný screenshot `kurzy-vypis-content.png` se shodují v hodnotách, zdrojích i datech; screenshot je ale jen výřez obsahu bez administračního rámu (bez levého menu a topbaru).

## Shrnutí
Přehled měnových kurzů vůči zvolené měně (v ukázce Česká koruna, CZK) v Nastavení. U každé cizí měny ukazuje kód, název, kurz v CZK a zdroj s datem poslední změny (API, uměle dopočítané, manuálně editované). Slouží jako číselník kurzů, ze kterého se otevírá úprava konkrétního kurzu.

## Aktéři a oprávnění
- Přihlášený admin v sekci Nastavení (stránka je v knize Nastavení, breadcrumb „Nastavení · Měnové kurzy“). Oprávnění nejsou v zadání výslovně popsána; jde o administrační nastavení.
- Uživatel může zobrazit výpis kurzů pro zvolenou měnu, přepnout měnu (šípka u hlavičky „Česká koruna / CZK“) a z odkazu/stránky přejít na úpravu kurzu. Žádné jiné akce (přidání/odebrání měny) screenshot ani text neukazují.

## Obrazovky a stavy
**Výpis kurzů (obr. 1):**
- Pouze obsahová část bez levého menu: nahoře breadcrumb `Nastavení · Měnové kurzy` – „Nastavení“ je teal odkaz, oddělovač tečka, „Měnové kurzy“ tmavě tučně.
- Pod breadcrumbem bílá karta s jemným rámečkem a zaoblenými rohy.
- Hlavička karty: vlevo „Česká koruna“ (tučně) a pod ním šedě „CZK“; vpravo dole/na středu řádku šedá šipka dolů (chevron) = přepínač/rozbalení volby měny.
- Seznam kurzů = řádky oddělené tenkou linkou:
  1. `EUR` (teal tučně) / `Euro` (šedě) – vpravo `24,50 CZK` (teal tučně), pod tím šedě `Uměle dopočítáno: 02.01.2024`.
  2. `HUF` / `Maďarský forint` – vpravo `0,065 CZK`, pod tím `API: 02.01.2024`.
  3. `USD` / `Americký dolar` – vpravo `22,50 CZK`, pod tím `Manuálně editované: 02.01.2024`.
- Karta končí za třetím řádkem (bez patičky/textu).

## Uživatelský průběh (kroky)
1. Admin otevře `Nastavení → Měnové kurzy` → zobrazí se karta se zvolenou měnou (Česká koruna / CZK) a seznam kurzů (obr. 1).
2. Klik na hlavičku měny / chevron → rozbalí/přepne volbu měny (konkrétní UI přepínače není na screenshotu; doloženo jen šipkou a textem „pro zvolenou měnu“).
3. Klik na řádek kurzu (způsob otevření není na této stránce vyobrazen) → úprava kurzu (viz stránka `Měnové kurzy – Úprava kurzu`).
4. Odkaz `Měny – Výpis` → seznam měn (jiná stránka).

## Formuláře, pole a tabulky
- Žádný formulář; jde o výpis.
- **Karta měny:** název měny (`Česká koruna`), kód (`CZK`), rozbalovací chevron.
- **Řádek kurzu:** kód cizí měny (`EUR`, `HUF`, `USD`), název (`Euro`, `Maďarský forint`, `Americký dolar`), hodnota kurzu v CZK s českou desetinnou čárkou (`24,50 CZK`, `0,065 CZK`, `22,50 CZK`), zdroj + datum poslední změny (`Uměle dopočítáno: 02.01.2024`, `API: 02.01.2024`, `Manuálně editované: 02.01.2024`).

## Pravidla a validace
- Kurzy se nastavují pro zvolenou měnu (ukázka CZK).
- U každého kurzu je vždy uveden zdroj a datum poslední změny.
- Zdroje kurzu podle ukázky: `API`, `Uměle dopočítáno`, `Manuálně editované`.
- Kurz je uváděn jako „X cizí měny = Y CZK“ (na řádku jen hodnota Y CZK).
- Otevřený dotaz ze zadání: „databáze kurzů – možná tahat z API?“ (nejde o hotové pravidlo, jen otázka).

## Navigace a vazby
- Vstup: `Nastavení → Měnové kurzy` (předpokládané umístění v admin sekci Nastavení; breadcrumb to potvrzuje).
- Související stránky: `Měnové kurzy – Úprava kurzu`, `Měny – Výpis`.
- Odsud vede cesta na úpravu kurzu (modal/dialog na stránce Úprava kurzu).

## Data a entity
- **Měna:** Česká koruna (CZK) – zvolená cílová měna; cizí měny EUR (Euro), HUF (Maďarský forint), USD (Americký dolar).
- **Měnový kurz:** kód měny, název, hodnota vůči CZK, zdroj (`API` / `Uměle dopočítáno` / `Manuálně editované`), datum poslední změny (02.01.2024).

## Obrázky (co na nich skutečně je)
1. **Měnové kurzy – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/kurzy-vypis-content.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kurzy-vypis-content.png – výřez obsahu: breadcrumb „Nastavení · Měnové kurzy“, karta s hlavičkou „Česká koruna / CZK“ a chevronem, řádky EUR 24,50 CZK (Uměle dopočítáno: 02.01.2024), HUF 0,065 CZK (API: 02.01.2024), USD 22,50 CZK (Manuálně editované: 02.01.2024). Potvrzuje text; navíc ukazuje barvy (teal kódy a hodnoty, šedé názvy a metadata) a fakt, že měna je v hlavičce karty (nejde o samostatný filtr nad kartou).

## Rozpory a otevřené otázky
- Screenshot neobsahuje levé menu ani topbar, nelze z něj potvrdit aktivní položku menu ani admin shell (na rozdíl od jiných admin stránek).
- Není vyobrazeno, jak se otevírá úprava kurzu (klik na řádek vs. tlačítko tužka) – text jen odkazuje na stránku „Měnové kurzy – Úprava kurzu“.
- Není popsáno, jak funguje přepínač měny v hlavičce (dropdown seznam měn) – je vidět jen chevron.
- Text uvádí zdroj „uměle dopočítané“, screenshot „Uměle dopočítáno“; jde jen o jiný tvar slova.
- Není vysvětleno, proč má HUF 0,065 (jiné měřítko) a jak se počítá „uměle dopočítaný“ kurz.

## Poznámka pro krokovou vizualizaci
- `Admin – Nastavení` → otevřít `Měnové kurzy` → `Výpis kurzů (CZK: Česká koruna)`.
- `Výpis kurzů` → klik na hlavičku měny (chevron) → `Přepínač měny` → `Výpis kurzů (jiná měna)`.
- `Výpis kurzů` → klik na řádek EUR/HUF/USD → `Úprava kurzu – potvrzení (EUR vs CZK)` → `Úprava kurzu – výsledek`.
- `Výpis kurzů` → odkaz `Měny – Výpis` → `Měny – Výpis`.
- `Výpis kurzů` → odkaz `Měnové kurzy – Úprava kurzu` → `Úprava kurzu – potvrzení`.

## Tooling potřeba v Atrium
- Admin breadcrumb komponenta (`Nastavení · Měnové kurzy`).
- Karta s accordion hlavičkou (název + kód měny + chevron) a řádky kurzu: kód/název vlevo, hodnota + zdroj/datum vpravo.
- Formátování českých čísel (desetinná čárka) a zdrojových štítků (API / Uměle dopočítáno / Manuálně editované).
- Propojení na modaly úpravy kurzu (viz navazující stránka).
