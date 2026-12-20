# Editace údajů uživatele

- **ID:** `business/muj-ucet-sUe/editace-udaju-uzivatele`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/editace-udaju-uzivatele
- **Důvěryhodnost:** vysoká — text i 3 screenshoty popisují stejný 3krokový modální tok; rozpor je jen ve znění tlačítek/hlášek proti stránce „Možnosti“ (patrně novější vs starší varianta).

## Shrnutí
Modální dialog „Úprava základních údajů“ pro změnu jména, příjmení, e-mailu a telefonu uživatelského účtu. Otevírá se ikonou tužky v modulu úpravy základních údajů (v Detailu uživatele). Tok má tři fáze: formulář → potvrzovací dialog → hlášení o uložení.

## Aktéři a oprávnění
- Přihlášený uživatel v sekci **ActiJobs Business → Můj účet** (správce/administrátor účtu), který spravuje uživatele účtu. (Kniha „Můj účet“, vazba na Detail uživatele.)
- Běžný uživatel bez práv správy účtu tuto akci nevidí (nevyplývá ze screenshotu, jen z kontextu knihy).
- Na obrazovce nejsou žádné informace o specifických oprávněních k této akci.

## Obrazovky a stavy
1. **Krok 1 — Formulář** (obr. 1): bílý modální dialog na šedém pozadí, hlavička „Úprava základních údajů“ vlevo, teal kruhové tlačítko X vpravo nahoře, oddělená tenkou linkou. Tělo: pole „Jméno“ (prázdné), „Příjmení“ (prázdné), „Email“ (předvyplněno `frantisek.omajda@seznam.cz`, šedě/read-only vzhled), „Telefon *“ (povinné, vlevo select s českou vlajkou a předvolbou `+420`, vpravo hodnota `731 256 256`). Patička šedý pruh: tlačítko „Zrušit“ (bílé outline) a „Uložit“ (teal plné).
2. **Krok 2 — Potvrzení** (obr. 2): dialog se stejným titulkem, text „Opravdu si přejete uložit úpravy základních údajů ?“, tlačítka „Zrušit“ / „Uložit“.
3. **Krok 3 — Hotovo** (obr. 3): dialog se stejným titulkem, teal/mentolové kolečko s fajfkou, hlášení „Základní údaje byly uloženy“, jediné tlačítko „Ok“ přes patičku.

## Uživatelský průběh (kroky)
1. Uživatel v Detailu uživatele klikne na ikonu tužky (modul úpravy základních údajů) → systém otevře modal „Úprava základních údajů“ (Krok 1).
2. Uživatel upraví pole → klikne „Uložit“ → systém zobrazí potvrzovací dialog „Opravdu si přejete uložit úpravy základních údajů ?“ (Krok 2).
3. V potvrzení klikne „Uložit“ → systém uloží změny a zobrazí hlášení „Základní údaje byly uloženy“ s tlačítkem „Ok“ (Krok 3).
4. Klikne „Ok“ → dialog se uzavře, uživatel zůstává v Detailu uživatele (aktualizované údaje).
5. Větev Zrušit: „Zrušit“ ve formuláři nebo v potvrzení → zavření dialogu bez uložení.
6. Větev X: zavírací křížek v hlavičce → zavření dialogu bez uložení.
7. Validace: telefon je označen `*` (povinné pole); chybový stav validace není na screenshotu.

## Formuláře, pole a tabulky
| Pole | Label | Povinné | Typ / hodnota | Poznámka |
|---|---|---|---|---|
| Jméno | `Jméno` | neoznačeno | text | prázdné |
| Příjmení | `Příjmení` | neoznačeno | text | prázdné |
| Email | `Email` | neoznačeno | text | předvyplněno `frantisek.omajda@seznam.cz`, šedý vzhled (read-only?) |
| Telefon | `Telefon *` | ano (`*`) | select předvolby (vlajka + `+420`) + číslo | hodnota `731 256 256` |

