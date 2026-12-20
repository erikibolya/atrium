# Výpis

- **ID:** `public/muj-ucet-oX5/vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/vypis
- **Důvěryhodnost:** nízká až střední – text popisuje seznam agentů, ale žádný ze screenshotů seznam neukazuje: obr. 2 a 3 jsou ve skutečnosti modal `Nový ActiAgent` (text je popisuje jako „Seznam agentů“ a „varianta seznamu s akcemi“), obr. 5 je modal `Úprava ActiAgenta` (text říká „samostatná stránka“). Prázdný stav (obr. 1) a Nastavení ActiAgenta (obr. 4) sedí.

## Shrnutí
Seznam ActiAgentů (uložených hledání) v sekci Můj účet. Agent hlídá nové nabídky a posílá upozornění na e-mail. Stránka má prázdný stav s výzvou k vytvoření agenta, seznam agentů s parametry hledání a akcemi (nastavení, úprava), okno `Nastavení ActiAgenta` s frekvencí upozornění / úpravou filtrů / smazáním a obrazovku `Úprava ActiAgenta`.

## Aktéři a oprávnění
- Přihlášený uchazeč (v hlavičce screenshotu `frantisek.navak`, ikona zvonku s badge `30`, hamburger menu).
- Nepřihlášený uživatel nemá přístup k uloženým agentům (stránka je v sekci Můj účet); text to výslovně neuvádí, ale prázdný stav odkazuje na vytvoření agenta i ze stránky „Nabídky“.
- Editace/mazání agenta je dostupná z karty agenta (ozubené kolečko) a z modalu Nastavení ActiAgenta.

## Obrazovky a stavy
### Stav 1 – Bez uloženého agenta (prázdný stav, obrázek 1)
- Hlavička veřejné části: logo ActiJobs vlevo; vpravo zvonek s růžovým badge `30`, hamburger menu, uživatel `frantisek.navak`.
- Breadcrumb `ActiJobs - Můj účet - ActiAgenti`.
- Světle modrý/šedý pruh: nadpis `Vytvořte si agenta a nechte si zasílat oznámení o nových nabídkách`, pod ním teal tlačítko `+ Přidat agenta` (bílý text).
- Uprostřed prázdné plochy: `Nemáte žádné ActiAgenty` a šedý podtext, že agenta lze přidat zde nebo vytvořit uložením hledání na stránce `"Nabídky"`.
- Patička: FB odkaz `Stan se naším fanouškem`; dole tlačítko `Pro firmy` (teal), odkazy `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; `Copyright © 2015 ActiUnit s.r.o.`; logo ActiUnit.

### Stav 2 – Text: Seznam agentů (bez odpovídajícího screenshotu)
- Dle textu: seznam agentů s názvem, parametry hledání a ikonami pro nastavení (ozubené kolečko) a úpravu; druhá varianta seznamu s akcemi u jednotlivých agentů.
- **Screenshoty obr. 2 a 3 však zobrazují plný formulář `Nový ActiAgent`, ne seznam** (viz Stav 3).

### Stav 3 – Modal `Nový ActiAgent` (obrázky 2 a 3 – oba totožné)
- Full modální okno: bílý panel, hlavička `Nový ActiAgent` + teal kulaté X vpravo nahoře.
- Sekce `Jakou hledám práci`: vstupní pole s ikonou kufříku, placeholder `Profese a obory` / `např. Administrativa, Kuchař, Technik ve stavebnictví ...` a lupou vpravo; pod ním teal čárkované chipy `+ Klíčové slovo` a `+ Inzerent`.
- Sekce `Kde hledám práci`: pole s ikonou pin, placeholder `Z domova, obce, okresy a kraje` / `např. Praha, okres Kolín, Zlínský kraj ...`, lupa a tlačítko s ikonou cíle/geolokace vpravo.
- Sekce `Mzda a úvazek` (ikona bankovky): `Minimální mzda` – vpravo selecty `CZK` a `Měsíc`; mřížka voleb: `Nezáleží` (aktivní – bílý button s teal rámečkem), `Od 5 000 Kč`, `Od 10 000 Kč`, `Od 15 000 Kč`, `Od 20 000 Kč`, `Od 25 000 Kč`, `Od 30 000 Kč`, `Od 40 000 Kč`, `Od 50 000 Kč`, `Od 60 000 Kč`, `Od 80 000 Kč`, `Od 100 000 Kč`.
- `Pracovní úvazek`: radio `Nezáleží` (vybraný), `Plný úvazek`, `Zkrácený úvazek/Brigáda`.
- Sekce `Další filtry` (ikona trychtýře): chipy `+ Vzdělání`, `+ Smluvní vztah`, `+ Vhodné pro`, `+ Typ inzerenta`.
- Sekce `Upozornění a oznámení` s podtitulem `(jakmile se objeví nové nabídky zašleme vám upozornění na email)`: radio `Zasílat upozornění jednou denně` (vybraný), `Nezasílat upozornění`.
- Dole uprostřed teal tlačítko `Uložit ActiAgenta` s ikonou diskety.

