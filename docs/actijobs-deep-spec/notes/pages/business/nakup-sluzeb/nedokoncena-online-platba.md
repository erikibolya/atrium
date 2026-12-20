# Nedokončená online platba

- **ID:** `business/nakup-sluzeb/nedokoncena-online-platba`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nedokoncena-online-platba
- **Důvěryhodnost:** střední – screenshot 1 přesně ukazuje objednávku ve stavu `Čeká na platbu` po online platbě (bez platebních údajů, s tlačítky `Zrušit` a `Zaplatit`), ale text u druhého obrázku mluví o „modálním okně s informacemi k objednávce a platebními údaji“, což screenshot 2 neobsahuje (jsou tam modaly `Storno objednávky` a `Platba online`); text také říká „možnost zaplatit znovu nebo pokračovat“, screenshot má `Zrušit` / `Zaplatit`.

## Shrnutí
Stav po neúspěšné nebo uživatelem zrušené online platbě: objednávka zůstává nedokončená a visí na stránce Nákup služeb. Stránka objednávky ukazuje metadata (datum, stav `Čeká na platbu`, interní číslo, splatnost, platební metoda `Online převodem ČSOB`) a souhrn objednávky (bez platebních údajů a bez dokladů, na rozdíl od offline proforma fakturou) s tlačítky `Zrušit` a `Zaplatit`. Klikem na `Zaplatit` se otevře modal `Platba online` s výběrem banky; klikem na `Zrušit` modal `Storno objednávky`. Dokud nedokončená objednávka existuje, nelze vytvořit novou – uživatel ji musí dokončit nebo zrušit.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (`frantisek.navak` v hlavičce, breadcrumb `ActiJobs - Účet společnosti - Nákup služeb`).
- Uživatel může: zobrazit objednávku, zkusit zaplatit znovu (`Zaplatit` / výběr banky), nebo objednávku zrušit (`Zrušit` → potvrzení `Stornovat`).
- Dokud nedokončená objednávka existuje, nelze vytvořit novou objednávku (blokace na stránce Nákup služeb).

## Obrazovky a stavy
### Stav 1 – Stránka objednávky po neúspěšné/zrušené online platbě (obrázek 1 `yNrimage.png`)
- Browser rám s URL `http://www.actijobs.cz`, modrá dokumentační lišta `Nákup služeb - Objednávka - Online platba`.
- Hlavička: logo `ActiJobs Business`, vpravo `frantisek.navak` + hamburger. Breadcrumb `ActiJobs - Účet společnosti - Nákup služeb`.
- Karta `Objednávka 203012569`:
  - `Datum objednávky` `10.05.2021 - 15:22`
  - `Stav objednávky` oranžový pill `Čeká na platbu`
  - `Interní číslo objednávky:` `IO36985214789654123`
  - `Splatnost do` `20.05.2021`
  - `Platební metoda` `Online převodem ČSOB`
- Sekce `Souhrn objednávky`: `Členství CLASSIC` `999 Kč`; `50 000 AB` `45 000 Kč`; `Cena bez DPH` `45 999 Kč`; `DPH 21%` `9 660 Kč`; `Cena celkem s DPH` `55 659 Kč`.
- Žádná sekce `Platební údaje`, žádné `Doklady`, žádný QR kód (na rozdíl od offline převodu).
- Dole tlačítka: vlevo outlined `× Zrušit`, vpravo teal `Zaplatit` s ikonou platební karty.
- Footer v této ukázce není (na rozdíl od offline převodu) – screenshot je oříznutý pod tlačítky.

### Stav 2 – Modály (obrázek 2 `Zpvimage.png`)
- Šedé pozadí s mřížkou, tři okna:
  - **Modal `Storno objednávky`:** hlavička + teal X; `Opravdu si přejete stornovat tuto objednávku`, tučně `Objednávka 203012569`; tlačítka `Ponechat` (outlined teal) a `Stornovat` (salmon/červené).
  - **Modal `Platba online` (nevybráno):** hlavička + teal X; seznam 6 bank (`Air Bank`, `Creditas`, `Česká spořitelna`, `ČSOB`, `Fio banka`, `MBank`, popis `On-line bankovní převod`, radio nevybrané); dole `Zrušit` (outlined) a faded `Zaplatit` (neaktivní).
  - **Modal `Platba online` (vybráno):** stejný seznam, vybraná `Air Bank` (černý bod v radio), tlačítko `Zaplatit` aktivní teal.

### Dle textu (bez odpovídajícího screenshotu)
- „Co je vidět: modální okno s informacemi k objednávce a platebními údaji.“ – screenshot 2 takové okno nemá.
- „s možností zaplatit znovu nebo pokračovat“ – na screenshotu je `Zrušit` a `Zaplatit` (žádné `Pokračovat`).

