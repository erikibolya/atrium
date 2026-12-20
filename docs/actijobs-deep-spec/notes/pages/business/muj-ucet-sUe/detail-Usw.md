# Detail

- **ID:** `business/muj-ucet-sUe/detail-Usw`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-Usw
- **Důvěryhodnost:** střední — 10 screenshotů detailně pokrývá stavy Zaplacená / Čeká na platbu (proforma i online) / Zrušená a modály platby i storna, ale text se v několika popisech tlačítek a dialogů rozchází se screenshoty (viz Rozpory) a mock čísla dokladů se mezi screenshoty liší.

## Shrnutí
Detail objednávky firemního účtu zobrazuje přehled objednávky (číslo, datum, stav, interní číslo, platební metoda, fakturační údaje, souhrn položek a doklady) a akce dostupné podle stavu: u nezaplacené objednávky online platbu (výběr banky, potvrzení, změna metody) a storno (potvrzení, úspěch); u zaplacené stažení dokladů; u zrušené jen přehled.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (na screenshotech chip „frantisek.novak“) v sekci Objednávky a faktury.
- Vidí objednávky svého účtu; oprávnění admin/běžný uživatel nejsou na stránce řešena.
- Nepřihlášený uživatel obrazovku nevidí.

## Obrazovky a stavy
1. **Detail objednávky – Zaplacená** (`business-034-clean.png`): breadcrumb „ActiJobs - Účet společnosti - Objednávky a faktury - Detail objednávky“. Karta „Objednávka 203012569“:
   - Datum objednávky: 10.05.2021 - 15:22
   - Stav objednávky: zelený badge „Zaplacená“ (ikona check)
   - Interní číslo objednávky: IO36985214789654123
   - Platební metoda: „Bankovním převodem - Pro forma faktura“
   - Fakturační údaje: Google Czech Republic s.r.o., Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika, IČO: 27604977, DIČ: CZ27604977
   - Souhrn objednávky: „Členství CLASSIC“ 999 Kč; „50 000 AB“ 45 000 Kč; „Cena bez DPH“ 45 999 Kč; „DPH 21%“ 9 660 Kč; tučně „Cena celkem s DPH“ 55 659 Kč
   - Doklady: „Pro forma faktura PF-203-01-2023-25“, „Faktura - daňový doklad VF-203-01-2023-1954“, „Opravný daňový doklad OD-203-01-2023-254“ — každý s ikonou stažení vpravo
   - Bez akčních tlačítek.
