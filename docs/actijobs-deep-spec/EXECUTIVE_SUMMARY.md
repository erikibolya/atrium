# ActiJobs — exekutivní shrnutí nového průchodu zadáním

## Proč původní Brief v2 selhal

- Funkční mapa byla postavená nad **BookStack strukturou** (`APP → BookStack police → BookStack
  kniha → stránka`). BookStack je přitom jen zdroj zadání, ne produkt. Uživatel v Atriu viděl
  „BookStack police: Public“ místo skutečných částí aplikace.
- Mockupy se generovaly z **nadpisů a odstavců textu**, ne z layoutu screenshotů. Vizuální zadání
  (barvy, karty, tabulky, modaly, hlavičky, patičky) se tím ztratilo.
- „Flows & algorithms“ míchaly hierarchii, technické vazby a kroky bez oddělení hlavní uživatelské
  cesty od modálů a větví; nebylo z nich jasné, co může uživatel v kterém kroku udělat.
- Data model byl jeden velký graf 46 entit bez doménového členění.

## Co je jinak

1. **1 236 skutečných screenshotů** ze zadání je stažených a používají se jako obrazový důkaz.
2. Všech **299 stránek** je rozděleno na dossiery (text + strukturované tabulky/seznamy + obrázky
   + contact sheet) a zpracováno **stránka po stránce** (jeden úkol = jedna stránka).
   Hotovo **299/299** (public 52, business 128, admin 114, zadání 5).
3. Poznámky ke každé stránce obsahují: shrnutí, aktéry, obrazovky a stavy (s popisem skutečných
   screenshotů), uživatelský průběh krok za krokem, formuláře/pole, pravidla, navigaci, data,
   **rozpory text vs. screenshot**, návrh kroků a požadavky na tooling.
   Důvěryhodnost poznámek: vysoká 123, střední 149, nízká 27.
4. Výstupem je **mega podrobné zadání** (`mega-spec/MEGA_SPEC.md`, ~3,0 M znaků),
   registr rozporů (`CONTRADICTIONS.md`, 299 stránek) a požadavky na Atrium
   (`TOOLING_NEEDS.md`, 874 deduplikovaných požadavků).
5. Produktové syntézy: `PUBLIC_PRODUCT_SPEC.md`, `BUSINESS_PRODUCT_SPEC.md`,
   `ADMIN_PRODUCT_SPEC.md` a digesty po knihách.
6. Postavena **vlastní vizualizace bokem** (`prototype/index.html`):
   - 18 krokových průběhů uživatele (Public 4, Business 6, Admin 8) s hlavní linkou a oddělenými
     větvemi/modaly,
   - skutečné screenshoty u každého kroku (109 WebP assetů v repu, PNG originály v tempu),
   - co uživatel vidí / co může udělat / pravidla / odkazy na zadání,
   - knihovna obrazovek, datový model po doménách, pravidla & stavy, registr 299 rozpracovaných
     rozporů a požadavky na tooling pro Atrium.

## Hlavní zjištění z obrázků (ukázka)

- **Odpověď na nabídku**: text + vývojová poznámka tvrdí atomické odeslání (buď vše, nebo nic),
  screenshot chybového stavu ale říká, že firma už odpověď dostala a jen se nedonahrály přílohy
  (tlačítko Obnovit).
- **Historie odpovědí**: rozpor v terminologii stavů (Stav nabídky vs. Stav náboru; Nevybraný vs.
  Nenastoupil) a v nabídce voleb.
- **Kontaktní údaje**: screenshot editace dovoluje měnit e-mail, text tvrdí, že e-mail patří do
  nastavení účtu.
- **Business registrace**: text „Společnost nalezena“ vs. screenshot „Subjekt nalezen“ s odkazem
  Upravit; text uvádí pole, která na screenshotu nejsou.
- **Business schvalování**: 24 h vs. 48 h, „ve všech dnech“ vs. „ve všední dny“; ukončení nabídky
  a vrácení AB proti sobě (text vs. screenshot).
- **Business ceník a balíčky**: nejednotné názvy a počty zvýhodnění mezi Ceníkem, Info modaly
  a screenshoty.
- **Admin tikety**: u zamítacích souhrnů tlačítko „Schválit“ místo „Zamítnout“; chybné labely
  důvodů; část nápověd a labelů je nedokončená.
- **Admin účetnictví**: screenshoty z různých iterací, mock částky nesedí, chybí validace
  checkboxů nevratnosti.
- **Admin homepage/dashboard**: v zadání jen dvě věty a žádný screenshot – dashboard je otevřený
  návrh, ne hotová specifikace. Placeholder stránky jsou i Služby a část Datových zdrojů.

## Jak otevřít prototyp

- přímo soubor: `docs/actijobs-deep-spec/prototype/index.html` (assety jsou v `assets/` jako WebP,
  funguje i přes `file://`),
- nebo lokální server: `python -m http.server 8895` v adresáři `docs/actijobs-deep-spec` a
  `http://127.0.0.1:8895/prototype/index.html`.

Ovládání: nahoře přepínač Public / Business / Admin, vlevo průběhy uživatele; klik na krok otevře
skutečný screenshot a detail; „Obrazovky“ = galerie, „Datový model“ = domény, „Pravidla & stavy“,
„Rozpory zadání“ = registr rozporů, „Tooling pro Atrium“ = co v Atriu doplnit.

## Poznámka k přenosu do Atria

Přenos do produkčního Atria jsem zatím nedělal – nejdřív je potřeba odsouhlasit směr vizualizace.
Návrh nového produktového modelu (apps → moduly → obrazovky → stavy → kroky uživatele, screenshot
evidence, registr rozporů, doménový ER) je v `TRANSFER_DESIGN.md`. Stávající produkční Brief v2
zůstává beze změny.
