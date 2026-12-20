# Název profilu – změna

- **ID:** `business/muj-ucet-sUe/nazev-profilu-zmena`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nazev-profilu-zmena
- **Důvěryhodnost:** střední – text popisuje tři varianty (A/B/C) a 12 screenshotů je doložených, ale obrázek 2 („Název – Dle firmy, vybráno“) ve skutečnosti zobrazuje jiný modal („Vybrat uchazeče“), mockup data jsou nekonzistentní a stránka sama přiznává otevřené otázky k rozlišení varianty B vs C.

## Shrnutí
Proces změny názvu inzertního profilu z detailu profilu přes `Možnosti → Název profilu`. Modal `Úprava názvu profilu` má dvě větve: `Dle firmy` (výběr z názvů firem na účtu, aplikace okamžitě bez schvalování) a `Vlastní` (ruční název – buď přímá úprava existujícího vlastního názvu, nebo nový název odesílaný ke schválení s odkazem a poznámkou k ověření). Vše končí potvrzovacím dialogem a výsledkovým hlášením s `Ok`.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) na detailu inzertního profilu.
- Smí měnit název profilu dle firem na účtu nebo vlastní název; vlastní nový název podléhá schválení (Schválení názvu inzertního profilu).
- Po odeslání vlastního názvu ke schválení nelze název upravovat až do ukončení schvalovacího procesu.
- Profil čekající na schválení má položky Firma/Název profilu uzamčené (viz `Možnosti a základní údaje – stavy`).

## Obrazovky a stavy
1. **Varianta A – Dle firmy, výchozí** (obr. 1 `GbKimage.png`, obr. 5 `HaSimage.png`).
   - Modal „Úprava názvu profilu“, vpravo teal kruh s bílým X. Label „Název profilu“ + tealová info ikona „i“.
   - Přepínač dvou záložek `Dle firmy` (aktivní, teal rámeček) / `Vlastní`.
   - Rámeček se dvěma radio řádky: `Amrest a.s.` (předvybráno) a `Amrest`.
   - Patička: `Zpět` (bílý), `Pokračovat` (bledě teal = neaktivní).
2. **Varianta A – Dle firmy, vybráno** (obr. 2 `s0Jimage.png` – POZOR: ve skutečnosti zobrazuje modal „Vybrat uchazeče“, nikoli tento krok; chybí důkaz o aktivním `Pokračovat` pro výběr jiné firmy).
3. **Varianta A – Potvrzení změny** (obr. 3 `zSmimage.png`).
   - Modal „Úprava názvu profilu“: „Opravdu si přejete upravit název u tohoto profilu ?“, `Amrest a.s.` → chevron → `Amrest`; tlačítka `Zpět`, `Upravit` (teal).
4. **Varianta A – Hotovo** (obr. 4 `kgUimage.png`).
   - Zelená fajfka, „Název tohoto profilu byl úspěšně změněn“, `Amrest a.s.` → `Amrest`, tlačítko `Ok`.
5. **Varianta B – Vlastní (existující název)** (obr. 6 `eWDimage.png`, obr. 7 `akBimage.png`, obr. 8 `oUVimage.png`).
   - Modal má nadpis „Úprava názvu“ (bez „profilu“), label „Název profilu“, přepínač `Dle firmy` / `Vlastní` (Vlastní aktivní), pole s hodnotou `Restaurace Amrest` a ikonou tužky (edit) vpravo. Tlačítka `Zpět`, `Pokračovat` (aktivní teal).
   - Potvrzení (obr. 7): „Opravdu si přejete upravit název u tohoto profilu ?“, `Amrest a.s.` → `Restaurace Amrest`, `Zpět` / `Upravit`.
   - Hotovo (obr. 8): „Název tohoto profilu byl úspěšně upraven“, `Amrest a.s.` → `Amrest`, `Ok`.