2. **Detail – Čeká na platbu, proforma** (`business-035-clean.png`): stejná karta; Stav oranžový badge „Čeká na platbu“; přidán řádek „Splatnost do 20.05.2021“; Platební metoda „Bankovním převodem - Pro forma faktura“; Doklady: „Pro forma faktura 40825215697“ + stažení; nová sekce „Platební údaje“: Variabilní symbol: 190000096, Číslo účtu: 2900480379/2010, SWIFT: FIOBCZPPXXX, IBAN: CZ1820100000002900480379, vpravo QR kód. Dole tlačítka „Stornovat“ (bílé s červeným X) a „Zaplatit online“ (teal s ikonou karty).
3. **Detail – Čeká na platbu, online** (`business-036-clean.png`): stejná karta; Stav oranžový „Čeká na platbu“; Platební metoda „Online převodem FIO“; Doklady ani Platební údaje nejsou; dole tlačítka „Stornovat“ a „Zaplatit“ (teal s ikonou karty).
4. **Platba online** (`JVPimage.png`): modal „Platba online“ s teal křížkem; radio seznam 6 bank: Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank, každá „On-line bankovní převod“ (ikona karty vlevo); žádná nevybraná; tlačítka „Zrušit“ (bílé) a „Zaplatit“ (bledě teal = neaktivní).
5. **Platba online – varianta** (`2hVimage.png`): stejný modal, vybraná Air Bank (plný radio bod); tlačítko „Zaplatit“ aktivní teal.
6. **Zaplatit objednávku – potvrzení** (`SZKimage.png`): modal „Zaplatit objednávku“; „Opravdu si přejete zaplatit tuto objednávku ?“; „Objednávka 203012569“; řádek s logem Fio banka, „Online bankovní převod“ a odkazem „Změnit“ (ikona editace); „Cena celkem s DPH 55 659 Kč“; tlačítka „Zrušit“ / „Zaplatit“.
7. **Platební metody** (`HK9image.png`): modal „Platební metoda“ se stejnými 6 bankami (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank; „On-line bankovní převod“), vybraná Fio banka; jediné tlačítko „Zpět“. (Pravděpodobně dialog změny metody přes „Změnit“.)
8. **Detail objednávky – Zrušená** (`business-037-clean.png`): karta „Objednávka 203012569“; jen Datum objednávky 10.05.2021 - 15:22; Stav červený badge „Zrušená“ (ikona x); Fakturační údaje (stejné); Souhrn objednávky (stejné: CLASSIC 999 Kč, 50 000 AB 45 000 Kč, bez DPH 45 999 Kč, DPH 21% 9 660 Kč, celkem 55 659 Kč). Bez interního čísla, platební metody, dokladů a bez tlačítek.
9. **Storno objednávky – potvrzení** (`N0zimage.png`): modal „Storno objednávky“; „Opravdu si přejete stornovat tuto objednávku“; „Objednávka 203012569“; tlačítka „Ponechat“ (bílé) a „Stornovat“ (červené).
10. **Storno objednávky – hotovo** (`CL4image.png`): modal „Storno objednávky“; zelený check; „Objednávka byla úspěšně stornována“; „Objednávka 203012569“; tlačítko „OK“.

## Uživatelský průběh (kroky)
1. Výpis objednávek → klik na objednávku → Detail objednávky se stavem (Zaplacená / Čeká na platbu / Zrušená).
2. **Zaplacená:** uživatel vidí přehled a stahuje doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad) ikonou stažení.
3. **Čeká na platbu – proforma:** uživatel vidí údaje pro převod (VS, číslo účtu, SWIFT, IBAN, QR). Může:
   - klik „Zaplatit online“ → modal „Platba online“ → vybere banku (radio) → „Zaplatit“ → potvrzovací modal „Zaplatit objednávku“ (metoda + částka; „Změnit“ → modal „Platební metoda“ s výběrem banky → „Zpět“) → „Zaplatit“ → provedení platby (výsledek po zaplacení není na stránce vyfocen);
   - „Zrušit“ v modalu Platba online → zavření bez platby;
   - klik „Stornovat“ → modal „Storno objednávky“ → „Ponechat“ (zavře) / „Stornovat“ (červené) → modal „Objednávka byla úspěšně stornována“ → OK → stav Zrušená.
4. **Čeká na platbu – online:** uživatel klikne „Zaplatit“ → modal „Platba online“ → výběr banky → „Zaplatit“ → potvrzení „Zaplatit objednávku“ → „Zaplatit“; nebo „Stornovat“ stejně jako výše.
5. **Zrušená:** uživatel vidí jen přehled a souhrn, žádné akce.
6. Poznámka pro vývoj: storno je nevratné; u zaplacené objednávky musí být storno blokované (blokovaný stav na screenshotu není).

## Formuláře, pole a tabulky
- Hlavička detailu: číslo objednávky („Objednávka 203012569“), datum objednávky, stav (badge), interní číslo objednávky, splatnost do, platební metoda.
- Fakturační údaje: název firmy, ulice, PSČ + město, země, IČO, DIČ.
- Tabulka souhrnu objednávky: položka (Členství CLASSIC, 50 000 AB), Cena bez DPH, DPH 21%, Cena celkem s DPH.
- Doklady: seznam odkazů s názvem dokladu a tlačítkem stažení.
- Platební údaje: Variabilní symbol, Číslo účtu, SWIFT, IBAN, QR kód.
- Modaly: „Platba online“ (radio 6 bank, Zrušit/Zaplatit), „Zaplatit objednávku“ (potvrzení, metoda + Změnit, částka, Zrušit/Zaplatit), „Platební metoda“ (radio 6 bank, Zpět), „Storno objednávky“ (potvrzení Ponechat/Stornovat; úspěch OK).

