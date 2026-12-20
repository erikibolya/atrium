# Nepodařilo se ověřit

- **ID:** `business/muj-ucet-sUe/nepodarilo-se-overit`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nepodarilo-se-overit
- **Důvěryhodnost:** střední — 7 screenshotů pokrývá modal i úspěch/chybu, ale text popisuje „vyplněný kód“ (na screenshotu chybí) a obr. 4 je stránka místo okna s kódem; chybí důkaz omezování počtu pokusů.

## Shrnutí
Proces ověření identity firmy v případě, že se ji nepodařilo ověřit automaticky (účet je ve stavu `Nepodařilo se ověřit` na stránce Fakturační údaje). Uživatel klikne `Ověřit`, přečte si informační modal, nechá si poslat ověřovací kód do datové schránky firmy a kód vloží. Při správném kódu se účet ověří (stav se změní), při chybném se zobrazí chyba a lze zadat kód znovu.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (správce účtu společnosti) ve stavu `Nepodařilo se ověřit` (hlavička `frantisek.navak`, chip `Členství je pozastaveno`).
- Ověření probíhá přes datovou schránku registrované firmy — uživatel musí mít přístup do datové schránky firmy.
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
1. **Krok 1 — Spuštění ověření (stránka Fakturační údaje, stav Nepodařilo se ověřit)** (obr. 1 a 4): breadcrumb `ActiJobs · Účet společnosti · Fakturační údaje`; chip `Členství je pozastaveno`; nahoře červený baner `Nepodařilo se ověřit identitu společnosti` s teal tlačítkem `Ověřit` (obr. 1) / `Vložit ověřovací kód` (obr. 4) vpravo; karta firmy `Google Czech Republic s.r.o.` s údaji (Stát působnosti Česká Republika, Datum registrace 11.02.2022, Právní forma Společnost s ručením omezeným, Typ firmy Ziskový subjekt, Stav ověření červený badge `Nepodařilo se ověřit` + inline tlačítko `Ověřit`/`Vložit ověřovací kód`), `Aktualizováno z rejstříku 04.11.2023 - 15:35`, legenda barev (`Data z rejstříku` / `Manuálně upravená data` / `Čeká na schválení`), `Město` Praha 5 - Smíchov + fialově Praha 5 - Radlice, `DIČ` Neplátce DPH + oranžově CZ27604977, dole tlačítko `Upravit`; patička.
2. **Krok 1 — Informační modal „Ověření identity společnosti“** (obr. 2): bílý modální dialog na šedém pozadí, hlavička `Ověření identity společnosti` + teal kruhové X. Text: „Pro spuštění členství a všech funkcí portálu ActiJobs Business je potřeba kvůli naší i Vaší bezpečnosti ověřit identitu Vaší společnosti. Bohužel se nám nepodařilo Vaši společnost ověřit našimi vnitřními procesy. Proto ověření probíhá přes datovou schránku vaší firmy. Po kliknutí na tlačítko "Odeslat kód" Vám zašleme ověřovací kód do vaší datové schránky a zobrazíme pole pro jeho zadání“. Patička: `Zavřít` (červené/salmon) / `Odeslat kód` (teal).
3. **Krok 2 — Vložení ověřovacího kódu** (obr. 3): modal `Ověření identity společnosti` s podtitulem `Vložení ověřovacího kódu`; text `Ověřovací kód jsme Vám zaslali do Vaší datové schránky`; pole s labelem `Ověřovací kód` a placeholderem `Zde vložte ověřovací kód`; pod ním text `Nepřišel Vám kód ?` + odkaz `Klikněte zde`; patička `Potvrdit` (teal). X v hlavičce.
4. **Krok 3 — Úspěch** (obr. 5): modal `Ověření identity společnosti`; mentolové kolečko s fajfkou, text `Ověření společnosti identity proběhlo úspěšně`, tlačítko `Ok` (teal).
5. **Krok 3 — Chyba** (obr. 6 a 7): modal `Ověření identity společnosti` s podtitulem `Vložení ověřovacího kódu`; růžové kolečko s červeným X, text `Ověřovací kód není správný`, tlačítko `Zadat znovu` (teal).

