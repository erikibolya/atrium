# Detail

- **ID:** `business/muj-ucet-sUe/detail`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail
- **Důvěryhodnost:** střední až vysoká – 16 screenshotů pokrývá téměř všechny stavy a modaly; rozchází se v detailech (24 vs. 48 h na stránce Logo – úprava zablokovaného, text stránky Stavy a pravidla o chybějícím screenshotu, mock data hlavičky vs. Základních údajů).

## Shrnutí
Detail inzertního profilu – hlavní řídicí obrazovka jednoho profilu. V hlavičce je název profilu, stavový štítek (Aktivní/Neaktivní) a tlačítko s ozubeným kolečkem (modal Nastavení), pod nimi stavové pruhy (schvalování/zablokování), blok loga se „Zobrazením loga“, blok Základních údajů s ikonou tužky a tlačítko Možnosti. Obsah i dostupné akce se řídí stavem profilu (aktivní, neaktivní, bez loga, odeslaný ke schválení, zablokované logo, čekání na nové logo, neschválené odblokování, čekání na nový název, neschválený nový název).

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – vidí detail svého profilu a smí akce podle stavu (aktivovat/deaktivovat, měnit údaje, logo, firmu, název, mazat). Některé akce jsou ve stavu „čeká na schválení“ uzamčené.
- **Nepřihlášený** – nedostupné (Účet společnosti).
- **Admin/portál** – rozhoduje o schválení/zablokování (mimo tuto obrazovku; v textu jen zmínka o administrátorovi u neschváleného názvu).

## Obrazovky a stavy
### 1. Aktivní
Dokázáno obrázky 1 (business-062-clean) a 2 (hQmimage), 3 (ltvimage), 4 (ae5image).
- Breadcrumb `ActiJobs - Účet společnosti - Inzertní profily - Detail profilu`.
- Karta: hlavička vlevo `KFC` (název), vpravo světle teal štítek s fajfkou v kruhu „Aktivní“ + tlačítko ozubeného kolečka (teal gear v bílém čtverci).
- Blok loga: vlevo náhled loga AmRest v bílém čtverci s pravým pruhem dvou ikon – tužka (edit, teal rámeček) a koš (smazat, červený rámeček). Vpravo nadpis „Zobrazení loga“ a tři řádky: „V detailu inzerenta ✓ (i)“ černě (zapnuto), „V inzerátu ✗ (i)“ a „Jako významný zaměstnavatel ✗ (i)“ šedě (vypnuto); u každého modrá info ikonka „i“.
- Blok „Základní údaje“: nadpis s ikonou dokumentu vlevo, teal čtvercová ikona tužky vpravo. Řádky (ikona šestiúhelníku vlevo, šedý label, hodnota):
  - Název profilu: `Amrest a.s.` (pozor: hlavička ukazuje `KFC`)
  - Firma: `Amrest a.s.`
  - Typ profilu: `Přímý zaměstnavatel`
  - Počet zaměstnanců: `1 000 - 1 500`
  - Obory: `Gastronomie`
- Dole centrované bílé tlačítko „··· Možnosti“.
- **Nastavení (aktivní)** – obr. 2 (`hQmimage`): modal „Nastavení“ s X, položky „Deaktivovat“ (power ikona) a „Smazat“ (koš).
- **Úprava základních údajů** – obr. 3 (`ltvimage`): modal „Úprava základních údajů“ s X, položky: „Firma / Výběr z vašich firem“ (ikona budovy), „Název profilu / Podle firmy nebo vlastní“ (ikona dokumentů), „Další údaje / Typ profilu, počet zaměstnanců a obory činnosti“ (ikona seznamu).
- **Možnosti (aktivní)** – obr. 4 (`ae5image`): modal „Možnosti“ s X, položky „Logo / Úprava nebo smazání loga“, „Firma / Výběr z vašich firem“, „Název profilu / Podle firmy nebo vlastní“, „Další údaje / Typ profilu, počet zaměstnanců a obory činnosti“.
- Text: stav = profil schválený a používaný pro inzerci, zelený štítek Aktivní.

