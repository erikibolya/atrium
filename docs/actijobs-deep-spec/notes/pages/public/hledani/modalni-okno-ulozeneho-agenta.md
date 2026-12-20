# Modální okno uloženého agenta

- **ID:** `public/hledani/modalni-okno-ulozeneho-agenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/modalni-okno-ulozeneho-agenta
- **Důvěryhodnost:** střední — vizuál modalu je doložen dvěma screenshoty (contact sheet i jednotlivé obrázky), ale text se rozchází s obrázkem v názvu hlavního tlačítka („Přenastavit agenta“ vs „Ponechat agenta“) a alt popisky obrázků jsou vůči sobě prohozené (stav „bez upozornění“ je popsán u obrázku s upozorněním zapnutým).

## Shrnutí
Modální okno „Nastavení ActiAgenta“ pro uložené hledání (ActiAgent). Umožňuje zobrazit název a parametry agenta, změnit frekvenci e-mailových upozornění (jednou denně / nezasílat), agenta smazat nebo ponechat (uložit změny). Stav „Nezasílat upozornění“ agenta neodstraní – zůstává uložený, jen přestane posílat e-maily a v seznamu agentů je to vidět.

## Aktéři a oprávnění
- **Přihlášený uchazeč – vlastník uloženého ActiAgenta**: otevírá nastavení svého uloženého hledání, mění upozornění, maže/ponechává agenta.
- Nepřihlášený uživatel nastavení uloženého agenta nevidí (uložení je vázané na účet).
- Admin/firma zde nevystupují.

## Obrazovky a stavy
### Modal „Nastavení ActiAgenta“ – obecný layout (obr. 1 i 2)
- Overlay: ztmavené šedé pozadí s jemnou čtverečkovou mřížkou, bílá karta se zaoblenými rohy.
- **Hlavička:** vlevo tučný nadpis „Nastavení ActiAgenta“, vpravo kulaté teal tlačítko s bílým „×“.
- **Šedý pruh se souhrnem agenta:** centrovaně tučně název agenta „Asistentka, Recepční, Administrativní pracovník, Referent“, pod ním šedě parametry „Jihlava, Plný úvazek, Od 25 000 Kč“.
- **Sekce „Upozornění“:** tučný label, pod ním šedý helper text „pokud se objeví nové nabídky zašleme vám upozornění na email“.
- **Dvě radio volby** (řádky oddělené vodorovnými linkami): „Zasílat upozornění jednou denně“ a „Nezasílat upozornění“. Vybraná volba má teal kroužek s černým středem.
- **Patička:** dvě velká tlačítka vedle sebe – vlevo červené/salmon „Smazat agenta“ (bílý text), vpravo teal „Ponechat agenta“ (bílý text).

### Stav A — Upozornění zapnuto (obr. 2, `Orvimage.png`; contact sheet ho mylně označuje jako „bez upozornění“)
- Vybrané radio „Zasílat upozornění jednou denně“, „Nezasílat upozornění“ nevybráno.
- Tlačítka „Smazat agenta“ / „Ponechat agenta“.

### Stav B — Upozornění vypnuto „Nezasílat upozornění“ (obr. 1, `1WMimage.png`)
- Vybrané radio „Nezasílat upozornění“, „Zasílat upozornění jednou denně“ nevybráno.
- Text: agent zůstává uložený, ale neposílá e-maily; v seznamu agentů je tato skutečnost viditelná.
- Tlačítka „Smazat agenta“ / „Ponechat agenta“.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře nastavení uloženého ActiAgenta (z výpisu / modalu „ActiAgenti“ / seznamu ActiAgentů v účtu) → zobrazí se modal **„Nastavení ActiAgenta“** se souhrnem názvu a parametrů.
2. Uživatel zvolí radio **„Zasílat upozornění jednou denně“** nebo **„Nezasílat upozornění“** → změna se projeví až po uložení.
3. Klik **„Ponechat agenta“** → uloží zvolené nastavení (text tento krok popisuje jako „uložení“ / „Přenastavit agenta → uloží aktuální filtry do agenta“).
4. Klik **„Smazat agenta“** → odstraní agenta; akce je **nevratná** (na screenshotu není potvrzovací dialog).
5. Klik **„×“** v hlavičce → zavření modalu bez akce (předpoklad z UI, text neuvádí).

## Formuláře, pole a tabulky
| Prvek | Typ | Poznámka |
|---|---|---|
| Název agenta + parametry | read-only souhrn | „Asistentka, Recepční, Administrativní pracovník, Referent“ / „Jihlava, Plný úvazek, Od 25 000 Kč“ |
| Zasílat upozornění jednou denně | radio | možnost frekvence e-mailu |
| Nezasílat upozornění | radio | agent zůstává, e-maily se neposílají |
| Smazat agenta | tlačítko (červené/salmon) | nevratné odstranění agenta |
| Ponechat agenta | tlačítko (teal) | uložení / ponechání agenta (text ho nazývá „Přenastavit agenta“) |
| × | tlačítko | zavření modalu |

## Pravidla a validace
- Změna volby upozornění se projeví až po uložení (tlačítko „Ponechat agenta“).
- „Smazat agenta“ je nevratná akce.
- „Nezasílat upozornění“ agenta nemaže – zůstává uložený, jen neposílá e-maily; v seznamu agentů je to vidět.
- Text: „Přenastavit agenta → uloží aktuální filtry do agenta“ (sporné vůči screenshotu, viz Rozpory).

## Navigace a vazby
- **Seznam ActiAgentů** (`/books/muj-ucet-oX5/page/vypis`) – přehled uložených agentů v účtu.
- **Vyplněné + uložený agent** (`/books/hledani/page/vyplnene-ulozeny-agent`).
- Modal „ActiAgenti“ na výpisu (stav bez/s agentem) a výpis nabídek s uloženým agentem.
- Po smazání → seznam agentů bez daného agenta; po uložení → aktualizovaný stav upozornění.

## Data a entity
- **ActiAgent** (uložené hledání): název složený z profesí, parametry hledání (lokalita, úvazek, mzda od), vlastník (účet), příznak e-mailových upozornění („jednou denně“ / „nezasílat“).
- E-mailová upozornění navázaná na agenta.
- Seznam agentů (pro zobrazení stavu upozornění).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Nastavení ActiAgenta“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/1WMimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1WMimage.png
  - Modal „Nastavení ActiAgenta“, souhrn „Asistentka, Recepční, Administrativní pracovník, Referent / Jihlava, Plný úvazek, Od 25 000 Kč“, sekce „Upozornění“, vybrané radio **„Nezasílat upozornění“**, tlačítka „Smazat agenta“ (salmon) a „Ponechat agenta“ (teal).
  - **Potvrzuje** text pro stav „nezasílat upozornění“; **rozchází se** s textem v názvu tlačítka (text: „Přenastavit agenta“ vs obrázek „Ponechat agenta“). Contact sheet tento obrázek popisuje jako „#1 Nastavení ActiAgenta“.
- **Obrázek 2 — „Nastavení ActiAgenta – bez upozornění“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Orvimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Orvimage.png
  - Stejný modal, ale vybrané radio **„Zasílat upozornění jednou denně“**; tlačítka „Smazat agenta“ a „Ponechat agenta“.
  - **Rozchází se** s alt popiskem i štítkem v contact sheetu („bez upozornění“), protože obrázek ve skutečnosti zobrazuje upozornění **zapnuté**.
- **Contact sheet:** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/public/hledani/modalni-okno-ulozeneho-agenta-contact.jpg` — titulky #1 „Nastavení ActiAgenta“ a #2 „Nastavení ActiAgenta – bez upozornění“; obsah obou se s titulky kříží (viz výše).

