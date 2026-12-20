# Objednávka

- **ID:** `business/nakup-sluzeb/objednavka`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka
- **Důvěryhodnost:** nízká až střední – 7 screenshotů ukazuje různé stavy bloku `Objednávka` (výběry, aktivní/končící členství, kompenzace AB, „Máte maximální možné členství“), ale textové popisy k obrázkům nesedí: „Základní varianta“ popisuje `Balíček členství, Délka a cena` (screenshot má vyplněné PREMIUM + 15 000 AB, žádnou Délku), „Bez ActiBonů (0 AB)“ ukazuje ve skutečnosti 120 000 AB s členstvím zdarma, „S ActiBony (5 000 AB, 365 dní)“ ukazuje aktivní PREMIUM, maximální členství a prázdné ActiBony.

## Shrnutí
Blok `Objednávka` na stránce Nákup služeb – volba členství (balíčku) a počtu ActiBonů, s cenami a možností položky odebrat košem. Obsah bloku se mění podle zvoleného balíčku a podle stavu aktivního/končícího členství uživatele: zobrazuje se banner aktivního členství (růžový) nebo končícího členství (oranžový), upozornění na aktivaci vyššího členství s kompenzací 5 600 AB, stav `Máte maximální možné členství`, nebo běžné selecty `Členství` a `AktiBony`. Cena se dopočítává včetně DPH a musí se shodovat se souhrnem i rekapitulací.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (blok objednávky na stránce Nákup služeb; screenshoty jsou výřezy komponenty bez hlavičky).
- Uživatel může měnit členství a počet ActiBonů, odebírat položky košem, otevřít `Ceník`.
- Dostupné členství se odvíjí od aktuálního členství uživatele: nelze objednat nižší členství, dokud stávající nevyprší; při aktivaci vyššího členství se kompenzují AB; u nejvyššího členství (`Máte maximální možné členství`) nelze členství změnit.

## Obrazovky a stavy
### Stav 1 – „Základní varianta“ / obrázek 1 `aLJimage.png` (text: základní varianta – výběr Balíček členství, Délka a cena)
- Karta `Objednávka`, vpravo nahoře teal outlined tlačítko `Ceník` (ikona dokumentu).
- `Členství`: select s ikonou průkazky, vybráno `PREMIUM`, šedý podřádek `Neomezený Silver, 30 000 AB, Významný zaměstnavatel...`, šipka dolů. Vpravo oddělená cenová část: `15 999 Kč`, pod tím fialově `- 20%` a přeškrtnutá šedá cena `19 999 Kč`; vpravo ikona koše.
- `AktiBony`: select s ikonou diamantu, vybráno `15 000 AB`, cena `14 999 Kč`, ikona koše.
- Žádné pole `Délka`.

### Stav 2 – „Bez ActiBonů“ / obrázek 2 `Vucimage.png` (text: 0 AB, cena jen členství)
- Karta `Objednávka` + `Ceník`.
- `Členství`: `PREMIUM`, podřádek `Neomezený Silver, 30 000 AB, Významný zaměstnavatel atp.`; místo ceny a koše světle teal badge `Zdarma` (bez koše).
- `AktiBony`: vybráno `120 000 AB`, podřádek `O 30% výhodnější, členství PREMIUM zdarma`, cena `95 999 Kč`, ikona koše.
- (Screenshot neodpovídá textu „0 AB“ – naopak ukazuje balíček 120 000 AB, u kterého je členství PREMIUM zdarma.)

### Stav 3 – „S ActiBony“ / obrázek 3 `2Wtimage.png` (text: balíček + 5 000 AB, doba 365 dní)
- Růžový (světle pink) banner nahoře: ikona průkazky, `Aktivní členství PREMIUM` + teal info ikona ⓘ; pod tím `Vyprší za 321 dní 23.07.2025 v 1:59`.
- Karta `Objednávka` + `Ceník`.
- `Členství`: místo selectu box s ikonou smajlíka a textem `Máte maximální možné členství`.
- `AktiBony`: select s ikonou diamantu, placeholder `- Vyberte ActiBony -`, šipka dolů.
- (Screenshot neodpovídá textu – žádné 5 000 AB, žádná doba 365 dní; jde o stav aktivního PREMIUM s maximálním členstvím.)

