# Tikety – Schválení názvu inzertního profilu

- **ID:** `admin/tikety-r16/tikety-schvaleni-nazvu-inzertniho-profilu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-nazvu-inzertniho-profilu
- **Důvěryhodnost:** vysoká – 12 screenshotů (obr. 1 a 9 jsou stejný soubor) pokrývá detail, nápovědu, Zpracovat, důvod, souhrny, výsledky i stavy; text odpovídá. Rozpory: zamítací souhrn má tlačítko „Schválit“, v detailu jsou duplicitní odkazy „www.amrest.cz/KFC“ a duplicitní poznámka, řádek „Název profilu“ je v detailu použit pro dvojici původní/nový název.

## Shrnutí
Tiket Schválení názvu inzertního profilu vzniká, když inzerent požádá o schválení nového názvu inzertního profilu. Admin projde odkazy, poznámky a ověří, zda mezi firmou a požadovaným názvem existuje souvislost (komerční/propagační užití, franchisa, značka, e-shop, obchod/provozovna); podle toho tiket schválí nebo zamítne s důvodem.

## Aktéři a oprávnění
- **Inzerent (firma)** – žádá o schválení nového názvu inzertního profilu; dodává odkaz na ověření názvu a poznámku; dostává informační e-mail.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, projde odkazy/poznámky, schválí/zamítne (s důvodem), případně předá k řešení.
- Externí pomocný odkaz: **firmy.cz**.

## Obrazovky a stavy
### Detail tiketu (obr. 1, 9)
- Karta/modal „Schválení názvu inzertního profilu“, popis „Inzerent žádá o schválení názvu inzertního profilu“.
- Řádky: **Tiket** `#0000006`; Stav (Přifazený modrý / V řešení fialový / Schváleno + Vyřízeno / Zamítnuto + Vyřízeno); Vytvořeno `01.02.2025 - 11:32`; Převzal / Řeší / Vyřídil.
- Uživatelské údaje: Uživatel „František Omáčka“; Email „frantisek.omacka@amrest.cz“; Telefon „+420 752 569 852“; Inzerent „Amrest a.s.“.
- Sekce **Název inzertního profilu**: dva řádky – červená ikona mínus **Amrest a.s.** (původní) a zelená ikona plus **KFC** (nový).
- Sekce „Další informace a nástroje“:
  - **Odkazy na ověření názvu profilu :** dva tyrkysové odkazy (na screenshotu oba „www.amrest.cz/KFC“).
  - **Poznámka inzerenta**: „Vše najdete na našich webových stránkách“ (na screenshotu dvakrát pod sebou).
  - **Pomocné odkazy :** tlačítko **firmy.cz**.
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení **Zavřít**.

### Nápověda (obr. 2)
- Modal „Schválení názvu inzertního profilu / Nápověda“:
- **Řešení:** „Projdi všechny odkazy, poznámky a zkus najít souvislost mezi firmou a názvem profilu“.
- **Možnosti ověření:** 1. Firma používá tento název jako komerční/propagační; 2. Firma drží právo jako Franchisant využívat tento název; 3. Firma má značku s tímto názvem; 4. Firma má e-shop s tímto názvem; 5. Firma má obchod / provozovnu služeb s tímto názvem.
- **Rozhodnutí:** 1. Pokud najdeš souvislost můžeš schválit tiket; 2. Pokud nenajdeš souvislost tiket zamítni.
- Dole **Zpět**.

### Zpracování tiketu (obr. 3)
- Modal „Schválení názvu inzertního profilu / Zpracovat“: **Schválit** („Schválit nový název“), **Zamítnout** („Zamítnout nový název“), **Předat k řešení** („Vyřešit později“), dole **Zpět**.

### Důvod zamítnutí (obr. 4)
- Modal „Schválení názvu inzertního profilu / Důvod“: textarea **Důvod zamítnutí nového názvu inzertního profilu** (šedý podtitul „Jazyk komunikace: Němčina“), předvyplněno „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“; dole Zpět / Pokračovat.

### Potvrzení schválení (obr. 5)
- Modal „Souhrn“: „Opravdu si přejete schválit tento tiket?“ `#0000006`; růžový text „Nový název bude schválen a bude odeslán informační email“; tlačítka Zpět / **Schválit**.

### Výsledek schválení (obr. 6)
- Check, „Tento tiket byl úspěšně schválen“, `#0000006`, **Ok**.

