# Modální okno filtrů

- **ID:** `business/odpovedi-8NE/modalni-okno-filtru`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okno-filtru
- **Důvěryhodnost:** střední (6 screenshotů přesně ukazuje záložky, vyhledávání, řádky i termíny inzerce; textové popisky obrázků 3 a 5 jsou nepřesné/prohozené a liší se i názvy firem)

## Shrnutí
Modální okno `Filtry` pro výpis odpovědí. Umožňuje vybrat hodnotu filtru z kategorií `Nabídka`, `Kontaktní osoba`, `Inzertní profil` a `Firma`; každá kategorie má dole vyhledávací pole a seznam hodnot. Z nabídky lze navíc otevřít výběr `Termín inzerce` (historie inzerce konkrétní nabídky). Filtry mohou být v některých situacích disabled (např. účet bez oprávnění vidět odpovědi všech uživatelů).

## Aktéři a oprávnění
- Přihlášený Business uživatel na stránce `Odpovědi` (výpis), který filtruje odpovědi.
- Některé záložky/ Filtry mohou být disabled (v obr. 4 je `Kontaktní osoba` zašedlá), např. pokud účet nemá oprávnění vidět odpovědi všech uživatelů.
- Akce jsou jen výběrové (read-only seznam hodnot); samotný výběr hodnoty přebírá výpis odpovědí.

## Obrazovky a stavy
Společná kostra modalu (obr. 1–5):
- Tmavě šedé poloprůhledné pozadí, bílá karta se zaoblenými rohy.
- Hlavička: vlevo tučně `Filtry`, vpravo teal kruh s bílým X.
- Řada záložek kategorií (bílé pilulky s rámem, aktivní má teal rámeček): `Nabídka`, `Kontaktní osoba`, `Inzertní profil`, `Firma`.
- Pod záložkami vyhledávací input s ikonou lupy a placeholderem `Název nabídky` (placeholder je stejný na všech záložkách, i když nejde o nabídku).
- Seznam hodnot: řádky oddělené linkou, první řádek tučně/černě (název), druhý řádek menší šedý (podtitul: místo / telefon+email / IČO / firma).

Stavy:
1. **Záložka Nabídka** (obr. 1 `QzRimage.png`): 8 řádků `Provozní v hotelové restauraci` / `Ferencova 156/48, Jihlava`. Potvrzuje seznam nabídek.
2. **Záložka Kontaktní osoba** (obr. 2 `1KHimage.png`): 8 řádků `František Novák` / `+420 731 250 269, novak@superforma.cz`. Potvrzuje kontaktní osoby s e-mailem a telefonem.
3. **Záložka Firma** (obr. 3 `DtUimage.png`): 2 řádky – `Amrest a.s.` / `IČO 26476215` a `Americké restaurace a.s.` / `IČO 854732615`. Text uvádí „AmRest a.s., AmRest Restaurace a.s.“ – názvy se liší.
4. **Záložka Nabídka – varianta s disabled záložkou** (obr. 4 `iWRimage.png`): aktivní `Nabídka`, záložka `Kontaktní osoba` je šedá/disabled (neklikatelná), ostatní aktivní; seznam nabídek stejný jako obr. 1. Potvrzuje pravidlo o nedostupných filtrech.
5. **Záložka Inzertní profil** (obr. 5 `wh6image.png`): 3 řádky – `Pizza Hut` / `Amrest s.r.o.`, `KFC` / `Americké restaurace a.s.`, `Burger King` / `Amrest s.r.o.`. Text tento obrázek popisuje jako „seznam firem (Pizza Hut, KFC, Burger King, AmRest)“ – ve skutečnosti jde o záložku Inzertní profil s názvem profilu a firmou.
6. **Termín inzerce** (obr. 6 `eQYimage.png`): samostatný menší modál `Termín inzerce` (bílá karta, X vpravo nahoře), seznam 3 řádků s barevnou tečkou vlevo:
   - zelená/teal tečka: `od 25.11.2018 07:42` / `Amrest s.r.o., František Hlavatý`
   - červená tečka: `od 13.08.2018 09:31 - do 13.09.2018 09:31` / `Amrest s.r.o., František Hlavatý`
   - červená tečka: `od 02.03.2018 07:11 - do 02.03.2018 07:11` / `Amrest s.r.o., František Hlavatý`

