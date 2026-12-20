# Inzerenti – Blokovaní inzerenti

- **ID:** `admin/inzerenti-vap/inzerenti-blokovani-inzerenti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-blokovani-inzerenti
- **Důvěryhodnost:** střední – seznam i dialog jsou doložené screenshoty a text s nimi sedí, ale obsah dialogu „Důvod blokace“ je zjevně chybný placeholder (text odpovědního formuláře uchazeče), což přiznává i dossier. Chybí obraz samotného odblokování.

## Shrnutí
Seznam zablokovaných inzerentů, otevíraný z výpisu kliknutím na oranžový pruh „Blokovaní inzerenti“. Blokovaný inzerent se nezobrazuje v běžném výpisu, jen zde, s oranžovým pruhem obsahujícím datum zablokování a odkaz na důvody blokace. K odblokování slouží akce „Odblokovat inzerenta“ v menu Možnosti v detailu inzerenta.

## Aktéři a oprávnění
- **Přihlášený administrátor** – prohlíží seznam, otevírá dialog důvodů; odblokování provádí v detailu inzerenta přes menu Možnosti (viz Možnosti inzerenta).
- **Blokovaný inzerent** – záznam v seznamu.
- **Nepřihlášený** – bez přístupu (admin sekce).

## Obrazovky a stavy
**1. Seznam blokovaných inzerentů (obr. 1, celá stránka):**
- Admin shell: top bar „Logo napis / Oznámení / Odhlášení“; levé menu Dashboard, Tikety, Inzerenti (aktivní teal), Inzerce, Promo kódy, Editace položek, Nastavení.
- Breadcrumb: „Firmy · Blokovaní inzerenti“.
- Panel „Hledání“: bílá karta, input s lupou a placeholderem „Firma, profil, ičo“ (bez tlačítka Hromadné akce).
- Počet: „3 firmy“.
- Bílá karta se 3 řádky: teal název, „IČO …, DIČ …“, vpravo chip „Ověřeno“ (tyrkysový) + datum `16.12.2023`, pod tím **oranžový pruh** s ikonou zákazu: „**Inzerent byl zablokován 10.03.2024**“ / druhý řádek „Důvody blokace  naleznete zde“ (teal odkaz „naleznete zde“).
  - `Robex s.r.o.` – IČO 45273634, DIČ CZ45273634 – Ověřeno – 16.12.2023 – zablokován 10.03.2024.
  - `Halemann a.s.` – IČO 65273656, DIČ CZ65273656 – Ověřeno – 16.12.2023 – zablokován 10.03.2024.
  - `Halemann a.s.` – IČO 65273656, DIČ CZ65273656 – Ověřeno – 16.12.2023 – zablokován 10.03.2024.
- Bez stránkování (na screenshotu jen 3 firmy).

**2. Dialog Důvod blokace (obr. 2):**
- Bílý modal, titulek „Důvod blokace“, vpravo nahoře teal kruhové X.
- Tělo: text „V případě zájmu nás prosím kontaktujte prostřednictvím odpovědního formuláře. Životopis prosím zasílej v anglickém nebo německém jazyce a upřesni prosím, o jakou pozici máš zájem. V případě zájmu Vám rádi poskytneme bližší informace k Vámi zvolené pracovní pozici.“
- Dole široké bílé tlačítko „Zavřít“ (teal text).
- Text je zjevně chybný placeholder (odpovědní formulář uchazeče), nikoli skutečný důvod blokace účtu.

## Uživatelský průběh (kroky)
1. Admin na výpisu inzerentů klikne na oranžový pruh „Blokovaní inzerenti“ → otevře se seznam blokovaných (breadcrumb „Firmy · Blokovaní inzerenti“) (obr. 1).
2. Admin může použít pole Hledání (placeholder „Firma, profil, ičo“) – chování filtru není na této stránce popsáno.
3. U karty admin klikne na odkaz „naleznete zde“ v oranžovém pruhu → otevře se dialog „Důvod blokace“ s textem a tlačítkem „Zavřít“ (obr. 2).
4. Admin klikne „Zavřít“ (nebo X) → zpět na seznam.
5. Odblokování: admin otevře detail inzerenta (stav Zablokovaný) → tlačítko „Možnosti“ → akce „Odblokovat inzerenta“ (viz Možnosti inzerenta, obr. 4) → inzerent přestane být blokovaný (výsledný stav/通知 není na této stránce doložen).

## Formuláře, pole a tabulky
- **Hledání:** jedno pole „Firma, profil, ičo“.
- **Počet:** „3 firmy“.
- **Karta inzerenta:** název, IČO/DIČ, chip stavu („Ověřeno“), datum, oranžový pruh „Inzerent byl zablokován DD.MM.YYYY“ + odkaz „Důvody blokace naleznete zde“.
- **Dialog Důvod blokace:** titulek, text, tlačítko Zavřít, X.

## Pravidla a validace
- Blokovaný inzerent se nezobrazuje v běžném výpisu, ale v tomto seznamu.
- Dialog s důvodem se otevírá z odkazu v oranžovém pruhu.
- Pro odblokování se používá akce „Odblokovat inzerenta“ v menu Možnosti v detailu (v detailu je u stavu Zablokovaný i inline tlačítko „Odblokovat“ – viz Detail inzerenta – Stavy).
- Stav ověření (chip Ověřeno) je na kartě zobrazen i u blokovaného inzerenta – blokace je oddělený atribut od ověření.

## Navigace a vazby
- Otevírá se z **Inzerenti – Výpis** kliknutím na pruh „Blokovaní inzerenti“.
- Související: **Inzerenti – Výpis**, **Inzerenti – Smazaní inzerenti**, **Možnosti inzerenta** (akce Odblokovat inzerenta), **Detail inzerenta – Stavy** (stav Zablokovaný s tlačítkem Odblokovat).
- Dialog Důvod blokace → Zavřít/X → zpět.

## Data a entity
- **Inzerent:** název, IČO, DIČ, stav ověření (Ověřeno), datum.
- **Blokace:** datum zablokování (10.03.2024), důvody blokace (text – v mockupu chybný), stav Blokovaný.
- **Akce:** Odblokovat inzerenta (z menu Možnosti / tlačítko Odblokovat v detailu).

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Inzerenti – blokovaní inzerenti** – `inzr-blokovani.png` – celá admin stránka: breadcrumb „Firmy · Blokovaní inzerenti“, panel Hledání „Firma, profil, ičo“, „3 firmy“, tři karty (Robex s.r.o., Halemann a.s., Halemann a.s.) všechny s chipem Ověřeno, datem 16.12.2023 a oranžovým pruhem „Inzerent byl zablokován 10.03.2024 / Důvody blokace naleznete zde“. Potvrzuje text. Není na něm vidět odblokování ani stránkování.
2. **Inzerenti – důvod blokace** – `inzr-blokovani-duvod.png` – dialog „Důvod blokace“ s teal X, textem „V případě zájmu nás prosím kontaktujte prostřednictvím odpovědního formuláře. Životopis prosím zasílej…“ a tlačítkem „Zavřít“. **Rozchází se** s účelem dialogu – jde o text odpovědního formuláře, ne důvod blokace (dossier to označuje jako nález).

## Rozpory a otevřené otázky
- **Obsah dialogu Důvod blokace je chybný** (identický s dialogem Důvod smazání – text odpovědního formuláře uchazeče).
- **Breadcrumb „Firmy · Blokovaní inzerenti“** vs levé menu „Inzerenti“ a název „Inzerenti – Blokovaní inzerenti“ – terminologie firma/inzerent.
- **Chip „Ověřeno“ u blokovaných** – není vysvětleno, zda je to historický stav ověření; v detailu stavu Zablokovaný je ale stav účtu „Blokovaný“.
- **Chybí obraz odblokování** (klik na „Odblokovat inzerenta“ v menu Možnosti / tlačítko „Odblokovat“ v detailu) – není doložen výsledek ani potvrzení.
- **Terminologie akce:** text „Odblokovat inzerenta“ vs tlačítko v detailu „Odblokovat“ (aplikace to sama přiznává v poznámkách stránky Možnosti inzerenta).
- Chybí prázdný stav, stránkování, popis chování pole Hledání.

## Poznámka pro krokovou vizualizaci
- `Inzerenti – Výpis` → klik pruh `Blokovaní inzerenti (13)` → `Seznam blokovaných inzerentů (breadcrumb Firmy · Blokovaní inzerenti, Hledání, 3 firmy)`.
- `Karta blokovaného inzerenta` (název, IČO/DIČ, chip Ověřeno, datum, oranžový pruh „Inzerent byl zablokován DD.MM.YYYY“ + odkaz).
- `Karta` → klik `naleznete zde` → `Dialog Důvod blokace` → `Zavřít`/`X` → zpět `Seznam`.
- `Detail inzerenta [Zablokovaný]` → `Možnosti` → `Odblokovat inzerenta` (nebo inline `Odblokovat`) → stav `Ověřený/Neověřený` (cíl není na této stránce doložen – označit jako otevřené).

## Tooling potřeba v Atrium
- Stejná seznamová šablona jako Smazaní inzerenti, jen oranžový stavový pruh s ikonou zákazu a odkazem na důvody.
- Dialog důvodu s dlouhým textem a tlačítkem Zavřít/X.
- Model blokace jako samostatného atributu vedle stavu ověření; vazba na akci Odblokovat v menu Možnosti/detailu.
