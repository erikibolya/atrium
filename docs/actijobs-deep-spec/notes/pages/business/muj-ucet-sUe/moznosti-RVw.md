# Možnosti

- **ID:** `business/muj-ucet-sUe/moznosti-RVw`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-RVw
- **Důvěryhodnost:** střední — text pokrývá všechny větve a 20 screenshotů je čitelných, ale obr. 4 je chybný (ukazuje jiný modal „Kde hledám práci“ místo potvrzení úpravy základních údajů), v textech tlačítek/hlášek jsou rozdíly proti stránkám Editace údajů uživatele a Práva uživatele a v obr. 12 vs 13 nesedí jméno uživatele.

## Shrnutí
Modální okno „Možnosti“ u uživatelského účtu (v Detailu uživatele) nabízí akce podle stavu uživatele: Upravit základní údaje, Upravit práva, Deaktivovat/Aktivovat uživatele, Smazat uživatele. Stránka dokumentuje varianty menu (aktivní/neaktivní uživatel) a všechny navazující toky včetně řešení nabídek uživatele (převod nabídek na náhradního uživatele) při deaktivaci a smazání.

## Aktéři a oprávnění
- Přihlášený **administrátor účtu** v ActiJobs Business → Můj účet (správa uživatelů účtu).
- Dle poznámky pro vývoj: uživatele nelze smazat ani deaktivovat, pokud by v systému nezůstal žádný administrátor účtu.
- Běžný uživatel bez správy účtu tyto akce nevidí.

