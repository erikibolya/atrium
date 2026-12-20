# Tikety – Převzetí již zaregistrované firmy

- **ID:** `admin/tikety-r16/tikety-prevzeti-jiz-zaregistrovane-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-prevzeti-jiz-zaregistrovane-firmy
- **Důvěryhodnost:** střední – text a 12 screenshotů sedí, ale Nápověda je na screenshotech nedokončená (useknutý text „postupuj …“ a prázdné „Rozhodnutí:“) a obecná stránka Tikety – Obecné uvádí, že tomuto typu „chybí dokončená Nápověda“. Screenshoty obsahují starší/duplicitní názvy tiketu („Převzetí již zaregistrované firmy“ vs. „Převzetí firmy“).

## Shrnutí
Tiket Převzetí již zaregistrované firmy vzniká, když si uživatel při registraci nárokuje firmu, která už je v systému zaregistrovaná, a žádá o její převzetí a přidání k účtu. Admin ověří, zda je firma už ověřená (pak zamítne) nebo neověřená (pak prověří vlastnictví v detailu inzerenta) a převzetí povolí nebo zamítne s důvodem.

## Aktéři a oprávnění
- **Žadatel (uživatel/inzerent při registraci)** – nárokuje si již zaregistrovanou firmu; v tiketu je jeho e-mail a telefon.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, vyplní důvod nepovolení, schválí/zamítne, případně předá k řešení.
- **Detail inzerenta** – otevírá se pro ověření vlastnictví firmy (text Nápovědy).

## Obrazovky a stavy
### Detail tiketu (obr. 1, 9)
- Karta/modal „Převzetí již zaregistrované firmy“; popis „Uživatel žádá o převzetí již zaregistrované firmy a přidání firmy k jeho účtu“.
- Řádky: **Tiket** `#0000006`; Stav (Přifazený modrý / V řešení fialový / Schváleno + Vyřízeno / Zamítnuto + Vyřízeno); Vytvořeno `01.02.2025 - 11:32`; Převzal / Řeší / Vyřídil.
- Kontaktní řádky: Email „frantisek.omacka@amrest.cz“; Telefon „+420 752 569 852“; **Firma k převzetí** „Amrest a.s.“ (tyrkysový odkaz); **Ověření inzerenta** „Ano / Název bankovního účtu“.
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení **Zpět**. (Detail neobsahuje Inzerent/Profil/Nabídku – jen Firma k převzetí a Ověření inzerenta.)

### Nápověda (obr. 2 – nedokončená)
- Modal „Převzetí již zaregistrované firmy / Nápověda“: **Řešení:**
  1. „Pokud je firma ověřena tiket zamítni a napiš důvod. "Firma je řádně zaregistrována a ověřena její identita. Proto není možné schválit novou registraci a firmu Vám předat" Pokud není firma ověřena postupuj ….“ (text je useknutý).
  2. „Pokud není firma ověřena otevři detail inzerena“ (překlep „inzerena“).
- **Rozhodnutí:** – prázdné (bez obsahu).
- Dole **Zpět**.

### Zpracování tiketu (obr. 3)
- Modal „Převzetí již zaregistrované firmy / Zpracovat“: **Schválit** („Povolit převzetí již zaregistrované firmy“), **Zamítnout** („Nepovolit převzetí již zaregistrované firmy“), **Předat k řešení** („Vyřešit později“), dole **Zpět**.

### Důvod nepovolení (obr. 4)
- Modal „Převzetí již zaregistrované firmy / Důvod“: textarea **Důvod nepovolení převzetí již zaregistrované firmy** (placeholder „Napiš důvod neschválení nové registrace“); dole Zpět / Pokračovat.

### Potvrzení schválení (obr. 5)
- Modal „Souhrn“: „Opravdu si přejete schválit tento tiket?“; růžový text „Registrace firmy bude povolena, bude odeslán informační email“; tlačítka Zpět / **Schválit**. (Pozn.: číslo tiketu v souhrnu není vidět – na rozdíl od ostatních typů.)

### Výsledek schválení (obr. 6)
- Check, „Tento tiket byl úspěšně schválen“, `#0000006`, **Ok**.

### Zamítnutí – potvrzení (obr. 7)
- Modal „Souhrn“: „Opravdu si přejete zamítnout tento tiket?“; růžový text „Registrace firmy nebude povolena, bude odeslán informační email“; dole **Důvod nepovolení převzetí již zaregistrované firmy** + hodnota „Firma je řádně zaregistrována a ověřena její identita. Proto není možné schválit novou registraci a firmu Vám předat“; tlačítka Zpět / **Zamítnout**.

### Výsledek zamítnutí (obr. 8)
- Check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, **Ok**.

