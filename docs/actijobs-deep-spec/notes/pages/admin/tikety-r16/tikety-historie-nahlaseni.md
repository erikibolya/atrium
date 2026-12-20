# Tikety – Historie nahlášení

- **ID:** `admin/tikety-r16/tikety-historie-nahlaseni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-historie-nahlaseni
- **Důvěryhodnost:** vysoká – text odpovídá oběma screenshotům (detail tiketu s odkazem + stránka historie); drobná odchylka v breadcrumbu (viz Rozpory).

## Shrnutí
Přehled všech nahlášení konkrétního inzertního profilu (nikoli historie změn tiketu). Říká, kolikrát byl profil nebo jeho nabídka nahlášen a jaké tikety z toho vznikly. Pomáhá rozlišit ojedinělé nahlášení od opakovaně nahlašovaného profilu.

## Aktéři a oprávnění
- **Interní uživatel Admin portálu (řešitel)** – prohlíží historii z detailu tiketu Nahlášený inzerát; stránka je read-only seznam s prokliky na tikety.
- Otevření: kliknutím na údaj **Historie nahlášení** v detailu tiketu („60 nahlášení / 2 tikety“).
- Firma/uchazeč tuto obrazovku nevidí.

## Obrazovky a stavy
### 1. Detail tiketu s odkazem na historii (obr. 1)
- Karta/modal „Nahlášený inzerát“ (mockup):
  - Popis „Nahlášený inzerát z detailu nabídky“.
  - Číslo události `#0000006`; Stav badge „Přifazený“ (modrý); Vytvořeno „01.02.2025 - 11:32“; Převzal „Lukáš Mára“.
  - Inzerce „Kuchař do hotelu Orea“ (tyrkysový odkaz); **Historie nahlášení „60 nahlášení / 2 tikety“** (tyrkysový klikací údaj).
  - Sekce „Další informace a nástroje“ → „Nahlášení:“ karta se štítkem „Nevhodný obsah“ (růžový), datem 12.02.2023 vpravo, e-mailem a textem; dole tyrkysový odkaz „Všechny nahlášení (2)“.
  - Patička: info tlačítko „i“ a tyrkysové **Zpracovat**.

### 2. Stránka Historie nahlášení profilu (obr. 2)
- Admin layout: topbar „Logo napis“ / Oznámení / Odhlášení; levé menu Dashboard, **Tikety** (aktivní), Firmy, Inzerce, Uživatelé.
- Breadcrumb: `Nabídky · Detail · Historie nahlášení`.
- Bílá karta:
  - Hlavička (tyrkysový text): **Asistentka administrativy** (název nabídky/profilu).
  - Řádky s ikonami: Inzerent „Amrest a.s.“; Profil „Amrest“; Počet nahlášení „60“.
  - Stránkovaný seznam tiketů (řádky s číslem tiketu tyrkysově nahoře, datem vytvoření s ikonou kalendáře vlevo, počtem nahlášení s ikonou dokumentu, vpravo řešitelem a barevným štítkem data vyřízení se stavovou ikonou):
    - `#0000001` – 25.11.2018 08:25 – „59 nahlášení“ – řešitel Lukáš Mára – zelený štítek „26.11.2018 - 08:26“ s check ikonou (Vyřízeno kladně).
    - `#0000006` – 25.11.2018 08:25 – „1 nahlášení“ – řešitel Erik Ibolya – červený štítek „27.11.2018 - 08:26“ s ikonou zákazu (Vyřízeno záporně).
  - Dole stránkování: šedé neaktivní tlačítko „←“, „1/3“, tyrkysové aktivní tlačítko „→“.
- Pozn.: řádek neukazuje samostatný textový badge stavu (Nevyřízené/Přiřazené/…), stav je vyjádřen barvou/ikonou data vyřízení (zelený check = kladně vyřízeno, červený zákaz = záporně vyřízeno), příp. absence data = nevyřízeno.

## Uživatelský průběh (kroky)
1. Uživatel otevře detail tiketu Nahlášený inzerát → u pole **Historie nahlášení** vidí souhrn „X nahlášení / Y tikety“.
2. Klikne na tento údaj → otevře se stránka **Historie nahlášení** daného profilu.
3. V hlavičce vidí název profilu/nabídky, inzerenta a celkový počet nahlášení (60).
4. Ve stránkovaném seznamu prochází jednotlivé tikety (případy nahlášení) s číslem tiketu, datem vytvoření, počtem nahlášení v tiketu, řešitelem, datem vyřízení a stavem (barva/ikona).
5. Mezi stránkami listu se pohybuje tlačítky ← / → (zobrazeno „1/3“).

