# Lokalizace

- **ID:** `admin/nastaveni-O0t/lokalizace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/lokalizace
- **Důvěryhodnost:** střední – 28 screenshotů detailně pokrývá výpis, všechny varianty Možností, publikování/odpublikování (včetně blokací), navázání na originál, převod na originál, smazání a 9krokové přidání lokalizace; drobné nekonzistence v labelech tlačítek a v počtu kroků.

## Shrnutí
Správa **lokalizací dokumentů** (jazykových překladů položek dokumentu) v administraci. Lokalizace je buď **Originál**, nebo **Navázaná** na jiný originál (automaticky přebírá překlady), a lze ji **Publikovat / Odpublikovat**. Admin zakládá nové lokalizace (výběr jazyka, typ Originál/Navázaná), publikuje je (jen když jsou vyplněné všechny položky), odpublikuje (jen když není přiřazená ke státům a nemá navázané lokalizace), převádí na originál, navazuje na jiný originál a maže (nevratně).

## Aktéři a oprávnění
- **Admin** v administraci – sidebar: Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Editace položek, **Nastavení** (aktivní), Uživatelé; nahoře Logo napis, Oznámení, Odhlášení.
- Může zakládat lokalizace, měnit jejich stav (publikovat/odpublikovat), navazovat/převádět a mazat.
- Firmy/uchazeči tuto obrazovku nevidí (vidí publikované lokalizace dokumentů).

## Obrazovky a stavy
1. **Výpis lokalizací** (obr. 1 `ns3-lok-vypis.png`):
   - Breadcrumb **„Nastavení - Lokalizace“**.
   - Bílá karta se řádky: název jazyka + kód, vpravo stavové badge a tlačítko **„…“**:
     - **Čeština** `CS-CZ` – **Originál** (růžovo-fialová) + **Publikovaná** (teal světlá)
     - **Deutsch** `DE-DE` – **Originál** + **Publikovaná**
     - **Deutsch (Österreich)** `DE-AT` – **Navázaná** (šedá) + **Publikovaná**
     - **Francais** `FR - FR` (na screenshotu s mezerami) – **Originál** + **Nepublikovaná** (červenorůžová)
   - Dole uprostřed teal **„＋ Přidat jazyk“**.
2. **Prázdný stav** (obr. 2 `ns3-lok-default.png`):
   - V prázdné kartě text **„Zatím zde není přidána žádná lokalizace“**; dole **„＋ Přidat lokalizaci“** (jiný label než v #1).
3. **Možnosti lokalizace – 4 varianty** (obr. 3–6):
   - **Varianta 1** (`ns-lok-moznosti-01.png`): **Odpublikovat** (ikona přepínače), **Navázat na jinou lokalizaci** (šipka v kruhu).
   - **Varianta 2** (`ns-lok-moznosti-02.png`): **Publikovat** (přepínač zapnutý), **Navázat na jinou lokalizaci**, **Smazat** (koš).
   - **Varianta 3** (`ns-lok-moznosti-03.png`): **Odpublikovat**, **Převést na originál** (ikona dvou vodorovných šipek).
   - **Varianta 4** (`ns-lok-moznosti-04.png`): **Publikovat**, **Převést na originál**, **Smazat**.
   - (Kombinace odpovídají stavům: publikovaná navázaná = 1; nepublikovaná navázaná = 2; publikovaná originál = 3; nepublikovaná originál = 4.)
4. **Nelze publikovat** (obr. 7 `ns-lok-publikovat-03.png`):
   - Modal **„Publikovat lokalizaci“** + ×, červené ✗, **„Tuto lokalizaci není možné publikovat, protože nejsou vyplněny některé položky“**, **„Deutsch DE-DE“**.
   - Sekce **„Položky k vyplnění“**: `Profese 150/2000`, `Typy zaměstnavatelů 1/3`; dole **Ok**.
5. **Publikovat – potvrzení** (obr. 8 `ns-lok-publikovat-04.png`): „Publikovat lokalizaci“ + ×, **„Opravdu si přeješ publikovat tuto lokalizaci ?“**, `Deutsch DE-DE`, **Zpět** / teal **Publikovat**.
6. **Lokalizace publikována** (obr. 9 `ns-lok-publikovat-05.png`): ✓ **„Tato lokalizace byla úspěšně publikována“**, `Deutsch DE-DE`, **Ok**.
7. **Nelze odpublikovat** (obr. 10 `ns-lok-odpublikovat-03.png`):
   - Modal **„Odpublikovat lokalizaci“** + ×, ✗ **„Tuto lokalizaci není možné odpublikovat“**, `Deutsch DE-DE`.
   - Sekce **„Důvod“**: **„Přiřazen k těmto státům“** + chip s vlajkou `Švýcarsko`; **„Jsou na ni navázány jiné lokalizace“** + chipy `DE-BE`, `DE-AT`; dole **Ok**.
8. **Odpublikovat – potvrzení** (obr. 11 `ns-lok-odpublikovat-04.png`): „Odpublikovat lokalizaci“, **„Opravdu si přeješ odpublikovat tuto lokalizaci ?“**, `Deutsch DE-DE`, **Zpět** / teal **Odpublikovat**.
9. **Lokalizace odpublikována** (obr. 12 `ns-lok-odpublikovat-05.png`): ✓ **„Tato lokalizace byla úspěšně odpublikována“**, `Deutsch DE-DE`, **Ok**.
10. **Navázat na jiný originál – potvrzení** (obr. 13 `ns-lok-navazat-03.png`):
    - Modal **„Navázat na jiný lokalizaci“** + ×; **„Opravdu si přeješ tuto lokalizaci navázat na jiný originál ?“**; `Deutsch DE-AT` → (dvojitá šipka dolů) → `Deutsch DE-DE`; magentový text **„Všechny původní přeložené položky budou smazány a převzaty z nového originálu“**; **Zpět** / teal **Navázat**.
11. **Navázání – výsledek** (obr. 14 `ns-lok-navazat-04.png`): ✓ **„Tato lokalizace byla úspěšně navázána na jiný originál“**, `Deutsch DE-AT` → `Deutsch DE-DE`; **Ok**.
12. **Převést na originál – potvrzení** (obr. 15 `ns-lok-prevest-03.png`):
    - Modal **„Převést na originál“** + ×; **„Opravdu si přeješ převést tuto lokalizaci na originál ?“**; `Deutsch DE-AT`; magentový text **„Systém vygeneruje položky z originálu a přepojí na nové položky.“**; **Zpět** / teal **Převést**.
13. **Převod – výsledek** (obr. 16 `ns-lok-prevest-04.png`): ✓ **„Tato lokalizace byla úspěšně převedena na originál“**, `Deutsch DE-AT`, magentový text **„Systém vygeneroval položky z originálu a přepojil na nové položky“**, **Ok**.
14. **Smazat lokalizaci – bez potvrzení** (obr. 17 `ns-lok-smazat-03.png`) a **potvrzeno** (obr. 18 `ns-lok-smazat-04.png`):
    - Modal **„Smazat lokalizaci“** + ×; **„Opravdu si přeješ smazat tuto lokalizaci ?“**, `Deutsch DE-DE`; žlutý checkbox s trojúhelníkem **„Chápu, že tato akce je nevratná a všechny překlady této lokalizace budou nevratně smazány“**; **Zpět** / **Smazat** (v #17 světle růžové, v #18 aktivní červeno-růžové).
15. **Lokalizace smazána** (obr. 19 `ns-lok-smazat-05.png`): ✓ **„Tato lokalizace byla úspěšně smazána“**, `Deutsch DE-DE`, **Ok**.
16. **Přidání lokalizace – krok 1 (výběr jazyka)** (obr. 20 `ns-lok-pridani-01.png`):
    - Modal **„Lokalizace“** + ×, nahoře prázdné vyhledávací pole; seznam: **Čeština** `CS - CZ`, **English** `EN - GB`, **Deutsch** `DE - AT`, **Deutsch** `DE - DE`, **Magyar** `HU - HU`, **Polski** `PL - PL`, **Slovenčina** `SK - SK`.
17. **Krok 2 – výběr typu (Navázaná, bez existující lokalizace)** (obr. 21 `ns-lok-pridani-02.png`):
    - Modal **„Lokalizace“** / podtitul **„Výběr typu“** + ×; řádek **„Vybraná lokalizace“** vpravo `Deutsch DE - AT`.
    - **„Typ lokalizace“** – dvě přepínací tlačítka **Originál** | **Navázaná** (vybraná Navázaná, teal rámeček).
    - Helper: **„Všechny překlady pro tuto lokalizaci budou automaticky převzaty z níže vybrané lokalizace a nebude potřeba (nebude možné) je vyplnit.“**
    - Červený alert s vykřičníkem: **„Nemáte přidanou žádnou lokalizaci, na kterou by šla tato navázat.“**
    - Dole **Zpět** / světle teal **Vystavit** (neaktivní).
18. **Krok 2 – Originál** (obr. 22 `ns-lok-pridani-03.png`): vybraný **Originál** (teal rámeček); helper **„Lokalizace bude přidána jako originál a před publikací bude třeba vyplnit všechny položky k překladu.“**; **Zpět** / teal **Pokračovat**.
19. **Krok 3 – výběr zdrojové lokalizace (validace)** (obr. 23 `ns-lok-pridani-04.png`):
    - Navázaná; červený alert **„Vyber lokalizaci, ze které se budou přebírat překlady“**; radio seznam `Deutsch DE-DE`, `Deutsch (Belgien) DE-BE`; **Zpět** / světle teal **Vystavit** (neaktivní).
20. **Krok 4 – Souhrn (validace)** (obr. 24 `ns-lok-pridani-05.png`):
    - Podtitul **„Souhrn“**; **„Opravdu si přeješ přidat tuto lokalizaci ?“**, `Deutsch DE-AT`, magentový text **„Navázana na DE-DE“**; **Zpět** / světle teal **Přidat** (v #24 neaktivní).
21. **Krok 5 – přidáno (originál?)** (obr. 25 `ns-lok-pridani-06.png`): ✓ **„Tento jazyk byl úspěšně přidán“**, `Deutsch DE-AT`, **Ok**.
22. **Krok 6 – výběr zdrojové lokalizace (vybráno)** (obr. 26 `ns-lok-pridani-07.png`): vybrané radio `Deutsch DE-DE` (teal tečka), `Deutsch (Belgien) DE-BE` nevybrané; **Zpět** / teal **Vystavit** (aktivní).
23. **Krok 7 – Souhrn (vyplněno)** (obr. 27 `ns-lok-pridani-08.png`): „Opravdu si přeješ přidat tuto lokalizaci ?“, `Deutsch DE-AT`, **„Navázana na DE-DE“**; **Zpět** / teal **Přidat** (aktivní).
24. **Krok 8/9 – přidáno (navázaná)** (obr. 28 `ns-lok-pridani-09.png`): ✓ **„Tato lokalizace byla úspěšně přidána“**, `Deutsch DE-AT`, magentový text **„Navázaná na DE-DE“**, **Ok**.

## Uživatelský průběh (kroky)
1. Admin otevře **Nastavení → Lokalizace** → výpis lokalizací se stavem (Originál / Navázaná, Publikovaná / Nepublikovaná).
2. U lokalizace klik **„…“** → **Možnosti** podle kombinace stavu:
   - Publikovaná navázaná: Odpublikovat, Navázat na jinou lokalizaci.
   - Nepublikovaná navázaná: Publikovat, Navázat na jinou lokalizaci, Smazat.
   - Publikovaná originál: Odpublikovat, Převést na originál.
   - Nepublikovaná originál: Publikovat, Převést na originál, Smazat.
3. **Publikovat**: Možnosti → Publikovat.
   - Nejsou vyplněné položky → modal „Publikovat lokalizaci“ ✗ „Tuto lokalizaci není možné publikovat, protože nejsou vyplněny některé položky“ + seznam Položky k vyplnění (Profese 150/2000, Typy zaměstnavatelů 1/3) → Ok.
   - Vyplněno → potvrzení „Opravdu si přeješ publikovat tuto lokalizaci ?“ → **Publikovat** → ✓ „Tato lokalizace byla úspěšně publikována“ → Ok.
4. **Odpublikovat**: Možnosti → Odpublikovat.
   - Je přiřazená ke státům nebo má navázané lokalizace → modal ✗ „Tuto lokalizaci není možné odpublikovat“ + Důvod (Přiřazen k těmto státům: Švýcarsko; Jsou na ni navázány jiné lokalizace: DE-BE, DE-AT) → Ok.
   - Jinak → potvrzení „Opravdu si přeješ odpublikovat tuto lokalizaci ?“ → **Odpublikovat** → ✓ „Tato lokalizace byla úspěšně odpublikována“ → Ok.
5. **Navázat na jinou lokalizaci**: Možnosti → Navázat na jinou lokalizaci → potvrzení „Opravdu si přeješ tuto lokalizaci navázat na jiný originál ?“ (DE-AT → DE-DE, upozornění že původní překlady budou smazány a převzaty z nového originálu) → **Navázat** → ✓ „Tato lokalizace byla úspěšně navázána na jiný originál“ → Ok.
6. **Převést na originál**: Možnosti → Převést na originál → potvrzení (DE-AT, „Systém vygeneruje položky z originálu a přepojí na nové položky.“) → **Převést** → ✓ „Tato lokalizace byla úspěšně převedena na originál“ + „Systém vygeneroval položky z originálu a přepojil na nové položky“ → Ok.
7. **Smazat lokalizaci**: Možnosti → Smazat → potvrzení s checkboxem „Chápu, že tato akce je nevratná…“ → **Smazat** aktivní → ✓ „Tato lokalizace byla úspěšně smazána“ → Ok.
8. **Přidání lokalizace**: tlačítko **＋ Přidat jazyk / Přidat lokalizaci** → modal **Lokalizace** (seznam jazyků s hledáním) → výběr jazyka (např. Deutsch DE - AT) → krok **Výběr typu**:
   - **Originál** → helper „Lokalizace bude přidána jako originál…“ → **Pokračovat** → Souhrn „Opravdu si přeješ přidat tuto lokalizaci ?“ → **Přidat** → „Tento jazyk byl úspěšně přidán“ → Ok.
   - **Navázaná** → helper „Všechny překlady… budou automaticky převzaty…“:
     - Žádná lokalizace k dispozici → alert „Nemáte přidanou žádnou lokalizaci, na kterou by šla tato navázat.“ (tlačítko neaktivní).
     - Bez výběru zdroje → alert „Vyber lokalizaci, ze které se budou přebírat překlady“.
     - Výběr radio zdroje (Deutsch DE-DE / Deutsch (Belgien) DE-BE) → Souhrn s „Navázana na DE-DE“ → **Přidat** → „Tato lokalizace byla úspěšně přidána“ + „Navázaná na DE-DE“ → Ok.

## Formuláře, pole a tabulky
- Výpis: řádek (jazyk, kód, badge stavu, „…“); tlačítko Přidat jazyk / Přidat lokalizaci.
- Možnosti (kontextové menu): Odpublikovat / Publikovat / Navázat na jinou lokalizaci / Převést na originál / Smazat.
- Modaly potvrzení a výsledků s identifikací lokalizace (Deutsch DE-DE / DE-AT).
- Blokace publikování: tabulka Položky k vyplnění (název + počítadlo vyplněno/limit, např. Profese 150/2000, Typy zaměstnavatelů 1/3).
- Blokace odpublikování: Důvod – Přiřazen k těmto státům (chip země), Jsou na ni navázány jiné lokalizace (chipy kódů).
- Přidání: seznam jazyků s hledáním (Čeština CS-CZ, English EN-GB, Deutsch DE-AT, Deutsch DE-DE, Magyar HU-HU, Polski PL-PL, Slovenčina SK-SK); Typ lokalizace (Originál | Navázaná); radio výběr zdrojové lokalizace; Souhrn.

## Pravidla a validace
- Lokalizace je buď **Originál** (překlady se vyplňují), nebo **Navázaná** (překlady se automaticky přebírají ze zvoleného originálu; nelze je vyplnit).
- **Publikovat** lze jen když jsou vyplněné všechny položky (jinak chybí seznam Položky k vyplnění s počty).
- **Odpublikovat** nelze, pokud je lokalizace **přiřazena ke státům** nebo na ni jsou **navázány jiné lokalizace** (uvede se důvod).
- **Navázání na jiný originál** smaže všechny původní přeložené položky a převezme je z nového originálu.
- **Převod na originál** vygeneruje položky z originálu a přepojí na nové položky (lokalizace přestane být navázaná).
- **Smazání** je nevratné a smaže všechny překlady lokalizace (vyžaduje zaškrtnutí „Chápu, že tato akce je nevratná…“).
- Lokalizace mohou být Publikované / Nepublikované.
- Při zakládání Navázané lokalizace je nutné, aby existovala jiná lokalizace, na kterou lze navázat, a musí se vybrat zdroj.

## Navigace a vazby
- Sekce Nastavení → Smluvní dokumenty (Smluvní dokumenty – Výpis a detail, Smluvní dokumenty – Verze, Typy dokumentu).
- Lokalizace souvisí s položkami dokumentů (Profese, Typy zaměstnavatelů) a státy (přiřazení lokalizace ke státům – blokace odpublikování).
- Možnosti → modaly publikace/odpublikování/navázání/převodu/smazání; ＋ Přidat lokalizaci → průvodce.

## Data a entity
- **Lokalizace**: jazyk (Čeština, Deutsch, Deutsch (Österreich), Francais, English, Magyar, Polski, Slovenčina), kód (CS-CZ, DE-DE, DE-AT, FR-FR, EN-GB, HU-HU, PL-PL, SK-SK), typ (Originál / Navázaná), zdrojová lokalizace (např. DE-DE), stav (Publikovaná / Nepublikovaná), přiřazené státy, navázané lokalizace, vyplněnost položek (Profese 150/2000, Typy zaměstnavatelů 1/3).
- **Položky překladu** dokumentů.

## Obrázky (co na nich skutečně je)
1. **#1 Lokalizace – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns3-lok-vypis.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-lok-vypis.png
   - 4 lokalizace (Čeština CS-CZ Originál Publikovaná, Deutsch DE-DE Originál Publikovaná, Deutsch (Österreich) DE-AT Navázaná Publikovaná, Francais FR - FR Originál Nepublikovaná), „…“, ＋ Přidat jazyk. Potvrzuje text; **rozchází se** v labelu tlačítka (Přidat jazyk vs. Přidat lokalizaci v #2).
2. **#2 Lokalizace – prázdný stav** – `.../2026-11/ns3-lok-default.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-lok-default.png
   - „Zatím zde není přidána žádná lokalizace“, ＋ Přidat lokalizaci. Potvrzuje text.
