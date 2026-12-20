# Inzerce

- **ID:** `business/nabidky-4To/inzerce`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerce
- **Důvěryhodnost:** střední — 6 screenshotů pokrývá všechny stavy, ale text se v několika bodech rozchází s tím, co je na obrázcích (zejména „Vyčerpaný limit“ a „tlačítko Pokračovat je nedostupné“ u nedostatku AB).

## Shrnutí
Obrazovka „Inzerce nabídky“ – výběr typu inzerce (balíčku BRONZE, SILVER, GOLD, PLATINUM) pro nabídku a potvrzení pokračování. Zobrazuje rekapitulaci nabídky, stav peněženky v ActiBonech (AB) a dostupnost jednotlivých typů podle stavu peněženky, limitů vystavení (členství) a práv podúčtu utrácet ActiBony. Po „Pokračovat“ následuje rekapitulace inzerce.

## Aktéři a oprávnění
Firma / uživatel business účtu (admin účtu i běžný uživatel/podúčet). Rozlišuje se:
- uživatel s právem utrácet ActiBony (může vybrat placené typy, pokud má dostatek AB),
- podúčet bez práva utrácet ActiBony (placené typy nedostupné s hláškou „Nemáte práva na utrácení AB“).
Admin navíc u nedostatku AB vidí tlačítko „Dobít ActiBony“, běžný uživatel ne.

## Obrazovky a stavy
**Společný layout** (všechny obrázky `business-071-clean.png` … `business-076-clean.png`):
- Hlavička: logo ActiJobs, vpravo tlačítko účtu „frantisek.navak“ + hamburger. Breadcrumb „ActiJobs - Nabídky - Inzerce“.
- Karta „Inzerce nabídky“: rekapitulace – „Název nabídky“ = „Obchodní zástupce“; „Typ práce“ = „Na pravidelném pracovišti“ s odrážkami „Částečně z domova/online“, „Částečně vyžaduje cestování“; „Místo výkonu práce“ = „Kocourkova 456/16, Jihlava“.
- Sekce „Výběr inzerce“ (ikona sloupcového grafu).
- Růžový pruh „Stav peněženky XXXXX AB“.
- Seznam typů inzerce s radio tlačítky, popisem výhod a cenou vpravo:
  - **BRONZE** – „Inzerát je vystaven 30 dní“ – „Zdarma“ (s doplňkem „(neomezeně)“ / „(můžete využít 3x)“ / „(můžete využít 0x)“).
  - **SILVER** – 30 dní + „Automatický TOP 4×“ – „300 AB“.
  - **GOLD** – 30 dní + TOP 4× + „Grafické zvýraznění 14 dní“ – „1 500 AB“.
  - **PLATINUM** – 30 dní + TOP 4× + „Grafické zvýraznění 30 dní jako TIP“ + „Horká nabídka 14 dní“ – „3 000 AB“.
- Dole široké tyrkysové tlačítko „Pokračovat“.
- Patička jako jinde (Staň se naším fanouškem, Přihlášení… Kontakt, Copyright © 2015 ActiUnit s.r.o.).

**Stavy:**
1. **Běžný stav** (obr. 1, `business-071-clean.png`) – Stav peněženky 11 500 AB; BRONZE vybrané, „Zdarma (neomezeně)“; všechny typy dostupné.
2. **Omezený počet vystavení** (obr. 2, `business-072-clean.png`) – Stav peněženky 11 500 AB; BRONZE „Zdarma (můžete využít 3x)“; vybráno BRONZE; typy dostupné, „Pokračovat“ aktivní.
3. **Vyčerpaný limit** (obr. 3, `business-073-clean.png`) – Stav peněženky 11 500 AB; řádek BRONZE zešedlý s oranžovým textem „Dosaženo limitu v rámci členství“ a vpravo „Zdarma (můžete využít 0x)“; vybráno SILVER; SILVER/GOLD/PLATINUM dostupné, „Pokračovat“ aktivní.
4. **Nedostatek ActiBonů (admin)** (obr. 4, `business-074-clean.png`) – Stav peněženky 1 400 AB; BRONZE „(můžete využít 3x)“; vybráno SILVER (300 AB); GOLD a PLATINUM zešedlé s oranžovým textem „Nedostatek ActiBonů“ a bílým tlačítkem „Dobít ActiBony“ s diamantovou ikonou; ceny 1 500 AB / 3 000 AB zešedlé; „Pokračovat“ aktivní.
5. **Nedostatek ActiBonů (uživatel)** (obr. 5, `business-075-clean.png`) – Stav peněženky 1 400 AB; BRONZE „(můžete využít 3x)“, vybráno BRONZE (a vizuálně vyplněné i SILVER); GOLD a PLATINUM zešedlé s oranžovým textem „Nedostatek ActiBonů“ (bez tlačítka Dobít); „Pokračovat“ aktivní.
6. **Bez práva utrácet ActiBony** (obr. 6, `business-076-clean.png`) – Stav peněženky 1 400 AB; BRONZE vybrané „(můžete využít 3x)“; SILVER, GOLD, PLATINUM zešedlé s oranžovým textem „Nemáte práva na utrácení AB“; ceny zešedlé; „Pokračovat“ aktivní.

