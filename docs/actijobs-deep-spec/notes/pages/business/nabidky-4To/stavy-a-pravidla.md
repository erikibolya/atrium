# Stavy a pravidla

- **ID:** `business/nabidky-4To/stavy-a-pravidla`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-a-pravidla
- **Důvěryhodnost:** střední (jasný text a tabulka, ale bez jediného obrázku; v rozporu s textem na stránce Stavy nabídky ohledně akcí a dostupnosti Inzerovat u Konceptu)

## Shrnutí
Stránka popisuje lištu akcí na stránce nabídky podle jejího stavu (Nová, Aktivní, Neaktivní, Koncept, Blokovaná) – tlačítka jsou prý v každém stavu stejná, mění se jen dostupnost a to, co se po stisknutí otevře. Doplňuje pravidla pro tlačítko Uložit (dirty-state), oddělené kontroly povinných položek před uložením, inzercí a zvýhodněním, chování u blokované nabídky a omezení u typu inzerce PLATINUM. Screenshoty nejsou – odkazuje na stránku Modální okna.

## Aktéři a oprávnění
- Přihlášený uživatel firmy na stránce nabídky (Business).
- Dostupnost akcí se řídí stavem nabídky; u blokované nabídky se po uložení pokračuje na odblokování (právo řešit blokaci / Odblokování nabídky).
- Omezení PLATINUM: akce Zvýhodnit nedostupná.

## Obrazovky a stavy
Stránka nemá screenshoty; popisuje lištu akcí na stránce nabídky pro stavy:

| Stav | Lišta akcí | Co se otevře |
|---|---|---|
| Nová | Náhled · Uložit · Inzerovat | Povinné položky před uložením i před inzercí, Uložit do konceptů, potvrzení Inzerovat, případně chyba ukládání (0x200B) |
| Aktivní | Náhled · Uložit · Zvýhodnit | Povinné položky před uložením i před zvýhodněním, Uložit změny a přechod na zvýhodnění inzerce |
| Neaktivní | Náhled · Uložit · Inzerovat | Povinné položky před uložením i před inzercí, Uložit změny, potvrzení Inzerovat |
| Koncept | Náhled · Uložit · Inzerovat | Povinné položky pro uložení konceptu (stačí název pozice) a pro inzerci, Uložit změny |
| Blokovaná | Náhled · Uložit · Odblokovat inzerci | Povinné položky, Uložit změny a pokračovat na odblokování → Odblokování nabídky |

Kontextové prvky (z textu): nad lištou u blokované nabídky je banner s důvodem blokace; po úspěšném uložení se zobrazí potvrzení „Změny byly uloženy“ s volbou „Přejít na výpis“; bez změny je tlačítko Uložit zašedlé s tooltipem/popiskem „Nebyla udělána žádná změna od posledního uložení uživatelem“.

## Uživatelský průběh (kroky)
1. Uživatel otevře nabídku ve stavu Nová → lišta akcí „Náhled · Uložit · Inzerovat“.
2. Klik na „Uložit“:
   - pokud chybí povinné položky → modál „Povinné položky“ (seznam pro uložení) → Ok;
   - pokud jde o novou nabídku → „Uložit do konceptů“ → potvrzení;
   - při selhání → „Chyba: (0x200B)“ s Opakovat.
3. Klik na „Inzerovat“ → pokud chybí povinné položky, modál „Povinné položky“ (seznam pro inzerci) → Ok; jinak potvrzení „Inzerovat“ („Opravdu si přejete přejít na výběr inzerce?“) → výběr inzerce.
4. Nabídka ve stavu Aktivní → lišta „Náhled · Uložit · Zvýhodnit“ → klik na „Zvýhodnit“ zkontroluje povinné položky před zvýhodněním a přejde na zvýhodnění inzerce; pokud je typ inzerce PLATINUM, je „Zvýhodnit“ nedostupné (maximální typ).
5. Nabídka ve stavu Neaktivní → lišta „Náhled · Uložit · Inzerovat“ → inzerce po kontrole povinných položek a potvrzení.
6. Nabídka ve stavu Koncept → lišta „Náhled · Uložit · Inzerovat“ → pro uložení konceptu stačí název pozice; pro inzerci kontrola povinných položek a uložení změn.
7. Nabídka ve stavu Blokovaná → nad lištou banner s důvodem blokace; lišta „Náhled · Uložit · Odblokovat inzerci“ → po uložení (s potvrzením „Uložit změny a pokračovat na odblokování“) → Odblokování nabídky.
8. Po úspěšném uložení v libovolném stavu → potvrzení „Změny byly uloženy“ s tlačítky Zavřít / Přejít na výpis.
9. Pokud uživatel neprovedl žádnou změnu → tlačítko Uložit je zašedlé s popiskem „Nebyla udělána žádná změna od posledního uložení uživatelem“.

## Formuláře, pole a tabulky
Tabulka výše (Stav | Lišta akcí | Co se otevře).
Tlačítka lišty: Náhled, Uložit, Inzerovat / Zvýhodnit / Odblokovat inzerci (podle stavu).
Stavové hlášky: „Změny byly uloženy“ (s Přejít na výpis), „Nebyla udělána žádná změna od posledního uložení uživatelem“ (disabled Uložit), banner s důvodem blokace nad lištou.

