# Státy – Bankovní údaje

- **ID:** `admin/nastaveni-O0t/staty-bankovni-udaje`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-bankovni-udaje
- **Důvěryhodnost:** vysoká – 14 screenshotů pokrývá přidání i úpravu bankovních údajů včetně obou chybových stavů, potvrzení, porovnání původního/nového účtu a tokenu; drobná mock nekonzistence je v tom, že původní a nový účet mají na screenshotu shodné hodnoty.

## Shrnutí
Správa **bankovních údajů ActiUnit pro daný stát** v administraci. Otevírá se z detailu státu tlačítkem editace (tužka) u sekce **Bankovní údaje ActiUnit**. Admin vybere banku a zadá API token, systém z tokenu načte název účtu, číslo účtu, IBAN a SWIFT, ověří platnost tokenu a jedinečnost účtu mezi státy, nechá vše potvrdit a poté umožní účet změnit nebo aktualizovat token.

## Aktéři a oprávnění
- **Admin** v administraci (Detail státu → Bankovní údaje ActiUnit). Může zadat banku + token, potvrdit přidání/změnu účtu, aktualizovat token.
- Firmy/uchazeči tuto obrazovku nevidí.

## Obrazovky a stavy
1. **Přidat bankovní údaje – prázdné** (obr. 1 `ns-st-banka-01.png`):
   - Modal **„Přidat bankovní údaje“** + teal ×; select **„Banka“** (vybráno `FIO`); pole **„Token“** (prázdné); dole teal **„Pokračovat“**.
2. **Přidat bankovní údaje – vyplněno** (obr. 2 `ns-st-banka-02.png`):
   - Banka `FIO`, Token vyplněn (mock řetězec `mKhbzuyN!23478mdoijG`), Pokračovat.
3. **Přidat – neplatný token** (obr. 3 `ns-st-banka-03.png`):
   - Modal „Přidat bankovní údaje“ + ×, růžové kruhové ✗, **„Tento token není platný“**, pod ním hodnota tokenu, dole **Zpět** (outline).
4. **Přidat – účet již používán** (obr. 4 `ns-st-banka-04.png`):
   - Modal „Přidat bankovní údaje“ + ×, růžové kruhové ✓?, text **„Tento účet je již používán pro stát "Slovensko"“** a číslo účtu `2900480379/2010`, dole **Zpět**.
5. **Přidat – potvrzení (rekapitulace)** (obr. 5 `ns-st-banka-05.png`):
   - Modal „Přidat bankovní údaje“ + ×, **„Opravdu si přejete přidat tyto bankovní údaje ?“**
   - Řádky: `Název banky : FIO`, `Název účtu : Jobs.cz`, `Číslo účtu : 2900480379/2010`, `IBAN : CZ1820100000002900480379`, `SWIFT : FIOBCZPPXXX`.
   - Dole **Zpět** / teal **Přidat**.
6. **Bankovní údaje přidány** (obr. 6 `ns-st-banka-06.png`):
   - Modal „Přidat bankovní údaje“ + ×, zelené ✓, **„Tyto bankovní údaje byly přidány“**, stejná rekapitulace (FIO, Jobs.cz, 2900480379/2010, IBAN, SWIFT), **Ok**.
7. **Úprava bankovních údajů – prázdné** (obr. 7 `ns-st-banka-07.png`):
   - Modal **„Úprava bankovních údajů“** + ×; select **„Banka“** (`FIO`); pole **„Nový token“** (prázdné); **Pokračovat**.
8. **Úprava – nový token** (obr. 8 `ns-st-banka-08.png`): Banka `FIO`, Nový token vyplněn, Pokračovat.
9. **Úprava – neplatný token** (obr. 9 `ns-st-banka-09.png`): „Úprava bankovních údajů“ + ×, ✗ **„Tento token není platný“** + token, **Zpět**.
10. **Úprava – účet již používán** (obr. 10 `ns-st-banka-10.png`): „Úprava bankovních údajů“ + ×, **„Tento účet je již používán pro stát "Slovensko"“** + `2900480379/2010`, **Zpět**.
11. **Změna bankovního účtu – potvrzení** (obr. 11 `ns-st-banka-11.png`):
    - Modal „Úprava bankovních údajů“ + ×; **„Opravdu si přejete změnit bankovní účet ?“**
    - Blok **„Původní účet“** (červená ikona ⊟) – Název banky FIO, Název účtu Jobs.cz, Číslo účtu 2900480379/2010, IBAN CZ1820100000002900480379, SWIFT FIOBCZPPXXX.
    - Blok **„Nový účet“** (zelená ikona ⊞) – stejné řádky (v mocku shodné hodnoty).
    - Dole **Zpět** / teal **Změnit**.
12. **Aktualizace tokenu – potvrzení** (obr. 12 `ns-st-banka-12.png`):
    - Modal „Úprava bankovních údajů“ + ×; **„Opravdu si přejete aktualizovat token pro tento účet ?“**
    - Řádky Název banky FIO, Název účtu Jobs.cz, Číslo účtu 2900480379/2010, IBAN CZ1820100000002900480379, SWIFT FIOBCZPPXXX; dole **Zpět** / teal **Aktualizovat**.
