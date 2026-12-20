# Události – Odblokování nabídky

- **ID:** `business/muj-ucet-sUe/udalosti-odblokovani-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-odblokovani-nabidky
- **Důvěryhodnost:** vysoká – 4 screenshoty detailu události plně odpovídají 4 popsaným stavům; drobné nekonzistence jen v popiscích/datech (název události v hlavičce „Odblokování nabídky“ vs. odstavec „vyřízená událost“ apod.).

## Shrnutí
Detail události typu `Odblokování nabídky`, která vzniká, když inzerent požádá o odblokování zablokované inzerované nabídky. Detail zobrazuje název události, oznámení (výsledkovou hlášku), číslo události, stav (Vyřizuje se / Schváleno / Zamítnuto + Vyřízeno), řešitele (`Převzal`), uživatele, inzerenta, zablokovanou nabídku (název, lokalita, charakteristiky, mzdový/benefit štítek, zbývající dny), důvod zablokování, poznámku inzerenta a tlačítko `Chat`. Stránka ukazuje čtyři stavy: Vyřizuje se, Schváleno – aktivní nabídka, Zamítnuto, Zamítnuto – smazaná nabídka.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička s uživatelem `frantisek.novak`, zvonek s badge `26`, breadcrumb `ActiJobs – Účet – Události – Detail události`.
- Zákazník/inzerent vidí stav své žádosti a může komunikovat přes `Chat`.
- Událost řeší administrátor/operátor (v ukázce `Lukáš Mára` jako `Převzal`).
- Oprávnění k vyřízení (Schválit/Zamítnout) nejsou na této stránce popsána – jde o pohled uživatele/inzerenta.

## Obrazovky a stavy
1. **Vyřizuje se** (obr. 1 `udalosti-odblokovani-vyrizuje.png`).
   - Hlavička karty „Odblokování nabídky“ vlevo, vpravo malé tlačítko s ikonou bublin (Chat).
   - Oznámení (šedá tečka): „Požadavek na odblokování Vaší nabídky byl přijat. V nejbližší možné době ho budeme řešit.“
   - Metadata řádky s šedými ikonami: `Číslo události` `#0000006`, `Stav` modrý štítek `Vyřizuje se` (s ikonou hodin), `Převzal` `Lukáš Mára`; oddělené: `Uživatel` `František Omáčka`, `Inzerent` odkaz `KFC` + šedě `• Amrest a.s.`.
   - Sekce `Zablokovaná nabídka` (šedý pruh): karta nabídky – teal tučný název `Obchodní zástupce`, řádky s ikonami: lokalita `Kocourkova 456/16, Jihlava`, `Částečně vyžaduje cestování`, `Převážně z domova/online`, kontakt `Vendelín Pizděc`; vpravo fialový štítek `PLATINUM` a šedý `Zbývá 26 dní`.
   - Sekce `Další informace`: `Důvod zablokování nabídky:` „Vulgární slova v textu nabídky“; `Vaše poznámka:` „Nesouhlasíme z blokováním nabídky. U nás v Ostravě je "Pičo" slušné slovo.“
   - Dole široké bílé tlačítko s ikonou bublin `Chat`.
2. **Schváleno – aktivní nabídka** (obr. 2 `udalosti-odblokovani-aktivni-schvaleno.png`).
   - Oznámení dva teal odrážky: „Nabídka byla odblokována a pokračování inzerce spuštěno.“ a „Nabídka byla odblokována. Je možné jí znovu inzerovat.“
   - `Stav`: zelený štítek `Schváleno` (fajfka) + šedý štítek `Vyřízeno` (fajfka v kruhu).
   - Ostatní obsah (zablokovaná nabídka, důvod, poznámka, Chat) shodný.
3. **Zamítnuto** (obr. 3 `udalosti-odblokovani-zamitnuto.png`).
   - Oznámení červená tečka: „Nabídka nebyla odblokována. Řešení najdete v sekci "Nabídky - Blokované nabídky"“ (část v uvozovkách je teal odkaz), pod tím šedě „Nabídka stále obsahuje vulgární slovo“.
   - `Stav`: červený štítek `Zamítnuto` (křížek) + šedý `Vyřízeno`.
   - Dole pouze `Chat`.
