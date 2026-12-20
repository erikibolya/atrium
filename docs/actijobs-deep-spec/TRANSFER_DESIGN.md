# Návrh přenosu do Atria — produktový model místo BookStack hierarchie

## Proč starý model nefungoval

- Funkční mapa začínala na `APP → BookStack police → BookStack kniha → stránka`, takže
  uživatel viděl strukturu zdroje zadání místo struktury aplikace (`Public / Vyhledávání /
  Hledání modal / ...`). BookStack je jen vstup; v produktovém modelu nesmí být vidět jako
  uzel.
- Mockupy byly generované z nadpisů a odstavců textu, ne z layoutu screenshotů; výsledek
  neodpovídal vizuálnímu zadání (barvy, karty, tabulky, modaly, hlavičky/patičky).
- „Flows & algorithms“ míchaly hierarchii, technické vazby a kroky bez rozlišení hlavní
  uživatelské cesty a vedlejších větví; nebylo z nich jasné, co může uživatel v kterém
  kroce udělat.
- Data model byl jeden velký graf 46 entit; bez doménového seskupení a výchozího pohledu
  působil jako nepřehledná pavučina.

## Cílový produktový model (workspace v3 / nový Brief)

Navrhuji nahradit `spec_nodes` vázané na stránky modelem:

```jsonc
{
  "schema_version": 3,
  "apps": [
    { "key": "public", "name": "ActiJobs Public", "audience": "Uchazeč o práci" },
    { "key": "business", "name": "ActiJobs Business", "audience": "Firma a inzerent" },
    { "key": "admin", "name": "ActiJobs Admin", "audience": "Administrace portálu" }
  ],
  "modules": [
    { "id": "public-search", "app": "public", "title": "Vyhledávání a výpis nabídek" }
  ],
  "screens": [
    {
      "id": "screen-public-search-modal",
      "app": "public",
      "module": "public-search",
      "title": "Hledání – fullscreen modální okno",
      "layout": "fullscreen-modal",
      "reference_screenshots": [
        { "id": "img-hledani-default", "alt": "Hledání – fullscreen modální okno", "url": "..." }
      ],
      "states": [
        {
          "id": "state-empty",
          "name": "Výchozí / bez filtrů",
          "when": "uživatel nevyplnil žádný filtr",
          "description": "Co uživatel vidí (layout, komponenty, labely, barvy)...",
          "actions": [
            { "label": "Zobrazit X nabídek", "next": "screen-public-results", "effect": "..." }
          ],
          "rules": ["..."],
          "evidence": ["img-hledani-default"]
        }
      ],
      "provenance": {
        "source_kind": "assignment-page",
        "source_page": "public/hledani/default",
        "source_url": "https://bookstack.../page/default",
        "confidence": "high",
        "contradictions": []
      }
    }
  ],
  "journeys": [
    {
      "id": "public-apply",
      "app": "public",
      "title": "Od hledání k odeslané odpovědi",
      "actor": "Uchazeč",
      "goal": "Najít nabídku a odeslat odpověď",
      "main_steps": [
        { "id": "step-home", "screen": "screen-public-home", "state": "state-logged-out", "action": "Hledat práci", "next": "step-search" }
      ],
      "branches": [
        { "from": "step-detail", "condition": "uživatel není přihlášen", "to": "step-auth", "label": "Přihlásit se" }
      ]
    }
  ],
  "data_model": {
    "domains": [
      { "key": "candidate", "title": "Uchazeč a účet", "entities": ["..."] },
      { "key": "offers", "title": "Nabídky a inzerce", "entities": ["..."] }
    ]
  }
}
```

## Mapování na UI Atrium Brief

- **Přehled**: dlaždice aplikací (Public/Business/Admin) → moduly → počty obrazovek/stavů/kroků;
  žádné BookStack názvy. Zdroj zadání je jen v detailu přes provenance odkaz.
- **Funkční mapa (pavouk)**: `Aplikace → Modul → Obrazovka → Stav/Akce` s drill-downem; v
  rootu vždy 3 aplikace. Místo „BookStack police/kniha“ jsou knihy/moduly produktové
  (Vyhledávání, Detail nabídky, Můj účet, …).
- **Průběhy (Flows)**: místo technického grafu **scénáře uživatele** — hlavní kroky jako
  číslovaná cesta, vedlejší kroky/modaly/větve oddělené. Každý krok = co uživatel udělá,
  co uvidí, kam to vede. Kliknutím na krok se zobrazí jeho obrazovka a skutečný screenshot.
- **Obrazovky / Prototyp**: galerie podle aplikace/modulu; každá obrazovka má stavy s
  vlastním screenshotem a popisem „Co uživatel vidí“ + „Co může udělat“. Mockup vychází
  z reálného layoutu (ideálně HTML/CSS recreate podle screenshotu + originál jako reference).
- **Datový model**: výchozí pohled po doménách (Uchazeč, Nabídky, Firma, Služby/Peníze,
  Administrace) s malým počtem entit; klik na entitu otevře okolí (focused ER), ne všech
  46 entit najednou. K entity pole + vazby + odkazy na obrazovky.
- **Pravidla / Rozpory**: samostatný registr `needs_decision` / `gap` (rozpory text vs.
  screenshot, chybějící podklady typu `!!DOPLNIT!!`) s odkazy na zdrojové stránky a
  screenshoty; u obrazovky/kroku viditelný badge „rozpor v zadání“.
- **Coverage**: obrazovka → stavy → screenshot → krok → pravidlo; varování na chybějící
  screenshot/zdroj.

## Co je potřeba v Atrium doplnit (tooling)

1. Nový workspace model/validátor pro produktové entity (apps/modules/screens/states/
   journeys) — migrace a MCP read/update.
2. Renderer krokových průběhů (hlavní linka + větve) a napojení na screen/stav.
3. Screenshot evidence store: import obrázků ze zdroje, mapování na stavy, zobrazení
   reference vs. mockup; capy na velikost/rozměry.
4. Doménový ER model (clustery, focused view, mapa entit na obrazovky).
5. Registr rozporů / `needs_decision` s filtrováním a badge v UI.
6. Import pipeline „stránka po stránce“ s mezivýsledky (dossier → poznámky → mega-spec →
   produktový model) a lidským schválením.

## Poznámka k migraci

Stávající `workspace` v2 může zůstat pro starší briefy; nový model lze přidat jako
`schema_version: 3` s adaptérem, který staré `spec_nodes` zobrazí fallbackem. Produkci
ActiJobs přegenerovat z nového modelu až po odsouhlasení prototypu.
