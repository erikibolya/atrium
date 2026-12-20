# Zrušení účtu

- **ID:** `business/muj-ucet-sUe/zruseni-uctu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/zruseni-uctu
- **Důvěryhodnost:** nízká – stránka obsahuje jen koncept bez screenshotů (0 obrázků) a výslovně „Stav: čeká na podklad“.

## Shrnutí
Záměr funkce zrušení firemního účtu: několikařázové potvrzení (přirovnané k mazání repozitáře na GitHubu) a místo okamžitého smazání „uspaný“ účet, který se do 30 dnů dá obnovit přihlášením admina účtu. Obrazovka/funkce zatím není v zadání dotažená.

## Aktéři a oprávnění
- **Přihlášený uživatel / admin účtu** – spouští zrušení účtu (z textu plyne, že obnovu může udělat „admin účtu“; kdo přesně smí zrušení zahájit, není popsáno).
- **Podúčet** – oprávnění nejasné (text se zmiňuje jen o adminovi účtu u obnovy).
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
Text popisuje jen budoucí chování, žádný screenshot neexistuje:
1. **Několikařázové potvrzení zrušení** – více kroků, kterými uživatel potvrzuje, že opravdu chce účet zrušit (analogie „mazání repozitáře na GitHubu“ – obvykle potvrzení názvem účtu, neověřeno).
2. **Po „smazání“ – uspaný účet**: účet se fyzicky nesmaže, jen se uspí; navenek vypadá jako smazaný.
3. **Přihlášení admina účtu do 30 dnů**: účet se obnoví; po přihlášení nejdřív uživatel uvidí hlášku, že účet je smazaný, a dotaz, jestli ho chce obnovit.
4. **Po 30 dnech** – text neříká, co následuje (trvalé smazání? – nedopsáno).

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře Můj účet → Nastavení účtu → „Zrušení účtu“ → spustí se několikařázové potvrzení (počet kroků a jejich obsah neuveden).
2. Uživatel potvrdí všechny kroky → účet se „usne“ (navenek vypadá jako smazaný; data zůstávají).
3. Varianta do 30 dnů: admin účtu se přihlásí → systém účet obnoví → zobrazí hlášku „účet je smazaný“ s dotazem, zda ho chce obnovit → volba obnovit / neobnovit (reakce na „ne“ není popsána).
4. Varianta po 30 dnech: text neřeší (pravděpodobně definitivní smazání – nedoloženo).

## Formuláře, pole a tabulky
Zatím neurčeno (bez podkladu). Zmíněné prvky: několikařázové potvrzení, hláška „účet je smazaný“ s dotazem na obnovu.

## Pravidla a validace
- Zrušení účtu = několikařázové potvrzení (prevence omylu, stejný princip jako mazání repozitáře na GitHubu).
- Po zrušení se účet nesmaže, pouze uspí; navenek se tváří jako smazaný.
- Obnovovací okno 30 dní; obnovu iniciuje přihlášení admina účtu.
- Po přihlášení do 30 dnů systém nejdřív zobrazí informaci, že účet je smazaný, a nabídne obnovení.
- Nejasné: co se stane s navázanými daty (firmy, inzeráty, odpovědi, předplatné), zda se během 30 dnů dá přihlásit i bez obnovy, zda je obnova jen pro admina nebo pro každého uživatele účtu.

## Navigace a vazby
- Do: Můj účet → Nastavení účtu → Zrušení účtu.
- Ven: (po obnovení) přihlášení na portál s hláškou o smazaném účtu.

## Data a entity
Firemní účet, admin účtu, příznak „smazaný/uspaný“ + timestamp zrušení (30denní obnova), historie potvrzení.

## Obrázky (co na nich skutečně je)
Stránka nemá žádné obrázky (0). Kontaktní list neexistuje.

## Rozpory a otevřené otázky
- „Stav: čeká na podklad“ – celá stránka je jen slovní koncept; chybí obrazovky, kroky několikařázového potvrzení, texty hlášek i tlačítek.
- Není dopsáno, co se stane po uplynutí 30 dnů.
- Není popsáno, co se během uspání stane s daty účtu (zda jsou viditelná pro uchazeče, zda inzeráty zmizí).
- Není popsáno oprávnění: kdo smí účet zrušit (admin vs. každý uživatel vs. podúčet).
- Text „na venek“ je překlep (správně „navenek“).

## Poznámka pro krokovou vizualizaci
Zatím jen kostra: `Nastavení účtu → Zrušení účtu (několikařázové potvrzení – neurčeno)` → `Účet uspaný (navenek smazaný)` → dvě větve podle času: `Přihlášení admina do 30 dnů → hláška „účet je smazaný“ → dotaz na obnovu → Obnovit / Neobnovit` a `Po 30 dnech → (nedefinováno)`.

## Tooling potřeba v Atrium
Podpora pro „čeká na podklad“ (placeholder uzel s otevřenými otázkami); později multi-step confirmation wizard s časovaným obnovovacím oknem (30 dní) a stavem účtu „uspán“.
