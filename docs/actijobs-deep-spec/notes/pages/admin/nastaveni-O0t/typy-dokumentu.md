# Typy dokumentu

- **ID:** `admin/nastaveni-O0t/typy-dokumentu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/typy-dokumentu
- **Důvěryhodnost:** střední – 15 screenshotů pokrývá výpis, prázdný stav, přidání (včetně validace a chyby bez lokalizace), úpravu s diffem i smazání (včetně blokace při použití); drobná nekonzistence v kódech jazyků (CZ-CS vs. CS-CZ) a v popisu prázdného stavu v textu.

## Shrnutí
Správa **typů smluvních dokumentů** (např. Obchodní podmínky pro zaměstnavatele / uchazeče) v administraci. Typ dokumentu určuje, jaké dokumenty lze vytvářet, a nese název v několika jazycích (lokalizacích). Admin typy přidává, upravuje (vidí diff změn a dopad na navázané lokalizace) a maže; použité typy (přiřazené k publikovanému smluvnímu dokumentu) smazat nelze.

## Aktéři a oprávnění
- **Admin** v administraci – sidebar: Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Edice položek / „Editace položek“, **Nastavení** (aktivní), **Uživatelé**; nahoře Logo napis, Oznámení, Odhlášení.
- Může typy dokumentů prohlížet, přidávat, upravovat, mazat (s blokací použitých).
- Firmy/uchazeči nevidí.

## Obrazovky a stavy
1. **Přehled typů dokumentů** (obr. 1 `ns3-typ-vypis.png`):
   - Breadcrumb **„Nastavení - Smluvní dokumenty - Typy dokumentů“**.
   - Nahoře řada jazykových chipů s vlajkami: `CS-CZ` (aktivní, bílý s teal rámečkem), `SK-SK`, `DE-DE`, `NL-BE`, `FR-BE`, `DE-BE`, `DE-AT` (přepínají jazyk názvů).
   - Bílá karta se seznamem typů: **„Obchodní podmínky pro uchazeče“**, **„Obchodní podmínky pro zaměstnavatele“**; vpravo u každého tlačítko **„…“** (tři tečky).
   - Dole uprostřed teal **„＋ Přidat typ dokumentu“**.
2. **Prázdný stav** (obr. 2 `ns3-typ-default.png`):
   - Bez jazykových chipů; v prázdné kartě šedý text **„Zatím zde není žádný typ dokumentu“**; dole **＋ Přidat typ dokumentu**.
3. **Přidat typ dokumentu – formulář** (obr. 3 `ns-typ-pridat-01.png`):
   - Modal **„Přidat typ dokumentu“** + teal ×; label **„Název dokumentu“**.
   - Čtyři řádky s prefixem kódu jazyka v šedém boxu: **CZ-CS**, **SK-SK**, **EN-GB**, **DE-DE** (prázdná pole).
   - Magentový helper: **„Překlad se promítne i pro navázané lokalizace (DE-BE, DE-CH)“**.
   - Dole **Zpět** / teal **Přidat**.
4. **Přidat typ – chyba bez lokalizace** (obr. 4 `ns-typ-pridat-02.png`):
   - Modal „Přidat typ dokumentu“ + ×, červené kruhové ✗, **„Typ dokumentu není možné přidat“**, sekce „Důvod“: **„Není přidána žádná lokalizace“**, tlačítko **Ok**.
5. **Přidat typ – validace** (obr. 5 `ns-typ-pridat-03.png`):
   - Všechna 4 pole prázdná s červeným rámečkem; červený alert **„Všechny označené položky jsou povinné“**; Zpět / Přidat.
6. **Přidat typ – vyplněno** (obr. 6 `ns-typ-pridat-04.png`):
   - CZ-CS: „Obchodní podmínky pro zaměstnavatele“, SK-SK: „Obchodné podmienky pre zamestnávateľov“, EN-GB: „Business conditions for employers“, DE-DE: „Geschäftsbedingungen“; helper; Zpět / Přidat.
7. **Přidat typ – přidán** (obr. 7 `ns-typ-pridat-05.png`):
   - Modal „Přidat typ dokumentu“ + ×, ✓, **„Typ dokumentu byl přidán“**, **Ok**.
8. **Upravit typ – okno Možnosti** (obr. 8 `ns-typ-upravit-01.png`):
   - Modal **„Možnosti“** + ×; položky **Editovat** (tužka) a **Smazat** (koš).
9. **Upravit typ – formulář** (obr. 9 `ns-typ-upravit-02.png`):
   - Modal **„Upravit typ dokumentu“** + ×; stejné 4 jazykové řádky předvyplněné (CZ-CS, SK-SK, EN-GB, DE-DE), helper o navázaných lokalizacích, dole **Zavřít** / teal **Pokračovat**.
10. **Upravit typ – potvrzení (diff)** (obr. 10 `ns-typ-upravit-03.png`):
    - **„Opravdu si přejěš uložit tyto úpravy dokumentu ?“** + název **„Obchodní podmínky pro zaměstnavatele“**.
    - Skupina **CZ-CS**: červená ikona ⊟ `Obchodní podmínky pro zaměstnavatele` → teal ikona ⊞ `Obchodní podmínky pro firmy`.
    - Skupina **DE-DE**: magentový helper „Změny se promítnou i pro navázané lokalizace (DE-BE, DE-CH)“; ⊟ `Geschäftsbedingungen` → ⊞ `Geschäftsbed`.
    - Dole **Zpět** / teal **Uložit**.
11. **Upravit typ – výsledek** (obr. 11 `ns-typ-upravit-04.png`):
    - „Upravit typ dokumentu“ + ×, ✓, **„Úpravy tohoto typu dokumentu byly úspěšně uloženy“**, **„Obchodní podmínky pro zaměstnavatele“**, **Ok**.
12. **Smazat typ – potvrzení** (obr. 12 `ns-typ-smazat-02.png`):
    - Modal **„Smazat typ dokumentu“** + ×; **„Opravdu si přejete smazat tento typ dokumentu ?“**, **„Obchodní podmínky pro zaměstnavatele“**; žlutý checkbox **„Potvrzuji, že chci smazat tento typ dokumentu“** + warning trojúhelník; dole **Zpět** a **Smazat** (světle růžové/neaktivní).
13. **Smazat typ – nelze smazat** (obr. 13 `ns-typ-smazat-03.png`):
    - „Smazat typ dokumentu“ + ×, červené ✗, **„Tento typ dokumentu není možné smazat“**, **„Obchodní podmínky pro zaměstnavatele“**; „Důvod“: **„Tento typ dokumentu je přiřazen k publikovanému smluvnímu dokumentu“**; **Ok**.
14. **Smazat typ – potvrzeno** (obr. 14 `ns-typ-smazat-04.png`):
    - Zaškrtnutý žlutý checkbox, tlačítko Smazat aktivní (červeno-růžové), Zpět / Smazat.
15. **Smazat typ – smazán** (obr. 15 `ns-typ-smazat-05.png`):
    - „Smazat typ dokumentu“ + ×, ✓, **„Toto typ dokumentu byl úspěšně smazán“** (gramatická chyba na screenshotu), **„Obchodní podmínky pro zaměstnavatele“**, **Ok**.

## Uživatelský průběh (kroky)
1. Admin otevře **Nastavení → Smluvní dokumenty → Typy dokumentů** → seznam typů s jazykovými chipy.
2. Přepnutí jazykového chipu (CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT) → názvy typů se zobrazí v daném jazyce.
3. **Přidání typu**: **＋ Přidat typ dokumentu** → modal „Přidat typ dokumentu“ → vyplnit názvy pro CZ-CS, SK-SK, EN-GB, DE-DE (všechna pole povinná) → **Přidat**.
   - Prázdné/neúplné → validace „Všechny označené položky jsou povinné“ (červené rámečky).
   - Pokus bez jediné lokalizace → chybový modal „Typ dokumentu není možné přidat“ / Důvod: „Není přidána žádná lokalizace“ → Ok.
   - Úspěch → **„Typ dokumentu byl přidán“** → Ok.
4. **Úprava typu**: u řádku klik **„…“** → **Možnosti** → **Editovat** → modal „Upravit typ dokumentu“ (předvyplněné názvy) → úprava → **Pokračovat** → potvrzovací modal se diffem (co se mění, změna se promítne i pro navázané lokalizace DE-BE, DE-CH) → **Uložit** → **„Úpravy tohoto typu dokumentu byly úspěšně uloženy“** → Ok.
5. **Smazání typu**: **Možnosti** → **Smazat** → modal Smazat typ dokumentu s checkboxem → zaškrtnout → Smazat.
   - Je-li typ přiřazen k publikovanému smluvnímu dokumentu → chybový modal „Tento typ dokumentu není možné smazat“ / Důvod: „Tento typ dokumentu je přiřazen k publikovanému smluvnímu dokumentu“ → Ok (nelze smazat).
   - Jinak → **„Toto typ dokumentu byl úspěšně smazán“** → Ok.

## Formuláře, pole a tabulky
- Jazykové chipy výpisu: CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT.
- Seznam typů: název (v aktuálním jazyce), akce „…“.
- Modal Přidat/Upravit typ: pole **Název dokumentu** pro **CZ-CS, SK-SK, EN-GB, DE-DE** (prefixované kódy v šedém boxu), helper „Překlad se promítne i pro navázané lokalizace (DE-BE, DE-CH)“; tlačítka Zpět/Zavřít a Přidat/Pokračovat.
- Potvrzovací diff modal: skupiny podle jazyka, stará hodnota (červeně ⊟) → nová hodnota (teal ⊞); tlačítka Zpět / Uložit.
- Modaly chyb/výsledků: důvod chyby, tlačítko Ok.

## Pravidla a validace
- Všechny jazykové názvy (označené) jsou **povinné** („Všechny označené položky jsou povinné“).
- Typ dokumentu **nelze přidat bez lokalizace** (Důvod: „Není přidána žádná lokalizace“).
- Změna názvu se **promítne i pro navázané lokalizace** (DE-BE, DE-CH) – uvádí helper i diff modal.
- Typ **nelze smazat**, je-li přiřazen k **publikovanému smluvnímu dokumentu** (chybové hlášení s důvodem).
- Smazání vyžaduje zaškrtnutí potvrzení „Potvrzuji, že chci smazat tento typ dokumentu“ (tlačítko Smazat aktivní až po zaškrtnutí).
- Jazyky v seznamu jsou 7 (včetně NL-BE, FR-BE, DE-AT), ale formulář Přidat/Upravit edituje jen 4 (CZ-CS, SK-SK, EN-GB, DE-DE) – ostatní jsou navázané lokalizace.

## Navigace a vazby
- Sekce Nastavení → Smluvní dokumenty: Dokumenty (Výpis a detail), Typy dokumentů (tato stránka), Lokalizace, Verze.
- „…“ u typu → Možnosti → Editovat / Smazat.
- Související stránky: Smluvní dokumenty – Výpis a detail, Smluvní dokumenty – Verze, Lokalizace.

## Data a entity
- **Typ dokumentu**: název v jazycích CZ-CS, SK-SK, EN-GB, DE-DE, navázané lokalizace DE-BE, DE-CH; vazba na smluvní dokumenty (blokace smazání při publikovaném dokumentu).
- **Lokalizace/jazyk**: kódy CS-CZ (CZ-CS), SK-SK, EN-GB, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT, DE-CH.

## Obrázky (co na nich skutečně je)
1. **#1 Typy dokumentu – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns3-typ-vypis.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-typ-vypis.png
   - Breadcrumb, jazykové chipy, 2 typy s „…“, ＋ Přidat typ dokumentu. Potvrzuje text.
2. **#2 Typy dokumentu – prázdný stav** – `.../2026-11/ns3-typ-default.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns3-typ-default.png
   - „Zatím zde není žádný typ dokumentu“, ＋ Přidat typ dokumentu. Potvrzuje text; **rozchází se** s textem, který u prázdného stavu omylem opakuje „seznam typů dokumentů s překlady a akcemi“.
