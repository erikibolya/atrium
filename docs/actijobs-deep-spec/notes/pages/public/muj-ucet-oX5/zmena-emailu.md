# Změna emailu

- **ID:** `public/muj-ucet-oX5/zmena-emailu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/zmena-emailu
- **Důvěryhodnost:** nízká — text je stručný, obsahuje „!!DOPLNIT!!“ a stránka nemá žádný screenshot ani popis potvrzovacího procesu.

## Shrnutí
Formulář pro změnu e-mailu účtu. E-mail slouží jako přihlašovací údaj, proto se změna potvrzuje na původní i novou adresu. Podúčet e-mail měnit nesmí — mění ho administrátor v správě uživatelských účtů.

## Aktéři a oprávnění
- Přihlášený hlavní uživatel/uchazeč — může požádat o změnu e-mailu (potvrzení na původní i novou adresu).
- Podúčet — e-mail měnit NESMÍ; změnu provádí administrátor v správě uživatelských účtů.
- Administrátor — mění e-mail podúčtů ve správě uživatelských účtů.
- Nepřihlášený uživatel nemá přístup.

## Obrazovky a stavy
- Text popisuje **formulář pro změnu e-mailu** (bez screenshotu — layout, labely a hlášky neznámé).
- Stav potvrzení na původní i novou adresu — průběh (e-maily s odkazy/kódy, expirace) není popsán.
- Chybový stav pro podúčet (pokus o změnu) není doložen.

## Uživatelský průběh (kroky)
1. Uživatel v „Nastavení účtu“ klikne na „Změna emailu“ → systém zobrazí formulář pro změnu e-mailu (u podúčtu dle pravidla změna není povolena).
2. Uživatel zadá nový e-mail → systém zahájí potvrzovací proces.
3. Systém odešle potvrzení na původní i novou adresu → uživatel potvrdí z obou adres (přesný mechanismus není popsán) → e-mail se změní.
4. Nejisté/neznámé: validace formátu, obsazenost e-mailu, expirace potvrzení, chybové hlášky.

## Formuláře, pole a tabulky
- Dle textu formulář pro změnu e-mailu (pole pro nový e-mail; přesné labely neznámé).
- Potvrzovací proces na původní i novou adresu (bez detailů).

## Pravidla a validace
- E-mail je přihlašovací údaj → změna vyžaduje potvrzení na původní I novou adresu.
- Podúčet nesmí měnit e-mail; mění ho administrátor v správě uživatelských účtů.
- Další pravidla (formát, unikátnost, expirace) v zadání chybí.

## Navigace a vazby
- Související stránka: „Nastavení účtu“ (`.../page/rozcestnik-E4a`).
- Mimořádná cesta: administrátorská „správa uživatelských účtů“ (pro podúčty; mimo public shelf, blíže nespecifikováno).

## Data a entity
- Uživatelský účet: e-mail (přihlašovací údaj), potvrzovací tokeny/žádosti na původní a novou adresu, vazba na podúčet/administrátora.

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky. Vizuální podoba ani potvrzovací e-maily nejsou doloženy.

## Rozpory a otevřené otázky
- Chybí screenshot i popis potvrzovacího procesu (explicitní „!!DOPLNIT!!“).
- Není jasné, zda lze změnit e-mail jen na hlavním účtu, nebo i u jiných rolí, a co se stane, když potvrzení na jedné adrese selže/vyprší.
- Chybí labely polí, validace a hlášky.

## Poznámka pro krokovou vizualizaci
- Uzly: `Nastavení účtu` → `Změna emailu (formulář)` → `Zadat nový e-mail` → `Odeslat potvrzení na původní + novou adresu` → `Potvrzeno oběma adresami` → `E-mail změněn`.
- Blokační hrana: `Podúčet` → `Změna emailu` → `Nepovoleno (řeší administrátor v správě uživatelských účtů)`.

## Tooling potřeba v Atrium
- Formulář s e-mailovým polem a validačními stavy, vícekrokový potvrzovací tok (2 e-maily / token), rozlišení role hlavní účet vs. podúčet, napojení na admin správu uživatelů; v modelu označit jako „neúplné zadání“.