### 2. Neaktivní
Dokázáno obrázky 5 (business-063-clean) a 6 (jD3image).
- Stejný layout, štítek růžový s červenou přeškrtnutou ikonou „Neaktivní“, gear.
- Logo, „Zobrazení loga“ i Základní údaje zůstávají viditelné; dostupné je tlačítko „··· Možnosti“.
- **Nastavení (neaktivní)** – obr. 6 (`jD3image`): modal „Nastavení“ s položkami „Aktivovat“ a „Smazat“.
- Text: profil existuje, ale inzerovat pod ním nelze. Poznámka pro vývoj: u profilu, který ještě nebyl schválen, je aktivace nedostupná s hláškou „Aktivace bude možná až po schválení profilu“ (viz Odeslaný ke schválení).

### 3. Bez přidaného loga
Dokázáno obrázkem 7 (business-064-clean).
- Štítek Neaktivní, hlavička `KFC`.
- Místo loga dropzóna: šedý dashed čtverec s teal „+“; vpravo nadpis „Logo“ a pravidla: „Maximální velikost souboru 5MB“, „Minimální velikost fotografie 300x300px“, „Podporované formáty: jpg, jpeg, png“.
- Základní údaje + „··· Možnosti“ jako obvykle.

### 4. Odeslaný ke schválení
Dokázáno obrázky 8 (business-065-clean), 9 (x2Cimage), 10 (Neoimage), 11 (cKYimage).
- Nahoře oranžový pruh (světle oranžové pozadí, oranžový rámeček a text, ikona „i“ v kruhu): „Profil byl odeslán ke schválení“ / „Profil se schvaluje ve všední dny a trvá maximálně 48h“.
- Karta: hlavička `Amrest a.s.`, štítek `Neaktivní` + gear; logo placeholder s pravidly; Základní údaje s teal tužkou; „··· Možnosti“.
- **Nastavení** – obr. 9 (`x2Cimage`): obě položky šedé (disabled): „Aktivovat“ + oranžová hláška „Aktivace bude možná až po schválení profilu“; „Smazat“ + oranžová hláška „Smazání bude možné až po schválení profilu“.
- **Úprava základních údajů** – obr. 10 (`Neoimage`): „Firma“ šedá + oranžová „Úprava firmy bude možná až po schválení profil“; „Název profilu“ šedý + oranžová „Úprava názvu bude možná až po schválení profil“ (chybí koncovka „u“); „Další údaje“ zůstávají aktivní.
- **Možnosti** – obr. 11 (`cKYimage`): „Logo“ aktivní; „Firma“ šedá + „Možné až po schválení názvu profilu“; „Název profilu“ šedý + „Možné až po schválení názvu profilu“; „Další údaje“ aktivní.
- Text: do ukončení procesu nelze profil aktivovat ani smazat a nelze měnit firmu ani název; dostupné zůstávají Logo a Další údaje.

### 5. Logo bylo zablokováno
Dokázáno obrázkem 12 (business-066-clean).
- Breadcrumb `ActiJobs - Účet společnosti - Inzertní profil` (bez „Detail profilu“).
- Nahoře červený pruh (světle růžové pozadí, červený text, ikona „!“ v kruhu): „Logo bylo zablokováno“ / „Důvody a řešení [odkaz] zde“ (na screenshotu působí jako „naleznate zde“).
- Karta: hlavička `Amrest a.s.`, štítek `Aktivní` + gear; logo zůstává zobrazené (ikony tužky a koše – koš světle růžový); „Zobrazení loga“; Základní údaje; Možnosti.
- Text: logo vyhodnoceno jako závadné; logo zůstává zobrazené, lze ho upravit nebo smazat; profil jako takový zablokovaný není.

### 6. Nové logo čeká na schválení
Dokázáno obrázkem 13 (business-067-clean).
- Breadcrumb `ActiJobs - Účet společnosti - Inzertní profil`.
- Oranžový pruh: „Nové logo bylo odesláno ke schválení“ / „Nové logo se schvaluje ve všední dny a trvá maximálně 48h“.
- Karta: hlavička `Amrest a.s.`, štítek `Aktivní` + gear, logo AmRest s ikonami tužky/koše (vizuálně přítomné, viz Rozpory), Základní údaje, Možnosti.
- Text: do ukončení schvalování nelze logo změnit ani smazat.