## Uživatelský průběh (kroky)
1. Uživatel ve výpisu odpovědí otevře filtr (select / modální okno `Filtry`) → zobrazí se modál `Filtry` se záložkou `Nabídka`.
2. Přepnutí záložky (`Nabídka` / `Kontaktní osoba` / `Inzertní profil` / `Firma`) → seznam hodnot se změní; vyhledávací pole zůstává s placeholderem `Název nabídky`.
3. Zadání textu do vyhledávání → filtruje seznam hodnot (vyhledávání podle názvu).
4. Klik na řádek hodnoty → vybere filtr a zavře modál / promítne se do výpisu odpovědí (viz Výpis – filtry Nabídka / Kontaktní osoba / Firma / Inzertní profil).
5. Větev Nabídka: po výběru nabídky se na výpisu zpřístupní `Termín inzerce` → výběr termínu (historie inzerce dané nabídky) → filtr výpisu.
6. Zavření X → zavře modál bez změny.
7. Disabled větev: pokud účet nemá oprávnění vidět odpovědi všech uživatelů, některá záložka (např. `Kontaktní osoba`) je disabled a nelze ji vybrat.

## Formuláře, pole a tabulky
- Záložky: `Nabídka`, `Kontaktní osoba`, `Inzertní profil`, `Firma` (aktivní teal rám; disabled šedá).
- Vyhledávací input: ikona lupy, placeholder `Název nabídky`.
- Seznam hodnot (řádky): primární text + sekundární šedý text (místo, telefon + e-mail, IČO, název firmy).
- Modál `Termín inzerce`: řádky s barevným indikátorem (teal/červená tečka), text `od DD.MM.RRRR HH:MM` nebo `od … - do …`, podtitulek `firma, kontaktní osoba`.

## Pravidla a validace
- Filtry mohou být disabled, např. pokud účet nemá oprávnění vidět odpovědi všech uživatelů (obr. 4 – disabled `Kontaktní osoba`).
- Termín inzerce lze vybrat jen u konkrétní nabídky – filtruje se podle historie inzerce, ne podle aktuálního stavu (poznámka pro vývoj).
- Termíny mají stav barevnou tečkou (teal = aktuální/aktivní `od …`, červená = ukončené `od … - do …`; význam není v textu výslovně popsán, ale odpovídá to aktivní vs. ukončené inzerci).
- Vyhledávání filtruje hodnoty v aktivní záložce podle názvu.

## Navigace a vazby
- `Výpis odpovědí` (Související; po výběru hodnoty se vrací na výpis s filtrem).
- Na výpisu dále `Náhled nabídky`, `Termín inzerce` (jen u Nabídky), `Modální okna zpracování uchazeče`.
- Modály `Termín inzerce` je vnořený/další krok po výběru nabídky.

## Data a entity
- Nabídka: název pozice, místo (`Ferencova 156/48, Jihlava`).
- Kontaktní osoba: jméno (`František Novák`), telefon (`+420 731 250 269`), e-mail (`novak@superforma.cz`).
- Firma: název, IČO (`Amrest a.s.` / `26476215`, `Americké restaurace a.s.` / `854732615`).
- Inzertní profil: název (`Pizza Hut`, `KFC`, `Burger King`), mateřská firma (`Amrest s.r.o.`, `Americké restaurace a.s.`).
- Termín inzerce: časové rozmezí (`od`/`do`), firma a kontaktní osoba, stav (barevná tečka).

## Obrázky (co na nich skutečně je)
1. **Filtry – nabídka** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/QzRimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/QzRimage.png
   Modal `Filtry`, aktivní `Nabídka`, search `Název nabídky`, 8× `Provozní v hotelové restauraci / Ferencova 156/48, Jihlava`. Potvrzuje vzhled a seznam nabídek.
