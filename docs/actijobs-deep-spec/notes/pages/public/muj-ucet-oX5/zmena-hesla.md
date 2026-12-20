# Změna hesla

- **ID:** `public/muj-ucet-oX5/zmena-hesla`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-hesla
- **Důvěryhodnost:** nízká — text je minimální, stránka sama obsahuje „!!DOPLNIT!!“ a nemá žádný screenshot ani pravidla složitosti hesla.

## Shrnutí
Formulář pro změnu hesla přihlášeného účtu. Uživatel zadá nové heslo a jeho potvrzení; změna se propíše okamžitě a ostatní relace by měly zůstat platné.

## Aktéři a oprávnění
- Přihlášený uživatel (vlastník účtu) — mění své heslo. Lze předpokládat, že podúčet mění své vlastní heslo; stránka to výslovně neřeší.
- Nepřihlášený uživatel nemá přístup (jde o změnu hesla přihlášeného účtu).

## Obrazovky a stavy
- Text popisuje pouze jediný stav: **Formulář pro změnu hesla** přihlášeného účtu.
- Bez obrazového podkladu — neznáme layout, labely polí, počet kroků, potvrzovací hlášky ani chybové stavy.
- Stav po úspěšné změně: změna se propíše okamžitě, ostatní relace „by měly zůstat platné“ (nejistá formulace).

## Uživatelský průběh (kroky)
1. Uživatel v „Nastavení účtu“ klikne na „Změna hesla“ → systém zobrazí formulář pro změnu hesla.
2. Uživatel zadá nové heslo → systém (dle neznámých pravidel) ověří vstup.
3. Uživatel zadá potvrzení nového hesla → systém ověří shodu hesel (předpoklad, text výslovně neuvádí validaci).
4. Uživatel odešle formulář → změna se propíše okamžitě, ostatní relace by měly zůstat platné.
5. Chybové větve (neshodná hesla, slabé heslo, špatné současné heslo) nejsou doloženy.

## Formuláře, pole a tabulky
- Dle textu: pole „nové heslo“ a pole „potvrzení“ (přesné labely neznámé).
- Není doloženo, zda je vyžadováno současné heslo, ani pravidla složitosti/délky.

## Pravidla a validace
- Změna se propíše okamžitě.
- Ostatní relace by měly zůstat platné (tj. změna hesla nemá odhlásit ostatní zařízení — na rozdíl od „Správy zařízení“, kde lze zařízení odhlásit ručně).
- Pravidla složitosti hesla výslovně chybí („!!DOPLNIT!!“).

## Navigace a vazby
- Související stránka: „Nastavení účtu“ (`.../page/rozcestnik-E4a`) — odtud se sem vstupuje a sem se uživatel vrací.
- Otevřením z řádku „Změna hesla“ na stránce Nastavení účtu.

## Data a entity
- Uživatelský účet — přihlašovací heslo (a relace/aktivní sessions, které zůstávají platné).

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky. Vizuální podoba formuláře není doložena.

## Rozpory a otevřené otázky
- Zcela chybí screenshot i přesné labely/validace; v textu je explicitní „!!DOPLNIT!!“.
- Není jasné, zda se vyžaduje stávající heslo, jaká jsou pravidla složitosti a jaké jsou chybové/success hlášky.
- Formulace „ostatní relace by měly zůstat platné“ je nejistá (mělo by = návrh chování, ne potvrzené pravidlo).

## Poznámka pro krokovou vizualizaci
- Uzly: `Nastavení účtu` → `Změna hesla (formulář)` → `Zadat nové heslo` → `Zadat potvrzení` → `Odeslat` → `Heslo změněno (okamžitě, ostatní relace zůstávají)`.
- Chybové hrany jen naznačit jako neznámé (validace není doložena).

## Tooling potřeba v Atrium
- Formulář s password poli (nové heslo + potvrzení), validační chybové stavy, success toast/hláška, ochrana proti neuloženým změnám; v modelu označit jako „neúplné zadání“.
