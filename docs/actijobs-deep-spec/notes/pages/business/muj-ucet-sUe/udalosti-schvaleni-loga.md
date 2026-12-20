# Události – Schválení loga

- **ID:** `business/muj-ucet-sUe/udalosti-schvaleni-loga`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-loga
- **Důvěryhodnost:** vysoká – tři screenshoty detailu (Schváleno / Vyřizuje se / Zamítnuto) odpovídají textu; jediná drobnost: text uvádí „datum vyřízení“ a to je na screenshotu i skutečně vidět (Vytvořeno/Vyřízeno), stejně jako náhled loga.

## Shrnutí
Detail události `Schválení loga`, která vzniká, když inzerent nahraje nové logo a je potřeba jeho schválení. Detail zobrazuje název události, oznámení, číslo události, stav, datum vytvoření a vyřízení, řešitele (`Převzal`), uživatele, e-mail, inzerenta (profil + firma), náhled schvalovaného loga a tlačítko `Chat`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička `frantisek.novak`, zvonek s badge `26` (na screenshotu `24` u jednoho stavu), breadcrumb `ActiJobs – Účet – Události – Detail události`.
- Událost vzniká nahráním nového loga inzerentem; schvaluje ji interní řešitel (`Převzal: Lukáš Mára`).
- Uživatel vidí výsledek a náhled loga, může komunikovat přes `Chat`.

## Obrazovky a stavy
1. **Schváleno** (obr. 1 `udalosti-loga-schvaleno.png`).
   - Karta „Schválení loga“, vpravo nahoře malé tlačítko s bublinou (Chat).
   - Oznámení (teal tečka): „Nové logo bylo schváleno“.
   - Metadata: `Číslo události` `#0000006`, `Stav` zelený štítek `Schváleno` + šedý `Vyřízeno`, `Vytvořeno` `01.02.2025 - 11:32`, `Vyřízeno` `03.02.2025 - 01:14`, `Převzal` `Lukáš Mára`; `Uživatel` `František Omáčka`, `Email` `frantisek.omacka@amrest.cz`, `Inzerent` odkaz `KFC` + šedě `• Amrest a.s.`.
   - Sekce `Schvalované logo` (šedý pruh): bílá čtvercová karta s náhledem loga `KFC` (červené písmo).
   - Dole široké bílé tlačítko `Chat`.
2. **Vyřizuje se** (obr. 2 `udalosti-loga-vyrizuje.png`).
   - Oznámení (šedá tečka): „Požadavek na schválení nového loga byl přijat. V nejbližší možné době ho budeme řešit.“
   - `Stav`: modrý štítek `Vyřizuje se`.
   - Metadata: `Vytvořeno` `01.02.2025` (bez času), `Vyřízeno` chybí; `Převzal` `Lukáš Mára`.
   - Sekce `Schvalované logo` s náhledem KFC.
3. **Zamítnuto** (obr. 3 `udalosti-loga-zamitnuto.png`).
   - Oznámení (červená tečka): „Nové logo nebylo schváleno“; pod tím šedě „Logo obsahuje erotický symbol“.
   - `Stav`: červený štítek `Zamítnuto` + šedý `Vyřízeno`.
   - Metadata: `Vytvořeno` `01.02.2025 - 11:32`, `Vyřízeno` `03.02.2025 - 01:14`, `Převzal` `Lukáš Mára`.
   - Sekce `Schvalované logo` s náhledem KFC (mockup – logo je stejné jako ve schváleném stavu).

## Uživatelský průběh (kroky)
1. Inzerent nahraje nové logo profilu → systém vytvoří událost `Schválení loga` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení o přijetí požadavku, vytvořeno, řešitel, náhled schvalovaného loga; uživatel může kliknout `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, doplní se datum vyřízení, oznámení „Nové logo bylo schváleno“.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Nové logo nebylo schváleno“ + důvod („Logo obsahuje erotický symbol“).
4. `Chat` dostupný ve všech stavech.

## Formuláře, pole a tabulky
- Detailní karta události. Metadata řádky s ikonami:
  - `Číslo události` (`#0000006`), `Stav` (štítky), `Vytvořeno` (datum, případně čas), `Vyřízeno` (datum + čas, jen po vyřízení), `Převzal` (`Lukáš Mára`), `Uživatel` (`František Omáčka`), `Email` (`frantisek.omacka@amrest.cz`), `Inzerent` (odkaz `KFC` + firma `Amrest a.s.`).
