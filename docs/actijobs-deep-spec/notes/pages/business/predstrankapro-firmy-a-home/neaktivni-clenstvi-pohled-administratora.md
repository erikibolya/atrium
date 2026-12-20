# Neaktivní členství - pohled administrátora

- **ID:** `business/predstrankapro-firmy-a-home/neaktivni-clenstvi-pohled-administratora`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/neaktivni-clenstvi-pohled-administratora
- **Důvěryhodnost:** nízká–střední – text a screenshot (`MIHneaktivni-clenstvi.png`, starší Balsamiq mockup v rámu prohlížeče) se výrazně rozcházejí v textu pruhu, názvu tlačítka i hodnotách statistik.

## Shrnutí
Domovská stránka firemního účtu ve stavu **neaktivní členství** (pohled administrátora). Zobrazuje červený varovný pruh o neaktivním členství s tlačítkem pro nákup členství, dlaždice rychlých akcí a přehledové karty účtu. Aktivace členství je podmíněná úhradou – klik na aktivaci vede do nákupu služeb, kde uživatel vybere členství; bez platby nesmí účet přejít do aktivního stavu.

## Aktéři a oprávnění
- Přihlášený administrátor firemního účtu (`frantisek.navak`, firma Microsoft Czech Republic a.s.) bez aktivního členství.
- Po kliknutí na nákup členství → nákup služeb (výběr členství).
- Systém: aktivace členství jen po úhradě.

## Obrazovky a stavy
### 1. Neaktivní členství – Home (obr. 1 – MIHneaktivni-clenstvi.png)
- Starší mockup v rámu prohlížeče („A Web Page“, `http://www.actijobs.cz`), s výřezem vpravo (zvětšený červený pruh).
- **Hlavička**: logo „ActiJobs Business“; vpravo **červeně orámovaný pill „⚠ Členství je neaktivní“ + ikona košíku**, vedle uživatelský pill `frantisek.navak` + hamburger.
- **Hero pruh**: nahoře červená tečka + **„Členství CLASSIC vypršelo 23.07.2025 v 1:59“**; nadpis **„Přehled uživatele František Novák“** / „Microsoft Czech Republic a.s.“; tlačítka **„Nabídky“** a **„Odpovědi“** (teal).
- **Červený alert pruh**: ikona výstražného trojúhelníku + **„Členství je neaktivní“**, vpravo teal tlačítko s košíkem **„Koupit členství“**. (Text stránky říká pruh „Účet není aktivní“ a tlačítko „Aktivovat členství“ – rozpor.)
- **Rychlé dlaždice** (3 řádky): Nová nabídka („Vytvořte si novou nabídku práce“); Neposouzené odpovědi („Odpovědi které čekají na zpracování“ | „4 Odpovědi“); Dobít ActiBony („Něco něco“ | „12 000 AB“).
- **Karty 2×2**:
  - **Přehled nabídek**: Aktivní nabídky 8, Neaktivní nabídky 0, Koncepty nabídek 4, Zablokované nabídky 1.
  - **Přehled uchazečů**: Neposouzení 4, Předvybraní 30, Užší výběr 12, Vybraní 12.
  - **Souhrn ActiBonů**: Zakoupených 11 500 000 AB, Získaných 13 000 AB, Využitých 1 500 000 AB, Zůstatek 10 123 523 AB.
  - **Souhrn placených inzercí**: SILVER 11 500 000 AB, GOLD 13 000 AB, PLATINUM 1 500 000 AB, Celkem 10 123 523 AB.
- **Patička**: „Stan se naším fanouškem“ (FB), Pro uchazeče, Obchodní podmínky, Ceník, Kontakt; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Uživatel se přihlásí na firemní účet s neaktivním členstvím → Home zobrazí červený pill v hlavičce a červený pruh „Členství je neaktivní“ s tlačítkem „Koupit členství“.
2. Klik „Koupit členství“ (dle textu „Aktivovat členství“) → přechod do **Nákupu služeb**, kde uživatel vybere členství.
3. Po výběru členství → objednávka/platba; teprve po uhrazení přejde účet do stavu aktivní členství (pravidlo).
4. Ostatní interakce (dlaždice Nová nabídka / Neposouzené odpovědi, karty Přehled nabídek / Přehled uchazečů, souhrny) → příslušné sekce (implikováno; na Home viditelné).

## Formuláře, pole a tabulky
- Žádný formulář na Home; jen tlačítka, dlaždice, karty.
- Pruh stavu členství: typ členství (CLASSIC), datum a čas vypršení (23.07.2025 v 1:59).
- Souhrnné karty: Přehled nabídek, Přehled uchazečů, Souhrn ActiBonů, Souhrn placených inzercí (řádky label + hodnota).

## Pravidla a validace
- Stav: členství není aktivní (CLASSIC vypršelo 23.07.2025 v 1:59).
- **Aktivace je podmíněná uhrazením – bez platby nesmí účet přejít do aktivního stavu.**
- Akce: klik na aktivaci/koupi členství → nákup služeb, kde uživatel vybere členství.
- Text tvrdí: „Statistiky jsou nulové, protože účet zatím nic neinzeroval.“ – screenshot ale ukazuje nenulové hodnoty (8 aktivních nabídek, 4 odpovědi, 4 neposouzení, 30 předvybraných, 12 užší výběr, 12 vybraných, zůstatek 10 123 523 AB) – pravděpodobně mockupová data.

