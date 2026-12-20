# Možnosti

- **ID:** `business/muj-ucet-sUe/moznosti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti
- **Důvěryhodnost:** vysoká – text přesně sedí na dva screenshoty modalů (ae5image, cKYimage), které jsou shodné s obrázky na stránce Detail.

## Shrnutí
Modální okno „Možnosti“ je rozcestník úprav inzertního profilu (Logo, Firma, Název profilu, Další údaje). Nabídka dostupných položek se řídí stavem profilu – u profilu čekajícího na schválení jsou Firma a Název profilu uzamčené s vysvětlující hláškou. Zároveň slouží jako rozcestník dokumentace procesů.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – otevírá modal tlačítkem „··· Možnosti“ na detailu profilu; může vstoupit jen do dostupných položek.
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
### 1. Možnosti – vše dostupné (aktivní nebo běžně neaktivní profil)
Dokázáno obrázkem 1 (`ae5image.png`).
- Modal na šedém pozadí, bílá karta se zaoblenými rohy: nadpis „Možnosti“ vlevo, teal kruhové X vpravo.
- Čtyři řádky oddělené linkami, každý s ikonou vlevo, názvem a šedým podtitulem:
  - „Logo“ / „Úprava nebo smazání loga“ (ikona obrázku)
  - „Firma“ / „Výběr z vašich firem“ (ikona budovy)
  - „Název profilu“ / „Podle firmy nebo vlastní“ (ikona dokumentů)
  - „Další údaje“ / „Typ profilu, počet zaměstnanců a obory činnosti“ (ikona seznamu)

### 2. Možnosti – uzamčené položky (profil čeká na schválení)
Dokázáno obrázkem 2 (`cKYimage.png`).
- Stejný modal; „Logo“ a „Další údaje“ jsou aktivní (černý text, ikony).
- „Firma“ a „Název profilu“ jsou šedé (disabled) a pod nimi oranžová hláška „Možné až po schválení názvu profilu“ (stejná u obou).

## Uživatelský průběh (kroky)
1. Na detailu profilu klik „··· Možnosti“ → otevře se modal „Možnosti“.
2. Aktivní / běžně neaktivní profil → všechny čtyři položky dostupné.
3. Profil čeká na schválení → Firma a Název profilu nedostupné s hláškou „Možné až po schválení názvu profilu“; dostupné zůstávají Logo a Další údaje.
4. Klik „Logo“ → procesy Logo – přidání / úprava / úprava zablokovaného / smazání.
5. Klik „Firma“ → Firma – změna; klik „Název profilu“ → Název profilu – změna (Dle firmy i Vlastní).
6. Klik „Další údaje“ → Další údaje – úprava (typ profilu, počet zaměstnanců, obory).
7. Zavření křížkem X → návrat na detail.

## Formuláře, pole a tabulky
Modal – seznam položek:
| Položka | Podtitulek | Ikona | Stav |
|---|---|---|---|
| Logo | Úprava nebo smazání loga | obrázek | vždy dostupné |
| Firma | Výběr z vašich firem | budova | disabled při čekání na schválení („Možné až po schválení názvu profilu“) |
| Název profilu | Podle firmy nebo vlastní | dokumenty | disabled při čekání na schválení (stejná hláška) |
| Další údaje | Typ profilu, počet zaměstnanců a obory činnosti | seznam | vždy dostupné |

## Pravidla a validace
- Nabídka položek se řídí stavem profilu.
- U profilu čekajícího na schválení jsou Firma a Název profilu uzamčené s textací „Možné až po schválení názvu profilu“; Logo a Další údaje zůstávají.
- U aktivního nebo běžně neaktivního profilu jsou dostupné všechny položky.
- Pozn.: hláška mluví o „schválení názvu profilu“, ale uzamčení se týká schválení celého profilu (nekonzistence – sjednotit na „po schválení profilu“).

## Navigace a vazby
- Do: Detail profilu → tlačítko „··· Možnosti“.
- Z: Logo – přidání, Logo – úprava, Logo – úprava zablokovaného, Logo – smazání; Firma – změna; Název profilu – změna; Další údaje – úprava; Nastavení profilu – aktivace, deaktivace, smazání; Stavy a pravidla (interní) – ve stránce jako rozcestník dokumentace (ne nezbytně položky modalu).

## Data a entity
Inzertní profil (stav schvalování), logo, firma, název profilu, další údaje (typ profilu, počet zaměstnanců, obory činnosti).

## Obrázky (co na nich skutečně je)
1. **Možnosti – vše dostupné** – `.../2026-11/scaled-1680-/ae5image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ae5image.png – modal „Možnosti“ se 4 aktivními položkami a popisky. Potvrzuje text.
2. **Možnosti – uzamčené položky** – `.../2026-11/scaled-1680-/cKYimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cKYimage.png – Firma a Název profilu šedé s oranžovou hláškou „Možné až po schválení názvu profilu“, Logo a Další údaje aktivní. Potvrzuje text.

## Rozpory a otevřené otázky
- Text hlášky „Možné až po schválení názvu profilu“ je v rozporu s logikou (blokace kvůli schvalování profilu, ne jen názvu) – sama stránka Detail to označuje jako nekonzistenci.
- Stránka nepopisuje, zda se u zablokovaného loga / čekajícího nového loga / čekajícího nového názvu mění nabídka Možností (detail ukazuje jen běžné a „čeká na schválení profilu“ stavy).
- Není popsáno, co se stane po kliknutí na disabled položku (žádná akce?) a zda jde o tlačítko nebo jen řádek.
- Rozcestník „Procesy“ na stránce obsahuje i „Nastavení profilu – aktivace, deaktivace, smazání“ a „Stavy a pravidla (interní)“, které na screenshotu modalu nejsou – jsou to jen odkazy v dokumentaci, ne položky UI.

## Poznámka pro krokovou vizualizaci
Uzel `Detail profilu → Klik ··· Možnosti → Modal Možnosti`; dvě varianty obsahu: `vše dostupné` (Logo, Firma, Název profilu, Další údaje) a `čeká na schválení` (Logo ✓, Firma disabled + hláška, Název profilu disabled + hláška, Další údaje ✓); hrany z aktivních položek do procesů Logo / Firma / Název / Další údaje; X → zpět na Detail.

## Tooling potřeba v Atrium
Kontextové modální menu s položkami, podtitulky, ikonami a stavem disabled + oranžovou vysvětlující hláškou řízeným stavem entity.