### Stav 4 – Modal `Nastavení ActiAgenta` (obrázek 4)
- Bílý modal na šedém grid pozadí, hlavička `Nastavení ActiAgenta` + teal X.
- Shrnutí agenta: nadpis `Asistentka, Recepční, Administrativ` (v screenshotu bez koncového „a“), pod ním šedě `Jihlava, Plný úvazek, Od 25 000 Kč`, pod tím teal odkaz s ikonou posuvníků `Upravit filtry`.
- Sekce `Upozornění` s šedým podtextem `pokud se objeví nové nabídky zašleme vám upozornění na email`: radio `Zasílat upozornění jednou denně` (vybraný, teal kruh s černým středem), `Nezasílat upozornění`.
- Patička: vlevo červené/salmon tlačítko `Smazat agenta`, vpravo teal tlačítko `Ponechat agenta`.

### Stav 5 – Modal `Úprava ActiAgenta` (obrázek 5)
- Full modální okno s hlavičkou `Úprava ActiAgenta` + teal X (vypadá jako modal, ne samostatná stránka s hlavičkou/patičkou webu).
- Stejná struktura jako `Nový ActiAgent`, ale s vyplněnými hodnotami:
  - `Jakou hledám práci`: vybrané chipy s křížkem `Specialista` (podtitulek `Specializované a odborné práce`), `Řidič` (`Doprava`), `Energetika` (`Hlavní kategorie`), `Dělníci a řemeslníci v dřevařském průmyslu` (`Dřevařský průmysl`); pod nimi teal odkaz `+ další profese nebo obory`. Klíčová slova: chipy `Burger King`, `Stravenky` s X, dále chipy `+ Klíčové slovo` a `+ Firma` (label se změnil z `+ Inzerent`).
  - `Kde hledám práci`: vybraná hodnota `Prace z domova` s podtitulem `Nevyžaduje docházku na pracoviště`, vpravo šipka `>` a ikona koše.
  - `Mzda a úvazek`: `Minimální mzda` – `Nezáleží` aktivní, selecty `CZK` / `Měsíc`; `Pracovní úvazek` – `Nezáleží`.
  - `Další filtry`: `Smluvní vztah` – vyplněný chip `Dohoda` s X a prázdným rámečkem; zbývající chipy `+ Vzdělání`, `+ Vhodné pro`, `+ Typ inzerenta`.
  - `Upozornění a oznámení`: `Zasílat upozornění jednou denně` vybraný, `Nezasílat upozornění`.
