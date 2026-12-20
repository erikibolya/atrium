# Vyplnění státu a iča

- **ID:** `business/registrace/vyplneni-statu-a-ica`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/vyplneni-statu-a-ica
- **Důvěryhodnost:** střední — dva čisté screenshoty (základní stav + modal) potvrzují formulář, ale text popisuje modal a levý panel odlišně a chybí stav po odeslání i chybový stav API.

## Shrnutí
První krok dokončení registrace firmy: výběr státu a zadání IČO subjektu, za který chce firma inzerovat. Po odeslání se IČO dotazem ověřuje v rejstříku a podle výsledku vzniká stav „Společnost byla nalezena“, „Společnost nebyla nalezena“ nebo „Společnost byla již zaregistrována“ (viz navazující stránky). Stránka umožňuje stát změnit v modalu a při selhání API zobrazit chybovou hlášku formuláře.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (na screenshotu přihlášený uživatel `frantisek.navak` v hlavičce). Vidí krok „Základní údaje“ a smí vybrat stát, zadat IČO a pokračovat.
- Není popsáno, zda krok může otevřít nepřihlášený uživatel (screenshot s modalem ukazuje odhlášení `Odhlásit` v hlavičce — jde o přihlášenou variantu designu).
- Oprávnění měnit jiné údaje než stát/IČO zde neexistuje; firma je identifikována přes IČO.

## Obrazovky a stavy
### 1. Krok „Dokončení registrace – Základní údaje“ (business-001-clean.png)
- **Hlavička:** bílá, vlevo logo ActiJobs (barevná kopulovitá ikona + slovo „ActiJobs“ teal), vpravo ohraničený blok s burger ikonou, svislou čárkou, ikonou uživatele a jménem `frantisek.navak` (teal).
- **Bílá karta na světle šedém pozadí** (max šířka cca 1020 px, zaoblené rohy): nadpis „Dokončení registrace“ (tučné tmavě) a podtitul „Základní údaje“ (šedý). Odděleno linkou.
- **Levá část karty (uvnitř karty):** světle šedý panel se třemi odrážkami s teal puntíkem:
  1. „Zadejte v jaké zemi Vaše společnost podniká a má sídlo“
  2. „Zadejte IČO Vaší společnosti a my Vám automaticky vyplníme údaje společnosti“
  3. „Potvrďte správnost údajů a pokračujte v dokončení registrace na druhý krok, kde vyplníte nastavení společnosti.“
  (Žádný krok-čísla/stepper „Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení“ zde není — viz rozpory.)
- **Pravá část karty – formulář:**
  - `Stát *` — select s vlaječkou ČR, hodnotou „Česká Republika“ a šipkou dolů.
  - `IČO *` — textové pole s hodnotou `27604977`.
  - Tlačítko `Pokračovat` — plná teal barva, bílý text, přes celou šířku sloupce.
- **Patička:** odkazy „Podmínky užívání“, „Obchodní podmínky“, „Provozovatel“ (teal), pod linkou šedý text „Copyright © 2015 ActiUnit s.r.o.“ a logo „ActiUnit“.

### 2. Modal výběru státu (business-002-clean-v2.png)
- Pozadí je ztmavené přechodovým overlayem (šedý poloprůhledný).
- **Starší varianta layoutu stránky pod modalem:** hlavička vpravo nahoře jen „Odhlásit“ (s ikonou mobilu/odhlášení) a „Čeština“ s vlaječkou (bez jména uživatele a burgeru); pod hlavičkou breadcrumb s domovskou ikonou „- Dokončení registrace“; nadpis karty „Základní údaje společnosti“ (bez podtitulu).
- **Modal:** bílá karta, vlevo nahoře tučný nadpis „Naše společnost je z“, vpravo nahoře teal kroužek s bílým křížkem (zavřít).
  - Radio volby (kulaté radio buttony): `Česká Republika` (vybraná, teal tečka) a `Slovensko` (nevybraná), oddělené linkami.
  - Dole tlačítko `Uložit` (teal, bílý text, centrované).
- Text stránky modal nazývá „Výběr státu“ a tvrdí tlačítka „Zrušit / Vybrat“ — na screenshotu je název „Naše společnost je z“ a jen tlačítko „Uložit“ (rozpor, viz níže).

