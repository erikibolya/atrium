# Zrušení účtu

- **ID:** `public/muj-ucet-oX5/zruseni-uctu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zruseni-uctu
- **Důvěryhodnost:** nízká — text popisuje zajímavé pravidlo „uspání“ a 30denní obnovu, ale stránka nemá žádný screenshot, obsahuje „!!DOPLNIT!!“ a podoba potvrzovacích kroků není doložena.

## Shrnutí
Stránka na zrušení účtu s několikafázovým potvrzením (přirovnáno k mazání repozitáře na GitHubu). Po „smazání“ se účet fyzicky nesmaže, pouze se uspí (na venek vypadá jako smazaný); pokud se do 30 dnů přihlásí admin účtu, účet se obnoví.

## Aktéři a oprávnění
- Přihlášený uživatel („admin účtu“ / hlavní účet) — může zrušit účet a do 30 dnů ho přihlášením obnovit.
- Podúčty — text výslovně neřeší; „admin účtu“ naznačuje, že obnovu/vlastnictví řeší hlavní účet.
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
- **Stránka zrušení účtu** — popsána jen textově; bez screenshotu (layout, labely, tlačítka neznámé).
- **Několifázové potvrzení** — existence více kroků potvrzení (analogie mazání repozitáře na GitHubu), ale jejich podoba a počet nejsou doloženy („!!DOPLNIT!!“).
- **Stav „účet uspán / smazaný“** — navenek se tváří jako smazaný; uživatel po přihlášení nejdřív uvidí hlášku, že účet je smazaný, a dotaz, jestli ho chce obnovit.
- **Stav po 30 dnech** — obnova už není možná (účet zůstává uspaný/smazaný; přesný další osud neuveden).

## Uživatelský průběh (kroky)
1. Uživatel v „Nastavení účtu“ klikne na „Zrušení účtu“ → systém zobrazí stránku zrušení účtu.
2. Uživatel projde několikafázovým potvrzením, že účet opravdu chce zrušit → (jednotlivé kroky neznámé) → účet se „smaže“.
3. Systém účet nesmaže, pouze ho uspí → na venek se jeví jako smazaný.
4. Pokud se do 30 dnů přihlásí admin účtu → systém účet obnoví; po přihlášení nejdřív zobrazí hlášku, že účet je smazaný, a zeptá se, jestli ho chce obnovit.
5. Pokud se admin do 30 dnů nepřihlásí → účet zůstává uspaný (další osud není popsán).

## Formuláře, pole a tabulky
- Neznámé — chybí screenshot; text jen říká „několikafázové potvrzení“ (pravděpodobně opisování potvrzení / checkboxy / tlačítka, ale to není doloženo).

## Pravidla a validace
- Akce zrušení účtu je chráněná několika fázemi potvrzení.
- Účet se nemaže, ale uspí (soft-delete; navenek vypadá jako smazaný).
- Obnovovací okno: 30 dnů; obnovu spustí přihlášení admina účtu.
- Po přihlášení v tomto okně se zobrazí hláška „účet je smazaný“ + volba obnovit.
- Oprávnění: obnovu může vyvolat jen „admin účtu“ (hlavní účet).

## Navigace a vazby
- Vstup z „Nastavení účtu“ (`.../page/rozcestnik-E4a`) řádkem „Zrušení účtu“.
- Po zrušení pravděpodobně odhlášení / přihlašovací obrazovka (text neuvádí).
- Vazba na login flow (hláška po přihlášení uspaného účtu).

## Data a entity
- Uživatelský účet (admin účtu / podúčty): stav `aktivní` / `uspaný (smazaný)`, datum zrušení (pro 30denní lhůtu), vazba na admina účtu; potvrzovací stav několika fází.

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky. Vzhled potvrzovacích kroků ani hlášky při přihlášení nejsou doloženy.

## Rozpory a otevřené otázky
- Zcela chybí screenshot a podoba jednotlivých potvrzovacích kroků (explicitní „!!DOPLNIT!!“).
- Pojem „admin účtu“ není definován (hlavní uživatel? firemní admin? vlastník podúčtu?).
- Není jasné, co se stane po 30 dnech (definitivní výmaz? anonymizace?) ani jaké jsou dopady na přihlášení, e-maily a data.
- Chybí přesné texty hlášek a tlačítek.

## Poznámka pro krokovou vizualizaci
- Uzly: `Nastavení účtu` → `Zrušení účtu` → `Fáze potvrzení 1..n` → `Účet uspán (vypadá jako smazaný)`.
- Větev obnova: `Přihlášení admina účtu (≤30 dnů)` → `Hláška „účet je smazaný“ + nabídka obnovit` → `Obnovit účet` / `Nechat smazaný`.
- Časová hrana: `Po 30 dnech` → `Obnova není možná`.

## Tooling potřeba v Atrium
- Vícekrokový potvrzovací dialog (destruktivní flow), soft-delete stav entity s časovačem 30 dnů, speciální login stav s hláškou a volbou obnovit; v modelu označit jako „neúplné zadání“.
