# Nový uživatel

- **ID:** `business/muj-ucet-sUe/novy-uzivatel`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel
- **Důvěryhodnost:** střední — 3 screenshoty pokrývají celý 3-krokový tok, ale text se liší od screenshotu v labelu tlačítka („Vytvořit“ vs „Uložit“), v povinnosti telefonu (text neuvádí, screenshot má „Telefon *“) a v počtu/názvech práv (text 4 položky, screenshot 5).

## Shrnutí
Proces vytvoření nového uživatelského účtu (podúčtu) firemního účtu administrátorem: krok 1 formulář s údaji a právy (tlačítko „Uložit“), krok 2 potvrzovací modal (jméno, e-mail, registrační odkaz s platností 48 hodin), krok 3 potvrzení „Tento uživatel byl vytvořen“ s tlačítkem „Přejít na výpis“. Uživatel vzniká ve stavu čeká na potvrzení, dokud neprojde registrací přes odkaz.

## Aktéři a oprávnění
- Administrátor firemního účtu (breadcrumb „ActiJobs - Účet společnosti - Uživatelé - Nový uživatel“, chip „frantisek.novak“).
- Běžný uživatel nemůže vytvářet uživatele (viz stránka Výpis – uživatelské účty: „Přidávat nebo upravovat uživatelské účty může pouze administrátor“).
- Vytvořený uživatel (podúčet) dostane e-mail s registračním odkazem.

## Obrazovky a stavy
1. **Krok 1 — Formulář** (`business-041-clean.png`): breadcrumb „ActiJobs - Účet společnosti - Uživatelé - Nový uživatel“. Bílá karta s poli ve dvou sloupcích:
   - „Jméno *“ — vyplněno „Martina“
   - „Příjmení *“ — prázdné
   - „Email *“ — „martina.tahava@dobrafirma.cz“
   - „Telefon *“ — select s českou vlajkou (předvolba) + „602 356 704“
   - Sekce „Práva uživatele“ (ikona osoby) se zaškrtávacími poli (všechna nezaškrtnutá, odsazení naznačuje hierarchii):
     - „Může utrácet ActiBony“
     - „Může prohlížet historii objednávek“
     - „Může spravovat inzerce všech uživatelů“
       - „Může spravovat odpovědi všech uživatelů“
         - „Může zobrazovat odpovědi všech uživatelů“
   - Dole široké teal tlačítko „Uložit“.
   - Patička: Facebook „Staň se naším fandou“; Pro firmy (aktivní), Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.
2. **Krok 2 — Potvrzení** (`T2vimage.png`): modal „Nový uživatel“ s teal zavíracím křížkem: „Opravdu si přejete vytvořit tohoto uživatele ?“, „Martina Tahavá“, „Registrační odkaz bude odeslán na email“, „martina.tahava@dobrafirma.cz“, fialově/červeně „Platnost odkazu je 48 hodin“; tlačítka „Zrušit“ (bílé) a „Vytvořit“ (teal).
3. **Krok 3 — Hotovo** (`qu7image.png`): modal „Nový uživatel“; světle zelené kolečko s fajfkou; „Tento uživatel byl vytvořen“; „Martina Tahavá“; „Registrační odkaz bude odeslán na email“; „martina.tahava@dobrafirma.cz“; tlačítko „Přejít na výpis“ (teal).

## Uživatelský průběh (kroky)
1. Admin na výpisu uživatelů klikne „+ Přidat uživatele“ → zobrazí se formulář „Nový uživatel“ (nebo blokační modal dle stavu účtu — viz stránka Nový uživatel - Nelze přidat).
2. Admin vyplní Jméno, Příjmení, Email, Telefon a zaškrtne práva → klik „Uložit“ → validace (e-mail musí být unikátní; povinná pole) → otevře se potvrzovací modal „Nový uživatel“ se jménem, e-mailem a informací o registračním odkazu (48 hodin).
3. V potvrzovacím modalu: „Vytvořit“ → uživatel se vytvoří ve stavu čeká na potvrzení, na e-mail se odešle registrační odkaz → modal „Tento uživatel byl vytvořen“; „Zrušit“ / křížek → návrat k formuláři bez vytvoření.
4. V success modalu klik „Přejít na výpis“ → návrat na výpis uživatelů (kde je nový uživatel se stavem „Čeká se na potvrzení emailu“).
5. Uživatel klikne na odkaz v e-mailu (do 48 hodin) → potvrzení účtu (mimo tuto stránku).

## Formuláře, pole a tabulky
- Pole formuláře: „Jméno *“ (text), „Příjmení *“ (text), „Email *“ (text/e-mail), „Telefon *“ (select předvolby s vlajkou + číslo).
- Blok „Práva uživatele“ (checkboxy, hierarchické odsazení):
  - „Může utrácet ActiBony“
  - „Může prohlížet historii objednávek“
  - „Může spravovat inzerce všech uživatelů“ → „Může spravovat odpovědi všech uživatelů“ → „Může zobrazovat odpovědi všech uživatelů“
- Tlačítko „Uložit“.
- Potvrzovací modal: text otázky, jméno, text o registračním odkazu, e-mail, „Platnost odkazu je 48 hodin“, tlačítka Zrušit / Vytvořit.
- Success modal: text „Tento uživatel byl vytvořen“, jméno, e-mail, tlačítko „Přejít na výpis“.

