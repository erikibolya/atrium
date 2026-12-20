# Aktivovat firmu

- **ID:** `business/muj-ucet-sUe/aktivovat-firmu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/aktivovat-firmu
- **Důvěryhodnost:** vysoká — text i 2 screenshoty popisují shodný potvrzovací dialog a výsledek; drobný rozdíl v tečce za hláškou (text ano, screenshot ne).

## Shrnutí
Potvrzovací a výsledkový dialog pro aktivaci neaktivní firmy z menu `Možnosti` v Detailu firmy. Uživatel potvrdí aktivaci firmy `Google Czech Republic s.r.o.`, systém firmu aktivuje a zobrazí hlášení o úspěchu.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (správce účtu) v Detailu firmy.
- Akce dostupná z menu `Možnosti` u neaktivní firmy (položka `Aktivovat`).
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
1. **Potvrzení** (obr. 1): bílý modální dialog na šedém pozadí, hlavička `Aktivovat firmu` + teal kruhové X. Tělo: text `Opravdu si přejete aktivovat tuto firmu ?`, pod ním tučně název `Google Czech Republic s.r.o.`. Patička (šedý pruh): `Zpět` (bílé outline) / `Aktivovat` (teal plné).
2. **Výsledek** (obr. 2): stejný dialog `Aktivovat firmu`; mentolové kolečko s fajfkou, text `Tato firma byla úspěšně aktivována`, tučně `Google Czech Republic s.r.o.`; patička `Ok` (teal, na šířku).

## Uživatelský průběh (kroky)
1. Uživatel v Detailu neaktivní firmy otevře `••• Možnosti` → klik `Aktivovat` → systém zobrazí potvrzovací dialog „Aktivovat firmu“.
2. Klik `Aktivovat` → systém firmu aktivuje a zobrazí výsledek `Tato firma byla úspěšně aktivována` + název firmy + `Ok`.
3. Klik `Ok` → zavření dialogu, firma je aktivní (stav Aktivní v Detailu i Výpisu).
4. Větev `Zpět` nebo X → zavření bez aktivace, návrat do Detailu firmy.

## Formuláře, pole a tabulky
- Bez formulářových polí; zobrazuje se název firmy (`Google Czech Republic s.r.o.`) jako potvrzení cíle akce.
- Tlačítka: `Zpět`, `Aktivovat`, `Ok`; zavírací X.

## Pravidla a validace
- Aktivovat lze pouze neaktivní firmu (položka `Aktivovat` se zobrazuje jen u neaktivní firmy v menu Možnosti).
- Aktivace vyžaduje potvrzení dialogem.
- Po aktivaci se stav změní na `Aktivní` (zelený/teal badge).
- Žádné další podmínky (např. blokace) nejsou na stránce uvedeny.

## Navigace a vazby
- Vstup: [Možnosti firmy](moznosti-firmy.md) (neaktivní firma) → `Aktivovat`; nebo [Detail firmy](detail-firmy.md).
- Související: [Deaktivovat firmu](deaktivovat-firmu.md).
- Po `Ok` návrat na Detail firmy / výpis firem — firma ve stavu Aktivní.

## Data a entity
- Firma (název, IČO, stav Aktivní/Neaktivní).

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Aktivovat firmu – potvrzení** — `subjekty-aktivovat-01-v3.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-aktivovat-01-v3.png — dialog „Aktivovat firmu“, „Opravdu si přejete aktivovat tuto firmu ?“, „Google Czech Republic s.r.o.“, tlačítka Zpět / Aktivovat. Potvrzuje text.
2. **Aktivovat firmu – výsledek** — `subjekty-aktivovat-02-v4.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-aktivovat-02-v4.png — dialog „Aktivovat firmu“, fajfka, „Tato firma byla úspěšně aktivována“, „Google Czech Republic s.r.o.“, tlačítko Ok. Potvrzuje text (text uvádí tečku na konci hlášky, screenshot ne).

## Rozpory a otevřené otázky
- Text uvádí hlášku s tečkou „Tato firma byla úspěšně aktivována.“, screenshot bez tečky.
- Není popsáno, zda je aktivace vázána na nějaké podmínky (např. ověření firmy, členství) — na rozdíl od deaktivace/smazání zde žádná blokace zmíněna není.
- Verze screenshotů (`-v3`, `-v4`) naznačuje opakované úpravy mocku.

## Poznámka pro kroková vizualizace
- Uzly: `Detail firmy (Neaktivní)` → `Možnosti firmy` → `Aktivovat – potvrzení` → `Aktivovat – výsledek (úspěch)` → `Detail firmy (Aktivní)`.
- Hrany: `Aktivovat` → potvrzení; potvrzení `Aktivovat` → výsledek; `Ok` → Detail (Aktivní); `Zpět`/X → Detail (Neaktivní).

## Tooling potřeba v Atrium
- Dvoukrokový potvrzovací dialog (potvrzení → success) s názvem entity v těle i výsledku.
- Stavový přechod entity Neaktivní → Aktivní a promítnutí do Detailu/Výpisu.
- Evidence přesných textů hlášek.
