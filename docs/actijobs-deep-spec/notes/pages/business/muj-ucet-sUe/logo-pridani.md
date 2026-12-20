# Logo – přidání

- **ID:** `business/muj-ucet-sUe/logo-pridani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-pridani
- **Důvěryhodnost:** vysoká – text i 4 screenshoty přesně sedí (kroky, texty tlačítek, validace), drobný rozdíl je jen v popisu minimální velikosti („loga“ vs. „fotografie“ na detailu).

## Shrnutí
Proces přidání loga k profilu, který logo zatím nemá. Vstupní bod: detail profilu → Možnosti → Logo → Upravit. Ve čtyřech krocích: prázdná dropzóna → náhled s oříznutím (poměr 1:1 / 2:1, přiblížení) → souhrn → potvrzení „Logo bylo úspěšně přidáno“. Na rozdíl od nápravy zablokovaného loga se logo ukládá přímo (bez schvalovacího tiketu).

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – nahrává logo k profilu bez loga (profil může být aktivní/neaktivní, případně i odeslaný ke schválení – Logo je dle matice dostupné).
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
### Krok 1 – Otevření okna Přidání loga (prázdný stav)
Dokázáno obrázkem 1 (`g9iimage.png`).
- Stav: profil bez loga, v detailu je placeholder s pravidly.
- Modální okno „Přidání loga“ na šedém pozadí, vpravo nahoře teal kruhové X.
- Velká dashed dropzóna s ikonou „+“ a textem „Nahrajte logo“ + „jpg, jpeg, png“.
- Pod dropzónou pravidla šedě: „Maximální velikost souboru 5MB“, „Minimální velikost loga 300x300px“.
- Patka modalu: jediné široké bílé tlačítko s teal textem „Zrušit“ (tlačítko „Pokračovat“ se zobrazí až po nahrání souboru).

### Krok 2 – Náhled a ořez
Dokázáno obrázkem 2 (`udWimage.png`).
- Stav: soubor nahraný, okno přepnuto do režimu „Nahrané logo“ (podtitulek pod názvem „Přidání loga“).
- Nahoře vlevo přepínač poměru stran: „1:1“ (aktivní, teal vyplněný) a „2:1“ (bílý s obrysem).
- Velký náhledový box s ořezovým rámem (tmavší okolí, uvnitř logo AmRest).
- Pod náhledem horizontální slider přiblížení: vlevo mínus ikona, vpravo plus ikona, kolečko na levém konci.
- Patka: „Zpět“ (bílý obrys) a „Pokračovat“ (teal vyplněné).

### Krok 3 – Souhrn
Dokázáno obrázkem 3 (`y9Qimage.png`).
- Podtitulek „Souhrn“ pod názvem „Přidání loga“.
- Text „Opravdu si přejete uložit toto logo ?“ a pod ním náhled loga (AmRest v bílé kostičce).
- Patka: „Zpět“ (bílý) a „Uložit“ (teal).

### Krok 4 – Potvrzení
Dokázáno obrázkem 4 (`o7Yimage.png`).
- Hlavička „Přidání loga“ + X.
- Uprostřed světlý kruh s teal fajfkou, text „Logo bylo úspěšně přidáno“.
- Patka: jedno široké teal tlačítko „Ok“. Po zavření se detail profilu překreslí s novým logem.

## Uživatelský průběh (kroky)
1. Detail profilu bez loga → „··· Možnosti“ → klik „Logo“ → (proces Logo) → klik „Upravit“ → otevře se modal „Přidání loga“ (prázdná dropzóna, jen Zrušit).
2. Uživatel klikne na dropzónu (výběr souboru) nebo přetáhne soubor (drag & drop) → proběhne validace (jpg/jpeg/png, max. 5 MB, min. 300×300 px) → okno se přepne na „Nahrané logo“ s náhledem a ořezem.
   - Nevalidní soubor → chybový stav (text neuvádí konkrétní hlášku – otevřená otázka).
3. Uživatel zvolí poměr stran 1:1 / 2:1 a posuvníkem upraví přiblížení → náhled se přizpůsobí.
   - „Zpět“ → návrat na předchozí krok (prázdnou dropzónu / výběr souboru).
   - „Pokračovat“ → modal se přepne na „Souhrn“ s otázkou „Opravdu si přejete uložit toto logo?“ a náhledem.
4. V kroku Souhrn: „Zpět“ → zpět na ořez; „Uložit“ → uloží logo → potvrzovací hlášení „Logo bylo úspěšně přidáno“ + „Ok“.
5. Klik „Ok“ → modal se zavře, detail profilu se překreslí s novým logem (placeholder zmizí, objeví se náhled loga s ikonami úpravy/smazání).
6. Klik X nebo „Zrušit“ → zavření bez uložení (v kroku 1).
7. Větev: pokud je logo nahráváno k profilu, který měl logo zablokované, nejde o tento proces – logo se odesílá ke schválení (viz Logo – úprava zablokovaného).

## Formuláře, pole a tabulky
- Dropzóna „Nahrajte logo“ (jpg, jpeg, png) – zároveň tlačítko pro výběr souboru i cíl drag & drop.
- Pravidla: max. 5 MB; min. 300 × 300 px; formáty jpg, jpeg, png.
- Přepínač poměru stran: 1:1 / 2:1.
- Posuvník přiblížení (mínus / plus).
- Tlačítka podle kroku: [Zrušit] → [Zpět, Pokračovat] → [Zpět, Uložit] → [Ok].
- Hlavička modalu: „Přidání loga“ + podtitulek „Nahrané logo“ / „Souhrn“; X vpravo nahoře.

## Pravidla a validace
- Formát: jpg, jpeg, png.
- Maximální velikost souboru: 5 MB.
- Minimální velikost: 300 × 300 px.
- Tlačítko „Pokračovat“ se objeví až po nahrání souboru.
- Ořez se aplikuje pouze na zobrazení, originál souboru zůstává nedotčený; poměr stran se ukládá spolu s logem, aby se zobrazoval konzistentně.
- Přidání loga k profilu bez (zablokovaného) loga se ukládá rovnou – bez schvalovacího tiketu; jinak platí cesta přes schválení u zablokovaného loga.
- Text poznámky pro vývoj: po zavření se detail překreslí s novým logem.

## Navigace a vazby
- Do: detail profilu → Možnosti → Logo → Upravit (u profilu bez loga).
- Z: Zrušit/X → zpět na detail; Ok → detail s novým logem.
- Související: Logo – úprava, Logo – úprava zablokovaného, Logo – smazání, Stavy a pravidla.

## Data a entity
Logo profilu (soubor, oříznutí, poměr stran 1:1/2:1, přiblížení), inzertní profil.

## Obrázky (co na nich skutečně je)
1. **Přidání loga – prázdný stav** – `.../2026-11/scaled-1680-/g9iimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/g9iimage.png – modal „Přidání loga“, dropzóna „+ Nahrajte logo / jpg, jpeg, png“, pravidla 5MB / 300x300px, tlačítko Zrušit. Potvrzuje text.
2. **Přidání loga – náhled a ořez** – `.../2026-11/scaled-1680-/udWimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/udWimage.png – podtitulek „Nahrané logo“, přepínač 1:1 / 2:1, náhled AmRest s ořezovým rámem, slider, Zpět / Pokračovat. Potvrzuje text.
3. **Přidání loga – souhrn** – `.../2026-11/scaled-1680-/y9Qimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/y9Qimage.png – podtitulek „Souhrn“, „Opravdu si přejete uložit toto logo ?“, náhled AmRest, Zpět / Uložit. Potvrzuje text.
4. **Přidání loga – potvrzení** – `.../2026-11/scaled-1680-/o7Yimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/o7Yimage.png – fajfka, „Logo bylo úspěšně přidáno“, tlačítko Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Minimální velikost: modal „Minimální velikost loga 300x300px“ vs. placeholder na detailu „Minimální velikost fotografie 300x300px“ (terminologie).
- Není popsána chybová hláška/UI při nevalidním souboru (špatný formát, >5 MB, <300×300 px) – jen seznam validací.
- Není popsáno, co se stane při „Zpět“ z kroku 2 (vrátí se prázdná dropzóna, nebo zůstane náhled?) a při Zrušit po nahrání souboru.
- Není popsáno, kdo/co rozhoduje o tom, že profil „má zablokované logo“ vs. „bez loga“ – plyne to ze stavu profilu.
- Vstupní bod textu „Možnosti → Logo → Upravit“ – u profilu bez loga je položka v modalu Logo stále „Upravit“ (ne „Přidat“), mírně neintuitivní.

## Poznámka pro krokovou vizualizaci
Uzly: `Detail profilu (bez loga)` → `Možnosti → Logo → Upravit` → `Modal Přidání loga – prázdný stav (dropzóna, Zrušit)` → (nahrání souboru / validace OK) → `Nahrané logo – ořez (1:1/2:1, slider, Zpět/Pokračovat)` → `Pokračovat → Souhrn (Opravdu uložit? Zpět/Uložit)` → `Uložit → Potvrzení „Logo bylo úspěšně přidáno“ (Ok)` → `Detail profilu s novým logem`; větve `Zrušit → Detail`, `Zpět → předchozí krok`, `nevalidní soubor → chybový stav (neurčen)`.

## Tooling potřeba v Atrium
Wizard modal s kroky (upload dropzóna, crop/preview s poměrem stran a zoom sliderem, souhrn, success), validace souboru (typ, velikost, min. rozměry) a ukládání poměru stran k médiu.
