# Přehled a kontext

- **ID:** `zadani/zadani-projektu/prehled-a-kontext`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/prehled-a-kontext
- **Důvěryhodnost:** vysoká – čistě textová specifikace projektu a technického stacku, bez screenshotů a bez rozporů.

## Shrnutí
Úvodní kapitola zadání: co je ActiJobs (pracovní portál), že jde o enterprise produkt do produkce s existující codebase, přehled tří aplikací (Business, Public, Admin) a technologický stack (.NET, Blazor hybrid server+WASM, Postgres, sdílená knihovna Au.Net / Au.Net.UI, lokalizace, identity).

## Aktéři a oprávnění
- Čtenář dokumentace (vývojář/analytik). Není to obrazovka aplikace.
- Aplikační role jen rámcově: Business = firmy (správa inzercí), Public = uživatelé hledající práci, Admin = správa dat a nastavení portálu.

## Obrazovky a stavy
- Žádné screenshoty ani UI obrazovky.
- Kapitoly: `1. Kontext projektu`, `2. Technologie a architektura` (2.1 Vývojový stack, 2.2 Sdílená knihovna Au.Net, 2.3 Lokalizace, 2.4 Identita a přihlašování).

## Uživatelský průběh (kroky)
- Není user-flow; jde o kontext. Rámcově:
  1. Uživatel hledá práci → `ActiJobs.Public`.
  2. Firma spravuje inzeráty → `ActiJobs.Business`.
  3. Administrátor spravuje veškerá data a nastavení portálu → `ActiJobs.Admin`.

## Formuláře, pole a tabulky
- Žádné formuláře.
- Tabulka aplikací:
  | Aplikace | Účel |
  |---|---|
  | ActiJobs.Business | Správa inzercí pro firmy |
  | ActiJobs.Public | Zobrazení pro uživatele, kteří hledají práci |
  | ActiJobs.Admin | Správa veškerých dat a nastavení celého portálu |

## Pravidla a validace
- ActiJobs je pracovní portál; většina codebase už obsahuje hotový kód (někdy kvalitnější, někdy méně kvalitní), projekt se skládá z několika na sebe navazujících aplikací.
- Jde o **enterprise produkt do produkce – vše musí být na produkční úrovni**.
- **Vývojový stack:** Postgres jako databáze; nejnovější .NET; Blazor v hybridním módu server + WASM s dynamickým přepínáním (statický prerender → Blazor Server → po stažení WASM běží aplikace v prohlížeči).
- **Sdílená knihovna Au.Net:** všechny projekty používají sdílenou knihovnu Au.Net (hotové obecné modely a funkcionality pro rodinu projektů, do budoucna i další projekty); součástí je kompletní UI knihovna Au.Net.UI (Blazor), aktuálně dodělávaná. Veškeré komponenty v projektech mají využívat moduly a UI z této knihovny – téměř žádný jiný custom kód. Když není jasné, kterou komponentu použít nebo chybí, je potřeba se zeptat (doporučení nebo společná tvorba). Staré komponenty neobsahují slovo `Refactored` – takové se již nemají používat; používají se pouze nové refaktorované komponenty. Velmi rozbitou komponentu lze opravit/navrhnout opravu.
- **Lokalizace:** celý web má být multijazyčný – přepínání jazyků a textů. Překladové balíčky textů se generují z JSON souborů pomocí Roslyn kompilátoru; překlady mají využívat cache.
- **Identita a přihlašování:** řeší se přes identity balíčky .NET, bez externího poskytovatele. Je zde doprogramované nějaké rozšíření – u něj je potřeba posoudit kvalitu zpracování a vyhodnotit, jestli má smysl ho používat.

## Navigace a vazby
- Kontextové stránky: `Rozcestník` (zadani-projektu), `Pravidla spolupráce a dokumentace`, shelve Business/Public/Admin.
- Odkazy na kapitoly knihy Zadání projektu.

## Data a entity
- **Aplikace:** ActiJobs.Business, ActiJobs.Public, ActiJobs.Admin.
- **Technologie:** PostgreSQL, .NET, Blazor hybrid (server + WASM, statický prerender), Au.Net, Au.Net.UI, Roslyn (generování překladových balíčků z JSON), .NET Identity (bez externího IdP), cache překladů.

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- Žádné rozpory v textu.
- Otevřené: kvalita doprogramovaného rozšíření .NET identity (posoudit, zda používat); stav dokončení Au.Net.UI (dodělává se).
- Gating pravidlo pro vývojáře: custom komponenty jen výjimečně, jinak Au.Net.UI (`Refactored`), případně se zeptat.

## Poznámka pro kroková vizualizace
- Není user-flow aplikace. Pro Brief workspace:
  - `Přehled a kontext` → tři aplikace `Business / Public / Admin` s účely.
  - `Přehled a kontext` → `Technologie (Postgres, .NET, Blazor hybrid)` / `Au.Net.UI` / `Lokalizace` / `Identita`.

## Tooling potřeba v Atrium
- Kontextová stránka projektu s tabulkou aplikací a technologickými pravidly (stack, Au.Net.UI, lokalizace, identity) jako referenční panel pro modelování UI (věrnost komponentám Au.Net.UI, multijazyčnost).