Tlačítka: `Zrušit`, `Uložit`, `Ok`; zavírací X v hlavičce.

## Pravidla a validace
- Telefon je povinný (`*`).
- Uložení je vždy dvoukrokové: formulář → potvrzení „Opravdu si přejete uložit úpravy základních údajů ?“.
- Po potvrzení systém uloží změny a potvrdí hlášením „Základní údaje byly uloženy“.
- E-mail je na screenshotu předvyplněný a vizuálně odlišný (šedý) — pravděpodobně needitovatelný, ale text to výslovně neuvádí.
- Žádná jiná validační pravidla (formát e-mailu, formát telefonu, délky) nejsou na stránce uvedena.

## Navigace a vazby
- Vstup: ikona tužky v modulu úpravy základních údajů (Detail uživatele).
- Související stránka: [Detail uživatele](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele).
- Po „Ok“ návrat do Detailu uživatele. Stejný modal je popsán i na stránce [Možnosti](moznosti-RVw.md) (větev „Upravit základní údaje“).

## Data a entity
- Uživatel účtu: Jméno, Příjmení, E-mail, Telefon (včetně předvolby země).
- Na stránce nejsou zmíněny žádné jiné entity ani auditní záznam.

## Obrázky (co na nich skutečně je)
1. **Úprava základních údajů** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/WD2image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/WD2image.png — modal „Úprava základních údajů“ s poli Jméno, Příjmení, Email (`frantisek.omajda@seznam.cz`), Telefon * (`+420`, `731 256 256`), tlačítka „Zrušit“ / „Uložit“, X v hlavičce. Potvrzuje text.
2. **Úprava základních údajů – potvrzení** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/MP4image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/MP4image.png — potvrzovací dialog „Opravdu si přejete uložit úpravy základních údajů ?“ s tlačítky „Zrušit“ / „Uložit“. Potvrzuje text.
3. **Úprava základních údajů – uloženo** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Zclimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Zclimage.png — success stav s fajfkou, text „Základní údaje byly uloženy“ a tlačítko „Ok“. Potvrzuje text.

## Rozpory a otevřené otázky
- Stránka [Možnosti](moznosti-RVw.md) popisuje stejný modal odlišně: tlačítka „Zpět / Uložit“ (zde „Zrušit / Uložit“), potvrzení „Opravdu si přejete uložit změny základních údajů?“ (zde „…uložit úpravy základních údajů ?“), hlášení „Úprava základních údajů proběhla úspěšně“ (zde „Základní údaje byly uloženy“). Jde pravděpodobně o dvě vývojové varianty; na stránce Možnosti navíc obr. „potvrzení“ vůbec neodpovídá (viz její poznámka).
- Není doloženo, zda je Email skutečně needitovatelný, nebo jen předvyplněný (šedý vzhled).
- Chybí screenshot modulu „úprava základních údajů“ s ikonou tužky, není tedy vidět kontextový řádek/ikona na obrazovce Detailu uživatele.
- Není uvedena validace telefonu/e-mailu ani chování při nevyplnění povinného pole.

## Poznámka pro krokovou vizualizaci
- Uzly: `Detail uživatele` → `Úprava základních údajů – formulář` → `Potvrzení uložení` → `Hotovo: Základní údaje byly uloženy` → `Detail uživatele`.
- Hrany: `Detail uživatele – ikona tužky` → formulář; formulář `Uložit` → potvrzení; potvrzení `Uložit` → hotovo; hotovo `Ok` → Detail uživatele; formulář/potvrzení `Zrušit`/X → Detail uživatele (bez uložení).
- Poznámka k validaci: povinné pole Telefon.

## Tooling potřeba v Atrium
- Modelace modálních dialogů s více kroky (formulář → potvrzení → success) a jejich stavů (default/disabled/required/read-only).
- Validace povinných polí a telefonního pole s předvolbou.
- Evidence přesných labelů, tlačítek a hlášek včetně variant (starší/novější znění).
- Návaznost na entitu uživatele a na stránku Detail uživatele.
