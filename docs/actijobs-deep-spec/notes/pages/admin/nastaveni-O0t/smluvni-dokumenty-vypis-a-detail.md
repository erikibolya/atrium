# Smluvní dokumenty – Výpis a detail

- **ID:** `admin/nastaveni-O0t/smluvni-dokumenty-vypis-a-detail`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/smluvni-dokumenty-vypis-a-detail
- **Důvěryhodnost:** střední – 18 screenshotů pokrývá celý životní cyklus dokumentu (výpis, prázdný stav, detail aktivní/neaktivní, země, překlady, nový dokument, smazání), text je ale místy neúplný a jedna hodnota na výsledkovém modalu nesedí (Česká Republika NL-BE).

## Shrnutí
Administrace **smluvních dokumentů** (obchodní podmínky apod.) v sekci Nastavení → Smluvní dokumenty → Dokumenty. Umožňuje filtrovat dokumenty podle státu a typu, zobrazit detail dokumentu s přiřazenými zeměmi, dalšími jazykovými překlady a verzemi, přidávat/odebírat země a překlady, zakládat nové dokumenty (originál stát + typ + interní popisek + typ klienta) a mazat je.

## Aktéři a oprávnění
- **Admin** v administraci – sidebar (starší varianta): Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Editace položek, **Nastavení** (aktivní, teal pruh); nahoře „Logo napis“, vpravo **Oznámení**, **Odhlášení**. (Na navazujících stránkách Typy dokumentu / Lokalizace je v sidebaru i položka **Uživatelé**.)
- Admin může dokumenty filtrovat, otevírat detail, přidávat země a překlady, zakládat a mazat dokumenty.
- Firmy/uchazeči tuto obrazovku nevidí; dostávají hotové dokumenty podle země/typu (mimo tuto stránku).

## Obrazovky a stavy
1. **Výpis dokumentů** (obr. 1 `ns5-dok-vypis-vsechny.png`):
   - Breadcrumb **„Nastavení - Smluvní dokumenty - Dokumenty“**.
   - Filtr panel: vlevo **„Státy“** – select s ikonou zeměkoule „Všechny státy“; vpravo **„Typ dokumentu“** – select s ikonou dokumentu „Všechny dokumenty“.
   - Bílá karta se seznamem dokumentů (řádky oddělené linkou):
     - **„Obchodní podmínky pro zaměstnavatele“** / šedě „EU - zaměstnavatelé“; vpravo zelený badge **„Aktivní“**; dole řada chipů zemí s vlajkou a kódem: `CS-CZ` (s diamantovou ikonou = originál), `SK-SK`, `DE-DE`, `NL-BE`, `FR-BE`, `DE-BE`, `DE-AT`.
     - **„Obchodní podmínky pro uchazeče“** / „EU - uchazeči“; **Aktivní**; stejná sada chipů.
     - **„Obchodní podmínky pro zaměstnavatele“** / „Švýcarsko - zaměstnavatelé“; vpravo **koš** + červený badge **„Neaktivní“**; bez chipů.
     - Další **„Obchodní podmínky pro zaměstnavatele“** / „Švýcarsko - zaměstnavatelé“; koš + **Neaktivní**; dole chipy `DE-CH` (s diamantem), `FR-CH`.
   - Dole uprostřed teal tlačítko **„＋ Přidat dokument“**.
2. **Prázdný stav výpisu** (obr. 2 `ns3-dok-vypis-zadny.png`):
   - Stejné filtry; v prázdné kartě šedý text **„Zatím zde není žádný smluvní dokument“**; dole **„＋ Přidat dokument“**.
