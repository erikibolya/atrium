# Promokódy – Potvrzovací okna

- **ID:** `admin/promokody/promokody-potvrzovaci-okna`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-potvrzovaci-okna
- **Důvěryhodnost:** vysoká – 7 screenshotů pokrývá všechny typy potvrzení (ActiBony balíček/nákup/nepodmíněně, Sleva nákup/balíček, Na míru, výsledek vytvoření) a text odpovídá; drobné nekonzistence jsou v kódech (prefix `-PS-` u AB/NM vs. Řady kódů) a ve shodném kódu `...AB-30000` pro různé podmínky.

## Shrnutí
Po odeslání formuláře tvorby kódu (tlačítko **Uložit**) se zobrazí **potvrzovací okno s rekapitulací** vytvářeného promokódu; jeho podoba se liší podle typu zvýhodnění a podmínky. Po potvrzení (**Uložit**) se zobrazí výsledkové hlášení **„Tento kód byl úspěšně vytvořen“** s kódem.

## Aktéři a oprávnění
- **Admin** v sekci Promo kody – potvrzuje vytvoření kódu.
- Firmy/uchazeči nevidí.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Všechny modaly mají titulek **„Detail kódu“** (!) s kulatým teal × vpravo nahoře, dole tlačítka **Zpět** (bílé) a **Uložit** (teal). Pod hlavičkou uprostřed text **„Opravdu si přejete vytvořit tento promokód ?“** a tučně generovaný kód. Následují řádky s ikonami: **Typ promokódu**, **Vytvořeno** (`26.11.2018 08:25`), **Končí** (`26.12.2018 08:25`), **Typ zaměstnavatele** (`Vše`), **Firma** (`Všechny` / konkrétní firma), **Použití na firmu** (`1x`), **Použití celkem** (`1x`), sekce **Obsah**.

1. **ActiBony podmíněné balíčkem AB** (obr. 1, `promo-potvrz-01.png`):
   - Kód `912-09-24-PS-AB-30000`, Typ promokódu **ActiBony**; Obsah: **ActiBony** `30 000 AB`, **Podmíněno** `Balíček 18 000 AB`.
2. **ActiBony podmíněné nákupem** (obr. 2, `promo-potvrz-02.png`):
   - Stejný kód `912-09-24-PS-AB-30000`, Typ ActiBony; Obsah: ActiBony `30 000 AB`, Podmíněno **`Jakýkoliv nákup`**.
3. **ActiBony nepodmíněně** (obr. 3, `promo-potvrz-03.png`):
   - Stejný kód `912-09-24-PS-AB-30000`, Typ ActiBony; Obsah: ActiBony `30 000 AB`, Podmíněno **`Ne`**; pod tím červená/magenta poznámka **„ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“**.
4. **Sleva 20 % – jakýkoliv nákup** (obr. 4, `promo-potvrz-04.png`):
   - Kód `912-09-24-PS-20%`, Typ promokódu **Sleva %**; Obsah: **Výše slevy** `20%`, **Podmíněno** `Jakýkoliv nákup`.
5. **Sleva 20 % – balíček AB** (obr. 5, `promo-potvrz-05.png`):
   - Stejný kód `912-09-24-PS-20%`, Typ Sleva %; Obsah: Výše slevy `20%`, Podmíněno **`Balíček 18 000 AB`**.
6. **Nabídka na míru** (obr. 6, `promo-potvrz-06.png`):
   - Kód `912-09-24-PS-NM-Googleczechrepublik`, Typ promokódu **Na míru**; **Firma** `Google Czech Republic a.s.` s podtitulkem `IČO: 569852143`; Obsah: **Členství** `PREMIUM`, **ActiBony** `500 000 AB`, **Cena bez DPH** `350 000 Kč`.
7. **Potvrzení vytvoření – výsledek** (obr. 7, `promo-potvrz-07.png`):
   - Titulek **„Detail kódu“**, fajfka v kolečku, **„Tento kód byl úspěšně vytvořen“**, tučně kód `912-09-24-PS-NM-Googleczechrepublik`, tlačítko **Ok**.

