# Default

- **ID:** `public/hledani/default`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/default
- **Důvěryhodnost:** vysoká – text i screenshot fullscreen modalu sedí; liší se jen ukázkové počty nabídek a drobné popisky.

## Shrnutí
Fullscreen modální okno s hledacími filtry, které se otevírá z Home tlačítkem „Hledat práci“. Okno je rozdělené na sekce „Jakou hledám práci“, „Kde hledám práci“, „Mzda a úvazek“ a „Další filtry“; v patičce jsou tlačítka pro uložení hledání a pro zobrazení výsledků. Počet nabídek v primárním tlačítku se přepočítává průběžně.

## Aktéři a oprávnění
- Nepřihlášený i přihlášený uchazeč – hledání filtrů je veřejné; ukládání hledání (ActiAgent) je podle stavu tlačítka „Uložit hledání“ dostupné po vyplnění filtrů, podle stránky Uložit hledání – nepřihlášený vs přihlášený se liší další krok (login vs přímé uložení).
- Admin/firma do tohoto okna nevstupují.

## Obrazovky a stavy
### Výchozí stav – bez vyplněných filtrů (obr. 1)
- Fullscreen overlay: nahoře bílý pruh s nadpisem „Hledání“ vlevo a tyrkysovým kruhovým tlačítkem „X“ (zavřít) vpravo.
- Světle šedé pozadí, uvnitř bílá karta se sekcemi oddělenými linkami:
  1. **Jakou hledám práci** – velký input s ikonou kufříku vlevo, text „- Vyberte profese nebo obory -“, pod ním šedý placeholder „např. Administrativa, Kuchař, Technik ve slévárenství ...“, vpravo tyrkysová lupa. Pod polem dvě přerušovaně orámované tlačítka „+ Klíčové slovo“ a „+ Inzerent“.
  2. **Kde hledám práci** – input s ikonou pin, „- Vyberte lokalitu -“, placeholder „Z domova, Praha, okres Kolín, Zlínský kraj ...“, vpravo lupa a oddělené tlačítko s ikonou cíle (poloha).
  3. **Mzda a úvazek** – šedý pruh s ikonou peněz a nadpisem; pod ním:
     - **Minimální mzda** – vpravo dropdowny „CZK“ a „Měsíc“; mřížka 6×2 tlačítek: „Nezáleží“ (vybrané, tyrkysový rámeček), „Od 5 000 Kč“, „Od 10 000 Kč“, „Od 15 000 Kč“, „Od 20 000 Kč“, „Od 25 000 Kč“, „Od 30 000 Kč“, „Od 40 000 Kč“, „Od 50 000 Kč“, „Od 60 000 Kč“, „Od 80 000 Kč“, „Od 100 000 Kč“.
     - **Pracovní úvazek** – radio tlačítka: „Nezáleží“ (vybrané), „Plný úvazek“, „Zkrácený úvazek/Brigáda“.
  4. **Další filtry** – nadpis s ikonou filtru (trychtýř); pod ním přerušovaně orámované čipy „+ Vzdělání“, „+ Smluvní vztah“, „+ Vhodné pro“, „+ Typ inzerenta“.
- Patička okna (bílý pruh): vpravo/na střed umístěná dvě tlačítka: neaktivní šedé „Uložit hledání“ (ikona pin) a aktivní tyrkysové primární „Zobrazit 236 514 nabídek“ (ikona lupa).

### Vyplněný stav (viz stránka Vyplněné + Uložený agent a další stránky knihy Hledání)
- Sekce „Jakou hledám práci“ zobrazí vybrané profese/obory jako štítky s ikonou, názvem, šedým popisem a křížkem; pod nimi odkaz „+ další profese nebo obory“ a řádek štítků inzerent/klíčové slovo + tlačítka.
- Sekce „Další filtry“ se rozbalí jako sekce „Smluvní vztah“ (štítky), „Vhodné pro“, „Vzdělání“ a tlačítko/štítek „Typ inzerenta“.
- Patička mění tlačítko „Uložit hledání“ na aktivní orámované a při shodě s uloženým agentem na „ActiAgent“ (viz stránky Stavy tlačítek v patce okna, Vyplněné + Uložený agent).

## Uživatelský průběh (kroky)
1. Uživatel na Home klikne „Hledat práci“ → otevře se fullscreen modální okno „Hledání“ ve výchozím stavu (sekce, prázdné filtry).
2. Klik na sekci (např. „Jakou hledám práci“, „Kde hledám práci“, „Další filtry“) → rozbalí se její možnosti / otevře se dílčí dialog (viz Kde hledám práci, Jakou hledám práci, Další filtry).
3. Změna libovolného filtru → systém přepočítá počet nabídek v primárním tlačítku (proti serveru); dokud výpočet běží, tlačítko nesmí být aktivní.
4. Uživatel klikne „Zobrazit X nabídek“ → přejde na výpis nabídek s aplikovanými filtry.
5. Větve:
   - „X“ vpravo nahoře → zavře modální okno (zpět na Home).
   - Klik „Uložit hledání“ → při vyplněných filtrech uložení / nastavení ActiAgenta (nepřihlášený vs přihlášený větev – viz související stránky).
   - Lokalita vybraná → primární tlačítko se změní na „Zobrazit nabídky v okolí“ (viz Stavy tlačítek v patce okna).
   - Filtry odpovídající uloženému agentovi → levé tlačítko se změní na „ActiAgent“.

