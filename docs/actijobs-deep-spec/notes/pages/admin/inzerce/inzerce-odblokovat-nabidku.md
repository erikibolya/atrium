# Inzerce – Odblokovat nabídku

- **ID:** `admin/inzerce/inzerce-odblokovat-nabidku`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-odblokovat-nabidku
- **Důvěryhodnost:** vysoká – text přesně popisuje tři stavy, které odpovídají třem přiloženým screenshotům (modal před potvrzením, potvrzený, výsledek); jediná drobnost je barevné označení potvrzení (text „žluté“, screenshot oranžové).

## Shrnutí
Modální okno **„Odblokovat nabídku“**, kterým administrátor ručně odblokuje (obnoví) dříve zablokovanou inzerátovou nabídku. Otevírá se z menu **Možnosti** u zablokované nabídky. Slouží jako záchranná cesta pro případy, kdy uživatel nešel standardním systémem odblokování a nezažádal o odblokování; pokud k odblokování existuje nevyřízený tiket, místo tohoto okna se otevře detail tiketu v novém tabu. Výsledkem je potvrzení „Tato nabídka byla úspěšně odblokována.“

## Aktéři a oprávnění
- **Admin / administrace inzerce** (uživatel přihlášený do admin části, sekce Inzerce) – jediný, kdo modal vidí a používá; otevírá ho z menu Možnosti u zablokované nabídky.
- **Inzerent / firma (vlastník nabídky)** – modal nevidí; dostane pouze důsledek (nabídka je znovu aktivní/obnovená).
- **Systém odblokování / tiket** – pokud existuje nevyřízený tiket k odblokování, admin přes toto okno nejde, ale přesměruje se na detail tiketu v novém tabu.
- Konkrétní role/oprávnění nejsou v zadání specifikovány (předpoklad admin-only).

## Obrazovky a stavy
1. **Odblokovat nabídku – nezaškrtnuté potvrzení** (obr. 1, `inz-odblok-01.png`):
   - Bílý modal na šedém pozadí, zaoblené rohy, hlavička vlevo **„Odblokovat nabídku“**, vpravo kulaté teal tlačítko se zavíracím křížkem (×).
   - Střed: otázka **„Opravdu si přejete odblokovat tuto nabídku ?“** (mezera před otazníkem) a pod ní tučně název nabídky **„Obchodní zástupce“**.
   - Oddělený pruh: nezaškrtnutý čtvereček s oranžovým/žlutým popiskem **„Potvrzuji, že chci obnovit nabídku“**, vpravo oranžový výstražný trojúhelník s vykřičníkem (upozornění na důsledek).
   - Patička: bílé tlačítko **„Zpět“** (teal text) a vedle něj **neaktivní** (světle tyrkysové) tlačítko **„Odblokovat“**.
2. **Odblokovat nabídku – zaškrtnuté potvrzení** (obr. 2, `inz-odblok-02.png`):
   - Stejný modal, checkbox je zaškrtnutý (tmavý text **„Potvrzuji, že chci obnovit nabídku“**), výstražný trojúhelník zmizel.
   - Tlačítko **„Odblokovat“** je aktivní (plná teal barva, bílý text). Tlačítko „Zpět“ zůstává.
3. **Odblokovat nabídku – výsledek** (obr. 3, `inz-odblok-03.png`):
   - Stejná hlavička „Odblokovat nabídku“ s ×.
   - Místo otázky zelené/tyrkysové kolečko s fajfkou, text **„Tato nabídka byla úspěšně odblokována“** a tučně název nabídky **„Obchodní zástupce“**.
   - Patička: jedno široké teal tlačítko **„Ok“**.

## Uživatelský průběh (kroky)
1. Admin otevře zablokovanou nabídku → otevře menu **Možnosti** → zvolí položku pro odblokování nabídky (text stránky neuvádí přesný label položky v menu Možnosti; viz stránka Inzerce – Možnosti).
2. **Větev s nevyřízeným tiketem:** systém zjistí existující nevyřízený tiket k odblokování → místo modalu „Odblokovat nabídku“ otevře **detail tiketu v novém tabu** → admin pokračuje v systému odblokování / tiketu.
3. **Větev bez tiketu (běžné použití):** systém otevře modal „Odblokovat nabídku“ s nezaškrtnutým potvrzením → tlačítko **Odblokovat je neaktivní**.
4. Admin klikne na „Zpět“ nebo × → modal se zavře bez změny (nabídka zůstane zablokovaná).
5. Admin zaškrtne **„Potvrzuji, že chci obnovit nabídku“** → systém zpřístupní tlačítko **Odblokovat** (aktivní teal).
6. Admin klikne **Odblokovat** → systém nabídku obnoví (odblokuje) → zobrazí výsledkový stav s fajfkou a textem „Tato nabídka byla úspěšně odblokována“ + název nabídky.
7. Admin klikne **Ok** → modal se zavře, nabídka je odblokovaná (text stránky neuvádí, zda se stav projeví v seznamu/ detailu okamžitě).

