# Měnové kurzy – Úprava kurzu

- **ID:** `admin/nastaveni-O0t/menove-kurzy-uprava-kurzu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/menove-kurzy-uprava-kurzu
- **Důvěryhodnost:** vysoká – dvě samostatná modální okna (potvrzení a výsledek) přesně odpovídají textu; chybí pouze screenshot vstupního formuláře/otevření úpravy.

## Shrnutí
Dvoukrokový dialog pro ruční úpravu měnového kurzu konkrétní měny (ukázka EUR vs CZK). Nejdřív se zobrazí potvrzení s upozorněním, že ručně upravený kurz přepíše nejbližší aktualizace přes API, po uložení se zobrazí potvrzovací okno s výslednou hodnotou. Existuje kvůli bezpečné editaci kurzu s jasným varováním před přepsáním.

## Aktéři a oprávnění
- Přihlášený admin v Nastavení (modální dialog nad stránkou Měnové kurzy). Oprávnění nejsou výslovně specifikována.
- Může zadat/upravit hodnotu kurzu a potvrdit uložení; může akci zrušit tlačítkem Zpět nebo křížkem. Uživatel je upozorněn, že ruční hodnota bude přepsána z API.

## Obrazovky a stavy
**Stav 1 – Potvrzení (obr. 1 `kurzy-okno-01.png`):**
- Modální okno na šedém pozadí, bílá karta se zaoblenými rohy.
- Hlavička: vlevo tučně `EUR vs CZK`, vpravo kulaté teal tlačítko se symbolem X (zavřít).
- Tělo (oddělené linkou): centrovaný dotaz `Opravdu si přejete uložit tento měnový kurz ?` (mezera před otazníkem); pod ním menší šedý text `Pokud editujete kurz bude při nejbližším updatu přepsán přes API`.
- Řádek s hodnotou: vlevo `1 EUR =`, vpravo bílé vstupní pole s hodnotou `24,50` (pravě zarovnané), za ním `CZK`.
- Patička: dvě tlačítka vedle sebe – `Zpět` (bílé s rámečkem, teal text) a `Uložit` (plné teal, bílý text).

**Stav 2 – Výsledek (obr. 2 `kurzy-okno-02.png`):**
- Stejná hlavička `EUR vs CZK` + X.
- Tělo: uprostřed světle teal kruh s teal fajfkou; pod ním `Tento měnový kurz byl uložen`; pod tím tučně `1 EUR = 24,50 CZK`.
- Patička: jedno široké teal tlačítko `OK` (střed).

## Uživatelský průběh (kroky)
1. Na stránce Měnové kurzy / Úprava kurzu uživatel upraví kurz (vstupní obrazovka není vyobrazena) → otevře se potvrzení `EUR vs CZK` (obr. 1).
2. Uživatel může v potvrzení upravit hodnotu v poli `1 EUR =` (pole je editovatelné) → klik `Uložit` → zobrazí se výsledek `Tento měnový kurz byl uložen` + `1 EUR = 24,50 CZK` (obr. 2).
3. Ve výsledku klik `OK` → zavření dialogu (návrat na výpis kurzů, detail není vyobrazen).
4. V potvrzení klik `Zpět` → návrat na předchozí krok/editaci (konkrétní podoba není vyobrazena).
5. Klik na X v hlavičce → zavření dialogu bez uložení (předpoklad dle běžného chování modalu; text neuvádí).

## Formuláře, pole a tabulky
- **Hlavička dialogu:** `EUR vs CZK` (název páru měn), zavírací X.
- **Text potvrzení:** `Opravdu si přejete uložit tento měnový kurz ?`
- **Varování:** `Pokud editujete kurz bude při nejbližším updatu přepsán přes API`.
- **Pole kurzu:** prefix `1 EUR =`, vstupní pole s číselnou hodnotou `24,50` (česká desetinná čárka), sufix `CZK`.
- **Tlačítka potvrzení:** `Zpět`, `Uložit`.
- **Výsledek:** text `Tento měnový kurz byl uložen`, hodnota `1 EUR = 24,50 CZK`, tlačítko `OK`.

## Pravidla a validace
- Ručně upravený kurz bude při nejbližší aktualizaci přepsán přes API (varování v potvrzení).
- Zadaná hodnota se ukládá pro konkrétní pár měn (ukázka 1 EUR = 24,50 CZK).
- Validační chybové stavy (nečíselná/negativní hodnota, prázdné pole) nejsou vyobrazeny ani popsány.
- Po uložení se zobrazí potvrzení s výslednou hodnotou.

## Navigace a vazby
- Vstup: ze stránky `Měnové kurzy – Výpis` (řádek kurzu) nebo přímo na stránce `Měnové kurzy – Úprava kurzu`.
- Související: `Měnové kurzy – Výpis`, `Měny – Výpis`.
- Po `OK` předpokládaný návrat na výpis kurzů (není vyobrazeno).

## Data a entity
- **Měnový kurz:** pár měn EUR/CZK, hodnota 24,50 (1 EUR = 24,50 CZK), zdroj `Manuálně editované` (odvozeno z výpisu), datum poslední změny.
- **Měna:** EUR (Euro), CZK (Česká koruna).

## Obrázky (co na nich skutečně je)
1. **Úprava kurzu – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/kurzy-okno-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kurzy-okno-01.png – modal `EUR vs CZK` s X, dotazem „Opravdu si přejete uložit tento měnový kurz ?“, šedým varováním „Pokud editujete kurz bude při nejbližším updatu přepsán přes API“, polem `1 EUR = [24,50] CZK`, tlačítky `Zpět` a `Uložit`. Potvrzuje text, ale s jinou formulací varování.
2. **Úprava kurzu – výsledek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/kurzy-okno-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kurzy-okno-02.png – modal `EUR vs CZK` s X, fajfkou v kruhu, textem „Tento měnový kurz byl uložen“, tučně „1 EUR = 24,50 CZK“ a širokým tlačítkem `OK`. Potvrzuje text.

## Rozpory a otevřené otázky
- Text varování: „ručně upravený kurz bude při nejbližší aktualizaci přepsán přes API“ vs. screenshot: „Pokud editujete kurz bude při nejbližším updatu přepsán přes API“ (jiná formulace, navíc gramatická chyba „Pokud editujete“).
- Chybí screenshot vstupní editace kurzu před potvrzením (odkud se dialog otevírá – z výpisu klikem na řádek? tlačítkem?).
- Není popsána validace vstupní hodnoty ani chování při nečíselném zadání.
- Není jasné, zda pole `24,50` v potvrzovacím dialogu je editable (vypadá jako input), nebo jen read-only zobrazení hodnoty.
- Není vysvětleno, co přesně znamená „Zpět“ ve výsledkovém okně (na screenshotu výsledek `OK` nemá Zpět).

## Poznámka pro krokovou vizualizaci
- `Výpis kurzů` → klik na řádek EUR → `Úprava kurzu` (vstupní formulář, nevyobrazen) → `Potvrzení EUR vs CZK` (varování API, pole 1 EUR = 24,50 CZK).
- `Potvrzení EUR vs CZK` → `Uložit` → `Výsledek: Tento měnový kurz byl uložen (1 EUR = 24,50 CZK)` → `OK` → `Výpis kurzů`.
- `Potvrzení EUR vs CZK` → `Zpět` → zpět na editaci; → `X` → zavřít bez uložení.
- `Potvrzení` → úprava hodnoty v inputu → `Uložit` → `Výsledek` s novou hodnotou.

## Tooling potřeba v Atrium
- Vzor modalu „potvrzení → výsledek“ (hlavička s názvem, X, oddělené sekce, patička s tlačítky).
- Editovatelné číselné pole s prefixem (`1 EUR =`) a sufixem (`CZK`).
- Varovný text v modalu (šedý) a výsledkový stav s fajfkou v kruhu.
- Stavová reprezentace páru měn (`EUR vs CZK`) a hodnoty kurzu.
