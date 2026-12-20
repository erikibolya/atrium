# Inzerce – Možnosti

- **ID:** `admin/inzerce/inzerce-moznosti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-moznosti
- **Důvěryhodnost:** vysoká – 2 čitelné screenshoty modalu (varianta Zablokovat / Odblokovat) přesně odpovídají textu.

## Shrnutí
Menu **Možnosti** se otevírá v Detailu nabídky (tlačítko „••• Možnosti“ v dolní liště). Obsahuje tři položky: **Odpovědi** (s počtem neposouzených odpovědí), **Historie nahlášení** (s počtem inzercí a nahlášení inzerenta) a **Zablokovat** (nebo u zablokované nabídky **Odblokovat**). Odpovědi a Historie nahlášení se otevírají v novém tabu s vybranou nabídkou.

## Aktéři a oprávnění
- Přihlášený admin v Detailu nabídky (Admin → Inzerce → Detail nabídky).
- Může přejít na odpovědi, historii nahlášení a otevřít blokaci/odblokování nabídky. Zablokování je chráněné potvrzovacím procesem (viz `inzerce-zablokovat-nabidku`).

## Obrazovky a stavy
**Modal „Možnosti“ (obr. 1 a 2):** bílá kulatá karta na šedém ztmaveném pozadí. Hlavička: vlevo tučně **Možnosti**, vpravo kulaté teal tlačítko s bílým křížkem (X), pod hlavičkou oddělovací linka. Tělo = 3 řádky oddělené linkou; každý řádek má vlevo ikonu a text, vpravo volitelně štítek s počtem:

**Varianta 1 – nabídka není zablokovaná (obr. 1, „Možnosti – zablokovat“):**
1. Ikona bubliny (chat) + `Odpovědi`; vpravo tmavě purpurový/plum štítek s bílým textem **`56 neposouzených`** (text v dossieru ho nazývá červeným).
2. Ikona megafonu + `Historie nahlášení`; vpravo světle šedý štítek se šedým textem **`2 inzerce / 60 nahlášení`**.
3. Ikona čtverce s mínusem + `Zablokovat` (bez štítku).

**Varianta 2 – nabídka je zablokovaná (obr. 2, „Možnosti – odblokovat“):**
1. `Odpovědi` + štítek `56 neposouzených` – stejné jako varianta 1.
2. `Historie nahlášení` + štítek `2 inzerce / 60 nahlášení` – stejné jako varianta 1.
3. Ikona čtverce s plusem + `Odblokovat` (místo `Zablokovat`, bez štítku).

Ikony jsou tenké tmavé linky (outline), text položek tmavě šedý/černý, řádky vysoké, vzdušné.

## Uživatelský průběh (kroky)
1. Admin v Detailu nabídky klikne na tlačítko **Možnosti** (dole mezi Předchozí a Další) → otevře se modal **Možnosti** (obr. 1 nebo 2 podle stavu nabídky).
2. Klik na **Odpovědi** (štítek `56 neposouzených`) → otevře se stránka Odpovědi v **novém tabu** s vybranou nabídkou (viz `inzerce-odpovedi`), přičemž výchozí stav filtru je neposouzené odpovědi.
3. Klik na **Historie nahlášení** (štítek `2 inzerce / 60 nahlášení`) → otevře se Historie nahlášení v **novém tabu** s vybranou nabídkou (viz `inzerce-historie-nahlaseni`).
4. Klik na **Zablokovat** → otevře se proces blokace nabídky (viz `inzerce-zablokovat-nabidku`); u již zablokované nabídky klik na **Odblokovat** → otevře se odblokování (viz `inzerce-odblokovat-nabidku`).
5. Klik na teal X (nebo mimo) → zavření modalu a návrat na Detail nabídky.

## Formuláře, pole a tabulky
- **Položky menu Možnosti (3 řádky, ikona + label + volitelný badge):**
  - `Odpovědi` — badge `56 neposouzených` (plum/magenta, bílý text) = počet odpovědí čekajících na posouzení.
  - `Historie nahlášení` — badge `2 inzerce / 60 nahlášení` (šedý štítek) = počet nabídek a nahlášení inzerenta.
  - `Zablokovat` (varianta A) / `Odblokovat` (varianta B) — bez badge.
- Žádná formulářová pole v tomto modalu.

## Pravidla a validace
- Počet v badge `Odpovědi` = počet neposouzených odpovědí (čekajících na posouzení); na mocku 56.
- Badge `Historie nahlášení` = `X inzerce / Y nahlášení` inzerenta; na mocku `2 inzerce / 60 nahlášení`.
- Položka blokace je podmíněná stavem nabídky: nezablokovaná → `Zablokovat`, zablokovaná → `Odblokovat`.
- Odpovědi a Historie nahlášení se otevírají v novém tabu (nikoli v modalu) s předvybranou nabídkou.

## Navigace a vazby
- Vstup: `Inzerce – Detail nabídky` tlačítkem `Možnosti`.
- `Odpovědi` → `Inzerce – Odpovědi` (nový tab, vybraná nabídka).
- `Historie nahlášení` → `Inzerce – Historie nahlášení` (nový tab, vybraná nabídka).
- `Zablokovat` → `Inzerce – Zablokovat nabídku`; `Odblokovat` → `Inzerce – Odblokovat nabídku` (stránka není v tomto batchi).
- Zavření X → zpět na `Inzerce – Detail nabídky`.

## Data a entity
- **Nabídka:** stav zablokovaná/nezablokovaná (rozhoduje o položce Zablokovat vs Odblokovat).
- **Odpovědi:** počet neposouzených odpovědí (56).
- **Inzerent / nahlášení:** počet inzercí (2) a počet nahlášení (60).
- **Počty jsou Countery** zobrazené v badge (stejné hodnoty jako na Detailu nabídky – červený štítek `2 inzerce / 60 nahlášení`).

## Obrázky (co na nich skutečně je)
1. **Možnosti – zablokovat** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-moznosti-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-moznosti-01.png – modal „Možnosti“: Odpovědi + plum badge „56 neposouzených“, Historie nahlášení + šedý badge „2 inzerce / 60 nahlášení“, Zablokovat s ikonou mínus; teal X. Potvrzuje text.
2. **Možnosti – odblokovat** – `.../2026-12/inz-moznosti-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-moznosti-02.png – stejný modal, třetí položka `Odblokovat` s ikonou plus. Potvrzuje text (varianta pro zablokovanou nabídku).

