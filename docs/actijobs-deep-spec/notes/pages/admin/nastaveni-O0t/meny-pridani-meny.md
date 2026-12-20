# Měny – Přidání měny

- **ID:** `admin/nastaveni-O0t/meny-pridani-meny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-pridani-meny
- **Důvěryhodnost:** střední – text + jeden screenshot modalu „Měny“ (8 měn), ale chybí potvrzení/výsledek (text říká, že se nezobrazuje) a screenshot výpisu po přidání je jen na jiné stránce (Měny – Výpis). Titulek modalu „Měny“ vs. nadpis „Výběr měny“.

## Shrnutí
**Přidání měny** se otevírá tlačítkem **Přidat měnu** v seznamu měn (**Měny – Výpis**). Otevře se modál **Měny** se seznamem dostupných měn (název + kód). Výběrem řádku se měna **ihned přidá** do seznamu; žádné potvrzení se nezobrazuje. Výsledek je vidět ve výpisu měn.

## Aktéři a oprávnění
- **Admin** v administraci → Nastavení → Měny. Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace nevstupují.

## Obrazovky a stavy
1. **Modál Měny – seznam dostupných měn** (obr. 1, `meny-modal.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy.
   - Hlavička: vlevo tučně **„Měny“**, vpravo kulaté teal **✕** (zavřít), odděleno linkou.
   - Tělo: 8 řádků oddělených linkami, každý s názvem (tmavý text) a pod ním menším šedým písmem kód:
     1. Bulharský lev – BGN
     2. Česká koruna – CZK
     3. Euro – EUR
     4. Maďarský forint – HUF
     5. Norská koruna – NOK
     6. Polský zlotý – PLN
     7. Rumunský lei – RON
     8. Švédská koruna – SEK
   - Žádná fajfka u řádků (na rozdíl od Státy – Měna), žádné spodní tlačítko.
2. **Výsledek po výběru (nevyfoceno na této stránce):** měna se ihned přidá do seznamu a modál se zavře; výsledek je vidět na stránce **Měny – Výpis** (řádek Česká koruna / CZK).

## Uživatelský průběh (kroky)
1. Admin v **Měny – Výpis** klikne na **+ Přidat měnu** → systém otevře modál **Měny** se seznamem 8 dostupných měn.
2. Admin klikne na řádek měny (např. **Česká koruna CZK**) → systém měnu **ihned přidá** do seznamu měn → **nezobrazí žádné potvrzení** → modál se zavře (z textu „výsledek je vidět na stránce Měny – Výpis“).
3. Klik na **✕** → zavření modalu bez přidání.
4. Pokud byla měna již přidaná / co se stane při duplicitě – není uvedeno.

## Formuláře, pole a tabulky
- **Měny** – výběrový seznam řádků (single click akce „přidat“):
  - Název: Bulharský lev, Česká koruna, Euro, Maďarský forint, Norská koruna, Polský zlotý, Rumunský lei, Švédská koruna.
  - Kód: BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK.
- Žádná pole, žádné potvrzovací tlačítko, pouze zavírací **✕**.

## Pravidla a validace
- Výběrem řádku se měna přidá **ihned**, bez potvrzovacího dialogu.
- Číselník dostupných měn obsahuje 8 položek (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).
- Po přidání se měna objeví v seznamu měn (Měny – Výpis).
- Není uvedeno, zda se již přidané měny v modalu skrývají/disable, ani jiná validace.

## Navigace a vazby
- Vstup: **Měny – Výpis** → tlačítko **+ Přidat měnu**.
- Související stránky: **Měny – Výpis**, **Měny – Smazání měny**, **Měnové kurzy – Výpis**.
- Stejný modál **Měny** používá **Státy – Měna** (tam s fajfkou u aktuálně zvolené měny).
- V seznamu odkazů je dvakrát „Měny – Výpis“ (duplicita v původní stránce).

## Data a entity
- **Měna** – název + kód (8 dostupných: BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).
- **Seznam měn daného státu** – po výběru se přidá měna (Česká koruna / CZK v ukázce).

## Obrázky (co na nich skutečně je)
1. **Přidání měny – seznam měn** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/meny-modal.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/meny-modal.png
   - Modál „Měny“ (bílý, šedý overlay), teal ✕ vpravo nahoře, 8 řádků název + kód (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK), bez tlačítek a bez fajfky.
   - Potvrzuje text (seznam dostupných měn); titulek modalu je **„Měny“**, text má nadpis „Výběr měny“. Nezobrazuje výsledek přidání (ten je na Měny – Výpis).

## Rozpory a otevřené otázky
- Text nadpis „Výběr měny“ vs. titulek modalu **„Měny“**.
- Text tvrdí „potvrzení se nezobrazuje“ a „výběrem řádku se měna přidá ihned“ – screenshot zachycuje jen otevřený seznam, samotný klik a výsledek nejsou vyfocené.
- Není vysvětleno, jak se modál chová u již přidané měny (skrytá/disabled/duplicita).
- Není uvedeno, zda je přidání měny vázané na zvolený stát (na modalu není select státu).

## Poznámka pro krokovou vizualizaci
- `Měny – Výpis → Klik + Přidat měnu → Modál Měny (8 měn: BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK)`.
- `Modál Měny → Klik řádek (Česká koruna CZK) → Ihned přidáno (bez potvrzení) → Měny – Výpis (řádek Česká koruna / CZK)`.
- `Modál Měny → Klik ✕ → Zavřeno (bez přidání)`.
- Sdílený uzel `Měny modal` s tokem `Státy – Měna`.

## Tooling potřeba v Atrium
- Sdílená komponenta modalu „Měny“ v režimu „přidat“ (bez fajfky) a „vybrat“ (s fajfkou).
- Akce kliknutí na řádek = okamžitá mutace (bez potvrzovacího kroku) + refresh seznamu měn.
- Model číselníku měn (název, kód) a vazba na stát.