## Uživatelský průběh (kroky)
1. Uživatel otevře akci Inzerovat u nabídky (z Možností) → zobrazí se „Inzerce nabídky“ s rekapitulací nabídky, stavem peněženky a typy inzerce.
2. Podle stavu peněženky/limitů/práv:
   - dostupné typy lze vybrat radio tlačítkem (výchozí BRONZE, pokud je dostupný);
   - u omezeného počtu vystavení BRONZE ukazuje „(můžete využít 3x)“;
   - při vyčerpaném limitu BRONZE zešedne s „Dosaženo limitu v rámci členství“ a „(můžete využít 0x)“, uživatel musí zvolit placený typ;
   - při nedostatku AB jsou dražší typy zešedlé s „Nedostatek ActiBonů“; admin může kliknout „Dobít ActiBony“ (běžný uživatel tlačítko nevidí);
   - bez práva utrácet AB jsou placené typy zešedlé s „Nemáte práva na utrácení AB“.
3. Uživatel klikne „Pokračovat“ → pokračuje na Rekapitulaci inzerce (modální okno „Inzerovat“ s cenou a potvrzením).

## Formuláře, pole a tabulky
- **Rekapitulace nabídky:** Název nabídky, Typ práce (+ odrážky), Místo výkonu práce.
- **Stav peněženky** (růžový pruh): částka v AB.
- **Výběr inzerce:** radio seznam 4 typů (BRONZE/SILVER/GOLD/PLATINUM) s popisem a cenou; disabled stav s oranžovou hláškou; u admina tlačítko „Dobít ActiBony“.
- **Pokračovat** – hlavní tlačítko.

## Pravidla a validace
- Typy inzerce: BRONZE (zdarma, 30 dní), SILVER (300 AB, 30 dní + TOP 4×), GOLD (1 500 AB, + grafické zvýraznění 14 dní), PLATINUM (3 000 AB, + grafické zvýraznění 30 dní jako TIP + horká nabídka 14 dní).
- Dostupnost typů se řídí stavem peněženky a právy podúčtu.
- BRONZE má limit vystavení v rámci členství (ukázka 3×; po vyčerpání 0× s hláškou „Dosaženo limitu v rámci členství“).
- Nedostatek AB: typy s cenou nad stav peněženky jsou nedostupné s hláškou „Nedostatek ActiBonů“; admin má možnost „Dobít ActiBony“.
- Bez práva utrácet AB: placené typy nedostupné s hláškou „Nemáte práva na utrácení AB“.
- Po potvrzení se ActiBony odečtou (viz Rekapitulace inzerce).

## Navigace a vazby
- Vstup z Možností nabídky (akce Inzerovat).
- „Pokračovat“ → Modální okno – Rekapitulace inzerce (page modalni-okno-rekapitulace-inzerce) → potvrzení Inzerovat.
- Související: Rekapitulace inzerce, Zvýhodnění.

## Data a entity
- Nabídka – název, typ práce, místo výkonu.
- Peněženka / ActiBony – stav AB (11 500 / 1 400 AB), právo utrácet AB.
- Typy inzerce – BRONZE/SILVER/GOLD/PLATINUM s cenou a benefity, limit vystavení BRONZE v rámci členství (3×).