- Dole teal tlačítko `Uložit ActiAgenta`.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře `Můj účet → ActiAgenti` (breadcrumb `ActiJobs - Můj účet - ActiAgenti`) → pokud nemá agenty, vidí prázdný stav `Nemáte žádné ActiAgenty` s tlačítkem `+ Přidat agenta`; pokud agenty má, vidí jejich seznam (dle textu, bez screenshotu).
2. Klik na `+ Přidat agenta` (v prázdném stavu / v seznamu) → otevře se full modal `Nový ActiAgent` → vyplní profese/obory (případně klíčová slova, inzerenta), lokalitu (nebo geolokaci), minimální mzdu a měnu/období, pracovní úvazek, další filtry (vzdělání, smluvní vztah, vhodné pro, typ inzerenta), zvolí upozornění (`Zasílat upozornění jednou denně` / `Nezasílat upozornění`) → `Uložit ActiAgenta` → agent se uloží do seznamu.
3. Agent lze alternativně vytvořit z hledacího modálu na stránce Nabídky tlačítkem `Uložit hledání` (poznámka pro vývoj: výsledek je stejný; viz `Uložit hledání – přihlášený`).
4. V seznamu agentů klik na ozubené kolečko u agenta → otevře se modal `Nastavení ActiAgenta`:
   - změna frekvence upozornění (radio `Zasílat upozornění jednou denně` / `Nezasílat upozornění`),
   - klik `Upravit filtry` → otevře se `Úprava ActiAgenta` (úprava parametrů hledání) → `Uložit ActiAgenta`,
   - klik `Ponechat agenta` → potvrzení/zavření modalu (ponechá agenta),
   - klik `Smazat agenta` → smazání agenta (potvrzení není na screenshotu popsáno),
   - klik X → zavření modalu.
5. Klik na úpravu agenta (ikona tužky v seznamu dle textu) → `Úprava ActiAgenta` s předvyplněnými filtry → úpravy → `Uložit ActiAgenta`.
6. Zavření X v modalu `Nový ActiAgent` / `Úprava ActiAgenta` → návrat na seznam bez uložení.

## Formuláře, pole a tabulky
**Nový/Úprava ActiAgenta:**
- `Jakou hledám práci` – textové vyhledávání profesí a oborů (placeholder `Profese a obory`, nápověda `např. Administrativa, Kuchař, Technik ve stavebnictví ...`), chipy `+ Klíčové slovo`, `+ Inzerent` (v úpravě `+ Firma`); vybrané profese/obory jako chipy s podtitulem kategorie a X; odkaz `+ další profese nebo obory`.
- `Kde hledám práci` – lokalita (placeholder `Z domova, obce, okresy a kraje`, nápověda `např. Praha, okres Kolín, Zlínský kraj ...`), lupa, tlačítko geolokace; vybraná lokalita/podmínka (např. `Prace z domova – Nevyžaduje docházku na pracoviště`) s možností odebrat (koš).
- `Mzda a úvazek` – `Minimální mzda`: volba `Nezáleží` nebo pásma `Od 5 000 Kč` … `Od 100 000 Kč`; selecty měny `CZK` a období `Měsíc`; `Pracovní úvazek`: radio `Nezáleží` / `Plný úvazek` / `Zkrácený úvazek/Brigáda`.
- `Další filtry` – rozbalovací chipy `+ Vzdělání`, `+ Smluvní vztah`, `+ Vhodné pro`, `+ Typ inzerenta`; vybrané hodnoty jako chipy s X (např. `Smluvní vztah: Dohoda`).
- `Upozornění a oznámení` – radio `Zasílat upozornění jednou denně` / `Nezasílat upozornění`.
- `Uložit ActiAgenta` – potvrzovací tlačítko.

**Nastavení ActiAgenta:**
- Shrnutí (název/obsah hledání, lokalita, úvazek, mzda), `Upravit filtry`.
- Radio frekvence upozornění, tlačítka `Smazat agenta`, `Ponechat agenta`, X.

## Pravidla a validace
- Agent = uložené hledání; hlídá nové nabídky a posílá upozornění na e-mail.
- Frekvence upozornění: `Zasílat upozornění jednou denně` (výchozí zaškrtnuto) nebo `Nezasílat upozornění`.
- Agenta lze vytvořit dvěma cestami se stejným výsledkem: z `Můj účet → ActiAgenti` (`+ Přidat agenta`) nebo z hledacího modálu na stránce Nabídky (`Uložit hledání`).
- Minimální mzda má předvolené `Nezáleží` (žádný filtr), měna `CZK`, období `Měsíc`.
- Mazání (`Smazat agenta`) je dostupné z modalu Nastavení ActiAgenta; text nezmiňuje potvrzovací dialog.
- V úpravě agenta se label `+ Inzerent` mění na `+ Firma` (nekonzistence).
- Validace vstupů není v textu popsána.

