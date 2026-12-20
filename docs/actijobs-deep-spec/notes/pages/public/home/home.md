# Home

- **ID:** `public/home/home`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/home/page/home
- **Důvěryhodnost:** střední–vysoká – text je detailní a 5 screenshotů potvrzuje většinu; rozpor v popisu badge u ActiAgenta a mockupová data karet (různé firmy/typo).

## Shrnutí
Domovská stránka veřejného portálu pro uchazeče. Skládá se z hero sekce s počtem aktuálních nabídek a vyhledáváním, bloku rychlých funkcí (ActiAgent, Uložené nabídky, Poslední hledání, Naposledy shlédnuté nabídky), sekce Doporučené nabídky (mřížka karet) a sekce Zaměstnavatelé (mřížka log s počty nabídek).

## Aktéři a oprávnění
- Nepřihlášený návštěvník: vidí hero, doporučené nabídky, zaměstnavatele; rychlé funkce jsou zamčené s výzvou „přihlaste“; hvězdička u nabídky vede k uložení až po přihlášení.
- Přihlášený uchazeč: v hlavičce místo tlačítek „Přihlášení“/„Pro firmy“ vidí jméno uživatele (mockup „frantisek navak“) + hamburger menu; rychlé funkce odemčené, vidí historii (poslední hledání, naposledy shlédnuté), počty uložených agentů a nových nabídek.
- Firma: nepřihlášený vidí tlačítko „Pro firmy“ v hlavičce i patičce.

## Obrazovky a stavy
### 1. Home – nepřihlášený uživatel (obr. 1, detail rychlých funkcí obr. 3)
- Hlavička: logo „ActiJobs“; vpravo tyrkysové „Přihlášení“ (ikona), orámované „Pro firmy“ (ikona), hamburger.
- Hero (světle zeleno-šedé pozadí): nadpis „Vyberte si z 62 464 aktuálních nabídek práce“; tyrkysové tlačítko se skleničkou „Hledat práci“; pod ním odkaz „Všechny nabídky >“.
- Karta rychlých funkcí (bílá, zaoblená):
  - řádek **ActiAgent** s ikonou agenta v šedém čtverci: „Pro ukládání hledání jako ActiAgentů, správu agentů a zasílání upozornění na email se prosím přihlaste“ („přihlaste“ je odkaz).
  - řádek **Uložené nabídky** s ikonou hvězdy: „Pro ukládání nabídek se prosím přihlaste“.
  - spodní řádek „Zatím zde nemáte:“ + neaktivní šedé položky s ikonami „Poslední hledání“ (historie) a „Naposledy shlédnuté nabídky“ (oko).
- Sekce **Doporučené nabídky**: bílá karta, nadpis, pod ním mřížka 2 sloupce × 3 řádky karet nabídek (viz Formuláře/komponenty) a tyrkysové tlačítko „Zobrazit všechny“.
- Sekce **Zaměstnavatelé**: bílá karta, mřížka 5×2 log (CGI 120 nabídek, ComAp 14 nabídek, COMMERZBANK 5 nabídek, DHL 256 nabídek, zelené „go“ 3 nabídky; invia 120 nabídek, černé logo „...“ 14 nabídek, Česká pošta 5 nabídek, ICZ 256 nabídek, PROFINIT 3 nabídky).
- Kontaktní řádek „Stan se naším fanouškem“ s ikonou Facebooku.
- Patička: zelený obláček „Pro firmy“ + odkazy „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o“; logo „ActiUnit“.

### 2. Home – přihlášený uživatel bez historie (obr. 2, detail rychlých funkcí obr. 4)
- Hlavička vpravo: orámované tlačítko s uživatelskou ikonou a jménem (mockup „frantisek navak“) + hamburger; tlačítka Přihlášení/Pro firmy nejsou.
- Rychlé funkce odemčené: ActiAgent („Máte 0 uložených agentů“) a Uložené nabídky („To nejlepší z vašeho výběru“), vpravo badge „0 nabídek“ (šedý) a šipka „>“.
- Stále „Zatím zde nemáte:“ + neaktivní Poslední hledání / Naposledy shlédnuté nabídky.
- Doporučené nabídky: karty (na screenshotu méně karet, 2+1), viditelný štítek „Horká nabídka“ (magenta), „tip“ (světle tyrkysový), čas „Aktualizováno 14:25“, hvězdička.

### 3. Home – přihlášený uživatel s historií (obr. 5 – detail rychlých funkcí)
- **Poslední hledání** (ikona historie): shrnutí filtrů „Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč“; vpravo badge „105 nabídek“ ve světle tyrkysové (informativní varianta).
- **Naposledy shlédnuté nabídky** (ikona oka): „40 posledních nabídek“; bez badge.
- **ActiAgent**: „Máte 3 uložené agenty“; vpravo badge „0 nabídek“ šedý.
- **Uložené nabídky**: „To nejlepší z vašeho výběru“; vpravo badge „5 nových nabídek“ v magenta (upozornění na novinky).

