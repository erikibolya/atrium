# Správa zasílaných e-mailů

- **ID:** `business/muj-ucet-sUe/sprava-zasilanych-e-mailu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zasilanych-e-mailu
- **Důvěryhodnost:** střední – text i dva nové screenshoty (2026-12) jsou konzistentní v obsahu; rozcházejí se v drobnostech („ve všech dnech“ vs. screenshot, dvě různé hlavičky/patičky).

## Shrnutí
Obrazovka nastavení, které e-maily má firemní účet dostávat. Přístupná z Můj účet → Nastavení účtu → Správa zasílaných e-mailů. Existuje ve dvou režimech: přihlášený uživatel (v Business shellu) a nepřihlášený/odhlášený odběr (samostatná veřejná stránka s tlačítkem „Přejít na hlavní stránku“).

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – vidí přepínače a může měnit odběry (kromě systémových e-mailů, které nelze zakázat).
- **Nepřihlášený uživatel / odhlášený odběr** (např. po kliknutí na „Zrušit odběr emailů“ v e-mailu, nebo přihlášen jako jiný uživatel) – vidí stejné nastavení, ale bez Business hlavičky/patičky a s tlačítkem „Přejít na hlavní stránku“; nad stránkou je zobrazen e-mail, kterého se nastavení týká.
- **Systémové e-maily** – nelze zakázat (žádný přepínač).

## Obrazovky a stavy
### 1. Přihlášený uživatel – Business
Dokázáno obrázkem 1 (`nast-email-business-v2.png`).
- Hlavička: logo „ActiJobs Business“ (modro-zelený kruh + „ActiJobs“ a růžové „Business“) vlevo, vpravo user pill „frantisek.novak“ s ikonou uživatele a hamburger menu.
- Breadcrumb: `ActiJobs - Můj účet - Nastavení účtu - Správa zasíláných emailů` (aktivní je „Můj účet“, ostatní odkazy).
- Layout: tři bílé karty na světle šedém pozadí, každá s nadpisem odděleným linkou:
  1. **Systémové emaily** – bez přepínače, popis: „Systémové emaily jsou emaily, které z vlastní povahy nejdou zakázat z důvodu funkčnosti portálu (například registrační email nebo email na změnu hesla) nebo emaily, které vás informují o ukončení některých vašich zakoupených služeb“.
  2. **Informační emaily** – v hlavičce karty přepínač (vizuálně bílý/obtažený = vypadá vypnutě, i když podpoložky jsou zapnuté – viz Rozpory), pod ním řádky „Slevové kódy a akce“ a „Nové funkce a produkty“, každý s teal přepínačem (zapnuto).
  3. **Funkční emaily** – přepínač v hlavičce (teal = zapnuto) a řádek „Oznámení o nových odpovědích uchazečů“ s teal přepínačem.
- Patička: odkaz „Staň se naším fanouškem“ s FB ikonou, pod ním patičkové odkazy „Pro firmy“ (aktivní teal tlačítko), „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“ a logo ActiUnit.

### 2. Nepřihlášený uživatel / odhlášený odběr
Dokázáno obrázkem 2 (`nast-email-business-unauthed.png`).
- Bez ActiJobs/Business hlavičky i bez patičky s odkazy. Nahoře vlevo nadpis „Nastavení zasílaných emailů“ a pod ním e-mail účtu `jasoe.danecek@seznam.cz`; vpravo nahoře teal tlačítko „Přejít na hlavní stránku“.
- Stejné tři karty se stejnými texty a přepínači (Systémové bez přepínače; Informační – přepínač v hlavičce opět bílý/obtažený, dvě podpoložky teal; Funkční – přepínač v hlavičce i jediná položka teal).
- Dole šedý box s firemními údaji: „©2023 ActiJobs.com / ActiUnit s.r.o., Kaprova 42/14, 110 00 Praha 1, Česká Republika / IČO: 24736759, DIČ: CZ24736759“.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel: Můj účet → Nastavení účtu → klik „Správa e-mailů (notifikace)“ → otevře se obrazovka s třemi kartami.
2. Uživatel přepne přepínač u položky („Slevové kódy a akce“, „Nové funkce a produkty“, „Oznámení o nových odpovědích uchazečů“) → systém uloží volbu odběru (reakce/ukládání není na screenshotu vidět).
3. Systémové emaily: uživatel nemá přepínač → nelze je vypnout.
4. Nepřihlášený / odhlášený: klik na „Zrušit odběr emailů“ v e-mailu → otevře se veřejná varianta se stejným nastavením a e-mailem `jasoe.danecek@seznam.cz` → uživatel může přepnout odběry → klik „Přejít na hlavní stránku“ → návrat na hlavní stránku portálu.
5. Větev „přihlášen jako jiný uživatel“: text říká, že se zobrazí stejné nastavení pro toho druhého uživatele (bez dalšího popisu, jak se k němu dostane).

## Formuláře, pole a tabulky
- Karty/sekce:
  - **Systémové emaily** – informativní text, bez ovládacích prvků.
  - **Informační emaily** – skupinový přepínač + položky:
    - „Slevové kódy a akce“ – toggle on/off.
    - „Nové funkce a produkty“ – toggle on/off.
  - **Funkční emaily** – skupinový přepínač + položka:
    - „Oznámení o nových odpovědích uchazečů“ – toggle on/off.
- Všechny toggle jsou v screenshotu ve stavu ON (teal) kromě skupinového toggle u „Informační emaily“, který je bílý s obrysem.

## Pravidla a validace
- Systémové e-maily (registrace, změna hesla, ukončení zakoupených služeb) jsou povinné a nelze je zakázat.
- Informační e-maily = marketingové (slevové kódy a akce, nové funkce a produkty), lze vypnout.
- Funkční e-maily = „Oznámení o nových odpovědích uchazečů“ (notifikace odpovědí na inzeráty), lze vypnout.
- Nastavení se týká účtu (e-mailu) – ve veřejném režimu je e-mail zobrazen pod nadpisem.
- Není popsáno, zda má skupinový přepínač vztah k podpoložkám (master switch) a jaký je rozdíl mezi jeho stavem a stavem podpoložek.

## Navigace a vazby
- Do: Můj účet → Nastavení účtu → Správa zasíláných e-mailů; z e-mailu odkazem „Zrušit odběr emailů“ (veřejný režim).
- Z veřejného režimu: tlačítko „Přejít na hlavní stránku“ → hlavní stránka.
- Související: Správa zařízení, Nastavení účtu.

## Data a entity
Uživatelský/firemní účet (e-mail), e-mailové kategorie (systémové / informační / funkční), položky odběru a jejich boolean stav (zapnuto/vypnuto), odhlašovací odkaz z e-mailu ( unsubscribe token – není popsán).

## Obrázky (co na nich skutečně je)
1. **Správa zasílaných e-mailů – Business** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/nast-email-business-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-email-business-v2.png – přihlášený Business shell, tři karty, toggly, breadcrumb „Správa zasíláných emailů“. Potvrzuje text.
2. **Správa zasílaných e-mailů – nepřihlášený** – `.../2026-12/nast-email-business-unauthed.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/nast-email-business-unauthed.png – veřejná varianta „Nastavení zasílaných emailů“, e-mail účtu, tlačítko „Přejít na hlavní stránku“, firemní box ©2023. Potvrzuje text.

