# Inzertní profil

- **ID:** `business/podklady/inzertni-profil`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/podklady/page/inzertni-profil
- **Důvěryhodnost:** vysoká pro flow (56 screenshotů pokrývá celý životní cyklus nastavení, editace, loga i chyb); nízká pro textovou specifikaci (stránka obsahuje jen názvy sekcí/obrazků bez popisného textu) a v datech jsou nekonzistence (KFC vs Amrest, různé názvy firem)

## Shrnutí
Sada podkladových screenshotů k obrazovce `Detail profilu` inzertního profilu (v knize Podklady, bez doprovodného textu). Pokrývá nastavení profilu (aktivace/deaktivace/smazání), menu Možnosti a Úprava základních údajů, změnu Firma (včetně ukončení aktivních nabídek), změnu Název profilu (dle firmy / vlastní se schvalovacím procesem), Úprava dalších údajů (typ profilu, počet zaměstnanců, obory činností), správu loga (přidání, úprava, ořez 1:1/2:1, mazání, zablokované logo) a chybové stavy na Detailu profilu (neschválený název, zablokované logo, neschválené odblokování loga).

## Aktéři a oprávnění
- Přihlášený Business uživatel (na detailu screenshotů chip `frantisek.navak`), správce inzertního profilu společnosti.
- Akce jsou vázané na stav profilu:
  - aktivní profil → `Deaktivovat`, `Smazat`;
  - neaktivní profil → `Aktivovat`, `Smazat`;
  - profil čekající na schválení (název/loga) → `Aktivovat` / `Smazat` disabled s oranžovou hláškou „…bude možné až po schválení profilu“; v menu Možnosti disabled `Firma` a `Název profilu` („Možné až po schválení názvu profilu“).
- Vlastní název a nové logo po zablokování podléhají schválení (max. 24 h ve všední dny); během schvalování nelze název/logo měnit ani mazat.

## Obrazovky a stavy
Jednotlivé obrazovky/Modály (všechny screenshoty jsou modální okna na šedém pozadí, kromě detailu profilu):

1. **Detail profilu** (obr. 54–56): hlavička ActiJobs, breadcrumb `ActiJobs - Účet společnosti - Inzertní profily - Detail profilu` (obr. 54) / `ActiJobs - Účet společnosti - Inzertní profil` (obr. 55–56). Nahoře červený error banner. Bílá karta: vlevo nahoře název profilu (`KFC` / `Amrest a.s.`), vpravo zelený badge `Aktivní` (s fajfkou) + tlačítko s ozubeným kolem (Nastavení). Vlevo box s logem (AmRest) a dvěma malými tlačítky pod sebou (edit tužka, koš). Vpravo `Zobrazení loga` – checklist se třemi řádky a info ikonami: `V detailu inzerenta` (fajfka), `V inzerátu` (křížek), `Jako významný zaměstnavatel` (křížek). Sekce `Základní údaje` s ikonou dokumentu a tlačítkem edit (tužka): řádky `Název profilu` (`Amrest a.s.`), `Firma` (`Amrest a.s.`), `Typ profilu` (`Přímý zaměstnavatel`), `Počet zaměstnanců` (`1 000 - 1500`), `Obory` (`Gastronomie`). Dole vycentrované tlačítko `… Možnosti`.
   - Chybové bannery: `Název "KFC" nebyl schválen` + `Název profilu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.` (obr. 54); `Logo bylo zablokováno` + `Důvody a řešení naleznete zde` (odkaz, obr. 55); `Odblokování loga (nové logo) nebylo schváleno` + `Důvody a řešení naleznete zde` (obr. 56).
2. **Nastavení** (obr. 1–4): modal `Nastavení` s X; položky s ikonou:
   - aktivní: `Deaktivovat` (ikona napájení) / `Smazat` (koš);
   - neaktivní: `Aktivovat` / `Smazat`;
   - čeká na schválení: `Aktivovat` disabled + oranžově `Aktivace bude možná až po schválení profilu` a `Smazat` disabled + `Smazání bude možné až po schválení profilu` (obr. 3), případně `Aktivovat` disabled a `Smazat` aktivní (obr. 4).