6. **Varianta C – Vlastní nový název (schvalování)** (obr. 9 `ME1image.png`, obr. 10 `1Qgimage.png`, obr. 11 `ciNimage.png`, obr. 12 `yVFimage.png`).
   - Obr. 9 je obsahově shodný s obr. 1/5 (výchozí stav Dle firmy, neaktivní Pokračovat).
   - Prázdný formulář (obr. 10): hlavička „Úprava názvu profilu“; šedý info box s ikonou „i“: nadpis **Ověření názvu**, text „Po kliknutí na tlačítko uložit bude vlastní název odeslán ke schválení. Název se schvaluje ve všední dny a trvá maximálně 24h“ + odkaz `Více info` (teal).
   - Label `Název profilu *` (povinné, tealová hvězdička) + info ikona; přepínač `Dle firmy` / `Vlastní`; textové pole s placeholdrem „např. komerční název, vaše značka atp.“.
   - Label `Odkaz k ověření` (nepovinné), pole placeholder „např. webové stránky“; vpravo pod polem odkaz `+ Přidat další` (teal s ikonou plus).
   - Label `Poznámka k ověření` (nepovinné), víceřádkové textarea.
   - Patička `Zpět`, `Pokračovat` (aktivní teal).
   - Vyplněno (obr. 11): Název profilu `Restaurace Amrest`, Odkaz k ověření `www.amrest.com`, Poznámka prázdná, `+ Přidat další`.
   - Odesláno (obr. 12): zelená fajfka, „Vlastní název tohoto profilu byl odeslán ke schválení.“, `Amrest a.s.`, `Restaurace Amrest`, upozornění „Název bude možné upravit až po ukončení schvalovacího procesu“, tlačítko `Ok`.

## Uživatelský průběh (kroky)
- **Varianta A (Dle firmy):**
  1. Detail profilu → `Možnosti` → `Název profilu` → modal `Úprava názvu profilu`, záložka `Dle firmy`, předvybraný stávající název, `Pokračovat` neaktivní.
  2. Výběr jiného názvu ze seznamu → `Pokračovat` se aktivuje.
  3. Klik `Pokračovat` → potvrzovací modal „Opravdu si přejete upravit název u tohoto profilu?“ s původní→novou hodnotou (`Zpět` / `Upravit`).
  4. Klik `Upravit` → změna se aplikuje okamžitě bez schvalování → hlášení „Název tohoto profilu byl úspěšně změněn“ + `Ok`.
- **Varianta B (Vlastní, existující název):**
  1. Přepnutí na záložku `Vlastní` → zobrazí se pole s aktuálním vlastním názvem `Restaurace Amrest`.
  2. Úprava názvu (tužka) → `Pokračovat` aktivní.
  3. Klik `Pokračovat` → potvrzení „Opravdu si přejete upravit název u tohoto profilu?“ `Amrest a.s.` → `Restaurace Amrest` (`Zpět` / `Upravit`).
  4. Klik `Upravit` → hlášení „Název tohoto profilu byl úspěšně upraven“ + `Ok`.
- **Varianta C (Vlastní, nový název):**
  1. `Možnosti` → `Název profilu` → přepnutí na `Vlastní` → prázdný formulář s info boxem Ověření názvu.
  2. Vyplnění povinného `Název profilu` (volitelně `Odkaz k ověření` + `+ Přidat další`, `Poznámka k ověření`).
  3. Klik `Pokračovat` → (dle textu se název i odkaz ukládají k tiketu) → hlášení „Vlastní název tohoto profilu byl odeslán ke schválení.“ + upozornění o nemožnosti úpravy do konce schvalování + `Ok`.
  4. Následně vzniká událost `Schválení názvu inzertního profilu` (detail události viz jiná stránka).
- Větev `Zpět` vrací vždy na předchozí krok; `X` zavírá modal.

## Formuláře, pole a tabulky
- Přepínač záložek `Dle firmy` / `Vlastní`.
- `Dle firmy`: radio seznam názvů firem na účtu (v mockupu `Amrest a.s.` a `Amrest`).
- `Vlastní`: `Název profilu *` (povinné, text, placeholder „např. komerční název, vaše značka atp.“), `Odkaz k ověření` (nepovinné URL, placeholder „např. webové stránky“, `+ Přidat další` pro více odkazů), `Poznámka k ověření` (nepovinné víceřádkové pole).
- Tlačítka: `Zpět`, `Pokračovat`, `Upravit`, `Ok`; odkaz `Více info`.

