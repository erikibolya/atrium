# Kde hledám práci

- **ID:** `public/hledani/kde-hledam-praci`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/kde-hledam-praci
- **Důvěryhodnost:** střední – text a 6 screenshotů se v několika místech rozcházejí (placeholder, příklad lokality, popis dialogu, znění varovného okna); screenshoty jsou zjevně starší mockupy.

## Shrnutí
Sekce filtru určuje lokalitu, ve které se má práce hledat. Lokalitu lze zadat textem, vybrat ze seznamu (podle polohy, práce z domova, zahraničí, kraj/okres/obec) nebo zvolit práci z domova; přidání práce z domova má zvláštní potvrzovací dialog.

## Aktéři a oprávnění
- Nepřihlášený i přihlášený uchazeč – veřejný filtr v hledacím modalu.
- Admin/firma – mimo tento filtr.

## Obrazovky a stavy
### 1. Prázdné pole (obr. 1)
- Karta s nadpisem „Kde hledám práci“.
- Input s ikonou pin vlevo, hlavní text „Z domova, obce, okresy a kraje“ (text stránky mylně uvádí placeholder pro obec nebo město), šedý podtext „např. Administrativa, Kuchař, Technik ve slévárenství ...“ (zjevná kopírovací chyba z profesí), vpravo lupa; zvlášť oddělené tlačítko s ikonou zaměřovače (poloha).

### 2. Vyplněná lokalita (obr. 2)
- Místo inputu seznam vybraných lokalit v boxu:
  - „České Budějovice“ / „Jihočeský kraj“ – vpravo dropdown „+ 20 Km ∨“ a tlačítko koše (odebrat).
  - „Písek“ / „Jihočeský kraj“ – vpravo „+ 20 Km ∨“ a koš.
- Dole input s placeholderem „+ obec, okres, kraj“ (ikona lupy) a tlačítko zaměřovače vpravo.
- Text popisuje příklad „Velký rybník“ a „hledání se počítá pro danou obec včetně okolí“ – na obrázku jsou České Budějovice a Písek s nastavením okolí +20 Km.

### 3. Práce z domova – vybraný stav (obr. 3, alt „nabídka lokalit“ je zavádějící)
- Karta „Kde hledám práci“ s vybranou položkou: ikona zeměkoule v šedém čtverci, „Práce z domova“, podtitulek „Nevyžaduje docházku na pracoviště“, vpravo šipka „>“ a tlačítko koše (odebrat).

### 4. Dialog „Kde hledám práci“ – hlavní nabídka (obr. 4)
- Bílý dialog: nadpis „Kde hledám práci“, „X“ vpravo.
- Vyhledávací pole placeholder „Z domova, Obec, Okres, Kraj“.
- Horní volby s ikonou: „Podle vaší polohy“ (zaměřovač), „Práce z domova“ (monitor), „Práce v zahraničí“ (cedule).
- Následují naposledy použité položky s ikonou historie a křížkem pro odebrání: na mockupu 3× „Kolín II / Kolín, Středočeský kraj“.
- Pod nimi kraje: Praha, Středočeský kraj, Moravskoslezský kraj, Jihomoravský kraj, Ústecký kraj, Olomoucký kraj (scrollbar).
- Text stránky uvádí volbu „Celá Česká republika, Praha a okolí, jednotlivými kraji a Zahraničí“ – v dialogu není „Celá Česká republika“ vidět, místo toho jsou „Podle vaší polohy“, „Práce z domova“, „Práce v zahraničí“.

### 5. Dialog „Kde hledám práci – Hledání podle polohy“ (obr. 5)
- Dialog s nadpisem „Kde hledám práci“ a podtitulem „Hledání podle polohy“, „X“ vpravo.
- Seznam: „Kolín II“ / „Kolín, Středočeský kraj“; „Kolín“ / „Středočeský kraj“; „okres Kolín“ / „Středočeský kraj“; „Středočeský Kraj“ / „Česká Republika“; „Předchozí hledání podle vaší polohy“ (s ikonou historie); „Zibohlavy“ / „Kolín, Středočeský kraj“; „Plaňany“ / „Kolín, Středočeský kraj“.
- Dole orámované tlačítko „Zpět“ s ikonou šipky.
- Text uvádí „seznam krajů (Kolín, Jihlava, Středočeský kraj, Zlínský, Praha…) s počty nabídek; tlačítko Zpět se vrací na předchozí úroveň“ – screenshot neobsahuje počty nabídek a jde o okresy/obce, ne kraje.

