# Vyplněné + Uložený agent

- **ID:** `public/hledani/vyplnene-ulozeny-agent`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/vyplnene-ulozeny-agent
- **Důvěryhodnost:** střední – text je stručný, jediný screenshot ukazuje vyplněný modal s tlačítkem „ActiAgent“, ale obsahuje zjevnou duplicitu nadpisu „Jakou hledám praci“ a mockupová data.

## Shrnutí
Stav hledacího modalu, kdy uživatel nakliká filtry, které odpovídají již uloženému ActiAgentovi. V patičce se místo tlačítka „Uložit hledání“ zobrazí tlačítko „ActiAgent“; po jeho kliknutí se zobrazí okno s nastavením ActiAgenta (uložení, úprava, smazání).

## Aktéři a oprávnění
- Přihlášený uchazeč s uloženým ActiAgentem (nepřihlášený žádné uložené agenty nemá; pokud by filtry odpovídaly, řeší se přes login – text to explicitně neříká).
- Admin/firma – mimo tento stav.

## Obrazovky a stavy
### Vyplněné filtry + uložený agent (obr. 1)
- Fullscreen modal „Hledání“ (nadpis vlevo, X vpravo nahoře).
- Sekce **Jakou hledám práci** (první blok): input „Profese a obory“ s placeholderem „např. Administrativa, Kuchař, Technik ve slévárenství ...“ a lupou; pod ním chipy „+ Klíčové slovo“, „+ Inzerent“.
- Druhý blok s nadpisem **Jakou hledám práci** (duplicita v mockupu): box se štítky „Specialista“ (Specializované a odborné práce), „Řidič“ (Doprava), „Energetika“ (Hlavní kategorie), „Dělníci a řemeslníci v dřevařském průmyslu“ (Dřevařský průmysl) – každý s ikonou a „×“; pod nimi odkaz „+ další profese nebo obory“; níže štítky „Burger King ×“, „Stravenky ×“ a přerušované chips „+ Klíčové slovo“, „+ Firma“.
- Pruh **Mzda a úvazek** (ikona peněz).
- **Minimální mzda** – dropdowny „CZK“ a „Měsíc“; tlačítka: „Nezáleží“ (vybrané, tyrkysový rámeček), „Od 5 000 Kč“, „Od 10 000 Kč“, „Od 15 000 Kč“, „Od 20 000 Kč“, „Od 25 000 Kč“, „Od 30 000 Kč“, „Od 40 000 Kč“, „Od 50 000 Kč“, „Od 60 000 Kč“, „Od 80 000 Kč“, „Od 100 000 Kč“.
- **Pracovní úvazek** – radia „Nezáleží“ (vybráno), „Plný úvazek“, „Zkrácený úvazek/Brigáda“.
- Pruh **Další filtry** (trychtýř) a rozbalené skupiny:
  - **Smluvní vztah** – štítek „Dohoda ×“
  - **Vhodné pro** – štítky „Mladistvé uchazeče ×“, „Absolventy VŠ ×“
  - **Vzdělání** – štítek „Výuční list ×“
  - chip „+ Typ inzerenta“
- Patička: vlevo orámované tlačítko „ActiAgent“ (ikona fajfky, tyrkysový text), vpravo aktivní tyrkysové primární „Zobrazit 236 514 nabídek“ (lupa).

## Uživatelský průběh (kroky)
1. Přihlášený uživatel v hledacím modalu kombinací filtrů dosáhne stejné sady filtrů, jakou má některý jeho uložený ActiAgent.
2. Systém na serveru vyhodnotí shodu → teprve po potvrzení shody se levé tlačítko „Uložit hledání“ překlopí na „ActiAgent“ (text: nesmí se překlopit dřív, než je shoda potvrzená).
3. Uživatel klikne „ActiAgent“ → zobrazí se okno s nastavením ActiAgenta (uložení, úprava, smazání) – viz stránka Modální okno uloženého agenta.
4. Uživatel klikne „Zobrazit 236 514 nabídek“ → výpis nabídek s danými filtry.
5. Větev: uživatel filtr změní → shoda přestane platit → tlačítko se vrátí na „Uložit hledání“ (implicitně z logiky; není vyfoceno).

