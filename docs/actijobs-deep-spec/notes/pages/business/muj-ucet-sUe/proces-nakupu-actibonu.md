# Proces nákupu ActiBonů

- **ID:** `business/muj-ucet-sUe/proces-nakupu-actibonu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/proces-nakupu-actibonu
- **Důvěryhodnost:** střední — 8 screenshotů pokrývá celý wizard i blokační stavy, ale text zjednodušuje/posouvá kroky (Krok 3 „souhrn“ vs Krok 4 „Objednávka“), popisuje tlačítka a label, které se liší od screenshotů, a mock čísla jsou mezi screenshoty nekonzistentní.

## Shrnutí
Stránka dokumentuje proces dobití ActiBonů z firemního účtu (Peněženka → „Koupit ActiBony“) v modálním wizardu „Dobití ActiBonů“: výběr balíčku → platební metoda → fakturační údaje/souhrn → objednávka → hotovo, včetně blokačních stavů (pozastavené objednávky, pozastavené členství kvůli ověření firmy, nevyřízená objednávka).

## Aktéři a oprávnění
- Přihlášený firemní uživatel s aktivním členstvím, který má právo utrácet/nakupovat ActiBony (na navazující stránce Práva uživatele je „Může utrácet ActiBony“).
- Uživatel s pozastaveným členstvím (ověření firmy), s pozastavenými objednávkami nebo s nevyřízenou objednávkou je zablokován.
- Admin vs běžný uživatel: stránka sama explicitně neřeší; vyplývá z práv uživatelských účtů.

## Obrazovky a stavy
1. **Krok 1 — Výběr balíčku** (`xPhimage.png`): modal „Dobití ActiBonů“ s podtitulem „ActiBony“ a teal křížkem. Seznam řádků (AB vlevo, cena Kč vpravo):
   - 2 400 AB — 2 399 Kč
   - 6 000 AB — 5 999 Kč
   - 12 000 AB — 11 999 Kč
   - 18 000 AB — 17 999 Kč
   - 30 000 AB — 29 999 Kč
   - 60 000 AB — 53 999 Kč; šedě „o 10 % výhodnější“, magenta „+ Členství PREMIUM zdarma“
   - 120 000 AB — 83 999 Kč; „o 30 % výhodnější“, „+ Členství PREMIUM zdarma“
   - 240 000 AB — 143 999 Kč; „o 40 % výhodnější“, „+ Členství PREMIUM zdarma“
   - Dole široké bílé tlačítko „Zavřít“. Klik na balíček = výběr.
2. **Krok 2 — Platební metoda** (`voRimage.png`): modal „Dobití ActiBonů / Platební metoda“; nahoře souhrn vybraného: „30 000 AB“ + „Vybraný balíček“, vpravo „29 999 Kč“. Možnosti (řádky): „Bankovní převod / Pro forma faktura“; „Air Bank / On-line bankovní převod“; „Creditas / On-line bankovní převod“; „Česká spořitelna / On-line bankovní převod“; „ČSOB / On-line bankovní převod“; „MBank / On-line bankovní převod“. Dole široké „Zpět“.
3. **Krok 3 — Souhrn (fakturační údaje a souhrn)** (`xzuimage.png`): modal „Dobití ActiBonů / Souhrn“: blok fakturačních údajů „Google Czech Republic s.r.o.“, „Stroupežnického 3191/17“, „150 00 Praha 5 - Smíchov“, „IČO: 27604977“, „DIČ: CZ27604977“; řádky „50 000 AB / 45 000 Kč“; „Cena bez DPH / 45 999 Kč“; „DPH 21% / 9 660 Kč“; tučně „Cena celkem s DPH / 55 659 Kč“; zaškrtnutý checkbox „Objednáváme službu jako osoba nepovinná k dani“; textové pole „IO36985214789654123“ s popiskem „Vaše interní číslo objednávky“; platební metoda s logem „Fio banka / Online bankovní převod“; zaškrtnutý checkbox „Fakturační údaje jsou aktuální“; tlačítka „Zpět“ (bílé) a „Objednat a zaplatit“ (teal).
4. **Krok 4 — Objednávka / potvrzení** (`efmimage.png`): modal „Dobití ActiBonů / Objednávka“ — reálně editovatelný souhrn objednávky: select „ActiBony“ s hodnotou „25 000 AB“ (ikona diamantu, chevron) a cenou „22 500 Kč“; select „Fakturační subjekt“ = „Google Czech Republic s.r.o. / IČO: 27604977“ s ikonou editace; textové pole „Vaše interní číslo objednávky“ = „IO36985214789654123“; select „Platební metoda“ = „Fio banka / Online bankovní převod“; nezaškrtnutý checkbox „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“; „DPH 21% / 9 660 Kč“; tučně „Cena celkem s DPH / 55 659 Kč“; tlačítka „Zrušit“ (bílé) a „Pokračovat“ (teal).
5. **Krok 5 — Hotovo** (`W6Eimage.png`): modal „Dobití ActiBonů“; zelené kolečko s fajfkou; text „ActiBony byly přidány do peněženky“; tučně „18 000 AB“; teal odkaz „Detail objednávky >“; tlačítko „OK“.
6. **Blokace — pozastavené objednávky** (`nrEimage.png`): modal „Dobití ActiBonů“; světle červené kolečko s červeným křížem; „Momentálně není možné dobit ActiBony, protože jsou pozastaveny objednávky“; tlačítko „OK“.
7. **Blokace — pozastavené členství** (`g3Nimage.png`): modal „Dobití ActiBonů“; oranžové warning kolečko s vykřičníkem; „Momentálně není možné dobit ActiBony, protože máte pozastavené členství z důvodů ověření vaší firmy“; tlačítko „OK“.
8. **Blokace — nevyřízená objednávka** (`RRgimage.png`): modal „Dobití ActiBonů“; oranžové kolečko s otazníkem; „Momentálně není možné dobit ActiBony, protože máte nevyřízenou objednávku“; dvě tlačítka „Zrušit“ (bílé) a „Vyřídit objednávku“ (teal).

## Uživatelský průběh (kroky)
1. Peněženka → klik „+ Koupit ActiBony“ → systém zkontroluje blokační podmínky:
   - pozastavené objednávky → modal s červeným křížem → OK → zavřeno;
   - pozastavené členství (ověření firmy) → modal s oranžovým vykřičníkem → OK → zavřeno;
   - nevyřízená objednávka → modal s otazníkem → „Zrušit“ (zavře) / „Vyřídit objednávku“ (přejde k vyřízení stávající objednávky).
2. Bez blokace → Krok 1: seznam balíčků → klik na balíček (např. 30 000 AB / 29 999 Kč) → Krok 2; „Zavřít“/křížek → konec.
3. Krok 2: výběr platební metody (Bankovní převod – Pro forma faktura, Air Bank, Creditas, Česká spořitelna, ČSOB, MBank) → pokračování na Krok 3; „Zpět“ → Krok 1.
4. Krok 3: kontrola fakturačních údajů, volba/zaškrtnutí „Objednáváme službu jako osoba nepovinná k dani“, zadání interního čísla objednávky, platební metoda (na screenshotu Fio banka – Online bankovní převod), potvrzení „Fakturační údaje jsou aktuální“; „Zpět“ → Krok 2; „Objednat a zaplatit“ → Krok 4 (potvrzení/objednávka).
5. Krok 4: úprava/konfirmace objednávky (balíček, fakturační subjekt přes edit, interní číslo, platební metoda, checkbox veřejná správa) → „Pokračovat“ → Krok 5; „Zrušit“/křížek → zrušení.
6. Krok 5: hlášení „ActiBony byly přidány do peněženky“ s počtem AB → „Detail objednávky >“ → detail objednávky; „OK“ → zavřeno (zpět do peněženky).
- Poznámka pro vývoj: dokud existuje nevyřízená objednávka, nelze vytvořit novou – uživatel musí dokončit nebo zrušit tu stávající.

## Formuláře, pole a tabulky
- Krok 1: seznam balíčků (částka AB, cena, % výhodnosti, bonus členství PREMIUM zdarma), tlačítko Zavřít.
- Krok 2: souhrn vybraného balíčku (AB, cena), radio/řádky platebních metod (název + typ: Pro forma faktura / On-line bankovní převod), tlačítko Zpět.
- Krok 3: read-only fakturační blok (název firmy, adresa, IČO, DIČ), řádky AB/cena/bez DPH/DPH 21 %/celkem s DPH, checkbox „Objednáváme službu jako osoba nepovinná k dani“, textové pole „Vaše interní číslo objednávky“, platební metoda (logo + název + typ), checkbox „Fakturační údaje jsou aktuální“, tlačítka Zpět / Objednat a zaplatit.
- Krok 4: select „ActiBony“ (25 000 AB, 22 500 Kč), select „Fakturační subjekt“ s editací, input „Vaše interní číslo objednávky“, select „Platební metoda“ (Fio banka / Online bankovní převod), checkbox „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“, řádky DPH 21 % a Cena celkem s DPH, tlačítka Zrušit / Pokračovat.
- Krok 5: potvrzení s počtem AB, odkaz Detail objednávky, OK.
- Blokační modaly: ikona stavu, text, OK / (Zrušit + Vyřídit objednávku).

## Pravidla a validace
- Bonusy dle screenshotu: 60 000 AB +10 %, 120 000 AB +30 %, 240 000 AB +40 %, všechny s „+ Členství PREMIUM zdarma“.
- Blokace: pozastavené objednávky; pozastavené členství z důvodů ověření firmy; nevyřízená objednávka (blokuje novou, dokud není dokončena/zrušena).
- DPH 21 %; cena celkem s DPH = cena bez DPH × 1,21 (45 999 → 9 660 DPH → 55 659 Kč; 249 999 × 21 %= 52 499,79).
- Platební metody krok 2: Bankovní převod (Pro forma faktura), Air Bank, Creditas, Česká spořitelna, ČSOB, MBank; na kroku 3/4 je zobrazena Fio banka (Online bankovní převod) — možná další metoda nebo krok-specifická nabídka.
- Checkbox „Objednáváme službu jako … osoba nepovinná k dani“ mění daňový režim (na screenshotu krok 3 zaškrtnuto, krok 4 nezaškrtnuto s textem „veřejná správa (osoba nepovinná k dani)“).

## Navigace a vazby
- Vstup: Peněženka → tlačítko „+ Koupit ActiBony“ (stránka Hlavní stránka + výpis transakcí).
- V průběhu: Zpět/Zavřít/Zrušit; Krok 5 → odkaz „Detail objednávky >“ (stránka Detail objednávky), OK → zavřeno.
- Blokace → „Vyřídit objednávku“ (pravděpodobně detail/vyřízení nevyřízené objednávky; není na stránce popsáno).
- Související stránka: **Peněženka** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/hlavni-stranka-vypis-transakci`).

