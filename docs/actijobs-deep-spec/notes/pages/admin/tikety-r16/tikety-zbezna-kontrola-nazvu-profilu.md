# Tikety – Zběžná kontrola názvu profilu

- **ID:** `admin/tikety-r16/tikety-zbezna-kontrola-nazvu-profilu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-nazvu-profilu
- **Důvěryhodnost:** střední – 12 mockupů pokrývá celý tok, ale obsahují několik prokazatelných copy chyb zkopírovaných z tiketu „Zběžná kontrola loga“ (potvrzovací tlačítko „Schválit“ u zamítnutí, podtitulek „Logo je v pořádku“, „Nové logo obsahuje erotický symbol“). Text tyto chyby neopravuje, jen je částečně obchází.

## Shrnutí
Tiket typu „Zběžná kontrola názvu profilu“ vzniká, když inzerent přidá nebo změní název inzertního profilu. Jde o zpětnou kontrolu, zda nový název odpovídá pravidlům portálu. Administrátor projde odkazy na ověření názvu, poznámku inzerenta a pomocné odkazy (firmy.cz), posoudí souvislost mezi firmou a názvem a tiket schválí, zamítne (nový název se smaže, inzerentovi odejde informační e-mail), nebo předá k řešení.

## Aktéři a oprávnění
- **Přihlášený administrátor / řešitel** – vidí detail tiketu, všechny odkazy a poznámky, rozhoduje (Schválit / Zamítnout / Předat k řešení); vidí, kdo tiket převzal („Převzal Lukáš Mára“).
- **Inzerent (původce podnětu)** – v detailu jako datová pole Uživatel / Email / Telefon / Inzerent; jeho poznámka je součástí podkladu; při zamítnutí dostává informační e-mail.
- **Nepřihlášený** – bez přístupu (admin sekce).

## Obrazovky a stavy
Modální okna s bílým pozadím, titulkem „Zběžná kontrola názvu inzertního profilu“ (všimni si: titulek modalu je delší než název stránky „…názvu profilu“), podtitulkem kroku a teal kruhovým X vpravo nahoře; světle šedá patička s tlačítky.

1. **Detail tiketu – „Přiřazený“** (obr. 1, 9; ověřeno na obr. 1)
   - Podtitul „Zběžná kontrola nového názvu inzertního profilu“.
   - Pole: „Tiket“ `#0000006` (teal; na rozdíl od loga se label jmenuje „Tiket“, ne „Číslo události“), „Stav“ chip „Přiřazený“ (světle modrý), „Vytvořeno“ `01.02.2025 - 11:32`, „Převzal“ `Lukáš Mára`.
   - Uživatelský blok: „Uživatel“ `František Omáčka`, „Email“ `frantisek.omacka@amrest.cz`, „Telefon“ `+420 752 569 852`, „Inzerent“ `Amrest a.s.` (teal odkaz). Chybí řádek „Název profilu“, který má tiket loga.
   - Sekce „Název inzertního profilu“: řádek s červenou minus ikonou `Amrest a.s.` (původní název) a řádek se zelenou plus ikonou `KFC` (nový název).
   - Sekce „Další informace a nástroje“: „Odkazy na ověření názvu profilu :“ se dvěma teal odkazy `www.amrest.cz/KFC`; „Poznámka inzerenta“ s textem „Vše najdete na našich webových stránkách“; „Pomocné odkazy :“ s bílým tlačítkem „firmy.cz“.
   - Dole: bílé tlačítko „i“ + teal „Zpracovat“.
2. **Detail – „V řešení“** (obr. 10)
   - Stejný obsah a tlačítka (i + Zpracovat), chip Stav je fialový „V řešení“.
3. **Nápověda** (obr. 2)
   - Titulek + podtitul „Nápověda“. Text: „**Řešení:** Projdi všechny odkazy, poznámky a zkus najít souvislost mezi firmou a názvem profilu.“ „**Možnosti ověření:** 1. Firma používá tento název jako komerční/propagační; 2. Firma drží právo jako Franchisant využívat tento název; 3. Firma má značku s tímto názvem; 4. Firma má e-shop s tímto názvem; 5. Firma má obchod / provozovnu služeb s tímto názvem.“ „**Rozhodnutí:** 1. Pokud najdeš souvislost můžeš schválit tiket; 2. Pokud nenajdeš souvislost tiket zamítni“. Dole „Zpět“.
4. **Zpracování tiketu** (obr. 3)
   - Podtitul „Zpracovat“; řádky: „**Schválit** / Název je v pořádku“, „**Zamítnout** / Smazat nový název“, „**Předat k řešení** / Vyřešit později“; dole „Zpět“.