### 7. Odblokování loga nebylo schváleno
Dokázáno obrázkem 14 (business-068-clean).
- Breadcrumb `ActiJobs - Účet společnosti - Inzertní profil`.
- Červený pruh: „Odblokování loga (nové logo) nebylo schváleno“ / „Důvody a řešení [odkaz] zde“.
- Karta: hlavička `Amrest a.s.`, štítek `Aktivní` + gear, logo AmRest s tužkou a košem, Základní údaje, Možnosti.
- Text: inzerent musí nahrát další logo (viz Logo – úprava zablokovaného).

### 8. Nový název byl odeslán ke schválení
Dokázáno obrázkem 15 (business-069-clean).
- Oranžový pruh: „Nový název "KFC" byl odeslán ke schválení“ / „Název se schvaluje ve všední dny a trvá maximálně 48h“.
- Karta: hlavička `KFC` (nový název), štítek `Aktivní` + gear; v Základních údajích zůstává Název profilu `Amrest a.s.`; logo AmRest; Možnosti.
- Text: název změněn na režim Vlastní a odeslán ke schválení; v hlavičce nový název, v základních údajích původní do schválení.

### 9. Nový název nebyl schválen
Dokázáno obrázkem 16 (business-070-clean).
- Červený pruh: „Název "KFC" nebyl schválen“ / „Název profilu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“
- Karta: hlavička `KFC`, štítek `Aktivní` + gear; Základní údaje Název profilu `Amrest a.s.`; logo AmRest; Možnosti.
- Text: navržený název KFC nebyl schválen, profil zůstává aktivní a nadále používá původní název (Amrest a.s.); neschválený název se nepoužije; inzerent kontaktuje podporu, další postup řeší administrátor.

## Uživatelský průběh (kroky)
1. Z výpisu profilů (karta → „…“ → Upravit, nebo přímo) se otevře Detail profilu → podle stavu se zobrazí štítek a případný pruh.
2. **Aktivní**: klik na ozubené kolečko → modal Nastavení (Deaktivovat, Smazat); klik na tužku u Základních údajů → modal Úprava základních údajů (Firma, Název profilu, Další údaje); klik na Možnosti → modal Možnosti (Logo, Firma, Název profilu, Další údaje); klik na tužku/koš u loga → úprava/smazání loga.
3. **Neaktivní (již schválený)**: ozubené kolečko → Nastavení (Aktivovat, Smazat); Možnosti dostupné.
4. **Odeslaný ke schválení**: ozubené kolečko → Nastavení, obě položky nedostupné s oranžovými hláškami (Aktivace/Smazání až po schválení profilu) → nelze aktivovat ani smazat; tužka → Úprava základních údajů, Firma a Název uzamčené (hlášky „… až po schválení profil“), editovat jen Další údaje; Možnosti → Firma a Název nedostupné („Možné až po schválení názvu profilu“), Logo a Další údaje dostupné.
5. **Logo zablokováno**: zobrazí se červený pruh s odkazem na důvody a řešení; profil zůstává Aktivní; uživatel klikne na odkaz nebo Možnosti → Logo → Upravit (náprava viz Logo – úprava zablokovaného).
6. **Nové logo čeká na schválení**: oranžový pruh; logo nelze změnit ani smazat do konce schvalování.
7. **Odblokování loga nebylo schváleno**: červený pruh; uživatel musí nahrát další logo přes Logo – úprava zablokovaného.
8. **Nový název čeká na schválení**: oranžový pruh s novým názvem; hlavička už nese nový název, Základní údaje původní; název nelze měnit do konce schválení.
9. **Nový název nebyl schválen**: červený pruh s kontakty (e-mail overeni@actijobs.com, telefon +420 123 456 789); profil zůstává Aktivní s původním názvem v Základních údajích; uživatel kontaktuje podporu (změna názvu viz Název profilu – změna).
10. **Bez loga**: klik na dropzónu / Logo → přidání loga (viz Logo – přidání).

