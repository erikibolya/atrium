# ActiJobs deep spec — nový způsob zpracování BookStack zadání

Tato složka je pracovní výsledek nového průchodu zadáním ActiJobs. Cíl není modelovat
BookStack (ten je pouze zdroj zadání), ale sestavit **produktový model fungování portálů
Public, Business a Admin**: obrazovky, jejich stavy, kroky uživatele, pravidla, vazby mezi
aplikacemi a datový model.

## Co zde je

- `pages/<shelf>/<book>/<slug>.md` — jeden dossier na každou z 299 stránek BookStacku:
  metadata, nadpisy, strukturované seznamy/tabulky, plný text, seznam obrázků s lokálními
  cestami i BookStack URL, kontaktní list (pro stránky s více obrázky).
- `bookstack-images/` (mimo tuto složku, v `../bookstack-images`) — všech 1 236 unikátních
  screenshotů ze zadání stažených přes přihlášenou session reálného Chrome.
- `notes/pages/<shelf>/<book>/<slug>.md` — strukturované poznámky zpracované stránka po
  stránce (jeden úkol = jedna stránka) včetně analýzy screenshotů, rozporů a návrhu kroků.
  Všech 299 stránek je hotových.
- `mega-spec/MEGA_SPEC.md` — automaticky sestavené mega podrobné zadání z poznámek
  (poznámky jsou základ; obsahuje všechny stránky, screenshoty a odkazy na zdroj).
- `mega-spec/CONTRADICTIONS.md` — souhrnný registr rozporů (text vs. screenshot) a
  chybějících podkladů (`!!DOPLNIT!!`).
- `mega-spec/TOOLING_NEEDS.md` — co z toho vyplývá pro tooling v Atrium Brief workspace
  (deduplikované požadavky ze všech stránek + architektonické shrnutí).
- `mega-spec/PUBLIC_PRODUCT_SPEC.md`, `BUSINESS_PRODUCT_SPEC.md`, `ADMIN_PRODUCT_SPEC.md` —
  syntetizované produktové specifikace jednotlivých portálů (moduly, obrazovky, pravidla,
  hlavní průběhy, otevřené rozpory).
- `mega-spec/DIGEST_*.md` — stručné výtahy poznámek po knihách pro rychlou orientaci.
- `prototype/index.html` — vlastní vizualizace fungování portálů bokem (otevřít přímo v
  prohlížeči nebo přes lokální HTTP server): krokové průběhy uživatele, skutečné screenshoty,
  obrazovky, datový model po doménách, pravidla, rozpory a požadavky na tooling.
- `EXECUTIVE_SUMMARY.md` — krátké shrnutí pro rozhodnutí o směru.
- `TRANSFER_DESIGN.md` — návrh, jak tento produktový model přenést do Atria (nový workspace
  model místo BookStack hierarchie).

## Použitý proces

1. Stažení všech 1 236 unikátních obrázků ze zadání přes Chrome (page fetch + lokální
   upload server), protože přímý DNS přístup z ostatních procesů není dostupný.
2. Sestavení dossierů (text + strukturované tabulky/seznamy + obrázky + contact sheety).
3. Zpracování po dávkách po ~13 stránkách (5 podagentů paralelně; každý agent otevře dossier
   a screenshoty/contact sheet a zapíše strukturované poznámky podle `INSTRUCTIONS.md`).
4. Agregace poznámek do `MEGA_SPEC.md`, `CONTRADICTIONS.md` a `TOOLING_NEEDS.md`.
5. Syntéza produktových specifik (Public / Business / Admin).
6. Stavba vlastní vizualizace (`prototype/`) z ověřených poznámek a skutečných screenshotů.

## Otevření prototypu

- **`prototype/index.html` je plně samostatný soubor** (CSS, JS, data i screenshoty jsou
  vložené přímo v něm) – stačí ho otevřít dvojklikem v prohlížeči, funguje i přes `file://`
  bez lokálního serveru a bez složky `assets/`.
- `prototype/index.modular.html` je původní modulární verze (načítá `style.css`, `app.js`,
  `data.js`, `contradictions.js`, `tooling.js` a `assets/*.webp`) – ta potřebuje lokální
  server: `python -m http.server 8895` v této složce a
  `http://127.0.0.1:8895/prototype/index.modular.html`.
- Při úpravě modulárních souborů lze samostatný `index.html` přegenerovat vložením CSS/JS
  a převodem odkazů `assets/...` na data URI.

Ovládání: nahoře přepínač aplikací Public / Business / Admin, vlevo průběhy uživatele;
klik na krok otevře skutečný screenshot a detail (co uživatel vidí / co může udělat /
pravidla / odkazy na zadání). Vlevo dole: Obrazovky (galerie s hledáním), Datový model
(domény a focused vazby), Pravidla & stavy, Rozpory zadání, Tooling pro Atrium.