## Pravidla a validace
- Uložit je dostupné jen při změně. Bez změny je tlačítko zašedlé s popiskem „Nebyla udělána žádná změna od posledního uložení uživatelem“.
- Povinné položky se kontrolují před každou akcí zvlášť – jiný seznam chybí před uložením, před inzercí a před zvýhodněním.
- Po úspěšném uložení se zobrazí potvrzení „Změny byly uloženy“ s volbou Přejít na výpis.
- U blokované nabídky se nad lištou zobrazuje banner s důvodem blokace a po uložení se pokračuje na odblokování.
- U typu inzerce PLATINUM je Zvýhodnit nedostupné – nabídka už je na maximálním typu.
- Pro uložení konceptu stačí název pozice (poznámka v tabulce u stavu Koncept).

## Navigace a vazby
- Vyvolaná okna: `Modální okna` (Povinné položky před uložením/inzercí/zvýhodněním, Uložit do konceptů, Uložit změny, chyba 0x200B, Inzerovat, Uložit změny a pokračovat na odblokování).
- Cíle: `Odblokování nabídky`, `Možnosti podle stavu`, `Nová nabídka – stránka`, `Výpis nabídek` (Přejít na výpis), zvýhodnění inzerce.

## Data a entity
Nabídka: stav (Nová/Aktivní/Neaktivní/Koncept/Blokovaná), příznak dirty (změny od posledního uložení), seznamy chybějících povinných položek podle akce, typ inzerce (PLATINUM = max), důvod blokace, oprávnění odblokovat.

## Obrázky (co na nich skutečně je)
Stránka neobsahuje žádné obrázky (0 obrázků). Text výslovně říká, že tlačítka jsou v každém stavu stejná a popisuje je textem; samotná okna odkazuje na stránku `Modální okna`.

## Rozpory a otevřené otázky
- Rozpor se stránkou `Stavy nabídky`: ta uvádí pro Koncept „Akce: Náhled, Upravit, Kopírovat, Smazat; Inzerovat je nedostupné“, ale tato stránka má v tabulce pro Koncept lištu „Náhled · Uložit · Inzerovat“ s poznámkou „Povinné položky pro uložení konceptu (stačí název pozice) a pro inzerci“. Tedy zda lze z konceptu rovnou inzerovat, nebo je Inzerovat nedostupné.
- Stránka `Stavy nabídky` uvádí akce „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit / Inzerovat / Smazat / Odblokovat nabídku“; tato stránka mluví jen o liště „Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci“. Jde o dva různé modely (akce na kartě/výpisu vs lišta na stránce nabídky), ale nejsou explicitně provázané.
- Terminologie: „Odblokovat inzerci“ (zde) vs „Odblokovat nabídku“ (Stavy nabídky).
- Chybí stav „Nová“ na stránce Stavy nabídky (ta má jen 4 stavy); zde je Nová jako pátý řádek tabulky.
- Chybí konkrétní seznam povinných položek před zvýhodněním (jen odkaz na Modální okna, kde však modál pro zvýhodnění není vyfocený).
- Chybí vysvětlení, co je „přechod na zvýhodnění inzerce“ (zvýhodnění typu inzerce? VIP Plus?).
- Bez screenshotů nelze ověřit vizuální podobu lišty a banneru; odkaz na `Možnosti podle stavu` (stránka mimo batch).

## Poznámka pro kroková vizualizace
- `Nabídka – stav Nová` → lišta Náhled · Uložit · Inzerovat → klik Uložit → `Modál Povinné položky (uložení)` / `Uložit do konceptů` / `Chyba 0x200B`.
- `Nabídka – stav Nová` → klik Inzerovat → `Modál Povinné položky (inzerce)` → Ok / `Modál Inzerovat` → `Výběr inzerce`.
- `Nabídka – stav Aktivní` → lišta Náhled · Uložit · Zvýhodnit → klik Zvýhodnit → `Povinné položky před zvýhodněním` → `Zvýhodnění inzerce`; [typ PLATINUM] → Zvýhodnit disabled.
- `Nabídka – stav Neaktivní` → Náhled · Uložit · Inzerovat → inzerce.
- `Nabídka – stav Koncept` → Náhled · Uložit · Inzerovat → uložení konceptu (stačí název pozice) / inzerce.
- `Nabídka – stav Blokovaná` → banner s důvodem nahoře; lišta Náhled · Uložit · Odblokovat inzerci → `Modál Uložit změny a pokračovat na odblokování` → `Odblokování nabídky`.
- `Klik Uložit bez změn` → tlačítko disabled s popiskem „Nebyla udělána žádná změna od posledního uložení uživatelem“.
- `Úspěšné uložení` → `Modál Uložit změny (Změny byly uloženy)` → Zavřít / Přejít na výpis.

## Tooling potřeba v Atrium
- Komponenta lišty akcí řízená stavem nabídky a dirty-state (disabled + tooltip popisek).
- Oddělené validátory povinných polí podle akce (save / publish / boost) s výstupem seznamu chybějících položek.
- Stavový automat vč. Nová a vazba na modaly a blokaci (banner s důvodem nad lištou, odblokování).
- Pravidlo pro max typ inzerce (PLATINUM → skrýt/disable Zvýhodnit).
- Konfigurovatelný success feedback s volbou navigace (Zavřít / Přejít na výpis).