3. **#3 Přidat typ dokumentu – formulář** – `.../2026-11/ns-typ-pridat-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-pridat-01.png
   - Modal Přidat typ dokumentu: CZ-CS, SK-SK, EN-GB, DE-DE, helper o navázaných lokalizacích, Zpět / Přidat. Potvrzuje text.
4. **#4 Přidat typ dokumentu – chyba** – `.../2026-11/ns-typ-pridat-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-pridat-02.png
   - Červené ✗ „Typ dokumentu není možné přidat“, Důvod: „Není přidána žádná lokalizace“, Ok. Potvrzuje text.
5. **#5 Přidat typ dokumentu – validace** – `.../2026-11/ns-typ-pridat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-pridat-03.png
   - Červené rámečky, alert „Všechny označené položky jsou povinné“, Zpět / Přidat. Potvrzuje text.
6. **#6 Přidat typ dokumentu – vyplněno** – `.../2026-11/ns-typ-pridat-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-pridat-04.png
   - Názvy ve 4 jazycích. Potvrzuje text.
7. **#7 Přidat typ dokumentu – přidán** – `.../2026-11/ns-typ-pridat-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-pridat-05.png
   - ✓ „Typ dokumentu byl přidán“, Ok. Potvrzuje text.
8. **#8 Upravit typ dokumentu – okno** – `.../2026-11/ns-typ-upravit-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-upravit-01.png
   - Možnosti: Editovat, Smazat. Potvrzuje text.
