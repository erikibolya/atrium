# Nastavení účtu

- **ID:** `business/muj-ucet-sUe/nastaveni-uctu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-uctu
- **Důvěryhodnost:** nízká – stránka je jen rozcestník s odstavcem zadání, bez screenshotu (0 obrázků) a dvě položky jsou výslovně „čeká na podklad“.

## Shrnutí
Rozcestník nastavení přihlášeného firemního účtu (vázaného na e-mail). Obsahuje změnu hesla, změnu e-mailu, správu notifikačních e-mailů, správu zařízení a zrušení účtu. Existuje proto, aby uživatel z jedné stránky „Můj účet“ dosáhl na všechny account-level akce.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** (řádný účet): vidí a používá všechny položky včetně změny e-mailu.
- **Podúčet**: nesmí měnit e-mail; ten mění admin v správě uživatelských účtů. Ostatní položky nejsou v textu omezené (u změny hesla není uvedeno).
- **Nepřihlášený**: na stránku se nedostane (rozcestník je součástí Můj účet); odhlášený odběr e-mailů řeší samostatná veřejná obrazovka popsaná ve stránce Správa zasílaných e-mailů.

## Obrazovky a stavy
- **Rozcestník Nastavení účtu** – seznam funkcí účtu:
  - Změna hesla – čeká na podklad.
  - Změna e-mailu – čeká na podklad.
  - Správa e-mailů (notifikace) – odkaz na stránku `sprava-zasilanych-e-mailu`.
  - Správa zařízení – odkaz na stránku `sprava-zarizeni`.
  - Zrušení účtu – odkaz na stránku `zruseni-uctu`.
- Žádný screenshot neexistuje, layout/barvy rozcestníku nelze doložit (0 obrázků).

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře Můj účet → Nastavení účtu → zobrazí se seznam funkcí účtu.
2. Klik „Správa e-mailů (notifikace)“ → otevře se obrazovka přepínačů notifikačních e-mailů.
3. Klik „Správa zařízení“ → otevře se seznam přihlášených zařízení.
4. Klik „Zrušení účtu“ → otevře se několikařázové potvrzení zrušení účtu.
5. Položky „Změna hesla“ a „Změna e-mailu“ → v zadání zatím bez podkladu (chování neurčeno).
6. Větev podúčet: pokus o změnu e-mailu není povolen; e-mail mění admin v správě uživatelských účtů.

## Formuláře, pole a tabulky
Žádné formuláře ani tabulky na této stránce; pouze seznam odkazů.

## Pravidla a validace
- Nastavení patří ke konkrétnímu účtu (e-mailu), ne k firmě jako celku.
- Podúčet nesmí měnit e-mail; změna e-mailu patří adminovi (správa uživatelských účtů).
- Změna hesla a změna e-mailu jsou zatím „čeká na podklad“ (nedefinované UI i validace).

## Navigace a vazby
- Do: Můj účet → Nastavení účtu.
- Odkazy ven: Správa zasílaných e-mailů, Správa zařízení, Zrušení účtu (všechny v knize Můj účet).
- Pozn.: ostatní stránky (Správa e-mailů, Správa zařízení) odkazují „Nastavení účtu“ na URL `/books/muj-ucet-sUe/page/rozcestnik`, zatímco tato stránka má slug `nastaveni-uctu` – viz Rozpory.

## Data a entity
Firemní uživatelský účet (e-mail), podúčet, admin účtu; nastavení notifikací, seznam zařízení, stav zrušení účtu.

## Obrázky (co na nich skutečně je)
Stránka nemá žádné obrázky (0). Kontaktní list neexistuje.

## Rozpory a otevřené otázky
- Rozpor v odkazech: tato stránka má URL `.../page/nastaveni-uctu`, ale stránky Sprava e-mailů i Sprava zařízení odkazují „Nastavení účtu“ na `.../page/rozcestnik`. Jde nejspíš o dvě různé/duplicitní stránky nebo přesunutý slug – v BookStacku je potřeba ověřit, která je kanonická.
- „Změna hesla“ a „Změna e-mailu“ nemají žádné zadání (čeká na podklad) – chybí UI, validace, chybové stavy.
- Není popsáno, kdo je „admin“ (admin účtu vs. admin portálu) a kde přesně je „správa uživatelských účtů“.
- Není popsáno, které položky vidí podúčet (jen zákaz změny e-mailu je explicitní).

## Poznámka pro krokovou vizualizaci
Uzly: `Můj účet → Nastavení účtu (rozcestník)` s hranami na `Správa zasílaných e-mailů`, `Správa zařízení`, `Zrušení účtu`; dva uzly `Změna hesla (čeká na podklad)` a `Změna e-mailu (čeká na podklad)` označené jako nehotové; hrana `Změna e-mailu` podmíněná rolí: řádný uživatel OK, `Podúčet → zamítnuto / mění admin`.

## Tooling potřeba v Atrium
Jednoduchý rozcestník (seznam odkazů na podstránky) s možností označit položky jako nehotové (čeká na podklad) a s vazbou na roli účtu (řádný uživatel vs. podúčet).
