# Detail inzerenta – ActiBony

- **ID:** `admin/inzerenti-vap/detail-inzerenta-actibony`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-actibony
- **Důvěryhodnost:** střední – 8 mockupů pokrývá přehled i celý tok editace (formulář → potvrzení přidání/odebrání → hotovo), ale obsahuje několik přiznaných chyb: breadcrumb „Firmy · Detail firmy · ActiBony“ místo Inzerenti, checkbox „Potvrzuji, že chci odebrat AB“ i při přidávání, formulace „této firmě“ místo inzerenta a nesčítající se součty v kartách. Text to vše uvádí v Poznámkách.

## Shrnutí
Tab „ActiBony“ v detailu inzerenta zobrazuje souhrn ActiBonů (Zakoupené, Získané, Využité, Zůstatek), souhrn placených inzercí (SILVER, GOLD, PLATINUM, Celkem) a historii transakcí s názvem, datem, uživatelem a částkou v AB (barevně odlišené přírůstky/úbytky). Tlačítkem „Editovat AB“ lze přidat nebo odebrat ActiBony přes formulář, potvrzení se zaškrtnutím a výsledkovou obrazovku. Otevírá se z detailu inzerenta nebo z menu Možnosti.

## Aktéři a oprávnění
- **Přihlášený administrátor** – prohlíží souhrny a transakce, otevírá „Editovat AB“ a přidává/odebírá ActiBony (s povinným potvrzením zaškrtnutím).
- **Inzerent (firma)** – subjekt transakcí; v textech akce vystupuje jako „tato firma“.
- **Nepřihlášený** – bez přístupu.
- Pozn.: dle Možnosti inzerenta je položka ActiBony nedostupná u Neověřeného / Nepodařilo se ověřit („Možné až po ověření identity“) a u Nedokončené registrace („Možné až po dokončení registrace“).

## Obrazovky a stavy
**1. Přehled ActiBonů (obr. 1, celá stránka):**
- Admin shell: top bar „Logo napis / Oznámení / Odhlášení“; sidebar Dashboard (oranžový text), Tikety, Inzerenti (aktivní teal), Inzerce, Promo kódy, Editace položek, Nastavení.
- Breadcrumb: „**Firmy · Detail firmy · ActiBony**“ (Firmy a Detail firmy teal odkazy).
- Dvě bílé karty vedle sebe:
  - „**Souhrn ActiBonů**“: Zakoupených `11 500 000 AB`, Získaných `13 000 AB`, Využitých `1 500 000 AB`, Zůstatek `10 123 523 AB`.
  - „**Souhrn placených inzercí**“: SILVER `11 500 000 AB`, GOLD `13 000 AB`, PLATINUM `1 500 000 AB`, Celkem `10 123 523 AB`.
- Karta „**Transakce**“: v hlavičce vpravo teal tlačítko „Editovat AB“. Seznam 5 řádků, každý: název transakce (tučný), datum+čas `01.03.2024 - 06:30`, jméno uživatele `František Konopásek` (bordó), vpravo ikona + částka AB (teal „+ 3 000 AB“ pro přírůstek, červená „− 3 000 AB“ pro úbytek):
  1. `Nákup ActiBonů` – 01.03.2024 - 06:30 – František Konopásek – + 3 000 AB.
  2. `Inzerce SILVER` – 01.03.2024 - 06:30 – František Konopásek – − 3 000 AB.
  3. `ActiBony ke členství` – 01.03.2024 - 06:30 – František Konopásek – + 3 000 AB.
  4. `Inzerce SILVER` – 01.03.2024 - 06:30 – František Konopásek – − 3 000 AB.
  5. `Inzerce SILVER` – 01.03.2024 - 06:30 – František Konopásek – − 3 000 AB.
- Dole uprostřed bílé tlačítko s ikonou seznamu „Zobrazit vše“.
- Pozn.: součty v kartách nesedí – 11 500 000 + 13 000 − 1 500 000 = 10 013 000 ≠ 10 123 523; text to přiznává.

