# Firmy

- **ID:** `admin/nastaveni-O0t/firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/firmy
- **Důvěryhodnost:** střední – rozcestník s odkazy a stavem zpracování, ale bez jediného obrázku a bez popisu UI; obsah je stručný a odkazuje na samostatné stránky.

## Shrnutí
Rozcestná stránka číselníků pro firmy v Nastavení, shrnující tři oblasti: Právní formy, Obory činností a Typy zaměstnavatele. U prvních dvou uvádí, že jsou zpracované (s odkazy na jejich stránky), u Typů zaměstnavatele stav „čeká na zadání“. Souvisí s kapitolou Nastavení – Datové zdroje.

## Aktéři a oprávnění
- Pravděpodobně přihlášený admin v Nastavení → Datové zdroje → Firmy (číselníky pro firemní údaje). Oprávnění nejsou specifikována.

## Obrazovky a stavy
- Bez screenshotu. Textový rozcestník s H1 `Firmy`, úvodem „Obory činností, právní formy a typy zaměstnavatele.“ a sekcemi:
  - `Právní formy` – „Zpracováno: Právní formy – výpis podle země, přidání, úprava a smazání právní formy.“ + odkaz `Právní formy`.
  - `Obory činností` – „Zpracováno: Obory činností – výpis, výběr kategorie, úprava názvu a smazání oboru.“ + odkaz `Obory činností`.
  - `Typy zaměstnavatele` – „Stav: čeká na zadání.“
  - „Souvisí: Nastavení – Datové zdroje.“

## Uživatelský průběh (kroky)
1. Admin otevře `Nastavení → Datové zdroje → Firmy` (rozcestník) → vidí tři oblasti a jejich stav.
2. Klik `Právní formy` → otevře se stránka `Právní formy` (výpis podle země, přidání, úprava, smazání).
3. Klik `Obory činností` → otevře se stránka `Obory činností` (výpis, výběr kategorie, úprava názvu, smazání oboru) – stránka není v tomto batchi.
4. Sekce `Typy zaměstnavatele` je zatím neobsazená (čeká na zadání).
5. Odkaz `Nastavení – Datové zdroje` → kapitola Datové zdroje.

## Formuláře, pole a tabulky
- Žádné formuláře na této stránce; jen odkazy.

## Pravidla a validace
- Právní formy: výpis podle země, přidání, úprava a smazání právní formy.
- Obory činností: výpis, výběr kategorie, úprava názvu a smazání oboru.
- Typy zaměstnavatele: zatím bez zadání.

## Navigace a vazby
- Odkazy: `Právní formy` (page/pravni-formy), `Obory činností` (page/obory-cinnosti), `Nastavení – Datové zdroje` (chapter/datove-zdroje).

## Data a entity
- **Právní forma** (číselník podle země; číslo, název, zkratky, přiřazení subjektu – viz stránka Právní formy).
- **Obor činnosti** (výpis, kategorie, název; možnost smazání).
- **Typ zaměstnavatele** (zatím neurčeno).

## Obrázky (co na nich skutečně je)
- Stránka nemá žádné obrázky.

## Rozpory a otevřené otázky
- Žádný screenshot – vzhled rozcestníku Firmy není zdokumentován.
- Chybí stránka `Obory činností` v tomto batchi (odkaz existuje, obsah neznámý).
- Sekce `Typy zaměstnavatele` je neúplná (čeká na zadání).
- Není jasné, zda je `Firmy` skutečná obrazovka v aplikaci, nebo jen kapitola/rozcestník v dokumentaci.

## Poznámka pro krokovou vizualizaci
- `Admin – Nastavení` → `Datové zdroje` → `Firmy` (rozcestník).
- `Firmy` → `Právní formy` → stránka Právní formy (výpis podle země).
- `Firmy` → `Obory činností` → stránka Obory činností.
- `Firmy` → `Typy zaměstnavatele` → nevyplněno (čeká na zadání).

## Tooling potřeba v Atrium
- Rozcestník s kartami/odkazy na podmoduly a stavem zpracování (hotovo / čeká na zadání).
- Vazba na číselníky Právní formy a Obory činností, resp. připravený slot pro Typy zaměstnavatele.