## Navigace a vazby
- Vstup: `Můj účet → ActiAgenti` (breadcrumb `ActiJobs - Můj účet - ActiAgenti`), tlačítko `+ Přidat agenta`, ozubené kolečko u agenta, ikona úpravy.
- Modaly: `Nový ActiAgent`, `Nastavení ActiAgenta`, `Úprava ActiAgenta`.
- Související stránky: `Přidání agenta` (`/books/muj-ucet-oX5/page/pridani-agenta`), `Úprava agenta` (`/books/muj-ucet-oX5/page/uprava-agenta`), `Nastavení agenta` (`/books/muj-ucet-oX5/page/nastaveni-agenta`), `Uložit hledání – přihlášený` (kniha hledani).
- Patička: `Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.

## Data a entity
- **ActiAgent (uložené hledání):** profese/obory, klíčová slova, firma/inzerent, lokalita (vč. „Prace z domova“), minimální mzda (částka, měna, období), pracovní úvazek, další filtry (vzdělání, smluvní vztah, vhodné pro, typ inzerenta), nastavení upozornění (frekvence), název/odvozený popis (`Asistentka, Recepční, Administrativ`), shrnutí (`Jihlava, Plný úvazek, Od 25 000 Kč`).
- **Uživatel:** `frantisek.navak`, notifikace (zvonek s počtem 30).

## Obrázky (co na nich skutečně je)
1. **Výpis ActiAgentů – prázdný** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/75c256b45bfc4d89d56444feac0-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/75c256b45bfc4d89d56444feac0-crop.png
   - Stránka `ActiJobs - Můj účet - ActiAgenti`: banner `Vytvořte si agenta a nechte si zasílat oznámení o nových nabídkách` + tlačítko `+ Přidat agenta`; prázdný stav `Nemáte žádné ActiAgenty` s podtextem; hlavička se zvonkem (badge 30) a uživatelem `frantisek.navak`; patička s `Pro firmy`, `Přihlášení`, `Registrace` atd.
   - Potvrzuje text prázdného stavu ( výzva + tlačítko). **Rozchází se v přesných textech:** text „Nemáte uložené žádné agenty“ vs. screenshot `Nemáte žádné ActiAgenty`; text „Přidat Agenta“ vs. `+ Přidat agenta`. Screenshot navíc obsahuje horní banner s výzvou a patičku s `Přihlášení`/`Registrace` (přihlášený uživatel).
2. **Výpis ActiAgentů** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/page1183-02-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/page1183-02-clean.png
   - Ve skutečnosti modal **`Nový ActiAgent`** s prázdným formulářem (Jakou hledám práci / Kde hledám práci / Mzda a úvazek / Další filtry / Upozornění a oznámení / `Uložit ActiAgenta`).
   - **Rozchází se s textem:** text tento obrázek popisuje jako „Seznam agentů“; jde o formulář nového agenta, žádný seznam agentů na screenshotu není.
3. **Výpis ActiAgentů – varianta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/94f987cbcfaa266d55522985-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/94f987cbcfaa266d55522985-crop.png
   - Totožný obsah jako obr. 2: modal `Nový ActiAgent` (prázdný formulář). Text ho popisuje jako „variantu seznamu s akcemi u jednotlivých agentů“.
   - **Rozchází se s textem** (žádný seznam ani akce u agentů); zároveň je totožný s obrázkem 1 stránky `Přidání agenta`.
4. **Nastavení ActiAgenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/FInimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/FInimage.png
   - Modal `Nastavení ActiAgenta`: shrnutí `Asistentka, Recepční, Administrativ`, `Jihlava, Plný úvazek, Od 25 000 Kč`, odkaz `Upravit filtry`; `Upozornění` s popisem; radio `Zasílat upozornění jednou denně` (zaškrtnuto) / `Nezasílat upozornění`; tlačítka `Smazat agenta` (červené) a `Ponechat agenta` (teal).
   - Potvrzuje text (okno Nastavení ActiAgenta, frekvence upozornění, přenastavení/smazání). Doplňuje konkrétní texty a tlačítko `Ponechat agenta` (text ho nezmiňuje).
5. **Úprava agenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/page1183-05-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/page1183-05-clean.png
   - Modal `Úprava ActiAgenta` s předvyplněnými filtry (Specialista, Řidič, Energetika, Dělníci a řemeslníci v dřevařském průmyslu; Burger King, Stravenky; Prace z domova; Smluvní vztah: Dohoda; CZK/Měsíc; Nezáleží; upozornění jednou denně) a tlačítkem `Uložit ActiAgenta`.
   - **Rozchází se s textem:** text říká „samostatná stránka s parametry agenta – viz Úprava agenta“; screenshot ukazuje full modal s X v pravém horním rohu (bez hlavičky/patičky webu), stejnou strukturou jako `Nový ActiAgent`. Navíc label `+ Firma` místo `+ Inzerent`.

## Rozpory a otevřené otázky
- Chybí screenshot skutečného **seznamu agentů** (karty s názvem, parametry, ikonami nastavení/úpravy) – text ho popisuje, ale obr. 2 a 3 jsou omylem/duplicitně `Nový ActiAgent`.
- Text „samostatná stránka“ u Úpravy agenta vs. screenshot full modalu s X.
- Přesné texty prázdného stavu se liší (text vs. screenshot) – viz obr. 1.
- Label `+ Inzerent` (Nový) vs. `+ Firma` (Úprava) – nejasné, který je platný.
- „Asistentka, Recepční, Administrativ“ – v screenshotu chybí koncové „a“ (možná jen zkrácení/typografická chyba mockupu); název agenta není vstupním polem, je odvozen z parametrů hledání.
- Text zmiňuje „volba upozornění“ a „název agenta“ ve formuláři (`Přidání agenta`) – screenshot `Nový ActiAgent` žádné pole pro název agenta nemá.
- Chybí potvrzení mazání agenta (`Smazat agenta` → potvrzovací dialog?), chování `Ponechat agenta` (uloží změnu upozornění a zavře?) a chybové stavy.
- Hlavička přihlášeného uživatele vs. patička s `Přihlášení`/`Registrace` – pravděpodobně mockup nekonzistence.

## Poznámka pro kroková vizualizace
- `Můj účet → ActiAgenti (bez agentů) → Prázdný stav „Nemáte žádné ActiAgenty“ → Klik „+ Přidat agenta“ → Modal Nový ActiAgent`.
- `Modal Nový ActiAgent → Vyplnit profese/obory (chipy + Klíčové slovo + Inzerent), lokalitu, mzdu/úvazek, další filtry, upozornění → Klik „Uložit ActiAgenta“ → Agent v seznamu`.
- `Hledání na stránce Nabídky → Klik „Uložit hledání“ → Stejný výsledek: nový ActiAgent`.
- `Seznam agentů → Klik ozubené kolečko → Modal Nastavení ActiAgenta → Změna radio upozornění → Klik „Ponechat agenta“ → Uloženo/zavřeno`.
- `Modal Nastavení ActiAgenta → Klik „Upravit filtry“ → Modal Úprava ActiAgenta → Úpravy → Klik „Uložit ActiAgenta“`.
- `Modal Nastavení ActiAgenta → Klik „Smazat agenta“ → Agent smazán (potvrzení nedefinováno)`.
- `Seznam agentů → Klik ikona úpravy → Modal Úprava ActiAgenta (předvyplněné filtry)`.
- `Modal Nový/Úprava/Nastavení ActiAgenta → Klik X → Zavření`.

## Tooling potřeba v Atrium
- Model uloženého hledání (ActiAgent) s množstvím filtrů: profese/obory (chipy), klíčová slova, firma/inzerent, lokalita (+ geolokace, „Prace z domova“), minimální mzda (pásma + měna + období), pracovní úvazek (radio), další filtry (vzdělání, smluvní vztah, vhodné pro, typ inzerenta), upozornění (radio).
- Prázdný stav vs. seznam karet agentů (chybí vizuál) + modaly Nastavení/Úprava/Nový.
- Vazba na hledací modul (`Uložit hledání`) a notifikace (e-mail, zvonek s počtem).
- Evidence rozporu screenshotů (záměna obrázků Nový ActiAgent vs. seznam).
