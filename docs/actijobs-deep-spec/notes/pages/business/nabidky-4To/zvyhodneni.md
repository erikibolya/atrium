# Zvýhodnění

- **ID:** `business/nabidky-4To/zvyhodneni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zvyhodneni
- **Důvěryhodnost:** střední (šest screenshotů velmi přesně ukazuje všechny stavy; text je stručný a v dílčích detailech se rozchází – viz Rozpory)

## Shrnutí
Stránka „Zvýhodnění inzerce“ slouží k navýšení typu inzerce u již aktivní nabídky (BRONZE → SILVER/GOLD/PLATINUM, SILVER → GOLD/PLATINUM) s doplatkem v ActiBonech (AB) a s kompenzací za dosud nevyčerpanou část stávající inzerce. Zobrazuje aktuální režim, přehled vyšších režimů s cenami a podmínkami, stav peněženky a při nedostatku AB nebo chybějícím právu utrácet AB blokuje volbu a nabízí dobití (jen admin). Po potvrzení uživatele vede na rekapitulaci a potvrzovací stránku zvýhodnění.

## Aktéři a oprávnění
- Přihlášený Business uživatel (chip `frantisek.navak`), který má oprávnění utrácet ActiBony (admin / vlastník účtu).
- Podúčet bez práva utrácet ActiBony: vidí stránku, ale všechny režimy jsou nedostupné s hláškou o chybějícím právu; nemá tlačítka „Dobít ActiBony“.
- Běžný uživatel bez role admina při nedostatku AB: vidí u každého režimu jen oranžové `Nedostatek ActiBonů` bez tlačítek pro dobití.
- Admin (uživatel s právem dobít/spravovat peněženku) při nedostatku AB: navíc u každého režimu tlačítko `Dobít ActiBony`.
- Titulek screenshotu obr. 6: „Nemá právo utrácet AB - Uživatel/Neadmin“.

## Obrazovky a stavy
Společná kostra (obr. 1–6): hlavička ActiJobs (logo bez „Business“ podtitulu) + chip `frantisek.navak`, breadcrumb `ActiJobs - Nabídky - Inzerce` (obr. 1–3) nebo `ActiJobs - Nabídky - Zvýhodnění` (obr. 4–6), bílá karta „Zvýhodnění inzerce“:
- Blok „Aktuální inzerce“: řádky s ikonami – `Aktuální inzerce` (ikonou megafonu) = `BRONZE/SILVER/PLATINUM do 09.12.2025 (12dní)`, `Název nabídky` = `Obchodní zástupce`, `Typ práce` = `Na pravidelném pracovišti` + odrážky `Částečně z domova/online`, `Částečně vyžaduje cestování`, `Místo výkonu práce` = `Kocourkova 456/16, Jihlava`.
- Sekce `Výběr nové inzerce` (u PLATINUM jen `Výběr inzerce`).
- Růžový pruh `Stav peněženky 11 500 AB` (obr. 1–3) / `Stav peněženky 0 AB` (obr. 4–5); v obr. 6 (bez práva) pruh chybí.
- Vysvětlující text: `Při zvýhodnění inzerce Vám vykompenzujeme 10 AB za každý zbývající den stávající inzerce (celkem 120 AB)` (u obr. 6 bez tohoto řádku).
- Seznam režimů: radio button vlevo, název režimu (tučně), odrážky s obsahem, cena v AB vpravo; případně přeškrtnutá původní cena, hláška a tlačítko.
- Dole vycentrované teal tlačítko `Pokračovat` (aktivní jen když je něco platně vybráno; jinak světle teal disabled).

Stavy:
1. **Aktuální režim BRONZE** (obr. 1 `business-078-clean.png`): aktuální inzerce BRONZE (12 dní). Na výběr:
   - SILVER (radio vybraný, černý střed) – `Inzerát je vystaven 30 dní`, `Automatický TOP 4x`; cena `180 AB` (přeškrtnuto `300 AB`).
   - GOLD – `Inzerát je vystaven 30 dní`, `Automatický TOP 6x`, `Grafické zvýraznění jako TIP`; cena `1 500 AB`.
   - PLATINUM – `Inzerát je vystaven 30 dní`, `Automatický TOP 8x`, `Grafické zvýraznění jako TIP`, `Horká nabídka 14 dní`; cena `3 000 AB`.
   - `Pokračovat` aktivní. (BRONZE se nezobrazuje, protože nelze zvýhodnit na stejný režim.)
2. **Aktuální režim SILVER** (obr. 2 `business-079-clean.png`): aktuální inzerce SILVER (12 dní). Na výběr:
   - GOLD (vybraný) – stejné odrážky jako výše; cena `1 380 AB` (přeškrtnuto `1 500 AB`).
   - PLATINUM – stejné odrážky; cena `2 880 AB` (přeškrtnuto `3 000 AB`).
   - `Pokračovat` aktivní; kompenzace 120 AB je patrná jako rozdíl původní a nové ceny.
3. **Aktuální režim PLATINUM** (obr. 3 `business-080-clean.png`): hlavní karta bez pruhu peněženky a bez kompenzačního textu; sekce „Výběr inzerce“ obsahuje jen zelenou fajfku v kruhu a text `Máte maximální možnou inzerci PLATINUM`. Žádné režimy ani tlačítko Pokračovat.
4. **Nedostatek ActiBonů – admin** (obr. 4 `business-081-clean.png`): `Stav peněženky 0 AB`; všechny tři režimy (SILVER 500 AB, GOLD 1 500 AB, PLATINUM 3 000 AB) šedé/disabled, u každého oranžový text `Nedostatek ActiBonů` a bílé tlačítko s ikonou diamantu `Dobít ActiBony`; popisky režimů jsou v této variantě odlišné (viz Rozpory); `Pokračovat` disabled.
5. **Nedostatek ActiBonů – uživatel** (obr. 5 `business-082-clean.png`): stejný stav jako admin, ale u režimů nejsou tlačítka `Dobít ActiBony` – jen oranžové `Nedostatek ActiBonů` a cena vpravo; `Pokračovat` disabled.
6. **Bez práva utrácet ActiBony** (obr. 6 `nema-pravo-utracet-ab-uzivatel-neadmin.png`): bez pruhu peněženky a bez kompenzačního textu; režimy šedé, místo ceny/chyby oranžový text `Namáte práva na útracení AB` (přesně tak v screenshotu, včetně překlepu); ceny vpravo (500 AB, 1 500 AB, 3 000 AB); `Pokračovat` disabled. Typ práce má v tomto screenshotu ikony auta/glóbusu v růžové barvě.

## Uživatelský průběh (kroky)
1. Uživatel na aktivní nabídce zvolí akci Zvýhodnit → systém otevře stránku `Zvýhodnění inzerce` s aktuálním režimem a nabídkou vyšších režimů.
2. Kontrola stavu:
   - Aktuální režim PLATINUM → zobrazí se „Máte maximální možnou inzerci PLATINUM“, konec (nelze zvýhodnit).
   - Účet bez práva utrácet AB → režimy disabled s hláškou `Namáte práva na útracení AB`, konec.
   - Stav peněženky < cena vybraného režimu → režimy disabled s hláškou `Nedostatek ActiBonů`; admin může kliknout na `Dobít ActiBony` (přejde na dobití peněženky), běžný uživatel jen vidí hlášku.
3. Výběr vyššího režimu (radio) → přepočte se cena (původní cena přeškrtnutá, nová cena = cena režimu − kompenzace 10 AB × zbývající dny, celkem 120 AB) → tlačítko `Pokračovat` je aktivní.
4. Klik `Pokračovat` → otevře se modální okno `Rekapitulace zvýhodnění` (viz stránka Modální okno - Rekapitulace zvýhodnění) s rekapitulací (typ inzerce, délka vystavení, TOP, TIP, horká nabídka, cena inzerce, kompenzace, cena celkem) a tlačítky `Zrušit` / `Inzerovat`.
5. Potvrzení `Inzerovat` → systém strhne AB, ukončí/obnoví inzerci v novém režimu → zobrazí se `Potvrzující stránka - Zvýhodnění` (fajfka, režim, datum, název pozice, tlačítko `Přejít na výpis nabídek`).
6. Větev `Zrušit` v rekapitulaci → návrat zpět (na stránku Zvýhodnění / bez změny).
7. Větev `Dobít ActiBony` → dobití peněženky ActiBony (mimo tuto stránku) → po dobití lze režim zvolit.

## Formuláře, pole a tabulky
- Hlavní karta – read-only údaje: Aktuální inzerce (režim + `do DD.MM.RRRR (Xdní)`), Název nabídky, Typ práce (typ + odrážky), Místo výkonu práce.
- Stav peněženky: `Stav peněženky <N> AB` (růžový pruh, jen pokud má uživatel právo utrácet AB).
- Informace o kompenzaci: `Při zvýhodnění inzerce Vám vykompenzujeme 10 AB za každý zbývající den stávající inzerce (celkem <N> AB)`.
- Výběr režimu: přepínače (radio) pro SILVER / GOLD / PLATINUM (jen režimy vyšší než aktuální). U každého: název, odrážky (délka vystavení 30 dní, počet automatických TOP, grafické zvýraznění jako TIP, horká nabídka 14 dní), cena `X AB`, případně přeškrtnutá původní cena, případně chybová hláška a tlačítko `Dobít ActiBony`.
- Tlačítko `Pokračovat` (teal, disabled světle teal).

## Pravidla a validace
- Zvýhodnit lze jen na vyšší režim než aktuální; BRONZE má na výběr SILVER/GOLD/PLATINUM, SILVER jen GOLD/PLATINUM, PLATINUM nic (maximální režim).
- Ceny režimů (bez kompenzace): SILVER 500 AB, GOLD 1 500 AB, PLATINUM 3 000 AB. V přeškrtnuté/kompenzované variantě: BRONZE→SILVER 300 AB − 120 AB = 180 AB; SILVER→GOLD 1 500 − 120 = 1 380 AB; SILVER→PLATINUM 3 000 − 120 = 2 880 AB. (Pozor: na stránce Zvýhodnění je u vybraného SILVER uvedeno 300 AB jako přeškrtnutá cena, jinde viz Rozpory.)
- Kompenzace = 10 AB za každý zbývající den stávající inzerce (v příkladu 12 zbývajících dní → 120 AB).
- Režimy se zobrazují jako disabled, pokud:
  - stav peněženky nestačí na cenu (hláška `Nedostatek ActiBonů`; admin navíc `Dobít ActiBony`);
  - uživatel nemá právo utrácet AB (hláška `Namáte práva na útracení AB`, bez tlačítka dobití).
- Při aktuálním PLATINUM se nezobrazují žádné režimy (jen informace o maximální inzerci).

## Navigace a vazby
- `Rekapitulace zvýhodnění` (modál; odkaz v Související) → `Potvrzující stránka zvýhodnění` → `Výpis nabídek`.
- `Inzerce` (Související) – vystavení/zvýhodnění inzerce.
- `Dobít ActiBony` (jen admin při nedostatku) → dobití ActiBonů (peněženka).
- Breadcrumb `ActiJobs - Nabídky - Inzerce` / `Zvýhodnění`.
- Hlavička/patička jako u ostatních Business stránek.

## Data a entity
- Nabídka: aktuální typ inzerce (BRONZE/SILVER/GOLD/PLATINUM), datum konce inzerce a zbývající dny, název pozice, typ práce a jeho příznaky (z domova/online, cestování), místo výkonu práce.
- Ceník režimů: SILVER 500 AB (30 dní, TOP 4x), GOLD 1 500 AB (30 dní, TOP 6x, TIP), PLATINUM 3 000 AB (30 dní, TOP 8x, TIP, horká nabídka 14 dní).
- Peněženka uživatele: stav v AB, právo utrácet AB, možnost dobití.
- Kompenzace: 10 AB/zbývající den.

## Obrázky (co na nich skutečně je)
1. **Zvýhodnění – bronze** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-078-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-078-clean.png
   BRONZE do 09.12.2025 (12dní), peněženka 11 500 AB, kompenzace 120 AB; SILVER (vybraný) 180 AB / přeškrtnuto 300 AB, GOLD 1 500 AB, PLATINUM 3 000 AB; aktivní `Pokračovat`. Potvrzuje stav BRONZE.
2. **Zvýhodnění – silver** – `…/2026-11/business-079-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-079-clean.png
   SILVER do 09.12.2025 (12dní); GOLD (vybraný) 1 380 AB / přeškrtnuto 1 500 AB, PLATINUM 2 880 AB / přeškrtnuto 3 000 AB; `Pokračovat`. Potvrzuje kompenzaci u SILVER.
