# Detail inzerenta – Subjekty

- **ID:** `admin/inzerenti-vap/detail-inzerenta-subjekty`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-subjekty
- **Důvěryhodnost:** střední (text + 1 plnohodnotný screenshot; obrazovka je čitelná, ale text v „Poznámkách“ tvrdí překlep „Ičo“, který na screenshotu nevidím – vidím „IČO:“; jeden neaktivní subjekt na screenshotu nemá žádný pruh, přestože text tvrdí, že neaktivní firmy mají vždy červený nebo oranžový pruh)

## Shrnutí
Tab **Subjekty** v administraci inzerenta (Admin → Inzerenti → Detail inzerenta → Subjekty) zobrazuje seznam firem registrovaných pod účtem konkrétního inzerenta. Slouží k přehledu stavu ověření/schválení jednotlivých firem, označení fakturačního subjektu a k založení další firmy tlačítkem **Přidat firmu**. Otevírá se z detailu inzerenta nebo z menu **Možnosti** inzerenta.

## Aktéři a oprávnění
- **Admin (interní uživatel administrace)** – vidí celý seznam subjektů inzerenta, může přidat firmu (registrace další firmy k účtu) a přes firmu vstoupit do detailu firmy s akcemi aktivace / deaktivace / smazání. Oprávnění vyplývá z kontextu administrace (levé menu Dashboard, Tikety, Inzerenti, Inzerce, Promo kódy, Editace položek, Nastavení).
- **Inzerent / firma** – na této obrazovce není; obrazovka je čistě admin pohled.
- Text neuvádí žádné omezení rolí v rámci adminu (žádné „read-only“ role).

## Obrazovky a stavy
### 1. Výpis firem (výchozí stav tabu Subjekty) – Obr. 1
- **Hlavička:** vlevo „Logo napis“, uprostřed drobný breadcrumb/heading „Inzerenti - Detail inzerenta - Subjekty“, vpravo odkazy „Oznámení“ a „Odhlášení“.
- **Levé menu:** Dashboard, Tikety, **Inzerenti** (aktivní, teal pruh s bílým textem), Inzerce, Promo kódy, Editace položek, Nastavení.
- **Obsah:** šedý horní pás s breadcrumbem „Inzerenti · Detail inzerenta · Subjekty“ a velkým teal tlačítkem **„+ Přidat firmu“** uprostřed. Pod ním karta se seznamem 5 firem oddělených linkami. Každá firma: název (teal, tučně) + „IČO: <číslo>“ (šedě), vpravo štítek stavu.
  - **Amrest a.s.** – IČO 89604977; štítek **Fakturační subjekt** (bílý/šedý s ikonou dokumentu) + zelený štítek **Aktivní** (fajfka).
  - **Google Czech Republic s.r.o.** – IČO 27604977; červený štítek **Neaktivní** (prohibition ikona) + pod řádkem červený pruh s ikonou vykřičníku: nadpis **„Firma nebyla schválena“**, text „Firmu nebylo moŽé ověřit. Kontaktuje nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“
  - **American restaurant s.r.o.** – IČO 37604977; červený štítek **Neaktivní**, **bez pruhu**.
  - **USA Burger s.r.o.** – IČO 61604977; červený štítek **Neaktivní** + oranžový pruh s ikonou „i“: nadpis **„Firma byla odeslána ke schválení“**, text „Firma se schvaluje ve všední dny a trvá maximálně 48h“.
  - **American s.r.o.** – IČO 53604977; zelený štítek **Aktivní**.