### Zamítnutí – potvrzení (obr. 7)
- Modal „Schválení názvu inzertního profilu / Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`; růžový text „Nový název bude zamítnut a bude odeslán informační email“; dole **Důvod zamítnutí nového názvu inzertního profilu** + hodnota „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“; tlačítka Zpět / **Schválit** (chybně místo Zamítnout).

### Výsledek zamítnutí (obr. 8)
- Check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, **Ok**.

### Stavové varianty (obr. 9–12)
- **Přifazený (obr. 9)**: stejný soubor jako obr. 1 (Schválení názvu inzertního profilu, Přifazený, Převzal Lukáš Mára, Název inzertního profilu: Amrest a.s. → KFC, odkazy, poznámka, firmy.cz, i + Zpracovat).
- **V řešení (obr. 10)**: V řešení, Lukáš Mára, i + Zpracovat.
- **Vyřízený – schváleno (obr. 11)**: zelený popisek „Nový název inzertního profilu byl schválen“; badge ✓ Schváleno + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zavřít**.
- **Vyřízený – zamítnuto (obr. 12)**: červený popisek „Nový název inzertního profilu nebyl schválen“ + šedý podtitul „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“; badge ✕ Zamítnuto + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zavřít**.

## Uživatelský průběh (kroky)
1. Inzerent požádá o schválení nového názvu inzertního profilu → vznikne tiket (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí původní název (mínus) a nový název (plus), odkazy na ověření, poznámku inzerenta, odkaz firmy.cz.
3. Projde odkazy na ověření a poznámku, případně firmy.cz → hledá souvislost mezi firmou a názvem.
4. Klikne **i** → Nápověda (5 možností ověření, 2 rozhodnutí) → Zpět.
5. Klikne **Zpracovat**:
   - **Schválit** → Souhrn „Nový název bude schválen a bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, nový název schválen, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí nového názvu inzertního profilu (např. „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“) → Pokračovat → Souhrn „Nový název bude zamítnut a bude odeslán informační email“ + důvod → potvrdit → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, e-mail.
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
6. Po vyřízení tlačítko **Zavřít**.

## Formuláře, pole a tabulky
- Důvod zamítnutí nového názvu inzertního profilu (textarea, předvyplněný text; podtitul „Jazyk komunikace: Němčina“).
- Sekce Název inzertního profilu: původní (mínus, červeně) → nový (plus, zeleně).
- Odkazy na ověření názvu profilu (klikací tyrkysové URL), Poznámka inzerenta (text), Pomocné odkazy (firmy.cz).
- Souhrnné modaly s texty Zpět / potvrzovací tlačítko.

## Pravidla a validace
- Schválení možné, pokud existuje souvislost mezi firmou a názvem profilu: firma používá název komerčně/propagačně; drží právo jako franchisant; má značku s tímto názvem; má e-shop s tímto názvem; má obchod/provozovnu služeb s tímto názvem.
- Pokud souvislost neexistuje → tiket zamítnout s důvodem (např. „mezi požadovaným názvem a firmou není žádná souvislost“).
- Při schválení/zamítnutí odeslán informační e-mail inzerentovi.
- V detailu se porovnává původní a nový název.
- Po předání k řešení (obecné pravidlo) už jen Schválit/Zamítnout.

## Navigace a vazby
- Vzniká ze žádosti inzerenta o nový název inzertního profilu (Business – profil inzerenta; přesná obrazovka zde není).
- Detail → Inzerent (odkaz), Odkazy na ověření názvu profilu (externí URL), firmy.cz (externí).
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Inzerent.
- Analogické typy: Schválení loga, Zběžná kontrola názvu profilu.

## Data a entity
- **Tiket**: číslo, stav/výsledek, data vytvoření/vyřízení, řešitel, popis výsledku, důvod zamítnutí.
- **Inzerent / Profil**: název firmy, původní název profilu, nový název profilu, uživatel, e-mail, telefon, odkazy na ověření, poznámka inzerenta.

## Obrázky (co na nich skutečně je)
1. **Detail tiketu** – `.../2026-11/admin-tikety-nazev-detail-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-nazev-detail-v2.png – Schválení názvu inzertního profilu, Přifazený, #0000006, František Omáčka, Inzerent Amrest a.s., Název inzertního profilu: Amrest a.s. (mínus) → KFC (plus), Odkazy na ověření názvu profilu: www.amrest.cz/KFC (2×), Poznámka inzerenta „Vše najdete na našich webových stránkách“ (2×), Pomocné odkazy firmy.cz, i + Zpracovat. Potvrzuje text. Mockup duplicity (2 stejné odkazy, 2 stejné poznámky).
2. **Nápověda** – `.../admin-tikety-nazev-napoveda-v2.png` – Řešení, Možnosti ověření 1–5, Rozhodnutí 1–2. Potvrzuje text.
3. **Zpracování tiketu** – `.../admin-tikety-nazev-zpracovani.png` – Schválit/Schválit nový název, Zamítnout/Zamítnout nový název, Předat k řešení/Vyřešit později. Potvrzuje text.
4. **Důvod zamítnutí nového názvu inzertního profilu** – `.../admin-tikety-nazev-duvod.png` – Důvod zamítnutí nového názvu inzertního profilu, podtitul „Jazyk komunikace: Němčina“, text „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“, Zpět/Pokračovat. Potvrzuje text.
5. **Potvrzení schválení názvu** – `.../admin-tikety-nazev-schvaleno-potvrzeni.png` – Souhrn „Nový název bude schválen a bude odeslán informační email“, Zpět/Schválit. Potvrzuje text.
6. **Úspěšně schválen** – `.../admin-tikety-nazev-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí nového názvu** – `.../admin-tikety-nazev-zamitnuti.png` – Souhrn „Nový název bude zamítnut a bude odeslán informační email“, Důvod zamítnutí nového názvu inzertního profilu, tlačítka Zpět / **Schválit** (chybně). Ochylka v labelu tlačítka.
8. **Úspěšně zamítnut** – `.../admin-tikety-nazev-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
9. **Přifazený** – `.../admin-tikety-nazev-detail-v2.png` (STEJNÝ soubor jako obr. 1) – Přifazený detail. Potvrzuje text.
10. **V řešení** – `.../admin-tikety-nazev-stav-v-reseni.png` – V řešení, Lukáš Mára, i + Zpracovat. Potvrzuje text.
11. **Vyřízený, schváleno** – `.../admin-tikety-nazev-stav-schvaleno.png` – zelený popisek „Nový název inzertního profilu byl schválen“, Schváleno + Vyřízeno, Zavřít. Potvrzuje text.
12. **Vyřízený, zamítnuto** – `.../admin-tikety-nazev-stav-zamitnuto.png` – červený popisek „Nový název inzertního profilu nebyl schválen“ + šedý podtitul „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“, Zamítnuto + Vyřízeno, Zavřít. Potvrzuje text.

