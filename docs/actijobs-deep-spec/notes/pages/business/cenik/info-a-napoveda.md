# Info a nápověda

- **ID:** `business/cenik/info-a-napoveda`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/info-a-napoveda
- **Důvěryhodnost:** vysoká – všech 6 info modálů je čitelně na contact sheetu i v textu a texty sedí; drobná neshoda je v podtitulu modalu č. 2 (text vs. obrázek).

## Shrnutí
Sada **vysvětlujících info modálů** k jednotlivým položkám ceníku ActiJobs. Otevírají se kliknutím na ikonu nápovědy ⓘ u položky v ceníku (Přehled / Porovnání). Každý modal má titulek „Info“, podtitul s názvem vysvětlované položky, textové odrážky a zavírací X. Témata: inzerce zdarma v rámci členství (limit 1 inzerát), inzerce zdarma – neomezené množství, ActiBony, Logo v inzerátech, Sleva na zvýraznění inzerce, Významný zaměstnavatel.

## Aktéři a oprávnění
- Veřejnost / nepřihlášený i přihlášený firemní uživatel: kdokoli, kdo otevře ceník, může kliknout na ⓘ a otevřít kterýkoli info modal.
- Žádná oprávnění ani role nejsou pro zobrazení nápovědy omezena.
- Modal se otevírá z ceníku (na stránce i v modálním okně, viz `business/cenik/prehled` a `business/cenik/porovnani`).

## Obrazovky a stavy
Všechny modaly sdílí stejný design: bílé zaoblené okno na šedém ztmaveném pozadí, vlevo nahoře titulek **„Info“**, pod ním šedý podtitul (název položky), vpravo nahoře teal kruhové tlačítko **X** (zavřít), obsah v podobě teal odrážek (kromě modalu 5, kde je jen odstavec).

### 1. Info – Inzerce zdarma v rámci členství (obr. 1)
- Titulek „Info“; podtitul „Inzerce zdarma v rámci členství“.
- Odrážky:
  - „Po dobu jednoho roku (365 dní) je možné mít vždy vystaven maximálně jeden inzerát zdarma.“
  - „Inzerát zdarma můžete vystavovat opakovaně po dobu jednoho roku (365 dní)“
  - „Další nebo zvýrazněné inzerce je možné dokoupit za ActiBony (kredity)“

### 2. Info – Inzerce zdarma – neomezené množství (obr. 2)
- Titulek „Info“; podtitul na obrázku **„Inzerce zdarma v rámci členství“** (text stránky nadpis „Inzerce zdarma – neomezené množství“ – rozpor v podtitulu).
- Odrážky:
  - „Po dobu jednoho roku (365 dní) je možné mít vystaveno neomezené množství inzerátů zdarma“
  - „Zvýrazněné inzerce je možné dokoupit za ActiBony (kredity)“

### 3. Info – ActiBony (obr. 3)
- Titulek „Info“; podtitul „ActiBony“.
- Odrážky:
  - „ActiBony jsou kredity za které je možné si kupovat zvýrazněnou inzerci.“
  - „Jsou součástí členství nebo si je případně můžete dokoupit.“

### 4. Info – Logo v inzerátech (obr. 4)
- Titulek „Info“; podtitul „Logo v inzerátech“.
- Tučný nadpis „Logo se zobrazuje:“ a odrážky:
  - „Ve výpisu nabídek“
  - „V detailu nabídky“

### 5. Info – Sleva na zvýraznění inzerce (obr. 5)
- Titulek „Info“; podtitul „Sleva na zvýraznění inzerce“.
- Jedna věta (bez odrážky): „Sleva na inzerce, které zvýrazňují vaši nabídku ve výpisu a v detailu nabídek“ (text stránky: „…ve výpisu a v detailu nabídek.“).

### 6. Info – Významný zaměstnavatel (obr. 6)
- Titulek „Info“; podtitul „Významný zaměstnavatel“.
- Odrážky:
  - „Logo na hlavní stránce (rotující zobrazení)“
  - „Logo ve výpisu nabídek v panelu ‚Významní zaměstnavatelé‘“
  - „Označení ‚Významný zaměstnavatel‘ v detailu nabídky“
  - „Grafické zvýraznění ve výpisu inzerentů“