13. **Bankovní účet změněn** (obr. 13 `ns-st-banka-13.png`):
    - Modal „Úprava bankovních údajů“ + ×, zelené ✓, **„Bankovní účet byl změněn“**, **Ok**.
14. **Bankovní účet změněn – po aktualizaci tokenu** (obr. 14 `ns-st-banka-14.png`):
    - Stejný výsledkový modal „Bankovní účet byl změněn“ + Ok (po aktualizaci tokenu).

## Uživatelský průběh (kroky)
1. Admin v **Detailu státu** klikne u sekce **Bankovní údaje ActiUnit** na tužku → otevře se modal **Přidat bankovní údaje** (pokud ještě nejsou) nebo **Úprava bankovních údajů**.
2. **Přidání**: vybere **Banku** (FIO) a zadá **Token** → **Pokračovat**.
   - Systém token ověří: neplatný → modal ✗ **„Tento token není platný“** (zobrazí token) → **Zpět**.
   - Účet už používá jiný stát → modal **„Tento účet je již používán pro stát "Slovensko"“** + číslo účtu → **Zpět**.
   - OK → rekapitulace **„Opravdu si přejete přidat tyto bankovní údaje ?“** (banka, název účtu, číslo účtu, IBAN, SWIFT) → **Přidat** (nebo Zpět) → **„Tyto bankovní údaje byly přidány“** + rekapitulace → **Ok**.
3. **Úprava**: modal **Úprava bankovních údajů** → vybere Banku (FIO) a zadá **Nový token** → **Pokračovat**.
   - Chybové větve stejné: „Tento token není platný“ (se zobrazeným tokenem) a „Tento účet je již používán pro stát "Slovensko"“ (s číslem účtu) → Zpět.
   - Úspěch: potvrzení **„Opravdu si přejete změnit bankovní účet ?“** s porovnáním **Původní účet** vs. **Nový účet** → **Změnit** → **„Bankovní účet byl změněn“** → **Ok**.
4. **Aktualizace tokenu u stávajícího účtu**: potvrzení **„Opravdu si přejete aktualizovat token pro tento účet ?“** s řádky účtu → **Aktualizovat** → **„Bankovní účet byl změněn“** → **Ok**.
5. Větev **Zpět** / × vrací na předchozí krok / zavírá modal.

## Formuláře, pole a tabulky
- **Banka** – select (FIO).
- **Token** (přidání) / **Nový token** (úprava) – textové pole (v mocku `mKhbzuyN!23478mdoijG`).
- Rekapitulace/porovnání: **Název banky**, **Název účtu**, **Číslo účtu**, **IBAN**, **SWIFT**.
- Tlačítka: Pokračovat / Zpět / Přidat / Změnit / Aktualizovat / Ok.

## Pravidla a validace
- Token se validuje u banky: neplatný token → **„Tento token není platný“**.
- Účet lze mít přiřazený jen jednomu státu: pokud už je používán (např. pro stát „Slovensko“), zobrazí se **„Tento účet je již používán pro stát "Slovensko"“** + číslo účtu.
- Z bankovního tokenu se načte název účtu, číslo účtu, IBAN a SWIFT (zobrazí se v rekapitulaci).
- Přidání i změna účtu vyžadují potvrzení; aktualizace tokenu má vlastní potvrzení „Opravdu si přejete aktualizovat token pro tento účet ?“.
- Po úspěchu se zobrazí výsledkový modal s ✓ a tlačítkem Ok.

## Navigace a vazby
- Vstup: **Státy – Detail státu** → sekce Bankovní údaje ActiUnit → tužka.
- Výstup: zpět do detailu státu (po Ok).
- Související stránky: Státy – Detail státu, Státy – Fakturační údaje (obdobný pattern s IČO a rejstříkem).

## Data a entity
- **Bankovní údaje ActiUnit (stát)**: banka (FIO), token (skrytý/validovaný), název účtu (Jobs.cz), číslo účtu (2900480379/2010), IBAN (CZ1820100000002900480379), SWIFT (FIOBCZPPXXX).
- **Vazba účet ↔ stát** (jedinečnost účtu mezi státy).

## Obrázky (co na nich skutečně je)
1. **#1 Přidat bankovní údaje – prázdné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-banka-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-01.png
   - Modal Přidat bankovní údaje: Banka FIO, prázdný Token, Pokračovat. Potvrzuje text.
2. **#2 Přidat bankovní údaje – vyplněno** – `.../2026-11/ns-st-banka-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-02.png
   - Banka FIO, Token vyplněn. Potvrzuje text.
3. **#3 Přidat bankovní údaje – neplatný token** – `.../2026-11/ns-st-banka-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-03.png
   - ✗ „Tento token není platný“ + token, Zpět. Potvrzuje text.