## Formuláře, pole a tabulky
- Hlavička detailu: název profilu, stavový štítek (Aktivní/Neaktivní), tlačítko ozubeného kolečka.
- Blok „Zobrazení loga“: tři příznaky s ikonou „i“: „V detailu inzerenta“ (✓/✗), „V inzerátu“ (✓/✗), „Jako významný zaměstnavatel“ (✓/✗).
- Logo: náhled / placeholder „+“; ikony tužka (edit) a koš (smazat) v pravém pruhu náhledu.
- Blok „Základní údaje“: Název profilu, Firma, Typ profilu, Počet zaměstnanců, Obory; edit ikona.
- Tlačítko „··· Možnosti“.
- Modaly: Nastavení (Deaktivovat/Aktivovat + Smazat; disabled varianty s oranžovými hláškami), Úprava základních údajů (Firma „Výběr z vašich firem“, Název profilu „Podle firmy nebo vlastní“, Další údaje „Typ profilu, počet zaměstnanců a obory činnosti“), Možnosti (Logo „Úprava nebo smazání loga“, Firma, Název profilu, Další údaje).

## Pravidla a validace
- Obsah a dostupné akce se řídí stavem profilu.
- Schvalování (profil, název, logo) probíhá ve všech dnech (text) / ve všední dny (screenshoty) a trvá max. 48 h (text i pruhy na screenshotech 065, 067, 069); modal u zablokovaného loga uvádí 24 h (rozpor – rozhodnuto sjednotit na 48 h).
- Odeslaný ke schválení: nelze aktivovat, smazat, měnit firmu ani název; Logo a Další údaje zůstávají.
- Logo zablokováno: profil není zablokovaný, blokuje se jen logo; lze logo upravit nebo smazat; po nahrání náhrady se odesílá ke schválení (samostatný tiket).
- Nové logo čeká na schválení: logo nelze změnit ani smazat.
- Nový název čeká na schválení: název nelze měnit; hlavička už zobrazuje nový název, Základní údaje původní.
- Neschválený nový název: nepoužije se, profil zůstává aktivní s původním názvem; řeší se přes podporu (overeni@actijobs.com, +420 123 456 789).
- Blokuje se vždy jen logo nebo název, nikdy celý profil.
- Zběžná kontrola loga/názvu je zpětná (profil se po vytvoření normálně zobrazí, kontrola probíhá následně; při závadě e-mail + hláška na portálu).
- Hlášky k rozhodnutí: „po schválení profil“ (chybí „u“), „po schválení názvu profilu“ (má být „po schválení profilu“).

## Navigace a vazby
- Do: Výpis inzertních profilů → karta → „…“ → Upravit (text stránky Výpis: „Po kliknutí na položku Upravit se otevře detail profilu“).
- Z detailu: modaly Nastavení / Úprava základních údajů / Možnosti; Možnosti → Logo (přidání/úprava/úprava zablokovaného/smazání), Firma – změna, Název profilu – změna, Další údaje – úprava; Nastavení → Nastavení profilu – aktivace, deaktivace, smazání; odkazy v červených pruzích na „důvody a řešení“.
- Související stránky (některé mimo tento batch): nastaveni-profilu-aktivace-deaktivace-smazani, moznosti, logo-pridani, logo-uprava-zablokovaneho, nazev-profilu-zmena, stavy-a-pravidla.

## Data a entity
Inzertní profil: název (hlavička vs. Základní údaje), firma, typ profilu, počet zaměstnanců, obory činnosti, logo (stav: žádné / nahrané / zablokované / nové čeká na schválení / odblokování neschváleno), příznaky zobrazení loga (V detailu inzerenta, V inzerátu, Jako významný zaměstnavatel), stav profilu (Aktivní/Neaktivní), stav schvalovacích tiketů (profil, název, logo), důvody a řešení blokace, kontakty podpory.