## Uživatelský průběh (kroky)
1. Admin ve formuláři **Tvorba kódu** vyplní údaje a klikne **Uložit**.
2. Systém vygeneruje kód a otevře **potvrzovací modal** (titulek „Detail kódu“) s otázkou „Opravdu si přejete vytvořit tento promokód?“ a rekapitulací podle typu:
   - **ActiBony** → Obsah: ActiBony (30 000 AB) + Podmíněno: `Balíček 18 000 AB` / `Jakýkoliv nákup` / `Ne` (+ poznámka o okamžitém připsání do peněženky u nepodmíněné varianty).
   - **Sleva %** → Obsah: Výše slevy (20 %) + Podmíněno: `Jakýkoliv nákup` / `Balíček 18 000 AB`.
   - **Na míru** → Firma (Google Czech Republic a.s., IČO 569852143) + Obsah: Členství PREMIUM, ActiBony 500 000 AB, Cena bez DPH 350 000 Kč.
3. Admin klikne **Zpět** → návrat do formuláře Tvorba kódu (oprava údajů).
4. Admin klikne **Uložit** → systém kód vytvoří → zobrazí výsledek „Tento kód byl úspěšně vytvořen“ + kód → **Ok** → zavření (kód je v seznamu aktivních promokódů / v detailu).
5. **×** v hlavičce → zavření modalu (bez vytvoření, pokud jde o potvrzení).

## Formuláře, pole a tabulky
- Potvrzovací modal je read-only rekapitulace:
  - Hlavička: „Opravdu si přejete vytvořit tento promokód ?“ + kód.
  - **Typ promokódu** (ActiBony / Sleva % / Na míru).
  - **Vytvořeno**, **Končí** (datum+čas).
  - **Typ zaměstnavatele** (Vše), **Firma** (Všechny / Google Czech Republic a.s. + IČO).
  - **Použití na firmu** (1x), **Použití celkem** (1x).
  - Sekce **Obsah**: ActiBony / Výše slevy / Členství, ActiBony, Cena bez DPH; **Podmíněno** (Balíček 18 000 AB / Jakýkoliv nákup / Ne).
- Tlačítka: **Zpět**, **Uložit**; výsledek **Ok**.

## Pravidla a validace
- Potvrzovací krok je povinný před vytvořením kódu.
- Podoba rekapitulace se řídí typem zvýhodnění (ActiBony / Sleva % / Na míru) a podmínkou.
- **Nepodmíněné ActiBony**: podmínka se zobrazí jako `Ne`, přičemž se připíše vysvětlující poznámka „ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“ (červeně/magenta).
- Mapování formulář → potvrzení: „Nepodmíněně“ → „Ne“; „Nákupem“ → „Jakýkoliv nákup“; „Balíčkem AB“ → „Balíček 18 000 AB“.
- Výsledkem je hlášení „Tento kód byl úspěšně vytvořen“ s kódem.
- Po vytvoření je kód immutable (viz Detail kódu).

## Navigace a vazby
- Vstup: **Promokódy – Tvorba kódu** → tlačítko Uložit.
- **Zpět** → zpět na formulář Tvorba kódu.
- **Uložit** → výsledek → **Ok** → **Promokódy – Detail kódu** / **Promokódy – Výpis**.
- Související stránky: Promokódy – Tvorba kódu, Promokódy – Detail kódu, Promokódy – Řady kódů (formát kódu).

## Data a entity
- **Promokód**: kód (`912-09-24-PS-AB-30000`, `912-09-24-PS-20%`, `912-09-24-PS-NM-Googleczechrepublik`), typ (ActiBony / Sleva % / Na míru), Vytvořeno/Končí, Typ zaměstnavatele, Firma včetně IČO, Použití na firmu/celkem, Obsah (ActiBony, Výše slevy, Členství, Cena bez DPH), Podmíněno (Balíček 18 000 AB / Jakýkoliv nákup / Ne).

## Obrázky (co na nich skutečně je)
1. **Potvrzení – ActiBony, balíček 18 000 AB** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/promo-potvrz-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-01.png
   - Modal „Detail kódu“: „Opravdu si přejete vytvořit tento promokód?“, kód 912-09-24-PS-AB-30000, Typ promokódu ActiBony, Vytvořeno/Končí, Vše/Všechny, 1x/1x, Obsah: ActiBony 30 000 AB, Podmíněno Balíček 18 000 AB, Zpět / Uložit. Potvrzuje text.
