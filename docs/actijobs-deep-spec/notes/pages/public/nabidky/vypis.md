# Výpis

- **ID:** `public/nabidky/vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/vypis
- **Důvěryhodnost:** vysoká — 15 screenshotů pokrývá většinu stavů (nepřihlášený/přihlášený, karty, řazení, prázdné stavy, ActiAgent ve výpisu, modaly ActiAgenti); text je stručný a u tří položek se s obrázky rozchází (viz Rozpory).

## Shrnutí
Výpis a výsledky vyhledávání nabídek práce na veřejném webu ActiJobs. Po kliknutí na nabídku se ve fullscreen modálním okně zobrazí detail nabídky; ten musí fungovat i na samostatné stránce kvůli sdílení odkazů. Stránka řeší stav nepřihlášeného a přihlášeného uživatele, karty nabídek, řazení (relevance, mzda, vzdálenost, podle agenta), prázdné stavy, vybrané parametry hledání a napojení na ActiAgenta (ukládání hledání, notifikace, modaly ActiAgenti).

## Aktéři a oprávnění
- **Nepřihlášený uživatel:** vidí karty nabídek, filtry/parametry a řazení; hvězdička u nabídky ho vyzývá k přihlášení; v headeru tlačítka „Přihlášení“ a „Pro firmy“ + hamburger; nemá odkaz na ActiAgenty ani tlačítko „Uložit hledání“.
- **Přihlášený uchazeč** (na screenshotech „frantisek.novak“, zvonek s badge 10/24/64, hamburger): navíc odkaz „Zobrazit ActiAgenty“ / „Zobrazit ActiAgenty >“, aktivní ukládání nabídek hvězdičkou, tlačítko „Uložit hledání“ (popř. stav „✓ Actiagent“ / „✉ Actiagent“), modaly „ActiAgenti“, personalizovaná hlavička hledání.
- Firmy/admin nemají na této stránce vlastní roli (jen odkaz „Pro firmy“ ve footeru/headeru).

## Obrazovky a stavy
### Sdílený layout (doloženo obr. 3, 5, 6, 7, 8, 9, 10, 11)
- **Header:** vlevo logo ActiJobs (kruhová ikona + teal text „ActiJobs“). Vpravo:
  - nepřihlášený (obr. 3): teal tlačítko „Přihlášení“ s ikonou vstupu, bílé outlined tlačítko „Pro firmy“ s ikonou, čtvercové outlined tlačítko s hamburger menu;
  - přihlášený (obr. 5–10, 15): zvonek s maroon badge počtem (10 / 24 / 64), hamburger, pilulka s ikonou osoby a jménem „frantisek.novak“.
- **Breadcrumb:** domeček „- Nabídky“ (na světlém pásu, oddělené linkou).
- **Hlavička hledání (světlý pás):**
  - jednoduchá varianta (obr. 1–3): centrovaný nadpis „Všechny nabídky práce“ + teal tlačítko „Upravit hledání“ s ikonou filtrů; přihlášený navíc odkaz „Zobrazit ActiAgenty >“ (obr. 2).
  - rozšířená varianta (agent/uložené hledání, obr. 5–11): tučný název profesí (např. „Asistentka, Recepční, Administrativní pracovník, Referent“), pod ním šedý řádek parametrů (např. „Jihlava + 25km, Velké mezíříčí + 25km, s možností práce doma, Od 25 000Kč, Plný úvazek, Pracovní smlouva,řčo“), dvojice tlačítek vlevo bílé outlined s pin ikonou „Uložit hledání“ (nebo stav „✓ Actiagent“ / „✉ Actiagent“) a vpravo teal „Upravit hledání“; pod tím šedý hint s ikonou žárovky „Zde si uložite hledání jako agenta a zapnete upozornění na email“ (u uloženého agenta „Toto hledání je uloženo jako agent. Je zapnuto upozornění na email.“); odkaz „Zobrazit ActiAgenty >“.
- **Meta řádek výpisu:** vlevo počet nabídek („35 697 nabídek“, „357 nabídek“, „3 nabídky“), vpravo outlined select řazení s ikonou („Relevance“ / „Podle relevance“ / „Podle mzdy“ / „Podle vzdálenosti“ / „podle agenta“).
- **Karta nabídky (bílý řádek, oddělený linkou):**
  - vlevo teal tučný název pozice (např. „Asistentka Ředitelky“, „Řidič nákladního vozu“);
  - řádky s ikonami: lokalita (pin) nebo „Online/Z domova“ (glóbus); nepovinně „Vyžaduje cestování: …“ (ikona osoby); firma (budova); mzda (bankovka) ve tvaru „35 000 - 45 000 Kč / měsíc“, „od 25 000 Kč / měsíc“, „160 Kč / hodina“;
  - vpravo: logo firmy (pokud je), štítky „tip“ (světle modrá) a „Horká nabídka“ (maroon/růžová s plamínkem), šedý štítek času „Přidáno dnes“ / „Přidáno včera“ / „Přidáno 14.01.2024“ / „13.01.2024“, outlined hvězda (plná teal = uloženo).
- **Vložený pruh zaměstnavatelů (jen obr. 3):** „Zaměstnavatelé kteří hledají - Asistentka“ + řada 5 log (invia 120 nabídek, mng 14 nabídek, Česká pošta 5 nabídek, ICZ 256 nabídek, PROFINIT 3 nabídky).
- **Stránkování:** „< 1 / 892 >“ nebo „< 1 / 9 >“, aktivní tlačítko teal.
- **Fanoušek:** modrá FB ikona + „Stan se naším fanouškem“.
- **Footer:** teal pilulka „Pro firmy“, odkazy „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“ + logo ActiUnit.

### Stav 1 — Nepřihlášený uživatel (obr. 1, 2, 3)
- Obr. 1 (výřez): „Všechny nabídky práce“ + jen „Upravit hledání“.
- Obr. 2 (výřez, přihlášený): stejné + odkaz „Zobrazit ActiAgenty >“ (text to nazývá „odkaz na ActiAgenta“).
- Obr. 3 (celá stránka): header „Přihlášení“ / „Pro firmy“ / hamburger, „Všechny nabídky práce“, „Upravit hledání“, „35 697 nabídek“, řazení „Relevance“, karty, pruh zaměstnavatelů, stránkování 1/892, footer. Hvězdička u nabídky vyzývá k přihlášení (text); na obr. 3 je u 2. karty hvězda vyplněná teal – viz Rozpory.

### Stav 2 — Přihlášený uživatel (text + obr. 5–10, 12–15)
- Navíc odkaz na ActiAgenty a aktivní ukládání nabídek hvězdičkou (text); v headeru zvonek s počtem notifikací a uživatelské jméno.

### Stav 3 — Karty nabídek / varianty (obr. 3, 4)
- Obr. 4: samostatný výřez tlačítka „Uložit hledání“ (bílé, outlined, teal text, pin ikona) – varianta pro přihlášeného uživatele s neuloženým hledáním. Text u tohoto obrázku mluví o „další variantě výpisu s filtry nahoře a stránkováním“ (na obr. 4 není).

### Stav 4 — Řazení podle mzdy (obr. 5)
- Přihlášený, zvonek 64; hlavička s „Uložit hledání“ + „Upravit hledání“ + hint + „Zobrazit ActiAgenty >“; „357 nabídek“; select „Podle mzdy“; karty sestupně podle mzdy (Administrativní pracovník 46 000 Kč / měsíc → … → Online asistentka 28 000 Kč / měsíc / Asistentka od 25 000 Kč / měsíc); stránkování 1/9.

### Stav 5 — Řazení podle vzdálenosti (obr. 6)
- Přihlášený, zvonek 24; select „Podle vzdálenosti“; „357 nabídek“; u lokality se zobrazuje vzdálenost „(+ 7 km)“, „(+ 9 km)“, „(+ 14 km)“; první jsou „Online/Z domova“ nabídky, dále nejbližší lokality (Pečky, Kouřim, Kolín, Český Brod); stránkování 1/9.

### Stav 6 — Řazení podle agenta, agent MÁ nové nabídky (obr. 7)
- Přihlášený, zvonek 64; hlavička s outlined tlačítkem „✉ Actiagent“ (obálka, teal rámeček) a textem „Toto hledání je uloženo jako agent. Je zapnuto upozornění na email.“; „Zobrazit ActiAgenty >“; „357 nabídek“; select „podle agenta“.
- První sekce: header s ikonou zvonku **„Nové nabídky“** a maroon badge **„165“**; 6 karet (Asistentka Ředitelky, Řidič nákladního vozu, Kurýr pro rozvoz jídla, Řidič vozu skupiny C, Šéfkuchař, Vkládání dat PC).
- Druhá sekce: divider s ikonou hodin **„Starší nabídky“**; karty (Asistentka Ředitelky, Řidič nákladního vozu, Kurýr pro rozvoz jídla).
- Třetí sekce: divider **„Další nabídky v okolí“**; karty Sekretářka (Pečky + 7 km), Sekretářka (Kouřim + 9 km), Řidič skupiny C (Kolín + 14 km).
- Dole outlined tlačítko s ikonou „Načíst další nabídky v okolí“.

### Stav 7 — Řazení podle agenta, agent BEZ nových nabídek (obr. 8)
- Stejná hlavička („✉ Actiagent“ + „Toto hledání je uloženo jako agent. Je zapnuto upozornění na email.“), select „podle agenta“, „357 nabídek“.
- Chybí sekce „Nové nabídky“ i badge 165 – rovnou karty (6 + 3 opakované), divider „Další nabídky v okolí“, 3 karty okolí, tlačítko „Načíst další nabídky v okolí“.

### Stav 8 — Prázdný stav „Žádné nabídky v okolí“ (obr. 9)
- Přihlášený, zvonek 24; hlavička „Uložit hledání“ / „Upravit hledání“ + hint + „Zobrazit ActiAgenty >“.
- Text: **„Podle vašich filtrů jsme nenalezli žádnou nabídku“**, pod ním šedě „Uložte si hledání jako ActiAgenta a mi vám dáme vědět až se zde nabídka objeví“.
- Velká karta s ikonou agenta (detektiv): tučně „Uložit hledání jako ActiAgenta“, pod tím šedě shrnutí parametrů „Asistentka, Od 25 000Kč, Jihlava + 25km, Plný úvazek“ a chevron „>“ vpravo.
- Divider „Nabídky v okolí“ + 6 karet okolí (Sekretářka Pečky + 7 km, Sekretářka Kouřim + 9 km, Řidič skupiny C Kolín + 14 km, Administrativní pracovník Český Brod + 14 km, Asistentka Český Brod + 14 km, Obchodní zástupce – Vyžaduje cestování: Kolín) + tlačítko „Načíst další nabídky v okolí“.

### Stav 9 — Málo nabídek „Málo nabídek v okolí“ (obr. 10)
- Přihlášený, zvonek 64; hlavička „Uložit hledání“ / „Upravit hledání“ + hint + „Zobrazit ActiAgenty >“.
- „3 nabídky“, řazení „Podle relevance“; 3 karty (Asistentka Online/Z domova 30 000; Online asistentka Online/Z domova 28 000 – 13.01.2024; Referentka odboru Pláňany 35 000 – Přidáno včera).
- Divider „Další nabídky v okolí“ + 6 karet okolí + tlačítko „Načíst další nabídky v okolí“.

### Stav 10 — Vybrané parametry (obr. 11)
- Výřez hlavičky hledání: název profesí „Asistentka, Recepční, Administrativní pracovník, Referent“ + řádek parametrů „Jihlava + 25km, Velké mezíříčí + 25km, s možností práce doma, Od 25 000Kč, Plný úvazek, Pracovní smlouva,řčo“ + tlačítka „Uložit hledání“ / „Upravit hledání“ + hint + „Zobrazit ActiAgenty >“. Text tvrdí přehled aktivních filtrů s možností jednotlivé parametry odebrat – na obrázku žádné samostatné odebratelné štítky nejsou (jen textový souhrn).

### Stav 11 — ActiAgent ve výpisu (obr. 12–15)
- **Uložený agent bez notifikace (obr. 12):** bílé outlined tlačítko s teal fajfkou „✓ Actiagent“.
- **Agent s upozorněním na e-mail (obr. 13):** bílé tlačítko s teal rámečkem, ikonou obálky „✉ Actiagent“.
- **Přihlášený uživatel bez agenta (obr. 14):** modal „ActiAgenti“ – X vpravo nahoře, šedá silueta detektiva, tučně „Momentálně nemáte žádného ActiAgenta“, popis: „Agenta si uložíte na stránce "Nabídky" po úpravě hledání kliknutím na tlačítko "Uložit hledání" nebo si ho přidáte ve svém účtu na stránce "ActiAgenti"“; dole teal tlačítko s lupou „Hledat práci“.
- **Přihlášený uživatel s alespoň jedním agentem (obr. 15):** modal „ActiAgenti“ + šedý podtitul „Vaše uložená hledání“, X vpravo nahoře; řádky agentů:
  1. „Kuchař, Číšník, Gastronomie a pohostinství“ – parametry „Praha, Od 30 000 Kč, Plný úvazek, Pracovní smlouva, Středoškolské, Student, Angličtina (C2 - Expert), Přímý zaměstnavatel“; badge maroon „5 nových“ + světle teal čtvercová badge s obálkou;
  2. „Asistentka“ – „Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek“; badge světle teal „67 nabídek“;
  3. „Všechny profese“ – „Jihlava + 10 Km, Od 25 000 Kč, Plný úvazek“; šedá badge „0 nabídek“;
  - patička: teal odkaz „Přejít na stránku ActiAgenti“ s chevronem „>“.

## Uživatelský průběh (kroky)
1. Uživatel přistane na výpisu → vidí breadcrumb „- Nabídky“, hlavičku hledání, počet nabídek, select řazení a karty nabídek.
2. **Nepřihlášený** klikne na hvězdičku u karty → systém vyzve k přihlášení (text). **Přihlášený** klikne na hvězdičku → uloží/odstraní nabídku (plná teal hvězda).
3. Klik na kartu nabídky → otevře se **fullscreen modální Detail nabídky**; URL lze sdílet na samostatné stránce (viz Detail – na stránce).
4. Klik **„Upravit hledání“** → editace filtrů hledání → návrat na přepočítaný výpis.
5. Klik **„Uložit hledání“** (přihlášený, neuložené hledání) → uložení hledání jako ActiAgent (modal nastavení ActiAgenta, viz „Modální okno uloženého agenta“).
6. Změna **selectu řazení** → přeřadí výpis: „Podle relevance“ / „Podle mzdy“ / „Podle vzdálenosti“ / „podle agenta“ (u uloženého agenta).
7. **Agent s novými nabídkami:** systém rozdělí karty do sekcí „Nové nabídky“ (badge počet) / „Starší nabídky“, dole „Další nabídky v okolí“ + „Načíst další nabídky v okolí“. **Agent bez nových:** sekce „Nové nabídky“ chybí.
8. **Žádné nabídky:** zobrazí se „Podle vašich filtrů jsme nenalezli žádnou nabídku“ + CTA karta „Uložit hledání jako ActiAgenta“ (klik → uložení agenta) a sekce „Nabídky v okolí“; tlačítko „Načíst další nabídky v okolí“ načte další karty.
9. **Málo nabídek:** zobrazí se 3 nabídky + divider „Další nabídky v okolí“ + karty okolí + „Načíst další nabídky v okolí“.
10. Klik na **„Actiagent“** / **„Zobrazit ActiAgenty >“** → modální okno „ActiAgenti“: bez agenta empty stav s CTA „Hledat práci“; s agenty seznam uložených hledání s badge (počty nových/nabídek) a odkazem „Přejít na stránku ActiAgenti >“.
11. Stránkování „< 1 / 892 >“ / „< 1 / 9 >“ → předchozí/další strana výpisu.
12. Zavření modalu křížkem ×.

## Formuláře, pole a tabulky
- **Select řazení:** „Relevance“, „Podle relevance“, „Podle mzdy“, „Podle vzdálenosti“, „podle agenta“.
- **Tlačítka/odkazy:** „Upravit hledání“, „Uložit hledání“ (s pin ikonou), „✓ Actiagent“, „✉ Actiagent“, „Zobrazit ActiAgenty >“, „Načíst další nabídky v okolí“, stránkování „< / >“, hvězdička u karty, karta nabídky (klik), „Hledat práci“, „Přejít na stránku ActiAgenti“.
- **Karta nabídky – datové položky:** název pozice, lokalita / Online-Z domova, „Vyžaduje cestování: …“, firma, mzda (rozsah / „od“ / hodinová sazba + jednotka), logo, štítky „tip“ / „Horká nabídka“, čas „Přidáno dnes/včera/datum“, hvězda.
- **ActiAgenti modal – řádek agenta:** název (profese), parametry, badge stavu („N nových“ / „N nabídek“ / „0 nabídek“), případně badge obálky (notifikace).

## Pravidla a validace
- Klik na nabídku → fullscreen modální detail; detail musí fungovat i na samostatné stránce kvůli sdílení odkazů.
- Hvězdička: nepřihlášený → výzva k přihlášení; přihlášený → aktivní ukládání nabídek.
- Řazení „podle agenta“ se váže na uloženého agenta (stav „✉ Actiagent“ / „Toto hledání je uloženo jako agent. Je zapnuto upozornění na email.“).
- Notifikace: zvonek s počtem (10 / 24 / 64); u agenta s novými nabídkami sekce „Nové nabídky“ s badge počtem (165).
- „Nezasílat“/notifikace se projeví na tlačítku „Actiagent“ (obálka vs fajfka) a v modalu ActiAgenti (badge obálky u agenta).
- Stránkování: „1 / 892“ při 35 697 nabídkách, „1 / 9“ při 357 nabídkách.
- Vzdálenostní řazení přidává k lokalitě „(+ N km)“.
- Prázdný stav vs málo nabídek: při 0 → CTA na uložení ActiAgenta + nabídky v okolí; při 3 → běžný výpis + „Další nabídky v okolí“.

## Navigace a vazby
- **Detail – v modálním okně** (`/books/nabidky/page/detail-v-modalnim-okne`) – klik na kartu.
- **Stavy tlačítek v hledání** (`/books/hledani/page/stavy-tlacitek-v-patce-okna`).
- **Detail – na stránce**, **Modální okno – Možnosti / Sdílení nabídky / Nahlásit nabídku / Telefoní kontakt**.
- **Uložit hledání – nepřihlášený / přihlášený**, **Modální okno uloženého agenta**, **Seznam ActiAgentů** (účet), **Vyplněné + uložený agent**.
- „Upravit hledání“ → filtr hledání; „Pro firmy“ → firemní část; footer odkazy (Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt, Přihlášení, Registrace).

## Data a entity
- **Nabídka:** název pozice, lokalita / Online-Z domova, požadavek cestování, firma, logo, mzda (rozsah/od/hodina + jednotka), štítky „tip“/„Horká nabídka“, datum přidání, oblíbenost (hvězda).
- **Vyhledávání/hledání:** název profesí, parametry (lokalita + vzdálenost, mzda od, úvazek, smluvní vztah, práce z domova…), řazení, stránka.
- **ActiAgent:** uložené hledání (název, parametry), stav notifikace, počet nových / počet nabídek; seznam agentů.
- **Zaměstnavatel** (pruh „Zaměstnavatelé kteří hledají“), **Uchazeč** (přihlášený, uložené nabídky), **Notifikace** (zvonek).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Výpis – nepřihlášený“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/2YRimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/2YRimage.png
  - Pouze výřez: breadcrumb „- Nabídky“, „Všechny nabídky práce“, teal „Upravit hledání“. Žádné karty, filtry, řazení, hvězdička (text tvrdí opak – výřez).
- **Obrázek 2 — „Výpis – přihlášený“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Zysimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Zysimage.png
  - Výřez: stejné + odkaz „Zobrazit ActiAgenty >“ pod tlačítkem. Potvrzuje odkaz na ActiAgenty u přihlášeného.
- **Obrázek 3 — „Výpis – default“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/3763bd8b4e45853d433e0baa-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/3763bd8b4e45853d433e0baa-crop.png
  - Celá stránka nepřihlášeného: header „Přihlášení“/„Pro firmy“/hamburger, „Všechny nabídky práce“, „Upravit hledání“, „35 697 nabídek“, „Relevance“, 8 karet, pruh „Zaměstnavatelé kteří hledají - Asistentka“ (invia 120, mng 14, Česká pošta 5, ICZ 256, PROFINIT 3), stránkování 1/892, FB řádek, footer. **Nedůslednost:** 2. karta „Řidič nákladního vozu“ má vyplněnou teal hvězdu i když je uživatel nepřihlášený.
- **Obrázek 4 — „Výpis – varianta karet“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/PmMimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/PmMimage.png
  - Pouze tlačítko „Uložit hledání“ (bílé, outlined, pin ikona, teal text). **Rozchází se** s textem u obrázku („další varianta výpisu s filtry nahoře a stránkováním“).
- **Obrázek 5 — „Řazení podle mzdy“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/cc58d4b8aafafffff88d477a-crop-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/cc58d4b8aafafffff88d477a-crop-v2.png
  - Přihlášený (zvonek 64), hlavička „Asistentka, Recepční, Administrativní pracovník, Referent“ + parametry „Od 25 000Kč, Jihlava + 25km, Velké mezíříčí + 25km, Od 25 000 Kč, Plný úvazek, Pracovní smlouva,řčo“, „Uložit hledání“ + „Upravit hledání“, hint, „Zobrazit ActiAgenty >“; „357 nabídek“, select „Podle mzdy“; 9 karet od 46 000 Kč po 25 000 Kč; 1/9. Potvrzuje řazení podle mzdy.
- **Obrázek 6 — „Řazení podle vzdálenosti“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/7ae6567b268969d2786d1d98-crop-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/7ae6567b268969d2786d1d98-crop-v2.png
  - Přihlášený (zvonek 24), „357 nabídek“, select „Podle vzdálenosti“; karty s „(+ 7 km)“, „(+ 9 km)“, „(+ 14 km)“, první Online/Z domova. Potvrzuje řazení podle vzdálenosti.
- **Obrázek 7 — „Řazení podle agenta – má nové“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/4075d9a50a33622c2aed56ea-crop-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/4075d9a50a33622c2aed56ea-crop-v2.png
  - Přihlášený (zvonek 64), tlačítko „✉ Actiagent“, text „Toto hledání je uloženo jako agent. Je zapnuto upozornění na email.“, „podle agenta“; sekce „Nové nabídky“ s badge „165“; divider „Starší nabídky“; divider „Další nabídky v okolí“; tlačítko „Načíst další nabídky v okolí“. Potvrzuje řazení podle agenta se stavem nových nabídek.
- **Obrázek 8 — „Řazení podle agenta – bez nových“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/9dc63de6459bfa52aa783d6f-crop-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/9dc63de6459bfa52aa783d6f-crop-v2.png
  - Stejné jako obr. 7, ale bez sekce „Nové nabídky“/badge 165 – karty rovnou, pak „Další nabídky v okolí“. Potvrzuje stav bez nových nabídek.
- **Obrázek 9 — „Žádné nabídky v okolí“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/131832550bbfb4c5adcb9562-crop-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/131832550bbfb4c5adcb9562-crop-v2.png
  - Přihlášený (zvonek 24), hláška „Podle vašich filtrů jsme nenalezli žádnou nabídku“, sub „Uložte si hledání jako ActiAgenta a mi vám dáme vědět až se zde nabídka objeví“, CTA karta „Uložit hledání jako ActiAgenta“ s parametry „Asistentka, Od 25 000Kč, Jihlava + 25km, Plný úvazek“, divider „Nabídky v okolí“, 6 karet okolí, „Načíst další nabídky v okolí“. Text Expected „doporučením upravit filtry“ – obrázek nabízí uložení ActiAgenta.
- **Obrázek 10 — „Málo nabídek v okolí“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/565d78af1d880da71b153633-fix-v2.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/565d78af1d880da71b153633-fix-v2.png
  - Přihlášený (zvonek 64), „3 nabídky“, „Podle relevance“, 3 karty, divider „Další nabídky v okolí“, 6 karet okolí, „Načíst další nabídky v okolí“. Potvrzuje málo nabídek + rozšíření okolí.
- **Obrázek 11 — „Výpis – vybrané parametry“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/p7Rimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/p7Rimage.png
  - Výřez hlavičky hledání: „Asistentka, Recepční, Administrativní pracovník, Referent“ + „Jihlava + 25km, Velké mezíříčí + 25km, s možností práce doma, Od 25 000Kč, Plný úvazek, Pracovní smlouva,řčo“ + „Uložit hledání“ / „Upravit hledání“ + hint + „Zobrazit ActiAgenty >“. **Rozchází se** s textem (žádné odebratelné parametry/štítky s ×).
- **Obrázek 12 — „Výpis – uložený agent“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/t2zimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/t2zimage.png
  - Tlačítko „✓ Actiagent“ (teal fajfka, bílé outlined).
- **Obrázek 13 — „Výpis – agent s upozorněním“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/yd6image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yd6image.png
  - Tlačítko „✉ Actiagent“ (teal obálka, teal rámeček). Odpovídá stavu „agent zasílá upozornění na e-mail“.
- **Obrázek 14 — „Výpis – uživatel bez agenta“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/P9Qimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/P9Qimage.png
  - Modal „ActiAgenti“: silueta detektiva, „Momentálně nemáte žádného ActiAgenta“, návod („Agenta si uložíte na stránce "Nabídky" po úpravě hledání kliknutím na tlačítko "Uložit hledání" nebo si ho přidáte ve svém účtu na stránce "ActiAgenti"“), teal tlačítko „Hledat práci“.
- **Obrázek 15 — „Výpis – uživatel s agentem“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/PbVimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/PbVimage.png
  - Modal „ActiAgenti“ / „Vaše uložená hledání“: 3 řádky agentů (Kuchař, Číšník, Gastronomie a pohostinství – „5 nových“ + obálka; Asistentka – „67 nabídek“; Všechny profese – „0 nabídek“), patička „Přejít na stránku ActiAgenti >“.
- **Contact sheet:** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/public/nabidky/vypis-contact.jpg`.