## Formuláře, pole a tabulky
- Modal nemá klasický formulář, jen jedno potvrzovací pole:
  - **Checkbox „Potvrzuji, že chci obnovit nabídku“** – nepovinný na začátku, ale **podmínka aktivace tlačítka Odblokovat**; nezaškrtnutý = oranžový label + výstražný trojúhelník, zaškrtnutý = tmavý label.
- Tlačítka: **Zpět** (sekundární, návrat/zavření), **Odblokovat** (primární, disabled dokud není potvrzeno), **Ok** (zavření výsledku), **×** v hlavičce (zavření).
- Zobrazená data: název nabídky (v ukázce „Obchodní zástupce“).

## Pravidla a validace
- **Gate potvrzení:** bez zaškrtnutého „Potvrzuji, že chci obnovit nabídku“ nelze tlačítko Odblokovat použít.
- **Tiketová logika:** pokud k odblokování existuje nevyřízený tiket, okno se vůbec neotevírá – otevírá se detail tiketu v novém tabu.
- **Použití jen mimo standardní postup:** „Kdy se používá: pouze pokud uživatel nešel přes systém odblokování a nezažádal o odblokování.“
- Po úspěchu se zobrazí potvrzovací hláška s názvem nabídky; ireverzibilita/audit nejsou popsány.

## Navigace a vazby
- Vstup: **Inzerce – Detail nabídky** → menu **Možnosti** u zablokované nabídky.
- Alternativní cíl: **detail tiketu** (v novém tabu) při nevyřízeném tiketu k odblokování.
- Související stránky: **Inzerce – Detail nabídky**, **Inzerce – Možnosti**, **Inzerce – Zablokovat nabídku**.
- Po „Ok“/„Zpět“ návrat do detailu nabídky / na místo, odkud bylo menu otevřeno.

## Data a entity
- **Nabídka (inzerce)** – její název („Obchodní zástupce“) a stav blokování; akce přepíná na odblokovanou/obnovenou.
- **Tiket** – nevyřízený tiket k odblokování (kontrola existence, přesměrování na detail tiketu).
- **Admin uživatel / administrace** – kontext oprávnění a menu Možnosti.

## Obrázky (co na nich skutečně je)
1. **Odblokovat nabídku – nezaškrtnuté potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-odblok-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-odblok-01.png
   - Modal „Odblokovat nabídku“, otázka „Opravdu si přejete odblokovat tuto nabídku ?“, tučně „Obchodní zástupce“, nezaškrtnutý checkbox s oranžovým textem „Potvrzuji, že chci obnovit nabídku“, vpravo oranžový výstražný trojúhelník, tlačítka Zpět a neaktivní Odblokovat. Potvrzuje text.
2. **Odblokovat nabídku – zaškrtnuté potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-odblok-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-odblok-02.png
   - Stejný modal, checkbox zaškrtnutý, tmavý text potvrzení, tlačítko Odblokovat aktivní (teal). Potvrzuje text; barva popisku je tmavá (text uvádí „žluté potvrzení“ pro celou volbu).
3. **Odblokovat nabídku – výsledek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-odblok-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-odblok-03.png
   - Fajfka v kolečku, „Tato nabídka byla úspěšně odblokována“, tučně „Obchodní zástupce“, tlačítko Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text sám v úvodu uvádí, že okno se otevírá „z menu Možnosti“, ale přesný název položky menu není na této stránce (je na stránce Inzerce – Možnosti).
- Text nazývá potvrzení „žluté“, na screenshotu je oranžový/amber label a checkbox (text i rámeček oranžové), po zaškrtnutí text ztmavne.
- Není popsáno, co přesně dělá „přes systém odblokování“ uživatele (kdo žádá o odblokování a kde) – jen odkaz na tiket.
- Není popsán audit/log ani zda se po odblokování mění jen stav nabídky nebo i něco dalšího.

## Poznámka pro krokovou vizualizaci
- `Detail zablokované nabídky → Klik Možnosti → Položka odblokování` → rozhodovací uzel „Existuje nevyřízený tiket?“:
  - Ano → `Detail tiketu (nový tab)`.
  - Ne → `Modal Odblokovat nabídku (checkbox nezaškrtnutý, Odblokovat disabled)`.
- Z modalu: `Klik Zpět / × → Detail nabídky`; `Zaškrtnutí „Potvrzuji, že chci obnovit nabídku“ → Odblokovat enabled` → `Klik Odblokovat → Stav úspěchu „Tato nabídka byla úspěšně odblokována“` → `Ok → Detail nabídky (odblokováno)`.

## Tooling potřeba v Atrium
- Model stavového automatu nabídky (blokovaná → odblokovaná) a vazby na tiket („nevyřízený tiket blokuje ruční odblokování a přesměruje na tiket“).
- Modalový komponent s disabled primary akcí vázanou na checkbox a výsledkovým stavem (success ikona + text + OK).
- Schopnost zobrazit v briefu rozhodovací větev (tiket vs. modal) a navigační odkaz na nový tab.