4. **#4 Přidat bankovní údaje – účet již použit** – `.../2026-11/ns-st-banka-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-04.png
   - „Tento účet je již používán pro stát "Slovensko"“ + 2900480379/2010, Zpět. Potvrzuje text; ikona je růžová (check v kruhu), ne čisté ✗.
5. **#5 Přidat bankovní údaje – potvrzení** – `.../2026-11/ns-st-banka-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-05.png
   - Opravdu si přejete přidat tyto bankovní údaje?, rekapitulace FIO/Jobs.cz/2900480379/2010/IBAN/SWIFT, Zpět / Přidat. Potvrzuje text.
6. **#6 Bankovní údaje přidány** – `.../2026-11/ns-st-banka-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-06.png
   - ✓ „Tyto bankovní údaje byly přidány“ + rekapitulace, Ok. Potvrzuje text.
7. **#7 Úprava bankovních údajů – prázdné** – `.../2026-11/ns-st-banka-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-07.png
   - Modal Úprava bankovních údajů: Banka FIO, Nový token prázdný, Pokračovat. Potvrzuje text.
8. **#8 Úprava bankovních údajů – nový token** – `.../2026-11/ns-st-banka-08.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-08.png
   - Nový token vyplněn, Pokračovat. Potvrzuje text.
9. **#9 Úprava – neplatný token** – `.../2026-11/ns-st-banka-09.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-09.png
   - ✗ „Tento token není platný“ + token, Zpět. Potvrzuje text.
10. **#10 Úprava – účet již používán** – `.../2026-11/ns-st-banka-10.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-10.png
    - „Tento účet je již používán pro stát "Slovensko"“ + 2900480379/2010, Zpět. Potvrzuje text.
11. **#11 Změna bankovního účtu – potvrzení** – `.../2026-11/ns-st-banka-11.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-11.png
    - Opravdu si přejete změnit bankovní účet?, Původní účet (červené ⊟) vs. Nový účet (zelené ⊞) s řádky FIO/Jobs.cz/2900480379/2010/IBAN/SWIFT, Zpět / Změnit. Potvrzuje text; **rozchází se** v tom, že oba účty mají na screenshotu identické hodnoty (mock).
12. **#12 Aktualizace tokenu – potvrzení** – `.../2026-11/ns-st-banka-12.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-12.png
    - „Opravdu si přejete aktualizovat token pro tento účet ?“ + řádky účtu, Zpět / Aktualizovat. Potvrzuje text.
13. **#13 Bankovní účet změněn** – `.../2026-11/ns-st-banka-13.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-13.png
    - ✓ „Bankovní účet byl změněn“, Ok. Potvrzuje text.
14. **#14 Bankovní účet změněn – po aktualizaci tokenu** – `.../2026-11/ns-st-banka-14.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-banka-14.png
    - Stejný výsledkový modal „Bankovní účet byl změněn“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **#11 porovnání účtů**: původní i nový účet mají shodné hodnoty (FIO, Jobs.cz, 2900480379/2010, stejný IBAN/SWIFT) – mock; není vidět, jak vypadá skutečně odlišný nový účet.
- **#14 výsledek**: po aktualizaci tokenu se zobrazí „Bankovní účet byl změněn“ (ne „Token byl aktualizován“) – text to zmiňuje („stejné potvrzení po aktualizaci tokenu“).
- **#4 ikona**: u chyby „účet je již používán“ je růžový kruh s ✓ (podobně jako u chyb), ne ✗ jako u neplatného tokenu.
- Není popsáno, jaké banky lze v selectu Banka vybrat (na screenshotu jen FIO) ani jak se token získává.
- Není popsáno, jak se z tokenu pozná název účtu / IBAN / SWIFT (mock hodnoty).
- Není popsáno, zda lze bankovní údaje odebrat nebo změnit banku na jinou.

## Poznámka pro krokovou vizualizaci
- `Detail státu → Bankovní údaje ActiUnit → tužka → Modal Přidat bankovní údaje [Banka (FIO), Token] → Pokračovat`.
- `Pokračovat → [neplatný token → ✗ „Tento token není platný“ → Zpět] | [účet používán → „Tento účet je již používán pro stát "Slovensko"“ → Zpět]`.
- `Pokračovat (OK) → Potvrzení „Opravdu si přejete přidat tyto bankovní údaje ?“ (rekapitulace) → Přidat → „Tyto bankovní údaje byly přidány“ → Ok`.
- `Úprava bankovních údajů [Banka, Nový token] → Pokračovat → potvrzení „Opravdu si přejete změnit bankovní účet ?“ (Původní účet vs. Nový účet) → Změnit → „Bankovní účet byl změněn“ → Ok`.
- `Aktualizace tokenu → „Opravdu si přejete aktualizovat token pro tento účet ?“ → Aktualizovat → „Bankovní účet byl změněn“ → Ok`.

## Tooling potřeba v Atrium
- Entita bankovních údajů státu s tokenem (mock validace), odvozenými poli (název účtu, číslo, IBAN, SWIFT) a jedinečností účtu mezi státy.
- Modální flow přidání/úprava s chybovými stavbami, potvrzením a diffem původní/nový účet, výsledkové modaly.