3. **Detail dokumentu – aktivní** (obr. 3 `ns3-dok-detail-aktivni.png`):
   - Breadcrumb „Nastavení - Smluvní dokumenty - Dokumenty - Detail“.
   - Header karty: **„Obchodní podmínky pro zaměstnavatele“**, podtitul „Obchodní podmínky EU“; vpravo žádná akce (bez koše).
   - Sekce (šedý header strip s ikonou štítku a vpravo teal čtvercové **＋**):
     - **„Země“**: řádky s vlajkou, názvem země a vpravo badge kódu jazyka – `Česká republika` + růžový badge `CS-CZ` s diamantem (originál), `Slovensko` `SK-SK`, `Rakousko` `DE-AT`, `Německo` `DE-DE`, `Belgie` `NL-BE` (šedé badge).
     - **„Další překlady“**: řádky s vlajkou, názvem jazyka, šedým badge kódu a vpravo **koš** – `English` `EN-GB`, `Deutsch (Belgien)` `DE-BE`.
     - **„Verze dokumentu“**: řádky „Verze N“ + „od datum“ (příp. „od – do“), vpravo stavové badge a tlačítko **„…“**:
       - Verze 5, od 01.01.2026 – **Nevyplněná** (růžová)
       - Verze 4, od 01.01.2026 – **Částečně vyplněná** (růžová)
       - Verze 3, od 01.01.2025 – **Připravená** (oranžová)
       - Verze 2, od 01.01.2024 - 01.01.2025 – **Čeká na platnost** (modrá) + šedá **Vystavena**
       - Verze 1, od 01.01.2025 – **Platná** (zelená) + šedá **Vystavena**
4. **Detail dokumentu – neaktivní** (obr. 4 `ns3-dok-detail-neaktivni.png`):
   - Header s názvem „Obchodní podmínky pro zaměstnavatele“ / „Obchodní podmínky EU“ a vpravo **koš** (smazat dokument).
   - Sekce **Země**: jediný řádek `Česká republika` + `CS-CZ` s diamantem.
   - Sekce **„Další překlady“** a **„Verze dokumentu“** jsou vidět, ale prázdné (jen hlavička s ＋).
5. **Přidání země – seznam** (obr. 5 `ns-dok-zeme-01.png`):
   - Modal **„Země“** + teal ×, nahoře prázdné vyhledávací pole.
   - Seznam: **Belgie** `NL-BE`, **Německo** `DE-DE`, **Rakousko** `DE-AT`, **Slovensko** `SK-SK` (vlajka v zaobleném čtverci + název + kód).
6. **Přidání země – potvrzení** (obr. 6 `ns-dok-zeme-02.png` nezaškrtnuté, obr. 7 `ns-dok-zeme-03.png` zaškrtnuté):
   - Modal „Země“ + ×; **„Opravdu si přejete přidat tuto zemi ?“**, tučně **„Belgie NL-BE“**.
   - Žlutý checkbox s warning trojúhelníkem **„Uvědomuji si, ze zemi již nelze smazat“** (na screenshotu „ze“ bez háčku).
   - Dole **„Zavřít“** (outline) a **„Přidat“** (v nezaškrtnutém stavu světle teal/neaktivní, po zaškrtnutí teal aktivní).
7. **Země přidána** (obr. 8 `ns-dok-zeme-04.png`):
   - Modal „Země“ + ×, zelené ✓, **„Tato země bylo úspěšně přidána“** (takto na screenshotu), `Belgie NL-BE`, tlačítko **„Ok“**.
8. **Další překlady – seznam** (obr. 9 `ns-dok-preklady-02.png`):
   - Modal **„Další překlady“** + ×, nahoře prázdné hledací pole; položky: **Deutsch (Belgien)** `DE-BE`, **English** `EN-GB`, **Français (Belgique)** `FR-BE`, **Italiano (Svizzera)** `IT-CH`.
9. **Smazat překlad – bez potvrzení** (obr. 10 `ns-dok-preklady-01.png`) a **potvrzeno** (obr. 11 `ns-dok-preklady-03.png`):
   - Modal **„Smazat překlad“** + ×; upozornění **„Pokud smažeš překlad, nové dokumenty nebude možné vyplnit v tomto překladu. Vystavené dokumenty zůstanou nadále v tomto překladu.“**
   - **„Opravdu si přejete smazat tento jazyk ?“** + **„English“**.
   - Žlutý checkbox **„Potvrzuji, že chci smazat tento jazyk“** + warning trojúhelník; dole **„Zpět“** a **„Smazat“** (v obr. 10 světle růžové/neaktivní, v obr. 11 červeno-růžové aktivní).
10. **Překlad smazán** (obr. 12 `ns-dok-preklady-04.png`):
    - „Smazat překlad“ + ×, zelené ✓, **„Tento překlad byl úspěšně smazán“**, `English`, **Ok**.