## Obrazovky a stavy
1. **Menu Možnosti — aktivní uživatel** (obr. 1): malý bílý modální dialog na šedém pozadí, hlavička „Možnosti“ + teal kruhové X. Položky s ikonami vlevo, oddělené vodorovnými linkami: `Upravit základní údaje` (ikona průkazky), `Upravit práva` (ikona posuvníků), `Deaktivovat uživatele` (ikona vypínače), `Smazat uživatele` (ikona koše).
2. **Menu Možnosti — neaktivní uživatel** (obr. 2): místo `Deaktivovat uživatele` je položka `Aktivovat uživatele` (ikona vypínače); ostatní položky stejné (`Upravit základní údaje`, `Upravit práva`, `Smazat uživatele`).
3. **Úprava základních údajů — formulář** (obr. 3): modal „Úprava základních údajů“, pole `Jméno` (prázdné), `Příjmení` (prázdné), `Email` (`frantisek.omajda@seznam.cz`, šedě/read-only), `Telefon *` (vlajka + `+420`, `731 256 256`); patička `Zpět` / `Uložit`; teal X.
4. **Úprava základních údajů — potvrzení** (obr. 4): **CHYBNÝ OBRÁZEK** — místo potvrzení je zobrazen modal „Kde hledám práci“ / podtitulek „Hledání podle polohy“ s položkami `Kolín II` (Kolín, Středočeský kraj), `Kolín` (Středočeský kraj), `okres Kolín` (Středočeský kraj), `Středočeský Kraj` (Česká Republika), `Předchozí hledání podle vaší polohy` (ikona historie), `Zibohlavy` (Kolín, Středočeský kraj), `Plaňany` (Kolín, Středočeský kraj), tlačítko `Zpět` se zelenou šipkou. Tento modal nepatří k uživatelským účtům (veřejné hledání práce). Potvrzení úpravy základních údajů je doloženo na stránce Editace údajů uživatele (obr. 2).
5. **Úprava základních údajů — hotovo** (obr. 5): modal „Úprava základních údajů“, fajfka v kolečku, hlášení „Úprava základních údajů proběhla úspěšně“, tlačítko `Ok`.
6. **Úprava oprávnění — formulář** (obr. 6): modal „Úprava oprávnění“, checkboxy `Může utrácet ActiBony` (zaškrtnuto), `Může prohlížet historii objednávek`, odsazené `Může spravovat inzerce všech uživatelů`, `Může spravovat odpovědi všech uživatelů`, `Může zobrazovat odpovědi všech uživatelů`; patička `Zpět` / `Uložit`.
7. **Úprava oprávnění — potvrzení** (obr. 7): „Opravdu si přejete uložit úpravy oprávnění ?“, tlačítka `Zrušit` / `Uložit`.
8. **Úprava oprávnění — hotovo** (obr. 8): fajfka, „Úprava oprávnění byla uložena“, `Ok`.
9. **Deaktivace uživatele — výběr převodu nabídek** (obr. 9): modal „Deaktivace uživatele“; červený alert pruh s ikonou vykřičníku: nadpis `K uživateli existují nabídky`, text `Prosím vyberte náhradního uživatele ke kterému chcete stávající nabídky přiřadit.`; seznam uživatelů s radio tlačítky (nepředvybráno): `Vincent Šefík (administrátor)` — `vincent.sefik@dobrafirma.cz, +420 602 356 700`; `František Manažírek` — `františek.manazirek@dobrafirma.cz, +420 602 356 701`; `Norbert Makaví` — `františek.makavi@dobrafirma.cz, +420 602 356 702`; `Helmut Arbeit` — `helmut.arbeit@dobrafirma.cz, +420 602 356 703`. Patička `Zrušit` / `Pokračovat` (Pokračovat světle teal = neaktivní, dokud není vybráno).
10. **Deaktivace uživatele — potvrzení s nabídkami** (obr. 10): text „Opravdu si přejete deaktivovat tohoto uživatele, zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“, dole `Martina Tahavá`, fialová ikona dvojité šipky dolů, `Vincent Šefík (administrátor)`; patička `Zpět` / `Deaktivovat` (červené).
11. **Deaktivace uživatele — hotovo s nabídkami** (obr. 11): fajfka, „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“, `Martina Tahavá` → `Vincent Šefík (administrátor)`, `Ok`.
12. **Deaktivace uživatele — bez nabídek** (obr. 12): modal „Deaktivace uživatele“, text „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému ?“, jméno `Norbert Makaví`; patička `Zpět` / `Deaktivovat` (červené).
13. **Deaktivace uživatele — hotovo bez nabídek** (obr. 13): fajfka, „Tento uživatel byl deaktivován“, `Martina Tahavá` (jméno neodpovídá obr. 12), `Ok`.
14. **Aktivace uživatele — potvrzení** (obr. 14): modal „Aktivace uživatele“, „Opravdu si přejete aktivovat tohoto uživatele ?“, `Martina Tahavá`; patička `Zrušit` / `Aktivovat` (teal).
15. **Aktivace uživatele — hotovo** (obr. 15): fajfka, „Tento uživatel byl aktivován“, `Martina Tahavá`, `Ok`.
16. **Smazání uživatele — výběr převodu nabídek** (obr. 16): modal `Smazání uživatele`; stejný červený alert `K uživateli existují nabídky` / `Prosím vyberte náhradního uživatele ke kterému chcete stávající nabídky přiřadit.`; stejný radio seznam čtyř uživatelů (nepředvybráno); patička `Zpět` / `Pokračovat` (neaktivní).
17. **Smazání uživatele — potvrzení s nabídkami** (obr. 17): „Opravdu si přejete smazat tohoto uživatele a přiřadit jeho nabídky jinému uživateli ?“, `Martina Tahavá` → `Vincent Šefík (administrátor)`; checkbox `Uvědomuji si že smazání uživatele je nevratná akce` (nezaškrtnuto); patička `Zpět` / `Smazat` (červené).
18. **Smazání uživatele — hotovo s nabídkami** (obr. 18): fajfka, „Tento uživatel byl smazán a jeho nabídky byly přiřazeny jinému uživateli“, `Martina Tahavá` → `Vincent Šefík (administrátor)`, tlačítko `Přejít na výpis`.
19. **Smazání uživatele — bez nabídek** (obr. 19): „Opravdu si přejete smazat tohoto uživatele ?“, `Martina Tahavá`, checkbox `Uvědomuji si že smazání uživatele je nevratná akce` (nezaškrtnuto), patička `Zpět` / `Smazat` (červené, vizuálně aktivní).
20. **Smazání uživatele — hotovo bez nabídek** (obr. 20): fajfka, „Tento uživatel byl smazán“, `Martina Tahavá`, tlačítko `Přejít na výpis`.

