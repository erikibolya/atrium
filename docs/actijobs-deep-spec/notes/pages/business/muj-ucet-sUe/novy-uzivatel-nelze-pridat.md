# Nový uživatel - Nelze přidat

- **ID:** `business/muj-ucet-sUe/novy-uzivatel-nelze-pridat`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel-nelze-pridat
- **Důvěryhodnost:** nízká — text popisuje 3 blokační stavy, ale pouze 2 mají odpovídající screenshot (překročený limit, pozastavené členství). Třetí obrázek s altem „Nelze přidat – neaktivní členství“ je ve skutečnosti zcela nesouvisející modal „Uprava názvu profilu“ (Amrest a.s. → Amrest). Pro stav „Neaktivní členství“ (hlášení s tlačítky Zrušit a Objednat členství) tedy chybí jakýkoli obrazový důkaz.

## Shrnutí
Stránka dokumentuje modální okna, která se zobrazí, když administrátor nemůže přidat nového uživatele: překročený maximální počet uživatelů daný členstvím (s odkazem do nákupu služeb), pozastavené členství z důvodu ověření identity firmy a neaktivní členství (s výzvou k objednání členství).

## Aktéři a oprávnění
- Administrátor firemního účtu, který na výpisu uživatelů klikne „+ Přidat uživatele“.
- Blokační modal vidí jen uživatel s právem přidávat uživatele (admin); běžný uživatel tlačítko vůbec nevidí (viz stránka Výpis – uživatelské účty).
- Důvod blokace se zobrazuje v modálním okně.

## Obrazovky a stavy
1. **Překročený maximální počet uživatelů** (`RqYimage.png`): modal „Přidat uživatele“ s teal zavíracím křížkem. Pod hlavičkou růžový/červený pruh s červeným křížkem „Překročil jste maximální počet uživatelů“. Uprostřed text „Pokud potřebujete více uživatelských účtů, můžete si zakoupit vyšší členství.“ a teal odkaz „Přejít do nákupu služeb“. Dole široké teal tlačítko „Ok“.
2. **Pozastavené členství** (`RxTimage.png`): modal „Přidat uživatele“ s teal křížkem. Uprostřed oranžové kolečko s výstražným trojúhelníkem, text „Momentálně není možné přidat uživatele, protože máte pozastavené členství z důvodů ověření identity vaší firmy“. Dole široké teal tlačítko „Ok“.
3. **Neaktivní členství** (pouze text): hlášení s tlačítky „Zrušit“ a „Objednat členství“. Screenshot neexistuje — obr. 3 je chybný (viz Obrázky).

## Uživatelský průběh (kroky)
1. Admin na výpisu uživatelů klikne „+ Přidat uživatele“ → systém zkontroluje podmínky (limit uživatelů dle členství, stav členství):
   - limit překročen → modal „Přidat uživatele“ s červeným pruhem „Překročil jste maximální počet uživatelů“ → „Přejít do nákupu služeb“ (přejde do nákupu služeb / Porovnání členství) nebo „Ok“ (zavře modal);
   - pozastavené členství → modal „Přidat uživatele“ s oranžovým vykřičníkem a textem o pozastaveném členství z důvodů ověření identity firmy → „Ok“ (zavře);
   - neaktivní členství → hlášení s tlačítky „Zrušit“ (zavře) a „Objednat členství“ (přejde k objednání členství);
   - vše OK → otevře se formulář „Nový uživatel“ (stránka Nový uživatel).

## Formuláře, pole a tabulky
- Modaly blokace (bez vstupních polí): titulek „Přidat uživatele“ / „Nové hlášení“, ikona stavu, vysvětlující text, případně odkaz „Přejít do nákupu služeb“, tlačítka Ok / Zrušit / Objednat členství.
- Žádné formuláře.

## Pravidla a validace
- Limit uživatelů vychází z členství (viz stránka Porovnání členství v knize Ceník); po jeho překročení nelze přidat uživatele a systém nabídne vyšší členství přes „Přejít do nákupu služeb“.
- Při pozastaveném členství (důvod: ověření identity firmy) nelze přidat uživatele.
- Při neaktivním členství nelze přidat uživatele; nabídne se „Objednat členství“ nebo „Zrušit“.
- Důvod se vždy zobrazí v modálním okně.

