# Modální okno - Rekapitulace zvýhodnění

- **ID:** `business/nabidky-4To/modalni-okno-rekapitulace-zvyhodneni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-zvyhodneni
- **Důvěryhodnost:** střední (screenshot ukazuje přesné složení modalu, ale text popisuje mírně odlišné znění otázky i některé hodnoty – viz Rozpory)

## Shrnutí
Potvrzovací modální okno `Inzerovat` (rekapitulace zvýhodnění), které se otevře po kliknutí na `Pokračovat` na stránce Zvýhodnění. Shrne, že aktuální inzerát bude ukončen a znovu vystaven, a vypíše parametry nové inzerce (typ, délka, TOP, TIP, horká nabídka) včetně ceny inzerce, kompenzace za nevyčerpanou část a celkové ceny. Tlačítky `Zrušit` / `Inzerovat` uživatel potvrdí nebo zruší zvýhodnění.

## Aktéři a oprávnění
- Přihlášený Business uživatel s právem utrácet ActiBony (přichází ze stránky Zvýhodnění po výběru režimu).
- Modal je potvrzovací – request uživatele s právy; bez práva se k němu uživatel nedostane (režimy jsou na stránce Zvýhodnění disabled).

## Obrazovky a stavy
**Modální okno `Inzerovat`** (důkaz: obr. 1 `FSXimage.png`, na tmavě šedém pozadí s jemnou mřížkou):
- Bílá karta se zaoblenými rohy (šířka cca 600 px).
- Hlavička: vlevo tučně `Inzerovat`, vpravo teal kruh s bílým X (zavřít).
- Tělo: vycentrovaný text `Opravdu si přejete inzerovat tuto nabídku ?`, pod ním tučně `Obchodní zástupce`, pod ním růžový text `Aktuální inzerát bude ukončen a znovu vystaven`.
- Tabulka řádků (oddělené linkami, label vlevo, hodnota vpravo):
  - `Typ inzerce` – `PLATINUM`
  - `Délka vystavení` – `30 dní`
  - `Automatický TOP` – `4x`
  - `Grafické zvýraznění (TIP)` – zaškrtávací fajfka ✔
  - `Horká nabídky` – `14 dní` (přesně takto, překlep „Horká nabídky“ místo „Horká nabídka“)
- Cenová část (tři řádky): `Cena inzerce` – `3 000 AB`; `Kompenzace` – `- 300 AB`; `Cena celkem` – `2 700 AB` (tučně).
- Patička modalu: dvě tlačítka vedle sebe – vlevo bílé s teal rámečkem `Zrušit`, vpravo teal plné `Inzerovat`.

## Uživatelský průběh (kroky)
1. Na stránce Zvýhodnění uživatel vybere režim a klikne `Pokračovat` → otevře se modal `Inzerovat` s rekapitulací.
2. Uživatel zkontroluje parametry (typ, délka, TOP, TIP, horká nabídka) a ceny (cena inzerce − kompenzace = cena celkem).
3. Klik `Inzerovat` → systém strhne `Cena celkem` AB, ukončí stávající inzerát a vystaví nový v režimu PLATINUM → potvrzovací stránka `Potvrzující stránka - Zvýhodnění`.
4. Klik `Zrušit` nebo křížek X → zavře modal bez změny (zpět na stránku Zvýhodnění).
5. Validace: celková cena nesmí být záporná (kompenzace se počítá z dosud nevyčerpané části aktuální inzerce).

## Formuláře, pole a tabulky
- Read-only rekapitulační tabulka: Typ inzerce (text), Délka vystavení (text `30 dní`), Automatický TOP (`4x`), Grafické zvýraznění (TIP) (fajfka/✓), Horká nabídky (`14 dní`).
- Cenové řádky: Cena inzerce (AB), Kompenzace (záporné AB), Cena celkem (AB, tučně).
- Tlačítka `Zrušit` (sekundární), `Inzerovat` (primární teal), ikona X v hlavičce.

## Pravidla a validace
- Kompenzace = odečtení za již zaplacenou (nevyčerpanou) inzerci; v příkladu `- 300 AB` z ceny `3 000 AB` → `2 700 AB`.
- Celková cena nesmí být záporná (poznámka pro vývoj).
- Po potvrzení se aktuální inzerát ukončí a znovu vystaví v novém režimu.
- Zobrazené parametry musejí odpovídat zvolenému režimu (viz Rozpory u TOP 4x vs. 8x).

## Navigace a vazby
- `Potvrzující stránka zvýhodnění` (po `Inzerovat`).
- Zpět na `Zvýhodnění` (po `Zrušit`/X).
- Odkaz v Související: `Potvrzující stránka zvýhodnění`.

## Data a entity
- Nabídka: název pozice (`Obchodní zástupce`), nový typ inzerce (PLATINUM), délka vystavení (30 dní), počet automatických TOP, příznak grafického zvýraznění TIP, délka horké nabídky (14 dní), cena inzerce, kompenzace, cena celkem.
- Peněženka: stržena částka `Cena celkem` v AB.

## Obrázky (co na nich skutečně je)
1. **Rekapitulace zvýhodnění** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/FSXimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/FSXimage.png
   Modal `Inzerovat`: `Opravdu si přejete inzerovat tuto nabídku ?`, `Obchodní zástupce`, růžově `Aktuální inzerát bude ukončen a znovu vystaven`; řádky Typ inzerce PLATINUM, Délka vystavení 30 dní, Automatický TOP 4x, Grafické zvýraznění (TIP) ✔, Horká nabídky 14 dní; Cena inzerce 3 000 AB, Kompenzace - 300 AB, Cena celkem 2 700 AB; tlačítka Zrušit / Inzerovat. Potvrzuje strukturu rekapitulace a výpočet. Rozchází se s textem v otázce (`zvýhodnit` vs `inzerovat`), v částce kompenzace (300 vs 120 AB na stránce Zvýhodnění) a v TOP (4x vs 8x u PLATINUM na stránce Zvýhodnění).

## Rozpory a otevřené otázky
- Text uvádí otázku „Opravdu si přejete zvýhodnit tuto nabídku?“; screenshot má `Opravdu si přejete inzerovat tuto nabídku ?` (a nadpis `Inzerovat`).
- Text popisuje položky „délka vystavení, automatický TOP, grafické zvýraznění, horká nabídka, Cena inzerce, Kompenzace, Cena celkem“ – screenshot to potvrzuje, ale řádek se jmenuje `Horká nabídky` (překlep) a `Grafické zvýraznění (TIP)`.
- Kompenzace ve screenshotu je `- 300 AB`, na stránce Zvýhodnění je uváděna kompenzace 120 AB (12 dní × 10 AB) a přeškrtnutá cena 3 000 → 2 880 AB. Hodnoty nejsou konzistentní.
- `Automatický TOP 4x` u PLATINUM v modalu vs. `Automatický TOP 8x` u PLATINUM na stránce Zvýhodnění (obr. 1–2) a `4x` v nedostatkových screenshotech (obr. 4–5).
- Text tvrdí, že v rekapitulaci je text „zvýhodněna“, se kterým se má sjednotit potvrzovací stránka; screenshot rekapitulace ale obsahuje „inzerovat“ / „ukončen a znovu vystaven“.

## Poznámka pro krokovou vizualizaci
- `Zvýhodnění inzerce (výběr režimu) → Pokračovat → Modál „Inzerovat“ (rekapitulace: typ, délka, TOP, TIP, horká nabídka, cena, kompenzace, celkem) → Zrušit → zpět | Inzerovat → Potvrzující stránka zvýhodnění`.
- V uzlu modalu zdůraznit výpočet `Cena celkem = Cena inzerce − Kompenzace (min 0)` a varování „Aktuální inzerát bude ukončen a znovu vystaven“.

## Tooling potřeba v Atrium
- Generický potvrzovací modal s hlavičkou, titulkem, podtitulkem entity, volitelným růžovým warning textem, read-only tabulkou Klíč–Hodnota, cenovým součtem a dvěma tlačítky.
- Kalkulace kompenzace a guard na nezápornou cenu celkem; vazba na stav peněženky.
- Možnost zobrazit fajfku u boolean řádku (TIP) a přeškrtnutí/chybějící hodnotu u neaktivních položek.
