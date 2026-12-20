# Detail inzerenta – Uživatelé

- **ID:** `admin/inzerenti-vap/detail-inzerenta-uzivatele`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-uzivatele
- **Důvěryhodnost:** střední (text + 15 screenshotů; contact sheet je čitelný, ale drobné texty v dialozích jsou čitelné jen zčásti; sám text upozorňuje na rozpor breadcrumbu Firmy vs Inzerenti a na podezřelá jména v mockupu)

## Shrnutí
Tab **Uživatelé** v detailu inzerenta zobrazuje uživatele patřící k účtu inzerenta včetně role/statusu, jejich práv a možnosti je deaktivovat/aktivovat. Detail uživatele ukazuje kontakt, datum registrace, stav a seznam práv (fajfka/křížek). Deaktivace vyžaduje potvrzení zaškrtnutím a při existujících nabídkách i výběr náhradního uživatele, kterému se nabídky přiřadí. Otevírá se z detailu inzerenta nebo z menu Možnosti.

## Aktéři a oprávnění
- **Admin** – vidí seznam uživatelů inzerenta, otevírá detail uživatele, deaktivuje/aktivuje uživatele, přiřazuje nabídky jinému uživateli.
- **Administrátor (role uživatele v rámci účtu)** – má všechna práva (Může utrácet ActiBony, Může prohlížet historii objednávek, Může spravovat inzerce všech uživatelů, Může spravovat odpovědi všech uživatelů, Může zobrazovat odpovědi všech uživatelů) a **nemá tlačítko pro deaktivaci**.
- **Běžný uživatel** – vidí se podle stavu (Aktivní / Neaktivní / Čeká se na potvrzení emailu / Odkaz vypršel) tlačítko Deaktivovat nebo Aktivovat.
- **Deaktivovaný uživatel** – nemůže se přihlásit do systému.

## Obrazovky a stavy
### 1. Výpis uživatelů – Obr. 1 (inzr-uzivatele-vypis.png)
- Header „Logo napis“ / „Firmy - Detail firmy - Uživatelé“ (v mockupu) / „Oznámení Odhlášení“; levé menu Dashboard, **Firmy** (aktivní!), Inzerce, Editace, Uživatelé. Breadcrumb „Firmy · Detail firmy · Uživatelé“.
- Karta se seznamem 4 uživatelů, každý řádek: jméno (teal tučně), e-mail + telefon (šedě), štítek role/stavu, vpravo chevron „›“:
  - **Vincent Šefík** – vincent.sefik@dobrafirma.cz, +420 602 356 700 → fialový štítek **Administrátor** (s ikonou).
  - **Norbert Makaví** – františek.makavi@dobrafirma.cz, +420 602 356 702 → červený štítek **Odkaz vypršel** (s vykřičníkem).
  - **František Manažírek** – františek.manazirek@dobrafirma.cz, +420 602 356 701 → oranžový štítek **Čeká se na potvrzení emailu** (s vykřičníkem).
  - **Helmut Arbeit** – helmut.arbeit@dobrafirma.cz, +420 602 356 703 → bez štítku.
- Text: u administrátora fialový štítek Administrátor, u neaktivního červený Odkaz vypršel, u čekajícího oranžový Čeká se na potvrzení emailu. (V seznamu není vidět případný štítek Aktivní/Neaktivní – aktivní uživatelé mají řádek bez štítku.)

### 2. Detail uživatele – Obr. 2 (inzr-uzivatele-detail.png)
- Modal **„Martina Tahavá“** s podtitulem „Uživatel“ vlevo nahoře, X vpravo. Řádky s ikonami: Email (martina.tahava@dobrafirma.cz), Telefon (+420 602 356 704), Datum registrace (22.05.2022), Stav (oranžový štítek Čeká se na potvrzení emailu + tlačítko **Deaktivovat** s ikonou napájení, červeně orámované).
- Sekce **Práva** (ikona osoby): pět řádků s fajfkou/křížkem:
  - ✔ **Může utrácet ActiBony**
  - ✘ **Může prohlížet historii objednávek**
  - ✘ **Může spravovat inzerce všech uživatelů**
    - (odsazeně) ✘ **Může spravovat odpovědi všech uživatelů**
      - (odsazeně) ✘ **Může zobrazovat odpovědi všech uživatelů**
