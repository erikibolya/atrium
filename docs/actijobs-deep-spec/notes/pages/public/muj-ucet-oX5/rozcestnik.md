# Rozcestník (Můj účet)

- **ID:** `public/muj-ucet-oX5/rozcestnik`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik
- **Důvěryhodnost:** střední — screenshot je konkrétní a čitelný, ale text neúplně vypočítává položky (chybí „Uložené nabídky“ a „Pracovní profil“), mluví o „mřížce dlaždic“ místo svislého seznamu a screenshot má u „Pracovního profilu“ rozbitý text (`??????`).

## Shrnutí
Hlavní rozcestník funkcí portálu pro přihlášeného uchazeče („Můj účet“) — rychlé odkazy na historii odpovědí, poslední hledání, naposledy zhlédnuté nabídky, ActiAgenta, uložené nabídky, pracovní profil, kontaktní údaje a nastavení účtu, plus tlačítko „Odhlásit se“.

## Aktéři a oprávnění
- Přihlášený uchazeč (`frantisek.navak` v hlavičce) — vidí celý přehled svého účtu a může se odhlásit.
- Nepřihlášený uživatel se na tuto stránku nedostane (na rozdíl od empty stavu „Naposledy zobrazené nabídky“, kde je v hlavičce „Přihlášení / Registrace“).

## Obrazovky a stavy
- **Rozcestník účtu uchazeče** (důkaz: obrázek 1 `491221ada343072884ac7a8d-crop.png`):
  - Header: vlevo logo „ActiJobs“ (tealový kruh s horizontem), vpravo ohraničený uživatelský blok s ikonou osoby, textem „frantisek.navak“ a hamburger menu (svislá čára mezi jménem a menu).
  - Breadcrumb: „ActiJobs - Můj účet“ („Můj účet“ tučně).
  - Bílá karta se svislým seznamem řádků oddělených linkami; každý řádek má vlevo šedou ikonu v rámečku, teal tučný název, šedý podtitulek, případně počítadlo/badge vpravo a teal šipku „>“:
    1. „Historie odpovědí“ — „Vaše odpovědi na nabídky práce“ (ikona bubliny).
    2. „Poslední hledání“ — „Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč“; vpravo „125 nabídek“ + „>“.
    3. „Naposledy shlédnuté nabídky“ — „Nabídky které jste v nedávné době zobrazili“; vpravo „25 nabídek“ + „>“.
    4. „ActiAgent“ — „Máte 3 uložené agenty“; vpravo magentový/berry badge „5 nových nabídek“.
    5. „Uložené nabídky“ — „To nejlepší z vašeho výběru“; vpravo „25 nabídek“ + „>“.
    6. „Pracovní profil“ — název oranžově (oproti teal ostatním); podtitulek je rozbitý: „?????? ?????? ??? ? ?????????“; vpravo oranžová šipka „>“ (bez počítadla).
    7. „Kontaktní údaje“ — „Jméno, Příjmení, Email, Telefon“; vpravo „>“.
    8. „Nastavení Účtu“ — „Změna hesla, Změna emailu, Souhlasy, Zrušení účtu“; vpravo „>“.
  - Pod řádky uvnitř karty uprostřed ohraničené bílé tlačítko s ikonou napájení „Odhlásit se“ (teal text).
  - Dole odkaz „Stan se naším fanouškem“ s FB ikonou; patička: „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“; logo „ActiUnit“.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel klikne na uživatelské menu / „Můj účet“ → systém zobrazí rozcestník s dlaždicemi/seznamem funkcí a počty nabídek.
2. Uživatel klikne na „Historie odpovědí“ → přejde na stránku Historie odpovědí.
3. Uživatel klikne na „Poslední hledání“ → systém přesměruje na výpis hledání s předvyplněnými filtry posledního hledání (zobrazený souhrn: „Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč“, 125 nabídek).
4. Uživatel klikne na „Naposledy shlédnuté nabídky“ → přejde na Naposledy zobrazené nabídky (25 nabídek).
5. Uživatel klikne na „ActiAgent“ → přejde na seznam ActiAgentů („Máte 3 uložené agenty“, badge „5 nových nabídek“).
6. Uživatel klikne na „Uložené nabídky“ → přejde na uložené nabídky (25 nabídek).
7. Uživatel klikne na „Pracovní profil“ → přejde na pracovní profil.
8. Uživatel klikne na „Kontaktní údaje“ → přejde na kontaktní údaje.
9. Uživatel klikne na „Nastavení Účtu“ → přejde na Nastavení účtu (Změna hesla, Změna emailu, Souhlasy, Zrušení účtu).
10. Uživatel klikne na „Odhlásit se“ → systém uživatele odhlásí (kam přesměruje, není na stránce doloženo).