11. **Nový dokument – prázdný formulář** (obr. 13 `ns-dok-pridani-01.png`):
    - Modal **„Nový dokument“** + ×; pole:
      - **„Stát originálu *“** select s placeholderem „- Vybrat stát originálu -“
      - **„Typ dokumentu *“** select s placeholderem „- Vybrat dokument -“
      - **„Interní popisek *“** textové pole + helper „Zobrazuje se pouze v adminu“
      - **„Typ klienta *“** – dvě toggle řádky **Firmy** (vypnuto) a **Uchazeči** (zapnuto, teal)
      - checkbox **„Zobrazit dokument i v odpovědi uchazeče“** (nezaškrtnutý)
    - Dole **„Zrušit“** a teal **„Uložit“**.
12. **Nový dokument – vyplněný formulář** (obr. 14 `ns-dok-pridani-02.png`):
    - Stát originálu: vlajka **Česká Republika / CS-CZ**; Typ dokumentu: **„Obchodní podmínky pro zaměstnavatele“**; Interní popisek: **„Obchodní podmínky pro EU“**; Typ klienta: **Firmy** zapnuto (teal), **Uchazeči** vypnuto. Checkbox „Zobrazit dokument i v odpovědi uchazeče“ na tomto screenshotu **není**.
13. **Nový dokument – vytvořen** (obr. 15 `ns-dok-pridani-03c.png`):
    - Modal „Nový dokument“ + ×, zelené ✓, **„Tento dokument byl úspěšně přidán“**, **„Obchodní podmínky pro zaměstnavatele“**, **„Česká Republika NL-BE“** (nesedí kód země), **Ok**.
14. **Smazat dokument – bez potvrzení** (obr. 16 `ns-dok-smazat-01.png`) a **potvrzeno** (obr. 17 `ns-dok-smazat-02.png`):
    - Modal **„Smazat dokument“** + ×; **„Opravdu si přejete smazat tento dokument ?“**, **„Obchodní podmínky pro zaměstnavatele“**; žlutý checkbox **„Potvrzuji, že chci smazat tento dokument“** + warning trojúhelník; dole **Zpět** a **Smazat** (světle růžové → aktivní červeno-růžové).
15. **Dokument smazán** (obr. 18 `ns-dok-smazat-03.png`):
    - „Smazat dokument“ + ×, zelené ✓, **„Tento dokument byl úspěšně smazán“**, **„Obchodní podmínky pro zaměstnavatele“**, **Ok**.

## Uživatelský průběh (kroky)
1. Admin otevře **Nastavení → Smluvní dokumenty → Dokumenty** → výpis dokumentů s filtry Státy a Typ dokumentu.
2. Filtr **Státy** / **Typ dokumentu** → seznam se přefiltruje (případně prázdný stav „Zatím zde není žádný smluvní dokument“).
3. Klik na řádek dokumentu → **Detail** (aktivní dokument: Země, Další překlady, Verze dokumentu; neaktivní: jen Země, prázdné sekce).
4. **Přidání země**: v detailu klik **＋** u sekce Země → modal **Země** se seznamem (Belgie, Německo, Rakousko, Slovensko) a vyhledáváním → výběr země → potvrzení „Opravdu si přejete přidat tuto zemi ?“ + zaškrtnutí **„Uvědomuji si, ze zemi již nelze smazat“** → **Přidat** (aktivní až po zaškrtnutí) → **„Tato země bylo úspěšně přidána“** → **Ok**. Větev **Zavřít**/× zruší.
5. **Přidání překladu**: v detailu klik **＋** u sekce Další překlady → modal **Další překlady** (Deutsch (Belgien), English, Français (Belgique), Italiano (Svizzera)) → výběr → přidá se řádek s košem.
6. **Smazání překladu**: v detailu klik **koš** u překladu → modal **Smazat překlad** s upozorněním → zaškrtnout **„Potvrzuji, že chci smazat tento jazyk“** → **Smazat** → **„Tento překlad byl úspěšně smazán“** → **Ok** (větev Zpět/×).
7. **Přidání dokumentu**: výpis → **＋ Přidat dokument** → modal **Nový dokument** → vyplnit **Stát originálu\***, **Typ dokumentu\***, **Interní popisek\***, **Typ klienta\*** (toggle Firmy / Uchazeči) a případně **Zobrazit dokument i v odpovědi uchazeče** → **Uložit** (nebo Zrušit) → **„Tento dokument byl úspěšně přidán“** + název + země → **Ok**.
8. **Smazání dokumentu**: v detailu neaktivního dokumentu klik **koš** v hlavičce → modal **Smazat dokument** → zaškrtnout **„Potvrzuji, že chci smazat tento dokument“** → **Smazat** → **„Tento dokument byl úspěšně smazán“** → **Ok**.