## Data a entity
- Balíček ActiBonů (počet AB, cena Kč, bonus %, členství PREMIUM zdarma).
- Objednávka: fakturační subjekt (Google Czech Republic s.r.o., IČO 27604977, DIČ CZ27604977, adresa), interní číslo objednávky, platební metoda, částka bez DPH, DPH 21 %, částka celkem, počet AB.
- Stav blokace: pozastavené objednávky / pozastavené členství (ověření firmy) / nevyřízená objednávka.
- Peněženka (přírůstek AB po dokončení).

## Obrázky (co na nich skutečně je)
1. **Dobití ActiBonů – výběr balíčku** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/xPhimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/xPhimage.png
   - Modal „Dobití ActiBonů / ActiBony“ se 8 balíčky (2 400 / 6 000 / 12 000 / 18 000 / 30 000 / 60 000 / 120 000 / 240 000 AB) s cenami 2 399 / 5 999 / 11 999 / 17 999 / 29 999 / 53 999 / 83 999 / 143 999 Kč; u posledních tří „o 10 / 30 / 40 % výhodnější“ a „+ Členství PREMIUM zdarma“; tlačítko „Zavřít“. **Potvrzuje** text (bonus 10/30/40 %, PREMIUM zdarma, Zavřít) a doplňuje přesné balíčky/ceny.
