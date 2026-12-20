# Výpis účtu – Okna transakcí

- **ID:** `admin/inzerenti-vap/vypis-uctu-okna-transakci`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/vypis-uctu-okna-transakci
- **Důvěryhodnost:** vysoká pro modaly samotné (13 čitelných renderovaných screenshotů + přesné texty); střední pro napojení na okolní obrazovky, protože stránka je jen výřez oken otevíraných z Výpisu účtu (`Výpis účtu – Transakce`) a plná dokumentace je v knize Účetnictví, kterou tento dossier neobsahuje.

## Shrnutí
Sada modálních oken „Detail transakce“ otevíraných z Výpisu účtu konkrétního inzerenta (knihovna/účetnictví). Řeší životní cyklus bankovní transakce: detail nespárované transakce, vyhledání objednávky, potvrzení přiřazení platby k objednávce (včetně varování při neshodě částek), ignorování transakce, zobrazení spárované/odchozí/ignorované transakce a obnovení ignorované transakce zpět do sekce Nespárované. Všechna okna jsou overlaye nad stránkou (šedé ztmavení pozadí), nemění layout stránky.

## Aktéři a oprávnění
- Uživatel admin/účetní (role s přístupem do `Účetnictví` / k inzerentovi — otevírá se z detailu inzerenta nebo z menu Možnosti). Přihlášený interní uživatel ActiJobs.
- Může: zobrazit detail transakce, vyhledat objednávku, spárovat transakci s objednávkou (nevratná akce po potvrzení), transakci ignorovat, spárovanou/odchozí transakci jen zavřít, ignorovanou transakci obnovit.
- Konkrétní role/separační práva nejsou na stránce uvedena (řeší kniha Účetnictví / oprávnění adminu).

## Obrazovky a stavy
Všech 13 obrazovek je modální karta „Detail transakce“: bílý zaoblený box na šedém poloprůhledném pozadí, v hlavičce vlevo tučný titulek **Detail transakce**, vpravo kulaté teal tlačítko s bílým křížkem (zavření), pod hlavičkou oddělující linka. Tělo je dvojice řádků „šedý label vlevo – hodnota vpravo (tučnější)“. Patička je světle šedý pruh s tlačítky.

1. **Nespárovaná transakce – detail** (obr. 1): kompletní seznam polí (viz Formuláře). Dole dvě tlačítka: vlevo bílé outline **Ignorovat** (teal text), vpravo plné teal **Spárovat**.
2. **Hledání objednávky – prázdné** (obr. 2): nahoře vyhledávací input s lupou a placeholderem („Č. objednávky, firma, ičo“; na screenshotu lupa překrývá začátek textu), pod ním prázdná bílá plocha, dole jediné outline tlačítko **Zpět**.
3. **Hledání objednávky – výsledky** (obr. 3): pod inputem seznam řádků oddělených linkou. Každý řádek: tučně číslo objednávky `CZ2030120234897`, pod ním 3 ikonové řádky – kalendář `16.03.2021 - 15:22`, budova `Dobra firma sro, IČO 24569874`, bankovka `55 695 Kč`. Dole **Zpět**.
4. **Potvrzení ignorování** (obr. 4): centrovaný dotaz „Opravdu si přejete tuto transakci ignorovat ?“, pod ním fialovo-vínový text „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnity“. Dole **Zpět** (outline) a **Ignorovat** (červeno-salmonové vyplněné tlačítko = destruktivní akce).
5. **Transakce byla ignorována** (obr. 7): success stav – světle teal kruh s teal fajfkou, text „Transakce byla úspěšně ignorována“, dole plné teal **Ok**.
6. **Přiřazení platby – souhrn** (obr. 5): dotaz „Opravdu si přejete přiřadit platbu k této objednávce ?“ + fialový podtitulek „Objednávka bude označena jako zaplacena a služby spuštěny“. Sekce **Objednávka** (světle šedý pruh): Číslo objednávky, Firma, IČO, Částka (modrá), Obsah. Sekce **Transakce** (šedý pruh): kompletní pole transakce, Částka modrá. Dole nezaškrtnutý checkbox „Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“ (přesně takto s překlepem na screenshotu), pod ním **Zpět** (outline) a **Přiřadit** (teal).
7. **Přiřazení platby – upozornění** (obr. 6): stejné jako stav 6, ale nahoře oranžový banner s výstražnou trojúhelníkovou ikonou a textem **Částky nesouhlasí**; částka objednávky (55 695 Kč) i částka transakce (15 262 Kč) jsou červené. Ostatní prvky shodné.
8. **Platba přiřazena** (obr. 8): success stav – fajfka v kruhu, text „K této objednávce byla přiřazena platba“, tučně číslo objednávky `CZ2030120234897`, fialový text „Objednávka byla označena jako zaplacena a služby spuštěny“, dole **Ok**.
9. **Detail spárované transakce** (obr. 9): nahoře sekce **Objednávka** (Číslo objednávky a Firma jako teal odkazy, IČO, Částka, Obsah), pod ní **Transakce** (kompletní pole). Dole jediné outline **Zavřít**.
10. **Detail odchozí transakce** (obr. 10): bez sekce Objednávka; transakční pole zkrácená (chybí Název účtu a Název banky). Dole jediné outline **Zavřít**.
11. **Detail ignorované transakce** (obr. 11): kompletní transakční pole jako nespárovaná, bez sekce Objednávka. Dole jediné outline **Obnovit**.
12. **Potvrzení obnovení** (obr. 12): „Opravdu si přejete obnovit tuto transakci ?“ + fialový text „Transakce bude přesunuta do sekce "Nespárované"“. Dole **Zpět** (outline) a **Obnovit** (teal).
13. **Transakce byla obnovena** (obr. 13): success fajfka, „Transakce byla úspěšně obnovena“, dole **Ok**.