## Formuláře, pole a tabulky
- Výpis: select **Státy** (Všechny státy), select **Typ dokumentu** (Všechny dokumenty); karta dokumentu: název, podtitul (EU/Švýcarsko – zaměstnavatelé/uchazeči), badge Aktivní/Neaktivní, koš (jen neaktivní), chipy zemí s kódem jazyka (originál s diamantem).
- Detail: sekce Země (vlajka, země, kód), Další překlady (vlajka, jazyk, kód, koš), Verze dokumentu (Verze N, od–do, stavové badge, „…“).
- Modal Země: hledací pole + seznam zemí (Belgie NL-BE, Německo DE-DE, Rakousko DE-AT, Slovensko SK-SK); potvrzení s checkboxem „Uvědomuji si, ze zemi již nelze smazat“; tlačítka Zavřít / Přidat.
- Modal Další překlady: hledací pole + seznam (Deutsch (Belgien) DE-BE, English EN-GB, Français (Belgique) FR-BE, Italiano (Svizzera) IT-CH).
- Modal Smazat překlad: text upozornění, název jazyka, checkbox „Potvrzuji, že chci smazat tento jazyk“, Zpět / Smazat.
- Modal Nový dokument: **Stát originálu\*** (select), **Typ dokumentu\*** (select), **Interní popisek\*** (text, helper „Zobrazuje se pouze v adminu“), **Typ klienta\*** (toggly Firmy, Uchazeči), checkbox **Zobrazit dokument i v odpovědi uchazeče**; Zrušit / Uložit.
- Modal Smazat dokument: název dokumentu, checkbox „Potvrzuji, že chci smazat tento dokument“, Zpět / Smazat.

## Pravidla a validace
- Dokument je **Aktivní** (má vyplněné verze/překlady) nebo **Neaktivní**; aktivní dokument v detailu nemá koš v hlavičce, neaktivní ano.
- Přidání země je **nevratné** – po zaškrtnutí potvrzení „Uvědomuji si, ze zemi již nelze smazat“; tlačítko Přidat je aktivní až po zaškrtnutí.
- Při smazání překladu platí: „Pokud smažeš překlad, nové dokumenty nebude možné vyplnit v tomto překladu. Vystavené dokumenty zůstanou nadále v tomto překladu.“ Tlačítko Smazat aktivní až po zaškrtnutí.
- Smazání dokumentu vyžaduje zaškrtnutí „Potvrzuji, že chci smazat tento dokument“.
- „Zobrazit dokument i v odpovědi uchazeče“ řídí zobrazení dokumentu v odpovědi uchazeče.
- „Typ klienta“ přepínače Firmy / Uchazeči určují cílovou skupinu dokumentu.
- „Interní popisek“ se zobrazuje pouze v adminu.
- Všechna pole formuláře Nový dokument jsou povinná (hvězdička *).

## Navigace a vazby
- Sekce **Nastavení → Smluvní dokumenty**: Dokumenty, Typy dokumentu, Lokalizace (viz Související: Smluvní dokumenty – Verze, Typy dokumentu).
- Detail → sekce **Verze dokumentu** (Smluvní dokumenty – Verze), sekce **Další překlady** (Lokalizace).
- Související stránky: Smluvní dokumenty – Verze, Typy dokumentu, Lokalizace.

## Data a entity
- **Smluvní dokument**: název (překlad typu), interní popisek, typ dokumentu, stav Aktivní/Neaktivní, typ klienta (Firmy/Uchazeči), příznak „Zobrazit dokument i v odpovědi uchazeče“, přiřazené země (kód jazyka země), další překlady (jazyk + kód), verze.
- **Země**: název, kód (kód země/jazyka, např. CS-CZ, SK-SK, DE-AT, DE-DE, NL-BE, DE-CH, FR-CH).
- **Překlad**: jazyk (English, Deutsch (Belgien), Français (Belgique), Italiano (Svizzera)), kód (EN-GB, DE-BE, FR-BE, IT-CH).
- **Verze dokumentu**: číslo verze, platnost od–do, stav (Nevyplněná, Částečně vyplněná, Připravená, Čeká na platnost, Platná, Vystavena).

