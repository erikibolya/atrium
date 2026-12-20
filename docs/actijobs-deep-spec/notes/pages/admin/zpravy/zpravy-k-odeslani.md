# Zprávy k odeslání

- **ID:** `admin/zpravy/zpravy-k-odeslani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/zpravy-k-odeslani
- **Důvěryhodnost:** střední – text i 6 screenshotů sedí v hlavním flow (výpis → detail → výběr příjemců → potvrzení → výsledek), ale screenshoty jsou mock s nekonzistentními počty (tab 4 vs. 125 698 zpráv vs. 3 řádky) a text tvrdí něco o neaktivním tlačítku, což screenshot nepotvrzuje.

## Shrnutí
Administrace **fronty e-mailových zpráv připravených k odeslání** (sekce Zprávy). Admin vidí seznam rozpracovaných zpráv, jejich náhled, může zprávu upravit a spustit dvoufázové odeslání s výběrem příjemců (firmy / uchazeči) a nevratným potvrzením. Po odeslání se zpráva přesune mezi Odeslané.

## Aktéři a oprávnění
- **Admin** v administraci – sidebar s aktivní položkou **Zprávy** (položky: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví, Promo kódy, Zprávy, Služby, Nastavení; nahoře „Logo napis“, vpravo **Oznámení**, **Odhlášení**).
- Může procházet frontu, otevírat detail, upravovat zprávu, odesílat hromadně firmám/uchazečům.
- Mazání/odvolání zprávy z fronty **není dořešeno** (otevřený bod přímo v textu).
- Firmy/uchazeči tuto obrazovku nevidí (jen dostanou e-mail).

## Obrazovky a stavy
1. **Výpis zpráv k odeslání** (obr. 1 `zpravy-k-odeslani-vypis.png`):
   - Hlavní karta nahoře: dvě záložky **„Odeslané (4)“** a **„K odeslání (4)“** (aktivní K odeslání, teal rámeček) a vpravo teal tlačítko **„＋ Nová zpráva“**.
   - Pod kartou řádek **„125 698 zpráv“** vlevo a vpravo ikona **řazení A–Z** (bez filtru).
   - Seznam (bílá karta, řádky oddělené linkou): název zprávy teal, pod ním šedě **„Poslední úprava 25.11.2023 08:25“**, vpravo šedé pill štítky příjemců **„Uchazečům“** / **„Firmám“**. Viditelné řádky: „Změna podmínek užívání“ (Firmám), „Plánovaná odstávka služeb“ (Uchazečům + Firmám), „Změna obchodních podmínek“ (Uchazečům).
   - Dole stránkování: šipka ← (disabled), **1/3**, teal šipka →.
2. **Detail zprávy k odeslání** (obr. 2 `zpravy-k-odeslani-detail.png`):
   - Breadcrumb **„Zprávy - Detail zprávy k odeslání“**.
   - Karta: header s názvem **„Plánovaná odstávka služeb“** vlevo a ikonou kopírování (dva čtverce) vpravo.
   - Uvnitř náhled e-mailu na světle šedém pozadí: logo **ActiJobs** (tmavě teal kruh + text), bílý blok s předmětem „Plánovaná odstávka služeb“, oddělovač, tělo („Dobrý den, … od 11.12.2022 23:00 do 12.12.2022 01.00 … Vaše členství bude o dobu odstávky prodlouženo. Omlouváme se za případné komplikace. / Děkujeme za pochopení / S přáním úspěšného dne / Váš team ActiJobs“), spodní odkaz „Pokud se Vám e-mail nezobrazuje správně klikněte zde“ (teal).
   - Patička: „©2023 ActiJobs.com“ a „ActiUnit s.r.o., Kaprova 42/14, 110 00 Praha 1, Česká Republika, IČO: 24736759, DIČ: CZ24736759“.
   - Dole dva buttony: **„Upravit“** (bílý/outline s ikonou tužky) a **„Odeslat“** (teal plné).
3. **Odeslání – výběr příjemců** (obr. 3 `zpravy-odeslani-01.png`):
   - Modal **„Odeslat zprávu“** + teal ×; text **„Komu chcete odeslat tuto zprávu ?“** a tučně název **„Plánovaná odstávka služeb“**.
   - Dva checkbox řádky oddělené linkou: **„Firma“** (zaškrtnuto) a **„Uchazeč“** (zaškrtnuto).
   - Dole **„Zrušit“** (outline) a **„Pokračovat“** (teal).
4. **Potvrzení odeslání** (obr. 4 `zpravy-odeslani-02.png` nezaškrtnuté, obr. 5 `zpravy-odeslani-03.png` zaškrtnuté):
   - Modal „Odeslat zprávu“ + ×; **„Opravdu si přejete odeslat tuto zprávu ?“** + název zprávy.
   - Blok příjemců: **„Česká Republika“** a šedě **„Firmy - 10 235 zpráv“**, **„Uchazeči - 63 254 zpráv“**.
   - Žluté potvrzení s warning trojúhelníkem: checkbox **„Uvědomuji si že pokud zprávu odešlu je to nevratná akce“** (obr. 4 nezaškrtnutý, obr. 5 zaškrtnutý).
   - Dole **„Zpět“** a teal **„Odeslat“** (v obou screenshotech teal).
5. **Výsledek odeslání** (obr. 6 `zpravy-odeslani-04.png`):
   - Modal „Odeslat zprávu“ + ×; zelené kruhové ✓, text **„Tato zpráva byla úspěšně odeslána“** + název „Plánovaná odstávka služeb“, tlačítko **„Ok“**.

## Uživatelský průběh (kroky)
1. Admin otevře **Zprávy → K odeslání** → vidí frontu s počtem zpráv, řazením A–Z a stránkováním 1/3.
2. Klik na řádek zprávy → **Detail zprávy k odeslání** s náhledem e-mailu a tlačítky **Upravit** / **Odeslat**.
3. **Upravit** → editor zprávy (viz Editor zpráv / Nová zpráva).
4. **Odeslat** → modal **Odeslat zprávu** „Komu chcete odeslat tuto zprávu ?“ → admin zaškrtne **Firma** a/nebo **Uchazeč** → **Pokračovat** (nebo **Zrušit** / ×).
5. Systém zobrazí potvrzení „Opravdu si přejete odeslat tuto zprávu ?“ s počty zpráv pro firmy a uchazeče (pro stát Česká Republika).
   - Admin nezaškrtne žluté potvrzení → tlačítko Odeslat nemá být aktivní (text; screenshot to vizuálně neprokazuje).
   - Admin zaškrtne **„Uvědomuji si že pokud zprávu odešlu je to nevratná akce“** → **Odeslat** je aktivní.
6. **Odeslat** → systém odešle a zobrazí výsledek **„Tato zpráva byla úspěšně odeslána“** + název → **Ok** → zpráva se přesune do **Odeslané** (viz Odeslané zprávy).
7. Větev **Zpět** vrací na výběr příjemců; **×**/Zrušit modal zavře bez odeslání.

## Formuláře, pole a tabulky
- Záložky **Odeslané (n)** / **K odeslání (n)** s počty.
- Tlačítko **＋ Nová zpráva**.
- Počet **„125 698 zpráv“**, ikona řazení A–Z (na kartě K odeslání bez filtru).
- Řádek seznamu: název zprávy, **Poslední úprava** (datum + čas), štítky příjemců (Uchazečům / Firmám).
- Modal **Odeslat zprávu**: checkboxy **Firma**, **Uchazeč**; tlačítka Zrušit / Pokračovat.
- Potvrzení: readonly počty **Firmy - 10 235 zpráv**, **Uchazeči - 63 254 zpráv** (pro „Česká Republika“); checkbox nevratnosti; tlačítka Zpět / Odeslat.
- Výsledek: Ok.

## Pravidla a validace
- Odeslání je **nevratná akce** – vyžaduje explicitní zaškrtnutí žlutého potvrzení „Uvědomuji si že pokud zprávu odešlu je to nevratná akce“ (tlačítko Odeslat aktivní až po zaškrtnutí).
- Příjemci se volí jako firmy a/nebo uchazeči; počty zpráv se zobrazují pro stát („Česká Republika“).
- Zpráva má stav „K odeslání“ → po odeslání „Odeslaná“ s datem/časem.
- Stránkování po 3 zprávách na stránku (1/3 v mocku), řazení A–Z.
- **Otevřený bod**: mazání/odvolání zprávy zařazené k odeslání před odesláním není dořešeno.

## Navigace a vazby
- **＋ Nová zpráva** → modal Nová zpráva (Nová zpráva).
- Klik na řádek → Detail zprávy k odeslání (klik na kartu z detailu).
- **Upravit** → Editor zpráv.
- Taby přepínají na **Odeslané zprávy**; odtud detail odeslané zprávy.
- Související: Odeslané zprávy, Nová zpráva, Editor zpráv.

## Data a entity
- **Zpráva**: název/předmět, tělo (bloky), poslední úprava, stav (K odeslání / Odeslaná), příjemci (Firmám/Uchazečům), počty odeslaných zpráv (firmy/uchazeči), datum odeslání.
- **Stát** (Česká Republika) pro agregaci počtů příjemců.
- **Admin účet** (přihlášený uživatel).

## Obrázky (co na nich skutečně je)
1. **#1 Zprávy k odeslání – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/zpravy-k-odeslani-vypis.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-k-odeslani-vypis.png
   - Admin Zprávy, taby Odeslané (4)/K odeslání (4), + Nová zpráva, 125 698 zpráv, řazení A–Z, 3 řádky s „Poslední úprava 25.11.2023 08:25“ a štítky, stránkování 1/3. Potvrzuje text; **rozchází se** v počtech (tab 4 vs. 125 698 vs. 3 řádky) a řádek „Změna podmínek užívání“ má štítek jen „Firmám“.
2. **#2 Zprávy k odeslání – detail** – `.../2026-12/zpravy-k-odeslani-detail.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-k-odeslani-detail.png
   - Breadcrumb, název s ikonou kopírování, náhled e-mailu s hlavičkou ActiJobs a patičkou ActiUnit, dole Upravit / Odeslat. Potvrzuje text.
