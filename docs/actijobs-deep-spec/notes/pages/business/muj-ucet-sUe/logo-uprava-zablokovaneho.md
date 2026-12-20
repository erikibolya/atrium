# Logo – úprava zablokovaného

- **ID:** `business/muj-ucet-sUe/logo-uprava-zablokovaneho`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava-zablokovaneho
- **Důvěryhodnost:** vysoká – text i 5 screenshotů sedí; stránka sama výslovně označuje dvě nekonzistence (24 h vs. 48 h, hláška „uloženo“ vs. „odesláno ke schválení“).

## Shrnutí
Proces nápravy poté, co bylo logo vyhodnoceno jako závadné (stav „Logo bylo zablokováno“). Vstupní bod: detail profilu → Možnosti → Logo → Upravit. U zablokovaného loga nelze přeoříznout stávající logo – jediná cesta je nahrát nový soubor; po ořezu a souhrnu s informačním boxem „Ověření nového loga“ se logo neukládá přímo, ale odesílá se ke schválení (vzniká tiket).

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – nahrazuje zablokované logo novým souborem; do vyřešení tiketu zůstává profil vázán na zablokované logo.
- **Admin/portál (schvalovatel)** – rozhoduje o novém logu (mimo tuto obrazovku).
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
### Krok 1 – Volba akce s logem
Dokázáno obrázkem 1 (`LwQimage.png`).
- Stav: logo je zablokované, v detailu je červený pruh „Logo bylo zablokováno“.
- Modal „Logo“ s X: položky „Upravit“ a „Smazat“, dole „Zpět“ (stejné jako u běžné úpravy).

### Krok 2 – Otevření okna Úprava loga (zablokované logo)
Dokázáno obrázkem 2 (`efnimage.png`).
- Modal „Úprava loga“ s X.
- Horní box: vlevo náhled stávajícího loga (zde AmRest), vpravo místo tlačítka „Upravit stávající logo“ červený text „Zablokované logo“ (žádná akce).
- Dropzóna „+ Nahrajte nové logo / jpg, jpeg, png“.
- Pravidla: „Maximální velikost souboru 5MB“, „Minimální velikost loga 300x300px“.
- Dole jediné tlačítko „Zrušit“.
- Poznámka pro vývoj: u zablokovaného loga není dostupná volba Upravit stávající logo – jediná cesta je nahrát nový soubor.

### Krok 3 – Ořez nového loga
Dokázáno obrázkem 3 (`vYJimage.png`).
- Podtitulek „Nové logo“ pod názvem „Úprava loga“.
- Přepínač 1:1 (aktivní teal) / 2:1.
- Náhled nového loga (zde KFC) s ořezovým rámem; slider přiblížení (mínus/plus).
- Dole „Zpět“ a „Pokračovat“.

### Krok 4 – Souhrn a odeslání ke schválení
Dokázáno obrázkem 4 (`qUTimage.png`).
- Podtitulek „Souhrn“ pod názvem „Úprava loga“.
- Šedý info box s ikonou „i“: nadpis „Ověření nového loga“; text: „Vzhledem k tomu, že je původní logo zablokováno, po kliknutí na tlačítko uložit bude logo odesláno ke schválení. Logo se schvaluje ve všední dny a trvá maximálně 24h. V průběhu schvalování není možné logo změnit nebo smazat.“
- Otázka „Opravdu si přejete uložit toto logo ?“ a náhled nového loga (KFC).
- Dole „Zpět“ a „Uložit“ (teal).

### Krok 5 – Potvrzení
Dokázáno obrázkem 5 (`wyRimage.png`).
- Modal „Úprava loga“ s X, fajfka v kruhu, text „Logo bylo úspěšně uloženo“, dole teal „Ok“.
- Poznámka: přestože šlo o odeslání ke schválení, hláška říká „uloženo“.

## Uživatelský průběh (kroky)
1. Detail profilu se stavem „Logo bylo zablokováno“ (červený pruh) → Možnosti → Logo → modal Logo (Upravit, Smazat, Zpět).
2. Klik „Upravit“ → modal „Úprava loga“: zablokované logo s červeným označením „Zablokované logo“ (bez možnosti přeoříznutí) + dropzóna „Nahrajte nové logo“ + pravidla + Zrušit.
3. Nahrání nového souboru → validace (jpg/jpeg/png, max. 5 MB, min. 300×300 px) → náhled s ořezem (podtitulek „Nové logo“), volba 1:1 / 2:1, posuvník přiblížení, Zpět / Pokračovat.
4. Klik „Pokračovat“ → souhrn s info boxem „Ověření nového loga“ (text o odeslání ke schválení, 24 h, zákaz změny/smazání během schvalování) → otázka „Opravdu si přejete uložit toto logo?“ → Zpět / Uložit.
5. Klik „Uložit“ → systém nevytvoří jen uložení, ale tiket ke schválení → potvrzení „Logo bylo úspěšně uloženo“ + „Ok“ → detail profilu s pruhem „Nové logo bylo odesláno ke schválení“ (do vyřešení tiketu nelze logo měnit ani smazat, profil zůstává vázán na zablokované logo).
6. Klik „Zpět“/„Zrušit“/X → návrat bez odeslání.
7. Po rozhodnutí admina: schváleno → logo odblokováno; neschváleno → pruh „Odblokování loga (nové logo) nebylo schváleno“ → uživatel nahrává další logo (nový průchod tímto procesem).

