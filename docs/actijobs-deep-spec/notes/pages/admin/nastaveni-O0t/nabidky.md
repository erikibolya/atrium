# Nabídky

- **ID:** `admin/nastaveni-O0t/nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/nabidky
- **Důvěryhodnost:** střední – jde o explicitní placeholder („Stav: čeká na zadání“), žádný screenshot ani popis obrazovky; jisté je jen téma číselníku a jeho zařazení pod Datové zdroje.

## Shrnutí
Zatím nerozpracovaná stránka pro číselník **Nabídky** v administraci (Nastavení → Datové zdroje). Text pouze vyjmenovává, čeho se má číselník týkat: smluvní vztahy, praxe, směnnost, vhodné i pro, vzdělání, jazyky, řidičská oprávnění a benefity. Funkcionalita čeká na zadání.

## Aktéři a oprávnění
- Předpokládaně přihlášený admin v sekci Nastavení (stejně jako ostatní číselníky Datových zdrojů); konkrétní oprávnění nejsou uvedena.

## Obrazovky a stavy
- Žádné screenshoty ani popis UI.
- Dle textu jde o stránku v knize Nastavení, související s kapitolou/stránkou `Nastavení – Datové zdroje`; pravděpodobně číselník jako Obory činností/Právní formy, ale layout ani stavy nejsou doloženy.

## Uživatelský průběh (kroky)
- Není doložen. Stránka je v dokumentaci označená jako `Stav: čeká na zadání` – uživatelský tok (výpis, přidání, úprava, smazání) zatím není definovaný.

## Formuláře, pole a tabulky
- Nedoloženo. Text pouze vyjmenovává oblasti/atributy, které by měly být předmětem číselníku: **smluvní vztahy, praxe, směnnost, vhodné i pro, vzdělání, jazyky, řidičská oprávnění, benefity**.

## Pravidla a validace
- Žádná pravidla nejsou definována (`Stav: čeká na zadání`).

## Navigace a vazby
- Související: `Nastavení – Datové zdroje` (https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/chapter/datove-zdroje).
- Dle otevřených bodů (`otevrene-body-k-doplneni`) je v kapitole Datové zdroje založená stránka **Nabídky** s obsahem „čeká na zadání“; uvádí se také, že v knize Nastavení existuje stránka `Nabídky` v kapitole Datové zdroje.

## Data a entity
- **Nabídka (číselník Nabídky)** – budoucí atributy dle textu: smluvní vztahy, praxe, směnnost, vhodné i pro, vzdělání, jazyky, řidičská oprávnění, benefity (patrně hodnoty číselníků pro nabídky práce; přesná struktura není zadána).

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- Zcela chybí zadání, obrazovky, pravidla, vazby na konkrétní pole nabídky v Business/Admin.
- Text je zplácaný bez mezer (`benefity.Stav: čeká na zadání.Souvisí: …`) – jen důkaz raného placeholderu.
- Není jasné, zda jde o jeden číselník „Nabídky“, nebo o sadu číselníků pro vlastnosti nabídek (podobně jako Profese/Seznamy).

## Poznámka pro kroková vizualizace
- `Rozcestník Datové zdroje` → karta `Nabídky` → `Nabídky – placeholder (čeká na zadání)`.
- Žádné další uzly nelze z této stránky odvodit.

## Tooling potřeba v Atrium
- Možnost vést v Brief workspace stav „čeká na zadání / placeholder“ s odkazem na související stránku a seznamem očekávaných oblastí, obviously bez vymyšleného UI.
