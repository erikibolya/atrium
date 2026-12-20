# Návratová stránka po přihlášení na soc. sítě a registraci

- **ID:** `business/specialni-stavy/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci
- **Důvěryhodnost:** střední — jde o AI-generovanou screen-spec z PDF s 3 Balsamiq wireframy; obrázky ukazují tři varianty, ale stránka sama přiznává otevřené otázky (kdy která varianta nastane) a text component listu (Menu) nesedí na wireframy.

## Shrnutí
Potvrzovací a rozcestníková obrazovka po přihlášení (zejména přes sociální sítě) a po registraci na portálu ActiJobs. Zobrazuje potvrzení úspěšného přihlášení/registrace (ikona ✓ v kruhu) a nabízí uživateli další navigační kroky podle kontextu předchozí akce: návrat k nedokončené odpovědi, detail nabídky, výpis nabídek nebo poslední hledání. Na obrázku 1 je místo tlačítek loader (načítací spinner).

## Aktéři a oprávnění
- **Přihlášený uchazeč** (`frantisek.navak` v hlavičce) – uživatel po přihlášení/registraci, který může pokračovat na odpověď/nabídku/výpis/hledání.
- V kontextu registrace se zobrazuje potvrzení „Registrace proběhla úspěšně“ (v Balsamiq textu; ve wireframech není vidět).
- Nepřihlášený uživatel tuto obrazovku nevidí (jde o post-auth stav); wireframy ale v hlavičce už ukazují přihlášeného uživatele `frantisek.navak`, i když zobrazují „Byli jste úspěšně přihlášení“.

## Obrazovky a stavy
Všechny tři wireframy sdílí stejný rámec (Balsamiq „A Web Page“ s browser chrome, adresou `http://www.actijobs.cz`, zpět/vpřed/refresh a hamburger):
- **Hlavička:** vlevo logo ActiJobs (kopulovitá ikona + text), vpravo ohraničený blok s ikonou uživatele, jménem `frantisek.navak` a burger ikonou (bez ikony „Odhlásit“ apod.).
- **Bílá hlavní karta** na světle šedém pozadí, centrovaný obsah: světle teal kruh s teal ✓, tučný nadpis `Byli jste úspěšně přihlášení`.
- **Pod kartou / dole:** odkaz s modrou Facebook ikonou `Stan se naším fanouškem`.
- **Patička (oddělená linkou):** řada odkazů – teal vyplněné tlačítko `Pro firmy`, dále `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; pod tím `Copyright © 2015 ActiUnit s.r.o.` a logo `ActiUnit`.

### Stav 1 – loading / success (VfEpage-001.jpg)
- Karta obsahuje: ✓ kruh, nadpis `Byli jste úspěšně přihlášení` a pod ním **teal načítací spinner (kroužek)**. Žádná tlačítka.
- Stav odpovídá kombinaci `success` + `loading` (přechodný stav před zobrazením voleb).

### Stav 2 – návrat k nedokončené odpovědi (iuxpage-002.jpg)
- Karta: ✓ kruh, nadpis `Byli jste úspěšně přihlášení`, šedý podtitul `Vraťte se k nedokončené odpovědi` a teal tlačítko `Přejít na odpověď` (centrovaně uvnitř karty).

### Stav 3 – rozcestí dalších kroků (bWEpage-003.jpg)
- Uvnitř karty: ✓ kruh, nadpis `Byli jste úspěšně přihlášení` a teal tlačítko `Přejít na detail nabídky`.
- **Pod kartou** (mimo bílou kartu, na šedém pozadí, centrovaně): dvě teal tlačítka pod sebou `Přejít na výpis nabídek` a `Přejít na poslední hledání`.

### Stavy dle textu (Balsamiq / AI spec, bez vlastního wireframu)
- `success`, `loading`, `redirect-options` (seznam stavů v sekci Stavy).
- Textová varianta s `Registrace proběhla úspěšně` (místo „Byli jste úspěšně přihlášení“) a tlačítkem `Přihlásit se` (uvedeno v Balsamiq textu stránky 3, ale na žádném obrázku není).

## Uživatelský průběh (kroky)
1. Uživatel se přihlásí (např. přes sociální síť) nebo dokončí registraci → systém ho přesměruje na tuto návratovou stránku → zobrazí se potvrzení `Byli jste úspěšně přihlášení` (resp. `Registrace proběhla úspěšně`).
2. **Přechodný stav:** ihned po potvrzení se zobrazí loader (spinner) – obrazovka 1 – pravděpodobně po dobu načítání kontextu/redirectu.
3. **Větev A – existuje nedokončená odpověď:** zobrazí se podtitul `Vraťte se k nedokončené odpovědi` a tlačítko `Přejít na odpověď` → klik → návrat k rozpracované odpovědi (obrazovka 2).
4. **Větev B – kontext nabídky/hledání:** zobrazí se tlačítko `Přejít na detail nabídky` v kartě; pod kartou `Přejít na výpis nabídek` a `Přejít na poslední hledání` → klik vede na detail nabídky / výpis nabídek / poslední hledání (obrazovka 3).
5. **Registrační varianta:** po registraci se zobrazí potvrzení `Registrace proběhla úspěšně` (text, bez wireframu) a volba `Přihlásit se` (Balsamiq text stránky 3; na wireframu není).
6. Větev bez existující nedokončené odpovědi, chybové stavy přihlášení/registrace nejsou definovány (viz Otevřené otázky).

## Formuláře, pole a tabulky
- Žádné formuláře ani pole.
- Tlačítka (primární akce, teal, bílý text):
  - `Přejít na odpověď` (stav 2),
  - `Přejít na detail nabídky` (stav 3, uvnitř karty),
  - `Přejít na výpis nabídek` (stav 3, pod kartou),
  - `Přejít na poslední hledání` (stav 3, pod kartou),
  - `Přihlásit se` (uvedeno jen v Balsamiq textu, na wireframu není).
- Komponenty dle AI spec: Title, Paragraph, Icons (✓ v kruhu), Button, Loader, AuLayout (hlavička/obsah/patička), Menu, Text.

## Pravidla a validace
- Po úspěšném přihlášení se zobrazí potvrzení a nabídka dalších kroků.
- Po registraci se zobrazí potvrzení `Registrace proběhla úspěšně`.
- Pokud existuje nedokončená odpověď, zobrazí se tlačítko pro návrat k ní (`Přejít na odpověď`).
- Nabízí se navigace na detail nabídky, výpis nabídek a poslední hledání.
- Varianty se liší podle kontextu předchozí akce uživatele.
- Přesná pravidla, kdy nastane která varianta (obr. 1 vs 2 vs 3), nejsou specifikována.

## Navigace a vazby
- `Přejít na odpověď` → nedokončená odpověď (odpověď na nabídku; viz modul Odpovědi).
- `Přejít na detail nabídky` → detail konkrétní nabídky práce.
- `Přejít na výpis nabídek` → výpis/seznam nabídek práce.
- `Přejít na poslední hledání` → výsledky posledního hledání.
- `Přihlásit se` (Balsamiq text) → přihlášení.
- Hlavička: uživatelský blok `frantisek.navak` + burger menu.
- Patička: `Pro firmy` (button), `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; `Stan se naším fanouškem` (Facebook).
- Patička copyright `Copyright © 2015 ActiUnit s.r.o.`, logo `ActiUnit`.