3. **#3 Možnosti – varianta 1** – `.../2026-11/ns-lok-moznosti-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-moznosti-01.png
   - Odpublikovat, Navázat na jinou lokalizaci. Potvrzuje text.
4. **#4 Možnosti – varianta 2** – `.../2026-11/ns-lok-moznosti-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-moznosti-02.png
   - Publikovat, Navázat na jinou lokalizaci, Smazat. Potvrzuje text.
5. **#5 Možnosti – varianta 3** – `.../2026-11/ns-lok-moznosti-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-moznosti-03.png
   - Odpublikovat, Převést na originál. Potvrzuje text.
6. **#6 Možnosti – varianta 4** – `.../2026-11/ns-lok-moznosti-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-moznosti-04.png
   - Publikovat, Převést na originál, Smazat. Potvrzuje text.
7. **#7 Publikovat – nelze publikovat** – `.../2026-11/ns-lok-publikovat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-publikovat-03.png
   - ✗ hláška, Deutsch DE-DE, Položky k vyplnění: Profese 150/2000, Typy zaměstnavatelů 1/3, Ok. Potvrzuje text.
8. **#8 Publikovat – potvrzení** – `.../2026-11/ns-lok-publikovat-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-publikovat-04.png
   - Opravdu si přeješ publikovat tuto lokalizaci?, Deutsch DE-DE, Zpět / Publikovat. Potvrzuje text.