3. **#3 Odeslání zprávy – výběr příjemců** – `.../2026-12/zpravy-odeslani-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslani-01.png
   - Modal Odeslat zprávu, „Komu chcete odeslat tuto zprávu ?“, oba checkboxy Firma i Uchazeč zaškrtnuté, Zrušit / Pokračovat. Potvrzuje text.
4. **#4 Odeslání zprávy – potvrzení nezaškrtnuté** – `.../2026-12/zpravy-odeslani-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslani-02.png
   - „Česká Republika“, Firmy - 10 235 zpráv, Uchazeči - 63 254 zpráv, nezaškrtnuté žluté potvrzení, Zpět / Odeslat (teal). **Rozchází se** s textem „tlačítko Odeslat je neaktivní“ – je vykreslené jako aktivní teal.
5. **#5 Odeslání zprávy – potvrzení zaškrtnuté** – `.../2026-12/zpravy-odeslani-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslani-03.png
   - Stejné, checkbox zaškrtnutý, Odeslat teal. Potvrzuje text.
6. **#6 Odeslání zprávy – výsledek** – `.../2026-12/zpravy-odeslani-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-odeslani-04.png
   - Zelený ✓ „Tato zpráva byla úspěšně odeslána“, Plánovaná odstávka služeb, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text: „tlačítko Odeslat je neaktivní“ (nezaškrtnuté potvrzení) vs. screenshot #4: Odeslat je teal stejně jako v #5 (disabled stav není vizuálně odlišený).
