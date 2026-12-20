# Státy – Měna

- **ID:** `admin/nastaveni-O0t/staty-mena`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-mena
- **Důvěryhodnost:** vysoká – text a screenshot modalu si odpovídají; chybí jen zachycení detailu státu a průběhu po kliknutí na jinou měnu.

## Shrnutí
Dialog **Měny** slouží k výběru měny, v jaké se pro daný stát účtují služby. Otevírá se z detailu státu v sekci **Měna**. Uživatel vybere jednu měnu ze seznamu; aktuálně zvolená měna je označená teal fajfkou. Dialog je stejný komponent jako výběr měny při **Měny – Přidání měny**.

## Aktéři a oprávnění
- **Admin** v Nastavení → Státy → Detail státu (sekce Měna). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři (firma, uchazeč, nepřihlášený) do administrace Nastavení nevstupují.

## Obrazovky a stavy
1. **Dialog Měny – výběr měny** (obr. 1, `ns-st-mena-01.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy.
   - Hlavička: vlevo tučně **„Měny“**, vpravo kulaté teal **✕** (zavřít), odděleno linkou.
   - Tělo: svislý seznam 8 řádků oddělených linkami. Každý řádek má vlevo název měny (tmavý text) a pod ním menším šedým písmem kód:
     1. Bulharský lev – BGN
     2. Česká koruna – CZK (vpravo teal fajfka ✓ = aktuálně zvolená)
     3. Euro – EUR
     4. Maďarský forint – HUF
     5. Norská koruna – NOK
     6. Polský zlotý – PLN
     7. Rumunský lei – RON
     8. Švédská koruna – SEK
   - Patička: žádné tlačítko (dialog se ovládá klikem na řádek / křížkem ✕).
2. **Detail státu (nevyfoceno):** sekce Měna zobrazuje zvolenou měnu; po výběru se změna propíše. Text to explicitně nepopisuje, jen že dialog se otevírá z detailu státu u sekce Měna.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail státu** → klikne na sekci **Měna** → systém otevře dialog **Měny** se seznamem měn a fajfkou u aktuálně zvolené.
2. Admin klikne na řádek měny → systém označí měnu fajfkou / nastaví ji jako měnu státu → dialog se zavře (nebo zůstane se změněnou fajfkou; text přesně neuvádí). Aktuálně zvolená měna = Česká koruna (CZK).
3. Klik na **✕** → zavření dialogu bez změny.
4. Výchozí/počáteční stav: žádná fajfka (pokud stát nemá měnu) – není na screenshotu, jen odvozeno.

## Formuláře, pole a tabulky
- **Měny** – výběrový seznam (single select) řádků:
  - Název (Bulharský lev, Česká koruna, Euro, Maďarský forint, Norská koruna, Polský zlotý, Rumunský lei, Švédská koruna).
  - Kód (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).
  - Indikátor výběru: teal fajfka vpravo na řádku (pouze u zvolené měny).
- Žádné textové pole ani tlačítko pro uložení – volba je kliknutím na řádek.

## Pravidla a validace
- Měna určuje, v jaké měně se pro daný stát účtují služby.
- Vždy je zvolena nejvýše jedna měna (single select, fajfka).
- Číselník obsahuje 8 měn (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).
- Validace/omezení nejsou v textu uvedena.

## Navigace a vazby
- Vstup: **Státy – Detail státu** (sekce Měna).
- Související stránky: **Státy – Detail státu**, **Státy – Bankovní údaje**, **Státy – Formáty faktur**, **Státy – Sazby DPH**.
- Stejný dialog „Měny“ používá i **Měny – Přidání měny** (seznam bez fajfky).

## Data a entity
- **Stát** – vazba na zvolenou měnu (sekce Měna).
- **Měna** – název + kód (BGN, CZK, EUR, HUF, NOK, PLN, RON, SEK).

## Obrázky (co na nich skutečně je)
1. **Výběr měny** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-mena-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-mena-01.png
   - Modál „Měny“ (bílý, šedý overlay) s teal ✕ vpravo nahoře; 8 řádků měna + kód; u „Česká koruna / CZK“ teal fajfka vpravo; žádné tlačítko dole.
   - Potvrzuje text (seznam 8 měn, fajfka u České koruny). Název modalu je **„Měny“**, text má nadpis „Výběr měny“.

## Rozpory a otevřené otázky
- Text nadpis „Výběr měny“ vs. titulek modalu na screenshotu **„Měny“**.
- Není popsáno, co se stane po kliknutí na jiný řádek (zda se dialog rovnou zavře, nebo jen přesune fajfka) ani zda existuje potvrzení.
- Chybí screenshot detailu státu s vybranou měnou a stav bez zvolené měny.
- Text neuvádí, zda lze měnu vybrat i pro stát, který nemá žádnou lokalizaci apod.

## Poznámka pro krokovou vizualizaci
- `Detail státu → Sekce Měna → Otevřít dialog Měny → Seznam 8 měn s fajfkou u aktuální (CZK)`.
- `Dialog Měny → Klik na řádek (např. Euro EUR) → Změna zvolené měny (fajfka)`.
- `Dialog Měny → Klik ✕ → Zavřeno`.
- Sdílený uzel `Měny modal` je společný s tokem `Měny – Přidání měny`.

## Tooling potřeba v Atrium
- Komponenta výběrového seznamu (single select) s názvem + kódem a indikátorem fajfky.
- Evidence aktuálně zvolené hodnoty na entitě Stát.
- Sdílená komponenta modalu „Měny“ znovupoužitelná v režimu výběru i přidávání.