## Uživatelský průběh (kroky)
### Nespárovaná transakce
1. Uživatel ve Výpisu účtu klikne na nespárovanou transakci → otevře se modal **Detail transakce** (stav 1, obr. 1).
2. **Větev Ignorovat:** klik **Ignorovat** → potvrzovací obrazovka „Opravdu si přejete tuto transakci ignorovat ?“ (obr. 4) → klik **Ignorovat** → success „Transakce byla úspěšně ignorována“ (obr. 7) → klik **Ok** → zavření modalu (transakce přejde mezi ignorované). Klik **Zpět** → návrat na detail transakce. Křížek kdykoli zavře modal.
3. **Větev Spárovat:** klik **Spárovat** → modal přepne na **Hledání objednávky** s prázdným inputem (obr. 2). Klik **Zpět** → návrat na detail nespárované transakce. Zavření křížkem → zavřeno.
4. Zadání hledaného výrazu (číslo objednávky / firma / IČO) → systém zobrazí seznam nalezených objednávek s částkou (obr. 3). Prázdný výsledek není vyobrazen.
5. Klik na nalezenou objednávku → potvrzovací modal **Přiřazení platby** (obr. 5). Pokud se částka transakce neshoduje s částkou objednávky, zobrazí se oranžový banner **Částky nesouhlasí** a obě částky červeně (obr. 6).
6. Uživatel zaškrtne „Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“ a klikne **Přiřadit** → success „K této objednávce byla přiřazena platba“, číslo objednávky, „Objednávka byla označena jako zaplacena a služby spuštěny“ (obr. 8) → **Ok** → zavření.
7. **Zpět** v potvrzovacím modalu → návrat na hledání/detail (přesný cíl není na screenshotu).

### Spárovaná / odchozí transakce
1. Klik na spárovanou transakci ve výpisu → modal s navázanou objednávkou (obr. 9), jen **Zavřít**.
2. Klik na odchozí transakci → modal bez objednávky (obr. 10), jen **Zavřít**.

### Ignorovaná transakce
1. Klik na ignorovanou transakci → modal s tlačítkem **Obnovit** (obr. 11).
2. Klik **Obnovit** → potvrzení „Opravdu si přejete obnovit tuto transakci ?“ + „Transakce bude přesunuta do sekce "Nespárované"“ (obr. 12).
3. **Obnovit** → success „Transakce byla úspěšně obnovena“ (obr. 13) → **Ok** → modal se zavře, transakce je zpět v sekci Nespárované. **Zpět** → návrat na detail ignorované transakce.