9. **#9 Upravit typ dokumentu – formulář** – `.../2026-11/ns-typ-upravit-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-upravit-02.png
   - Předvyplněný formulář, Zavřít / Pokračovat. Potvrzuje text.
10. **#10 Upravit typ dokumentu – potvrzení** – `.../2026-11/ns-typ-upravit-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-upravit-03.png
    - Diff změn pro CZ-CS a DE-DE (červeně staré, teal nové), hláška o navázaných lokalizacích, Zpět / Uložit. Potvrzuje text.
11. **#11 Upravit typ dokumentu – výsledek** – `.../2026-11/ns-typ-upravit-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-upravit-04.png
    - ✓ „Úpravy tohoto typu dokumentu byly úspěšně uloženy“, Ok. Potvrzuje text.
12. **#12 Smazat typ dokumentu – potvrzení** – `.../2026-11/ns-typ-smazat-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-smazat-02.png
    - Modal Smazat typ dokumentu, checkbox, Zpět / Smazat (světle růžové). Potvrzuje text.
13. **#13 Smazat typ dokumentu – nelze smazat** – `.../2026-11/ns-typ-smazat-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-smazat-03.png
    - Červené ✗ „Tento typ dokumentu není možné smazat“, Důvod: „Tento typ dokumentu je přiřazen k publikovanému smluvnímu dokumentu“, Ok. Potvrzuje text.