## Obrázky (co na nich skutečně je)
1. **Detail – aktivní profil** – `.../2026-11/business-062-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-062-clean.png – aktivní KFC/Amrest, Zobrazení loga (✓/✗/✗ s „i“), Základní údaje, Možnosti, gear. Potvrzuje text. Pozn.: hlavička KFC vs. Název profilu Amrest a.s.
2. **Nastavení – aktivní profil** – `.../2026-11/scaled-1680-/hQmimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/hQmimage.png – modal Nastavení: Deaktivovat, Smazat. Potvrzuje text.
3. **Úprava základních údajů** – `.../2026-11/scaled-1680-/ltvimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ltvimage.png – Firma / Název profilu / Další údaje s podtitulky. Potvrzuje text.
4. **Možnosti – aktivní profil** – `.../2026-11/scaled-1680-/ae5image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ae5image.png – Logo / Firma / Název profilu / Další údaje. Potvrzuje text.
5. **Detail – neaktivní profil** – `.../2026-11/business-063-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-063-clean.png – růžový štítek Neaktivní, vše ostatní viditelné. Potvrzuje text.
6. **Nastavení – neaktivní profil** – `.../2026-11/scaled-1680-/jD3image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/jD3image.png – modal Nastavení: Aktivovat, Smazat. Potvrzuje text.
7. **Detail – bez loga** – `.../2026-11/business-064-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-064-clean.png – placeholder „+“ a pravidla 5MB / 300x300px / jpg, jpeg, png. Potvrzuje text.
8. **Detail – odeslaný ke schválení** – `.../2026-11/business-065-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-065-clean.png – oranžový pruh „Profil byl odeslán ke schválení / … 48h“, Neaktivní, bez loga. Potvrzuje text.
9. **Nastavení – profil čeká na schválení** – `.../2026-11/scaled-1680-/x2Cimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/x2Cimage.png – Aktivovat i Smazat disabled s oranžovými hláškami. Potvrzuje text.
10. **Úprava základních údajů – uzamčeno** – `.../2026-11/scaled-1680-/Neoimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Neoimage.png – Firma/Název disabled s hláškou „… po schválení profil“ (bez „u“). Potvrzuje text včetně nekonzistence.
11. **Možnosti – uzamčené položky** – `.../2026-11/scaled-1680-/cKYimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cKYimage.png – Firma/Název „Možné až po schválení názvu profilu“. Potvrzuje text včetně nekonzistence.
12. **Detail – logo zablokováno** – `.../2026-11/business-066-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-066-clean.png – červený pruh „Logo bylo zablokováno / Důvody a řešení … zde“, štítek Aktivní, logo zůstává. Potvrzuje text. Breadcrumb bez „Detail profilu“.
13. **Detail – nové logo čeká na schválení** – `.../2026-11/business-067-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-067-clean.png – oranžový pruh „Nové logo bylo odesláno ke schválení / … 48h“, Aktivní. Text tvrdí, že logo nelze změnit/smazat; na screenshotu jsou ikony tužky a koše stále nakreslené. Breadcrumb bez „Detail profilu“.
14. **Detail – odblokování loga nebylo schváleno** – `.../2026-11/business-068-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-068-clean.png – červený pruh „Odblokování loga (nové logo) nebylo schváleno / Důvody a řešení … zde“, Aktivní. Potvrzuje text. Breadcrumb bez „Detail profilu“.
15. **Detail – nový název čeká na schválení** – `.../2026-11/business-069-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-069-clean.png – oranžový pruh „Nový název "KFC" byl odeslán ke schválení / Název se schvaluje … 48h“, hlavička KFC, Název profilu Amrest a.s., Aktivní. Potvrzuje text.
16. **Detail – nový název nebyl schválen** – `.../2026-11/business-070-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-070-clean.png – červený pruh „Název "KFC" nebyl schválen“ + text s overeni@actijobs.com a +420 123 456 789; hlavička KFC, štítek Aktivní, Název profilu Amrest a.s. Částečně potvrzuje text, ale rozchází se v tom, že text tvrdí, že profil „nadále používá původní název (Amrest a.s.)“, zatímco hlavička screenshotu zobrazuje KFC.