## Uživatelský průběh (kroky)
1. Uživatel je na stránce Fakturační údaje ve stavu `Nepodařilo se ověřit` (červený baner + badge, chip `Členství je pozastaveno`) → klikne `Ověřit` → otevře se modal `Ověření identity společnosti` s informacemi (obr. 2).
2. Klik `Odeslat kód` → systém odešle ověřovací kód do datové schránky firmy a zobrazí pole `Ověřovací kód` (modal s podtitulem `Vložení ověřovacího kódu`); na stránce se tlačítka změní na `Vložit ověřovací kód` (obr. 4).
3. Uživatel vloží kód a klikne `Potvrdit`:
   - **Správný kód** → modal `Ověření společnosti identity proběhlo úspěšně` + `Ok`; po `Ok` se stav účtu změní (na `Ověřeno datovou schránkou`, viz Detail) a účet je ověřený.
   - **Neplatný kód** → modal `Ověřovací kód není správný` + `Zadat znovu`; klik `Zadat znovu` → návrat k zadání kódu (kód lze zadat znovu).
4. Větev `Nepřišel Vám kód ? Klikněte zde` → opětovné odeslání kódu (pravděpodobně; přesné chování není na screenshotu).
5. Větev `Zavřít` / X v informačním modalu → zavření bez odeslání kódu, návrat na stránku ve stavu `Nepodařilo se ověřit`.
6. Limit pokusů: počet pokusů o zadání kódu musí být omezený; po vyčerpání se proces uzavře a je potřeba kontaktovat podporu (text poznámky pro vývoj; chybový stav není na screenshotu).

## Formuláře, pole a tabulky
| Prvek | Label / text | Typ | Poznámka |
|---|---|---|---|
| Pole kódu | `Ověřovací kód` (placeholder `Zde vložte ověřovací kód`) | text | ověřovací kód z datové schránky |
| Odkaz | `Nepřišel Vám kód ? Klikněte zde` | link | opětovné odeslání kódu (předpoklad) |
| Tlačítka | `Zavřít`, `Odeslat kód`, `Potvrdit`, `Zadat znovu`, `Ok` | tlačítka | Zavřít je červené, ostatní teal |
| Tlačítka na stránce | `Ověřit` → `Vložit ověřovací kód` | tlačítka | v baneru i inline u Stav ověření |

## Pravidla a validace
- Ověřovací kód se posílá do **datové schránky registrované firmy**.
- Při správném kódu se účet ověří a stav se změní (na `Ověřeno datovou schránkou`).
- Při neplatném kódu se zobrazí „Ověřovací kód není správný“ a kód lze zadat znovu (`Zadat znovu`).
- Počet pokusů o zadání kódu musí být omezený; po vyčerpání se proces uzavře a uživatel musí kontaktovat podporu (bez kvantifikace limitu na stránce).
- Ověření identity je podmínkou pro spuštění členství a všech funkcí portálu ActiJobs Business (text modalu); ve stavu `Nepodařilo se ověřit` je členství pozastaveno (chip).
- Tlačítko `Ověřit` se po odeslání kódu mění na `Vložit ověřovací kód`.

## Navigace a vazby
- Vstup: [Detail fakturačních údajů](detail-TBt.md) ve stavu `Nepodařilo se ověřit` → tlačítko `Ověřit`.
- Související: [Detail fakturačních údajů](detail-TBt.md).
- Po úspěchu `Ok` → návrat na stránku Fakturační údaje s novým stavem `Ověřeno datovou schránkou`.

## Data a entity
- Firma / účet: stav ověření (`Nepodařilo se ověřit` → `Ověřeno datovou schránkou`), ověřovací kód, datová schránka firmy, počet pokusů o zadání kódu.
- Stav členství (`Členství je pozastaveno`).

