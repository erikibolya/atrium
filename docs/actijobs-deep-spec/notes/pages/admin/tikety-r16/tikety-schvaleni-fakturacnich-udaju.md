# Tikety – Schválení fakturačních údajů

- **ID:** `admin/tikety-r16/tikety-schvaleni-fakturacnich-udaju`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-fakturacnich-udaju
- **Důvěryhodnost:** vysoká – 12 screenshotů pokrývá detail, nápovědu, Zpracovat, důvod, souhrny, výsledky i stavy; text odpovídá. Rozpory: zamítací souhrn má tlačítko „Schválit“, text detailu uvádí „původní a nové DIČ“ (screenshot přesně tak), v popisu detailu text zmiňuje e-mail/telefon.

## Shrnutí
Tiket Schválení fakturačních údajů vzniká, když firma požádá o schválení upravených fakturačních údajů, nejčastěji změny DIČ. Admin ověří nové DIČ v ARES/DPH; pokud je zaneseno, tiket schválí, jinak zamítne s důvodem. Po vyřízení přijde inzerentovi informační e-mail.

## Aktéři a oprávnění
- **Firma/inzerent** – žádá o schválení upravených fakturačních údajů (změna DIČ); dostává informační e-mail.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, ověří ARES/DPH, schválí/zamítne, případně předá k řešení.
- Externí pomocné odkazy: **Ares**, **DPH**.

## Obrazovky a stavy
### Detail tiketu (obr. 1, 9)
- Karta/modal „Schválení fakturačních údajů“, popis „Firma žádá o schválení upravených fakturačních údajů“.
- Řádky: **Tiket** `#0000006`; Stav (Přifazený modrý / V řešení fialový / Schváleno + Vyřízeno / Zamítnuto + Vyřízeno); Vytvořeno `01.02.2025 - 11:32`; Převzal / Řeší / Vyřídil.
- Uživatelské údaje: Uživatel „František Omáčka“; Email „frantisek.omacka@amrest.com“; Telefon „+420 752 569 852“; Inzerent „Amrest a.s.“ (odkaz).
- Sekce **Upravené údaje**: řádek s červenou ikonou mínus **DIČ: CZ27604977** (původní) a řádek se zelenou ikonou plus **DIČ: CZ27604456** (nové). (Na screenshotu tedy jen DIČ, žádné jiné fakturační pole.)
- Sekce „Další informace a nástroje“: **Pomocné odkazy :** tlačítka **Ares**, **DPH**.
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení **Zavřít**.

### Nápověda (obr. 2)
- Modal „Schválení fakturačních údajů / Nápověda“: **Řešení:** „Projdi odkazy do Aresu, DPH a podívej se zda je u této firmy zaneseno nové DIČ“.
- **Rozhodnutí:** 1. Pokud je DIČ zaneseno v ARESU tiket schválíš. 2. Pokud není DIČ zaneseno v ARESU tiket zamítneš. Do důvodu napišeš např. "Změněné DIČ jsme nenašli v oficiálních rejstřících".
- Dole **Zpět**.

### Zpracování tiketu (obr. 3)
- Modal „Schválení fakturačních údajů / Zpracovat“: **Schválit** („Schválit úpravu fakturačních údajů“), **Zamítnout** („Zamítnout úpravu fakturačních údajů“), **Předat k řešení** („Vyřešit později“), dole **Zpět**.

### Důvod zamítnutí (obr. 4)
- Modal „Schválení fakturačních údajů / Důvod“: textarea **Důvod zamítnutí úpravy fakturačních údajů** (předvyplněno „Změněné DIČ jsme nenašli v oficiálních rejstřících“); dole Zpět / Pokračovat.

### Potvrzení schválení (obr. 5)
- Modal „Souhrn“: „Opravdu si přejete schválit tento tiket?“ `#0000006`; růžový text „Úprava fakturačních údajů bude schválena a bude odeslán informační email“; tlačítka Zpět / **Schválit**.

### Výsledek schválení (obr. 6)
- Check, „Tento tiket byl úspěšně schválen“, `#0000006`, **Ok**.

