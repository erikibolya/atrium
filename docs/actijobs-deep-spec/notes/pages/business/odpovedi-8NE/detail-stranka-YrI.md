# Detail - Stránka

- **ID:** `business/odpovedi-8NE/detail-stranka-YrI`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-stranka-YrI
- **Důvěryhodnost:** střední (7 screenshotů věrně zachycuje stavy na samostatné stránce i chybové stavy; text se však v některých zněních a prvcích rozchází se screenshoty – viz Rozpory)

## Shrnutí
Samostatná stránka s detailem odpovědi (stejný obsah jako full modální okno), určená pro sdílení odkazu na konkrétní odpověď. Obsahuje hlavičku s názvem nabídky, údaje uchazeče, stav, přílohy, zprávu, nabídku a akce podle stavu. Navíc řeší chybové stavy: neexistující odpověď (404 `Stránka neexistuje`) a nedostatečná oprávnění (varovný banner + skryté osobní údaje).

## Aktéři a oprávnění
- Přihlášený Business uživatel (hlavička `ActiJobs Business`, chip `frantisek.navak`); stránka je přístupná přes přímý odkaz (pro sdílení).
- Oprávnění se řídí právy podúčtu (viz stránka Práva uživatele): pokud uživatel nemá právo zobrazit odpovědi všech uživatelů (nebo odpověď patří jiné kontaktní osobě), zobrazí se varovný banner `Nemáte dostatečné oprávnění k této odpovědi` + `Tato odpověď patří kontaktní osobě: Františka Omáčková` a osobní údaje jsou skryté.
- Nepřihlášený uživatel nemá přihlášenou hlavičku – stránka je určená přihlášenému Business uživateli, ale patička obsahuje i veřejné odkazy Přihlášení/Registrace (pravděpodobně sdílený layout).

## Obrazovky a stavy
Společná kostra (obr. 1–5, 7):
- Hlavička: logo `ActiJobs Business` (s červeným podtitulkem Business), vpravo chip `frantisek.navak` + hamburger.
- Breadcrumb: `ActiJobs - Odpovědi - Detail odpovědi` (aktuální `Detail odpovědi` tučně).
- Bílá karta: jméno uchazeče `Lenka Malá` tučně, řádky s ikonami: `Telefon` (+ kopírování), `Email` (+ kopírování), `Datum odpovědi` (`Před 21 minutam`), `Stav` (badge).
- Sekce `Přílohy`: `Přílohy budou dostupné do 12.06.2025`, odkaz `Životopis`, externí URL; `Zpráva` (odstavec); `Nabídka` (`Obchodní zástupce`, pin `Kocourkova 456/16, Jihlava`, info `Částečně vyžaduje cestování`, glóbus `Převážně z domova/online`, budova `Pizza Hut`, osoba `Vendelín Pizděč`, vpravo badge `PLATINUM`, `zbývá 26 dní`, lupa).
- Oproti full modálnímu oknu: nahoře NENÍ pruh `Odpověď` s X, NENÍ pruh `Tento uchazeč již odpovídal na vaše nabídky` (v žádném ze screenshotů stránky se neobjevuje) a akční tlačítka jsou ve spodní části karty (ne ve fixed patičce modalu).
- Patička stránky: `Stan se naším fanouškem`, veřejné odkazy `Přihlášení  Registrace  Podmínky užívání  Vložit nabídku  Obchodní podmínky  Provozovatel  Kontakt`, `Copyright © 2015 ActiUnit s.r.o.`, logo ActiUnit.

