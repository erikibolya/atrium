# Detail firmy

- **ID:** `business/muj-ucet-sUe/detail-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-firmy
- **Důvěryhodnost:** vysoká — text i 5 screenshotů popisují shodný modální detail firmy v 5 variantách; drobná datová nekonzistence (Datum ověření vyplněné i u neschválené firmy).

## Shrnutí
Modální okno `Detail firmy` zobrazuje základní registrační údaje firmy a její stav (Aktivní / Neaktivní) včetně upozornění na průběh schvalování. Otevírá se z výpisu firem (`Firmy a subjekty – Výpis`). Podle stavu nabízí tlačítka `Zavřít`, `Smazat` nebo `Možnosti` (aktivace/deaktivace/smazání).

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business, správce účtu (výpis firem → klik na firmu).
- Akce dostupné podle stavu firmy: neschválená firma umožňuje `Smazat`; aktivní/neaktivní firma umožňuje otevřít `Možnosti`.
- Nepřihlášený uživatel detail nevidí.

## Obrazovky a stavy
Společný vzhled: bílý modální dialog na šedém pozadí, hlavička `Detail firmy` + teal kruhové X vpravo nahoře. V těle nadpis firmy (`Google Czech Republic s.r.o.`), pod ním řádky s šedými ikonami vlevo a hodnotami vpravo: `Ičo`, `Datum registrace`, `Datum ověření`, `Právní forma`, `Typ firmy` (s info ikonou), `Stav` (s info ikonou; barevný badge). Patička šedý pruh s tlačítky.

1. **Aktivní firma** (obr. 1): bez alertu; `Ičo 27604977`, `Datum registrace 11.02.2022`, `Datum ověření 13.02.2022`, `Právní forma Společnost s ručením omezeným`, `Typ firmy Ziskový subjekt`, `Stav` badge `Aktivní` (teal, check). Patička: tlačítko `Zavřít` (outline, vystředěné).
2. **Neaktivní – firma nebyla schválena** (obr. 2): nahoře červený alert pruh s ikonou vykřičníku: `Firma nebyla schválena` + „Firmu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“; stejné údaje včetně `Datum ověření 13.02.2022`; `Stav` badge `Neaktivní` (růžový, ikona zákazu). Patička: `Zavřít` (outline) + `Smazat` (červené).
3. **Neaktivní – firma se schvaluje** (obr. 3): nahoře oranžový alert `Firma byla odeslána ke schválení` + „Firma se schvaluje ve všední dny a trvá maximálně 48h“; údaje stejné; badge `Neaktivní`. Patička: jen `Zavřít`.
4. **Neaktivní firma s Možnostmi** (obr. 4): bez alertu; údaje stejné; badge `Neaktivní`; patička `Zavřít` + `••• Možnosti` (outline s ikonou tří teček).
5. **Aktivní firma s Možnostmi** (obr. 5): bez alertu; badge `Aktivní`; patička `Zavřít` + `••• Možnosti`.

## Uživatelský průběh (kroky)
1. Uživatel ve výpisu firem klikne na firmu → systém otevře modal `Detail firmy` podle stavu firmy (aktivní / neaktivní / schvaluje se / nebyla schválena).
2. Klik `Zavřít` nebo X → zavření modalu a návrat do výpisu firem.
3. Stav „nebyla schválena“: uživatel může kliknout `Smazat` → přechod do toku [Smazat firmu](smazat-firmu.md); nebo kontaktovat podporu na `overeni@actijobs.com` / `+420 123 456 789`.
4. Stav „schvaluje se“: pouze `Zavřít`; čeká se na schválení (max. 48 h ve všední dny).
5. Stav aktivní/neaktivní: klik `••• Možnosti` → otevře se menu [Možnosti firmy](moznosti-firmy.md) (Aktivovat/Deaktivovat/Smazat).

## Formuláře, pole a tabulky
| Prvek | Label | Hodnota (mock) | Poznámka |
|---|---|---|---|
| IČO | `Ičo` | `27604977` | read-only |
| Datum registrace | `Datum registrace` | `11.02.2022` | read-only |
| Datum ověření | `Datum ověření` | `13.02.2022` | read-only; vyplněno u všech variant |
| Právní forma | `Právní forma` | `Společnost s ručením omezeným` | read-only |
| Typ firmy | `Typ firmy` (i) | `Ziskový subjekt` | read-only, info tooltip |
| Stav | `Stav` (i) | `Aktivní` / `Neaktivní` | badge s ikonou |
| Nadpis | — | `Google Czech Republic s.r.o.` | název firmy |

Tlačítka: `Zavřít`, `Smazat` (červené), `••• Možnosti`; zavírací X.

## Pravidla a validace
- Stav firmy určuje dostupné akce: neschválená firma → `Smazat`; schvalující se → pouze `Zavřít`; aktivní/neaktivní → `Možnosti`.
- Alert `Firma nebyla schválena` obsahuje kontakt na ověření `overeni@actijobs.com` a `+420 123 456 789`.
- Alert `Firma byla odeslána ke schválení` obsahuje lhůtu „ve všední dny, max. 48h“.
- Aktivní firma má zelený/teal badge `Aktivní`, neaktivní růžový badge `Neaktivní`.
- Detail je pouze read-only přehled; editace údajů není na obrazovce dostupná.

## Navigace a vazby
- Vstup: [Firmy a subjekty – Výpis](firmy-a-subjekty-vypis.md) → klik na firmu.
- Související: [Možnosti firmy](moznosti-firmy.md), [Smazat firmu](smazat-firmu.md), [Aktivovat firmu](aktivovat-firmu.md), [Deaktivovat firmu](deaktivovat-firmu.md).
- Po `Zavřít`/X zpět do výpisu firem.

## Data a entity
- Firma: název, IČO, datum registrace, datum ověření, právní forma, typ firmy, stav (Aktivní/Neaktivní), stav schvalovacího procesu (schvaluje se / nebyla schválena).

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Detail firmy – aktivní** — `subjekty-detail-01-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-detail-01-v2.png — modal `Detail firmy`, Google Czech Republic s.r.o., Ičo 27604977, Datum registrace 11.02.2022, Datum ověření 13.02.2022, Právní forma Společnost s ručením omezeným, Typ firmy Ziskový subjekt, Stav Aktivní, tlačítko Zavřít. Potvrzuje text.
2. **Detail firmy – neaktivní, nebyla schválena** — `subjekty-detail-02-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-detail-02-v2.png — červený alert `Firma nebyla schválena` s kontaktem, údaje firmy, badge Neaktivní, tlačítka Zavřít / Smazat. Potvrzuje text.
3. **Detail firmy – neaktivní, firma se schvaluje** — `subjekty-detail-03-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-detail-03-v2.png — oranžový alert `Firma byla odeslána ke schválení / Firma se schvaluje ve všední dny a trvá maximálně 48h`, badge Neaktivní, tlačítko Zavřít. Potvrzuje text.
4. **Detail firmy – neaktivní s Možnostmi** — `subjekty-detail-04-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-detail-04-v2.png — bez alertu, badge Neaktivní, tlačítka Zavřít + `••• Možnosti`. Potvrzuje text.
5. **Detail firmy – aktivní s Možnostmi** — `subjekty-detail-05-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-detail-05-v2.png — bez alertu, badge Aktivní, tlačítka Zavřít + `••• Možnosti`. Potvrzuje text.