## Navigace a vazby
- Tlačítko v červeném pruhu „Koupit členství“ (text: „Aktivovat členství“) → Nákup služeb (`kniha nakup-sluzeb`, stránka „Stránka nákup služeb v defaultním stavu“).
- Hlavička: logo → Home; pill stavu členství (+ košík) → nákup členství (implikováno); user pill / hamburger → menu.
- Hero: Nabídky, Odpovědi.
- Dlaždice/karty → odpovídající seznamy / Peněženka.
- Patička: Pro uchazeče, Obchodní podmínky, Ceník, Kontakt.

## Data a entity
- Firemní účet: František Novák (`frantisek.navak`), Microsoft Czech Republic a.s.
- Členství: CLASSIC, vypršelo 23.07.2025 v 1:59, stav neaktivní.
- Nabídky: aktivní 8, neaktivní 0, koncepty 4, zablokované 1.
- Uchazeči/odpovědi: neposouzení 4, předvybraní 30, užší výběr 12, vybraní 12.
- ActiBony: zakoupené 11 500 000 AB, získané 13 000 AB, využité 1 500 000 AB, zůstatek 10 123 523 AB; dobití 12 000 AB.
- Placené inzerce: SILVER/GOLD/PLATINUM + celkem (mockupová čísla).

## Obrázky (co na nich skutečně je)
1. **Neaktivní členství** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/MIHneaktivni-clenstvi.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/MIHneaktivni-clenstvi.png – starší Balsamiq Home v rámu prohlížeče s červeným pillem „Členství je neaktivní“ + košík, pruhem „Členství CLASSIC vypršelo 23.07.2025 v 1:59“, červeným alert pruhem „Členství je neaktivní“ + tlačítko „Koupit členství“ (vpravo zvětšený výřez pruhu), dlaždicemi a 4 kartami; vpravo přilehlý callout.
   - **Rozchází se s textem**: text uvádí pruh „Účet není aktivní“ a tlačítko „Aktivovat členství“ (screenshot: „Členství je neaktivní“ / „Koupit členství“); text tvrdí nulové statistiky (screenshot nenulové); text uvádí jen dlaždice typu rychlé akce bez detailu, screenshot má 3 dlaždice včetně Dobít ActiBony, což u neaktivního členství odporuje stránce „Stránky nemá členství“ (tam je dobití blokované modálem).

## Rozpory a otevřené otázky
- **Text vs. screenshot**: název pruhu („Účet není aktivní“ vs. „Členství je neaktivní“), název tlačítka („Aktivovat členství“ vs. „Koupit členství“), nulové vs. nenulové statistiky.
- **Dobít ActiBony dlaždice**: na tomto Home je viditelná i pro neaktivní členství, ale podle `stranky-nema-clenstvi` (obr. 2) klik na dobití ActiBonů zobrazí blokující modal „Momentálně není možné dobit ActiBony, protože nemáte aktivní členství“. Není jasné, zda má být dlaždice viditelná (a jen blokovaná) nebo skrytá.
- **Styl**: screenshot je starý Balsamiq mockup v rámu prohlížeče, zatímco ostatní Home screenshoty (`business-021/022/023-clean.png`) jsou nové čisté rendery – je potřeba sjednotit vzhled a texty.
- Není specifikováno, zda se po kliknutí na „Koupit/Aktivovat členství“ otevírá nákup služeb jako stránka nebo modal, ani jaké členství lze vybrat.
- Chybí: přesný mechanismus prodloužení/aktivace po platbě, notifikace, co se stane s existujícími daty.

## Poznámka pro kroková vizualizace
- `Home (neaktivní členství)` → [Koupit členství v červeném pruhu] → `Nákup služeb – výběr členství` → [objednávka + úhrada] → `Home (aktivní členství)`.
- `Home (neaktivní členství)` → [Dobít ActiBony] → `Modal Dobití ActiBonů (blokace – nemáte aktivní členství)` (viz Stránky nemá členství).
- `Home (neaktivní členství)` → [Nabídky] / [Odpovědi] / dlaždice / karty přehledů.
- `Home (neaktivní členství)` → [pill „Členství je neaktivní“ + košík v hlavičce] → `Nákup členství` (implikováno).
- Větev bez platby: `Nákup služeb` → [zrušeno / nezaplaceno] → zůstává `Home (neaktivní členství)`.

## Tooling potřeba v Atrium
- Stavová varianta Business Home pro neaktivní členství (červený pill v hlavičce, červený alert pruh s CTA).
- Vazba CTA na nákup služeb a platební stav (aktivace až po úhradě).
-Jednotné čisté rendery Home (stejná komponenta pro aktivní/neaktivní/pozastavené stavy s konfigurací barvy/ikony/textu).
- Podmíněné zobrazení dlaždic podle stavu členství a práv.