3. **Aktivovat / Deaktivovat / Smazat profil** (obr. 5–10): potvrzení `Opravdu si přejete aktivovat/deaktivovat tento profil ?` / `Opravdu si přejete smazat tento profil ?`, jméno `Amrest a.s.`, tlačítka `Zpět` / `Pokračovat`; done modály s fajfkou: `Tento profil byl úspěšně aktivován` / `…deaktivován` / `…smazán`, `Ok`.
4. **Možnosti** (obr. 11–12): modal `Možnosti` – `Logo` (`Úprava nebo smazání loga`), `Firma` (`Výběr z vašich firem`), `Název profilu` (`Podle firmy nebo vlastní`), `Další údaje` (`Typ profilu, počet zaměstnanců a obory činnosti`). Varianta po odeslání názvu ke schválení (obr. 12): aktivní jen `Logo` a `Další údaje`, `Firma` a `Název profilu` disabled s oranžovou hláškou `Možné až po schválení názvu profilu`.
5. **Úprava základních údajů** (obr. 13–14): modal se třemi položkami `Firma`, `Název profilu`, `Další údaje`; varianta se schvalováním (obr. 14): `Firma` disabled `Úprava firmy bude možná až po schválení profil`, `Název profilu` disabled `Úprava názvu bude možná až po schválení profil`, `Další údaje` aktivní.
6. **Firma** (obr. 15–18): výběr firmy s oranžovým bannerem `Ukončení aktivních nabídek` / `Pokud změníte firmu a k inzertnímu profilu existují aktivní nabídky budou po jeho uložení ukončeny`; radio `Amrest a.s.` / `USAREST s.r.o.` (oba s `IČO: 25469874, DIČ: 25469874` – demo data), `Zpět` / `Pokračovat` (disabled dokud není změna, aktivní po výběru jiné firmy). Potvrzení: `Firma`, banner `Ukončení aktivních nabídek` s textem `Vzhledem k tomu že jste v inzertním profilu změnili firmu budou po jeho uložení ukončeny aktivní nabídky, které patří k tomuto profilu`, otázka `Opravdu si přejete změnit firmu u tohoto profilu ?`, název profilu `KFC`, přechod `Amrest s.r.o.` ↓ `USAREST s.r.o.`, checkbox `Souhlasím s ukončení aktivních nabídek tohoto profilu`, `Zpět` / `Změnit`. Done: `Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny`, `Restaurace Amrest`, `Amrest s.r.o.` ↓ `USAREST s.r.o.`, `Ok`.
7. **Úprava názvu profilu – Dle firmy** (obr. 19–23, 27): modal `Úprava názvu profilu`, pole `Název profilu` s info ikonou, přepínač záložek `Dle firmy` / `Vlastní`, radio nabídka `Amrest a.s.` / `Amrest`, `Zpět` / `Pokračovat` (disabled bez změny). Potvrzení `Opravdu si přejete upravit název u tohoto profilu ?` s přechodem `Amrest a.s.` ↓ `Amrest` (nebo `Restaurace Amrest`), `Zpět` / `Upravit`. Done `Název tohoto profilu byl úspěšně změněn` (resp. `…úspěšně upraven`), `Ok`.
8. **Úprava názvu – Vlastní** (obr. 24, 28–30): záložka `Vlastní` aktivní, input s názvem (`Restaurace Amrest`) a edit ikonou, `Zpět` / `Pokračovat`. U ověření (obr. 28–29): info box `Ověření názvu` – `Po kliknutí na tlačítko uložit bude vlastní název odeslán ke schválení. Název se schvaluje ve všední dny a trvá maximálně 24h Více info` (odkaz); pole `Název profilu *` (info ikona), `Odkaz k ověření` (placeholder `např. webové stránky`) + odkaz `+ Přidat další`, `Poznámka k ověření` (textarea), `Zpět` / `Pokračovat`. Done: `Vlastní název tohoto profilu byl odeslán ke schválení.`, `Amrest a.s.`, `Restaurace Amrest`, `Název bude možné upravit až po ukončení schvalovacího procesu`, `Ok`.
9. **Úprava dalších údajů** (obr. 31–36): modal `Uprava dalších údajů` (přesně tak, bez diakritiky v „Uprava“) s poli `Typ profilu *` (select `Přímý zaměstnavatel`), `Počet zaměstnanců *` (select `500 - 999`), `Obory činností *` (chip `Gastronomie a pohostinství` s ×), `Zpět` / `Uložit`.
   - `Typ profilu` (obr. 32): radio `Přímý zaměstnavatel` – `Zaměstnance sháníme pouze pro naší firmu jako přímý zaměstnavatel`; `Personální/pracovní agentura` – `Zaměstnance sháníme za účelem výkonu práce pro jinou právnickou/fyzickou osobu nebo pro jiného zaměstnavatele.`
   - Změna typu profilu (obr. 33–34): varování `Vzhledem k tomu že chcete upravit typ profilu je nutné ukončit všechny inzerované nabídky, které patří k tomuto profilu`, otázka `Opravdu si přejete ukončit všechny nabídky k tomuto profilu ?`, `KFC`, checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu`, `Zpět` / `Ukončit` (červené tlačítko); done `Inzerované nabídky tohoto profilu byly úspěšně ukončeny.`, `KFC`, `Přejít na úpravu typu profilu`.
   - `Počet zaměstnanců` (obr. 35): grid tlačítek s ikonou osoby: `0 - 9`, `10 - 19`, `20 - 49`, `50 - 99`, `100 - 249`, `250 - 499`, `500 - 999` (vybráno teal rám), `1000 - 1499`, `1500 - 1999`, `2 000 - 2 499`, `2 499 - 2 999` (překlep v rozsahu – překryv), `3 000 - 3 999`, `4 000 - 4 999`, `5 000 - 9 999`, `10 000 +`.
   - `Obory činností` (obr. 36): checkbox list `Administrativa` (zaškrtnuto), `Bankovnictví`, `Bezpečnost a ochrana`, `Cestovní ruch`, `Doprava`, `Ekologie a životní prostředí`, `Ekonomika a podnikové finance`, `Elektrotechnika`, `Energetika`, `Farmacie`, `Gastronomie a stravování`, `Hutnictví`… (seznam scrollovatelný) + `Uložit`.
10. **Logo** (obr. 37–53): přidání loga `Přidání loga` – dropzone `+ Nahrajte logo / jpg, jpeg, png`, limity `Maximální velikost souboru 5MB`, `Minimální velikost loga 300x300px`, `Zrušit`; po nahrání `Nahráné logo` – záložky `1:1` (vybráno) / `2:1`, náhled v ořezovém rámu, slider zoomu (mínus / plus), `Zpět` / `Pokračovat`; `Souhrn` – `Opravdu si přejete uložit toto logo ?` + náhled, `Zpět` / `Uložit`; done `Logo bylo úspěšně přidáno`, `Ok`.
    - Menu `Logo` (obr. 41, 46, 51): `Upravit` / `Smazat` / `Zpět`.
    - `Úprava loga` (obr. 42): aktuální logo + tlačítko `Upravit stávající logo`, dropzone `+ Nahrajte nové logo / jpg, jpeg, png`, limity, `Zrušit`; ořez `Úprava stávajícího loga` (`1:1`/`2:1`, slider, `Zpět`/`Pokračovat`); `Souhrn` confirm `Zpět`/`Uložit`; done `Logo bylo úspěšně uloženo`, `Ok`.
    - Zablokované logo (obr. 47–50): `Úprava loga` s aktuálním logem a červeným textem `Zablokované logo` (místo tlačítka Upravit), dropzone nové logo, `Zrušit`; `Nové logo` – ořez 1:1/2:1 (KFC), `Zpět`/`Pokračovat`; `Souhrn` s info boxem `Ověření nového loga` – `Vzhledem k tomu, že je původní logo zablokováno po kliknutí na tlačítko uložit bude logo odesláno ke schválení. Logo se schvaluje ve všední dny a trvá maximálně 24h. V průběhu schvalování není možné logo změnit nebo smazat.`, otázka `Opravdu si přejete uložit toto logo ?`, `Zpět`/`Uložit`; done `Logo bylo úspěšně uloženo`, `Ok`.
    - `Smazat logo` (obr. 52–53): `Opravdu si přejete smazat logo ?`, `Zrušit` / `Smazat` (červené); done `Logo bylo úspěšně smazáno`, `Ok`.

## Uživatelský průběh (kroky)
1. Uživatel na `Detail profilu` klikne na ozubené kolo → `Nastavení` → podle stavu:
   - `Deaktivovat` → potvrzení `Opravdu si přejete deaktivovat tento profil ?` → `Pokračovat` → done `Tento profil byl úspěšně deaktivován` → `Ok`.
   - `Aktivovat` → potvrzení → `Pokračovat` → done `Tento profil byl úspěšně aktivován` → `Ok`.
   - `Smazat` → potvrzení `Opravdu si přejete smazat tento profil ?` → `Pokračovat` → done `Tento profil byl úspěšně smazán` → `Ok`.
   - Pokud profil čeká na schválení → `Aktivovat`/`Smazat` disabled s oranžovou hláškou.
2. Klik na `Možnosti` (na detailu) → modal `Možnosti` (Logo / Firma / Název profilu / Další údaje; po odeslání názvu ke schválení jsou Firma a Název profilu disabled).
3. `Logo` → menu `Upravit`/`Smazat`/`Zpět`:
   - `Upravit` → `Úprava loga` → `Upravit stávající logo` → ořez 1:1/2:1 + zoom → `Pokračovat` → `Souhrn` → `Uložit` → done `Logo bylo úspěšně uloženo`.
   - Pokud je logo zablokované → místo Upravit červeně `Zablokované logo` → nahrát nové logo → ořez → `Souhrn` s info `Ověření nového loga` → `Uložit` → logo odesláno ke schválení → done `Logo bylo úspěšně uloženo`.
   - `Smazat` → `Opravdu si přejete smazat logo ?` → `Smazat` → done.
   - Přidání loga (prázdný profil): `Přidání loga` → nahrát soubor → ořez → `Souhrn` → `Uložit` → done `Logo bylo úspěšně přidáno`.
4. `Úprava základních údajů` → `Firma` / `Název profilu` / `Další údaje` (nebo přímo z `Možnosti`):
   - `Firma`: výběr jiné firmy → `Pokračovat` → potvrzení se seznamem přechodu a checkboxem `Souhlasím s ukončení aktivních nabídek tohoto profilu` → `Změnit` → done `Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny`.
   - `Název profilu`: záložka `Dle firmy` (radio ze seznamu variant) nebo `Vlastní` (input + ověření: název*, odkaz k ověření, poznámka) → `Pokračovat` → potvrzení `Upravit` → u Dle firmy done `Název tohoto profilu byl úspěšně změněn/upraven`; u Vlastní done `Vlastní název tohoto profilu byl odeslán ke schválení.` s hláškou `Název bude možné upravit až po ukončení schvalovacího procesu`.
   - `Další údaje`: `Typ profilu` (radio Přímý zaměstnavatel / Personální/pracovní agentura) → při změně varování `Ukončení aktivních nabídek` + checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu` → `Ukončit` (červené) → done `Inzerované nabídky tohoto profilu byly úspěšně ukončeny.` → `Přejít na úpravu typu profilu`; `Počet zaměstnanců` (grid); `Obory činností` (checkbox list + `Uložit`).