## Navigace a vazby
- Vstup: Uživatelské účty / Uživatelé → „+ Přidat uživatele“.
- Odkaz v modalu: „Přejít do nákupu služeb“ (kniha Nákup služeb).
- Článek odkazuje na **Porovnání členství** (`https://bookstack.vpn.actijobs.com/books/cenik/page/porovnani`).
- Navazuje na stránku **Nový uživatel** (formulář) a **Výpis uživatelských účtů**.
- Tlačítko „Objednat členství“ → objednávka členství (nákup služeb).

## Data a entity
- Limit počtu uživatelů dle členství; aktuální počet uživatelů.
- Stav členství: aktivní / pozastavené (ověření identity firmy) / neaktivní.
- Uživatelský účet (podúčet).

## Obrázky (co na nich skutečně je)
1. **Nelze přidat – překročen limit** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/RqYimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/RqYimage.png
   - **Co je na obrázku:** modal „Přidat uživatele“; červený pruh s křížkem „Překročil jste maximální počet uživatelů“; text „Pokud potřebujete více uživatelských účtů, můžete si zakoupit vyšší členství.“; odkaz „Přejít do nákupu služeb“; tlačítko „Ok“.
   - **Potvrzuje** text (hlášení „Překročil jste maximální počet uživatelů“ s vysvětlením a odkazem „Přejít do nákupu služeb“).
2. **Nelze přidat – pozastavené členství** — local `.../scaled-1680-/RxTimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/RxTimage.png
   - **Co je na obrázku:** modal „Přidat uživatele“; oranžový výstražný trojúhelník; „Momentálně není možné přidat uživatele, protože máte pozastavené členství z důvodů ověření identity vaší firmy“; tlačítko „Ok“.
   - **Potvrzuje** text (věta je téměř shodná; text „z důvodu“, screenshot „z důvodů“).
3. **Nelze přidat – neaktivní členství** — local `.../scaled-1680-/Zsmimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Zsmimage.png
   - **Co je na obrázku (skutečně):** modal „Uprava názvu profilu“ (bez diakritiky); text „Opravdu si přejete upravit název u tohoto profilu ?“; „Amrest a.s.“; fialová dvojitá šipka dolů; „Amrest“; tlačítka „Zpět“ (bílé) a „Upravit“ (teal).
   - **Rozchází se** zásadně: nejde o blokační modal neaktivního členství, ale o potvrzení přejmenování inzertního profilu (pravděpodobně omylem vložený obrázek z knihy Inzertní profily). Textem popsané hlášení s tlačítky „Zrušit“ a „Objednat členství“ není na žádném obrázku.

## Rozpory a otevřené otázky
- **Chybný obrázek 3:** alt i pozice odpovídají stavu „Neaktivní členství“, ale obsah je „Uprava názvu profilu“ (Amrest a.s. → Amrest) — nesouvisející obrazovka.
- **Chybí screenshot pro „Neaktivní členství“** (hlášení s tlačítky Zrušit a Objednat členství) — nelze ověřit jeho titulek, ikonu ani text.
- Text „z důvodu ověření identity vaší firmy“ vs screenshot „z důvodů ověření identity vaší firmy“; jinde na stránkách se objevuje i „ověření vaší firmy“.
- Není popsáno, jaké číslo/limit uživatelů odpovídá kterému členství (odkaz na Porovnání členství mimo batch).
- Není vyfocen stav, kdy limit není překročen (přechod na formulář Nový uživatel).

## Poznámka pro kroková vizualizace
- `Uživatelské účty (admin) → klik „+ Přidat uživatele“ → Kontrola podmínek`.
- `Limit překročen → Modal „Přidat uživatele“: „Překročil jste maximální počet uživatelů“ → Odkaz „Přejít do nákupu služeb“ / „Ok“`.
- `Pozastavené členství → Modal „Přidat uživatele“: „Momentálně není možné přidat uživatele, protože máte pozastavené členství…“ → „Ok“`.
- `Neaktivní členství → Hlášení s tlačítky „Zrušit“ / „Objednat členství“` (pouze text, bez screenshotu).
- `Podmínky OK → Formulář „Nový uživatel“`.

## Tooling potřeba v Atrium
- Blokační modaly s ikonou stavu (error banner vs warning ikona), vysvětlujícím textem, případně odkazem a primárním tlačítkem Ok.
- Model limitu uživatelů podle členství a stavu členství (aktivní / pozastavené / neaktivní) s napojením na nákup služeb.
- Evidence chybějícího/chybného screenshotu pro neaktivní členství (potřeba doplnit zdroj).