## Rozpory a otevřené otázky
- **Tlačítko:** text i seznam akcí říkají „Přenastavit agenta“; na obou screenshotech je „Ponechat agenta“.
- **Význam „Přenastavit agenta → uloží aktuální filtry do agenta“:** modal na screenshotech neobsahuje žádný výběr filtrů, jen upozornění; není jasné, zda „Ponechat agenta“ znamená jen uložit volbu upozornění, nebo přepsat filtry agenta aktuálními.
- **Alt popisky obrázků prohozené:** obr. 1 (alt „Nastavení ActiAgenta“) má „Nezasílat“, obr. 2 (alt „…bez upozornění“) má „Zasílat jednou denně“.
- Chybí potvrzení před nevratným smazáním (na screenshotech žádný confirm dialog).
- Text „Změna volby upozornění → projeví se po uložení“ – není explicitně řečeno, které tlačítko je „uložení“; podle UI jde pravděpodobně o „Ponechat agenta“.

## Poznámka pro kroková vizualizace
- `Seznam ActiAgentů / Výpis (stav ✓ Actiagent)` → klik na agenta → `Modal Nastavení ActiAgenta`.
- `Modal Nastavení ActiAgenta` → výběr `Zasílat upozornění jednou denně` → `Ponechat agenta` → uloženo (v seznamu agentů se zobrazí stav upozornění / obálka).
- `Modal Nastavení ActiAgenta` → výběr `Nezasílat upozornění` → `Ponechat agenta` → agent zůstává bez e-mailů.
- `Modal Nastavení ActiAgenta` → `Smazat agenta` → agent odstraněn (nevratné).
- `Modal Nastavení ActiAgenta` → `×` → zavření.

## Tooling potřeba v Atrium
- Modal s read-only souhrnem (název + parametry), radio skupinou a dvěma výrazně odlišenými akcemi (destruktivní vs potvrzovací).
- Modelování stavu upozornění agenta a jeho propsání do seznamu agentů (badge obálka / počet nabídek).
- Zobrazení varování u nevratné akce.