## Rozpory a otevřené otázky
- **Obr. 1/2 vs text:** text u stavů popisuje karty, filtry, řazení a hvězdičku, ale obr. 1/2 jsou jen výřezy hlavičky hledání.
- **Obr. 4 vs text:** text „další varianta výpisu s filtry nahoře a stránkováním“ – obrázek je jen tlačítko „Uložit hledání“.
- **Obr. 9 vs text:** text „prázdný stav s vysvětlením a doporučením upravit filtry“ – screenshot nabízí „Uložit hledání jako ActiAgenta“ + „Nabídky v okolí“.
- **Obr. 11 vs text:** text „možnost jednotlivé parametry odebrat“ – na screenshotu nejsou žádné samostatné odebratelné štítky, jen textový souhrn parametrů.
- **Hvězda u nepřihlášeného (obr. 3):** 2. karta má plnou teal hvězdu, ačkoli header je nepřihlášený – nesoulad s pravidlem „hvězdička vyzývá k přihlášení“.
- **Aktuální stav agenta:** v hlavičce obr. 7/8 je „✉ Actiagent“ (notifikace zapnutá) a text „Je zapnuto upozornění na email.“; obr. 12 „✓ Actiagent“ je popsaný jako „uložený agent“ bez notifikace – text to dostatečně nerozlišuje.
- **Label řazení:** „podle agenta“ je malé „p“, ostatní „Podle …“.
- **Placeholder data:** „Velké mezíříčí“, „,řčo“, „Od 25 000,Kč“ v hlavičce parametrů – zřejmě testovací data, ne standardní formát.
- **Počty:** různé badge zvonku (10 / 24 / 64) a počty nabídek (35 697 vs 357 vs 3) napříč screenshoty – jde o různé stavy/testovací data.

