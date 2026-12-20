# Události – Schválení názvu inzertního profilu

- **ID:** `business/muj-ucet-sUe/udalosti-schvaleni-nazvu-inzertniho-profilu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-nazvu-inzertniho-profilu
- **Důvěryhodnost:** vysoká – tři screenshoty detailu (Schváleno / Vyřizuje se / Zamítnuto) odpovídají textu včetně původního a nového názvu, odkazů na ověření, poznámky a tlačítka `Zobrazit profil`; drobnost: popisky sekce odkazů se mezi stavy liší („Vaše odkazy…“ vs „Odkazy…“).

## Shrnutí
Detail události `Schválení názvu inzertního profilu`, která vzniká, když inzerent požádá o schválení nového názvu profilu (varianta C z procesu `Název profilu – změna`). Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), uživatele, e-mail, firmu, původní a nový název (přehled se znaménky mínus/plus), odkazy na ověření, poznámku inzerenta a tlačítko `Zobrazit profil`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička `frantisek.novak`, zvonek s badge `26`, breadcrumb `ActiJobs – Účet – Události – Detail události`.
- Událost vzniká žádostí inzerenta o schválení nového vlastního názvu profilu (odeslání formuláře `Název profilu – změna`, varianta C); řeší ji interní řešitel (`Převzal: Lukáš Mára`).
- Uživatel vidí výsledek, může otevřít profil a komunikovat přes `Chat`.

## Obrazovky a stavy
1. **Schváleno** (obr. 1 `udalosti-nazev-schvaleno.png`).
   - Karta „Schválení názvu inzertního profilu“, vpravo nahoře malé tlačítko s bublinou (Chat).
   - Oznámení (teal tečka): „Nový název inzertního profilu byl schválen“.
   - Metadata: `Číslo události` `#0000006`, `Stav` zelený štítek `Schváleno` + šedý `Vyřízeno`, `Převzal` `Lukáš Mára`; `Uživatel` `František Omáčka`, `Email` `frantisek.omacka@amrest.cz`, `Firma` `Amrest a.s.`.
   - Sekce `Název inzertního profilu` (šedý pruh, vpravo bílé tlačítko `Zobrazit profil`): řádek s červeným čtverečkem mínus `KFC` (původní) a řádek s teal čtverečkem plus `Kentucky fried chicken` (nový).
   - Sekce `Další informace`: `Odkazy na ověření názvu profilu` – dva teal odkazy `www.amrest.cz/KFC` a `www.amrest.cz/KFC`; `Vaše poznámka` – „Vše najdete na našich webových stránkách“.
   - Dole široké bílé tlačítko `Chat`.
2. **Vyřizuje se** (obr. 2 `udalosti-nazev-vyrizuje.png`).
   - Oznámení (šedá tečka): „Požadavek na nový název inzertního profilu byl přijat. V nejbližší možné době ho budeme řešit.“
   - `Stav`: modrý štítek `Vyřizuje se`.
   - Sekce `Název inzertního profilu` + `Zobrazit profil`, `- KFC`, `+ Kentucky fried chicken`.
   - Sekce `Další informace`: label `Vaše odkazy na ověření názvu profilu` (2× `www.amrest.cz/KFC`), `Vaše poznámka` („Vše najdete na našich webových stránkách“).
3. **Zamítnuto** (obr. 3 `udalosti-nazev-zamitnuto.png`).
   - Oznámení (červená tečka): „Nový název inzertního profilu nebyl schválen“; pod tím šedě „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“.
   - Druhé oznámení (šedá tečka): „Profil byl přejmenován na jeho poslední schválený název“ + šedě `KFC`.
   - `Stav`: červený štítek `Zamítnuto` + šedý `Vyřízeno`.
   - Sekce `Název inzertního profilu` + `Zobrazit profil`: pořadí otočené – `+ KFC` (teal plus) a `- Kentucky fried chicken` (červené mínus).
   - Sekce `Další informace`: `Odkazy na ověření názvu profilu` (2× `www.amrest.cz/KFC`), `Vaše poznámka` („Vše najdete na našich webových stránkách“).

## Uživatelský průběh (kroky)
1. Inzerent odešle vlastní nový název profilu ke schválení (z `Název profilu – změna`, varianta C, s volitelnými odkazy a poznámkou) → vznikne událost `Schválení názvu inzertního profilu` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení o přijetí požadavku, porovnání původní (`- KFC`) → navrhovaný (`+ Kentucky fried chicken`) název, odkazy na ověření, poznámka; tlačítko `Zobrazit profil` → otevře profil; `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Nový název inzertního profilu byl schválen“; nový název se aplikuje.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení o neschválení + důvod („Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“) + druhé oznámení „Profil byl přejmenován na jeho poslední schválený název KFC“; profil se vrací k poslednímu schválenému názvu.
4. `Zobrazit profil` a `Chat` dostupné ve všech stavech.

## Formuláře, pole a tabulky
- Detailní karta události. Metadata řádky s ikonami:
  - `Číslo události` (`#0000006`), `Stav` (štítky), `Převzal` (`Lukáš Mára`), `Uživatel` (`František Omáčka`), `Email` (`frantisek.omacka@amrest.cz`), `Firma` (`Amrest a.s.`).