## Rozpory a otevřené otázky
- Název: stránka i nadpis tvrdí „Správa zasílaných e-mailů“, screenshot breadcrumb i veřejný nadpis mají „zasíláných emailů“ (krátké í) – sjednotit.
- Skupinový přepínač u „Informační emaily“ je na obou screenech vizuálně vypnutý (bílý obrys), ale podpoložky jsou zapnuté (teal). Není vysvětleno chování master toggle (tri-state? nezávislý? jen dekorativní?).
- Text říká, že veřejná varianta je pro „uživatele, který není přihlášen nebo je přihlášen jako jiný uživatel“ – není popsáno, jak se pozná/ověří vlastník odkazu (token v URL?) a zda lze nastavení měnit bez přihlášení.
- Chybí popis ukládání (auto-save po přepnutí? žádné tlačítko Uložit na screenshotu) a chybových stavů.
- V obrázku 1 je „Copyright © 2015 ActiUnit s.r.o.“, v obrázku 2 „©2023 ActiJobs.com“ – různé patičky (starší vs. novější screenshot).

## Poznámka pro krokovou vizualizaci
Uzly: `Můj účet → Nastavení účtu → Správa zasíláných e-mailů (přihlášený)`; `Karta Systémové emaily (bez toggle)`; `Karta Informační emaily → Slevové kódy a akce / Nové funkce a produkty`; `Karta Funkční emaily → Oznámení o nových odpovědích uchazečů`; `Odkaz „Zrušit odběr emailů“ v e-mailu → Veřejné nastavení (nepřihlášený)`; `Tlačítko Přejít na hlavní stránku → Hlavní stránka`. Hrany: přepnutí toggle → uložení stavu on/off; pokus o vypnutí systémového e-mailu nemá uzel (nelze).

## Tooling potřeba v Atrium
Karty s přepínači (toggle) vázanými na stav účtu, read-only sekce (systémové e-maily bez ovládacího prvku), veřejná varianta obrazovky bez shellu s e-mailem účtu a tlačítkem pro návrat na hlavní stránku; potřeba doložit chování skupinového přepínače (master toggle).
