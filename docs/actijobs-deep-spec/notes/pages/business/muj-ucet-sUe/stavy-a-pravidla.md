# Stavy a pravidla

- **ID:** `business/muj-ucet-sUe/stavy-a-pravidla`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/stavy-a-pravidla
- **Důvěryhodnost:** střední – interní souhrn pravidel bez vlastních screenshotů (0 obrázků); část tvrzení je v rozporu s obrázky na stránkách Detail / Logo / Přidat profil a část otevřených otázek je zastaralá.

## Shrnutí
Interní stránka pro vývoj a testování (není součástí uživatelské dokumentace). Shrnuje stavový automat inzertního profilu (Aktivní, Neaktivní, Odeslán ke schválení, stavy loga a názvu), matici povolených akcí podle stavu, přechody a business pravidla schvalování a blokací.

## Aktéři a oprávnění
- **Interní tým (vývoj/testování)** – čte pravidla; stránka není uživatelská dokumentace.
- Nepřímo popisuje oprávnění **inzerent** (uživatel firemního účtu) vs. **admin** (schvaluje profil) a **systém** (blokace loga/názvu, tikety).

## Obrazovky a stavy
Žádné screenshoty. Definované stavy profilu v tabulce:
- **Aktivní** – profil schválený a používaný pro inzerci; lze Deaktivovat, Smazat, měnit Firma, Název profilu, Další údaje, Logo.
- **Neaktivní** – podle tabulky Aktivovat NE („až po schválení profilu“), Smazat ano, Firma ne („až po schválení profilu“), Název ne („až po schválení profilu“), Další údaje ano, Logo ano. *(Pozor: rozpor s detailem – schválený deaktivovaný profil lze Aktivovat a měnit Firma/Název; viz Rozpory.)*
- **Odeslán ke schválení** – Aktivovat NE („až po schválení profilu“), Smazat NE, Firma NE, Název NE, Další údaje ano, Logo ano.
- **Logo zablokováno** – aktivace/smazání dle stavu profilu, Firma/Název/Další údaje ano, Logo ano (včetně smazání).
- **Nové logo čeká na schválení** – ostatní dle stavu profilu, Logo NE (uzamčeno do konce schvalování).
- **Odblokování loga neschváleno** – ostatní dle stavu profilu, Logo ano.
- **Nový název čeká na schválení** – Firma ano, Název NE (uzamčeno), Další údaje ano, Logo ano.
- Tabulka neobsahuje stav **„Nový název nebyl schválen“** (ačkoliv Detail ho má jako obrazovku).

## Uživatelský průběh (kroky)
Přechody podle textu:
1. Vytvoření profilu → Neaktivní + odesláno ke schválení.
2. Schválení profilem adminem → Aktivní (lze aktivovat a deaktivovat).
3. Deaktivace → Neaktivní.
4. Změna firmy → ukončení aktivních nabídek; profil zůstává.
5. Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu.
6. Změna názvu v režimu Vlastní → odesláno ke schválení → do konce procesu nelze název měnit.
7. Nahrání nového loga u zablokovaného loga → odesláno ke schválení → do konce procesu nelze logo měnit ani smazat.

## Formuláře, pole a tabulky
Matice stavů (Tabulka 1):

| Stav profilu | Aktivovat / Deaktivovat | Smazat | Firma | Název profilu | Další údaje | Logo |
|---|---|---|---|---|---|---|
| Aktivní | ano (Deaktivovat) | ano | ano | ano | ano | ano |
| Neaktivní | ne – „až po schválení profilu“ | ano | ne – „až po schválení profilu“ | ne – „až po schválení profilu“ | ano | ano |
| Odeslán ke schválení | ne – „až po schválení profilu“ | ne – „až po schválení profilu“ | ne | ne | ano | ano |
| Logo zablokováno | dle stavu profilu | dle stavu profilu | ano | ano | ano | ano (včetně smazání) |
| Nové logo čeká na schválení | dle stavu profilu | dle stavu profilu | ano | ano | ano | ne (uzamčeno do konce schvalování) |
| Odblokování loga neschváleno | dle stavu profilu | dle stavu profilu | ano | ano | ano | ano |
| Nový název čeká na schválení | dle stavu profilu | dle stavu profilu | ano | ne (uzamčeno) | ano | ano |