### 6. Varovné okno „Práce z domova“ (obr. 6)
- Dialog: nadpis „Práce z domova“, „X“ vpravo.
- Oranžový warning box s ikonou vykřičníku: nadpis „Odebrání přidaných lokalit“, text „Pokud si přejete přidat "Práce z domova" budou odebrány před tím přidané lokality.“
- Otázka: „Opravdu si přejete přidat "Práce z domova" ?“
- Patička: orámované „Zpět“ (ikona šipky) a plné tyrkysové „Přidat“.
- Text stránky cituje jiné znění: „Změnili jste všechny filtry a rádi byste přidali 'Práce z domova'. Opravdu si přejete přidat 'Práce z domova'?“ a podmínku „když uživatel změnil ostatní filtry“ – rozpor se screenshotem (varování o odebrání již přidaných lokalit).

## Uživatelský průběh (kroky)
1. Uživatel klikne do pole „Kde hledám práci“ → otevře se dialog se hledáním, volbami „Podle vaší polohy / Práce z domova / Práce v zahraničí“, posledními lokalitami a seznamem krajů.
2. Uživatel zadá lokalitu textem (příklad textu: „Velký rybník“) a potvrdí → lokalita se zobrazí jako vybraná položka; hledání se počítá pro danou obec včetně okolí (na obr. 2 včetně dropdownu „+ 20 Km“).
3. Uživatel klikne na kraj (např. Středočeský) → zobrazí se okresy a obce daného kraje (obr. 5); „Zpět“ se vrací na předchozí úroveň.
4. Uživatel klikne na tlačítko zaměřovače „Podle vaší polohy“ → načte/doplní polohu (na obr. 5 je řádek „Předchozí hledání podle vaší polohy“).
5. Uživatel klikne na „Práce z domova“ (když už jsou přidané lokality / změněné filtry) → otevře se varovné okno „Práce z domova“ s upozorněním na odebrání přidaných lokalit → „Přidat“ potvrdí a nastaví práci z domova, „Zpět“ zruší.
6. Vybranou lokalitu lze odebrat košem; u lokality lze změnit okolí dropdownem „+ 20 Km“.

## Formuláře, pole a tabulky
| Prvek | Typ | Chování |
|---|---|---|
| Kde hledám práci (input) | text / otevírá dialog | placeholder „Z domova, obce, okresy a kraje“; lupa; tlačítko polohy (zaměřovač) |
| Vybraná lokalita | řádek | název obce + kraj; dropdown „+ 20 Km“; tlačítko koš |
| Přidání další lokality | input „+ obec, okres, kraj“ | s lupou a zaměřovačem |
| Práce z domova (vybraná) | řádek | „Nevyžaduje docházku na pracoviště“, „>“, koš |
| Dialog hledání | text + volby | „Podle vaší polohy“, „Práce z domova“, „Práce v zahraničí“; historie; kraje |
| Varovný dialog Práce z domova | potvrzení | „Zpět“ / „Přidat“ |

## Pravidla a validace
- Lokalita lze zadat textem nebo vybrat ze seznamu krajů a okresů (text).
- Vybraná lokalita se počítá včetně okolí (dropdown „+ 20 Km“).
- Přidání práce z domova má zásadní dopad na výsledky → potvrzuje se zvlášť varovným oknem; podle screenshotu přidání „Práce z domova“ odebere dříve přidané lokality.
- „Zpět“ v dialogu se vrací na předchozí úroveň (např. z okresů zpět na kraje / hlavní nabídku).
- Nejmenší jednotka: obec / okres / kraj; položka „Předchozí hledání podle vaší polohy“ umožňuje znovu použít polohu.

## Navigace a vazby
- Součást hledacího modalu (`public/hledani/default`), sekce „Kde hledám práci“.
- Související: Hledání – modální okno, Stavy tlačítek v patičce okna (změna primárního tlačítka na „Zobrazit nabídky v okolí“ při vybrané lokalitě).
- Volba „Práce v zahraničí“ → pravděpodobně další úroveň výběru země (na screenshotu jen položka, bez detailu).
- Volba „Podle vaší polohy“ → geolokace / předchozí hledání podle polohy.

## Data a entity
- Lokalita: obec, okres, kraj, stát; okolí (km, např. +20 Km); typ (běžná lokalita / práce z domova / práce v zahraničí / podle polohy).
- Historie lokalit / předchozí hledání podle polohy.
- Filtr hledání (lokalita + okolí).