### 3. Stav po odeslání / chybové stavy (text, bez screenshotu na této stránce)
- Po odeslání se IČO ověřuje dotazem do rejstříku → navazující stavy „Společnost byla nalezena“, „Společnost nebyla nalezena“, „Společnost byla již zaregistrována“.
- „Formulář vyhodí error hlášku, pokud selže dotaz na API“ — konkrétní vzhled/text hlášky není na stránce doložen.

## Uživatelský průběh (kroky)
1. Uživatel otevře krok dokončení registrace (po potvrzení e-mailu) → zobrazí se karta „Dokončení registrace / Základní údaje“ s předvyplněným státem „Česká Republika“ a prázdným polem IČO.
2. Uživatel klikne na pole `Stát` → otevře se modal „Naše společnost je z“ se dvěma radio volbami (Česká Republika / Slovensko) a tlačítkem `Uložit`.
3. Uživatel vybere stát a klikne `Uložit` → modal se zavře, vybraný stát se propíše do selectu `Stát` (jiná reakce/validace nezdokumentována); klik na X modal zavře bez uložení.
4. Uživatel zadá do pole `IČO` číslo firmy (příklad `27604977`) → validace formátu IČO není popsána.
5. Uživatel klikne `Pokračovat` → systém odešle dotaz na rejstřík a ověří IČO.
6. **Úspěch (nalezeno, firma není registrovaná):** zobrazí se stav „Subjekt nalezen“ s údaji firmy (viz `spolecnost-byla-nalezena`), tlačítko `Pokračovat` → další krok (smluvní dokumenty).
7. **Nenalezeno:** zobrazí se červené hlášení „Společnost nebyla nalezena“ s IČO a tlačítkem `Zadat znovu` → návrat na zadání státu a IČO.
8. **Firma již zaregistrovaná:** zobrazí se oranžové hlášení „Společnost je již registrována“ s údaji firmy, tlačítkem `Zadat znovu` a odkazem `kontaktujte nás` → formulář pro kontakt podpory.
9. **Selhání API (technická chyba):** formulář zobrazí error hlášku (obsah/text nedoložen) — odlišný stav od „nenalezeno“.

## Formuláře, pole a tabulky
- **Stát \*** (`select`, povinné): hodnoty viditelné na screenshotu: „Česká Republika“ (s vlaječkou ČR), v modalu dále „Slovensko“. Vzhled: bílý select s šedým rámečkem, vlaječka vlevo, šipka vpravo.
- **IČO \*** (textové pole, povinné): číselný vstup, příklad `27604977`; bez uvedeného maxlength/formátu.
- **Tlačítko `Pokračovat`** — odešle formulář k ověření v rejstříku.
- **Modal „Naše společnost je z“:** radio skupina (single-select) `Česká Republika` / `Slovensko`; tlačítko `Uložit`; ikona X pro zavření.
- Tabulky: žádné.

## Pravidla a validace
- Povinná pole označená hvězdičkou: `Stát *`, `IČO *`.
- Po odeslání se IČO ověřuje externím dotazem (rejstřík) — výsledkem je jeden z navazujících stavů.
- Pokud selže dotaz na API, formulář zobrazí error hlášku; text výslovně odděluje „selhání API“ od „společnost nebyla nalezena“.
- Stát lze vybrat jen z nabídky modalů (na screenshotu ČR/SK).
- Validace konkrétního tvaru IČO (počet číslic, kontrolní součet) není v zadání uvedena.

## Navigace a vazby
- Předchozí krok: `business/registrace/registrace` (vstupní registrace + e-mailový odkaz).
- Navazující stavy:
  - `business/registrace/spolecnost-byla-nalezena` (úspěch, další krok smluvní dokumenty),
  - `business/registrace/spolecnost-nebyla-nalezena`,
  - `business/registrace/spolecnost-byla-jiz-zaregistrovana` (a její proces kontaktování podpory),
  - `business/registrace/spolecnost-byla-nalezena-proces-doplneni-nalezitosti`.
- Patička: Podmínky užívání, Obchodní podmínky, Provozovatel.

## Data a entity
- **Registrační krok firmy** — vybraný stát, zadané IČO.
- **Ověření subjektu v rejstříku** — IČO, výsledek dotazu (nalezeno / nenalezeno / již registrovaná firma / chyba API), případně načtené údaje firmy (název, adresa, IČO, DIČ, zařazení subjektu) použité v navazujícím stavu.
- **Přihlášený uživatel** — `frantisek.navak` v hlavičce (designový vzorek).