## Formuláře, pole a tabulky
**Pole detailu transakce (labely přesně):** Číslo účtu, Název účtu, Název banky, Částka, Datum zaúčtování, Datum stažení, Typ pohybu, ID operace, ID pokynu, Variabilní symbol, Specifický symbol, Konstantní symbol, Reference plátce, Upřesnění, Zpráva pro příjem.
- Příklad hodnot (mock): `230-2546123654/0100`, `Dobra firma`, `Creditas`, `55 695 Kč`, `16.03.2021 - 15:22`, `Okamžitá příchozí platba`, `2365214589745`, `5698471235684`, `4589653287`, `25612136548`, `2561`, `2561`, `?????`, `?????`.
- Odchozí transakce zobrazuje podmnožinu: Číslo účtu, Částka, Datum zaúčtování, Datum stažení, Typ pohybu, ID operace, ID pokynu, Variabilní symbol, Specifický symbol, Konstantní symbol, Reference plátce, Upřesnění, Zpráva pro příjem (bez Název účtu, Název banky, bez objednávky).

**Vyhledávací pole objednávky:** input s lupou, placeholder „Č. objednávky, firma, ičo“; výsledek = řádky s číslem objednávky, datem, firmou+IČO, částkou.

**Sekce Objednávka (v potvrzení i ve spárovaném detailu):** Číslo objednávky (`CZ2030120234897`), Firma (`Dobra firma sro`), IČO (`24569874`), Částka (`55 695 Kč`), Obsah (`PREMIUM, 50 000 AB`).

**Checkbox potvrzení:** „Potvrzuji, že jsem zkontrolovat všechny údaje a chci spárovat platbu s objednávkou (AKCE JE NEVRATNÁ)“ – v obou screenshotech (shoda i neshoda) nezaškrtnutý.

**Tlačítka podle stavu:**
| Stav | Levé tlačítko | Pravé tlačítko |
|---|---|---|
| Detail nespárované | Ignorovat (outline) | Spárovat (teal) |
| Hledání objednávky | – | Zpět (outline, centrované) |
| Potvrzení ignorování | Zpět (outline) | Ignorovat (salmon/red) |
| Potvrzení přiřazení | Zpět (outline) | Přiřadit (teal) |
| Potvrzení obnovení | Zpět (outline) | Obnovit (teal) |
| Detail spárované/odchozí | – | Zavřít (outline) |
| Detail ignorované | – | Obnovit (outline) |
| Success (ignorováno/přiřazeno/obnoveno) | – | Ok (teal, plná šířka) |

## Pravidla a validace
- Ignorovat lze podle varování jen transakce vrácené (vracíte) nebo převod prostředků ActiUnity (text na obrázku); dossier to parafrázuje jako „vrácené nebo nesedící na převod“ – viz Rozpory.
- Spárování je nevratné („AKCE JE NEVRATNÁ“), vyžaduje kontrolní checkbox; po přiřazení se objednávka označí jako zaplacena a spustí se služby.
- If částka transakce ≠ částka objednávky → oranžové upozornění „Částky nesouhlasí“ a obě částky červeně; spárování není tím blokované (tlačítko Přiřadit je vykreslené).
- Obnovení ignorované transakce přesune transakci do sekce „Nespárované“.
- Po úspěšné akci se nezavírá modal sám, ale zobrazí se success obrazovka s **Ok**.
- Zavření křížkem je dostupné ve všech stavech vč. potvrzovacích.
- Zda systém vyžaduje zaškrtnutí checkboxu před aktivací Přiřadit, není ze screenshotů jednoznačné (checkbox je nezaškrtnutý a tlačítko je vizuálně aktivní teal) – viz Rozpory.
- Ignorování i obnovení nemají v screenshotu u tlačítek žádný disabled stav.

## Navigace a vazby
- Vstup: Výpis účtu – Transakce (`vypis-uctu-transakce`, sekce Nespárované / Spárované / Odchozí / Ignorované) konkrétního inzerenta; otevírá se z detailu inzerenta nebo z menu Možnosti.
- Související dokumenty: `Výpis účtu – Transakce`, `Objednávky – Stavy`, kniha `Účetnictví`.
- Ze spárovaného detailu jsou Číslo objednávky a Firma teal odkazy (text je popisuje jako navázanou objednávku; cílové stránky nejsou v screenshotu vidět).
- Vše je modální overlay – po Zavřít/Ok/Zpět se uživatel vrací na výpis účtu (resp. předchozí krok v modalu).