## Obrázky (co na nich skutečně je)
1. **Nepodařilo se ověřit – tlačítko Ověřit** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-053-cursor-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-053-cursor-clean.png — stránka Fakturační údaje se stavem `Nepodařilo se ověřit` (červený baner + badge + tlačítka `Ověřit`), chip `Členství je pozastaveno`, legenda barev, fialové město Praha 5 - Radlice, oranžové DIČ CZ27604977. Potvrzuje text.
2. **Ověření identity – informace** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/dJCimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/dJCimage.png — modal `Ověření identity společnosti` s odstavcem o ověření přes datovou schránku a tlačítky `Zavřít` / `Odeslat kód`. Potvrzuje text.
3. **Vložení kódu** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/M6Wimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/M6Wimage.png — modal `Ověření identity společnosti` / `Vložení ověřovacího kódu`, text o zaslání kódu do datové schránky, prázdné pole `Ověřovací kód` (placeholder `Zde vložte ověřovací kód`), odkaz `Nepřišel Vám kód ? Klikněte zde`, tlačítko `Potvrdit`. Potvrzuje text; text ale mluví o „stejném okně s vyplněným kódem“ — vyplněný kód na screenshotu není.
4. **Vložení kódu – varianta** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-054-cursor-clean.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-054-cursor-clean.png — **nikoli okno s vyplněným kódem**, ale stránka Fakturační údaje ve stavu `Nepodařilo se ověřit` s tlačítky `Vložit ověřovací kód` (v baneru i inline). Text ho popisuje jako „stejné okno s vyplněným kódem“ — rozpor.
5. **Potvrzení kódu – úspěch** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/3a7image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/3a7image.png — modal s fajfkou, `Ověření společnosti identity proběhlo úspěšně`, `Ok`. Potvrzuje text.
6. **Potvrzení kódu – chyba** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/TjZimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/TjZimage.png — modal s červeným X, `Ověřovací kód není správný`, `Zadat znovu`. Potvrzuje text.
7. **Potvrzení kódu – chyba varianta** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/CZSimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/CZSimage.png — duplicitní screenshot stejné chybové obrazovky (`Ověřovací kód není správný`, `Zadat znovu`). Potvrzuje text.

## Rozpory a otevřené otázky
- Text 2. kroku: „Výsledek: pole pro vložení kódu… Co je vidět: stejné okno s vyplněným kódem.“ Obr. 3 ukazuje **prázdné** pole, obr. 4 je stránka s tlačítkem `Vložit ověřovací kód`, ne okno s vyplněným kódem — chybí důkaz stavu s vyplněným kódem.
- Text u Kroku 2 říká „Akce: klik na Odeslat kód → pole pro vložení kódu“; není jasné, zda jde o stejný modal přepnutý na krok 2 (screenshot 3 má podtitulek `Vložení ověřovacího kódu`), nebo nové okno.
- Text o omezení pokusů je jen v poznámce pro vývoj; chybí číslo limitu, hláška po vyčerpání i UI stav.
- Není doloženo chování odkazu `Klikněte zde` (opětovné odeslání kódu? nový kód? cooldown?).
- Není popsáno, zda lze ověření dokončit i jinak (bankovním účtem) z tohoto stavu — tlačítko `Ověřit` vede na kód z datové schránky.
- Text hlášky úspěchu má neobvyklý slovosled „Ověření společnosti identity proběhlo úspěšně“ — přesně dle screenshotu.

## Poznámka pro kroková vizualizaci
- Uzly: `Fakturační údaje – Nepodařilo se ověřit` → `Ověření identity společnosti – info modal` → `Vložení ověřovacího kódu` → `Potvrzení kódu` → [úspěch] `Ověření proběhlo úspěšně` → `Ok` → `Fakturační údaje – Ověřeno datovou schránkou`; [chyba] `Ověřovací kód není správný` → `Zadat znovu` → `Vložení ověřovacího kódu`.
- Hrany: `Ověřit` → info modal; `Odeslat kód` → kódový formulář; `Potvrdit` → úspěch/chyba; `Zavřít`/X → zpět na stránku; `Klikněte zde` → opětovné odeslání (TBD); vyčerpání pokusů → uzavřeno + kontakt podpory (TBD).

## Tooling potřeba v Atrium
- Modální wizard ověření (info → odeslání kódu → zadání kódu → success/error) s přesnými texty a ikonami.
- Stavový automat ověření firmy a počítadlo pokusů s limitem (i když UI hláška není doložena, byznys pravidlo ano).
- Vazba na datovou schránku jako externí kanál doručení kódu (simulace).
- Evidence rozdílů mezi textem a screenshoty (vyplněný kód, limit pokusů).
