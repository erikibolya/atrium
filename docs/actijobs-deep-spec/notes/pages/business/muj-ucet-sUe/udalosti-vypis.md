# Události – Výpis

- **ID:** `business/muj-ucet-sUe/udalosti-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-vypis
- **Důvěryhodnost:** vysoká – stránka má jediný plnohodnotný screenshot celé stránky (`udalosti-vypis.png`), který přesně odpovídá textu (6 řádků událostí, stavové štítky, stránkování, hlavička i patička). Drobné nejasnosti jen v překrývání stavů (Schváleno+Wyřízeno vs. samostatné Vyřízeno).

## Shrnutí
Výpis událostí firemního účtu – přehled všech událostí (žádostí o schválení/ověření/odblokování) s názvem, datem a stavovými štítky; kliknutím na událost se otevře její detail. Stránka je v Business sekci (`ActiJobs – Účet – Události`), používá kartový seznam na světle šedém pozadí, stránkování `1 / 892` a patičku s veřejnými odkazy a logem ActiUnit.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička `ActiJobs Business` vlevo, vpravo zvonek s červeným badge `26` a box s uživatelem `frantisek.novak` + hamburger menu.
- Vidí všechny události svého firemního účtu.
- Nepřihlášený uživatel nemá k výpisu přístup (je za přihlášením); patička obsahuje veřejné odkazy `Pro firmy` (aktivní teal), `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.