5. Chybové stavy na detailu: neschválený název → banner s kontaktem `overeni@actijobs.com` / `+420 123 456 789`; zablokované logo / neschválené odblokování loga → banner s odkazem `Důvody a řešení naleznete zde`.

## Formuláře, pole a tabulky
- `Nastavení`: Deaktivovat/Aktivovat, Smazat (disabled stavy s oranžovou hláškou).
- `Možnosti`: Logo, Firma, Název profilu, Další údaje.
- `Firma`: radio výběr firmy (název + IČO/DIČ), banner, checkbox `Souhlasím s ukončení aktivních nabídek tohoto profilu`.
- `Úprava názvu profilu`: záložky `Dle firmy` / `Vlastní`; radio seznam variant; vlastní název – `Název profilu *`, `Odkaz k ověření` (+ `Přidat další`), `Poznámka k ověření`; checkboxy nejsou.
- `Úprava dalších údajů`: `Typ profilu *` (select/radio), `Počet zaměstnanců *` (grid), `Obory činností *` (multi-select chip / checkbox list).
- Logo: dropzone (`jpg, jpeg, png`, max 5 MB, min 300×300 px), ořez `1:1` / `2:1` se sliderem, `Souhrn` s náhledem, checkboxy žádné, potvrzení tlačítky.
- Detail profilu: read-only údaje + edit tužka u Základních údajů, checklist `Zobrazení loga`, `Možnosti`.

