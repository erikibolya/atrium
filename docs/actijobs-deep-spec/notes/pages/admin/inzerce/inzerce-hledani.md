# Inzerce – Hledání

- **ID:** `admin/inzerce/inzerce-hledani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-hledani
- **Důvěryhodnost:** vysoká – jeden čitelný screenshot celého modálního formuláře (`inz-hledani.png`) + přesný text; oprávnění a chování při odeslání jsou popsány jen rámcově.

## Shrnutí
Formulář hledání pracovních nabídek v administraci (Admin → Inzerce → Upravit hledání). Chová se stejně jako hledání na Public (profese/obory, klíčové slovo, inzerent, lokalita/mapa, minimální mzda, úvazek, další filtry), ale **není zde** „Uložené hledání“ ani „ActiAgent“. Dole je tlačítko „Zobrazit 236 514 nabídek“, které výsledky zobrazí ve výpisu.

## Aktéři a oprávnění
- Přihlášený admin v sekci Inzerce.
- Může vyplnit/upravit filtry a zobrazit výsledky; nemůže ukládat hledání ani vytvořit ActiAgenta (na rozdíl od Public).

## Obrazovky a stavy
**Obrazovka (modal/overlay „Hledání“, obr. 1):**
- Bílá karta na světle šedém pozadí (overlay přes výpis), v hlavičce vlevo tučně **Hledání**, vpravo kulaté teal tlačítko s bílým křížkem (zavření), oddělovací linka.
- Sekce oddělené linkami:
  1. **Jakou hledám práci**: velký input s ikonou kufříku vlevo, placeholder `- Vyberte profese nebo obory -` a podtext `např. Administrativa, Kuchař, Technik ve slévárenství ...`; vpravo ikona lupy. Pod inputem dva dashed/outline chipy s „+“: `Klíčové slovo`, `Inzerent`.
  2. **Kde hledám práci**: input s ikonou pin, placeholder `- Vyberte lokalitu -` a podtext `Z domova, Praha, okres Kolín, Zlínský kraj ...`; vpravo lupa a samostatné čtvercové tlačítko s ikonou cíle (výběr na mapě / moje poloha).
  3. **Mzda a úvazek** (rozbalovací hlavička s ikonou bankovky, na screenshotu otevřená): podsekce **Minimální mzda** – vpravo dvě selecty `CZK` a `Měsíc`; mřížka pill tlačítek: `Nezáleží` (vybrané – teal rámeček), `Od 5 000 Kč`, `Od 10 000 Kč`, `Od 15 000 Kč`, `Od 20 000 Kč`, `Od 25 000 Kč`, `Od 30 000 Kč`, `Od 40 000 Kč`, `Od 50 000 Kč`, `Od 60 000 Kč`, `Od 80 000 Kč`, `Od 100 000 Kč`. Podsekce **Pracovní úvazek** – radio přepínače: `Nezáleží` (vybrané), `Plný úvazek`, `Zkrácený úvazek/Brigáda`.
  4. **Další filtry** (rozbalovací hlavička s ikonou filtru, na screenshotu sbalená/rozbalená jako řádek chipů): chipy s „+“: `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta`.
- Dole oddělený fixní footer s velkým plným teal tlačítkem s ikonou lupy: **Zobrazit 236 514 nabídek**.
- Text uvádí, že hledání se chová stejně jako na Public, jen bez Uloženého hledání a ActiAgenta.

## Uživatelský průběh (kroky)
1. Admin na Výpisu inzerce klikne na **Upravit hledání** → otevře se overlay **Hledání** (obr. 1) s přednastavenými/aktuálními filtry.
2. **Jakou hledám práci:** klik do pole → výběr profesí/oborů (našeptávač/slovník); případně klik na chip `Klíčové slovo` nebo `Inzerent` → rozvine se zadání klíčového slova / výběr inzerenta (obsah chipů není na screenshotu).
3. **Kde hledám práci:** klik do pole → výběr lokality; klik na ikonu cíle → výběr na mapě / aktuální poloha.
4. **Mzda a úvazek:** klik na pill minimální mzdy (single-choice, výchozí `Nezáleží`) + volba měny `CZK` a období `Měsíc`; volba radio úvazku (`Nezáleží` / `Plný úvazek` / `Zkrácený úvazek/Brigáda`).
5. **Další filtry:** klik na chipy `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta` → rozbalí se výběr hodnot daného filtru (nevyobrazeno).
6. Klik na **Zobrazit 236 514 nabídek** → aplikace přejde na Výpis nabídek s výsledky odpovídajícími filtrům (stránka `inzerce-vypis`). Počet na tlačítku je živě vázaný na filtry (dle textu Public chování).
7. Klik na teal X → zavření bez aplikace (pravděpodobně návrat na výpis s původními filtry).

## Formuláře, pole a tabulky
- **Jakou hledám práci:** výběr profesí/oborů (placeholder `- Vyberte profese nebo obory -`, nápověda `např. Administrativa, Kuchař, Technik ve slévárenství ...`), chipy `+ Klíčové slovo`, `+ Inzerent`.
- **Kde hledám práci:** výběr lokality (placeholder `- Vyberte lokalitu -`, nápověda `Z domova, Praha, okres Kolín, Zlínský kraj ...`), tlačítko mapy.
- **Minimální mzda:** pill volby `Nezáleží`, `Od 5 000 Kč` … `Od 100 000 Kč` (12 options, krok 5 000 do 30 000, pak 40/50/60/80/100k); select měny `CZK`, select období `Měsíc`.
- **Pracovní úvazek:** radio `Nezáleží`, `Plný úvazek`, `Zkrácený úvazek/Brigáda`.
- **Další filtry:** `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta`.
- **CTA:** `Zobrazit 236 514 nabídek`.

## Pravidla a validace
- Chování shodné s Public hledáním; záměrně chybí `Uložené hledání` a `ActiAgent` (a jeho stavy).
- Minimální mzda je single-choice (None = `Nezáleží`).
- Pracovní úvazek je single-choice radio (výchozí `Nezáleží`).
- Počet v CTA tlačítku se mění podle aktuálně zvolených filtrů (236 514 v mocku).
- Měna je omezena na `CZK` (select), období `Měsíc` (select).

## Navigace a vazby
- Vstup: `Inzerce – Výpis` tlačítkem `Upravit hledání`.
- Odeslání CTA → `Inzerce – Výpis` s výsledky.
- Zavření X → zpět na `Inzerce – Výpis`.
- Související: `Inzerce – Výpis` (a dále `Inzerce – Detail nabídky`).
- Poznámka: screenshot neobsahuje admin shell – jde o samostatný overlay/modal.

## Data a entity
- **Filtr hledání:** profese/obory[], klíčové slovo, inzerent, lokalita (vč. Z domova / mapa), minimální mzda + měna + období, pracovní úvazek, vzdělání, smluvní vztah, vhodné pro, typ inzerenta.
- **Výsledková množina:** počet nabídek (236 514 v mocku).

## Obrázky (co na nich skutečně je)
1. **Inzerce – hledání** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-hledani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-hledani.png – overlay „Hledání“ s teal X: sekce Jakou hledám práci (kufřík, profese/obory, chipy Klíčové slovo/Inzerent), Kde hledám práci (pin, lokalita, lupa, tlačítko cíle), Mzda a úvazek (Minimální mzda + selecty CZK/Měsíc + 12 pill voleb, Pracovní úvazek 3 radio), Další filtry (4 chipy), dole teal CTA „Zobrazit 236 514 nabídek“. Potvrzuje text; navíc ukazuje přesné hodnoty voleb, selecty CZK/Měsíc, ikonu mapy a počet v CTA.

## Rozpory a otevřené otázky
- Text říká „Pracovní úvazek (Nezáleží, Plný úvazek, Zkrácený úvazek/Brigáda)“ – na screenshotu jsou to radio tlačítka, potvrzeno.
- Text zmiňuje „výběr na mapě“ – na screenshotu je jen ikona cíle (zaměřovač) vedle lupy; mapa samotná není vyobrazena.
- Nejsou vyobrazeny rozbalené filtry `Klíčové slovo`, `Inzerent`, `Vzdělání`, `Smluvní vztah`, `Vhodné pro`, `Typ inzerenta` – neznáme jejich hodnoty ani validace.
- Chybí chování při nevyplnění (odeslání prázdného hledání), minimální délka klíčového slova, chování při 0 výsledcích, a zda se filtry pamatují mezi otevřeními.
- Počet 236 514 je v rozporu s 35 697 na Výpisu (mock data).

## Poznámka pro kroková vizualizace
- `Inzerce – Výpis` → klik `Upravit hledání` → `Inzerce – Hledání (overlay)`.
- `Hledání` → klik `Jakou hledám práci` → `Výběr profesí/oborů`; klik `+ Klíčové slovo` → `Zadání klíčového slova`; klik `+ Inzerent` → `Výběr inzerenta`.
- `Hledání` → klik `Kde hledám práci` → `Výběr lokality`; klik ikona cíle → `Výběr na mapě`.
- `Hledání` → výběr min. mzdy (radio/pill) + CZK/Měsíc; výběr úvazku (radio) → přepočet CTA `Zobrazit N nabídek`.
- `Hledání` → klik `Další filtry` (Vzdělání / Smluvní vztah / Vhodné pro / Typ inzerenta) → výběr hodnot.
- `Hledání` → klik `Zobrazit N nabídek` → `Inzerce – Výpis (výsledky)`; klik X → `Inzerce – Výpis`.

## Tooling potřeba v Atrium
- Formulářový engine pro overlay s sekcemi, chipy „+“ (rozbalovací filtry), pill single-choice, radio a selecty; vazba počtu v CTA na stav filtrů.
- Datový model filtrů (obory, klíčové slovo, inzerent, lokalita vč. Z domova a mapy, mzda/měna/období, úvazek, další 4 filtry) a sdílení s Výpisem.
- Mock dataset pro výpočet počtu nabídek; rozlišení admin vs public režim (skrýt Uložené hledání / ActiAgent).
- Krokový editor s overlay vrstvou a větvením na rozbalovací chipy.
