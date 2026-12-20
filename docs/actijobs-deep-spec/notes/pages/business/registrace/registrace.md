# Registrace

- **ID:** `business/registrace/registrace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/registrace
- **Důvěryhodnost:** nízká — stránka nemá žádný screenshot (text sám uvádí `!!DOPLNIT!! Obrazový podklad pro tuto obrazovku v knize chybí`) a popis formuláře je jen jeden odstavec.

## Shrnutí
Vstupní bod registrace firmy (inzerenta) na portál ActiJobs. Uchazeč/firma zadá e-mail a heslo, odsouhlasí obchodní podmínky a odešle formulář; systém pošle na e-mail zprávu s odkazem na potvrzení účtu a dokončení registrace. Do potvrzení e-mailu je účet veden jako nedokončený.

## Aktéři a oprávnění
- **Nepřihlášený zájemce o firemní účet** (inzerent): vidí a vyplňuje registrační formulář.
- Po odeslání čeká na e-mail s odkazem; bez potvrzení odkazu nemůže v registraci pokračovat (účet je nedokončený).
- Konkrétní oprávnění ani přihlášený stav nejsou na stránce popsány (chybí screenshot).

## Obrazovky a stavy
- **Registrační formulář (vstupní)** — dle textu: pole pro e-mail, pole pro heslo, potvrzení/odsouhlasení obchodních podmínek a tlačítko pro registraci. Layout, barvy, hlavička ani patička nejsou doloženy (žádný obrázek).
- **Stav po odeslání** — uživatel je vyzván zkontrolovat e-mail se zprávou obsahující odkaz na potvrzení účtu a dokončení registrace. Obrazovka není zdokumentovaná.
- **Stav před potvrzením e-mailu** — účet je „nedokončený“; obrazovka není doložena.
- Žádné obrázky tento stav nedokládají (stránka má 0 obrázků).

## Uživatelský průběh (kroky)
1. Uživatel otevře vstupní registraci firmy → zobrazí se formulář Registrace (e-mail, heslo, souhlas s obchodními podmínkami, tlačítko registrovat) → vyplní údaje.
2. Uživatel odešle formulář → systém založí nedokončený účet a odešle e-mail se zprávou a odkazem na potvrzení účtu a dokončení registrace → uživatel musí otevřít odkaz v e-mailu.
3. Otevření odkazu z e-mailu → přechod na dokončení registrace (základní údaje – stát a IČO; viz `business/registrace/vyplneni-statu-a-ica`).
4. Větev s neplatným/expiravaným odkazem → speciální stav „Registrační odkaz již není platný“ (viz `business/specialni-stavy/registracni-odkaz-jiz-neni-platny`), i když tato stránka na něj přímo neodkazuje.
5. Validace formuláře (formát e-mailu, síla/opakování hesla, povinnost souhlasu) nejsou v textu uvedeny — nutno doplnit.

## Formuláře, pole a tabulky
Dle textu (bez screenshotu):
- **E-mail** — textové pole (povinné, formát e-mailu neurčen).
- **Heslo** — pole typu password (pravidla neurčena).
- **Souhlas s obchodními podmínkami** — potvrzení/checkbox (pravděpodobně povinné; text říká „odsouhlasí obchodní podmínky“).
- **Tlačítko pro registraci** — odeslání formuláře; přesný label neznámý.
- Tabulky žádné.

## Pravidla a validace
- Po odeslání přijde e-mail s odkazem na potvrzení účtu a dokončení registrace.
- Do potvrzení e-mailu je účet „nedokončený“.
- Další pravidla (existence e-mailu, unikátnost, expirace odkazu, minimální délka hesla) nejsou uvedena.

## Navigace a vazby
- Související stránka: [Dokončení registrace – základní údaje](https://bookstack.vpn.actijobs.com/books/registrace/page/vyplneni-statu-a-ica) (`business/registrace/vyplneni-statu-a-ica`) — první krok po potvrzení e-mailu.
- Související stránka: [Pro firmy](https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pro-firmy) — landing page pro firmy.
- Odkaz z e-mailu vede na dokončení registrace; chybový stav neplatného odkazu viz speciální stavy.

## Data a entity
- **Firemní účet / uživatel (inzerent)** — e-mail, heslo (hash), stav účtu (nedokončený / potvrzený), souhlas s obchodními podmínkami.
- **E-mailová zpráva s potvrzovacím odkazem** (token s omezenou platností — implikováno speciálním stavem, zde přímo neuvedeno).

## Obrázky (co na nich skutečně je)
Stránka nemá žádné obrázky (0). V dossieru je poznámka `!!DOPLNIT!! Obrazový podklad pro tuto obrazovku v knize chybí – doplnit screenshot.` Jednotlivé obrázky ani contact sheet neexistují.

## Rozpory a otevřené otázky
- Chybí screenshot i přesný popis layoutu (hlavička, patička, pole, labely, tlačítko, chybové hlášky).
- Není uvedeno, zda je odkaz zasílán okamžitě, jeho platnost ani co se stane při opakované registraci stejného e-mailu.
- Není popsáno, zda formulář obsahuje potvrzení hesla, captcha, výběr jazyka apod.
- Není doloženo, kam přesně vede odkaz z e-mailu (zda na `vyplneni-statu-a-ica`).

## Poznámka pro krokovou vizualizaci
- Uzel `Registrace (vstupní formulář)` → akce „Vyplnit e-mail, heslo, souhlas“ → uzel `Odeslání registrace`.
- Hrana `Odeslání registrace` → systém `Vytvoří nedokončený účet + odešle e-mail s odkazem` → uzel `Čeká na potvrzení e-mailu (účet nedokončený)`.
- Hrana `Klik na odkaz v e-mailu` → `Dokončení registrace – Základní údaje (stát + IČO)`.
- Větev `Neplatný/expiravaný odkaz` → `Registrační odkaz již není platný` (chybová stránka s tlačítkem Registrovat).
- Volitelný uzel `Vyplnit formulář – chyba validace` (obsah neurčen, dle zadání chybí).

## Tooling potřeba v Atrium
- Označení stránek bez screenshotu (placeholder / `DOPLNIT`) a přehled chybějících obrazovek.
- Model formulářového kroku s poli, povinnostmi a stavem účtu (nedokončený vs. potvrzený) a napojením na e-mailový krok (token/odkaz).
- Propojení s chybovým stavem expirovaného odkazu a s navazujícím krokem dokončení registrace.
