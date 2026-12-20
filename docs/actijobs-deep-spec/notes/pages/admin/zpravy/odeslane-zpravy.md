# Odeslané zprávy

- **ID:** `admin/zpravy/odeslane-zpravy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/odeslane-zpravy
- **Důvěryhodnost:** střední – výpis, filtr i detail jsou na screenshotech čitelné, ale počty jsou mock nekonzistentní (125 698 zpráv, 6 řádků na stránce 1/3, tab (4)) a text zjednodušuje ikony v detailu.

## Shrnutí
Přehled **již odeslaných e-mailových zpráv** v administraci (sekce Zprávy, aktivní tab Odeslané). Admin zde vidí historii odeslaných zpráv s datem, příjemci, může filtrovat podle typu příjemce a data odeslání a otevřít detail s náhledem e-mailu, počty odeslaných zpráv a stavem odeslání.

## Aktéři a oprávnění
- **Admin** v administraci (sidebar Zprávy; položky Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví, Promo kódy, Zprávy – aktivní, Služby, Nastavení; nahoře Logo napis, Oznámení, Odhlášení).
- Může prohlížet, filtrovat a otevírat detaily odeslaných zpráv; z detailu odeslané zprávy nejsou žádné akční buttony (jen náhled).
- Firmy/uchazeči tuto obrazovku nevidí.

## Obrazovky a stavy
1. **Výpis odeslaných zpráv** (obr. 1 `zpravy-odeslane-vypis.png`):
   - Karta nahoře: záložky **„Odeslané (4)“** (aktivní, teal rámeček) a **„K odeslání (4)“**; vpravo teal **„＋ Nová zpráva“**.
   - Pod kartou: **„125 698 zpráv“** vlevo; vpravo dvě čtvercové ikony – **řazení A–Z** a **filtr (trychtýř)**.
   - Seznam (bílá karta): řádky s názvem zprávy teal, pod ním datum `25.11.2023 08:25` (bez popisku), vpravo šedé pill štítky příjemců **„Uchazečům“** / **„Firmám“**. Viditelné řádky: „Nová funkce“ (Firmám), „Plánovaná odstávka služeb“ (Uchazečům + Firmám), „Změna obchodních podmínek“ (Uchazečům + Firmám), „Změna podmínek užívání“ (Uchazečům + Firmám), „Změna obchodních podmínek“ (Uchazečům + Firmám), „Změna podmínek užívání“ (Uchazečům + Firmám).
   - Dole stránkování: šipka ← (disabled), **1/3**, teal šipka →.
2. **Filtr** (obr. 2 `zpravy-odeslane-filtr.png`):
   - Modal **„Filtry“** + teal ×, přes obrazovku se ztmaveným pozadím.
   - Sekce **„Odeslaná komu“**: dva nezaškrtnuté checkboxy **„Firmám“** a **„Uchazečům“**.
   - Sekce **„Datum“**: pole **„Datum od“** a **„Datum do“** (prázdná).
   - Dole široké teal tlačítko **„Zobrazit“**.
3. **Detail odeslané zprávy** (obr. 3 `zpravy-odeslane-detail.png`):
   - Breadcrumb **„Zprávy - Detail odeslané zprávy“**.
   - Karta: header s názvem **„Plánovaná odstávka služeb“** a ikonou kopírování vpravo.
   - Shrnutí pod hlavičkou (řádky s ikonami): **Firmy:** `@ 300 / ✉ 1000`; **Uchazeči:** `@ 300 / ✉ 1000`; **Stav:** zeleně **„Odeslána 22.11.2023 08:56“**.
   - Níže náhled e-mailu (ActiJobs logo, předmět, tělo, odkaz „klikněte zde“, patička ©2023 ActiJobs.com, ActiUnit s.r.o., Kaprova 42/14, 110 00 Praha 1, Česká Republika, IČO: 24736759, DIČ: CZ24736759). Bez tlačítek Upravit/Odeslat.

## Uživatelský průběh (kroky)
1. Admin otevře **Zprávy → Odeslané** → zobrazí se výpis odeslaných zpráv s počtem, řazením a stránkováním.
2. Přepnutí záložky **Odeslané ↔ K odeslání** → přepne se obsah seznamu.
3. Klik na ikonu **filtru** → modal **Filtry** → admin zaškrtne **Firmám** a/nebo **Uchazečům**, zadá **Datum od** / **Datum do** → **Zobrazit** → seznam se přefiltruje (modal se zavře).
4. Zavření filtru × → návrat na výpis beze změny.
5. Klik na řádek zprávy → **Detail odeslané zprávy** se stavem Odeslána a náhledem e-mailu; zpět na výpis (breadcrumb).
6. **＋ Nová zpráva** → modal Nová zpráva (viz Nová zpráva).

## Formuláře, pole a tabulky
- Záložky **Odeslané (n)** / **K odeslání (n)**.
- Počet zpráv **„125 698 zpráv“**; ikony řazení A–Z a filtr.
- Řádek: název zprávy (teal), datum odeslání (`25.11.2023 08:25`), štítky příjemců (Uchazečům / Firmám).
- Modal **Filtry**: checkboxy **Firmám**, **Uchazečům**; datumová pole **Datum od**, **Datum do**; tlačítko **Zobrazit**.
- Detail: readonly řádky Firmy, Uchazeči (ikony @ a ✉ s počty), Stav (Odeslána datum čas).

## Pravidla a validace
- Zobrazeny jsou jen zprávy ve stavu **Odeslaná**; stav nese datum a čas odeslání (zeleně).
- Filtr kombinuje typ příjemce (Firmám / Uchazečům) a datumové rozmezí od–do.
- Řazení A–Z podle názvu, stránkování po stránkách (1/3).
- Detail odeslané zprávy je jen pro čtení (bez akcí).

## Navigace a vazby
- Taby → **Zprávy k odeslání**; detail odeslané zprávy.
- **＋ Nová zpráva** → modal Nová zpráva (Nová zpráva).
- Filtr ikona → modal Filtry.
- Související stránky: Zprávy k odeslání, Nová zpráva, Editor zpráv.

## Data a entity
- **Odeslaná zpráva**: název/předmět, tělo, datum a čas odeslání, příjemci (Uchazečům/Firmám), počty `@` a `✉` pro firmy a uchazeče, stav (Odeslaná).
- **Stav odeslání** (Odeslána + timestamp).

## Obrázky (co na nich skutečně je)
1. **#1 Odeslané zprávy – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/zpravy-odeslane-vypis.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslane-vypis.png
   - Taby Odeslané (4) / K odeslání (4), + Nová zpráva, 125 698 zpráv, ikony řazení a filtru, 6 řádků s datem 25.11.2023 08:25 a štítky, stránkování 1/3. Potvrzuje text; **rozchází se** v počtech (tab 4 vs. 125 698 vs. 6 řádků) a datum je bez popisku (na rozdíl od „Poslední úprava“ u K odeslání).
2. **#2 Odeslané zprávy – filtr** – `.../2026-12/zpravy-odeslane-filtr.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslane-filtr.png
   - Modal Filtry: Odeslaná komu (Firmám / Uchazečům), Datum (Datum od / Datum do), Zobrazit. Potvrzuje text.
