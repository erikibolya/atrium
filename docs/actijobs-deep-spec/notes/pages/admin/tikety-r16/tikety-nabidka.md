# Tikety – Nabídka

- **ID:** `admin/tikety-r16/tikety-nabidka`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nabidka
- **Důvěryhodnost:** vysoká – text odpovídá screenshotu detailu nabídky (Amrest/KFC ukázka); screenshot je bohatší (obsahuje konkrétní hodnoty a boxy).

## Shrnutí
Detail pracovní nabídky (inzerátu) v Admin portálu, otevíraný z tiketu přes odkaz na nabídku. Zobrazuje parametry pracovní nabídky, požadavky (znalosti a zkušenosti), benefity, popis nabídky a kontakt na inzerenta. Slouží k posouzení nabídky při řešení tiketu (nahlášení, odblokování apod.).

## Aktéři a oprávnění
- **Interní uživatel Admin portálu (řešitel)** – read-only prohlížení nabídky, klik na inzerenta/kontakt, dole tlačítko Možnosti.
- **Otevření z tiketu** – přes odkaz na nabídku (např. „Inzerce“ v detailu tiketu Nahlášený inzerát / Odblokování nabídky).
- Uchazeč/firma mají vlastní pohled na nabídku na Public/Business, tato stránka je Admin.

## Obrazovky a stavy
### Detail nabídky (obr. 1)
- Admin layout: topbar „Logo napis“ + Oznámení/Odhlášení; levé menu Dashboard, Tikety, **Firmy** (aktivní tyrkysově), Inzerce, Promo kódy, Editace položek, Nastavení.
- Drobečková navigace: `Inzerenti · Detail · Nabídky · Detail nabídky`.
- Hlavička karty: **Asistentka sekretariátu generálního ředitele**.
- Karta zaměstnavatele: placeholder obrázek budovy + **Amrest a.s.** + podtitul „Přímý zaměstnavatel“ (s drobným čtverečkem).
- **Základní parametry** (řádky s ikonami vlevo, hodnoty vpravo):
  - Typ práce: „Práce na stálém pracovišti“ + dva odrážkové podbody „Částečně z domova/online“, „Částečně vyžaduje cestování“.
  - Místo pracoviště: „Vršovická 150/56, Vršovice - Praha 10“.
  - Plat: „30 000 - 50 000 Kč“.
  - Pracovní úvazek: „Plný úvazek“.
  - Smluvní vztah: „Pracovní smlouva“.
  - Směnnost: „Krátký/dlouhý týden, Dvousměnný provoz“.
  - Vhodné i pro: „Student, Důchodce“.
  - Ubytování: „Ano ( Zajištěné a hrazené )“.
  - Zařazeno: „Administrativa, Asistentka“.
- **Znalosti a zkušenosti** (šedý pruh s ikonou hvězdy): Vzdělání „Středoškolské“ (štítek); Minimální praxe „3 měsíce“ (štítek); Požadované jazyky „Čeština – Minim. pokročilost (B2)“, „Angličtina – Minim. pokročilost (B2)“ (štítky); Jazyky výhodou „Němčina“, „Italština“ (štítky); Požadované řidičské oprávnění „Skupina B / Osobní automobil“ (štítek).
- **Benefity** (šedý pruh s palcem): checkboxy se zeleným checkem – „13.plat“, „Auto i pro soukromé účely“ (2×), „Příspěvek na sport“.
- **Popis nabídky** (šedý pruh s dokumentem): nadpisy **Co vás čeká** (5 odrážek: komunikace se zákazníky, korespondence a běžná administrativa, tvorba prezentačních materiálů, vyhledávání a zpracování dat do interního systému, příprava a organizace schůzek kolegů z obchodního týmu) a **Co požadujeme** (2 odrážky: Radost z komunikace, Chuť učit se a posouvat se dál).
- **Inzerent a kontakt** (dvě karty vedle sebe): vlevo logo placeholder + **KFC** s podtitulem „Amrest a.s.“; vpravo avatar placeholder + **Evelína Šikovná** s podtitulem „Kontaktní osoba“.
- Patička: bílé tlačítko **Možnosti** (ikona „…“).

