# Tikety – Odblokování nabídky

- **ID:** `admin/tikety-r16/tikety-odblokovani-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-odblokovani-nabidky
- **Důvěryhodnost:** vysoká – 13 screenshotů pokrývá detail, nápovědu, Zpracovat, důvod, potvrzení, výsledky i stavy; text odpovídá. Rozpory: tlačítko „Schválit“ u zamítacího souhrnu (obr. 8), stavový screenshot zamítnutí zobrazuje dvě varianty zpráv najednou.

## Shrnutí
Tiket Odblokování nabídky vzniká, když inzerent požádá o odblokování dříve zablokované nabídky. Admin posoudí nahlášení a rozhodne, zda nabídku odblokuje (schválí), žádost zamítne (nabídka zůstane blokovaná), nebo zamítne se smazáním nabídky (přesun do koše, po 30 dnech automatické smazání).

## Aktéři a oprávnění
- **Inzerent (firma)** – žádá o odblokování nabídky (v detailu je jeho poznámka „Poznámka od inzerenta“); dostává info e-maily.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, vyplní důvod zamítnutí / důvod smazání, schválí nebo zamítne, případně předá k řešení.
- Nahlašovatelé (uchazeči) jsou vidět jako počet nahlášení / historie, ale akce dělá Admin.

## Obrazovky a stavy
### Detail tiketu (obr. 1, 10)
- Karta/modal „Odblokování nabídky“, popis „Inzerent žádá o odblokování nabídky“.
- Řádky: Číslo události `#0000006`; Stav badge (Přifazený modrý / V řešení fialový / Schváleno zelený + Vyřízeno šedý / Zamítnuto červený + Vyřízeno šedý); Vytvořeno `01.02.2025 - 11:32`; Převzal / Řeší / Vyřídil.
- Uživatelské údaje: Uživatel „František Omáčka“; Email „frantisek.omacka@amrest.cz“; Telefon „+420 752 569 852“; Inzerent „Amrest a.s.“ (odkaz); Profil „Amrest“; Nabídka „Kuchař do hotelu Orea“ (odkaz); Nahlášení „3 nahlášení“ (odkaz); Historie nahlášení „60 nahlášení / 2 tikety“ (odkaz).
- Sekce „Další informace a nástroje“:
  - **Důvod zablokování nabídky:** „Vulgární slova v textu nabídky“.
  - **Poznámka od inzerenta:** „Nesouhlasíme z blokováním nabídky. U nás v Ostravě je "Píčo" slušné slovo.“
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení **Zpět**/**Zavřít** (obr. 12/13 ukazují bílé tlačítko „Zpět“).

### Nápověda (obr. 2)
- Modal „Odblokování nabídky / Nápověda“: **Řešení:** „Podívej se na nahlášení. Projdi nabídku a vyhodnoť jestli můžeš nabídku odblokovat“.
- Box „Příklady nahlášení“: a) Nevhodný obsah (Vulgární slova, rasistické výrazy, nesnášenlivost, politika, nepravdivé informace); b) Nevhodná nabídka práce (multi-level marketing); c) Podvodné jednání; d) Jiný důvod.
- **Rozhodnutí:** 1. Pokud je nabídka v pořádku, tak tiket můžeš schválit a nabídku odblokovat. 2. Pokud nabídka není v pořádku, napiš důvod a tiket zamítni. 3. Pokud není nabídka opakovaně v pořádku a firma několikrát žádala o odblokování, můžeš tiket zamítnout se smazáním nabídky.
- Dole **Zpět**.

### Zpracování tiketu (obr. 3)
- Modal „Odblokování nabídky / Zpracovat“: **Schválit** (podtitul „Odblokovat nabídku“), **Zamítnout** (podtitul „Zamítnout odblokování nabídky“), **Předat k řešení** (podtitul „Vyřešit později“), dole **Zpět**.
- Po předání k řešení se při dalším otevření Zpracovat zobrazí už jen Schválit a Zamítnout.

### Důvod zamítnutí (obr. 4)
- Modal „Odblokování nabídky / Důvod“: textarea **Důvod zamítnutí žádosti o odblokování nabídky** (ukázka „Spostré slovo v textu“); checkbox **Bez možnosti odblokování (smazat)** (zaškrtnutý); oranžové vysvětlení: „Firma xyz sro bude informována o smazání této nabídky a nebude mít již možnost, si zažádat o odblokování. Nabídka bude přesunuta do koše a po 30 dnech automaticky smazána.“; dole Zpět / Pokračovat.

### Potvrzení schválení (obr. 5)
- Modal „Odblokování nabídky / Souhrn“: „Opravdu si přejete schválit tento tiket?“ `#0000006`, růžový text „Nabídka bude odblokována a inzerentovi bude odeslán informační email“; tlačítka Zpět / **Schválit**.

### Výsledek schválení (obr. 6)
- Check v zeleném kruhu, „Tento tiket byl úspěšně schválen“, `#0000006`, **Ok**.

### Zamítnutí – nabídka zůstává blokovaná (obr. 7)
- Modal „Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`, růžový text „Nabídka bude nadále zablokována a inzerentovi bude odeslán informační email“; dole „Důvod zamítnutí odblokování nabídky“ + hodnota „Vulgární slova v textu nabídky“; tlačítka Zpět / **Zamítnout**.

### Zamítnutí – nabídka bude smazána (obr. 8)
- Modal „Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`, růžový text „Nabídka bude smazána a inzerentovi bude odeslán informační email“; dole „Důvod smazání nabídky“ + hodnota „Opakovaně nebyly odstraněny vulgární slova v textu“; tlačítka Zpět / **Zamítnout**.

### Výsledek zamítnutí (obr. 9)
- Check v zeleném kruhu, „Tento tiket byl úspěšně zamítnut“, `#0000006`, **Ok**.

### Stavové varianty (obr. 10–13)
- **Přifazený (obr. 10)**: badge Přifazený, Převzal Lukáš Mára, plný detail včetně důvodu zablokování a poznámky od inzerenta, patička i + Zpracovat.
- **V řešení (obr. 11)**: badge V řešení, Řeší Lukáš Mára, patička i + Zpracovat.
- **Vyřízený – schváleno (obr. 12)**: zelený popisek „Nabídka byla odblokována“; badge ✓ Schváleno + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; detail bez patičky Zpracovat, dole **Zpět**.
- **Vyřízený – zamítnuto (obr. 13)**: dva červené popisky pod sebou: „Nabídka nebyla odblokována.“ + šedý podtitul „Nabídka stále obsahuje vulgární slovo“ a „Nabídka nebyla odblokována a byla smazána“ + šedý podtitul „Opakovaně nebyl odstraněn důvod“; badge ✕ Zamítnuto + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zpět**.

## Uživatelský průběh (kroky)
1. Inzerent požádá o odblokování dříve zablokované nabídky → vznikne tiket Odblokování nabídky (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí důvod zablokování nabídky, poznámku od inzerenta, počet nahlášení a historii nahlášení.
3. Klikne **i** → Nápověda (postup a tři rozhodnutí) → Zpět.
4. Klikne **Zpracovat** → Schválit / Zamítnout / Předat k řešení:
   - **Předat k řešení** → souhrn + potvrzení → stav V řešení (Řeší); později už jen Schválit/Zamítnout.
   - **Schválit** → Souhrn „Nabídka bude odblokována a inzerentovi bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → stav Vyřízený/Schváleno, nabídka odblokována, e-mail inzerentovi.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí žádosti o odblokování nabídky; volitelně zaškrtne Bez možnosti odblokování (smazat) s oranžovým vysvětlením (koš + smazání po 30 dnech) → Pokračovat:
     - bez checkboxu → Souhrn „Nabídka bude nadále zablokována…“ → Zamítnout → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, nabídka zůstává blokovaná.
     - s checkboxem → Souhrn „Nabídka bude smazána…“ + Důvod smazání nabídky → Zamítnout → potvrzení → Ok → Vyřízený/Zamítnuto, nabídka přesunuta do koše a po 30 dnech smazána.
5. V detailu lze prokliknout Inzerent, Nabídka, Nahlášení, Historie nahlášení.
6. Po vyřízení tlačítko Zpět/Zavřít.

## Formuláře, pole a tabulky
- Důvod zamítnutí žádosti o odblokování nabídky (textarea, ukázka „Spostré slovo v textu“).
- Checkbox Bez možnosti odblokování (smazat) s oranžovým varováním (firma xyz sro informována, koš, 30 dní).
- Důvod smazání nabídky (v souhrnu varianty smazání).
- Souhrnné modaly s texty a tlačítky Zpět / Schválit | Zamítnout.

## Pravidla a validace
- Schválení = odblokování nabídky + info e-mail inzerentovi.
- Zamítnutí = nabídka zůstane blokovaná + info e-mail; vyplňuje se Důvod zamítnutí žádosti o odblokování nabídky.
- Zamítnutí se zaškrtnutým **Bez možnosti odblokování (smazat)**: firma už nemůže znovu požádat o odblokování; nabídka se přesune do koše a po **30 dnech** se automaticky smaže; používá se Důvod smazání nabídky.
- Tři rozhodnutí podle Nápovědy: v pořádku → schválit a odblokovat; není v pořádku → napsat důvod a zamítnout; opakovaně není v pořádku a firma několikrát žádala → zamítnout se smazáním nabídky.
- Po předání k řešení už jen Schválit/Zamítnout.
- Poznámka od inzerenta je součástí detailu; důvod zablokování nabídky z původní blokace se zobrazuje.

## Navigace a vazby
- Vzniká z žádosti inzerenta o odblokování (Business strana, přesná obrazovka není na této stránce uvedena).
- Detail → Inzerent, Profil, Nabídka, Nahlášení, Historie nahlášení.
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Nahlášený inzerát.
- Nápověda → Zpět.

## Data a entity
- **Tiket**: číslo události, stav/výsledek, data vytvoření/vyřízení, řešitel, důvod zablokování nabídky, poznámka od inzerenta, důvod zamítnutí/smazání, příznak bez možnosti odblokování.
- **Uživatel** (jméno, e-mail, telefon), **Inzerent**, **Profil**, **Nabídka**, **Nahlášení** (počet, historie), **Koš** (30denní retence).

## Obrázky (co na nich skutečně je)
1. **Detail tiketu Odblokování nabídky** – `.../2026-11/admin-tikety-odblokovani-detail.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-odblokovani-detail.png – Přifazený, #0000006, František Omáčka, Amrest a.s., Profil Amrest, Nabídka Kuchař do hotelu Orea, Nahlášení 3 nahlášení, Historie 60 nahlášení / 2 tikety, Důvod zablokování nabídky „Vulgární slova v textu nabídky“, Poznámka od inzerenta („…U nás v Ostravě je "Píčo" slušné slovo.“), i + Zpracovat. Potvrzuje text.
2. **Nápověda** – `.../admin-tikety-odblokovani-napoveda.png` – Řešení, Příklady nahlášení a–d, Rozhodnutí 1–3. Potvrzuje text.
3. **Zpracování tiketu** – `.../admin-tikety-odblokovani-zpracovani.png` – Schválit/Odblokovat nabídku, Zamítnout/Zamítnout odblokování nabídky, Předat k řešení/Vyřešit později. Potvrzuje text.
4. **Důvod zamítnutí odblokování nabídky** – `.../admin-tikety-odblokovani-duvod.png` – textarea s „Spostré slovo v textu“, zaškrtnutý checkbox Bez možnosti odblokování (smazat), oranžové varování o koši a 30 dnech, Zpět/Pokračovat. Potvrzuje text.
5. **Potvrzení schválení** – `.../admin-tikety-odblokovani-schvaleno-potvrzeni.png` – Souhrn „Nabídka bude odblokována a inzerentovi bude odeslán informační email“, Zpět/Schválit. Potvrzuje text.
6. **Úspěšně schválen** – `.../admin-tikety-odblokovani-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí – nabídka zůstává zablokovaná** – `.../admin-tikety-odblokovani-zamitnuti-blokovano.png` – Souhrn „Nabídka bude nadále zablokována…“, Důvod zamítnutí odblokování nabídky, Zpět/Zamítnout. Potvrzuje text.
8. **Zamítnutí – nabídka bude smazána** – `.../admin-tikety-odblokovani-zamitnuti-smazano.png` – Souhrn „Nabídka bude smazána…“, Důvod smazání nabídky „Opakovaně nebyly odstraněny vulgární slova v textu“, Zpět/Zamítnout. Potvrzuje text.
9. **Úspěšně zamítnut** – `.../admin-tikety-odblokovani-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
10. **Přifazený** – `.../admin-tikety-odblokovani-stav-prirazeny.png` – Přifazený, Převzal Lukáš Mára. Potvrzuje text.
11. **V řešení** – `.../admin-tikety-odblokovani-stav-v-reseni.png` – V řešení, Řeší Lukáš Mára. Potvrzuje text.
12. **Vyřízený, schváleno** – `.../admin-tikety-odblokovani-stav-schvaleno.png` – popisek „Nabídka byla odblokována“, Schváleno + Vyřízeno, Zpět. Potvrzuje text.
13. **Vyřízený, zamítnuto** – `.../admin-tikety-odblokovani-stav-zamitnuto.png` – dva červené popisky („Nabídka nebyla odblokována.“ / „Nabídka nebyla odblokována a byla smazána“) + šedé podtituly, Zamítnuto + Vyřízeno, Zpět. Potvrzuje text; zobrazuje obě varianty zamítnutí současně (mockup).

## Rozpory a otevřené otázky
- Obr. 8 (zamítnutí se smazáním) má tlačítko **Zamítnout** správně, na rozdíl od obdobného screenshotu u Nahlášeného inzerátu (kde je „Schválit“) – mezi stránkami nekonzistentní.
- Stavový screenshot zamítnutí (obr. 13) zobrazuje současně dvě varianty výsledku (zůstala blokovaná / byla smazána) – pravděpodobně mockup obou stavů v jednom; není popsáno, jak se liší zobrazení v reálu.
- Důvod zamítnutí zůstává v souhrnu varianty smazání jako „Důvod smazání nabídky“ – není vysvětlen vztah mezi polem Důvod zamítnutí žádosti a Důvodem smazání (zda se přepíše, nebo jde o dvě pole).
- Text „Volba Bez možnosti odblokování (smazat) znamená, že firma už nebude moci požádat o odblokování; nabídka se přesune do koše a po 30 dnech se automaticky smaže“ – na screenshotu je varování „Firma xyz sro…“, což je zřejmě placeholder.
- Není popsáno, kde přesně inzerent žádost o odblokování zadává (která obrazovka Business).
- Není popsán důvod, proč po vyřízení je v patičce „Zpět“ (obr. 12/13) místo „Zavřít“ jako u Nahlášeného inzerátu.

## Poznámka pro krokovou vizualizaci
- `Business – žádost o odblokování nabídky` → vznik tiketu `Nevyřízené`.
- `Výpis tiketů` → `Převzít` → `Detail tiketu (Přifazený)`.
- `Detail` → `i` → `Nápověda` → `Zpět`.
- `Detail` → `Zpracovat` → `Modal Zpracovat`:
  - `Schválit / Odblokovat nabídku` → `Souhrn (odblokována + e-mail)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno)`.
  - `Zamítnout` → `Důvod zamítnutí žádosti` (textarea + checkbox Bez možnosti odblokování) → `Pokračovat`:
    - bez checkboxu → `Souhrn (nadále zablokována)` → `Zamítnout` → `Úspěšně zamítnuto` → `Detail (Zamítnuto)`.
    - s checkboxem → `Souhrn (smazána + Důvod smazání)` → `Zamítnout` → `Úspěšně zamítnuto` → `Detail (Zamítnuto, smazáno; koš → 30 dní → auto-smazání)`.
  - `Předat k řešení` → `Souhrn` → potvrzení → `V řešení` → později jen Schválit/Zamítnout.
- Z detailu: `Nabídka`, `Inzerent`, `Profil`, `Nahlášení`, `Historie nahlášení`.

## Tooling potřeba v Atrium
- Stejný modalní wizard jako u Nahlášeného inzerátu + checkbox s oranžovým inline varováním a časovanou následnou akcí (koš → 30 dní → smazání).
- Model dvou variant zamítnutí (blokováno vs. smazáno) a jejich odrazu ve stavovém popisku.
- Vazby na historii nahlášení, nabídku, inzerenta a poznámku od inzerenta.
