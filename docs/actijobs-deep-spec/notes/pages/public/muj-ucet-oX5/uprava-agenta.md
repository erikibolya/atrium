# Úprava agenta

- **ID:** `public/muj-ucet-oX5/uprava-agenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/uprava-agenta
- **Důvěryhodnost:** střední — screenshot detailně ukazuje celý formulář, ale je to modal „Úprava ActiAgenta“ bez pole názvu agenta, zatímco text tvrdí „samostatná stránka“ a „formulář s názvem agenta“.

## Shrnutí
Formulář pro úpravu parametrů uloženého ActiAgenta (profese, lokalita, mzda, úvazek, další filtry, upozornění) s jediným tlačítkem „Uložit ActiAgenta“. Dle textu mění jen uložené hledání agenta, ne výsledky aktuálního hledání.

## Aktéři a oprávnění
- Přihlášený uchazeč — vlastník agenta; může upravit všechny parametry hledání a uložit.
- Nepřihlášený se k úpravě nedostane (vázáno na „Můj účet“ → ActiAgent).

## Obrazovky a stavy
- **Modal/stránka „Úprava ActiAgenta“** (důkaz: obrázek 1 `b021b8050acc21c209b975a9-fix.png`):
  - Bílá hlavička s tučným titulkem „Úprava ActiAgenta“ vlevo a teal kruhovým křížkem (zavřít) vpravo; pod ní světle šedé pozadí s bílými kartami.
  - **Karta „Jakou hledám práci“**: chipy s ikonami a křížkem pro odebrání — „Specialista“ (podtitul „Specializované a odborné práce“), „Řidič“ („Doprava“), „Energetika“ („Hlavní kategorie“), „Dělníci a řemeslníci v dřevařském průmyslu“ („Dřevařský průmysl“); pod nimi teal odkaz „+ další profese nebo obory“. Druhý řádek chipů: „Burger King“, „Stravenky“; dále dashed tlačítka „+ Klíčové slovo“ a „+ Firma“.
  - **Karta „Kde hledám práci“**: řádek s ikonou zeměkoule, tučně „Práce z domova“, šedě „Nevyžaduje docházku na pracoviště“, vpravo šipka „>“ a samostatné tlačítko s ikonou koše.
  - **Karta „Mzda a úvazek“** (ikona bankovky): nadpis „Minimální mzda“, vpravo dva selecty „CZK“ a „Měsíc“. Mřížka tlačítek: „Nezáleží“ (vybrané, teal rámeček), „Od 5 000 Kč“, „Od 10 000 Kč“, „Od 15 000 Kč“, „Od 20 000 Kč“, „Od 25 000 Kč“, „Od 30 000 Kč“, „Od 40 000 Kč“, „Od 50 000 Kč“, „Od 60 000 Kč“, „Od 80 000 Kč“, „Od 100 000 Kč“. Pod tím „Pracovní úvazek“ s radio: „Nezáleží“ (vybráno), „Plný úvazek“, „Zkrácený úvazek/Brigáda“.
  - **Karta „Další filtry“** (ikona trychtýř): „Smluvní vztah“ — chip „Dohoda“ s křížkem; dashed tlačítka „+ Vzdělání“, „+ Vhodné pro“, „+ Typ inzerenta“.
  - **Karta „Upozornění a oznámení“**: podtitulek „(jakmile se objeví nové nabídky zašleme vám upozornění na email)“, radio „Zasílat upozornění jednou denně“ (vybráno) a „Nezasílat upozornění“.
  - **Patička**: centrované velké teal tlačítko „Uložit ActiAgenta“ s ikonou diskety na bílém pásu.
- Screenshot nezobrazuje, co se stane po kliknutí na Uložit (žádná success hláška).

## Uživatelský průběh (kroky)
1. Uživatel otevře úpravu existujícího ActiAgenta (ze seznamu ActiAgentů / z „Nastavení ActiAgenta“ přes „Upravit filtry“) → systém zobrazí formulář předvyplněný uloženými parametry → uživatel vidí profese, lokalitu, mzdu, úvazek, další filtry a frekvenci upozornění.
2. Uživatel přidá/odebere profesní chip (X) nebo klikne na „+ další profese nebo obory“ → seznam profesí se upraví.
3. Uživatel přidá klíčové slovo / firmu / benefitní chip („Burger King“, „Stravenky“) nebo odebere chip křížkem → změní se filtr.
4. Uživatel změní lokalitu („Práce z domova“) šipkou „>“ nebo řádek smaže košem → upraví se místo hledání.
5. Uživatel zvolí minimální mzdu (jedno z tlačítek „Nezáleží“ až „Od 100 000 Kč“), měnu „CZK“ a periodu „Měsíc“ → přepíše se filtr mzdy.
6. Uživatel zvolí pracovní úvazek (radio „Nezáleží“ / „Plný úvazek“ / „Zkrácený úvazek/Brigáda“) → přepíše se filtr úvazku.
7. Uživatel v „Další filtry“ odebere „Dohoda“ (X) nebo přidá „Vzdělání“ / „Vhodné pro“ / „Typ inzerenta“ → upraví se doplňkové filtry.
8. Uživatel zvolí frekvenci upozornění → přepíše se nastavení e-mailových notifikací.
9. Uživatel klikne na „Uložit ActiAgenta“ → dle textu se uloží změny pouze do uloženého hledání agenta, ne do výsledků aktuálního hledání → návrat na seznam/nastavení agenta.
10. Uživatel klikne na křížek (X) → zavření bez uložení (předpoklad z UI, text neuvádí).

## Formuláře, pole a tabulky
- **Profese/obory**: multi-select chipy s podtituly, tlačítko „+ další profese nebo obory“.
- **Klíčová slova / firmy / benefity**: chipy „Burger King“, „Stravenky“, dashed „+ Klíčové slovo“, „+ Firma“.
- **Lokalita**: řádek „Práce z domova“ s popisem „Nevyžaduje docházku na pracoviště“, rozbalení „>“, mazání košem.
- **Minimální mzda**: přepínač měny („CZK“), periody („Měsíc“), hodnoty „Nezáleží“, „Od 5 000 Kč“, „Od 10 000 Kč“, „Od 15 000 Kč“, „Od 20 000 Kč“, „Od 25 000 Kč“, „Od 30 000 Kč“, „Od 40 000 Kč“, „Od 50 000 Kč“, „Od 60 000 Kč“, „Od 80 000 Kč“, „Od 100 000 Kč“.
- **Pracovní úvazek**: radio „Nezáleží“ / „Plný úvazek“ / „Zkrácený úvazek/Brigáda“.
- **Smluvní vztah**: chip „Dohoda“ s X; dashed „+ Vzdělání“, „+ Vhodné pro“, „+ Typ inzerenta“.
- **Upozornění a oznámení**: radio „Zasílat upozornění jednou denně“ / „Nezasílat upozornění“.
- **Akce**: „Uložit ActiAgenta“ (teal, s ikonou diskety), zavření křížkem.

## Pravidla a validace
- Úprava agenta mění jen uložené hledání (uložený ActiAgent), ne výsledky aktuálního hledání (explicitní poznámka pro vývoj).
- Výchozí stav na screenshotu: minimální mzda „Nezáleží“, úvazek „Nezáleží“, upozornění „Zasílat upozornění jednou denně“.
- Validace/chybové stavy nejsou na screenshotu ani v textu uvedeny.

## Navigace a vazby
- Související stránky: „Seznam ActiAgentů“ (`.../page/vypis`), „Přidání agenta“ (`.../page/pridani-agenta`).
- Otevřeno z „Můj účet“ → ActiAgent / „Nastavení ActiAgenta“ → „Upravit filtry“.
- Po uložení návrat do seznamu/nastavení (není na screenshotu doloženo).

## Data a entity
- **ActiAgent**: profese/obory (Specialista, Řidič, Energetika, Dělníci a řemeslníci v dřevařském průmyslu…), benefity/firmy/klíčová slova (Burger King, Stravenky), lokalita (Práce z domova), minimální mzda (CZK/měsíc), pracovní úvazek, smluvní vztah (Dohoda), vzdělání, vhodné pro, typ inzerenta, frekvence upozornění (denně / nikdy).

## Obrázky (co na nich skutečně je)
1. **Úprava agenta** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/b021b8050acc21c209b975a9-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/b021b8050acc21c209b975a9-fix.png
   - Zobrazuje celý formulář „Úprava ActiAgenta“ jako modal s X v hlavičce, kartami „Jakou hledám práci“, „Kde hledám práci“, „Mzda a úvazek“, „Další filtry“, „Upozornění a oznámení“ a dole tlačítko „Uložit ActiAgenta“.
   - **Rozchází se s textem**: text říká „samostatná stránka“ a „formulář s názvem agenta“; screenshot je modal bez pole pro název agenta. Jinak odpovídá (parametry hledání + tlačítko uložení).

## Rozpory a otevřené otázky
- **Samostatná stránka vs. modal**: text „na samostatné stránce“ vs. screenshot jasně ukazuje modal „Úprava ActiAgenta“ s křížkem.
- **Název agenta**: text uvádí „formulář s názvem agenta“, ale na screenshotu žádné pole názvu není — možná chybí v této verzi, nebo je název odvozen z profesí/filtrů.
- Není doložen stav po uložení (success hláška, přesměrování) ani chování při nevyplněných/neplatných filtrech.
- „Stravenky“ a „Burger King“ jsou na screenshotu v sekci „Jakou hledám práci“ jako chipy vedle „+ Klíčové slovo“/„+ Firma“ — není zřejmé, zda jde o klíčová slova, firmy, nebo benefity (nadpisy chipů chybí).

## Poznámka pro krokovou vizualizaci
- Uzly: `Seznam ActiAgentů` → `Úprava ActiAgenta (formulář)` → sekce `Profese a obory` / `Lokalita` / `Mzda a úvazek` / `Další filtry` / `Upozornění a oznámení` → `Uložit ActiAgenta` → `Uloženo (jen uložené hledání)` → `Seznam ActiAgentů`.
- Alternativní hrana: `Zavřít X` → `Zrušit úpravy`.
- Chybí větev „Přidání agenta“ (samostatná stránka) — jen odkaz.

## Tooling potřeba v Atrium
- Formulářové komponenty: chip/tag vstupy s popisky a odebíráním, dashed „přidat“ tlačítka, mřížka voleb mzdy, radio skupiny, select měna/perioda, sekce karet, sticky footer s primárním CTA, validace a dirty-state.
