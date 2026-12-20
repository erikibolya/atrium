# Výpis

- **ID:** `business/muj-ucet-sUe/vypis-hBL`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL
- **Důvěryhodnost:** střední — dva screenshoty (admin vs běžný uživatel) jsou čitelné a ukazují rozdílný layout, ale text tvrdí, že běžný uživatel „vidí jen svůj profil“, což screenshot nepotvrzuje (vidí read-only seznam 4 uživatelů včetně admina); admin screenshot má navíc netypickou hlavičku „Přihlášení / Čeština“ a chybí v něm user chip.

## Shrnutí
Stránka popisuje výpis uživatelských účtů (podúčtů) firemního účtu. Rozlišuje pohled administrátora (seznam uživatelů se stavovými badge, počtem 5/5, tlačítkem „+ Přidat uživatele“ a klikacími řádky) a pohled běžného uživatele (read-only seznam s informací, že správu účtů může dělat pouze administrátor, bez tlačítka Přidat a bez šipek).

## Aktéři a oprávnění
- **Administrátor firemního účtu** (pohled „Uživatelé“): vidí všechny uživatele, jejich stavové badge, počet „Uživatelé 5/5“, tlačítko „+ Přidat uživatele“ a může kliknout na řádek (detail uživatele).
- **Běžný uživatel** (pohled „Uživatelské účty“): vidí info banner „Přidávat nebo upravovat uživatelské účty může pouze administrátor“ a read-only seznam uživatelů (bez tlačítka Přidat, bez šipek).
- Nepřihlášený uživatel obrazovku nevidí.
- Dle textu se viditelnost a akce řídí právy – viz stránka „Práva uživatele“.

## Obrazovky a stavy
1. **Uživatelské účty – administrátor** (`business-039-clean.png`):
   - Hlavička: logo „ActiJobs“ (bez „Business“ podtitulu), vpravo ikona napájení s textem „Přihlášení“ a vlajka s textem „Čeština“ (bez user chipu).
   - Breadcrumb: „ActiJobs - Účet společnosti - Uživatelé“.
   - Hero pruh: nadpis „Přehled uživatelů a jejich práv“, podtitul „Každý uživatel je zároveň kontaktní osoba, která se přidává k nabídce“, teal tlačítko „+ Přidat uživatele“.
   - Nad seznamem: „Uživatelé 5/5“ + ikona „i“.
   - Karta seznamu 5 řádků (název teal tučně, pod ním e-mail a telefon šedě, případně stavový badge, vpravo teal šipka „>“):
     1. **Vincent Šefík** — vincent.sefik@dobrafirma.cz, +420 602 356 700 — magenta badge s ikonou „Administrátor“
     2. **Norbert Makaví** — františk.makavi@dobrafirma.cz, +420 602 356 702 — světle červený badge „Odkaz vypršel“ (s ikonou !)
     3. **František Manažírek** — františk.manazirek@dobrafirma.cz, +420 602 356 701 — oranžový badge „Čeká se na potvrzení emailu“ (s výstražným trojúhelníkem)
     4. **Martina Tahavá** — martina.tahava@dobrafirma.cz, +420 602 356 704 — bez badge
     5. **Helmut Arbeit** — helmut.arbeit@dobrafirma.cz, +420 602 356 703 — šedý badge „Neaktivní“ (ikona zákazu)
   - Patička: Facebook „Staň se naším fandou“; navigace „Pro firmy“ (aktivní teal), Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.
2. **Uživatelské účty – běžný uživatel** (`business-040-clean.png`):
   - Hlavička: logo „ActiJobs Business“; vpravo chip „frantisek.novak“ + hamburger.
   - Breadcrumb: „ActiJobs - Účet společnosti - Uživatelské účty“.
   - Šedý info banner s ikonou „i“: „Správa uživatelských účtů“ / „Přidávat nebo upravovat uživatelské účty může pouze administrátor“.
   - Read-only karta se 4 řádky (bez šipek, bez stavových badge, s Administrátor badge jen u Vincenta): Vincent Šefík (Administrátor), Norbert Makaví, František Manažírek, Helmut Arbeit. Martina Tahavá v seznamu není.
   - Žádné tlačítko „+ Přidat uživatele“; patička stejná (Pro firmy aktivní, …).

## Uživatelský průběh (kroky)
1. Přihlášený administrátor otevře Můj účet → Uživatelské účty → vidí „Přehled uživatelů a jejich práv“, počet „Uživatelé 5/5“, seznam se stavovými badge a tlačítko „+ Přidat uživatele“.
2. Admin klikne „+ Přidat uživatele“ → buď formulář „Nový uživatel“, nebo blokační modal (limit / pozastavené členství / neaktivní členství — viz stránka Nový uživatel - Nelze přidat).
3. Admin klikne na řádek uživatele → Detail uživatele.
4. Běžný uživatel otevře Uživatelské účty → vidí info banner „Přidávat nebo upravovat uživatelské účty může pouze administrátor“ a read-only seznam; nemůže přidávat ani upravovat (bez tlačítka a bez šipek).
5. Odkazy v patičce → Pro firmy / Přihlášení / Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.

