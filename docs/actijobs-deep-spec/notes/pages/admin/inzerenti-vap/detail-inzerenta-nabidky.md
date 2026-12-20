# Detail inzerenta – Nabídky

- **ID:** `admin/inzerenti-vap/detail-inzerenta-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-nabidky
- **Důvěryhodnost:** vysoká (text + 14 screenshotů pokrývajících všechny stavy, modaly, filtry i hledání; drobné rozpory mezi textem a modalem „Možnosti“ jsou popsány níže)

## Shrnutí
Tab **Nabídky** v detailu inzerenta zobrazuje pracovní nabídky (inzeráty) patřící inzerentovi. Je rozdělen na taby Aktivní / Neaktivní / Koncepty s počty, pruhy Blokované a Smazané nabídky, seznam karet nabídek s tarifem a platností, filtr dialog, fulltextové hledání a kontextové menu **Možnosti** nabídky podle stavu. Otevírá se z detailu inzerenta nebo z menu Možnosti inzerenta.

## Aktéři a oprávnění
- **Admin** – vidí a spravuje nabídky inzerenta: náhled, odpovědi, historii nahlášení, blokování, odblokování, obnovu.
- **Inzerent** – vlastník nabídek (data patří jemu), ale tato obrazovka je admin verze.
- Oprávnění mezi admin rolemi nejsou na stránce řešena.

## Obrazovky a stavy
### 1. Aktivní nabídky – Obr. 1 (inzr-nabidky-aktivni.png)
- Hlavička „Logo napis“, uprostřed „Inzerenti - Detail inzerenta - Nabídky“, vpravo „Oznámení Odhlášení“. Levé menu (varianta ze screenshotu): Dashboard, **Inzerenti** (aktivní), Inzerce, Editace, Uživatelé. Breadcrumb „Inzerenti · Detail inzerenta · Nabídky“.
- **Tab strip:** Aktivní `1569` (aktivní, bílý čtverec s teal rámečkem), Neaktivní `569`, Koncepty `19`, vedle tlačítko s lupou (hledání).
- **Aktivní filtry (chipy):** `František Pracant ×`, `KFC ×`, `BRONZE ×`, `Plný úvazek ×`.
- **Řádek seznamu:** vlevo „4 nabídky“, vpravo tlačítko **Filtry** s ikonou filtru.
- **Karty nabídek** (bílá karta, oddělené linkami; nadpis teal tučně; řádky s ikonami šedě):
  - **Obchodní zástupce** – pin „Kocourkova 456/16, Jihlava“, „i“ „Částečně vyžaduje cestování“, glóbus „Převážně z domova/online“, osoba „Vendelín Pizděč“, komentář „0 Neposouzených“; vpravo fialový štítek **PLATINUM**, šedý štítek „do 16.12.2023 (26 dní)“, tlačítko s lupou (náhled).
  - **Číšník/Servírka** – pin „Kocourkova 456/16, Jihlava“, osoba „Vendelín Pizděč“, „0 Neposouzených“; **BRONZE** (šedý), „do 16.12.2023 (26 dní)“, lupa.
  - **Řidič MKD** – auto „Německo, Belgie, Holandsko“, „Vendelín Pizděč“, „32 Neposouzených“; **GOLD** (černý), „do 16.12.2023 (26 dní)“, lupa.
  - **Programátor** – glóbus „Online/z domova“, „Vendelín Pizděč“, „32 Neposouzených“; **SILVER** (tyrkysový), „do 16.12.2023 (26 dní)“, lupa.
- Ikona hledání (lupa) u karty otevírá **náhled nabídky** (text Poznámky).

### 2. Pruhy Blokované a Smazané nabídky – Obr. 2 (inzr-nabidky-aktivni-blokovane.png)
- Nad seznamem dva barevné pruhy: oranžový **„Blokované nabídky – 1 nabídka“** (ikona zákaz) a růžový **„Smazané nabídky – 1 nabídka“** (ikona koš). Kliknutím se otevře příslušný seznam (mění se breadcrumb). Seznam pod nimi zůstává.

### 3. Blokované nabídky – Obr. 3 (inzr-nabidky-blokovane.png)
- Breadcrumb „Inzerenti · Detail inzerenta · Nabídky · Blokované nabídky“.
- Karty bez data platnosti, místo ní šedý štítek **„Zbývá 26 dní“** (u aktivních/neaktivních s tarifem), u posledních dvou bez tarifu jen lupa + štítek **Neaktivní**.
- Stavy pruhů:
  - **Obchodní zástupce** (PLATINUM, Vendelín Pizděč, Zbývá 26 dní): červený pruh „Nabídka byla zablokována 12.3.2024“, „Důvod blokace **najdete zde**“, „Zbývá **10 dní** do automatického ukončení inzerce“.
  - **Programátor** (SILVER, Online/z domova, Zbývá 26 dní): červený pruh „Odblokování nabídky nebylo schváleno ke dni 12.11.2024“, „Důvod blokace najdete zde“, „Zbývá 10 dní do automatického ukončení inzerce“.
  - **Číšník/Servírka** (BRONZE, Zbývá 26 dní): oranžový pruh „Nabídka byla odeslána ke schválení odblokování 15.03.2024“ / „Schvalování může trvat až 48 hodin. Do vyřízení nebude možné nabídku upravovat.“
  - **Číšník/Servírka** (BRONZE, štítek Neaktivní, bez Zbývá): červený pruh „Nabídka byla zablokována 12.3.2024“, „Důvod blokace najdete zde“, „Zbývá **60 dní** do automatického smazání nabídky“.
  - **Prodavačka** (bez tarifu, štítek Neaktivní): červený pruh „Odblokování nabídky nebylo schváleno ke dni 12.11.2024“, „Důvod blokace najdete zde“, „Zbývá 60 dní do automatického smazání nabídky“.
- **Modal „Důvod blokace“** (dole na Obr. 3): titulek + zavírací křížek, text šablony „V případě zájmu nás prosím kontaktujte prostřednictvím odpovědního formuláře. Životopis prosím zasílejte v anglickém nebo německém jazyce a upřesní prosím, o jakou pozici máš zájem. V případě zájmu Vám rádi poskytneme bližší informace k Vámi zvolené pracovní pozici.“, tlačítko **Zavřít**. (Text je zřejmě ukázková/placeholder hodnota důvodu.)

### 4. Smazané nabídky – Obr. 4 (inzr-nabidky-smazane.png)
- Breadcrumb „… · Nabídky · Smazané nabídky“.
- Karty bez tarifu a bez počtu odpovědí (jen název, ikony, lupa) s červeným pruhem (ikona koše):
  - **Obchodní zástupce** – „Nabídka byla smazána 12.3.2024“ / „Zbývá **10 dní** do definitivního smazání“.
  - **Programátor** – „Nabídka byla smazána adminem 12.3.2024“ / „Důvody smazání najdete zde“ / „Zbývá 10 dní do definitivního smazání“.
  - **Číšník/Servírka** – „Nabídka byla automaticky smazána po blokaci 12.3.2024“ / „Důvody blokace najdete zde“ / „Zbývá 10 dní do definitivního smazání“.
- **Modal „Důvod smazání“**: stejný text šablony jako u blokace, tlačítko **Zavřít**.

### 5. Koncepty – Obr. 5 (inzr-nabidky-koncepty.png)
- Tab **Koncepty** aktivní, „3 nabídky“, Filtry. Karty: **Obchodní zástupce**, **Kuchař**, **Programátor** – jen ikona osoby „Vendelín Pizděč“, datum „16.12.2023“ (šedý štítek) a lupa. Bez tarifu, bez počtu odpovědí, bez stavu, bez lokality.

### 6. Možnosti nabídky (kontextové modaly) – Obr. 6–10
- **Aktivní (Obr. 6):** Náhled (lupa), Odpovědi (bublina) + fialový badge „56 neposouzených“, Historie nahlášení (megafon) + šedý badge „2 inzerce / 60 nahlášení“, Zablokovat (ikona mínus v obdélníku).
- **Neaktivní (Obr. 7):** Náhled, Odpovědi „56 neposouzených“, **Historie nahlášení** zešedlá (nedostupná) s oranžovým textem „Nabídka zatím nemá žádné nahlášení“, Zablokovat.
- **Koncept (Obr. 8):** Náhled, Odpovědi „56 neposouzených“, Historie nahlášení „2 inzerce / 60 nahlášení“, **Odblokovat** (ikona plus v obdélníku).
- **Blokovaná (Obr. 9):** Náhled, Odpovědi „56 neposouzených“, Historie nahlášení „2 inzerce / 60 nahlášení“, **Obnovit** (ikona kruhové šipky).
- **Smazaná (Obr. 10):** Náhled, Odpovědi „56 neposouzených“, Historie nahlášení „2 inzerce / 60 nahlášení“, **Obnovit**.
- Modal má titulek „Možnosti“ a kulaté teal zavírací tlačítko X vpravo nahoře, řádky oddělené linkami.

### 7. Dialog Filtry – Obr. 11 (prázdné) a Obr. 12 (vyplněné)
- Modal „Filtry“ s X, čtyři pole (label nad input-boxem): **Kontaktní osoba**, **Inzertní profil**, **Typ inzerce**, **Typ úvazku**. Dole teal tlačítko **„Zobrazit 135 nabídek“**.
- Vyplněná varianta: v polích chipy s křížkem: František Pracant, KFC, BRONZE, Plný úvazek; tlačítko zůstává „Zobrazit 135 nabídek“ (počet se nemění).

### 8. Hledání – Obr. 13 (prázdné) a Obr. 14 (výsledky)
- Modal „Hledání“ s inputem (placeholder „Název pozice, adresa, lokalita“) a X.
- Výsledky (zadané „Kocou“): řádky s názvem (teal), lokalitou (pin), případně ikonami „Částečně vyžaduje cestování“, „Převážně z domova/online“, „0 Neposouzených“, vpravo štítek stavu:
  - **Číšník/Servírka** – Kocourkova 456/16, Jihlava; Vendelín Pizděč; 0 Neposouzených → **Aktivní** (zelený).
  - **Obchodní zástupce** – Kocourkova 456/16, Jihlava; Částečně vyžaduje cestování; Převážně z domova/online; 0 Neposouzených → **Neaktivní** (šedý).
  - **Kuchař** – Vendelín Pizděč → **Koncept** (šedý).

### 9. Detail nabídky, Možnosti, Odpovědi, Historie nahlášení
- Dle textu shodné s knihou Inzerce (`inzerce-detail-nabidky`, `inzerce-moznosti`, `inzerce-odpovedi`, `inzerce-historie-nahlaseni`) – na této stránce nejsou vykreslené.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Nabídky** (nebo přes Možnosti inzerenta) → vidí taby Aktivní/Neaktivní/Koncepty s počty, případně aktivní filtry, počet nabídek a karty.
2. Přepne tab **Aktivní / Neaktivní / Koncepty** → seznam se přefiltruje na daný stav; počty v tabech zůstávají.
3. Klikne na **Filtry** → modal Filtry (Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku) → vybere hodnoty (zobrazí se jako chipy s ×) → klikne **„Zobrazit 135 nabídek“** → seznam se zúží, aktivní filtry se zobrazí jako chipy nad seznamem; odebrání filtru křížkem chip odstraní.
4. Klikne na **lupu v tab stripu** → modal Hledání → zadá text (název pozice, adresa, lokalita) → zobrazí se výsledky napříč stavy (Aktivní/Neaktivní/Koncept) s lokalitou, kontaktní osobou, počtem neposouzených odpovědí a štítkem stavu.
5. Klikne na **lupu u karty** (nebo Možnosti → Náhled) → náhled nabídky (shodný s Inzerce – Detail nabídky).
6. Otevře **Možnosti** nabídky → položky podle stavu:
   - Aktivní/Neaktivní: Náhled, Odpovědi (56 neposouzených), Historie nahlášení (u Neaktivní nedostupná s hláškou „Nabídka zatím nemá žádné nahlášení“), Zablokovat.
   - Koncept: Náhled, Odpovědi, Historie nahlášení, **Odblokovat** (viz rozpor níže).
   - Blokovaná/Smazaná: Náhled, Odpovědi, Historie nahlášení, **Obnovit**.
7. Klikne na pruh **Blokované nabídky** nebo **Smazané nabídky** → otevře se seznam s breadcrumbem „… · Blokované nabídky“ / „… · Smazané nabídky“.
8. V blokovaných/smazaných klikne na odkaz **„Důvod blokace najdete zde“** / **„Důvody smazání najdete zde“** → modal „Důvod blokace“ / „Důvod smazání“ → **Zavřít**.
9. Z detailu nabídky (přes Náhled/Odpovědi/Historii) se dostane do dokumentace knihy Inzerce.

## Formuláře, pole a tabulky
- **Taby:** Aktivní (1569), Neaktivní (569), Koncepty (19) – počty jsou vzorové.
- **Aktivní filtr chipy:** kontaktní osoba, inzertní profil, typ inzerce (tarif), typ úvazku; každý s ×.
- **Filtry modal:** Kontaktní osoba (výběr), Inzertní profil, Typ inzerce, Typ úvazku; tlačítko „Zobrazit 135 nabídek“.
- **Hledání modal:** input „Název pozice, adresa, lokalita“.
- **Karta nabídky:** název pozice, lokalita (pin; u remote/abroad jiná ikona), případně info řádky („Částečně vyžaduje cestování“, „Převážně z domova/online“), kontaktní osoba, počet neposouzených odpovědí, tarif (PLATINUM fialový, GOLD černý, SILVER tyrkysový, BRONZE šedý), platnost „do 16.12.2023 (26 dní)“, tlačítko lupy (náhled).
- **Blokovaná/smazaná karta:** „Zbývá 26 dní“ / „Zbývá 10 dní…“ / „Zbývá 60 dní…“ + pruh s datem a odkazem na důvod.
- **Koncept karta:** jen název, kontaktní osoba, datum (16.12.2023), lupa.
- **Možnosti (modal):** řádky s ikonou, textem a případným badge.

## Pravidla a validace
- Platnost inzerce: „do 16.12.2023 (26 dní)“ u aktivních.
- Blokovaná nabídka: pokud odblokování nebylo schváleno → „Zbývá 10 dní do automatického ukončení inzerce“; pokud jde o neaktivní variantu → „Zbývá 60 dní do automatického smazání nabídky“.
- Schvalování odblokování trvá až **48 hodin**; do vyřízení nelze nabídku upravovat.
- Smazaná nabídka: „Zbývá 10 dní do definitivního smazání“; důvody smazání: uživatel, admin, automaticky po blokaci.
- Koncept nemá tarif ani stav; neaktivní nemá historii nahlášení dostupnou („Nabídka zatím nemá žádné nahlášení“).
- Počty v tabech (1569/569/19) a počet nabídek v seznamu (4) jsou vzorové; stejně tak „135 nabídek“ v dialogu filtrů.

## Navigace a vazby
- Detail nabídky: `inzerce/page/inzerce-detail-nabidky`; Možnosti `inzerce-moznosti`; Odpovědi `inzerce-odpovedi`; Historie nahlášení `inzerce-historie-nahlaseni`; kniha Inzerce.
- Související: Detail inzerenta – Stavy, Možnosti inzerenta.
- Modaly: Hledání, Filtry, Možnosti, Důvod blokace / Důvod smazání.

## Data a entity
- **Nabídka (inzerát):** název pozice, lokalita/adresa, režim práce (domov/online, cestování), kontaktní osoba, inzertní profil (KFC apod.), tarif (PLATINUM/GOLD/SILVER/BRONZE), typ úvazku (Plný úvazek), platnost/expirace, stav (Aktivní, Neaktivní, Koncept, Blokovaná, Smazaná), počet neposouzených odpovědí, historie nahlášení (počet inzercí / počet nahlášení), důvod blokace/smazání, časovače (dny do ukončení / do smazání).
- **Inzerent** – vlastník; **Kontaktní osoba**, **Inzertní profil**.

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – Nabídky** — `.../2026-12/inzr-nabidky-aktivni.png` — aktivní tab se 4 kartami (Obchodní zástupce PLATINUM, Číšník/Servírka BRONZE, Řidič MKD GOLD, Programátor SILVER), chipy František Pracant/KFC/BRONZE/Plný úvazek, „4 nabídky“, Filtry, taby 1569/569/19 + lupa. Potvrzuje text.
2. **Nabídky – blokované a smazané** — `.../2026-12/inzr-nabidky-aktivni-blokovane.png` — stejná obrazovka + oranžový pruh „Blokované nabídky 1 nabídka“ a růžový „Smazané nabídky 1 nabídka“. Potvrzuje text.
3. **Nabídky – blokované** — `.../2026-12/inzr-nabidky-blokovane.png` — seznam blokovaných (5 karet) s pruhy (zablokována 12.3.2024, odblokování neschváleno, odesláno ke schválení odblokování 15.03.2024), modaly „Důvod blokace“ + „Zavřít“. Potvrzuje text (až na textové detaily výše).
4. **Nabídky – smazané** — `.../2026-12/inzr-nabidky-smazane.png` — 3 karty smazaných (smazána / smazána adminem / automaticky smazána po blokaci) s „Zbývá 10 dní do definitivního smazání“ a modal „Důvod smazání“. Potvrzuje text.
5. **Nabídky – koncepty** — `.../2026-12/inzr-nabidky-koncepty.png` — 3 koncepty (Obchodní zástupce, Kuchař, Programátor) jen s kontaktní osobou, datem 16.12.2023 a lupou. Potvrzuje text.
6. **Možnosti nabídky – aktivní** — `.../2026-12/inzr-nabidky-moznosti-aktivni.png` — Náhled, Odpovědi (56 neposouzených), Historie nahlášení (2 inzerce / 60 nahlášení), Zablokovat. Potvrzuje text.
7. **Možnosti nabídky – neaktivní** — `.../2026-12/inzr-nabidky-moznosti-neaktivni.png` — stejné, Historie nahlášení zešedlá s oranžovým „Nabídka zatím nemá žádné nahlášení“, Zablokovat. Potvrzuje text.
8. **Možnosti nabídky – koncept** — `.../2026-12/inzr-nabidky-moznosti-koncept.png` — Náhled, Odpovědi, Historie nahlášení, **Odblokovat**. **Rozchází se s textem** (text říká „Koncept: pouze Náhled“).
9. **Možnosti nabídky – blokovaná** — `.../2026-12/inzr-nabidky-moznosti-blokovana.png` — Náhled, Odpovědi, Historie nahlášení, **Obnovit**. **Rozchází se s textem** (text říká Blokovaná → Odblokovat).
10. **Možnosti nabídky – smazaná** — `.../2026-12/inzr-nabidky-moznosti-smazana.png` — Náhled, Odpovědi, Historie nahlášení, Obnovit. Potvrzuje text.
11. **Nabídky – prázdné filtry** — `.../2026-12/inzr-nabidky-filtr-prazdny.png` — modal Filtry (Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku), tlačítko „Zobrazit 135 nabídek“. Potvrzuje text.
12. **Nabídky – vyplněné filtry** — `.../2026-12/inzr-nabidky-filtr-vyplneny.png` — chipy František Pracant ×, KFC ×, BRONZE ×, Plný úvazek ×, tlačítko „Zobrazit 135 nabídek“. Potvrzuje text.
13. **Nabídky – hledání prázdné** — `.../2026-12/inzr-nabidky-hledani-prazdne.png` — modal Hledání s inputem „Název pozice, adresa, lokalita“. Potvrzuje text.
14. **Nabídky – hledání výsledky** — `.../2026-12/inzr-nabidky-hledani-vysledky.png` — výsledky pro „Kocou“: Číšník/Servírka (Aktivní), Obchodní zástupce (Neaktivní), Kuchař (Koncept). Potvrzuje text.

## Rozpory a otevřené otázky
- **Koncept v Možnostech:** text „Koncept: pouze Náhled.“ vs Obr. 8, který ukazuje plné menu včetně „Odblokovat“.
- **Blokovaná v Možnostech:** text „Blokovaná: … Odblokovat.“ vs Obr. 9, který ukazuje „Obnovit“ (a „Odblokovat“ je na Obr. 8 u Konceptu – pravděpodobně záměna labelů/obrazů).
- Text uvádí „Odpovědi (56 neposouzených)“, „Historie nahlášení (2 inzerce / 60 nahlášení)“ jako obecné hodnoty – na všech modalových screenech jsou stejná čísla (mockup).
- Modal „Důvod blokace/smazání“ obsahuje text, který obsahově nesouvisí s důvodem blokace (šablona pro kandidáty) – pravděpodobně placeholder.
- Levá navigace na Obr. 1–5 je „Dashboard, Inzerenti, Inzerce, Editace, Uživatelé“, zatímco u jiných stránek knihy je vidět plná verze (Tikety, Promo kódy, Editace položek, Nastavení) – starší shell screenshotů.
- Počty v tabech a „Zobrazit 135 nabídek“ jsou vzorové.

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → tab **Nabídky** → `Výpis nabídek – Aktivní` (taby Aktivní/Neaktivní/Koncepty s počty, chipy aktivních filtrů, „N nabídek“, Filtry, karty s tarifem/platností/lupou).
- `Výpis nabídek` → klik pruh `Blokované nabídky` → `Blokované nabídky` (karty s pruhem důvodu + časovač 10/60 dní) → klik „Důvod blokace“ → modal `Důvod blokace` → Zavřít.
- `Výpis nabídek` → klik pruh `Smazané nabídky` → `Smazané nabídky` (pruhy smazáno uživatelem/adminem/automaticky) → modal `Důvod smazání`.
- `Výpis nabídek` → **Filtry** → `Dialog Filtry` → výběr Kontaktní osoba/Inzertní profil/Typ inzerce/Typ úvazku → „Zobrazit N nabídek“ → `Výpis nabídek s aktivními filtry` → × odebrat filtr.
- `Výpis nabídek` → lupa v tab stripu → `Hledání` (prázdné) → zadání dotazu → `Hledání – výsledky` (Aktivní/Neaktivní/Koncept) → klik výsledek / Náhled.
- `Karta nabídky` → lupa / `Možnosti → Náhled` → `Náhled nabídky`; `Možnosti → Odpovědi` → Odpovědi; `Možnosti → Historie nahlášení` (jen pokud existuje, jinak hláška „Nabídka zatím nemá žádné nahlášení“).
- Větve `Možnosti`: Aktivní/Neaktivní → `Zablokovat`; Koncept → `Odblokovat` (dle screenshotu); Blokovaná/Smazaná → `Obnovit`.

## Tooling potřeba v Atrium
- Univerzální tab strip s počty a přepínáním stavů + vyhledávací modal.
- Filtrovací dialog s chip polem a počítadlem „Zobrazit N nabídek“ + chip lišta aktivních filtrů s mazáním.
- Karty s barevnými tarifními badge (PLATINUM/GOLD/SILVER/BRONZE), expiry štítkem, počtem neposouzených odpovědí a ikonovým tlačítkem náhledu.
- Stavové pruhy karet (červený/oranžový) s datem, odkazem na důvod a časovačem (10/60 dní, 48 h).
- Kontextové menu „Možnosti“ s ikonami, badge počty a disabled stavy.
- Modaly důvodu blokace/smazání, propojení na knihu Inzerce (detail/odpovědi/historie).