2. **Dobití ActiBonů – platební metoda** — local `.../scaled-1680-/voRimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/voRimage.png
   - Modal „Dobití ActiBonů / Platební metoda“; vybraný balíček „30 000 AB / Vybraný balíček / 29 999 Kč“; metody Bankovní převod (Pro forma faktura), Air Bank, Creditas, Česká spořitelna, ČSOB, MBank (vše „On-line bankovní převod“ kromě převodu); tlačítko „Zpět“. **Potvrzuje** text.
3. **Dobití ActiBonů – fakturační údaje** — local `.../scaled-1680-/xzuimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/xzuimage.png
   - Modal „Dobití ActiBonů / Souhrn“; Google Czech Republic s.r.o., Stroupežnického 3191/17, 150 00 Praha 5 - Smíchov, IČO 27604977, DIČ CZ27604977; 50 000 AB / 45 000 Kč; Cena bez DPH 45 999 Kč; DPH 21% 9 660 Kč; Cena celkem s DPH 55 659 Kč; zaškrtnuté „Objednáváme službu jako osoba nepovinná k dani“; interní číslo IO36985214789654123; Fio banka / Online bankovní převod; zaškrtnuté „Fakturační údaje jsou aktuální“; Zpět / Objednat a zaplatit. **Částečně se rozchází s textem:** text uvádí přepínač „Objednáváme službu jako veřejná správa“ — screenshot má „jako osoba nepovinná k dani“.
