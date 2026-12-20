# Další údaje – úprava

- **ID:** `business/muj-ucet-sUe/dalsi-udaje-uprava`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/dalsi-udaje-uprava
- **Důvěryhodnost:** střední – text podrobně popisuje 7 kroků a 6 screenshotů je čitelných, ale modal „Typ profilu“ na screenshotu nemá patičku s potvrzením, rozsahy počtu zaměstnanců se překrývají (2 499) a chybí vysvětlení, zda ukončení nabídek platí jen pro změnu typu profilu.

## Shrnutí
Proces úpravy doplňkových údajů inzertního profilu – typu profilu (Přímý zaměstnavatel vs Personální/pracovní agentura), počtu zaměstnanců a oborů činnosti – z detailu profilu přes `Možnosti → Další údaje`. Změna typu profilu u profilu s inzerovanými nabídkami vynutí jejich ukončení (potvrzovací modal s checkboxem a červeným tlačítkem `Ukončit`), teprve poté se otevře vlastní výběr typu. Ostatní pole se vybírají v samostatných modálních pickerech a ukládají tlačítkem `Uložit`.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) na detailu inzertního profilu.
- `Další údaje` zůstávají dostupné i u profilu čekajícího na schválení (na rozdíl od Firma a Název profilu) – viz `Možnosti a základní údaje – stavy`.
- Změna typu profilu je podmíněna ukončením inzerovaných nabídek profilu.

## Obrazovky a stavy
1. **Modal „Úprava dalších údajů“** (obr. 1 `gaYimage.png`).
   - Hlavička „Úprava dalších údajů“ + teal kruh s X.
   - Tři povinná pole s tealovou hvězdičkou: `Typ profilu *` (select s hodnotou `Přímý zaměstnavatel` a chevronem), `Počet zaměstnanců *` (select `500 - 999`), `Obory činnosti *` (rámeček se štítkem `Gastronomie a pohostinství` s černým křížkem pro odebrání).
   - Patička: `Zpět` (bílý), `Uložit` (teal).
2. **Modal „Typ profilu“ – výběr** (obr. 2 `9gGimage.png`).
   - Hlavička „Typ profilu“ + X. Dvě radio možnosti s tučným názvem a šedým vysvětlujícím textem:
     - `Přímý zaměstnavatel` (selected) – „Zaměstnance sháníme pouze pro naši firmu jako přímý zaměstnavatel“.
     - `Personální/pracovní agentura` – „Zaměstnance sháníme za účelem výkonu práce pro jinou právnickou/fyzickou osobu nebo pro jiného zaměstnavatele.“
   - **Chybí patička s potvrzovacím tlačítkem** (na obrázku není žádné Zpět/Pokračovat/Uložit).
3. **Modal „Typ profilu“ – ukončení nabídek** (obr. 3 `Eiwimage.png`).
   - Text „Vzhledem k tomu že chcete upravit typ profilu je nutné ukončit všechny inzerované nabídky, které patří k tomuto profilu“ a otázka „Opravdu si přejete ukončit všechny nabídky k tomuto profilu ?“, název profilu `KFC`.
   - Oranžový checkbox label `Souhlasím s ukončení inzerovaných nabídek tohoto profilu` (nezaškrtnutý). Patička `Zpět` (bílý) a `Ukončit` (červené tlačítko).
4. **Modal „Typ profilu“ – nabídky ukončeny** (obr. 4 `mEvimage.png`).
   - Zelená fajfka, „Inzerované nabídky tohoto profilu byly úspěšně ukončeny.“, název `KFC`, jediné teal tlačítko `Přejít na úpravu typu profilu`.
5. **Modal „Počet zaměstnanců“** (obr. 5 `wnRimage.png`).
   - Hlavička „Počet zaměstnanců“ + X. Dva sloupce dlaždic s ikonou osoby a rozsahem: `0 - 9`, `10 - 19`, `20 - 49`, `50 - 99`, `100 - 249`, `250 - 499`, `500 - 999` (vybraný, teal rámeček + světle šedé pozadí), `1 000 - 1 499`, `1 500 - 1 999`, `2 000 - 2 499`, `2 499 - 2 999`, `3 000 - 3 999`, `4 000 - 4 499`, `5 000 - 9 999`, `10 000 +`.
6. **Modal „Obory činnosti“** (obr. 6 `Ur9image.png`).
   - Hlavička „Obory činnosti“ + X. Svislý seznam checkboxů oddělených linkami: Administrativa (zaškrtnuto, teal), Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a podnikové finance, Elektrotechnika, Energetika, Farmacie, Gastronomie a stravování, Hutnictví (seznam je v screenshotu uříznutý, pokračuje…). Dole teal tlačítko `Uložit`. Lze vybrat více oborů.