## Pravidla a validace
- Logo: povolené formáty `jpg, jpeg, png`, max. velikost souboru 5 MB, min. velikost 300×300 px; ořez 1:1 nebo 2:1.
- Změna firmy u profilu s aktivními nabídkami → po uložení se aktivní nabídky ukončí; nutný souhlas checkboxem `Souhlasím s ukončení aktivních nabídek tohoto profilu`; potvrzení zobrazí přechod stará → nová firma.
- Vlastní název profilu → odesílá se ke schválení (všední dny, max. 24 h); po dobu schvalování nelze název upravit; do schválení jsou `Firma` a `Název profilu` v Možnostech disabled.
- Neschválený název → banner `Název "<X>" nebyl schválen` s kontaktem `overeni@actijobs.com` / `+420 123 456 789`.
- Zablokované logo → nelze upravit stávající, lze nahrát nové → odesílá se ke schválení (max. 24 h ve všední dny), během schvalování nelze logo změnit ani smazat.
- Změna typu profilu (Přímý zaměstnavatel ↔ Personální/pracovní agentura) → nutné ukončit všechny inzerované nabídky profilu; checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu`; tlačítko `Ukončit` červené.
- Profil čekající na schválení: `Aktivovat`/`Smazat` disabled s hláškou „…bude možné až po schválení profilu“.
- Zobrazení loga: tři místa (`V detailu inzerenta`, `V inzerátu`, `Jako významný zaměstnavatel`) – v ukázce zapnuto jen `V detailu inzerenta`.

## Navigace a vazby
- `Detail profilu` (kniha Podklady / Účet společnosti – Inzertní profily) → `Nastavení`, `Možnosti`, edit `Základní údaje`, logo edit/delete.
- `Možnosti` → `Logo` (menu Upravit/Smazat), `Firma`, `Název profilu`, `Další údaje`.
- `Firma` → potvrzení změny → done; `Název profilu` → potvrzení / odeslání ke schválení → done; `Další údaje` → `Typ profilu`, `Počet zaměstnanců`, `Obory činností`.
- `Logo` → `Přidání loga` / `Úprava loga` / `Smazat logo` → ořez → souhrn → done.
- Chybové bannery odkazují na `Důvody a řešení naleznete zde` a e-mail/telefon ověření.
- Související obrazovka `Detail profilu` (v knize Účet společnosti), `Inzertní profily`.

## Data a entity
- Inzertní profil: název profilu, firma (název, IČO, DIČ), typ profilu (Přímý zaměstnavatel / Personální/pracovní agentura), počet zaměstnanců (interval), obory činností (multi), logo (obrázek, ořez 1:1/2:1, stav: aktivní / zablokované / čeká na schválení), příznaky zobrazení loga (detail inzerenta / v inzerátu / jako významný zaměstnavatel), stav profilu (aktivní / neaktivní / čeká na schválení), stav názvu (schválen / ke schválení / neschválen).
- Vazby: aktivní nabídky profilu (ukončeny při změně firmy nebo typu profilu), oprávnění uživatele.

## Obrázky (co na nich skutečně je)
Všechny obrázky jsou v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/` (URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/<soubor>`):
1. **image.png** – `hQmimage.png` – Nastavení: `Deaktivovat`, `Smazat` (aktivní profil).
2. **image.png** – `jD3image.png` – Nastavení: `Aktivovat`, `Smazat` (neaktivní profil).
3. **image.png** – `x2Cimage.png` – Nastavení: `Aktivovat` a `Smazat` disabled s oranžovými hláškami „Aktivace bude možná až po schválení profilu“ / „Smazání bude možné až po schválení profilu“.
4. **image.png** – `vsXimage.png` – Nastavení: `Aktivovat` disabled (hláška), `Smazat` aktivní.
5. **image.png** – `jd5image.png` – `Aktivovat profil` potvrzení (Amrest a.s., Zpět/Pokračovat).
6. **image.png** – `qMAimage.png` – `Aktivovat profil` done `Tento profil byl úspěšně aktivován` + Ok.
7. **image.png** – `bV3image.png` – `Deaktivovat profil` potvrzení.
8. **image.png** – `QZLimage.png` – `Deaktivovat profil` done `Tento profil byl úspěšně deaktivován` + Ok.
9. **image.png** – `XIDimage.png` – `Smazání profilu` potvrzení `Opravdu si přejete smazat tento profil ?`.
10. **image.png** – `cSyimage.png` – `Smazání profilu` done `Tento profil byl úspěšně smazán` + Ok.
11. **image.png** – `ae5image.png` – `Možnosti`: Logo / Firma / Název profilu / Další údaje (aktivní).
12. **image.png** – `cKYimage.png` – `Možnosti`: Firma a Název profilu disabled s hláškou `Možné až po schválení názvu profilu`, aktivní Logo a Další údaje.
13. **image.png** – `ltvimage.png` – `Úprava základních údajů`: Firma / Název profilu / Další údaje.
14. **image.png** – `Neoimage.png` – `Úprava základních údajů`: Firma a Název profilu disabled (`Úprava firmy bude možná až po schválení profil`, `Úprava názvu bude možná až po schválení profil`), Další údaje aktivní.
15. **image.png** – `tRQimage.png` – `Firma` výběr: banner `Ukončení aktivních nabídek`, radio Amrest a.s. (vybráno) / USAREST s.r.o., IČO/DIČ 25469874, `Pokračovat` disabled.
16. **image.png** – `wYCimage.png` – `Firma` výběr: vybráno USAREST s.r.o., `Pokračovat` aktivní.
17. **image.png** – `iDpimage.png` – `Firma` potvrzení: varování `Vzhledem k tomu že jste v inzertním profilu změnili firmu…`, KFC, Amrest s.r.o. ↓ USAREST s.r.o., checkbox `Souhlasím s ukončení aktivních nabídek tohoto profilu`, Zpět/Změnit.
18. **image.png** – `w5Himage.png` – `Firma` done: `Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny`, Restaurace Amrest, Amrest s.r.o. ↓ USAREST s.r.o., Ok.
19. **image.png** – `GbKimage.png` – `Úprava názvu profilu`: záložka `Dle firmy`, radio Amrest a.s. / Amrest, `Pokračovat` disabled.
20. **image.png** – `s0Jimage.png` – **sem nepatří** (screenshot z flow Odpovědi): `Vybrat uchazeče` / `Tento uchazeč byl přesunut do sekce "Vybraní"` / Lenka Malá / `Zpět na výpis` + `Přejít na výpis`.
21. **image.png** – `zSmimage.png` – `Úprava názvu profilu` potvrzení: `Opravdu si přejete upravit název u tohoto profilu ?`, Amrest a.s. ↓ Amrest, Zpět/Upravit.
22. **image.png** – `kgUimage.png` – `Úprava názvu profilu` done: `Název tohoto profilu byl úspěšně změněn`, Amrest a.s. ↓ Amrest, Ok.
23. **image.png** – `HaSimage.png` – `Úprava názvu profilu` Dle firmy (stejné jako 19).
24. **image.png** – `eWDimage.png` – `Úprava názvu`: záložka `Vlastní`, input `Restaurace Amrest` s edit ikonou, Zpět/Pokračovat.
25. **image.png** – `akBimage.png` – `Úprava názvu profilu` potvrzení: Amrest a.s. ↓ Restaurace Amrest, Zpět/Upravit.
26. **image.png** – `oUVimage.png` – `Úprava názvu profilu` done: `Název tohoto profilu byl úspěšně upraven`, Amrest a.s. ↓ Amrest, Ok (nekonzistentní s obr. 25).
27. **image.png** – `ME1image.png` – `Úprava názvu profilu` Dle firmy (stejné).
28. **image.png** – `1Qgimage.png` – `Úprava názvu profilu` Vlastní + ověření: info `Ověření názvu`, prázdné `Název profilu *`, `Odkaz k ověření` + `Přidat další`, `Poznámka k ověření`, Zpět/Pokračovat.
29. **image.png** – `ciNimage.png` – `Úprava názvu profilu` Vlastní vyplněno: `Restaurace Amrest`, `www.amrest.com`, prázdná poznámka, Zpět/Pokračovat.
30. **image.png** – `yVFimage.png` – `Úprava názvu profilu` done: `Vlastní název tohoto profilu byl odeslán ke schválení.`, Amrest a.s., Restaurace Amrest, `Název bude možné upravit až po ukončení schvalovacího procesu`, Ok.
31. **image.png** – `gaYimage.png` – `Uprava dalších údajů`: Typ profilu `Přímý zaměstnavatel`, Počet zaměstnanců `500 - 999`, Obory činností chip `Gastronomie a pohostinství`, Zpět/Uložit.
32. **image.png** – `9gGimage.png` – `Typ profilu`: radio Přímý zaměstnavatel / Personální/pracovní agentura s popisy.
33. **image.png** – `Eiwimage.png` – `Typ profilu` varování: `…nutné ukončit všechny inzerované nabídky…`, KFC, checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu`, Zpět / `Ukončit` (červené).
34. **image.png** – `mEvimage.png` – `Typ profilu` done: `Inzerované nabídky tohoto profilu byly úspěšně ukončeny.`, KFC, `Přejít na úpravu typu profilu`.
35. **image.png** – `wnRimage.png` – `Počet zaměstnanců`: grid intervalů, vybráno `500 - 999`.
36. **image.png** – `Ur9image.png` – `Obory činností`: checkbox list (Administrativa zaškrtnuto, …), Uložit.
37. **image.png** – `g9iimage.png` – `Přidání loga`: dropzone `Nahrajte logo / jpg, jpeg, png`, max 5 MB, min 300×300 px, Zrušit.
38. **image.png** – `udWimage.png` – `Přidání loga / Nahráné logo`: 1:1 / 2:1, náhled AmRest, slider, Zpět/Pokračovat.
39. **image.png** – `y9Qimage.png` – `Přidání loga / Souhrn`: `Opravdu si přejete uložit toto logo ?`, Zpět/Uložit.
40. **image.png** – `o7Yimage.png` – `Přidání loga` done: `Logo bylo úspěšně přidáno`, Ok.
41. **image.png** – `8wZimage.png` – `Logo` menu: Upravit / Smazat / Zpět.
42. **image.png** – `IIZimage.png` – `Úprava loga`: aktuální logo + `Upravit stávající logo`, dropzone nové logo, limity, Zrušit.
43. **image.png** – `Dhoimage.png` – `Úprava loga / Úprava stávajícího loga`: 1:1/2:1, náhled, slider, Zpět/Pokračovat.
44. **image.png** – `tmwimage.png` – `Úprava loga / Souhrn`: potvrzení, Zpět/Uložit.
45. **image.png** – `E4limage.png` – `Úprava loga` done: `Logo bylo úspěšně uloženo`, Ok.
46. **image.png** – `LwQimage.png` – `Logo` menu (kopie 41).
47. **image.png** – `efnimage.png` – `Úprava loga` se zablokovaným logem: aktuální logo + červeně `Zablokované logo`, dropzone nové logo, limity, Zrušit.
48. **image.png** – `vYJimage.png` – `Úprava loga / Nové logo`: 1:1/2:1, náhled KFC, slider, Zpět/Pokračovat.
49. **image.png** – `qUTimage.png` – `Úprava loga / Souhrn`: info `Ověření nového loga` (odeslání ke schválení, max. 24 h, během schvalování nelze změnit/smazat), potvrzení, náhled KFC, Zpět/Uložit.
50. **image.png** – `wyRimage.png` – `Úprava loga` done: `Logo bylo úspěšně uloženo`, Ok.
51. **image.png** – `DIUimage.png` – `Logo` menu (kopie 41).
52. **image.png** – `XIvimage.png` – `Smazat logo`: `Opravdu si přejete smazat logo ?`, Zrušit / Smazat (červené).
53. **image.png** – `keFimage.png` – `Smazat logo` done: `Logo bylo úspěšně smazáno`, Ok.
54. **Detail - neschválený název.png** – `detail-neschvaleny-nazev.png` – Detail profilu s bannerem `Název "KFC" nebyl schválen` + kontakt `overeni@actijobs.com` / `+420 123 456 789`; karta KFC (Aktivní, gear), logo AmRest s edit/delete, `Zobrazení loga` checklist, `Základní údaje` (Název profilu Amrest a.s., Firma Amrest a.s., Typ Přímý zaměstnavatel, Počet 1 000 - 1500, Obory Gastronomie), `Možnosti`.
55. **Logo bylo zablokováno.png** – `pPblogo-bylo-zablokovano.png` – Detail profilu s bannerem `Logo bylo zablokováno / Důvody a řešení naleznete zde`; karta Amrest a.s. (Aktivní, gear), logo AmRest.
56. **Odblokování loga nebylo schváleno.png** – `Gthodblokovani-loga-nebylo-schvalono.png` – Detail profilu s bannerem `Odblokování loga (nové logo) nebylo schváleno / Důvody a řešení naleznete zde`; karta Amrest a.s.

Poznámka: contact sheet této stránky je nečitelný (56 dlaždic), proto byly všechny obrázky otevřeny jednotlivě.

## Rozpory a otevřené otázky
- Stránka nemá téměř žádný text – všechny popisy jsou jen názvy sekcí typu „Nastavení - První krok“, „Možnosti - První krok“; skutečné chování je pouze na screenshatech.
- Obr. 20 (`s0Jimage.png`) je omylem vložený screenshot z flow Odpovědi (`Vybrat uchazeče` / Lenka Malá), do Inzertního profilu nepatří.
- Demo data jsou nekonzistentní: detail profilu má v obr. 54 název `KFC`, ale pole i logo jsou `Amrest`/`Amrest a.s.`; v obr. 15–16 mají obě firmy stejné IČO i DIČ `25469874`; v obr. 25 je potvrzení `Restaurace Amrest`, ale done obr. 26 ukazuje `Amrest`; v obr. 18 je `Restaurace Amrest`.
- Obr. 35: interval `2 499 - 2 599`? přesně `2 499 - 2 999` překrývá předchozí `2 000 - 2 499` – pravděpodobný překlep v datech (správně 2 500 – 2 999).
- Text „Uprava dalších údajů“ bez diakritiky (překlep v UI).
- Není popsáno, jaké právo/role jsou potřeba pro jednotlivé akce (aktivace, změna firmy, změna typu profilu) – pouze stavy disabled podle schvalování.
- Není vysvětlen rozdíl mezi `Možnosti` (modal) a `Úprava základních údajů` (modal) – oba obsahují Firma/Název profilu/Další údaje (Možnosti navíc Logo).
- Není popsáno, kdy je profil ve stavu „čeká na schválení“ (po odeslání vlastního názvu nebo loga) a jak dlouho trvá, jen text o max. 24 h ve všední dny.
- Chybí popis, co přesně znamenají tři řádky `Zobrazení loga` (`V detailu inzerenta`, `V inzerátu`, `Jako významný zaměstnavatel`) a kdo je přepíná (v ukázce jsou needitovatelné řádky s info ikonami).

## Poznámka pro krokovou vizualizaci
- `Detail profilu → [ozubené kolo → Nastavení → Deaktivovat/Aktivovat/Smazat → potvrzení → Done]`.
- `Detail profilu → Možnosti → [Logo | Firma | Název profilu | Další údaje]` (disabled větve při čekání na schválení).
- `Možnosti → Firma → výběr firmy → potvrzení (checkbox Souhlasím s ukončením aktivních nabídek) → Done (Změna firmy proběhla, nabídky ukončeny)`.
- `Možnosti → Název profilu → Dle firmy → výběr varianty → potvrzení → Done` | `Název profilu → Vlastní → ověření (název*, odkaz, poznámka) → odesláno ke schválení → Done`.
- `Možnosti → Další údaje → [Typ profilu → varování + checkbox → Ukončit → Done]; [Počet zaměstnanců → grid]; [Obory činností → checklist → Uložit]`.
- `Logo → [Upravit → ořez 1:1/2:1 → Souhrn → Uložit → Done]; [Zablokované logo → nahrát nové → ořez → Souhrn s ověřením → Uložit → Done]; [Smazat → potvrzení → Done]`.
- `Detail profilu (chybové bannery: neschválený název / zablokované logo / odblokování neschváleno)`.

## Tooling potřeba v Atrium
- Model inzertního profilu se stavem (aktivní/neaktivní/čeká na schválení), názvem (schválen/ke schválení/neschválen), logem (aktivní/zablokované/ke schválení) a příznaky zobrazení loga.
- Vícekrokové modální wizardy: výběr → potvrzení (checkbox/radio) → done (s variantami tlačítek), včetně disabled stavů vázaných na schválení.
- Sloupce/wizard pro logo: upload s validací (jpg/jpeg/png, max 5 MB, min 300×300), ořez 1:1/2:1 se zoomem, souhrn, schvalovací info box.
- Vazba na aktivní nabídky profilu (ukončení při změně firmy/typu) a checkboxy potvrzení.
- Chybové bannery na detailu s odkazy/e-mailem a redakcí.
