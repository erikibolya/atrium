# Stavy nabídky

- **ID:** `business/nabidky-4To/stavy-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-nabidky
- **Důvěryhodnost:** střední (text je stručný a v rozporu s tabulkou na stránce Stavy a pravidla i s tím, co je vidět na screenshotech výpisu; screenshoty ukazují jen 3 záložky výpisu, ne 4 stavy)

## Shrnutí
Přehled čtyř stavů nabídky (Aktivní, Neaktivní, Koncept, Blokovaná) a toho, jaké akce jsou v každém stavu dostupné, včetně přechodů mezi stavy. Slouží jako stavový automat nabídky v Business sekci „Nabídky“. Screenshoty ukazují, jak se stavy projevují ve výpisu nabídek (záložky Aktivní / Neaktivní / Koncepty a varovný banner pro blokované nabídky).

## Aktéři a oprávnění
- Přihlášený uživatel firmy (Business) spravující své nabídky; v hlavičce uživatelský chip „frantisek.navak“.
- Stav určuje dostupné akce. U Blokované navíc akce „Odblokovat nabídku“ jen s příslušným právem.
- Akce „blokace administrátorem“ dělá administrátor (Proces blokace).

## Obrazovky a stavy
Čtyři stavy podle textu:
- **Aktivní** – „nabídka je vystavená a inzerovaná“. Akce: Náhled, Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit.
- **Neaktivní** – „u nabídky byla ukončena inzerce“. Akce: Náhled, Upravit, Inzerovat, Odpovědi, Kopírovat, Smazat.
- **Koncept** – „nabídka je rozpracovaná a nemá vyplněné všechny povinné položky“. Akce: Náhled, Upravit, Kopírovat, Smazat; Inzerovat je nedostupné.
- **Blokovaná** – „nabídku pozastavil administrátor“. Akce: Náhled, Upravit, Odpovědi; s právem navíc Odblokovat nabídku.

Obrazovky výpisu nabídek na screenshotech (obr. 1–4):
- Společná kostra: hlavička s logem „ActiJobs“ (teal), vpravo chip přihlášeného uživatele „frantisek.navak | ☰“; breadcrumb „ActiJobs - Nabídky“; panel se třemi záložkami „Aktivní“ (počet), „Neaktivní“ (počet), „Koncepty“ (počet) – aktivní záložka má teal rámeček; vedle záložek čtvercové tlačítko s lupou (hledání) a teal tlačítko „+ Nová nabídka“.
- Pod záložkami řádek „4 nabídky“ vlevo a tlačítko „Filtry“ (ikona trychtýře) vpravo (u blokovaného výpisu jsou nad tím ještě řádky s aktivními filtry a oranžový banner).
- Karty nabídek v bílé kartě: název pozice teal tučně; řádky s ikonami: lokalita (pin) / typ cestování (auto) / „Online/z domova“ (glóbus), doplňky typu „Částečně vyžaduje cestování“, „Převážně z domova/online“ (info ikona), „Vendelin Pizděč“ (osoba – kontaktní osoba), „0 Neposouzených“ / „32 Neposouzených“ (bublina – odpovědi); vpravo dole barevný badge typu inzerce (PLATINUM magenta, GOLD černý, SILVER světle teal, BRONZE šedý), datum nebo „do 16.12.2023 (26 dní)“, tlačítko s lupou (náhled).
- Paginace: „< 1 / 892 >“ (neaktivní šipka vlevo, teal aktivní vpravo).
- Patička (mockup): „Staň se naším fanouškem“ (Facebook), odkazy Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt, „Copyright © 2015 ActiUnit s.r.o.“, logo ActiUnit.

Jednotlivé stavy ve výpisu:
- **Aktivní** (obr. 1): záložka Aktivní (1569) aktivní. 4 karty: Obchodní zástupce (Kocourkova 456/16, Jihlava; Částečně vyžaduje cestování; Převážně z domova/online; Vendelin Pizděč; 0 Neposouzených; PLATINUM; do 16.12.2023 (26 dní); lupa), Číšník/Servírka (BRONZE), Řidič MKD (Německo, Belgie, Holandsko; 32 Neposouzených; GOLD), Programátor (Online/z domova; 32 Neposouzených; SILVER). Počet záložky 1569, celkem 1/892 stránek.
- **Neaktivní** (obr. 2): záložka Neaktivní (569) aktivní; stejné 4 karty, ale bez badge typu inzerce, místo data/doby jen datum „16.12.2023“ a lupa. (Programátor má „Online/z domova“, Řidič MKD „Německo, Belgie, Holandsko“.)
- **Koncepty** (obr. 3): záložka Koncepty (19) aktivní; karty bez lokality/typů – jen název pozice (Obchodní zástupce, Kuchař, Programátor), řádek „Vendelin Pizděč“, datum „16.12.2023“ a lupa.
- **Blokovaná / výpis s blokovanou nabídkou** (obr. 4): záložka Aktivní ukazuje „1569/1“ (počet s blokací), pod záložkami jsou řádky aktivních filtrů jako štítky s křížkem (František Procent ×, KFC ×, BRONZE ×, Plný úvazek ×), oranžový banner s ikonou zákazu „Blokované nabídky“ + „Máte k řešení 1 nabídku“ (odkaz). Karty mají místo data text „zbývá 26 dní“ u badge typu inzerce (PLATINUM, BRONZE, GOLD, SILVER; u Programátora SILVER).

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře „ActiJobs - Nabídky“ → výpis se záložkami Aktivní / Neaktivní / Koncepty, počty, hledání (lupa) a „+ Nová nabídka“.
2. Přepnutí záložky → výpis zobrazí nabídky v daném stavu (Aktivní s badge a dobou inzerce; Neaktivní s datem; Koncepty jen název, kontaktní osoba, datum, lupa).
3. Klik na lupu na kartě → náhled nabídky.
4. Klik na tlačítko „Filtry“ → panel filtrů (viz stránka Filtry a hledání).
5. Klik na „+ Nová nabídka“ → nová nabídka (stránka formuláře).
6. Přechody stavů:
   - Koncept → Aktivní: vystavením inzerce (Inzerce).
   - Aktivní → Neaktivní: ukončením inzerce (Ukončení nabídky).
   - Neaktivní → Aktivní: opětovným vystavením inzerce.
   - Aktivní → Blokovaná: blokací administrátorem (Proces blokace).
   - Blokovaná → Aktivní: vyřízením žádosti o odblokování (Odblokování nabídky).
7. Blokovaná nabídka ve výpisu → banner „Blokované nabídky – Máte k řešení 1 nabídku“ → klik na odkaz → řešení blokace (blíže na stránce Proces blokace / Odblokování nabídky).

## Formuláře, pole a tabulky
Přehled stavů a akcí (z textu):
| Stav | Význam | Akce |
|---|---|---|
| Aktivní | vystavená a inzerovaná | Náhled, Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit |
| Neaktivní | ukončená inzerce | Náhled, Upravit, Inzerovat, Odpovědi, Kopírovat, Smazat |
| Koncept | rozpracovaná, chybí povinné položky | Náhled, Upravit, Kopírovat, Smazat; Inzerovat nedostupné |
| Blokovaná | pozastavil administrátor | Náhled, Upravit, Odpovědi; navíc (s právem) Odblokovat nabídku |

Přechody: Koncept → Aktivní (Inzerce); Aktivní → Neaktivní (Ukončení nabídky); Neaktivní → Aktivní (opětovné vystavení inzerce); Aktivní → Blokovaná (blokace administrátorem); Blokovaná → Aktivní (vyřízení žádosti o odblokování).

Prvky výpisu: záložky Aktivní/Neaktivní/Koncepty s počty, tlačítko lupy (hledání), tlačítko „+ Nová nabídka“, „Filtry“, karta nabídky (název, lokalita, typ práce/úvazku doplňky, kontaktní osoba, počet neposouzených odpovědí, badge typu inzerce, datum/„do data (X dní)“/„zbývá X dní“, lupa), paginace „< 1 / 892 >“.

## Pravidla a validace
- Stav určuje dostupné akce (viz tabulka).
- Koncept nemá povinné položky vyplněné → Inzerovat je nedostupné.
- Blokovaná: akce Odblokovat nabídku jen s právem; bez práva jen Náhled, Upravit, Odpovědi.
- Blokace je vždy důsledek blokace administrátorem; odblokování je výsledek vyřízení žádosti o odblokování.

## Navigace a vazby
- `Inzerce`, `Ukončení nabídky`, `Proces blokace`, `Odblokování nabídky`, `Možnosti podle stavu`, `Výpis nabídek`.
- Výpis nabídek → karta → lupa → Náhled nabídky; „+ Nová nabídka“ → Nová nabídka – stránka; „Filtry“ → Filtry a hledání.

## Data a entity
Nabídka: stav (Aktivní / Neaktivní / Koncept / Blokovaná), typ inzerce (BRONZE/SILVER/GOLD/PLATINUM), datum inzerce / zbývající dny, kontaktní osoba, lokalita / typ práce / doplňky (cestování, z domova), počet neposouzených odpovědí, příznak/blokace adminem, oprávnění odblokovat.

## Obrázky (co na nich skutečně je)
1. **Stav Aktivní** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/s4Wpg-aktivni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/s4Wpg-aktivni.png
   Výpis „Nabídky“ se záložkou Aktivní 1569, 3 ostatní záložky (Neaktivní 569, Koncepty 19), hledání, „+ Nová nabídka“, „4 nabídky“ + Filtry. Karty Obchodní zástupce (PLATINUM), Číšník/Servírka (BRONZE), Řidič MKD (GOLD), Programátor (SILVER); u všech „do 16.12.2023 (26 dní)“ a lupa; paginace 1/892. Potvrzuje existenci stavu Aktivní a karet s typem inzerce. Rozchází se s textem: text uvádí 4 stavy a akce včetně Odpovědí/Kopírovat/Ukonečit, výpis zobrazuje jen záložky pro 3 stavy (Blokovaná nemá vlastní záložku).
2. **Stav Neaktivní** – `…/2026-11/YAapg-neaktivni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/YAapg-neaktivni.png
   Záložka Neaktivní 569 aktivní; karty bez badge typu inzerce, místo doby jen datum „16.12.2023“, lupa. Potvrzuje, že neaktivní nabídky jsou ve vlastní záložce.