3. **Zvýhodnění – platinum** – `…/2026-11/business-080-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-080-clean.png
   PLATINUM do 09.12.2025 (12dní), sekce `Výběr inzerce`, zelená fajfka a text `Máte maximální možnou inzerci PLATINUM`. Rozchází se s textem, který uvádí hlášení „Nelze navýšit“.
4. **Zvýhodnění – nedostatek AB (admin)** – `…/2026-11/business-081-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-081-clean.png
   Peněženka 0 AB; SILVER/GOLD/PLATINUM disabled, oranžové `Nedostatek ActiBonů` + tlačítka `Dobít ActiBony`; ceny 500/1 500/3 000 AB; `Pokračovat` disabled. Popisky: u GOLD „Grafické zvýraznění 14 dní“, u PLATINUM „Grafické zvýraznění 30 dní jako TIP“, všude „Automatický TOP 4x“ – odlišné od obr. 1–2.
5. **Zvýhodnění – nedostatek AB (uživatel)** – `…/2026-11/business-082-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-082-clean.png
   Stejné jako obr. 4, ale bez tlačítek `Dobít ActiBony` (jen `Nedostatek ActiBonů`). Potvrzuje rozdíl admin vs. běžný uživatel.
6. **Zvýhodnění – bez práva** – `…/2026-11/scaled-1680-/nema-pravo-utracet-ab-uzivatel-neadmin.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/nema-pravo-utracet-ab-uzivatel-neadmin.png
   Bez stavu peněženky; režimy disabled s oranžovým `Namáte práva na útracení AB`, ceny 500/1 500/3 000 AB, `Pokračovat` disabled. Potvrzuje stav podúčtu bez práva.