## Obrázky (co na nich skutečně je)
1. **Kde hledám práci – prázdné pole** – `…/2026-11/scaled-1680-/NM7image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/NM7image.png – prázdný input s popiskem „Z domova, obce, okresy a kraje“ a chybným placeholderem z profesí. Rozchází se s textem (ten tvrdí placeholder pro obec/město).
2. **Kde hledám práci – vyplněná lokalita** – `…/2026-11/scaled-1680-/jHZimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/jHZimage.png – České Budějovice a Písek, každý s „+ 20 Km“ a košem; spodní input „+ obec, okres, kraj“. Text uvádí Velký rybník.
3. **Kde hledám práci – nabídka lokalit** – `…/2026-11/scaled-1680-/26Himage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/26Himage.png – ve skutečnosti vybraná „Práce z domova / Nevyžaduje docházku na pracoviště“ s „>“ a košem. Neodpovídá alt textu ani popisu „výběr ze seznamu“.
4. **Kde hledám práci – rozbalený kraj** – `…/2026-11/scaled-1680-/K0Bimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/K0Bimage.png – dialog s hledáním, volbami Podle vaší polohy / Práce z domova / Práce v zahraničí, 3× historie „Kolín II“, seznam krajů (Praha, Středočeský kraj, Moravskoslezský kraj, Jihomoravský kraj, Ústecký kraj, Olomoucký kraj). Rozchází se s textem (chybí „Celá Česká republika“, „Praha a okolí“, „Zahraničí“).
5. **Kde hledám práci – kraje a okresy** – `…/2026-11/scaled-1680-/UCEimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/UCEimage.png – dialog „Hledání podle polohy“ s Kolín II, Kolín, okres Kolín, Středočeský Kraj, Předchozí hledání podle vaší polohy, Zibohlavy, Plaňany; tlačítko Zpět. Bez počtů nabídek (text tvrdí počty).
6. **Kde hledám práci – práce z domova** – `…/2026-11/scaled-1680-/LKPimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/LKPimage.png – varovný dialog „Práce z domova“ s oranžovým boxem „Odebrání přidaných lokalit“ a textem o odebrání dříve přidaných lokalit; „Opravdu si přejete přidat "Práce z domova" ?“; Zpět/Přidat. Rozchází se se zněním v textu stránky.

## Rozpory a otevřené otázky
- Placeholder prázdného pole: text „placeholder pro obec nebo město“ vs. screenshot „Z domova, obce, okresy a kraje“ + chybný podtext „např. Administrativa, Kuchař, Technik ve slévárenství ...“ (copy z profesí).
- Příklad vyplněné lokality: text „Velký rybník“ vs. screenshot „České Budějovice“, „Písek“ + okolí „+ 20 Km“.
- Dialog výběru: text „Celá Česká republika, Praha a okolí, jednotlivými kraji a Zahraničí“ vs. screenshot „Podle vaší polohy, Práce z domova, Práce v zahraničí“ + kraje; chybí „Celá Česká republika“ a „Praha a okolí“.
- Text u seznamu krajů tvrdí počty nabídek, screenshot je nemá.
- Varovné okno: text cituje „Změnili jste všechny filtry a rádi byste přidali 'Práce z domova'…“ vs. screenshot „Odebrání přidaných lokalit: Pokud si přejete přidat "Práce z domova" budou odebrány před tím přidané lokality.“
- Obr. 3 má alt „nabídka lokalit“, ale ukazuje vybranou položku Práce z domova.
- Není vyfocený výběr obce/okresu po rozkliknutí kraje s reálnými daty ani „Práce v zahraničí“.
- Otázka: lze kombinovat více lokalit najednou (obr. 2 ano – České Budějovice + Písek) a různé okolí pro každou; co se stane při stejném kraji/obci.

## Poznámka pro krokovou vizualizaci
Uzly: `Sekce Kde hledám práci (prázdné)` → `Dialog Kde hledám práci (hlavní)` → `Kraje` → `Okresy/obce (Hledání podle polohy)`; `Varovný dialog Práce z domova` → `Vybraná lokalita / Práce z domova`.
Hrany: klik na pole → dialog; zadání obce → vybraná lokalita (+ nastavení „+ 20 Km“); klik na kraj → okresy/obce; „Zpět“ → předchozí úroveň; „Práce z domova“ (s existujícími lokalitami) → varovný dialog → „Přidat“ → přepne na Práce z domova / „Zpět“ → zruší; koš → odebrání lokality.

## Tooling potřeba v Atrium
- Hierarchický výběr lokality (stát/kraj/okres/obec) s vyhledáváním, historií, geolokací a nastavením okolí (km).
- Stavy vybraných lokalit (více položek, odebrání, editace okolí), zvláštní režim „Práce z domova“ s potvrzovacím warning dialogem.
- Návaznost na primární tlačítko „Zobrazit nabídky v okolí“.