## Poznámka pro kroková vizualizace
- `Výpis (nepřihlášený)` → klik hvězda → `Výzva k přihlášení`.
- `Výpis (přihlášený)` → klik karta → `Fullscreen modální Detail nabídky` (a paralelně `Detail na stránce` kvůli sdílení).
- `Výpis` → `Upravit hledání` → `Filtr hledání` → přepočtený `Výpis`.
- `Výpis` → `Uložit hledání` → `Nastavení ActiAgenta` → `Výpis se stavem ✓/✉ Actiagent`.
- `Výpis` → `select řazení` → `Podle mzdy / Podle vzdálenosti / podle agenta`.
- `Agent s novými nabídkami (✉)` → `Nové nabídky (165)` / `Starší nabídky` / `Další nabídky v okolí` → `Načíst další nabídky v okolí`.
- `Výpis (0 nabídek)` → `Podle vašich filtrů jsme nenalezli žádnou nabídku` + `Uložit hledání jako ActiAgenta` → `Nastavení ActiAgenta`; nebo `Nabídky v okolí` → `Načíst další nabídky v okolí`.
- `Výpis (3 nabídky)` → `Další nabídky v okolí` → `Načíst další nabídky v okolí`.
- `Výpis` → klik `Actiagent` / `Zobrazit ActiAgenty >` → `Modal ActiAgenti (bez agenta: Hledat práci | s agenty: seznam + Přejít na stránku ActiAgenti >)`.
- `Stránkování < / >` → další strana výpisu.

## Tooling potřeba v Atrium
- Knihovna karet nabídek (štítky, hvězda, stav uložení, logo placeholder, čas).
- Hlavička hledání s variantami (nepřihlášený / přihlášený / neuložené hledání / uložený agent bez notifikace / s notifikací).
- Select řazení, stránkování, empty states a „načíst další v okolí“.
- Modaly „ActiAgenti“ (empty + seznam s badge) a jejich propojení na účet.
- Evidence stavů přihlášení v headeru (zvonek s badge, uživatel, hamburger vs Přihlášení/Pro firmy).
