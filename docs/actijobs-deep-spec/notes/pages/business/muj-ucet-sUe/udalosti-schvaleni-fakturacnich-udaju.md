# Události – Schválení fakturačních údajů

- **ID:** `business/muj-ucet-sUe/udalosti-schvaleni-fakturacnich-udaju`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-fakturacnich-udaju
- **Důvěryhodnost:** vysoká – tři screenshoty detailu (Schváleno / Vyřizuje se / Zamítnuto) odpovídají textu; drobnost: text zmiňuje jen tlačítko `Zobrazit fakturační údaje` u schváleného stavu, ale screenshot ho má ve všech stavech.

## Shrnutí
Detail události `Schválení fakturačních údajů`, která vzniká, když firma požádá o schválení upravených fakturačních údajů (nejčastěji změny DIČ). Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), uživatele, e-mail, firmu a upravované údaje (původní a nové DIČ s barevnými znaménky mínus/plus) s tlačítkem `Zobrazit fakturační údaje`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička `frantisek.novak`, zvonek s badge `26`, breadcrumb `ActiJobs – Účet – Události – Detail události`.
- Událost iniciuje firma žádostí o změnu fakturačních údajů; řeší ji interní řešitel (`Převzal: Lukáš Mára`).
- Uživatel vidí výsledek, může otevřít detail fakturačních údajů a komunikovat přes `Chat`.

## Obrazovky a stavy
1. **Schváleno** (obr. 1 `udalosti-fakturace-schvaleno.png`).
   - Karta „Schválení fakturačních údajů“, vpravo nahoře malé tlačítko s bublinou (Chat).
   - Oznámení (teal tečka): „Úprava fakturačních údajů byla schválena“.
   - Metadata: `Číslo události` `#0000006`, `Stav` zelený štítek `Schváleno` + šedý `Vyřízeno`, `Převzal` `Lukáš Mára`; `Uživatel` `František Omáčka`, `Email` `frantisek.omacka@amrest.cz`, `Firma` `Amrest a.s.`.
   - Sekce `Upravované údaje` (šedý pruh, vpravo bílé ohraničené tlačítko `Zobrazit fakturační údaje`): řádek s červenou čtverečkovou ikonou mínus `DIČ: CZ27604977` (původní) a řádek s teal čtverečkovou ikonou plus `DIČ: CZ27604456` (nové).
   - Dole široké bílé tlačítko `Chat`.
2. **Vyřizuje se** (obr. 2 `udalosti-fakturace-vyrizuje.png`).
   - Oznámení (šedá tečka): „Požadavek na úpravu fakturačních údajů byl přijat. V nejbližší možné době ho budeme řešit.“
   - `Stav`: modrý štítek `Vyřizuje se`.
   - Sekce `Upravované údaje` a tlačítko `Zobrazit fakturační údaje` přítomny, stejné hodnoty DIČ.
3. **Zamítnuto** (obr. 3 `udalosti-fakturace-zamitnuto.png`).
   - Oznámení (červená tečka): „Úprava fakturačních údajů nebyla schválena“; pod tím šedě „Změněné DIČ jsme nenašli v oficiálních rejstřících“.
   - `Stav`: červený štítek `Zamítnuto` + šedý `Vyřízeno`.
   - Sekce `Upravované údaje` + `Zobrazit fakturační údaje` (stejné hodnoty DIČ: staré `CZ27604977` mínus, nové `CZ27604456` plus).

## Uživatelský průběh (kroky)
1. Firma požádá o schválení upravených fakturačních údajů (nejčastěji změna DIČ) → vznikne událost `Schválení fakturačních údajů` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení o přijetí žádosti, přehled upravovaných údajů (staré DIČ mínus → nové DIČ plus), tlačítko `Zobrazit fakturační údaje` → otevře detail fakturačních údajů (mimo tuto stránku); uživatel může kliknout `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Úprava fakturačních údajů byla schválena“.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Úprava fakturačních údajů nebyla schválena“ + důvod „Změněné DIČ jsme nenašli v oficiálních rejstřících“.
4. `Zobrazit fakturační údaje` je dostupné ve všech stavech; `Chat` ve všech stavech.

## Formuláře, pole a tabulky
- Detailní karta události. Metadata řádky s ikonami:
  - `Číslo události` (`#0000006`), `Stav` (štítky), `Převzal` (`Lukáš Mára`), `Uživatel` (`František Omáčka`), `Email` (`frantisek.omacka@amrest.cz`), `Firma` (`Amrest a.s.`).
