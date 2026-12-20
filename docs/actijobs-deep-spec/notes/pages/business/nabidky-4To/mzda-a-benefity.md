# Mzda a benefity

- **ID:** `business/nabidky-4To/mzda-a-benefity`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/mzda-a-benefity
- **Důvěryhodnost:** vysoká — kompletní text zadání (pravidla, poznámka pro vývoj) i 5 čitelných screenshotů všech stavů; drobný rozpor v hlavičce karty mezi obrázkem #1 a #2/#3.

## Shrnutí
Sekce „Mzda a benefity“ (v hlavičce modulu „Nabízená mzda a benefity“) v nové nabídce. Určuje, jak se má nabízená mzda v nabídce zobrazovat (Částka od / Rozpětí / Přesná částka), v jaké měně a časovém úseku, zda se má mzda v inzerátu skrýt, a jaké benefity nabídka obsahuje. Je to povinná součást formuláře nabídky.

## Aktéři a oprávnění
Firma / uživatel business účtu vyplňující novou nabídku (případně úpravu nabídky). Sekce je označená hvězdičkou jako povinná; bez vyplnění mzdy nelze nabídku dokončit/inzerovat (viz stránka Možnosti podle stavu – koncept). Benefity jsou nepovinné. Konkrétní role/práva (podúčet) stránka neřeší.

## Obrazovky a stavy
1. **Karta „Nabízená mzda a benefity“ – režim Částka od** (obr. 1, `mzda-castka-od.png`)
   - Bílá karta, nahoře nadpis „Zobrazení mzdy *“ (v obr. 1 chybí nadřazená hlavička „Nabízená mzda a benefity *“, která je na obr. 2 a 3).
   - Třídílný segmentovaný přepínač: „Částka od“ (aktivní, bílá s tyrkysovým rámečkem), „Rozpětí“, „Přesná částka“.
   - Nadpis „Mzda *“, jedno vstupní pole s placeholderem „Částka od“, vedle něj dva rozbalovací dropdowny: „Kč ▾“ a „Měsíc ▾“.
   - Zaškrtávací políčko „Skrýt mzdu v inzerátu“ (nezaškrtnuté).
   - Nadpis „Benefity“ a prázdné pole s placeholderem „+ Stravování na pracovišti atp.“.
2. **Režim Rozpětí** (obr. 2, `mzda-rozpeti.png`)
   - Hlavička „Nabízená mzda a benefity *“ (tučně) a pod ní „Zobrazení mzdy *“.
   - Aktivní prostřední segment „Rozpětí“; pole „Mzda *“ má dvě hodnoty „Částka od“ a „Částka do“, dále „Kč ▾“ a „Měsíc ▾“.
   - Nezaškrtnuté „Skrýt mzdu v inzerátu“, prázdné „Benefity“ s placeholderem.
3. **Režim Přesná částka** (obr. 3, `mzda-presna-castka.png`)
   - Aktivní pravý segment „Přesná částka“; jedno pole „Přesná částka“ + „Kč ▾“ + „Měsíc ▾“.
   - V části „Benefity“ je vybraný štítek „Provize z prodeje“ s popiskem kategorie (v mockupu zkráceně/„Finanční benefity a příspěvky“) a křížkem × pro odebrání; vpravo od štítku je odkaz „+ Přidat další“.
4. **Modální okno „Měna a časový úsek“** (obr. 4, `mzda-mena-cas.png`)
   - Bílý modal na šedém pozadí, hlavička vlevo „Měna a časový úsek“, vpravo kulaté tyrkysové tlačítko X.
   - Sekce „Časový úsek“: chip tlačítka „Hodina“, „Den“, „Týden“, „Měsíc“ (vybrané, tyrkysový rámeček), „Rok“.
   - Sekce „Měna“: radio seznam „CZK – Česká koruna“ (vybrané), „EUR – Euro“, „USD – Americký dolar“.
