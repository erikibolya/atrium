# Státy – Sazby DPH

- **ID:** `admin/nastaveni-O0t/staty-sazby-dph`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-sazby-dph
- **Důvěryhodnost:** střední – text a jeden screenshot modalu sedí, ale chybí vyplněný stav, validace (rozsah, desetinná místa) i návaznost na detail státu.

## Shrnutí
Dialog **Sazby DPH** určuje výši daně pro **digitální produkt** v daném státě. Otevírá se z detailu státu v sekci **Sazby DPH**. Obsahuje jedno pole **Digitální produkt** s příponou **% DPH** a tlačítko **Uložit**.

## Aktéři a oprávnění
- **Admin** v Nastavení → Státy → Detail státu (sekce Sazby DPH). Konkrétní role/práva nejsou specifikována.
- Ostatní role (firma, uchazeč, nepřihlášený) do administrace Nastavení nevstupují.

## Obrazovky a stavy
1. **Dialog Sazby DPH – prázdný/nevyplněný stav** (obr. 1, `ns-st-dph-01.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy.
   - Hlavička: vlevo tučně **„Sazby DPH“**, vpravo kulaté teal **✕** (zavřít), odděleno linkou.
   - Tělo: label **„Digitální produkt“** (tmavý text) nad input group – prázdné bílé textové pole s šedým rámečkem a na pravé straně připojený světle šedý addon s textem **„% DPH“**.
   - Patička: velké teal tlačítko **„Uložit“** (bílý text, centrované, cca polovina šířky modalu).
2. **Vyplněný stav / výsledek uložení (nevyfoceno):** text ani obrázek neukazují hodnotu ani potvrzení; lze předpokládat uložení a zavření.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail státu** → klikne na sekci **Sazby DPH** → systém otevře dialog **Sazby DPH**.
2. Admin zadá číslo do pole **Digitální produkt** (jednotka je dána příponou **% DPH**) → hodnota se zapíše.
3. Admin klikne **Uložit** → systém uloží sazbu DPH pro digitální produkt daného státu (zavření dialogu / potvrzení není na screenshotu).
4. Klik na **✕** → zavření dialogu bez uložení (předpoklad UI vzoru, text neuvádí).

## Formuláře, pole a tabulky
- **Digitální produkt** – číselné/textové pole s příponou **% DPH** (addon vpravo). V ukázce prázdné; povinnost ani výchozí hodnota nejsou uvedeny.
- Tlačítko **Uložit**.
- Zavírací **✕** v hlavičce.

## Pravidla a validace
- Sazba DPH určuje výši daně pro digitální produkt v daném státě.
- Jiné sazby (např. jiné typy produktů) nejsou zmíněny – existuje jen jedno pole „Digitální produkt“.
- Rozsah (0–100 %?), počet desetinných míst a chybové hlášky nejsou specifikovány.

## Navigace a vazby
- Vstup: **Státy – Detail státu** (sekce Sazby DPH).
- Související stránky: **Státy – Detail státu**, **Státy – Bankovní údaje**, **Státy – Formáty faktur**.
- Dialog se zavírá **✕** / ukládá **Uložit**.

## Data a entity
- **Stát** – sazba DPH pro digitální produkt (procento, % DPH).
- **Digitální produkt** – typ zdanitelné položky, pro který se sazba nastavuje.

## Obrázky (co na nich skutečně je)
1. **Sazby DPH** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-dph-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-dph-01.png
   - Modál „Sazby DPH“ (bílý, šedý overlay), teal ✕ vpravo nahoře, label „Digitální produkt“, prázdný input s addonem „% DPH“ vpravo, dole teal tlačítko „Uložit“.
   - Potvrzuje text (pole Digitální produkt s doplňkem % DPH, tlačítko Uložit); zachycuje prázdné pole, text neuvádí příklad hodnoty.

## Rozpory a otevřené otázky
- Chybí vyplněný stav, uložený výsledek, validace a chybové hlášky.
- Není popsáno, co je „Digitální produkt“ věcně (jaká služba) a zda se sazba používá i jinde.
- Není uvedeno, z koho detailu státu se dialog otevírá (jaké tlačítko/odkaz) a zda se hodnota zobrazuje v detailu státu.
- Není jasné, kdo smí sazbu měnit (role admina).

## Poznámka pro krokovou vizualizaci
- `Detail státu → Sekce Sazby DPH → Klik (otevřít dialog) → Dialog Sazby DPH (prázdné pole)`.
- `Dialog Sazby DPH → Zadat hodnotu do Digitální produkt (% DPH) → Klik Uložit → Uloženo (stav bez screenshotu)`.
- `Dialog Sazby DPH → Klik ✕ → Zavřeno`.
- Stranou chybový stav (validace) – není zadán.

## Tooling potřeba v Atrium
- Formulářový modál s číselným inputem a jednotkovým addonem („% DPH“), ukládacím tlačítkem.
- Model sazby DPH vázaný na stát a typ produktu (digitální produkt).
- Možnost modelovat nevalidované/nevyfocené stavy jako otevřené otázky.
