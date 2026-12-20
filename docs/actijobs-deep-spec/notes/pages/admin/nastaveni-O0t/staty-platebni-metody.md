# Státy – Platební metody

- **ID:** `admin/nastaveni-O0t/staty-platebni-metody`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-platebni-metody
- **Důvěryhodnost:** vysoká – text i screenshot modalu si odpovídají (6 metod, ikony, checkboxy, tlačítko Uložit). Drobné rozdíly: text píše „přepínače“ (checkboxy s fajfkou), pomlčka v názvech („–“ vs „-“) a velikost písmen u Apple/Google pay.

## Shrnutí
Dialog **Platební metody** určuje, které způsoby platby lze pro daný stát použít. Otevírá se z detailu státu v sekci **Platební metody**. Uživatel zaškrtne povolené metody a uloží tlačítkem **Uložit**.

## Aktéři a oprávnění
- **Admin** v Nastavení → Státy → Detail státu (sekce Platební metody). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace Nastavení nevstupují.

## Obrazovky a stavy
1. **Dialog Platební metody** (obr. 1, `ns-st-platby-01.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy.
   - Hlavička: vlevo tučně **„Platební metody“**, vpravo kulaté teal **✕** (zavřít), odděleno linkou.
   - Tělo: 6 řádků oddělených linkami. Každý řádek má vlevo ikonu, uprostřed název metody, vpravo čtverečkový checkbox (světlý rámeček; zaškrtnutý má teal rámeček a teal fajfku):
     1. Ikona platební karty – **Kreditní kartou** – zaškrtnuto ☑
     2. Ikona Apple (jablko) – **Apple pay** – zaškrtnuto ☑
     3. Ikona Google „G“ – **Google pay** – zaškrtnuto ☑
     4. Ikona banky (klasická budova se sloupy) – **Online bankovní převod - Česká spořitelna** – **nezaškrtnuto** ☐
     5. Ikona banky – **Online bankovní převod - Komerční banka** – zaškrtnuto ☑
     6. Ikona banky – **Online bankovní převod - Fio banka** – zaškrtnuto ☑
   - Patička: velké teal tlačítko **„Uložit“** (bílý text, centrované, cca polovina šířky modalu).
   - V ukázce je zaškrtnuto vše kromě převodu z České spořitelny.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail státu** → klikne na sekci **Platební metody** → systém otevře dialog **Platební metody** s aktuálním nastavením (v ukázce 5 z 6 zaškrtnuto).
2. Admin zaškrtne/odškrtne checkbox u metody → stav se přepne (např. zapnutí převodu z České spořitelny, vypnutí kreditní karty).
3. Admin klikne **Uložit** → systém uloží povolené platební metody pro daný stát (zavření dialogu / potvrzení není na screenshotu).
4. Klik na **✕** → zavření bez uložení (předpoklad UI vzoru, text neuvádí).

## Formuláře, pole a tabulky
- Checkboxy (text je nazývá „přepínače“) u 6 metod:
  - Kreditní kartou
  - Apple pay
  - Google pay
  - Online bankovní převod – Česká spořitelna
  - Online bankovní převod – Komerční banka
  - Online bankovní převod – Fio banka
- Tlačítko **Uložit**.
- Zavírací **✕** v hlavičce.

## Pravidla a validace
- Platební metody určují, které způsoby platby lze pro daný stát použít.
- Multi-select (lze povolit více metod současně; v ukázce 5 povoleno, 1 zakázaná).
- Není uvedeno, zda musí být alespoň jedna metoda zapnutá, ani zda jsou některé metody vázané na stát (např. bankovní převody jen pro CZ).

## Navigace a vazby
- Vstup: **Státy – Detail státu** (sekce Platební metody).
- Související stránky: **Státy – Detail státu**, **Státy – Bankovní údaje**, **Státy – Formáty faktur**, **Státy – Sazby DPH**.
- Dialog se ovládá **✕** a **Uložit**.

## Data a entity
- **Stát** – povolené platební metody.
- **Platební metoda** – číselník 6 metod: Kreditní kartou, Apple pay, Google pay, Online bankovní převod – Česká spořitelna, Online bankovní převod – Komerční banka, Online bankovní převod – Fio banka (každá s ikonou).

## Obrázky (co na nich skutečně je)
1. **Platební metody** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-platby-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-platby-01.png
   - Modál „Platební metody“ (bílý, šedý overlay), teal ✕ vpravo nahoře, 6 řádků s ikonou vlevo (karta, Apple, Google G, 3× banka), názvem a checkboxem vpravo; zaškrtnuto 5 metod, nezaškrtnut pouze „Online bankovní převod - Česká spořitelna“; dole teal tlačítko „Uložit“.
   - Potvrzuje text (6 metod, všechny kromě České spořitelny zaškrtnuté, Uložit). Rozdíl: screenshot používá v názvech obyčejnou pomlčku „-“ a „Apple pay/Google pay“ s malým p; text používá „–“ (en dash) a „Apple pay/Google pay“ stejně malé.

## Rozpory a otevřené otázky
- Text: „přepínače u jednotlivých metod“ vs. screenshot: **checkboxy s fajfkou** (ne přepínače/toggle).
- Interpunkce: text „Online bankovní převod – …“ (en dash) vs. screenshot „Online bankovní převod - …“ (hyphen).
- Chybí stav po uložení, validace (min. 1 metoda), výchozí hodnoty pro nový stát.
- Není ukázáno, jak se metody zobrazují v detailu státu ani jestli jsou specifické pro stát (název stránky „Státy – Platební metody“ naznačuje vazbu na stát).

## Poznámka pro krokovou vizualizaci
- `Detail státu → Sekce Platební metody → Otevřít dialog Platební metody → 6 metod s checkboxy (5 zaškrtnutých)`.
- `Dialog Platební metody → Přepnout checkbox (např. Online bankovní převod - Česká spořitelna) → Klik Uložit → Uloženo (stav bez screenshotu)`.
- `Dialog Platební metody → Klik ✕ → Zavřeno`.
- Větev „výchozí / validace“ dodefinovat jako otevřenou otázku.

## Tooling potřeba v Atrium
- Modál s multi-select checkbox řádky, ikonami a ukládacím tlačítkem.
- Číselník platebních metod s ikonami (karta, Apple, Google, banka) a vazba many-to-many na stát.
- Validace případné minimální jedné metody (nutno doplnit z produktu).