## Formuláře, pole a tabulky
- Stejná pole jako v hledacím modalu (viz `public/hledani/default`): profese a obory (štítky), klíčové slovo, firma/inzerent, minimální mzda (CZK/Měsíc + pravidla), pracovní úvazek (radio), smluvní vztah, vhodné pro, vzdělání, typ inzerenta.
- Patička: levá akce přepnutá na „ActiAgent“ (outline, ikona fajfky) + primární „Zobrazit X nabídek“ (plná tyrkysová).

## Pravidla a validace
- Shoda filtrů s uloženým ActiAgentem se vyhodnocuje na serveru.
- Tlačítko se nesmí překlopit z „Uložit hledání“ na „ActiAgent“ dřív, než je shoda potvrzená.
- Při shodě otevře klik na „ActiAgent“ okno s nastavením agenta (uložení, úprava, smazání).
- Počet nabídek v primárním tlačítku se počítá průběžně proti filtrům.

## Navigace a vazby
- Stav hledacího modalu (`public/hledani/default`).
- Klik „ActiAgent“ → Modální okno uloženého agenta (`public/hledani/modalni-okno-ulozeneho-agenta`).
- Související: Stavy tlačítek v patičce okna (`public/hledani/stavy-tlacitek-v-patce-okna`), Uložit hledání – přihlášený.
- Klik „Zobrazit X nabídek“ → Výpis nabídek.

## Data a entity
- Uložený ActiAgent: sada filtrů (profese/obory, klíčová slova, inzerent, lokalita, mzda, úvazek, smluvní vztah, vhodné pro, vzdělání, typ inzerenta), název, frekvence upozornění.
- Aktuální filtr hledání a příznak shody s agentem.
- Počet odpovídajících nabídek.

## Obrázky (co na nich skutečně je)
1. **Vyplněné filtry + uložený agent** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ce1873f86cbc4040a4c273cf-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ce1873f86cbc4040a4c273cf-crop.png
   - Vyplněný fullscreen modal: dvakrát nadpis „Jakou hledám práci“ (jednou s inputem Profese a obory, podruhé se štítky a přidanými chips), štítky Specialista/Řidič/Energetika/Dělníci a řemeslníci v dřevařském průmyslu + Burger King/Stravenky, Mzda a úvazek, Minimální mzda, Pracovní úvazek, Další filtry (Smluvní vztah Dohoda, Vhodné pro Mladistvé uchazeče + Absolventy VŠ, Vzdělání Výuční list, + Typ inzerenta), patička s orámovaným „ActiAgent“ (fajfka) a „Zobrazit 236 514 nabídek“. Potvrzuje text o přepnutí tlačítka na ActiAgent a otevření okna; ukazuje konkrétní vyplněné hodnoty a duplicate heading.

## Rozpory a otevřené otázky
- Screenshot obsahuje dvakrát nadpis „Jakou hledám práci“ (jednou s prázdným inputem Profese a obory, podruhé se štítky) – pravděpodobně slepený mockup / chyba designu; text to nezmiňuje.
- Text odkazuje na stránky „Modální okno uloženého agenta“ a „Stavy tlačítek v patičce okna“; samotné okno nastavení agenta na této stránce není vyfoceno.
- Není vyfocen přechod (stav před potvrzením shody – serverové ověření, loading) ani návrat k „Uložit hledání“ po změně filtru.
- Otázka, zda se „ActiAgent“ tlačítko zobrazí i nepřihlášenému (nemá uložené agenty) – text řeší jen přihlášeného.
- Počet 236 514 je vzorový.

## Poznámka pro krokovou vizualizaci
Uzly: `Hledání – vyplněné filtry` → [serverové ověření shody s uloženým agentem] → `Hledání – shoda s ActiAgentem (tlačítko ActiAgent)` → klik → `Modální okno uloženého agenta (nastavení: uložení/úprava/smazání)`; `Zobrazit X nabídek` → `Výpis nabídek`.
Hrany: změna filtru → ověření shody → přepnutí tlačítka (jen po potvrzení); klik „ActiAgent“ → modal nastavení; klik primárního tlačítka → výpis.

## Tooling potřeba v Atrium
- Serverové vyhodnocení shody filtrů s uloženými agenty (s loading/race ochranou – nepřeklopit před potvrzením).
- Přepínání patičky mezi „Uložit hledání“ a „ActiAgent“ a návazný modal nastavení agenta.
- Render vyplněného modalu se štítky všech filtrů (stejný model jako default modal).
