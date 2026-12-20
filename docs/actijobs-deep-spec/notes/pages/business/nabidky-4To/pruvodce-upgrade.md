# Průvodce (upgrade)

- **ID:** `business/nabidky-4To/pruvodce-upgrade`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/pruvodce-upgrade
- **Důvěryhodnost:** nízká (stránka obsahuje jen odložené zadání a placeholder „!!DOPLNIT!!“, žádné screenshoty; nejde o popis aktuální obrazovky, ale budoucího upgradu)

## Shrnutí
Stránka dokumentuje odloženou budoucí funkci: tvorbu nabídky průvodcem krok za krokem (jako e-shopový košík) místo současné jednostránkové Nové nabídky. V aktuální verzi se nic z toho neděje – nová nabídka se vytváří na jedné stránce (viz Nová nabídka – stránka). Zadání průvodce má vzniknout až s upgradem.

## Aktéři a oprávnění
- Budoucí přihlášený uživatel firmy (stejný jako dnes u Nové nabídky).
- Zadání je zatím neúplné („!!DOPLNIT!!“), oprávnění nejsou řešena.

## Obrazovky a stavy
- **Aktuální stav (dnes):** žádný průvodce neexistuje; Nová nabídka = jedna stránka s devíti sekcemi (viz `Nová nabídka – stránka`). Tato stránka nemá žádné obrázky.
- **Plánovaný upgrade (zadání):** po kliknutí na „Nová nabídka“ se uživatel dostane do průvodce vytvořením nabídky – jako průchod e-shopovým košíkem:
  - Nahoře jsou kroky (step indikátor).
  - Lze klikat do budoucna i do minulosti (volná navigace mezi kroky).
  - Korektně vyplněné kroky dostanou akcent (např. fajfku).
  - V poslední sekci lze nabídku uložit do konceptů nebo inzerovat.
  - Sekce průvodce: Základní údaje, Místo práce, Popis, Parametry práce, Vzdělání, praxe a znalosti, Mzda a benefity, Inzerent a kontakt.

## Uživatelský průběh (kroky)
Budoucí (upgrade, nikoli aktuální stav):
1. Uživatel klikne na „Nová nabídka“ → místo jednostránkového formuláře se otevře průvodce s krokem 1 (Základní údaje) a nahoře stepperem kroků.
2. Uživatel vyplní krok → po korektním vyplnění krok dostane akcent (fajfku).
3. Uživatel může kliknout na jiný krok vpřed i vzad (volná navigace budoucími i minulými kroky).
4. Kroky: Základní údaje → Místo práce → Popis → Parametry práce → Vzdělání, praxe a znalosti → Mzda a benefity → Inzerent a kontakt (dohromady 7 sekcí sdružujících oblasti; oproti dnešním 9 sekcím).
5. V poslední sekci uživatel zvolí „Uložit do konceptů“ nebo „Inzerovat“.

Aktuální stav: klik na „Nová nabídka“ → jednostránkový formulář (Nová nabídka – stránka), žádný stepper.

## Formuláře, pole a tabulky
Zadání neobsahuje konkrétní pole – jen názvy budoucích sekcí: Základní údaje, Místo práce, Popis, Parametry práce, Vzdělání, praxe a znalosti, Mzda a benefity, Inzerent a kontakt. Akce v posledním kroku: Uložit do konceptů / Inzerovat. Nahoře step indikátor s akcentem (fajfkou) u korektně vyplněných kroků.

## Pravidla a validace
- „Tvorba nabídky průvodcem (krok za krokem) je odložena na upgrade.“
- „V aktuální verzi se nová nabídka vytváří na jedné stránce – viz Nová nabídka – stránka.“
- „!!DOPLNIT!! Zadání průvodce vznikne až s upgradem.“
- Plánované chování: korektně vyplněné kroky dostanou akcent; lze klikat do budoucnosti i minulosti; v poslední sekci lze uložit do konceptů nebo inzerovat.
- Konkrétní validační pravidla průvodce nejsou zadána.

## Navigace a vazby
- Související/odkaz: `Nová nabídka – stránka` (aktuální řešení).
- Plánováno: z „Nová nabídka“ do průvodce; průvodce → poslední krok → Uložit do konceptů / Inzerovat.

## Data a entity
Nabídka (stejné entity jako u Nové nabídky – Základní údaje, Místo práce, Popis, Parametry práce, Vzdělání, praxe a znalosti, Mzda a benefity, Inzerent a kontakt); stav průvodce (aktuální krok, vyplněnost kroků / fajfky).

## Obrázky (co na nich skutečně je)
Stránka neobsahuje žádné obrázky (0 obrázků).

## Rozpory a otevřené otázky
- Stránka je záměrně neúplná: „!!DOPLNIT!! Zadání průvodce vznikne až s upgradem.“ – chybí kompletní zadání, obrazovky, validace.
- Není jasné, zda má průvodce nahradit, nebo doplňovat současnou jednostránkovou Novou nabídku (text říká, že dnes je jednostránková a průvodce je odložen na upgrade).
- Počet/pojmenování sekcí průvodce (7) se liší od dnešních 9 sekcí (např. „Vzdělání, praxe a znalosti“ spojuje Vzdělání, praxe + Znalost jazyků; chybí samostatné „Řidičské oprávnění“ – možná součást Parametrů práce, není uvedeno).
- Není řečeno, zda průvodce bude dostupný i pro úpravu existující nabídky, nebo jen pro novou.

## Poznámka pro kroková vizualizace
- `Výpis nabídek / Nová nabídka (dnes)` → klik „+ Nová nabídka“ → `Nová nabídka – stránka (9 sekcí, bez průvodce)`.
- Budoucí větev (upgrade, odloženo): `Nová nabídka` → `Průvodce krok 1: Základní údaje` → `Místo práce` → `Popis` → `Parametry práce` → `Vzdělání, praxe a znalosti` → `Mzda a benefity` → `Inzerent a kontakt` → `Poslední krok: Uložit do konceptů / Inzerovat`.
- V rámci průvodce hrany: `Krok vyplněn korektně` → `Akcent (fajfka)`; `Klik na krok vpřed/vzad` → `Přechod na jiný krok`.
- Poznámka: v diagramu označit jako plánované/odložené (upgrade), ne aktuální stav.

## Tooling potřeba v Atrium
- Step/wizard komponenta se stepperem kroků (klikatelné vpřed i vzad, stav vyplněno = fajfka/akcent) – zatím jen jako budoucí/plánovaná varianta.
- Možnost v modelu označit obrazovku/feature jako „odloženo na upgrade / neimplementováno“ a vést aktuální stav (jednostránkový formulář) jako výchozí.
- Mapování sekcí průvodce na sekce formuláře (pro pozdější migraci).
