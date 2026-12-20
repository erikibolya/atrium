# Uložit hledání - Přihlášený

- **ID:** `public/hledani/ulozit-hledani-prihlaseny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-prihlaseny
- **Důvěryhodnost:** střední – text popisuje okno „Nastavení ActiAgenta“ s názvem a tlačítky „Uložit / Přenastavit agenta“, ale jediný screenshot ukazuje dialog „Uložit ActiAgenta“ bez viditelného editovatelného pole názvu a s tlačítky Zrušit/Uložit a dvěma volbami frekvence.

## Shrnutí
Uložení hledání v přihlášeném stavu. Uživatel má již účet, takže se rovnou ukládá ActiAgent – bez přihlašování. Po kliknutí na „Uložit hledání“ se zobrazí dialog „Uložit ActiAgenta“ s vygenerovaným názvem (z vybraných profesí), shrnutím filtrů, volbou frekvence upozornění a tlačítky Zrušit/Uložit.

## Aktéři a oprávnění
- Přihlášený uchazeč – může ukládat ActiAgenty přímo z hledání.
- Nepřihlášený – řeší stránka „Uložit hledání – nepřihlášený“ (přihlášení / return link).
- Admin/firma – mimo tento dialog.

## Obrazovky a stavy
### Dialog „Uložit ActiAgenta“ (obr. 1)
- Bílý modální dialog na šedém pozadí, zaoblené rohy: nadpis „Uložit ActiAgenta“ vlevo, tyrkysové kruhové „X“ vpravo.
- Hlavní otázka (šedý pruh, tučně): „Přejete si uložit toto hledání jako ActiAgenta ?“
- Blok s názvem a shrnutím (světle šedý pruh):
  - tučný název (mockup): „Asistentka, Recepční, Administrativní pracovník, Referent“ (generovaný z vybraných profesí, podle textu lze upravit – na screenshotu vypadá jako statický nadpis, bez viditelného input rámce).
  - pod tím šedě shrnutí filtrů: „Jihlava, Plný úvazek, Od 25 000 Kč“.
- Sekce **Upozornění** – nadpis tučně, pod ním šedý text „pokud se objeví nové nabídky zašleme vám upozornění na email“.
- Dvě radio volby (řádky oddělené linkou):
  - „Zasílat upozornění jednou denně“ – vybrané (černý střed s tyrkysovým kroužkem).
  - „Nezasílat upozornění“ – nevybrané.
- Patička: orámované tlačítko „Zrušit“ (tyrkysový text) a plné tyrkysové tlačítko „Uložit“.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel v hledacím modalu vyplní filtry a klikne „Uložit hledání“.
2. Systém otevře dialog „Uložit ActiAgenta“ s otázkou „Přejete si uložit toto hledání jako ActiAgenta ?“, vygenerovaným názvem z vybraných profesí (upravitelným podle textu) a shrnutím filtrů (lokalita, úvazek, mzda).
3. Uživatel zvolí frekvenci upozornění: „Zasílat upozornění jednou denně“ (výchozí) nebo „Nezasílat upozornění“.
4. Uživatel klikne „Uložit“ (v textu „Uložit / Přenastavit agenta“) → dialog se zavře a ActiAgent se uloží s aktuálními filtry; funguje jako hlídací pes nabídek a posílá upozornění podle nastavené frekvence.
5. Větev: klik „Zrušit“ nebo „X“ → dialog se zavře bez uložení.
6. (Text) Pokud filtry odpovídají existujícímu agentovi, tlačítko se jmenuje „Přenastavit agenta“ – přenastavení existujícího agenta.

## Formuláře, pole a tabulky
| Prvek | Typ | Chování |
|---|---|---|
| Název ActiAgenta | text (generovaný, dle textu upravitelný) | „Asistentka, Recepční, Administrativní pracovník, Referent“ – generováno z vybraných profesí |
| Shrnutí filtrů | text | „Jihlava, Plný úvazek, Od 25 000 Kč“ |
| Upozornění – frekvence | radio | „Zasílat upozornění jednou denně“ (výchozí) / „Nezasílat upozornění“ |
| Uložit / Přenastavit agenta | tlačítko | potvrdí uložení |
| Zrušit | tlačítko | zavře dialog bez uložení |
| X | tlačítko | zavře dialog |

## Pravidla a validace
- Agent se ukládá s aktuálními filtry hledání.
- Název agenta se generuje z vybraných profesí a lze ho upravit (text).
- Upozornění na nové nabídky se posílá na e-mail podle nastavené frekvence (v UI jen „jednou denně“ / „nezasílat“).
- Přihlášený uživatel ukládá rovnou bez přihlašování (rozdíl od nepřihlášeného).
- Pokud filtry odpovídají existujícímu agentovi, potvrzení znamená přenastavení (tlačítko „Přenastavit agenta“).
- Není popsáno maximum počtu agentů, validace prázdného názvu, ani jiné frekvence (např. denně vs. okamžitě vs. týdně).

## Navigace a vazby
- Otevírá se z hledacího modalu tlačítkem „Uložit hledání“ (`public/hledani/default`, `public/hledani/stavy-tlacitek-v-patce-okna`).
- Související: Uložit hledání – nepřihlášený, Seznam ActiAgentů (`muj-ucet-oX5/vypis`).
- Po uložení dialog zmizí, uživatel zůstává v hledání (resp. na předchozí obrazovce).

## Data a entity
- ActiAgent: název, sada filtrů (profese, lokalita, úvazek, mzda, další filtry), frekvence e-mailových upozornění, vlastník (uchazeč), stav (nový / přenastavený).
- E-mail uživatele pro upozornění.

## Obrázky (co na nich skutečně je)
1. **Uložit hledání – nastavení agenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ayIimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ayIimage.png
   - Dialog „Uložit ActiAgenta“: otázka „Přejete si uložit toto hledání jako ActiAgenta ?“, název „Asistentka, Recepční, Administrativní pracovník, Referent“, shrnutí „Jihlava, Plný úvazek, Od 25 000 Kč“, sekce „Upozornění“ („pokud se objeví nové nabídky zašleme vám upozornění na email“), radia „Zasílat upozornění jednou denně“ (vybrané) / „Nezasílat upozornění“, tlačítka „Zrušit“ a „Uložit“. Částečně se rozchází s textem: text nazývá okno „Nastavení ActiAgenta“, zmiňuje tlačítko „Uložit / Přenastavit agenta“ a úpravu názvu, screenshot ukazuje „Uložit ActiAgenta“ a „Uložit“, bez viditelného inputu pro název.

## Rozpory a otevřené otázky
- Název dialogu: text „Nastavení ActiAgenta“ vs. screenshot „Uložit ActiAgenta“.
- Tlačítka: text „Uložit / Přenastavit agenta“ vs. screenshot jen „Uložit“ (a „Zrušit“); stav „Přenastavit agenta“ není vyfocen.
- Editovatelnost názvu: text tvrdí „název se generuje z vybraných profesí a lze ho upravit“; na screenshotu je název jen tučný text bez viditelného inputu (možná contenteditable / klikací editace – není prokázáno).
- Frekvence upozornění: text „volba frekvence upozornění“; screenshot ukazuje jen dvě volby (jednou denně / nezasílat) – chybí další možné frekvence.
- Není vyfocen dialog pro nepřihlášeného uživatele (stránka Uložit hledání – nepřihlášený) ani potvrzení/Toast po uložení, ani chybový stav (nepřihlášený, limit agentů).

## Poznámka pro krokovou vizualizaci
Uzly: `Hledání (přihlášený, vyplněné filtry)` → klik „Uložit hledání“ → `Dialog Uložit ActiAgenta` → „Uložit“ → `ActiAgent uložen (seznam agentů / hledání)`; větev `Zrušit`/`X` → zpět `Hledání`.
Hrany: `Hledání` — „Uložit hledání“ → `Uložit ActiAgenta`; — změna názvu/frekvence → `Uložit ActiAgenta (upraveno)`; — „Uložit“ → `Agent uložen` (upozornění podle frekvence); — shoda s existujícím agentem → `Přenastavit agenta`.

## Tooling potřeba v Atrium
- Modal pro uložení agenta: generovaný/editovatelný název, shrnutí filtrů, radio frekvence, potvrzení/zrušení.
- Model ActiAgenta (filtry, název, frekvence, vlastník) a napojení na seznam agentů a e-mailová upozornění; rozlišení vytvoření vs. přenastavení.