2. **Filtry – kontaktní osoba** – `…/2026-11/scaled-1680-/1KHimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1KHimage.png
   Aktivní `Kontaktní osoba`, 8× `František Novák / +420 731 250 269, novak@superforma.cz`; search placeholder stále `Název nabídky`. Potvrzuje.
3. **Filtry – firma** – `…/2026-11/scaled-1680-/DtUimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/DtUimage.png
   Aktivní `Firma`, `Amrest a.s. / IČO 26476215` a `Americké restaurace a.s. / IČO 854732615`. Rozchází se s textem (ten uvádí AmRest a.s., AmRest Restaurace a.s.).
4. **Filtry – varianta** – `…/2026-11/scaled-1680-/iWRimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/iWRimage.png
   Aktivní `Nabídka`, `Kontaktní osoba` šedá/disabled, seznam nabídek. Potvrzuje pravidlo o disabled filtrech.
5. **Filtry – firmy** – `…/2026-11/scaled-1680-/wh6image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wh6image.png
   Ve skutečnosti aktivní záložka `Inzertní profil`: `Pizza Hut / Amrest s.r.o.`, `KFC / Americké restaurace a.s.`, `Burger King / Amrest s.r.o.`. Text ji mylně popisuje jako seznam firem.
6. **Termín inzerce** – `…/2026-11/scaled-1680-/eQYimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/eQYimage.png
   Modal `Termín inzerce`: teal tečka `od 25.11.2018 07:42`, červená `od 13.08.2018 09:31 - do 13.09.2018 09:31`, červená `od 02.03.2018 07:11 - do 02.03.2018 07:11`, všechny `Amrest s.r.o., František Hlavatý`. Potvrzuje termíny s datovým rozsahem a stavem.

## Rozpory a otevřené otázky
- Text k obr. 3 uvádí firmy „AmRest a.s., AmRest Restaurace a.s.“; screenshot `DtUimage.png` má `Amrest a.s.` a `Americké restaurace a.s.`.
- Text k obr. 5 uvádí „seznam firem (Pizza Hut, KFC, Burger King, AmRest)“; screenshot `wh6image.png` je záložka `Inzertní profil` s dvojicemi profil / firma (`Amrest s.r.o.` vs `Americké restaurace a.s.`).
- Text k obr. 1 uvádí příklad „Pizza Hut…“ v seznamu nabídek; screenshot nabídky má jen `Provozní v hotelové restauraci` (Pizza Hut je firma, ne název nabídky).
- Text k obr. 4 popisuje jen jako „jiná varianta seznamu nabídek“; ve skutečnosti jde o variantu s disabled záložkou `Kontaktní osoba`.
- Placeholder `Název nabídky` zůstává i na záložkách Kontaktní osoba / Inzertní profil / Firma – pravděpodobná UI nekonzistence.
- Význam barevných teček u Termínu inzerce není v textu vysvětlen (teal vs červená).
- Vztah mezi `Amrest s.r.o.` (inzertní profil) a `Amrest a.s.` (firma) není v ukázkách vysvětlen – demo data nejsou konzistentní.

## Poznámka pro krokovou vizualizaci
- `Výpis odpovědí → otevřít Filtry → Modál Filtry`.
- `Modál Filtry → přepnutí záložky Nabídka / Kontaktní osoba / Inzertní profil / Firma → seznam hodnot → vyhledávání → výběr hodnoty → zavření modalu → filtrovaný Výpis`.
- `Modál Filtry (disabled Kontaktní osoba) → nelze vybrat`.
- `Výpis (filtr Nabídka) → Termín inzerce → modál Termín inzerce → výběr termínu → filtrovaný Výpis`.

## Tooling potřeba v Atrium
- Modál se záložkami, vyhledávacím inputem a seznamem hodnot (primární/sekundární řádek).
- Disabled stav záložek vázaný na oprávnění účtu.
- Vnořený modál Termín inzerce s časovými rozsahy a stavovým indikátorem.
- Přenos vybrané hodnoty zpět do filtrační lišty výpisu (selected state + možnost odebrat X).
