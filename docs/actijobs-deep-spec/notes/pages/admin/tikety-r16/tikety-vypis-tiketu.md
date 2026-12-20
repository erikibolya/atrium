# Tikety – Výpis tiketů

- **ID:** `admin/tikety-r16/tikety-vypis-tiketu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-vypis-tiketu
- **Důvěryhodnost:** vysoká – 7 screenshotů pokrývá všechny 4 stavy, modal převzetí, hledání a výsledky hledání; text odpovídá. Rozpory: filtr chip „Lukáš Mára“ a popisek „4 nabídky“ na screenech nejsou v textu vysvětleny.

## Shrnutí
Výchozí obrazovka správy tiketů v Admin portálu. Nahoře jsou čtyři přepínače stavů, ikona hledání a seznam tiketů; vpravo nad seznamem tlačítko Filtry, dole stránkování. Kliknutím na tiket se otevře okno Převzetí tiketu; lupou se otevře modal Hledání napříč stavů.

## Aktéři a oprávnění
- **Interní uživatel Admin portálu (řešitel)** – přepíná stavy, filtruje, hledá, přebírá tikety (klikem na tiket v Nevyřízených → Převzít), otevírá detaily.
- Převzetím se tiket přiřadí aktuálnímu přihlášenému řešiteli.
- Firma/uchazeč tuto obrazovku nevidí.

## Obrazovky a stavy
### Společný layout výpisu (obr. 1–4)
- Admin layout: topbar bílý „Logo napis“ vlevo, vpravo „Oznámení“ a „Odhlášení“; levé menu Dashboard, **Tikety** (aktivní tyrkysový blok), Firmy, Inzerce, Uživatelé.
- Horní panel: 4 záložky stavů **Nevyřízené (4)**, **Přiřazené (4)**, **V řešení (4)**, **Vyřízené (4)** – každá s počtem v závorce; aktivní záložka má tyrkysový rámeček a text. Vpravo od záložek čtvercové tlačítko s lupou (Hledání).
- Pod záložkami vlevo filtr chip **Lukáš Mára ×** (tmavý text v rámečku s křížkem na odebrání filtru) – na všech 4 screenech.
- Řádek nad seznamem: vlevo text „**4 nabídky**“ (tučně; pozor – jde o počet tiketů, label je „nabídky“), vpravo bílé tlačítko **Filtry** s ikonou filtru (trychtýř).
- Seznam tiketů = karty/řádky v bílé kartě: vlevo nahoře číslo tiketu tyrkysově (`#0000001`), pod ním datum vytvoření s ikonou kalendáře (`25.11.2018 08:25`), pod ním typ události s ikonou dokumentu (`Ověření identity firmy`, `Nahlášení inzerce`, `Nový název inzertního profilu`, `Firma je již zaregistrována`, `Odblokování nabídky`).
- Dole stránkování: šedé neaktivní „←“, „1/3“, tyrkysové aktivní „→“.

### Stav 1: Nevyřízené (obr. 1)
- Aktivní záložka Nevyřízené. Řádky obsahují jen číslo, datum vytvoření a typ události (žádný řešitel ani datum převzetí). 5 viditelných řádků (mockup, v záložce je count 4).

### Stav 2: Přiřazené (obr. 2)
- Aktivní záložka Přiřazené. Každý řádek má vpravo jméno řešitele (Lukáš Mára, David Slavíček, Josef Janeček, Erik Ibolya) a pod ním šedý štítek s ikonou ruky a datem převzetí (např. `26.11.2018 - 09:35`).

### Stav 3: V řešení (obr. 3)
- Aktivní záložka V řešení. Vpravo řešitel a šedý štítek s ikonou hodin/času a datem, odkdy je tiket v řešení (`26.11.2018 - 09:35`).

### Stav 4: Vyřízené (obr. 4)
- Aktivní záložka Vyřízené. Vpravo řešitel a barevný štítek data vyřízení: zelený s check ikonou (kladné vyřízení, např. `26.11.2018 - 08:26`) nebo červený s ikonou zákazu (záporné vyřízení, např. `27.11.2018 - 08:26`, `27.11.2018 - 08:39`).

### Okno Převzetí tiketu (obr. 5)
- Modal na šedém pozadí: hlavička „Převzetí tiketu“ + tyrkysové kruhové X.
- Text „Chceš převzít tiket ?“ (uprostřed), pod ním typ události „Ověření identity firmy“ a číslo „#0000001“ (tučně).
- Dole dvě velká tlačítka: červené **Ne** a tyrkysové **Převzít**.

### Modal Hledání (obr. 6)
- Hlavička „Hledání“ + tyrkysové kruhové X.
- Jedno vyhledávací pole přes šířku s placeholderem „Číslo tiketu, název firmy/inzerenta, ičo, email“.
- Prázdné tělo (před zadáním dotazu).

