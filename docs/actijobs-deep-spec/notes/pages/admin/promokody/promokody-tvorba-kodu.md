# Promokódy – Tvorba kódu

- **ID:** `admin/promokody/promokody-tvorba-kodu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-tvorba-kodu
- **Důvěryhodnost:** vysoká – 4 screenshoty pokrývají všechny tři typy (Nabídka na míru, % sleva s podmínkou Nákupem a Balíčkem AB, ActiBony nepodmíněně) a text věrně popisuje společná pole, obsah i nastavení. Chybějící jsou jen varianty ActiBony podmíněné nákupem/balíčkem a stav pro „Vybraná firma“.

## Shrnutí
Formulář **tvorby nového promokódu** („Tvorba promo kodu“), otevíraný z výpisu tlačítkem **„Vytvořit kód“**. Má společná pole (Země, Typ, Název + automatické generování, Nastavení), část **Obsah** měnící se podle typu (ActiBony / % sleva / Nabídka na míru) a tlačítko **Uložit**, které vede na potvrzovací okno (viz Potvrzovací okna).

## Aktéři a oprávnění
- **Admin** v sekci Promo kody – vyplní formulář, uloží kód.
- Firmy/uchazeči nevidí.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Společný layout (všechny obrázky): breadcrumb **„Promo kody - Tvorba promo kodu“**, vlevo sidebar **Dashboard, Firmy, Inzerce, Editace položek, Uživatelé, Promo kody** (aktivní); nahoře „Logo napis“, vpravo Oznámení, Odhlášení. V hlavní kartě nahoře přepínač země s vlajkou **„Slovensko“** + chevron. Sekce:

- **Typ**: segmentované tlačítko **ActiBony | % sleva | Nabídka na míru** (aktivní má teal rámeček).
- **Název**: textový input + zaškrtnutý checkbox **„Automaticky generovat název kodu“** (input je prázdný).
- **Obsah** (šedý pruh nadpisu) – mění se podle typu:
  1. **Nabídka na míru** (obr. 1, `promo-tvorba-na-miru4.png`): **Členství \*** – select „- Vyberte členství -“ s chevronem; vedle **Počet dní \*** – prázdný input; pod tím checkbox **„Bez členství“**; **ActiBony \*** – input s hodnotou `0`; **Cena bez DPH \*** – input s placeholderem **„Zadejte cenu nabídky na míru“** a pravým přívlastkem **„EUR“** (měna podle země).
  2. **Sleva v procentech – podmíněná nákupem** (obr. 2, `promo-tvorba-sleva-nakup4.png`): **Výše slevy % \*** – input placeholder **„zadejte počet %“**; **Podmíněno** – segmenty **Nákupem** (aktivní) | **Balíčkem AB**; pod tím magenta text **„Sleva bude započtena k jakémukoliv nákupu“**.
  3. **Sleva v procentech – podmíněná balíčkem AB** (obr. 3, `promo-tvorba-sleva-balicek4.png`): stejné pole Výše slevy %, segment **Balíčkem AB** aktivní, pod ním select **„- Vyber balíček AB -“** s chevronem (místo magenta textu).
  4. **ActiBony – nepodmíněně** (obr. 4, `promo-tvorba-actibony4.png`): **Počet AB \*** – input placeholder **„Zadejte počet AB“**; **Podmíněno** – segmenty **Nákupem | Balíčkem AB | Nepodmíněně** (aktivní); pod tím magenta text **„ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“**.
- **Nastavení** (šedý pruh): **Typ zaměstnavatele** – tlačítka **Vše** (aktivní) | **Ziskové** | **Neziskové** | **Vybraná firma**; řádek polí **Platnost do \*** (date input s placeholderem „Datum do“), **Počet použití na firmu** (input hodnota `1`), **Celkový počet použití** (input placeholder `Neomezeně`).
- Patička: široké teal tlačítko **„Uložit“** s ikonou dvojité šipky dolů.

## Uživatelský průběh (kroky)
1. Admin ve **Výpisu promokódů** klikne **„＋ Vytvořit kód“** → otevře se formulář Tvorba promo kodu (výchozí země Slovensko, výchozí typ dle screenshotů ActiBony nebo Nabídka na míru – není popsáno, který je default; v obrázcích jsou aktivní různé typy).
2. Admin případně přepne **zemi** (Slovensko) → měna Obsahu se řídí zemí (u Slovenska EUR).
3. Admin zvolí **Typ**:
   - **Nabídka na míru** → vyplní Členství (select) nebo zaškrtne „Bez členství“, Počet dní, ActiBony, Cenu bez DPH (EUR).
   - **% sleva** → vyplní Výši slevy %; zvolí Podmíněno: **Nákupem** (sleva na jakýkoliv nákup) nebo **Balíčkem AB** (vybere balíček z selectu).
   - **ActiBony** → vyplní Počet AB; zvolí Podmíněno: **Nákupem**, **Balíčkem AB** nebo **Nepodmíněně** (ActiBony připsány hned po uplatnění).
4. Admin zadá **Název** ručně, nebo ponechá zaškrtnuté **Automaticky generovat název kodu** → systém vygeneruje kód podle formátu (viz Promokódy – Řady kódů).
5. Admin v **Nastavení** zvolí **Typ zaměstnavatele** (Vše / Ziskové / Neziskové / Vybraná firma – u Vybrané firmy se pravděpodobně vybírá firma, na screenshotu není), zadá **Platnost do** (povinné), upraví **Počet použití na firmu** (výchozí 1) a **Celkový počet použití** (výchozí Neomezeně).
6. Admin klikne **Uložit** → systém zobrazí potvrzovací okno „Opravdu si přejete vytvořit tento promokód?“ s rekapitulací (viz Promokódy – Potvrzovací okna) → potvrzení → hláška „Tento kód byl úspěšně vytvořen“ + kód → Ok → kód je založený.

## Formuláře, pole a tabulky
Společná pole:
- **Země** – přepínač země (Slovensko), ovlivňuje měnu ceny.
- **Typ** – ActiBony / % sleva / Nabídka na míru (segmenty).
- **Název** – textový input; **Automaticky generovat název kodu** – checkbox (zaškrtnutý).
- **Obsah**:
  - Nabídka na míru: **Členství \*** (select), **Počet dní \*** (číslo), **Bez členství** (checkbox), **ActiBony \*** (číslo, 0), **Cena bez DPH \*** (číslo, měna EUR).
  - % sleva: **Výše slevy % \*** (číslo), **Podmíněno** – Nákupem / Balíčkem AB; při Balíčkem AB select **„Vyber balíček AB“**.
  - ActiBony: **Počet AB \*** (číslo), **Podmíněno** – Nákupem / Balíčkem AB / Nepodmíněně.
- **Nastavení**: **Typ zaměstnavatele** (Vše / Ziskové / Neziskové / Vybraná firma), **Platnost do \*** (datum), **Počet použití na firmu** (výchozí 1), **Celkový počet použití** (výchozí Neomezeně).
- **Uložit** (primární akce).

## Pravidla a validace
- Typ určuje, která pole se v části Obsah zobrazí.
- Typ zaměstnavatele omezuje, kdo může kód uplatnit (Vše / Ziskové / Neziskové / Vybraná firma).
- Počet použití na firmu a celkový počet použití lze omezit; výchozí hodnoty jsou **1** a **Neomezeně**.
- Automaticky generovaný název se řídí formátem z Promokódy – Řady kódů (PS/AB/NM).
- Povinná pole jsou označena hvězdičkou: Členství *, Počet dní *, ActiBony *, Cena bez DPH * (u Nabídky na míru); Výše slevy % * (u slevy); Počet AB * (u ActiBonů); Platnost do *.
- U slevy Nákupem platí „Sleva bude započtena k jakémukoliv nákupu“; u ActiBonů Nepodmíněně „ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“.
- Po vytvoření jsou promokódy immutable (viz Detail kódu).

## Navigace a vazby
- Vstup: **Promokódy – Výpis** → tlačítko **Vytvořit kód**.
- Po kliknutí **Uložit** → **Promokódy – Potvrzovací okna** (potvrzení „Opravdu si přejete vytvořit tento promokód?“) → výsledek → Detail kódu / Výpis.
- Formát generovaných kódů → **Promokódy – Řady kódů**.
- Související stránky: Promokódy – Řady kódů, Promokódy – Potvrzovací okna, Promokódy – Detail kódu.

## Data a entity
- **Promokód (vytvářený)**: Země, Typ (ActiBony / % sleva / Nabídka na míru), Název nebo auto-generovaný kód, Obsah (Členství, Počet dní, Bez členství, ActiBony, Cena bez DPH + měna, Výše slevy %, Podmíněno Nákupem/Balíčkem AB/Nepodmíněně, vybraný balíček AB), Nastavení (Typ zaměstnavatele, Platnost do, Počet použití na firmu, Celkový počet použití), Typ zaměstnavatele – Vybraná firma (firma).

## Obrázky (co na nich skutečně je)
1. **Promokódy – nabídka na míru** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/promo-tvorba-na-miru4.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-tvorba-na-miru4.png
   - Formulář s typem „Nabídka na míru“ aktivním, Slovensko, Název + Automaticky generovat název kodu, Obsah: Členství * (select - Vyberte členství -), Počet dní *, Bez členství, ActiBony * = 0, Cena bez DPH * (placeholder Zadejte cenu nabídky na míru) s měnou EUR; Nastavení: Typ zaměstnavatele Vše/Ziskové/Neziskové/Vybraná firma (Vše aktivní), Platnost do *, Počet použití na firmu 1, Celkový počet použití Neomezeně; Uložit. Potvrzuje text.
2. **Promokódy – sleva podmíněná nákupem** – `.../2026-11/promo-tvorba-sleva-nakup4.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-tvorba-sleva-nakup4.png
   - Typ „% sleva“, Výše slevy % * (placeholder zadejte počet %), Podmíněno Nákupem (aktivní) / Balíčkem AB, magenta text „Sleva bude započtena k jakémukoliv nákupu“; Nastavení stejné; Uložit. Potvrzuje text.
