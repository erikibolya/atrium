# Nepodmíněný

- **ID:** `business/nakup-sluzeb/nepodmineny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nepodmineny
- **Důvěryhodnost:** střední — screenshot potvrzuje potvrzovací modal „Promokód byl přidán“, ale text mluví o „slevě“, zatímco screenshot ukazuje bonus „10 000 AB k objednávce zdarma“; liší se i velikost písmen v kódu (text „CZ-06-24-Ab-1“ vs screenshot „CZ-06-24-AB-1“).

## Shrnutí
Stránka popisuje nepodmíněný promo kód, který se při zadání v objednávce uplatní ihned bez nutnosti nákupu konkrétního balíčku. Po uplatnění se zobrazí potvrzovací modal s kódem a bonusem a hodnota se ihned projeví v souhrnu i rekapitulaci objednávky.

## Aktéři a oprávnění
- Přihlášený zástupce firmy (ActiJobs Business) v objednávce, který zadává promo kód.
- Nepřihlášený uživatel tuto obrazovku nevidí.
- Role admin/běžný uživatel nejsou na stránce řešeny.

## Obrazovky a stavy
1. **Potvrzení uplatnění nepodmíněného kódu** (obr. 1 `Rc3image.png`): modal „Promokód“ s teal zavíracím křížkem v hlavičce. Uprostřed zelená kruhová ikona se zaškrtnutím, pod ní tučně **„Promokód byl přidán“**, dále kód **„CZ-06-24-AB-1“**, šedý podtitul **„10 000 AB k objednávce zdarma“**. Dole široké teal tlačítko **„OK“**.
2. **Stav po potvrzení OK** (pouze text): sleva/bonus se okamžitě projeví v souhrnu i v rekapitulaci objednávky. Screenshot souhrnu s uplatněným kódem na stránce není.

## Uživatelský průběh (kroky)
1. Uživatel zadá nepodmíněný promo kód do formuláře objednávky → systém kód uplatní přímo (bez výběru balíčku) → zobrazí modal „Promokód“ se zeleným checkem, textem „Promokód byl přidán“, kódem „CZ-06-24-AB-1“ a bonusem „10 000 AB k objednávce zdarma“.
2. Uživatel klikne „OK“ (nebo křížek) → modal se zavře → sleva/bonus se ihned projeví v souhrnu i v rekapitulaci objednávky.

## Formuláře, pole a tabulky
- Vstup pro promo kód (na screenshotu není vidět; popsaný textem).
- Potvrzovací modal: titulek „Promokód“, ikona úspěchu, text „Promokód byl přidán“, kód, popis bonusu, tlačítko „OK“, zavírací křížek.

## Pravidla a validace
- Kód není podmíněný nákupem → uplatní se přímo.
- Po uplatnění se výhoda okamžitě projeví v souhrnu i v rekapitulaci objednávky.
- Příklad kódu: CZ-06-24-AB-1 (screenshot) / CZ-06-24-Ab-1 (text).
- Bonus dle screenshotu: „10 000 AB k objednávce zdarma“ (text obecně mluví o „slevě“).

## Navigace a vazby
- Modal v rámci objednávky/nákupu služeb (kniha Nákup služeb).
- Související stránka: **Podmíněný** (`https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/podmineny`).
- Po „OK“ návrat do objednávky (souhrn/rekapitulace).

## Data a entity
- Promo kód (nepodmíněný), popis bonusu (10 000 AB zdarma), objednávka (souhrn, rekapitulace).

## Obrázky (co na nich skutečně je)
1. **Nepodmíněný promo kód** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Rc3image.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Rc3image.png
   - **Co je na obrázku:** modal „Promokód“ se zelenou check ikonou, textem „Promokód byl přidán“, kódem „CZ-06-24-AB-1“, šedým textem „10 000 AB k objednávce zdarma“ a teal tlačítkem „OK“; v hlavičce teal křížek.
   - **Potvrzuje** text v existenci potvrzovacího modalu „Promokód byl přidán“ s kódem a tlačítkem OK. **Rozchází se** v obsahu výhody (text „sleva“ vs screenshot „10 000 AB k objednávce zdarma“) a v zápisu kódu (Ab vs AB).

## Rozpory a otevřené otázky
- Text: „po uplatnění se **sleva** okamžitě projeví v souhrnu i v rekapitulaci“ vs screenshot: „10 000 AB k objednávce zdarma“ (bonus ActiBonů, ne přímá sleva).
- Kód: text „CZ-06-24-Ab-1“ vs screenshot „CZ-06-24-AB-1“.
- Chybí screenshot formuláře pro zadání kódu a screenshot souhrnu/rekapitulace po uplatnění.

## Poznámka pro kroková vizualizace
- `Zadání nepodmíněného promo kódu → okamžité uplatnění → Modal „Promokód“: „Promokód byl přidán“ / CZ-06-24-AB-1 / „10 000 AB k objednávce zdarma“`.
- `Klik OK → Souhrn a rekapitulace objednávky přepočteny (sleva/bonus)`.

## Tooling potřeba v Atrium
- Success modal s kódem a bonusem; stavový přepočet souhrnu/rekapitulace objednávky.
- Typy promo kódů (nepodmíněný vs podmíněný vs nabídka na míru) jako společný model.