## Formuláře, pole a tabulky
- Seznam uživatelů: jméno (teal), e-mail, telefon, stavový badge (Administrátor / Odkaz vypršel / Čeká se na potvrzení emailu / Neaktivní), chevron pro detail (jen admin).
- Počítadlo „Uživatelé 5/5“ s info ikonou (admin).
- Tlačítko „+ Přidat uživatele“ (jen admin).
- Info banner (běžný uživatel): „Správa uživatelských účtů“ / „Přidávat nebo upravovat uživatelské účty může pouze administrátor“.

## Pravidla a validace
- Správa uživatelských účtů (přidávání, úpravy) je dostupná pouze administrátorovi.
- Počet uživatelů je omezen členstvím — na screenshotu „Uživatelé 5/5“ (limit 5).
- Stavy uživatelů: Administrátor, Odkaz vypršel, Čeká se na potvrzení emailu, Neaktivní, Aktivní (bez badge na seznamu).
- Text: „Každý uživatel je zároveň kontaktní osoba, která se přidává k nabídce.“

## Navigace a vazby
- Můj účet → Uživatelské účty (kniha Můj účet / kapitola Uživatelské účty).
- Admin „+ Přidat uživatele“ → **Nový uživatel** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel`).
- Klik na řádek (admin) → Detail uživatele.
- Odkaz **Práva uživatele** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/prava-uzivatele`) — v textu stránky.
- Související: **Nový uživatel**.
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.

## Data a entity
- Uživatelský účet (podúčet): jméno, příjmení, e-mail, telefon, stav (čeká na potvrzení / odkaz vypršel / aktivní / neaktivní), role (Administrátor), práva.
- Počet uživatelů / limit členství (5/5).

## Obrázky (co na nich skutečně je)
1. **Uživatelské účty – administrátor** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-039-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-039-clean.png
   - Breadcrumb „Uživatelé“; hero „Přehled uživatelů a jejich práv“ + „Každý uživatel je zároveň kontaktní osoba, která se přidává k nabídce“ + tlačítko „+ Přidat uživatele“; „Uživatelé 5/5“; seznam 5 uživatelů se stavovými badge (Vincent Šefík – Administrátor, Norbert Makaví – Odkaz vypršel, František Manažírek – Čeká se na potvrzení emailu, Martina Tahavá – bez badge, Helmut Arbeit – Neaktivní) a šipkami; hlavička nahoře „Přihlášení“ + „Čeština“.
   - **Potvrzuje** text (seznam uživatelů se stavem, tlačítko Přidat uživatele). **Doplňuje** stavové badge a počítadlo 5/5; odlišná hlavička oproti běžnému uživateli.
2. **Uživatelské účty – běžný uživatel** — local `.../business-040-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-040-clean.png
   - Breadcrumb „Uživatelské účty“; info banner „Správa uživatelských účtů / Přidávat nebo upravovat uživatelské účty může pouze administrátor“; read-only seznam 4 uživatelů (Vincent Šefík s badge Administrátor, Norbert Makaví, František Manažírek, Helmut Arbeit), bez šipek a bez tlačítka Přidat; hlavička s chipem „frantisek.novak“.
   - **Rozchází se s textem:** text říká „běžný uživatel nevidí správu ostatních účtů; vidí jen svůj profil“ — screenshot ukazuje seznam všech (4) uživatelů včetně admina a jejich e-mailů/telefonů, jen bez akcí.

## Rozpory a otevřené otázky
- **Text vs screenshot běžného uživatele:** „vidí jen svůj profil“ vs read-only seznam 4 uživatelů.
- **Chybějící uživatel v běžném pohledu:** admin vidí 5 uživatelů (včetně Martiny Tahavé), běžný uživatel 4 (Martina chybí) — není vysvětleno (možná čekající uživatel se nezobrazuje).
- **Hlavička admin screenshotu:** „Přihlášení“ a „Čeština“ místo uživatelského chipu „frantisek.novak“ + hamburger; logo bez „Business“. Pravděpodobně starší/odlišná varianta UI.
- Text říká „seznam uživatelů se stavem a právy“ — screenshot zobrazuje stavové badge, ale ne přehled práv v řádku.
- Název stránky „Výpis“ vs breadcrumb „Uživatelé“ (admin) / „Uživatelské účty“ (běžný uživatel) vs H1 hero „Přehled uživatelů a jejich práv“.

## Poznámka pro kroková vizualizace
- `Můj účet → Uživatelské účty / Uživatelé`.
- `Admin pohled: Přehled uživatelů a jejich práv + „Uživatelé 5/5“ + seznam se status badge + „+ Přidat uživatele“`.
- `Admin → klik „+ Přidat uživatele“ → Nový uživatel (nebo blokační modal)`.
- `Admin → klik řádek uživatele → Detail uživatele`.
- `Běžný uživatel → info banner „Přidávat nebo upravovat uživatelské účty může pouze administrátor“ + read-only seznam`.
- `Patička → Pro firmy / Přihlášení / Registrace / …`.

## Tooling potřeba v Atrium
- Dvojí render stejné stránky podle role (admin vs běžný uživatel) s podmíněnými akcemi a info bannerem.
- Seznam uživatelů se stavovými badge (Administrátor, Odkaz vypršel, Čeká na potvrzení emailu, Neaktivní), počítadlem limitu (5/5) a klikacími řádky.
- Propojení na Nový uživatel, Detail uživatele a Práva uživatele.