9. **#9 Lokalizace publikována** – `.../2026-11/ns-lok-publikovat-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-publikovat-05.png
   - ✓ Tato lokalizace byla úspěšně publikována, Deutsch DE-DE, Ok. Potvrzuje text.
10. **#10 Odpublikovat – nelze odpublikovat** – `.../2026-11/ns-lok-odpublikovat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-odpublikovat-03.png
    - ✗ hláška, Deutsch DE-DE, Důvod: Přiřazen k těmto státům (Švýcarsko), Jsou na ni navázány jiné lokalizace (DE-BE, DE-AT), Ok. Potvrzuje text.
11. **#11 Odpublikovat – potvrzení** – `.../2026-11/ns-lok-odpublikovat-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-odpublikovat-04.png
    - Opravdu si přeješ odpublikovat tuto lokalizaci?, Deutsch DE-DE, Zpět / Odpublikovat. Potvrzuje text.
12. **#12 Lokalizace odpublikována** – `.../2026-11/ns-lok-odpublikovat-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-odpublikovat-05.png
    - ✓ Tato lokalizace byla úspěšně odpublikována, Deutsch DE-DE, Ok. Potvrzuje text.
13. **#13 Navázat na originál – potvrzení** – `.../2026-11/ns-lok-navazat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-navazat-03.png
    - Navázat na jiný lokalizaci, Deutsch DE-AT → Deutsch DE-DE, magentová hláška o smazání/převzetí původních překladů, Zpět / Navázat. Potvrzuje text.