Stavy:
1. **Neposouzený / předvybraný / užší výběr** (obr. 1 `detail-na-strance-neposouzeny-predvybrany-a-uzsi-vyber-copy-2.png`): Stav = tři badge `Neposouzený` (šedý), `Předvybraný` (oranžový), `Užší výběr` (modrý). Ve spodní části karty vycentrované teal tlačítko s ozubenými koly `Zpracovat`.
2. **Vybraný** (obr. 2 `Yd3detail-na-strance-vybrany.png`): Stav = `Vybraný` (růžový badge). Místo Zpracovat dvě tlačítka: `✔ Nastoupil / Byl přijat` (zelený text/ikona) a `✖ Nenastoupil / Nebyl přijat` (červený text/ikona).
3. **Vybraný – nastoupil** (obr. 3 `detail-na-strance-vybrany-nastoupil.png`): Stav = `Vybraný` + zelený `✔ Nastoupil / Byl přijat`; žádná akční tlačítka.
4. **Vybraný – nenastoupil** (obr. 4 `detail-na-strance-vybrany-nenastoupil.png`): Stav = `Vybraný` + červený `✖ Nenastoupil / Nebyl přijat`; žádná tlačítka.
5. **Zamítnutý** (obr. 5 `detail-na-strance-zamitnuty.png`): Stav = `Zamítnutý` (červený); v Přílohách červeně `Přílohy již nejsou dostupné`, `Životopis` a URL šedě přeškrtnuté; žádná tlačítka.
6. **Odpověď neexistuje** (obr. 6 `detail-na-strance-odpoved-neexistuje.png`): breadcrumb zůstává; místo karty velký šedý text `404`, tučně `Stránka neexistuje`, šedý text `Omlouváme se, nemohli jsme najít stránku, kterou jste hledali` a teal tlačítko `Přejít na výpis odpovědí`.
7. **Nedostatečná oprávnění** (obr. 7 `detail-na-strance-nedostatecna-opravneni.png`): nad kartou oranžový/žlutý varovný banner s ikonou trojúhelníku: `Nemáte dostatečné oprávnění k této odpovědi` a pod ním `Tato odpověď patří kontaktní osobě: Františka Omáčková`. V kartě jsou jméno, telefon, e-mail, stav, datum odpovědi, přílohy, zpráva zakryté šedými skeleton pruhy; zůstávají vidět jen hlavičky sekcí a kompletní sekce `Nabídka` (bez osobních údajů uchazeče). Žádná akční tlačítka.

## Uživatelský průběh (kroky)
1. Uživatel otevře přímý odkaz na detail odpovědi → systém ověří existenci odpovědi a oprávnění.
   - Odpověď neexistuje / smazána / bez přístupu → stránka `404 Stránka neexistuje` s tlačítkem `Přejít na výpis odpovědí`.
   - Uživatel nemá právo zobrazit odpovědi všech uživatelů / odpověď patří jiné kontaktní osobě → žlutý banner `Nemáte dostatečné oprávnění k této odpovědi / Tato odpověď patří kontaktní osobě: …` + redigované osobní údaje, zůstává nabídka.
   - Oprávněný uživatel → zobrazí se karta detailu.
2. Klik na kopírování telefonu/e-mailu, přílohu `Životopis`, externí odkaz → odpovídající akce (kopírování / otevření).
3. Podle stavu:
   - Neposouzený/Předvybraný/Užší výběr → klik `Zpracovat` → modály zpracování uchazeče (Předvybrat / Užší výběr / Zamítnout; pro Užší výběr Vybrat / Zamítnout).
   - Vybraný → klik `Nastoupil / Byl přijat` nebo `Nenastoupil / Nebyl přijat` → potvrzovací modály (checkbox nevratnosti, u nenastoupil výběr důvodu).
   - Nastoupil/Nenastoupil/Zamítnutý → jen čtení.
4. Po dokončení zpracování na této stránce mají poslední modály jiná tlačítka než ve full modálním okně (poznámka na Podkladech: na konci procesu zpracování jsou jiné tlačítka než u detailu ve Full modálním okně – viz stránka Podklady/Odpovědi a Modální okna zpracování uchazeče).

