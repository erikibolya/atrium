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
- `mega-spec/MEGA_SPEC.md` — automaticky sestavené mega podrobné zadání z poznámek
  (poznámky jsou základ; dokument je průběžně přegenerováván).
- `mega-spec/CONTRADICTIONS.md` — souhrnný registr rozporů (text vs. screenshot) a
  chybějících podkladů (`!!DOPLNIT!!`).
- `mega-spec/TOOLING_NEEDS.md` — co z toho vyplývá pro tooling v Atrium Brief workspace.
- `prototype/index.html` — vlastní vizualizace fungování portálů bokem (otevřít přímo v
  prohlížeči nebo přes lokální HTTP server): krokové průběhy uživatele, skutečné screenshoty,
  obrazovky, datový model po doménách, pravidla a rozpory.
- `TRANSFER_DESIGN.md` — návrh, jak tento produktový model přenést do Atria (nový workspace
  model místo BookStack hierarchie).

## Použitý proces

1. Stažení všech 1 236 unikátních obrázků ze zadání přes Chrome (page fetch + lokální
   upload server), protože přímý DNS přístup z ostatních procesů není dostupný.
2. Sestavení dossierů (text + strukturované tabulky/seznamy + obrázky + contact sheety).
3. Zpracování po dávkách po 13 stránkách (5 podagentů paralelně; každý agent otevře dossier
   a screenshoty/contact sheet a zapíše strukturované poznámky podle `INSTRUCTIONS.md`).
4. Agregace poznámek do `MEGA_SPEC.md`, `CONTRADICTIONS.md` a `TOOLING_NEEDS.md`.
5. Stavba vlastní vizualizace (`prototype/`) z ověřených poznámek a skutečných screenshotů.