- Ikony práv: fajfka fialová/teal, křížek červený; odsazení vyjadřuje hierarchii práv.

### 3. Stavy uživatele – Obr. 3–7
- **Aktivní (Obr. 3)** – zelený štítek **Aktivní** + červené tlačítko **Deaktivovat**.
- **Neaktivní (Obr. 4)** – šedý štítek **Neaktivní** + zelené/teal tlačítko **Aktivovat**.
- **Čeká se na potvrzení e-mailu (Obr. 5)** – oranžový štítek **Čeká se na potvrzení emailu** + tlačítko **Deaktivovat**.
- **Odkaz vypršel (Obr. 6)** – červený štítek **Odkaz vypršel** + tlačítko **Deaktivovat**.
- **Administrátor (Obr. 7)** – podtitulek role „Administrátor“, všechna práva splněná (fajfky), **žádné tlačítko pro změnu stavu**. (V mockupu je u Vincenta Šefíka e-mail františek.manazirek@dobrafirma.cz a telefon +420 602 356 701 – překopírované hodnoty.)

### 4. Deaktivace uživatele – Obr. 8–10
- **Nepotvrzeno (Obr. 8):** modal „Deaktivace uživatele“ s X: „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému ?“ / jméno „Norbert Makaví“; žlutý checkbox „Potvrzuji, že chci deaktivovat uživatele“ (nezaškrtnutý, vpravo oranžový výstražný trojúhelník); tlačítka **Zrušit** (bílé) a **Deaktivovat** (bledě růžové = neaktivní).
- **Potvrzeno (Obr. 9):** stejný modal, checkbox zaškrtnutý, tlačítko Deaktivovat aktivní (červené).
- **Hotovo (Obr. 10):** modal „Deaktivace uživatele“, zelená fajfka v kruhu, „Tento uživatel byl deaktivován“ / „Norbert Makaví“, tlačítko **Ok** (teal).

### 5. Uživatel má nabídky – Obr. 11–13
- **Výběr náhradního uživatele (Obr. 11):** modal „Deaktivace uživatele“ s X; červený pruh s vykřičníkem „K uživateli existují nabídky“ / „Prosím vyberte náhradního uživatele ke kterému chcete stávající nabídky přiřadit.“; radio seznam uživatelů: Vincent Šefík (administrátor) s e-mailem/telefonem, František Manažírek, Norbert Makaví, Helmut Arbeit; dole **Zrušit** a **Pokračovat** (bledě teal = neaktivní, aktivní až po výběru).
- **Přiřazení nabídek (Obr. 12):** „Opravdu si přejete deaktivovat tohoto uživatele a přiřadit jeho nabídky jinému uživateli ?“ / „Norbert Makaví“ / dvojitá šipka dolů / „Vincent Šefík (administrátor)“; žlutý checkbox „Potvrzuji, že chci deaktivovat uživatele“; tlačítka Zrušit a Deaktivovat (aktivní po zaškrtnutí).
- **Hotovo (Obr. 13):** zelená fajfka, „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“, „Norbert Makaví“ → „Vincent Šefík (administrátor)“, tlačítko Ok.

