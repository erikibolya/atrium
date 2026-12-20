# Objednávky – Stavy

- **ID:** `admin/inzerenti-vap/objednavky-stavy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/objednavky-stavy
- **Důvěryhodnost:** střední (text je velmi stručný + 5 screenshotů/contact sheet; většina detailů pochází z contact sheetu, hlavní 4 stavy jsem ověřil na plných screenshotech; „Zrušená“ jen z contact sheetu)

## Shrnutí
Stránka dokumentuje **stavy objednávky** v detailu objednávky (Účetnictví → Detail objednávky): Čeká na platbu – Online, Čeká na platbu – Proforma, Zaplacená, Zaplacená + nezaplacený dobropis a Zrušená. Stav určuje, jaké doklady a akce jsou u objednávky dostupné. Účetnictví konkrétního inzerenta se otevírá z detailu inzerenta nebo z menu Možnosti; plná dokumentace komponenty je v samostatné knize Účetnictví.

## Aktéři a oprávnění
- **Admin** – prohlíží detail objednávky v sekci Účetnictví / Objednávky a faktury, vidí stav, fakturační údaje, souhrn, doklady, platební údaje a akce Možnosti.
- **Inzerent** – vlastník objednávky.
- Oprávnění rolí nejsou řešena.

## Obrazovky a stavy
Společný rámec detailu objednávky (všechny screenshoty):
- Breadcrumb **„Účetnictví · Detail objednávky“**, levé menu Dashboard, Tikety, Firmy, Inzerce, **Objednávky a faktury** (aktivní), Promokody, Editace položek, Nastavení.
- Karta „Objednávka <číslo>“ (např. 203012569 / CZ2030120234897): metadata s ikonami – Datum objednávky (datum - čas), Stav objednávky (barevný štítek), Interní číslo objednávky, Splatnost do, Platební metoda.
- Sekce **Fakturační údaje** (adresa firmy, IČO, DIČ), **Souhrn objednávky** (položky + Cena bez DPH / DPH 21 % / Cena celkem s DPH), **Doklady** (odkazy na PF/VF/OD), případně **Platební údaje** (Variabilní symbol, Číslo účtu, SWIFT, IBAN, QR kód) a dole tlačítko **„… Možnosti“**.

### 1. Čeká na platbu – Online – Obr. 1 (ucet-stav-ceka-online-trim-v3.png)
- Stav objednávky: oranžový štítek **Čeká na platbu** (s otazníkem); platební metoda „Online převodem FIO“.
- Metadata: Datum objednávky 10.05.2021 - 15:22, Interní číslo objednávky IO36985214789654123, Splatnost do 20.05.2021.
- Fakturační údaje: Google Czech Republic s.r.o., Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika, IČO 27604977, DIČ CZ27604977.
- Souhrn: Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč, Cena bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, Cena celkem s DPH 55 659 Kč. Bez sekce Doklady / Platební údaje, dole Možnosti.

### 2. Čeká na platbu – Proforma – Obr. 2 (ucet-stav-ceka-proforma-trim-v3.png)
- Stejná hlavička a stav **Čeká na platbu**; platební metoda „Bankovním převodem - Pro forma faktura“.
- Navíc sekce **Doklady**: „Pro forma faktura 40825215697“; **Platební údaje**: Variabilní symbol 1900000096, Číslo účtu 2900480379/2010, SWIFT FIОBCZPPXXX, IBAN CZ1820100000002900480379 + QR kód vpravo.
- Souhrn stejný (999 + 45 000 Kč = 55 659 Kč).

### 3. Zaplacená – Obr. 3 (ucet-stav-zaplacena-trim-v3.png)
- Objednávka **CZ2030120234897**; Datum objednávky 10.05.2021 - 15:22, zelený štítek **Zaplacená**, Interní č. objednávky 15488796321, Platební metoda „Offline převod“.
- Fakturační údaje Google Czech Republic s.r.o., Platnéřská 191/6, 110 00 Praha 1 - Staré město…
- Souhrn: Členství VIP PLUS 7 999 Kč, 15 000 ActiBonů k členství 0 Kč, Cena bez DPH 7 999 Kč, Dph 21 % 1 679,79 Kč, Cena celkem 9 678,79 Kč.
- Sekce **Doklady**: „Pro forma faktura č. PF-203-01-2023-511“, „Faktura - Daňový doklad č. VF-203-01-2023-2355“ (s fialovým štítkem **Originál**), dvakrát „Faktura - Daňový doklad č. VF-203-01-2023-2355“ se štítky **Převystavená 1** a **Převystavená 2**, „Opravný daňový doklad č. OD-203-01-2023-3“. Dole Možnosti.
- Text: „doklady PF/VF a možnost storna“.

### 4. Zaplacená + nezaplacený dobropis – Obr. 4 (ucet-stav-zaplacena-dobropis-trim-v3.png)
- Nahoře (!) červený pruh **„Nevrácená částka za dobropis“** s platebními údaji: Variabilní symbol 1900000096, Číslo účtu 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379, **K úhradě 49 608,79 Kč**, vpravo QR kód.
- Objednávka CZ2030120234897, Datum objednávky 10.05.2021 - 15:22, stav zelený štítek **Zaplacená** + červený štítek **Nevrácená částka za dobropis**, Interní č. objednávky 15488796321, Platební metoda Offline převod.
- Souhrn: Členství VIP PLUS 7 999 Kč, 15 000 ActiBonů k členství 0 Kč, Cena bez DPH 7 999 Kč, Dph 21 % 1 679,79 Kč, Cena celkem 9 678,79 Kč.
- Doklady: Pro forma faktura č. PF-203-01-2023-511; Faktura - Daňový doklad č. VF-203-01-2023-2355; Opravný daňový doklad č. OD-203-01-2023-3.
- Text: objednávka je zaplacená, ale částka za dobropis nebyla vrácena → červené upozornění „Nevrácená částka za dobropis“.

### 5. Zrušená – Obr. 5 (ucet-stav-zrusena-trim-v3.png)
- Dle contact sheetu: červený štítek **Zrušená**, metadata objednávky (Datum objednávky, Interní číslo, Platební metoda), Fakturační údaje, Souhrn objednávky (Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč, Cena bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, Cena celkem s DPH 55 659 Kč), dole Možnosti. Bez dokladů/platebních údajů.

## Uživatelský průběh (kroky)
1. Admin otevře **Účetnictví → Objednávky a faktury** (nebo z detailu inzerenta / menu Možnosti) → klikne na objednávku → **Detail objednávky** se stavem.
2. **Čeká na platbu (Online):** vidí oranžový štítek Čeká na platbu, platební metodu Online převodem FIO, splatnost, souhrn; tlačítko Možnosti.
3. **Čeká na platbu (Proforma):** navíc doklad „Pro forma faktura“ + Platební údaje s variabilním symbolem, účtem, SWIFT, IBAN a QR kódem pro zaplacení.
4. **Zaplacená:** zelený štítek Zaplacená, seznam dokladů (PF, VF Originál/Převystavená 1/2, OD), Možnosti (vč. storna / převystavení / dobropisu dle dalších stránek).
5. **Zaplacená + nezaplacený dobropis:** nahoře červený pruh s částkou „K úhradě“ a QR kódem → admin vidí, že dobropis nebyl vrácen; po vrácení částky stav přejde na Zaplacená (bez pruhu).
6. **Zrušená:** červený štítek Zrušená, metadata + souhrn, bez dokladů.

## Formuláře, pole a tabulky
- **Metadata objednávky:** Datum objednávky, Stav objednávky, Interní číslo objednávky, Splatnost do, Platební metoda.
- **Fakturační údaje:** firma, adresa, stát, IČO, DIČ.
- **Souhrn objednávky:** položky (Členství CLASSIC/VIP PLUS, ActiBony), Cena bez DPH, DPH 21 %, Cena celkem (s DPH).
- **Doklady:** Pro forma faktura (PF-…), Faktura – Daňový doklad (VF-…, štítky Originál / Převystavená 1 / Převystavená 2), Opravný daňový doklad (OD-…).
- **Platební údaje:** Variabilní symbol, Číslo účtu, SWIFT, IBAN, QR kód; u dobropisu „K úhradě“.
- **Akce:** „… Možnosti“ (dole).

## Pravidla a validace
- Stav objednávky určuje dostupné doklady a akce.
- **Čeká na platbu** = oranžový štítek; varianta Online vs Proforma (Proforma má vystavenou proformu + platební údaje s QR kódem a splatností).
- **Zaplacená** = zelený štítek; má PF/VF/OD a možnost storna; převystavená faktura se eviduje jako nová verze (Převystavená 1, Převystavená 2).
- **Nevrácená částka za dobropis** = objednávka zaplacená, ale částka za dobropis nevrátila → červené upozornění a „K úhradě“.
- **Zrušená** = červený štítek, bez dokladů.
- Mockupová čísla/částky jsou vzorová.

## Navigace a vazby
- Kniha **Účetnictví**; **Objednávky – Výpis a filtry** (výpis), **Doklady**, **Převystavení a dobropis**.
- Z detailu objednávky tlačítko **Možnosti** → převystavení faktury / dobropis (viz Převystavení a dobropis).
- Otevírá se z detailu inzerenta nebo z menu Možnosti inzerenta.

## Data a entity
- **Objednávka:** číslo (203012569 / CZ2030120234897), datum, stav, interní číslo, splatnost, platební metoda (Online převodem FIO, Bankovním převodem – Pro forma faktura, Offline převod), fakturační údaje, souhrn položek/DPH/celkem, doklady, platební údaje, částka k úhradě u dobropisu.
- **Doklady:** PF, VF (Originál, Převystavená 1, 2), OD.

## Obrázky (co na nich skutečně je)
1. **Objednávka – čeká na platbu (online)** — `.../2026-12/ucet-stav-ceka-online-trim-v3.png` — oranžový štítek Čeká na platbu, Online převodem FIO, Splatnost do 20.05.2021, souhrn 55 659 Kč, Možnosti. Potvrzuje text.
2. **Objednávka – čeká na platbu (proforma)** — `.../2026-12/ucet-stav-ceka-proforma-trim-v3.png` — Čeká na platbu, Bankovním převodem - Pro forma faktura, Doklady (Pro forma faktura 40825215697), Platební údaje + QR kód. Potvrzuje text.
3. **Objednávka – zaplacená** — `.../2026-12/ucet-stav-zaplacena-trim-v3.png` — zelený štítek Zaplacená, Offline převod, doklady PF-203-01-2023-511, VF-203-01-2023-2355 Originál / Převystavená 1 / Převystavená 2, OD-203-01-2023-3. Potvrzuje text.
4. **Objednávka – zaplacená s nezaplaceným dobropisem** — `.../2026-12/ucet-stav-zaplacena-dobropis-trim-v3.png` — nahoře červený pruh Nevrácená částka za dobropis, K úhradě 49 608,79 Kč, platební údaje + QR, štítky Zaplacená + Nevrácená částka za dobropis, doklady. Potvrzuje text.
5. **Objednávka – zrušená** — `.../2026-12/ucet-stav-zrusena-trim-v3.png` — dle contact sheetu červený štítek Zrušená, metadata, fakturační údaje, souhrn, Možnosti (bez dokladů). Potvrzuje text.

## Rozpory a otevřené otázky
- Text u Zaplacené zmiňuje „možnost storna“ – na screenshotu není tlačítko storna vidět, je skryté v menu Možnosti.
- Text u Čeká na platbu – Proforma popisuje „vystavená proforma faktura s platebními údaji a QR kódem“ – screenshot to potvrzuje.
- Nadpisy sekcí se drobně liší (Cena celkem s DPH vs Cena celkem, Dph 21 % vs DPH 21 %).
- Obr. 4 (nezaplacený dobropis) ukazuje K úhradě 49 608,79 Kč, což je jiná částka než souhrn objednávky 9 678,79 Kč – jde o mockupovou nekonzistenci (částka dobropisu).
- Obr. 1 a 2 mají číslo objednávky 203012569, Obr. 3 a 4 CZ2030120234897.
- Chybí popis přechodů mezi stavy (kdo/kdy mění stav) – plyne z kontextu plateb a dobropisů.

## Poznámka pro krokovou vizualizaci
- `Objednávky – Výpis` → klik objednávka → `Detail objednávky`.
- Větve stavu:
  - `Čeká na platbu – Online` (oranžový štítek, platební metoda Online převodem FIO, bez dokladů).
  - `Čeká na platbu – Proforma` (+ Doklady: Pro forma faktura; + Platební údaje s VS, účtem, QR kódem; Splatnost do).
  - `Zaplacená` (zelený štítek, PF + VF Originál/Převystavená + OD, Možnosti).
  - `Zaplacená + nezaplacený dobropis` (červený pruh nahoře „Nevrácená částka za dobropis“ + K úhradě + QR kód; štítky Zaplacená + Nevrácená částka za dobropis).
  - `Zrušená` (červený štítek, bez dokladů).
- `Detail objednávky` → **Možnosti** → Převystavení faktury / Vystavení dobropisu / Vystavení vrubopisu (viz stránka Převystavení a dobropis).

## Tooling potřeba v Atrium
- Detail karty objednávky se sekcemi (metadata grid, Fakturační údaje, Souhrn objednávky s DPH řádky, Doklady s odkazy a verzovacími štítky Originál/Převystavená N, Platební údaje s QR kódem).
- Barevné stavové štítky a kombinované štítky (Zaplacená + warning), horní červený banner s platebními údaji a QR kódem.
- Napojení na modaly převystavení/dobropis a stavy objednávky.