14. **#14 Navázání na originál – výsledek** – `.../2026-11/ns-lok-navazat-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-navazat-04.png
    - ✓ Tato lokalizace byla úspěšně navázána na jiný originál, DE-AT → DE-DE, Ok. Potvrzuje text.
15. **#15 Převést na originál – potvrzení** – `.../2026-11/ns-lok-prevest-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-prevest-03.png
    - Opravdu si přeješ převést tuto lokalizaci na originál?, Deutsch DE-AT, magentová hláška o vygenerování položek, Zpět / Převést. Potvrzuje text.
16. **#16 Převést na originál – výsledek** – `.../2026-11/ns-lok-prevest-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-prevest-04.png
    - ✓ Tato lokalizace byla úspěšně převedena na originál, DE-AT, magentová hláška, Ok. Potvrzuje text.
17. **#17 Smazat lokalizaci – bez potvrzení** – `.../2026-11/ns-lok-smazat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-smazat-03.png
    - Opravdu si přeješ smazat tuto lokalizaci?, Deutsch DE-DE, nezaškrtnutý žlutý checkbox „Chápu, že tato akce je nevratná…“, Zpět / Smazat (světle růžové). Potvrzuje text.
18. **#18 Smazat lokalizaci – potvrzeno** – `.../2026-11/ns-lok-smazat-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-smazat-04.png
    - Zaškrtnutý checkbox, Smazat aktivní. Potvrzuje text.
