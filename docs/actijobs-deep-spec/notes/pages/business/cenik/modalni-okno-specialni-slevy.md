# Modální okno speciální slevy

- **ID:** `business/cenik/modalni-okno-specialni-slevy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/cenik/page/modalni-okno-specialni-slevy
- **Důvěryhodnost:** vysoká pro vzhled modalu (1 screenshot přesně sedí); střední pro popis právních forem – text zkracuje/přeznačuje názvy oproti screenshotu.

## Shrnutí
Modální okno `Speciální slevy` vysvětluje, že subjekty státní správy, veřejné správy a neziskového sektoru dostanou slevu na členství automaticky po registraci v nákupu služeb. Zobrazuje přehled slev na členství (přeškrtnutá původní cena vs. zvýhodněná cena) a výčet právních forem subjektů, které na slevu mají nárok. Jde o informační přehled, ne o formulář pro zadání slevového kódu.

## Aktéři a oprávnění
- Zákazník / firma v prostředí Business (`ActiJobs Business`), který si prohlíží ceník nebo nákup služeb.
- Dle textu i screenshotu se sleva **neaplikuje ručním zadáním kódu** – uplatní se automaticky podle typu (právní formy) subjektu po registraci v nákupu služeb.
- Konkrétní oprávnění (kdo smí okno otevřít, zda jen přihlášený) nejsou na stránce popsána; modal je čistě informační, jediná akce je `Zavřít` / X.

## Obrazovky a stavy
### Stav 1 – Modal `Speciální slevy` (obrázek 1)
- Bílý modální panel na šedém pozadí (jemná mřížka), hlavička `Speciální slevy` vlevo, vpravo nahoře teal kulaté tlačítko s bílým `X`.
- Pod hlavičkou oddělený centrovaný popis: `Slevy pro subjekty státní správy, veřejné správy a neziskového sektoru se automaticky projeví po registraci v nákupu služeb`.
- Sekce `Slevy na členství` (šedý pruh s nadpisem): tři řádky oddělené linkami, vlevo název členství, vpravo aktuální cena (tučně) a pod ní šedá přeškrtnutá původní cena:
  - `SOLO` – `199 Kč`, přeškrtnuto `999 Kč`
  - `TRIO` – `399 Kč`, přeškrtnuto `3 999 Kč`
  - `CLASSIC` – `999 Kč`, přeškrtnuto `7 999 Kč`
- Sekce `Nárok na slevu mají tyto právní formy subjektů` (šedý pruh): tři řádky, vlevo tučné číslo právní formy, pod ním šedý popis:
  - `100.` – `Podnikající osoba tuzemská`
  - `101.` – `Fyzická osoba podnikající dle živnostenského zákona`
  - `104.` – `Samostatně hospodařící rolník zapsaný v obchodním rejstříku`
- Patička modalu: uprostřed široké bílé tlačítko s tenkým rámečkem a teal textem `Zavřít`.

## Uživatelský průběh (kroky)
1. Uživatel na ceníku / v nákupu služeb otevře odkaz na speciální slevy → systém zobrazí modal `Speciální slevy` (obrázek 1).
2. Uživatel si přečte podmínku automatického uplatnění slevy a přehled slev na členství SOLO/TRIO/CLASSIC a právních forem 100/101/104 → žádný kód se nezadává.
3. Klik na `Zavřít` nebo na teal `X` v hlavičce → modal se zavře a uživatel zůstává na výchozí stránce (odkaz `Související: Přehled ceníku`).
4. Větev uplatnění slevy: subjekt s právní formou 100, 101 nebo 104 se zaregistruje v nákupu služeb → sleva se projeví automaticky (bez ručního kroku uživatele).

## Formuláře, pole a tabulky
- Žádný formulář ani vstupní pole; modal je read-only přehled.
- Tabulka slev: sloupce `Členství` (SOLO, TRIO, CLASSIC) | `Cena po slevě` (199 Kč, 399 Kč, 999 Kč) | `Původní cena přeškrtnutě` (999 Kč, 3 999 Kč, 7 999 Kč).
- Seznam právních forem: kód (`100.`, `101.`, `104.`) + popis.
- Tlačítka: `Zavřít` (outlined), `X` (zavřít v hlavičce).

## Pravidla a validace
- Sleva se aplikuje automaticky podle typu subjektu (právní formy), nikoli ručním zadáním kódu.
- Podmínka nároku: subjekt státní správy, veřejné správy nebo neziskového sektoru / právní forma 100, 101, 104; projeví se po registraci v nákupu služeb.
- Sleva na členství dle screenshotu: SOLO 999 → 199 Kč, TRIO 3 999 → 399 Kč, CLASSIC 7 999 → 999 Kč (sleva cca 80 %).
- Žádná validační pravidla (žádné vstupy).

## Navigace a vazby
- Související stránka: `Přehled ceníku` (`https://bookstack.vpn.actijobs.com/books/cenik/page/prehled`).
- Modal se otevírá z prostředí ceníku / nákupu služeb Business; zavírá se `Zavřít` nebo `X` (návrat zpět).
- Poznámka: stránka neuvádí, odkud přesně se modal spouští (tlačítko/odkaz na ceníku není na stránce specifikován).

