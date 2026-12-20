# Tikety – Ověření identity firmy

- **ID:** `admin/tikety-r16/tikety-overeni-identity-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-overeni-identity-firmy
- **Důvěryhodnost:** vysoká – 12 screenshotů pokrývá detail, nápovědu, Zpracovat, způsob schválení, souhrn, výsledek, zamítnutí (včetně oranžového banneru) i stavové varianty; text odpovídá. Rozpory: zamítací souhrn má tlačítko „Schválit“, řádek „IČ“ vs. text „IČ“, a field „Účet“/„Název účtu“ nejsou v textu detailu výslovně zmíněny (text říká „IČ, účet a název účtu“).

## Shrnutí
Tiket Ověření identity firmy vzniká, když se při registraci nepodařilo automaticky ověřit identitu firmy (např. podle názvu bankovního účtu nebo údajů v rejstříku). Admin musí identitu ověřit ručně: projde nápovědu, zkontroluje účet/doménu/ARES/DPH/web/datovou schránku, vybere způsob schválení a firmu buď ověří (prodlouží členství), nebo zamítne (dobropis, vrácení peněz, odebrání firmy z účtu).

## Aktéři a oprávnění
- **Inzerent (firma)** – žádá o ověření při registraci; dostává info e-mail; při schválení se prodlužuje členství; při zamítnutí je třeba vystavit dobropis a vrátit peníze.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, vybere způsob schválení, schválí/zamítne, případně předá k řešení.
- Externí pomocné odkazy: Ares, DPH, Whois, firmy.cz (otevírají se z detailu).

## Obrazovky a stavy
### Detail tiketu (obr. 1, 9)
- Karta/modal „Ověření identity firmy“, popis „Firmu se nepodařilo schválit automaticky. Musíš jí schválit manuálně“ (obr. 1) / „Firmu se nepodařilo ověřit automaticky. Musíš jí ověřit manuálně“ (obr. 9, 10, 12 – drobný textový rozdíl).
- Řádky: Číslo události `#0000006`; Stav (Přifazený modrý / V řešení fialový / Schváleno + Vyřízeno / Zamítnuto + Vyřízeno); Vytvořeno `01.02.2025 - 11:32`; Převzal (Přifazený) / (řešitel ve V řešení) / Vyřídil (Vyřízený).
- Uživatelské údaje: Uživatel „František Omáčka“; Email „frantisek.omacka@amrest.com“; Telefon „+420 752 569 852“; Inzerent „Amrest a.s.“ (odkaz); **IČ** „8569541235“; **Účet** „23654897421/2010“; **Název účtu** „Am.rest“.
- Sekce „Další informace a nástroje“: **Důvod neověření identity** „Nepodařilo se automaticky ověřit identitu vaší firmy skrze platební metodu“; **Pomocné odkazy :** tlačítka **Ares**, **DPH**, **Whois**, **firmy.cz** (bílá tlačítka s tyrkysovým textem a rámečkem).
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení **Zavřít**.

### Nápověda (obr. 2)
- Modal „Ověření identity firmy / Nápověda“: **Možnosti schválení** (očíslovaný seznam 1–5):
  1. Podívej se na název účtu jestli se nějakým způsobem shoduje s názvem firmy
  2. Podívej se na koncovku (domenu) emailu a jdi ověřit vlastníka domeny
  3. Podívej se jestli bankovní účet patří firmě. (na stránkách firmy nebo v rejstříku DPH)
  4. Podívej se jestli má firma web a jdi se podívat zda tam není bankovní číslo účtu, které se shoduje s číslem účtu na tiketu
  5. Zavolej firmě a pošli firmě kod do datové schránky
- **Rozhodnutí:** 1. Pokud firmu dokážeš ověřit tiket schválíš. 2. Pokud nedokážeš ověřit tiket zamítneš. Vystavíš firmě dobropis a vrátíš peníze za nákup služeb.
- Dole **Zpět**.

### Zpracování tiketu (obr. 3)
- Modal „Ověření identity firmy / Zpracovat“: **Schválit** („Ověřit identitu firmy“), **Zamítnout** („Neověřit identitu firmy“), **Předat k řešení** („Vyřešit později“), dole **Zpět**.

