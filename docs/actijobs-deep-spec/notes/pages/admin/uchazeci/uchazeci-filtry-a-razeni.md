# Uchazeči – Filtry a řazení

- **ID:** `admin/uchazeci/uchazeci-filtry-a-razeni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-filtry-a-razeni
- **Důvěryhodnost:** vysoká – 3 čitelné screenshoty dialogů (řazení, prázdný filtr, výsledek filtru „Karel“) přesně odpovídají textu.

## Shrnutí
Dva modální dialogy nad výpisem uchazečů v administraci: **Řazení** (výběr jednoho ze šesti způsobů seřazení) a **Filtry** (fulltextové hledání podle jména, příjmení, e-mailu nebo telefonu). Oba se otevírají ikonami v seznamu uchazečů a mění pořadí/obsah výpisu.

## Aktéři a oprávnění
- Přihlášený admin v sekci Uchazeči (Admin → Uchazeči).
- Může zvolit řazení a filtrovat fulltextem; nemění data, jen zobrazení výpisu.

## Obrazovky a stavy
Všechny tři obrazovky jsou bílé modální karty na šedém ztmaveném pozadí, s tučným titulkem vlevo nahoře a kulatým teal tlačítkem s bílým křížkem (zavření) vpravo nahoře; pod hlavičkou oddělovací linka.

1. **Dialog Řazení** (obr. 1): titulek **Řazení**. Tělo = svislý seznam 6 řádků oddělených tenkou linkou, každý řádek je klikací text (bez rámečku):
   - `Datum registrace sestupně ↓`
   - `Datum registrace vzestupně ↑`
   - `Jméno od A do Z`
   - `Jméno od Z do A`
   - `Příjmení od A do Z`
   - `Příjmení od Z do A`
   Šipky ↑/↓ jsou jen u prvních dvou (datum); u jména/příjmení žádná ikona. Žádné tlačítko Potvrdit – volba řádkem pravděpodobně rovnou aplikuje a zavře dialog.
2. **Dialog Filtry – prázdný** (obr. 2): titulek **Filtry**. Nahoře vyhledávací input s lupou a placeholderem **Jméno, příjmení, email, telefonní číslo** (světle šedý text), pod ním prázdná bílá plocha (žádné výsledky). Dole žádné tlačítko.
3. **Dialog Filtry – výsledek** (obr. 3): v inputu zadáno `Karel`. Pod inputem dva řádky oddělené linkou:
   - `Karel Havránek` (tučně) + datum `08.11.2025` (červenohnědě) na prvním řádku; druhý řádek šedě `lenka.mala@seznam.cz, +420 789 456 123`.
   - `Karel Lukeš` + `29.10.2025`; `lenka.mala@seznam.cz, +420 789 456 123`.
   Žádné tlačítko; řádky jsou pravděpodobně klikací na detail uchazeče.

## Uživatelský průběh (kroky)
### Řazení
1. Na výpisu uchazečů admin klikne na ikonu řazení (A/Z se šipkami) → otevře se dialog **Řazení** (obr. 1).
2. Admin klikne na některou z 6 voleb → systém seřadí výpis podle zvoleného kritéria a dialog zavře (reakce není na screenshotu, jen předpoklad z UI bez potvrzovacího tlačítka).
3. Klik na teal X (nebo mimo) → zavření bez změny.

### Filtry
1. Na výpisu admin klikne na ikonu filtru/search → otevře se dialog **Filtry** s prázdným inputem (obr. 2).
2. Admin zadá hledaný výraz (např. `Karel`) → pod inputem se živě zobrazí odpovídající uchazeči (jméno, datum registrace, e-mail, telefon) – obr. 3.
3. Klik na řádek uchazeče → pravděpodobně přechod na Detail uchazeče (tab Odpovědi), dialog se zavře.
4. Vymazání textu → návrat k prázdnému seznamu výsledků; X → zavření dialogu.

## Formuláře, pole a tabulky
- **Dialog Řazení:** 6 voleb (text + u prvních dvou ikona šipky):
  `Datum registrace sestupně ↓`, `Datum registrace vzestupně ↑`, `Jméno od A do Z`, `Jméno od Z do A`, `Příjmení od A do Z`, `Příjmení od Z do A`.
- **Dialog Filtry:** jedno textové vyhledávací pole s lupou, placeholder `Jméno, příjmení, email, telefonní číslo`;live výsledkový list s položkami jméno, datum registrace (červeně), e-mail a telefon (šedě).
- **Ovládání na pozadí:** ikona řazení (A/Z), ikona filtru/search (na screenshotu stránky Výpis je u filtru Stát lupa; tato stránka popisuje dialog Filtry otevíraný ikonami v seznamu).

## Pravidla a validace
- Řazení je single-choice z 6 možností; výchozí je dle výpisu `Datum registrace sestupně` (nejnovější první – odpovídá řazení mocku na výpisu).
- Fulltextové hledání matchuje jméno, příjmení, e-mail i telefonní číslo napříč polem; hledaný výraz `Karel` vrátil `Karel Havránek` a `Karel Lukeš`.
- Hledání je case-insensitive (odvozeno z běžného chování; screenshot ukazuje jen `Karel`).
- Formát data `DD.MM.RRRR`, telefon `+420 789 456 123`.

## Navigace a vazby
- Otevírá se z výpisu `Uchazeči – Výpis` klikem na ikony v seznamu uchazečů.
- Dialog výsledků filtru odkazuje na detail uchazeče (`uchazeci-detail-odpovedi`).
- Zavírá se teal křížkem (X) nebo volbou řazení.

## Data a entity
- **Uchazeč:** jméno, příjmení, datum registrace, e-mail, telefon (stejná data jako ve výpisu).
- **Stav zobrazení:** zvolené řazení, filtr fulltext.

## Obrázky (co na nich skutečně je)
1. **Řazení uchazečů** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/uchazeci-razeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-razeni.png – modal „Řazení“ se 6 řádky a teal X. Potvrzuje text (6 voleb přesně dle výpisu).
2. **Filtry uchazečů – prázdné** – `.../2026-12/uchazeci-filtry.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-filtry.png – modal „Filtry“ s prázdným vyhledávacím polem a placeholderem „Jméno, příjmení, email, telefonní číslo“. Potvrzuje text.
3. **Filtry uchazečů – výsledek** – `.../2026-12/uchazeci-filtry-vysledek.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-filtry-vysledek.png – input „Karel“, výsledky Karel Havránek 08.11.2025 a Karel Lukeš 29.10.2025 s kontaktem `lenka.mala@seznam.cz, +420 789 456 123`. Potvrzuje text.

## Rozpory a otevřené otázky
- Na této stránce nejsou screenshoty pozadí (výpisu), takže není vidět, která ikona přesně otevírá který dialog; na stránce `uchazeci-vypis` je vidět jen ikona řazení (A/Z) a lupa u filtru Stát.
- Není vyobrazeno, jak se dialog Zachová po kliknutí na volbu řazení (zda se sám zavře a hned překreslí výpis) ani zda je aktuálně zvolená volba nějak zvýrazněna.
- Chybí chování při bezvýsledném hledání (prázdný stav s hláškou?), minimální délka dotazu, debounce.
- Mock kontakt je opět stejný u všech uchazečů (syntetická data).

## Poznámka pro kroková vizualizace
- `Uchazeči – Výpis` → klik ikona řazení → `Dialog Řazení` → výběr (např. `Jméno od A do Z`) → `Uchazeči – Výpis (seřazeno)`; X → `Uchazeči – Výpis`.
- `Uchazeči – Výpis` → klik ikona filtrů → `Dialog Filtry (prázdný)` → zadání `Karel` → `Dialog Filtry (výsledky: Karel Havránek, Karel Lukeš)` → klik na řádek → `Detail uchazeče`.
- `Dialog Filtry (výsledky)` → vymazání dotazu → `Dialog Filtry (prázdný)`; X → `Uchazeči – Výpis`.

## Tooling potřeba v Atrium
- Model modálního dialogu nad seznamem, který umíjak single-choice akci (řazení), tak live search s výsledkovým listem.
- Datové propojení řazení/filtru na stejný dataset uchazečů jako výpis; evidence 6 kritérií řazení a fulltextových atributů (jméno, příjmení, e-mail, telefon).
- Testovací scénáře s konkrétními mock daty (`Karel` → 2 řádky).
