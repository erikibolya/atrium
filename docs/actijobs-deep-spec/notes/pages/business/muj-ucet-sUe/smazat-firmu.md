# Smazat firmu

- **ID:** `business/muj-ucet-sUe/smazat-firmu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/smazat-firmu
- **Důvěryhodnost:** vysoká — text i 4 screenshoty popisují potvrzení, blokaci, zaškrtnuté potvrzení i výsledek; drobná neshoda v textu důvodu („přiřazená“).

## Shrnutí
Smazání firmy z účtu inzerenta z menu `Možnosti` v Detailu firmy. Uživatel musí potvrdit zaškrtnutím „Potvrzuji, že chci smazat firmu“; tlačítko `Smazat` je do zaškrtnutí neaktivní. Pokud je firma přiřazená k inzertnímu profilu, je smazání zablokováno s uvedením důvodu. Po úspěchu se zobrazí hlášení o smazání firmy z účtu.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (správce účtu) v Detailu firmy.
- Akce dostupná z menu `Možnosti` firmy (v obou stavech — aktivní i neaktivní — položka `Smazat`; v Detailu neschválené firmy přímo tlačítko `Smazat`).
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
1. **Potvrzení nezaškrtnuté** (obr. 1): bílý modální dialog na šedém pozadí, hlavička `Smazat firmu` + teal kruhové X. Tělo: `Opravdu si přejete smazat tuto firmu z účtu inzerenta ?`, tučně `Google Czech Republic s.r.o.`. Oddělený žlutý pruh: nezaškrtnutý checkbox + žlutý text `Potvrzuji, že chci smazat firmu` + žlutá výstražná ikona trojúhelníku vpravo. Patička: `Zpět` (bílé outline) / `Smazat` (světle růžové = neaktivní).
2. **Nelze smazat** (obr. 2): dialog `Smazat firmu`; růžové kolečko s červeným X, `Tuto firmu není momentálně možné smazat`, tučně `Google Czech Republic s.r.o.`; sekce `Důvod` s šedým textem `Firma je přiřazená k inzertnímu profilu`; patička `Ok` (teal).
3. **Potvrzení zaškrtnuté** (obr. 3): stejný dialog jako obr. 1, checkbox `Potvrzuji, že chci smazat firmu` zaškrtnutý, tlačítko `Smazat` aktivní (červené/salmon).
4. **Výsledek** (obr. 4): dialog `Smazat firmu`; mentolové kolečko s fajfkou, `Tato firma byla úspěšně smazána z účtu`, tučně `Google Czech Republic s.r.o.`; patička `Ok` (teal).

## Uživatelský průběh (kroky)
1. Uživatel otevře `••• Možnosti` firmy → klik `Smazat` (nebo v Detailu neschválené firmy klik `Smazat`) → systém zobrazí dialog `Smazat firmu` s nezaškrtnutým potvrzením a neaktivním tlačítkem `Smazat`.
2. Uživatel zaškrtne `Potvrzuji, že chci smazat firmu` → tlačítko `Smazat` se aktivuje.
3. Klik `Smazat` → systém zkontroluje vazbu na inzertní profil:
   - **Blokace:** firma je přiřazená k inzertnímu profilu → dialog „Tuto firmu není momentálně možné smazat“ s důvodem `Firma je přiřazená k inzertnímu profilu` + `Ok`; firma zůstává.
   - **Úspěch:** dialog `Tato firma byla úspěšně smazána z účtu` + název firmy + `Ok`; firma zmizí z výpisu firem.
4. Klik `Ok` → zavření dialogu, návrat na výpis firem.
5. Větev `Zpět` nebo X → zavření bez smazání.
6. Bez zaškrtnutí checkboxu zůstává `Smazat` neaktivní (nelze pokračovat).

## Formuláře, pole a tabulky
- Checkbox: `Potvrzuji, že chci smazat firmu` (žluté zvýraznění, povinné pro aktivaci tlačítka `Smazat`).
- Zobrazený název firmy: `Google Czech Republic s.r.o.`
- Tlačítka: `Zpět`, `Smazat` (disabled světle růžové / enabled červené), `Ok`; zavírací X.
- Blokace: label `Důvod` + hodnota `Firma je přiřazená k inzertnímu profilu`.

## Pravidla a validace
- Tlačítko `Smazat` je neaktivní, dokud uživatel nezaškrtne `Potvrzuji, že chci smazat firmu`.
- **Blokace:** firmu nelze smazat, je-li přiřazená k inzertnímu profilu; důvod se zobrazí.
- Smazání je nevratné (z kontextu potvrzení; odstranění firmy z účtu inzerenta).
- Po úspěchu se firma odstraní z účtu (z výpisu firem).

## Navigace a vazby
- Vstup: [Možnosti firmy](moznosti-firmy.md) → `Smazat`; nebo [Detail firmy](detail-firmy.md) → `Smazat` (u firmy „nebyla schválena“).
- Související: [Firmy a subjekty – Výpis](firmy-a-subjekty-vypis.md).
- Po `Ok` návrat na výpis firem (firma odstraněna).

## Data a entity
- Firma: název, IČO, stav, vazba na inzertní profil (podmínka blokace), vazba na účet inzerenta.

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Smazat firmu – potvrzení nezaškrtnuté** — `subjekty-smazat-01.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-smazat-01.png — dialog „Smazat firmu“, „Opravdu si přejete smazat tuto firmu z účtu inzerenta ?“, „Google Czech Republic s.r.o.“, nezaškrtnutý žlutý checkbox „Potvrzuji, že chci smazat firmu“ + výstražná ikona, tlačítka Zpět / Smazat (neaktivní světle růžové). Potvrzuje text.
2. **Smazat firmu – nelze** — `subjekty-smazat-02.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-smazat-02.png — dialog s červeným X, „Tuto firmu není momentálně možné smazat“, „Google Czech Republic s.r.o.“, `Důvod: Firma je přiřazená k inzertnímu profilu`, tlačítko Ok. Potvrzuje text.
3. **Smazat firmu – potvrzení zaškrtnuté** — `subjekty-smazat-03.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-smazat-03.png — stejný dialog, checkbox zaškrtnutý, tlačítko Smazat aktivní červené. Potvrzuje text.
4. **Smazat firmu – výsledek** — `subjekty-smazat-04.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-smazat-04.png — dialog s fajfkou, „Tato firma byla úspěšně smazána z účtu“, „Google Czech Republic s.r.o.“, tlačítko Ok. Potvrzuje text (text uvádí tečku na konci hlášky).

## Rozpory a otevřené otázky
- Text uvádí důvod „Firma je přiřazená k inzertnímu profilu“ (překlep); screenshot odpovídá (drobný text).
- Text uvádí výsledek s tečkou „Tato firma byla úspěšně smazána z účtu.“, screenshot bez tečky.
- Není popsáno, zda se smazáním firmy se mažou i její nabídky/historie, nebo jen odpojí od účtu.
- Není doloženo, zda je blokace „přiřazená k inzertnímu profilu“ stejná i pro neschválenou firmu (v Detailu neschválené firmy je tlačítko Smazat dostupné).
- Není vysvětleno, zda může uživatel smazat hlavní `Fakturační subjekt` účtu.

## Poznámka pro kroková vizualizaci
- Uzly: `Detail firmy` / `Možnosti firmy` → `Smazat – potvrzení (nezaškrtnuté, Smazat disabled)` → zaškrtnutí checkboxu → `Potvrzení (zaškrtnuté, Smazat enabled)` → [blokace?] `Nelze smazat (Důvod: přiřazená k inzertnímu profilu)` → `Ok`; [jinak] `Smazat – výsledek (úspěch)` → `Ok` → `Výpis firem (bez firmy)`.
- Hrany: `Zpět`/X → Detail; `Smazat` → blokace / úspěch.

## Tooling potřeba v Atrium
- Dialog s podmíněně aktivním tlačítkem (checkbox gate) a varovným žlutým pruhem.
- Blokace akce s důvodem (vazba na inzertní profil).
- Success stav a odstranění entity z výpisu.
- Evidence přesných textů (včetně rozdílu tečky).
