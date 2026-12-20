# Nastavení profilu – aktivace, deaktivace, smazání

- **ID:** `business/muj-ucet-sUe/nastaveni-profilu-aktivace-deaktivace-smazani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-profilu-aktivace-deaktivace-smazani
- **Důvěryhodnost:** vysoká – text i všech 10 screenshotů (4 stavy okna Nastavení + potvrzovací a výsledkové modaly) jsou čitelné a konzistentní; otevřené jsou otázky k 4. stavu a k důsledkům smazání.

## Shrnutí
Akce dostupné přes ozubené kolečko v hlavičce detailu inzertního profilu. Okno `Nastavení` nabízí podle stavu profilu `Aktivovat` / `Deaktivovat` / `Smazat`, případně je daná položka zašedlá s oranžovou hláškou o nedostupnosti. Každá akce má potvrzovací modal (otázka + název profilu + `Zpět` / `Pokračovat`) a výsledkový modal se zelenou fajfkou a `Ok`.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) na detailu inzertního profilu.
- Dostupnost akcí se řídí stavem profilu: aktivní / neaktivní (schválený) / čeká na schválení / nelze aktivovat.
- U profilu čekajícího na schválení jsou Aktivace i Smazání nedostupné (nelze profil smazat ani aktivovat před schválením).

## Obrazovky a stavy
1. **Okno „Nastavení“ – aktivní profil** (obr. 1 `hQmimage.png`).
   - Bílý modal, hlavička „Nastavení“ vlevo, teal kruh s X vpravo; dvě řádky oddělené linkami s černými ikonami: napájecí ikona + `Deaktivovat`, koš + `Smazat`. Bez barevných akcentů.
2. **Okno „Nastavení“ – neaktivní (schválený) profil** (obr. 2 `jD3image.png`).
   - Řádky: napájecí ikona + `Aktivovat`, koš + `Smazat` (obě černé/dostupné).
3. **Okno „Nastavení“ – profil čeká na schválení** (obr. 3 `x2Cimage.png`).
   - Obě položky šedé (ikona i label): `Aktivovat` s oranžovou hláškou „Aktivace bude možná až po schválení profilu“; `Smazat` s oranžovou hláškou „Smazání bude možné až po schválení profilu“.
4. **Okno „Nastavení“ – neaktivní, aktivace nedostupná** (obr. 4 `vsXimage.png`).
   - `Aktivovat` šedé s oranžovou hláškou „Aktivace bude možná až po schválení profilu“; `Smazat` je černé/dostupné.
   - Otevřená otázka: který stav to přesně je (pravděpodobně neschválený profil); není popsáno, jak se profil do tohoto stavu dostane.
5. **Aktivace – potvrzení** (obr. 5 `jd5image.png`): modal „Aktivovat profil“, „Opravdu si přejete aktivovat tento profil ?“, `Amrest a.s.`, patička `Zpět` (bílý) / `Pokračovat` (teal).
6. **Aktivace – hotovo** (obr. 6 `qMAimage.png`): „Aktivovat profil“, zelená fajfka, „Tento profil byl úspěšně aktivován“, `Amrest a.s.`, `Ok`.
7. **Deaktivace – potvrzení** (obr. 7 `bV3image.png`): modal „Deaktivovat profil“, „Opravdu si přejete deaktivovat tento profil ?“, `Amrest a.s.`, `Zpět` / `Pokračovat`.
8. **Deaktivace – hotovo** (obr. 8 `QZLimage.png`): „Deaktivovat profil“, zelená fajfka, „Tento profil byl úspěšně deaktivován“, `Amrest a.s.`, `Ok`.
9. **Smazání – potvrzení** (obr. 9 `XIDimage.png`): modal „Smazání profilu“, „Opravdu si přejete smazat tento profil ?“, `Amrest a.s.`, `Zpět` / `Pokračovat` (teal – vizuálně stejné jako aktivace).
10. **Smazání – hotovo** (obr. 10 `cSyimage.png`): „Smazání profilu“, zelená fajfka, „Tento profil byl úspěšně smazán“, `Amrest a.s.`, `Ok`.

## Uživatelský průběh (kroky)
- **Vstup:** detail profilu → klik na ozubené kolečko v hlavičce → okno `Nastavení` s položkami podle stavu profilu.
- **Aktivace (neaktivní schválený profil):**
  1. `Nastavení` → klik `Aktivovat` → potvrzovací modal „Aktivovat profil“ („Opravdu si přejete aktivovat tento profil?“ + název profilu, `Zpět` / `Pokračovat`).
  2. `Pokračovat` → hlášení „Tento profil byl úspěšně aktivován“ + `Ok` → profil je aktivní.
  3. `Zpět` → návrat do okna Nastavení bez akce.
- **Deaktivace (aktivní profil):**
  1. `Nastavení` → klik `Deaktivovat` → potvrzovací modal „Deaktivovat profil“ („Opravdu si přejete deaktivovat tento profil?“ + název profilu).
  2. `Pokračovat` → hlášení „Tento profil byl úspěšně deaktivován“ + `Ok` → profil je neaktivní; dle poznámky deaktivace neukončuje nabídky – ty zůstávají, jen se pod profilem přestanou zobrazovat nové.
- **Smazání:**
  1. `Nastavení` → klik `Smazat` → potvrzovací modal „Smazání profilu“ („Opravdu si přejete smazat tento profil?“ + název profilu, `Zpět` / `Pokračovat`).
  2. `Pokračovat` → hlášení „Tento profil byl úspěšně smazán“ + `Ok` → profil smazán.
- **Blokované větve:** profil čeká na schválení → `Aktivovat` i `Smazat` neaktivní s oranžovými hláškami (klik nic neudělá). Profil v „aktivace nedostupná“ → `Aktivovat` neaktivní s hláškou, `Smazat` funguje.
- `X` v hlavičce kteréhokoli modalu = zavření.

## Formuláře, pole a tabulky
- Okno Nastavení: 2 řádky (ikona + label), případně pod nimi oranžová vysvětlující hláška.
- Potvrzovací modaly: název akce v hlavičce, otázka, název profilu, tlačítka `Zpět` / `Pokračovat`.
- Výsledkové modaly: zelená fajfka, text hlášení, název profilu, tlačítko `Ok`.

## Pravidla a validace
- Obsah okna Nastavení se řídí stavem profilu:
  - Aktivní → `Deaktivovat`, `Smazat`.
  - Neaktivní (schválený) → `Aktivovat`, `Smazat`.
  - Čeká na schválení → `Aktivovat` nedostupné („Aktivace bude možná až po schválení profilu“), `Smazat` nedostupné („Smazání bude možné až po schválení profilu“).
  - Nelze aktivovat → `Aktivovat` nedostupné („Aktivace bude možná až po schválení profilu“), `Smazat` dostupné.
- Deaktivace profilu neukončuje nabídky – zůstávají, jen se pod profilem přestanou zobrazovat nové.
- Hlášky výsledků: „Tento profil byl úspěšně aktivován“ / „Tento profil byl úspěšně deaktivován“ / „Tento profil byl úspěšně smazán“.

## Navigace a vazby
- Vstup: detail profilu → ozubené kolečko v hlavičce → `Nastavení`.
- Souvisí: `Možnosti a základní údaje – stavy`, `Stavy a pravidla`.
- Vazba na nabídky profilu (deaktivace je neukončuje; osud nabídek při smazání není definován).

## Data a entity
- Inzertní profil (název, stav: aktivní / neaktivní / čeká na schválení / blokovaná aktivace), nabídky profilu, uživatelský účet.

## Obrázky (co na nich skutečně je)
1. **Nastavení – aktivní profil** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/hQmimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/hQmimage.png – Nastavení: `Deaktivovat`, `Smazat`. Potvrzuje text.
2. **Nastavení – neaktivní profil** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/jD3image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/jD3image.png – Nastavení: `Aktivovat`, `Smazat`. Potvrzuje text.
3. **Nastavení – čeká na schválení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/x2Cimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/x2Cimage.png – šedé `Aktivovat` + „Aktivace bude možná až po schválení profilu“, šedé `Smazat` + „Smazání bude možné až po schválení profilu“. Potvrzuje text.
4. **Nastavení – neaktivní, aktivace nedostupná** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/vsXimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/vsXimage.png – šedé `Aktivovat` s oranžovou hláškou, `Smazat` černé. Potvrzuje text; stav není v textu blíže určen.
5. **Aktivovat profil – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/jd5image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/jd5image.png – „Aktivovat profil“, otázka, Amrest a.s., Zpět / Pokračovat. Potvrzuje text.
6. **Aktivovat profil – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/qMAimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/qMAimage.png – zelená fajfka, „Tento profil byl úspěšně aktivován“, Amrest a.s., Ok. Potvrzuje text.
7. **Deaktivovat profil – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/bV3image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/bV3image.png – „Deaktivovat profil“, otázka, Amrest a.s., Zpět / Pokračovat. Potvrzuje text.
8. **Deaktivovat profil – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/QZLimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/QZLimage.png – zelená fajfka, „Tento profil byl úspěšně deaktivován“, Amrest a.s., Ok. Potvrzuje text.
9. **Smazání profilu – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/XIDimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/XIDimage.png – „Smazání profilu“, otázka, Amrest a.s., Zpět / Pokračovat (teal). Potvrzuje text; rozpor: destruktivní akce má stejné zelené/teal tlačítko jako aktivace.
10. **Smazání profilu – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/cSyimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cSyimage.png – zelená fajfka, „Tento profil byl úspěšně smazán“, Amrest a.s., Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Není jasné, který stav zachycuje obrázek 4 (aktivace nedostupná, smazání dostupné) – pravděpodobně neschválený profil; chybí popis, jak se profil do tohoto stavu dostane a čím se liší od „čeká na schválení“.
- Potvrzení smazání je vizuálně stejné jako u aktivace (teal `Pokračovat`), přesto jde o nevratnou akci – doporučeno červené tlačítko a případně potvrzovací checkbox jako u ukončení nabídek.
- Není definováno, co se stane s nabídkami a odpověďmi navázanými na smazaný profil (soft delete vs tvrdé smazání).
- Text říká, že deaktivace neukončuje nabídky, jen se pod profilem přestanou zobrazovat nové – není jasné, zda stávající aktivní nabídky zůstanou veřejně viditelné.

## Poznámka pro krokovou vizualizaci
- Uzel `Detail profilu` → akce `Ozubené kolečko` → `Okno Nastavení` (větvení podle stavu profilu).
- Stav Aktivní: `Nastavení (Deaktivovat, Smazat)` → `Klik Deaktivovat` → `Modal Deaktivovat profil (potvrzení)` → `Pokračovat` → `Hotovo: úspěšně deaktivován (Ok)`; `Zpět` → `Nastavení`.
- Stav Neaktivní: `Nastavení (Aktivovat, Smazat)` → `Klik Aktivovat` → `Modal Aktivovat profil` → `Pokračovat` → `Hotovo: úspěšně aktivován (Ok)`.
- `Klik Smazat` → `Modal Smazání profilu` → `Pokračovat` → `Hotovo: úspěšně smazán (Ok)`.
- Stav Čeká na schválení: `Nastavení (Aktivovat disabled + hláška, Smazat disabled + hláška)` → slepá ulička (jen X).
- Stav Aktivace nedostupná: `Nastavení (Aktivovat disabled + hláška, Smazat enabled)` → `Smazat` větev.
- Hrana `X` z okna/modalu → `Detail profilu`.

## Tooling potřeba v Atrium
- Stavově řízené modální menu (položky enabled/disabled s oranžovou vysvětlující hláškou podle stavu entity), generický potvrzovací a výsledkový modal, destruktivní akce s odlišným vizuálem, stavový automat profilu (aktivní/neaktivní/čeká na schválení).