## Formuláře, pole a tabulky
- Žádný formulář; read-only seznam.
- Sloupce/atributy řádku tiketu: číslo tiketu, datum vytvoření, počet nahlášení v tiketu, řešitel, datum vyřízení, stav tiketu (vizuálně barvou štítku).
- Hlavička: název profilu, inzerent, celkový počet nahlášení.
- Stránkování: předchozí/další + indikátor „1/3“.

## Pravidla a validace
- Historie nahlášení = přehled všech nahlášení konkrétního inzertního profilu, **není to historie změn tiketu**.
- Počet nahlášení se agreguje do tiketů (jeden tiket = jeden případ nahlášení; tiket může nést více nahlášení, např. 59 + 1 = 60).
- Signál pro důkladnější kontrolu: profil s více tikety a vysokým počtem nahlášení.
- Seznam je stránkovaný.

## Navigace a vazby
- Z detailu tiketu Nahlášený inzerát (klik na údaj Historie nahlášení) → tato stránka.
- Související: Tikety – Nahlášený inzerát, Tikety – Obecné, Tikety – Výpis tiketů.
- Breadcrumb ukazuje `Nabídky · Detail · Historie nahlášení`.

## Data a entity
- **Profil / nabídka** (název, inzerent), **Počet nahlášení** (celkový), **Tikety** (číslo, datum vytvoření, počet nahlášení, řešitel, datum vyřízení, stav/výsledek).

## Obrázky (co na nich skutečně je)
1. **Detail tiketu s odkazem na historii nahlášení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/admin-tikety-nahlaseny-detail.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-nahlaseny-detail.png
   - Detail tiketu Nahlášený inzerát s odkazem „Historie nahlášení: 60 nahlášení / 2 tikety“, jednou kartou nahlášení a odkazem „Všechny nahlášení (2)“. Potvrzuje text. Pozn.: ukazuje jen 1 kartu nahlášení a odkaz „(2)“, ačkoli souhrn říká 60 nahlášení / 2 tikety (mockup).
2. **Historie nahlášení profilu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/admin-tikety-historie-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-historie-v2.png
   - Stránka `Nabídky · Detail · Historie nahlášení`: hlavička „Asistentka administrativy“, Inzerent Amrest a.s., Profil Amrest, Počet nahlášení 60; dva řádky tiketů #0000001 (59 nahlášení, Lukáš Mára, zelený štítek 26.11.2018 - 08:26) a #0000006 (1 nahlášení, Erik Ibolya, červený štítek 27.11.2018 - 08:26); stránkování 1/3. Potvrzuje text. **Rozdíl:** text říká, že se zobrazuje i „stav tiketu“, screenshot nemá textový stavový štítek, jen barevný štítek data vyřízení.

## Rozpory a otevřené otázky
- Text tvrdí, že řádek zobrazuje „stav tiketu“; na screenshotu je stav pouze implicitní (barva/ikona data vyřízení), bez textu „Nevyřízené/Přiřazené/V řešení/Vyřízené“.
- Breadcrumb na screenshotu je `Nabídky · Detail · Historie nahlášení`, ačkoli historie je definována pro inzertní profil; není jasné, zda je vázána na nabídku, nebo na profil (text říká „konkrétního inzertního profilu“, hlavička ukazuje název nabídky „Asistentka administrativy“).
- Chybí popis, zda klik na řádek tiketu v historii otevírá detail tiketu (pravděpodobné, ale není doloženo).
- Chybí, kolik položek je na stránce (stránkování 1/3 při 2 viditelných řádcích je mockup).
- V textu je překlep „inzerentního profilu“.

## Poznámka pro krokovou vizualizaci
- `Detail tiketu – Nahlášený inzerát` → klik na `Historie nahlášení (60 nahlášení / 2 tikety)` → `Historie nahlášení profilu`.
- Na stránce historie: uzel `Seznam tiketů (stránkovaný)` s hranou `Další stránka →`, `Předchozí stránka →`.
- Možná hrana `Řádek tiketu` → `Detail tiketu` (označit jako předpoklad).

## Tooling potřeba v Atrium
- Stránkovaný seznam s hlavičkou agregátů (profil/inzerent/počet nahlášení) a řádky s barevným výsledkovým štítkem data vyřízení.
- Klikací agregovaný údaj v detailu tiketu („X nahlášení / Y tikety“) vedoucí na historii.