5. **Celoobrazovkové okno „Benefity“** (obr. 5, `mzda-benefity-full.png`)
   - Hlavička „Benefity“ + X vpravo nahoře, dole široké tyrkysové tlačítko „Hotovo“.
   - 7 kategorií s ikonou a mřížkou zaškrtávacích políček (2–3 sloupce):
     - Finanční benefity a příspěvky: 13. plat, 14. plat, Provize z prodeje, Motivační program, Příspěvek na penzijní připojištění, Příspěvek na životní připojištění, Sleva na firemní produkty, Benefit karta/Cafeterie, Příspěvek na dovolenou, Příspěvek na sport, Příspěvek na dopravu, Příspěvek na ubytování, Příspěvek na palivo, Příspěvek na mobilní tarif.
     - Dovolená a volno: Dovolená 5 týdnů, Dovolená více než 5 týdnů, Možnost neplaceného volna, Zdravotní volno/sickdays.
     - Pracoviště: Závodní stravování, Občerstvení na pracovišti, Herní zóna, Relax zóna, Fitness na pracovišti, Masáže na pracovišti, Firemní školka, Children-friendly office, Dog-friendly office, Cyclist-friendly office.
     - Firemní vozidlo a doprava: Firemní vozidlo i pro soukromé účely, Firemní vozidlo 24/365 k dispozici, Firemní vozidlo s řidičem, Odvoz ze zaměstnání, Zajištěné parkování, Svod do zaměstnání.
     - Pracovní zařízení: Firemní mobilní telefon, Firemní notebook, Firemní PC.
     - Osobní rozvoj a kariérní růst: Vzdělávací kurzy a školení, Profesní kouč, Osobní kouč, Účast na konferencích, Studijní volno, Možnost kariérního růstu.
     - Zdraví: Nadstandardní lékařská péče, Firemní lékař.

## Uživatelský průběh (kroky)
1. Uživatel ve formuláři nové nabídky otevře sekci „Nabízená mzda a benefity“ → vidí výchozí režim „Částka od“, měnu Kč a úsek Měsíc, nezaškrtnuté „Skrýt mzdu v inzerátu“, prázdné Benefity.
2. Klikne na segment „Rozpětí“ → systém zobrazí dvě pole „Částka od“ a „Částka do“ (validace Částka od ≤ Částka do) → uživatel zadá obě hodnoty.
3. Klikne na segment „Přesná částka“ → systém zobrazí jedno pole „Přesná částka“.
4. Klikne na dropdown měny/úseku („Kč ▾“ / „Měsíc ▾“) → otevře se modal „Měna a časový úsek“ → vybere časový úsek (Hodina/Den/Týden/Měsíc/Rok) a měnu (CZK/EUR/USD) → zavřením modalu se změní symbol měny (Kč/€/$) i hodnoty.
5. Zaškrtne/odškrtne „Skrýt mzdu v inzerátu“ → pokud zapnuto, mzda se v inzerátu uchazeči nezobrazí.
6. V části „Benefity“ klikne na pole „+ Stravování na pracovišti atp.“ (resp. „+ Přidat další“) → otevře se celoobrazovkové okno „Benefity“ → zaškrtá benefity napříč kategoriemi → klikne „Hotovo“ → okno se zavře a vybrané benefity se zobrazí jako štítky (např. „Provize z prodeje“).
7. Klikne na × u štítku benefitu → benefit se odebere z nabídky.
8. Odejde/uloží sekci → mzda je povinná; prázdná mzda nebo nevalidní rozsah brání dokončení (koncept nejde inzerovat).

## Formuláře, pole a tabulky
- **Zobrazení mzdy \*** – povinný segmentový přepínač, hodnoty: „Částka od“ | „Rozpětí“ | „Přesná částka“.
- **Mzda \*** – povinné číselné pole (jedno nebo dvě podle režimu), popisky „Částka od“, „Částka do“ / „Přesná částka“.
- **Měna** – dropdown „Kč ▾“ (v modalu radio CZK/EUR/USD), výchozí CZK. Zobrazení symbolu Kč/€/$.
- **Časový úsek** – dropdown „Měsíc ▾“, v modalu chipy Hodina/Den/Týden/Měsíc (výchozí)/Rok.
- **Skrýt mzdu v inzerátu** – nepovinný checkbox.
- **Benefity** – nepovinné, vícevýběr z fullscreen okna (7 kategorií, zaškrtávací políčka), vybrané jako štítky s ×.
- **Modály:** „Měna a časový úsek“ (radio + chipy, X), „Benefity“ (checkbox grid, tlačítko Hotovo, X).

## Pravidla a validace
- Zobrazení mzdy je povinné.
- Mzda je povinné pole; počet polí se řídí zvoleným režimem.
- Výchozí měna CZK a časový úsek Měsíc; při změně měny se mění symbol i hodnoty.
- Validace rozsahu: Částka od ≤ Částka do (poznámka pro vývoj).
- Skrýt mzdu v inzerátu je nepovinné; zapnutím se mzda v inzerátu nezobrazí.
- Benefity jsou nepovinné, ukládají se jako štítky, lze je odebírat.
- Hodnoty benefitů a kategorie musí odpovídat číselníkům.

