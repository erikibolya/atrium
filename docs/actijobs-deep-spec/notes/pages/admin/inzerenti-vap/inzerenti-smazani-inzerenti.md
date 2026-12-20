# Inzerenti – Smazaní inzerenti

- **ID:** `admin/inzerenti-vap/inzerenti-smazani-inzerenti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-smazani-inzerenti
- **Důvěryhodnost:** střední – seznam i dialog jsou doložené dvěma screenshoty, ale dialog „Důvod smazání“ obsahuje zjevně špatný text (text odpovědního formuláře pro uchazeče, ne důvod smazání účtu) – to přiznává i dossier. Dále chybí důkaz ručního definitivního odstranění administrátorem.

## Shrnutí
Seznam inzerentů označených ke smazání (řádné „koš“), otevíraný z výpisu kliknutím na růžovo-červený pruh „Smazaní inzerenti“. Inzerent zůstává v seznamu omezenou dobu (v mockupu 8 a 10 dní), poté se maže definitivně; odstranit ho lze ručně administrátorem nebo automaticky po uplynutí lhůty. Karta rozlišuje, zda účet smazal sám uživatel, nebo administrátor; u administrátorského smazání lze otevřít dialog s důvody.

## Aktéři a oprávnění
- **Přihlášený administrátor** – vidí seznam smazaných, může otevřít dialog důvodů (u admin-smazání), případně ručně odstranit (text).
- **Smazaný inzerent** – jeho účet je v seznamu, nese označení, kdo ho smazal.
- **Nepřihlášený** – bez přístupu (admin sekce).

## Obrazovky a stavy
**1. Seznam smazaných inzerentů (obr. 1, celá stránka):**
- Admin shell: top bar „Logo napis / Oznámení / Odhlášení“; levé menu Dashboard, Tikety, Inzerenti (aktivní teal), Inzerce, Promo kódy, Editace položek, Nastavení.
- Breadcrumb nad obsahem: „Firmy · Smazaní inzerenti“ (Firmy je teal odkaz; pozor: v rozporu s levým menu „Inzerenti“).
- Panel „Hledání“: bílá karta, input s lupou a placeholderem „Firma, profil, ičo“ (bez tlačítka Hromadné akce).
- Počet: „3 firmy“.
- Bílá karta se 3 řádky (karty) inzerentů; každá obsahuje: teal název, „IČO …, DIČ …“, vpravo chip „Ověřeno“ (tyrkysový) + datum `16.12.2023`, a pod tím **červený pruh** s ikonou koše:
  - `Robex s.r.o.` – IČO 45273634, DIČ CZ45273634 – pruh: „**Inzerent byl smazán 10.03.2024**“ / „Zbývá **8 dní** do definitivního smazání“ (varianta smazání samotným inzerentem – bez odkazu na důvody).
  - `Halemann a.s.` – IČO 65273656, DIČ CZ65273656 – pruh: „**Inzerent byl smazán adminem 10.03.2024**“ / „Důvody smazání  naleznete zde“ (teal odkaz „naleznete zde“) / „Zbývá **8 dní** do definitivního smazání“.
  - `Halemann a.s.` – IČO 65273656, DIČ CZ65273656 – pruh: „**Inzerent byl smazán adminem 08.03.2024**“ / „Důvody smazání  naleznete zde“ / „Zbývá **10 dní** do definitivního smazání“.
- Žádné stránkování na screenshotu (jen 3 firmy).

**2. Dialog Důvod smazání (obr. 2):**
- Bílý modal bez okolní stránky, titulek „Důvod smazání“, vpravo nahoře teal kruhové X.
- Tělo: odstavec textu (v mockupu): „V případě zájmu nás prosím kontaktujte prostřednictvím odpovědního formuláře. Životopis prosím zasílej v anglickém nebo německém jazyce a upřesni prosím, o jakou pozici máš zájem. V případě zájmu Vám rádi poskytneme bližší informace k Vámi zvolené pracovní pozici.“
- Dole široké bílé tlačítko „Zavřít“ (teal text).
- Text je zjevně placeholder omylem použitý z odpovědního formuláře uchazeče, nikoli skutečný důvod smazání účtu.

## Uživatelský průběh (kroky)
1. Admin na výpisu inzerentů klikne na pruh „Smazaní inzerenti“ → otevře se „Inzerenti – Smazaní inzerenti“ (seznam, breadcrumb „Firmy · Smazaní inzerenti“) (obr. 1).
2. Admin může filtrovat pomocí pole „Hledání“ (placeholder „Firma, profil, ičo“) – chování (live/modal) není na této stránce popsáno; screenshot ukazuje jen statický panel.
3. U karty smazané adminem admin klikne na odkaz „naleznete zde“ v červeném pruhu → otevře se dialog „Důvod smazání“ s textem a tlačítkem „Zavřít“ (obr. 2).
4. Admin klikne „Zavřít“ (nebo X) → dialog se zavře, zpět na seznam.
5. Automaticky / ručně administrátorem po uplynutí lhůty (8/10 dní) → inzerent se smaže definitivně (vizuál potvrzení ani akce „smazat natrvalo“ není doložen).
6. U karty smazané samotným inzerentem pruh neobsahuje odkaz na důvody → dialog nelze otevřít.

## Formuláře, pole a tabulky
- **Hledání:** jedno pole „Firma, profil, ičo“ v panelu Hledání (bez tlačítka).
- **Počet:** „3 firmy“.
- **Karta inzerenta:** název, IČO/DIČ, štítek stavu („Ověřeno“), datum, červený pruh s textem o smazání (kdo smazal + datum) a optionally odkazem „Důvody smazání naleznete zde“ a textem „Zbývá N dní do definitivního smazání“.
- **Dialog Důvod smazání:** titulek, textový odstavec, tlačítko Zavřít, X.

## Pravidla a validace
- Smazaný inzerent zůstává v seznamu po omezenou dobu (v mockupu 8 a 10 dní), poté se maže definitivně.
- Odstranění lze provést ručně administrátorem nebo automaticky po uplynutí lhůty.
- Dialog s důvodem se otevírá z odkazu v červeném pruhu (jen varianta „smazán adminem“).
- Rozlišení původce: „Inzerent byl smazán“ (sám uživatel) vs „Inzerent byl smazán adminem“ (administrátor; má odkaz na důvody).
- Smazaní inzerenti se nezobrazují v běžném výpisu (viz Inzerenti – Výpis).

## Navigace a vazby
- Otevírá se z **Inzerenti – Výpis** kliknutím na pruh „Smazaní inzerenti“.
- Související: **Inzerenti – Výpis**, **Inzerenti – Blokovaní inzerenti**; karta inzerenta pravděpodobně vede na detail (Smazaný stav – viz Detail inzerenta – Stavy), na této stránce to není explicitně popsáno.
- Dialog Důvod smazání → Zavřít/X → zpět na seznam.

## Data a entity
- **Inzerent:** název (Robex s.r.o., Halemann a.s.), IČO, DIČ, štítek stavu, datum.
- **Smazání:** kdo smazal (inzerent vs admin), datum smazání (10.03.2024, 08.03.2024), zbývající počet dní do definitivního smazání (8, 10), důvody smazání (text – v mockupu chybný).
- **Lhůta:** doba do definitivního smazání (v mockupu 8/10 dní; přesná délka lhůty není určena).

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Inzerenti – smazaní inzerenti** – `inzr-smazani.png` – celá admin stránka: breadcrumb „Firmy · Smazaní inzerenti“, panel Hledání s placeholderem „Firma, profil, ičo“, „3 firmy“, tři karty (Robex s.r.o. – „Inzerent byl smazán 10.03.2024“, zbývá 8 dní; Halemann a.s. – „Inzerent byl smazán adminem 10.03.2024“, odkaz „Důvody smazání naleznete zde“, zbývá 8 dní; Halemann a.s. – „Inzerent byl smazán adminem 08.03.2024“, odkaz, zbývá 10 dní), všechny s chipem Ověřeno a datem 16.12.2023. Potvrzuje text (3 firmy, rozlišení self vs admin, odkaz jen u admina, 8/10 dní). Není na něm vidět ruční odstranění administrátorem ani definitivní smazání, ani stránkování.
2. **Inzerenti – důvod smazání** – `inzr-smazani-duvod.png` – dialog „Důvod smazání“ s teal X, textem „V případě zájmu nás prosím kontaktujte prostřednictvím odpovědního formuláře. Životopis prosím zasílej v anglickém nebo německém jazyce a upřesni prosím, o jakou pozici máš zájem…“ a tlačítkem „Zavřít“. **Rozchází se** s účelem dialogu – text je z odpovědního formuláře uchazeče, ne důvod smazání účtu (dossier to výslovně označuje jako nález).

## Rozpory a otevřené otázky
- **Obsah dialogu Důvod smazání je chybný** (text odpovědního formuláře místo důvodu smazání účtu) – přiznáno v textu stránky; stejný text je i v dialogu „Důvod blokace“ na stránce Blokovaní inzerenti.
- **Breadcrumb „Firmy · Smazaní inzerenti“** vs levé menu „Inzerenti“ a název stránky „Inzerenti – Smazaní inzerenti“ – terminologický nesoulad (Firmy vs Inzerenti).
- **Terminologie:** titulek stránky/pruhu „Smazaní inzerenti“, v kódu/UI text „Inzerent byl smazán adminem“, počet „3 firmy“ – míchání firma/inzerent.
- **Chybí obraz ručního odstranění administrátorem** i potvrzení „definitivně smazáno“; není jasné, jak dlouhá je lhůta (jen mockup hodnoty 8 a 10 dní) ani jak se počítá.
- **„Ověřeno“ chip u smazaného inzerenta** – stav ověření zůstává zobrazený; není vysvětleno, zda je to historický stav, nebo jen mockup.
- **Chování pole Hledání** na této stránce (live filtr vs modal) není popsáno; chybí prázdný stav (0 firem), stránkování.
- Odkaz na důvody je pouze textový odkaz „naleznete zde“; chybí, zda je klikatelný na celou kartu.

## Poznámka pro krokovou vizualizaci
- `Inzerenti – Výpis` → klik pruh `Smazaní inzerenti (25)` → `Seznam smazaných inzerentů (breadcrumb Firmy · Smazaní inzerenti, Hledání, 3 firmy)`.
- Karta inzerenta – dvě varianty pruhu: `Smazán samotným inzerentem` (bez odkazu, jen datum + zbývající dny) vs `Smazán adminem` (datum + odkaz „Důvody smazání naleznete zde“ + zbývající dny).
- `Karta (smazán adminem)` → klik `naleznete zde` → `Dialog Důvod smazání` → `Zavřít` / `X` → zpět `Seznam`.
- `Automatická lhůta (8/10 dní)` → `Definitivní smazání` (uzel bez mockupu, označit jako neurčené).
- Volitelná hrana: `Karta inzerenta` → `Detail inzerenta [Smazaný]` (viz stránka Stavy).

## Tooling potřeba v Atrium
- Seznamová šablona s breadcrumbem, panelem Hledání a počtem záznamů.
- Karta entity s barevným stavovým pruhem (červený pro smazání), vnořeným odkazem a odpočtem „Zbývá N dní“.
- Dialog s dlouhým textem a tlačítkem Zavřít; rozlišení variant pruhu (self vs admin) a odkaz jen v admin variantě.
- Model odloženého mazání (lhůta, automatický vs ruční purge) jako stav entity.