**2. Editace ActiBonů – formulář (obr. 2):**
- Modal „Editace ActiBonů“ (bílé, zaoblené rohy, teal X vpravo nahoře).
- Dva přepínače vedle sebe: „⊕ Přidat AB“ (vybraný, bílý s teal rámečkem a teal textem) a „⊖ Odebrat AB“ (nevybraný, bílý s šedým rámečkem).
- „Počet ActiBonů *“ – input s placeholderem „Napiš počet AB“ a suffixem „AB“.
- „Popis transakce *“ – textarea s placeholderem „Napiš popis transakce“.
- Dole „Zpět“ (bílé) / „Pokračovat“ (teal).

**3. Potvrzení – přidání, nezaškrtnuto (obr. 3):**
- „Opravdu si přejete této firmě přidat 20 000 ActiBonů ?“ + tučně „Novako s.r.o.“
- „Popis transakce :“ + text (v mockupu „Vrácení AB za chybné odečtení“).
- Zaškrtávací pole s oranžovým textem „**Potvrzuji, že chci odebrat AB**“ (chyba – při přidávání) + oranžová výstražná ikona trojúhelníku vpravo.
- Dole „Zpět“ / „Přidat“ – tlačítko je **disabled** (světle teal/bled).

**4. Potvrzení – přidání, zaškrtnuto (obr. 4):**
- Stejné, checkbox zaškrtnutý (teal fajfka), text „Potvrzuji, že chci odebrat AB“ zůstává chybný; tlačítko „Přidat“ je aktivní (plná teal).

**5. Potvrzení – odebrání, nezaškrtnuto (obr. 5):**
- „Opravdu si přejete této firmě odebrat 20 000 ActiBonů ?“ + „Novako s.r.o.“; „Popis transakce : Odečtení AB za chybné přičtení“; nezaškrtnutý checkbox „Potvrzuji, že chci odebrat AB“ + oranžový trojúhelník; dole „Zpět“ / „Odebrat“ – tlačítko **disabled** (světle růžovo-červené).

**6. Potvrzení – odebrání, zaškrtnuto (obr. 6):**
- Checkbox zaškrtnutý teal; tlačítko „Odebrat“ aktivní (plná červeno-korálová).

**7. Hotovo – přidáno (obr. 7):**
- Zelený check v kruhu, „Této firmě bylo přidáno 20 000 ActiBonů“, „Novako s.r.o.“, dole teal „Ok“.

**8. Hotovo – odebráno (obr. 8):**
- Check, „Této firmě bylo odebráno 20 000 ActiBonů“, „Novako s.r.o.“, dole „Ok“.

## Uživatelský průběh (kroky)
1. Admin v detailu inzerenta otevře tab ActiBony (řádek ActiBony » nebo Možnosti → ActiBony) → zobrazí se Přehled ActiBonů (karty Souhrn ActiBonů + Souhrn placených inzercí, seznam Transakce, Zobrazit vše) (obr. 1).
2. Admin klikne na „Zobrazit vše“ → rozšíří se seznam transakcí (obsah/stránkování není na screenshotu).
3. Admin klikne na „Editovat AB“ → otevře se dialog „Editace ActiBonů“ s přepínači Přidat AB / Odebrat AB, polem Počet ActiBonů (AB) a Popis transakce (obr. 2).
4. Admin zvolí režim Přidat AB nebo Odebrat AB, vyplní Počet ActiBonů a Popis transakce → „Pokračovat“ → potvrzovací obrazovka (obr. 3–6).
   - **Přidat:** „Opravdu si přejete této firmě přidat N ActiBonů ?“ + firma + popis + checkbox „Potvrzuji, že chci odebrat AB“ [sic] + varovný trojúhelník. Dokud není zaškrtnuto, tlačítko „Přidat“ je disabled; po zaškrtnutí se aktivuje → klik „Přidat“ → hotovo „Této firmě bylo přidáno N ActiBonů“ + firma → „Ok“ (obr. 3 → 4 → 7).
   - **Odebrat:** „Opravdu si přejete této firmě odebrat N ActiBonů ?“ + firma + popis + checkbox „Potvrzuji, že chci odebrat AB“ + varovný trojúhelník. Tlačítko „Odebrat“ disabled do zaškrtnutí; po zaškrtnutí aktivní (červené) → klik „Odebrat“ → hotovo „Této firmě bylo odebráno N ActiBonů“ + firma → „Ok“ (obr. 5 → 6 → 8).
