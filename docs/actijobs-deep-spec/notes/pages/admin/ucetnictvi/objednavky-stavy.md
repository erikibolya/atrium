# Objednávky – Stavy

- **ID:** `admin/ucetnictvi/objednavky-stavy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/ucetnictvi/page/objednavky-stavy
- **Důvěryhodnost:** vysoká – každý z pěti stavů má vlastní screenshot detailu objednávky a text je s nimi v souladu; drobný rozdíl je u „Zaplacená“ (text zmiňuje „možnost storna“, která není na screenshotu přímo vidět) a v tom, že obr. 4 přidává k objednávce horní alert box s platebními údaji.

## Shrnutí
Přehled **stavů objednávky** v detailu objednávky v admin sekci Účetnictví. Stav určuje, jaké doklady a akce jsou u objednávky dostupné. Stránka ukazuje pět stavů: Čeká na platbu – Online, Čeká na platbu – Proforma, Zaplacená, Zaplacená + nezaplacený dobropis a Zrušená.

## Aktéři a oprávnění
- **Administrátor / účetní** v admin sekci Účetnictví (sidebar s aktivní položkou Objednávky a faktury) – prohlíží detail objednávky, stavy, doklady, platební údaje a otevírá Možnosti.
- Firma/uchazeč tyto interní detaily nevidí.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Společný layout detailu: nahoře drobečková navigace **„Účetnictví - Detail objednávky“**, bílá karta s názvem **„Objednávka <číslo>“**, řádky s ikonami (Datum objednávky, Stav objednávky, Interní číslo objednávky, Splatnost do, Platební metoda), sekce **Fakturační údaje** (firma, adresa, země, IČO, DIČ), sekce **Souhrn objednávky** (položky + Cena bez DPH, DPH 21 %, Cena celkem s DPH / Cena celkem), případně **Doklady** a **Platební údaje**, dole široké tlačítko **„··· Možnosti“**. Vlevo admin sidebar: Dashboard, Tikety, Firmy, Inzerce, **Objednávky a faktury** (aktivní teal), Promokody, Editace položek, Nastavení; vpravo nahoře Oznámení, Odhlášení.

1. **Čeká na platbu – Online** (obr. 1, `ucet-stav-ceka-online-trim-v3.png`):
   - Objednávka **203012569**, Datum objednávky 10.05.2021 - 15:22, Stav objednávky oranžový štítek s otazníkem **„Čeká na platbu“**, Interní číslo objednávky `IO36985214789654123`, Splatnost do 20.05.2021, Platební metoda **„Online převodem FIO“**.
   - Fakturační údaje: Google Czech Republic s.r.o., Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika, IČO: 27604977, DIČ: CZ27604977.
   - Souhrn: Členství CLASSIC 999 Kč; 50 000 AB 45 000 Kč; Cena bez DPH 45 999 Kč; DPH 21 % 9 660 Kč; Cena celkem s DPH 55 659 Kč.
   - Tlačítko „··· Možnosti“; žádná sekce Doklady/Platební údaje.
2. **Čeká na platbu – Proforma** (obr. 2, `ucet-stav-ceka-proforma-trim-v3.png`):
   - Stejná objednávka 203012569 a stejný oranžový stav **Čeká na platbu**, ale Platební metoda **„Bankovním převodem - Pro forma faktura“**.
   - Stejná fakturační údaje i souhrn (55 659 Kč).
   - Přibývá sekce **Doklady** s odkazem **„Pro forma faktura 40825215697“** (teal odkaz s ikonou dokumentu) a sekce **Platební údaje**: Variabilní symbol 190000096, Číslo účtu 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379 a vpravo QR kód pro platbu. Dole Možnosti.
3. **Zaplacená** (obr. 3, `ucet-stav-zaplacena-trim-v3.png`):
   - Objednávka **CZ2030120234897**, Datum objednávky 10.05.2021 - 15:22, zelený štítek s fajfkou **„Zaplacená“**, Interní č. objednávky 15488796321, Platební metoda **Offline převod** (bez Splatnosti do).
   - Fakturační údaje Google Czech Republic s.r.o. (stejné).
   - Souhrn: Členství VIP PLUS 7 999 Kč; 15 000 ActiBonů k členství 0 Kč; Cena bez DPH 7 999 Kč; Dph 21 % 1 679,79 Kč; Cena celkem 9 678,79 Kč.
   - **Doklady**: „Pro forma faktura č. PF-203-01-2023-511“; „Faktura - Daňový doklad č. VF-203-01-2023-2355“ se štítkem **Originál** (magenta); další dva řádky stejné faktury VF-203-01-2023-2355 se štítky **Převystavená 1** a **Převystavená 2** (šedé), a „Opravný daňový doklad č. OD-203-01-2023-3“. Dole Možnosti.
4. **Zaplacená + nezaplacený dobropis** (obr. 4, `ucet-stav-zaplacena-dobropis-trim-v3.png`):
   - Nahoře před kartou objednávky červený/pink alert box s trojúhelníkem **„Nevrácená částka za dobropis“**, uvnitř platební údaje: Variabilní symbol 190000096, Číslo účtu 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379, **K úhradě 49 608,79 Kč**, vpravo QR kód.
   - Objednávka CZ2030120234897, Stav: zelený štítek **Zaplacená** + červený štítek s trojúhelníkem **Nevrácená částka za dobropis**; Interní č. 15488796321, Platební metoda Offline převod.
   - Stejné fakturační údaje a souhrn (9 678,79 Kč).
   - Doklady: Pro forma faktura č. PF-203-01-2023-511; Faktura - Daňový doklad č. VF-203-01-2023-2355; Opravný daňový doklad č. OD-203-01-2023-3 (bez štítků Originál/Převystavená). Možnosti.
5. **Zrušená** (obr. 5, `ucet-stav-zrusena-trim-v3.png`):
   - Objednávka **203012569**, Datum objednávky 10.05.2021 - 15:22, červený štítek s křížkem **„Zrušená“**; zůstávají jen řádky Datum objednávky a Stav objednávky (bez interního čísla, splatnosti a platební metody).
   - Fakturační údaje Google Czech Republic s.r.o.
   - Souhrn: Členství CLASSIC 999 Kč; 50 000 AB 45 000 Kč; Cena bez DPH 45 999 Kč; DPH 21 % 9 660 Kč; Cena celkem s DPH 55 659 Kč.
   - Žádné Doklady ani Platební údaje; dole Možnosti.

## Uživatelský průběh (kroky)
1. Admin otevře objednávku z výpisu (viz Objednávky – Výpis a filtry) → systém zobrazí detail objednávky s aktuálním stavem.
2. Systém podle stavu a platební metody zobrazí dostupné sekce:
   - Čeká na platbu (Online převodem FIO) → bez dokladů a platebních údajů; dostupné Možnosti.
   - Čeká na platbu (Bankovním převodem - Pro forma faktura) → sekce Doklady s odkazem na Pro forma fakturu + Platební údaje s QR kódem.
   - Zaplacená → Doklady se štítky Originál / Převystavená 1 / Převystavená 2 + Opravný daňový doklad; Možnosti (text zmiňuje možnost storna).
   - Zaplacená + nezaplacený dobropis → nad objednávkou červený alert s výzvou k úhradě a platebními údaji + QR, stav nese oba štítky; Doklady obsahují i OD; Možnosti.
   - Zrušená → jen datum, stav, fakturační údaje a souhrn; Možnosti.
3. Klik na odkaz dokladu (např. „Pro forma faktura 40825215697“ nebo „Pro forma faktura č. PF-203-01-2023-511“) → otevře se okno/akce dokladu (viz stránka Doklady, převystavení/dobropis).
4. Klik na **Možnosti** → otevře se nabídka akcí (viz Převystavení a dobropis: Vystavit dobropis, Vystavit vrubopis, Převystavit fakturu; text u Zaplacené zmiňuje i storno).
5. U Zaplacené s nezaplaceným dobropisem je uživatel informován, že částka 49 608,79 Kč nebyla vrácena a má být uhrazena.

## Formuláře, pole a tabulky
Detail objednávky (čtecí tabulka label–hodnota):
- **Datum objednávky** (dd.mm.yyyy - HH:mm).
- **Stav objednávky** – barevný štítek: oranžový „Čeká na platbu“, zelený „Zaplacená“, červený „Zrušená“, červený „Nevrácená částka za dobropis“ (kombinuje se).
- **Interní číslo objednávky** (např. IO36985214789654123, 15488796321) – chybí u Zrušené.
- **Splatnost do** (datum, např. 20.05.2021) – jen u Čeká na platbu.
- **Platební metoda**: Online převodem FIO / Bankovním převodem - Pro forma faktura / Offline převod.
- **Fakturační údaje**: název firmy, ulice, město+PSČ, země, IČO, DIČ.
- **Souhrn objednávky**: řádky položek (členství, ActiBony) s cenami, Cena bez DPH, DPH 21 %, Cena celkem s DPH (nebo Cena celkem).
- **Doklady** (když existují): odkazy na PF/VF/OD se štítky Originál / Převystavená 1 / Převystavená 2.
- **Platební údaje** (když existují): Variabilní symbol, Číslo účtu, SWIFT, IBAN, QR kód; u nezaplaceného dobropisu navíc K úhradě.
- Tlačítko **··· Možnosti**.

## Pravidla a validace
- Stav objednávky řídí, jaké doklady a akce jsou dostupné (text úvodu).
- **Čeká na platbu** – oranžový štítek; dvě varianty podle platební metody: online (bez dokladů) vs. proforma (vystavená proforma faktura s platebními údaji a QR kódem).
- **Zaplacená** – zelený štítek, doklady PF/VF a možnost storna.
- **Zaplacená + nezaplacený dobropis** – objednávka je zaplacená, ale částka za dobropis nebyla vrácena → zobrazuje se červené upozornění „Nevrácená částka za dobropis“ a částka K úhradě.
- **Zrušená** – červený štítek; bez dokladů a platebních údajů.
- Částky a DPH: ukázka DPH 21 %, součet položek = cena bez DPH, DPH dopočtena, cena celkem = bez DPH + DPH (u 7 999 Kč je DPH 1 679,79 Kč, celkem 9 678,79 Kč).

## Navigace a vazby
- Vstup: **Objednávky – Výpis a filtry** → klik na kartu objednávky.
- Odkazy na doklady → **Doklady** (okno dokladu), **Převystavení a dobropis**.
- Tlačítko **Možnosti** → akce dokladu (Převystavení a dobropis) / případné storno.
- Související stránky: Objednávky – Výpis a filtry, Doklady.
- Sidebar adminu (v těchto screenshotech): Dashboard, Tikety, Firmy, Inzerce, Objednávky a faktury, Promokody, Editace položek, Nastavení.

## Data a entity
- **Objednávka**: číslo (203012569 / CZ2030120234897), datum, stav, interní číslo, splatnost, platební metoda.
- **Fakturační údaje**: firma, adresa, země, IČO, DIČ.
- **Položky objednávky**: členství (CLASSIC, VIP PLUS), ActiBony (50 000 AB, 15 000 ActiBonů k členství), ceny, DPH.
- **Doklady**: Pro forma faktura (PF), Faktura – Daňový doklad (VF) ve verzích Originál / Převystavená 1 / Převystavená 2, Opravný daňový doklad (OD).
- **Platební údaje**: variabilní symbol, číslo účtu, SWIFT, IBAN, QR kód, K úhradě.

## Obrázky (co na nich skutečně je)
1. **Objednávka – čeká na platbu (online)** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-stav-ceka-online-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-stav-ceka-online-trim-v3.png
   - Detail Objednávka 203012569, oranžový štítek Čeká na platbu, Interní číslo, Splatnost do 20.05.2021, Platební metoda Online převodem FIO, fakturační údaje Google, souhrn CLASSIC + 50 000 AB = 55 659 Kč, Možnosti, bez dokladů. Potvrzuje text.
2. **Objednávka – čeká na platbu (proforma)** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-stav-ceka-proforma-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-stav-ceka-proforma-trim-v3.png
   - Stejná objednávka, platební metoda Bankovním převodem - Pro forma faktura, Doklady s odkazem Pro forma faktura 40825215697, Platební údaje (VS, číslo účtu, SWIFT, IBAN) + QR kód. Potvrzuje text.
3. **Objednávka – zaplacená** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-stav-zaplacena-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-stav-zaplacena-trim-v3.png
   - Objednávka CZ2030120234897, zelený štítek Zaplacená, Offline převod, souhrn VIP PLUS + 15 000 AB = 9 678,79 Kč, Doklady PF, VF Originál, VF Převystavená 1, VF Převystavená 2, OD. Potvrzuje text; „storno“ na obrázku není vidět (bylo by v Možnostech).
4. **Objednávka – zaplacená s nezaplaceným dobropisem** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-stav-zaplacena-dobropis-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-stav-zaplacena-dobropis-trim-v3.png
   - Horní červený box „Nevrácená částka za dobropis“ s platebními údaji, K úhradě 49 608,79 Kč a QR; objednávka se štítky Zaplacená + Nevrácená částka za dobropis; Doklady PF/VF/OD. Potvrzuje text.
5. **Objednávka – zrušená** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/ucet-stav-zrusena-trim-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/ucet-stav-zrusena-trim-v3.png
   - Objednávka 203012569, červený štítek Zrušená, jen Datum a Stav, fakturační údaje Google, souhrn 55 659 Kč, Možnosti, bez dokladů. Potvrzuje text.

## Rozpory a otevřené otázky
- Text u **Zaplacené** zmiňuje „možnost storna“, ale žádný screenshot storno neukazuje; nabídka Možností není na této stránce vyfocená (je na stránce Převystavení a dobropis a obsahuje dobropis/vrubopis/převystavení).
- Detail objednávky na obr. 3/4 používá jiný formát čísla (CZ2030120234897) než obr. 1/2/5 (203012569) – ukázková data.
- U obr. 4 (nezaplacený dobropis) je stav Zaplacená rozšířen o druhý štítek a nad objednávkou je navíc platební box s K úhradě; text to popisuje jen větou o červeném upozornění.
- Formát „Dph 21 %“ vs „DPH 21 %“ kolísá mezi screenshoty.
- Chybí popis, jak se stavy mění (kdo přepíná na Zaplacenou/Zrušenou, zda automaticky podle platby – viz stránka Výpis účtu – párování plateb).

## Poznámka pro krokovou vizualizaci
- `Výpis objednávek → Klik karta objednávky → Detail objednávky`.
- Stavové větve detailu:
  - `Čeká na platbu (Online převodem FIO)` – bez Dokladů, bez Platebních údajů.
  - `Čeká na platbu (Bankovním převodem - Pro forma faktura)` – Doklady: Pro forma faktura → Platební údaje + QR.
  - `Zaplacená` – Doklady: PF, VF Originál/Převystavená 1/Převystavená 2, OD → Možnosti (storno/dobropis/vrubopis/převystavení).
  - `Zaplacená + Nevrácená částka za dobropis` – horní alert s K úhradě + QR, dvojitý štítek, doklady s OD.
  - `Zrušená` – jen datum/stav/fakturace/souhrn → Možnosti.
- Z každé varianty: `Klik doklad (PF/VF/OD) → Okno dokladu`; `Klik Možnosti → Převystavení a dobropis`.

## Tooling potřeba v Atrium
- Model stavového automatu objednávky (Čeká na platbu online/proforma, Zaplacená, Zaplacená s nevráceným dobropisem, Zrušená) a podmíněných sekcí detailu (Doklady, Platební údaje, alert box).
- Renderování stavových badge štítků (barvy/ikony) a vázaných dokumentů se štítky Originál / Převystavená n.
- Šablona detailu objednávky s QR kódem a platebními údaji; vazby na akce Možnosti.