## Formuláře, pole a tabulky
- Nejde o formulář, ale o navigační seznam řádků:
  - Název (teal; „Pracovní profil“ oranžově) | podtitulek | případné počítadlo „X nabídek“ / badge „5 nových nabídek“ | chevron „>“.
- Akce: „Odhlásit se“ (tlačítko s ikonou napájení).

## Pravidla a validace
- „Poslední hledání“ předvyplní filtry posledního hledání do výpisu hledání.
- Počty nabídek jsou dynamické (125 / 25 / 25; 3 uložení agenti; 5 nových nabídek).
- Žádná validace na této stránce.

## Navigace a vazby
- Na: `historie-odpovedi`, výpis hledání s filtry posledního hledání, `naposledy-zobrazene-nabidky`, `vypis` (Seznam ActiAgentů), Uložené nabídky, Pracovní profil, `kontaktni-udaje`, `rozcestnik-E4a` (Nastavení účtu).
- Odhlášení → login/veřejná část (není doloženo).
- Patička: Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt, FB.

## Data a entity
- Uživatel (`frantisek.navak`), odpovědi uchazeče, poslední hledání (profese, lokalita, úvazek, mzda, počet nabídek), historie zobrazených nabídek (25), ActiAgenti (3, 5 nových nabídek), uložené nabídky (25), pracovní profil, kontaktní údaje (Jméno, Příjmení, Email, Telefon), nastavení účtu (heslo, e-mail, souhlasy, zrušení účtu).

## Obrázky (co na nich skutečně je)
1. **Rozcestník účtu uchazeče** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/491221ada343072884ac7a8d-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/491221ada343072884ac7a8d-crop.png
   - Svislý seznam 8 řádků (Historie odpovědí, Poslední hledání 125 nabídek, Naposledy shlédnuté nabídky 25 nabídek, ActiAgent 3 uložené agenty + badge 5 nových nabídek, Uložené nabídky 25 nabídek, Pracovní profil oranžově s rozbitým podtitulkem, Kontaktní údaje, Nastavení Účtu) a tlačítko „Odhlásit se“, patička s copyrightem 2015.
   - **Rozchází se s textem**: text uvádí jen 6 funkcí (chybí „Uložené nabídky“ a „Pracovní profil“), mluví o „mřížce dlaždic“ (screenshot je svislý seznam) a nepopisuje počítadla/badge ani oranžové zvýraznění „Pracovního profilu“.

## Rozpory a otevřené otázky
- **Chybějící položky v textu**: screenshot má navíc „Uložené nabídky“ a „Pracovní profil“; text je neuvádí.
- **Grid vs. list**: text „mřížka dlaždic“ vs. screenshot svislý seznam řádků.
- **Rozbitý text** u „Pracovního profilu“ (`?????? ?????? ??? ? ?????????`) a oranžové zvýraznění — není jasné, zda jde o chybu kódování, stav (nevyplněný profil), nebo novou/upozorněnou položku.
- **Nastavení Účtu podtitulek** na screenshotu: „Změna hesla, Změna emailu, Souhlasy, Zrušení účtu“ — zmiňuje „Souhlasy“, které v podstránce Nastavení účtu (`rozcestnik-E4a`) nejsou; tam je místo toho „Správa zařízení“ a „Notifikace“.
- Není doloženo, kam vede „Odhlásit se“ a „Uložené nabídky“ ani existence stránek `kontaktni-udaje` a `vypis` (jen odkazy).

## Poznámka pro krokovou vizualizaci
- Uzly: `Můj účet (Rozcestník)` → větve:
  - `Historie odpovědí` → `Historie odpovědí`
  - `Poslední hledání (125 nabídek)` → `Výpis hledání (předvyplněné filtry)`
  - `Naposledy shlédnuté nabídky (25)` → `Naposledy zobrazené nabídky`
  - `ActiAgent (3 agenti, 5 nových)` → `Seznam ActiAgentů`
  - `Uložené nabídky (25)` → `Uložené nabídky`
  - `Pracovní profil` → `Pracovní profil`
  - `Kontaktní údaje` → `Kontaktní údaje`
  - `Nastavení Účtu` → `Nastavení účtu`
  - `Odhlásit se` → `Odhlášení` → `Login/veřejná část`
- Badge „5 nových nabídek“ jako stavový indikátor na hraně k ActiAgentovi.

## Tooling potřeba v Atrium
- Seznam navigačních karet s ikonami, podtitulky, dynamickými počítadly a stavovými badge (berry), zvýrazněná položka (oranžová) + vysvětlení stavu, tlačítko odhlášení, breadcrumb a hlavička s uživatelským menu.