## Uživatelský průběh (kroky)
1. Uživatel otevře Home → vidí hero s počtem nabídek („Vyberte si z 62 464 aktuálních nabídek práce“).
2. Klik „Hledat práci“ → otevře se fullscreen modální okno s hledacími filtry (`public/hledani/default`).
3. Klik „Všechny nabídky >“ → přejde na výpis nabídek bez filtrů.
4. Nepřihlášený klikne „přihlaste“ u ActiAgenta / Uložených nabídek → přihlášení s return linkem zpět na danou akci.
5. Klik na nabídku (kartu) → detail nabídky; klik na hvězdičku uloží nabídku (po přihlášení).
6. Klik „Zobrazit všechny“ pod doporučenými nabídkami → výpis nabídek (implikováno).
7. Klik na zaměstnavatele → výpis nabídek daného zaměstnavatele (text).
8. Přihlášený uživatel s historií klikne na Poslední hledání → pravděpodobně zopakuje hledání (text neříká); klik na ActiAgent → správa agentů / seznam (text neříká).

## Formuláře, pole a tabulky
- Žádný formulář na Home; vstupní body jsou tlačítka/odkazy.
- **Karta doporučené nabídky** (z obrázků): název pozice (tyrkysový nadpis), lokalita s ikonou pin („Velký rybník, Okres Pělhřimov“, „Okres kolín, Okres Kutná Hora“), typ úvazku s ikonou hodin („Plný úvazek“), informace o cestování s ikonou auta („Cestování do : Německo, Španělsko, Belgie ...“ – jen některé karty), firma s ikonou budovy („ZD Velký Rybník v.o.s“), mzda s ikonou peněz („40 000 - 50 000 Kč / měsíc“), volitelné štítky: magenta „Horká nabídka“ (plamen), světle tyrkysový „tip“, šedé „Přidáno včera“ / „Aktualizováno 14:25“ / „Aktualizováno 13:54“, logo firmy vpravo (RWE, Česká pošta), hvězdička (oblíbené) vpravo dole. Na kartě s dlouhým názvem je nadpis zkrácený „Co musí vhodní uchazeči nutně umět a ovládat? Uveď ...“.
- **Řádky rychlých funkcí**: ikona vlevo, nadpis, popis, vpravo badge s počtem (jen přihlášený) + šipka „>“.
- **Mřížka zaměstnavatelů**: 5 sloupců × 2 řádky, logo + text „X nabídek“.

## Pravidla a validace
- Rychlé funkce jsou plně dostupné jen po přihlášení; nepřihlášený vidí výzvu „přihlaste“.
- Badge s počtem nabídek má tři vizuální varianty: neutrální (šedý), informativní (tyrkysový), upozornění na novinky (magenta).
- Počty se počítají proti uloženým filtrům (poslednímu hledání / uloženým nabídkám), ne proti celé databázi.
- ActiAgent badge = počet nabídek (text: „počet nových nabídek od agenta“; screenshot „0 nabídek“ šedý).
- Uložené nabídky badge = počet nových nabídek od poslední návštěvy („5 nových nabídek“).
- Hvězdička uloží nabídku pouze přihlášenému.

## Navigace a vazby
- Hlavička: logo → Home; Přihlášení → přihlášení; Pro firmy → firemní portál; hamburger menu; přihlášený: jméno uživatele → menu účtu (implikováno).
- Hero: „Hledat práci“ → fullscreen modální okno hledání (`public/hledani/default`); „Všechny nabídky“ → výpis nabídek (`nabidky/vypis`).
- Rychlé funkce: „přihlaste“ → přihlášení s return linkem; přihlášený: ActiAgent → (text odkaz na 0 nabídek / správa agentů), Uložené nabídky → uložené nabídky.
- Doporučené nabídky: karta → detail nabídky; hvězdička → uložení; „Zobrazit všechny“ → výpis.
- Zaměstnavatelé: klik na zaměstnavatele → výpis jeho nabídek.
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Facebook „Stan se naším fanouškem“.
- Související stránky: Hledání – modální okno filtrů, Výpis nabídek, Můj účet uchazeče.

## Data a entity
- Nabídka práce: název pozice, lokalita (obec + okres), typ úvazku, cestování (destinace), firma/zaměstnavatel, mzdové rozpětí a měna/období, štítky (Horká nabídka, tip), čas přidání/aktualizace, logo firmy, oblíbenost (hvězdička).
- Uchazeč: přihlášení, jméno, historie hledání (poslední filtry + počet odpovídajících nabídek), historie zobrazených nabídek (počet), uložení ActiAgenti (počet + počet nabídek), uložené nabídky (počet + nové od poslední návštěvy).
- Zaměstnavatel: logo, počet inzerovaných nabídek.
- Agregované počty: celkový počet aktuálních nabídek („62 464“).