5. **Důvod smazání nového názvu** (obr. 4)
   - Podtitul „Důvod“; label „Důvod smazání nového názvu inzertního profilu“ + šedý podtitulek „Jazyk komunikace: Němčina“; textarea s předvyplněným textem „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“. Dole „Zpět“ / „Pokračovat“.
6. **Potvrzení schválení** (obr. 5)
   - Podtitul „Souhrn“; „Opravdu si přejete schválit tento tiket ?“, `#0000006`, bordó „Nový název je v pořádku“. Dole „Zpět“ / „Schválit“.
7. **Hotovo – schváleno** (obr. 6)
   - Check v kruhu, „Tento tiket byl úspěšně schválen“, `#0000006`, „Ok“.
8. **Potvrzení zamítnutí** (obr. 7)
   - Podtitul „Souhrn“; „Opravdu si přejete zamítnout tento tiket ?“, `#0000006`, bordó „Nový název bude smazán a bude odeslán informační email“; sekce „Důvod smazání nového názvu inzertního profilu“ s textem „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“. Dole „Zpět“ a teal tlačítko **„Schválit“** (chyba mockupu – má být „Zamítnout“).
9. **Hotovo – zamítnuto** (obr. 8)
   - Check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, „Ok“.
10. **Vyřízený – schváleno** (obr. 11)
    - Podtitul „Logo je v pořádku“ s teal tečkou (chyba mockupu – má být „Nový název…“); chipy „✓ Schváleno“ + „✓ Vyřízeno“; řádek „Vyřízeno“ `03.02.2025 - 01:14`; sekce název (Amrest a.s. / KFC), odkazy, poznámka, firmy.cz; dole jen „Zavřít“.
11. **Vyřízený – zamítnuto** (obr. 12)
    - Podtitul „Název byl smazán“ s červenou tečkou + šedý podtitulek „Nové logo obsahuje erotický symbol“ (chyba mockupu – text z tiketu loga); chipy „✕ Zamítnuto“ + „✓ Vyřízeno“; „Vyřízeno“ `03.02.2025 - 01:14`; ostatní obsah stejný; dole „Zavřít“.

## Uživatelský průběh (kroky)
1. Inzerent přidá/změní název inzertního profilu → vznikne tiket, přiřazen řešiteli (stav „Přiřazený“) → admin otevře detail (obr. 1/9).
2. Admin klikne „i“ → Nápověda s postupem a 5 možnostmi ověření → „Zpět“ (obr. 2).
3. Admin může otevřít odkazy na ověření názvu (www.amrest.cz/KFC) nebo pomocný odkaz firmy.cz (externí/otevření mimo modal – není na screenshotech).
4. Admin klikne „Zpracovat“ → volba Schválit / Zamítnout / Předat k řešení (obr. 3).
5. **Schválit:** → Souhrn „Opravdu si přejete schválit tento tiket ?“ + „Nový název je v pořádku“ → „Schválit“ → Hotovo „Tento tiket byl úspěšně schválen“ → „Ok“ → detail Vyřízený – schváleno (Schváleno + Vyřízeno, datum, jen Zavřít) (obr. 5 → 6 → 11).
6. **Zamítnout:** → Důvod (textarea „Důvod smazání nového názvu inzertního profilu“, podtitulek „Jazyk komunikace: Němčina“) → „Pokračovat“ → Souhrn zamítnutí (varování „Nový název bude smazán a bude odeslán informační email“ + zobrazený důvod) → „Schválit“ [sic!] → Hotovo „Tento tiket byl úspěšně zamítnut“ → „Ok“ → detail Vyřízený – zamítnuto (Zamítnuto + Vyřízeno, podtitul „Název byl smazán“ + text důvodu) (obr. 4 → 7 → 8 → 12).
7. **Předat k řešení:** → stav „V řešení“ (fialový chip), detail se i + Zpracovat (obr. 10) → později lze znovu „Zpracovat“.
8. „Zpět“ na Nápovědě vrací na detail; „Zpět“ na Důvodu vrací na výběr akce; „Zpět“ na Souhrnu vrací o krok zpět.

