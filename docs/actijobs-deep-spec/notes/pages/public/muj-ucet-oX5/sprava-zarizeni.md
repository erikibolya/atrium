# Správa zařízení

- **ID:** `public/muj-ucet-oX5/sprava-zarizeni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/sprava-zarizeni
- **Důvěryhodnost:** vysoká — pět aktuálních screenshotů (2026-12) pokrývá seznam zařízení, oba potvrzovací modaly i oba výsledkové stavy a přesně odpovídá textu (drobná odchylka jen „s tohoto“ vs. „z tohoto“).

## Shrnutí
Správa zařízení, na kterých je uchazečský účet přihlášen — seznam zařízení s prohlížečem a lokalitou, označení aktuálního zařízení a odhlášení jednoho zařízení nebo všech zařízení s potvrzením a výsledkovou hláškou. Otevírá se v „Můj účet → Nastavení účtu → Správa zařízení“.

## Aktéři a oprávnění
- Přihlášený uchazeč — vidí všechna svá přihlášená zařízení, může odhlásit jednotlivé zařízení i všechna zařízení.
- Aktuální zařízení je označené štítkem „Toto zařízení“ (bez tlačítka odhlásit).
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
- **Seznam zařízení** (důkaz: obrázek 1 `nast-zarizeni-public.png`):
  - Header s logem „ActiJobs“ vlevo; vpravo ohraničený blok s hamburger menu (vlevo), svislou čárou a uživatelem „frantisek.navak“ (ikona osoby) — oproti jiným obrazovkám je pořadí hamburger/uživatel prohozené.
  - Breadcrumb: „ActiJobs - Můj účet - Nastavení účtu - Správa zařízení“ (poslední tučně).
  - Bílá karta se třemi řádky oddělenými linkami:
    1. „Windows PC/Chrome 5.12.3“, podtitulek šedě „Praha, Česká Republika“, vpravo magentový/berry badge „Toto zařízení“.
    2. „IOS 17.1 Iphone/Chrome 5.12.3“, „Praha, Česká Republika“, vpravo ohraničené čtvercové tlačítko s teal ikonou napájení (odhlásit).
    3. „Windows PC/Chrome 5.12.3“, „Praha, Česká Republika“, vpravo stejné tlačítko s ikonou napájení.
  - Pod řádky uprostřed ohraničené tlačítko „Odhlásit všechny“ s ikonou napájení.
  - Pozadí světle šedé; dole patička „Pro firmy“ (teal tlačítko), „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Kontakt“; pod tím ikony Facebook a Instagram (šedé), „Copyright © 2015 ActiUnit s.r.o.“ (bez loga ActiUnit).
- **Potvrzení odhlášení jednoho zařízení** (důkaz: obrázek 2 `nast-odhlaseni-01.png`):
  - Modal „Odhlášení ze zařízení“ s X vpravo nahoře; text „Opravdu si přejete odhlásit se z tohoto zařízení ?“; tučně název zařízení „Windows PC/Chrome 5.12.3“; dole tlačítka „Zrušit“ (bílé ohraničené) a „Odhlásit“ (teal).
- **Výsledek odhlášení jednoho zařízení** (důkaz: obrázek 3 `nast-odhlaseni-04.png`):
  - Modal „Odhlášení ze zařízení“; zelené kruhové potvrzení (check v světle zeleném kruhu); text „Byl jste odhlášen s tohoto zařízení“; tučně „Windows PC/Chrome 5.12.3“; dole velké teal tlačítko „Ok“.
- **Potvrzení odhlášení všech zařízení** (důkaz: obrázek 4 `nast-odhlaseni-02.png`):
  - Modal „Odhlášení ze všech zařízení“ s X; text „Opravdu si přejete odhlásit se ze všech zařízení ?“; tlačítka „Zrušit“ / „Odhlásit“.
- **Výsledek odhlášení všech zařízení** (důkaz: obrázek 5 `nast-odhlaseni-03.png`):
  - Modal „Odhlášení ze všech zařízení“; zelené check; text „Byl jste odhlášen ze všech vašich zařízení“; tlačítko „Ok“; bez názvu zařízení.
- Modaly mají šedý overlay a bílou zaoblenou kartu; hlavička modalu oddělená linkou, patička s tlačítky na světle šedém pásu.

## Uživatelský průběh (kroky)
1. Uživatel jde v „Můj účet → Nastavení účtu → Správa zařízení“ → systém zobrazí seznam přihlášených zařízení (prohlížeč + verze, lokalita) a aktuální zařízení označí štítkem „Toto zařízení“.
2. Uživatel klikne na tlačítko s ikonou napájení u konkrétního zařízení → systém otevře modal „Odhlášení ze zařízení“ s dotazem „Opravdu si přejete odhlásit se z tohoto zařízení ?“ a názvem zařízení.
3. Uživatel klikne na „Zrušit“ (nebo X) → modal se zavře, zařízení zůstává přihlášené.
4. Uživatel klikne na „Odhlásit“ → systém zařízení odhlásí a zobrazí výsledkový modal „Byl jste odhlášen s tohoto zařízení“ s názvem zařízení a tlačítkem „Ok“.
5. Uživatel klikne na „Ok“ → modal se zavře, seznam zařízení se aktualizuje (odebrané zařízení zmizí — předpoklad).
6. Uživatel klikne na „Odhlásit všechny“ → systém otevře modal „Odhlášení ze všech zařízení“ s dotazem „Opravdu si přejete odhlásit se ze všech zařízení ?“.
7. Uživatel klikne na „Zrušit“ (nebo X) → modal se zavře bez akce.
8. Uživatel klikne na „Odhlásit“ → systém odhlásí všechna zařízení a zobrazí modal „Byl jste odhlášen ze všech vašich zařízení“ s tlačítkem „Ok“ → po „Ok“ uzavření (následné přesměrování na login není doloženo).

## Formuláře, pole a tabulky
- **Tabulka/seznam zařízení**: řádky s názvem zařízení (např. „Windows PC/Chrome 5.12.3“, „IOS 17.1 Iphone/Chrome 5.12.3“), lokalitou („Praha, Česká Republika“), akcí vpravo (badge „Toto zařízení“ nebo tlačítko odhlásit s ikonou napájení).
- **Akce**: „Odhlásit všechny“ (dole uprostřed), potvrzovací modaly s tlačítky „Zrušit“ / „Odhlásit“, výsledkové modaly s „Ok“ a X.

## Pravidla a validace
- Aktuální zařízení je vizuálně odlišeno štítkem „Toto zařízení“ a nemá tlačítko odhlásit (nelze se odhlásit „sám ze sebe“ tímto řádkem).
- Odhlášení jednoho zařízení vyžaduje potvrzení s názvem zařízení.
- Odhlášení všech zařízení vyžaduje potvrzení bez výčtu zařízení.
- Po potvrzení vždy přijde výsledková hláška s check ikonou:
  - jedno zařízení: „Byl jste odhlášen s tohoto zařízení“ + název zařízení,
  - všechna zařízení: „Byl jste odhlášen ze všech vašich zařízení“.

## Navigace a vazby
- Vstup: „Můj účet → Nastavení účtu → Správa zařízení“.
- Související stránky: „Správa zasílaných e-mailů“, „Nastavení účtu“ (`rozcestnik-E4a`).
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Kontakt; sociální sítě FB + Instagram.

## Data a entity
- **Zařízení/session**: název prohlížeče + verze + OS („Windows PC/Chrome 5.12.3“, „IOS 17.1 Iphone/Chrome 5.12.3“), lokalita („Praha, Česká Republika“), příznak aktuální zařízení, možnost odhlášení (revokace session). Uživatel `frantisek.navak`.

## Obrázky (co na nich skutečně je)
1. **Správa zařízení – Public** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-zarizeni-public.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-zarizeni-public.png
   - Seznam tří zařízení (Windows PC/Chrome 5.12.3 aktuální s badge „Toto zařízení“; IOS 17.1 Iphone/Chrome 5.12.3; Windows PC/Chrome 5.12.3) s lokalitou „Praha, Česká Republika“, tlačítky napájení u neaktuálních a dole „Odhlásit všechny“.
   - Potvrzuje text (seznam, štítek, tlačítko).
2. **Odhlášení ze zařízení – potvrzení** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-odhlaseni-01.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-01.png
   - Modal „Odhlášení ze zařízení“: „Opravdu si přejete odhlásit se z tohoto zařízení ?“, „Windows PC/Chrome 5.12.3“, „Zrušit“ / „Odhlásit“.
   - Potvrzuje text.
3. **Odhlášení ze zařízení – výsledek** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-odhlaseni-04.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-04.png
   - Modal „Odhlášení ze zařízení“ s check ikonou: „Byl jste odhlášen s tohoto zařízení“, „Windows PC/Chrome 5.12.3“, „Ok“.
   - Potvrzuje text obsahově; drobný rozdíl v předložce (screenshot „s tohoto“ vs. text „z tohoto“).
4. **Odhlášení ze všech zařízení – potvrzení** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-odhlaseni-02.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-02.png
   - Modal „Odhlášení ze všech zařízení“: „Opravdu si přejete odhlásit se ze všech zařízení ?“, „Zrušit“ / „Odhlásit“.
   - Potvrzuje text.
5. **Odhlášení ze všech zařízení – výsledek** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-odhlaseni-03.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-odhlaseni-03.png
   - Modal „Odhlášení ze všech zařízení“ s check ikonou: „Byl jste odhlášen ze všech vašich zařízení“, „Ok“.
   - Potvrzuje text.

## Rozpory a otevřené otázky
- Gramatická odchylka výsledku jednoho zařízení: screenshot „Byl jste odhlášen s tohoto zařízení“ vs. text „z tohoto zařízení“.
- Není doloženo, co se stane po odhlášení všech zařízení (zda je odhlášen i aktuální uživatel a přesměrován na login), ani zda aktuální zařízení lze odhlásit jinak.
- Screenshot neukazuje, jak se seznam změní po odhlášení (zda řádek zmizí), ani chování při selhání.
- V hlavičce je pořadí hamburger/uživatel prohozené oproti ostatním screenshotům (kosmetická nekonzistence).

## Poznámka pro krokovou vizualizaci
- Uzly: `Můj účet → Nastavení účtu` → `Správa zařízení (seznam)` →
  - `Klik na odhlásit u zařízení` → `Modal Odhlášení ze zařízení (potvrzení)` → `Zrušit` → zpět do seznamu; `Odhlásit` → `Modal výsledek (check + název)` → `Ok` → `Seznam aktualizován`.
  - `Klik Odhlásit všechny` → `Modal Odhlášení ze všech zařízení (potvrzení)` → `Zrušit` → zpět; `Odhlásit` → `Modal výsledek (check)` → `Ok` → `Všechna zařízení odhlášena`.
- Speciální uzel: `Aktuální zařízení` (badge „Toto zařízení“, bez akce).

## Tooling potřeba v Atrium
- Seznam zařízení s badge aktuálního zařízení, destruktivní potvrzovací modaly (s parametrem názvu), výsledkové success modaly s check ikonou, refresh seznamu po akci, patička se sociálními ikonami.