## Rozpory a otevřené otázky
- Doba schvalování: stránka Stavy a pravidla i banner na detailu říkají 48 h, ale modal u zablokovaného loga (stránka Logo – úprava zablokovaného, obr. qUTimage) uvádí 24 h (a potvrzení názvu na Přidat profil též 24 h).
- Text „ve všech dnech“ vs. screenshoty „ve všední dny“.
- Breadcrumb u obrázků 12–14 je „… - Inzertní profil“ místo „… - Detail profilu“.
- Obr. 13: text říká, že u čekajícího nového loga nelze logo změnit ani smazat, ale screenshot zobrazuje ikony tužky a koše; není jasné, zda jsou disabled nebo jen vizuálně přítomné.
- „Zobrazení loga“: text mluví o „přepínačích“ V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel, ale na screenshotu jde o stavové značky ✓/✗ s info ikonou; není jasné, zda jsou klikací (a kdo je mění), ani co přesně znamenají (otevřená otázka i v textu).
- Hlavička vs. Základní údaje: v aktivním/neaktivním detailu (062/063) je v hlavičce „KFC“, ale Název profilu „Amrest a.s.“; u neschváleného názvu text tvrdí, že profil používá původní název, ale hlavička ukazuje KFC.
- Chybí screenshot Úpravy základních údajů u neaktivního profilu (v původní dokumentaci omylem screenshot Možností) – uvádí stránka Stavy a pravidla.
- Stránka Stavy a pravidla tvrdí, že chybí obrazový podklad pro „Nový název nebyl schválen“, ale tato stránka Detail už obrázek 16 (business-070) obsahuje – open question je zastaralá.
- Hlášky „po schválení profil“ (bez „u“) a „Možné až po schválení názvu profilu“ (místo „profilu“) – nekonzistence textací.
- Text stránky Detail nepopisuje interakci s kliknutím na tlačítko Možnosti u neaktivního profilu a u stavů se zablokovaným logem (jen že je dostupné).
- Otevřené otázky přímo v textu: dopad přepínačů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; co se stane s nabídkami a odpověďmi při smazání profilu.
- Odkazy na stránky, které nejsou v tomto batchi (Nastavení profilu – aktivace/deaktivace/smazání, Název profilu – změna, Firma – změna, Další údaje – úprava) – chování modalů není v dossieru doloženo.

## Poznámka pro krokovou vizualizaci
Centrální uzel `Detail profilu` s větvemi podle stavu:
- `Aktivní` → `Gear → Nastavení (Deaktivovat/Smazat)`, `Tužka → Úprava základních údajů (Firma/Název/Další údaje)`, `Možnosti → (Logo/Firma/Název/Další údaje)`;
- `Neaktivní (schválený)` → `Gear → Nastavení (Aktivovat/Smazat)`;
- `Bez loga` → dropzóna `+` → `Logo – přidání`;
- `Odeslaný ke schválení` → pruh (oranžový) → `Gear/Nastavení (vše disabled s hláškou)`, `Tužka (Firma/Název zamčené, Další údaje editovatelné)`, `Možnosti (Firma/Název zamčené, Logo/Další údaje dostupné)`;
- `Logo zablokováno` → červený pruh → odkaz `Důvody a řešení` / `Možnosti → Logo → Úprava zablokovaného`;
- `Nové logo čeká na schválení` → oranžový pruh (logo zamčené);
- `Odblokování loga nebylo schváleno` → červený pruh → nahrát další logo;
- `Nový název čeká na schválení` → oranžový pruh (hlavička nový název, Základní údaje původní);
- `Nový název nebyl schválen` → červený pruh s kontakty → podpora.

## Tooling potřeba v Atrium
Model entity se stavovým automatem (stav profilu × stav názvu × stav loga) řídící viditelnost bannerů a dostupnost položek v modálních menu (disabled + oranžová vysvětlující hláška); banner komponenta (oranžová info / červená error s odkazem); modalové rozcestníkové menu; media placeholder s pravidly; příznaky zobrazení s info tooltipem.