## Formuláře, pole a tabulky
- **Detail (read-only):** Tiket (#), Stav (chip), Vytvořeno, Vyřízeno (po vyřízení), Převzal, Uživatel, Email, Telefon, Inzerent (odkaz); sekce „Název inzertního profilu“ (původní název s červenou minus, nový název se zelenou plus); „Odkazy na ověření názvu profilu“ (2 odkazy), „Poznámka inzerenta“ (text), „Pomocné odkazy“ (tlačítko firmy.cz).
- **Nápověda:** statický text (Řešení / Možnosti ověření 1–5 / Rozhodnutí 1–2), tlačítko Zpět.
- **Zpracování:** 3 řádky-akce s titulkem a popisem.
- **Důvod:** label „Důvod smazání nového názvu inzertního profilu“, podtitulek „Jazyk komunikace: Němčina“, textarea s předvyplněným textem; Zpět / Pokračovat.
- **Potvrzení:** read-only souhrn + Zpět / Schválit (u zamítnutí mockup chybně „Schválit“).
- **Hotovo:** check + text + # + Ok.
- **Vyřízený detail:** přibývá řádek Vyřízeno a chipy, jediné tlačítko Zavřít.

## Pravidla a validace
- Tiket vzniká při přidání/změně názvu inzertního profilu; jde o zpětnou kontrolu.
- Kritéria ověření: firma používá název komerčně/propagačně, drží právo jako franchisant, má značku, má e-shop, má obchod/provozovnu služeb s tímto názvem. Pokud existuje souvislost → lze schválit; pokud ne → zamítnout.
- Schválení = nový název je v pořádku; zamítnutí = nový název bude smazán + informační e-mail inzerentovi.
- Stavový automat: Přiřazený → V řešení → Vyřízený – schváleno / Vyřízený – zamítnuto; vyřízený detail jen Zavřít.
- „Jazyk komunikace: Němčina“ u důvodu naznačuje, že důvod se překládá/volí podle jazykové mutace inzerenta (pravidlo není na stránce vysvětleno).
- Formát dat `DD.MM.YYYY - HH:MM`, číslo tiketu `#0000006`.

## Navigace a vazby
- Kniha Tikety – související: **Tikety – Obecné**, **Tikety – Výpis tiketů**, **Tikety – Inzerent**.
- Externí/pomocné odkazy: `www.amrest.cz/KFC` (2×), `firmy.cz`.
- Odkaz na inzerenta `Amrest a.s.` v detailu.
- Modální stack Detail → Nápověda / Zpracování → Důvod → Souhrn → Hotovo → Detail.

## Data a entity
- **Tiket:** číslo, typ „Zběžná kontrola názvu profilu / nového názvu inzertního profilu“, stav, vytvořeno, vyřízeno, převzal, důvod smazání, jazyk komunikace.
- **Inzertní profil:** původní název (Amrest a.s.), nový název (KFC), ověřovací odkazy, poznámka inzerenta.
- **Uživatel/inzerent:** jméno, e-mail, telefon, firma.
- **Notifikace:** informační e-mail inzerentovi při zamítnutí.

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/<soubor>`.
1. **Detail tiketu Zběžná kontrola názvu profilu** – `admin-tikety-zb-nazev-detail.png` – detail: Tiket #0000006, Přiřazený, Převzal Lukáš Mára, Uživatel František Omáčka, Inzerent Amrest a.s.; Název inzertního profilu: − Amrest a.s. / + KFC; Odkazy na ověření názvu profilu www.amrest.cz/KFC (2×), Poznámka inzerenta „Vše najdete na našich webových stránkách“, Pomocné odkazy firmy.cz; i + Zpracovat. Potvrzuje text.
2. **Nápověda k tiketu Zběžná kontrola názvu profilu** – `admin-tikety-zb-nazev-napoveda.png` – Nápověda s Řešením, 5 možnostmi ověření a 2 rozhodnutími, Zpět. Potvrzuje text.
3. **Zpracování tiketu Zběžná kontrola názvu profilu** – `admin-tikety-zb-nazev-zpracovani.png` – Schválit / Zamítnout / Předat k řešení + Zpět. Potvrzuje text.
4. **Důvod smazání nového názvu inzertního profilu** – `admin-tikety-zb-nazev-duvod.png` – modal Důvod s textem „Jazyk komunikace: Němčina“, textarea s textem „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“, Zpět / Pokračovat. Potvrzuje text, navíc pole „Jazyk komunikace“.
5. **Potvrzení schválení názvu** – `admin-tikety-zb-nazev-schvaleno-potvrzeni.png` – Souhrn, „Nový název je v pořádku“, Zpět / Schválit. Potvrzuje text.
6. **Tiket … byl úspěšně schválen** – `admin-tikety-zb-nazev-schvaleno-ok.png` – check, text, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí nového názvu inzertního profilu** – `admin-tikety-zb-nazev-zamitnuti.png` – Souhrn zamítnutí, hláška o smazání a e-mailu, důvod, ale tlačítko vpravo dole je „Schválit“ místo „Zamítnout“ → rozpor s textem („Po potvrzení se zobrazí hlášení, že tiket byl úspěšně zamítnut“).
8. **Tiket … byl úspěšně zamítnut** – `admin-tikety-zb-nazev-zamitnuto-ok.png` – check, text, #0000006, Ok. Potvrzuje text.
9. **Tiket … - Přiřazený** – `admin-tikety-zb-nazev-stav-prirazeny.png` – detail s chipem Přiřazený. Potvrzuje text.
10. **Tiket … - V řešení** – `admin-tikety-zb-nazev-stav-v-reseni.png` – detail s fialovým chipem V řešení. Potvrzuje text.
11. **Tiket … - Vyřízený, schváleno** – `admin-tikety-zb-nazev-stav-schvaleno.png` – podtitul „Logo je v pořádku“ (copy chyba), chipy ✓ Schváleno + ✓ Vyřízeno, Vyřízeno 03.02.2025 - 01:14, Zavřít. Rozchází se v podtitulu (text: „Nový název byl schválen“).
12. **Tiket … - Vyřízený, zamítnuto** – `admin-tikety-zb-nazev-stav-zamitnuto.png` – podtitul „Název byl smazán“ + „Nové logo obsahuje erotický symbol“ (copy chyba z loga), chipy ✕ Zamítnuto + ✓ Vyřízeno, Vyřízeno 03.02.2025 - 01:14, Zavřít. Rozchází se v textu důvodu (mockup používá text loga).

## Rozpory a otevřené otázky
- **Titulek modalu vs název stránky:** modal je „Zběžná kontrola názvu inzertního profilu“; stránka/kniha používá „Zběžná kontrola názvu profilu“. V detailu je label „Tiket“ (u loga „Číslo události“).
- **Tlačítko u zamítnutí (obr. 7):** „Schválit“ místo „Zamítnout“ – zjevná chyba mockupu.
- **Podtitulek u schváleného detailu (obr. 11):** „Logo je v pořádku“ místo „Nový název je v pořádku“.
- **Podtitulek důvodu u zamítnutého detailu (obr. 12):** „Nové logo obsahuje erotický symbol“ – zkopírováno z tiketu loga; správně by měl odpovídat zadanému důvodu („Nenašli jsme žádnou souvislost…“).
- **„Jazyk komunikace: Němčina“:** není vysvětleno, odkud se bere, zda je selectovatelný, ani zda se mění podle uživatele; v příkladu je němčina u české firmy.
- **Chybí validace prázdného důvodu** a chybí chybové stavy.
- **Náhled původního/nového názvu:** text říká „Dále obsahuje nový název profilu (původní a nový)“, screenshot ukazuje jen dva řádky s minus/plus ikonami bez vysvětlujících labelů (který je původní a který nový).
- **Odkud se modal otevírá** (výpis tiketů) není na screenshotu vidět.

## Poznámka pro krokovou vizualizaci
- `Tikety – Výpis tiketů` → (inzerent změní název profilu) → `Detail tiketu – Zběžná kontrola názvu profilu [Přiřazený]` (pole Tiket #, Stav, Převzal, Uživatel/Email/Telefon/Inzerent; sekce Název − původní / + nový; Odkazy na ověření; Poznámka inzerenta; Pomocné odkazy firmy.cz).
- `Detail` → `Nápověda (i)` (5 možností ověření + rozhodnutí) → `Zpět` → `Detail`.
- `Detail` → `Zpracovat` → `Nabídka akcí (Schválit / Zamítnout / Předat k řešení)`.
- `Schválit` → `Souhrn schválení (Nový název je v pořádku)` → `Schválit` → `Hotovo: tiket úspěšně schválen` → `Ok` → `Detail [Vyřízený – Schváleno + Vyřízeno, 03.02.2025 - 01:14]` → `Zavřít`.
- `Zamítnout` → `Důvod (Jazyk komunikace: Němčina, textarea)` → `Pokračovat` → `Souhrn zamítnutí (Nový název bude smazán + informační email)` → [v mockupu „Schválit“, logicky „Zamítnout“] → `Hotovo: tiket úspěšně zamítnut` → `Ok` → `Detail [Vyřízený – Zamítnuto + Vyřízeno, podtitul Název byl smazán]` → `Zavřít`.
- `Předat k řešení` → `Detail [V řešení]` → `Zpracovat` → …
- Zpět-hrany: Souhrn → Zpět → Důvod/Nabídka; Důvod → Zpět → Nabídka; Nápověda → Zpět → Detail.

## Tooling potřeba v Atrium
- Stejný modal-wizard engine jako u tiketu loga: stoh modálů, titulek + podtitulek + X, patička Zpět / primární akce.
- Detail se sekcemi (původní vs nový název s barevnými +/- ikonami, seznam externích odkazů, poznámka, pomocné odkazy/čipy).
- Stavový automat tiketu s chipy, datum vytvoření/vyřízení, podmíněná patička (i+Zpracovat vs Zavřít).
- Podpora pro „jazyk komunikace“ u důvodu a pro odeslání informačního e-mailu jako vedlejší efekt.
- Vizuální označení copy chyb mockupu (rozlišit mockup vs skutečné pravidlo).
