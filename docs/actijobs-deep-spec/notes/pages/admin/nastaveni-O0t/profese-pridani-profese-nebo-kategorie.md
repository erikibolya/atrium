# Profese – Přidání profese nebo kategorie

- **ID:** `admin/nastaveni-O0t/profese-pridani-profese-nebo-kategorie`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/profese-pridani-profese-nebo-kategorie
- **Důvěryhodnost:** vysoká – 9 screenshotů pokrývá menu, oba formuláře (prázdný/vyplněný), potvrzení i výsledek; text přesně sedí (včetně poznámky o mezeře před otazníkem).

## Shrnutí
Vícekrokový dialog pro hromadné přidání profesí nebo kategorií z výpisu tlačítkem `+ Přidat položku` (nebo ikonou `+` v drobečkové navigaci). Nejdřív menu `Přidat položky` (Profese / Kategorie), pak odrážkový formulář (každá odrážka = samostatná položka), potvrzení s výčtem a výsledkové okno. Profese se přidávají pod aktuálně otevřenou kategorii, kategorie vždy jako hlavní kategorie.

## Aktéři a oprávnění
- Přihlášený admin v `Nastavení → Datové zdroje → Profese`.
- Může přidat jednu nebo více profesí pod aktuální kategorii, nebo jednu/více kategorií jako hlavní kategorie. Oprávnění blíže neurčena.

## Obrazovky a stavy
**Stav 1 – Menu Přidat položky (obr. 1 `inzr-profese-pridani-menu.png`):**
- Modal `Přidat položky` + X; dva plnoširoké řádky oddělené linkou: ikona osoby + `Profese`, ikona složky + `Kategorie`.

**Stav 2 – Přidat profesi – prázdný formulář (obr. 2):**
- Hlavička `Přidat profesi`, podtitul `Pod: Asistenti a sekretáři ve firmách` (šedý), X.
- Label `Profese`; velké ohraničené pole s odrážkovým chováním (jedna prázdná odrážka `•`).
- Šedá kurzíva `Každá odrážka je samostatná profese`.
- Patička `Zpět` (bílé) a `Pokračovat` (teal).

**Stav 3 – Přidat profesi – vyplněno (obr. 3):**
- Stejné okno; v poli `• Asistent primáře` a prázdná druhá odrážka `•`.