## Rozpory a otevřené otázky
- Text u PLATINUM uvádí hlášení „Nelze navýšit“; screenshot (obr. 3) říká `Máte maximální možnou inzerci PLATINUM`.
- Text popisuje stav „Nedostatek ActiBonů“ stejně pro admina i uživatele („stejný stav pro běžného uživatele“), ale screenshoty se liší: admin (obr. 4) má u každého režimu tlačítko `Dobít ActiBony`, běžný uživatel (obr. 5) ne.
- Ceny v režimu nedostatku AB (obr. 4–5) jsou uvedeny bez přeškrtnutí a bez kompenzace (500 / 1 500 / 3 000 AB), ačkoli v obr. 1–2 je u vyšších režimů vidět přeškrtnutá cena a dopočet kompenzace (např. BRONZE→SILVER přeškrtnuto 300 AB, ale u nedostatku 500 AB). Není jasné, zda se kompenzace v nedostatkovém stavu neodečítá, nebo jde jen o starší screenshot.
- Popisky režimů v obr. 4–6 jsou jiné než v obr. 1–2 („TOP 4x“ u všech, „Grafické zvýraznění 14 dní“ místo „jako TIP“, „Grafické zvýraznění 30 dní jako TIP“).
- Breadcrumb se liší: obr. 1–3 `ActiJobs - Nabídky - Inzerce`, obr. 4–6 `ActiJobs - Nabídky - Zvýhodnění`.
- Text uvádí „Aktuální režim“ a „Výběr nové inzerce“; screenshoty mají nadpis „Zvýhodnění inzerce“ a v PLATINUM stavu „Výběr inzerce“.
- Překlep v screenshotu: `Namáte práva na útracení AB` (správně „Nemáte práva na utrácení AB“).
- Není vysvětleno, jak se počítá 300 AB u BRONZE→SILVER (cena SILVER je jinde 500 AB); možná jde o starou cenu nebo slevu.