### Stavové varianty (obr. 9–12)
- **Přifazený (obr. 9)**: Přifazený, Převzal Lukáš Mára, i + Zpracovat.
- **V řešení (obr. 10)**: V řešení, řešitel (Převzal/Řeší Lukáš Mára), i + Zpracovat.
- **Vyřízený – schváleno (obr. 11)**: zelený popisek „Převzetí již zaregistrované firmy a přidání firmy k účtu uživatele bylo schváleno“; badge ✓ Schváleno + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; patička **Zpět**.
- **Vyřízený – zamítnuto (obr. 12)**: červený popisek „Převzetí již zaregistrované firmy a přidání firmy k účtu uživatele nebylo schváleno“ + šedý podtitul „Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“; badge ✕ Zamítnuto + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; patička **Zpět**.

## Uživatelský průběh (kroky)
1. Uživatel při registraci nárokuje již zaregistrovanou firmu → vznikne tiket Převzetí již zaregistrované firmy (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí e-mail, telefon, Firma k převzetí, Ověření inzerenta (Ano / Název bankovního účtu).
3. Klikne **i** → Nápověda (nedokončená): pokud je firma ověřená → zamítnout s důvodem „Firma je řádně zaregistrována…“; pokud není ověřená → otevřít detail inzerenta a ověřit vlastnictví.
4. Klikne na **Firma k převzetí** (nebo na detail inzerenta dle Nápovědy) → ověření vlastnictví.
5. Klikne **Zpracovat** → Schválit / Zamítnout / Předat k řešení:
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
   - **Schválit** → Souhrn „Registrace firmy bude povolena, bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, firma převzata/přidána k účtu, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod nepovolení převzetí již zaregistrované firmy → Pokračovat → Souhrn „Registrace firmy nebude povolena, bude odeslán informační email“ + důvod → Zamítnout → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto.
6. Po vyřízení tlačítko **Zpět**.

## Formuláře, pole a tabulky
- Důvod nepovolení převzetí již zaregistrované firmy (textarea, placeholder „Napiš důvod neschválení nové registrace“).
- Souhrny: texty o povolení/nepovolení registrace a odeslání e-mailu (+ důvod u zamítnutí).
- Detail: Tiket, Stav, Vytvořeno, Převzal/Řeší/Vyřídil, Email, Telefon, Firma k převzetí, Ověření inzerenta.

## Pravidla a validace
- Pokud je firma ověřená → tiket zamítnout a napsat důvod: firmu už vlastní ověřený inzerent a není možné ji předat (Nápověda uvádí vzorový text).
- Pokud firma není ověřená → otevřít detail inzerenta a ověřit, zda žadatel firmu skutečně vlastní.
- Schválení = registrace firmy povolena + info e-mail + přidání firmy k účtu uživatele.
- Zamítnutí = registrace firmy nepovolena + info e-mail + vyplněný důvod.
- Pole „Ověření inzerenta“ v detailu nabývá hodnot „Ano / Název bankovního účtu“ (ukazuje, jak byla identita ověřena).

## Navigace a vazby
- Vzniká při registraci (nárokování existující firmy).
- Detail → odkaz **Firma k převzetí** (detail inzerenta/firmy).
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Inzerent.
- Nápověda → Zpět.

## Data a entity
- **Tiket**: číslo, stav/výsledek, data vytvoření/vyřízení, řešitel, popis výsledku, důvod nepovolení.
- **Uživatel** (e-mail, telefon), **Firma k převzetí**, **Ověření inzerenta** (Ano / Název bankovního účtu).

## Obrázky (co na nich skutečně je)
1. **Detail tiketu** – `.../2026-11/admin-tikety-prevzeti-stav-prirazeny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-prevzeti-stav-prirazeny.png – Přifazený, #0000006, Email, Telefon, Firma k převzetí Amrest a.s., Ověření inzerenta „Ano / Název bankovního účtu“, i + Zpracovat. Potvrzuje text.
2. **Nápověda** – `.../admin-tikety-prevzeti-napoveda.png` – useknutý bod 1 („…postupuj ….“), bod 2 s překlepem „inzerena“, prázdné „Rozhodnutí:“. **Rozchází se** s textem stránky (ten Nápovědu shrnuje úplně) – odpovídá poznámce v Tikety – Obecné, že Nápověda není dokončená.
3. **Zpracování tiketu** – `.../admin-tikety-prevzeti-zpracovani.png` – Schválit/Povolit převzetí…, Zamítnout/Nepovolit převzetí…, Předat k řešení/Vyřešit později. Potvrzuje text.
4. **Důvod nepovolení převzetí firmy** – `.../admin-tikety-prevzeti-duvod.png` – textarea Důvod nepovolení převzetí již zaregistrované firmy, placeholder „Napiš důvod neschválení nové registrace“, Zpět/Pokračovat. Potvrzuje text.
5. **Potvrzení schválení převzetí firmy** – `.../admin-tikety-prevzeti-schvaleno-potvrzeni.png` – Souhrn „Registrace firmy bude povolena, bude odeslán informační email“, Zpět/Schválit. Potvrzuje text; **bez zobrazeného čísla tiketu**.
6. **Úspěšně schválen** – `.../admin-tikety-prevzeti-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí převzetí firmy** – `.../admin-tikety-prevzeti-zamitnuti.png` – Souhrn „Registrace firmy nebude povolena, bude odeslán informační email“, Důvod nepovolení převzetí již zaregistrované firmy s textem „Firma je řádně zaregistrována a ověřena její identita. Proto není možné schválit novou registraci a firmu Vám předat“, Zpět/Zamítnout. Potvrzuje text.
8. **Úspěšně zamítnut** – `.../admin-tikety-prevzeti-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
9. **Přifazený** – `.../admin-tikety-prevzeti-stav-prirazeny.png` – shodný s obr. 1 (v dossieru je stejný soubor jako obr. 1). Potvrzuje text.
10. **V řešení** – `.../admin-tikety-prevzeti-stav-v-reseni.png` – V řešení, Lukáš Mára. Potvrzuje text.
11. **Vyřízený, schváleno** – `.../admin-tikety-prevzeti-stav-schvaleno.png` – zelený popisek „Převzetí již zaregistrované firmy a přidání firmy k účtu uživatele bylo schváleno“, Schváleno + Vyřízeno, Zpět. Potvrzuje text.
12. **Vyřízený, zamítnuto** – `.../admin-tikety-prevzeti-stav-zamitnuto.png` – červený popisek „…nebylo schváleno“ + šedý podtitul „Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“, Zamítnuto + Vyřízeno, Zpět. Potvrzuje text.

## Rozpory a otevřené otázky
- **Nápověda je nedokončená** (useknutý bod 1, prázdné Rozhodnutí), což potvrzuje i stránka Tikety – Obecné („chybí dokončená Nápověda“); text stránky ji ale popisuje jako hotovou.
- Obr. 1 a obr. 9 odkazují na stejný soubor (duplicitní screenshot), obr. 9 je popsaný jako „Tiket Převzetí firmy – Přiřazený“.
- V souhrnu schválení (obr. 5) chybí číslo tiketu, které mají ostatní typy; liší se i popis tiketu („Převzetí firmy“ vs. „Převzetí již zaregistrované firmy“).
- Text Nápovědy na screenshotu říká „otevři detail inzerena“ (překlep) a „postupuj …“ bez pokračování – chybí postup, jak přesně ověřit vlastnictví.
- Hodnota „Ověření inzerenta“ je „Ano / Název bankovního účtu“ – není popsáno, co znamenají obě části (zda Ano = ověřeno a způsob = název účtu).
- Není popsáno, co se stane s původním vlastníkem firmy po schválení převzetí.
- Není popsáno, kde uživatel žádá o převzetí (registrační formulář na Business/Public).

## Poznámka pro krokovou vizualizaci
- `Registrace – nárok na existující firmu` → vznik tiketu `Převzetí již zaregistrované firmy (Nevyřízené)`.
- `Výpis tiketů` → `Převzít` → `Detail tiketu (Přifazený)`.
- `Detail` → `i` → `Nápověda (nedokončená)` → `Zpět`.
- `Detail` → odkaz `Firma k převzetí` → `Detail inzerenta` → zpět.
- `Detail` → `Zpracovat`:
  - `Schválit` → `Souhrn (registrace povolena + e-mail)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno, Zpět)`.
  - `Zamítnout` → `Důvod nepovolení` (textarea) → `Pokračovat` → `Souhrn (nepovolena + e-mail + důvod)` → `Zamítnout` → `Úspěšně zamítnuto` → `Detail (Vyřízený, Zamítnuto, Zpět)`.
  - `Předat k řešení` → `Souhrn` → potvrzení → `V řešení`.
- Rozhodovací uzel v Nápovědě: `Firma ověřená?` → Ano: Zamítnout s důvodem; Ne: otevřít Detail inzerenta a ověřit vlastnictví.

## Tooling potřeba v Atrium
- Stejná modalní mechanika jako ostatní tikety + evidence nedokončené Nápovědy (mark as WIP v modelu).
- Vazba na Detail inzerenta z pole „Firma k převzetí“ a hodnota „Ověření inzerenta“ jako strukturovaný atribut.
- Rozhodovací uzel (ověřená firma → zamítnout; neověřená → prověřit vlastnictví).