## Data a entity
- **Uživatel/uchazeč:** `frantisek.navak` (zobrazený v hlavičce).
- **Nedokončená odpověď** (rozpracovaná odpověď na nabídku) – existence rozhoduje o variantě 2.
- **Nabídka práce** (detail), **výpis nabídek**, **poslední hledání** (kontext předchozí akce).
- **Stav obrazovky:** `success`, `loading`, `redirect-options`.

## Obrázky (co na nich skutečně je)
- **1. Stránka 1** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/VfEpage-001.jpg`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/VfEpage-001.jpg
  - Balsamiq wireframe v browser chrome (`A Web Page`, `http://www.actijobs.cz`); hlavička logo + `frantisek.navak` + burger; karta s ✓ kruhem, `Byli jste úspěšně přihlášení` a teal spinnerem; `Stan se naším fanouškem` s Facebook ikonou; patička s `Pro firmy` (teal) a odkazy, copyright a ActiUnit logo.
  - **Potvrzuje text** (loader na obr. 1, potvrzovací nadpis, layout).
  - **Rozchází se:** text component list uvádí „Menu (75%) — Horní navigace s položkami Přihlášení, Registrace, Pro firmy a burger menu“ → v hlavičce wireframu jsou jen uživatel `frantisek.navak` + burger; `Pro firmy`, `Přihlášení`, `Registrace` jsou až v patičce. Text píše „Byli jste úspěšně přihlášení“ (sedí s obrázkem; drobný rozdíl v diakritice „přihlášení“ vs. dřívější „přihlášeni“ v některých textových variantách).