## Poznámka pro krokovou vizualizaci
- `Aktivní nabídka → Akce Zvýhodnit → Zvýhodnění inzerce`.
- Větve:
  - `Režim = PLATINUM → „Máte maximální možnou inzerci PLATINUM“ (konec)`.
  - `Bez práva utrácet AB → disabled režimy „Nemáte práva na utrácení AB“ (konec / kontakt admina)`.
  - `Nedostatek AB → disabled režimy → [admin] Dobít ActiBony → Peněženka → Zvýhodnění`.
  - `Výběr vyššího režimu (radio) → přepočet ceny s kompenzací → Pokračovat`.
- `Pokračovat → Modál Rekapitulace zvýhodnění → Zrušit (zpět) | Inzerovat → Potvrzující stránka Zvýhodnění → Přejít na výpis nabídek`.

## Tooling potřeba v Atrium
- Model stavů stránky: aktuální režim, dostupné vyšší režimy, stav peněženky, oprávnění utrácet AB, admin vs. uživatel.
- Kalkulace ceny s kompenzací (původní přeškrtnutá cena, nová cena, celková kompenzace) a validace proti stavu peněženky.
- Vykreslení radio seznamu s disabled stavem, oranžovou chybovou hláškou, volitelným CTA `Dobít ActiBony`, růžovým pruhem peněženky.
- Návaznost na modální rekapitulaci a potvrzovací stránku (success screen).
