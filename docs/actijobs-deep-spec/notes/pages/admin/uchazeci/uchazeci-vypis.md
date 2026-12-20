# Uchazeči – Výpis

- **ID:** `admin/uchazeci/uchazeci-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-vypis
- **Důvěryhodnost:** vysoká – jeden plný screenshot celé obrazovky (`uchazeci-vypis-full.png`) potvrzuje text a ukazuje layout, navigaci i mock data.

## Shrnutí
Výpis všech uchazečů (registrovaných uživatelů z Public), dostupný v administraci v sekci **Uchazeči**. Slouží k vyhledání konkrétního uchazeče, filtrování podle státu, řazení a otevření detailu uchazeče s taby Odpovědi, Uložené nabídky a ActiAgenti.

## Aktéři a oprávnění
- Přihlášený interní administrátor/operátor ActiJobs (Admin → Uchazeči).
- Vidí jméno, datum registrace, e-mail, telefon; může filtrovat podle státu, řadit a otevřít detail uchazeče.
- Žádné akce typu mazání/editace nejsou na obrazovce vidět; oprávnění nejsou v textu specifikována.

## Obrazovky a stavy
**Layout Admin shellu (nový design, obr. 1):**
- Horní lišta: vlevo logo „Logo napis“ (teal), vpravo odkazy **Oznámení** a **Odhlášení** (teal).
- Levá boční navigace (bílá, teal text): Dashboard, Tikety, Inzerenti, **Uchazeči** (aktivní položka = plný teal pruh s bílým tučným textem), Inzerce, Účetnictví, Promo kódy, Nastavení; dole odděleně **Uživatelé**.
- Obsah vpravo na světle šedém pozadí, karty bílé s jemným rámečkem a zaoblenými rohy.

**Stav 1 – Výpis uchazečů (obr. 1):**
- Nahoře karta filtru: label **Stát** tučně, pod ním široký select s ikonou české vlajky a textem **Česká Republika** + šipka dolů; vpravo od selectu čtvercové tlačítko s teal lupou (vyhledat/aplikovat).
- Pod filtrem vpravo nad seznamem malé čtvercové tlačítko s ikonou řazení (A/Z + šipky).
- Seznam v bílé kartě: nahoře prázdný bílý pruh (pravděpodobně prázdné záhlaví/seznam bez popisku), pod ním řádky oddělené linkou. Každý řádek: **jméno příjmení** (teal tučné) + **datum registrace** (vínovo-červené, formát `DD.MM.RRRR`) na prvním řádku; druhý řádek šedě `e-mail, +420 telefon` (v mocku všude `lenka.mala@seznam.cz, +420 789 456 123`).
- Mock řádky (6): František Omáška 06.12.2025, Karel Havránek 08.11.2025, Martin Novák 06.11.2025, Tamara Zajícová 03.12.2025, Karel Lukeš 29.10.2025, Martin Novák 06.11.2025.
- Dole uprostřed stránkování: čtvercové tlačítko vlevo (disabled/šedé, `<`), text **1 / 892**, čtvercové teal tlačítko vpravo (`>`).

**Stav 2 – Detail uchazeče (viz navazující stránky, na tomto screenshotu jen odkaz):** klik na jméno otevře detail s breadcrumbem Výpis - Detail a taby Odpovědi / Uložené nabídky / ActiAgenti (dokumentují stránky `uchazeci-detail-*`, ne tento screenshot).

Prázdný stav (žádní uchazeči), stav bez výsledku filtru a loading nejsou vyobrazeny.

## Uživatelský průběh (kroky)
1. Admin klikne v levém menu na **Uchazeči** → načte se výpis uchazečů, výchozí filtr Stát = Česká Republika, stránka 1/892 (obr. 1).
2. Změna selectu **Stát** → výběr jiné země (možnosti nejsou na screenshotu) → klik na teal tlačítko s lupou → aplikuje filtr a obnoví seznam.
3. Klik na tlačítko řazení (A/Z) → otevře se dialog Řazení (detail na stránce `uchazeci-filtry-a-razeni`).
4. Klik na jméno uchazeče v řádku → otevře se **Detail uchazeče** s tabem Odpovědi (a dalšími taby Uložené nabídky, ActiAgenti).
5. Klik na `<` (neaktivní na str. 1) / `>` → přechod na předchozí/další stránku výpisu; indikátor `1 / 892`.

## Formuláře, pole a tabulky
- **Filtr Stát:** select s vlajkou a názvem země, výchozí `Česká Republika`; potvrzení tlačítkem s lupou.
- **Tlačítko řazení:** ikona A/Z se šipkami, bez textu.
- **Seznam uchazečů:** sloupce/řádky = jméno (teal odkaz), datum registrace (červené), e-mail + telefon (šedé, oddělené čárkou). Žádné checkboxy, žádné akční ikony v řádku.
- **Stránkování:** `<` / `N / M` / `>`; šipky jako čtvercová tlačítka (disabled šedá, aktivní teal).
- Pozn.: dossier zmiňuje „vyhledávání“ – na screenshotu je vidět pouze tlačítko s lupou u filtru Stát a prázdný pruh nad seznamem; samostatné fulltextové pole není čitelně označené.

## Pravidla a validace
- Výchozí filtr státu je Česká Republika.
- Počet záznamů na stránce = 6 (na screenshotu); celkem 892 stránek (mock).
- Řazení a filtrování se ovládá ikonami v seznamu (viz `uchazeci-filtry-a-razeni`).
- Datum registrace formát `DD.MM.RRRR`; telefon formát `+420 789 456 123`.
- Klikací je jméno uchazeče (odkaz na detail), ostatní texty nejsou vizuálně odkazy.

## Navigace a vazby
- Levé menu: Dashboard, Tikety, Inzerenti, **Uchazeči**, Inzerce, Účetnictví, Promo kódy, Nastavení, Uživatelé.
- Horní lišta: Oznámení, Odhlášení.
- Klik na jméno → `admin/uchazeci/uchazeci-detail-odpovedi` (taby Odpovědi / Uložené nabídky / ActiAgenti).
- Ikona řazení → dialog na `uchazeci-filtry-a-razeni`; lupa u Stát → aplikace filtru (na stejné stránce).
- Související dokumenty: `Uchazeči – Filtry a řazení`, `Uchazeči – Detail – Odpovědi`.

## Data a entity
- **Uchazeč (Uživatel):** jméno, příjmení, datum registrace, e-mail, telefon, stát; navázané odpovědi, uložené nabídky, ActiAgenti (hledání).
- **Filtr/řazení:** stát (číselník zemí s vlajkou), kritérium řazení, stránka.
- Data pocházejí z Public (registrace uchazečů na veřejném portálu).

## Obrázky (co na nich skutečně je)
1. **Uchazeči – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/uchazeci-vypis-full.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-vypis-full.png – celá admin obrazovka: levé menu s aktivní položkou Uchazeči, karta filtr Stát (Česká Republika + lupa), ikona řazení, 6 řádků uchazečů se jmény (teal) a datem registrace (červeně), kontakty šedě, stránkování `1 / 892`. Potvrzuje text (filtr Stát, řazení, seznam s datem registrace a kontaktem, stránkování 1/892). Drobně rozšiřuje: přesné rozložení, prázdný pruh nad seznamem, styl stránkování, levé menu.

## Rozpory a otevřené otázky
- Dossier říká „filtr Stát (Česká Republika), vyhledávání, řazení“ – screenshot neukazuje klasické vyhledávací pole, jen lupa jako tlačítko u filtru Stát a prázdný pruh v záhlaví karty seznamu. Není jasné, zda prázdný pruh je vyhledávání, nebo jen prázdná hlavička.
- Nejsou uvedeny možnosti selectu Stát ani chování při změně (zda se aplikuje hned, nebo až lupou).
- Není popsán prázdný stav, loading, chybový stav ani počet položek na stránce (fixed 6?).
- Mock data jsou zjevně syntetická (stejný kontakt u všech řádků, duplicitní Martin Novák).

## Poznámka pro kroková vizualizace
- `Admin – levé menu` → klik **Uchazeči** → `Uchazeči – Výpis (filtr Stát = Česká Republika, str. 1/892)`.
- `Uchazeči – Výpis` → změna selectu Stát → klik lupa → `Uchazeči – Výpis (přefiltrováno)`.
- `Uchazeči – Výpis` → klik ikona řazení → `Dialog Řazení` (viz stránka Filtry a řazení) → výběr → `Uchazeči – Výpis (seřazeno)`.
- `Uchazeči – Výpis` → klik na jméno uchazeče → `Detail uchazeče (tab Odpovědi)` → přepnutí tabů `Uložené nabídky` / `ActiAgenti`.
- `Uchazeči – Výpis (str. 1)` → klik `>` → `str. 2` (a `<` zpět).
- `Uchazeči – Výpis` → Oznámení / Odhlášení / jiná položka menu → příslušná sekce adminu.

## Tooling potřeba v Atrium
- Šablona admin shellu (topbar + levé menu s aktivní položkou + obsah) sdílená mezi stránkami.
- Model seznamu s filtrem (select se státem/vlajkou), řazením (modální dialog), stránkováním a klikacím řádkem na detail.
- Entita Uchazeč + mock seed; vazba na taby detailu (odpovědi, uložené nabídky, ActiAgenti).
- Zachycení prázdného/načítacího stavu jako budoucí doplnění.
