# Přidat profil

- **ID:** `business/muj-ucet-sUe/pridat-profil`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/pridat-profil
- **Důvěryhodnost:** střední – postup a všechny 4 obrazovky jsou doložené 5 screenshoty, ale v datech screenshotů jsou nekonzistence (24h vs. 48h, „ve všední dny“ vs. „ve všech dnech“, rozpor mezi vyplněným formulářem a rekapitulací i detailem).

## Shrnutí
Proces vytvoření nového inzertního profilu (profil, který nemá logo). Z výpisu profilů tlačítkem „+ Přidat profil“ se otevře full modální okno „Nový profil“ s formulářem, po „Pokračovat“ potvrzovací modal „Inzertní profil“ s rekapitulací, po „Vytvořit“ success modal a uživatel zůstává na detailu nového profilu ve stavu Neaktivní + odeslán ke schválení.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – zakládá profil pro firmy registrované na svém účtu; vybírá firmu z účtu, zadává název, typ, počet zaměstnanců, obory; nemůže měnit schvalovací proces.
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
### 1. Full modální okno Nový profil – Default
Dokázáno obrázkem 1 (`business-057-clean.png`).
- Fullscreen modal na světle šedém pozadí: hlavička „Nový profil“ vlevo, teal kruhové X vpravo; bílá karta formuláře; dole sticky patka s teal tlačítkem „Pokračovat“.
- Pole:
  - **Firma \*** – custom select, v default screenshotu už předvyplněno „Amrest a.s.“ s ikonou budovy, „IČO: 25469874, DIČ: 25469874“ a šipkou dolů vpravo.
  - **Název profilu \*** s modrou info ikonou „i“ – placeholder „např. komerční název, vaše značka atp.“
  - **Odkaz k ověření** (nepovinné) – placeholder „např. webové stránky“; pod polem vpravo odkaz „+ Přidat další“ (teal s ikonou plus).
  - **Poznámka k ověření** – prázdná textarea.
  - **Typ profilu \*** – select „- vyberte typ profilu -“.
  - **Počet zaměstnanců \*** – select „- vyberte počet zaměstnanců -“.
  - **Obory činnosti \*** – select/multiselect „- vyberte obory činnosti -“.
- Všechna povinná pole mají za labelem teal hvězdičku; formulář je rozdělený na tři vizuální bloky (firma | název+odkaz+poznámka | typ+počet+obory).

### 2. Full modální okno Nový profil – vyplněné
Dokázáno obrázkem 2 (`business-058-clean.png`).
- Firma: Amrest a.s. (IČO/DIČ 25469874).
- Název profilu: `KFC`.
- Odkaz k ověření: `www.amrest.com/kfc`.
- Poznámka k ověření: prázdná.
- Typ profilu: `Přímý zaměstnavatel`.
- Počet zaměstnanců: `200 - 299`.
- Obory činnosti: chip „Gastronomie a pohostinství ×“ (multiselect s odebíratelnou položkou).
- Tlačítko „Pokračovat“ je teal (aktivní).

### 3. Potvrzení informací – modal Inzertní profil
Dokázáno obrázkem 3 (`business-059-clean.png`).
- Nad formulářem (ztmaveným) modální okno „Inzertní profil“ s X.
- Info box s ikonou „i“: nadpis „Ověření inzertního profilu“; text „Po kliknutí na tlačítko uložit bude inzertní profil odeslán ke schválení. Název se schvaluje ve všední dny a trvá maximálně 24h Více info“ („Více info“ jako odkaz).
- Otázka: „Opravdu si přejete vytvořit tento inzertní profil ?“
- Rekapitulace (ikony koleček/radio vlevo, šedý label, hodnota):
  - Zaměstnavatel: `Amrest a.s.`
  - Název profilu: `KFC`
  - Typ profilu: `Přímý zaměstnavatel`
  - Počet zaměstnanců: `200 - 299`
  - Obor činnosti: chip `Gastronomie a pohostinství`
  - Odkazy k ověření: `www.amrest.com`
  - Poznámka k ověření: `www.amrest.com`
- Dole tlačítka „Zrušit“ (bílý obrys) a „Vytvořit“ (teal).

### 4. Profil byl vytvořen – success modal
Dokázáno obrázkem 4 (`business-060-clean.png`).
- Nad detailem profilu (ztmaveným) modal „Inzertní profil“ s X, uprostřed světlý kruh s teal fajfkou, text „Tento inzertní profil byl úspěšně vytvořen a odeslán ke schválení“, tučně `KFC`; dole teal tlačítko „Ok“.
- V pozadí je detail profilu: breadcrumb `ActiJobs - Účet společnosti - Inzertní profily - Detail profilu`, oranžový pruh „Profil byl odeslán ke schválení“, hlavička KFC, štítek Neaktivní + ozubené kolečko, placeholder loga, edit ikona u Základních údajů, tlačítko „··· Možnosti“.