2. **Potvrzení – ActiBony, jakýkoliv nákup** – `.../2026-11/promo-potvrz-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-02.png
   - Stejné potvrzení, Podmíněno Jakýkoliv nákup. Potvrzuje text (varianta).
3. **Potvrzení – ActiBony nepodmíněně** – `.../2026-11/promo-potvrz-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-03.png
   - Podmíněno Ne, červená poznámka „ActiBony budou připsány do peněženky okamžitě po uplatnění kodu“. Potvrzuje text.
4. **Potvrzení – sleva, jakýkoliv nákup** – `.../2026-11/promo-potvrz-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-04.png
   - Kód 912-09-24-PS-20%, Typ Sleva %, Obsah: Výše slevy 20%, Podmíněno Jakýkoliv nákup. Potvrzuje text.
5. **Potvrzení – sleva, balíček AB** – `.../2026-11/promo-potvrz-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-05.png
   - Stejný kód, Podmíněno Balíček 18 000 AB. Potvrzuje text (varianta).
6. **Potvrzení – nabídka na míru** – `.../2026-11/promo-potvrz-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-06.png
   - Kód 912-09-24-PS-NM-Googleczechrepublik, Typ Na míru, Firma Google Czech Republic a.s. (IČO: 569852143), Obsah: Členství PREMIUM, ActiBony 500 000 AB, Cena bez DPH 350 000 Kč. Potvrzuje text; doplňuje IČO a celý název firmy.
7. **Promokód byl úspěšně vytvořen** – `.../2026-11/promo-potvrz-07.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-potvrz-07.png
   - Modal „Detail kódu“ s fajfkou, „Tento kód byl úspěšně vytvořen“, kód 912-09-24-PS-NM-Googleczechrepublik, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Titulek modalu je „Detail kódu“** i pro potvrzení vytvoření a výsledek – mate s detailem existujícího kódu (stránka Promokódy – Detail kódu má stejný titulek).
- **Kódy vs. Řady kódů:** screenshoty mají `912-09-24-PS-AB-30000` a `912-09-24-PS-NM-...` (s `-PS-`), dokumentovaný formát je `...-AB-30000` a `...-NM-Google` bez `PS`; u Slevy `912-09-24-PS-20%` sedí.
- **Stejný kód pro různé podmínky:** všechny tři ActiBony varianty mají identický kód `912-09-24-PS-AB-30000` a obě slevové varianty `912-09-24-PS-20%` – mock nerespektuje podmínku v kódu.
- Text u Nabídky na míru: „firma (Google Czech Republic)“ a „cena bez DPH 350 000 Kč“; screenshot: „Google Czech Republic a.s.“, IČO 569852143, název kódu `Googleczechrepublik` (bez mezer).
- Text: „ActiBony nepodmíněně: podmínka Ne a červená poznámka…“ – screenshot poznámku zobrazuje spíš magenta/růžově; popis podmínky „Ne“ vs. formulář „Nepodmíněně“ vs. výpis „Nepodmíněný“ – tři různé labely téhož.
- Chybí potvrzení pro kombinaci Nabídka na míru s Typem zaměstnavatele Vybraná firma? (zde je Firma vyplněná automaticky u Na míru) a pro ruční název kódu.

## Poznámka pro krokovou vizualizaci
- `Formulář Tvorba kódu → Klik Uložit → Potvrzovací modal (titulek Detail kódu): „Opravdu si přejete vytvořit tento promokód?“`.
- Větve podle typu:
  - `ActiBony → Obsah 30 000 AB + Podmíněno (Balíček 18 000 AB | Jakýkoliv nákup | Ne + poznámka o okamžitém připsání)`.
  - `Sleva % → Výše slevy 20 % + Podmíněno (Jakýkoliv nákup | Balíček 18 000 AB)`.
  - `Na míru → Firma Google Czech Republic a.s. (IČO) + Členství PREMIUM + ActiBony 500 000 AB + Cena bez DPH 350 000 Kč`.
- `Zpět → formulář`; `Uložit → Výsledek „Tento kód byl úspěšně vytvořen“ + kód → Ok → Detail kódu / Výpis`.

## Tooling potřeba v Atrium
- Rekapitulační potvrzovací modal generovaný podle typu kódu (mapování formulářových podmínek na texty Balíček 18 000 AB / Jakýkoliv nákup / Ne) včetně upozorňovací poznámky.
- Success výsledkový modal s kódem; návaznost na detail/výpis.
- Sjednocení labelů podmínek a formátu generovaného kódu s dokumentací Řad kódů.