### Stav 4 – „Varianta 1“ / obrázek 4 `ea1image.png`
- Růžový banner: `Aktivní členství TRIO` ⓘ, `Vyprší za 100 dní 23.07.2025 v 1:59`.
- Karta `Objednávka` + `Ceník`.
- Šedý informační pruh s černou ikonou ⓘ: `Aktivace vyššího členství`; pod tím `Při aktivaci vyššího členství Vám vykompenzujeme 5600 ActiBonů. 56 AB za každý zbývající den stávajícího členství.`
- `Členství`: select placeholder `- Vyberte členství -` (prázdné).
- `AktiBony`: select placeholder `- Vyberte ActiBony -` (prázdné).

### Stav 5 – „Varianta 2“ / obrázek 5 `Aw0image.png`
- Růžový banner: `Aktivní členství MAXI` ⓘ, `Vyprší za 321 dní 23.07.2025 v 1:59`.
- Karta `Objednávka` + `Ceník`.
- `Členství`: box se smajlíkem `Máte maximální možné členství` (bez info pruhu o aktivaci vyššího členství).
- `AktiBony`: select placeholder `- Vyberte ActiBony -`.

### Stav 6 – „Varianta 3“ / obrázek 6 `Xzximage.png`
- Oranžový (peach) banner: ikona průkazky, `Končící členství CLASSIC` ⓘ; `Vyprší za 29 dní 23.07.2025 v 1:59. Prodlužte si ho nebo aktivujte vyšší a získejte bonusové AB. Nižší členství bude možné objednat až po vypršení členství stávajícího.`
- Karta `Objednávka` + `Ceník`.
- Šedý info pruh `Aktivace vyššího členství`: `Při aktivaci vyššího členství Vám vykompenzujeme 5600 ActiBonů. 56 AB za každý zbývající den stávajícího členství.`
- `Členství`: select placeholder `- Vyberte členství -`.
- `AktiBony`: select placeholder `- Vyberte ActiBony -`.

### Stav 7 – „Varianta 4“ / obrázek 7 `YHBimage.png`
- Oranžový banner: `Končící členství MAXI` ⓘ; `Vyprší za 29 dní 23.07.2025 v 1:59. Prodlužte si ho nebo aktivujte vyšší a získejte bonusové AB. Nižší členství bude možné objednat až po vypršení členství stávajícího.`
- Karta `Objednávka` + `Ceník`.
- Šedý info pruh `Aktivace vyššího členství` se stejným textem o kompenzaci 5600 AB.
- `Členství`: select placeholder `- Vyberte členství -`.
- `AktiBony`: select placeholder `- Vyberte ActiBony -`.
- Pozn.: MAXI se v obrázku 5 tváří jako maximální členství (`Máte maximální možné členství`), ale v obrázku 7 (končící MAXI) se přesto zobrazuje pruh `Aktivace vyššího členství` – vnitřní nekonzistence mockupu.

## Uživatelský průběh (kroky)
1. Uživatel otevře Nákup služeb → blok `Objednávka` podle jeho aktuálního členství zobrazí banner (aktivní růžový / končící oranžový / žádný) a odpovídající volbu členství.
2. Bez aktivního členství (nebo pokud lze měnit) uživatel otevře select `Členství` a vybere balíček → zobrazí se jeho cena (případně přeškrtnutá původní cena a fialová sleva `- 20%`) a ikona koše; cena se propíše do souhrnu.
3. U balíčku, který obsahuje členství zdarma (např. 120 000 AB „O 30% výhodnější, členství PREMIUM zdarma“), se u členství zobrazí badge `Zdarma` a nelze ho košem odebrat.
4. Uživatel otevře select `AktiBony`, vybere počet ActiBonů (např. `15 000 AB` za `14 999 Kč`, `120 000 AB` za `95 999 Kč`) → cena se přepočítá; položku lze odebrat košem.
5. Stav aktivního členství (PREMIUM/TRIO/MAXI): banner `Aktivní členství <TIER>` s `Vyprší za <X> dní <datum> v 1:59`; u TIER (TRIO) se zobrazí info pruh `Aktivace vyššího členství` s kompenzací 5 600 AB (56 AB za každý zbývající den); u MAXI (PREMIUM/MAXI na 321 dní) se zobrazí `Máte maximální možné členství` bez možnosti výběru členství.
6. Stav končícího členství (CLASSIC/MAXI, 29 dní): oranžový banner `Končící členství <TIER>` s výzvou prodloužit/aktivovat vyšší a upozorněním, že nižší členství lze objednat až po vypršení stávajícího; zobrazí se info pruh o aktivaci vyššího členství a selecty `Členství` / `AktiBony`.
7. Uživatel klikne `Ceník` → přehled ceníku.
8. Změny v bloku `Objednávka` se okamžitě propíší do souhrnu (DPH 21 %, celková cena) a následně do rekapitulace objednávky.