## Uživatelský průběh (kroky)
1. Online platba selže nebo ji uživatel zruší → na stránce Nákup služeb zůstává nedokončená objednávka (stav `Čeká na platbu`, např. platební metoda `Online převodem ČSOB`).
2. Uživatel otevře objednávku (stránka `Objednávka 203012569`) → vidí datum, stav `Čeká na platbu`, interní číslo, splatnost, platební metodu a souhrn objednávky; dole tlačítka `Zrušit` a `Zaplatit`.
3. Klik `Zaplatit` → otevře se modal `Platba online` se seznamem 6 bank (radio, popis `On-line bankovní převod`).
4. Výběr banky (např. `Air Bank`) → radio se označí, tlačítko `Zaplatit` se aktivuje (z faded na teal) → klik `Zaplatit` → spustí se online platba (platební brána).
5. V modalu `Platba online` klik `Zrušit` nebo X → zavření bez platby, objednávka zůstává nedokončená.
6. Klik `Zrušit` na stránce objednávky → otevře se modal `Storno objednávky` (`Opravdu si přejete stornovat tuto objednávku`, `Objednávka 203012569`): `Ponechat` → zavření bez storna; `Stornovat` → stornování objednávky (důsledek není na stránce popsán).
7. Dokud nedokončená objednávka existuje, nelze vytvořit novou – uživatel ji musí dokončit nebo zrušit (na stránce Nákup služeb blokace nové objednávky).

## Formuláře, pole a tabulky
- Hlavička objednávky (read-only): `Datum objednávky`, `Stav objednávky` (badge `Čeká na platbu`), `Interní číslo objednávky`, `Splatnost do`, `Platební metoda` (`Online převodem ČSOB`).
- `Souhrn objednávky`: `Členství CLASSIC` 999 Kč, `50 000 AB` 45 000 Kč, `Cena bez DPH` 45 999 Kč, `DPH 21%` 9 660 Kč, `Cena celkem s DPH` 55 659 Kč.
- Akce: `Zrušit` (outlined) → modal `Storno objednávky`; `Zaplatit` (teal) → modal `Platba online`.
- Modal `Platba online`: radio seznam bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank), tlačítka `Zrušit`, `Zaplatit` (disabled bez výběru), X.
- Modal `Storno objednávky`: `Ponechat`, `Stornovat`, X.

## Pravidla a validace
- Stav `Čeká na platbu` = online platba selhala nebo byla zrušena; objednávka zůstává nedokončená.
- Dokud nedokončená objednávka existuje, nelze vytvořit novou – uživatel ji musí dokončit nebo zrušit.
- V modalu `Platba online` nelze odeslat platbu bez výběru banky – tlačítko `Zaplatit` je faded/neaktivní, po výběru banky se aktivuje.
- Storno vyžaduje potvrzení (`Ponechat` / `Stornovat`).
- Částky: 999 + 45 000 = 45 999 Kč; DPH 21 % = 9 660 Kč; celkem 55 659 Kč (sedí, zaokrouhlení DPH).
- Platební metoda `Online převodem ČSOB` na stránce vs. modální výběr banky s předvybranou `Air Bank` v ukázce – není popsáno, zda se předvybírá aktuální banka (ČSOB) nebo výchozí (Air Bank / žádná).

## Navigace a vazby
- Související stránky: `Offline převod` (`/books/nakup-sluzeb/page/offline-prevod`), `Objednávky a faktury` (`/books/muj-ucet-sUe/page/vypis`).
- Přichází se z `Rekapitulace objednávky` po neúspěšné/zrušené online platbě.
- `Zaplatit` → modal `Platba online` → platební brána.
- `Zrušit` → modal `Storno objednávky`.

## Data a entity
- **Objednávka:** číslo `203012569`, datum `10.05.2021 - 15:22`, stav `Čeká na platbu`, interní číslo `IO36985214789654123`, splatnost `20.05.2021`, platební metoda `Online převodem ČSOB`.
- **Položky:** Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč; cena bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, celkem 55 659 Kč.
- **Banky pro online platbu:** Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank.
- **Uživatel:** `frantisek.navak`.

