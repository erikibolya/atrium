# Možnosti a základní údaje – stavy

- **ID:** `business/muj-ucet-sUe/moznosti-a-zakladni-udaje-stavy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-a-zakladni-udaje-stavy
- **Důvěryhodnost:** vysoká – přehledová stránka stavů dvou menu, doložená 4 čitelnými screenshoty; text sám upozorňuje na dvě jazykové nekonzistence hlášek.

## Shrnutí
Přehled stavů dvou oken, ze kterých se otevírají dílčí procesy úpravy profilu: okno `Možnosti` a okno `Úprava základních údajů`. Slouží k rychlé orientaci, které položky jsou dostupné u aktivního/běžně neaktivního profilu a které se uzamknou, když profil čeká na schválení. Uzamčené položky jsou šedé s oranžovou hláškou místo popisku.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) na detailu inzertního profilu.
- Dostupnost položek závisí na stavu profilu (aktivní / běžně neaktivní vs. čeká na schválení).
- U profilu čekajícího na schválení zůstávají dostupné `Logo` a `Další údaje`; `Firma` a `Název profilu` jsou uzamčené.

## Obrazovky a stavy
1. **Okno „Možnosti“ – vše dostupné** (obr. 1 `ae5image.png`).
   - Bílý modal „Možnosti“ + teal kruh s X. Čtyři řádky oddělené linkami, každý s černou ikonou, tučným názvem a šedým popiskem:
     - ikona obrázku + `Logo` – „Úprava nebo smazání loga“
     - ikona budovy + `Firma` – „Výběr z vašich firem“
     - ikona dokumentu + `Název profilu` – „Podle firmy nebo vlastní“
     - ikona seznamu + `Další údaje` – „Typ profilu, počet zaměstnanců a obory činností“
2. **Okno „Možnosti“ – uzamčené položky** (obr. 2 `cKYimage.png`).
   - `Logo` a `Další údaje` beze změny (černé, dostupné).
   - `Firma` a `Název profilu` jsou šedé (ikona i label) a místo popisku mají oranžovou hlášku **„Možné až po schválení názvu profilu“**.
3. **Okno „Úprava základních údajů“ – vše dostupné** (obr. 3 `ltvimage.png`).
   - Bílý modal „Úprava základních údajů“ + X. Tři řádky s ikonami:
     - `Firma` – „Výběr z vašich firem“ (ikona budovy)
     - `Název profilu` – „Podle firmy nebo vlastní“ (ikona dokumentu)
     - `Další údaje` – „Typ profilu, počet zaměstnanců a obory činnosti“ (ikona seznamu)
4. **Okno „Úprava základních údajů“ – uzamčené položky** (obr. 4 `Neoimage.png`).
   - `Firma` šedá s oranžovou hláškou **„Úprava firmy bude možná až po schválení profil“**.
   - `Název profilu` šedý s oranžovou hláškou **„Úprava názvu bude možná až po schválení profil“**.
   - `Další údaje` zůstávají černé/dostupné s popiskem „Typ profilu, počet zaměstnanců a obory činnosti“.

## Uživatelský průběh (kroky)
- Vstup do okna `Možnosti` (z detailu profilu, dle souvisejících stránek přes `Možnosti` v detailu profilu):
  - Stav aktivní/běžně neaktivní: všechny 4 položky dostupné → klik na `Logo` / `Firma` / `Název profilu` / `Další údaje` → otevře příslušný dílčí proces (logo, změna firmy, změna názvu, úprava dalších údajů).
  - Stav čeká na schválení: `Firma` a `Název profilu` šedé s hláškou → nelze otevřít; `Logo` a `Další údaje` fungují.
- Vstup do okna `Úprava základních údajů`:
  - Stav aktivní/běžně neaktivní: `Firma`, `Název profilu`, `Další údaje` dostupné.
  - Stav čeká na schválení: `Firma` a `Název profilu` šedé s hláškou; `Další údaje` dostupné.
- `X` v hlavičce = zavření okna.

## Formuláře, pole a tabulky
- Nejde o formulář, ale o seznam řádků: ikona + tučný název položky + šedý podtitulek; v uzamčeném stavu šedá ikona/název + oranžová hláška místo podtitulku.
- Okno `Možnosti`: 4 položky (Logo, Firma, Název profilu, Další údaje).
- Okno `Úprava základních údajů`: 3 položky (Firma, Název profilu, Další údaje).

## Pravidla a validace
- Pravidlo dostupnosti:
  - Aktivní / běžně neaktivní profil → vše dostupné v obou oknech.
  - Profil čeká na schválení → v `Možnosti` uzamčeny `Firma` a `Název profilu` s hláškou „Možné až po schválení názvu profilu“; v `Úprava základních údajů` uzamčeny `Firma` a `Název profilu` s hláškami „Úprava firmy bude možná až po schválení profil“ a „Úprava názvu bude možná až po schválení profil“; `Logo` a `Další údaje` vždy dostupné.
- Uzamčení se ve skutečnosti týká celého profilu (čeká na schválení), ne jen názvu profilu.

## Navigace a vazby
- Související stránky: `Logo – přidání / úprava / úprava zablokovaného / smazání`, `Firma – změna`, `Název profilu – změna`, `Další údaje – úprava`, `Nastavení profilu – aktivace, deaktivace, smazání`, `Stavy a pravidla`.
- Odtud se otevírají dílčí modaly/procesy úpravy profilu.

## Data a entity
- Inzertní profil (stav: aktivní / neaktivní / čeká na schválení; logo, firma, název, typ profilu, počet zaměstnanců, obory činnosti).

## Obrázky (co na nich skutečně je)
1. **Možnosti – vše dostupné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ae5image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ae5image.png – modal Možnosti se 4 řádky: Logo („Úprava nebo smazání loga“), Firma („Výběr z vašich firem“), Název profilu („Podle firmy nebo vlastní“), Další údaje („Typ profilu, počet zaměstnanců a obory činností“). Potvrzuje text.
2. **Možnosti – uzamčené položky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/cKYimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cKYimage.png – Logo a Další údaje dostupné; Firma a Název profilu šedé s oranžovou hláškou „Možné až po schválení názvu profilu“. Potvrzuje text.
3. **Úprava základních údajů – vše dostupné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ltvimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ltvimage.png – modal Úprava základních údajů: Firma („Výběr z vašich firem“), Název profilu („Podle firmy nebo vlastní“), Další údaje („Typ profilu, počet zaměstnanců a obory činnosti“). Potvrzuje text.
4. **Úprava základních údajů – uzamčené položky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Neoimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Neoimage.png – Firma šedá s „Úprava firmy bude možná až po schválení profil“, Název profilu šedý s „Úprava názvu bude možná až po schválení profil“, Další údaje dostupné. Potvrzuje text včetně chybějící koncovky.

## Rozpory a otevřené otázky
- Nekonzistence hlášky v okně Možnosti: „Možné až po schválení **názvu** profilu“, ale uzamčení se týká celého profilu (čeká na schválení).
- V okně Úprava základních údajů chybí koncovka: „po schválení profil“ místo „po schválení profilu“ (u obou hlášek).
- Okno Úprava základních údajů nemá between obrázky zdroj vstupu (kde přesně se otevírá) – vyplývá jen ze souvisejících stránek.
- Stránka neřeší, jak se profil dostane do stavu „aktivní“ vs „běžně neaktivní“ (řeší stránka Nastavení).

## Poznámka pro krokovou vizualizaci
- Uzel `Detail profilu` → akce `Možnosti` → `Okno Možnosti`.
- Větev `Profil aktivní/neaktivní`: `Možnosti (Logo, Firma, Název profilu, Další údaje – vše enabled)` → hrany na `Logo proces`, `Firma – změna`, `Název profilu – změna`, `Další údaje – úprava`.
- Větev `Profil čeká na schválení`: `Možnosti (Logo enabled, Firma disabled + hláška, Název profilu disabled + hláška, Další údaje enabled)`.
- Obdobně `Okno Úprava základních údajů` se stavy `vše dostupné` vs `Firma/Název profilu disabled + hláška, Další údaje enabled`.

## Tooling potřeba v Atrium
- Model menu s položkami, které lze podmíněně zašednout a nahradit podtitulek oranžovou hláškou podle stavu entity (stavový automat profilu); evidence, které položky jsou vázané na stav "čeká na schválení".