## Uživatelský průběh (kroky)
1. Správce účtu otevře Detail uživatele a otevře menu „Možnosti“ → vidí položky podle stavu uživatele (aktivní: Upravit základní údaje / Upravit práva / Deaktivovat uživatele / Smazat uživatele; neaktivní: místo deaktivace Aktivovat uživatele).
2. **Upravit základní údaje** → formulář Jméno/Příjmení/Email/Telefon → `Uložit` → potvrzení (není na této stránce korektně vyfoceno) → hlášení „Úprava základních údajů proběhla úspěšně“ + `Ok`.
3. **Upravit práva** → checkboxy práv → `Uložit` → potvrzení „Opravdu si přejete uložit úpravy oprávnění ?“ → hlášení „Úprava oprávnění byla uložena“ + `Ok`.
4. **Deaktivovat uživatele (s nabídkami)** → modal s červeným alertem „K uživateli existují nabídky“ a radio výběrem náhradního uživatele → vybrat náhradníka → `Pokračovat` → potvrzení „Opravdu si přejete deaktivovat tohoto uživatele, zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“ (původní → náhradník) → `Deaktivovat` → hlášení „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“ + `Ok`.
5. **Deaktivovat uživatele (bez nabídek)** → potvrzení „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému ?“ → `Deaktivovat` → hlášení „Tento uživatel byl deaktivován“ + `Ok`.
6. **Aktivovat uživatele** (neaktivní uživatel) → potvrzení „Opravdu si přejete aktivovat tohoto uživatele ?“ → `Aktivovat` → hlášení „Tento uživatel byl aktivován“ + `Ok`.
7. **Smazat uživatele (s nabídkami)** → alert „K uživateli existují nabídky“ + výběr náhradníka → `Pokračovat` → potvrzení „Opravdu si přejete smazat tohoto uživatele a přiřadit jeho nabídky jinému uživateli ?“ + zaškrtnout „Uvědomuji si že smazání uživatele je nevratná akce“ → `Smazat` → hlášení „Tento uživatel byl smazán a jeho nabídky byly přiřazeny jinému uživateli“ + `Přejít na výpis`.
8. **Smazat uživatele (bez nabídek)** → potvrzení „Opravdu si přejete smazat tohoto uživatele ?“ + povinné zaškrtnutí nevratnosti → `Smazat` → hlášení „Tento uživatel byl smazán“ + `Přejít na výpis`.
9. Větve Zrušit/Zpět/X → návrat o krok zpět nebo zavření modalu bez změny. Blokace: pokud by uživatel byl poslední administrátor účtu, deaktivace/smazání není povolena (text poznámky, bez screenshotu).

## Formuláře, pole a tabulky
- **Menu Možnosti**: akce `Upravit základní údaje`, `Upravit práva`, `Deaktivovat uživatele` / `Aktivovat uživatele`, `Smazat uživatele`.
- **Úprava základních údajů**: `Jméno` (text), `Příjmení` (text), `Email` (text, předvyplněný/read-only vzhled), `Telefon *` (select předvolby + číslo; povinné). Tlačítka `Zpět` / `Uložit`.
- **Úprava oprávnění**: 5 checkboxů (viz stránka Práva uživatele) s odsazením; tlačítka `Zpět` / `Uložit`; potvrzení `Zrušit` / `Uložit`.
- **Výběr převodu nabídek (deaktivace i smazání)**: radio seznam uživatelů (jméno + případně `(administrátor)`; e-mail, telefon malým šedým písmem); tlačítka `Zrušit`/`Zpět` + `Pokračovat`.
- **Potvrzení deaktivace/smazání**: text s otázkou, jméno původního uživatele, ikona dvojité šipky dolů (fialová), jméno náhradníka; u smazání checkbox `Uvědomuji si že smazání uživatele je nevratná akce`; tlačítka `Zpět` + `Deaktivovat`/`Smazat` (červená).
- **Aktivace**: `Zrušit` / `Aktivovat`.
- **Výsledkové modaly**: `Ok` (deaktivace/aktivace), `Přejít na výpis` (smazání).

## Pravidla a validace
- Nabídka akcí se řídí stavem uživatele: aktivní → `Deaktivovat uživatele`; neaktivní → `Aktivovat uživatele`.
- Pokud k uživateli existují nabídky, nelze ho deaktivovat/smazat bez výběru náhradního uživatele, na kterého se nabídky převedou/přiřadí; tlačítko `Pokračovat` je do výběru neaktivní.
- Smazání vyžaduje zaškrtnutí „Uvědomuji si že smazání uživatele je nevratná akce“ (text: povinné zaškrtnutí nevratnosti).
- Aktivace je možná jen u neaktivního uživatele; deaktivace jen u aktivního.
- Uživatele nelze smazat ani deaktivovat, pokud by v systému nezůstal žádný administrátor účtu.
- Deaktivace zamezí přihlášení uživatele do systému; smazání je nevratné a nabídky se připíšou jinému uživateli.

## Navigace a vazby
- Vstup: Detail uživatele → tlačítko/menu Možnosti.
- Související stránky: [Detail uživatele](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele), [Práva uživatele](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/prava-uzivatele), dále [Editace údajů uživatele](editace-udaju-uzivatele.md).
- Po smazání `Přejít na výpis` → výpis uživatelů účtu. Po `Ok` u deaktivace/aktivace návrat na Detail uživatele.