- Sekce `Schvalované logo`: náhledový obrázek v bílé kartě.
- Akce: `Chat` (hlavička i spodní tlačítko).

## Pravidla a validace
- Událost vzniká, když inzerent nahraje nové logo a je potřeba jeho schválení.
- Schválení = nové logo schváleno; Zamítnutí = nové logo neschváleno s důvodem (např. „Logo obsahuje erotický symbol“).
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Po vyřízení se zobrazí `Vyřízeno` s datem a časem; ve stavu Vyřizuje se chybí.

## Navigace a vazby
- Breadcrumb: `ActiJobs – Účet – Události – Detail události`.
- Odkazy: `Události – Výpis`, `Události – přehled`, odkaz na profil `KFC`, `Chat`.
- Souvisí s procesem `Logo – přidání / úprava / úprava zablokovaného / smazání`.

## Data a entity
- Událost `Schválení loga` (číslo `#0000006`, stav, vytvořeno `01.02.2025 - 11:32`, vyřízeno `03.02.2025 - 01:14`, řešitel `Převzal`).
- Uživatel (`František Omáčka`, `frantisek.omacka@amrest.cz`), inzerent (`KFC`, firma `Amrest a.s.`).
- Nahrané logo (náhled, důvod zamítnutí).

## Obrázky (co na nich skutečně je)
1. **Událost Schválení loga - Schváleno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-loga-schvaleno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-loga-schvaleno.png – štítky `Schváleno` + `Vyřízeno`, oznámení „Nové logo bylo schváleno“, Vytvořeno 01.02.2025 - 11:32, Vyřízeno 03.02.2025 - 01:14, Převzal Lukáš Mára, uživatel František Omáčka, inzerent KFC/Amrest a.s., náhled loga KFC, Chat. Potvrzuje text.
2. **Událost Schválení loga - Vyřizuje se** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-loga-vyrizuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-loga-vyrizuje.png – štítek `Vyřizuje se`, oznámení „Požadavek na schválení nového loga byl přijat…“, Vytvořeno 01.02.2025 (bez času), bez Vyřízeno, náhled loga, Chat. Potvrzuje text. Drobně: badge zvonku 24 vs 26 jinde.
3. **Událost Schválení loga - Zamítnuto** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-loga-zamitnuto.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-loga-zamitnuto.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Nové logo nebylo schváleno“ / „Logo obsahuje erotický symbol“, Vytvořeno/Vyřízeno, náhled loga KFC (mockup), Chat. Potvrzuje text.

## Rozpory a otevřené otázky
- Mockup: zamítnuté logo je stejné KFC logo jako schválené, přesto je důvodem „erotický symbol“ – jen ukázková data.
- Ve stavu `Vyřizuje se` je `Vytvořeno` bez času (`01.02.2025`), v ostatních stavech s časem (`01.02.2025 - 11:32`) – sjednotit formát.
- Badge zvonku v hlavičce se liší mezi screenshoty (24 vs 26) – mockup.
- Text i screenshot potvrzují „datum vyřízení“ jen po vyřízení; nejasné, zda se datum vyřízení plní automaticky při rozhodnutí.
- Není popsána validace samotného nahrání loga (formáty, velikost) – patří k procesu nahrání loga.

## Poznámka pro krokovou vizualizaci
- Uzel `Nahrání nového loga inzerentem` → `Událost Schválení loga – Vyřizuje se` (Vytvořeno, Převzal, náhled loga).
- Z detailu hrana `Chat` → `Chat`.
- Hrana `Vyřízení řešitelem` → `Schválit` → `Detail – Schváleno + Vyřízeno (Nové logo bylo schváleno, datum vyřízení)`; `Zamítnout` → `Detail – Zamítnuto + Vyřízeno (Nové logo nebylo schváleno + důvod)`.
- Návrhová vazba na `Logo – přidání / úprava` (upload → schvalovací událost → aplikace loga).

## Tooling potřeba v Atrium
- Šablona detailu události s náhledem obrázku (logo) v sekci `Schvalované logo`, dvojicí datumů Vytvořeno/Vyřízeno s časem, inzerent odkazem na profil+firmu, stavovými štítky, Chatem.
