# Nastavení agenta

- **ID:** `public/muj-ucet-oX5/nastaveni-agenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/nastaveni-agenta
- **Důvěryhodnost:** střední — stránka popisuje nastavení uloženého ActiAgenta, ale screenshot modalu se v názvech tlačítek rozchází s textem („Ponechat agenta“ vs. „Přenastavit agenta“) a text zmiňuje název agenta, který na screenshotu není.

## Shrnutí
Nastavení uloženého ActiAgenta — přehled parametrů agenta, volba frekvence e-mailových upozornění na nové nabídky, přenastavení filtrů a nevratné smazání agenta. Otevírá se nad seznamem ActiAgentů.

## Aktéři a oprávnění
- Přihlášený uchazeč (vlastník uloženého ActiAgenta) — může měnit frekvenci upozornění, přenastavit filtry agenta, ponechat/zavřít nebo agenta nevratně smazat.
- Nepřihlášený uživatel se k nastavení nedostane (je vázané na „Můj účet“).

## Obrazovky a stavy
- **Modal „Nastavení ActiAgenta“** (důkaz: obrázek 1 `FInimage.png`):
  - Tmavě šedý průhledný overlay přes aplikaci, bílá karta/Modal se zaoblenými rohy.
  - Hlavička: tučně „Nastavení ActiAgenta“ vlevo, vpravo zelené/teal kruhové tlačítko s bílým křížkem (zavřít).
  - Souhrn agenta (centrovaně): tučný řádek profesí „Asistentka, Recepční, Administrativ“; šedý řádek parametrů „Jihlava, Plný úvazek, Od 25 000 Kč“; teal odkaz s ikonou sliderů „Upravit filtry“.
  - Sekce „Upozornění“ tučně, podtitulek šedě „pokud se objeví nové nabídky zašleme vám upozornění na email“.
  - Dva řádky s radio tlačítky oddělené linkou: „Zasílat upozornění jednou denně“ (vybrané — černý střed, teal okraj) a „Nezasílat upozornění“ (nevybrané).
  - Patička modalu: dvě velká rovnocenná tlačítka vedle sebe — červené/korálové „Smazat agenta“ vlevo a tealové „Ponechat agenta“ vpravo.
- **Stav po změně frekvence**: dle textu se změna projeví až po uložení (na screenshotu není tlačítko Uložit, jen Ponechat agenta / Upravit filtry).
- **Stav po smazání**: potvrzovací dialog ani následná hláška nejsou na stránce doloženy.

## Uživatelský průběh (kroky)
1. Uživatel na seznamu ActiAgentů otevře nastavení konkrétního agenta → systém zobrazí modal „Nastavení ActiAgenta“ se souhrnem profesí, lokality, úvazku a mzdy → uživatel vidí aktuální konfiguraci.
2. Uživatel přepne radio na „Zasílat upozornění jednou denně“ nebo „Nezasílat upozornění“ → dle textu se změna projeví po uložení → uzavřením/potvrzením („Ponechat agenta“ na screenshotu) se nastavení aplikuje.
3. Uživatel klikne na „Upravit filtry“ (screenshot) / „Přenastavit agenta“ (text) → dle textu se uloží aktuální filtry do agenta → vede na úpravu parametrů agenta (stránka/modal „Úprava ActiAgenta“).
4. Uživatel klikne na červené „Smazat agenta“ → dle textu systém agenta odstraní, akce je nevratná → (potvrzovací krok není na screenshotu doložen) agent zmizí ze seznamu ActiAgentů.
5. Uživatel klikne na „Ponechat agenta“ nebo na křížek v hlavičce → modal se zavře bez změny.

## Formuláře, pole a tabulky
- **Skupina voleb (radio):** „Zasílat upozornění jednou denně“ / „Nezasílat upozornění“; vybrané = plný černý střed s teal prstencem, nevybrané = prázdný kruh.
- **Tlačítka:** „Smazat agenta“ (červené, destruktivní), „Ponechat agenta“ (teal, potvrzovací/zavírací). Text místo toho uvádí „Přenastavit agenta“.
- **Odkaz:** „Upravit filtry“ s ikonou sliderů.
- **Souhrnné pole jen pro čtení:** seznam profesí/oborů, lokalita, typ úvazku, minimální mzda.

## Pravidla a validace
- „Smazat agenta“ je nevratná akce.
- Změna frekvence upozornění se projeví až po uložení.
- „Přenastavit agenta“ (text) uloží aktuální filtry do agenta.
- Nové nabídky odpovídající agentovi chodí e-mailem (jednou denně, nebo vůbec).

## Navigace a vazby
- Související stránka: „Seznam ActiAgentů“ (`.../page/vypis`) — odkud se sem přichází a kam se uživatel vrací.
- „Upravit filtry“ / „Přenastavit agenta“ → úprava parametrů agenta (navazuje na stránku „Úprava agenta“).
- Otevření v rámci „Můj účet“ (public shelf), sekce ActiAgent.

## Data a entity
- **ActiAgent**: profese/obory, lokalita, pracovní úvazek, minimální mzda, filtry hledání, frekvence upozornění (denně / nikdy), stav aktivní/uložený.
- Změna stavu: přepis frekvence upozornění, přepsání filtrů aktuálním hledáním, smazání entity.

## Obrázky (co na nich skutečně je)
1. **Nastavení ActiAgenta** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/FInimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/FInimage.png
   - Zobrazuje modal „Nastavení ActiAgenta“ s křížkem, souhrnem „Asistentka, Recepční, Administrativ“ / „Jihlava, Plný úvazek, Od 25 000 Kč“, odkazem „Upravit filtry“, sekcí „Upozornění“ s radiovolbami „Zasílat upozornění jednou denně“ (vybráno) a „Nezasílat upozornění“, a dole tlačítky „Smazat agenta“ (červené) a „Ponechat agenta“ (teal).
   - **Rozchází se s textem**: text uvádí tlačítko „Přenastavit agenta“, screenshot má „Ponechat agenta“; text zmiňuje „název agenta“, screenshot ukazuje jen výčet profesí; text popisuje stránku, screenshot je modal.

## Rozpory a otevřené otázky
- **Tlačítko**: text „Přenastavit agenta → uloží aktuální filtry do agenta“ vs. screenshot „Ponechat agenta“ (a odkaz „Upravit filtry“). Možná starší/novější verze UI; není jasné, zda „Ponechat agenta“ ukládá změněnou frekvenci, nebo jen zavírá modal.
- **Název agenta**: text tvrdí, že je vidět název agenta; na screenshotu není (jen seznam profesí, lokalita, úvazek, mzda).
- **Chybí potvrzení smazání** (modal / hláška) — text jen říká, že akce je nevratná.
- Chybí popis, jak přesně funguje „Ponechat agenta“ vs. uložení změny frekvence.

## Poznámka pro krokovou vizualizaci
- Uzly: `Seznam ActiAgentů` → `Modal Nastavení ActiAgenta` → větve:
  - `Přepnutí frekvence upozornění` → `Uložit / Ponechat agenta` → `Modal zavřen, nastavení uloženo`.
  - `Upravit filtry` / `Přenastavit agenta` → `Úprava ActiAgenta (filtry)`.
  - `Smazat agenta` → `Potvrzení smazání` → `Agent odstraněn (nevratně)`.
  - `Zavřít (X)` → `Seznam ActiAgentů`.
- Hrany jsou podmíněné stavem radiovolby (denně vs. nikdy) a destruktivní akcí.

## Tooling potřeba v Atrium
- Modal s radiovolbami a výchozím stavem, souhrnné „tagy“ parametrů, potvrzovací dialog pro destruktivní akci, indikace uložení změn, navigační odkazy na seznam/úpravu agenta.
