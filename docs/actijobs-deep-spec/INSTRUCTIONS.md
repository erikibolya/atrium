# Instrukce pro analytické podagenty (BookStack stránka po stránce)

Cíl: vytěžit z každé BookStack stránky **přesné produktové chování aplikace ActiJobs** z textu
i ze screenshotů. BookStack je pouze zdroj zadání; výsledkem nesmí být popis BookStacku, ale
návod, jak se aplikace chová, jaké obrazovky/stavy existují a jaké kroky může uživatel udělat.
Nevymýšlej nic, co není v textu nebo na obrázku. Když si text a obrázek odporují, uveď obojí
a označ rozpor (často starší screenshot vs novější text).

## Jak pracovat
1. Přečti batch JSON (seznam stránek). Pro každou stránku:
   - Přečti její dossier Markdown (`dossier` cesta v batchi).
   - Povinně otevři její screenshoty: pokud existuje `contact_sheet`, otevři contact sheet; když je
     contact sheet nečitelný nebo jde o klíčovou obrazovku, otevři i jednotlivé obrázky z dossieru.
     Pro stránky s 1 obrázkem otevři rovnou tento obrázek.
   - Projdi text, strukturované seznamy, tabulky, odkazy a porovnej je s obrázky.
   - Zapiš strukturované poznámky do výstupního souboru (`note` cesta v batchi).
2. Nepiš do D:\dev\Atrium. Pracuj jen v `C:\Users\eriki\AppData\Local\Temp\opencode\actijobs-deep-spec`.
3. Nad žádným souborem neprováděj destruktivní operace; pouze zakládej/piš své poznámky.
4. Po dokončení všech stránek v batchi vrať krátký souhrn (počet hotových stránek, případné
   nejasnosti/rozpory, stránky kde chybí obrázek).

## Formát výstupního Markdownu (přesně dodrž sekce)
```markdown
# <Název stránky>

- **ID:** `<shelf>/<book>/<page>`
- **BookStack URL:** <url>
- **Důvěryhodnost:** vysoká|střední|nízká (a proč)

## Shrnutí
2–4 věty co je to za obrazovku/funkci a proč existuje.

## Aktéři a oprávnění
Kdo to vidí/používá (nepřihlášený uchazeč, přihlášený uchazeč, firma, admin…) a co smí/nesmí.

## Obrazovky a stavy
Pro každý stav/obrazovku: název stavu, co uživatel vidí, klíčové komponenty, layout a vizuální
detaily z obrázků (barvy, rozmístění, hlavička/patička, tlačítka, tabulky, karty, modaly).
Uveď, které obrázky to dokazují.

## Uživatelský průběh (kroky)
Číslované kroky ve tvaru: `Akce uživatele → reakce systému → kam to vede`.
Zahrň větve (nepřihlášený vs přihlášený), validace, chybové stavy, modaly, návraty.
Toto je nejdůležitější část pro pozdější krokovou vizualizaci.

## Formuláře, pole a tabulky
Labely polí, povinnosti, typy hodnot, chování voleb, tabulky (sloupce, řádky, akce).

## Pravidla a validace
Business pravidla, podmínky, výpočty, stavové automaty, oprávnění, limity.

## Navigace a vazby
Kam se odtud uživatel dostane (jiné stránky, modaly, jiné aplikace Admin/Business/Public).

## Data a entity
Jaké entity/záznamy/atributy to používá nebo mění.

## Obrázky (co na nich skutečně je)
Pro každý obrázek stránky (i když je jen v contact sheetu):
- číslo + alt + lokální cesta (`local`) + URL,
- co obrázek zobrazuje (konkrétní UI prvky/texty/stav),
- zda potvrzuje text, nebo se rozchází (a v čem).

## Rozpory a otevřené otázky
Co v zadání chybí, co je nejasné, kde se text vs screenshot rozchází.

## Poznámka pro krokovou vizualizaci
Navrhni konkrétní kroky/uzly a hrany user-flow (např. `Home (nepřihlášený) → Klik Hledat práci →
Hledání modal → Vybrat filtr → Výpis nabídek`). Vycházej jen z této stránky.

## Tooling potřeba v Atrium
Co by měl Atrium Brief workspace umět, aby tuto část šlo věrně modelovat a zobrazit (krátce).
```

Piš česky, UI labely a texty nech přesně podle screenshotů/textu. Buď konkrétní, ne obecné fráze.
