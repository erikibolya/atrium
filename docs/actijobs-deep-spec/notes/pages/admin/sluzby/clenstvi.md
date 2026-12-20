# Členství

- **ID:** `admin/sluzby/clenstvi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/sluzby/page/clenstvi
- **Důvěryhodnost:** střední – explicitní placeholder („Stav: čeká na zadání“), žádný screenshot; jediné konkrétní informace jsou účel správy balíčků členství a orientační tok výpis → editace.

## Shrnutí
Placeholder stránka v knize **Služby** administrace pro správu **balíčků členství**. Dle jedné věty má obsahovat výpis členství a po kliknutí na položku nebo na `Přidat členství` otevřít editaci. Zbytek čeká na zadání.

## Aktéři a oprávnění
- Předpokládaně přihlášený admin v sekci Služby (položka `Služby` v levém menu). Konkrétní role/oprávnění neuvedeny.

## Obrazovky a stavy
- **Výpis členství** (zmíněn v textu, bez screenshotu): seznam balíčků členství; měl by obsahovat tlačítko `Přidat členství`.
- **Editace členství** (zmíněna v textu, bez screenshotu): otevře se po kliknutí na položku výpisu nebo na `Přidat členství`.
- Žádné layoutové, barevné ani komponentové detaily nejsou doloženy (žádné obrázky).

## Uživatelský průběh (kroky)
Dle textu (bez doložených obrazovek):
1. Admin otevře `Služby → Členství` → zobrazí se výpis členství.
2. Klik na položku členství → otevře se editace daného členství (obsah formuláře nedoložen).
3. Klik na `Přidat členství` → otevře se editace pro nové členství (nedoloženo).
- Větve, validace, potvrzení a výsledkové stavy nejsou zadány.

## Formuláře, pole a tabulky
- Nedoloženo. Znám pouze název akce/tlačítka `Přidat členství` a obecný pojem „balíček členství“.

## Pravidla a validace
- Žádná pravidla nejsou uvedena (`Stav: čeká na zadání`).

## Navigace a vazby
- Vstup: kniha `Služby` → stránka `Členství` (v admin menu položka `Služby`).
- Související stránky ve stejné knize: `ActiBony`, `Typy inzercí`, `Ceníky`, `Inzerce` (všechny placeholder).
- Otevřené body (`otevrene-body-k-doplneni`) zmiňují u Služeb: „založena kniha se stránkami Členství, ActiBony, Typy inzercí, Ceníky a Inzerce; obsah čeká na zadání“.
- Pozn.: v otevřených bodech u sekce Inzerenti je samostatná položka „Členství – chybí podklad 02. - Detail - Členství; stránka je zatím placeholder“ – může jít o detail členství inzerenta, nikoli tento modul; vztah není vysvětlen.

## Data a entity
- **Členství / balíček členství**: název, popis, parametry – konkrétní atributy nejsou zadány (pravděpodobně souvisí s ActiBony/Ceníky, ale není doloženo).

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- Chybí veškeré obrazovky, pole, pravidla i vztah k ActiBonům a Ceníkům.
- Nejasné, zda „Členství – chybí podklad 02. - Detail - Členství“ v otevřených bodech patří k tomuto modulu Služby, nebo k detailu inzerenta.

## Poznámka pro kroková vizualizace
- `Admin – levé menu Služby` → `Služby – Členství (výpis, placeholder)`.
- `Členství – výpis` → klik položka → `Editace členství (nedoloženo)`.
- `Členství – výpis` → klik `Přidat členství` → `Editace nového členství (nedoloženo)`.

## Tooling potřeba v Atrium
- Zobrazení placeholder stránek se stavem „čeká na zadání“ a explicitním seznamem budoucích akcí (`Přidat členství`, editace) bez fabulace UI.
- Vazba na knihu Služby (sourozenci ActiBony, Typy inzercí, Ceníky, Inzerce).