## Navigace a vazby
- Součást formuláře „Nová nabídka - stránka“.
- Související sekce: „Vzdělání a praxe“, „Řidičské oprávnění a vozidlo uchazeče“, „Znalost jazyků“.
- Modály „Měna a časový úsek“ a „Benefity“ jsou překryvy nad formulářem.

## Data a entity
- Nabídka (pracovní inzerát) – atributy: režim zobrazení mzdy, částka od/do/přesná částka, měna (CZK/EUR/USD), časový úsek (hodina/den/týden/měsíc/rok), příznak skrýt mzdu, seznam vybraných benefitů (štítky).
- Číselníky: měny, časové úseky, kategorie benefitů a benefity.

## Obrázky (co na nich skutečně je)
1. **Mzda a benefity – částka od** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/mzda-castka-od.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mzda-castka-od.png – karta bez nadřazené hlavičky „Nabízená mzda a benefity“; aktivní segment „Částka od“, pole „Částka od“, „Kč ▾“, „Měsíc ▾“, nezaškrtnuté „Skrýt mzdu v inzerátu“, prázdné Benefity s placeholderem „+ Stravování na pracovišti atp.“. Potvrzuje text, ale liší se v chybějící hlavičce modulu.
2. **Mzda a benefity – rozpětí** – `.../mzda-rozpeti.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mzda-rozpeti.png – hlavička „Nabízená mzda a benefity *“ + „Zobrazení mzdy *“, aktivní „Rozpětí“, pole „Částka od“ a „Částka do“, „Kč ▾“, „Měsíc ▾“. Potvrzuje text.
3. **Mzda a benefity – přesná částka** – `.../mzda-presna-castka.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mzda-presna-castka.png – aktivní „Přesná částka“, jedno pole, štítek benefitu „Provize z prodeje“ s × a „+ Přidat další“. Potvrzuje text.
4. **Měna a časový úsek** – `.../mzda-mena-cas.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mzda-mena-cas.png – modal s chipy Hodina/Den/Týden/Měsíc/Rok a radio CZK/EUR/USD. Potvrzuje text.
5. **Benefity – celá obrazovka** – `.../mzda-benefity-full.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/mzda-benefity-full.png – fullscreen seznam 7 kategorií, checkboxy, tlačítko Hotovo. Potvrzuje text (drobné překlepy dle poznámky pro vývoj).

## Rozpory a otevřené otázky
- Obr. 1 nemá hlavičku „Nabízená mzda a benefity *“, obr. 2 a 3 ji mají – pravděpodobně starší/oseknutý screenshot.
- Poznámka pro vývoj tvrdí, že v mockupu je překlep „Full screan okno benefitů“ a „příspěvky“ – v dodaných screenshotech žádný takový text není (jde o popis staršího mockupu); kategorie je vidět jako „Finanční benefity a příspěvky“.
- Není jasné, jaké jsou přesné ceny/číselníky benefitů a zda výběr benefitu vyžaduje jiné info; zadání odkazuje na číselníky.
- Chybí informace o chování při přepnutí režimu (zda se hodnoty zachovají/smažou) a o přesném formátu částky (desetinná místa, měna).

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Nová nabídka → sekce Nabízená mzda a benefity (výchozí: Částka od, Kč, Měsíc)`.
- `Přepínač Zobrazení mzdy` → tři větve: `Částka od (1 pole)`, `Rozpětí (2 pole, validace od ≤ do)`, `Přesná částka (1 pole)`.
- `Dropdown měny/úseku → Modal Měna a časový úsek → výběr úseku + měny → aktualizace symbolu a hodnot`.
- `Checkbox Skrýt mzdu v inzerátu` (zap/vyp).
- `Pole Benefity / + Přidat další → Fullscreen okno Benefity (7 kategorií) → Hotovo → štítky benefitů`; `× na štítku → odebrání benefitu`.
- `Povinná mzda nevyplněná → blokace inzerce (koncept)`.

## Tooling potřeba v Atrium
Formulářová karta s segmentovaným přepínačem a dynamickým počtem polí, dropdown/overlay modal s chipy a radio seznamem, fullscreen multi-select grid s kategoriemi a checkboxy, štítky s odebráním, validační pravidla rozsahu a číselníky; podpora zobrazení hodnotících stavů (povinné *).