## Data a entity
- Uživatel účtu: jméno, příjmení, e-mail, telefon (předvolba + číslo), stav aktivní/neaktivní, role administrátor, oprávnění.
- Nabídky (inzeráty) vázané na uživatele — při deaktivaci/smazání se převádějí na zvoleného náhradního uživatele.
- Seznam ostatních uživatelů účtu pro výběr náhradníka (jméno, e-mail, telefon, role).

## Obrázky (co na nich skutečně je)
Všechny obrázky jsou v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/` s URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/<soubor>`:
1. **Možnosti – aktivní uživatel** (`gKoimage.png`) — menu Možnosti se 4 položkami včetně „Deaktivovat uživatele“. Potvrzuje text.
2. **Možnosti – neaktivní uživatel** (`ZmVimage.png`) — menu Možnosti s „Aktivovat uživatele“ místo deaktivace. Potvrzuje text.
3. **Úprava základních údajů** (`745image.png`) — formulář Jméno/Příjmení/Email/Telefon *, tlačítka „Zpět“ / „Uložit“. Potvrzuje text (text uvádí „Zpět / Uložit“).
4. **Úprava základních údajů – potvrzení** (`ucEimage.png`) — **ROZCHÁZÍ SE**: zobrazuje modal „Kde hledám práci“ (Hledání podle polohy, Kolín II, Kolín, okres Kolín, Středočeský Kraj, Předchozí hledání podle vaší polohy, Zibohlavy, Plaňany, Zpět) — nepotvrzení úpravy uživatele. Chybí tedy důkaz potvrzovacího dialogu této větve.
5. **Úprava základních údajů – hotovo** (`1ioimage.png`) — „Úprava základních údajů proběhla úspěšně“ + Ok. Potvrzuje text.
6. **Úprava oprávnění** (`lFEimage.png`) — checkboxy práv, tlačítka „Zpět“ / „Uložit“. Potvrzuje text (liší se jen tlačítko Zpět vs Zrušit na stránce Práva uživatele).
7. **Úprava oprávnění – potvrzení** (`eMhimage.png`) — „Opravdu si přejete uložit úpravy oprávnění ?“, Zrušit / Uložit. Potvrzuje text.
8. **Úprava oprávnění – hotovo** (`Sffimage.png`) — „Úprava oprávnění byla uložena“ + Ok. Potvrzuje text.
9. **Deaktivace – výběr převodu** (`jibimage.png`) — „Deaktivace uživatele“, červený alert „K uživateli existují nabídky“ + výzva, radio seznam 4 uživatelů, Zrušit / Pokračovat (neaktivní). Potvrzuje text.
10. **Deaktivace – potvrzení** (`F2Iimage.png`) — potvrzení „Opravdu si přejete deaktivovat tohoto uživatele, zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“ Martina Tahavá → Vincent Šefík, Zpět / Deaktivovat. Text uvádí odlišnou formulaci „…změnit mu přiřazení k nabídkám, aby mohl…?“.
11. **Deaktivace – hotovo** (`NY2image.png`) — „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“ + jména + Ok. Potvrzuje text.
12. **Deaktivace – bez nabídek** (`UJiimage.png`) — „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému ?“ Norbert Makaví, Zpět / Deaktivovat. Potvrzuje text.
13. **Deaktivace – hotovo bez nabídek** (`f6Cimage.png`) — „Tento uživatel byl deaktivován“ + **Martina Tahavá** (nekonzistentní se jménem Norbert Makaví v obr. 12) + Ok. Text potvrzuje hlášku, ne jméno.
14. **Aktivace – potvrzení** (`5dcimage.png`) — „Aktivace uživatele“, „Opravdu si přejete aktivovat tohoto uživatele ?“ Martina Tahavá, Zrušit / Aktivovat. Potvrzuje text.
15. **Aktivace – hotovo** (`ulmimage.png`) — „Tento uživatel byl aktivován“, Martina Tahavá, Ok. Potvrzuje text.
16. **Smazání – výběr převodu** (`2EJimage.png`) — „Smazání uživatele“, červený alert „K uživateli existují nabídky“ + výzva, radio seznam 4 uživatelů, Zpět / Pokračovat (neaktivní). Potvrzuje text.
17. **Smazání – potvrzení** (`C0fimage.png`) — „Opravdu si přejete smazat tohoto uživatele a přiřadit jeho nabídky jinému uživateli ?“ Martina Tahavá → Vincent Šefík (administrátor), checkbox „Uvědomuji si že smazání uživatele je nevratná akce“ (nezaškrtnuto), Zpět / Smazat. Text uvádí checkbox „Uvědomuji si, že smazání uživatele je nevratné!“ (odlišné znění).
18. **Smazání – hotovo** (`0Gdimage.png`) — „Tento uživatel byl smazán a jeho nabídky byly přiřazeny jinému uživateli“ + jména + „Přejít na výpis“. Potvrzuje text.
19. **Smazání – bez nabídek** (`Zwcimage.png`) — „Opravdu si přejete smazat tohoto uživatele ?“ Martina Tahavá, nezaškrtnutý checkbox nevratnosti, Zpět / Smazat (tlačítko vizuálně aktivní). Text potvrzuje znění, ale tvrdí povinné zaškrtnutí — není vidět disabled stav.
20. **Smazání – hotovo bez nabídek** (`Gynimage.png`) — „Tento uživatel byl smazán“ + Martina Tahavá + „Přejít na výpis“. Text uvádí jen hlášení, tlačítko „Přejít na výpis“ nezmiňuje.