## Pravidla a validace
- `Pokračovat` neaktivní, dokud je vybraný stávající název (varianta A).
- Změna v režimu `Dle firmy` se aplikuje okamžitě, bez schvalování.
- Vlastní nový název se odesílá ke schválení; doba schvalování dle UI „maximálně 24h“ (ve všední dny), dle poznámky k rozhodnutí má být 48 h – rozpor.
- Po odeslání ke schválení nelze název upravit až do ukončení schvalovacího procesu.
- Povinný je pouze název; odkaz a poznámka jsou nepovinné a ukládají se k tiketu, aby je ověřovatel viděl.
- Hlášky: „Název tohoto profilu byl úspěšně změněn“ (A), „Název tohoto profilu byl úspěšně upraven“ (B), „Vlastní název tohoto profilu byl odeslán ke schválení.“ (C).

## Navigace a vazby
- Vstup: detail profilu → `Možnosti` → `Název profilu`.
- Souvisí: `Firma – změna`, `Další údaje – úprava`, `Stavy a pravidla`, událost `Schválení názvu inzertního profilu`, stránky o schvalování loga/fakturace/apod.
- `Více info` v info boxu Ověření názvu (cíl není v textu specifikován).

## Data a entity
- Inzertní profil (název, režim Dle firmy/Vlastní, vlastní název, stav schvalování), firma/název firmy na účtu, tiket/žádost o schválení názvu (název, odkazy k ověření, poznámka, stav).

## Obrázky (co na nich skutečně je)
1. **Název – Dle firmy, výchozí** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/GbKimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/GbKimage.png – modal „Úprava názvu profilu“, Dle firmy aktivní, radio Amrest a.s. (selected) / Amrest, Zpět + neaktivní Pokračovat. Potvrzuje krok 1 varianty A.
2. **Název – Dle firmy, vybráno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/s0Jimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/s0Jimage.png – **NEPOTVRZUJE text**: zobrazuje modal „Vybrat uchazeče“ s textem „Tento uchazeč byl přesunut do sekce "Vybraní"“, jméno „Lenka Malá“, tlačítka `Zpět na výpis` / `Přejít na výpis`. Zjevně chybný/vložený screenshot z jiné části aplikace.
3. **Název – potvrzení změny** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/zSmimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/zSmimage.png – potvrzení „Opravdu si přejete upravit název u tohoto profilu ?“, Amrest a.s. → Amrest, Zpět / Upravit. Potvrzuje krok 3 varianty A.
4. **Název – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/kgUimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/kgUimage.png – zelená fajfka, „Název tohoto profilu byl úspěšně změněn“, Amrest a.s. → Amrest, Ok. Potvrzuje krok 4 varianty A.
5. **Název – přepínač** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/HaSimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HaSimage.png – duplikát obr. 1 (výchozí Dle firmy, neaktivní Pokračovat). Potvrzuje vzhled přepínače.
6. **Název – vlastní pole** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/eWDimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/eWDimage.png – modal „Úprava názvu“, Vlastní aktivní, pole `Restaurace Amrest` s ikonou tužky, Zpět / Pokračovat aktivní. Potvrzuje krok 1–2 varianty B; rozchází se v nadpisu (bez „profilu“).
7. **Název – potvrzení vlastního** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/akBimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/akBimage.png – potvrzení Amrest a.s. → Restaurace Amrest, Zpět / Upravit. Potvrzuje krok 3 varianty B.
8. **Název – vlastní hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/oUVimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/oUVimage.png – „Název tohoto profilu byl úspěšně upraven“, Amrest a.s. → Amrest, Ok. Potvrzuje krok 4 varianty B; rozchází se s obr. 7 v novém názvu (Restaurace Amrest vs Amrest).
9. **Název – tvorba, výchozí** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ME1image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ME1image.png – duplikát obr. 1/5 (výchozí Dle firmy). Nepotvrzuje samostatně variantu C, jen otevírací stav.
10. **Název – prázdný formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/1Qgimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1Qgimage.png – info box „Ověření názvu“ („…maximálně 24h Více info“), pole Název profilu * (placeholder), Odkaz k ověření (placeholder, + Přidat další), Poznámka k ověření (textarea), Zpět / Pokračovat. Potvrzuje krok 1–2 varianty C.
11. **Název – vyplněno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ciNimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ciNimage.png – vyplněno `Restaurace Amrest`, `www.amrest.com`, prázdná poznámka. Potvrzuje krok 2 varianty C.
12. **Název – odesláno ke schválení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/yVFimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yVFimage.png – „Vlastní název tohoto profilu byl odeslán ke schválení.“, Amrest a.s., Restaurace Amrest, „Název bude možné upravit až po ukončení schvalovacího procesu“, Ok. Potvrzuje krok 4 varianty C.