## Obrazovky a stavy
1. **Výpis událostí (naplněný)** (obr. 1 `udalosti-vypis.png`).
   - Hlavička: logo `ActiJobs Business` (vlevo), vpravo zvonek s badge `26`, box s uživatelem `frantisek.novak` a hamburger menu.
   - Breadcrumb: `ActiJobs - Účet - Události` (teal odkazy, aktuální „Události“ černě).
   - Bílá karta se 6 řádky oddělenými tenkou linkou; každý řádek vlevo teal tučný název události, pod ním šedé datum (`Před 3 hodinami` nebo datum `DD.MM.RRRR`); vpravo stavové štítky:
     1. `Odblokování nabídky` – `Před 3 hodinami` – modrý štítek `Vyřizuje se` (ikona hodin).
     2. `Schválení loga` – `25.04.2025` – zelený štítek `Schváleno` (fajfka) + šedý štítek `Vyřízeno` (fajfka v kruhu).
     3. `Schválení názvu inzertního profilu` – `23.04.2025` – červený štítek `Zamítnuto` (křížek) + šedý `Vyřízeno`.
     4. `Schválení fakturačních údajů` – `22.04.2025` – modrý štítek `Vyřizuje se`.
     5. `Ověření identity firmy` – `20.04.2025` – `Schváleno` + `Vyřízeno`.
     6. `Převzetí již zaregistrované firmy` – `18.04.2025` – `Schváleno` + `Vyřízeno`.
   - Stránkování: čtvercové bílé tlačítko `<` (neaktivní), text `1 / 892` teal, čtvercové teal tlačítko `>` (aktivní).
   - Prázdná světle šedá plocha pod kartou, dole patička: aktivní pilulka `Pro firmy` (teal), `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; pod tím `Copyright © 2015 ActiUnit s.r.o.` a logo `ActiUnit`.
2. **Stavové štítky** (na témže obrázku):
   - Modrý `Vyřizuje se` = přijatá, čeká na vyřízení.
   - Zelený `Schváleno` = kladně vyřízená.
   - Červený `Zamítnuto` = zamítnutá.
   - Šedý `Vyřízeno` = uzavřená (zobrazuje se jako druhý štítek vedle Schváleno/Zamítnuto).
3. **Otevřený detail** – klik na řádek → detail události (viz samostatné stránky: Odblokování nabídky, Ověření identity firmy, Převzetí již zaregistrované firmy, Schválení fakturačních údajů, Schválení loga, Schválení názvu inzertního profilu).

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře `Účet → Události` → zobrazí se výpis událostí (nejnovější první: „Před 3 hodinami“ na začátku) s názvem, datem a stavovými štítky.
2. Klik na řádek události → otevře se `Detail události` (příslušný typ) → zpět přes breadcrumb `Události` nebo odkaz `Události – Výpis`.
3. Stránkování: klik `>` → další stránka (v mockupu `1 / 892`); `<` je na první stránce neaktivní.
4. Klik na zvonek → notifikace (mimo rozsah stránky); klik na uživatele/hamburger → menu účtu (mimo rozsah).
5. Patička: odkazy na veřejné stránky / přihlášení / registraci / vložení nabídky.
- Prázdný stav výpisu není na stránce popsán ani vyobrazen.

## Formuláře, pole a tabulky
- Seznam (karta) řádků událostí, každý řádek: `název události` (teal, tučně), `datum události` (šedě; relativní „Před 3 hodinami“ nebo `DD.MM.RRRR`), `stavové štítky` vpravo (jeden nebo dva).
- Stránkování: `<` `1 / 892` `>`.
- Bez filtrů/hledání (na stránce není popsáno).

## Pravidla a validace
- Výpis zobrazuje všechny události účtu firmy, řazené od nejnovějších (první řádek „Před 3 hodinami“).
- Stavy: `Vyřizuje se` (přijatá, čeká na vyřízení), `Schváleno` (kladně vyřízená), `Zamítnuto` (zamítnutá), `Vyřízeno` (uzavřená).
- Typy událostí (6): `Odblokování nabídky`, `Ověření identity firmy`, `Převzetí již zaregistrované firmy`, `Schválení fakturačních údajů`, `Schválení loga`, `Schválení názvu inzertního profilu`.
- Kliknutím na událost se otevře detail události.
- Na screenshotu jsou nevyřízené řádky jen s jedním štítkem (`Vyřizuje se`), vyřízené se dvěma (`Schváleno`/`Zamítnuto` + `Vyřízeno`).

## Navigace a vazby
- Breadcrumb `ActiJobs - Účet - Události`.
- Odkazy: na 6 detailů typů událostí (viz `Obrázky` stránek), `Můj účet – Rozcestník`, kapitola `Události – přehled`.
- Hlavička: zvonek (badge 26), uživatelský box `frantisek.novak` + hamburger.
- Patička: `Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`, `ActiUnit`.

## Data a entity
- Událost (typ, název, datum/relativní čas, stav – jeden či dva štítky), účet firmy (uživatel `frantisek.novak`), stránkování (celkem 892 stran v mockupu).

## Obrázky (co na nich skutečně je)
1. **Výpis událostí** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-vypis.png – celá stránka: hlavička ActiJobs Business + zvonek badge 26 + uživatel frantisek.novak, breadcrumb `ActiJobs - Účet - Události`, karta se 6 událostmi (Odblokování nabídky – Před 3 hodinami – Vyřizuje se; Schválení loga – 25.04.2025 – Schváleno+Vyřízeno; Schválení názvu inzertního profilu – 23.04.2025 – Zamítnuto+Vyřízeno; Schválení fakturačních údajů – 22.04.2025 – Vyřizuje se; Ověření identity firmy – 20.04.2025 – Schváleno+Vyřízeno; Převzetí již zaregistrované firmy – 18.04.2025 – Schváleno+Vyřízeno), stránkování `1 / 892`, patička s `Pro firmy` (teal) a Copyright © 2015 ActiUnit s.r.o. + logo ActiUnit. Potvrzuje text.

## Rozpory a otevřené otázky
- Text uvádí stav `Vyřízeno` jako samostatný stav („událost je uzavřená“), ale na screenshotu je `Vyřízeno` vždy jako druhý štítek vedle `Schváleno`/`Zamítnuto`, nikdy samostatně – není jasné, zda existuje událost jen ve stavu `Vyřízeno`.
- Relativní čas `Před 3 hodinami` vs. absolutní data `DD.MM.RRRR` – není popsáno pravidlo přepnutí formátu.
- Není popsán prázdný stav výpisu ani chování při 0 událostech.
- Není popsáno řazení (odhad: nejnovější první) ani možnost filtrovat podle typu/stavu.
- Chybí vysvětlení badge `26` u zvonku (počet neupozornění? notifikací?).
- Mockup: stránkování `1 / 892` je zřejmě převzaté z knihy Nabídky (stejné číslo 892 jako u výpisu nabídek).

## Poznámka pro krokovou vizualizaci
- Uzel `Účet → Události` → `Výpis událostí (6 řádků, stavové štítky, stránkování 1/892)`.
- Z řádků hrany na detaily: `Odblokování nabídky` → `Detail Odblokování nabídky`, `Schválení loga` → `Detail Schválení loga`, `Schválení názvu inzertního profilu` → `Detail Schválení názvu…`, `Schválení fakturačních údajů` → `Detail Schválení fakturačních údajů`, `Ověření identity firmy` → `Detail Ověření identity firmy`, `Převzetí již zaregistrované firmy` → `Detail Převzetí…`.
- Hrana `>` → `Stránka 2 / 892` (další stránka); `<` na str. 1 disabled.
- Hrana `Zvonek` → `Notifikace`; `Uživatel / hamburger` → `Menu účtu`; patička → veřejné stránky.

## Tooling potřeba v Atrium
- Seznamová stránka s řádkovými kartami (název + datum + stavové štítky), knihovna stavových štítků (modrý/zelený/červený/šedý s ikonami hodiny/fajfka/křížek/fajfka v kruhu), stránkování, hlavička s notifikačním badge a uživatelským menu, patička; routování na 6 typů detailů událostí.