4. **Zamítnuto – smazaná nabídka** (obr. 4 `udalosti-odblokovani-zamitnuto-smazana.png`).
   - Oznámení: „Nabídka nebyla odblokována a byla smazána“, šedě „Opakovaně nebyl odstraněn důvod“.
   - `Stav`: `Zamítnuto` + `Vyřízeno`.
   - Dole vedle `Chat` (bílý) přibývá teal tlačítko `Blokované nabídky` s ikonou dokumentu.

## Uživatelský průběh (kroky)
1. Inzerent podá žádost o odblokování zablokované nabídky (mimo tuto stránku) → vznikne událost `Odblokování nabídky` ve stavu `Vyřizuje se` → uživatel ji najde v `Události – Výpis` a otevře detail.
2. Detail ve stavu `Vyřizuje se`: uživatel vidí oznámení o přijetí, číslo události, řešitele, zablokovanou nabídku, důvod blokace, vlastní poznámku; může kliknout `Chat` → otevře se komunikace (modal/chat).
3. Řešitel vyřídí žádost (mimo tuto obrazovku):
   - **Schválení** → detail přejde do stavu `Schváleno` + `Vyřízeno`, oznámení „Nabídka byla odblokována a pokračování inzerce spuštěno.“ / „Je možné jí znovu inzerovat.“ → inzerent může nabídku znovu inzerovat.
   - **Zamítnutí (nabídka existuje)** → stav `Zamítnuto` + `Vyřízeno`, oznámení s odkazem na `Nabídky - Blokované nabídky` + důvod; uživatel může kliknout na odkaz → přejde do sekce blokovaných nabídek.
   - **Zamítnutí + smazání nabídky** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Nabídka nebyla odblokována a byla smazána“; uživatel může kliknout `Blokované nabídky` → přejde na panel blokovaných nabídek.
4. `Chat` je dostupný ve všech stavech.

## Formuláře, pole a tabulky
- Nejde o formulář, ale detailní kartu události. Řádky metadat (label vlevo šedě s ikonou, hodnota vpravo):
  - `Číslo události` (`#0000006`), `Stav` (jeden nebo dva štítky), `Převzal` (jméno řešitele), `Uživatel` (jméno), `Inzerent` (název profilu odkaz + firma).
- Sekce `Zablokovaná nabídka`: název pozice (teal odkaz), lokalita, charakteristiky (cestování, práce z domova), kontaktní osoba (`Vendelín Pizděc`), štítek balíčku (`PLATINUM` fialový; dle screenshotu), zbývající dny (`Zbývá 26 dní`).
- Sekce `Další informace`: `Důvod zablokování nabídky:` a `Vaše poznámka:`.
- Akce: tlačítko `Chat` (v hlavičce i dole), odkaz `Nabídky - Blokované nabídky`, tlačítko `Blokované nabídky` (jen ve stavu zamítnuto-smazána).

## Pravidla a validace
- Stavové dvojice: `Vyřizuje se` (jen modrý štítek), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Schválení = obnovení inzerce (nabídku lze znovu inzerovat).
- Zamítnutí = nabídka zůstává blokovaná (řešení v `Nabídky - Blokované nabídky`); pokud byla mezitím smazána, přibývá tlačítko `Blokované nabídky`.
- Událost vzniká, když inzerent požádá o odblokování nabídky, která byla zablokována; zablokování má důvod (v ukázce „Vulgární slova v textu nabídky“).

## Navigace a vazby
- Breadcrumb: `ActiJobs – Účet – Události – Detail události`.
- Odkazy: `Události – Výpis` (seznam událostí), `Události – přehled` (kapitola), odkaz `Nabídky - Blokované nabídky` v zamítnutém stavu, tlačítko `Blokované nabídky` (stav smazaná), `Chat`, odkaz na profil `KFC`.
- Souvisí s knihou Nabídky (`Panel blokovaných nabídek`, `Stavy nabídky`).

## Data a entity
- Událost (typ `Odblokování nabídky`, číslo `#0000006`, stav `Vyřizuje se`/`Schváleno`/`Zamítnuto` + `Vyřízeno`, datum vzniku/vyřízení, řešitel `Převzal`, oznámení).
- Uživatel (`František Omáčka`), inzertní profil (`KFC`, firma `Amrest a.s.`), zablokovaná nabídka (pozice `Obchodní zástupce`, lokalita, charakteristiky, kontakt, balíček `PLATINUM`, zbývající dny, důvod blokace, poznámka inzerenta).

