# Deaktivovat firmu

- **ID:** `business/muj-ucet-sUe/deaktivovat-firmu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/deaktivovat-firmu
- **Důvěryhodnost:** vysoká — text i 3 screenshoty popisují potvrzení, blokaci i výsledek; drobný překlep v textu „přiřazená“ vs screenshot (pravděpodobně „přiřazená“).

## Shrnutí
Deaktivace aktivní firmy z menu `Možnosti` v Detailu firmy. Uživatel potvrdí deaktivaci; pokud je firma přiřazená k inzertnímu profilu, systém deaktivaci zablokuje s vysvětlením důvodu. Při úspěchu zobrazí hlášení o deaktivaci.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (správce účtu) v Detailu firmy.
- Akce dostupná z menu `Možnosti` u aktivní firmy (položka `Deaktivovat`).
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
1. **Potvrzení** (obr. 1): bílý modální dialog na šedém pozadí, hlavička `Deaktivovat firmu` + teal kruhové X. Tělo: `Opravdu si přejete deaktivovat tuto firmu ?`, tučně `Google Czech Republic s.r.o.`. Patička: `Zpět` (bílé outline) / `Deaktivovat` (červené/salmon).
2. **Nelze deaktivovat** (obr. 2): dialog `Deaktivovat firmu`; růžové kolečko s červeným X, text `Tuto firmu není momentálně možné deaktivovat`, tučně `Google Czech Republic s.r.o.`; oddělená sekce `Důvod` s šedým textem `Firma je přiřazená k inzertnímu profilu`; patička `Ok` (teal).
3. **Výsledek** (obr. 3): dialog `Deaktivovat firmu`; mentolové kolečko s fajfkou, `Tato firma byla úspěšně deaktivována`, tučně `Google Czech Republic s.r.o.`; patička `Ok` (teal).

## Uživatelský průběh (kroky)
1. Uživatel v Detailu aktivní firmy otevře `••• Možnosti` → klik `Deaktivovat` → systém zobrazí potvrzovací dialog „Deaktivovat firmu“.
2. Klik `Deaktivovat` → systém zkontroluje vazbu na inzertní profil:
   - **Blokace:** firma je přiřazená k inzertnímu profilu → zobrazí se dialog „Tuto firmu není momentálně možné deaktivovat“ s důvodem `Firma je přiřazená k inzertnímu profilu` a tlačítkem `Ok`; firma zůstává aktivní.
   - **Úspěch:** zobrazí se `Tato firma byla úspěšně deaktivována` + název firmy + `Ok`; stav firmy se změní na `Neaktivní`.
3. Klik `Ok` → zavření dialogu, návrat do Detailu firmy (Neaktivní) / výpisu.
4. Větev `Zpět` nebo X v potvrzení → zavření bez deaktivace.

## Formuláře, pole a tabulky
- Bez formulářových polí; zobrazuje se název firmy (`Google Czech Republic s.r.o.`).
- Tlačítka: `Zpět`, `Deaktivovat`, `Ok`; zavírací X.
- Blokace: label `Důvod` + hodnota `Firma je přiřazená k inzertnímu profilu`.

## Pravidla a validace
- Deaktivovat lze pouze aktivní firmu (položka `Deaktivovat` jen u aktivní firmy).
- **Blokace:** firmu nelze deaktivovat, je-li přiřazená k inzertnímu profilu; důvod se zobrazí v dialogu.
- Deaktivace vyžaduje potvrzení dialogem; po úspěchu se stav změní na `Neaktivní`.

## Navigace a vazby
- Vstup: [Možnosti firmy](moznosti-firmy.md) (aktivní firma) → `Deaktivovat`; nebo [Detail firmy](detail-firmy.md).
- Související: [Aktivovat firmu](aktivovat-firmu.md).
- Po úspěchu `Ok` → Detail firmy ve stavu Neaktivní.

## Data a entity
- Firma: název, IČO, stav (Aktivní/Neaktivní), vazba na inzertní profil (podmínka blokace).

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Deaktivovat firmu – potvrzení** — `subjekty-deaktivovat-01.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-deaktivovat-01.png — dialog „Deaktivovat firmu“, „Opravdu si přejete deaktivovat tuto firmu ?“, „Google Czech Republic s.r.o.“, tlačítka Zpět / Deaktivovat (červené). Potvrzuje text.
2. **Deaktivovat firmu – nelze** — `subjekty-deaktivovat-02.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-deaktivovat-02.png — dialog s červeným X, „Tuto firmu není momentálně možné deaktivovat“, „Google Czech Republic s.r.o.“, `Důvod: Firma je přiřazená k inzertnímu profilu`, tlačítko Ok. Potvrzuje text.
3. **Deaktivovat firmu – výsledek** — `subjekty-deaktivovat-03.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-deaktivovat-03.png — dialog s fajfkou, „Tato firma byla úspěšně deaktivována“, „Google Czech Republic s.r.o.“, tlačítko Ok. Potvrzuje text (bez tečky).

## Rozpory a otevřené otázky
- Text uvádí „Firma je přiřazená k inzertnímu profilu“ (s překlepem); screenshot v contact sheetu odpovídá textu (drobné písmo, nelze 100% rozlišit „přiřazená“ vs „přiřazená“).
- Text uvádí hlášku s tečkou „Tato firma byla úspěšně deaktivována.“, screenshot bez tečky.
- Není popsáno, zda lze deaktivovat firmu, která je `Fakturační subjekt` (hlavní firma účtu) — pravděpodobně by mohla být vázána na inzertní profil, ale není doloženo.
- Není vysvětleno, co se stane s nabídkami firmy po deaktivaci (na rozdíl od uživatele).

## Poznámka pro kroková vizualizace
- Uzly: `Detail firmy (Aktivní)` → `Možnosti firmy` → `Deaktivovat – potvrzení` → [blokace?] `Nelze deaktivovat (Důvod: přiřazená k inzertnímu profilu)` → `Ok` → Detail (Aktivní); [jinak] `Deaktivovat – výsledek (úspěch)` → `Ok` → `Detail firmy (Neaktivní)`.
- Hrany: `Deaktivovat` → potvrzení; potvrzení `Deaktivovat` → blokace / úspěch; `Zpět`/X → Detail (Aktivní).

## Tooling potřeba v Atrium
- Dvou-/tříkrokový dialog (potvrzení → blokace nebo success) s důvodem blokace.
- Business pravidlo blokace vázané na vazbu firma ↔ inzertní profil.
- Stavový přechod Aktivní → Neaktivní.