## Pravidla a validace
- Storno je nevratné; u zaplacené objednávky musí být storno blokované (text poznámky pro vývoj; bez screenshotu blokace).
- Online platba: výběr ze 6 bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank), všechny „On-line bankovní převod“; tlačítko „Zaplatit“ je aktivní až po výběru banky.
- Proforma: zobrazí se splatnost do (20.05.2021), platební údaje a QR kód; nabídnuto „Zaplatit online“ i „Stornovat“.
- Online převod: platební metoda „Online převodem FIO“, tlačítko „Zaplatit“.
- Částky: Členství CLASSIC 999 Kč + 50 000 AB 45 000 Kč = 45 999 Kč bez DPH; DPH 21 % = 9 660 Kč; celkem s DPH 55 659 Kč.
- Zaplacená objednávka má 3 doklady ke stažení.

## Navigace a vazby
- Vstup: **Výpis objednávek** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis`).
- Související stránka: **Nedokončená online platba** (`https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nedokoncena-online-platba`).
- Patička: „Pro firmy“ (aktivní), Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Facebook „Staň se naším fandou“.
- Z detailu (proforma) „Zaplatit online“ → modaly platby; „Stornovat“ → modal storna.

## Data a entity
- Objednávka: číslo (203012569), datum/čas, stav (Zaplacená / Čeká na platbu / Zrušená), interní číslo (IO36985214789654123), splatnost, platební metoda, fakturační údaje, souhrn (členství CLASSIC, 50 000 AB, ceny, DPH 21 %), doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad), platební údaje (VS, číslo účtu, SWIFT, IBAN, QR).
- Platba: banka (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank), metoda (online převod), částka.

## Obrázky (co na nich skutečně je)
1. **Detail objednávky – zaplacená** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-034-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-034-clean.png — zelený stav „Zaplacená“, platební metoda „Bankovním převodem - Pro forma faktura“, fakturační údaje, souhrn, 3 doklady ke stažení. **Potvrzuje** text (zelený stav, platební metoda, souhrn, stažení faktury — zde 3 doklady).
2. **Detail – čeká na platbu, proforma** — local `.../business-035-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-035-clean.png — oranžový badge „Čeká na platbu“, Splatnost do 20.05.2021, proforma faktura, Platební údaje (VS 190000096, účet 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379) + QR, tlačítka Stornovat / Zaplatit online. **Potvrzuje** text (čeká na uhrazení bankovním převodem, údaje pro převod a QR kód).
3. **Detail – čeká na platbu, online** — local `.../business-036-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-036-clean.png — oranžový badge „Čeká na platbu“, platební metoda „Online převodem FIO“, tlačítka Stornovat / Zaplatit. **Potvrzuje** text (čeká na dokončení online platby).
4. **Platba online** — local `.../scaled-1680-/JVPimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/JVPimage.png — modal „Platba online“ s 6 bankami (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank), žádná nevybraná, tlačítka Zrušit / Zaplatit (neaktivní). **Potvrzuje** text.
5. **Platba online – varianta** — local `.../scaled-1680-/2hVimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/2hVimage.png — stejný modal s vybranou Air Bank a aktivním tlačítkem Zaplatit. **Doplňuje** text (stav po výběru banky).
6. **Zaplatit objednávku – potvrzení** — local `.../scaled-1680-/SZKimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/SZKimage.png — modal „Zaplatit objednávku“, „Opravdu si přejete zaplatit tuto objednávku ?“, „Objednávka 203012569“, Fio banka / Online bankovní převod + „Změnit“, „Cena celkem s DPH 55 659 Kč“, tlačítka Zrušit / Zaplatit. **Potvrzuje** text (potvrzení s metodou a částkou).
7. **Platební metody** — local `.../scaled-1680-/HK9image.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HK9image.png — modal „Platební metoda“ se 6 bankami, vybraná Fio banka, tlačítko „Zpět“. **Není v textu popsán** (pravděpodobně změna metody přes „Změnit“).
8. **Detail objednávky – zrušená** — local `.../business-037-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-037-clean.png — červený badge „Zrušená“, jen datum, fakturační údaje a souhrn; bez akcí. **Potvrzuje** text.
9. **Storno objednávky – potvrzení** — local `.../scaled-1680-/N0zimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/N0zimage.png — modal „Storno objednávky“, „Opravdu si přejete stornovat tuto objednávku“, „Objednávka 203012569“, tlačítka „Ponechat“ a „Stornovat“ (červené). **Rozchází se s textem:** text uvádí tlačítka „Pokračovat a Odstranit (červené)“.
10. **Storno objednávky – hotovo** — local `.../scaled-1680-/CL4image.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/CL4image.png — modal „Storno objednávky“ se zeleným checkem, „Objednávka byla úspěšně stornována“, „Objednávka 203012569“, tlačítko OK. **Potvrzuje** text (hlášení s číslem objednávky a tlačítkem Ok; v textu „stornována“).

