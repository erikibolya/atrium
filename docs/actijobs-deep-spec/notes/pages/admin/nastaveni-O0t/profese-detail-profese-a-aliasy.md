# Profese – Detail profese a aliasy

- **ID:** `admin/nastaveni-O0t/profese-detail-profese-a-aliasy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-detail-profese-a-aliasy
- **Důvěryhodnost:** vysoká – 7 screenshotů (vyplněný i prázdný detail, 5 kroků aliasů) přesně pokrývá text; drobné nejasnosti jsou v otevření dialogu aliasů a významu vazeb.

## Shrnutí
Detail profese zobrazuje překlady názvu (CS/SK/EN), aliasy podle jazyků, zařazení do kategorií a vazby na jiné profese (Specifické vazby – rodič/potomek, Skryté vazby – rodič/potomek). V hlavičce jsou tři ikonová tlačítka: publikace (oko/přepínač), zámek (odznak) a úprava (tužka). Aliasy se spravují vícekrokovým dialogem (výběr jazyka → odrážkové pole → souhrn → potvrzení).

## Aktéři a oprávnění
- Přihlášený admin v `Nastavení → Datové zdroje → Profese`, otevírá se kliknutím na profesi ve výpisu (3. úroveň).
- Může: otevřít editaci názvů (tužka), měnit stav publikace/zámku (oko/zámek), přidávat/odebírat aliasy, přidávat/odebírat zařazení do kategorií, přidávat/odebírat specifické a skryté vazby. Oprávnění blíže neurčena.

## Obrazovky a stavy
**Admin shell (obr. 1, 2):** topbar `Logo napis` vlevo, `Oznámení` a `Odhlášení` vpravo; levé menu Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, aktivní `Nastavení` (teal pruh, bílý text). Breadcrumb `Nastavení · Datové zdroje · Profese · Detail profese` (Nastavení/Datové zdroje/Profese teal odkazy, Detail profese tučně).

**Stav A – Detail profese vyplněná (obr. 1 `inzr-profese-detail-profese-vyplnena.png`):**
- Karta hlavičky: vlevo tučně `Dělník ve výrobě`; vpravo tři tlačítka: oko/přepínač (bílé s teal rámečkem – publikováno), odznak zámku (modrý outline, odemčeno), tužka (plné teal).
- Řádky překladů: `CS` `Dělník ve výrobě`, `SK` `Dělník ve výrobě`, `EN` `Manufacturing Worker` (kód jazyka šedě, hodnota tmavě).
- Sekce `Aliasy` (šedý pruh s ikonou štítku): řádek `CS` s čipy aliasů `Operátor ve výrobě` × a `Manuální pracovník ve výrobě` ×; řádek `EN` s čipem `Production Worker` ×. (SK řádek není, protože nejsou aliasy.)
- Sekce `Zařazení do kategorií` (šedý pruh s ikonou hierarchie, vpravo teal `+`): řádek `Dělníci` (teal tučně) s podtitulem `Řemesla a manuální práce` (šedě), vpravo světle růžové tlačítko s růžovým × (odebrat).
- Samostatná karta `Specifické vazby` (tučný nadpis):
  - šedý pruh s ikonou kroužku a šipky nahoru `Nadřazené (rodič)` + teal `+`; řádek `Dělník` + růžové ×.
  - šedý pruh s ikonou kroužku a šipky dolů `Podřazené (potomek)` + teal `+`; řádky `Dělník v automobilové výrobě`, `Dělník v kožedělné výrobě`, `Dělník v textilní výrobě`, každý s růžovým ×.
- Samostatná karta `Skryté vazby`:
  - šedé pruhy `Nadřazené (rodič)` + teal `+` a `Podřazené (potomek)` + teal `+`; řádek `Dělník v těžebním průmyslu` + růžové × (bez viditelného nadpisu podsekce, řazený pod Podřazené).

**Stav B – Detail profese nevyplněné překlady / default (obr. 2 `inzr-profese-detail-profese-default.png`):**
- Hlavička `Dělník ve výrobě`; tlačítka oko a zámek jsou šedivá (neaktivní/disabled), tužka teal aktivní.
- Překlady: `CS` `Dělník ve výrobě`; `SK` `Nevyplněno` (růžově kurzívou); `EN` `Nevyplněno` (růžově kurzívou).
- `Aliasy` – šedý pruh s teal `+` vpravo, bez řádků.
- `Zařazení do kategorií` – šedý pruh, text i ikona růžově/červeně (zvýrazněno jako chybějící povinné), vpravo teal `+`; bez řádků.
- `Specifické vazby` – pruhy `Nadřazené (rodič)` a `Podřazené (potomek)` s teal `+`, bez řádků.
- `Skryté vazby` – nadpis karty viditelný na spodním okraji (obsah pod okrajem screenshotu).

**Stav C – Dialog Aliasy: výběr jazyka (obr. 3):**
- Hlavička `Aliasy`, podtitul `Dělník ve výrobě` (šedý), X.
- Tři plnoširoké řádky bez ikon: `CS - Čeština`, `SK - Slovenština`, `EN - English`.

**Stav D – Aliasy – prázdný formulář (obr. 4):**
- Hlavička `Aliasy`, podtitul `Dělník ve výrobě`.
- Popisek `Aliasy - Čeština`; velké ohraničené textarea s odrážkovým chováním – v prázdném stavu jediná odrážka `•` (kurzor na začátku).
- Pod polem šedá kurzíva `Každá odrážka je samostatná položka`.
- Patička `Zpět` (bílé, teal text) a `Uložit` (teal).

**Stav E – Aliasy – vyplněný formulář (obr. 5):**
- Hlavička `Aliasy`, podtitul `Dělník` (zkrácený název – rozpor s předchozími okny).
- Textarea: `• Operátor ve výrobě`, `• Manuální pracovník ve výrobě`, `•` (prázdná třetí odrážka).
- Stejná poznámka a tlačítka `Zpět` / `Uložit`.

**Stav F – Aliasy – Souhrn (obr. 6):**
- Hlavička `Aliasy`, podtitul `Souhrn`.
- Text: `Opravdu si přejete k profesi "Dělník" uložit tyto aliasy ?` (mezera před otazníkem); tučně `Operátor ve výrobě, Manuální pracovník ve výrobě`.
- Tlačítka `Zpět` a `Uložit`.

**Stav G – Aliasy – Potvrzení (obr. 7):**
- Hlavička `Aliasy`, podtitul `Potvrzení`.
- Světle teal kruh s teal fajfkou; text `Tyto aliasy by k profesi "Dělník" úspěšně uloženy` (v screenshotu „by“ místo „byly“); tučně oba aliasy.
- Široké teal tlačítko `Ok`.

## Uživatelský průběh (kroky)
1. Ve výpisu (3. úroveň) admin klikne na profesi → otevře se `Detail profese` (stav A nebo B podle vyplnění).
2. Klik na teal `+` v sekci `Aliasy` (způsob otevření není v textu výslovně uveden, ale odpovídá tlačítku `+` v sekci) → `Dialog Aliasy – výběr jazyka` (CS - Čeština / SK - Slovenština / EN - English).
3. Výběr jazyka (ukázka `CS - Čeština`) → formulář `Aliasy - Čeština` s odrážkovým polem (stav D/E).
4. Zadání aliasů po řádcích (každá odrážka = samostatná položka) → klik `Uložit` → dialog `Aliasy – Souhrn` s dotazem a seznamem aliasů.
5. V Souhrnu klik `Uložit` → dialog `Aliasy – Potvrzení` s fajfkou a textem o úspěšném uložení → klik `Ok` → zavření dialogu a návrat do detailu (pravděpodobně s aktualizovanými čipy aliasů; není explicitně vyobrazeno).
6. V kterémkoli kroku `Zpět` → návrat na předchozí krok (Souhrn → formulář → výběr jazyka); X → zavření dialogu.
7. V detailu klik na tužku → dialog `Úprava názvu profese` (viz samostatná stránka); klik na oko/zámek → dialog publikace/odpublikace/zámku (viz samostatná stránka).
8. V detailu klik na teal `+` u `Zařazení do kategorií` → dialog výběru kategorie (viz `Profese – Výběry kategorií a profesí`); klik na `+` u vazeb → dialog výběru profese (pravděpodobně; není samostatně zdokumentováno).
9. Klik na `×` u čipu aliasu / řádku kategorie / vazby → odebrání položky (zda okamžitě, nebo s potvrzením, není doloženo).

## Formuláře, pole a tabulky
- **Hlavička detailu:** název profese; 3 ikonová tlačítka (oko = publikace, zámek, tužka = úprava).
- **Překlady:** `CS`, `SK`, `EN` – hodnota nebo `Nevyplněno` (růžově).
- **Aliasy:** per jazyk (`CS`, `EN`…) čipy s textem a `×`; prázdný stav jen `+`.
- **Zařazení do kategorií:** řádek kategorie (teal název + šedý podtitul) a `×`; prázdný stav `+`.
- **Specifické vazby / Skryté vazby:** podsekce `Nadřazené (rodič)` a `Podřazené (potomek)`, každá s `+`; řádky s názvem profese a `×`.
- **Dialog Aliasy:** výběr jazyka (3 řádky); odrážkové pole (textarea s automatickými odrážkami) s helperem `Každá odrážka je samostatná položka`; Souhrn (text + seznam); Potvrzení (fajfka + text + `Ok`).
- **Tlačítka dialogu:** `Zpět`, `Uložit`, `Ok`, X.

## Pravidla a validace
- Překlady názvu jsou pro CS, SK a EN; nevyplněný překlad je označený `Nevyplněno` (růžově).
- Aliasy se zadávají po jazycích; každá odrážka je samostatný alias.
- Profese lze zařadit do kategorií a navázat na rodiče i potomky, včetně skrytých vazeb.
- Prázdné `Zařazení do kategorií` je v default stavu zvýrazněné růžově (spolu s nevyplněnými SK/EN) = znak „Defaultního stavu“ (viz stránka Publikace, odpublikace a zámek).
- V default stavu jsou tlačítka publikace (oko) a zámku šedivá/neaktivní; úprava zůstává aktivní.
- Validace prázdného odrážkového pole nebo duplicitních aliasů není popsána (v ukázce zůstává prázdnáposlední odrážka, která se zřejmě ignoruje).

## Navigace a vazby
- Vstup: klik na profesi ve `Profese – Výpis a hierarchie` (3. úroveň).
- Tužka → `Profese – Úprava názvu`.
- Oko/zámek → `Profese – Publikace, odpublikace a zámek`.
- `+` u Zařazení → `Profese – Výběry kategorií a profesí` (dialog Kategorie).
- `+` u vazeb → pravděpodobně dialog Profese z `Profese – Výběry kategorií a profesí`; `+` u Aliasů → dialog Aliasy (tato stránka).
- Související: `Profese`, `Profese – Výpis a hierarchie`, `Profese – Publikace, odpublikace a zámek`.

## Data a entity
- **Profese:** název (CS/SK/EN), aliasy (per jazyk: CS `Operátor ve výrobě`, `Manuální pracovník ve výrobě`; EN `Production Worker`), zařazení do kategorií (Dělníci → Řemesla a manuální práce), specifické vazby (rodič `Dělník`; potomci `Dělník v automobilové výrobě`, `Dělník v kožedělné výrobě`, `Dělník v textilní výrobě`), skryté vazby (`Dělník v těžebním průmyslu`), stav publikace/zámku.
- **Kategorie:** Dělníci s podtitulem Řemesla a manuální práce.
- **Skryté texty v podkladech:** „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ – v exportu se nezobrazují (poznámka zadání, na stránce ani screenech nejsou).

## Obrázky (co na nich skutečně je)
1. **Detail profese – vyplněná** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-detail-profese-vyplnena.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-detail-profese-vyplnena.png – admin detail `Dělník ve výrobě` s aktivními tlačítky publikace/zámek/tužka, překlady CS/SK/EN (EN Manufacturing Worker), čipy aliasů CS+EN, zařazením do kategorií Dělníci / Řemesla a manuální práce, Specifickými vazbami (rodič Dělník, 3 potomci) a Skrytými vazbami (Dělník v těžebním průmyslu). Potvrzuje text a přidává přesné barvy/ikony a fakt, že u specifických vazeb lze mít i rodiče.
2. **Detail profese – nevyplněné překlady** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-detail-profese-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-detail-profese-default.png – detail `Dělník ve výrobě` s šedivými (disabled) ikonami publikace a zámku, SK/EN `Nevyplněno` růžově, prázdnými sekcemi Aliasy / Zařazení do kategorií (růžový text) / Specifické vazby se `+` tlačítky. Potvrzuje text; ukazuje barevné zvýraznění nevyplněných částí a disabled stav publikace/zámku.
3. **Aliasy – výběr jazyka** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-aliasy-01-vyber-jazyka-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-aliasy-01-vyber-jazyka-v2.png – modal `Aliasy / Dělník ve výrobě` s možnostmi `CS - Čeština`, `SK - Slovenština`, `EN - English`. Potvrzuje text.
4. **Aliasy – prázdný formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-aliasy-02-prazdny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-aliasy-02-prazdny.png – modal `Aliasy / Dělník ve výrobě`, pole `Aliasy - Čeština` s jedinou odrážkou, helper `Každá odrážka je samostatná položka`, tlačítka `Zpět`/`Uložit`. Potvrzuje text.
5. **Aliasy – vyplněný formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-aliasy-03-vyplneny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-aliasy-03-vyplneny.png – modal `Aliasy / Dělník`, vyplněné odrážky `Operátor ve výrobě`, `Manuální pracovník ve výrobě` + prázdná třetí odrážka. Potvrzuje text; ukazuje zkrácení názvu na `Dělník`.
6. **Aliasy – souhrn** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-aliasy-04-souhrn.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-aliasy-04-souhrn.png – modal `Aliasy / Souhrn` s dotazem `Opravdu si přejete k profesi "Dělník" uložit tyto aliasy ?` a tučným výčtem obou aliasů, tlačítka `Zpět`/`Uložit`. Potvrzuje text.
7. **Aliasy – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-aliasy-05-hotovo-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-aliasy-05-hotovo-v2.png – modal `Aliasy / Potvrzení` s fajfkou, textem `Tyto aliasy by k profesi "Dělník" úspěšně uloženy`, výčtem aliasů a tlačítkem `Ok`. Potvrzuje text (včetně překlepu „by“).

## Rozpory a otevřené otázky
- **Rozpor názvu:** hlavička detailu a první dvě obrazovky aliasů používají `Dělník ve výrobě`, formulář/souhrn/potvrzení používají `Dělník`.
- **Překlep v potvrzení:** `Tyto aliasy by k profesi "Dělník" úspěšně uloženy` (chybí „ly“ ve slově „byly“).
- Text zmiňuje skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech – na žádném obrázku nejsou; v exportu se nezobrazují.
- Není zdokumentováno, jak přesně se dialog aliasů otevírá (tlačítko `+` v sekci Aliasy na screenshotu vyplněného detailu není vidět – je vidět jen u prázdného stavu; u vyplněného jsou tam čipy, takže `+` pravděpodobně mizí nebo je jinde).
- Není vysvětlen rozdíl mezi `Specifické vazby` a `Skryté vazby` (business význam, kde se skryté vazby používají).
- Není vyobrazen dialog pro přidání vazeb (rodič/potomek) ani důsledek odebrání `×` (okamžité vs. s potvrzením).
- Není popsáno, zda lze aliasy zadat i pro SK (v ukázce chybí) a jak se řeší duplicity.
- Chybí chování při neuložení / chybové hlášky.

## Poznámka pro krokovou vizualizaci
- `Výpis profesí (3. úroveň)` → klik `Asistent manažera` / profese → `Detail profese (vyplněná)` nebo `Detail profese (default – nevyplněné překlady)`.
- `Detail profese` → klik `+` u Aliasů → `Aliasy – výběr jazyka` → klik `CS - Čeština` → `Aliasy – formulář (prázdný/vyplněný)`.
- `Aliasy – formulář` → zadání odrážek → `Uložit` → `Aliasy – Souhrn` → `Uložit` → `Aliasy – Potvrzení` → `Ok` → `Detail profese (aktualizované čipy)`.
- `Aliasy – Souhrn` → `Zpět` → `Aliasy – formulář`; `Detail` → `×` u čipu → odebrání aliasu.
- `Detail profese` → klik tužka → `Úprava názvu profese`; klik oko/zámek → `Publikace/Odpublikace/Zámek` dialog.
- `Detail profese` → `+` u Zařazení do kategorií → `Výběr kategorie`; `+` u vazeb → `Výběr profese`.

## Tooling potřeba v Atrium
- Detailová karta entity se sekcemi: překlady, čipy aliasů, zařazení, vazby (rodič/potomek, specifické/skryté).
- Ikony stavů publikace/zámku v hlavičce (disabled/enabled varianty) a jejich napojení na stavový automat.
- Vícekrokový modal wizard (výběr jazyka → bullet textarea → souhrn → success) se společnými tlačítky Zpět/Uložit/Ok.
- Bullet textarea chování (každý řádek = položka, prázdné řádky se ignorují).
- Čipy s `×`, `+` tlačítka v sekcích, růžové zvýraznění nevyplněných/povinných částí.
- Model vazeb profese (rodič, potomek, skrytá vazba) a kategorií.