## Uživatelský průběh (kroky)
1. V tiketu uživatel klikne na odkaz nabídky (Inzerce) → otevře se `Detail nabídky`.
2. Prohlédne si základní parametry, znalosti a zkušenosti, benefity, popis nabídky a kontakt na inzerenta.
3. Může kliknout na inzerenta (profil firmy/nabídky dle kontextu) nebo na kontaktní osobu (zda je odkaz, není na screenshotu zřetelné – karta bez podtržení).
4. Dole klikne na **Možnosti** → otevře se nabídka možností (obsah není na této stránce popsán).

## Formuláře, pole a tabulky
- Read-only detailové řádky viz výše; benefity jako checkboxy (zaškrtnuté), dovednosti jako štítky.
- Interaktivní: tlačítko Možnosti; případné odkazy na inzerenta/kontakt.

## Pravidla a validace
- Na této stránce nejsou explicitní validační pravidla; slouží jako referenční zobrazení nabídky pro rozhodování v tiketu (blokace/odblokování).
- Zobrazené atributy: mzda jako rozsah, ubytování jako „Ano ( Zajištěné a hrazené )“, jazyky s úrovní (B2).

## Navigace a vazby
- Z tiketu (odkaz na nabídku / Inzerce) → Detail nabídky.
- Související stránka: Tikety – Obecné; dále Inzerent / Firmy.
- Levé menu: Firmy, Inzerce, Tikety atd.

## Data a entity
- **Nabídka (inzerát)**: název pozice, zaměstnavatel (firma, typ zaměstnavatele Přímý zaměstnavatel), typ práce (+ home office/cestování), místo pracoviště, plat, pracovní úvazek, smluvní vztah, směnnost, vhodné i pro, ubytování, zařazení, vzdělání, minimální praxe, požadované jazyky (úroveň), jazyky výhodou, řidičské oprávnění, benefity, popis (Co vás čeká / Co požadujeme), inzerent, kontaktní osoba.

## Obrázky (co na nich skutečně je)
1. **Detail nabídky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/admin-tikety-nabidka-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-nabidka-v2.png
   - Celá stránka detailu nabídky „Asistentka sekretariátu generálního ředitele“ (Amrest a.s., KFC, Evelína Šikovná) se všemi sekcemi. Potvrzuje text a dodává konkrétní hodnoty. Drobný mockup nesoulad: benefity obsahují dvakrát „Auto i pro soukromé účely“; hlavička karty ukazuje KFC jako inzerenta, zatímco zaměstnavatel je Amrest a.s.

## Rozpory a otevřené otázky
- Obsah tlačítka **Možnosti** není popsán.
- Není jasné, které prvky jsou klikatelné (inzerent, kontaktní osoba, benefity).
- Screenshot obsahuje duplicitní benefit „Auto i pro soukromé účely“ (pravděpodobně mockup).
- Chybí popis, jak se detail nabídky chová, když je nabídka zablokovaná/smazaná (zda je vidět stav).

## Poznámka pro krokovou vizualizaci
- `Detail tiketu (Nahlášený inzerát / Odblokování nabídky)` → klik na odkaz Nabídka/Inzerce → `Detail nabídky`.
- `Detail nabídky` → `Možnosti` (TODO obsah).
- Volitelně hrana `Detail nabídky` → `Detail inzerenta` (pokud je karta inzerenta odkaz).

## Tooling potřeba v Atrium
- Univerzální „dlouhý read-only detail“ s ikonovými řádky klíč-hodnota, štítky dovedností, checkboxy benefitů a sekcemi s šedými pruhy.
- Vazba tiket ↔ nabídka ↔ inzerent.