## Formuláře, pole a tabulky
- `Členství` – select (ikona průkazky), placeholder `- Vyberte členství -`; vybraná hodnota např. `PREMIUM` + popis balíčku (`Neomezený Silver, 30 000 AB, Významný zaměstnavatel...`), cena, případně přeškrtnutá původní cena + `- 20%`, koš; nebo box `Máte maximální možné členství` (smajlík); nebo badge `Zdarma`.
- `AktiBony` – select (ikona diamantu), placeholder `- Vyberte ActiBony -`; vybraná hodnota např. `15 000 AB` (`14 999 Kč`), `120 000 AB` (`95 999 Kč`, podřádek `O 30% výhodnější, členství PREMIUM zdarma`), koš.
- Hlavička karty: `Objednávka` + tlačítko `Ceník`.
- Bannery stavu členství: růžový `Aktivní členství <TIER>` / oranžový `Končící členství <TIER>` s textem `Vyprší za <X> dní <datum> v 1:59` a info ikonou ⓘ.
- Info pruh `Aktivace vyššího členství` (šedý, ikona ⓘ) s textem o kompenzaci 5 600 AB / 56 AB za každý zbývající den.

## Pravidla a validace
- Cena se dopočítává včetně DPH 21 %; částka se musí shodovat se souhrnem i s rekapitulací (poznámka pro vývoj).
- Aktivní členství: `Vyprší za <X> dní <datum> v 1:59`.
- Při aktivaci vyššího členství se kompenzuje 5 600 ActiBonů, tj. 56 AB za každý zbývající den stávajícího členství (příklad: 100 dní × 56 = 5 600 AB).
- Nižší členství lze objednat až po vypršení stávajícího členství (text oranžového banneru).
- U nejvyššího členství (MAXI / aktivní PREMIUM v ukázce) se zobrazuje `Máte maximální možné členství` a nelze vybírat členství.
- Balíček ActiBonů může obsahovat členství `Zdarma` (bez koše).
- Sleva na členství se zobrazuje jako `- 20%` a přeškrtnutá původní cena (19 999 Kč → 15 999 Kč).
- Odebrání položky košem (členství, ActiBony) kromě `Zdarma` položky.
- Ceník: tier názvy dle screenshotů: CLASSIC, TRIO, PREMIUM, MAXI (SOLO je na stránce speciálních slev).

## Navigace a vazby
- Související stránky: `Výběr ActiBonů` (`/books/nakup-sluzeb/page/objednavka-vyber-actibonu`), `Výběr členství` (`/books/nakup-sluzeb/page/objednavka-vyber-clenstvi`), `Ceník` (`/books/cenik/page/prehled`).
- Je součástí stránky `Nákup služeb`; navazuje na `Souhrn` a `Rekapitulaci objednávky`.

## Data a entity
- **Členství (tier):** PREMIUM (19 999 Kč, sleva −20 % = 15 999 Kč; `Neomezený Silver, 30 000 AB, Významný zaměstnavatel...`), TRIO, CLASSIC, MAXI; stav: aktivní / končící / maximální; expirace (`23.07.2025 v 1:59`, zbývá 321 / 100 / 29 dní).
- **ActiBony:** `15 000 AB` (14 999 Kč), `120 000 AB` (95 999 Kč, `O 30% výhodnější, členství PREMIUM zdarma`); balíček může zahrnovat členství zdarma.
- **Kompenzace AB:** 5 600 AB (56 AB za každý zbývající den stávajícího členství).
- **Sleva:** −20 % na členství (přeškrtnutá původní cena).

