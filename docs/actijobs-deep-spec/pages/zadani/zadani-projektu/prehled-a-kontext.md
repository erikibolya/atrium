# Přehled a kontext

- **ID:** `zadani/zadani-projektu/prehled-a-kontext`
- **Shelf:** zadani
- **Kniha:** Zadání projektu (`zadani-projektu`)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/prehled-a-kontext
- **Počet znaků textu:** 1965
- **Obrázků:** 0

## Struktura nadpisů

- H1: Přehled a kontext
- H2: 1. Kontext projektu
- H2: 2. Technologie a architektura
- H3: 2.1 Vývojový stack
- H3: 2.2 Sdílená knihovna Au.Net
- H3: 2.3 Lokalizace
- H3: 2.4 Identita a přihlašování

## Strukturované seznamy

### Seznam 1
- Postgres jako databáze.
- Nejnovější .NET.
- Blazor v hybridním módu server + WASM – nejnovější varianta s dynamickým přepínáním: načte se statický prerender, poté Blazor Server, po stažení WASM běží aplikace v prohlížeči.

## Strukturované tabulky

### Tabulka 1
| Aplikace | Účel |
|---|---|
| ActiJobs.Business | Správa inzercí pro firmy |
| ActiJobs.Public | Zobrazení pro uživatele, kteří hledají práci |
| ActiJobs.Admin | Správa veškerých dat a nastavení celého portálu |

## Plný text stránky (snapshot)

```text
Přehled a kontext

    

            1. Kontext projektu
ActiJobs je pracovní portál. Většina codebase už obsahuje hotový kód – někdy kvalitnější, někdy méně kvalitní. Projekt se skládá z několika na sebe navazujících aplikací.

AplikaceÚčel

ActiJobs.BusinessSpráva inzercí pro firmy
ActiJobs.PublicZobrazení pro uživatele, kteří hledají práci
ActiJobs.AdminSpráva veškerých dat a nastavení celého portálu

Jde o enterprise produkt do produkce – vše musí být na produkční úrovni.
2. Technologie a architektura
2.1 Vývojový stack

Postgres jako databáze.
Nejnovější .NET.
Blazor v hybridním módu server + WASM – nejnovější varianta s dynamickým přepínáním: načte se statický prerender, poté Blazor Server, po stažení WASM běží aplikace v prohlížeči.

2.2 Sdílená knihovna Au.Net
Všechny projekty používají sdílenou knihovnu Au.Net. Knihovna obsahuje hotové obecné modely a funkcionality pro celou rodinu těchto projektů (a do budoucna i další projekty). Součástí je kompletní UI knihovna Au.Net.UI (Blazor), která se aktuálně dodělává.
Veškeré komponenty v projektech mají využívat moduly a UI z této knihovny – téměř žádný jiný custom kód. Pokud nebude jasné, kterou komponentu použít, nebo bude komponenta chybět, je potřeba se zeptat – buď padne doporučení, nebo komponentu vytvoříme společně.
Staré komponenty neobsahují slovo Refactored – takové komponenty se již nemají používat. Používají se pouze nové refaktorované komponenty. Pokud bude některá komponenta velmi rozbitá, můžeme do ní zasáhnout a navrhnout opravu (eventuálně ji přímo opravit).
2.3 Lokalizace
Celý web má být multijazyčný – přepínání jazyků a textů. Překladové balíčky textů se generují z JSON souborů pomocí Roslyn kompilátoru. Překlady mají využívat cache.
2.4 Identita a přihlašování
Identita se řeší přes identity balíčky .NET, bez externího poskytovatele. Je zde doprogramované nějaké rozšíření – u něj je potřeba posoudit kvalitu zpracování a vyhodnotit, jestli má smysl ho používat.
```

## Obrázky na stránce
