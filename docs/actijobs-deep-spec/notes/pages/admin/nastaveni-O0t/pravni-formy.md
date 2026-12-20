# Právní formy

- **ID:** `admin/nastaveni-O0t/pravni-formy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/pravni-formy
- **Důvěryhodnost:** vysoká – 14 screenshotů pokrývá výpis, prázdný stav, menu položky, přidání, úpravu i smazání (formuláře, potvrzení, výsledky); text sedí včetně známých překlepů.

## Shrnutí
Číselník právních forem v `Nastavení → Datové zdroje → Firmy → Právní formy`, otevíraný z rozcestníku Datové zdroje kliknutím na kartu Právní formy. Výpis je filtrovaný podle země (ukázka Česká Republika), položka má číslo a název; kliknutím na řádek se otevře menu `Právní forma` s akcemi Upravit a Smazat. Přidání i úprava jsou vícekrokové (formulář → potvrzení → výsledek), smazání vyžaduje zaškrtnutí potvrzovacího pole.

## Aktéři a oprávnění
- Přihlášený admin v `Nastavení → Datové zdroje` (breadcrumb `Nastavení · Datové zdroje · Právní forma`).
- Může: přepnout zemi, přidat právní formu, upravit ji, smazat ji (po zaškrtnutí potvrzení). Oprávnění blíže nespecifikována. Levé menu obsahuje `Učetnictví` (bez diakritiky) a `Promo kódy`.

## Obrazovky a stavy
**Admin shell (obr. 1, 2):** topbar vlevo `Logo napis` (teal), vpravo `Oznámení`, `Odhlášení`; levé menu Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, aktivní `Nastavení` (teal pruh, bílý text). Breadcrumb `Nastavení · Datové zdroje · Právní forma` (Nastavení a Datové zdroje teal, Právní forma tučně).

**Stav A – Výpis vyplněné položky (obr. 1 `inzr-pravni-formy-vypis.png`):**
- Bílá karta: nahoře řádek přepínače země – česká vlajka + `Česká Republika` + chevron dolů.
- Řádky oddělené linkou: číslo teal tučně (`100.`, `101.`, `102.`, `104.`), pod ním šedě název; vpravo teal chevron `>`:
  - `100.` Podnikající osoba tuzemská
  - `101.` Fyzická osoba podnikající dle živnostenského zákona
  - `102.` Fyzická osoba podnikající dle živnostenského zákona zapsaná v obchodním rejstříku
  - `104.` Samostatně hospodařící rolník zapsaný v obchodním rejstříku
- Pod kartou (mimo ni, dole uprostřed stránky) teal tlačítko `+ Přidat položku`.

**Stav B – Prázdný stav (obr. 2 `inzr-pravni-formy-vypis-default.png`):**
- Stejná karta se zemí `Česká Republika`; místo řádků uprostřed šedý text `Zatím zde není žádná právní forma`.
- Dole pod kartou teal `+ Přidat položku`.

**Stav C – Možnosti položky (obr. 3 `inzr-pravni-formy-uprava-menu.png`):**
- Modal `Právní forma` + X; dva řádky: ikona tužky v rámečku + `Upravit`; ikona koše + `Smazat`.

**Stav D – Přidání: prázdný formulář (obr. 4 `inzr-pravni-formy-pridat-01.png`):**
- Modal `Přidat právní formu` + X.
- Povinná pole s teal hvězdičkou: `Číslo právní formy *` (textový input), `Název právní formy *`, `Zkratky právní formy *` (inputy).
- `Přiřazení subjektu *`: dvě ohraničené skupiny radio tlačítek – `Ziskový` (výchozí vybráno, teal tečka) / `Neziskový`; `Soukromý` (výchozí vybráno) / `Státní`.
- Patička `Zrušit` (bílé) / `Uložit` (teal).

**Stav E – Přidání: vyplněno (obr. 5 `inzr-pravni-formy-pridat-02.png`):**
- `Číslo právní formy`: `112`; `Název právní formy`: `Společnost s ručením omezeným`; `Zkratky právní formy`: `s.r.o; s r o`; `Ziskový`, `Soukromý`.

**Stav F – Přidání: potvrzení (obr. 6 `inzr-pravni-formy-pridat-03.png`):**
- `Přidat právní formu` + X; text `Opravdu si přejete uložit tuto prání formu ?` (překlep `prání`, mezera před `?`); tučně `Společnost s ručením omezeným`; tlačítka `Zpět` / `Uložit`.

**Stav G – Přidání: výsledek (obr. 7 `inzr-pravni-formy-pridat-04.png`):**
- `Přidat právní formu` + X; fajfka v kruhu; `Tato právní forma byla úspěšně uložena`; tučně `Společnost s ručením omezeným`; patička `Zpět` (bílé) / `Uložit` (teal) – místo očekávaného Ok/Zavřít.

**Stav H – Úprava: formulář (obr. 8 `inzr-pravni-formy-uprava-01.png`):**
- `Úprava právní formy` + X; předvyplněno `112`, `Společnost s ručením omezeným`, `s.r.o; s r o`, `Ziskový`, `Soukromý`; tlačítka `Zrušit` / `Uložit`.

**Stav I – Úprava: upravené zkratky (obr. 9 `inzr-pravni-formy-uprava-02.png`):**
- Stejný dialog, `Zkratky právní formy` změněny na `s.r.o.`.

**Stav J – Úprava: potvrzení (obr. 10 `inzr-pravni-formy-uprava-03.png`):**
- `Úprava právní formy` + X; `Opravdu si přejete uložit úpravu této prání formy ?`; tučně `112. Společnost s ručením omezeným`; `Zpět` / `Uložit`.

**Stav K – Úprava: výsledek (obr. 11 `inzr-pravni-formy-uprava-04.png`):**
- `Úprava právní formy` + X; fajfka; `Úprava právní formy byla úspěšně uložena`; tučně `112. Společnost s ručením omezeným`; patička `Zpět` / `Uložit`.

**Stav L – Smazání: nepotvrzeno (obr. 12 `inzr-pravni-formy-smazat-01.png`):**
- `Smazat právní formu` + X; `Opravdu si přejete smazat tuto prání formu ?`; tučně `112. Společnost s ručením omezeným`.
- Prázdný checkbox oranžové barvy + oranžový label `Chci smazat právní formu`; vpravo oranžový výstražný trojúhelník s vykřičníkem.
- Patička `Zpět` (bílé) / `Smazat` (červené/salmon – vizuálně aktivní i bez zaškrtnutí).

**Stav M – Smazání: potvrzeno (obr. 13 `inzr-pravni-formy-smazat-02.png`):**
- Stejný dialog; checkbox zaškrtnutý (teal fajfka), label `Chci smazat právní formu` černý, výstražný trojúhelník zmizel; tlačítko `Smazat` stále červené.

**Stav N – Smazání: výsledek (obr. 14 `inzr-pravni-formy-smazat-03.png`):**
- `Smazat právní formu` + X; fajfka; `Tato právní forma byla úspěšně smazána`; tučně `112. Společnost s ručením omezeným`; patička `Zpět` / `Uložit` (opět místo Ok/Zavřít).

## Uživatelský průběh (kroky)
1. Admin otevře `Nastavení → Datové zdroje → karta Právní formy` (nebo `Firmy → Právní formy`) → zobrazí se Výpis právních forem pro zemi `Česká Republika` (stav A) nebo prázdný stav (stav B).
2. Přepnutí země (chevron u `Česká Republika`) → načte se seznam právních forem dané země (jiné země nejsou vyobrazeny).
3. Klik na řádek položky (šipka `>`) → modal `Právní forma` s `Upravit` / `Smazat` (stav C).
4. **Přidání:** klik `+ Přidat položku` → formulář `Přidat právní formu` (stav D) → vyplnění čísla, názvu, zkratek, výběr `Ziskový/Neziskový` a `Soukromý/Státní` (stav E) → `Uložit` → potvrzení s dotazem a názvem (stav F) → `Uložit` → výsledek `Tato právní forma byla úspěšně uložena` (stav G) → tlačítko v patičce (`Uložit`/`Zpět`) → návrat do výpisu (pravděpodobně; nevyobrazeno).
5. **Úprava:** v menu `Upravit` → formulář `Úprava právní formy` s předvyplněnými hodnotami (stav H) → úprava zkratek na `s.r.o.` (stav I) → `Uložit` → potvrzení `Opravdu si přejete uložit úpravu této prání formy ?` s `112. Společnost s ručením omezeným` (stav J) → `Uložit` → výsledek (stav K).
6. **Smazání:** v menu `Smazat` → dialog `Smazat právní formu` s nezaškrtnutým `Chci smazat právní formu` (oranžové upozornění, výstražný trojúhelník, stav L) → zaškrtnutí checkboxu (stav M) → `Smazat` → výsledek `Tato právní forma byla úspěšně smazána` (stav N).
7. `Zpět` v potvrzení → návrat na formulář; `Zrušit`/X → zavření bez uložení.
8. Pozn.: tlačítko `Smazat` je vizuálně aktivní i bez zaškrtnutí pole (poznámka zadání) – zda je kliknutí bez checkboxu zablokované, není na screenshotech doloženo.

## Formuláře, pole a tabulky
- **Výpis:** přepínač země (vlajka + `Česká Republika` + chevron), řádky číslo + název + chevron, tlačítko `+ Přidat položku` pod kartou.
- **Menu položky `Právní forma`:** `Upravit` (tužka), `Smazat` (koš).
- **Formulář Přidat/Upravit právní formu:**
  - `Číslo právní formy *` – textové číslo (ukázka `112`)
  - `Název právní formy *` – text (ukázka `Společnost s ručením omezeným`)
  - `Zkratky právní formy *` – text (ukázka `s.r.o; s r o`, upraveno `s.r.o.`)
  - `Přiřazení subjektu *` – radio `Ziskový` / `Neziskový`; radio `Soukromý` / `Státní`
  - tlačítka `Zrušit` / `Uložit`
- **Potvrzení:** text s otázkou (mezera před `?`), tučný název / `číslo. název`, tlačítka `Zpět` / `Uložit` (nebo `Smazat` u mazání).
- **Smazání:** checkbox `Chci smazat právní formu` (oranžový když nezaškrtnuto + výstražný trojúhelník; černý/teal když zaškrtnuto), tlačítka `Zpět` / `Smazat` (červené).
- **Výsledky:** fajfka, věta o úspěchu, tučný název / `číslo. název`, tlačítka `Zpět` / `Uložit`.

## Pravidla a validace
- Seznam se přepíná podle země (v mockupu `Česká Republika`).
- Při přidání i úpravě jsou povinné: číslo, název, zkratky a přiřazení subjektu (`Ziskový/Neziskový`, `Soukromý/Státní`).
- Položka se upravuje nebo maže z menu `Právní forma`.
- Smazání se potvrzuje zaškrtnutím pole `Chci smazat právní formu`.
- V potvrzení přidání, úpravy i smazání je překlep `prání formu` (místo `právní formu`); u úpravy je navíc mezera před otazníkem.
- Název mockupu je `Okna - Úpráva právní formy` (správně Úprava) – vada mockupu.
- V podkladech je `zároveń` místo `zároveň` (text se v exportu nezobrazuje).
- Tlačítko `Smazat` je aktivní i bez zaškrtnutí potvrzovacího pole (vizuálně).
- Po úspěšném přidání, úpravě i smazání je v patce tlačítko `Uložit` místo `Ok` nebo `Zavřít`.
- V levém menu je `Učetnictví` bez diakritiky a `Promo kódy`.
- Validace (prázdná povinná pole, duplicitní číslo, formát zkratek) není vyobrazena; hvězdičky značí povinná pole.

## Navigace a vazby
- Vstup: `Nastavení → Datové zdroje → karta Právní formy`; `Nastavení – Firmy → Právní formy`.
- Související: `Navigace adminu – Rozcestník Datové zdroje`, `Nastavení – Firmy`, `Nastavení – Datové zdroje`.
- Akce: `+ Přidat položku` → Přidat právní formu; řádek → menu Upravit/Smazat.

## Data a entity
- **Právní forma:** číslo (řetězec/číslo, např. `100`, `101`, `102`, `104`, `112`), název (`Podnikající osoba tuzemská`, …, `Společnost s ručením omezeným`), zkratky (`s.r.o; s r o` / `s.r.o.`), přiřazení subjektu: ziskovost (`Ziskový`/`Neziskový`) a vlastnictví (`Soukromý`/`Státní`), země (`Česká Republika`).
- **Země:** přepínač datové sady (vlajka + název).

## Obrázky (co na nich skutečně je)
1. **Právní formy – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-pravni-formy-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-vypis.png – admin shell, breadcrumb `Nastavení · Datové zdroje · Právní forma`, karta se zemí `Česká Republika`, 4 řádky (100., 101., 102., 104.) s názvy a chevrony, dole pod kartou `+ Přidat položku`. Potvrzuje text; ukazuje umístění tlačítka mimo kartu a pluralitu/singularitu breadcrumbu.
2. **Právní formy – prázdný stav** – `.../2026-12/inzr-pravni-formy-vypis-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-vypis-default.png – prázdná karta s textem `Zatím zde není žádná právní forma`, dole `+ Přidat položku`. Potvrzuje text.
3. **Právní forma – Možnosti** – `.../2026-12/inzr-pravni-formy-uprava-menu.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-uprava-menu.png – modal `Právní forma` s `Upravit` a `Smazat`. Potvrzuje text.
4. **Přidat právní formu – prázdný formulář** – `.../2026-12/inzr-pravni-formy-pridat-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-pridat-01.png – modal `Přidat právní formu` s povinnými poli (číslo, název, zkratky), `Přiřazení subjektu *` (Ziskový/Neziskový, Soukromý/Státní s výchozími Ziskový+Soukromý), `Zrušit`/`Uložit`. Potvrzuje text; ukazuje výchozí volby radio.
5. **Přidat právní formu – vyplněný formulář** – `.../2026-12/inzr-pravni-formy-pridat-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-pridat-02.png – vyplněno `112`, `Společnost s ručením omezeným`, `s.r.o; s r o`, Ziskový, Soukromý. Potvrzuje text.
6. **Přidat právní formu – potvrzení** – `.../2026-12/inzr-pravni-formy-pridat-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-pridat-03.png – dotaz `Opravdu si přejete uložit tuto prání formu ?` + název, `Zpět`/`Uložit`. Potvrzuje text a překlep.
7. **Přidat právní formu – hotovo** – `.../2026-12/inzr-pravni-formy-pridat-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-pridat-04.png – fajfka, `Tato právní forma byla úspěšně uložena`, název, patička `Zpět`/`Uložit`. Potvrzuje text (včetně nestandardní patičky).
8. **Úprava právní formy – formulář** – `.../2026-12/inzr-pravni-formy-uprava-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-uprava-01.png – `Úprava právní formy` s předvyplněnými `112`, `Společnost s ručením omezeným`, `s.r.o; s r o`, Ziskový, Soukromý. Potvrzuje text.
9. **Úprava právní formy – upravené zkratky** – `.../2026-12/inzr-pravni-formy-uprava-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-uprava-02.png – stejný formulář se zkratkami `s.r.o.`. Potvrzuje text.
10. **Úprava právní formy – potvrzení** – `.../2026-12/inzr-pravni-formy-uprava-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-uprava-03.png – `Opravdu si přejete uložit úpravu této prání formy ?` + `112. Společnost s ručením omezeným`, `Zpět`/`Uložit`. Potvrzuje text a překlep.
11. **Úprava právní formy – hotovo** – `.../2026-12/inzr-pravni-formy-uprava-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-uprava-04.png – fajfka, `Úprava právní formy byla úspěšně uložena`, `112. Společnost s ručením omezeným`, patička `Zpět`/`Uložit`. Potvrzuje text.
12. **Smazat právní formu – nepotvrzeno** – `.../2026-12/inzr-pravni-formy-smazat-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-smazat-01.png – dotaz `Opravdu si přejete smazat tuto prání formu ?` + `112. Společnost s ručením omezeným`, nezaškrtnutý oranžový checkbox `Chci smazat právní formu` + oranžový trojúhelník, `Zpět` + červené `Smazat`. Potvrzuje text.
13. **Smazat právní formu – potvrzeno** – `.../2026-12/inzr-pravni-formy-smazat-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-smazat-02.png – zaškrtnutý checkbox (teal fajfka), černý label, bez trojúhelníku, `Zpět` + červené `Smazat`. Potvrzuje text; ukazuje, že tlačítko Smazat je červené v obou stavech.
14. **Smazat právní formu – hotovo** – `.../2026-12/inzr-pravni-formy-smazat-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-pravni-formy-smazat-03.png – fajfka, `Tato právní forma byla úspěšně smazána`, `112. Společnost s ručením omezeným`, patička `Zpět`/`Uložit`. Potvrzuje text (včetně patičky Uložit).

