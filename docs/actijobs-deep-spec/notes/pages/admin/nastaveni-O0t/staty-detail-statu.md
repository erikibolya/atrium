# Státy – Detail státu

- **ID:** `admin/nastaveni-O0t/staty-detail-statu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-detail-statu
- **Důvěryhodnost:** vysoká – 2 screenshoty (sbalené a rozbalené sekce) sedí s textem a ukazují všechny sekce i jejich obsah; drobný nesoulad je jen v demo datech (Výchozí jazyk „Deutsch DE - CHF“ pro Českou Republiku a OSS zapnuto).

## Shrnutí
**Detail státu** v administraci zobrazuje veškeré nastavení platné pro danou zemi – API služby, výchozí jazyk, měnu, fakturační údaje ActiUnit, formáty faktur, bankovní údaje ActiUnit, sazby DPH a platební metody. Slouží jako rozcestník/nastavení pro správu služeb a financí v jednotlivých zemích.

## Aktéři a oprávnění
- **Admin** v administraci – sidebar: Dashboard, Tikety, Firmy, Inzerce, Promo kódy, Editace položek, **Nastavení** (aktivní), Uživatelé; nahoře Logo napis, Oznámení, Odhlášení.
- Může přepínat stát, rozbalovat sekce, přepínat API služby a OSS, editovat sekce (tužka) a odebírat platební metody (×).
- Firmy/uchazeči nevidí.

## Obrazovky a stavy
1. **Detail státu – sbalené sekce** (obr. 1 `staty-detail-sbaleno.png`):
   - Breadcrumb **„Nastavení - Nastavení států - Česká Republika“**.
   - Nahoře select státu s vlajkou: **Česká Republika** (šipka dolů).
   - Sbalené sekce (šedé pruhy s ikonou štítku): **API služby**, **Výchozí jazyk** (náhled Deutsch DE - CHF), **Měna** (Česká koruna CZK), **Fakturační údaje ActiUnit**, **Formáty faktur**, **Bankovní údaje ActiUnit**, **Sazby DPH**, **Platební metody** – každá s teal čtvercovou tužkou vpravo (editace); u API služeb jsou vidět jen hlavičky/obsah po rozbalení.
2. **Detail státu – rozbalené sekce** (obr. 2 `staty-detail-rozbaleno.png`):
   - **API služby**: 4 řádky s přepínači (teal = zapnuto) – **Registrace**, **Přihlášení**, **Nákup služeb**, **Zveřejnění inzerce**.
   - **Výchozí jazyk**: `Deutsch` / `DE - CHF` (v mocku pro ČR; pravděpodobně demo hodnota) + teal tužka.
   - **Měna**: `Česká koruna` / `CZK` + tužka.
   - **Fakturační údaje ActiUnit**: `ACTIUNIT s.r.o.`, `Kaprova 42/14`, `110 00 Praha 1 - Staré Město`, `Česká Republika`, `IČO: 24736759`, `DIČ: CZ24736759`; pod tím toggle **„Fakturace v režimu OSS (Slovenská DPH)“** (zapnuto) + tužka.
   - **Formáty faktur**: chipy **PDF** a **ISDOC** s × (lze odebrat) + tužka.
   - **Bankovní údaje ActiUnit**: `Název banky: FIO`, `Název účtu: Jobs.cz`, `Číslo účtu: 2900480379/2010`, `IBAN: CZ1820100000002900480379`, `SWIFT: FIOBCZPPXXX` + tužka.
   - **Sazby DPH**: `Digitální produkt` – `21% DPH` + tužka.
   - **Platební metody**: seznam metod s ikonami a červeným × (odebrat): `Kreditní kartou` (ikona karty), `Apple pay`, `Google pay`, `Online bankovní převod - Česká spořitelna`, `Online bankovní převod - Komerční banka`, `Online bankovní převod - Fio banka`; sekce má teal tužku pro editaci.

## Uživatelský průběh (kroky)
1. Admin na výpisu států klikne na stát → otevře se **Detail státu** (výchozí stav: sekce sbalené/rozbalené dle screenshotů).
2. Klik na šipku/sekci → rozbalí/zbalí obsah sekce (API služby, Výchozí jazyk, Měna, …).
3. Přepnutí **selectu státu** (vlajka + název) → načte se detail jiného státu.
4. U **API služeb** admin přepne toggle (Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce) → zapnuto/vypnuto.
5. U sekcí s tužkou (Výchozí jazyk, Měna, Fakturační údaje ActiUnit, Formáty faktur, Bankovní údaje ActiUnit, Sazby DPH, Platební metody) klik na **tužku** → otevře se odpovídající editace (např. Státy – Fakturační údaje, Státy – Bankovní údaje, Státy – Formáty faktur, Státy – Sazby DPH, Státy – Platební metody, Státy – Měna).
6. U **Platebních metod** klik na červené × odebere metodu; u **Formátů faktur** × odebere formát (PDF/ISDOC).
7. Přepínač **Fakturace v režimu OSS (Slovenská DPH)** → zapnuto/vypnuto (vypnutí má potvrzovací modal „Opravdu si přejete vypnout tento režim?“ – viz Státy – Fakturační údaje).

## Formuláře, pole a tabulky
- Select **stát** (vlajka + název).
- Sekce s teal tlačítkem **tužka** (editace) a u platebních metod/formátů **×** (odebrat).
- **API služby**: toggly Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce.
- **Výchozí jazyk**: jazyk + kód země (DE - CHF).
- **Měna**: název + kód (Česká koruna, CZK).
- **Fakturační údaje ActiUnit**: název firmy, adresa, země, IČO, DIČ; toggle Fakturace v režimu OSS (Slovenská DPH).
- **Formáty faktur**: chipy PDF, ISDOC (s ×).
- **Bankovní údaje ActiUnit**: Název banky, Název účtu, Číslo účtu, IBAN, SWIFT.
- **Sazby DPH**: Digitální produkt – sazba (21% DPH).
- **Platební metody**: Kreditní kartou, Apple pay, Google pay, Online bankovní převod – Česká spořitelna / Komerční banka / Fio banka.

## Pravidla a validace
- Detail státu sdružuje veškeré nastavení platné pro zemi; změny se provádějí v dílčích editacích (tužka) nebo přepínači.
- API služby lze pro stát individuálně zapnout/vypnout (Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce).
- Platební metody a formáty faktur lze odebírat (×); přidávání viz samostatné stránky (Platební metody, Formáty faktur).
- Fakturace v režimu OSS (Slovenská DPH) je přepínač; jeho vypnutí vyžaduje potvrzení (viz Státy – Fakturační údaje).
- Sazba DPH se nastavuje pro „Digitální produkt“ (v mocku 21 %).
- Fakturační a bankovní údaje ActiUnit se editují přes modaly (viz Státy – Fakturační údaje / Bankovní údaje).

## Navigace a vazby
- Vstup: **Státy – Výpis** → klik řádek státu.
- Editace sekcí → **Státy – Bankovní údaje**, **Státy – Fakturační údaje**, **Státy – Formáty faktur**, **Státy – Sazby DPH**, **Státy – Platební metody**, **Státy – Měna**.
- Související stránky: Státy – Výpis, Státy – Bankovní údaje, Státy – Fakturační údaje.

## Data a entity
- **Stát**: název, vlajka, API služby (4 příznaky), výchozí jazyk + kód země, měna (název + kód), fakturační údaje ActiUnit (firma, adresa, IČO, DIČ, OSS příznak), formáty faktur (PDF, ISDOC), bankovní údaje ActiUnit (banka, název účtu, číslo účtu, IBAN, SWIFT), sazby DPH (digitální produkt), platební metody.

## Obrázky (co na nich skutečně je)
1. **#1 Detail státu – sbalené sekce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/staty-detail-sbaleno.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/staty-detail-sbaleno.png
   - Breadcrumb Nastavení států – Česká Republika, select státu, přehled sekcí s tužkami, u Výchozí jazyk náhled Deutsch DE - CHF, u Měna Česká koruna CZK. Potvrzuje text.
2. **#2 Detail státu – rozbalené sekce** – `.../2026-11/staty-detail-rozbaleno.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/staty-detail-rozbaleno.png
   - Všechny sekce rozbalené: API služby (4 toggly), Výchozí jazyk Deutsch DE - CHF, Měna Česká koruna CZK, Fakturační údaje ACTIUNIT s.r.o. + OSS toggle zapnuto, Formáty faktur PDF/ISDOC, Bankovní údaje FIO / Jobs.cz / 2900480379/2010 / IBAN / SWIFT, Sazby DPH 21% DPH, Platební metody (6 metod s ×). Potvrzuje text; **rozchází se** v demo hodnotách: pro Českou Republiku je Výchozí jazyk „Deutsch DE - CHF“ a OSS je zapnuté (na stránce Fakturační údaje je OSS u ČR vypnuté v #7 a zapnuté v #8).

## Rozpory a otevřené otázky
- **Výchozí jazyk pro ČR = Deutsch DE - CHF** ve screenshotu (mock hodnota; nesedí k České Republice).
- Text v seznamu sekcí uvádí u Fakturačních údajů „přepínač Fakturace v režimu OSS (Slovenská DPH)“ – na screenshotu je u ČR zapnutý, na stránce Fakturační údaje je v jedné variantě vypnutý.
- Text nepopisuje, zda sekce „API služby“ obsahuje i tlačítko tužky (na screenshotu není vidět) a jak se ukládají toggly (ihned vs. tlačítko Uložit – na screenshotu žádné Uložit není).
- Chybí popis, co dělá ikona × u platebních metod (okamžité odebrání bez potvrzení?) a jak se metody přidávají (viz stránka Státy – Platební metody).
- V mocku je u „Fakturační údaje ActiUnit“ tlačítko tužka i přes toggle OSS zvlášť.

## Poznámka pro krokovou vizualizaci
- `Státy – Výpis → Klik stát → Detail státu (select státu + 8 sekcí)`.
- `Rozbalení sekce → [API služby: toggly Registrace/Přihlášení/Nákup služeb/Zveřejnění inzerce]`.
- `Tužka u sekce → editace: Výchozí jazyk | Měna | Fakturační údaje ActiUnit (OSS toggle) | Formáty faktur (PDF, ISDOC) | Bankovní údaje ActiUnit (FIO, účet, IBAN, SWIFT) | Sazby DPH (Digitální produkt 21 %) | Platební metody (seznam s ×)`.
- `Přepnutí státu → detail jiného státu`; `× u metody/formátu → odebrání`.

## Tooling potřeba v Atrium
- Stránka detailu entity Stát s accordion sekcemi, toggle přepínači, chipy a edit modaly; vazby na dílčí editace (bankovní/fakturační údaje, formáty faktur, DPH, platební metody, měna, jazyk).
- Přehledové renderování hodnot (firma, adresa, banka, IBAN…) a oprávnění jen pro admina.