7. **Uložení** – návrat do modalu „Úprava dalších údajů“ → `Uložit` → změny se uloží, modal se zavře a detail profilu se překreslí s novými údaji.

## Uživatelský průběh (kroky)
1. Detail profilu → `Možnosti` → `Další údaje` → modal `Úprava dalších údajů` (3 povinná pole, `Zpět` / `Uložit`).
2. Klik na `Typ profilu` → modal `Typ profilu` s dvěma radio možnostmi a vysvětlením; (výběr potvrzení nejasné – chybí patička).
3. Podmínka: mění se typ profilu a k profilu existují inzerované nabídky → modal s varováním a otázkou „Opravdu si přejete ukončit všechny nabídky k tomuto profilu?“ + povinný checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu`, tlačítka `Zpět` / `Ukončit` (červené).
   - Validace: bez zaškrtnutí souhlasu nesmí být ukončení možné. Uložení typu bez ukončení nabídek nesmí projít.
4. Klik `Ukončit` → hlášení „Inzerované nabídky tohoto profilu byly úspěšně ukončeny.“ + tlačítko `Přejít na úpravu typu profilu` → otevře vlastní výběr typu (krok 2).
   - Větev: `Zpět` → návrat bez ukončení.
5. Klik na `Počet zaměstnanců` → modal s dvousloupcovou mřížkou rozsahů; klik na rozsah jej vybere (teal rámeček).
6. Klik na `Obory činnosti` → modal se seznamem oborů a checkboxy; vybrat více oborů → `Uložit` → návrat do `Úprava dalších údajů`, ve štítcích se zobrazí vybrané obory (lze odebrat křížkem).
7. Klik `Uložit` v `Úprava dalších údajů` → uložení, zavření modalu, detail profilu s novými údaji.
- Větev `Zpět` v hlavním modalu = zavření bez uložení.

## Formuláře, pole a tabulky
- **Úprava dalších údajů:** `Typ profilu *` (select: Přímý zaměstnavatel / Personální/pracovní agentura), `Počet zaměstnanců *` (select s pickerem rozsahů), `Obory činnosti *` (multi-select štítky s křížkem, picker checkboxů). Tlačítka `Zpět`, `Uložit`.
- **Typ profilu:** radio 2 možnosti s vysvětlením; potvrzovací modal s checkboxem `Souhlasím s ukončení inzerovaných nabídek tohoto profilu` a tlačítky `Zpět` / `Ukončit`.
- **Počet zaměstnanců:** mřížka 2 sloupců × 8 řádků dlaždic s ikonou osoby; hodnoty: 0-9, 10-19, 20-49, 50-99, 100-249, 250-499, 500-999, 1000-1499, 1500-1999, 2000-2499, 2499-2999, 3000-3999, 4000-4499, 5000-9999, 10000+.
- **Obory činnosti:** seznam checkboxů (min. viditelných 12: Administrativa … Hutnictví), tlačítko `Uložit`.

## Pravidla a validace
- Všechna tři pole v `Úprava dalších údajů` jsou povinná (hvězdička).
- Změna typu profilu + existence inzerovaných nabídek → povinné ukončení všech nabídek profilu před vlastním výběrem typu; bez zaškrtnutí souhlasu nelze ukončit; samotné uložení typu bez ukončení nabídek nesmí projít.
- Teprve po ukončení nabídek se otevře vlastní výběr typu (přes tlačítko `Přejít na úpravu typu profilu`).
- Obory činnosti: lze vybrat více hodnot, zobrazené jako štítky s křížkem pro odebrání; výběr probíhá v samostatném okně.
- Po uložení se modal zavře a detail profilu se překreslí.

## Navigace a vazby
- Vstup: detail profilu → `Možnosti` → `Další údaje`.
- Souvisí: `Firma – změna`, `Název profilu – změna`, `Stavy a pravidla`, `Možnosti a základní údaje – stavy`.
- Vazba na nabídky profilu (jejich ukončení) – odkaz na sekci Nabídky / Neaktivní.

## Data a entity
- Inzertní profil (typ: Přímý zaměstnavatel / Personální-pracovní agentura, počet zaměstnanců – rozsah, obory činnosti – množina), inzerované nabídky profilu (stav → ukončené), číselník oborů činnosti a rozsahů počtu zaměstnanců.

## Obrázky (co na nich skutečně je)
1. **Úprava dalších údajů** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/gaYimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/gaYimage.png – modal se třemi povinnými poli: Typ profilu `Přímý zaměstnavatel`, Počet zaměstnanců `500 - 999`, Obory činnosti štítek `Gastronomie a pohostinství ×`; Zpět / Uložit. Potvrzuje krok 1 a 7.
2. **Typ profilu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/9gGimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/9gGimage.png – modal „Typ profilu“: radio Přímý zaměstnavatel (selected) s vysvětlením, radio Personální/pracovní agentura s vysvětlením; **bez patičky**. Potvrzuje krok 2, rozchází se s předpokladem potvrzovacích tlačítek (chybí).
3. **Typ profilu – ukončení nabídek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Eiwimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Eiwimage.png – varování o nutnosti ukončit inzerované nabídky, otázka, profil KFC, nezaškrtnutý oranžový checkbox Souhlasím…, Zpět + červené Ukončit. Potvrzuje krok 3; rozpor: červené `Ukončit` je aktivní i bez zaškrtnutí.
4. **Typ profilu – nabídky ukončeny** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/mEvimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/mEvimage.png – zelená fajfka, „Inzerované nabídky tohoto profilu byly úspěšně ukončeny.“, KFC, tlačítko `Přejít na úpravu typu profilu`. Potvrzuje krok 4.
5. **Počet zaměstnanců** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/wnRimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wnRimage.png – mřížka 15 rozsahů (2 sloupce, poslední řádek jen `10 000 +`), vybraný `500 - 999` orámovaný teal. Potvrzuje krok 5 včetně překryvu 2 000–2 499 / 2 499–2 999.
6. **Obory činnosti** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Ur9image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Ur9image.png – seznam checkboxů Administrativa (zaškrtnuto) až Hutnictví, tlačítko Uložit. Potvrzuje krok 6; rozchází se s krokem 1 (na obr. 1 je vybraný štítek Gastronomie a pohostinství, na obr. 6 je zaškrtnutá Administrativa) a seznam je zobrazen jen po Hutnictví (zbytek mimo viewport).

## Rozpory a otevřené otázky
- Jak se potvrzuje výběr typu profilu? Screenshot modalu „Typ profilu“ nemá patičku (chybí Zpět/Pokračovat/Uložit) – zda stačí klik na možnost, není jasné.
- Jsou rozsahy počtu zaměstnanců správně? Mezi `2 000 - 2 499` a `2 499 - 2 999` se překrývá hodnota 2 499 – potvrdit, zda je to chyba mockupu.
- Má se ukončení nabídek provést i při změně počtu zaměstnanců nebo oborů, nebo jen při změně typu profilu? Text uvádí jen typ profilu.
- Na screenshotu 3 je červené `Ukončit` aktivní i bez zaškrtnutého checkboxu (obdobně jako u Firmy), text přitom tvrdí, že bez souhlasu ukončení nesmí být možné.
- Neúplný seznam oborů činnosti (screenshot končí na Hutnictví; v textu je „…“).
- Nesoulad mockup dat: obr. 1 má vybraný obor Gastronomie, obr. 6 Administrativu; profil se jmenuje KFC (obr. 3–4), ale v úpravě nefiguruje název profilu.

## Poznámka pro krokovou vizualizaci
- Uzel `Možnosti → Další údaje` → `Modal Úprava dalších údajů (3 povinná pole)`.
- Akce `Klik Typ profilu` → `Modal Typ profilu (radio Přímý zaměstnavatel / Personální agentura)`.
- Podmíněná hrana (změna typu + existují inzerované nabídky) → `Modal Typ profilu – ukončení nabídek (checkbox + červené Ukončit)`.
- Hrana `Zaškrtnout + Ukončit` → `Nabídky ukončeny (zelená fajfka, Přejít na úpravu typu profilu)` → `Výběr Typu profilu`.
- Akce `Klik Počet zaměstnanců` → `Picker mřížky rozsahů` → výběr → zpět do hlavního modalu.
- Akce `Klik Obory činnosti` → `Picker checkboxů oborů` → `Uložit` → štítky v hlavním modalu.
- Hrana `Uložit` (hlavní modal) → `Detail profilu aktualizován`; hrana `Zpět` → zavření bez uložení.

## Tooling potřeba v Atrium
- Víceúrovňové modální pickery (modal nad modalem), mřížka voleb s jednotlivým výběrem, multi-select checkbox seznam, štítky s odebráním, podmíněný blokující modal (povinný checkbox + destruktivní červené tlačítko) a vázaný side-effect (ukončení nabídek).
- Číselníky rozsahů a oborů činnosti; validace povinných polí.