## Formuláře, pole a tabulky
- Modal Logo: Upravit, Smazat, Zpět.
- Modal Úprava loga: náhled zablokovaného loga + červené označení „Zablokované logo“ (bez akce), dropzóna „Nahrajte nové logo“ (jpg, jpeg, png), pravidla 5 MB / 300×300 px, Zrušit.
- Ořez: 1:1 / 2:1, zoom slider, Zpět / Pokračovat (podtitulek „Nové logo“).
- Souhrn: info box „Ověření nového loga“, otázka „Opravdu si přejete uložit toto logo?“, náhled, Zpět / Uložit.
- Potvrzení: „Logo bylo úspěšně uloženo“, Ok.

## Pravidla a validace
- Formát jpg, jpeg, png; max. 5 MB; min. 300 × 300 px.
- U zablokovaného loga není možnost „Upravit stávající logo“; nutno nahrát nový soubor.
- Nové logo se neukládá přímo: odesílá se ke schválení; vzniká tiket; profil zůstává vázán na zablokované logo; během schvalování nelze logo změnit ani smazat.
- Text info boxu uvádí schvalování „ve všední dny“ a max. 24 h; podle posledního rozhodnutí má být 48 h všude (nekonzistence k rozhodnutí) a stránka Stavy a pravidla tvrdí 48 h u profilu, názvu i loga.
- Hláška po uložení „Logo bylo úspěšně uloženo“ je nekonzistentní s odesláním ke schválení – mělo by znít „Logo bylo odesláno ke schválení“ (nekonzistence k rozhodnutí).

## Navigace a vazby
- Do: detail profilu (červený pruh „Logo bylo zablokováno“; případně „Odblokování loga (nové logo) nebylo schváleno“) → Možnosti → Logo → Upravit.
- Z: Zpět/Zrušit → detail; Uložit → detail ve stavu „Nové logo bylo odesláno ke schválení“; Smazat → Logo – smazání (jen pokud smazání není blokované schvalováním).
- Související: Logo – přidání, Logo – úprava, Logo – smazání, Stavy a pravidla.

## Data a entity
Logo profilu (zablokované logo, nové logo, tiket schválení loga), inzertní profil, důvody blokace.

## Obrázky (co na nich skutečně je)
1. **Logo – volba akce u zablokovaného loga** – `.../2026-11/scaled-1680-/LwQimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/LwQimage.png – modal „Logo“: Upravit, Smazat, Zpět. Potvrzuje text.
2. **Úprava loga – zablokované logo** – `.../2026-11/scaled-1680-/efnimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/efnimage.png – náhled AmRest + červené „Zablokované logo“, dropzóna „Nahrajte nové logo“, pravidla, tlačítko Zrušit. Potvrzuje text.
3. **Úprava loga – nové logo, ořez** – `.../2026-11/scaled-1680-/vYJimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/vYJimage.png – podtitulek „Nové logo“, 1:1/2:1, náhled KFC s rámem, slider, Zpět/Pokračovat. Potvrzuje text.
4. **Úprava loga – souhrn u zablokovaného loga** – `.../2026-11/scaled-1680-/qUTimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/qUTimage.png – podtitulek „Souhrn“, info box „Ověření nového loga“ s textem o odeslání ke schválení a 24 h, otázka, náhled KFC, Zpět/Uložit. Potvrzuje text; zdroj rozporu 24 h vs. 48 h.
5. **Úprava loga – potvrzení** – `.../2026-11/scaled-1680-/wyRimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wyRimage.png – fajfka, „Logo bylo úspěšně uloženo“, Ok. Potvrzuje text; potvrzuje i nekonzistenci hlášky.

## Rozpory a otevřené otázky
- **24 h vs. 48 h**: info box na screenshotu i text stránky uvádějí 24 h; stránky Detail / Stavy a pravidla a rozhodnutí říkají 48 h všude – sjednotit UI text.
- **Hláška „Logo bylo úspěšně uloženo“** u odeslání ke schválení – má být „Logo bylo odesláno ke schválení“ (nekonzistence k rozhodnutí).
- Stránka Detail (obr. 067) ukazuje banner „Nové logo bylo odesláno ke schválení / … 48h“, zatímco tento proces v souhrnu slibuje 24 h.
- Chybí popis chybových hlášek při nevalidním souboru.
- Není popsáno, zda lze zablokované logo smazat (tlačítko Smazat je v modalu Logo přítomné; matice ve Stavy a pravidla u „Logo zablokováno“ povoluje Logo včetně smazání; u „Nové logo čeká na schválení“ je smazání uzamčeno).
- Není popsáno, co se stane, když uživatel místo nahrání nového loga klikne na Zablokované logo (není akce) nebo na odkaz „Důvody a řešení“ v detailu.

## Poznámka pro krokovou vizualizaci
Uzly: `Detail profilu – Logo zablokováno (červený pruh)` → `Možnosti → Logo → Modal Logo (Upravit/Smazat/Zpět)` → `Upravit → Modal Úprava loga – zablokované logo (Zablokované logo + dropzóna Nahrajte nové logo, Zrušit)` → `Nahrát soubor → Ořez nového loga (Nové logo, 1:1/2:1, slider)` → `Pokračovat → Souhrn s info boxem Ověření nového loga` → `Uložit → Potvrzení „Logo bylo úspěšně uloženo“ (Ok)` → `Detail: Nové logo bylo odesláno ke schválení` → (rozhodnutí admina) → `Schváleno: logo odblokováno` / `Neschváleno: Odblokování loga (nové logo) nebylo schváleno → nahrát další logo (smyčka)`.

## Tooling potřeba v Atrium
Wizard modal odvozený od úpravy loga s variantou „blokované médium“ (bez akce upravit stávající, s info boxem o schválení), napojení na schvalovací tiket a stav média (blokováno / čeká na schválení / odblokování neschváleno) včetně konfigurovatelné SLA (48 h) a textů hlášek.