3. **Promokódy – sleva podmíněná balíčkem AB** – `.../2026-11/promo-tvorba-sleva-balicek4.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-tvorba-sleva-balicek4.png
   - Typ „% sleva“, Podmíněno Balíčkem AB aktivní, select „- Vyber balíček AB -“. Potvrzuje text (varianta).
4. **Promokódy – ActiBony nepodmíněně** – `.../2026-11/promo-tvorba-actibony4.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-tvorba-actibony4.png
   - Typ „ActiBony“, Počet AB * (placeholder Zadejte počet AB), Podmíněno Nákupem / Balíčkem AB / Nepodmíněně (aktivní), magenta text „ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“; Uložit. Potvrzuje text.

## Rozpory a otevřené otázky
- Text zmiňuje varianty ActiBony podmíněné nákupem a balíčkem AB a „Vybraná firma“ – na stránce nejsou screenshoty (details na Potvrzovacích oknech částečně ukazují podmínky).
- Není popsáno, co se stane při odškrtnutí „Automaticky generovat název kodu“ (ruční název) – screenshoty mají vždy zaškrtnuto.
- Není popsána validace vstupů (rozsahy %, počet dní, cena, datum > dnes, minimální/maximální hodnoty).
- UI používá „kodu“ bez diakritiky v „Automaticky generovat název kodu“ / „Tvorba promo kodu“, ale jinde „kód“ – kosmetika.
- Chybí výchozí hodnoty pro „Typ“ a „Země“ – z obrazovek nelze jednoznačně určit default.

