# Výpis blokovaných

- **ID:** `business/nabidky-4To/vypis-blokovanych`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-blokovanych
- **Důvěryhodnost:** střední — 1 přehledný dlouhý screenshot dokládá všechny stavy panelů, ale text tvrdí „u nabídky lze otevřít odblokování nebo upravit nabídku“, což na screenshotu není vidět jako tlačítka (jen ikona lupy).

## Shrnutí
Výpis blokovaných nabídek s důvody blokace a možností nápravy. Každá karta nese barevný panel s důvodem blokace / stavem schvalování a informací, co se stane (lhůta do automatického ukončení inzerce nebo smazání nabídky). Blokovaná nabídka má 10 dní na nápravu, po 10 dnech se zneaktivní a do 30 dnů musí být vyřešena, jinak se nevratně smaže (soft delete).

## Aktéři a oprávnění
Firma / uživatel business účtu, který má blokované nabídky. Vidí důvody a řešení blokace, může otevřít odblokování (pokud má právo) nebo upravit nabídku. Admin má nadhled nad soft-deleted nabídkami (viz Proces blokace). Konkrétní role na této stránce nejsou popsány.

## Obrazovky a stavy
**Společný layout** (obr. 1, `pg-blokovane-vypis.png`):
- Hlavička: logo ActiJobs, vpravo tlačítko účtu „frantisek.navak“ + hamburger.
- Breadcrumb „ActiJobs - Nabídky - Blokované nabídky“.
- Horní šedý info box s ikonou „i“: nadpis „Úprava a odblokování nabídek“ a text „Nabídku je nutné upravit a odeslat k odblokování do 10 dní. Pokud se tak nestane bude inzerce nabídky ukončena bez nároku na vrácení AB. Pokud je inzerce nabídky ukončená není možné nabídku znovu inzerovat dokud nebude úspěšně odblokována“.
- Karty nabídek: nadpis pozice (teal), místo, typ práce (ikony), vlastník „Vendelín Pizděc“, vpravo badge typu inzerce (PLATINUM fialový, SILVER světle modrý, BRONZE šedý), štítek „Zbývá 26 dní“ nebo „Neaktivní“, tlačítko s lupou. Pod kartou je barevný stavový panel.

**Stavy panelů na screenshotu:**
1. **Blokovaná (červený panel, ikona zákazu)** – „Nabídka byla zablokována 12.3.2024“ + „Důvody a řešení blokace nalezneta zde“ (odkaz „nalezneta zde“ teal) + „Zbývá 10 dní do automatického ukončení inzerce“. (2× na obrázku: aktivní PLATINUM a neaktivní Číšník/Servírka se „Zbývá 30 dní do automatického smazání nabídky“.)
2. **Odblokování neschváleno (červený panel)** – „Odblokování nabídky nebylo schváleno ke dni 12.11.2024“ + „Důvody a řešení blokace nalezneta zde“ + „Zbývá 10 dní do automatického ukončení inzerce“ (u aktivní SILVER) / „…Zbývá 5 dní do automatického smazání nabídky“ (u neaktivní Prodejačka).
3. **Žádost odeslána ke schválení (oranžový panel, ikona „?“)** – „Nabídka byla odeslána ke schválení odblokování 15.03.2024“ + „Schvalování může trvat až 48 hodin. Do vyřízení nebude možné nabídku upravovat.“ (2× u BRONZE Číšník/Servírka, aktivní i se štítkem Zbývá 26 dní / Neaktivní).

## Uživatelský průběh (kroky)
1. Uživatel se dostane na Výpis blokovaných (z panelu na výpisu nabídek) → vidí info box s pravidly 10 dní / 30 dní a seznam blokovaných nabídek.
2. U každé nabídky vidí barevný panel: důvod blokace + odkaz „nalezneta zde“ na důvody a řešení, nebo stav schvalování odblokování.
3. U blokované nabídky může otevřít odblokování nebo upravit nabídku (dle textu; na screenshotu jen tlačítko lupy).
4. Po odeslání žádosti se panel změní na oranžový „Nabídka byla odeslána ke schválení odblokování“ s info o 48 hodinách a zákazem úprav.
5. Po 10 dnech bez nápravy se inzerce automaticky zneaktivní (štítek „Neaktivní“, panel „Zbývá 30 dní do automatického smazání“), po 30 dnech se nabídka nevratně smaže (soft delete).