## Rozpory a otevřené otázky
- Text popisuje štítek `56 neposouzených` jako **červený**; na screenshotu je tmavě purpurový/plum (mauve). Obsahově jde o stejný prvek.
- Chybí screenshot samotné stránky `Inzerce – Odblokovat nabídku` (je pouze odkazovaná; v batchi není).
- Není vyobrazeno chování při kliknutí na položky (zda se modal zavře před otevřením nového tabu) ani klávesové zkratky.
- Není jasné, zda se počty v badge aktualizují živě, nebo při otevření modalu.

## Poznámka pro kroková vizualizace
- `Inzerce – Detail nabídky` → klik `Možnosti` → `Modal Možnosti (varianta dle stavu nabídky)`.
- `Modal Možnosti` → klik `Odpovědi` → `Inzerce – Odpovědi (nový tab, vybraná nabídka, stav Neposouzené)`.
- `Modal Možnosti` → klik `Historie nahlášení` → `Inzerce – Historie nahlášení (nový tab, vybraná nabídka)`.
- `Modal Možnosti` → klik `Zablokovat` → `Inzerce – Zablokovat nabídku`; klik `Odblokovat` → `Inzerce – Odblokovat nabídku`.
- `Modal Možnosti` → klik X → `Inzerce – Detail nabídky`.

## Tooling potřeba v Atrium
- Komponenta modalu/menu Možnosti s ikonovou lištou a badge štítky (barevné varianty plum pro upozornění, šedý pro informativní počet).
- Stavový přepínač položky Zablokovat/Odblokovat podle příznaku nabídky.
- Vazby na nový tab (externí otevření stránky s předvybranou nabídkou) a na navazující modaly blokace/odblokování.
- Datové countery (neposouzené odpovědi, inzerce/nahlášení inzerenta) konzistentní s detailem nabídky.
