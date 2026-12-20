# Souhrn - Stavy summary listu

- **ID:** `business/nakup-sluzeb/souhrn-stavy-summary-listu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-summary-listu
- **Důvěryhodnost:** nízká – text popisuje zobrazování/skrývání řádků a „stavové pruhy (akce, roční členství)“, ale jediný screenshot ukazuje něco jiného: dva souhrny s variantními žlutými pruhy `Nabídka na míru` a `Sleva na objednávku` (slevy v červené), bez promo kódu a bez „akce / roční členství“. Nejde tedy o dokumentaci stavů skrývání řádků, ale spíš o varianty souhrnu s nabídkou na míru / slevou.

## Shrnutí
Stránka má dokumentovat, jak se v souhrnném seznamu objednávky zobrazují nebo skrývají jednotlivé řádky podle toho, co uživatel vyplnil (prázdné řádky jako promo kód se nemají zobrazovat). Přiložený screenshot však zachycuje dvě varianty karty `Souhrn`: variantu s žlutým pruhem `Nabídka na míru` (jedna položka 49 999 Kč včetně členství PREMIUM a AB) a variantu s žlutým pruhem `Sleva na objednávku` (dvě položky se slevami v červené). Těžištěm je tedy spíš vizuální označení typu souhrnu a řádků se slevou než skrývání prázdných řádků.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v prostředí Business (Nákup služeb) – screenshot je pouze komponenta karty `Souhrn` bez hlavičky, ale jde o součást objednávky.
- Žádná zvláštní oprávnění nejsou zmíněna; jde o zobrazovací stavy komponenty souhrnu.

## Obrazovky a stavy
### Stav 1 – Souhrn s pruhem `Nabídka na míru` (obrázek 1, horní karta)
- Bílá karta `Souhrn`, vpravo nahoře žlutý (zvlněný) štítek `Nabídka na míru`.
- Jeden řádek položky: `Nabídka na míru` `49 999 Kč`, pod názvem šedé podřádky: `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`.
- Cenové řádky: `Cena bez DPH` `49 999 Kč`; `DPH 21%` `10 499,79 Kč`; `Cena celkem s DPH` `60 498,79 Kč` (tučně, světle šedý pruh).
- Žádný řádek `Fakturační subjekt`, `Promo kód`, `Interní číslo`, `Platební metoda`, `Pokračovat` – screenshot je jen komponenta souhrnu.

### Stav 2 – Souhrn s pruhem `Sleva na objednávku` (obrázek 1, dolní karta)
- Bílá karta `Souhrn`, vpravo nahoře žlutý (zvlněný) štítek `Sleva na objednávku`.
- Řádky položek s původní cenou a červenou slevou pod ní:
  - `Členství PREMIUM` `19 999 Kč`, šedý podřádek `+ 5 600 AB za kompenzaci`, červeně `- 1 999 Kč`.
  - `30 000 AB` `26 999 Kč`, červeně `- 2 699 Kč`.
- Cenové řádky: `Cena bez DPH` `42 300 Kč`; `DPH 21%` `8 883 Kč`; `Cena celkem s DPH` `51 183 Kč`.
- Pozn.: 19 999 − 1 999 = 18 000; 26 999 − 2 699 = 24 300; součet 42 300 Kč; DPH 21 % = 8 883 Kč; celkem 51 183 Kč (sedí).

### Dle textu (bez odpovídajícího screenshotu)
- Řádky se zobrazují/skrývají podle vyplnění; prázdné řádky (např. promo kód, pokud není zadaný) se nezobrazují.
- „Stavové pruhy (akce, roční členství)“ – na screenshotu nejsou; jsou zde pruhy `Nabídka na míru` a `Sleva na objednávku`.

## Uživatelský průběh (kroky)
1. Uživatel sestavuje objednávku (členství/ActiBony/promo kód) → komponenta `Souhrn` zobrazuje jen řádky, které mají hodnotu (prázdné řádky se nezobrazují).
2. Varianta s nabídkou na míru: objednávka obsahuje položku `Nabídka na míru` → souhrn zobrazí kartu se žlutým pruhem `Nabídka na míru`, pod názvem složení (`Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`) a ceny bez DPH / DPH 21 % / celkem s DPH.
3. Varianta se slevou: na objednávku se uplatní sleva → souhrn zobrazí kartu se žlutým pruhem `Sleva na objednávku`; u každé položky je původní cena a pod ní červeně odečtená sleva; ceny bez DPH, DPH a celkem vycházejí z už po slevě.
4. Změna obsahu objednávky (přidání/odebrání položky, promo kódu) → řádky souhrnu se přepočítají / prázdné se skryjí.

## Formuláře, pole a tabulky
- Žádný formulář; jde o read-only komponentu `Souhrn`.
- Struktura řádků: název položky + případné šedé podřádky (složení: členství, počet AB, kompenzace AB) | cena v Kč; pod cenou případně červená sleva (`- 1 999 Kč`, `- 2 699 Kč`).
- Patička karty: `Cena bez DPH` | `DPH 21%` | `Cena celkem s DPH`.
- Pruhy (badge) v hlavičce karty: `Nabídka na míru`, `Sleva na objednávku` (žluté, zvlněné).
- Skrývání prázdných řádků (např. promo kód).

## Pravidla a validace
- Prázdné řádky se nezobrazují (text; na screenshotu není žádný prázdný řádek).
- DPH je 21 % z ceny bez DPH; `Cena celkem s DPH` = `Cena bez DPH` + `DPH 21%`.
- Sleva na objednávku se odečítá per položka (zobrazená červeně pod cenou položky) a promítá se do `Cena bez DPH`.
- Nabídka na míru je jedna souhrnná položka (49 999 Kč) nahrazující standardní balíček (viz stránka `Souhrn - Nabídka na míru`: nelze kombinovat).
- Výpočty ve screenshotu sedí: 49 999 × 1,21 = 60 498,79 Kč; 42 300 × 1,21 = 51 183 Kč.

## Navigace a vazby
- Související stránky: `Souhrn` (`/books/nakup-sluzeb/page/souhrn`), `Souhrn - Nabídka na míru` (`/books/nakup-sluzeb/page/souhrn-nabidka-na-miru`), `Souhrn - Promokody` (`/books/nakup-sluzeb/page/souhrn-promokody`).
- Je součástí stránky Nákup služeb.

## Data a entity
- **Souhrn objednávky:** položky (členství, počet AB, nabídka na míru), podřádky složení, ceny bez DPH, DPH 21 %, celkem s DPH, slevy per položka, typ/štítek souhrnu (`Nabídka na míru` / `Sleva na objednávku`).
- **Kompenzace AB:** `+ 5 600 AB za kompenzaci` (převod ze stávajícího členství, viz stránka `Objednávka`).
- **Ceny:** Nabídka na míru 49 999 Kč; Členství PREMIUM 19 999 Kč se slevou −1 999 Kč; 30 000 AB 26 999 Kč se slevou −2 699 Kč.

## Obrázky (co na nich skutečně je)
1. **Stavy summary listu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/a7zimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/a7zimage.png
   - Dvě karty `Souhrn` pod sebou: horní se žlutým pruhem `Nabídka na míru` (`Nabídka na míru 49 999 Kč`, podřádky `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`; `Cena bez DPH 49 999 Kč`, `DPH 21% 10 499,79 Kč`, `Cena celkem s DPH 60 498,79 Kč`); dolní se žlutým pruhem `Sleva na objednávku` (`Členství PREMIUM 19 999 Kč`, `+ 5 600 AB za kompenzaci`, červeně `- 1 999 Kč`; `30 000 AB 26 999 Kč`, červeně `- 2 699 Kč`; `Cena bez DPH 42 300 Kč`, `DPH 21% 8 883 Kč`, `Cena celkem s DPH 51 183 Kč`).
   - **Rozchází se s textem:** text popisuje „seznam položek objednávky s částkami a stavovými pruhy (akce, roční členství)“ a skrývání prázdných řádků (promo kód); screenshot neobsahuje žádný pruh `akce` ani `roční členství`, žádný řádek promo kódu ani formulářová pole – ukazuje varianty `Nabídka na míru` a `Sleva na objednávku` se slevami v červené. Částečně se překrývá s obrázkem stránky `Souhrn - Nabídka na míru` (stejná horní karta, ale jiný screenshot – tam je navíc celý formulář).

## Rozpory a otevřené otázky
- **Hlavní rozpor:** text o skrývání prázdných řádků a pruzích „akce, roční členství“ vs. screenshot variant `Nabídka na míru` / `Sleva na objednávku`.
- Chybí screenshot stavu, kde je řádek skrytý (např. prázdný promo kód) – pravidlo je jen v textu.
- Není vysvětleno, co přesně spouští pruh `Sleva na objednávku` (promo kód? akce? sleva pro vybrané subjekty?) a zda lze kombinovat `Nabídka na míru` a slevu.
- Není uvedeno, zda se sleva počítá z ceny bez DPH (ve screenshotu ano, řádky jsou bez DPH).
- Výraz `summary list` vs. `Souhrn` karta – terminologie.

## Poznámka pro krokovou vizualizaci
- `Nákup služeb → Komponenta Souhrn (základní varianta)`.
- `Souhrn → Varianta Nabídka na míru: pruh „Nabídka na míru“ → položka Nabídka na míru 49 999 Kč + podřádky (Členství PREMIUM, 60 000 AB, + 5 600 AB za kompenzaci) → Cena bez DPH / DPH 21 % / Celkem s DPH`.
- `Souhrn → Varianta Sleva na objednávku: pruh „Sleva na objednávku“ → položky s červenou slevou (−1 999 Kč, −2 699 Kč) → Cena bez DPH / DPH 21 % / Celkem s DPH`.
- `Změna objednávky → Přepočet řádků souhrnu (prázdné řádky skryté)`.

## Tooling potřeba v Atrium
- Variantní komponenta souhrnu s konfigurovatelným badgem/pruhem (`Nabídka na míru`, `Sleva na objednávku`) a pravidlem skrývání prázdných řádků.
- Řádky položek s podřádky složení a volitelnou červenou slevou; dopočet DPH 21 % a celkové ceny.
- Evidence rozporu mezi textem (akce/roční členství) a screenshotem (nabídka na míru/sleva) jako mockupová nejasnost.