## Rozpory a otevřené otázky
- **Překlepy v potvrzeních:** `prání formu` místo `právní formu` (přidání, úprava, smazání); u úpravy a smazání navíc mezera před `?`; text je sám zmiňuje.
- **Název mockupu:** `Okna - Úpráva právní formy` (správně Úprava) – vada mockupu.
- **Tlačítko `Smazat` je aktivní i bez zaškrtnutí pole** – text to uvádí jako poznámku; zda je akce reálně povolená/blokovaná, není na screenshotu vidět (tlačítko je červené v obou stavech).
- **Patička výsledků:** po úspěšném přidání, úpravě i smazání je v patce `Zpět` a `Uložit` místo `Ok`/`Zavřít` – text to uvádí jako vadu. Není jasné, co `Zpět` ve výsledku dělá (vrací na formulář s daty?).
- V podkladech je `zároveń` místo `zároveň` (v exportu se nezobrazuje).
- Breadcrumb používá singular `Právní forma`, nadpis stránky/knihy `Právní formy`, tlačítko `+ Přidat položku` (obecné, ne `+ Přidat právní formu`).
- Není vyobrazena validace povinných polí (hvězdičky) ani chybové hlášky; nejsou zobrazeny jiné země než `Česká Republika`.
- Není vysvětleno, zda je číslo právní formy unikátní klíč a zda ho lze při úpravě měnit (v ukázce beze změny).
- Není popsán formát zkratek (`s.r.o; s r o` – středník, mezery; po úpravě `s.r.o.`).
- Vizuální rozdíl proti modulu Profese: tlačítko `+ Přidat položku` je pod kartou (zde), v Profesích uvnitř karty; potvrzovací dialogy nemají checkbox potomků.
- Text zmiňuje „V levém menu je Učetnictví bez diakritiky a Promo kódy“ – na screenshotu potvrzeno `Učetnictví`.