## Obrázky (co na nich skutečně je)
1. **#1 Smluvní dokumenty – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns5-dok-vypis-vsechny.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns5-dok-vypis-vsechny.png
   - Filtry Státy / Typ dokumentu, 4 dokumenty (2 aktivní EU, 2 neaktivní Švýcarsko), chipy zemí, ＋ Přidat dokument. Potvrzuje text.
2. **#2 Smluvní dokumenty – žádný dokument** – `.../2026-11/ns3-dok-vypis-zadny.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-dok-vypis-zadny.png
   - Prázdná karta „Zatím zde není žádný smluvní dokument“. Potvrzuje text.
3. **#3 Detail dokumentu – aktivní** – `.../2026-11/ns3-dok-detail-aktivni.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-dok-detail-aktivni.png
   - Detail se Země (5 zemí), Další překlady (English EN-GB, Deutsch (Belgien) DE-BE) a Verze dokumentu (Verze 5–1 s stavy). Potvrzuje text.
4. **#4 Detail dokumentu – neaktivní** – `.../2026-11/ns3-dok-detail-neaktivni.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-dok-detail-neaktivni.png
   - Hlavička s košem, jen země Česká republika CS-CZ, prázdné sekce Další překlady a Verze dokumentu. Potvrzuje text; **rozchází se** mírně (text „bez dalších překladů a verzí“ – screenshot ukazuje prázdné sekce s ＋).
5. **#5 Země – seznam** – `.../2026-11/ns-dok-zeme-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-zeme-01.png
   - Modal Země s hledáním a seznamem Belgie NL-BE, Německo DE-DE, Rakousko DE-AT, Slovensko SK-SK. Potvrzuje text.
6. **#6 Země – potvrzení bez zaškrtnutí** – `.../2026-11/ns-dok-zeme-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-zeme-02.png
   - „Opravdu si přejete přidat tuto zemi ?“, Belgie NL-BE, nezaškrtnutý žlutý checkbox „Uvědomuji si, ze zemi již nelze smazat“, Zavřít / Přidat (světle teal). Potvrzuje text.
7. **#7 Země – potvrzení se zaškrtnutím** – `.../2026-11/ns-dok-zeme-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-zeme-03.png
   - Checkbox zaškrtnutý, Přidat teal aktivní. Potvrzuje text.
8. **#8 Země – přidána** – `.../2026-11/ns-dok-zeme-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-zeme-04.png
   - Zelené ✓ „Tato země bylo úspěšně přidána“, Belgie NL-BE, Ok. **Rozchází se** v gramatice („bylo“ vs. text „byla“).
9. **#9 Další překlady – seznam** – `.../2026-11/ns-dok-preklady-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-preklady-02.png
   - Modal Další překlady: Deutsch (Belgien) DE-BE, English EN-GB, Français (Belgique) FR-BE, Italiano (Svizzera) IT-CH. Potvrzuje text.
10. **#10 Smazat překlad – bez potvrzení** – `.../2026-11/ns-dok-preklady-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-preklady-01.png
    - Upozornění o smazání překladu, „Opravdu si přejete smazat tento jazyk ?“ English, nezaškrtnuté potvrzení, Zpět / Smazat (světle růžové). Potvrzuje text.
11. **#11 Smazat překlad – potvrzeno** – `.../2026-11/ns-dok-preklady-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-preklady-03.png
    - Zaškrtnuté potvrzení, Smazat aktivní (červeno-růžové). Potvrzuje text.
12. **#12 Překlad smazán** – `.../2026-11/ns-dok-preklady-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-preklady-04.png
    - „Tento překlad byl úspěšně smazán“, English, Ok. Potvrzuje text.
13. **#13 Nový dokument – prázdný formulář** – `.../2026-11/ns-dok-pridani-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-pridani-01.png
    - Prázdné selecty, prázdný popisek, typ klienta: Firmy vypnuto / Uchazeči zapnuto, checkbox „Zobrazit dokument i v odpovědi uchazeče“ nezaškrtnutý, Zrušit / Uložit. Potvrzuje text.
14. **#14 Nový dokument – vyplněný formulář** – `.../2026-11/ns-dok-pridani-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-pridani-02.png
    - Česká Republika CS-CZ, Obchodní podmínky pro zaměstnavatele, popisek „Obchodní podmínky pro EU“, Firmy zapnuto / Uchazeči vypnuto. **Rozchází se** s textem: text tvrdí „vyplněný formulář s volbou Zobrazit dokument i v odpovědi uchazeče“, ale na screenshotu checkbox není; také výchozí hodnoty toggle jsou opačné než v prázdném formuláři.