- **2. Stránka 2** — `local`: `.../2026-11/iuxpage-002.jpg`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/iuxpage-002.jpg
  - Stejný rámec; karta navíc obsahuje šedý podtitul `Vraťte se k nedokončené odpovědi` a teal tlačítko `Přejít na odpověď`.
  - **Potvrzuje text** (větev nedokončené odpovědi).
  - Rozchází se Balsamiq text „Přejit na odpověď“ (bez diakritiky) vs. obrázek `Přejít na odpověď`.
- **3. Stránka 3** — `local`: `.../2026-11/bWEpage-003.jpg`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/bWEpage-003.jpg
  - Stejný rámec; uvnitř karty tlačítko `Přejít na detail nabídky`; pod kartou dvě teal tlačítka `Přejít na výpis nabídek` a `Přejít na poslední hledání`.
  - **Potvrzuje text** (navigace na detail/výpis/poslední hledání).
  - **Rozchází se:** Balsamiq texty obsahují `Registrace proběhla úspěšně` a `Přihlásit se`, ale na wireframu 3 ani na ostatních nejsou (zobrazují jen `Byli jste úspěšně přihlášení`). Dále text uvádí tlačítko `Přihlásit se` (Balsamiq str. 3), které na obrázku chybí.
- **Contact sheet:** `.../contact-sheets/business/specialni-stavy/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci-contact.jpg` — 3 wireframy vedle sebe, čitelný, potvrzuje výše uvedené.

## Rozpory a otevřené otázky
- **Kdy která varianta nastane** – stránka sama uvádí „Není jasné, kdy přesně se zobrazí která varianta (obr. 1 vs 2 vs 3)“.
- **Chybové stavy přihlášení/registrace** nejsou specifikovány.
- **Loader**: není zřejmé, zda je jen přechodný stav před zobrazením tlačítek (stránka to uvádí jako otevřenou otázku).
- **Chování při neexistující nedokončené odpovědi** není definováno.
- **Menu v hlavičce:** AI spec popisuje horní navigaci s `Přihlášení`, `Registrace`, `Pro firmy` + burger; wireframy mají v hlavičce jen uživatele + burger a uvedené odkazy jsou v patičce.
- **Text `Registrace proběhla úspěšně`** je v Balsamiq textech, ale na žádném ze 3 wireframů není; rovněž `Přihlásit se` není na obrázku.
- Hlavička ukazuje přihlášeného uživatele (`frantisek.navak`) současně s textem „Byli jste úspěšně přihlášení“ – designová zkratka (stav po přihlášení).
- Balsamiq text uvádí „Stan se naším fanouškem“ bez diakritiky, wireframe `Stan` (screenshot bez „ň“); web používá `Staň` (viz stránka Registrační odkaz).
- Adresa v browser chrome `http://www.actijobs.cz` je zjevně wireframe placeholder.
- Datum copyrightu 2015 je starý vzorek.

## Poznámka pro krokovou vizualizaci
- Vstup: `Přihlášení / registrace dokončeno` → `Návratová stránka (success)`.
- Po úvodním potvrzení přechodný uzel `Loading (spinner)` → podle kontextu:
  - `Kontext: nedokončená odpověď` → `Karta: Vraťte se k nedokončené odpovědi` + `Přejít na odpověď` → `Nedokončená odpověď`.
  - `Kontext: nabídka/hledání` → `Karta: Byli jste úspěšně přihlášení` + `Přejít na detail nabídky`; pod kartou `Přejít na výpis nabídek`, `Přejít na poslední hledání` → příslušné obrazovky.
- Varianta `Registrace` → potvrzení `Registrace proběhla úspěšně` (+ případně `Přihlásit se`) – dle Balsamiq textu, bez screenshotu.
- Boční odkazy: `Stan se naším fanouškem` (Facebook), patička (Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt).

## Tooling potřeba v Atrium
- Model přechodného loading stavu (spinner) a kontextových variant success obrazovky (podle „předchozí akce“ – nedokončená odpověď / nabídka / hledání).
- Karty a tlačítka s odkazy na různé cíle (odpověď, detail nabídky, výpis nabídek, poslední hledání), včetně tlačítek mimo hlavní kartu.
- Wireframe/PDF import s označením, že jde o Balsamiq návrh (rozdíly v diakritice a nepřítomné prvky oproti textu) a evidence otevřených otázek.