### Výsledky hledání (obr. 7)
- Stejný modal s vyhledávacím polem nahoře; pod ním seznam výsledků (karty/řádky) přes všechny stavy.
- Každý výsledek: číslo tiketu tyrkysově (`#0000001`), datum (25.11.2018 08:25), typ události (Ověření identity firmy), inzerent/firma (Amrest s.r.o.), IČO (253698421), e-mail (kadlec.v@amrest.cz); vpravo stavový štítek (Nevyřízené / Přiřazený / V řešení / Vyřízený) a u přiřazených/vyřízených řešitel + datum převzetí/vyřízení (modrý check štítek, červený zákaz štítek).

## Uživatelský průběh (kroky)
1. Uživatel otevře **Tikety** → načte se výchozí Výpis tiketů se záložkami stavů a počty.
2. Přepne záložku stavu (Nevyřízené / Přiřazené / V řešení / Vyřízené) → seznam se přenačte pro daný stav (jiné doplňkové sloupce vpravo).
3. Klikne na tiket v seznamu (v Nevyřízených) → otevře se okno **Převzetí tiketu** s typem události a číslem → klikne **Převzít** → tiket se přiřadí aktuálnímu řešiteli (stav Přiřazené); klikne **Ne** → zavře modal bez změny.
4. Klikne na lupu → otevře se modal **Hledání** → zadá číslo tiketu / název firmy-inzerenta / IČO / e-mail → zobrazí se výsledky napříč stavy se stavem, řešitelem a datem vyřízení.
5. Klikne na **Filtry** (vpravo nad seznamem) → dle textu se otevře filtrování seznamu; dle zadání jde o modální okno se searchbarem (SelectModal) pro vyhledávání tiketů napříč stavy. Aktivní filtr se zobrazí jako chip „Lukáš Mára ×“ pod záložkami; křížkem se filtr odebere.
6. Mezi stránkami se pohybuje tlačítky ← / → (indikátor „1/3“).

## Formuláře, pole a tabulky
- Záložky stavů s počty; filtr chip s odebráním; tlačítko Filtry (SelectModal se searchbarem); tlačítko lupy (modal Hledání).
- Vyhledávací pole: placeholder „Číslo tiketu, název firmy/inzerenta, ičo, email“.
- Řádky seznamu: číslo tiketu, datum vytvoření, typ události, (u Přiřazené/V řešení/Vyřízené) řešitel, (u Přiřazené) datum převzetí, (u V řešení) datum od kdy v řešení, (u Vyřízené) datum vyřízení + výsledek barvou.
- Výsledky hledání: číslo, datum, typ události, inzerent, IČO, e-mail, stav, řešitel, datum vyřízení.
- Modal Převzetí tiketu: text + typ + číslo + tlačítka Ne / Převzít.

## Pravidla a validace
- Převzetí tiketu je možné kliknutím na tiket; tiket se přiřadí aktuálnímu řešiteli.
- Převzatý tiket je uzamčen řešiteli (viz Tikety – Obecné: max. jeden člověk v danou chvíli).
- Hledání funguje podle čísla tiketu, názvu firmy/inzerenta, jména uchazeče (zadání), IČO a e-mailu, napříč stavy zpracování.
- Filtry lze aplikovat na seznam (chip s řešitelem „Lukáš Mára ×“); kombinují se s aktivní stavovou záložkou.
- Seznam je stránkovaný (ukázka 1/3).

## Navigace a vazby
- Z výpisu klik na tiket → Převzetí tiketu → po převzetí detail tiketu (viz Tikety – Obecné).
- Lupou → Hledání → výsledky → detail tiketu (předpoklad, text to explicitně neříká).
- Filtry → modal SelectModal.
- Související stránky: Tikety – Obecné, Tikety – Inzerent, Tikety – Nabídka, Tikety – Historie nahlášení.
- Levé menu: Dashboard, Firmy, Inzerce, Uživatelé.

## Data a entity
- **Tiket**: číslo (`#0000001`…), datum vytvoření, typ události, stav, řešitel, datum převzetí / v řešení / vyřízení, výsledek (kladný/záporný), inzerent, IČO, e-mail.
- **Řešitel** (uživatel Admin portálu), **Filtr** (řešitel), **Stránkování**.