## Rozpory a otevřené otázky
- **Obr. 4 je špatný obsah** (modal „Kde hledám práci“ místo potvrzení „Úprava základních údajů“) — potvrzení je doloženo jen na stránce Editace údajů uživatele.
- Neshoda tlačítek/hlášek mezi stránkami Možnosti vs Editace údajů uživatele: `Zpět/Uložit` vs `Zrušit/Uložit`, „Úprava základních údajů proběhla úspěšně“ vs „Základní údaje byly uloženy“, potvrzení „změny“ vs „úpravy“, „Zpět/Uložit“ vs „Zrušit/Uložit“ u práv.
- Text deaktivačního potvrzení s nabídkami („…změnit mu přiřazení k nabídkám, aby mohl…?“) je v rozporu se screenshotem („…zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“).
- Text checkboxu u smazání: „Uvědomuji si, že smazání uživatele je nevratné!“ vs screenshot „Uvědomuji si že smazání uživatele je nevratná akce“.
- Obr. 13 (deaktivace bez nabídek hotovo) ukazuje „Martina Tahavá“, ačkoli obr. 12 potvrzuje „Norbert Makaví“; jméno je pravděpodobně jen placeholdrem v mocku.
- Na obr. 19 je checkbox „Uvědomuji si…“ nezaškrtnutý, přesto tlačítko „Smazat“ nevypadá jako disabled (na rozdíl od obr. 1 ve Smazat firmu, kde je světle růžové). Není jasné, zda je validace opravdu vynucená na klientovi.
- Chybí screenshot chybového stavu „poslední administrátor“ (blokace deaktivace/smazání).
- Obr. 16–17 ukazují u výběru převodu tlačítko „Zpět“ a u deaktivace obr. 9 „Zrušit“ — drobná nekonzistence.

## Poznámka pro krokovou vizualizaci
- Uzly: `Detail uživatele` → `Možnosti (aktivní)` / `Možnosti (neaktivní)`.
- Větve z menu:
  - `Upravit základní údaje` → formulář → potvrzení → hotovo → Detail uživatele.
  - `Upravit práva` → formulář práv → potvrzení → hotovo → Detail uživatele.
  - `Deaktivovat uživatele` → [má nabídky?] Ano → `Výběr náhradníka` → `Potvrzení deaktivace s převodem` → `Hotovo s převodem` → Detail; Ne → `Potvrzení deaktivace bez nabídek` → `Hotovo bez nabídek` → Detail.
  - `Aktivovat uživatele` → potvrzení → hotovo → Detail.
  - `Smazat uživatele` → [má nabídky?] Ano → `Výběr náhradníka` → `Potvrzení smazání s převodem` (checkbox nevratnost) → `Hotovo` → `Přejít na výpis`; Ne → `Potvrzení smazání bez nabídek` (checkbox) → `Hotovo` → `Přejít na výpis`.
- Hrany `Zpět`/`Zrušit`/X vrací o úroveň zpět; blokace „poslední administrátor“ (chybový stav).

## Tooling potřeba v Atrium
- Modelace modalu s menu akcemi podmíněným stavem entity (aktivní/neaktivní) a vícestupňovým wizardem (výběr → potvrzení → success).
- Validace: povinný radio výběr náhradníka, povinný checkbox nevratnosti, blokace posledního administrátora.
- Převod vazeb (nabídky uživatele → náhradník) jako modelovaná operace.
- Evidence přesných textů dialogů a rozdílů mezi verzemi screenshotů.
