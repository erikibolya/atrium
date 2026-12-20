# Levé menu – finální podoba

- **ID:** `admin/navigace-adminu/leve-menu-finalni-podoba`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/leve-menu-finalni-podoba
- **Důvěryhodnost:** vysoká – screenshot `inzr-leve-menu-v3.png` přesně odpovídá textovému výčtu položek, pořadí i aktivnímu stavu `Nastavení`; hover, responzivita a role doloženy nejsou (uvedeno i v textu).

## Shrnutí
Finální podoba **levého menu administrace**, společné pro všechny admin stránky a pro rozcestníky Nastavení a Datové zdroje. Svislý seznam 10 položek v pevném pořadí; aktivní položka je tyrkysově podbarvená s bílým textem, neaktivní mají tyrkysový text na bílém pozadí. V rozcestnících je aktivní vždy `Nastavení`.

## Aktéři a oprávnění
- Přihlášený administrátor napříč admin shelvem (společná navigační komponenta).
- Viditelnost položek podle rolí není v podkladech řešena (otevřený bod).

## Obrazovky a stavy
**Levé menu (obr. 1 `inzr-leve-menu-v3.png`):**
- Svislý seznam na bílém pozadí, bez ikon, badge, podpoložek a bez oddělovačů.
- Pořadí shora dolů: `Dashboard`, `Tikety`, `Inzerenti`, `Uchazeči`, `Inzerce`, `Účetnictví` (v screenshotu `Učetnictví`), `Promo kódy`, `Zprávy`, `Služby`, `Nastavení`.
- Neaktivní položky: teal/tyrkysový text, bez pozadí, vlevo odsazené.
- Aktivní položka `Nastavení`: plnobarevný teal obdélník přes celou šířku menu, bílý tučný text.
- Chování: v rozcestnících (Nastavení, Datové zdroje) je aktivní vždy `Nastavení`.
- V podkladech nejsou: ikony, badge, podpoložky, hover stav, responzivní chování.

**Admin shell (z textu stránky a ze sousedních screenshotů rozcestníků):**
- Topbar nahoře: vlevo `Logo napis`, vpravo `Oznámení` a `Odhlášení`.
- Vlevo pod topbarem toto menu; vpravo obsah stránky.

## Uživatelský průběh (kroky)
1. Admin je kdekoli v administraci → vidí stejné levé menu s 10 položkami ve stejném pořadí.
2. Klik na neaktivní položku (např. `Inzerce`, `Služby`, `Tikety`) → přechod do příslušného modulu, položka se stane aktivní (nový stav aktivního pruhu).
3. Klik na `Nastavení` → otevře se rozcestník Nastavení; v rozcestnících je aktivní `Nastavení`.
4. V rozcestníku `Datové zdroje` → zůstává aktivní `Nastavení` (dle textu), přestože obsah patří pod Datové zdroje.
- Hover, klávesová navigace, responzivní chování ani větvení podle rolí nejsou doloženy.

## Formuláře, pole a tabulky
- Nejde o formulář; navigační komponenta – 10 položek (label + aktivní/neaktivní stav).
- Žádné ikony, badge, podpoložky.

## Pravidla a validace
- Pořadí položek je na všech obrazovkách stejné.
- Aktivní položka = tyrkysové pozadí + bílý text; neaktivní = tyrkysový text na bílém pozadí.
- V rozcestnících je aktivní vždy `Nastavení`.
- Menu je společné pro všechny admin stránky a pro rozcestníky Nastavení i Datové zdroje.

## Navigace a vazby
- Položky menu: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví (Učetnictví), Promo kódy, Zprávy, Služby, Nastavení.
- Související stránky: `Rozcestník Nastavení`, `Rozcestník Datové zdroje`, `Nastavení`, `ActiJobs.Admin`.
- Poznámky k názvům: `Smluvní dokumenty` v rozcestníku = kapitola `Dokumenty` v knize Nastavení (stránky Smluvní dokumenty a Typy dokumentu); `Hostované služby (CRON)` jsou v rozcestníku, ale kapitola v knize Nastavení chybí; `Kurzy` v rozcestníku = kapitola `Měnové kurzy`; `Datové zdroje` mají vlastní kapitolu.

## Data a entity
- **Navigační položka admin menu**: label, pořadí, aktivní příznak, cílová stránka/modul.
- Moduly adminu: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví, Promo kódy, Zprávy, Služby, Nastavení.

## Obrázky (co na nich skutečně je)
1. **Levé menu administrace** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-leve-menu-v3.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-leve-menu-v3.png – úzký výřez bílého levého menu: teal texty `Dashboard`, `Tikety`, `Inzerenti`, `Uchazeči`, `Inzerce`, `Učetnictví`, `Promo kódy`, `Zprávy`, `Služby` a dole aktivní položka `Nastavení` (bílý tučný text na teal pruhu přes celou šířku). Potvrzuje text; ukazuje, že aktivní pruh nemá zaoblení a sahá od levého okraje.

## Rozpory a otevřené otázky
- V levém menu je `Učetnictví` bez diakritiky (správně „Účetnictví“).
- Položka je `Promo kódy`, modul se jinde jmenuje `Promokódy` – sjednotit.
- Názvy v rozcestnících vs kapitolách knihy Nastavení: `Kurzy` vs `Měnové kurzy`, `Smluvní dokumenty` vs `Dokumenty`, `Profese a kategorie` vs `Profese`, chybějící kapitola pro `Hostované služby (CRON)`.
- Chybí dle dokumentace: hover stav, klávesová navigace, responzivita, viditelnost podle rolí, ikony/badge (nejsou v podkladech).
- V některých starších screenech (např. admin/inzerce) menu obsahovalo jen 8 položek + `Uživatelé` dole; tato finální verze má 10 položek včetně `Zprávy` a `Služby` a bez `Uživatelé`.

## Poznámka pro kroková vizualizace
- `Admin shell` → render `Levé menu (10 položek, aktivní = aktuální modul)`.
- `Levé menu` → klik `Nastavení` → `Rozcestník Nastavení (aktivní Nastavení)`.
- `Levé menu` → klik `Služby` → `Služby – přehled/stránky (aktivní Služby)`.
- `Levé menu` → klik `Inzerce` / `Inzerenti` / `Uchazeči` / `Tikety` / `Zprávy` / `Promo kódy` / `Účetnictví` / `Dashboard` → příslušný modul (aktivní pruh se přesune).
- `Rozcestník Nastavení` → `Datové zdroje` → `Rozcestník Datové zdroje (aktivní stále Nastavení)`.

## Tooling potřeba v Atrium
- Sdílená admin shell šablona s levým menu: definice pořadí položek, aktivní stav (teal pruh + bílý tučný text), bez ikon/badge; konfigurovatelné, které položky jsou v daném modulu aktivní (u rozcestníků vždy Nastavení).
- Topbar (`Logo napis`, `Oznámení`, `Odhlášení`) pro kompletní admin screenshoty.
- Evidence známých odchylek názvů (`Učetnictví`, `Promo kódy`) a mapování rozcestník → kapitola knihy.