- Počty: záložka „K odeslání (4)“, nad seznamem „125 698 zpráv“, na stránce 3 řádky, stránkování 1/3 – mock nekonzistence.
- Potvrzení zobrazuje jen stát „Česká Republika“ a počty pro firmy/uchazeče; text neříká, jak se chovají další státy ani co znamená 10 235 / 63 254 vs. 125 698.
- Text výslovně uvádí otevřený bod: **mazání/odvolání zprávy k odeslání před odesláním není dořešeno**; ve výpisu/ detailu není žádné tlačítko Smazat.
- Ikona kopírování v hlavičce detailu není v textu vysvětlená (pravděpodobně kopie zprávy).
- Není popsáno, zda výběr příjemců „Firma“/„Uchazeč“ ovlivní počty v potvrzení (screenshot potvrzuje oba najednou).

## Poznámka pro krokovou vizualizaci
- `Admin → Zprávy → K odeslání (výpis)` → `Klik řádek → Detail zprávy k odeslání`.
- `Detail → Odeslat → Modal „Komu chcete odeslat tuto zprávu ?“ → [checkbox Firma / Uchazeč] → Pokračovat`.
- `Pokračovat → Potvrzení „Opravdu si přejete odeslat tuto zprávu ?“ (počty Firmy/Uchazeči pro stát)`.
- `Zaškrtnout „Uvědomuji si…“ → Odeslat aktivní → Odeslat → „Tato zpráva byla úspěšně odeslána“ → Ok → Odeslané zprávy`.
- `Detail → Upravit → Editor zpráv`; `Detail → taby → Odeslané zprávy`; `+ Nová zpráva → modal Nová zpráva`.
- `Odeslání – Zpět → výběr příjemců`; `Zrušit/× → zpět do detailu`.

## Tooling potřeba v Atrium
- Evidence e-mailových zpráv se stavem (K odeslání / Odeslaná), šablonou těla, historií úprav a příjemci.
- Vícekrokový modal odeslání (výběr příjemců → nevratné potvrzení s disabled tlačítkem → výsledek) a model hromadných počtů příjemců po státech.
- Taby se počty, řazení, stránkování a náhled e-mailové šablony (hlavička/patička).