### Způsob schválení (obr. 4)
- Modal „Ověření identity firmy / Způsob schválení“: nadpis **Způsob schválení**, box s pěti radio možnostmi:
  - Název bankovního účtu (vybráno)
  - Doménou
  - Vlastnictvím bankovního účtu přes DPH
  - Číslo bankovního účtu na webu firmy
  - Datovou schránkou (potvrzovací kod)
- Dole **Zpět** / **Pokračovat**.

### Potvrzení schválení (obr. 5)
- Modal „Ověření identity firmy / Souhrn“: „Opravdu si přejete schválit tento tiket?“ `#0000006`; dva růžové texty: „Identita firmy bude ověřena a inzerentovi bude odeslán informační email“ a „Členství bude prodlouženo do 12.10.2024“; dole „Způsob schválení“ + hodnota „Název bankovního účtu“; tlačítka Zpět / **Schválit**.

### Výsledek schválení (obr. 6)
- Check, „Tento tiket byl úspěšně schválen“, `#0000006`, **Ok**.

### Zamítnutí – potvrzení (obr. 7)
- Modal „Ověření identity firmy / Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`; růžový text „Identita firmy nebude ověřena a inzerentovi bude odeslán informační email“; oranžový text „Po schválení tiketu bude třeba vystavit dobropis a uhradit částku a odebrat firmu z účtu“; tlačítka Zpět / **Schválit** (takto na screenshotu).

### Výsledek zamítnutí (obr. 8)
- Modal s oranžovým bannerem nahoře: výstražná ikona + „Je třeba vystavit dobropis, uhradit plnou částku a odebrat firmu z účtu“ a podtržený tyrkysový odkaz **Přejít na detail firmy**; pod tím zelený check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, **Ok**.

### Stavové varianty (obr. 9–12)
- **Přifazený (obr. 9)**: badge Přifazený, Převzal Lukáš Mára, kompletní detail včetně důvodu neověření a pomocných odkazů, patička i + Zpracovat.
- **V řešení (obr. 10)**: badge V řešení, řešitel Lukáš Mára (řádek Převzal? na screenshotu je „Převzal Lukáš Mára“ / v kontaktním sheetu viditelné „Převzal Lukáš Mára“), patička i + Zpracovat; detail bez pole Převzal? (viz screenshot: Převzal Lukáš Mára).
- **Vyřízený – schváleno (obr. 11)**: zelený popisek „Ověření identity firmy bylo schváleno“; badge ✓ Schváleno + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zavřít**.
- **Vyřízený – zamítnuto (obr. 12)**: červený popisek „Ověření identity firmy nebylo schváleno“ + šedý podtitul „Nepodařilo se nám ověřit účet firmy, nebo máte právo firmy zastupovat“; badge ✕ Zamítnuto + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zavřít**.

## Uživatelský průběh (kroky)
1. Firma se registruje a automatické ověření identity selže → vznikne tiket Ověření identity firmy (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí IČ, účet, název účtu, důvod neověření, pomocné odkazy.
3. Může otevřít pomocné odkazy Ares / DPH / Whois / firmy.cz → ověření u externích zdrojů.
4. Klikne **i** → Nápověda (5 možností ověření, 2 rozhodnutí) → Zpět.
5. Klikne **Zpracovat** → Schválit / Zamítnout / Předat k řešení:
   - **Předat k řešení** → souhrn + potvrzení → V řešení; později jen Schválit/Zamítnout.
   - **Schválit** → Způsob schválení (radio 5 možností) → Pokračovat → Souhrn (identita bude ověřena, e-mail, členství prodlouženo do data, zvolený způsob) → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, identita ověřena, členství prodlouženo, e-mail.
   - **Zamítnout** → Souhrn (identita nebude ověřena, e-mail, oranžová instruktáž: dobropis, uhradit částku, odebrat firmu z účtu) → (Schválit dle screenshotu) → Výsledek: oranžový banner „Je třeba vystavit dobropis, uhradit plnou částku a odebrat firmu z účtu“ + odkaz „Přejít na detail firmy“, hlášení „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto.
6. Z výsledku zamítnutí lze kliknout **Přejít na detail firmy** → detail firmy v Admin portálu (zde např. odebrat firmu z účtu / dobropis).
7. Po vyřízení tlačítko **Zavřít**.

## Formuláře, pole a tabulky
- Způsob schválení: radio (Název bankovního účtu / Doménou / Vlastnictvím bankovního účtu přes DPH / Číslo bankovního účtu na webu firmy / Datovou schránkou (potvrzovací kod)).
- Detail: IČ, Účet, Název účtu, Důvod neověření identity, Pomocné odkazy (4 tlačítka).
- Souhrnné modaly: texty + Způsob schválení + tlačítka Zpět / Schválit.
- Datová schránka (potvrzovací kód) – volba způsobu; samotné zadání kódu není na screenshotu (pouze radio).

## Pravidla a validace
- Tiket vzniká, když se identitu firmy nepodaří ověřit automaticky (název bankovního účtu, údaje v rejstříku).
- Schválení = identita ověřena + info e-mail + prodloužení členství (v souhrnu datum „do 12.10.2024“).
- Zamítnutí = identita neověřena + info e-mail + povinnosti: vystavit dobropis, uhradit částku, odebrat firmu z účtu (výsledek ukazuje banner s odkazem na detail firmy).
- Způsoby ověření: název bankovního účtu, doména (vlastník domény z e-mailu), vlastnictví účtu přes DPH, číslo účtu na webu firmy, datová schránka (potvrzovací kód).
- Nápověda: 5 kroků ověření, rozhodnutí schválit/zamítnout; při zamítnutí dobropis a vrácení peněz za služby.
- Po předání k řešení lze jen Schválit/Zamítnout (obecné pravidlo tiketů; na této stránce text explicitně neopakuje).

## Navigace a vazby
- Vzniká z registrace firmy (Business/Public) při selhání automatického ověření.
- Detail → pomocné odkazy Ares, DPH, Whois, firmy.cz (externí weby).
- Výsledek zamítnutí → „Přejít na detail firmy“ (Admin – detail firmy).
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Inzerent.

## Data a entity
- **Tiket**: číslo události, stav/výsledek, data vytvoření/vyřízení, řešitel, popis výsledku, způsob schválení, důvod neověření.
- **Firma/Inzerent**: název, IČ, bankovní účet, název účtu, e-mail, telefon, kontaktní osoba, členství (prodloužení do data).
- **Dobropis / úhrada / odebrání firmy z účtu** jako follow-up akce.

## Obrázky (co na nich skutečně je)
1. **Detail tiketu** – `.../2026-11/admin-tikety-overeni-detail.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-overeni-detail.png – Přifazený, popis „Firmu se nepodařilo schválit automaticky. Musíš jí schválit manuálně“, #0000006, František Omáčka, amrest.com, IČ 8569541235, Účet 23654897421/2010, Název účtu Am.rest, Důvod neověření identity, Pomocné odkazy Ares/DPH/Whois/firmy.cz, i + Zpracovat. Potvrzuje text (text jen obecně vyjmenovává údaje).
2. **Nápověda** – `.../admin-tikety-overeni-napoveda.png` – Možnosti schválení 1–5, Rozhodnutí 1–2 včetně dobropisu a vrácení peněz. Potvrzuje text.
3. **Zpracování tiketu** – `.../admin-tikety-overeni-zpracovani.png` – Schválit/Ověřit identitu firmy, Zamítnout/Neověřit identitu firmy, Předat k řešení/Vyřešit později. Potvrzuje text.
4. **Způsob schválení** – `.../admin-tikety-overeni-zpusob.png` – 5 radio možností. Potvrzuje text.
5. **Potvrzení schválení** – `.../admin-tikety-overeni-schvaleno-potvrzeni.png` – Souhrn, „Identita firmy bude ověřena…“, „Členství bude prodlouženo do 12.10.2024“, Způsob schválení Název bankovního účtu, Zpět/Schválit. Potvrzuje text.
6. **Úspěšně schválen** – `.../admin-tikety-overeni-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí ověření identity** – `.../admin-tikety-overeni-zamitnuti.png` – Souhrn „Identita firmy nebude ověřena…“, oranžový text o dobropisu/úhradě/odebrání firmy, tlačítka Zpět / **Schválit**. Text hovoří o zamítnutí, tlačítko je „Schválit“ (rozpor v labelu).
8. **Úspěšně zamítnut** – `.../admin-tikety-overeni-zamitnuto-ok.png` – oranžový banner „Je třeba vystavit dobropis, uhradit plnou částku a odebrat firmu z účtu“ + odkaz „Přejít na detail firmy“, check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
9. **Přifazený** – `.../admin-tikety-overeni-stav-prirazeny.png` – Přifazený, Převzal Lukáš Mára. Potvrzuje text.
10. **V řešení** – `.../admin-tikety-overeni-stav-v-reseni.png` – V řešení, Převzal/Řeší Lukáš Mára. Potvrzuje text.
11. **Vyřízený, schváleno** – `.../admin-tikety-overeni-stav-schvaleno.png` – popisek „Ověření identity firmy bylo schváleno“, Schváleno + Vyřízeno, Zavřít. Potvrzuje text.
12. **Vyřízený, zamítnuto** – `.../admin-tikety-overeni-stav-zamitnuto.png` – červený popisek „Ověření identity firmy nebylo schváleno“ + šedý podtitul „Nepodařilo se nám ověřit účet firmy, nebo máte právo firmy zastupovat“, Zamítnuto + Vyřízeno, Zavřít. Potvrzuje text.

## Rozpory a otevřené otázky
- Zamítací souhrn (obr. 7) má tlačítko **Schválit**, ačkoli jde o zamítnutí – nejednotné s Nahlášeným inzerátem/Odblokováním (tam „Zamítnout“), pravděpodobně copy chyba.
- Text detailu zmiňuje „IČ“, screenshot používá label „IČ“; popis tiketu se v obr. 1 a ostatních liší („schválit automaticky / schválit manuálně“ vs. „ověřit automaticky / ověřit manuálně“).
- Volba „Datovou schránkou (potvrzovací kod)“ – není popsáno, kde se zadává potvrzovací kód, kdo ho generuje a jak se validuje.
- Není popsán postup vystavení dobropisu a „odebrání firmy z účtu“ (jen odkaz na detail firmy).
- „Členství bude prodlouženo do 12.10.2024“ – není vysvětleno pravidlo výpočtu data prodloužení.
- Text: „Zároveň je potřeba vystavit dobropis, uhradit částku a odebrat firmu z účtu“ vs. banner „uhradit plnou částku“; formulace se mírně liší.
- Není vysvětleno, odkud se bere „Důvod neověření identity“ (text pokrývá „například podle názvu bankovního účtu nebo údajů v rejstříku“).

## Poznámka pro krokovou vizualizaci
- `Registrace firmy` → automatické ověření selže → vznik tiketu `Ověření identity firmy (Nevyřízené)`.
- `Výpis tiketů` → `Převzít` → `Detail tiketu (Přifazený)`.
- `Detail` → `Pomocné odkazy (Ares | DPH | Whois | firmy.cz)` → externí ověření → zpět.
- `Detail` → `i` → `Nápověda` → `Zpět`.
- `Detail` → `Zpracovat`:
  - `Schválit` → `Způsob schválení (radio 5)` → `Pokračovat` → `Souhrn (ověřena + e-mail + členství prodlouženo do …)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno)`.
  - `Zamítnout` → `Souhrn (nebude ověřena + dobropis/úhrada/odebrání)` → potvrdit → `Výsledek (oranžový banner + Přejít na detail firmy)` → `Úspěšně zamítnuto` → `Detail (Vyřízený, Zamítnuto)` → `Přejít na detail firmy`.
  - `Předat k řešení` → `Souhrn` → potvrzení → `V řešení`.

## Tooling potřeba v Atrium
- Radio-group modal (jedna volba z 5) + souhrn s dynamickými texty (datum prodloužení členství).
- Varovný oranžový banner s odkazem a follow-up povinnostmi (dobropis, úhrada, odebrání firmy).
- Externí odkazy (Ares/DPH/Whois/firmy.cz) jako externí uzly grafu.
- Stejná modalní mechanika jako ostatní tikety (Zpracovat → formulář → Souhrn → Výsledek → Ok/Zavřít).
