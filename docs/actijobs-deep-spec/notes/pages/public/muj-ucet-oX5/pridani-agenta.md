# Přidání agenta

- **ID:** `public/muj-ucet-oX5/pridani-agenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/pridani-agenta
- **Důvěryhodnost:** střední – 1 čitelný screenshot plně pokrývá formulář, ale text tvrdí, že formulář obsahuje „název agenta“, který na screenshotu není; obrázek je totožný s obrázkem 3 stránky `Výpis` (kde je chybně popsán jako varianta seznamu).

## Shrnutí
Full modální okno `Nový ActiAgent` pro tvorbu nového ActiAgenta (uloženého hledání). Otevírá se tlačítkem `Přidat Agenta` v seznamu agentů. Obsahuje parametry hledání (profese a obory, lokalita, mzda a úvazek, další filtry) a volbu upozornění; agenta lze vytvořit i z hledacího modálu tlačítkem `Uložit hledání` – výsledek je stejný.

## Aktéři a oprávnění
- Přihlášený uchazeč (správa vlastních agentů v Můj účet); text oprávnění výslovně neřeší. Vytvoření agenta z hledacího modálu vyžaduje přihlášení (odkaz `Uložit hledání – přihlášený`).

## Obrazovky a stavy
### Stav – Modal `Nový ActiAgent` (obrázek 1)
- Full modální okno: bílá karta na světle šedém pozadí, hlavička `Nový ActiAgent` + teal kulaté X vpravo nahoře.
- Sekce `Jakou hledám práci`: vyhledávací pole s ikonou kufříku, placeholder `Profese a obory` a nápověda `např. Administrativa, Kuchař, Technik ve stavebnictví ...`, vpravo lupa; pod polem teal čárkované chipy `+ Klíčové slovo` a `+ Inzerent`.
- Sekce `Kde hledám práci`: pole s ikonou pin, placeholder `Z domova, obce, okresy a kraje` a nápověda `např. Praha, okres Kolín, Zlínský kraj ...`, vpravo lupa a orámované tlačítko s ikonou cíle (geolokace).
- Sekce `Mzda a úvazek` (ikona bankovky): `Minimální mzda` – vpravo selecty `CZK` a `Měsíc`; mřížka 12 voleb: `Nezáleží` (aktivní – bílý button s teal rámečkem), `Od 5 000 Kč`, `Od 10 000 Kč`, `Od 15 000 Kč`, `Od 20 000 Kč`, `Od 25 000 Kč`, `Od 30 000 Kč`, `Od 40 000 Kč`, `Od 50 000 Kč`, `Od 60 000 Kč`, `Od 80 000 Kč`, `Od 100 000 Kč`.
- `Pracovní úvazek`: radio `Nezáleží` (vybraný), `Plný úvazek`, `Zkrácený úvazek/Brigáda`.
- Sekce `Další filtry` (ikona trychtýře): teal čárkované chipy `+ Vzdělání`, `+ Smluvní vztah`, `+ Vhodné pro`, `+ Typ inzerenta`.
- Sekce `Upozornění a oznámení` s podtitulem `(jakmile se objeví nové nabídky zašleme vám upozornění na email)`: radio `Zasílat upozornění jednou denně` (vybraný), `Nezasílat upozornění`.
- Dole uprostřed teal tlačítko `Uložit ActiAgenta` s ikonou diskety.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel klikne v seznamu agentů na `+ Přidat agenta` (v prázdném stavu nebo v seznamu) → otevře se full modal `Nový ActiAgent`.
2. Alternativně: na stránce s hledáním/nabídkami klikne na `Uložit hledání` → otevře se stejný formulář s předvyplněnými parametry hledání → výsledek je stejný.
3. Ve formuláři zadá:
   - profese a obory (našeptávač / vyhledávání), případně přidá `+ Klíčové slovo` nebo `+ Inzerent`;
   - lokalitu (z domova, obec, okres, kraj; lze použít geolokaci);
   - minimální mzdu (pásmo nebo `Nezáleží`, měna `CZK`, období `Měsíc`);
   - pracovní úvazek (radio `Nezáleží` / `Plný úvazek` / `Zkrácený úvazek/Brigáda`);
   - další filtry (`+ Vzdělání`, `+ Smluvní vztah`, `+ Vhodné pro`, `+ Typ inzerenta`);
   - upozornění (`Zasílat upozornění jednou denně` / `Nezasílat upozornění`).
4. Klik na `Uložit ActiAgenta` → agent se uloží (stejný výsledek jako `Uložit hledání` z hledacího modálu) → modal se zavře a agent se objeví v seznamu ActiAgentů.
5. Klik na X vpravo nahoře → zavření modalu bez uložení (návrat na seznam).

## Formuláře, pole a tabulky
- `Jakou hledám práci` – vyhledávání profesí/oborů (placeholder `Profese a obory`, nápověda `např. Administrativa, Kuchař, Technik ve stavebnictví ...`), lupa; chipy `+ Klíčové slovo`, `+ Inzerent`.
- `Kde hledám práci` – lokalita (placeholder `Z domova, obce, okresy a kraje`, nápověda `např. Praha, okres Kolín, Zlínský kraj ...`), lupa, geolokační tlačítko.
- `Minimální mzda` – 12 voleb (`Nezáleží` + pásma `Od 5 000 Kč` až `Od 100 000 Kč`), select měny `CZK`, select období `Měsíc`.
- `Pracovní úvazek` – radio `Nezáleží` / `Plný úvazek` / `Zkrácený úvazek/Brigáda`.
- `Další filtry` – chipy `+ Vzdělání`, `+ Smluvní vztah`, `+ Vhodné pro`, `+ Typ inzerenta`.
- `Upozornění a oznámení` – radio `Zasílat upozornění jednou denně` / `Nezasílat upozornění`.
- Potvrzení `Uložit ActiAgenta`; zavření X.

## Pravidla a validace
- Agent = uložené hledání; hlídá nové nabídky a posílá upozornění na e-mail (viz `Výpis`).
- Výchozí hodnoty: minimální mzda `Nezáleží`, měna `CZK`, období `Měsíc`, pracovní úvazek `Nezáleží`, upozornění `Zasílat upozornění jednou denně`.
- Vytvoření agenta z hledacího modálu (`Uložit hledání`) i z tohoto modalu (`Přidat Agenta`) má stejný výsledek.
- Validace povinností/chybové stavy nejsou na stránce popsány; není zobrazen žádný název agenta jako pole (název se odvozuje z parametrů – viz `Nastavení ActiAgenta`: `Asistentka, Recepční, Administrativ`).

## Navigace a vazby
- Vstup: `Můj účet → ActiAgenti` → tlačítko `Přidat Agenta`; alternativně hledací modul → `Uložit hledání`.
- Související stránky: `Uložit hledání – přihlášený` (`/books/hledani/page/ulozit-hledani-prihlaseny`), `Seznam ActiAgentů` (`/books/muj-ucet-oX5/page/vypis`).
- Po uložení → seznam ActiAgentů (`Výpis`); `Upravit filtry`/úprava v `Nastavení ActiAgenta`.

## Data a entity
- **ActiAgent (uložené hledání):** profese a obory, klíčová slova, inzerent, lokalita, minimální mzda (částka, měna CZK, období Měsíc), pracovní úvazek, další filtry (vzdělání, smluvní vztah, vhodné pro, typ inzerenta), upozornění (frekvence / žádné).
- **Uchazeč:** přihlášený uživatel – vlastník agenta.

## Obrázky (co na nich skutečně je)
1. **Přidání agenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/94f987cbcfaa266d55522985-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/94f987cbcfaa266d55522985-crop.png
   - Full modal `Nový ActiAgent`: prázdný formulář – `Jakou hledám práci` (Profese a obory, `+ Klíčové slovo`, `+ Inzerent`), `Kde hledám práci` (Z domova, obce, okresy a kraje + geolokace), `Mzda a úvazek` (Minimální mzda Nezáleží + pásma, CZK/Měsíc; Pracovní úvazek Nezáleží/Plný úvazek/Zkrácený úvazek/Brigáda), `Další filtry` (+ Vzdělání, + Smluvní vztah, + Vhodné pro, + Typ inzerenta), `Upozornění a oznámení` (Zasílat upozornění jednou denně / Nezasílat upozornění), tlačítko `Uložit ActiAgenta`, X vpravo nahoře.
   - Potvrzuje text (full modální okno pro tvorbu nového ActiAgenta, parametry hledání profese/lokalita/ další filtry, volba upozornění). **Rozchází se:** text zmiňuje „formulář s názvem agenta“ – na screenshotu žádné pole pro název agenta není. Obrázek je totožný s obrázkem 3 stránky `Výpis` (kde je mylně označen jako varianta seznamu).

## Rozpory a otevřené otázky
- Text: „formulář s názvem agenta“ vs. screenshot: žádné pole názvu agenta (název je odvozen z parametrů, např. `Asistentka, Recepční, Administrativ` v modalu Nastavení).
- Obrázek je duplicitní s `Výpis` obr. 3 a v dossieru `Výpis` je popsán nesprávně jako seznam/varianta seznamu.
- Není popsáno, zda jsou některá pole povinná, jak fungují našeptávače profesí/lokalit, co dělá geolokační tlačítko a jaké jsou chybové stavy.
- Není popsán důsledek kliknutí na X (zahodí rozpracované parametry?) ani co se stane s prázdným formulářem po `Uložit ActiAgenta`.

## Poznámka pro kroková vizualizace
- `Můj účet → ActiAgenti → Klik „+ Přidat agenta“ → Modal Nový ActiAgent`.
- `Hledání na stránce Nabídky → Klik „Uložit hledání“ → Modal Nový ActiAgent (předvyplněné parametry) → Stejný výsledek`.
- `Modal Nový ActiAgent → Vyplnit profese/obory (+ Klíčové slovo, + Inzerent) → Vyplnit lokalitu (nebo geolokace) → Vybrat minimální mzdu / úvazek → Přidat další filtry → Vybrat upozornění → Klik „Uložit ActiAgenta“ → Agent uložen → Seznam ActiAgentů`.
- `Modal Nový ActiAgent → Klik X → Zavřeno bez uložení`.
- `Seznam ActiAgentů → Klik ozubené kolečko → Modal Nastavení ActiAgenta`.

## Tooling potřeba v Atrium
- Formulář pro uložené hledání s našeptávači (profese/obory, lokalita), chipy na klíčová slova/inzerenta a další filtry, výběr mzdových pásem s měnou a obdobím, radio úvazku a upozornění.
- Full modální okno s validací, vazba na `Uložit hledání` z hledacího modulu (stejný výsledek) a na seznam ActiAgentů.
- Evidence duplicitního screenshotu napříč stránkami.