## Rozpory a otevřené otázky
- **Obrázek 2 je chybný** – místo kroku „Dle firmy, vybráno“ ukazuje „Vybrat uchazeče / Tento uchazeč byl přesunut do sekce "Vybraní" / Lenka Malá“; chybí tak důkaz o aktivním tlačítku `Pokračovat` po výběru jiného názvu.
- Kdy nastane varianta B (přímá úprava existujícího vlastního názvu) a kdy varianta C (odeslání nového vlastního názvu ke schválení)? Z obrazovek není jednoznačné – obojí je režim `Vlastní`.
- Má se i u varianty B zobrazit informační box o schvalování? (obr. 6 ho nemá).
- Potvrdit, že změna v režimu `Dle firmy` neprochází schvalováním.
- Text info boxu uvádí „maximálně 24h“, podle rozhodnutí má být 48 h – sjednotit UI i dokumentaci.
- Nekonzistence mockup dat: potvrzení B ukazuje nový název `Restaurace Amrest`, výsledek B `Amrest`; nadpis modalu jednou `Úprava názvu profilu`, podruhé `Úprava názvu`; seznam firem obsahuje `Amrest a.s.` i `Amrest` (nejasné, zda jde o název firmy vs vlastní název profilu).
- Text info boxu mluví o tlačítku „uložit“, ale UI má tlačítko `Pokračovat`.
- Obr. 9 je duplicitní k výchozímu stavu varianty A – není z něj zřejmé, čím se liší „tvorba“ od „úpravy“.

## Poznámka pro krokovou vizualizaci
- Uzel `Možnosti → Název profilu` → `Modal Úprava názvu profilu (Dle firmy, Pokračovat disabled)`.
- Větev A: `Vybrat jiný název` → `Pokračovat enabled` → `Potvrzení (původní → nový)` → `Upravit` → `Hotovo: Název tohoto profilu byl úspěšně změněn (Ok)`.
- Větev B: `Přepnout na Vlastní` → `Pole s aktuálním názvem (tužka)` → `Upravit název` → `Pokračovat` → `Potvrzení` → `Upravit` → `Hotovo: úspěšně upraven (Ok)`.
- Větev C: `Přepnout na Vlastní (prázdný formulář, info Ověření názvu)` → `Vyplnit název (+ odkaz + poznámka, + Přidat další)` → `Pokračovat` → `Hotovo: odeslán ke schválení + Nelze upravit do konce schvalování (Ok)` → `Událost Schválení názvu inzertního profilu`.
- Společné hrany: `Zpět` o krok zpět, `X` zavřít modal.

## Tooling potřeba v Atrium
- Podpora modalu se záložkami (Dle firmy / Vlastní) přepínajícími obsah, radio seznamu vs formuláře s povinností (`*`), info boxu s odkazem, dynamického přidávání odkazů (`+ Přidat další`), a větvení podle režimu/typu změny.
- Zobrazení stavu "čeká na schválení" a vazby na událost schvalovacího tiketu.
