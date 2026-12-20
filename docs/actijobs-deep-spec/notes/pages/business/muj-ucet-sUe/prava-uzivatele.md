# Práva uživatele

- **ID:** `business/muj-ucet-sUe/prava-uzivatele`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/prava-uzivatele
- **Důvěryhodnost:** vysoká — text i 3 screenshoty popisují shodný 3krokový modální tok; drobný rozpor v textu prvního checkboxu („ukládat“ vs „utrácet“) a v popisu vstupu (ikona tužky vs menu Možnosti).

## Shrnutí
Modální dialog „Úprava oprávnění“ pro nastavení práv uživatele účtu (ActiBony, historie objednávek, správa inzercí a odpovědí). Otevírá se ikonou tužky v modulu práv (resp. položkou „Upravit práva“ v menu Možnosti uživatele). Tok: zaškrtávací formulář → potvrzení → hlášení o uložení.

## Aktéři a oprávnění
- Přihlášený **administrátor účtu** v sekci ActiJobs Business → Můj účet, který spravuje uživatele a jejich práva.
- Dle poznámky pro vývoj: administrátor účtu může měnit práva i sám sobě, ale **nesmí zůstat účet bez administrátora**.
- Změny práv se uplatňují **okamžitě po uložení**.
- Běžný uživatel bez administrátorských práv nemůže práva měnit (vyplývá z poznámky).

## Obrazovky a stavy
1. **Krok 1 — Formulář / „Úprava oprávnění“** (obr. 1): bílý modální dialog na šedém pozadí, hlavička „Úprava oprávnění“, teal kruhové X vpravo nahoře. Tělo tvoří 5 zaškrtávacích polí odsazených do hierarchických úrovní:
   - `Může utrácet ActiBony` (v screenshotu zaškrtnuto, úroveň 0),
   - `Může prohlížet historii objednávek` (nezaškrtnuto, úroveň 0),
   - pod tečkovaným oddělovačem odsazené `Může spravovat inzerce všech uživatelů` (úroveň 1),
   - `Může spravovat odpovědi všech uživatelů` (úroveň 2),
   - `Může zobrazovat odpovědi všech uživatelů` (úroveň 3).
   Patička: tlačítka „Zrušit“ (bílé outline) / „Uložit“ (teal).
2. **Krok 2 — Potvrzení** (obr. 2): stejná hlavička, text „Opravdu si přejete uložit úpravy oprávnění ?“, tlačítka „Zrušit“ / „Uložit“.
3. **Krok 3 — Hotovo** (obr. 3): stejná hlavička, kolečko s fajfkou, hlášení „Úprava oprávnění byla uložena“, tlačítko „Ok“ přes patičku.

## Uživatelský průběh (kroky)
1. Administrátor účtu otevře uživatele a klikne na ikonu tužky v modulu práv (nebo v menu Možnosti → „Upravit práva“) → systém otevře modal „Úprava oprávnění“ (Krok 1).
2. Zaškrtne/odškrtne požadovaná práva → klikne „Uložit“ → systém zobrazí potvrzení „Opravdu si přejete uložit úpravy oprávnění ?“ (Krok 2).
3. Potvrdí „Uložit“ → systém uloží práva (platí okamžitě) a zobrazí hlášení „Úprava oprávnění byla uložena“ s tlačítkem „Ok“ (Krok 3).
4. „Ok“ → modal se zavře, uživatel vidí aktualizovaná práva.
5. Větev Zrušit/X → zavření bez uložení.
6. Omezení: pokus odebrat poslednímu administrátorovi administrátorská práva (nebo kombinace, která by nechala účet bez administrátora) musí být zablokován — chybový stav není na screenshotu.

## Formuláře, pole a tabulky
| # | Label (screenshot) | Label (text stránky) | Úroveň odsazení | Stav na obr. 1 |
|---|---|---|---|---|
| 1 | `Může utrácet ActiBony` | `Může ukládat ActiBony` | 0 | zaškrtnuto |
| 2 | `Může prohlížet historii objednávek` | `Může prohlížet historii objednávek` | 0 | nezaškrtnuto |
| 3 | `Může spravovat inzerce všech uživatelů` | `Může spravovat inzerce všech uživatelů` | 1 (za tečkovaným oddělovačem) | nezaškrtnuto |
| 4 | `Může spravovat odpovědi všech uživatelů` | `Může spravovat odpovědi všech uživatelů` | 2 | nezaškrtnuto |
| 5 | `Může zobrazovat odpovědi všech uživatelů` | `Může zobrazovat odpovědi všech uživatelů` | 3 | nezaškrtnuto |