## Rozpory a otevřené otázky
- **Tlačítka storna:** text „Pokračovat a Odstranit (červené)“ vs screenshot „Ponechat“ / „Stornovat“ (červené). Text dále uvádí „klik na Stornovat“ → odpovídá.
- **Tlačítko platby:** text „Akce: klik na Zaplatit“ (pro obecný popis) vs proforma screenshot „Zaplatit online“, online screenshot „Zaplatit“.
- **Text „možnost stáhnout fakturu“** vs screenshot 3 doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad).
- **Čísla dokladů:** zaplacená „Pro forma faktura PF-203-01-2023-25“ vs čeká na platbu proforma „Pro forma faktura 40825215697“ (různé mock hodnoty).
- **Storno u zaplacené objednávky** má být blokované (poznámka pro vývoj) — chybí screenshot blokovaného stavu / chybové hlášky.
- **Stav po dokončení online platby** (přechod na Zaplacená) není vyfocen; chybí také napojení na „Nedokončená online platba“.
- Částka na výpisu objednávek „Čeká na platbu“ je 55 695 Kč, na detailu 55 659 Kč (mock nekonzistence).

## Poznámka pro kroková vizualizace
- `Výpis objednávek → klik objednávka → Detail objednávky`.
- `Detail (Zaplacená) → stažení dokladů (Pro forma faktura / Faktura – daňový doklad / Opravný daňový doklad)`.
- `Detail (Čeká na platbu – proforma) → údaje pro převod + QR → Stornovat` / `→ Zaplatit online`.
- `Detail (Čeká na platbu – online) → Zaplatit`.
- `Zaplatit / Zaplatit online → Modal „Platba online“ → výběr banky (Air Bank…MBank) → Zaplatit aktivní`.
- `Modal „Platba online“ → Zaplatit → Modal „Zaplatit objednávku“ (metoda + částka) → Změnit → Modal „Platební metoda“ → Zpět / Zaplatit`.
- `Detail → Stornovat → Modal „Storno objednávky“ → Ponechat (zavřít) / Stornovat → Modal „Objednávka byla úspěšně stornována“ → OK → Detail (Zrušená)`.
- `Detail (Zrušená) → jen přehled, bez akcí`.
- `Storno zaplacené objednávky → blokováno (pravidlo, bez obrazovky)`.

## Tooling potřeba v Atrium
- Stavový automat objednávky (Zaplacená / Čeká na platbu proforma / Čeká na platbu online / Zrušená) s podmíněnými akcemi a dokumenty.
- Modální dialogy pro výběr banky (radio + disabled primary), potvrzení platby s možností změnit metodu, potvrzení storna (destruktivní červené tlačítko) a success modal.
- Sekce dokladů ke stažení, platebních údajů a QR kódu; šablona souhrnu objednávky s DPH.
- Pravidlo blokace storna u zaplacené objednávky (doplnit chybějící obrazovku).
