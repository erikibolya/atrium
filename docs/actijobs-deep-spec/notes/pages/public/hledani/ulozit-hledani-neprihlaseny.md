# Uložit hledání - Nepřihlášený

- **ID:** `public/hledani/ulozit-hledani-neprihlaseny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/ulozit-hledani-neprihlaseny
- **Důvěryhodnost:** střední — text popisuje dva kroky (přihlášení → nastavení ActiAgenta / registrace s 6místným kódem), ale jediný screenshot dokládá pouze modal „Přihlášení“; přepnutí na nastavení ActiAgenta, in-window registrace, krok „potvrďte e-mail“ ani okno uložení agenta na obrázku nejsou.

## Shrnutí
Uložení hledání v nepřihlášeném stavu. Uživatele nesmíme vytrhnout z flow, proto přihlášení i registrace probíhají přímo v okně (modalu) nad stránkou. Po přihlášení se okno bez refreshnutí stránky přepne na nastavení ActiAgenta; po registraci se zobrazí okno s uložením agenta. Klíčové je zachovat kontext hledání – filtry ani otevřené okno se nesmí ztratit.

## Aktéři a oprávnění
- **Nepřihlášený uchazeč** na veřejném výpisu nabídek: klikne na „Uložit hledání“; musí se přihlásit nebo zaregistrovat, aniž by opustil rozdělané hledání.
- **Přihlášený uchazeč**: po přihlášení pokračuje v nastavení ActiAgenta (ukládání hledání + upozornění).
- Přihlášení možné e-mailem a heslem nebo přes poskytovatele (screenshot: Facebook, Google, LinkedIn). Přihlášení přes Apple ani jiné sítě na screenshotu nejsou.
- Firma ani admin zde nevystupují.

## Obrazovky a stavy
### Stav 1 — Modal „Přihlášení“ (doloženo obrázkem 1)
- Overlay přes ztmavené pozadí (šedá s jemnou čtverečkovou mřížkou), přes něj bílá karta se zaoblenými rohy.
- **Hlavička:** vlevo tučný nadpis „Přihlášení“, vpravo kulaté teal tlačítko s bílým „×“ (zavřít).
- **Sociální přihlášení:** tři stejně velká obdélníková tlačítka s šedým rámečkem v jedné řadě — modré „f“ (Facebook), červené „G“ (Google), modré „in“ (LinkedIn).
- **Oddělovač:** vodorovná linka s textem „Nebo“ uprostřed.
- **Pole:** „Váš e-mail *“ (placeholder „napište váš email“); „Heslo *“ (placeholder v screenshotu také „napište váš email“ – viz Rozpory).
- **Pod heslem:** vlevo zaškrtnutý checkbox „Zůstat přihlášen/a“, vpravo teal odkaz „Zapomenuté heslo“.
- **Hlavní akce:** celoplošné teal tlačítko „Přihlásit“ (bílý text).
- **Oddělovač:** „Nemáte ještě účet ?“.
- **Registrace:** celoplošné bílé tlačítko s šedým rámečkem a teal textem „Registrace“.

### Stav 2 — In-window registrace (bez obrázku, jen text)
- Po volbě registrace se v témže okně přepne obsah na registrační mód.
- Končí krokem „potvrďte e-mail“: na e-mail přijde 6místný kód, který uživatel zadá přímo v tomto okně.
- Po dokončení se zobrazí okno s uložením agenta.

### Stav 3 — Nastavení ActiAgenta (bez obrázku, jen text)
- Po přihlášení se okno **bez refreshnutí stránky** přepne na nastavení ActiAgenta (viz stránka „Modální okno uloženého agenta“ / „Uložit hledání – přihlášený“).
- Filtry hledání a otevřené okno zůstávají zachovány.

## Uživatelský průběh (kroky)
1. Nepřihlášený uživatel na výpisu nabídek klikne na **„Uložit hledání“** → systém otevře modální okno **„Přihlášení“** (obr. 1) → kontext hledání (filtry) zůstává na pozadí.
2. **Větev přihlášení:** uživatel vyplní „Váš e-mail“ a „Heslo“ (případně zvolí „Zůstat přihlášen/a“) a klikne „Přihlásit“, nebo klikne na Facebook / Google / LinkedIn → po úspěšném přihlášení se okno **bez refreshu stránky** přepne na **nastavení ActiAgenta**.
3. **Větev zapomenuté heslo:** klik na „Zapomenuté heslo“ → obnova hesla (detail mimo tuto stránku).
4. **Větev registrace:** klik na „Registrace“ → v okně se zobrazí registrační mód → uživatel vyplní registraci → krok **„potvrďte e-mail“** → zadá 6místný kód z e-mailu přímo v okně → po dokončení se zobrazí **okno s uložením agenta** → pokračuje uložením ActiAgenta.
5. Zavření okna křížkem × → návrat na původní výpis s neporušenými filtry (vyplývá z „kontext se nesmí ztratit“).

## Formuláře, pole a tabulky
| Prvek | Typ | Povinné | Poznámka |
|---|---|---|---|
| Facebook / Google / LinkedIn | tlačítka | — | social login, řada tří tlačítek nahoře |
| Váš e-mail | text/email | ano (`*`) | placeholder „napište váš email“ |
| Heslo | password | ano (`*`) | placeholder v obr. chybně „napište váš email“ |
| Zůstat přihlášen/a | checkbox | ne | v obr. 1 zaškrtnutý |
| Zapomenuté heslo | odkaz | — | obnova hesla |
| Přihlásit | submit | — | teal celoplošné tlačítko |
| Registrace | tlačítko | — | přepne okno do registračního módu |
| 6místný kód | vstup (v registraci) | ano (impl.) | zadává se přímo v okně po „potvrďte e-mail“ |

## Pravidla a validace
- Uložení hledání bez přihlášení nesmí uživatele vytrhnout z flow: přihlášení i registrace probíhají v okně (modalu).
- Po přihlášení se okno přepíná na nastavení ActiAgenta **bez refreshnutí stránky**.
- Registrace vyžaduje potvrzení e-mailu 6místným kódem.
- **Kontext hledání musí zůstat zachován** – filtry ani otevřené okno se nesmí ztratit.
- Konkrétní validační/chybové hlášky (špatný e-mail, špatné heslo, neplatný kód) nejsou v zadání ani na screenshotu.

## Navigace a vazby
- Související: **Uložit hledání – přihlášený** (`/books/hledani/page/ulozit-hledani-prihlaseny`).
- **Registrace uchazeče** (`/books/registrace-a-prihlaseni-0wt/page/registrace`).
- Cílové okno po přihlášení: nastavení ActiAgenta (modal „Nastavení ActiAgenta“).
- Zdrojová stránka: veřejný výpis nabídek (tlačítko „Uložit hledání“).

## Data a entity
- Hledání / filtry (zachovávají se přes přihlášení i registraci).
- Uchazečský účet (e-mail, heslo, obnova hesla, social login identita).
- Relace („Zůstat přihlášen/a“), ověřovací 6místný kód.
- ActiAgent – uložené hledání a nastavení e-mailových upozornění.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Uložit hledání – přihlášení“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/huiimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/huiimage.png
  - Zobrazuje modal „Přihlášení“: X vpravo nahoře, tři social tlačítka (f, G, in), „Nebo“, pole „Váš e-mail *“, „Heslo *“, checkbox „Zůstat přihlášen/a“ (zaškrtnutý), odkaz „Zapomenuté heslo“, teal tlačítko „Přihlásit“, oddělovač „Nemáte ještě účet ?“, tlačítko „Registrace“. Pozadí je ztmavené s mřížkou (nejde o screenshot celé stránky, jen modalu).
  - **Potvrzuje** text (okno Přihlášení s e-mailem/heslem, poskytovateli a odkazem na registraci) a doplňuje konkrétní poskytovatele (Facebook, Google, LinkedIn), checkbox „Zůstat přihlášen/a“ a odkaz „Zapomenuté heslo“.
  - **Rozchází se** v placeholderu pole Heslo – je „napište váš email“ místo očekávaného hesla (pravděpodobná copy chyba v návrhu).
  - Textem popsané stavy 2 a 3 (registrace, 6místný kód, nastavení ActiAgenta) na žádném obrázku nejsou.

## Rozpory a otevřené otázky
- Placeholder u pole „Heslo *“ zní „napište váš email“ – pravděpodobně chyba návrhu; není jasné, zda je to jen v mockupu, nebo i v implementaci.
- Text říká „případnost poskytovatelé“; screenshot konkrétně ukazuje Facebook, Google, LinkedIn.
- Chybí obrazová dokumentace kroků 2 (registrace, e-mailový kód, okno uložení agenta) a přepnutí na nastavení ActiAgenta.
- Není popsáno, jaké chybové stavy vznikají při neúspěšném přihlášení/registraci a jak funguje „Zapomenuté heslo“.
- Není uvedeno, na kterém konkrétním tlačítku „Uložit hledání“ v nepřihlášeném výpisu se akce spouští (na výpisu pro přihlášené je „Uložit hledání“ pin tlačítko; pro nepřihlášené není v této sadě screenshot).

## Poznámka pro kroková vizualizace
Uzly a hrany:
- `Výpis nabídek (nepřihlášený)` → klik `Uložit hledání` → `Modal Přihlášení`.
- `Modal Přihlášení` → `Přihlásit (e-mail + heslo)` / `Facebook` / `Google` / `LinkedIn` → `Modal Nastavení ActiAgenta (bez refreshu, filtry zachovány)` → `Uložit agenta`.
- `Modal Přihlášení` → `Zapomenuté heslo` → `Obnova hesla`.
- `Modal Přihlášení` → `Registrace` → `In-window registrace` → `Potvrzení e-mailu (6místný kód)` → `Okno uložení agenta` → `Uložit agenta`.
- `Modal Přihlášení` → `×` → zpět `Výpis nabídek (nepřihlášený)`.

## Tooling potřeba v Atrium
- Modelování vnořeného stavového automatu jednoho modalu (login → registrace → e-mailový kód → nastavení ActiAgenta) bez ztráty kontextu hledání na pozadí.
- Zobrazení „split“ horní lišty s logem, X, social tlačítky, formulářem a sekundárním CTA.
- Evidence vazby na filtry hledání, které musí přežít přechod mezi stavy (perzistence kontextu).