## Obrázky (co na nich skutečně je)
1. **Výpis tiketů – Nevyřízené** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/admin-tikety-vypis-nevyrizene.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-nevyrizene.png
   - Záložka Nevyřízené (4), chip Lukáš Mára ×, „4 nabídky“, Filtry; 5 tiketů (#0000001 Ověření identity firmy, #0000006 Nahlášení inzerce, #0000008 Nový název inzertního profilu, #0000009 Firma je již zaregistrována, #0000009 Odblokování nabídky); stránkování 1/3. Potvrzuje text. Nesoulad: count (4) vs. 5 řádků; label „nabídky“ místo tiketů; typy událostí na screenshotech jsou starší názvy než oficiální seznam typů tiketů.
2. **Výpis tiketů – Přiřazené** – `.../2026-11/admin-tikety-vypis-prirazene.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-prirazene.png
   - Aktivní Přiřazené (4); vpravo řešitelé (Lukáš Mára, David Slavíček, Josef Janeček, Erik Ibolya, Erik Ibolya) a šedé štítky s ikonou ruky a datem převzetí. Potvrzuje text.
3. **Výpis tiketů – V řešení** – `.../2026-11/admin-tikety-vypis-v-reseni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-v-reseni.png
   - Aktivní V řešení (4); řešitel a šedý štítek s ikonou hodin a datem (26.11.2018 - 09:35 apod.). Potvrzuje text.
4. **Výpis tiketů – Vyřízené** – `.../2026-11/admin-tikety-vypis-vyrizene.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-vyrizene.png
   - Aktivní Vyřízené (4); řešitel + zelené (check) / červené (zákaz) štítky data vyřízení. Potvrzuje text (kladně i záporně).
5. **Okno převzetí tiketu** – `.../2026-11/admin-tikety-vypis-prevzeti.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-prevzeti.png
   - Modal „Převzetí tiketu“: „Chceš převzít tiket ?“, „Ověření identity firmy“, „#0000001“, tlačítka Ne (červené) / Převzít (tyrkysové). Potvrzuje text.
6. **Hledání tiketu** – `.../2026-11/admin-tikety-vypis-hledani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-hledani.png
   - Modal „Hledání“ s prázdným polem placeholder „Číslo tiketu, název firmy/inzerenta, ičo, email“. Potvrzuje text.
7. **Výsledky hledání tiketu** – `.../2026-11/admin-tikety-vypis-hledani-vysledky.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-vypis-hledani-vysledky.png
   - 5 výsledků #0000001 (Amrest s.r.o., 253698421, kadlec.v@amrest.cz) ve všech 5 stavech (Nevyřízené / Přiřazený + Lukáš Mára 26.11.2018 - 09:35 / V řešení / Vyřízený + Lukáš Mára 26.11.2018 - 08:26 / Vyřízený + Erik Ibolya 27.11.2018 - 08:26). Potvrzuje text.

## Rozpory a otevřené otázky
- Na všech 4 screenech je nahoře v záložkách count „(4)“, ale řádků je 5, a nad seznamem je „4 nabídky“ – mockup nekonzistence; navíc slovo „nabídky“ místo „tikety“.
- Filtr chip „Lukáš Mára ×“ je na screenech všech stavů, přestože v Nevyřízených žádný řešitel není – není popsáno, co přesně chip filtruje (řešitele? pohled aktuálního uživatele?).
- Text popisuje Filtry dvakrát a mírně odlišně: jednou „Tlačítko Filtry otevírá filtrování seznamu“, v zadání „modální okno se searchbarem (SelectModal), kde lze vyhledávat tikety napříč stavy podle čísla tiketu, názvu firmy / profilu inzerenta, jména uchazeče, IČO a e-mailu“ – není jasné, zda je to totéž jako Hledání (lupa), nebo jiné UI.
- Text u hledání uvádí „jméno uchazeče“ jen v zadání, placeholder na screenshotu ho neuvádí.
- Click-through z výsledků hledání na detail tiketu není popsán.
- Je rozdíl mezi tím, zda klik na tiket v Nevyřízených otevře rovnou modal Převzetí (dle textu ano), nebo detail; u ostatních stavů není popsáno, co klik dělá (detail).

## Poznámka pro krokovou vizualizaci
- Uzel `Tikety – Výpis tiketů (záložky: Nevyřízené|Přiřazené|V řešení|Vyřízené)`.
- `Výpis – Nevyřízené` → klik na tiket → `Modal Převzetí tiketu` → `Převzít` → `Detail tiketu (stav Přiřazené)`; `Ne` → zavření modalu.
- `Výpis` → lupa → `Modal Hledání` → zadání dotazu → `Výsledky hledání` → (předpoklad) `Detail tiketu`.
- `Výpis` → `Filtry` → `SelectModal` → výběr → `Seznam s chipem filtru` → `×` → odebrání filtru.
- `Výpis` → `Stránkování ← 1/3 →`.

## Tooling potřeba v Atrium
- Přepínatelné stavové záložky s počty, filtr chip, stránkování, seznamová karta s levým metadatovým sloupcem a pravým stavovým blokem.
- Modály: potvrzovací akční (Ne/Převzít s barevným rozlišením), vyhledávací fulltext napříč stavy.
- Model stavů tiketu a výsledku (zelený check / červený zákaz) pro badge.