## Obrázky (co na nich skutečně je)
1. **Inzerce – běžný stav** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-071-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-071-clean.png – Stav peněženky 11 500 AB, BRONZE vybrané „Zdarma (neomezeně)“, všechny typy dostupné, Pokračovat. Potvrzuje text.
2. **Inzerce – limit 3×** – `.../business-072-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-072-clean.png – BRONZE „Zdarma (můžete využít 3x)“ – limit je uveden přímo u BRONZE, ne jako info nad seznamem. Částečně se rozchází s textem („informace o omezení nad seznamem typů inzerce“).
3. **Inzerce – vyčerpáno** – `.../business-073-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-073-clean.png – BRONZE zešedlé s „Dosaženo limitu v rámci členství“ a „(můžete využít 0x)“, vybráno SILVER, ostatní typy dostupné, Pokračovat aktivní. Rozchází se s textem („červené hlášení »Inzerce již byla vyčerpána«, volby jsou nedostupné a nelze pokračovat“).
4. **Inzerce – nedostatek AB (admin)** – `.../business-074-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-074-clean.png – Stav 1 400 AB, GOLD a PLATINUM zešedlé s „Nedostatek ActiBonů“ + tlačítko „Dobít ActiBony“, vybráno SILVER, Pokračovat aktivní. Potvrzuje text (admin varianta s Dobít).
5. **Inzerce – nedostatek AB (uživatel)** – `.../business-075-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-075-clean.png – stejný stav bez tlačítka Dobít, text jen „Nedostatek ActiBonů“, Pokračovat aktivní; u BRONZE i SILVER je vyplněný radio bod (vizuální chyba mockupu). Rozchází se s textem v tvrzení, že „tlačítko Pokračovat je nedostupné“.
6. **Inzerce – bez práva** – `.../business-076-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-076-clean.png – Stav 1 400 AB, SILVER/GOLD/PLATINUM zešedlé s „Nemáte práva na utrácení AB“, BRONZE vybrané, Pokračovat aktivní. Text „volby jsou nedostupné“ platí pro placené typy; tlačítko Pokračovat je ale aktivní.

## Rozpory a otevřené otázky
- **Vyčerpaný limit:** text popisuje červené hlášení „Inzerce již byla vyčerpána“, nedostupné volby a nemožnost pokračovat; screenshot 073 ukazuje jen zešedlý BRONZE s oranžovým „Dosaženo limitu v rámci členství“ a ostatní typy včetně Pokračovat dostupné. Pravděpodobně starší text vs. novější mockup.
- **Omezený počet vystavení:** text říká „informace o omezení nad seznamem typů inzerce“; screenshot 072 má poznámku „(můžete využít 3x)“ přímo v řádku BRONZE.
- **Nedostatek AB:** text tvrdí „tlačítko Pokračovat je nedostupné“; na screenshotu 074 i 075 je „Pokračovat“ tyrkysové (aktivní). Není jasné, zda je aktivní, protože je vybraný dostupný typ (SILVER/BRONZE).
- Screenshot 075 má dva vizuálně vyplněné radio bodíky (BRONZE i SILVER) – chyba mockupu.
- Text uvádí „stejný stav pro běžného uživatele“ – screenshot 075 nemá tlačítko Dobít, potvrzeno.
- Chybí popis, kde se peněženka dobíjí („Dobít ActiBony“ vede kam?), a jaké jsou ceny/limity při jiných členských úrovních.
- Není popsán přesný mechanismus „omezený počet vystavení“ (proč 3×, čí je to benefit).

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Možnosti (neaktivní/aktivní?) → Inzerovat → Obrazovka Inzerce nabídky`.
- `Stav peněženky + limit BRONZE + práva utrácet AB` → větve:
  - `Běžný stav: BRONZE (neomezeně) | SILVER | GOLD | PLATINUM → Pokračovat`.
  - `Limit 3×: BRONZE (můžete využít 3x) → Pokračovat`.
  - `Limit vyčerpán: BRONZE disabled „Dosaženo limitu v rámci členství (0x)“ → vybrat placený typ → Pokračovat`.
  - `Nedostatek AB: dražší typy disabled „Nedostatek ActiBonů“ (+ Dobít ActiBony jen admin)`.
  - `Bez práva: placené typy disabled „Nemáte práva na utrácení AB“`.
- `Pokračovat → Modální okno Rekapitulace inzerce (Inzerovat)`.

## Tooling potřeba v Atrium
Stav peněženky a oprávnění (admin vs. uživatel), ceník balíčků s benefity, limity vystavení v rámci členství, dynamické disabled stavy řádků s důvody a CTA (Dobít), radio výběr, rekapitulace nabídky, vazba na platební/rekapitulační modal.