## Obrázky (co na nich skutečně je)
1. **Nedokončená online platba** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/yNrimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yNrimage.png (contact sheet: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/nakup-sluzeb/nedokoncena-online-platba-contact.jpg`)
   - Browser rám (URL `http://www.actijobs.cz`), lišta `Nákup služeb - Objednávka - Online platba`; hlavička ActiJobs Business + `frantisek.navak`; breadcrumb; karta `Objednávka 203012569` (datum 10.05.2021 - 15:22, stav `Čeká na platbu`, interní číslo, splatnost 20.05.2021, platební metoda `Online převodem ČSOB`); `Souhrn objednávky` (Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč, bez DPH 45 999 Kč, DPH 21% 9 660 Kč, celkem 55 659 Kč); dole `Zrušit` a `Zaplatit`.
   - Potvrzuje text „objednávka ve stavu Čeká na platbu s možností zaplatit znovu“ (tlačítko `Zaplatit`) a doplňuje konkrétní data. **Rozchází se s textem:** text říká „možnost zaplatit znovu nebo pokračovat“ – tlačítko je `Zrušit`, ne `Pokračovat`; chybí platební údaje/doklady (správně pro online, ale text u druhého obrázku je zmiňuje).
2. **Nedokončená online platba – okno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Zpvimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Zpvimage.png (contact sheet výše)
   - Tři modaly: `Storno objednávky` (`Opravdu si přejete stornovat tuto objednávku`, `Objednávka 203012569`, `Ponechat` / `Stornovat`), `Platba online` bez výběru (6 bank, faded `Zaplatit`, `Zrušit`) a `Platba online` s vybranou `Air Bank` (aktivní `Zaplatit`).
   - **Rozchází se s textem:** text popisuje „modální okno s informacemi k objednávce a platebními údaji“ – screenshot má storno dialog a výběr banky pro online platbu, žádné informace o objednávce ani platební údaje. Potvrzuje existenci akcí `Zrušit` (storno) a `Zaplatit` (znovu online).

## Rozpory a otevřené otázky
- **Hlavní rozpor:** text „modální okno s informacemi k objednávce a platebními údaji“ vs. screenshot 2 = `Storno objednávky` + `Platba online` (výběr banky). Stejný obrázek je i na stránce `Offline převod` (jen s jiným popisem) – pravděpodobně mockupová záměna/textový popis neodpovídá.
- Text „zaplatit znovu nebo pokračovat“ vs. tlačítko `Zrušit` na screenshotu.
- Platební metoda na objednávce `Online převodem ČSOB` vs. modaly s bankami bez předvýběru / s ukázkou `Air Bank` – není vysvětleno.
- Důsledek `Stornovat`: zmizí nedokončená objednávka? přejde do stavu stornováno? lze vytvořit novou? Není popsáno.
- Není popsáno, jak dlouho nedokončená objednávka blokuje novou (splatnost 20.05.2021? expirace?).
- Není popsáno, zda jde o stejný modal `Platba online` jako na stránce Offline převod (tam je popis „Platba online“, tady také; na stránce platebních metod je „Platební metoda“ bez tlačítek).
- Chybí stav po úspěšném opakovaném `Zaplatit` (přechod do `zaplaceno`).

## Poznámka pro krokovou vizualizaci
- `Rekapitulace objednávky → Online platba → Platební brána → Platba selže / uživatel zruší → Nedokončená objednávka na Nákup služeb (stav Čeká na platbu)`.
- `Nákup služeb (nedokončená objednávka) → Objednávka 203012569 (metadata + Souhrn objednávky + tlačítka Zrušit / Zaplatit)`.
- `Objednávka → Klik Zaplatit → Modal Platba online (6 bank, radio, faded Zaplatit) → Výběr banky (Air Bank) → Aktivace Zaplatit → Klik Zaplatit → Platební brána`.
- `Modal Platba online → Klik Zrušit / X → Zavřeno, objednávka zůstává Čeká na platbu`.
- `Objednávka → Klik Zrušit → Modal Storno objednávky (Ponechat / Stornovat)`; `Ponechat → Zavřeno`; `Stornovat → Stornováno (uvolní blokaci nové objednávky)`.
- `Existence nedokončené objednávky → Blokace vytvoření nové objednávky na Nákup služeb`.

## Tooling potřeba v Atrium
- Stav objednávky `Čeká na platbu` pro online platbu (bez platebních údajů/QR/dokladů) vs. offline varianta (s proforma fakturou) – jeden detail objednávky s podmíněnými bloky.
- Akce `Zaplatit` (znovu) → modal výběr banky s radio seznamem a disabled `Zaplatit` do výběru banky; akce `Zrušit` → potvrzovací storno modal.
- Blokace nové objednávky při existující nedokončené objednávce (stavový automat objednávky: rozpracovaná / čeká na platbu / zaplaceno / stornováno).
- Evidence rozporu textu (modal s platebními údaji vs. storno + banky; `Pokračovat` vs. `Zrušit`).