- Sekce `Upravované údaje`: seznam změn formátu `- DIČ: CZ27604977` (červeně mínus) / `+ DIČ: CZ27604456` (teal plus); hlavička sekce obsahuje tlačítko `Zobrazit fakturační údaje`.
- Akce: `Chat`, `Zobrazit fakturační údaje`.

## Pravidla a validace
- Událost vzniká, když firma požádá o schválení upravených fakturačních údajů (nejčastěji změny DIČ).
- Zobrazují se původní i nové hodnoty měněného údaje (označení změny mínus/plus).
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Důvod zamítnutí (mockup): „Změněné DIČ jsme nenašli v oficiálních rejstřících“ → validace nového DIČ proti oficiálním rejstříkům.

## Navigace a vazby
- Breadcrumb: `ActiJobs – Účet – Události – Detail události`.
- Tlačítko `Zobrazit fakturační údaje` → detail fakturačních údajů (mimo tuto stránku).
- Odkazy: `Události – Výpis`, `Události – přehled`, `Chat`.

## Data a entity
- Událost `Schválení fakturačních údajů` (číslo `#0000006`, stav, řešitel).
- Uživatel (`František Omáček`, `frantisek.omacka@amrest.cz`), firma (`Amrest a.s.`).
- Upravované údaje: původní DIČ `CZ27604977`, nové DIČ `CZ27604456`.

## Obrázky (co na nich skutečně je)
1. **Událost Schválení fakturačních údajů - Schváleno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-fakturace-schvaleno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-fakturace-schvaleno.png – štítky `Schváleno` + `Vyřízeno`, oznámení „Úprava fakturačních údajů byla schválena“, firma Amrest a.s., upravované údaje `- DIČ: CZ27604977` / `+ DIČ: CZ27604456`, tlačítko `Zobrazit fakturační údaje`, Chat. Potvrzuje text.
2. **Událost Schválení fakturačních údajů - Vyřizuje se** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-fakturace-vyrizuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-fakturace-vyrizuje.png – štítek `Vyřizuje se`, oznámení „Požadavek na úpravu fakturačních údajů byl přijat…“, stejné upravované údaje, `Zobrazit fakturační údaje`, Chat. Potvrzuje text.
3. **Událost Schválení fakturačních údajů - Zamítnuto** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-fakturace-zamitnuto.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-fakturace-zamitnuto.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Úprava fakturačních údajů nebyla schválena“ / „Změněné DIČ jsme nenašli v oficiálních rejstřících“, stejné údaje, `Zobrazit fakturační údaje`, Chat. Potvrzuje text.

## Rozpory a otevřené otázky
- Text zmiňuje tlačítko `Zobrazit fakturační údaje` jen u stavu Schváleno, ale screenshot ho má ve všech třech stavech – sjednotit popis.
- Rozdíl mezi textem a screenshotem: text „otevře detail“ vs. tlačítko v hlavičce sekce `Upravované údaje`; cílový detail fakturačních údajů není v této stránce specifikován.
- Text uvádí „původní a nové DIČ“; screenshot ukazuje formát `- DIČ: …` / `+ DIČ: …` bez vysvětlení legendy (lze odvodit mínus=staré, plus=nové).
- Mockup: všechny stavy mají stejné číslo události `#0000006` a stejná data; chybí pole data vytvoření/vyřízení (na rozdíl od Schválení loga).
- Není popsáno, které další fakturační údaje (kromě DIČ) lze měnit a zda lze měnit více údajů najednou.

## Poznámka pro krokovou vizualizaci
- Uzel `Žádost firmy o úpravu fakturačních údajů` → `Událost Schválení fakturačních údajů – Vyřizuje se` (oznámení + sekce Upravované údaje `- DIČ … / + DIČ …`).
- Z detailu hrany: `Zobrazit fakturační údaje` → `Detail fakturačních údajů`; `Chat` → `Chat`.
- Hrana `Vyřízení řešitelem` → `Schválit` → `Detail – Schváleno + Vyřízeno`; `Zamítnout` → `Detail – Zamítnuto + Vyřízeno (Změněné DIČ jsme nenašli v oficiálních rejstřících)`.
- Návrat na `Události – Výpis`.

## Tooling potřeba v Atrium
- Šablona detailu události s diff-sekcí `Upravované údaje` (červené mínus / teal plus řádky), tlačítkem pro otevření detailu entity, stavovými štítky a Chatem; evidence změn fakturačních údajů (stará/nová hodnota).