5. „Zpět“ ve formuláři → návrat na přehled/tab; „Zpět“ v potvrzení → zpět na formulář; X → zavření modalu.
- **Chybí:** validace prázdného počtu/popisu, validace nečíselného nebo záporného počtu, ošetření odebrání většího počtu než je zůstatek, potvrzení po „Ok“ (refresh souhrnů).

## Formuláře, pole a tabulky
- **Karty souhrnů (read-only):**
  - Souhrn ActiBonů: Zakoupených, Získaných, Využitých, Zůstatek (v AB).
  - Souhrn placených inzercí: SILVER, GOLD, PLATINUM, Celkem (v AB).
- **Transakce:** název, datum + čas (`DD.MM.YYYY - HH:MM`), uživatel, částka v AB s barevným znaménkem (+ teal / − červená); tlačítko „Editovat AB“ a „Zobrazit vše“.
- **Dialog Editace ActiBonů:** přepínač „Přidat AB“ / „Odebrat AB“; „Počet ActiBonů *“ (číselný input, jednotka AB, placeholder „Napiš počet AB“); „Popis transakce *“ (textarea, placeholder „Napiš popis transakce“); Zpět / Pokračovat.
- **Potvrzení:** otázka s částkou a směrem, jméno firmy (`Novako s.r.o.`), „Popis transakce : …“, checkbox „Potvrzuji, že chci odebrat AB“ + varovná ikona, tlačítka Zpět / Přidat (teal) nebo Zpět / Odebrat (červené), disabled dokud není zaškrtnuto.
- **Hotovo:** check, text „Této firmě bylo přidáno/odebráno N ActiBonů“, firma, Ok.

## Pravidla a validace
- Režim Přidat AB / Odebrat AB určuje směr transakce.
- Počet ActiBonů a popis transakce jsou povinné (hvězdička; bez doložené chybové hlášky).
- Před provedením je nutné potvrdit zaškrtnutím; bez něj zůstává tlačítko neaktivní (disabled).
- Přidání = zelené/teal tlačítko Přidat; odebrání = červené tlačítko Odebrat; varovný trojúhelník u checkboxu.
- Transakce se zobrazí v historii jako přírůstek (+) nebo úbytek (−) s uživatelem a časem.
- Text přiznává: breadcrumb ukazuje „Firmy · Detail firmy · ActiBony“ místo „Inzerenti · Detail inzerenta · ActiBony“; checkbox má i při přidávání text „Potvrzuji, že chci odebrat AB“; potvrzení i výsledek mluví o „této firmě“, ale akce se provádí na účtu inzerenta; součty v kartách nesedí (Zakoupené + Získané − Využité ≠ Zůstatek).
- Není definováno, zda lze odebrat více AB, než je zůstatek, ani zda je počet celé číslo > 0.

## Navigace a vazby
- Otevírá se z **Detail inzerenta – Stavy** (řádek ActiBony » / tab) nebo z menu **Možnosti inzerenta** (položka ActiBony).
- Tlačítko „Editovat AB“ → dialog Editace ActiBonů → Potvrzení → Hotovo.
- „Zobrazit vše“ → rozšířený seznam transakcí (nedoloženo).
- Související: **Detail inzerenta – Stavy**, **Možnosti inzerenta**; breadcrumb „Firmy · Detail firmy“ (rozpor – viz níže) a externí admin sekce Firmy (v batchi není).