## Rozpory a otevřené otázky
- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout – stejná nekonzistence jako u Ověření identity firmy, Fakturačních údajů a Schválení loga.
- Screenshot detailu (obr. 1) obsahuje duplicitní odkazy na ověření i duplicitní poznámku inzerenta – pravděpodobně mockup; není popsáno, kolik odkazů/poznámek může inzerent zadat.
- Podtitul „Jazyk komunikace: Němčina“ není vysvětlen (pravděpodobně jazyk e-mailu inzerentovi).
- Není popsán rozdíl mezi „Zběžná kontrola názvu profilu“ a „Schválení názvu inzertního profilu“.
- Není popsáno, kde inzerent nový název zadává (která obrazovka Business), ani zda se nový název po schválení propíše do nabídek.
- Obr. 9 je duplicitní soubor s obr. 1.

## Poznámka pro krokovou vizualizaci
- `Business – žádost o nový název inzertního profilu` → vznik tiketu `Schválení názvu inzertního profilu (Nevyřízené)`.
- `Výpis tiketů` → `Převzít` → `Detail tiketu (Přifazený)` (Amrest a.s. → KFC, odkazy, poznámka, firmy.cz).
- `Detail` → `Odkazy na ověření názvu profilu` / `firmy.cz` → externí ověření → zpět.
- `Detail` → `i` → `Nápověda` → `Zpět`.
- `Detail` → `Zpracovat`:
  - `Schválit` → `Souhrn (nový název schválen + e-mail)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno, Zavřít)`.
  - `Zamítnout` → `Důvod zamítnutí nového názvu` (textarea) → `Pokračovat` → `Souhrn (nový název zamítnut + e-mail + důvod)` → potvrdit → `Úspěšně zamítnuto` → `Detail (Vyřízený, Zamítnuto, Zavřít)`.
  - `Předat k řešení` → `Souhrn` → potvrzení → `V řešení`.
- Rozhodovací uzel: `Existuje souvislost firma ↔ název?` (5 možností ověření) → Ano → Schválit; Ne → Zamítnout + důvod.

## Tooling potřeba v Atrium
- Komponenta porovnání starý/nový text (mínus/plus) + seznam externích odkazů na ověření a poznámku inzerenta.
- Stejná modalní mechanika + externí odkaz firmy.cz.
- Model 5 možností ověření jako rozhodovacích kritérií v krokové vizualizaci.