## Obrázky (co na nich skutečně je)
1. **Objednávka – základ** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/aLJimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/aLJimage.png (contact sheet: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/nakup-sluzeb/objednavka-contact.jpg`)
   - Karta `Objednávka` + `Ceník`: `Členství` vybráno `PREMIUM` (`Neomezený Silver, 30 000 AB, Významný zaměstnavatel...`), cena `15 999 Kč`, fialově `- 20%`, přeškrtnuto `19 999 Kč`, koš; `AktiBony` vybráno `15 000 AB`, `14 999 Kč`, koš.
   - **Rozchází se s textem:** text popisuje „výběr Balíček členství, Délka a cena“ – screenshot nemá pole `Délka` ani prázdný základní výběr; ukazuje už vyplněné PREMIUM se slevou a 15 000 AB.
2. **Objednávka – bez ActiBonů** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Vucimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Vucimage.png
   - Karta `Objednávka` + `Ceník`: `Členství` `PREMIUM` (`Neomezený Silver, 30 000 AB, Významný zaměstnavatel atp.`) se světle teal badge `Zdarma`; `AktiBony` `120 000 AB` (`O 30% výhodnější, členství PREMIUM zdarma`), `95 999 Kč`, koš.
   - **Rozchází se s textem:** text říká „uživatel nezvolil žádné ActiBony (0 AB) – cena obsahuje jen členství“; screenshot naopak ukazuje vybraný balíček 120 000 AB (95 999 Kč) a členství zdarma.
3. **Objednávka – s ActiBony** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/2Wtimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/2Wtimage.png (shodný obrázek i na stránce `Objednávka - Výběr actibonů`)
   - Růžový banner `Aktivní členství PREMIUM` ⓘ `Vyprší za 321 dní 23.07.2025 v 1:59`; karta `Objednávka` + `Ceník`; `Členství` box se smajlíkem `Máte maximální možné členství`; `AktiBony` placeholder `- Vyberte ActiBony -`.
   - **Rozchází se s textem:** text říká „zvolený balíček i počet ActiBonů (zde 5 000 AB), doba trvání 365 dní“; screenshot nemá žádné vybrané ActiBony (placeholder) ani 5 000 AB, čas je 321 dní (ne 365) a členství je maximální.
4. **Objednávka – varianta 1** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ea1image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ea1image.png
   - Růžový banner `Aktivní členství TRIO` ⓘ `Vyprší za 100 dní 23.07.2025 v 1:59`; karta `Objednávka` + `Ceník`; šedý info pruh `Aktivace vyššího členství` (`Při aktivaci vyššího členství Vám vykompenzujeme 5600 ActiBonů. 56 AB za každý zbývající den stávajícího členství.`); selecty `Členství` a `AktiBony` prázdné.
   - Potvrzuje existenci stavu aktivního členství + kompenzace AB (text to zmiňuje jen jako „Další varianty“). Doplňuje vzorec 56 AB/den.
5. **Objednávka – varianta 2** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Aw0image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Aw0image.png
   - Růžový banner `Aktivní členství MAXI` ⓘ `Vyprší za 321 dní 23.07.2025 v 1:59`; `Objednávka` + `Ceník`; `Členství` `Máte maximální možné členství`; `AktiBony` placeholder.
   - Potvrzuje stav maximálního členství u MAXI; rozpor s obrázkem 7 (končící MAXI s pruhem Aktivace vyššího členství).
6. **Objednávka – varianta 3** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Xzximage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Xzximage.png
   - Oranžový banner `Končící členství CLASSIC` ⓘ `Vyprší za 29 dní 23.07.2025 v 1:59. Prodlužte si ho nebo aktivujte vyšší a získejte bonusové AB. Nižší členství bude možné objednat až po vypršení členství stávajícího.`; `Objednávka` + `Ceník`; info pruh `Aktivace vyššího členství` (5600 AB / 56 AB za den); prázdné selecty.
   - Doplňuje pravidlo o nižším členství až po vypršení a oranžový banner končícího členství.
7. **Objednávka – varianta 4** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/YHBimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/YHBimage.png
   - Oranžový banner `Končící členství MAXI` ⓘ `Vyprší za 29 dní 23.07.2025 v 1:59. ...`; `Objednávka` + `Ceník`; info pruh `Aktivace vyššího členství`; prázdné selecty.
   - Stejná struktura jako varianta 3, jen tier MAXI. **Vnitřní rozpor:** MAXI je jinde prezentováno jako maximální členství, přesto zde nabízí „Aktivace vyššího členství“.

## Rozpory a otevřené otázky
- **Obr. 1 „Základní varianta“ vs. text:** text `Balíček členství, Délka a cena` – screenshot nemá `Délku` a je vyplněný (PREMIUM −20 %, 15 000 AB).
- **Obr. 2 „Bez ActiBonů“ vs. text:** text 0 AB / cena jen členství – screenshot 120 000 AB (95 999 Kč) + členství PREMIUM `Zdarma`.
- **Obr. 3 „S ActiBony“ vs. text:** text 5 000 AB / 365 dní – screenshot aktivní PREMIUM, `Máte maximální možné členství`, prázdné `- Vyberte ActiBony -`, 321 dní.
- **MAXI jako maximum vs. aktivace vyššího členství:** obr. 5 (`Aktivní členství MAXI` → `Máte maximální možné členství`) vs. obr. 7 (`Končící členství MAXI` → info pruh `Aktivace vyššího členství`).
- **Doba/„Délka“:** text zmiňuje `Délka` a 365 dní; screenshoty ukazují jen expiraci `Vyprší za X dní <datum> v 1:59`, nikde pole pro výběr doby trvání.
- **Čas „v 1:59“** je na všech screenech stejný a datum 23.07.2025; jde o mockup data.
- **Názvy tierů:** PREMIUM / TRIO / CLASSIC / MAXI vs. na stránce speciálních slev SOLO / TRIO / CLASSIC; vztah PREMIUM vs. MAXI (které je vyšší?) není jasný – v obr. 5 je MAXI maximum, v obr. 3 je PREMIUM maximum.
- Chybí popis, jak se vybírá konkrétní členství (select hodnoty a jejich ceny), a zda lze měnit členství během aktivního.
- Chybí stav „žádné členství“ s prázdnými selecty bez banneru (možná odpovídá default stavu na stránce Nákup služeb).

## Poznámka pro krokovou vizualizaci
- `Nákup služeb → Blok Objednávka (bez aktivního členství) → Select Členství → Výběr balíčku (PREMIUM 19 999 Kč, sleva −20 % → 15 999 Kč) → Cena + koš`.
- `Blok Objednávka → Select AktiBony → Výběr balíčku (15 000 AB / 14 999 Kč; 120 000 AB / 95 999 Kč, členství PREMIUM zdarma) → Přepočet ceny`.
- `Balíček s členstvím zdarma (120 000 AB) → Členství PREMIUM badge „Zdarma“ (bez koše)`.
- `Aktivní členství (banner „Aktivní členství PREMIUM“) → Členství „Máte maximální možné členství“ (nelze měnit) → Vybrat AktiBony`.
- `Aktivní členství TRIO (100 dní) → Info pruh „Aktivace vyššího členství“ (kompenzace 5600 AB = 56 AB/den) → Vybrat vyšší členství`.
- `Končící členství CLASSIC/MAXI (29 dní, oranžový banner) → Výběr členství (nižší až po vypršení, prodloužení nebo vyšší s bonusem) → Info pruh Aktivace vyššího členství`.
- `Blok Objednávka → Klik koš u položky → Odebrání položky → Přepočet souhrnu`.
- `Blok Objednávka → Klik Ceník → Přehled ceníku`.

## Tooling potřeba v Atrium
- Komponenta objednávky s selecty členství a ActiBonů (ikona, popis, cena, přeškrtnutá cena, sleva %, koš, badge `Zdarma`).
- Stavové bannery členství (aktivní růžový / končící oranžový) s tierem, expirací `Vyprší za X dní <datum> v 1:59`, info ⓘ a texty o prodloužení/vyšším členství/bonusech.
- Info pruh o kompenzaci AB (5600 AB / 56 AB za den) a stav `Máte maximální možné členství`.
- Pravidla: zákaz nižšího členství před vypršením, maximální tier, kompenzace AB, přepočet ceny včetně DPH 21 % shodný se souhrnem a rekapitulací.
- Model tierů a balíčků ActiBonů včetně vazby balíček → členství zdarma.
- Evidence mockupových rozporů (popisy obrázků vs. skutečnost, MAXI maximum vs. vyšší členství, chybějící Délka).