### 6. Aktivace uživatele – Obr. 14–15
- **Potvrzení (Obr. 14):** modal „Aktivace uživatele“: „Opravdu si přejete aktivovat tohoto uživatele ?“ / „Martina Tahavá“; tlačítka **Zrušit** a **Aktivovat** (teal).
- **Hotovo (Obr. 15):** zelená fajfka, „Tento uživatel byl aktivován“ / „Martina Tahavá“, tlačítko Ok.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Uživatelé** (nebo Možnosti inzerenta) → seznam uživatelů s jménem, e-mailem, telefonem a štítkem role/stavu (Administrátor fialový, Odkaz vypršel červený, Čeká se na potvrzení emailu oranžový), každý řádek s chevronem.
2. Klikne na řádek uživatele → modal **Detail uživatele** (jméno, role, email, telefon, datum registrace, stav, práva s fajfkou/křížkem, tlačítko Deaktivovat/Aktivovat podle stavu).
3. **Větev aktivace (stav Neaktivní):** klik **Aktivovat** → potvrzovací modal „Opravdu si přejete aktivovat tohoto uživatele?“ → **Aktivovat** → výsledek „Tento uživatel byl aktivován“ + Ok.
4. **Větev deaktivace (bez nabídek):** klik **Deaktivovat** → potvrzovací modal „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému?“ → zaškrtnout „Potvrzuji, že chci deaktivovat uživatele“ (tlačítko Deaktivovat se zpřístupní) → **Deaktivovat** → výsledek „Tento uživatel byl deaktivován“ + Ok.
5. **Větev deaktivace (uživatel má nabídky):** klik Deaktivovat → modal s červeným upozorněním „K uživateli existují nabídky“ → vybrat radio náhradního uživatele → **Pokračovat** (aktivní až po výběru) → potvrzení „Opravdu si přejete deaktivovat tohoto uživatele a přiřadit jeho nabídky jinému uživateli?“ (původní → nový uživatel) → zaškrtnout potvrzení → **Deaktivovat** → výsledek „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“ + Ok.
6. **Administrátor:** v detailu chybí tlačítko Deaktivovat – nelze deaktivovat.
7. Zrušení: tlačítko **Zrušit** / X zavře modal bez změny.

## Formuláře, pole a tabulky
- **Seznam uživatelů:** jméno, e-mail, telefon, štítek role/stavu (Administrátor / Odkaz vypršel / Čeká se na potvrzení emailu / bez štítku), chevron pro detail.
- **Detail uživatele:** Email, Telefon, Datum registrace, Stav (štítek + tlačítko Deaktivovat/Aktivovat), Práva (5 položek s ✔/✘, odsazená hierarchie).
- **Deaktivace (modal):** text potvrzení, jméno, checkbox „Potvrzuji, že chci deaktivovat uživatele“ + výstražná ikona, tlačítka Zrušit / Deaktivovat.
- **Uživatel má nabídky (modal):** červený pruh „K uživateli existují nabídky“ + instrukce, radio seznam náhradních uživatelů (jméno + role v závorce, email, telefon), tlačítka Zrušit / Pokračovat.
- **Přiřazení (modal):** text s původním a novým uživatelem (jméno → jméno), checkbox, tlačítka Zrušit / Deaktivovat.
- **Aktivace (modal):** text, jméno, Zrušit / Aktivovat.
- **Výsledkové modaly:** zelená fajfka, text výsledku, jméno, tlačítko Ok.

## Pravidla a validace
- Deaktivace zamezí přihlášení uživatele do systému.
- Pokud má uživatel nabídky, musí se před deaktivací přiřadit jinému uživateli (nelze deaktivovat bez výběru náhradníka; tlačítko Pokračovat je aktivní až po výběru).
- Tlačítko Deaktivovat je aktivní až po zaškrtnutí potvrzovacího checkboxu.
- Administrátor nemá v detailu tlačítko pro deaktivaci (a má všechna práva).
- Stavy uživatele: Aktivní (zelený), Neaktivní (šedý), Čeká se na potvrzení emailu (oranžový), Odkaz vypršel (červený), role Administrátor (fialový).
- Práva: Může utrácet ActiBony; Může prohlížet historii objednávek; Může spravovat inzerce všech uživatelů → Může spravovat odpovědi všech uživatelů → Může zobrazovat odpovědi všech uživatelů (hierarchie odsazením).

## Navigace a vazby
- Otevírá se z **Detail inzerenta** nebo z menu **Možnosti** inzerenta.
- Související: Detail inzerenta – Stavy, Možnosti inzerenta.
- Modaly: Detail uživatele, Deaktivace uživatele (potvrzení / výběr náhradníka / přiřazení / hotovo), Aktivace uživatele (potvrzení / hotovo).