## Poznámka pro krokovou vizualizaci
- `Výpis promokódů → Klik ＋ Vytvořit kód → Formulář Tvorba promo kodu`.
- `Výběr Typ` → tři větve Obsahu:
  - `Nabídka na míru → Členství/Počet dní/Bez členství, ActiBony, Cena bez DPH (EUR)`.
  - `% sleva → Výše slevy %, Podmíněno: Nákupem | Balíčkem AB → select balíček`.
  - `ActiBony → Počet AB, Podmíněno: Nákupem | Balíčkem AB | Nepodmíněně`.
- `Název ručně / Automaticky generovat`; `Nastavení: Typ zaměstnavatele (Vše/Ziskové/Neziskové/Vybraná firma), Platnost do, Počet použití na firmu, Celkový počet použití`.
- `Klik Uložit → Potvrzovací okno (Opravdu si přejete vytvořit tento promokód?) → Uložit/Zpět → „Tento kód byl úspěšně vytvořen“ → Ok`.

## Tooling potřeba v Atrium
- Dynamický formulář s typem řídícím obsahovou sekci (podmíněná pole), segmentovými přepínači, auto-generovaným názvem a měnou podle země.
- Validační pravidla povinných polí a vazba na generátor kódů (Řady kódů) a potvrzovací rekapitulační modal.
- Model typu zaměstnavatele (včetně výběru firmy) a limitů použití (na firmu / celkem / Neomezeně).
