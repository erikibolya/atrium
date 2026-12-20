# Kontaktní údaje

- **ID:** `public/muj-ucet-oX5/kontaktni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/kontaktni-udaje
- **Důvěryhodnost:** střední–vysoká (dva screenshoty přesně odpovídají popsaným stavům; rozpor je v tom, že screenshot v editaci ukazuje editovatelný E-mail, zatímco text uvádí, že e-mail je vázaný na účet a změna patří do nastavení účtu)

## Shrnutí
Formulář s kontaktními údaji uchazeče (Jméno, Příjmení, E-mail, Telefon). Po prvním vyplnění v odpovědi na nabídku se údaje uloží a uchazeč si je zde může zobrazit a upravit, aby je nemusel zadávat znovu. Obrazovka má klidový (read-only) režim a režim úprav.

## Aktéři a oprávnění
- Přihlášený uchazeč (hlavička `frantisek.navak`). Může zobrazit své kontaktní údaje a kliknout na **Upravit**; po odemčení může přepsat údaje a uložit.
- Nepřihlášený přístup nemá (stránka je v sekci účtu); ochrana není popsána.
- E-mail je dle poznámky pro vývoj vázán na účet → jeho změna patří do nastavení účtu, ne na tuto obrazovku.
- Firma/admin se zde neobjevují.

## Obrazovky a stavy
### Stav 1 – Vyplněné údaje (read-only)
- **Dokazuje obrázek 1.**
- Hlavička: logo ActiJobs vlevo; vpravo chip s ikonou uživatele, jménem `frantisek.navak` a hamburger menu (svislý oddělovač).
- Breadcrumb: `ActiJobs · Kontaktní údaje` (bez „Můj účet“).
- Bílá karta na světle šedém pozadí, rozdělená na 2 sloupce:
  - **Levý panel** (světle šedý box): nadpis „Kontaktní údaje“, tečkovaný oddělovač, dva řádky se zelenou kruhovou fajfkou:
    - „Vyplněné kontaktní údaje budou propsány do odpovědi“
    - „Telefon je nepovinný údaj, nicméně je dobré ho vyplnit něco něco“ (zřejmě placeholder text v mockupu)
  - **Pravý sloupec – formulář**: labely tučně, hodnoty v obdélníkových inputech (read-only vzhled – světle šedé/velmi jemně orámované):
    - `Jméno` → `František`
    - `Příjmení` → `Novák`
    - `Email` → `frantisek.novak@seznam.cz`
    - `Telefon` → select s českou vlajkou (bez dropdown šipky v read-only) + `+420 745 745 745`
    - přes celou šířku sloupce bílý outlined button s ikonou tužky a textem **Upravit** (zelený text).
- Patička: zelené vyplněné tlačítko `Pro firmy`, dále odkazy `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Kontakt`; pod tím šedé ikony Facebook a Instagram; `Copyright © 2015 ActiUnit s.r.o.` (bez loga ActiUnit).

### Stav 2 – Úprava údajů (edit mode)
- **Dokazuje obrázek 2.**
- Stejná hlavička, breadcrumb, karta i levý info panel; změny v pravém sloupci:
  - Povinná pole mají modrou hvězdičku: `Jméno *`, `Příjmení *`, `Email *`. `Telefon` hvězdičku nemá (nepovinné).
  - Hodnoty jsou editovatelné: `František`, `Novák`, `Email` přepsán na `frantisek.omajda@seznam.cz`, telefonní select má viditelnou dropdown šipku `⌄` a číslo bez předvolby `745 745 745`.
  - Tlačítko **Uložit**: plná tyrkysová/teal výplň přes celou šířku sloupce, bílý tučný text.
- Patička stejná jako ve stavu 1.

## Uživatelský průběh (kroky)
1. Přihlášený uchazeč otevře **Kontaktní údaje** (z účtu) → systém zobrazí vyplněné údaje v read-only režimu (Jméno, Příjmení, Email, Telefon + tlačítko Upravit) → uživatel vidí své uložené kontaktní údaje (obr. 1).
2. Uchazeč klikne na **Upravit** → pole se odemknou (edit mode), u povinných polí se zobrazí modré `*` (Jméno, Příjmení, Email), telefon je nepovinný a získá select předvolby s vlajkou a dropdownem; tlačítko se změní na plné **Uložit** (obr. 2).
3. Uchazeč přepíše údaje (např. e-mail na `frantisek.omajda@seznam.cz`, telefon `745 745 745`).
4. Klik na **Uložit** → systém změnu uloží k profilu uchazeče → údaje se propíšou do budoucích odpovědí na nabídky (dle textu v levém panelu „Vyplněné kontaktní údaje budou propsány do odpovědi“).
   - Validace: povinná pole Jméno/Příjmení/Email nemohou zůstat prázdná (hvězdička); přesná chybová hláška není na stránce ani na screenshotu.
5. Poznámka: změna e-mailu je dle textu vázaná na účet a patří do **Změna e-mailu** / nastavení účtu, ne sem (rozpor s editovatelným polem Email na obr. 2).

## Formuláře, pole a tabulky
Formulář „Kontaktní údaje“ (pravý sloupec karty):
| Pole | Label | Povinné | Typ / chování | Příklad (read-only) | Příklad (edit) |
|---|---|---|---|---|---|
| Jméno | `Jméno` / `Jméno *` | ano (v editu `*`) | textový input | `František` | `František` |
| Příjmení | `Příjmení` / `Příjmení *` | ano | textový input | `Novák` | `Novák` |
| E-mail | `Email` / `Email *` | ano (ale viz rozpor) | e-mailový input | `frantisek.novak@seznam.cz` | `frantisek.omajda@seznam.cz` |
| Telefon | `Telefon` | ne (bez `*`, text: nepovinný) | select předvolby s vlajkou + číslo | vlajka CZ, `+420 745 745 745`, bez šipky | vlajka CZ se šipkou `⌄`, `745 745 745` |

- Akční tlačítka: `Upravit` (outlined, ikona tužky) v read-only; `Uložit` (plné teal) v editaci.
- Levý informační panel: nadpis „Kontaktní údaje“ + 2 nápovědné body se zelenou fajfkou.

## Pravidla a validace
- Po prvním vyplnění kontaktních údajů v odpovědi se kontaktní informace uloží; tato stránka je místo pro jejich pozdější úpravu (bez opakovaného zadávání).
- Vyplněné kontaktní údaje se propisují do odpovědi.
- Telefon je nepovinný údaj (nicméně doporučený).
- Povinná pole v editaci: Jméno, Příjmení, Email (označeno `*`).
- E-mail je vázán na účet; změna e-mailu patří do nastavení účtu (poznámka pro vývoj) – koliduje s editovatelným polem Email ve screenshotu.
- Změna se ukládá k profilu uchazeče (trvalá persistence).

## Navigace a vazby
- Breadcrumb `ActiJobs` → portál.
- Levý panel s tipy; odkaz v textu stránky na **Modul – Kontaktní údaje v odpovědi** (`shelf/odpoved/page/modul-kontaktni-udaje`) a **Změna e-mailu** (`public/muj-ucet-oX5/page/zmena-emailu`).
- Hlavička: uživatelský chip + hamburger menu (navigace účtu).
- Patička: `Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Kontakt`, sociální sítě Facebook/Instagram.
- Přístup z dashboardu účtu (dlaždice `Kontaktní údaje`).

## Data a entity
- **Uchazeč / profil**: Jméno, Příjmení, Email, Telefon (předvolba země + číslo), vazba e-mailu na uživatelský účet.
- **Odpověď na nabídku**: do ní se kontaktní údaje propisují.
- **Uživatelský účet**: vlastní e-mail (změna řešena jinde – Změna e-mailu).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — alt „Kontaktní údaje – vyplněné“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/2e0bc5a08e6fd1063b063724-crop.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/2e0bc5a08e6fd1063b063724-crop.png
  - Zobrazuje: hlavičku ActiJobs / `frantisek.navak` + hamburger; breadcrumb `ActiJobs · Kontaktní údaje`; kartu se dvěma sloupci – vlevo šedý panel „Kontaktní údaje“ s tečkovaným oddělovačem a dvěma zelenými fajfkami (texty výše), vpravo read-only pole Jméno=`František`, Příjmení=`Novák`, Email=`frantisek.novak@seznam.cz`, Telefon=s vlajkou CZ `+420 745 745 745`, tlačítko s tužkou `Upravit`; patičku s `Pro firmy` (teal), `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Kontakt`, ikony FB/IG, Copyright © 2015 ActiUnit s.r.o.
  - Potvrzuje text (pole Jméno, Příjmení, E-mail, Telefon + odkaz/tlačítko Upravit, vyplněné údaje).
- **Obrázek 2 — alt „Kontaktní údaje – úprava“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/9d4db4f4942b9264bbff7417-crop.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/9d4db4f4942b9264bbff7417-crop.png
  - Zobrazuje: stejnou obrazovku v editaci – labely `Jméno *`, `Příjmení *`, `Email *`, `Telefon`; hodnoty editovatelné, Email změněn na `frantisek.omajda@seznam.cz`, telefon s dropdown šipkou a číslem `745 745 745`; plné teal tlačítko `Uložit`; stejná patička.
  - Potvrzuje text (klik na Upravit odemkne pole, údaje lze přepsat). **Rozchází se** s poznámkou, že e-mail je vázaný na účet a nemá se měnit zde – na screenshotu je Email editovatelný s hvězdičkou.

## Rozpory a otevřené otázky
- **Editovatelný E-mail v editaci (obr. 2) vs. text „e-mail je vázaný na účet – změna e-mailu patří do nastavení účtu, ne sem“.** Které chování je platné, není rozhodnuté.
- Placeholder text v levém panelu „…je dobré ho vyplnit něco něco“ je zjevně mockupový zástupný text.
- Breadcrumb je `ActiJobs · Kontaktní údaje` (bez `Můj účet`), zatímco dashboard tuto dlaždici řadí pod Můj účet.
- Není popsána validace (formát e-mailu, telefonu), chybové hlášky, chování při neuložení ani stav prázdných údajů (první vyplnění).
- Není jasné, zda po `Uložit` se rovnou přepne zpět do read-only stavu (implikováno, ale screenshot to neukazuje).
- Patička se liší od screenshotů Zprávy (starší varianta s logem ActiUnit) → různé verze UI v knize.

## Poznámka pro krokovou vizualizaci
- Uzly: `Kontaktní údaje – vyplněné (read-only)` → klik `Upravit` → `Kontaktní údaje – úprava (edit mode)` → klik `Uložit` → zpět `Kontaktní údaje – vyplněné` (s novými hodnotami).
- Alternativní hrana (rozpor): `Editace Emailu` → přesměrovat na `Změna e-mailu / Nastavení účtu` místo uložení zde.
- Validační větve: prázdné `Jméno *` / `Příjmení *` / `Email *` → chyba validace (konkrétní hláška TBD), zůstat v edit mode.
- Vstupní hrana: `Můj účet (dashboard) → dlaždice Kontaktní údaje → Kontaktní údaje`.
- Výstupní hrana: `Kontaktní údaje → odpověď na nabídku (propsání údajů)`.

## Tooling potřeba v Atrium
- Podpora obrazovky se dvěma režimy (view/edit) téhož formuláře, včetně povinných polí (`*`), read-only vzhledu inputů a přepínání tlačítek Upravit/Uložit.
- Model pole Telefon jako select předvolby (vlajka + předvolba + číslo) s read-only/edit variantou.
- Evidence byznys pravidla „e-mail vázaný na účet“ jako konfliktu/otevřené otázky navázané na pole.
- Persistence profilu uchazeče a vazba na odpovědi (propisování kontaktních údajů).