## Data a entity
- **Transakce (bankovní):** číslo účtu, název účtu, banka, částka, datum zaúčtování, datum stažení, typ pohybu, ID operace, ID pokynu, variabilní/specifický/konstantní symbol, reference plátce, upřesnění, zpráva pro příjem, stav (nespárovaná / spárovaná / odchozí / ignorovaná).
- **Objednávka:** číslo (CZ…), firma, IČO, částka, obsah (např. `PREMIUM, 50 000 AB`), stav (po přiřazení zaplaceno, služby spuštěny).
- **Vazba:** transakce ↔ objednávka (spárování), příznak ignorování, historie/sekce výpisu.

## Obrázky (co na nich skutečně je)
1. **Detail nespárované transakce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-01.png – modal Detail transakce, 15 polí, tlačítka Ignorovat/Spárovat. Potvrzuje text.
2. **Hledání objednávky – prázdné** – `.../2026-11/ucet-okna-nesp-okno-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-02.png – input s lupou + prázdný seznam, Zpět. Potvrzuje text.
3. **Hledání objednávky – výsledky** – `.../2026-11/ucet-okna-nesp-okno-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-03.png – 3 řádky objednávky CZ2030120234897, 16.03.2021 - 15:22, Dobra firma sro, IČO 24569874, 55 695 Kč, Zpět. Potvrzuje text.
4. **Potvrzení ignorování transakce** – `.../2026-11/ucet-okna-nesp-okno-04.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-04.png – dotaz + text „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnity“, Zpět/Ignorovat. Rozchází se v parafrázi upozornění v dossieru.
5. **Transakce byla ignorována** – `.../2026-11/ucet-okna-nesp-okno-07.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-07.png – success fajfka, „Transakce byla úspěšně ignorována“, Ok. Potvrzuje text.
6. **Přiřazení platby – souhrn** – `.../2026-11/ucet-okna-nesp-okno-05.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-05.png – potvrzení, sekce Objednávka + Transakce, modré částky 55 695 Kč, checkbox (nezaškrtnutý), Zpět/Přiřadit. Potvrzuje text; navíc checkbox a modré částky (dossier je nevyjmenovává).
7. **Přiřazení platby – upozornění** – `.../2026-11/ucet-okna-nesp-okno-06.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-06.png – oranžový banner „Částky nesouhlasí“, částky objednávky 55 695 Kč a transakce 15 262 Kč červeně. Částečně se rozchází s textem „oranžové upozornění (částečná úhrada)“ – přesný text banneru je „Částky nesouhlasí“.
8. **Platba přiřazena** – `.../2026-11/ucet-okna-nesp-okno-08.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-nesp-okno-08.png – „K této objednávce byla přiřazena platba“, CZ2030120234897, „Objednávka byla označena jako zaplacena a služby spuštěny“, Ok. Potvrzuje text.
9. **Detail spárované transakce** – `.../2026-11/ucet-okna-spar-okno-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-spar-okno-01.png – sekce Objednávka (číslo a firma teal odkazy) + Transakce, tlačítko Zavřít. Potvrzuje text.
10. **Detail odchozí transakce** – `.../2026-11/ucet-okna-odch-okno-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ucet-okna-odch-okno-01.png – zkrácená pole transakce bez objednávky, Zavřít. Potvrzuje text; všimněte si, že mock má „Typ pohybu: Okamžitá příchozí platba“ i u odchozí.
11. **Detail ignorované transakce** – `.../2026-12/ucet-okna-ign-okno-01-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-okna-ign-okno-01-v2.png – plný detail transakce, jediné tlačítko Obnovit. Potvrzuje text.
12. **Potvrzení obnovení transakce** – `.../2026-12/ucet-okna-ign-okno-02-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-okna-ign-okno-02-v2.png – dotaz + „Transakce bude přesunuta do sekce "Nespárované"“, Zpět/Obnovit. Potvrzuje text.
13. **Transakce byla obnovena** – `.../2026-12/ucet-okna-ign-okno-03-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-okna-ign-okno-03-v2.png – fajfka, „Transakce byla úspěšně obnovena“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Text vs obr. 4:** dossier píše „upozorněním, že ignorovat lze jen transakce vrácené nebo nesedící na převod“; screenshot přesně: „Ignorovat by si měl pouze transakce, které vracíte nebo se jedná o převod prostředků ActiUnity“ (včetně gramatické chyby „by si měl“).
- **Text vs obr. 6:** dossier mluví o „oranžovém upozornění (částečná úhrada)“; screenshot má oranžový banner „Částky nesouhlasí“ a částky 55 695 Kč vs 15 262 Kč.
- **Checkbox u přiřazení:** na obr. 5 i 6 je checkbox nezaškrtnutý, přesto je tlačítko Přiřadit vykreslené jako aktivní teal. Není jasné, zda je checkbox povinný (validace při kliknutí) nebo jen potvrzovací. Text „(AKCE JE NEVRATNÁ)“ je na screenshotu.
- **Překlep v checkboxu:** „zkontrolovat“ místo „zkontroloval“.
- **Mock data nekonzistentní:** „Dobra firma“ (obr. 1) vs „Dobra firma sro“ (obr. 5/6/9); odchozí transakce má typ pohybu „Okamžitá příchozí platba“; částka objednávky v souhrnu 55 695 Kč vs Obsah „PREMIUM, 50 000 AB“.
- **Chybí screenshoty:** přechod z kliknutí na řádek výsledku hledání do potvrzení; prázdný výsledek hledání; kde přesně končí Zpět z potvrzovací obrazovky; jak vypadá samotný Výpis účtu – Transakce a jeho sekce (Nespárované/Spárované/…); zda lze otevřít detail objednávky/firmy z teal odkazů.