## Pravidla a validace
- Povinná pole: Jméno, Příjmení, Email, Telefon (všechna mají hvězdičku; text uvádí jen jméno, příjmení a e-mail).
- E-mail musí být unikátní.
- Registrační odkaz má platnost 48 hodin a odesílá se na e-mail.
- Uživatel vzniká ve stavu „čeká na potvrzení“, dokud neprojde registrací přes odkaz.
- Práva: „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“ (hierarchie: odpovědi jsou podmíněné správou inzercí).

## Navigace a vazby
- Vstup: Uživatelské účty / Uživatelé (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL`) → „+ Přidat uživatele“.
- Související stránky: **Detail uživatele** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele`), **Uživatelské účty** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL`).
- Success modal „Přejít na výpis“ → Výpis uživatelů.
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.

## Data a entity
- Uživatelský účet (podúčet): jméno, příjmení, e-mail, telefon (včetně předvolby), práva (bitová sada výše), stav (čeká na potvrzení), datum registrace, role.
- Registrační odkaz s expirací 48 hodin (e-mail).
- Firemní účet / administrátor.

## Obrázky (co na nich skutečně je)
1. **Nový uživatel – formulář** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-041-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-041-clean.png
   - **Co je na obrázku:** breadcrumb „Nový uživatel“; pole Jméno * („Martina“), Příjmení * (prázdné), Email * („martina.tahava@dobrafirma.cz“), Telefon * (vlajka + „602 356 704“); sekce „Práva uživatele“ s 5 nezaškrtnutými checkboxy (Může utrácet ActiBony; Může prohlížet historii objednávek; Může spravovat inzerce všech uživatelů; Může spravovat odpovědi všech uživatelů; Může zobrazovat odpovědi všech uživatelů); tlačítko „Uložit“; patička.
   - **Potvrzuje** existenci polí a práv, ale **rozchází se** s textem: text uvádí tlačítko „Vytvořit“ (screenshot „Uložit“), text uvádí 4 práva (ukládání ActiBonů, historie objednávek, správa inzercí, správa odpovědí) vs 5 checkboxů na screenshotu, text neuvádí telefon jako povinný (screenshot „Telefon *“).
2. **Nový uživatel – potvrzení** — local `.../scaled-1680-/T2vimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/T2vimage.png
   - **Co je na obrázku:** modal „Nový uživatel“; „Opravdu si přejete vytvořit tohoto uživatele ?“; „Martina Tahavá“; „Registrační odkaz bude odeslán na email“; „martina.tahava@dobrafirma.cz“; „Platnost odkazu je 48 hodin“; tlačítka Zrušit / Vytvořit.
   - **Potvrzuje** text (otázka, jméno, e-mail, 48 hodin, Zrušit / Vytvořit). Modal neukazuje vybraná práva (text to nezmiňuje).
3. **Nový uživatel – vytvořeno** — local `.../scaled-1680-/qu7image.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/qu7image.png
   - **Co je na obrázku:** modal „Nový uživatel“; zelený check; „Tento uživatel byl vytvořen“; „Martina Tahavá“; „Registrační odkaz bude odeslán na email“; „martina.tahava@dobrafirma.cz“; tlačítko „Přejít na výpis“.
   - **Potvrzuje** text (hlášení „Tento uživatel byl vytvořen“ s e-mailem a tlačítkem „Přejít na výpis“).

## Rozpory a otevřené otázky
- **Tlačítko formuláře:** text „Tlačítko Vytvořit“ vs screenshot „Uložit“ (a „Vytvořit“ je až v potvrzovacím modalu).
- **Povinnost telefonu:** text „povinné je jméno, příjmení a e-mail“ vs screenshot „Telefon *“ s hvězdičkou.
- **Počet a názvy práv:** text „ukládání ActiBonů, historie objednávek, správa inzercí, správa odpovědí“ (4) vs screenshot 5 checkboxů: „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“.
- **Validace unikátního e-mailu** a chybový stav nejsou vyfocené.
- Není popsáno, jak se liší předvolba telefonu (select s vlajkou) při jiné zemi.

## Poznámka pro kroková vizualizace
- `Uživatelské účty (admin) → klik „+ Přidat uživatele“ → Formulář „Nový uživatel“`.
- `Formulář: vyplnit Jméno/Příjmení/Email/Telefon + Práva uživatele → klik „Uložit“ → validace (povinná pole, unikátní e-mail)`.
- `Validace OK → Modal „Nový uživatel“ („Opravdu si přejete vytvořit tohoto uživatele ?“ / jméno / e-mail / „Platnost odkazu je 48 hodin“)`.
- `Modal → Vytvořit → Modal „Tento uživatel byl vytvořen“ + „Registrační odkaz bude odeslán na email“ → Přejít na výpis → Výpis uživatelů (stav „Čeká se na potvrzení emailu“)`.
- `Modal → Zrušit / křížek → zpět na formulář`.
- `Uživatel klikne na registrační odkaz (do 48 h) → účet aktivován` (mimo stránku).

## Tooling potřeba v Atrium
- Formulář s povinnými poli, selectem předvolby telefonu a hierarchickými checkboxy práv.
- Dvoukrokové potvrzení (confirm modal → success modal) a odeslání registračního odkazu s expirací 48 h.
- Stav uživatele „čeká na potvrzení“ a návaznost na výpis/detail uživatele.