## Poznámka pro krokovou vizualizaci
- `Datové zdroje (rozcestník)` → klik karta `Právní formy` → `Výpis právních forem (země Česká Republika)` / `Prázdný stav (Zatím zde není žádná právní forma)`.
- `Výpis` → přepnutí země (chevron) → `Výpis (jiná země)`.
- `Výpis` → klik řádek `100. Podnikající osoba tuzemská` → `Menu Právní forma (Upravit / Smazat)`.
- `Výpis` → `+ Přidat položku` → `Přidat právní formu (formulář)` → vyplnit `112 / Společnost s ručením omezeným / s.r.o; s r o / Ziskový / Soukromý` → `Uložit` → `Potvrzení: Opravdu si přejete uložit tuto prání formu ?` → `Uložit` → `Hotovo: Tato právní forma byla úspěšně uložena`.
- `Menu Právní forma` → `Upravit` → `Úprava právní formy (předvyplněno)` → změna zkratek `s.r.o.` → `Uložit` → `Potvrzení úpravy` → `Uložit` → `Hotovo: Úprava právní formy byla úspěšně uložena`.
- `Menu Právní forma` → `Smazat` → `Smazat právní formu (nepotvrzeno – oranžový checkbox + trojúhelník)` → zaškrtnout `Chci smazat právní formu` → `Smazat` (červené) → `Hotovo: Tato právní forma byla úspěšně smazána`.
- Všechna potvrzení → `Zpět` → formulář; `Zrušit`/X → zavřít.

## Tooling potřeba v Atrium
- Admin shell + breadcrumb + karta s přepínačem země (vlajka + název + chevron).
- Seznamový výpis číselníku (číslo teal + název šedě + chevron) a oddělené CTA `+ Přidat položku` pod kartou; prázdný stav s hláškou.
- Kontextové menu položky (modal s Upravit/Smazat).
- Formulář s povinnými poli (hvězdičky), radio skupinami v ohraničených blocích a výchozími hodnotami.
- Vícekrokový vzor formulář → potvrzení → výsledek (success) s přesnými texty a nestandardní patičkou `Zpět`/`Uložit`.
- Destruktivní dialog s potvrzovacím checkboxem, oranžovým warning stavem a červeným tlačítkem.
- Model právní formy (číslo, název, zkratky, ziskovost, vlastnictví, země).