4. **Dobití ActiBonů – souhrn** — local `.../scaled-1680-/efmimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/efmimage.png
   - Alt „souhrn“, ale UI je „Dobití ActiBonů / Objednávka“ s editovatelnými prvky: ActiBony 25 000 AB / 22 500 Kč; Fakturační subjekt Google Czech Republic s.r.o. (IČO 27604977) + edit; interní číslo; Platební metoda Fio banka / Online bankovní převod; checkbox „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“ nezaškrtnutý; DPH 21% 9 660 Kč; Cena celkem s DPH 55 659 Kč; Zrušit / Pokračovat. **Rozchází se** s textem: text popisuje „rekapitulaci – počet AB, subjekt, interní číslo objednávky, platební metoda, DPH a cena celkem“ (tj. read-only potvrzení), screenshot je editovatelný formulář; navíc 25 000 AB / 22 500 Kč neodpovídá celkové ceně 55 659 Kč.
5. **Dobití ActiBonů – hotovo** — local `.../scaled-1680-/W6Eimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/W6Eimage.png
   - Modal „Dobití ActiBonů“; zelený check; „ActiBony byly přidány do peněženky“; „18 000 AB“; odkaz „Detail objednávky >“; tlačítko OK. **Potvrzuje** text (počet AB se ale liší od předchozích screenshotů 30 000/50 000/25 000).
6. **Blokace – pozastavené objednávky** — local `.../scaled-1680-/nrEimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/nrEimage.png
   - Červený kříž, „Momentálně není možné dobit ActiBony, protože jsou pozastaveny objednávky“, OK. **Potvrzuje** text.
7. **Blokace – pozastavené členství** — local `.../scaled-1680-/g3Nimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/g3Nimage.png
   - Oranžový vykřičník, „Momentálně není možné dobit ActiBony, protože máte pozastavené členství z důvodů ověření vaší firmy“, OK. **Potvrzuje** text (text „z důvodu“, screenshot „z důvodů“).
