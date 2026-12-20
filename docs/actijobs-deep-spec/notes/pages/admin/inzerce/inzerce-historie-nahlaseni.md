# Inzerce – Historie nahlášení

- **ID:** `admin/inzerce/inzerce-historie-nahlaseni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-historie-nahlaseni
- **Důvěryhodnost:** střední – text i screenshot (`inz-historie.png`) jsou čitelné, ale screenshot je starší admin layout (levé menu Dashboard / Tikety / Firmy / Inzerce / Uživatelé; breadcrumb „Inzerenti - Detail inzerenta - Nabídky - Historie nahlášení“), datumy v textu se liší od screenshotu a mock obsahuje vnitřní nejasnosti (25.11. vs 26./27.11.).

## Shrnutí
Stránka **Historie nahlášení** inzerentního profilu (inzerenta) pro vybranou nabídku. Otevírá se z menu Možnosti v Detailu nabídky v novém tabu s vybranou nabídkou a jejími nahlášeními. Zobrazuje inzerenta, profil a celkový počet nahlášení (60), seznam nahlášení seskupených/počítaných po nabídkách (`#0000001` → 59 nahlášení, `#0000006` → 1 nahlášení) s datem nahlášení, jeho autorem a barevným štítkem data stavu (zelený vs červený), dole stránkování 1/3.

## Aktéři a oprávnění
- Přihlášený admin/operátor (z Detailu nabídky → Možnosti → Historie nahlášení).
- Pouze náhled historie; žádné akce (řešení nahlášení, smazání) nejsou na screenshotu vidět.

## Obrazovky a stavy
**Screenshot (obr. 1, starší admin layout):**
- Topbar: vlevo „Logo napis“ (teal), vpravo `Oznámení`, `Odhlášení`.
- Levé menu: Dashboard, **Tikety**, **Firmy** (aktivní – plný teal pruh, bílý text), Inzerce, Uživatelé. (Pozor: v jiném starším screenshotu `inz-odpovedi` je aktivní Inzerenti a menu obsahuje Editace místo Tikeů.)
- Breadcrumb: `Inzerenti - Detail inzerenta - Nabídky - Historie nahlášení` (teal odkazy, aktuální šedý).
- Bílá karta:
  - Hlavička karty: **Obchodní zástupce** (teal tučně) – název nabídky.
  - Tři řádky s ikonami: `Inzerent` → **`Amrest a.s.`**; `Profil` → **`Amrest`**; `Počet nahlášení` → **`60`**.
  - Oddělovací linka.
  - Záznam 1: **`#0000001`** (teal tučně); pod ním řádek s kalendářem `25.11.2018 08:25` vlevo a vpravo autor `Lukáš Mára`; další řádek s ikonou dokumentu `59 nahlášení` vlevo a vpravo **zelený** štítek s ikonou fajfky v kroužku a datem **`26.11.2018 - 08:26`**.
  - Záznam 2: **`#0000006`** (teal tučně); kalendář `25.11.2018 08:25` vlevo, autor `Erik Ibolya` vpravo; dokument `1 nahlášení` vlevo, vpravo **červený/růžový** štítek s ikonou zákazu (prohibited) a datem **`27.11.2018 - 08:26`**.
- Dole uprostřed stránkování: čtvercové tlačítko vlevo (disabled/šedé, `←`), text **`1/3`**, čtvercové teal tlačítko vpravo (`→`).
- Text: „Zelený a červený štítek odlišují datum podle stavu nahlášení.“

## Uživatelský průběh (kroky)
1. V Detailu nabídky admin klikne na **Možnosti → Historie nahlášení** (štítek `2 inzerce / 60 nahlášení`) → otevře se nový tab s Historií nahlášení vybrané nabídky (obr. 1).
2. Admin vidí souhrn inzerenta (`Amrest a.s.`), profil (`Amrest`) a celkový počet nahlášení (`60`).
3. Prochází záznamy nahlášení: číslo nabídky/ID (`#0000001`, `#0000006`), datum nahlášení (`25.11.2018 08:25`), autora nahlášení (`Lukáš Mára`, `Erik Ibolya`), počet nahlášení (`59 nahlášení`, `1 nahlášení`) a barevný štítek s datem posledního stavu/vyřešení (`26.11.2018 - 08:26` zeleně, `27.11.2018 - 08:26` červeně).
4. Klik na `→` → další stránka historie (`2/3`, `3/3`); `←` na str. 1 neaktivní.
5. Klik na breadcrumb (Inzerenti / Detail inzerenta / Nabídky) → navigace zpět na související části adminu (starší struktura).
6. Zavření tabu → návrat na Detail nabídky.

## Formuláře, pole a tabulky
- **Hlavička:** název nabídky `Obchodní zástupce`; pole `Inzerent` (`Amrest a.s.`), `Profil` (`Amrest`), `Počet nahlášení` (`60`).
- **Záznam historie:** ID `#0000001` / `#0000006`; datum nahlášení (kalendář) `25.11.2018 08:25`; autor nahlášení (`Lukáš Mára`, `Erik Ibolya`); počet nahlášení u záznamu (`59 nahlášení`, `1 nahlášení`); barevný štítek s datem (zelený s fajfkou / červený se zákazem).
- **Stránkování:** `←` / `1/3` / `→` (šipky ve čtvercových tlačítkách, aktivní teal).
- Žádné filtry, vyhledávání ani formulářová pole.

