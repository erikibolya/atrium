# Události – Ověření identity firmy

- **ID:** `business/muj-ucet-sUe/udalosti-overeni-identity-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-overeni-identity-firmy
- **Důvěryhodnost:** vysoká – tři screenshoty detailu odpovídají textu (Schváleno / Vyřizuje se / Zamítnuto); drobné rozdíly v popiscích polí mezi stavy a chybějící datum vyřízení na screenshotu.

## Shrnutí
Detail události `Ověření identity firmy`, která vzniká při registraci, když se nepodaří automaticky ověřit identitu firmy (např. skrze platební metodu). Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), uživatele, e-mail, ověřovanou firmu (název, adresa, IČO, DIČ) a důvod automatického neschválení/neověření a tlačítko `Chat`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička `frantisek.novak`, zvonek s badge `26`, breadcrumb `ActiJobs – Účet – Události – Detail události`.
- Událost vzniká při registraci firmy (uživatel zadá firmu k ověření); řeší ji interní ověřovatel (`Převzal: Lukáš Mára`).
- Uživatel vidí výsledek a může komunikovat přes `Chat`.

## Obrazovky a stavy
1. **Schváleno** (obr. 1 `udalosti-overeni-schvaleno.png`).
   - Karta „Ověření identity firmy“, vpravo nahoře tlačítko s bublinou (Chat).
   - Oznámení (teal tečka): „Ověření identity firmy bylo schváleno“.
   - Metadata: `Číslo události` `#0000006`, `Stav` zelený štítek `Schváleno` + šedý `Vyřízeno`, `Převzal` `Lukáš Mára`; `Uživatel` `František Omáčka`, `Email` `frantisek.omacka@amrest.cz`.
   - Sekce `Ověřovaná firma`: `Amrest a.s.`, `Platnéřská 191/6`, `110 00 Praha 1 - Staré město`, `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604977`.
   - Sekce `Další informace`: label `Důvod neschválení identity` + šedý text „Nepodařilo se automaticky ověřit identitu vaší firmy skrze platební metodu“.
   - Dole široké bílé tlačítko `Chat` s ikonou bublin.
2. **Vyřizuje se** (obr. 2 `udalosti-overeni-vyrizuje.png`).
   - Oznámení (šedá tečka): „Ověření identity firmy se právě schvaluje“.
   - `Stav`: modrý štítek `Vyřizuje se`.
   - Sekce `Další informace`: label `Důvod neověření identity` + stejný šedý text „Nepodařilo se automaticky ověřit identitu vaší firmy skrze platební metodu“.
   - Ostatní shodné.
3. **Zamítnuto** (obr. 3 `udalosti-overeni-zamitnuto.png`).
   - Oznámení (červená tečka): „Ověření identity firmy nebylo schváleno“; pod tím šedě „Nepodařilo se nám ověřit zda je firma vaše nebo máte právo firmu zastupovat“.
   - `Stav`: červený štítek `Zamítnuto` + šedý `Vyřízeno`.
   - Sekce `Další informace`: label `Důvod automatického neschválení identity` + šedý text „Nepodařilo se automaticky ověřit identitu vaší firmy skrze platební metodu“.
   - Ostatní shodné.

## Uživatelský průběh (kroky)
1. Registrace firmy → systém se pokusí automaticky ověřit identitu (platební metodou) → pokud selže, vznikne událost `Ověření identity firmy` ve stavu `Vyřizuje se` → uživatel ji uvidí v `Události – Výpis`.
2. Otevření detailu ve stavu `Vyřizuje se`: oznámení „Ověření identity firmy se právě schvaluje“, údaje o ověřované firmě a důvodu neověření; uživatel může kliknout `Chat`.
3. Ověřovatel událost vyřídí:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Ověření identity firmy bylo schváleno“.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Ověření identity firmy nebylo schváleno“ + vysvětlení (nepodařilo se ověřit vlastnictví/zastupování firmy), důvod automatického neshválení.
4. `Chat` je dostupný ve všech stavech; klik → otevře chat s řešitelem (mimo stránku).

## Formuláře, pole a tabulky
- Detailní karta události (bez formuláře). Metadata řádky s ikonami:
  - `Číslo události` (`#0000006`), `Stav` (štítky), `Převzal` (`Lukáš Mára`), `Uživatel` (`František Omáčka`), `Email` (`frantisek.omacka@amrest.cz`).