## Uživatelský průběh (kroky)
1. Uživatel je na Ceníku (Přehled nebo Porovnání, na stránce nebo v modálním okně) a klikne na ikonu nápovědy ⓘ u položky (např. „Max. 1 souběžně vystavená inzerce BRONZE zdarma“, „ActiBony“, „Logo v inzerátech“, „Sleva na zvýraznění inzerce“, „Významný zaměstnavatel“).
2. Systém otevře info modal „Info“ s podtitulkem a vysvětlujícím textem k dané položce.
3. Uživatel klikne na X (teal kruh vpravo nahoře) → modal se zavře a vrátí na ceník.

## Formuláře, pole a tabulky
- Žádné formuláře; modaly jsou read-only s textem.
- Struktura modalu: titulek „Info“, podtitul (téma), volitelný tučný podnadpis („Logo se zobrazuje:“), odrážky nebo odstavec, tlačítko X.

## Pravidla a validace
- **Inzerce zdarma v rámci členství (limit)**: po dobu 1 roku (365 dní) max. 1 vystavený inzerát zdarma; lze vystavovat opakovaně po dobu 1 roku (365 dní); další nebo zvýrazněné inzerce lze dokoupit za ActiBony (kredity).
- **Inzerce zdarma – neomezené množství**: po dobu 1 roku (365 dní) neomezené množství inzerátů zdarma; zvýrazněné inzerce lze dokoupit za ActiBony (kredity).
- **ActiBony**: kredity pro nákup zvýrazněné inzerce; součást členství nebo lze dokoupit.
- **Logo v inzerátech**: zobrazuje se ve výpisu nabídek a v detailu nabídky.
- **Sleva na zvýraznění inzerce**: sleva na inzerce, které zvýrazňují nabídku ve výpisu a v detailu nabídek.
- **Významný zaměstnavatel**: logo na hlavní stránce (rotující zobrazení), logo ve výpisu nabídek v panelu „Významní zaměstnavatelé“, označení „Významný zaměstnavatel“ v detailu nabídky, grafické zvýraznění ve výpisu inzerentů.
- Modaly se otevírají kliknutím na ikonu nápovědy u položky ceníku.

## Navigace a vazby
- Vstup: klik na ⓘ v ceníku – `business/cenik/prehled` (sekce Ceník ročního členství, Ceník inzercí, Ceník ActiBonů) a `business/cenik/porovnani` (řádky s ⓘ: Platnost členství, Inzerce zdarma, ActiBony, Sleva na zvýhodněnou inzerci, Logo v inzerátech, Významný zaměstnavatel, Uživatelský účet, Inzertní profil, Správa inzerátů, Správa odpovědí).
- Zavření: X → zpět na ceník.
- Související stránka: **Přehled ceníku** (`business/cenik/prehled`).

## Data a entity
- Členství (roční, 365 dní), inzerce zdarma (limit 1 / neomezeně), ActiBony (kredity), zvýrazněná inzerce (dokoupení za ActiBony), logo v inzerátech (výpis nabídek, detail nabídky), sleva na zvýraznění inzerce, významný zaměstnavatel (rotující logo na hlavní stránce, panel „Významní zaměstnavatelé“, označení v detailu nabídky, grafické zvýraznění ve výpisu inzerentů).