## Formuláře, pole a tabulky
- Read-only karta: Telefon, Email, Datum odpovědi, Stav (badge), Přílohy (seznam + expirace), Zpráva (text), Nabídka (pozice, místo, typ práce, firma, kontaktní osoba, typ inzerce, zbývající dny, lupa).
- Akční tlačítka podle stavu: `Zpracovat`; `Nastoupil / Byl přijat`; `Nenastoupil / Nebyl přijat`.
- Chybové stavy: 404 s tlačítkem `Přejít na výpis odpovědí`; banner nedostatečná oprávnění.

## Pravidla a validace
- Stránka slouží pro sdílení odkazů na konkrétní odpověď (trvalý odkaz).
- Existence/oprávnění: pokud odpověď neexistuje nebo je smazaná / bez přístupu → `Stránka neexistuje` (404) s odkazem na výpis odpovědí.
- Oprávnění se řídí právy podúčtu – viz Práva uživatele; bez práva vidět odpovědi všech uživatelů se zobrazí banner `Nemáte dostatečné oprávnění k této odpovědi` (s uvedením kontaktní osoby, které odpověď patří) a osobní údaje se redigují.
- Přílohy po zamítnutí nejsou dostupné (šedé/přeškrtnuté).
- Stavové akce stejné jako v modálním okně: Zpracovat pro první tři stavy, Nastoupil/Nenastoupil pro Vybraného, nic pro koncové stavy.

## Navigace a vazby
- `Výpis odpovědí` (tlačítko `Přejít na výpis odpovědí` na 404; odkaz v Související).
- `Detail v modálním okně` (Související; alternativní zobrazení).
- `Práva uživatele` (odkaz v sekci Související/textu – kniha Můj účet).
- Modály zpracování uchazeče (Předvybrat / Užší výběr / Vybraní / Zamítnutí / Nastoupil / Nenastoupil).
- `Náhled nabídky` (lupa).

## Data a entity
- Odpověď/uchazeč: jméno, telefon, e-mail, datum odpovědi, stav, přílohy (expirace), zpráva, příznak oprávnění / vlastnící kontaktní osoba.
- Nabídka: pozice, místo, typ práce, firma, kontaktní osoba, typ inzerce (PLATINUM), zbývající dny.

## Obrázky (co na nich skutečně je)
1. **Detail na stránce – neposouzený** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-neposouzeny-predvybrany-a-uzsi-vyber-copy-2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-neposouzeny-predvybrany-a-uzsi-vyber-copy-2.png
   Breadcrumb `ActiJobs - Odpovědi - Detail odpovědi`, Lenka Malá, badge Neposouzený/Předvybraný/Užší výběr, Přílohy do 12.06.2025, Zpráva, Nabídka Obchodní zástupce / PLATINUM / zbývá 26 dní; ve spodní části karty teal `Zpracovat`. Bez pruhu „Odpověď“ a bez pruhu „již odpovídal“. Potvrzuje samostatnou stránku s akcí Zpracovat.
2. **Detail na stránce – vybraný** – `…/2026-11/scaled-1680-/Yd3detail-na-strance-vybrany.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Yd3detail-na-strance-vybrany.png
   Stav `Vybraný` (růžový), tlačítka `Nastoupil / Byl přijat` a `Nenastoupil / Nebyl přijat`. Potvrzuje akce pro Vybraného.
3. **Detail na stránce – nastoupil** – `…/2026-11/scaled-1680-/detail-na-strance-vybrany-nastoupil.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-vybrany-nastoupil.png
   Stav `Vybraný` + zelený `Nastoupil / Byl přijat`; bez tlačítek. Potvrzuje koncový stav.
4. **Detail na stránce – nenastoupil** – `…/2026-11/scaled-1680-/detail-na-strance-vybrany-nenastoupil.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-vybrany-nenastoupil.png
   Stav `Vybraný` + červený `Nenastoupil / Nebyl přijat`; bez tlačítek. Potvrzuje koncový stav.
5. **Detail na stránce – zamítnutý** – `…/2026-11/scaled-1680-/detail-na-strance-zamitnuty.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-zamitnuty.png
   Stav `Zamítnutý`, `Přílohy již nejsou dostupné` (červeně), odkazy přeškrtnuté; bez tlačítek. Potvrzuje.