3. **Stav Koncept** – `…/2026-11/YDHpg-koncepty.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/YDHpg-koncepty.png
   Záložka Koncepty 19 aktivní; karty jen s názvem pozice (Obchodní zástupce, Kuchař, Programátor), kontaktní osobou „Vendelin Pizděč“, datem „16.12.2023“ a lupou. Potvrzuje stav Koncept.
4. **Stav Blokovaná** – `…/2026-11/J9Epg-vypis-blokace.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/J9Epg-vypis-blokace.png
   Výpis se záložkou „Aktivní 1569/1“, řádky aktivních filtrů (František Procent ×, KFC ×, BRONZE ×, Plný úvazek ×), oranžový banner „Blokované nabídky / Máte k řešení 1 nabídku“, 4 karty s badge typu a textem „zbývá 26 dní“, lupa. Ukazuje, že blokovaná nabídka se ve výpisu projeví bannerem a počtem v záložce Aktivní, ne samostatnou záložkou. Rozchází se v textu data: „zbývá 26 dní“ vs „do 16.12.2023 (26 dní)“ v obr. 1.

## Rozpory a otevřené otázky
- Text tvrdí „Nabídka se může nacházet ve čtyřech stavech“, ale výpis má jen 3 záložky (Blokovaná není záložka, projevuje se bannerem „Blokované nabídky“ v Aktivní).
- Akce podle stavů zde: Aktivní „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit“; Neaktivní „Upravit, Inzerovat, Odpovědi, Kopírovat, Smazat“; Koncept „Upravit, Kopírovat, Smazat; Inzerovat nedostupné“; Blokovaná „Upravit, Odpovědi; Odblokovat nabídku“. To je v rozporu s tabulkou na stránce Stavy a pravidla (lišta akcí Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci a Koncept s tlačítkem Inzerovat).
- Formulace „Odblokovat nabídku“ (zde) vs „Odblokovat inzerci“ (Stavy a pravidla).
- Není vysvětleno, proč má Blokovaná jen akce Náhled/Upravit/Odpovědi a jak se liší od obrazovky úprav (na stránce Stavy a pravidla je lišta Náhled · Uložit · Odblokovat inzerci).
- Počty záložek (1569, 569, 19) a „1/892“ jsou vzorová data.

