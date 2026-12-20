# Smluvní dokumenty – Verze

- **ID:** `admin/nastaveni-O0t/smluvni-dokumenty-verze`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-verze
- **Důvěryhodnost:** střední – 25 screenshotů detailně pokrývá stavový automat verzí, vydávání, mazání, ukládání i editaci vystavené verze a stavy překladů; text místy používá nejasné termíny („Navyplněný jazyk“) a jeden výsledkový modal má starý titul.

## Shrnutí
Správa **verzí smluvního dokumentu** a jejich překladů (jazykových lokalizací) v administraci. Verze dokumentu prochází stavy Nevyplněná → Částečně vyplněná → Připravená → Čeká na platnost (Vystavena) → Platná (Vystavena), případně Vystavena. Admin může verzi vystavit (s datem začátku platnosti a volbou vynucení potvrzení), editovat obsah po jazycích, ukládat změny (i již vystavené verze – jen formát) a mazat verze (u čekající na platnost s e-mailem o zneplatnění).

## Aktéři a oprávnění
- **Admin** v administraci (Nastavení → Smluvní dokumenty → detail dokumentu → Verze dokumentu). Otevírá Možnosti verze, edituje překlady, vystavuje a maže verze.
- Editor verzí běží na adrese `http://www.actijobs.cz` (vidět v URL liště na screenshotech #19, #21–#24).
- Firmy/uchazeči nevidí; dostanou dokument k potvrzení (volba „Vynutit potvrzení dokumentu“).

## Obrazovky a stavy
1. **Seznam verzí** (obr. 1 `ns-verze-pridani.png`): tři bloky „Verze dokumentu“ s teal **＋** tlačítkem vpravo; každý řádek „Verze N“ + „od dd.mm.yyyy“ (příp. „od 01.01.2024 - 01.01.2025“), vpravo stavové badge a tlačítko **„…“** (u starší varianty jen stav Vystavena + ikona lupy):
   - Verze 4 / od 01.01.2026 – **Nevyplněná** (růžová)
   - Verze 3 / od 01.01.2025 – **Čeká na platnost** (modrá) + **Vystavena** (šedá)
   - Verze 2 / od 01.01.2024 - 01.01.2025 – **Platná** (zelená) + **Vystavena** (šedá)
   - Verze 1 / od 01.01.2025 – jen **Vystavena** (šedá) + lupa (bez „…“)
   - Další blokyují Připravenou verzi.
2. **Typy verzí (legenda)** (obr. 2 `ns-verze-typy.png`): badge **Nevyplněná** (růžová), **Částečně vyplněná** (růžová), **Připravená** (oranžová), **Čeká na platnost** (modrá) + **Vystavena** (šedá), **Platná** (zelená) + **Vystavena** (šedá), **Vystavena** (šedá).
3. **Možnosti verze** (obr. 3 `ns-verze-pripraveny-01.png`):
   - Modal **„Možnosti“** + teal ×; položky s ikonami: **Vystavit** (šipka v kruhu), **Náhled** (lupa), **Editovat** (tužka ve čtverci), **Smazat** (koš).
4. **Možnosti verze – Vystavit nedostupné** (obr. 4 `ns-verze-pripraveny-02.png`):
   - Položka **Vystavit** zešedlá s podtextem **„Vystavit můžeš až ve chvíli kdy neexistuje verze "Čeká na platnost"“**; Náhled, Editovat, Smazat zůstávají.
5. **Vystavit verzi – potvrzení** (obr. 5 `ns-verze-pripraveny-04.png`):
   - Modal **„Vystavit verzi“** + ×; **„Opravdu si přeješ vystavit tuto verzi ?“**, **„Verze č.2“**, magentový text **„Bude odeslán informační email“**.
   - Pole **„Datum začátku platnosti *“** (datum).
   - Toggle **„Vynutit potvrzení dokumentu“** + helper „Všem uživatelům se zobrazí potvrzovací stránka tohoto dokumentu. Bez potvrzení nebudou moci využívat svůj účet.“
   - Dole **Zpět** / teal **Vystavit**.
6. **Verze vystavena** (obr. 6 `ns-verze-pripraveny-06.png`):
   - Modal s titulkem **„Smazat verzi“** (zjevně starý/nesprávný header) + ×, zelené ✓, **„Tato verze byla úspěšně vystavena“**, **„Verze č.2“**, **Ok**.
7. **Smazat verzi – bez potvrzení** (obr. 7 `ns-verze-pripraveny-03.png`) a **potvrzeno** (obr. 8 `ns-verze-pripraveny-05.png`):
   - Modal **„Smazat verzi“** + ×; **„Opravdu si přejěš smazat tuto verzi ?“** (na screenshotu „přejěš“), **„Verze č.2“**; žlutý checkbox **„Potvrzuji, že chci smazat tuto verzi dokumentu“** + warning trojúhelník; dole **Zpět** / **Smazat** (světle růžové → aktivní červeno-růžové).
8. **Verze smazána** (obr. 9 `ns-verze-pripraveny-07.png`):
   - „Smazat verzi“ + ×, ✓, **„Tato verze byla úspěšně smazána“**, **„Verze č.2“**, **Ok**.
9. **Čeká na platnost – Možnosti** (obr. 10 `ns-verze-ceka2-01.png`):
   - Modal „Možnosti“ + ×; jen **Náhled**, **Editovat**, **Smazat** (bez Vystavit).
10. **Čeká na platnost – smazání (varování)** (obr. 11 `ns-verze-ceka2-02.png` nezaškrtnuté, obr. 12 `ns-verze-ceka2-03.png` zaškrtnuté):
    - Modal **„Smazat verzi“** + ×; oranžový warning box **„Pozor / Bude odeslán email o zneplatnění této verze podmínek z důvodu administrativní chyby“**.
    - **„Opravdu si přejěš smazat tuto verzi ?“**, **„Verze č.3“**; checkbox **„Potvrzuji, že chci smazat tuto verzi dokumentu“** + trojúhelník; Zpět / Smazat (světle růžové → aktivní).
11. **Čeká na platnost – verze smazána** (obr. 13 `ns-verze-ceka2-04.png`):
    - „Smazat verzi“ + ×, ✓, **„Tato verze byla úspěšně smazána“**, **„Verze č.3“**, **Ok**.
12. **Uložení dokumentu – nevystavený** (obr. 14 `ns-verze-ulozeni-nev-01.png`) a **výsledek** (obr. 15 `ns-verze-ulozeni-nev-02.png`):
    - Modal **„Uložit dokument“** + ×; **„Opravdu si přejěš uložit změny v této verzi ?“**, **„Verze č.2“**; sekce **„Jazyky, kde jsou připraveny změny“** s chipy `CS-CZ`, `SK-SK`; Zavřít / Uložit.
    - Výsledek: **„Změny v této verzi byly úspěšně uloženy“**, „Verze č.2“, **„Jazyky, kde byly provedeny změny“** `CS-CZ`, `SK-SK`; dole **„Zavřít editaci“** (outline) a **„Pokračovat v úpravě“** (teal).
13. **Uložení dokumentu – vystavený** (obr. 16 `ns-verze-ulozeni-vys2-01.png` nezaškrtnuté, obr. 17 `ns-verze-ulozeni-vys2-02.png` zaškrtnuté, obr. 18 `ns-verze-ulozeni-vys2-03.png` výsledek):
    - Modal „Uložit dokument“ + ×; oranžový banner **„Ukládáš úpravy již vystavené verze dokumentu“**; „Opravdu si přejěš uložit změny v této verzi ?“, „Verze č.2“; „Jazyky, kde jsou připraveny změny“ `CS-CZ`, `SK-SK`; žlutý checkbox **„Uvědomuji si, že změny již vystavené verze dokumentu mají upravovat pouze formát nikoliv obsah. O těchto úpravách nebude nikdo notifikován.“** + trojúhelník; Zavřít / Uložit.
    - Výsledek shodný s #15: „Změny v této verzi byly úspěšně uloženy“, „Verze č.2“, Jazyky, kde byly provedeny změny `CS-CZ`, `SK-SK`, Zavřít editaci / Pokračovat v úpravě.
14. **Editace již vystavené verze** (obr. 19 `ns-verze-editace3.png`):
    - Editor bez admin sidebaru, nahoře taby **Editace** (aktivní) | **Náhled**, vpravo teal ×.
    - Oranžový banner **„Upravuješ již vystavenou verzi dokumentu“**.
    - Karta: **„Obchodní podmínky pro zaměstnavatele“**, podtitul „Obchodní podmínky EU“; řádek **„Verze č.1“** + badge **Platná** (zelená) + **Vystavena** (šedá); řada jazykových chipů s vlajkami `CS-CZ` (s diamantem, vybraný), `SK-SK`, `DE-DE` (sytější/teal), `NL-BE`, `DE-BE`, `DE-AT`; editor blok **„Html kód“** s HTML obsahem; dole vpravo info ikona **ⓘ** a teal **Uložit**.
15. **Platná verze – Možnosti** (obr. 20 `ns-verze-platny.png`):
    - Modal „Možnosti“ + ×; jen **Náhled** a **Editovat** (bez Smazat/Vystavit).
16. **Stavy překladů – vyplněný jazyk** (obr. 21 `ns-verze-jazyk-vyplneny3.png`):
    - Editor, Editace aktivní; verze „Verze č.1“ s badge **Nevyplněná** (růžová); vybraný chip `CS-CZ` (bílý s teal rámečkem + diamant), `SK-SK` světle teal, ostatní šedé; blok „Html kód“ vyplněný.
17. **Stavy překladů – nevyplněný jazyk** (obr. 22 `ns-verze-jazyk-nevyplneny3.png`):
    - Vybraný chip `DE-DE` s růžovým podbarvením, blok „Html kód“ prázdný.
18. **Stavy překladů – „navyplněný“** (obr. 23 `ns-verze-jazyk-navyplneny3.png`):
    - Aktivní tab **Náhled**, vybraný `DE-DE` (růžový), místo obsahu dashed placeholder **„＋ Vytvořit dokument“**; dole Uložit.
19. **Stavy překladů – navázaný jazyk** (obr. 24 `ns-verze-jazyk-navazany3.png`):
    - Editace aktivní; „Verze č.1“ + badge **Připravená** (oranžová); vybraný chip `DE-BE` (bílý s teal rámečkem); magentový text **„Jazyková verze DE-BE je automaticky převzatá z jazykové verze DE-DE“**; blok „Html kód“ se zešedlým (read-only) obsahem.
20. **Nápověda k verzím** (obr. 25 `ns-verze-napoveda-01.png`):
    - Modal **„Nápověda“** / podtitul **„Editace dokumentu“** + teal ×; legenda: diamant **„Originální jazyková verze“**, růžový čtverec **„Nevyplněný jazyk“**, teal čtverec **„Vyplněný jazyk“**, šedý čtverec **„Provázaný jazyk z jiné země“**; dole **Zavřít**.

## Uživatelský průběh (kroky)
1. V detailu dokumentu u sekce **Verze dokumentu** admin klikne **＋** → založí se nová verze (Nevyplněná) / nebo otevře existující verzi.
2. U verze klikne **„…“** → modal **Možnosti** podle stavu:
   - Připravená: Vystavit, Náhled, Editovat, Smazat (Vystavit je nedostupné, pokud existuje verze ve stavu „Čeká na platnost“ – podtext „Vystavit můžeš až ve chvíli kdy neexistuje verze "Čeká na platnost"“).
   - Připravená s čekající verzí: Vystavit zešedlé, ostatní aktivní.
   - Čeká na platnost: Náhled, Editovat, Smazat.
   - Platná: Náhled, Editovat.
3. **Vystavit**: Možnosti → Vystavit → modal „Vystavit verzi“ (Opravdu si přeješ vystavit tuto verzi? + „Verze č.N“ + „Bude odeslán informační email“) → vyplnit **Datum začátku platnosti\*** a případně zapnout **Vynutit potvrzení dokumentu** → **Vystavit** → modal „Smazat verzi“ (sic) s hláškou **„Tato verze byla úspěšně vystavena“** → Ok. Verze přejde do **Čeká na platnost** (s badge Vystavena) a po datu do **Platná**.
4. **Smazat verzi (Připravená/obecná)**: Možnosti → Smazat → modal „Smazat verzi“ (Opravdu si přejěš smazat tuto verzi? + Verze č.N) → zaškrtnout **„Potvrzuji, že chci smazat tuto verzi dokumentu“** → **Smazat** → **„Tato verze byla úspěšně smazána“** → Ok.
5. **Smazat verzi (Čeká na platnost)**: Možnosti → Smazat → modal „Smazat verzi“ s oranžovým boxem **Pozor: Bude odeslán email o zneplatnění této verze podmínek z důvodu administrativní chyby** → zaškrtnout potvrzení → Smazat → **„Tato verze byla úspěšně smazána“** → Ok.
6. **Editace / Náhled**: Možnosti → Editovat → editor verzí (taby Editace | Náhled, jazykové chipy, blok „Html kód“); Náhled → render dokumentu (nebo „＋ Vytvořit dokument“ u prázdného jazyka).
7. **Uložit (nevystavená verze)**: v editoru **Uložit** → modal „Uložit dokument“ (Opravdu si přejěš uložit změny v této verzi? + Verze č.N + Jazyky, kde jsou připraveny změny) → **Uložit** → „Změny v této verzi byly úspěšně uloženy“ + Jazyky, kde byly provedeny změny → **Zavřít editaci** | **Pokračovat v úpravě**.
8. **Uložit (již vystavená verze)**: v editoru s bannerem „Upravuješ již vystavenou verzi dokumentu“ **Uložit** → modal s bannerem „Ukládáš úpravy již vystavené verze dokumentu“ → zaškrtnout **„Uvědomuji si, že změny již vystavené verze dokumentu mají upravovat pouze formát nikoliv obsah. O těchto úpravách nebude nikdo notifikován.“** → **Uložit** → výsledek se stejnými volbami Zavřít editaci / Pokračovat v úpravě.
9. **Přepínání jazyka**: klik na jazykový chip (CS-CZ, SK-SK, DE-DE, NL-BE, DE-BE, DE-AT) → načte se obsah daného překladu; barva chipu indikuje stav (bílý/teal = vybraný, teal = vyplněný, růžový = nevyplněný, šedý = nevyplněný/ostatní, navázaný = přebírá obsah z originálu).
10. **Nápověda**: tlačítko ⓘ / Nápověda → modal s legendou barev a diamantu → Zavřít.

## Formuláře, pole a tabulky
- Seznam verzí: Verze N, „od datum“ / „od – do“, stavové badge, tlačítko „…“ (případně lupa).
- Možnosti: Vystavit / Náhled / Editovat / Smazat (podle stavu).
- Vystavit verzi: **Datum začátku platnosti\*** (datum), toggle **Vynutit potvrzení dokumentu**, tlačítka Zpět / Vystavit.
- Smazat verzi: checkbox **Potvrzuji, že chci smazat tuto verzi dokumentu**, Zpět / Smazat.
- Uložit dokument: seznam „Jazyky, kde jsou připraveny změny“ (chipy), checkbox u vystavené verze, Zavřít / Uložit.
- Editor: taby Editace/Náhled, jazykové chipy s vlajkou + kódem, blok **Html kód** (textarea), tlačítko **Uložit**, info ⓘ.
- Nápověda: legenda (diamant = Originální jazyková verze, růžový = Nevyplněný jazyk, teal = Vyplněný jazyk, šedý = Provázaný jazyk z jiné země), Zavřít.

## Pravidla a validace
- **Stavový automat verze**: Nevyplněná → Částečně vyplněná → Připravená → Čeká na platnost (+ Vystavena) → Platná (+ Vystavena); samostatný stav Vystavena.
- **Vystavit lze jen tehdy, když neexistuje verze ve stavu „Čeká na platnost“** (jinak je položka Vystavit zešedlá s vysvětlením).
- Vystavení vyžaduje **Datum začátku platnosti** (povinné *), odešle se **informační e-mail**; volba **Vynutit potvrzení dokumentu** zobrazí všem uživatelům potvrzovací stránku a bez potvrzení nemohou využívat účet.
- Smazání verze vyžaduje zaškrtnutí potvrzení; u verze ve stavu **Čeká na platnost** se navíc odešle **e-mail o zneplatnění této verze podmínek z důvodu administrativní chyby**.
- U **již vystavené verze** lze upravovat **pouze formát, nikoliv obsah**; o úpravách nebude nikdo notifikován (vyžaduje explicitní zaškrtnutí).
- Po uložení se zobrazí seznam jazyků, kde byly změny provedeny, a volba Zavřít editaci / Pokračovat v úpravě.
- **Stavy překladů (jazyků)**: Vyplněný (má obsah), Nevyplněný (bez obsahu), Navázaný/Provázaný (automaticky přebírá obsah z jiného jazyka – v editoru read-only, hláška „Jazyková verze DE-BE je automaticky převzatá z jazykové verze DE-DE“), Originální (diamant).
- Verze ve stavu „Platná“ nabízí jen Náhled a Editovat (nelze smazat/vystavit).

## Navigace a vazby
- Vstup: Detail dokumentu → sekce **Verze dokumentu** (＋ / „…“).
- Editor verzí (taby Editace/Náhled, Uložit) – návrat do detailu dokumentu.
- Nápověda (modal) – legenda stavů.
- Související stránky: Smluvní dokumenty – Výpis a detail, Typy dokumentu, Lokalizace.

## Data a entity
- **Verze dokumentu**: číslo verze, platnost od–do, stav (Nevyplněná, Částečně vyplněná, Připravená, Čeká na platnost, Vystavena, Platná), datum začátku platnosti, příznak Vynutit potvrzení dokumentu, jazykové překlady.
- **Překlad verze**: jazyk/kód (CS-CZ, SK-SK, DE-DE, NL-BE, DE-BE, DE-AT), obsah (HTML kód), stav (vyplněný/nevyplněný/navázaný), vazba na zdrojový jazyk.
- **Notifikace**: informační e-mail při vystavení, e-mail o zneplatnění při smazání čekající verze.

## Obrázky (co na nich skutečně je)
1. **#1 Přidání verze – seznam** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-verze-pridani.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pridani.png
   - Tři bloky „Verze dokumentu“ s verzemi a badge (Nevyplněná, Čeká na platnost + Vystavena, Platná + Vystavena, Připravená, Vystavena + lupa), ＋ a „…“. Potvrzuje text.
2. **#2 Typy verzí** – `.../2026-11/ns-verze-typy.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-typy.png
   - Legenda badge: Nevyplněná, Částečně vyplněná, Připravená, Čeká na platnost + Vystavena, Platná + Vystavena, Vystavena. Potvrzuje text.
3. **#3 Možnosti verze** – `.../2026-11/ns-verze-pripraveny-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-01.png
   - Možnosti: Vystavit, Náhled, Editovat, Smazat. Potvrzuje text.
4. **#4 Možnosti verze – Vystavit nedostupné** – `.../2026-11/ns-verze-pripraveny-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-02.png
   - Vystavit zešedlé s podtextem „Vystavit můžeš až ve chvíli kdy neexistuje verze "Čeká na platnost"“. Potvrzuje text.
5. **#5 Vystavit verzi** – `.../2026-11/ns-verze-pripraveny-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-04.png
   - Modal Vystavit verzi: Verze č.2, „Bude odeslán informační email“, Datum začátku platnosti *, toggle Vynutit potvrzení dokumentu + helper, Zpět / Vystavit. Potvrzuje text.
6. **#6 Verze vystavena** – `.../2026-11/ns-verze-pripraveny-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-06.png
   - Titulek „Smazat verzi“ (chyba), ✓ „Tato verze byla úspěšně vystavena“, Verze č.2, Ok. **Rozchází se** s textem v titulku modalu.
7. **#7 Smazat verzi – bez potvrzení** – `.../2026-11/ns-verze-pripraveny-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-03.png
   - Smazat verzi, Verze č.2, nezaškrtnuté potvrzení, Zpět / Smazat (světle růžové). Potvrzuje text.
8. **#8 Smazat verzi – potvrzeno** – `.../2026-11/ns-verze-pripraveny-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-05.png
   - Zaškrtnuté potvrzení, Smazat aktivní. Potvrzuje text.
9. **#9 Verze smazána** – `.../2026-11/ns-verze-pripraveny-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-pripraveny-07.png
   - „Tato verze byla úspěšně smazána“, Verze č.2, Ok. Potvrzuje text.
10. **#10 Čeká na platnost – okno 1** – `.../2026-11/ns-verze-ceka2-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ceka2-01.png
    - Možnosti: Náhled, Editovat, Smazat. Potvrzuje text.
11. **#11 Čeká na platnost – okno 2** – `.../2026-11/ns-verze-ceka2-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ceka2-02.png
    - Smazat verzi s orange boxem „Pozor / Bude odeslán email o zneplatnění této verze podmínek z důvodu administrativní chyby“, Verze č.3, nezaškrtnutý checkbox, Zpět / Smazat. Potvrzuje text.
12. **#12 Čeká na platnost – okno 3** – `.../2026-11/ns-verze-ceka2-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ceka2-03.png
    - Zaškrtnuté potvrzení, Smazat aktivní. Potvrzuje text.
13. **#13 Čeká na platnost – verze smazána** – `.../2026-11/ns-verze-ceka2-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ceka2-04.png
    - „Tato verze byla úspěšně smazána“, Verze č.3, Ok. Potvrzuje text.
14. **#14 Uložení dokumentu – nevystavený** – `.../2026-11/ns-verze-ulozeni-nev-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ulozeni-nev-01.png
    - Uložit dokument, Verze č.2, Jazyky kde jsou připraveny změny (CS-CZ, SK-SK), Zavřít / Uložit. Potvrzuje text.
15. **#15 Uložení dokumentu – nevystavený, výsledek** – `.../2026-11/ns-verze-ulozeni-nev-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ulozeni-nev-02.png
    - ✓ „Změny v této verzi byly úspěšně uloženy“, Verze č.2, Jazyky kde byly provedeny změny (CS-CZ, SK-SK), Zavřít editaci / Pokračovat v úpravě. Potvrzuje text.
16. **#16 Uložení dokumentu – vystavený** – `.../2026-11/ns-verze-ulozeni-vys2-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ulozeni-vys2-01.png
    - Banner „Ukládáš úpravy již vystavené verze dokumentu“, nezaškrtnutý žlutý checkbox o úpravě pouze formátu, Zavřít / Uložit. Potvrzuje text.
17. **#17 Uložení dokumentu – vystavený, výsledek (checkbox)** – `.../2026-11/ns-verze-ulozeni-vys2-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ulozeni-vys2-02.png
    - Jak #16 se zaškrtnutým checkboxem. Potvrzuje text.
18. **#18 Uložení dokumentu – vystavený, výsledek** – `.../2026-11/ns-verze-ulozeni-vys2-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-ulozeni-vys2-03.png
    - ✓ „Změny v této verzi byly úspěšně uloženy“, Verze č.2, Jazyky kde byly provedeny změny (CS-CZ, SK-SK), Zavřít editaci / Pokračovat v úpravě. Potvrzuje text.
19. **#19 Editace již vystavené verze** – `.../2026-11/ns-verze-editace3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-editace3.png
    - Editor s URL http://www.actijobs.cz, taby Editace/Náhled, banner „Upravuješ již vystavenou verzi dokumentu“, Verze č.1 (Platná, Vystavena), jazykové chipy, blok Html kód s HTML, ⓘ a Uložit. Potvrzuje text.
20. **#20 Platná verze – Možnosti** – `.../2026-11/ns-verze-platny.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-platny.png
    - Možnosti: Náhled, Editovat. Potvrzuje text.
21. **#21 Překlad – vyplněný** – `.../2026-11/ns-verze-jazyk-vyplneny3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-jazyk-vyplneny3.png
    - Vybraný CS-CZ (s diamantem), vyplněný Html kód, badge Nevyplněná, chip SK-SK teal. Potvrzuje text.
22. **#22 Překlad – nevyplněný** – `.../2026-11/ns-verze-jazyk-nevyplneny3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-jazyk-nevyplneny3.png
    - Vybraný DE-DE růžový, prázdný Html kód. Potvrzuje text.
23. **#23 Překlad – navyplněný** – `.../2026-11/ns-verze-jazyk-navyplneny3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-jazyk-navyplneny3.png
    - Náhled, DE-DE růžový, dashed placeholder „＋ Vytvořit dokument“. **Rozchází se / nejasné**: titulek „navyplněný“ vs. prázdný obsah v náhledu.
24. **#24 Překlad – navázaný** – `.../2026-11/ns-verze-jazyk-navazany3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-jazyk-navazany3.png
    - Vybraný DE-BE, hláška „Jazyková verze DE-BE je automaticky převzatá z jazykové verze DE-DE“, read-only Html kód, badge Připravená. Potvrzuje text.
25. **#25 Nápověda k verzím** – `.../2026-11/ns-verze-napoveda-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-verze-napoveda-01.png
    - Nápověda / Editace dokumentu: Originální jazyková verze (diamant), Nevyplněný jazyk (růžový), Vyplněný jazyk (teal), Provázaný jazyk z jiné země (šedý), Zavřít. Potvrzuje text (terminologie „Provázaný“ vs. text „Navázaný“).

## Rozpory a otevřené otázky
- **#6 titulek „Smazat verzi“** u výsledku vystavení („Tato verze byla úspěšně vystavena“) – zjevně starý modal.
- **„Navyplněný jazyk“** v textu („stav překladu po doplnění“) je nejasný pojem; screenshot #23 „Překlad – navyplněný“ ukazuje prázdný náhled s „＋ Vytvořit dokument“. Pravděpodobně překlep (možná „nevyplněný“ / „napůl vyplněný“).
- **Terminologie překladů**: text „Navázaný jazyk“, Nápověda „Provázaný jazyk z jiné země“, editor „automaticky převzatá z jazykové verze“.
- **Tykání v modalech** („Opravdu si přejěš…“, „Vystavit můžeš…“, „Ukládáš úpravy…“) – na screenshotu je u „přejěš“ vidět překlep („přejěš“ místo „přeješ“).
- **Tlačítko „…“ vs. lupa** v seznamu verzí: starší varianta má u řádku jen Vystavena lupu, novější „…“.
- Text „Verze čekající na platnost: Výsledek: Tato verze byla úspěšně smazána…“ je v sylabu vět uvozen matoucně (výsledek je před popsáním oken).
- Chybí popis, kdo a jak zakládá novou verzi (zda ＋ ihned vytvoří Verze N+1), a jak se počítá datum „od–do“ (validita verze).

## Poznámka pro krokovou vizualizaci
- `Detail dokumentu → Verze dokumentu → „…“ → Možnosti [Vystavit | Náhled | Editovat | Smazat]` (varianty podle stavu; Vystavit disabled při existenci Čeká na platnost).
- `Možnosti → Vystavit → Modal Vystavit verzi (Datum začátku platnosti*, Vynutit potvrzení dokumentu) → Vystavit → „Tato verze byla úspěšně vystavena“ → Ok`.
- `Možnosti → Smazat → Modal Smazat verzi [bez/ s orange Pozor boxem pro Čeká na platnost] → checkbox → Smazat → „Tato verze byla úspěšně smazána“ → Ok`.
- `Možnosti → Editovat → Editor (Editace | Náhled, jazykové chipy CS-CZ…DE-AT, Html kód) → Uložit`.
- `Uložit (nevystavená) → Uložit dokument → Uložit → „Změny v této verzi byly úspěšně uloženy“ → Zavřít editaci | Pokračovat v úpravě`.
- `Uložit (vystavená) → banner + checkbox „pouze formát nikoliv obsah“ → Uložit → výsledek`.
- `Editor → chip jazyka (vyplněný / nevyplněný / navázaný read-only) → Náhled (obsah nebo „＋ Vytvořit dokument“)`; `ⓘ → Nápověda (legenda barev) → Zavřít`.

## Tooling potřeba v Atrium
- Stavový automat verze dokumentu (6 stavů + odvozená Vystavena), akce podle stavu, plánované datum platnosti a přechod Čeká na platnost → Platná.
- Editor verzí s jazykovými chipy (barevné stavy vyplněný/nevyplněný/navázaný/originál), read-only navázané překlady a HTML obsah.
- Modály s dynamickým obsahem (varování, checkboxy, disabled tlačítka), notifikační e-maily (vystavení / zneplatnění), přepínání Zavřít editaci / Pokračovat v úpravě.
