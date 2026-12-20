# Promokódy – Řady kódů

- **ID:** `admin/promokody/promokody-rady-kodu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-rady-kodu
- **Důvěryhodnost:** střední – stránka je čistě textová bez obrázků (0 obrázků); pravidla formátu jsou jasná, ale příklady a popis „iso státu“ jsou v rozporu se screenshoty potvrzovacích oken (kódy typu `912-09-24-PS-AB-30000`, `912-09-24-PS-NM-Googleczechrepublik` obsahují navíc `-PS-`) a s výpisem (kódy `SKPROMO3000` apod.).

## Shrnutí
Referenční stránka popisující **pevný formát generovaných promokódů** – kód nese zemi, období (měsíc + dvojčíslí roku), typ zvýhodnění (PS = procentní sleva, AB = ActiBony, NM = nabídka na míru) a hodnotu (výše slevy, počet ActiBonů nebo název firmy). Bez UI – slouží jako pravidlo pro tvorbu kódu.

## Aktéři a oprávnění
- Není vázáno na konkrétní roli – jde o dokumentaci pravidla.
- V praxi formát využívá admin při tvorbě promokódu (automatické generování názvu kódu) a systém při validaci/uplatnění.
- Žádná oprávnění nejsou specifikována.

## Obrazovky a stavy
- Stránka nemá žádné screenshoty ani UI obrazovku. Jediné „stavy“ jsou tři varianty formátu:
  1. **Procentní sleva**: `(iso státu)-(číslo měsíce)-(dvojčíslí roku)-PS-(sleva)`
  2. **ActiBony**: `(iso státu)-(číslo měsíce)-(dvojčíslí roku)-AB-(počet AB)`
  3. **Nabídka na míru**: `(iso státu)-(číslo měsíce)-(dvojčíslí roku)-NM-(název firmy)`

## Uživatelský průběh (kroky)
1. Admin v **Tvorbě kódu** zvolí zemi, typ zvýhodnění a hodnotu (sleva %, počet AB, nebo firma/balíček) a ponechá zaškrtnuté „Automaticky generovat název kodu“.
2. Systém sestaví kód podle šablony: `iso státu` – `číslo měsíce` – `dvojčíslí roku` – `typ` – `hodnota` (např. `912-09-24-PS-20%`).
3. Kód se zobrazí v potvrzovacím okně a následně v detailu kódu i ve výpisu.
4. Při uplatnění kódu lze z jeho struktury odvodit typ zvýhodnění (PS/AB/NM), období a hodnotu.

## Formuláře, pole a tabulky
- Žádné formuláře. Tabulkově lze shrnout segmenty formátu:
  - `iso státu` — číselné označení země (text uvádí např. `912`).
  - `číslo měsíce` — měsíc období (v příkladu `09`).
  - `dvojčíslí roku` — rok období (v příkladu `24`).
  - `typ` — `PS` (sleva), `AB` (ActiBony) nebo `NM` (nabídka na míru).
  - `hodnota` — výše slevy (`20%`), počet ActiBonů (`30000`, resp. 30 000), název firmy (`Google`).
- Příklady ze stránky:
  - `912-09-24-PS-20%` — 20% sleva
  - `912-09-24-AB-30000` — 30 000 ActiBonů
  - `912-09-24-NM-Google` — nabídka na míru pro Google

## Pravidla a validace
- Formát je pevný, segmenty oddělené pomlčkou.
- Typové kódy: **PS** = sleva, **AB** = ActiBony, **NM** = nabídka na míru.
- „iso státu“ je dle textu číselné označení země (např. 912) – vnitřně rozporuplné (ISO kód země je obvykle dvoupísmenný, číselný je ISO 3166-1 numeric; 912 není standardní kód ČR/SK – ČR 203, SK 703).
- Hodnota u PS obsahuje znak `%` (`20%`), u AB je počet bez oddělovače tisíců (`30000`), u NM název firmy (v příkladu `Google`, ve screenshotu `Googleczechrepublik`).
- Dvojčíslí roku (`24`) je jen dvě číslice.

## Navigace a vazby
- Související stránky: **Promokódy – Tvorba kódu**, **Promokódy – Výpis**.
- Formát se promítá do **Promokódy – Detail kódu**, **Promokódy – Potvrzovací okna** a **Promokódy – Výpis**.

## Data a entity
- **Promokód** – strukturovaný řetězec: stát, měsíc, rok, typ (PS/AB/NM), hodnota (sleva / počet AB / název firmy).
- **Řada kódů** – období (měsíc + dvojčíslí roku) pro který je řada určena.

## Obrázky (co na nich skutečně je)
- Stránka má **0 obrázků** (žádný contact sheet). Není co porovnávat vizuálně.

## Rozpory a otevřené otázky
- **Rozpor se screenshoty potvrzovacích oken** (stránka Promokódy – Potvrzovací okna): screenshoty ukazují kódy `912-09-24-PS-AB-30000`, `912-09-24-PS-20%` a `912-09-24-PS-NM-Googleczechrepublik` – tedy před `AB`/`NM` je navíc `-PS-`. To neodpovídá formátu bez `PS` pro AB/NM (`...-AB-30000`, `...-NM-Google`). Možná je `PS` ve skutečnosti pole „promo sleva/slevový“ řady nebo jde o nekonzistenci mock dat.
- **Rozpor s výpisem** (Promokódy – Výpis): karty ukazují kódy `SKPROMO3000`, `CZROBEX4000`, `SKPROMO5000` – zcela mimo dokumentovaný formát (pravděpodobně starší demo data).
- Pojem „iso státu — číselné označení země (např. 912)“ je nejasný: 912 není ISO ani standardní numerický kód ČR/SK; není vysvětleno, odkud se číslo bere.
- Chybí ošetření diakritiky/mezer v názvu firmy (screenshot `Googleczechrepublik` bez mezer a s malými písmeny vs. příklad `Google`).
- Není popsáno, co se stane při kolizi kódu (stejný stát/měsíc/rok/typ/hodnota) a zda je řada unikátní.

## Poznámka pro krokovou vizualizaci
- Uzel `Tvorba kódu → Automaticky generovat název kodu → Generátor kódu` s pravidlem:
  `[iso státu]-[MM]-[RR]-[PS|AB|NM]-[hodnota]`.
- Příklady jako výsledkové karty: `912-09-24-PS-20%`, `912-09-24-AB-30000`, `912-09-24-NM-Google`.
- Poznámka k rozporu: reálně viděné kódy mají prefix `-PS-` i u AB/NM.

## Tooling potřeba v Atrium
- Generátor/validátor promokódů podle šablony (segmenty, mapování typu na PS/AB/NM, hodnota včetně `%`).
- Zobrazení odvozených vlastností z kódu (typ, období, hodnota) a hlídání unikátnosti/kolizí.
- Sjednocení mock dat mezi dokumentací formátu a screenshoty (rozhodnout, zda je `PS` součástí všech kódů).