- Sekce `Název inzertního profilu`: diff řádky `- <původní>` / `+ <nový>` (barvy červená/teal), v hlavičce tlačítko `Zobrazit profil`.
- Sekce `Další informace`: `Odkazy na ověření názvu profilu` (seznam odkazů, v mockupu 2× stejný), `Vaše poznámka` (text).
- Akce: `Zobrazit profil`, `Chat`.

## Pravidla a validace
- Událost vzniká, když inzerent požádá o schválení nového názvu profilu (vlastní název).
- Schválení = nový název aplikován; Zamítnutí = nový název zamítnut + profil přejmenován zpět na poslední schválený název (u mockupu `KFC`).
- Důvod zamítnutí (mockup): „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“.
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.

## Navigace a vazby
- Breadcrumb: `ActiJobs – Účet – Události – Detail události`.
- Tlačítko `Zobrazit profil` → detail inzertního profilu.
- Odkazy: `Události – Výpis`, `Události – přehled`, `Chat`.
- Vazba na `Název profilu – změna` (varianta C – odeslání ke schválení, info box 24 h/48 h).

## Data a entity
- Událost `Schválení názvu inzertního profilu` (číslo `#0000006`, stav, řešitel).
- Uživatel (`František Omáčka`, `frantisek.omacka@amrest.cz`), firma (`Amrest a.s.`).
- Původní název `KFC`, navrhovaný nový název `Kentucky fried chicken`; odkazy k ověření (`www.amrest.cz/KFC`), poznámka inzerenta.

## Obrázky (co na nich skutečně je)
1. **Událost Schválení názvu profilu - Schváleno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-nazev-schvaleno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-nazev-schvaleno.png – štítky `Schváleno` + `Vyřízeno`, oznámení „Nový název inzertního profilu byl schválen“, diff `- KFC` / `+ Kentucky fried chicken`, `Zobrazit profil`, odkazy na ověření (2× www.amrest.cz/KFC), poznámka „Vše najdete na našich webových stránkách“, Chat. Potvrzuje text.
2. **Událost Schválení názvu profilu - Vyřizuje se** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-nazev-vyrizuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-nazev-vyrizuje.png – štítek `Vyřizuje se`, oznámení „Požadavek na nový název inzertního profilu byl přijat…“, stejný diff, label „Vaše odkazy na ověření názvu profilu“, poznámka, Chat. Potvrzuje text; drobný rozdíl v popisku sekce.
3. **Událost Schválení názvu profilu - Zamítnuto** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-nazev-zamitnuto.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-nazev-zamitnuto.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Nový název inzertního profilu nebyl schválen“ / „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“, druhé oznámení „Profil byl přejmenován na jeho poslední schválený název KFC“, diff obráceně `+ KFC` / `- Kentucky fried chicken`, odkazy, poznámka, Chat. Potvrzuje text (včetně přejmenování zpět).

## Rozpory a otevřené otázky
- Popisek sekce odkazů se liší: ve Schváleno je „Odkazy na ověření názvu profilu“, ve Vyřizuje se „Vaše odkazy na ověření názvu profilu“, v Zamítnuto „Odkazy na ověření názvu profilu“ – sjednotit.
- V zamítnutém stavu je diff otočený (`+ KFC` / `- Kentucky fried chicken`), ve schváleném `- KFC` / `+ Kentucky fried chicken` – odvoditelné jako „aktuální vs. požadovaný“, ale není to nikde popsáno; doporučit vysvětlující legendu.
- Mockup: oba odkazy mají stejnou hodnotu `www.amrest.cz/KFC` (test „Přidat další“).
- Chybí datum vytvoření/vyřízení (na rozdíl od Schválení loga) – sjednotit napříč detaily událostí.
- Není popsána lhůta schvalování (24 h vs 48 h z `Název profilu – změna`).

## Poznámka pro krokovou vizualizaci
- Uzel `Název profilu – změna, varianta C (Odesláno ke schválení)` → `Událost Schválení názvu inzertního profilu – Vyřizuje se` (diff `- KFC` / `+ Kentucky fried chicken`, odkazy, poznámka).
- Z detailu hrany: `Zobrazit profil` → `Detail profilu`; `Chat` → `Chat`.
- Hrana `Vyřízení řešitelem` → `Schválit` → `Detail – Schváleno + Vyřízeno` → `Název profilu aplikován (Kentucky fried chicken)`; `Zamítnout` → `Detail – Zamítnuto + Vyřízeno (důvod + přejmenován zpět na KFC)`.
- Návrat na `Události – Výpis`.

## Tooling potřeba v Atrium
- Šablona detailu události s diff sekcí název (`-`/`+` řádky), seznamem ověřovacích odkazů (klikací), poznámkou, tlačítkem `Zobrazit profil`, stavovými štítky a Chatem; vazba na schvalovací workflow názvu profilu a návrat k poslednímu schválenému názvu při zamítnutí.