19. **#19 Lokalizace smazána** – `.../2026-11/ns-lok-smazat-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-smazat-05.png
    - ✓ Tato lokalizace byla úspěšně smazána, Deutsch DE-DE, Ok. Potvrzuje text.
20. **#20 Přidání lokalizace – krok 1** – `.../2026-11/ns-lok-pridani-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-01.png
    - Modal Lokalizace s hledáním a 7 jazyky (Čeština CS-CZ, English EN-GB, Deutsch DE-AT, Deutsch DE-DE, Magyar HU-HU, Polski PL-PL, Slovenčina SK-SK). Potvrzuje text.
21. **#21 Přidání lokalizace – krok 2** – `.../2026-11/ns-lok-pridani-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-02.png
    - Výběr typu, Navázaná, helper, alert „Nemáte přidanou žádnou lokalizaci…“, Zpět / Vystavit (světle teal). Potvrzuje text; **rozchází se** v labelu tlačítka „Vystavit“ (u přidávání) místo „Pokračovat“/„Přidat“.
22. **#22 Přidání lokalizace – krok 3** – `.../2026-11/ns-lok-pridani-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-03.png
    - Originál vybrán, helper, Zpět / Pokračovat. Potvrzuje text.
23. **#23 Přidání lokalizace – krok 4** – `.../2026-11/ns-lok-pridani-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-04.png
    - Alert „Vyber lokalizaci, ze které se budou přebírat překlady“, radio Deutsch DE-DE, Deutsch (Belgien) DE-BE, Zpět / Vystavit (neaktivní). Potvrzuje text.