## Obrázky (co na nich skutečně je)
1. **Info – inzerce zdarma** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/LKXimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/LKXimage.png – modal „Info / Inzerce zdarma v rámci členství“ se 3 odrážkami (max. 1 inzerát zdarma po dobu 365 dní, opakovaně, další/zvýrazněné za ActiBony). Potvrzuje text.
2. **Info – neomezená inzerce** – `…/2CLimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/2CLimage.png – modal „Info“ s podtitulem „Inzerce zdarma v rámci členství“ (text stránky uvádí nadpis „Inzerce zdarma – neomezené množství“) a 2 odrážkami (neomezené množství inzerátů zdarma 365 dní; zvýrazněné za ActiBony). Text sedí, podtitul modalu se rozchází s nadpisem v textu.
3. **Info – ActiBony** – `…/xm2image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/xm2image.png – modal „Info / ActiBony“ se 2 odrážkami (kredity na zvýrazněnou inzerci; součást členství nebo dokoupení). Potvrzuje text.
4. **Info – logo v inzerátech** – `…/tyAimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/tyAimage.png – modal „Info / Logo v inzerátech“ s nadpisem „Logo se zobrazuje:“ a odrážkami „Ve výpisu nabídek“, „V detailu nabídky“. Potvrzuje text.
5. **Info – sleva na zvýraznění** – `…/cA0image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cA0image.png – modal „Info / Sleva na zvýraznění inzerce“ s větou „Sleva na inzerce, které zvýrazňují vaši nabídku ve výpisu a v detailu nabídek“. Potvrzuje text (drobný rozdíl „a v detailu“ vs. „a detailu“).
6. **Info – významný zaměstnavatel** – `…/JsUimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/JsUimage.png – modal „Info / Významný zaměstnavatel“ se 4 odrážkami (rotující logo na hlavní stránce; logo v panelu „Významní zaměstnavatelé“; označení v detailu nabídky; grafické zvýraznění ve výpisu inzerentů). Potvrzuje text.

## Rozpory a otevřené otázky
- **Podtitul modalu č. 2**: obrázek má „Inzerce zdarma v rámci členství“, text stránky má nadpis „Inzerce zdarma – neomezené množství“ (v ceníku je tato položka u členství CLASSIC popsaná jako „Neomezený počet inzerci BRONZE zdarma“). Pravděpodobně copy-paste chyba v mockupu.
- **Drobné textové rozdíly**: „Sleva na inzerce…“ (bez čárky) vs. text „Sleva na inzerce, které…“; text u Významného zaměstnavatele používá uvozovky ‚‘ vs. obrázek „“ – kosmetické.
- **Odkazy na další témata**: v Ceníku/Porovnání jsou ikony ⓘ i u položek „Platnost členství“, „Uživatelský účet“, „Inzertní profil“, „Správa inzerátů“, „Správa odpovědí“, „Horká nabídka“, „Automatický top“, „Vystavené“, „Grafické zvýraznění“ – tato stránka obsahuje jen 6 modalů, další témata nejsou zdokumentovaná.
- Není popsáno, zda se modal dá zavřít klikem mimo okno / Esc (na obrázcích jen X).
- Chybí nadpis/podtitul „Inzerce zdarma – neomezené množství“ jako samostatný modalní podtitul.

## Poznámka pro kroková vizualizace
- `Ceník (Přehled/Porovnání)` → [klik ⓘ u položky Inzerce zdarma (limit)] → `Info modal Inzerce zdarma v rámci členství` → [X] → zpět na Ceník.
- `Ceník` → [klik ⓘ u položky Inzerce zdarma (neomezeně)] → `Info modal Inzerce zdarma – neomezené množství` → [X] → zpět.
- `Ceník` → [klik ⓘ u ActiBony] → `Info modal ActiBony` → [X].
- `Ceník` → [klik ⓘ u Logo v inzerátech] → `Info modal Logo v inzerátech` → [X].
- `Ceník` → [klik ⓘ u Sleva na zvýraznění inzerce] → `Info modal Sleva na zvýraznění inzerce` → [X].
- `Ceník` → [klik ⓘ u Významný zaměstnavatel] → `Info modal Významný zaměstnavatel` → [X].
- Obecně: `Libovolná položka ceníku s ⓘ` → `Info modal (téma = položka)`.

## Tooling potřeba v Atrium
- Knihovna info modálů s titulem „Info“, podtitulem, volitelným podnadpisem a odrážkami; konfigurace textů datově (per položka ceníku).
- Vazba ikony ⓘ u libovolné položky ceníku na klíč vysvětlení (topic ID), včetně pokrytí všech položek s ⓘ (i těch, co na stránce chybí).
- Zavírání modalu (X / mimo / Esc) a návrat na ceník bez ztráty stavu (i v modálním ceníku).
- Překladové balíčky pro texty nápovědy.
