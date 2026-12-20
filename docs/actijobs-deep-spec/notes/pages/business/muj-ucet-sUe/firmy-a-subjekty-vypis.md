# Firmy a subjekty – Výpis

- **ID:** `business/muj-ucet-sUe/firmy-a-subjekty-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firmy-a-subjekty-vypis
- **Důvěryhodnost:** vysoká — text odpovídá 4 screenshotům stránky; drobné překlepy v textu („Inzertního“, „ZadáníPo přidání“) a mock data s vymyšlenými IČO.

## Shrnutí
Přehled firem a subjektů navázaných na přihlášený inzertní účet v ActiJobs Business (breadcrumb `ActiJobs · Účet · Subjekty a firmy`). Umožňuje přidat další firmu k účtu bez nové registrace a zobrazuje stav schvalovacího procesu každé firmy (aktivní / neaktivní / čeká na schválení / nebyla schválena). Firmy se přidávají do inzertního profilu, jehož jménem uživatel inzeruje nabídky.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (ActiJobs Business, účet „Můj účet“; na screenshotu uživatel `frantisek.navak`, notifikační zvon s badge `26`).
- Nepřihlášený uživatel tuto stránku nevidí (pouze veřejná hlavička/patička s odkazy Přihlášení/Registrace).
- Oprávnění k přidání firmy není na stránce specifikováno (akce `Přidat firmu` je dostupná přihlášenému uživateli).

## Obrazovky a stavy
Společný layout (všechny 4 screenshoty):
- Bílá hlavička s logem `ActiJobs Business` (vlevo), vpravo zvonek s červeným badge `26` a box uživatele `frantisek.navak` s ikonou osoby a hamburger menu.
- Breadcrumb `ActiJobs · Účet · Subjekty a firmy`.
- Světle teal/šedý horní pás s nadpisem `Přidejte si Vaši další firmu`, podtextem „Zde si můžete přidat vaše další firmy, aby jste nemuseli dělat na každou z nich registraci zvlášť. Firmy přidáte do inzertního profilu jehož jménem inzerujete nabídky“ a teal tlačítkem `+ Přidat firmu`.
- Seznam firem v bílé kartě s rádiusem: vlevo teal tučně název firmy, pod ním šedě `IČO: <číslo>`; vpravo badge. Hlavní firma má badge `Fakturační subjekt` (bílá outline s ikonou dokumentu), stavové badge `Aktivní` (světle teal, ikona check v kroužku) nebo `Neaktivní` (světle růžová, ikona zákazu).
- Pod řádkem firmy může být inline alert: červený `Firma nebyla schválena` s textem „Firmu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“; nebo oranžový `Firma byla odeslána ke schválení` s textem „Firma se schvaluje ve všední dny a trvá maximálně 48h“.
- Patička: odkaz `Staň se naším fanouškem` s FB ikonou; řádek odkazů `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; šedý `Copyright © 2015 ActiUnit s.r.o.` a logo `ActiUnit`.

Stavy:
1. **Výpis firem — jedna aktivní firma** (obr. 1): karta `Amrest a.s.`, `IČO: 89604977`, badge `Fakturační subjekt` + `Aktivní`.
2. **Více firem** (obr. 2): `Amrest a.s.` (89604977, Fakturační subjekt, Aktivní); `Google Czech Republic s.r.o.` (27604977, Neaktivní) + červený alert `Firma nebyla schválena`; `American restaurant s.r.o.` (37604977, Neaktivní) bez alertu; `USA Burger s.r.o.` (61604977, Neaktivní) + oranžový alert `Firma byla odeslána ke schválení`; `American s.r.o.` (53604977, Aktivní).
3. **Firma se schvaluje** (obr. 3): `Amrest a.s.` (Fakturační subjekt, Aktivní) + `Google Czech Republic s.r.o.` (Neaktivní) s oranžovým alertem `Firma byla odeslána ke schválení`.
4. **Firma neprošla schvalovacím procesem** (obr. 4): `Amrest a.s.` (Fakturační subjekt, Aktivní) + `Google Czech Republic s.r.o.` (Neaktivní) s červeným alertem `Firma nebyla schválena` a kontaktem na ověření.

## Uživatelský průběh (kroky)
1. Uživatel otevře `ActiJobs → Účet → Subjekty a firmy` → systém zobrazí výpis firem navázaných na účet a jejich stav.
2. Klik na `Přidat firmu` → přechod na stránku `Registrace nové firmy` (Dokončení registrace).
3. Klik na kartu firmy → otevření `Detailu firmy` (modal) s údaji a akcemi podle stavu.
4. Po odeslání nové firmy registrací → firma se objeví v seznamu jako `Neaktivní` s oranžovým alertem `Firma byla odeslána ke schválení` (schvaluje se ve všední dny, max. 48 h).
5. Schválení → badge se změní na `Aktivní` (alert zmizí).
6. Zamítnutí / nepodařilo se ověřit → badge `Neaktivní` + červený alert `Firma nebyla schválena` s e-mailem `overeni@actijobs.com` a telefonem `+420 123 456 789`.
7. Na pozadí: po přidání další firmy se vytvoří tiket na schválení, zda firma patří / je navázána na hlavní firmu.

## Formuláře, pole a tabulky
- Seznam firem (karty): sloupec vlevo `Název firmy` + `IČO`, vpravo badge `Fakturační subjekt` (jen hlavní firma) a stav `Aktivní`/`Neaktivní`; pod kartou případný inline alert (červený/oranžový).
- Tlačítko `+ Přidat firmu` v horním pásu.
- Žádná formulářová pole přímo na této stránce.