## Pravidla a validace
- Schvalování probíhá podle textu „ve všech dnech“ a trvá maximálně 48 h u profilu, názvu i loga. *(Screenshoty jinde: „ve všední dny“; modal zablokovaného loga a potvrzení nového profilu: 24 h.)*
- Blokuje se vždy jen logo nebo název, nikdy celý profil.
- Zběžná kontrola loga/názvu je zpětná – profil se po vytvoření normálně zobrazí a kontrola probíhá až následně; teprve při označení za závadné dojde k blokaci (e-mail + hláška na portálu).
- Schválení loga/názvu je samostatný tiket, který vzniká až při nápravě po blokaci.
- Změna firmy nebo typu profilu má vždy za následek ukončení souvisejících nabídek.
- Změna typu profilu: nejdřív ukončení inzerovaných nabídek, teprve potom výběr typu.

## Navigace a vazby
- Interní dokumentace; propojeno se stránkami Detail, Možnosti a procesy Logo – *, Firma – změna, Název profilu – změna, Další údaje – úprava, Nastavení profilu – aktivace, deaktivace, smazání.

## Data a entity
Inzertní profil, stav profilu, stav/logika loga a názvu, tiket schválení, nabídky (ukončení při změně firmy/typu), admin schvalující profil.

## Obrázky (co na nich skutečně je)
Stránka nemá žádné obrázky (0). Kontaktní list neexistuje.

## Rozpory a otevřené otázky
- **Tabulka vs. Detail u stavu Neaktivní**: tabulka zakazuje Aktivovat, Firma i Název s hláškou „až po schválení profilu“; stránka Detail ale popisuje Neaktivní (již schválený) profil s modalem Nastavení „Aktivovat“ a Možnosti dostupnými. Tabulka tak slučuje „Neaktivní“ s „ještě neschválený/čeká na schválení“, což je v rozporu s rozdělením stavů (Neaktivní × Odeslán ke schválení).
- **Chybějící řádek** „Nový název nebyl schválen“ v tabulce stavů; navíc otevřená otázka „Chybí obrazový podklad pro stav Nový název nebyl schválen“ je zastaralá – stránka Detail už obsahuje obrázek business-070 (Detail – nový název nebyl schválen).
- **48 h vs. 24 h**: stránka tvrdí 48 h u profilu, názvu i loga (a „poslední rozhodnutí má být 48 h všude“), ale screenshoty modalů (Logo – úprava zablokovaného qUTimage, Přidat profil 059) ukazují 24 h.
- **„ve všech dnech“ vs. „ve všední dny“**: stránka tvrdí všechny dny, screenshoty bannerů a modalů ukazují „ve všední dny“.
- **Chybí obrazový podklad pro Úpravu základních údajů u neaktivního profilu** – potvrzeno, na stránce Detail takový screenshot není.
- Otevřené otázky vypsané na stránce: chybí validace formuláře Nový profil (chybové hlášky, formát odkazu, limity délek); není vysvětlený dopad checkboxů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; není popsaný proces ověření u „Odkazu k ověření“ a „Poznámky k ověření“; mazání profilu nemá popsané potvrzení ani důsledky (co s nabídkami a odpověďmi); není stanoven limit počtu profilů na účet.
- Pravidlo „e-mail + hláška na portálu“ při blokaci – e-mailová notifikace není na žádném screenshotu doložena.
- „Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu“ – není doloženo UI (žádný screenshot).
- Text „Schválení profilem adminem“ je překlep (správně „profilem“? míněno „adminem“).

## Poznámka pro krokovou vizualizaci
Stavový diagram: `Vytvoření profilu → Odeslán ke schválení (Neaktivní)` → `Admin schválí → Aktivní` ↔ `Deaktivace → Neaktivní (schválený)`; z Aktivního/Neaktivního větve `Změna firmy → ukončení aktivních nabídek (profil zůstává)`, `Změna typu → ukončení nabídek → výběr typu`, `Změna názvu (Vlastní) → Nový název čeká na schválení → schváleno (použije se) / neschváleno (zůstává původní)`; `Blokace loga → Logo zablokováno → nahrání nového → Nové logo čeká na schválení → schváleno / Odblokování neschváleno`; uzel `Smazat profil` (potvrzení/důsledky neurčeny).

## Tooling potřeba v Atrium
Stavový automat entity s maticí oprávnění podle stavu (akce × stav → povoleno/zakázáno + hláška), přechody a časované schvalovací tikety (SLA 48 h), příznaky blokace jen na úrovni části entity (logo/název), interní vs. uživatelská dokumentace.