15. **#15 Nový dokument – vytvořen** – `.../2026-11/ns-dok-pridani-03c.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-pridani-03c.png
    - „Tento dokument byl úspěšně přidán“, Obchodní podmínky pro zaměstnavatele, „Česká Republika NL-BE“. **Rozchází se**: NL-BE nepatří k České Republice (mock chyba / špatně zobrazený kód).
16. **#16 Smazat dokument – bez potvrzení** – `.../2026-11/ns-dok-smazat-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-smazat-01.png
    - „Opravdu si přejete smazat tento dokument ?“, název, nezaškrtnuté potvrzení, Zpět / Smazat (světle růžové). Potvrzuje text.
17. **#17 Smazat dokument – potvrzeno** – `.../2026-11/ns-dok-smazat-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-smazat-02.png
    - Zaškrtnuté potvrzení, Smazat aktivní. Potvrzuje text.
18. **#18 Dokument smazán** – `.../2026-11/ns-dok-smazat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-dok-smazat-03.png
    - „Tento dokument byl úspěšně smazán“, název, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **#15 výsledek**: „Česká Republika NL-BE“ – kód země neodpovídá zemi (mock chyba).
- **Checkbox „Zobrazit dokument i v odpovědi uchazeče“**: je jen v prázdném formuláři #13, chybí ve vyplněném #14, přesto ho text zmiňuje právě u vyplněného; výchozí stav Typ klienta je v #13 (Firmy off, Uchazeči on) vs. #14 (Firmy on, Uchazeči off).
- **#8 text**: „Tato země bylo úspěšně přidána“ (screenshot) vs. „Tato země byla úspěšně přidána“ (text).
- **Detail neaktivní**: text „dokument má jen země, bez dalších překladů a verzí“ vs. screenshot se sekcemi Další překlady a Verze dokumentu (prázdné s ＋).
- **Dva identické neaktivní dokumenty** „Obchodní podmínky pro zaměstnavatele / Švýcarsko“ v #1 (jeden bez chipů, druhý s DE-CH, FR-CH).
- **Tykání vs. vykání** v modalech („smažeš“, „Potvrzuji“ vs. „přejete“).
- Chybí popis, co přesně dělá „Aktivní/Neaktivní“ přechod (jak se dokument stane aktivním), a co dělá tlačítko „…“ u verze (viz stránka Verze).
- Ikona diamantu u CS-CZ/DE-CH v chipu země není v tomto textu vysvětlená (vysvětluje ji Nápověda na stránce Verze: originální jazyková verze).

## Poznámka pro krokovou vizualizaci
- `Nastavení → Smluvní dokumenty → Dokumenty (výpis; filtr Státy + Typ dokumentu)`.
- `Výpis → Klik řádek → Detail dokumentu [Aktivní: Země + Další překlady + Verze | Neaktivní: Země + prázdné sekce + koš]`.
- `Detail → ＋ u Země → Modal Země (seznam/hledání) → Potvrzení „Opravdu si přejete přidat tuto zemi ?“ → [checkbox: již nelze smazat] → Přidat → „Tato země bylo úspěšně přidána“ → Ok`.
- `Detail → ＋ u Další překlady → Modal Další překlady → výběr jazyka`; `Detail → koš u překladu → Modal Smazat překlad → checkbox → Smazat → „Tento překlad byl úspěšně smazán“`.
- `Výpis → ＋ Přidat dokument → Modal Nový dokument (Stát originálu*, Typ dokumentu*, Interní popisek*, Typ klienta Firmy/Uchazeči, checkbox) → Uložit → „Tento dokument byl úspěšně přidán“`.
- `Detail neaktivního → koš → Modal Smazat dokument → checkbox → Smazat → „Tento dokument byl úspěšně smazán“`.

## Tooling potřeba v Atrium
- CRUD entit Smluvní dokument, Země, Překlad, Verze s vazbami (dokument → země → překlady → verze) a stavovými badge.
- Modálové potvrzovací komponenty s checkboxem „nevratné“ a disabled tlačítkem, výsledkové modaly (✓/✗) a seznamové modaly s hledáním.
- Filtry výpisu (stát, typ dokumentu) a prázdné stavy.