## Pravidla a validace
- Firma je `Aktivní` = zelený (teal) štítek; `Neaktivní` = červený (růžový) štítek.
- `Firma nebyla schválena` = červené upozornění s kontaktem na ověření (`overeni@actijobs.com`, `+420 123 456 789`).
- `Firma byla odeslána ke schválení` = oranžové upozornění; schvaluje se ve všední dny, max. 48 h.
- Po přidání další firmy se vytvoří tiket na schválení vazby firmy na hlavní firmu.
- Firma se nepřidává novou registrací, ale přidáním do inzertního profilu účtu.
- Maximální počet firem není uveden.

## Navigace a vazby
- Vstup: `ActiJobs → Účet → Subjekty a firmy`; tlačítko `Přidat firmu` → [Registrace nové firmy](registrace-nove-firmy.md).
- Klik na firmu → [Detail firmy](detail-firmy.md) (modal).
- Související: [Možnosti firmy](moznosti-firmy.md).
- Odkazy v patičce: Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.

## Data a entity
- Firma / subjekt: název, IČO, příznak `Fakturační subjekt` (hlavní firma), stav (`Aktivní` / `Neaktivní` / odeslána ke schválení / nebyla schválena), vazba na inzertní profil, vazba na účet.
- Tiket na schválení vazby firmy na hlavní firmu.
- Uživatelský účet (přihlášený uživatel), notifikace (badge 26).

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`:
1. **Firmy a subjekty – výpis** — `subjekty-vypis-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-vypis-v2.png — hlavička ActiJobs Business, breadcrumb, pás „Přidejte si Vaši další firmu“ + tlačítko „+ Přidat firmu“, jedna karta `Amrest a.s.`, `IČO: 89604977`, badge `Fakturační subjekt` + `Aktivní`, patička. Potvrzuje text (text uvádí „Amrest a.s. s IČO, štítky Fakturační subjekt a Aktivní a tlačítko Přidat firmu“).
2. **Firmy a subjekty – více firem** — `subjekty-vice-firem-v3.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-vice-firem-v3.png — pět firem (Amrest aktivní/fakturační; Google Czech Republic neaktivní + červený alert „Firma nebyla schválena“; American restaurant neaktivní; USA Burger neaktivní + oranžový alert „Firma byla odeslána ke schválení“; American s.r.o. aktivní). Potvrzuje text.
3. **Firmy a subjekty – firma se schvaluje** — `subjekty-schvaluje-v3.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-schvaluje-v3.png — Amrest a.s. aktivní + Google Czech Republic s.r.o. neaktivní s oranžovým alertem „Firma byla odeslána ke schválení / Firma se schvaluje ve všední dny a trvá maximálně 48h“. Potvrzuje text.
4. **Firmy a subjekty – firma neprošla schválením** — `subjekty-neprosla-v3.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/subjekty-neprosla-v3.png — Amrest a.s. aktivní + Google Czech Republic s.r.o. neaktivní s červeným alertem „Firma nebyla schválena“ + kontakt `overeni@actijobs.com`, `+420 123 456 789`. Potvrzuje text.

## Rozpory a otevřené otázky
- Text stránky obsahuje překlepy „Inzertního profilu“ (screenshot „inzertního profilu“) a „ZadáníPo přidání další firmy…“ (spojené nadpisy) — jde jen o formátování zdroje.
- V mocku jsou IČO firem zjevně vymyšlená (89604977, 27604977, 37604977, 61604977, 53604977) a firma „Amrest a.s.“ vs „American restaurant s.r.o.“; nejde o reálná data.
- Text popisuje stav „Firma neprošla schvalovacím procesem“, screenshot alert používá text „Firmu nebylo možné ověřit“ — tj. „neprošla“ = „nepodařilo se ověřit“.
- Není vysvětleno, kdo a kde schvaluje tiket (admin/backoffice), ani zda lze zamítnutou firmu znovu odeslat k ověření (patrně přes kontakt/support).
- Není vidět, zda je na kartu firmy možné kliknout celou plochu, nebo jen na název (detail se otevírá z výpisu firem).

## Poznámka pro kroková vizualizace
- Uzly: `Účet – Subjekty a firmy (výpis)` → `Registrace nové firmy` (tlačítko `Přidat firmu`) → `Detail firmy` (klik na firmu).
- Stavy karty firmy jako stavové uzly: `Aktivní` (s `Fakturační subjekt`), `Neaktivní`, `Neaktivní + Firma byla odeslána ke schválení`, `Neaktivní + Firma nebyla schválena`.
- Hrany: `Přidat firmu` → registrace; `Registrace` → nová firma `Neaktivní (odeslána ke schválení)`; schválení → `Aktivní`; zamítnutí → `Neaktivní (nebyla schválena)`; klik na firmu → `Detail firmy`.

## Tooling potřeba v Atrium
- Karta seznamu s badges (stavové štítky různých barev) a inline alert banery (červený/oranžový) vázané na stav entity.
- Model stavového automatu firmy (Aktivní / Neaktivní / Čeká na schválení / Nebyla schválena) a vazby na tiket schválení.
- Zobrazení breadcrumbu, horního pásu s CTA a patičky veřejné/Business šablony.
- Evidence mock dat odděleně od reálných pravidel (IČO, e-maily, telefony).
