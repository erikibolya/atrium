# Inzerenti – Výpis

- **ID:** `admin/inzerenti-vap/inzerenti-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-vypis
- **Důvěryhodnost:** vysoká – text přesně odpovídá jedinému screenshotu celé admin stránky (layout, počty, štítky, stránkování). Drobná nejasnost jen v tom, že text popisuje otevírání modalu Hledání, což screenshot sám nezachycuje (doloženo na stránce Inzerenti – Hledání).

## Shrnutí
Hlavní výpis všech inzerentů v administraci, otevíraný z levého menu položkou „Inzerenti“. Slouží jako rozcestník: hledání inzerentů, přístup do seznamů smazaných a blokovaných inzerentů, hromadné akce nad celým portálem, otevření detailu inzerenta a stránkování seznamu.

## Aktéři a oprávnění
- **Přihlášený administrátor** – vidí celý admin shell (top bar „Logo napis“, odkazy „Oznámení“ a „Odhlášení“, levé menu Dashboard, Tikety, Inzerenti [aktivní], Inzerce, Promo kódy, Editace položek, Nastavení) a výpis inzerentů.
- **Nepřihlášený / inzerent** – bez přístupu (admin sekce).
- Žádná další role není na stránce zmíněna.

## Obrazovky a stavy
**Výpis inzerentů (obr. 1, celá stránka):**
- **Admin rám:** bílý top bar: vlevo logo text „Logo napis“ (teal), vpravo odkazy „Oznámení“ a „Odhlášení“ (teal). Pod ním vlevo bílý sidebar s položkami Dashboard, Tikety, Inzerenti (aktivní = plný teal obdélník s bílým textem), Inzerce, Promo kódy, Editace položek, Nastavení. Obsah vpravo na světle šedém pozadí.
- **Panel Hledání:** bílá karta s titulkem „Hledání“; vlevo vstupní pole s lupou a placeholderem „Firma, profil, ičo“; vpravo bílé tlačítko s ikonou a teal textem „Hromadné akce“.
- **Souhrnné pruhy:** dva vedle sebe: levý světle růžovo-červený s červenou ikonou koše, titulkem „Smazaní inzerenti“ a podtitulkem „25 inzerentů“; pravý světle oranžový s oranžovou ikonou zákazu, titulkem „Blokovaní inzerenti“ a podtitulkem „13 inzerentů“ (počty odpovídají textu).
- **Počet:** „10 000 inzerentů“ nad seznamem.
- **Karty inzerentů (řádky v bílé kartě):** každá karta = teal název, pod ním IČO/DIČ (šedé), vpravo chip stavu s ikonou a datum `16.12.2023`. Viditelné příklady všech 4 stavů:
  - `Robex s.r.o.` – „IČO 45273634, DIČ CZ45273634“ – chip „Ověřeno“ (tyrkysový, check) – 16.12.2023.
  - `Comgate a.s.` – „IČO 45273634, DIČ CZ45273634“ – chip „Neověřeno“ (oranžový, otazník) – 16.12.2023.
  - `frantisek.novak@seznam.cz` – „IČO Nevyplněno“ (Nevyplněno růžově kurzívou, bez DIČ) – chip „Nedokončená registrace“ (růžový, výstražný trojúhelník) – 16.12.2023.
  - `Allianz pojišťovna, a.s.` – „IČO 45273634, DIČ CZ45273634“ – chip „Nepodařilo se ověřit“ (červený, výstražný trojúhelník) – 16.12.2023.
- **Stránkování:** dole uprostřed: šedé neaktivní tlačítko „←“ (disabled), mezi tím teal „1/3“, vpravo aktivní teal tlačítko „→“ (bílá šipka). (Screenshot je stránka 1/3; text uvádí „stránkování 1/3“.)
- Text dále popisuje stavy a cíle akcí (Hledání modal, Hromadné akce menu Možnosti, Smazaní/Blokovaní inzerenti, karta → detail, šipky → stránkování).

## Uživatelský průběh (kroky)
1. Admin klikne v levém menu na „Inzerenti“ → otevře se „Inzerenti – Výpis“ (tento seznam) (obr. 1).
2. Admin klikne do pole „Firma, profil, ičo“ (nebo na lupu) → otevře se modální okno „Hledání“ (viz stránka Inzerenti – Hledání, obr. zde není) → zadá dotaz → průběžné výsledky → klik na výsledek → detail inzerenta.
3. Admin klikne na „Hromadné akce“ → otevře se menu „Možnosti“ s akcemi „Prodloužit služby“ a „Přidat ActiBony“ (modal na stránce Inzerenti – Hromadné akce).
4. Admin klikne na pruh „Smazaní inzerenti“ (25) → seznam smazaných inzerentů.
5. Admin klikne na pruh „Blokovaní inzerenti“ (13) → seznam blokovaných inzerentů.
6. Admin klikne na kartu inzerenta → detail inzerenta (stav závisí na účtu).
7. Admin klikne na šipku „→“ / „←“ → stránkování seznamu (1/3; na první stránce je „←“ neaktivní).

## Formuláře, pole a tabulky
- **Vyhledávací pole:** placeholder „Firma, profil, ičo“ (lupa vlevo), otevírá modal Hledání.
- **Tlačítko:** „Hromadné akce“ (ikona + text) → menu Možnosti.
- **Souhrnné pruhy (klikací):** „Smazaní inzerenti“ + počet; „Blokovaní inzerenti“ + počet.
- **Seznam karet inzerentů:** název (firma nebo e-mail u nedokončené registrace), IČO/DIČ (u nedokončené registrace „IČO Nevyplněno“), štítek stavu, datum (v mockupu 16.12.2023).
- **Stránkování:** „←“ / „1/3“ / „→“.
- **Štítky stavu (barevně):** Ověřeno = tyrkysový; Neověřeno = oranžový; Nedokončená registrace = růžový; Nepodařilo se ověřit = červený.

## Pravidla a validace
- Zablokovaní a smazaní inzerenti se v běžném výpisu **nezobrazují**; mají vlastní seznamy (přístupy přes pruhy).
- Stavy ve výpisu: Ověřeno (účet ověřený), Neověřeno (identita zatím neověřená), Nedokončená registrace (registrace nedokončena; místo IČO „Nevyplněno“), Nepodařilo se ověřit (automatické ověření selhalo).
- Počty v pruzích jsou dynamické (25 smazaných, 13 blokovaných, celkem 10 000 inzerentů v mockupu).
- Stránkování po 3 stránkách (1/3) – velikost stránky není uvedena.

## Navigace a vazby
- Menu: Dashboard, Tikety, Inzerenti (aktivní), Inzerce, Promo kódy, Editace položek, Nastavení; top bar Oznámení, Odhlášení.
- Na stránky: **Inzerenti – Hledání** (modal), **Inzerenti – Smazaní inzerenti**, **Inzerenti – Blokovaní inzerenti**, **Inzerenti – Hromadné akce** (menu Možnosti → Prodloužit služby / Přidat ActiBony), **Detail inzerenta – Stavy** (karta inzerenta).

## Data a entity
- **Inzerent (firma/účet):** název nebo e-mail, IČO, DIČ, stav účtu (Ověřeno/Neověřeno/Nedokončená registrace/Nepodařilo se ověřit), datum (registrace/změny – není specifikováno).
- **Souhrnné počty:** celkový počet inzerentů, počet smazaných, počet blokovaných.
- **Stránkování:** číslo stránky / počet stránek.

## Obrázky (co na nich skutečně je)
1. **Inzerenti – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-vypis.png` – URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-vypis.png` – celá admin stránka: top bar „Logo napis / Oznámení / Odhlášení“, levé menu s aktivní položkou „Inzerenti“, panel „Hledání“ s polem „Firma, profil, ičo“ a tlačítkem „Hromadné akce“, pruhy „Smazaní inzerenti 25 inzerentů“ a „Blokovaní inzerenti 13 inzerentů“, „10 000 inzerentů“, 4 karty (Robex s.r.o. Ověřeno, Comgate a.s. Neověřeno, frantisek.novak@seznam.cz Nedokončená registrace s IČO Nevyplněno, Allianz pojišťovna, a.s. Nepodařilo se ověřit), dole stránkování „← 1/3 →“. Potvrzuje text (včetně počtů 25/13 a 10 000). Drobný rozdíl: text píše „pole Firma, profil, IČO“, screenshot má placeholder „Firma, profil, ičo“; text nepopisuje admin sidebar/top bar, screenshot ano.

## Rozpory a otevřené otázky
- Placeholder v poli je „Firma, profil, ičo“ (malé ičo) vs text „Firma, profil, IČO“ – kosmetické.
- Text tvrdí, že kliknutím do pole se otevře modální okno Hledání; na tomto screenshotu žádný modal není (doloženo na stránce Hledání).
- Není jasné, co znamená datum v kartě (registrace? poslední změna?) – v mockupu všude 16.12.2023.
- Není určeno řazení karet ani velikost stránky (jen 1/3).
- „Allianz pojišťovna, a.s.“ má v mockupu stejné IČO jako Robex/Comgate (mockup data).

## Poznámka pro krokovou vizualizaci
- `Admin – levé menu` → klik `Inzerenti` → `Inzerenti – Výpis` (shell: top bar Logo napis/Oznámení/Odhlášení, sidebar s aktivní položkou Inzerenti).
- Z výpisu 5 hran:
  - `Pole Hledání (Firma, profil, ičo)` → `Modal Hledání` → výsledky → `Detail inzerenta`.
  - `Tlačítko Hromadné akce` → `Modal Možnosti (Prodloužit služby / Přidat ActiBony)`.
  - `Pruh Smazaní inzerenti (25)` → `Inzerenti – Smazaní inzerenti`.
  - `Pruh Blokovaní inzerenti (13)` → `Inzerenti – Blokovaní inzerenti`.
  - `Karta inzerenta` → `Detail inzerenta – Stavy` (větev podle stavu účtu).
  - `Šipky ←/→` → `Stránkování 1/3` (na 1. stránce ← disabled).

## Tooling potřeba v Atrium
- Šablona admin shellu (top bar + levé menu s aktivní položkou) znovupoužitelná pro všechny admin obrazovky.
- Katalog stavových chipů s barvou/ikonou (Ověřeno, Neověřeno, Nedokončená registrace, Nepodařilo se ověřit).
- Seznamová karta entity (název, IČO/DIČ, chip, datum), klikací souhrnné pruhy s počtem, stránkování, vyhledávací pole otevírající modal.
- Vazby na modaly (Hledání, Možnosti) a na podřízené seznamy/detail.