3. **#3 Odeslané zprávy – detail** – `.../2026-12/zpravy-odeslane-detail.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslane-detail.png
   - Breadcrumb Detail odeslané zprávy, header s kopírováním, Firmy: @ 300 / ✉ 1000, Uchazeči: @ 300 / ✉ 1000, Stav: Odeslána 22.11.2023 08:56 (zeleně), náhled e-mailu. Potvrzuje text; **rozchází se** mírně v tom, že text říká „počty odeslaných zpráv firmám a uchazečům (300 / 1000)“, ale screenshot ukazuje dvě různé ikony (@ 300, ✉ 1000) u obou skupin a stejné hodnoty pro firmy i uchazeče.

## Rozpory a otevřené otázky
- **Počty**: záložka „Odeslané (4)“, „125 698 zpráv“, 6 řádků, stránkování 1/3 – mock nekonzistence.
- **Ikony @ a ✉ v detailu**: nejsou v textu vysvětlené (pravděpodobně počet oslovených účtů vs. odeslaných e-mailů; hodnoty 300 / 1000 jsou shodné pro Firmy i Uchazeče).
- **Datum v seznamu odeslaných** je bez popisku, kdežto u K odeslání je „Poslední úprava“ – drobný rozdíl.
- **Filtr**: checkboxy jsou „Firmám“/„Uchazečům“, ale štítky v seznamu jsou „Uchazečům“/„Firmám“; není popsáno chování při zadání jen jednoho data nebo neplatného rozmezí.
- Není popsáno, zda detail odeslané zprávy umožňuje něco dalšího (kopírovat, přeposlat) – na screenshotu jen ikona kopírování v hlavičce.

## Poznámka pro krokovou vizualizaci
- `Admin → Zprávy → Odeslané (výpis)`.
- `Ikona filtru → Modal Filtry → [Firmám / Uchazečům] + [Datum od / Datum do] → Zobrazit → filtrovaný výpis`.
- `Klik řádek → Detail odeslané zprávy (Firmy @/✉, Uchazeči @/✉, Stav: Odeslána datum čas, náhled e-mailu)`.
- `Přepnutí tabu Odeslané ↔ K odeslání`; `＋ Nová zpráva → modal Nová zpráva`.

## Tooling potřeba v Atrium
- Entita odeslané zprávy s logem odeslání (timestamp, počet příjemců firem/uchazečů, stav) a filtrovatelný výpis (typ příjemce, datum od–do, řazení, stránkování).
- Zobrazení náhledu e-mailu a metadat (@ vs. ✉ počty) v detailu.