### 5. Vytvořený profil – detail
Dokázáno obrázkem 5 (`business-061-clean.png`).
- Breadcrumb `ActiJobs - Účet společnosti - Inzertní profily - Detail profilu`.
- Oranžový pruh s „i“: „Profil byl odeslán ke schválení / Profil se schvaluje ve všední dny a trvá maximálně 48h“.
- Karta: hlavička `KFC`, vpravo růžový štítek `Neaktivní` + ozubené kolečko (teal ikona v bílém čtverci).
- Blok loga: vlevo dashed dropzóna s teal „+“; vpravo nadpis „Logo“ a pravidla: „Maximální velikost souboru 5MB“, „Minimální velikost fotografie 300x300px“, „Podporované formáty: jpg, jpeg, png“.
- Blok „Základní údaje“ s ikonou dokumentu a teal čtvercovou tužkou vpravo: Název profilu `Amrest a.s.`, Firma `Amrest a.s.`, Typ profilu `Přímý zaměstnavatel`, Počet zaměstnanců `1 000 - 1 500`, Obory `Gastronomie`.
- Dole centrované tlačítko „··· Možnosti“.
- Text stránky: nový profil je Neaktivní a čeká na schválení; pruh „Profil byl odeslán ke schválení“; profil nelze aktivovat ani smazat.

## Uživatelský průběh (kroky)
1. Výpis inzertních profilů → klik „+ Přidat profil“ → otevře se full modální okno „Nový profil“.
2. Uživatel vyplní povinná pole Firma, Název profilu, Typ profilu, Počet zaměstnanců, Obory činnosti; volitelně Odkaz k ověření („+ Přidat další“ přidá další odkaz) a Poznámku k ověření.
   - Validace: tlačítko „Pokračovat“ je aktivní až po vyplnění povinných údajů (text; na screenshotu je teal i v prázdném stavu – viz Rozpory).
3. Klik „Pokračovat“ → modal „Inzertní profil“ s info boxem o ověření a rekapitulací zadaných údajů + otázkou „Opravdu si přejete vytvořit tento inzertní profil ?“.
4. „Zrušit“ → návrat zpět do vyplněného formuláře (text); „Vytvořit“ → profil se založí a odešle ke schválení → success modal „Tento inzertní profil byl úspěšně vytvořen a odeslán ke schválení“ + název.
5. Klik „Ok“ → modal se zavře → uživatel zůstává na detailu profilu (stav Neaktivní, pruh „Profil byl odeslán ke schválení“, bez loga – placeholder s pravidly).
6. Na detailu nelze profil aktivovat ani smazat; dostupné zůstávají Logo a Další údaje (viz stránka Detail / Stavy a pravidla).
7. Zavření full modalu křížkem X → návrat na výpis (předpoklad z UI, text explicitně neuvádí).

## Formuláře, pole a tabulky
| Pole | Povinné | Typ | Placeholder / chování |
|---|---|---|---|
| Firma | ano (*) | select z firem registrovaných na účtu | zobrazuje název firmy + IČO a DIČ; v náhledu předvyplněno „Amrest a.s.“ |
| Název profilu | ano (*, info ikona) | text | placeholder „např. komerční název, vaše značka atp.“ |
| Odkaz k ověření | ne | text (URL) | placeholder „např. webové stránky“; „+ Přidat další“ přidá další řádek |
| Poznámka k ověření | ne | textarea | – |
| Typ profilu | ano (*) | select | placeholder „- vyberte typ profilu -“; hodnota např. „Přímý zaměstnavatel“ |
| Počet zaměstnanců | ano (*) | select | placeholder „- vyberte počet zaměstnanců -“; hodnota např. „200 - 299“ |
| Obory činnosti | ano (*) | multiselect s chipy | placeholder „- vyberte obory činnosti -“; hodnota např. „Gastronomie a pohostinství ×“ |

- Potvrzovací modal: info box „Ověření inzertního profilu“, otázka, rekapitulace (Zaměstnavatel, Název profilu, Typ profilu, Počet zaměstnanců, Obor činnosti, Odkazy k ověření, Poznámka k ověření), tlačítka Zrušit / Vytvořit.
- Success modal: fajfka, text, název profilu, tlačítko Ok.

## Pravidla a validace
- Povinná pole: Firma, Název profilu, Typ profilu, Počet zaměstnanců, Obory činnosti. Nepovinná: Odkaz k ověření (lze přidat více), Poznámka k ověření.
- Tlačítko „Pokračovat“ aktivní až po vyplnění povinných údajů (text stránky; screenshot default je ale teal – rozpor).
- Nový profil se po vytvoření neaktivuje rovnou: je ve stavu Neaktivní a odeslaný ke schválení; schvalování ve všech dnech (text) / ve všední dny (screenshot) a max. 48 h (text i detail) / 24 h (modal na screenshotu 059).
- Po vytvoření nelze profil aktivovat ani smazat; měnit nelze Firma ani Název; Logo a Další údaje zůstávají dostupné.
- Logo placeholder pravidla: max. 5 MB, min. 300 × 300 px, formáty jpg, jpeg, png.
- Samotné „logo zatím není nahrané“ – po vytvoření je v detailu dropzóna s „+“.