## Poznámka pro kroková vizualizace
- `Výpis nabídek – záložka Aktivní` → přepnutí → `Neaktivní` / `Koncepty`.
- `Výpis nabídek` → „+ Nová nabídka“ → `Nová nabídka – stránka`.
- `Výpis nabídek` → „Filtry“ → `Panel filtrů`.
- `Karta nabídky` → lupa → `Náhled nabídky`.
- Stavový automat: `Koncept` →(Inzerce)→ `Aktivní`; `Aktivní` →(Ukončení nabídky)→ `Neaktivní`; `Neaktivní` →(opětovné vystavení inzerce)→ `Aktivní`; `Aktivní` →(blokace administrátorem)→ `Blokovaná`; `Blokovaná` →(vyřízení žádosti o odblokování)→ `Aktivní`.
- `Aktivní (s blokací)` → banner „Blokované nabídky – Máte k řešení 1 nabídku“ → `Proces blokace / Odblokování nabídky`.

## Tooling potřeba v Atrium
- Stavový automat entity Nabídka s 4 stavy a mapou dostupných akcí + oprávnění (odblokování).
- Výpisová komponenta se záložkami (Aktivní / Neaktivní / Koncepty), počty, badge typu inzerce (PLATINUM/GOLD/SILVER/BRONZE), datem/odpočtem, filtrem a stránkováním.
- Banner „Blokované nabídky“ vázaný na počet blokovaných nabídek k řešení.
- Karty nabídky s ikonami atributů a variantami podle stavu (koncept bez lokalit).
