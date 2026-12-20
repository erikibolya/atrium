# Uchazeči – Detail – ActiAgenti

- **ID:** `admin/uchazeci/uchazeci-detail-actiagenti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-actiagenti
- **Důvěryhodnost:** vysoká – plný screenshot (`uchazeci-actiagenti-full.png`) potvrzuje text a ukazuje přesný formát řádků.

## Shrnutí
Třetí tab detailu uchazeče v administraci (**ActiAgenti**) zobrazuje uložená hledání (ActiAgenty) uchazeče – tedy profese/pozice a parametry hledání (lokalita, mzda, úvazek, typ smlouvy). Admin je vidí pasivně jako seznam bez dalších akcí.

## Aktéři a oprávnění
- Přihlášený admin (Admin → Uchazeči → Detail → tab ActiAgenti).
- Pouze náhled; žádné úpravy, mazání ani spouštění agentů nejsou na obrazovce dostupné.

## Obrazovky a stavy
**Admin shell:** shodný s ostatními – topbar „Logo napis“ / Oznámení / Odhlášení; levé menu s aktivní položkou **Uchazeči** (teal pruh), dole Uživatelé.

**Hlavička detailu (obr. 1):**
- Breadcrumb `Výpis - Detail`.
- Karta **Lenka Malá**, Telefon `+420 789 456 123` + kopírování, Email `lenka.mala@seznam.cz` + kopírování.
- Taby: `Odpovědi`, `Uložené nabídky`, **`ActiAgenti`** (aktivní – teal orámování).

**Obsah tabu ActiAgenti (obr. 1):** bílá karta se 3 řádky oddělenými linkou; každý řádek má tučný název (profese/pozice) a pod ním šedý řádek parametrů oddělených čárkou:
1. **Asistentka** — `Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek`.
2. **Asistentka, Recepční, Administrativní pracovník, Referent** — `Z domova, Od 25 000 Kč, Plný úvazek, Pracovní smlouva, IČO`.
3. **Sekretářka** — `Jihlava + 10 Km, S možností práce z domova, Od 25 000 Kč, Plný úvazek`.

Žádné stavy/empty state nejsou vyobrazeny.

## Uživatelský průběh (kroky)
1. Admin na Detailu uchazeče klikne na tab **ActiAgenti** → zobrazí se seznam uložených hledání uchazeče (obr. 1).
2. Admin si přečte název a parametry každého agenta (lokalita, mzda, úvazek, typ smlouvy, práce z domova).
3. Klik na tab **Odpovědi** / **Uložené nabídky** → přepnutí na jiný obsah detailu.
4. Klik na `Výpis` v breadcrumbu → návrat na výpis uchazečů.
5. Žádné akce (editace, aktivace, smazání agenta) nejsou v adminu dostupné.

## Formuláře, pole a tabulky
- **Taby:** `Odpovědi`, `Uložené nabídky`, `ActiAgenti`.
- **Řádek ActiAgenta:** název (jedna nebo více profesí oddělených čárkou, tučně) + parametry hledání v šedém řádku:
  - lokalita včetně okruhu (`Jihlava + 10 Km`) nebo `Z domova` / `S možností práce z domova`,
  - minimální mzda (`Od 25 000 Kč`),
  - pracovní úvazek (`Plný úvazek`),
  - typ smluvního vztahu (`Pracovní smlouva`, `IČO`).
- Bez formulářových prvků, bez tlačítek, bez štítků stavu.

## Pravidla a validace
- Read-only zobrazení.
- Jeden ActiAgent může obsahovat více profesí (řádek 2: 4 profese) i více typů smlouvy (`Pracovní smlouva, IČO`) a kombinaci práce z domova.
- Lokalita se může vázat na město s okruhem `+ N Km`, nebo být `Z domova`.
- Pořadí parametrů na screenshotu: lokalita → mzda → úvazek → (typ smlouvy).

## Navigace a vazby
- Vstup: `Uchazeči – Výpis` → Detail uchazeče → tab `ActiAgenti`.
- Příbuzné taby: `Uchazeči – Detail – Odpovědi`, `Uchazeči – Detail – Uložené nabídky`.
- Breadcrumb `Výpis` → `Uchazeči – Výpis`.
- Levé menu: Dashboard, Tikety, Inzerenti, Uchazeči (aktivní), Inzerce, Účetnictví, Promo kódy, Nastavení, Uživatelé.
- Funkce ActiAgent (uložené hledání na Public / Můj účet) není na této stránce detailně popsána.

## Data a entity
- **Uchazeč:** Lenka Malá, telefon, e-mail.
- **ActiAgent (uložené hledání):** název profese/profesí; lokalita (`Jihlava + 10 Km`, `Z domova`, `S možností práce z domova`); minimální mzda (`Od 25 000 Kč`); úvazek (`Plný úvazek`); typ smlouvy (`Pracovní smlouva`, `IČO`).
- Vazba uchazeč → jeho ActiAgenti.

## Obrázky (co na nich skutečně je)
1. **Detail uchazeče – ActiAgenti** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/uchazeci-actiagenti-full.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-actiagenti-full.png – admin detail Lenka Malá s aktivním tabem ActiAgenti, tři řádky agentů: Asistentka (Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek); Asistentka, Recepční, Administrativní pracovník, Referent (Z domova, Od 25 000 Kč, Plný úvazek, Pracovní smlouva, IČO); Sekretářka (Jihlava + 10 Km, S možností práce z domova, Od 25 000 Kč, Plný úvazek). Potvrzuje text; ukazuje přesnou kapitalizaci parametrů (`Km`, `Od`, `Plný úvazek`).

## Rozpory a otevřené otázky
- Dossier přepisuje parametry malými písmeny („Jihlava + 10 km, od 25 000 Kč, plný úvazek“); screenshot má každý segment s velkým začátečním písmenem (`Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek`) – kosmetický rozdíl.
- Chybí prázdný stav (uchazeč bez ActiAgentů), řazení, počet na stránce a jakýkoli proklik (např. na detail ActiAgenta nebo jeho výsledky).
- Není jasné, zda jde o aktivní či neaktivní agenty – žádný stavový indikátor na screenshotu není.

## Poznámka pro kroková vizualizace
- `Uchazeči – Výpis` → klik jméno → `Detail uchazeče` → klik tab `ActiAgenti` → `Detail – ActiAgenti (3 řádky)`.
- `Detail – ActiAgenti` → klik tab `Odpovědi` → `Detail – Odpovědi`; klik tab `Uložené nabídky` → `Detail – Uložené nabídky`.
- `Detail – ActiAgenti` → klik `Výpis` (breadcrumb) → `Uchazeči – Výpis`.
- Žádné akční uzly (read-only).

## Tooling potřeba v Atrium
- Stejná znovupoužitelná hlavička detailu uchazeče (breadcrumb + kontakt + taby) jako u ostatních detailů.
- Datový model ActiAgent (profese[], lokalita/okruh nebo Z domova, min. mzda, úvazek, typy smluv) a render parametrického šedého řádku.
- Read-only seznam bez akcí; prostor pro doplnění prázdného stavu a stavu agenta, pokud ho zadání později upřesní.