8. **Blokace – nevyřízená objednávka** — local `.../scaled-1680-/RRgimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/RRgimage.png
   - Oranžový otazník, „Momentálně není možné dobit ActiBony, protože máte nevyřízenou objednávku“, tlačítka Zrušit / Vyřídit objednávku. **Potvrzuje** text.

## Rozpory a otevřené otázky
- **Krok 3 vs Krok 4:** text říká, že Krok 3 je „Fakturační údaje a souhrn“ (s tlačítky Zpět a Objednat a zaplatit) a Krok 4 „Potvrzení“ (rekapitulace, Zrušit / Pokračovat). Screenshoty to ukazují podobně, ale Krok 4 je editovatelná obrazovka „Objednávka“ (select balíčku, subjektu, platební metody), ne čistě read-only rekapitulace.
- **Label checkboxu:** text „Objednáváme službu jako veřejná správa“ vs screenshot 3 „Objednáváme službu jako osoba nepovinná k dani“ vs screenshot 4 „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“.
- **Čísla:** Krok 2 vybraný 30 000 AB / 29 999 Kč; Krok 3 50 000 AB / 45 000 Kč (celkem 55 659 Kč); Krok 4 25 000 AB / 22 500 Kč (ale DPH a celkem 55 659 Kč); Krok 5 18 000 AB. Screenshoty nejsou jeden konzistentní průchod.
- **Fio banka:** v Kroku 2 není v seznamu metod, ale v Kroku 3 a 4 je zobrazena jako vybraná platební metoda (Online bankovní převod); seznam metod se tedy mezi kroky liší / mock je nekonzistentní.
- **Text Kroku 3** zmiňuje „IČO“ a „potvrzení aktuálnosti fakturačních údajů“ (checkbox „Fakturační údaje jsou aktuální“), v Kroku 4 odpovídá checkbox už jen „veřejná správa“.
- Chybí obrazovka pro „Vyřídit objednávku“ a průběh po odeslání platby.

## Poznámka pro kroková vizualizace
- `Peněženka → Klik „Koupit ActiBony“ → Kontrola blokací`.
- `Blokace: pozastavené objednávky → modal (červený kříž) → OK`.
- `Blokace: pozastavené členství (ověření firmy) → modal (oranžový vykřičník) → OK`.
- `Blokace: nevyřízená objednávka → modal (otazník) → Zrušit (zavřít) / Vyřídit objednávku`.
- `Krok 1: Dobití ActiBonů – výběr balíčku (2 400–240 000 AB) → klik balíček`.
- `Krok 2: Platební metoda (souhrn vybraného balíčku) → výběr metody → Zpět / pokračovat`.
- `Krok 3: Souhrn – fakturační údaje, DPH 21 %, celkem, interní číslo, checkbox nepovinná k dani, „Fakturační údaje jsou aktuální“ → Zpět / Objednat a zaplatit`.
- `Krok 4: Objednávka – editace balíčku/subjektu/platební metody → Zrušit / Pokračovat`.
- `Krok 5: Hotovo – „ActiBony byly přidány do peněženky“ + počet AB → Detail objednávky / OK`.

## Tooling potřeba v Atrium
- Vícekrokový modální wizard se stavem (balíček, platební metoda, fakturační údaje, objednávka, hotovo) a s výpočtem DPH/ceny.
- Blokační modaly s ikonami stavu a dvěma akcemi (Zrušit / Vyřídit objednávku).
- Model balíčků ActiBonů (AB, cena, bonus %, členství zdarma) a fakturačních subjektů.
- Evidence nekonzistentních mock dat mezi kroky jako upozornění pro modelování.