6. **Detail na stránce – neexistuje** – `…/2026-11/scaled-1680-/detail-na-strance-odpoved-neexistuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-odpoved-neexistuje.png
   `404`, `Stránka neexistuje`, `Omlouváme se, nemohli jsme najít stránku, kterou jste hledali`, teal tlačítko `Přejít na výpis odpovědí`. Potvrzuje 404 stav (text uvádí „s odkazem na výpis nabídek“ – ve skutečnosti je tlačítko `Přejít na výpis odpovědí`).
7. **Detail na stránce – oprávnění** – `…/2026-11/scaled-1680-/detail-na-strance-nedostatecna-opravneni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-na-strance-nedostatecna-opravneni.png
   Žlutý banner `Nemáte dostatečné oprávnění k této odpovědi` + `Tato odpověď patří kontaktní osobě: Františka Omáčková`; osobní údaje a zpráva zakryté skeleton pruhy, Nabídka viditelná. Potvrzuje existenci oprávněnostního stavu, ale s jiným textem, než uvádí zadání.

## Rozpory a otevřené otázky
- Text uvádí hlášení „K této stránce nemáte dostatečná oprávnění“; screenshot má `Nemáte dostatečné oprávnění k této odpovědi` + `Tato odpověď patří kontaktní osobě: Františka Omáčková`.
- Text u 404 tvrdí „s odkazem na výpis nabídek“; screenshot má tlačítko `Přejít na výpis odpovědí`.
- Text u detailu zmiňuje „Odpovědi uchazeče, Odpovědi uchazeče na další nabídky“; na screenshotech stránky tato sekce/pruh `Tento uchazeč již odpovídal na vaše nabídky` vůbec není (na rozdíl od full modálního okna).
- Text popisuje hlavičku s názvem nabídky, ale screenshoty hlavičku s názvem nabídky nemají – nahoře je breadcrumb `ActiJobs - Odpovědi - Detail odpovědi` a karta začíná jménem uchazeče; název nabídky je až v sekci Nabídka.
- Text uvádí stav `Vybraný`; screenshot badge má `Vybraný` (na rozdíl od modálního okna, kde je `Vybraní`).
- Text tvrdí, že „Stejný detail odpovědi jako v modálním okně“ – liší se v akčních prvcích (Zpracovat je uvnitř karty, chybí pruh dalších odpovědí, chybí X).
- Překlep v UI: `Před 21 minutam`.

## Poznámka pro krokovou vizualizaci
- `Sdílený odkaz na odpověď → Detail - Stránka`.
- Větve: `odpověď neexistuje → 404 Stránka neexistuje → Přejít na výpis odpovědí`; `bez oprávnění → banner Nemáte dostatečné oprávnění + redakce údajů (jen Nabídka)`; `oprávněno → karta detailu`.
- `Detail - Stránka (Neposouzený/Předvybraný/Užší výběr) → Zpracovat → Modály zpracování → Hotovo (jiná tlačítka než v modálním okně)`.
- `Detail - Stránka (Vybraný) → Nastoupil / Nenastoupil → potvrzení → Hotovo`.
- `Detail - Stránka (Nastoupil/Nenastoupil/Zamítnutý) → jen čtení`.

## Tooling potřeba v Atrium
- Samostatná routovaná stránka se stejným datovým modelem jako full modal, ale bez modalového chrome; podpora 404 a permission-denied stavu (banner + skeleton redakce).
- Sdílený layout hlavičky/patičky (včetně veřejných odkazů v patičce) a breadcrumb.
- Stavový automat pro akční tlačítka uvnitř karty.
- Evidence rozdílu tlačítek na konci zpracování mezi stránkou a modalem.