## Data a entity
- **Členství / balíček:** SOLO, TRIO, CLASSIC – původní cena a zvýhodněná cena.
- **Právní forma subjektu:** kódy 100, 101, 104 s popisy (tuzemská podnikající osoba, fyzická osoba podnikající dle živnostenského zákona, samostatně hospodařící rolník zapsaný v obchodním rejstříku).
- **Sleva:** automatická vazba na typ subjektu / právní formu, projeví se po registraci v nákupu služeb.

## Obrázky (co na nich skutečně je)
1. **Speciální slevy** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/YRtimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/YRtimage.png
   - Modal `Speciální slevy` s teal X: popis automatické slevy po registraci; sekce `Slevy na členství` (SOLO 199 Kč / 999 Kč přeškrtnuto, TRIO 399 Kč / 3 999 Kč, CLASSIC 999 Kč / 7 999 Kč); sekce `Nárok na slevu mají tyto právní formy subjektů` (100. Podnikající osoba tuzemská, 101. Fyzická osoba podnikající dle živnostenského zákona, 104. Samostatně hospodařící rolník zapsaný v obchodním rejstříku); dole tlačítko `Zavřít`.
   - Potvrzuje text v existenci modalu, automaticích slevách a cenách 199/399/999 Kč. **Rozchází se v popisech forem:** text uvádí „100 (fyzická osoba), 101 (fyzická osoba podnikající), 104 (samostatně hospodařící rolník)“ a označuje je jako „kódy na míru“; screenshot má 100 = `Podnikající osoba tuzemská`, 101 = `Fyzická osoba podnikající dle živnostenského zákona`, 104 = `Samostatně hospodařící rolník zapsaný v obchodním rejstříku` a rámuje je jako právní formy s nárokem na slevu. Screenshot navíc ukazuje přeškrtnuté původní ceny, které text neuvádí.

## Rozpory a otevřené otázky
- Text zkresluje právní formy: „100 (fyzická osoba)“ vs. screenshot `100. Podnikající osoba tuzemská`; text vynechává „dle živnostenského zákona“ u 101 a „zapsaný v obchodním rejstříku“ u 104.
- Text nazývá 100/101/104 „kódy na míru“, screenshot je prezentuje jako právní formy subjektů s nárokem na slevu (pravděpodobně kódy právních forem, ne slevové kupóny).
- Není uvedeno, odkud se modal otevírá (jaké tlačítko/odkaz na ceníku nebo v nákupu služeb) ani zda je dostupný nepřihlášeným.
- Chybí informace, zda se ceny SOLO/TRIO/CLASSIC vztahují k ročnímu nebo jinému období (screenshot jen částka).

## Poznámka pro krokovou vizualizaci
- `Ceník / Nákup služeb (Business) → Klik na odkaz speciální slevy → Modal „Speciální slevy“`.
- `Modal Speciální slevy → Přehled slev na členství (SOLO/TRIO/CLASSIC) + právní formy 100/101/104 → Klik „Zavřít“ nebo X → Zpět na ceník`.
- `Registrace subjektu v nákupu služeb (právní forma 100/101/104) → Automatické uplatnění slevy (bez zadání kódu)`.

## Tooling potřeba v Atrium
- Statický informační modal s hlavičkou, X a patičkovým tlačítkem `Zavřít`.
- Tabulka slev s původní přeškrtnutou cenou a zvýhodněnou cenou.
- Seznam číselníkových hodnot (právní formy 100/101/104) s popisem.
- Vazba na pravidlo automatické slevy podle právní formy subjektu (bez zadávání kódu).