- Vizuální styl: bílé karty na světle šedomodrém pozadí, teal akcent (#0f8f8f přibližně), zaoblené štítky, červené pruhy světle růžové, oranžové pruhy světle oranžové.

### 2. Stavy firmy (z textu, bez samostatných screenshotů)
- **Aktivní** – zelený štítek „Aktivní“ (stejný v seznamu i v detailu firmy).
- **Neaktivní** – červený štítek „Neaktivní“; může mít:
  - červený pruh „Firma nebyla schválena“ (ověření selhalo, kontakt overeni@actijobs.com / +420 123 456 789),
  - oranžový pruh „Firma byla odeslána ke schválení“ (schvaluje se ve všední dny, max. 48 h),
  - nebo žádný pruh (viz Obr. 1 – American restaurant s.r.o.).
- **Fakturační subjekt** – štítek/označení firmy, která je výchozí pro fakturaci.

## Uživatelský průběh (kroky)
1. Admin otevře **Inzerenti → Detail inzerenta → záložka Subjekty** (případně přes menu **Možnosti** inzerenta) → systém zobrazí breadcrumb, tlačítko „Přidat firmu“ a seznam firem pod účtem → uživatel vidí stav každé firmy (Aktivní/Neaktivní, případně pruh s důvodem/čekáním).
2. Admin klikne na **„+ Přidat firmu“** → otevře se **Registrace nové firmy** (registrace další firmy k účtu inzerenta) → po dokončení se firma objeví v seznamu subjektů (pravděpodobně jako neaktivní/čeká na schválení – text to explicitně neříká).
3. Admin klikne na **konkrétní firmu** (název „Firma“) → otevře se **Detail firmy** s možnostmi **aktivace, deaktivace nebo smazání** (shodné s knihou Firmy a subjekty).
4. V detailu firmy admin zvolí **deaktivaci / aktivaci / smazání** → chování je dokumentováno v knihách Detail firmy / Možnosti firmy (zde jen odkazy).
5. Vrácení zpět: breadcrumb „Inzerenti · Detail inzerenta · Subjekty“ vede na detail inzerenta.

## Formuláře, pole a tabulky
- Žádný formulář na této obrazovce (jen seznam + tlačítko).
- **Akce:** „+ Přidat firmu“ (otevře Registraci nové firmy); klik na firmu (otevře Detail firmy).
- **Seznam firem (karty):** sloupce/položky = název firmy, IČO, případně štítek „Fakturační subjekt“, stav „Aktivní“/„Neaktivní“, případně pruh s důvodem (červený/oranžový).
- Formulář registrace nové firmy a detail firmy jsou popsány na odkazovaných stránkách (zde nejsou).

## Pravidla a validace
- Firma může být vázána na účet inzerenta; jedna z firem může být označena jako **Fakturační subjekt** (výchozí pro fakturaci).
- Firma ve stavu „Firma byla odeslána ke schválení“ se schvaluje **ve všední dny, max. 48 h** (text pruhu).
- Firma ve stavu „Firma nebyla schválena“ nese kontakt na `overeni@actijobs.com` a telefon `+420 123 456 789`.
- V detailu firmy lze firmu aktivovat, deaktivovat nebo smazat (odkaz na dokumentaci Firmy a subjekty).
- Žádná validace vstupu na této obrazovce není.

## Navigace a vazby
- **Přidat firmu** → `muj-ucet-sUe/page/registrace-nove-firmy` (Registrace nové firmy).
- **Firma** → `muj-ucet-sUe/page/detail-firmy` (Detail firmy), dále `moznosti-firmy`.
- Kniha **Firmy a subjekty** (`muj-ucet-sUe/chapter/firmy-a-subjekty`).
- Související: **Detail inzerenta – Stavy**, **Možnosti inzerenta**.
- Levé menu: Dashboard, Tikety, Inzerenti, Inzerce, Promo kódy, Editace položek, Nastavení.

## Data a entity
- **Inzerent (účet)** – vlastník firem.
- **Firma / Subjekt** – název, IČO, stav (Aktivní/Neaktivní), příznak Fakturační subjekt, stav schvalování (nevyřčený/odesláno ke schválení/neschváleno), text důvodu, timeout 48 h na schválení.
- **Fakturační subjekt** – odvozený příznak firmy.

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – Subjekty** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-subjekty-vypis.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-subjekty-vypis.png
   - Zobrazuje admin rozhraní: hlavička „Logo napis / Inzerenti - Detail inzerenta - Subjekty / Oznámení Odhlášení“, levé menu s aktivní položkou Inzerenti, breadcrumb „Inzerenti · Detail inzerenta · Subjekty“, tlačítko „+ Přidat firmu“ a 5 firem: Amrest a.s. (IČO 89604977, Fakturační subjekt + Aktivní), Google Czech Republic s.r.o. (IČO 27604977, Neaktivní + červený pruh „Firma nebyla schválena“ / „Firmu nebylo moŽé ověřit. Kontaktuje nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“), American restaurant s.r.o. (IČO 37604977, Neaktivní, bez pruhu), USA Burger s.r.o. (IČO 61604977, Neaktivní + oranžový pruh „Firma byla odeslána ke schválení“ / „Firma se schvaluje ve všední dny a trvá maximálně 48h“), American s.r.o. (IČO 53604977, Aktivní).
   - **Potvrzuje text** v náhledu seznamu (breadcrumb, tlačítko, štítky, pruhy), ale **rozchází se** v těchto bodech: (a) text Poznámky tvrdí „Ičo místo IČO“ – na obrázku je „IČO:“; (b) text tvrdí, že u neaktivních firem se zobrazuje červený nebo oranžový pruh – American restaurant s.r.o. je Neaktivní bez pruhu; (c) text popisuje akci „Fakturační subjekt“ jako akci, na obrázku je to jen štítek/odznak u aktivní firmy.

## Rozpory a otevřené otázky
- **Překlep „Ičo vs IČO“**: textová poznámka tvrdí „Ičo místo IČO“ i v červeném pruhu („Firmu nebylo moŽé ověřit … a Ičo místo IČO“), ale červený pruh na screenshotu žádné „Ičo“ neobsahuje (jen text o ověření) a v seznamu je vidět „IČO:“. Možná starší verze screenshotu/textu.
- **American restaurant s.r.o.** je Neaktivní bez vysvětlujícího pruhu, ačkoli text říká, že neaktivní firmy mají pruh červený nebo oranžový.
- Text odkazuje na „Možnosti inzerenta“ a „Detail inzerenta – Stavy“ – nejsou součástí této stránky.
- Není jasné, zda je celá karta firmy klikatelná, nebo jen název (na obrázku není hover/odkaz vidět; název je teal).
- Není popsáno, co se stane po registraci nové firmy (jaký stav dostane) ani jaké jsou podmínky pro „Fakturační subjekt“ (jen jedna firma? lze přepnout?).

## Poznámka pro krokovou vizualizaci
- `Admin – Detail inzerenta` → klik tab **Subjekty** → `Tab Subjekty – Výpis firem` (breadcrumb + „+ Přidat firmu“ + karty firem se štítky Aktivní/Neaktivní, Fakturační subjekt, případně pruh „Firma byla odeslána ke schválení“ / „Firma nebyla schválena“).
- `Výpis firem` → klik **+ Přidat firmu** → `Registrace nové firmy`.
- `Výpis firem` → klik **Firma** → `Detail firmy` → akce `Aktivovat / Deaktivovat / Smazat` (dokumentováno jinde).
- `Výpis firem` → breadcrumb `Detail inzerenta` → zpět na detail inzerenta.
- Větev stavu: `Firma Neaktivní` → (a) pruh oranžový „Firma byla odeslána ke schválení“ (čeká max. 48 h ve všední dny) / (b) pruh červený „Firma nebyla schválena“ (kontakt overeni@actijobs.com, +420 123 456 789) / (c) bez pruhu.

## Tooling potřeba v Atrium
- Stromová navigace admin sekcí (levé menu + breadcrumb) a tab strip v detailu inzerenta.
- Karty entit se stavovými štítky (barevné varianty: zelená Aktivní, červená Neaktivní, šedá Fakturační subjekt) a rozbalovacími inline pruhy (červený chybový, oranžový čekající) s odkazem/mailem/telefonem.
- Akční tlačítko v hlavičce sekce (Přidat firmu) a karta firmy jako odkaz na detail firmy.
- Vazby na dokumentované podstránky (registrace firmy, detail firmy, možnosti firmy).