- Sekce `Ověřovaná firma`: název firmy (`Amrest a.s.`), ulice (`Platnéřská 191/6`), město/PSČ (`110 00 Praha 1 - Staré město`), stát (`Česká Republika`), `IČO: 27604977`, `DIČ: CZ27604977`.
- Sekce `Další informace`: popisek se mění podle stavu (`Důvod neověření identity` / `Důvod neschválení identity` / `Důvod automatického neschválení identity`) + text důvodu.
- Akce: `Chat` (hlavička i spodní tlačítko).

## Pravidla a validace
- Událost vzniká při registraci, když se nepodaří automaticky ověřit identitu firmy.
- Důvod automatického neschválení (mockup): „Nepodařilo se automaticky ověřit identitu vaší firmy skrze platební metodu“.
- Stavy: `Vyřizuje se` (jen modrý štítek), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Text slibuje v detailu schváleného stavu „datum vyřízení a řešitel“ – na screenshotu je jen `Převzal: Lukáš Mára`, datum vyřízení chybí.

## Navigace a vazby
- Breadcrumb: `ActiJobs – Účet – Události – Detail události`.
- Odkazy: `Události – Výpis`, kapitola `Události – přehled`, `Chat`.

## Data a entity
- Událost `Ověření identity firmy` (číslo `#0000006`, stav, řešitel `Převzal`, oznámení, důvod).
- Uživatel (`František Omáčka`, e-mail `frantisek.omacka@amrest.cz`).
- Ověřovaná firma (`Amrest a.s.`, adresa, `IČO: 27604977`, `DIČ: CZ27604977`).

## Obrázky (co na nich skutečně je)
1. **Událost Ověření identity firmy - Schváleno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-overeni-schvaleno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-overeni-schvaleno.png – štítky `Schváleno` + `Vyřízeno`, oznámení „Ověření identity firmy bylo schváleno“, firma Amrest a.s. s adresou/IČO/DIČ, důvod neschválení identity, Chat. Potvrzuje text; rozchází se v tom, že chybí datum vyřízení, a v popisku „Důvod neschválení identity“ i u schváleného stavu.
2. **Událost Ověření identity firmy - Vyřizuje se** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-overeni-vyrizuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-overeni-vyrizuje.png – štítek `Vyřizuje se`, oznámení „Ověření identity firmy se právě schvaluje“, stejné údaje o firmě, label „Důvod neověření identity“, Chat. Potvrzuje text.
3. **Událost Ověření identity firmy - Zamítnuto** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-overeni-zamitnuto.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-overeni-zamitnuto.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Ověření identity firmy nebylo schváleno“ + „Nepodařilo se nám ověřit zda je firma vaše nebo máte právo firmu zastupovat“, label „Důvod automatického neschválení identity“, Chat. Potvrzuje text.

## Rozpory a otevřené otázky
- Text u stavu Schváleno zmiňuje „datum vyřízení a řešitel“ – na screenshotu datum vyřízení chybí (na rozdíl od události Schválení loga, kde je `Vytvořeno`/`Vyřízeno`).
- Popisek důvodu se v každém stavu jmenuje jinak (`Důvod neověření identity`, `Důvod neschválení identity`, `Důvod automatického neschválení identity`) – sjednotit.
- U schváleného stavu je zobrazen „Důvod neschválení identity“, i když byla žádost schválena – pravděpodobně jde o původní důvod automatického neúspěchu; nejasné, zda má pole u schváleného stavu být.
- Chybí popis, co přesně uživatel při registraci vyplňuje a jak „platební metoda“ ověřuje identitu (mimo rozsah stránky).
- Všechny stavy mají stejné číslo `#0000006` a stejná data (mockup).

## Poznámka pro krokovou vizualizaci
- Uzel `Registrace firmy` → podmínka `Automatické ověření identity selhalo` → `Událost Ověření identity firmy – Vyřizuje se` (oznámení „se právě schvaluje“).
- Z detailu hrana `Chat` → `Chat`.
- Hrana `Vyřízení ověřovatelem` → větvení: `Schválit` → `Detail – Schváleno + Vyřízeno`; `Zamítnout` → `Detail – Zamítnuto + Vyřízeno (důvod + vysvětlení)`.
- Návrat na `Události – Výpis` / `Události – přehled`.

## Tooling potřeba v Atrium
- Stejná šablona karty detailu události jako ostatní typy (hlavička, oznámení s barevnou tečkou, metadata, sekce firmy/adresy, sekce důvodu, Chat), stavové štítky a mapování polí podle stavu; entita firma s IČO/DIČ/adresou.