### Zamítnutí – potvrzení (obr. 7)
- Modal „Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`; růžový text „Úprava fakturačních údajů bude zamítnuta a bude odeslán informační email“; tlačítka Zpět / **Schválit** (takto na screenshotu).

### Výsledek zamítnutí (obr. 8)
- Check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, **Ok**.

### Stavové varianty (obr. 9–12)
- **Přifazený (obr. 9)**: Přifazený, Převzal Lukáš Mára, kompletní detail, i + Zpracovat.
- **V řešení (obr. 10)**: V řešení, Lukáš Mára, i + Zpracovat.
- **Vyřízený – schváleno (obr. 11)**: zelený popisek „Úprava fakturačních údajů byla schválena“; badge ✓ Schváleno + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zavřít**.
- **Vyřízený – zamítnuto (obr. 12)**: červený popisek „Úprava fakturačních údajů nebyla schválena“ + šedý podtitul „Změněné DIČ jsme nenašli v oficiálních rejstřících“; badge ✕ Zamítnuto + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; dole **Zavřít**.

## Uživatelský průběh (kroky)
1. Firma požádá o schválení upravených fakturačních údajů (typicky změna DIČ) → vznikne tiket (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → vidí původní DIČ (červeně -) a nové DIČ (zeleně +).
3. Klikne na pomocné odkazy **Ares** / **DPH** → ověří existenci nového DIČ v rejstříku.
4. Klikne **i** → Nápověda (postup + 2 rozhodnutí) → Zpět.
5. Klikne **Zpracovat**:
   - **Schválit** → Souhrn „Úprava fakturačních údajů bude schválena a bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, údaje schváleny, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí úpravy fakturačních údajů (např. „Změněné DIČ jsme nenašli v oficiálních rejstřících“) → Pokračovat → Souhrn „…bude zamítnuta a bude odeslán informační email“ → potvrdit → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, e-mail.
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
6. Po vyřízení tlačítko **Zavřít**.

## Formuláře, pole a tabulky
- Důvod zamítnutí úpravy fakturačních údajů (textarea).
- Řádky Upravené údaje: původní DIČ (minus, červeně) → nové DIČ (plus, zeleně).
- Pomocné odkazy Ares, DPH.
- Souhrnné modaly s texty Zpět / potvrzovací tlačítko.

## Pravidla a validace
- Pokud je nové DIČ zaneseno v ARESU → tiket schválit.
- Pokud není DIČ zaneseno v ARESU → tiket zamítnout a do důvodu napsat např. „Změněné DIČ jsme nenašli v oficiálních rejstřících“.
- Při schválení/zamítnutí se odesílá informační e-mail.
- Upravené údaje zobrazují původní a novou hodnotu (DIČ).
- Po předání k řešení (obecné pravidlo) už jen Schválit/Zamítnout.

## Navigace a vazby
- Vzniká z požadavku firmy na úpravu fakturačních údajů (Business – pravděpodobně detail firmy/fakturační údaje; přesná obrazovka na této stránce není).
- Detail → Inzerent (odkaz), pomocné odkazy Ares, DPH.
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Inzerent (kde je tlačítko „»“ pro detail fakturačních údajů).

## Data a entity
- **Tiket**: číslo, stav/výsledek, data vytvoření/vyřízení, řešitel, popis výsledku, důvod zamítnutí.
- **Firma/Inzerent**: název, původní DIČ, nové DIČ, e-mail, telefon, uživatel.
- **ARES / DPH** – externí evidence.

## Obrázky (co na nich skutečně je)
1. **Detail tiketu** – `.../2026-11/admin-tikety-fakturacni-detail.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-fakturacni-detail.png – Přifazený, #0000006, Uživatel František Omáčka, Email, Telefon, Inzerent Amrest a.s., Upravené údaje: DIČ: CZ27604977 (červeně -), DIČ: CZ27604456 (zeleně +), Pomocné odkazy Ares/DPH, i + Zpracovat. Potvrzuje text.
2. **Nápověda** – `.../admin-tikety-fakturacni-napoveda.png` – Řešení (Ares, DPH, nové DIČ), Rozhodnutí 1–2 včetně příkladu důvodu. Potvrzuje text.
3. **Zpracování tiketu** – `.../admin-tikety-fakturacni-zpracovani.png` – Schválit/Schválit úpravu fakturačních údajů, Zamítnout/Zamítnout úpravu fakturačních údajů, Předat k řešení/Vyřešit později. Potvrzuje text.
4. **Důvod zamítnutí úpravy fakturačních údajů** – `.../admin-tikety-fakturacni-duvod.png` – textarea s textem „Změněné DIČ jsme nenašli v oficiálních rejstřících“, Zpět/Pokračovat. Potvrzuje text.
5. **Potvrzení schválení** – `.../admin-tikety-fakturacni-schvaleno-potvrzeni.png` – Souhrn „Úprava fakturačních údajů bude schválena a bude odeslán informační email“, Zpět/Schválit. Potvrzuje text (bez čísla tiketu v těle? číslo #0000006 je vidět).
6. **Úspěšně schválen** – `.../admin-tikety-fakturacni-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí úpravy fakturačních údajů** – `.../admin-tikety-fakturacni-zamitnuti.png` – Souhrn „Úprava fakturačních údajů bude zamítnuta a bude odeslán informační email“, tlačítka Zpět / **Schválit**. Text je zamítací, tlačítko „Schválit“ (rozpor v labelu).
8. **Úspěšně zamítnut** – `.../admin-tikety-fakturacni-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
9. **Přifazený** – `.../admin-tikety-fakturacni-stav-prirazeny.png` – Přifazený, Převzal Lukáš Mára, kompletní detail. Potvrzuje text.
10. **V řešení** – `.../admin-tikety-fakturacni-stav-v-reseni.png` – V řešení, Lukáš Mára. Potvrzuje text.
11. **Vyřízený, schváleno** – `.../admin-tikety-fakturacni-stav-schvaleno.png` – zelený popisek „Úprava fakturačních údajů byla schválena“, Schváleno + Vyřízeno, Zavřít. Potvrzuje text.
12. **Vyřízený, zamítnuto** – `.../admin-tikety-fakturacni-stav-zamitnuto.png` – červený popisek „Úprava fakturačních údajů nebyla schválena“ + šedý podtitul „Změněné DIČ jsme nenašli v oficiálních rejstřících“, Zamítnuto + Vyřízeno, Zavřít. Potvrzuje text.

## Rozpory a otevřené otázky
- Zamítací souhrn (obr. 7) má tlačítko **Schválit** místo Zamítnout (stejná nekonzistence jako u Ověření identity firmy).
- Text detailu říká „upravené údaje – původní a nové DIČ“, ale název tiketu je obecně „fakturačních údajů“ – není popsáno, zda lze měnit i jiná pole (adresa, název, IČO) a zda se zobrazují stejně (na screenshotu jen DIČ).
- Není popsáno, kde přesně firma úpravu žádá (pravděpodobně Business – fakturační údaje/inzerent, kde je tlačítko „»“).
- Není popsáno, co se stane se schválenými údaji (zda se přepíšou původní fakturační údaje firmy) – jen „bude schválena“.
- Chybí důvod zamítnutí v souhrnu zamítnutí (na rozdíl od Převzetí firmy, kde se důvod v souhrnu zobrazuje) – na screenshotu obr. 7 důvod není.

## Poznámka pro krokovou vizualizaci
- `Business – žádost o změnu fakturačních údajů` → vznik tiketu `Schválení fakturačních údajů (Nevyřízené)`.
- `Výpis tiketů` → `Převzít` → `Detail tiketu (Přifazený)` (původní DIČ - / nové DIČ +).
- `Detail` → `Ares` / `DPH` → externí ověření → zpět.
- `Detail` → `i` → `Nápověda` → `Zpět`.
- `Detail` → `Zpracovat`:
  - `Schválit` → `Souhrn (bude schválena + e-mail)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno, Zavřít)`.
  - `Zamítnout` → `Důvod zamítnutí úpravy` (textarea, předvyplněný text) → `Pokračovat` → `Souhrn (bude zamítnuta + e-mail)` → potvrdit → `Úspěšně zamítnuto` → `Detail (Vyřízený, Zamítnuto, Zavřít)`.
  - `Předat k řešení` → `Souhrn` → potvrzení → `V řešení`.
- Rozhodovací uzel: `Je nové DIČ v ARESu?` → Ano → Schválit; Ne → Zamítnout + důvod.

## Tooling potřeba v Atrium
- Komponenta diff/dvojice hodnot (původní mínus červeně → nové plus zeleně) v detailu tiketu.
- Stejná modalní mechanika + externí odkazy Ares/DPH.
- Rozhodovací uzel ARES → schválit/zamítnout v krokové vizualizaci.
