# Výpis inzerentů (upgrade)

- **ID:** `public/nabidky/vypis-inzerentu-upgrade`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis-inzerentu-upgrade
- **Důvěryhodnost:** nízká – žádné screenshoty (0 obrázků), text je jen záměr/placeholder s `!!DOPLNIT!!`; výslovně nejde o dokumentaci současného stavu a současný výpis inzerentů v podkladech chybí.

## Shrnutí
Stránka popisuje **plánovaný upgrade** výpisu inzerentů – nové řešení seznamu zaměstnavatelů (karty inzerentů, filtry, řazení, stránkování). Nejde o popis existující obrazovky; zadání i obrazový podklad nového výpisu chybí (`!!DOPLNIT!!`). Aktuální výpis inzerentů není v podkladech zpracovaný.

## Aktéři a oprávnění
- Text neuvádí; cílově jde o veřejnou/uchazečskou část aplikace (výpis zaměstnavatelů), ale konkrétní role a oprávnění nejsou specifikovány.

## Obrazovky a stavy
- Žádné screenshoty ani popis layoutu.
- Jediné, co je v textu: budoucí obrazovka má být „nové řešení seznamu zaměstnavatelů (karty inzerentů, filtry, řazení, stránkování)“.
- Žádný stav (prázdný, načítání, chyba) není popsán.

## Uživatelský průběh (kroky)
- Není k dispozici. Z textu lze odvodit jen budoucí tok `Výpis inzerentů → filtrování/řazení → stránkování → karta inzerenta → Detail inzerenta`, ale nejde o dokumentovaný průběh.

## Formuláře, pole a tabulky
- Neuvedeno. Zmíněny jsou jen plánované prvky: karty inzerentů, filtry, řazení, stránkování – bez konkrétních polí, labelů nebo sloupců.

## Pravidla a validace
- Žádná pravidla nejsou specifikována.

## Navigace a vazby
- Související stránky v BookStacku: `Detail inzerenta` (`/books/nabidky/page/detail-inzerenta`) a `Výpis nabídek` (`/books/nabidky/page/vypis`) – obě uvedené v sekci Související.

## Data a entity
- Pouze obecně: zaměstnavatel/inzerent (karta inzerenta). Bez atributů.

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky (0 obrázků, contact sheet není).

## Rozpory a otevřené otázky
- Explicitní `!!DOPLNIT!! Chybí zadání i obrazový podklad nového výpisu.`
- Není popsán současný stav výpisu inzerentů – nelze modelovat ani starou, ani novou obrazovku.
- Neznámé jsou filtry, řazení, stránkování, podoba karty inzerenta, prázdné/chybové stavy.
- Odkaz „Výpis nabídek“ v sekci Související směřuje na `/books/nabidky/page/vypis` (výpis nabídek, ne inzerentů) – může jít o nesouvisející odkaz.

## Poznámka pro kroková vizualizace
- Zatím nelze nakreslit konkrétní flow; jediný budoucí uzel je `Výpis inzerentů (upgrade) – karty inzerentů, filtry, řazení, stránkování` s hranou na `Detail inzerenta`. Doporučeno označit jako „dosud nespecifikováno / chybí podklad“.

## Tooling potřeba v Atrium
- Placeholder/flagged stránka pro nespecifikovanou funkci (stav „chybí zadání a obrazový podklad“), později model katalogu inzerentů s kartami, filtry, řazením a stránkováním.