## Obrázky (co na nich skutečně je)
1. **Homepage – nepřihlášený uživatel** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/fea8e428fb31b964eb436a39-fix.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/fea8e428fb31b964eb436a39-fix.png
   - Celá stránka: hlavička (Přihlášení, Pro firmy, menu), hero „Vyberte si z 62 464 aktuálních nabídek práce“, Hledat práci, Všechny nabídky, rychlé funkce zamčené, 6 karet doporučených nabídek, tlačítko Zobrazit všechny, 10 zaměstnavatelů, „Stan se naším fanouškem“, patička s Pro firmy a ActiUnit. Potvrzuje text; ukazuje konkrétní vzhled karet a štítků.
2. **Homepage – přihlášený uživatel** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/60bbdb1b08b48b190afb5843-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/60bbdb1b08b48b190afb5843-crop.png
   - Přihlášený stav: hlavička se jménem „frantisek navak“ + menu, hero stejné, rychlé funkce odemčené (0 uložených agentů, 0 nabídek), karty (Sekretářka v ZD Pelhřimov s Horkou nabídkou + tipem, dlouhý název, 2× Řidič MKD) a „Zobrazit všechny“, zaměstnavatelé, patička. Potvrzuje text.
3. **Rychlé funkce – nepřihlášený** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/cQ9image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cQ9image.png
   - Detail karty: ActiAgent + text s odkazem „přihlaste“, Uložené nabídky + „přihlaste“, „Zatím zde nemáte:“ Poslední hledání / Naposledy shlédnuté nabídky. Potvrzuje text.
4. **Rychlé funkce – přihlášený bez historie** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/NFNimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/NFNimage.png
   - „Máte 0 uložených agentů“, „To nejlepší z vašeho výběru“, oba řádky s šedým badge „0 nabídek“; spodní řádek „Zatím zde nemáte:“. Potvrzuje text.
5. **Rychlé funkce – plné** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/1dvxS0image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1dvxS0image.png
   - Poslední hledání „Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč“ + tyrkysový badge „105 nabídek“; Naposledy shlédnuté nabídky „40 posledních nabídek“; ActiAgent „Máte 3 uložené agenty“ + šedý badge „0 nabídek“; Uložené nabídky + magenta badge „5 nových nabídek“. Rozchází se s textem v tom, že text u ActiAgenta popisuje „počet nových nabídek od agenta“, screenshot ukazuje „0 nabídek“ (šedý neutrální badge).

## Rozpory a otevřené otázky
- ActiAgent badge: text „počet nových nabídek od agenta“ vs. screenshot „0 nabídek“ (šedý neutrální badge) – není jasné, zda jde o celkový počet nabídek agenta, nebo nové nabídky.
- Text: „V hlavičce jméno uživatele místo tlačítek Přihlášení a Pro firmy“ – screenshot potvrzuje jméno + hamburger, ale neřeší, kde je přístup „Pro firmy“ pro přihlášeného.
- Mockup nekonzistence: karta „Sekretářka v ZD Pelhřimov“ má firmu „ZD Velký Rybník v.o.s“ (r různé), nečitelná loga (RWE místo Pelhřimov?), v přihlášeném screenshotu jen 3 karty místo 6; překlepy „Pělhřimov“ x „Pelhřimov“, „Okres kolín“.
- Text zmiňuje „klik na hvězdičku uloží nabídku (po přihlášení)“ – není vyfocen stav před/po přihlášení ani potvrzení uložení.
- Chybí obrazovky: detail nabídky, výpis nabídek, výpis zaměstnavatele, menu uživatele.
- Počet nabídek v hero (62 464) vs. v modalu (236 514) vs. patička stavů (56 253) – mockupová data.

## Poznámka pro krokovou vizualizaci
Uzly: `Home (nepřihlášený)`, `Home (přihlášený, bez historie)`, `Home (přihlášený, s historií)`; z Home: `Hledání – fullscreen modal`, `Výpis nabídek`, `Přihlášení (return link)`, `Detail nabídky`, `Výpis nabídek zaměstnavatele`, `Uložené nabídky`, `ActiAgent`.
Hrany: `Home (nepřihlášený)` — „Hledat práci“ → `Hledání modal`; — „Všechny nabídky“ → `Výpis nabídek`; — „přihlaste“ → `Přihlášení` → zpět na `Home (přihlášený)`; — hvězdička → `Přihlášení`; `Home (přihlášený)` — karta nabídky → `Detail nabídky`; — „Zobrazit všechny“ → `Výpis nabídek`; — zaměstnavatel → `Výpis nabídek zaměstnavatele`.

## Tooling potřeba v Atrium
- Layout Home: hero s počtem nabídek, karta rychlých funkcí s variantami (uzamčeno / přihlášený bez historie / s historií) a badge styly (šedý/tyrkysový/magenta).
- Komponenta karty nabídky (štítky, lokalita, úvazek, cestování, firma, mzda, logo, hvězdička, čas) a mřížka zaměstnavatelů.
- Stav přihlášení (hlavička logged-out vs logged-in) a return link z rychlých funkcí.