## Data a entity
- **ActiBony inzerenta:** Zakoupené, Získané, Využité, Zůstatek (AB).
- **Souhrn placených inzercí:** SILVER, GOLD, PLATINUM, Celkem (AB).
- **Transakce:** název (Nákup ActiBonů, Inzerce SILVER, ActiBony ke členství, …), datum+čas, uživatel (František Konopásek), částka v AB, směr (+/−).
- **Editace:** režim (Přidat/Odebrat), počet AB, popis transakce, potvrzení checkboxem.
- **Firma/inzerent:** Novako s.r.o. (v dialozích).

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Detail inzerenta – ActiBony** – `inzr-actibony-prehled.png` – celá stránka: breadcrumb „Firmy · Detail firmy · ActiBony“, karty Souhrn ActiBonů (11 500 000 / 13 000 / 1 500 000 / 10 123 523 AB) a Souhrn placených inzercí (SILVER 11 500 000, GOLD 13 000, PLATINUM 1 500 000, Celkem 10 123 523 AB), Transakce s tlačítkem Editovat AB a 5 transakcemi (+/− 3 000 AB, František Konopásek, 01.03.2024 - 06:30), dole Zobrazit vše. Potvrzuje text; rozchází se v breadcrumbu (Firmy/Detail firmy vs Inzerenti/Detail inzerenta) a v součtech (nesedí).
2. **Editace ActiBonů – formulář** – `inzr-actibony-edit-formular.png` – modal Editace ActiBonů: přepínače Přidat AB (vybraný) / Odebrat AB, Počet ActiBonů * (placeholder „Napiš počet AB“, AB), Popis transakce * (placeholder „Napiš popis transakce“), Zpět / Pokračovat. Potvrzuje text.
3. **Editace ActiBonů – přidání nepotvrzeno** – `inzr-actibony-edit-add-ne.png` – potvrzení „Opravdu si přejete této firmě přidat 20 000 ActiBonů ?“, Novako s.r.o., popis „Vrácení AB za chybné odečtení“, nezaškrtnutý checkbox „Potvrzuji, že chci odebrat AB“ + oranžový trojúhelník, Zpět / Přidat (disabled). **Rozchází se** v textu checkboxu (při přidávání říká „odebrat“).
4. **Editace ActiBonů – přidání potvrzeno** – `inzr-actibony-edit-add-ano.png` – stejné, checkbox zaškrtnutý, tlačítko Přidat aktivní teal. Potvrzuje pravidlo aktivace po zaškrtnutí; text checkboxu zůstává chybný.
5. **Editace ActiBonů – odebrání nepotvrzeno** – `inzr-actibony-edit-odebrat-ne.png` – potvrzení „…odebrat 20 000 ActiBonů ?“, Novako s.r.o., popis „Odečtení AB za chybné přičtení“, nezaškrtnutý checkbox „Potvrzuji, že chci odebrat AB“ + trojúhelník, Zpět / Odebrat (disabled, světle červené). Potvrzuje text.
6. **Editace ActiBonů – odebrání potvrzeno** – `inzr-actibony-edit-odebrat-ano.png` – checkbox zaškrtnutý, tlačítko Odebrat aktivní červené. Potvrzuje text.
7. **Editace ActiBonů – přidáno** – `inzr-actibony-edit-hotovo-add.png` – check, „Této firmě bylo přidáno 20 000 ActiBonů“, Novako s.r.o., Ok. Potvrzuje text.
8. **Editace ActiBonů – odebráno** – `inzr-actibony-edit-hotovo-odebrat.png` – check, „Této firmě bylo odebráno 20 000 ActiBonů“, Novako s.r.o., Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Breadcrumb „Firmy · Detail firmy · ActiBony“** místo „Inzerenti · Detail inzerenta · ActiBony“ (přiznáno v textu).
- **Checkbox „Potvrzuji, že chci odebrat AB“ i při přidávání** (obr. 3, 4) – přiznáno v textu; správně má být u přidávání „…přidat AB“.
- **„Této firmě…“** v potvrzení a výsledku vs akce na účtu inzerenta (přiznáno v textu).
- **Nesedící součty:** Zakoupených 11 500 000 + Získaných 13 000 − Využitých 1 500 000 = 10 013 000 ≠ Zůstatek 10 123 523; Souhrn placených inzercí má stejná čísla jako ActiBony (zjevně mockup data). Přiznáno v textu.
- **Souhrn placených inzercí** používá produktové kódy SILVER/GOLD/PLATINUM bez vysvětlení a jeho „Celkem“ je stejné jako Zůstatek ActiBonů – není jasné, co karta reálně počítá.
- **Chybí validace formuláře** (prázdný/nečíselný počet, popis) a ošetření odebrání nad rámec zůstatku.
- **Chybí interakce s režimem „Odebrat AB“ ve formuláři** – screenshot formuláře ukazuje jen vybraný „Přidat AB“; není doloženo, zda se při přepnutí mění placeholder/popis nebo tlačítko.
- **Chování „Zobrazit vše“** (kolik transakcí, stránkování/filtr) není doloženo; „Editovat AB“ je jen v hlavičce karty Transakce (text říká „Nahoře“).
- **Po „Ok“** není doloženo, zda se přepočítají souhrny a přibude transakce v seznamu.
- **Uživatel u transakce** je „František Konopásek“ – není jasné, zda jde o admina, který akci provedl, nebo o inzerenta.

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta – <stav>` → klik `ActiBony »` / `Možnosti → ActiBony` → `Detail inzerenta – ActiBony (Přehled)` (karty Souhrn ActiBonů + Souhrn placených inzercí, seznam Transakce, tlačítka Editovat AB a Zobrazit vše; breadcrumb Firmy · Detail firmy · ActiBony [sic]).
- `Přehled` → klik `Zobrazit vše` → `Rozšířený seznam transakcí` (nedoloženo).
- `Přehled` → klik `Editovat AB` → `Dialog Editace ActiBonů (formulář)` s přepínači `Přidat AB` / `Odebrat AB`, polem Počet ActiBonů (AB) a Popis transakce → `Pokračovat`.
- Větev `Přidat AB` → `Potvrzení přidání (Opravdu si přejete této firmě přidat N ActiBonů? + firma + popis + checkbox [sic „odebrat AB“] + varovný trojúhelník)` → checkbox nezaškrtnut → `Přidat` disabled; zaškrtnuto → `Přidat` aktivní → `Hotovo: Této firmě bylo přidáno N ActiBonů` → `Ok`.
- Větev `Odebrat AB` → `Potvrzení odebrání (…odebrat N ActiBonů? …)` → checkbox nezaškrtnut → `Odebrat` disabled; zaškrtnuto → `Odebrat` aktivní (červené) → `Hotovo: Této firmě bylo odebráno N ActiBonů` → `Ok`.
- Zpět-hrany: Potvrzení → Zpět → Formulář; Formulář → Zpět → Přehled; X → zavření.
- Chybí uzel: validace formuláře (prázdný počet/popis, přečerpání zůstatku).

## Tooling potřeba v Atrium
- Detailový tab se dvěma souhrnnými kartami (klíč–hodnota), seznamem transakcí s barevným znaménkem (+/−) a časem/uživatelem, tlačítky Editovat AB a Zobrazit vše.
- Modální wizard: formulář s přepínacím segmentem (Přidat/Odebrat), numerickým inputem s jednotkou AB, textarea popisu → potvrzovací krok s checkboxem blokujícím primární tlačítko (disabled/enabled) a barevným rozlišením akce (teal Přidat vs červené Odebrat) → výsledkový krok s check ikonou.
- Model transakcí ActiBonů (směr, částka, popis, uživatel, čas) a souhrnů; možnost zobrazit mockup nekonzistence (součty, checkbox text, breadcrumb) jako anotace.