## Formuláře, pole a tabulky
- Info box „Úprava a odblokování nabídek“.
- Karty nabídek: pozice, lokalita, typ práce, vlastník, badge inzerce, zbývající dny/„Neaktivní“, lupa.
- Stavové panely: červený (blokace / neschváleno) a oranžový (odesláno ke schválení), s odkazy „nalezneta zde“.
- Stránkování „< 1 / 892 >“ a patička (Stejná jako na výpisu: Staň se naším fanouškem, Přihlášení… Kontakt, Copyright © 2015 ActiUnit s.r.o.).

## Pravidla a validace
- Blokovaná nabídka má 10 dní na nápravu.
- Po 10 dnech se inzerce automaticky zneaktivní a nabídku nejde inzerovat, dokud se problém nevyřeší.
- Do 30 dnů musí být vyřešena, jinak se nevratně smaže (soft delete – skryje se v business UI, v Adminu zůstává).
- Schvalování odblokování může trvat až 48 hodin; do vyřízení nelze nabídku upravovat.
- Po odblokování se inzerce spustí tam, kde skončila, a prodlouží se o dobu blokace (viz Proces blokace).
- Blokovaná nabídka bez nároku na vrácení AB, pokud je inzerce ukončena (info box).

## Navigace a vazby
- Odkazy v textu: „odblokování“ (page odblokovani-nabidky), „Proces blokace“ (page proces-blokace).
- Panel „Blokované nabídky“ na výpisu odkazuje sem.
- Cesta zpět na výpis nabídek přes breadcrumb.

## Data a entity
- Nabídka – stav blokace (blokovaná, žádost odeslána, odblokování neschváleno), datum blokace, datum odeslání žádosti, datum neschválení, důvod blokace a řešení, zbývající dny do ukončení/smazání, typ inzerce, vlastník, pozice, lokalita, typ práce, soft-delete příznak.

## Obrázky (co na nich skutečně je)
1. **Výpis blokovaných nabídek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/pg-blokovane-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/pg-blokovane-vypis.png – celá stránka „Blokované nabídky“ s info boxem, 6 kartami v různých stavech (blokováno, neschváleno, odesláno ke schválení, neaktivní s 30/5 dny) a stránkováním 1/892. Potvrzuje text v bodech 10/30 dní; rozchází se v absenci tlačítek „odblokování/upravit“ (jen lupa) a obsahuje překlep „nalezneta zde“.

## Rozpory a otevřené otázky
- Text: „u nabídky lze otevřít odblokování nebo upravit nabídku“ – na screenshotu nejsou vidět žádná taková tlačítka, pouze ikona lupy (pravděpodobně náhled/otevření). Není jasné, jak se odtud otevírá odblokování (možná přes Možnosti v náhledu).
- Překlep v odkazu „nalezneta zde“ (správně „naleznete zde“).
- Není popsáno, kdo vidí „Výpis blokovaných“ (právo odblokovat vs. bez práva) a zda se liší obsah karet.
- Stránkování 1/892 je zjevně mockupová hodnota.
- Chybí popis tlačítka lupy a chování karty po kliknutí.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Panel blokovaných na výpisu → Výpis blokovaných`.
- `Karta blokované nabídky` → stavy panelu:
  - `Blokovaná (červený) → odkaz „nalezneta zde“ (důvody a řešení) → Úprava nabídky / Odblokování`.
  - `Žádost odeslána (oranžový) → čekání až 48 h, nelze upravovat`.
  - `Odblokování neschváleno (červený) → náprava`.
  - `Po 10 dnech → Neaktivní, zbývá 30 dní do smazání → po 30 dnech soft delete`.
- `Zachycené datumy: blokace 12.3.2024, odeslání 15.03.2024, neschválení 12.11.2024`.

## Tooling potřeba v Atrium
Seznam blokovaných nabídek s časovými stavy a barevnými panely (červená/oranžová), časovače lhůt (10/30 dní, 48 h), odkazy na detail důvodů, evidence historie schvalování, soft-delete viditelný jen pro adminy, mockovaná data s daty.