## Data a entity
- **Uživatel:** jméno, e-mail, telefon, datum registrace, stav (Aktivní, Neaktivní, Čeká se na potvrzení emailu, Odkaz vypršel), role (Administrátor / Uživatel), práva (5 příznaků), nabídky (vlastnictví → přesun na jiného uživatele).
- **Inzerent / firma:** vlastník uživatelů (v mockupu breadcrumb Firmy · Detail firmy).

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – Uživatelé** — `.../2026-12/inzr-uzivatele-vypis.png` — seznam 4 uživatelů (Vincent Šefík – Administrátor fialově; Norbert Makaví – Odkaz vypršel červeně; František Manažírek – Čeká se na potvrzení emailu oranžově; Helmut Arbeit – bez štítku) s chevrony. Breadcrumb a menu ukazují „Firmy · Detail firmy · Uživatelé“ / aktivní Firmy. **Rozchází se** s textem „Inzerenti · Detail inzerenta · Uživatelé“ (text na to sám upozorňuje v Poznámkách).
2. **Detail uživatele** — `.../2026-12/inzr-uzivatele-detail.png` — modal Martina Tahavá (Uživatel), Email, Telefon, Datum registrace 22.05.2022, Stav Čeká se na potvrzení emailu + Deaktivovat, Práva (5 řádků, 1 fajfka / 4 křížky, odsazeně). Potvrzuje text.
3. **Uživatel – aktivní** — `.../2026-12/inzr-uzivatele-detail-aktivni.png` — Martina Tahavá, stav Aktivní (zelený), tlačítko Deaktivovat. Potvrzuje text.
4. **Uživatel – neaktivní** — `.../2026-12/inzr-uzivatele-detail-neaktivni.png` — Martina Tahavá, stav Neaktivní (šedý), tlačítko Aktivovat. Potvrzuje text.
5. **Uživatel – čeká na potvrzení e-mailu** — `.../2026-12/inzr-uzivatele-detail-ceka.png` — Martina Tahavá, oranžový štítek Čeká se na potvrzení emailu, tlačítko Deaktivovat. Potvrzuje text.
6. **Uživatel – odkaz vypršel** — `.../2026-12/inzr-uzivatele-detail-odkaz-vyprsel.png` — Martina Tahavá, červený štítek Odkaz vypršel, tlačítko Deaktivovat. Potvrzuje text.
7. **Uživatel – administrátor** — `.../2026-12/inzr-uzivatele-detail-administrator.png` — Vincent Šefík, role Administrátor, všechna práva s fajfkou, žádné tlačítko stavu; e-mail/telefon neodpovídají výpisu (mockup). Potvrzuje text.
8. **Deaktivace uživatele – nepotvrzeno** — `.../2026-12/inzr-uzivatele-deaktivace-ne.png` — modal „Deaktivace uživatele“, Norbert Makaví, nezaškrtnutý checkbox „Potvrzuji, že chci deaktivovat uživatele“, Zrušit / Deaktivovat (neaktivní). Potvrzuje text.
9. **Deaktivace uživatele – potvrzeno** — `.../2026-12/inzr-uzivatele-deaktivace-ano.png` — checkbox zaškrtnutý, Deaktivovat aktivní (červené). Potvrzuje text.
10. **Deaktivace uživatele – hotovo** — `.../2026-12/inzr-uzivatele-deaktivace-hotovo.png` — zelená fajfka, „Tento uživatel byl deaktivován“, Norbert Makaví, Ok. Potvrzuje text.
11. **Deaktivace – výběr náhradního uživatele** — `.../2026-12/inzr-uzivatele-nabidky-vyber.png` — červený pruh „K uživateli existují nabídky“, radio seznam (Vincent Šefík (administrátor), František Manažírek, Norbert Makaví, Helmut Arbeit), Zrušit / Pokračovat (neaktivní). Potvrzuje text.
12. **Deaktivace – přiřazení nabídek** — `.../2026-12/inzr-uzivatele-deaktivace-prirazeni-ano.png` — potvrzení „…a přiřadit jeho nabídky jinému uživateli?“, Norbert Makaví ⇣ Vincent Šefík (administrátor), checkbox, Zrušit / Deaktivovat (zcela červené, checkbox nezaškrtnutý – mockup). Potvrzuje text.
13. **Deaktivace – nabídky přiřazeny** — `.../2026-12/inzr-uzivatele-deaktivace-prirazeni-hotovo.png` — „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“, Norbert Makaví ⇣ Vincent Šefík (administrátor), Ok. Potvrzuje text.
14. **Aktivace uživatele – potvrzení** — `.../2026-12/inzr-uzivatele-aktivace-potvrzeni.png` — „Opravdu si přejete aktivovat tohoto uživatele?“, Martina Tahavá, Zrušit / Aktivovat. Potvrzuje text.
15. **Aktivace uživatele – hotovo** — `.../2026-12/inzr-uzivatele-aktivace-hotovo.png` — „Tento uživatel byl aktivován“, Martina Tahavá, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Breadcrumb/levé menu:** screenshoty používají „Firmy · Detail firmy · Uživatelé“ a aktivní položku Firmy místo „Inzerenti · Detail inzerenta · Uživatelé“ – text na to upozorňuje v Poznámkách.
- **Jména:** v seznamu je Norbert Makaví, v potvrzení stejné jméno, ale e-mail u Norberta je „františek.makavi@…“ a u Vincenta Šefíka v detailu administrátora je e-mail/telefon Františka Manažírka – mockup nekonzistence.
- **Práva:** odsazená hierarchie, ale popisky se liší jen slovesem (spravovat / zobrazovat) – text doporučuje sjednotit.
- Text říká, že u neaktivního uživatele je červený štítek „Odkaz vypršel“ – v seznamu je „Odkaz vypršel“ označen jako stav místo „Neaktivní“; není vysvětlen rozdíl mezi stavy Neaktivní a Odkaz vypršel (které oba vedou na tlačítko Deaktivovat, resp. Aktivovat).
- V Obr. 12 je tlačítko Deaktivovat vykreslené jako aktivní, i když checkbox není zaškrtnutý (mockup).
- Není popsáno, co je „Odkaz“ (pravděpodobně aktivační/registrační odkaz s expirací) ani délka jeho platnosti.
- Chybí informace o zakládání/pozvání nového uživatele (na této stránce není žádné tlačítko Přidat uživatele).

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → tab **Uživatelé** → `Výpis uživatelů` (řádky se jménem/e-mailem/telefonem, štítky Administrátor / Odkaz vypršel / Čeká se na potvrzení emailu, chevron).
- `Výpis uživatelů` → klik řádek → `Modal Detail uživatele` (kontakt, registrace, stav, Práva s ✔/✘, tlačítko Deaktivovat/Aktivovat).
- Větev `Aktivní / Čeká / Odkaz vypršel` → `Deaktivovat` → `Modal Deaktivace – potvrzení` → (checkbox) → `Deaktivovat` →
  - bez nabídek → `Modal Hotovo: Tento uživatel byl deaktivován`;
  - s nabídkami → `Modal K uživateli existují nabídky` (radio náhradní uživatel) → `Pokračovat` → `Modal Potvrzení přiřazení` (původní → nový) → checkbox → `Deaktivovat` → `Modal Hotovo: …a jeho nabídky byly přiřazeny jinému uživateli`.
- Větev `Neaktivní` → `Aktivovat` → `Modal Aktivace – potvrzení` → `Aktivovat` → `Modal Hotovo: Tento uživatel byl aktivován`.
- Větev `role Administrátor` → v detailu chybí tlačítko pro změnu stavu.
- `Modal` → `Zrušit` / X → zpět bez změny.

## Tooling potřeba v Atrium
- Seznam řádků s avatar/štítkem role, chevronem a stavy (barevné badge + ikony).
- Detail modal s polem ikona–label–hodnota, stavovým štítkem, akčním tlačítkem a odsazeným seznamem oprávnění (✔/✘).
- Vícekrokový dialog deaktivace (potvrzení s checkboxem blokujícím submit; radio výběr náhradníka; potvrzení přiřazení; výsledkový modal s fajfkou a Ok).
- Vazby na knihu Možnosti inzerenta / Detail inzerenta – Stavy.