## Navigace a vazby
- Do: Výpis inzertních profilů → „+ Přidat profil“.
- Z modalu: „Zrušit“ → zpět na formulář; X → zavření (výpis); „Vytvořit“ → success modal → „Ok“ → detail profilu.
- Z detailu: Logo (přidání loga), Základní údaje (jen Další údaje editovatelné), Možnosti (Firma a Název nedostupné), zpět na Inzertní profily.
- Související: Výpis, Detail, Možnosti, Logo – přidání, Nastavení profilu – aktivace, deaktivace, smazání, Stavy a pravidla.

## Data a entity
Inzertní profil (název, firma, IČO/DIČ pro výběr, typ profilu, počet zaměstnanců, obory činnosti, odkazy k ověření, poznámka k ověření, logo, stav Neaktivní/Aktivní, stav schvalovacího procesu); firma registrovaná na účtu; schvalovací tiket.

## Obrázky (co na nich skutečně je)
1. **Přidat profil – default** – `.../2026-11/business-057-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-057-clean.png – full modal „Nový profil“ s prázdnými poli; Firma už předvyplněná Amrest a.s.; tlačítko Pokračovat teal. Potvrzuje strukturu formuláře; rozchází se v aktivitě tlačítka Pokračovat.
2. **Přidat profil – vyplněné** – `.../2026-11/business-058-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-058-clean.png – vyplněná pole KFC, www.amrest.com/kfc, Přímý zaměstnavatel, 200 - 299, chip Gastronomie a pohostinství; poznámka prázdná. Potvrzuje text.
3. **Přidat profil – potvrzení** – `.../2026-11/business-059-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-059-clean.png – modal „Inzertní profil“ s info boxem (24h!), rekapitulací a Zrušit/Vytvořit. Rozchází se: 24h vs. 48h; Odkazy k ověření „www.amrest.com“ vs. formulář „www.amrest.com/kfc“; Poznámka k ověření „www.amrest.com“ vs. prázdná textarea; label „Zaměstnavatel“ vs. „Firma“.
4. **Přidat profil – vytvořeno** – `.../2026-11/business-060-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-060-clean.png – success modal „Tento inzertní profil byl úspěšně vytvořen a odeslán ke schválení / KFC / Ok“ nad detailem profilu. Potvrzuje text.
5. **Přidat profil – detail nového profilu** – `.../2026-11/business-061-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-061-clean.png – detail KFC, Neaktivní, oranžový pruh (48h), logo placeholder, Základní údaje. Rozchází se v datech: Název profilu „Amrest a.s.“ (místo KFC), Počet zaměstnanců „1 000 - 1 500“ (formulář 200 - 299), Obory „Gastronomie“ (formulář „Gastronomie a pohostinství“).

## Rozpory a otevřené otázky
- Doba schválení: stránka i detail (061) říkají max. 48 h, modal na screenshotu 059 říká „maximálně 24h“; text stránky Detail i Stavy a pravidla tvrdí, že 48 h je všude.
- „ve všední dny“ na screenshotu 059/061 vs. text „ve všech dnech“ (a „ve všechny dny“).
- Tlačítko „Pokračovat“ je na screenshotu 057 (prázdný formulář) teal – text tvrdí, že je aktivní až po vyplnění povinných údajů; chybí screenshot disabled stavu.
- Nekonzistentní mock data mezi krokem 2 (058), rekapitulací (059) a detailem (061): odkazy, poznámka, název profilu v Základních údajích, počet zaměstnanců, obory, label Firma vs. Zaměstnavatel.
- Není popsáno: validace formátu URL u Odkazu k ověření, limity délek, chybové hlášky, chování „+ Přidat další“ (max. počet odkazů, odebírání), co dělá info ikona u Název profilu, co je „Více info“ odkaz.
- Není popsán proces ověření „Odkazu k ověření“ a „Poznámky k ověření“ (jen že se odesílají ke schválení spolu s profilem).
- Chybí popis, co se stane při zavření X u potvrzovacího modalu (vrátí se formulář?) a u success modalu.

## Poznámka pro krokovou vizualizaci
Uzly: `Výpis inzertních profilů` → `Klik + Přidat profil` → `Full modal Nový profil (default)` → (vyplnění povinných polí) → `Nový profil (vyplněný)` → `Klik Pokračovat` → `Modal Inzertní profil – potvrzení (rekapitulace)` → větve `Zrušit → zpět na formulář`, `Vytvořit → Modal „Profil úspěšně vytvořen a odeslán ke schválení“` → `Ok → Detail profilu (Neaktivní, pruh Profil odeslán ke schválení, bez loga)`.

## Tooling potřeba v Atrium
Formulářový modal (fullscreen) s podmíněně aktivním submit tlačítkem, opakovatelná pole („Přidat další“), multiselect chipy, potvrzovací modal s rekapitulací a info boxem, success modal; stavový automat profilu (Neaktivní + pending approval) a placeholder média s pravidly uploadu.
