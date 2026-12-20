# Stavy a pravidla

- **ID:** `business/muj-ucet-sUe/stavy-a-pravidla`
- **Shelf:** business
- **Kniha:** Můj účet (`muj-ucet-sUe`)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/stavy-a-pravidla
- **Počet znaků textu:** 2428
- **Obrázků:** 0

## Struktura nadpisů

- H1: Stavy a pravidla
- H2: Tabulka stavů
- H2: Přechody
- H2: Pravidla vyplývající ze zadání
- H2: Otevřené otázky

## Strukturované seznamy

### Seznam 1
- Vytvoření profilu → Neaktivní + odesláno ke schválení.
- Schválení profilem adminem → Aktivní (lze aktivovat a deaktivovat).
- Deaktivace → Neaktivní.
- Změna firmy → ukončení aktivních nabídek; profil zůstává.
- Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu.
- Změna názvu v režimu Vlastní → odesláno ke schválení → do konce procesu nelze název měnit.
- Nahrání nového loga u zablokovaného loga → odesláno ke schválení → do konce procesu nelze logo měnit ani smazat.

### Seznam 2
- Blokuje se vždy jen logo nebo název, nikdy celý profil.
- Zběžná kontrola loga / názvu je zpětná – profil se po vytvoření normálně zobrazí a kontrola probíhá až následně; teprve při označení za závadné dojde k blokaci (e-mail + hláška na portálu).
- Schválení loga / názvu je samostatný tiket, který vzniká až při nápravě po blokaci.
- Změna firmy nebo typu profilu má vždy za následek ukončení souvisejících nabídek.

### Seznam 3
- Chybí obrazový podklad pro stav „Nový název nebyl schválen“.
- Chybí obrazový podklad pro Úpravu základních údajů u neaktivního profilu (v původní dokumentaci byl omylem vložen screenshot Možností).
- Nejsou popsané validace formuláře Nový profil (chybové hlášky, formát odkazu, limity délek).
- Není vysvětlený dopad checkboxů V detailu inzerenta, V inzerátu a Jako významný zaměstnavatel.
- Není popsaný proces ověření u „Odkazu k ověření“ a „Poznámky k ověření“.
- Mazání profilu nemá popsané potvrzení ani důsledky (co se stane s nabídkami a odpověďmi).
- Není stanoven limit počtu profilů na účet.

## Strukturované tabulky

### Tabulka 1
| Stav profilu | Aktivovat / Deaktivovat | Smazat | Firma | Název profilu | Další údaje | Logo |
|---|---|---|---|---|---|---|
| Aktivní | ano (Deaktivovat) | ano | ano | ano | ano | ano |
| Neaktivní | ne – „až po schválení profilu“ | ano | ne – „až po schválení profilu“ | ne – „až po schválení profilu“ | ano | ano |
| Odeslán ke schválení | ne – „až po schválení profilu“ | ne – „až po schválení profilu“ | ne | ne | ano | ano |
| Logo zablokováno | dle stavu profilu | dle stavu profilu | ano | ano | ano | ano (včetně smazání) |
| Nové logo čeká na schválení | dle stavu profilu | dle stavu profilu | ano | ano | ano | ne (uzamčeno do konce schvalování) |
| Odblokování loga neschváleno | dle stavu profilu | dle stavu profilu | ano | ano | ano | ano |
| Nový název čeká na schválení | dle stavu profilu | dle stavu profilu | ano | ne (uzamčeno) | ano | ano |

## Plný text stránky (snapshot)

```text
Stavy a pravidla

    

            Interní stránka pro vývoj a testování – není součástí uživatelské dokumentace.
Schvalování probíhá ve všech dnech a trvá maximálně 48 hodin u profilu, názvu i loga.
Tabulka stavů

Stav profiluAktivovat / DeaktivovatSmazatFirmaNázev profiluDalší údajeLogo

Aktivníano (Deaktivovat)anoanoanoanoano
Neaktivníne – „až po schválení profilu“anone – „až po schválení profilu“ne – „až po schválení profilu“anoano
Odeslán ke schváleníne – „až po schválení profilu“ne – „až po schválení profilu“neneanoano
Logo zablokovánodle stavu profiludle stavu profiluanoanoanoano (včetně smazání)
Nové logo čeká na schválenídle stavu profiludle stavu profiluanoanoanone (uzamčeno do konce schvalování)
Odblokování loga neschválenodle stavu profiludle stavu profiluanoanoanoano
Nový název čeká na schválenídle stavu profiludle stavu profiluanone (uzamčeno)anoano

Přechody

Vytvoření profilu → Neaktivní + odesláno ke schválení.
Schválení profilem adminem → Aktivní (lze aktivovat a deaktivovat).
Deaktivace → Neaktivní.
Změna firmy → ukončení aktivních nabídek; profil zůstává.
Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu.
Změna názvu v režimu Vlastní → odesláno ke schválení → do konce procesu nelze název měnit.
Nahrání nového loga u zablokovaného loga → odesláno ke schválení → do konce procesu nelze logo měnit ani smazat.

Pravidla vyplývající ze zadání

Blokuje se vždy jen logo nebo název, nikdy celý profil.
Zběžná kontrola loga / názvu je zpětná – profil se po vytvoření normálně zobrazí a kontrola probíhá až následně; teprve při označení za závadné dojde k blokaci (e-mail + hláška na portálu).
Schválení loga / názvu je samostatný tiket, který vzniká až při nápravě po blokaci.
Změna firmy nebo typu profilu má vždy za následek ukončení souvisejících nabídek.

Otevřené otázky

Chybí obrazový podklad pro stav „Nový název nebyl schválen“.
Chybí obrazový podklad pro Úpravu základních údajů u neaktivního profilu (v původní dokumentaci byl omylem vložen screenshot Možností).
Nejsou popsané validace formuláře Nový profil (chybové hlášky, formát odkazu, limity délek).
Není vysvětlený dopad checkboxů V detailu inzerenta, V inzerátu a Jako významný zaměstnavatel.
Není popsaný proces ověření u „Odkazu k ověření“ a „Poznámky k ověření“.
Mazání profilu nemá popsané potvrzení ani důsledky (co se stane s nabídkami a odpověďmi).
Není stanoven limit počtu profilů na účet.
```

## Obrázky na stránce