## Poznámka pro kroková vizualizace
Uzly/hrany:
- `Výpis účtu – Transakce (sekce Nespárované)` → klik na transakci → `Detail transakce – nespárovaná`.
- `Detail transakce – nespárovaná` → Klik Ignorovat → `Potvrzení ignorování` → Zpět → `Detail transakce – nespárovaná`; → Ignorovat → `Success: Transakce byla úspěšně ignorována` → Ok → `Výpis účtu (Ignorované)`.
- `Detail transakce – nespárovaná` → Klik Spárovat → `Hledání objednávky (prázdné)` → Zpět → `Detail transakce – nespárovaná`; → zadání dotazu → `Hledání objednávky (výsledky)`.
- `Hledání objednávky (výsledky)` → klik na objednávku → `Potvrzení přiřazení` (větev A: částky sedí; větev B: banner „Částky nesouhlasí“) → Zpět → `Hledání objednávky`; → zaškrtnout checkbox → Přiřadit → `Success: K této objednávce byla přiřazena platba` → Ok → `Výpis účtu (Spárované)`.
- `Výpis účtu – Transakce (Spárované)` → klik → `Detail spárované transakce` → Zavřít → zpět na výpis.
- `Výpis účtu – Transakce (Odchozí)` → klik → `Detail odchozí transakce` → Zavřít → zpět na výpis.
- `Výpis účtu – Transakce (Ignorované)` → klik → `Detail ignorované transakce` → Obnovit → `Potvrzení obnovení` → Zpět → detail; → Obnovit → `Success: Transakce byla úspěšně obnovena` → Ok → `Výpis účtu (Nespárované)`.
- Křížek (X) na kterémkoli modalu → `Výpis účtu` (zavření).

## Tooling potřeba v Atrium
- Model modálů/overlayů v rámci stránky (stack stavů jednoho dialogu: detail → hledání → potvrzení → success), ne jen jedno modální okno.
- Datové schéma transakce + objednávky a vazby M:N/1:1 včetně příznaků stavu (nespárovaná/spárovaná/odchozí/ignorovaná), aby šly vykreslit 4 varianty detailu.
- Validace a podmíněná UI pole (checkbox „AKCE JE NEVRATNÁ“, varování při neshodě částek, disabled/active tlačítka, destruktivní salmon tlačítko).
- Screenshot/visual diff a evidence „obr. → stav“ pro rozpory (text vs obrázek); cache mock hodnot.
- Krokový editor s větvením (ignorovat vs spárovat; shoda vs neshoda částek) a success terminálními uzly.
