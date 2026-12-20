# Proces blokace

- **ID:** `business/nabidky-4To/proces-blokace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/proces-blokace
- **Důvěryhodnost:** střední — pravidla jsou detailní v textu zadání, ale stránka má vnitřní rozpor (zda lze blokovanou nabídku upravovat) a screenshoty jsou jen dva (panel + výpis blokovaných, shodné s jinými stránkami).

## Shrnutí
Vysvětluje, co znamená blokace nabídky (administrátorem) – nabídka je pozastavená, do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat. Určuje, kde se blokace projeví (panel nad výpisem, výpis blokovaných), co může uživatel v Možnostech a jaké jsou lhůty: 10 dní na nápravu, prodloužení inzerce o dobu blokace, po 10 dnech automatická deaktivace, 30 dní na vyřešení, jinak nevratné smazání (soft delete) + flag systém pro podobné nabídky.

## Aktéři a oprávnění
- Inzerent / uživatel business účtu – vidí blokaci, může (s právem odblokovat) požádat o odblokování; bez práva položku „Odblokovat nabídku“ nevidí.
- Administrátor – blokuje nabídku, vidí soft-deleted nabídky v Adminu, dostává podnět z flag systému.
- Flag systém – poloautomatizovaný: když chce inzerent vytvořit identickou/velmi podobnou nabídku, systém ji označí a informuje admina.

## Obrazovky a stavy
1. **Panel blokovaných nad výpisem** (obr. 1, `pg-vypis-blokace.png` – stejný screenshot jako qc0pg-vypis-blokace.png)
   - Oranžový panel s počtem blokovaných nabídek a odkazem na jejich seznam; zobrazuje se nad výpisem nabídek.
2. **Výpis blokovaných nabídek** (obr. 2, `pg-blokovane-vypis.png`)
   - Karty blokovaných nabídek s důvodem blokace (červený panel „Nabídka byla zablokována 12.3.2024“ / „Odblokování nabídky nebylo schváleno…“) nebo stavem „odeslána ke schválení“ (oranžový panel) a s akcemi dostupnými v tomto stavu.
3. **Možnosti blokované nabídky** (bez samostatného obrázku na této stránce; odkaz na Možnosti podle stavu / Odblokování):
   - s právem odblokovat: „Odblokovat nabídku“, „Náhled“, „Upravit“, „Odpovědi“ dostupné; „Zvýhodnit“, „Kopírovat“, „Ukončit“ nedostupné.
   - bez práva: „Odblokovat nabídku“ chybí; dle screenshotů na stránce Možnosti je „Upravit“ nedostupné, „Náhled“ a „Odpovědi“ dostupné.

## Uživatelský průběh (kroky)
1. Admin zablokuje nabídku → nabídka se pozastaví.
2. Uživatel na výpisu nabídek vidí oranžový panel „Blokované nabídky“ s počtem a odkazem → klik → Výpis blokovaných.
3. Na Výpisu blokovaných vidí důvod blokace a co dělat; může otevřít odblokování (má-li právo) nebo upravit nabídku.
4. Uživatel provede nápravu a požádá o odblokování (proces na stránce Odblokování nabídky; tiket v Adminu).
5. Pokud stihne nápravu do 10 dnů → inzerce se znovu spustí a prodlouží se o dobu blokace.
6. Po 10 dnech bez nápravy → inzerce se automaticky zneaktivní; nabídku nelze inzerovat, dokud se problém nevyřeší.
7. Inzerent má 30 dní na vyřešení blokace → jinak nevratné smazání (soft delete): v UI business účtu skrytá, v Adminu viditelná; data se použijí pro flag systém podobných nabídek.

## Formuláře, pole a tabulky
- Žádné formuláře na této stránce (procesní dokument).
- Panel blokovaných (počet + odkaz), výpis blokovaných karet (důvod, lhůta), Možnosti (akce dostupné/nedostupné).

## Pravidla a validace
- Blokace = pozastavení nabídky; do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat (úvodní text).
- Blokovaná nabídka má dobu 10 dní; při včasné nápravě se inzerce znovu spustí a prodlouží o dobu blokace.
- Po 10 dnech se inzerce automaticky zneaktivní a nabídka nejde inzerovat, dokud se problém nevyřeší.
- Inzerent má 30 dní na vyřešení blokace, jinak nevratné smazání (soft delete – skryté v business UI, viditelné v Adminu).
- Data smazané nabídky se použijí pro poloautomatizovaný flag systém (identická/velmi podobná nová nabídka → označení a informace adminovi).
- V Možnostech: Náhled, Upravit, Odpovědi zůstávají dostupné (dle textu); Zvýhodnit, Kopírovat, Ukončit nedostupné; uživatel s právem vidí „Odblokovat nabídku“.

## Navigace a vazby
- Odkazy: Odblokování nabídky, Možnosti podle stavu, Výpis blokovaných.
- Screenshoty odkazují na výpis nabídek a výpis blokovaných.

## Data a entity
- Nabídka – blokace (důvod, datum), lhůty (10 dní náprava, 30 dní řešení), soft-delete příznak, data pro flag systém; tiket v Adminu; oprávnění uživatele požádat o odblokování; prodloužení inzerce o dobu blokace.

## Obrázky (co na nich skutečně je)
1. **Výpis – panel blokovaných nabídek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-vypis-blokace.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-vypis-blokace.png – oranžový panel „Blokované nabídky / Máte k řešení 1 nabídku“ nad výpisem s aktivní záložkou Aktivní. Potvrzuje text.
2. **Výpis blokovaných nabídek** – `.../pg-blokovane-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-blokovane-vypis.png – karty blokovaných nabídek s červenými/oranžovými panely důvodů a lhůt (10/30 dní, 48 h). Potvrzuje text.