## Formuláře, pole a tabulky
| Sekce | Prvek | Hodnoty / chování |
|---|---|---|
| Jakou hledám práci | Profese a obory | výběr profesí/oborů (dialog), placeholder „např. Administrativa, Kuchař, Technik ve slévárenství ...“ |
| | + Klíčové slovo | otevře dialog Klíčové slovo |
| | + Inzerent (ve vyplněném stavu + Firma) | otevře dialog Inzerenti |
| Kde hledám práci | Lokalita | text/dialog; placeholder „Z domova, Praha, okres Kolín, Zlínský kraj ...“; tlačítko polohy |
| Mzda a úvazek | Minimální mzda | „Nezáleží“ nebo „Od 5 000 Kč“ / 10 000 / 15 000 / 20 000 / 25 000 / 30 000 / 40 000 / 50 000 / 60 000 / 80 000 / 100 000 Kč |
| | Měna / období | dropdowny „CZK“ a „Měsíc“ |
| | Pracovní úvazek | radio: Nezáleží / Plný úvazek / Zkrácený úvazek/Brigáda |
| Další filtry | + Vzdělání, + Smluvní vztah, + Vhodné pro, + Typ inzerenta | otevírají samostatné modaly (viz Další filtry) |
| Patička | Uložit hledání | neaktivní bez filtrů; aktivní po vyplnění filtru; při shodě s agentem „ActiAgent“ |
| | Zobrazit X nabídek | primární tyrkysové, počet průběžný |

## Pravidla a validace
- Počet nabídek v primárním tlačítku se počítá průběžně proti serveru; tlačítko nesmí být aktivní, dokud probíhá načítání.
- Při nevyplněných filtrech je „Uložit hledání“ neaktivní.
- Počet nabídek odpovídá aktuální kombinaci filtrů (v default screenshotu 236 514 = všechny nabídky; na stránce stavů 56 253).
- Při zvolené lokalitě se primární tlačítko mění na „Zobrazit nabídky v okolí“.
- Shoda filtrů s uloženým ActiAgentem se vyhodnocuje na serveru (viz Vyplněné + Uložený agent).

## Navigace a vazby
- Otevírá se z Home tlačítkem „Hledat práci“.
- Sekce → podstránky: Kde hledám práci, Jakou hledám práci (vč. Inzerenti a klíčové slovo), Další filtry, Stavy tlačítek v patičce okna.
- „Zobrazit X nabídek“ → Výpis nabídek (`nabidky/vypis`).
- „Uložit hledání“ → Uložit hledání – nepřihlášený / přihlášený (kniha Hledání).
- „X“ → zavření modalu.

## Data a entity
- Vyhledávací filtr: profese/obory, klíčová slova, inzerent/firma, lokalita (+ okolí), minimální mzda (částka, měna, období), pracovní úvazek, vzdělání, smluvní vztah, vhodné pro, typ inzerenta.
- Počet odpovídajících nabídek (agregát).
- Uložený ActiAgent (shoda filtrů).

## Obrázky (co na nich skutečně je)
1. **Hledání – fullscreen modální okno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/dec4ad1665f52dde3183cb0f-fix-v3.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/dec4ad1665f52dde3183cb0f-fix-v3.png
   - Výchozí fullscreen modal: nadpis „Hledání“, X, sekce Jakou hledám práci (šedý text „- Vyberte profese nebo obory -“), Kde hledám práci („- Vyberte lokalitu -“), Mzda a úvazek (Minimální mzda s CZK/Měsíc a 12 pravidly + Nezáleží; Pracovní úvazek 3 radia), Další filtry (4 čipy), patička s neaktivním „Uložit hledání“ a „Zobrazit 236 514 nabídek“. Potvrzuje text; text uvádí ilustrativní „Zobrazit 56 253 nabídek“ na stránce stavů, zde 236 514.

## Rozpory a otevřené otázky
- Ukázkové počty nabídek se liší mezi stránkami (236 514 zde, 56 253 na stránce Stavy tlačítek, 62 464 na Home) – mockupová data.
- V textu stránky je uvedeno „v patičce tlačítko Uložit hledání a primární tlačítko s počtem nabídek“, ale aktivita/disabled stav „Uložit hledání“ je detailněji na stránce Stavy tlačítek v patce okna.
- Není vyfocený stav „načítání počtu“ (disabled primární tlačítko během přepočtu) ani chybový stav serveru.
- Otázka: je sekce „Mzda a úvazek“ accordion (na screenshotu vypadá jako šedý nadpis nad obsahem)? Text mluví o sekcích, které se rozbalí klikem.
- Popisek prvního pole: na této stránce „- Vyberte profese nebo obory -“, na stránce Jakou hledám práci „Profese a obory“ – drobná nekonzistence mockupů.

## Poznámka pro krokovou vizualizaci
Uzly: `Home (nepřihlášený/přihlášený)` → `Hledání – fullscreen modal (default)` → dílčí dialogy `Profese a obory`, `Inzerenti`, `Klíčové slovo`, `Kde hledám práci`, `Další filtry modaly` → `Výpis nabídek`; z modalu `Uložit hledání` → `Uložit hledání (nepřihlášený / přihlášený)`; `X` → `Home`.
Hrany: `Home` — „Hledat práci“ → `Hledání modal`; `Hledání modal` — změna filtru → přepočet počtu (disabled během načítání) → `Hledání modal (přepočteno)`; — „Zobrazit X nabídek“ → `Výpis nabídek`; — „Uložit hledání“ → `Uložit hledání`; — „X“ → `Home`.

## Tooling potřeba v Atrium
- Fullscreen modal s vrstvenými sekcemi a vnořenými modaly, průběžný serverový počet nabídek + disabled stav během načítání.
- Filtr model (profese, lokalita, mzda/úvazek, další filtry) a dynamické texty primárního tlačítka podle stavu (počet / „v okolí“ / ActiAgent).
- Vazby na dílčí dialogy a uložení hledání podle přihlášení.
