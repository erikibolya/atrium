# Inzerce – Odpovědi

- **ID:** `admin/inzerce/inzerce-odpovedi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odpovedi
- **Důvěryhodnost:** vysoká pro obsah a filtry (čitelný screenshot `inz-odpovedi.png`), ale screenshot je ze **staršího admin layoutu** (levé menu Dashboard / Inzerenti / Inzerce / Editace / Uživatelé; breadcrumb „Inzerenti - Detail inzerenta - Odpovědi“) než nový layout na Výpisu, a mock počty jsou vnitřně nekonzistentní (3 uchazeči vs 4 neposouzené).

## Shrnutí
Stránka **Odpovědi** zobrazuje odpovědi uchazečů na konkrétní inzerovanou nabídku. Otevírá se z menu Možnosti v Detailu nabídky v novém tabu s vybranou nabídkou; výchozí stav je **Neposouzené**. Nahoře jsou filtry Nabídka (výběr inzerátu) a Termín inzerce, pod nimi stavové chipy s počty odpovědí (Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí) a seznam uchazečů s datem a časem odpovědi (případně počtem příloh).

## Aktéři a oprávnění
- Přihlášený admin/operátor (původně Inzerenti → Detail inzerenta; nyní z Detailu nabídky → Možnosti → Odpovědi).
- Může přepínat nabídku, měnit termín inzerce, filtrovat odpovědi podle stavu a otevírat odpovědi uchazečů (zobrazení detailu odpovědi není na screenshotu). Editace nedefinována.

## Obrazovky a stavy
**Screenshot (obr. 1, starší admin layout):**
- Topbar: vlevo „Logo napis“ (teal), vpravo `Oznámení`, `Odhlášení`.
- Levé menu (starší varianta): Dashboard, **Inzerenti** (aktivní teal pruh), Inzerce, Editace, Uživatelé (bez Tikeů, Uchazečů, Účetnictví, Promo kódů, Nastavení, Uživatelů dole).
- Obsah nahoře na světle šedém pozadí:
  - Breadcrumb: `Inzerenti - Detail inzerenta - Odpovědi` (odkazy teal, aktuální šedý).
  - **Filtr Nabídka:** label tučně `Nabídka` vlevo, vpravo odkaz s lupou `Náhled nabídky`. Pod tím select (bílý, šipka dolů) s hodnotou `Obchodní zástupce` (tučně) a podtitulem `Ferencova 156/48, Jihlava`, pod selectem řádek s ikonou budovy `Pizza Hut`. Vpravo od selectu čtvercové tlačítko s X (vymazat výběr).
  - **Filtr Termín inzerce:** label tučně; karta/select `od 25.11.2018 07:42` s teal tečkou a šipkou dolů, vpravo tlačítko X; pod ním řádek s ikonou osoby `Karolina Nováková` (šedě).
- Bílá karta s výsledky:
  - Nad kartou vlevo text **`3 Uchazeči`**.
  - Uvnitř karty řada 5 stavových chipů (outline tlačítka s ikonami): **`Neposouzení (4)`** (aktivní, teal rámeček), `Předvybraní (48)` (ikona hvězdy? resp. lidí), `Užší výběr (48)` (hvězda), `Vybraní (48)` (plná hvězda), `Zamítnutí (48)` (čtverec s mínusem).
  - Seznam 3 řádků oddělených linkou: jméno uchazeče teal tučně, pod ním ikona kalendáře + šedé datum a čas:
    - `František Dočkal` — `25.11.2018 - 08:25`.
    - `Veronika Omáčková` — `25.11.2018 - 07:40`; vpravo šedý štítek **`2 přílohy`**.
    - `Luboš Zajíček` — `25.11.2018 - 07:15`.
- Prázdný stav ani jiné stavy nejsou vyobrazeny.

## Uživatelský průběh (kroky)
1. V Detailu nabídky admin klikne na **Možnosti → Odpovědi** → otevře se nový tab se stránkou Odpovědi, předvybraná je konkrétní nabídka (v screenshotu `Obchodní zástupce, Ferencova 156/48, Jihlava, Pizza Hut`), výchozí chip **Neposouzení**.
2. Admin může kliknout na **Náhled nabídky** → otevře náhled inzerátu (pravděpodobně Public detail).
3. Změna selectu **Nabídka** → výběr jiné nabídky → přenačte odpovědi pro jinou nabídku; X vymaže výběr.
4. Změna **Termín inzerce** (rozsah/data od–do, v mocku `od 25.11.2018 07:42`, pod ním jméno `Karolina Nováková`) → filtruje odpovědi podle data/období inzerce; X vymaže filtr.
5. Klik na stavový chip (`Předvybraní`, `Užší výběr`, `Vybraní`, `Zamítnutí`) → zobrazí odpovědi v daném stavu.
6. Klik na řádek uchazeče → otevře se detail odpovědi uchazeče (na screenshotu není zachyceno).
7. Nový tab s vybranou nabídkou – uživatel se může vrátit na původní tab s detailem nabídky.

## Formuláře, pole a tabulky
- **Filtr Nabídka:** select s názvem pozice + místem, pod ním firma; X pro vymazání; odkaz `Náhled nabídky` s lupou.
- **Filtr Termín inzerce:** výběr intervalu `od DD.MM.RRRR HH:MM`, pod ním osoba (`Karolina Nováková`); X pro vymazání.
- **Počítadlo výsledků:** `3 Uchazeči`.
- **Stavové chipy (label + počet):** `Neposouzení (4)`, `Předvybraní (48)`, `Užší výběr (48)`, `Vybraní (48)`, `Zamítnutí (48)`.
- **Řádek odpovědi:** jméno uchazeče (teal odkaz), datum a čas odpovědi (`DD.MM.RRRR - HH:MM`), volitelný badge `2 přílohy`.

## Pravidla a validace
- Výchozí stav po otevření z menu Možnosti = neposouzené odpovědi (text: „zobrazí se v novém tabu s vybranou nabídkou ve stavu neposouzení“).
- Stavy odpovědí na inzerát (admin pohled): Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí – liší se od stavů v Můj účet (Nezpracováno / Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem) – jde o pohled firmy/inzerce vs uchazeče.
- Přílohy se zobrazují jako badge s počtem (`2 přílohy`).
- Filtry Nabídka a Termín inzerce lze vymazat tlačítkem X.
- Mock nekonzistence: nad seznamem `3 Uchazeči`, chip `Neposouzení (4)`, seznam obsahuje 3 řádky.

## Navigace a vazby
- Vstup: `Inzerce – Detail nabídky` → `Možnosti` → `Odpovědi` (nový tab, vybraná nabídka).
- `Náhled nabídky` → náhled inzerátu (pravděpodobně Public detail nabídky; cíl není na screenshotu).
- Klik na řádek uchazeče → detail odpovědi (nevyobrazeno; pravděpodobně v rámci Inzerenti/uchazeči).
- Související: `Inzerce – Detail nabídky`, `Inzerce – Historie nahlášení`.
- Breadcrumb `Inzerenti - Detail inzerenta - Odpovědi` odkazuje na starší zařazení pod Inzerenti.

## Data a entity
- **Nabídka:** pozice (`Obchodní zástupce`), adresa (`Ferencova 156/48, Jihlava`), firma (`Pizza Hut`).
- **Termín inzerce:** od datum/čas (`25.11.2018 07:42`), zodpovědná osoba (`Karolina Nováková`).
- **Odpověď uchazeče:** jméno, datum a čas odpovědi, počet příloh, stav (Neposouzený / Předvybraný / Užší výběr / Vybraný / Zamítnutý).
- **Uchazeči:** František Dočkal, Veronika Omáčková, Luboš Zajíček.

## Obrázky (co na nich skutečně je)
1. **Inzerce – odpovědi** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-odpovedi.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-odpovedi.png – starší admin layout (levé menu Inzerenti aktivní), breadcrumb `Inzerenti - Detail inzerenta - Odpovědi`; filtr Nabídka s `Obchodní zástupce / Ferencova 156/48, Jihlava / Pizza Hut` a odkazem `Náhled nabídky`; filtr Termín inzerce `od 25.11.2018 07:42` + `Karolina Nováková`; `3 Uchazeči`; chipy Neposouzení (4) aktivní, Předvybraní (48), Užší výběr (48), Vybraní (48), Zamítnutí (48); řádky František Dočkal 25.11.2018 - 08:25, Veronika Omáčková 25.11.2018 - 07:40 s `2 přílohy`, Luboš Zajíček 25.11.2018 - 07:15. Potvrzuje text; ukazuje navíc breadcrumb, odkaz Náhled nabídky, osobu Karolina Nováková, přesné časy a badge příloh.

## Rozpory a otevřené otázky
- **Starší layout screenshots:** screenshot má levé menu `Dashboard, Inzerenti, Inzerce, Editace, Uživatelé` a breadcrumb pod Inzerenty; text popisuje otevření z `Možnosti` v Detailu nabídky. Nový layout (s Uchazeči, Účetnictvím, Tikety…) zde není.
- **Počty:** `3 Uchazeči` vs `Neposouzení (4)`; rovněž všechny ostatní stavy mají v mocku stejné číslo 48.
- Text říká „Otevírá se z menu Možnosti a zobrazí se v novém tabu s vybranou nabídkou ve stavu neposouzení“ – screenshot potvrzuje aktivní chip Neposouzení (4).
- Není vyobrazena akce po kliknutí na řádek uchazeče (detail odpovědi, přechod na detail uchazeče, změna stavu, poznámky), ani možnost hromadných akcí.
- Není vyobrazen prázdný stav, stránkování (3 řádky), ani chování filtru Termín inzerce (rozsah od–do?).

## Poznámka pro kroková vizualizace
- `Detail nabídky` → `Možnosti` → klik `Odpovědi` → `Inzerce – Odpovědi (nový tab, vybraná nabídka, chip Neposouzení)`.
- `Inzerce – Odpovědi` → klik `Náhled nabídky` → `Náhled inzerátu (Public detail)`.
- `Inzerce – Odpovědi` → změna selectu `Nabídka` → `Odpovědi jiné nabídky`; klik X → vymazání filtru.
- `Inzerce – Odpovědi` → změna `Termín inzerce` → filtrovaný seznam; klik X → vymazání.
- `Inzerce – Odpovědi` → klik chip `Předvybraní (48)` / `Užší výběr (48)` / `Vybraní (48)` / `Zamítnutí (48)` → `Seznam odpovědí ve zvoleném stavu`.
- `Inzerce – Odpovědi` → klik řádek uchazeče (např. `Veronika Omáčková` s badge `2 přílohy`) → `Detail odpovědi uchazeče` (nevyobrazeno).

## Tooling potřeba v Atrium
- Stránka se dvěma filtry (select nabídky s podtitulkem/adresou/firmou a časový interval s garantem), stavovými chipy s počty a výsledkovým seznamem odpovědí.
- Datový model Odpověď na inzerát se stavy firmy (Neposouzený/Předvybraný/Užší výběr/Vybraný/Zamítnutý), přílohami a časem; mock data konzistentní s počty (nebo vědomě označená anomálie).
- Podpora staršího vs nového admin layoutu (rozhodnout, který je cílový) a breadcrumbů; odkaz na náhled nabídky.
- Krokový model s filtry a přepínáním stavů.