14. **#14 Smazat typ dokumentu – potvrzeno** – `.../2026-11/ns-typ-smazat-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-smazat-04.png
    - Zaškrtnutý checkbox, Smazat aktivní. Potvrzuje text.
15. **#15 Smazat typ dokumentu – smazán** – `.../2026-11/ns-typ-smazat-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-typ-smazat-05.png
    - ✓ „Toto typ dokumentu byl úspěšně smazán“, Ok. Potvrzuje text (text uvádí „Toto typ dokumentu…“ shodně).

## Rozpory a otevřené otázky
- **Kód jazyka**: formulář používá label **CZ-CS**, výpis i ostatní stránky **CS-CZ** (pravděpodobně překlep v UI).
- **Jazyky**: výpis má chipy CS-CZ, SK-SK, DE-DE, NL-BE, FR-BE, DE-BE, DE-AT, ale formulář edituje jen CZ-CS, SK-SK, EN-GB, DE-DE (EN-GB v chipové liště není, NL-BE/FR-BE/DE-AT ve formuláři nejsou) – vysvětleno jen částečně helperem o navázaných lokalizacích (DE-BE, DE-CH).
- **Popis prázdného stavu v textu** omylem opakuje text přehledu místo „žádný typ dokumentu“.
- **#15 gramatika**: „Toto typ dokumentu byl úspěšně smazán“.
- **#10 „Opravdu si přejěš…“** (tykání, překlep).
- Text u úpravy typu nepopisuje, co přesně znamená „…“ menu (na screenshotech Možnosti Editovat/Smazat) a zda lze měnit i přiřazení k dokumentům.

## Poznámka pro krokovou vizualizaci
- `Nastavení → Smluvní dokumenty → Typy dokumentů` → `přepnutí jazykového chipu → názvy v jazyce`.
- `＋ Přidat typ dokumentu → Modal (CZ-CS, SK-SK, EN-GB, DE-DE) → [prázdné → validace „Všechny označené položky jsou povinné“] | [bez lokalizace → „Typ dokumentu není možné přidat“] | [Přidat → „Typ dokumentu byl přidán“]`.
- `„…“ → Možnosti → Editovat → formulář → Pokračovat → diff potvrzení (⊟ staré / ⊞ nové, navázané lokalizace) → Uložit → „Úpravy … byly úspěšně uloženy“`.
- `„…“ → Možnosti → Smazat → potvrzení s checkboxem → [použitý → „Tento typ dokumentu není možné smazat“ / Důvod] | [nepoužitý → Smazat → „Toto typ dokumentu byl úspěšně smazán“]`.

## Tooling potřeba v Atrium
- Entita Typ dokumentu s vícejazyčnými názvy a navázanými lokalizacemi; validace povinných překladů, blokace smazání při vazbě na publikovaný dokument.
- Diff modal (staré → nové hodnoty po jazycích) a modaly chyb/důvodů, jazykové chipy pro přepínání zobrazení.
