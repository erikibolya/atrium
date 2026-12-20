# Logo – úprava

- **ID:** `business/muj-ucet-sUe/logo-uprava`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava
- **Důvěryhodnost:** střední – 5 screenshotů sedí s textem, ale stránka sama přiznává otevřenou otázku „Zrušit vs. Zpět“ a chybí popis validace při nahrání nového souboru.

## Shrnutí
Proces změny existujícího loga (profil má nahrané logo, které není zablokované). Vstupní bod: detail profilu → Možnosti → Logo → Upravit. V prvním kroku volba „Upravit“ / „Smazat“, pak modal Úprava loga, kde lze buď přeoříznout stávající logo, nebo nahrát nové; následuje ořez, souhrn a potvrzení „Logo bylo úspěšně uloženo“.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – upravuje logo profilu; u zablokovaného loga platí jiný proces (Logo – úprava zablokovaného), u čekajícího nového loga je úprava uzamčena (Stavy a pravidla).
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
### Krok 1 – Volba akce s logem
Dokázáno obrázkem 1 (`8wZimage.png`).
- Modal „Logo“ s X vpravo nahoře; položky „Upravit“ (ikona tužky) a „Smazat“ (ikona koše); dole bílé tlačítko „Zpět“.

### Krok 2 – Otevření okna Úprava loga (výchozí stav)
Dokázáno obrázkem 2 (`IIZimage.png`).
- Modal „Úprava loga“ s X.
- Horní box: vlevo náhled stávajícího loga (AmRest), vpravo teal tlačítko/odkaz „Upravit stávající logo“ s ikonou tužky.
- Pod tím dashed dropzóna „+ Nahrajte nové logo / jpg, jpeg, png“.
- Pravidla: „Maximální velikost souboru 5MB“, „Minimální velikost loga 300x300px“.
- Dole jediné tlačítko „Zrušit“.

### Krok 3 – Ořez
Dokázáno obrázkem 3 (`Dhoimage.png`).
- Podtitulek „Úprava stávajícího loga“ pod názvem „Úprava loga“.
- Přepínač poměru „1:1“ (aktivní teal) / „2:1“ (bílý s obrysem).
- Náhled s ořezovým rámem (logo AmRest), pod ním slider přiblížení (mínus vlevo, plus vpravo).
- Dole „Zpět“ (bílý obrys) a „Pokračovat“ (teal).

### Krok 4 – Souhrn
Dokázáno obrázkem 4 (`tmwimage.png`).
- Podtitulek „Souhrn“ pod názvem „Úprava loga“.
- Text „Opravdu si přejete uložit toto logo ?“ a náhled loga AmRest.
- Dole „Zpět“ a „Uložit“ (teal).

### Krok 5 – Potvrzení
Dokázáno obrázkem 5 (`E4limage.png`).
- Modal „Úprava loga“ s X, fajfka v kruhu, text „Logo bylo úspěšně uloženo“, dole teal tlačítko „Ok“.

## Uživatelský průběh (kroky)
1. Detail profilu → Možnosti → Logo → zobrazí se modal „Logo“ s položkami Upravit a Smazat a tlačítkem Zpět.
2. Klik „Upravit“ → modal „Úprava loga“ se stávajícím logem, tlačítkem „Upravit stávající logo“ a dropzónou „Nahrajte nové logo“ (jen Zrušit).
3. Větev A – přeoříznutí: klik „Upravit stávající logo“ → náhled s ořezovým rámem, přepínač 1:1 / 2:1, slider přiblížení, Zpět / Pokračovat.
4. Větev B – nový soubor: nahrání souboru do dropzóny → validace (jpg/jpeg/png, max. 5 MB, min. 300×300 px) → náhled s ořezem, 1:1 / 2:1, slider, Zpět / Pokračovat.
5. Klik „Pokračovat“ → modal „Úprava loga“ s podtitulem „Souhrn“, otázkou „Opravdu si přejete uložit toto logo?“ a náhledem; tlačítka Zpět / Uložit.
6. Klik „Uložit“ → hlášení „Logo bylo úspěšně uloženo“ + „Ok“ → zavření, detail profilu s upraveným logem.
7. Klik „Zpět“ v kroku 1 → návrat na detail / předchozí modal (Zpět v modalu Logo).
8. Větev zablokované logo: pokud bylo logo zablokované, neuloží se rovnou – odesílá se ke schválení (viz Logo – úprava zablokovaného).