## Rozpory a otevřené otázky
- U „Firmy nebyla schválena“ i „Firma se schvaluje“ je vyplněné `Datum ověření 13.02.2022`, což nedává smysl (firma ještě neověřena) — pravděpodobně mock data.
- Všechny varianty ukazují stejné datum ověření i pro aktivní stav; není popsáno, kdy se datum ověření nastavuje.
- Není popsáno, kdy přesně nastane stav „Neaktivní bez alertu“ (obr. 4) vs „Neaktivní – nebyla schválena“ vs „Neaktivní – schvaluje se“ (patrně deaktivovaná dříve aktivní firma).
- Text popisuje „Detail firmy“ jako modal s akcí Možnosti; na obr. 1 chybí tlačítko Možnosti (jen Zavřít).
- Není vysvětleno, proč je u neschválené firmy dostupné Smazat, ale u rozepsané schvalované jen Zavřít.

## Poznámka pro kroková vizualizace
- Uzly: `Firmy a subjekty – Výpis` → `Detail firmy (modal)` s větvemi podle stavu: `Aktivní`, `Neaktivní`, `Neaktivní – schvaluje se`, `Neaktivní – nebyla schválena`.
- Hrany: klik na firmu → detail; `Zavřít`/X → výpis; `Smazat` (u nebyla schválena) → `Smazat firmu`; `••• Možnosti` (aktivní/neaktivní) → `Možnosti firmy`.

## Tooling potřeba v Atrium
- Modální detail entity s read-only řádky (ikona + label + hodnota), stavovým badge a kondicionálními alerty (červený/oranžový) a patičkou tlačítek podle stavu.
- Stavový automat firmy a vazba na navazující akce (Smazat/Aktivovat/Deaktivovat).
- Info tooltipy u `Typ firmy` a `Stav`.