**Stav 4 – Přidat profesi – potvrzení (obr. 4):**
- Hlavička `Přidat profesi` (bez podtitulu), X.
- Text `Opravdu si přejete přidat tyto profese pod "Asistenti a sekretáři ve firmách" ?` (podle poznámky mezera před otazníkem; na obrázku „...firmách" ?“).
- Tučně `Asistent primáře`.
- Patička `Zpět` / `Uložit`.

**Stav 5 – Přidat profesi – hotovo (obr. 5):**
- Hlavička `Přidat profesi` + X; fajfka v kruhu.
- Text `Tato profese byla úspěšně přidána pod kategorii "Asistenti a sekretáři ve firmách"` (na 2 řádky), tučně `Asistent primáře`.
- Široké teal `Ok`.

**Stav 6 – Přidat kategorii – prázdný formulář (obr. 6):**
- Hlavička `Přidat kategorii`, podtitul `Jako hlavní kategorii`, X.
- Label `Kategorie`, odrážkové pole (prázdná odrážka), kurzíva `Každá odrážka je samostatná kategorie`.
- Patička `Zpět` / `Pokračovat`.

**Stav 7 – Přidat kategorii – vyplněno (obr. 7):**
- Odrážky `Logistika`, `Školství a vzdělání`, plus prázdná třetí odrážka.

**Stav 8 – Přidat kategorii – potvrzení (obr. 8):**
- Hlavička `Přidat kategorii` + X.
- Text `Opravdu si přejete přidat tyto kategorie jako hlavní kategorie ?`, tučně `Logistika, Školství a vzdělání`.
- Patička `Zpět` / `Uložit`.

**Stav 9 – Přidat kategorii – hotovo (obr. 9):**
- Hlavička `Přidat kategorii` + X; fajfka v kruhu.
- Text `Tyto kategorie byly úspěšně přidány jako hlavní kategorie`, tučně `Logistika, Školství a vzdělání`.
- Široké teal `Ok`.

## Uživatelský průběh (kroky)
1. Ve výpisu admin klikne na `+ Přidat položku` (1. úroveň / prázdný stav) nebo na teal `+` v drobečkové řadě (2./3. úroveň) → otevře se `Přidat položky` (Profese / Kategorie).
2. Volba `Profese` → dialog `Přidat profesi` s podtitulem `Pod: <aktuální kategorie>` (v ukázce `Asistenti a sekretáři ve firmách`).
3. Admin zadá profese po odrážkách (každá odrážka samostatná profese, ukázka `Asistent primáře`) → klik `Pokračovat` → potvrzení s dotazem a výčtem profesí.
4. V potvrzení `Uložit` → výsledek `Tato profese byla úspěšně přidána pod kategorii "…"` + seznam → `Ok` → návrat do výpisu (pravděpodobně aktualizovaného o nové profese).
5. V potvrzení `Zpět` → zpět na formulář (data zůstanou); X → zavření dialogu.
6. Volba `Kategorie` → dialog `Přidat kategorii` s podtitulem `Jako hlavní kategorii`; odrážky (ukázka `Logistika`, `Školství a vzdělání`) → `Pokračovat` → potvrzení `Opravdu si přejete přidat tyto kategorie jako hlavní kategorie ?` → `Uložit` → výsledek `Tyto kategorie byly úspěšně přidány jako hlavní kategorie` + seznam → `Ok`.
7. Chybové/validační stavy (prázdné pole, samé prázdné odrážky, duplicity) nejsou vyobrazeny.

## Formuláře, pole a tabulky
- **Menu `Přidat položky`:** `Profese` (ikona osoby), `Kategorie` (ikona složky).
- **Formulář `Přidat profesi`:** podtitul `Pod: <kategorie>`, pole `Profese` (odrážkový textarea), helper `Každá odrážka je samostatná profese`, tlačítka `Zpět`, `Pokračovat`.
- **Formulář `Přidat kategorii`:** podtitul `Jako hlavní kategorii`, pole `Kategorie`, helper `Každá odrážka je samostatná kategorie`, tlačítka `Zpět`, `Pokračovat`.
- **Potvrzení:** text s otázkou (mezera před `?`), tučný výčet položek oddělený čárkou, tlačítka `Zpět`, `Uložit`.
- **Výsledek:** fajfka, věta o úspěchu, tučný výčet, tlačítko `Ok`.

## Pravidla a validace
- Každá odrážka v poli znamená samostatnou profesi nebo kategorii (hromadné přidání).
- Profese se přidávají pod aktuálně otevřenou kategorii.
- Kategorie se přidávají jako hlavní kategorie.
- Před uložením se vždy zobrazí potvrzení s výčtem položek.
- Názvy se v tomto kroku zadávají v jednom jazyce (pravděpodobně CS); překlady SK/EN se doplňují až v detailu (`Nevyplněno`) – odvozeno z detailu, zde výslovně neuvedeno.
- Poznámky: tlačítko ve výpisu `Přidat položku`, dialog `Přidat položky`, formuláře `Přidat profesi` a `Přidat kategorii`; v potvrzení je mezera před otazníkem; texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ se vyskytují v podkladech, ale v exportu se nezobrazují.

## Navigace a vazby
- Vstup: `Profese – Výpis a hierarchie` – tlačítko `+ Přidat položku` nebo `+` v drobečkové navigaci.
- Po `Ok` → návrat do výpisu (`Profese – Výpis a hierarchie`), pravděpodobně na aktuální úroveň.
- Související: `Profese`, `Profese – Výpis a hierarchie`, `Profese – Detail profese a aliasy`, `Profese – Detail kategorie`.

## Data a entity
- **Nová profese:** název (`Asistent primáře`), nadřazená kategorie (`Asistenti a sekretáři ve firmách`), stav (pravděpodobně default/nepublikováno, nevyplněné překlady – odvozeno).
- **Nová kategorie:** název (`Logistika`, `Školství a vzdělání`), příznak hlavní kategorie.
- **Dialog/menu:** `Přidat položky` (Profese/Kategorie).

## Obrázky (co na nich skutečně je)
1. **Přidat položky – menu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-profese-pridani-menu.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-menu.png – modal `Přidat položky` s řádky `Profese` (osoba) a `Kategorie` (složka), X. Potvrzuje text.
2. **Přidat profesi – prázdný formulář** – `.../2026-12/inzr-profese-pridani-profese-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-profese-01.png – `Přidat profesi / Pod: Asistenti a sekretáři ve firmách`, prázdné odrážkové pole, helper, `Zpět`/`Pokračovat`. Potvrzuje text.
3. **Přidat profesi – vyplněno** – `.../2026-12/inzr-profese-pridani-profese-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-profese-02.png – odrážka `Asistent primáře` + prázdná odrážka. Potvrzuje text.
4. **Přidat profesi – potvrzení** – `.../2026-12/inzr-profese-pridani-profese-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-profese-03.png – dialog `Přidat profesi` s dotazem `Opravdu si přejete přidat tyto profese pod "Asistenti a sekretáři ve firmách" ?`, tučně `Asistent primáře`, `Zpět`/`Uložit`. Potvrzuje text.
5. **Přidat profesi – hotovo** – `.../2026-12/inzr-profese-pridani-profese-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-profese-04.png – fajfka, `Tato profese byla úspěšně přidána pod kategorii "Asistenti a sekretáři ve firmách"`, `Asistent primáře`, `Ok`. Potvrzuje text.
6. **Přidat kategorii – prázdný formulář** – `.../2026-12/inzr-profese-pridani-kategorie-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-kategorie-01.png – `Přidat kategorii / Jako hlavní kategorii`, prázdné odrážkové pole, helper, `Zpět`/`Pokračovat`. Potvrzuje text.
7. **Přidat kategorii – vyplněno** – `.../2026-12/inzr-profese-pridani-kategorie-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-kategorie-02.png – odrážky `Logistika`, `Školství a vzdělání` + prázdná odrážka. Potvrzuje text.
8. **Přidat kategorii – potvrzení** – `.../2026-12/inzr-profese-pridani-kategorie-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-kategorie-03.png – dotaz `Opravdu si přejete přidat tyto kategorie jako hlavní kategorie ?`, tučně `Logistika, Školství a vzdělání`, `Zpět`/`Uložit`. Potvrzuje text.
9. **Přidat kategorii – hotovo** – `.../2026-12/inzr-profese-pridani-kategorie-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-profese-pridani-kategorie-04.png – fajfka, `Tyto kategorie byly úspěšně přidány jako hlavní kategorie`, seznam, `Ok`. Potvrzuje text.

## Rozpory a otevřené otázky
- Názvy dialogů: tlačítko `Přidat položku` (jednotné číslo), dialog `Přidat položky` (množné), formuláře `Přidat profesi`/`Přidat kategorii`. Text na tuto nekonzistenci sám upozorňuje.
- V potvrzení je mezera před otazníkem (`... ?`), stejně jako v potvrzení výsledku.
- Výsledek u profese používá singulár `Tato profese byla úspěšně přidána…` i když lze přidat více profesí najednou – jak text vypadá pro více položek, není jasné (u kategorií je plurál `Tyto kategorie byly…`).
- Není vyobrazen validační stav prázdného pole ani duplicit; není jasné, zda prázdná odrážka na konci je jen vizuální chování textarea a při uložení se ignoruje (v ukázce zůstává).
- Není popsáno, jak se zadává název v jiných jazycích při vytvoření (pravděpodobně jen CS, ostatní `Nevyplněno` v detailu).
- Skryté texty „Přehled uživatelů a jejich práv“ a „Každý uživatel je zároveň kontaktní osoba…“ v podkladech, v exportu nejsou.

## Poznámka pro krokovou vizualizaci
- `Výpis (1./2./3. úroveň)` → `+ Přidat položku` / `+` → `Dialog Přidat položky (Profese / Kategorie)`.
- `Přidat položky` → `Profese` → `Přidat profesi (Pod: Asistenti a sekretáři ve firmách)` → vyplnit odrážky → `Pokračovat` → `Potvrzení přidání profesí` → `Uložit` → `Hotovo (Tato profese byla úspěšně přidána…)` → `Ok` → `Výpis`.
- `Přidat položky` → `Kategorie` → `Přidat kategorii (Jako hlavní kategorii)` → vyplnit odrážky → `Pokračovat` → `Potvrzení přidání kategorií` → `Uložit` → `Hotovo (Tyto kategorie byly úspěšně přidány…)` → `Ok` → `Výpis`.
- `Přidat profesi`/`Přidat kategorii` → `Zpět` → formulář / předchozí krok; X → zavřít; potvrzení → `Zpět` → formulář.

## Tooling potřeba v Atrium
- Vícekrokový modal wizard: menu voleb → odrážkový formulář s helperem → potvrzení s výčtem → success s `Ok`.
- Odrážkové pole (každý řádek = položka) s automatickou odrážkou.
- Kontextové předání nadřazené kategorie (`Pod: …`) a příznaku `Jako hlavní kategorii`.
- Sjednocení singular/plural textů a přesné kopie textací (včetně mezer před otazníkem kvůli věrnosti).
- Napojení na hierarchii a stav publikace/Default po vytvoření.