## Formuláře, pole a tabulky
- Modal „Logo“: akce Upravit, Smazat; tlačítko Zpět.
- Modal „Úprava loga“: náhled stávajícího loga + „Upravit stávající logo“; dropzóna „Nahrajte nové logo“ (jpg, jpeg, png); pravidla 5 MB / 300×300 px; tlačítko Zrušit.
- Ořez: přepínač 1:1 / 2:1, zoom slider, Zpět / Pokračovat.
- Souhrn: „Opravdu si přejete uložit toto logo?“, náhled, Zpět / Uložit.
- Potvrzení: „Logo bylo úspěšně uloženo“, Ok.

## Pravidla a validace
- Formát jpg, jpeg, png; max. 5 MB; min. 300 × 300 px.
- Ze stejného okna lze logo buď přeoříznout (Upravit stávající logo), nebo rovnou nahrát jiný soubor.
- Ořez se týká jen zobrazení; ukládá se poměr stran spolu s logem.
- U zablokovaného loga se postup liší (náhrada se odesílá ke schválení).
- Stránka uvádí otevřenou otázku z původních podkladů: při vstupu z okna Možnosti má být místo tlačítka „Zrušit“ tlačítko „Zpět“; na dodaném screenshotu je „Zrušit“ – potvrdit, které platí.

## Navigace a vazby
- Do: detail profilu → Možnosti → Logo → Upravit.
- Z: Zpět → zpět na modal Logo / detail; Zrušit → zavření modalu Úprava loga; Smazat → proces Logo – smazání; Ok → detail s upraveným logem.
- Související: Logo – přidání, Logo – úprava zablokovaného, Logo – smazání, Stavy a pravidla.

## Data a entity
Logo profilu (stávající soubor, ořez, poměr stran, přiblížení), inzertní profil.

## Obrázky (co na nich skutečně je)
1. **Logo – volba akce** – `.../2026-11/scaled-1680-/8wZimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/8wZimage.png – modal „Logo“: Upravit, Smazat, tlačítko Zpět. Potvrzuje text.
2. **Úprava loga – výchozí stav** – `.../2026-11/scaled-1680-/IIZimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/IIZimage.png – náhled AmRest + „Upravit stávající logo“, dropzóna „Nahrajte nové logo“, pravidla 5MB/300x300px, tlačítko Zrušit. Potvrzuje text.
3. **Úprava loga – ořez** – `.../2026-11/scaled-1680-/Dhoimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Dhoimage.png – podtitulek „Úprava stávajícího loga“, 1:1/2:1, náhled s rámem, slider, Zpět/Pokračovat. Potvrzuje text.
4. **Úprava loga – souhrn** – `.../2026-11/scaled-1680-/tmwimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/tmwimage.png – podtitulek „Souhrn“, otázka, náhled AmRest, Zpět/Uložit. Potvrzuje text.
5. **Úprava loga – potvrzení** – `.../2026-11/scaled-1680-/E4limage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/E4limage.png – fajfka, „Logo bylo úspěšně uloženo“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Otevřená otázka přímo v textu: tlačítko „Zrušit“ (screenshot) vs. „Zpět“ (původní podklady) při vstupu z okna Možnosti – potvrdit.
- Chybí popis reakce na nevalidní soubor (chybová hláška, zda lze pokračovat se starým logem).
- Není popsáno, zda „Upravit stávající logo“ jde i u loga, které bylo dříve zablokováno, nebo jen u běžného (u zablokovaného text říká, že volba není dostupná).
- Není popsáno, co přesně znamená „logo není zablokované“ v kontextu stavu profilu (Aktivní/Neaktivní/čeká na schválení).
- Stránka neuvádí, zda změna loga u profilu, který logo mění poprvé po schválení, podléhá nějaké kontrole (pravidla na stránce Stavy a pravidla: zpětná kontrola, tiket jen při nápravě po blokaci).

## Poznámka pro krokovou vizualizaci
Uzly: `Detail profilu → Možnosti → Logo → Modal Logo (Upravit/Smazat/Zpět)` → `Upravit → Modal Úprava loga (stávající logo + Upravit stávající logo + dropzóna Nahrajte nové logo, Zrušit)` → dvě větve: `Upravit stávající logo → Ořez` a `Nahrát nové logo → Ořez`; `Ořez (1:1/2:1, slider, Zpět/Pokračovat)` → `Souhrn (Opravdu uložit? Zpět/Uložit)` → `Uložit → Potvrzení „Logo bylo úspěšně uloženo“ (Ok)` → `Detail profilu`; `Smazat → Logo – smazání`.

## Tooling potřeba v Atrium
Stejný wizard/crop modal jako u přidání loga, navíc varianta „upravit stávající médium“ (předvyplněný crop stávajícího souboru) + volba nahrát nový soubor; kontextové menu Logo (Upravit/Smazat).
