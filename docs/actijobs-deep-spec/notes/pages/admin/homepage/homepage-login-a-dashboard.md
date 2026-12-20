# Homepage – login a dashboard

- **ID:** `admin/homepage/homepage-login-a-dashboard`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/homepage/page/homepage-login-a-dashboard
- **Důvěryhodnost:** nízká – stránka obsahuje jen 2 věty zadání, žádný screenshot, dashboard je výslovně „čeká na podklad (dashboard)“ a jeho obsah je „zatím na tobě“.

## Shrnutí
Zakládající stránka Admin portálu: homepage Admin portálu obsahuje přihlašovací obrazovku (login) bez možnosti samoobslužné registrace. Po přihlášení uživatel přistane na dashboardu s KPI, souhrny a moduly. Konkrétní obsah dashboardu není v dokumentaci určen.

## Aktéři a oprávnění
- **Admin portál – interní uživatelé** (řešitelé/admini): přihlašují se na homepage; účet jim musí být založen zevnitř systému.
- **Registrace:** není dostupná – na homepage není odkaz/forma pro registraci; účty vznikají pouze vytvořením zevnitř systému (kdo je zakládá a jak, stránka neuvádí).
- **Veřejnost / uchazeč / firma:** na této stránce nemají přístup (Admin portál je oddělený od Public/Business).

## Obrazovky a stavy
1. **Login obrazovka (Admin homepage, nepřihlášený)** – jediný popsaný stav: obsahuje přihlášení; bez registrace. Žádné screenshoty, pole ani vizuální detaily nejsou doloženy.
2. **Dashboard (Admin, přihlášený)** – po přihlášení; má obsahovat „různé KPI, souhrny, moduly atp.“; návrh obsahu není uzavřen (stav: čeká na podklad). Žádné screenshoty.

## Uživatelský průběh (kroky)
1. Nepřihlášený interní uživatel otevře Admin homepage → zobrazí se login (bez registrace) → zadá přihlašovací údaje → po úspěšném přihlášení je přesměrován na dashboard.
2. Na dashboardu vidí KPI, souhrny a moduly (konkrétní nejsou specifikovány).
3. Větev „nemám účet“: registrace není možná z UI; účet musí být vytvořen zevnitř systému (mimo tuto obrazovku).
4. Chybové stavy přihlášení (špatné heslo, uzamčení, zapomenuté heslo) nejsou v podkladech popsány.

## Formuláře, pole a tabulky
- Login formulář: pole nejsou v podkladu specifikována (lze předpokládat e-mail/heslo, ale není doloženo).
- Dashboard: tabulky/KPI karty/moduly nejsou specifikovány.

## Pravidla a validace
- Na homepage **není možnost registrace**; účty vznikají pouze zevnitř systému.
- Po přihlášení vždy následuje dashboard.
- Další pravidla ani validace nejsou uvedeny.

## Navigace a vazby
- Login → Dashboard (Admin).
- Odtud (dle ostatních stránek knihy Tikety) vede levé menu Admin portálu na Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Editace položek, Nastavení; to ale tato stránka explicitně neuvádí.
- „Stav: čeká na podklad (dashboard)“ – dashboard je odložené pokračování.

## Data a entity
- Uživatel Admin portálu (účet vytvořený interně), přihlašovací session.
- Dashboardové KPI/souhrny/moduly – entity blíže neurčené.

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky (0 obrázků, contact sheet neexistuje).

## Rozpory a otevřené otázky
- Zcela chybí screenshot loginu i dashboardu.
- Není známo, jaká pole login obsahuje, jak se řeší zapomenuté heslo, jaké jsou role Admin portálu ani kdo zakládá účty.
- Obsah dashboardu (KPI, souhrny, moduly) je otevřený úkol („návrh obsahu dashboardu je zatím na tobě“).
- Není jasné, zda login je společný pro všechny interní role, ani zda existuje 2FA.

## Poznámka pro krokovou vizualizaci
- Uzel `Admin login (nepřihlášený)` → hrana „Zadat přihlašovací údaje“ → `Admin dashboard`.
- Poznámka na uzlu loginu: „bez registrace – účet jen zevnitř systému“.
- Z dashboardu lze dále větvit na `Tikety – Výpis tiketů`, `Firmy`, `Inzerce` apod. (na základě navigace z ostatních admin stránek, ne této stránky).

## Tooling potřeba v Atrium
- Možnost modelovat „placeholder/čeká na podklad“ obrazovku (login + TODO dashboard) bez vymyšlených KPI.
- Obecná admin navigační kostra (topbar + levé menu) jako sdílený layout pro Admin portál.
