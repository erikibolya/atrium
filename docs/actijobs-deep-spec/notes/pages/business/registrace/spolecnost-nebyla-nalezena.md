# Společnost nebyla nalezena

- **ID:** `business/registrace/spolecnost-nebyla-nalezena`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-nebyla-nalezena
- **Důvěryhodnost:** střední — čistý screenshot potvrzuje chybový stav a text odpovídá; chybí ale screenshot odlišného stavu „selhání API“.

## Shrnutí
Chybový stav kroku „Dokončení registrace – Základní údaje“, kdy dotaz na rejstřík proběhl, ale společnost podle zadaného IČO nebyla nalezena. Uživatel vidí červené hlášení se zadaným IČO a tlačítko `Zadat znovu`, které ho vrátí na zadání státu a IČO; bez platného IČO nemůže pokračovat v registraci.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (`frantisek.navak` v hlavičce). Nemůže pokračovat dál než na `Zadat znovu` / opravu IČO.
- Jiné role nejsou popsány.

## Obrazovky a stavy
### Stav „Společnost nebyla nalezena“ (business-003-clean.png)
- **Hlavička:** bílá, logo ActiJobs vlevo, vpravo blok burger + uživatel `frantisek.navak`.
- **Karta:** `Dokončení registrace` / `Základní údaje` na světle šedém pozadí.
- **Levý panel:** světle šedá karta se třemi teal odrážkami (stejné instrukce jako v kroku Základní údaje: „Zadejte v jaké zemi Vaše společnost podniká a má sídlo“, „Zadejte IČO Vaší společnosti a my Vám automaticky vyplníme údaje společnosti“, „Potvrďte správnost údajů a pokračujte v dokončení registrace na druhý krok, kde vyplníte nastavení společnosti.“).
- **Pravý sloupec:**
  - **Červené chybové hlášení** (světle růžový pruh): červená ikona křížku v kroužku + text `Společnost nebyla nalezena` (červeně).
  - **Karta s IČO** (bílá, šedý rámeček): centrovaně `IČO 27614876`.
  - Text `Udělali jste chybu v zadání IČO ? Zadejte znovu` (tučně).
  - Teal tlačítko `Zadat znovu` přes celou šířku.
- **Patička:** Podmínky užívání, Obchodní podmínky, Provozovatel; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

### Stav „selhání API“ (text, bez screenshotu)
- Dle textu: pokud selže samotné volání API (nejen nenalezení), zobrazí se chybová hláška formuláře — odlišný stav od „Společnost nebyla nalezena“. Vzhled/text není doložen.

## Uživatelský průběh (kroky)
1. Uživatel v kroku Základní údaje zadá stát + IČO (např. `27614876`) a klikne `Pokračovat` → systém se dotáže rejstříku.
2. Dotaz proběhne, ale subjekt není nalezen → zobrazí se stav `Společnost nebyla nalezena` s IČO `27614876` a tlačítkem `Zadat znovu`.
3. Uživatel klikne `Zadat znovu` → návrat na formulář zadání státu a IČO (opravení překlepu / jiného čísla).
4. Uživatel zadá platné IČO a odešle → přechod do stavu `Subjekt nalezen` (viz `spolecnost-byla-nalezena`).
5. Větev technické chyby API → zobrazí se chybová hláška formuláře (obsah není na stránce specifikován).

## Formuláře, pole a tabulky
- Žádná editovatelná pole; zobrazeno jen `IČO 27614876` a akce `Zadat znovu`.
- Nelze pokračovat (chybí tlačítko Pokračovat).

## Pravidla a validace
- Stav nastává jen tehdy, když dotaz na rejstřík proběhl úspěšně, ale společnost nebyla nalezena.
- Text explicitně rozlišuje: (a) společnost nenalezena vs. (b) selhání API → chybová hláška formuláře.
- Bez nalezení platného IČO nelze pokračovat v registraci.

## Navigace a vazby
- Předchozí krok: `business/registrace/vyplneni-statu-a-ica`.
- `Zadat znovu` → návrat na zadání státu a IČO.
- Úspěšná oprava → `business/registrace/spolecnost-byla-nalezena`.
- Související stavy: `spolecnost-byla-jiz-zaregistrovana`, `spolecnost-byla-nalezena-proces-doplneni-nalezitosti`.
- Patička: Podmínky užívání, Obchodní podmínky, Provozovatel.

## Data a entity
- **Zadané IČO** (zobrazené v chybové kartě, zde `27614876`), výsledek ověření v rejstříku (nenalezeno), chybový stav formuláře.

## Obrázky (co na nich skutečně je)
- **1. Společnost nebyla nalezena** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-003-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-003-clean.png
  - Zobrazuje přesně popsaný layout: levý instrukční panel se 3 body, vpravo růžový pruh s červeným křížkem a textem `Společnost nebyla nalezena`, kartu `IČO 27614876`, text `Udělali jste chybu v zadání IČO ? Zadejte znovu` a teal tlačítko `Zadat znovu`, patička s copyrightem a logem ActiUnit.
  - **Potvrzuje text** (červené hlášení se zadaným IČO, tlačítko Zadat znovu, nemožnost pokračovat).
  - Drobnost: text píše „tlačítko Zadat znovu“ — na screenshotu je teal plné tlačítko `Zadat znovu` (stejný label jako u outline tlačítka ve stavu „Subjekt nalezen“).

## Rozpory a otevřené otázky
- Chybí screenshot a přesný text chybové hlášky při selhání API (text ho jen zmiňuje).
- Není popsán formát validace IČO před odesláním (zda nečíselné/špatně dlouhé IČO zachytí formulář dřív než API).
- Není jasné, zda je `Zadat znovu` jen návrat na formulář (bez modalů) — dle textu ano, screenshot to potvrzuje nepřímo.
- Dvojí použití labelu `Zadat znovu` (plné teal tlačítko zde vs. outline tlačítko ve stavu „Společnost byla nalezena“) — vizuálně odlišné, funkce stejná.

## Poznámka pro krokovou vizualizaci
- `Základní údaje (Stát + IČO)` → `Pokračovat` → `Ověření v rejstříku` → hrana `nenalezeno` → `Společnost nebyla nalezena (IČO + Zadat znovu)`.
- Z chybového stavu hrana `Zadat znovu` → zpět na `Základní údaje`.
- Hrana `selhání API` → `Chybová hláška formuláře` (samostatný chybový uzel, obsah TBD).
- Hrana `oprava IČO → Pokračovat` → `Subjekt nalezen`.

## Tooling potřeba v Atrium
- Error-state karta sbarevným pruhem, ikonou křížku, zobrazením zadané hodnoty (IČO) a primární akcí návratu na formulář.
- Rozlišení business chyby (nenalezeno) vs. technické chyby (API error) v modelu stavů.
- Propojení chybového stavu zpět na editovatelný formulářový krok (retry smyčka).