## Pravidla a validace
- Barevný štítek odlišuje datum podle stavu nahlášení: zelený = příznivý/vyřešený stav (fajfka), červený = negativní/zamítnutý stav (zákaz).
- Celkový počet nahlášení inzerenta (60) = součet počtů u záznamů na všech stránkách (na str. 1: 59 + 1 = 60).
- Nahlášení se zobrazují agregovaně po nabídce/ID s počtem nahlášení a autorem posledního/každého nahlášení.
- Stránkování po 2 záznamech na stránce (na screenshotu 2 řádky, celkem 3 stránky).
- Vše je read-only.

## Navigace a vazby
- Vstup: `Inzerce – Detail nabídky` → `Možnosti` → `Historie nahlášení` (nový tab, vybraná nabídka).
- Breadcrumb (starší): `Inzerenti` → `Detail inzerenta` → `Nabídky` → `Historie nahlášení`.
- Související: `Inzerce – Odpovědi`, `Inzerce – Detail nabídky`.
- Levé menu (starší varianta): Dashboard, Tikety, Firmy (aktivní), Inzerce, Uživatelé; topbar Oznámení, Odhlášení.

## Data a entity
- **Inzerent:** `Amrest a.s.`.
- **Profil:** `Amrest`.
- **Nabídka:** `Obchodní zástupce`; záznamy identifikované `#0000001`, `#0000006`.
- **Nahlášení:** autor (`Lukáš Mára`, `Erik Ibolya`), datum nahlášení (`25.11.2018 08:25`), počet nahlášení (`59`, `1`), stav/vyřešení + datum stavu s barevným kódem (zelená fajfka `26.11.2018 - 08:26`, červený zákaz `27.11.2018 - 08:26`), celkový počet nahlášení inzerenta `60`.

## Obrázky (co na nich skutečně je)
1. **Inzerce – historie nahlášení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-historie.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-historie.png – starší admin layout s aktivní položkou `Firmy`; breadcrumb `Inzerenti - Detail inzerenta - Nabídky - Historie nahlášení`; karta `Obchodní zástupce` s Inzerent `Amrest a.s.`, Profil `Amrest`, Počet nahlášení `60`; záznamy `#0000001` (25.11.2018 08:25, Lukáš Mára, 59 nahlášení, zelený badge `26.11.2018 - 08:26`) a `#0000006` (25.11.2018 08:25, Erik Ibolya, 1 nahlášení, červený badge `27.11.2018 - 08:26`); stránkování `1/3`. Potvrzuje text; rozchází se v uvedených datech (text: 26.11.2018 08:26 a 27.11.2018 08:26 jen u štítků, screenshot má u obou záznamů hlavní datum 25.11.2018 08:25).

## Rozpory a otevřené otázky
- **Datumy:** dossier u záznamu #0000001 uvádí „zelený štítek s datem 26.11.2018 08:26“ a u #0000006 „červený štítek s datem 27.11.2018 08:26“ (souhlasí se štítky na screenshotu), ale hlavní řádek data nahlášení je na screenshotu u obou `25.11.2018 08:25` (text ho neuvádí).
- **Starší admin layout:** screenshot má aktivní položku `Firmy` a menu bez Uchazečů/Účetnictví/Tiketů (verze se liší i od `inz-odpovedi`, kde je aktivní Inzerenti + Editace).
- **Nejednoznačný význam barevného štítku:** text jen říká „odlišují datum podle stavu nahlášení“ – přesný stav (vyřešeno/zamítnuto/ověřeno) není popsán, jen ikony fajfka vs zákaz.
- **Agregace:** není jasné, zda `#0000001` je ID nabídky nebo ID nahlášení; počty 59 a 1 naznačují agregaci po nabídce.
- Chybí neaktivní/prázdný stav, chování kliknutí na záznam (detail nahlášení?), a vysvětlení, kdo je `Lukáš Mára` / `Erik Ibolya` (uchazeč, který nahlásil, nebo admin, který vyřešil).

## Poznámka pro kroková vizualizace
- `Detail nabídky` → `Možnosti` → klik `Historie nahlášení` → `Inzerce – Historie nahlášení (nový tab, vybraná nabídka)`.
- `Historie nahlášení` → list záznamů `#0000001` (zelený štítek), `#0000006` (červený štítek).
- `Historie nahlášení (1/3)` → klik `→` → `2/3` → `3/3`; klik `←` → zpět.
- `Historie nahlášení` → klik breadcrumb `Inzerenti` / `Detail inzerenta` / `Nabídky` → příslušná nadřazená stránka.

## Tooling potřeba v Atrium
- Stránka s hlavičkou entity (inzerent/profil/počet) a seznamem agregovaných záznamů s víceřádkovým layoutem (ID, datum+autor, počet+stavový badge).
- Barevné stavové badge (zelená fajfka / červená zákaz) s datem; stránkování s disabled stavem.
- Datový model Nahlášení s autorstvím, časem, počtem a stavem; mock konzistentní datové řady.
- Rozhodnutí o cílovém admin shellu (starší menu Firmy/Inzerenti vs nový) – v datech označit rozpor.
- Krokový model s novým tabem a stránkováním.
