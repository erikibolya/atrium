# Inzerenti – Hledání

- **ID:** `admin/inzerenti-vap/inzerenti-hledani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hledani
- **Důvěryhodnost:** střední – jediný screenshot jasně ukazuje modal s výsledky, ale stránka sama přiznává, že chybí stav „žádné výsledky“; není doloženo načítání při psaní (screenshot je statický stav s hotovým dotazem „Amres“), ani otevření detailu kliknutím.

## Shrnutí
Modální okno hledání inzerentů, které se otevírá z výpisu inzerentů kliknutím do pole „Firma, profil, IČO“ nebo na ikonu hledání. Umožňuje rychle najít konkrétního inzerenta podle názvu firmy, IČO nebo e-mailu a přejít z výsledku na jeho detail; výsledky zobrazují i stav účtu včetně blokace.

## Aktéři a oprávnění
- **Přihlášený administrátor** – otevírá modal z výpisu, píše dotaz, kliká na výsledek.
- **Nepřihlášený / inzerent** – bez přístupu.
- Oprávnění jsou jen admin (stejný admin shell je vidět zdimenzovaný v pozadí).

## Obrazovky a stavy
**Modal Hledání (obr. 1):**
- Překryv (dimovaný šedý backdrop) přes stránku Inzerenti – Výpis; v pozadí je vidět admin sidebar (aktivní Inzerenti), dole zbytek původního seznamu (řádek s IČO/DIČ a chipem „Nepodařilo se ověřit“ a stránkování „← 1/3 →“).
- Bílé modální okno se zaoblenými rohy: v hlavičce vlevo titulek „Hledání“, vpravo kulaté teal tlačítko s bílým X (zavření).
- Pod hlavičkou jedno vstupní pole přes celou šířku s vyplněným dotazem `Amres`.
- Seznam výsledků (řádky oddělené linkami), každý řádek: vlevo teal název firmy/profilu, pod ním šedé IČO/DIČ (nebo jméno nadřazené firmy u profilu), vpravo chip stavu + datum `16.12.2023`:
  1. `Amrest a.s.` – „IČO 45273634, DIČ CZ45273634“ – chip „Neověřeno“ (oranžový, otazník) – 16.12.2023.
  2. `KFC` – podtitul `Amrest a.s.` (bez IČO/DIČ, jde o inzertní profil) – chip „Neověřeno“ – 16.12.2023.
  3. `Amrestarium a.s.` – „IČO 65273656, DIČ CZ65273656“ – chip „Ověřeno“ (tyrkysový, check) – 16.12.2023. Pod řádkem oranžový pruh: ikona zákazu + „Inzerent byl zablokován 10.03.2024“ a druhý řádek „Důvody blokace  naleznete zde“ („naleznete zde“ teal odkaz).
- Prázdný prostor pod výsledky (modal je vyšší než obsah) – žádný stav „žádné výsledky“ v podkladech není.

## Uživatelský průběh (kroky)
1. Admin na výpisu inzerentů klikne do pole „Firma, profil, IČO“ nebo na ikonu hledání → otevře se modální okno „Hledání“ (obr. 1).
2. Admin zadá dotaz (v mockupu „Amres“) → výsledky se načítají průběžně při psaní → seznam se aktualizuje (řádky s názvem, IČO/DIČ nebo nadřazenou firmou, chipem stavu, datem; u blokovaného inzerenta oranžový pruh s datem blokování a odkazem „Důvody blokace naleznete zde“).
3. Admin klikne na výsledek → otevře se detail inzerenta (stránka uvádí, screenshot neukazuje).
4. Admin klikne na odkaz „naleznete zde“ v oranžovém pruhu → otevře se dialog „Důvod blokace“ (viz stránka Inzerenti – Blokovaní inzerenti; na této stránce není screenshot).
5. Admin klikne na X v pravém horním rohu modalu → modal se zavře, zůstává výpis inzerentů se stránkováním.
- **Chybí/neuvedeno:** stav bez výsledků (text to výslovně označuje jako chybějící podklad), chování při prázdném dotazu, chování při načítání.

## Formuláře, pole a tabulky
- **Vstupní pole hledání:** jedno pole, hledá podle názvu firmy, IČO a e-mailu; výsledky se načítají průběžně při psaní.
- **Seznam výsledků:** řádek = název firmy nebo e-mail (teal), podtitul IČO/DIČ (u nedokončené registrace chybí; u profilu typu KFC je podtitul nadřazená firma „Amrest a.s.“), štítek stavu (Ověřeno/Neověřeno/…), datum. Volitelně oranžový pruh blokace s datem a odkazem na důvody.
- **Zavření:** X v pravém horním rohu.

## Pravidla a validace
- Hledá se podle názvu firmy, IČO a e-mailu.
- Výsledky se načítají průběžně při psaní (live search).
- Kliknutím na výsledek se otevře detail inzerenta.
- Okno se zavírá křížkem v pravém horním rohu; seznam výsledků pokračuje pod oknem (modal je vrstva nad výpisem) a stránkování zůstává viditelné.
- U blokovaného inzerenta se v výsledku zobrazí oranžový pruh s datem zablokování a odkazem „Důvody blokace naleznete zde“.
- Stav „žádné výsledky“ není definovaný (otevřená otázka).

## Navigace a vazby
- Otevírá se z **Inzerenti – Výpis** (klik do pole Firma, profil, IČO nebo ikona hledání).
- Výsledek → **Detail inzerenta – Stavy**.
- Odkaz „naleznete zde“ → dialog „Důvod blokace“ (viz **Inzerenti – Blokovaní inzerenti** / **Možnosti inzerenta** pro odblokování).
- Související stránky: **Inzerenti – Výpis**, **Detail inzerenta – Stavy**.
- Zavření X → zpět na výpis.

## Data a entity
- **Inzerent / firma:** název, IČO, DIČ, stav účtu, datum.
- **Inzertní profil:** název (KFC) vázaný na firmu (Amrest a.s.).
- **Blokace:** datum zablokování (10.03.2024), důvody blokace (text na samostatné stránce).
- **Vyhledávací dotaz:** řetězec (příklad „Amres“).

## Obrázky (co na nich skutečně je)
1. **Inzerenti – hledání** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-hledani.png` – URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani.png` – modal „Hledání“ s teal X, vstupním polem „Amres“ a třemi výsledky: Amrest a.s. (Neověřeno, IČO 45273634, DIČ CZ45273634, 16.12.2023), KFC / Amrest a.s. (Neověřeno, 16.12.2023), Amrestarium a.s. (Ověřeno, IČO 65273656, DIČ CZ65273656, 16.12.2023) s oranžovým pruhem „Inzerent byl zablokován 10.03.2024 / Důvody blokace naleznete zde“. V pozadí dimovaný výpis se stránkováním 1/3. Potvrzuje text (včetně oranžového pruhu blokace). Není na něm vidět průběžné načítání při psaní, kliknutí na výsledek ani zavření X.

## Rozpory a otevřené otázky
- **Chybí stav „žádné výsledky“** – explicitně přiznáno v textu („V podkladech chybí stav žádné výsledky; doplnit text a obrazovku“).
- **Výsledek KFC:** v seznamu je jako samostatný řádek „KFC“ s podtitulem „Amrest a.s.“ a bez IČO – není vysvětleno, že jde o inzertní profil firmy; text na to neupozorňuje.
- **Amrestarium a.s. je Ověřeno, ale zároveň blokováno** – chip stavu „Ověřeno“ zůstává i u blokovaného inzerenta (stejně jako v seznamu Blokovaní inzerenti); stav „Blokovaný“ se ve výsledku hledání neprojeví chipem, jen oranžovým pruhem. Možný rozpor v modelu stavu (ověření vs blokace jsou oddělené atributy).
- Text uvádí „kliknutím na výsledek se otevře detail“ a „okno se zavírá křížkem“ – bez screenshotu těchto kroků.
- Není popsáno, zda hledání filtruje i smazané/blokované inzerenty (blokovaný výsledek se zobrazuje; smazaný ne).

## Poznámka pro krokovou vizualizaci
- `Inzerenti – Výpis` → klik do pole „Firma, profil, ičo“ / ikona hledání → `Modal Hledání (empty/input)`.
- `Modal Hledání` → uživatel píše dotaz → `Výsledky hledání (live)` (řádky: firma / IČO+DIČ / chip stavu / datum; případně inzertní profil s nadřazenou firmou; u blokovaného oranžový pruh „Inzerent byl zablokován DD.MM.YYYY“).
- `Výsledky` → klik na výsledek → `Detail inzerenta – Stavy`.
- `Výsledky (blokovaný)` → klik „naleznete zde“ → `Dialog Důvod blokace` → `Zavřít`.
- `Modal Hledání` → klik X → zpět na `Inzerenti – Výpis` (stránkování zůstává).
- Chybějící uzel: `Žádné výsledky` (nutno doplnit).

## Tooling potřeba v Atrium
- Modální live-search komponenta s inputem, průběžným filtrováním a seznamem výsledků (řádky s podtitulkem, chipem, datem, volitelným barevným pruhem a odkazem).
- Podpora backdropu a zachování podkladové stránky (dimovaný výpis se stránkováním).
- Empty state a loading stav (doplnit jako návrhové místo).
- Vazba výsledek → detail entity a odkaz v pruhu → dialog důvodu.