## Obrázky (co na nich skutečně je)
1. **Událost Odblokování nabídky - Vyřizuje se** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-odblokovani-vyrizuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-odblokovani-vyrizuje.png – detail s modrým štítkem `Vyřizuje se`, oznámením „Požadavek na odblokování Vaší nabídky byl přijat…“, číslem `#0000006`, řešitelem Lukáš Mára, uživatelem František Omáčka, inzerentem KFC/Amrest a.s., zablokovanou nabídkou Obchodní zástupce (PLATINUM, Zbývá 26 dní), důvodem „Vulgární slova v textu nabídky“, poznámkou o slově „Pičo“, tlačítkem Chat. Potvrzuje text.
2. **Událost Odblokování nabídky - Schváleno, aktivní nabídka** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-odblokovani-aktivni-schvaleno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-odblokovani-aktivni-schvaleno.png – štítky `Schváleno` + `Vyřízeno`, dvě teal oznámení o odblokování a možnosti znovu inzerovat; ostatní shodné. Potvrzuje text.
3. **Událost Odblokování nabídky - Zamítnuto** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-odblokovani-zamitnuto.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-odblokovani-zamitnuto.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Nabídka nebyla odblokována. Řešení najdete v sekci "Nabídky - Blokované nabídky"“ + „Nabídka stále obsahuje vulgární slovo“, dole Chat. Potvrzuje text.
4. **Událost Odblokování nabídky - Zamítnuto, smazaná** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-odblokovani-zamitnuto-smazana.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-odblokovani-zamitnuto-smazana.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Nabídka nebyla odblokována a byla smazána“ / „Opakovaně nebyl odstraněn důvod“, dole Chat + teal `Blokované nabídky`. Potvrzuje text.

## Rozpory a otevřené otázky
- Všechny screenshoty mají jako datum „Před 3 hodinami“/stejné číslo `#0000006` a stejná data (mockup) – u detailu událostí chybí pole Datum vyřízení/Vytvořeno, které mají jiné typy událostí (Schválení loga).
- Stav „Vyřízeno“ je na obrazovkách jen jako druhý štítek vedle Schváleno/Zamítnuto, ale `Události – Výpis` ho uvádí jako samostatný stav – není jasné, zda může být událost jen ve stavu `Vyřízeno` bez Schváleno/Zamítnuto.
- Kdo a kde akci Schválit/Zamítnout provádí (admin sekce) není na této stránce popsáno.
- V oznámení se používá odkaz na `Nabídky - Blokované nabídky`, ale v UI knihy Nabídky se kategorie jmenuje `Blokované` / panel blokovaných nabídek – sjednotit název.
- Text uvádí „záložka/sekce“ v uvozovkách; screenshoty ukazují tlačítko `Blokované nabídky` jen ve stavu smazaná, v zamítnutém stavu je jen textový odkaz.

## Poznámka pro krokovou vizualizaci
- Uzel `Události – Výpis` → klik na řádek `Odblokování nabídky` → `Detail události – Vyřizuje se`.
- Z detailu hrana `Chat` → `Chat modal`; hrana `Převzal / Řešitel (admin)` → rozhodnutí:
  - `Schválit` → `Detail – Schváleno + Vyřízeno (Nabídka odblokována, lze znovu inzerovat)`.
  - `Zamítnout` → `Detail – Zamítnuto + Vyřízeno (odkaz "Nabídky - Blokované nabídky")`.
  - `Zamítnout + smazat nabídku` → `Detail – Zamítnuto + Vyřízeno (Nabídka smazána, tlačítko Blokované nabídky)` → `Panel blokovaných nabídek`.
- Hrana `Blokované nabídky / odkaz` → `Nabídky – Blokované`.

## Tooling potřeba v Atrium
- Šablonována karta detailu události s hlavičkou, oznámením (barevná tečka + text/odkaz), metadata řádky, vloženou kartou nabídky, sekcí dalších informací a akčním panelem; stavové štítky (modrý/zelený/červený/šedý) a větvení obsahu podle stavu události; chatovou akci.