## Obrázky (co na nich skutečně je)
- **1. Dokončení registrace – stát a IČO** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-001-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-001-clean.png
  - Nový layout: hlavička s logem a uživatelem `frantisek.navak` + burger; karta „Dokončení registrace / Základní údaje“; vlevo 3 instrukce s teal puntíky; vpravo `Stát *` = „Česká Republika“ (select s vlaječkou), `IČO *` = `27604977`, teal tlačítko `Pokračovat`; patička s odkazy, copyright 2015 ActiUnit a logem ActiUnit.
  - **Rozchází se s textem:** text tvrdí, že vlevo je postup registrace (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení) — na obrázku je instrukční panel se 3 odrážkami, žádný stepper. Dále text mluví o „výběr státu, zadání IČO“ — formulář sedí.
- **2. Výběr státu** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-002-clean-v2.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-002-clean-v2.png
  - Starší layout: hlavička jen „Odhlásit“ a „Čeština“, breadcrumb „🏠 - Dokončení registrace“, nadpis karty „Základní údaje společnosti“. Modal „Naše společnost je z“ s radio `Česká Republika` (vybráno) / `Slovensko` a tlačítkem `Uložit`, X v teal kroužku.
  - **Rozchází se s textem:** název modalu (text: „Výběr státu“; obrázek: „Naše společnost je z“), tlačítka (text: „Zrušit / Vybrat“; obrázek: jen „Uložit“ + X) a hlavička/ breadcrumb/ nadpis stránky proti obrázku 1 (starší vs novější design).
- **Contact sheet:** `.../contact-sheets/business/registrace/vyplneni-statu-a-ica-contact.jpg` — obsahuje obě obrazovky vedle sebe, čitelný, potvrzuje výše uvedené.

## Rozpory a otevřené otázky
- **Text vs. obrázek 2 (modal):** text popisuje okno „Výběr státu“ se seznamem zemí a tlačítky `Zrušit / Vybrat`; screenshot má modal „Naše společnost je z“ s radio volbami ČR/SK a tlačítkem `Uložit`. Pravděpodobně starší screenshot vs. novější text (nebo naopak).
- **Text vs. obrázek 1 (levý panel):** text: „vlevo postup registrace (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení)“. Screenshot: levý panel obsahuje 3 instrukční odrážky, žádný seznam kroků. Není jasné, zda postup registrace existuje na jiné obrazovce.
- **Nekonzistentní layout mezi obrázky 1 a 2:** jiná hlavička (uživatel+burger vs. Odhlásit/Čeština), jiný breadcrumb, jiný nadpis karty („Dokončení registrace / Základní údaje“ vs. „Základní údaje společnosti“).
- **Chybí screenshot** stavu po odeslání a chybové hlášky při selhání API (text jen říká „Formulář vyhodí error hlášku“).
- Není popsána validace IČO ani chování při přepnutí jazyka (na starším screenshotu je přepínač „Čeština“, na nové maině není).

## Poznámka pro krokovou vizualizaci
- `Dokončení registrace – Základní údaje (stát + IČO)` → klik `Stát` → `Modal „Naše společnost je z“` → výběr radio → `Uložit` → zpět na formulář s vybraným státem.
- `Formulář (Stát, IČO)` → klik `Pokračovat` → rozhodovací uzel `Ověření IČO v rejstříku`.
- Hrana `Ověření – úspěch` → `Společnost byla nalezena (Subjekt nalezen)` → `Pokračovat` → `Smluvní dokumenty`.
- Hrana `Ověření – nenalezeno` → `Společnost nebyla nalezena` → `Zadat znovu` → zpět na `Základní údaje`.
- Hrana `Ověření – již registrována` → `Společnost je již registrována` → (`Zadat znovu` | `kontaktujte nás` → `Kontaktujte nás` formulář).
- Hrana `Ověření – chyba API` → `Chybová hláška formuláře` (nedoložený vzhled).

## Tooling potřeba v Atrium
- Formulářový uzel s poli a povinnostmi, modal s radio volbami (single-select) a oddělený „starší/novější“ design screenu (rozpoznat varianty layoutu).
- Rozhodovací uzel pro externí ověření (API) s větvemi úspěch / nenalezeno / již existuje / technická chyba.
- Zobrazení vztahu k navazujícím stavům registrace a evidence chybějících screenshotů (API error).