24. **#24 Přidání lokalizace – krok 5** – `.../2026-11/ns-lok-pridani-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-05.png
    - Souhrn „Opravdu si přeješ přidat tuto lokalizaci ?“, Deutsch DE-AT, „Navázana na DE-DE“, Zpět / Přidat. Potvrzuje text.
25. **#25 Přidání lokalizace – krok 6** – `.../2026-11/ns-lok-pridani-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-06.png
    - ✓ „Tento jazyk byl úspěšně přidán“, Deutsch DE-AT, Ok. **Rozchází se** s #28 (jiný text výsledku: „Tato lokalizace byla úspěšně přidána“).
26. **#26 Přidání lokalizace – krok 7** – `.../2026-11/ns-lok-pridani-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-07.png
    - Radio Deutsch DE-DE vybrané, DE-BE ne; Zpět / Vystavit (teal aktivní). Potvrzuje text.
27. **#27 Přidání lokalizace – krok 8** – `.../2026-11/ns-lok-pridani-08.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-08.png
    - Souhrn, „Navázana na DE-DE“, Zpět / Přidat (teal). Potvrzuje text.
28. **#28 Přidání lokalizace – krok 9** – `.../2026-11/ns-lok-pridani-09.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-lok-pridani-09.png
    - ✓ „Tato lokalizace byla úspěšně přidána“, Deutsch DE-AT, „Navázaná na DE-DE“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Label tlačítka přidání**: na výpisu „＋ Přidat jazyk“ (#1), v prázdném stavu „＋ Přidat lokalizaci“ (#2).
- **Tlačítko „Vystavit“ v kroku Výběr typu** (#21, #23, #26) místo očekávaného „Pokračovat“ / „Přidat“ – pravděpodobně copy-paste chyba z verzí; v #22 (Originál) je správně „Pokračovat“.
- **Text výsledku přidání**: #25 „Tento jazyk byl úspěšně přidán“ vs. #28 „Tato lokalizace byla úspěšně přidána“ (dva různé běhy / starší screenshot).
- **Kód jazyka FR**: v #1 „FR - FR“ s mezerami, jinde „CS-CZ“/“DE-DE“ bez mezer; v kroku přidání jsou kódy také s mezerami („CS - CZ“, „DE - AT“).
- **Počet kroků**: text popisuje průběh „výběr jazyka, navázání na originál a potvrzení vytvoření lokalizace“; screenshoty ukazují 9 očíslovaných kroků (dva různé průběhy – Originál a Navázaná přes různé validace).
- **Důvod blokace odpublikování**: screenshot uvádí stát „Švýcarsko“, ale lokalizace je Deutsch DE-DE – může jít o mock data; není vysvětleno, jak se lokalizace přiřazuje ke státům (stránka Smluvní dokumenty – detail, sekce Země).
- Text „Navyplněný“ se této stránky netýká; terminologie „Navázaná“ vs. „Provázaný jazyk“ na stránce Verze.
- Chybí popis vyhledávání v seznamu lokalizací a co přesně znamená „Převést na originál“ pro existující originály (kolik originálů může být).

## Poznámka pro krokovou vizualizaci
- `Nastavení → Lokalizace (výpis)` → `„…“ → Možnosti` podle stavu: [Odpublikovat | Publikovat] + [Navázat na jinou lokalizaci | Převést na originál] + [Smazat].
- `Publikovat → [nevyplněné položky → ✗ + Položky k vyplnění] | [potvrzení → Publikovat → ✓]`.
- `Odpublikovat → [přiřazené státy / navázané lokalizace → ✗ + Důvod] | [potvrzení → Odpublikovat → ✓]`.
- `Navázat na jinou lokalizaci → potvrzení (DE-AT → DE-DE) → Navázat → ✓`.
- `Převést na originál → potvrzení (DE-AT) → Převést → ✓ + hláška o přepojení`.
- `Smazat → potvrzení s checkboxem „nevratná“ → Smazat → ✓`.
- `＋ Přidat lokalizaci → Modal Lokalizace (výběr jazyka) → Výběr typu [Originál → Pokračovat → Souhrn → Přidat → ✓ | Navázaná → (alert žádná lokalizace) → výběr zdroje (radio) → Souhrn „Navázana na DE-DE“ → Přidat → ✓]`.

## Tooling potřeba v Atrium
- Entita Lokalizace s typem (Originál/Navázaná), zdrojem, stavem publikace, přiřazenými státy a navázanými lokalizacemi; pravidla blokace publikace/odpublikace a nevratné mazání.
- Průvodce přidáním (výběr jazyka → typ → zdroj → souhrn) s validacemi a dynamickými alerty; kontextové menu Možnosti podle stavu.
- Návaznost na položky dokumentů (Profese, Typy zaměstnavatelů) a jejich vyplněnost.