## Rozpory a otevřené otázky
- **Vnitřní rozpor:** úvod říká „do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat“, ale sekce „Co může uživatel“ tvrdí „Náhled, Upravit a Odpovědi zůstávají dostupné“ a screenshot Možností (stránka Možnosti podle stavu) má u blokované bez práva „Upravit“ zešedlé a u s právem aktivní. Je třeba sjednotit, zda je „Upravit“ dostupné (a pro koho).
- Stránka neobsahuje vlastní screenshot Možností blokované nabídky – odkazuje na jiné stránky.
- Není popsáno, kdo a jak blokaci zadává v Adminu, ani detail „důvody a řešení blokace“ (odkaz „nalezneta zde“).
- Není specifikováno, jak přesně funguje flag systém podobných nabídek (UI, notifikace).
- Chybí popis prodloužení inzerce o dobu blokace (jak se projeví v datech Platnost).

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Admin zablokuje nabídku → Stav: Blokovaná`.
- `Výpis nabídek – oranžový panel → Výpis blokovaných → karta s důvodem/lhůtou`.
- `Blokovaná → (0–10 dní) náprava + žádost o odblokování → schválení → obnovení inzerce + prodloužení o dobu blokace`.
- `Po 10 dnech bez nápravy → Neaktivní (nelze inzerovat)`.
- `Po 30 dnech nevyřešeno → Soft delete (skryté v business UI, viditelné v Adminu) → flag systém podobných nabídek`.
- `Možnosti (s právem): Odblokovat nabídku | Náhled | Upravit | Odpovědi; disabled Zvýhodnit/Kopírovat/Ukončit`.
- `Možnosti (bez práva): bez Odblokovat nabídku; disabled Zvýhodnit/Kopírovat/Ukončit (+ dle screenshotu Upravit)`.

## Tooling potřeba v Atrium
Model časovaných stavů (blokace, 10denní okno, 30denní okno, soft delete), background joby/mock časovače, viditelnost soft-deleted jen pro admin roli, flagovací pravidlo podobnosti nabídek, panel s počtem blokovaných, oprávnění k odblokování, historie blokací a tiketů.