Tlačítka: `Zrušit`, `Uložit`, `Ok`; zavírací X. Typy hodnot: boolean checkboxy.

## Pravidla a validace
- Práva se uplatňují **okamžitě po uložení**.
- Administrátor účtu může měnit práva i sobě.
- **Účet nesmí zůstat bez administrátora** — nelze odebrat poslední administrátorská práva (blokace; přesná hláška není na screenshotu).
- Odsazení checkboxů naznačuje hierarchickou závislost (správa inzercí → správa odpovědí → zobrazení odpovědí), ale text ani screenshot výslovně neuvádějí, zda nadřazené právo podmiňuje podřízená (otevřená otázka).
- Uložení vyžaduje potvrzení dialogem.

## Navigace a vazby
- Vstup: ikona tužky v modulu práv (v Detailu uživatele) nebo menu Možnosti → `Upravit práva`.
- Související stránky: [Detail uživatele](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele), [Možnosti](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-RVw).
- Po „Ok“ návrat na Detail uživatele.

## Data a entity
- Uživatel účtu a jeho oprávnění (5 boolean příznaků):
  - může utrácet ActiBony,
  - může prohlížet historii objednávek,
  - může spravovat inzerce všech uživatelů,
  - může spravovat odpovědi všech uživatelů,
  - může zobrazovat odpovědi všech uživatelů.
- Role administrátora účtu (podmínka „alespoň jeden administrátor“).

## Obrázky (co na nich skutečně je)
1. **Úprava oprávnění** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/VvOimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/VvOimage.png — modal „Úprava oprávnění“ s pěti checkboxy; zaškrtnutý jen „Může utrácet ActiBony“; tlačítka „Zrušit“ / „Uložit“. Potvrzuje text až na slovo „utrácet“ vs „ukládat“.
2. **Úprava oprávnění – potvrzení** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/7Cwimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/7Cwimage.png — potvrzovací dialog „Opravdu si přejete uložit úpravy oprávnění ?“ s tlačítky „Zrušit“ / „Uložit“. Potvrzuje text.
3. **Úprava oprávnění – uloženo** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/1hTimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1hTimage.png — success stav „Úprava oprávnění byla uložena“ + „Ok“. Potvrzuje text.

## Rozpory a otevřené otázky
- Text stránky uvádí první právo jako „Může ukládat ActiBony“, screenshot (i stránka Možnosti) ukazuje „Může utrácet ActiBony“.
- Stránka říká „Otevírá se ikonou tužky v modulu práv“; stránka Možnosti a její screenshoty ukazují vstup přes menu Možnosti → „Upravit práva“. Pravděpodobně existují oba vstupy.
- Není vysvětlena hierarchie odsazení checkboxů (zda je dítě podmíněné rodičem, nebo jen vizuální seskupení).
- Není známa přesná chybová hláška při pokusu nechat účet bez administrátora.
- Text na stránce uvádí titulek „Práva uživatele“, ale modal má titulek „Úprava oprávnění“.

## Poznámka pro krokovou vizualizaci
- Uzly: `Detail uživatele` → `Možnosti (menu)`? → `Úprava oprávnění – formulář` → `Potvrzení uložení oprávnění` → `Hotovo: Úprava oprávnění byla uložena` → `Detail uživatele`.
- Hrany: vstup ikonou tužky / položkou `Upravit práva`; `Uložit` → potvrzení; potvrzení `Uložit` → hotovo; `Ok` → Detail uživatele; `Zrušit`/X → Detail uživatele; pokus o odebrání posledního admina → blokace (chybový stav, hláška TBD).

## Tooling potřeba v Atrium
- Modelace checkboxových oprávnění s hierarchickým odsazením a vazbou na roli administrátora (invariant „alespoň jeden administrátor“).
- Zobrazení modálních kroků formulář → potvrzení → success.
- Evidence přesných labelů práv a okamžité platnosti změn.
- Vazba na entitu uživatele a jeho oprávnění (boolean příznaky).
