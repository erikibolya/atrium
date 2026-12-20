# Nová nabídka – stránka

- **ID:** `business/nabidky-4To/nova-nabidka-stranka`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nova-nabidka-stranka
- **Důvěryhodnost:** vysoká (text + celostránkový screenshot `nova-cely-formular.png`; drobné rozdíly mezi názvy sekcí v textu a na screenshotu)

## Shrnutí
Stránka pro vytvoření (a úpravu) nabídky na jedné dlouhé stránce. Formulář je rozdělen do devíti na sebe navazujících sekcí a dole je lišta s akcemi (Náhled, Uložit, Inzerovat; text zmiňuje i VIP Plus). Slouží k vyplnění všech parametrů pracovní nabídky, uložení konceptu, náhledu a přechodu k inzerci. Průvodce krok za krokem je odložen na upgrade (viz Průvodce (upgrade)).

## Aktéři a oprávnění
- Přihlášený uživatel firmy (Business) – v hlavičce uživatelský chip „frantisek.novak | ☰“ (v jiných screenshotech „frantisek.navak“).
- Vytváří/upravuje nabídku své firmy; dostupnost tlačítek se řídí stavem nabídky (Nová/Aktivní/Neaktivní/Koncept/Blokovaná).
- Akce „Inzerovat“ přechází na výběr inzerce (placené typy BRONZE/SILVER/GOLD/PLATINUM).

## Obrazovky a stavy
**Celý formulář** (obr. 1 `nova-cely-formular.png`):
- Hlavička: logo „ActiJobs“ vlevo, vpravo chip uživatele „frantisek.novak | ☰“ (bílý button s teal rámečkem). Breadcrumb „ActiJobs - ActiJobs - Nová nabídka“ (teal odkazy, poslední černě).
- Na světle šedém pozadí jsou bílé karty sekcí oddělené mezerou; každá sekce má tučný nadpis (povinné sekce s červenou hvězdičkou *) a vnitřní pole.
- Sekce (v textu i na screenshotu): „Základní údaje *“, „Kde se práce vykonává ( místo práce ) *“, „Popis nabídky *“, „Nastavení a parametry práce *“, „Vzdělání a praxe uchazeče“ (text „Vzdělání a praxe“), „Znalost jazyků“ (text „Jazyky“), „Řidičské oprávnění“ (text „Řidičské oprávnění a vozidlo uchazeče“), „Nabízená mzda a benefity *“ (text „Mzda a benefity“), „Inzerent a kontakt“.
- Dole lišta s akcemi (bílá karta): tři tlačítka vedle sebe: „Náhled“ (bílý button s teal rámečkem a lupou), „Uložit“ (bílý button s teal rámečkem a ikonou uložení), „Inzerovat“ (teal plné tlačítko s ikonou). Pozn.: screenshot neobsahuje tlačítko „VIP Plus“, které zmiňuje text.
- Patička: „Staň se naším fanouškem“ (Facebook), odkazy Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit.

**Sekce podle textu** (devět):
1. Základní údaje – název pozice (počítadlo 0/65) a profese s nápovědou (např. Kuchař, Asistentka); výběr a hledání profesí.
2. Kde se práce vykonává – výběr místa práce.
3. Popis nabídky – textový editor popisu, povinná položka.
4. Nastavení a parametry práce – vhodné i pro (studenti, důchodci, OZP), směnnost a styl práce, smluvní vztah, úvazek a zajištěné ubytování.
5. Vzdělání a praxe – požadované minimální vzdělání a délka praxe.
6. Jazyky – znalost jazyků včetně úrovně.
7. Řidičské oprávnění a vozidlo uchazeče – skupiny ŘP a profesní průkaz.
8. Mzda a benefity – zobrazení mzdy (rozpětí / přesná částka), částka, období a volba „Skrýt mzdu v inzerátu“; součástí jsou 8.1 Benefity.
9. Inzerent a kontakt – kontaktní osoba, e-mail a telefon, inzerent a poznámka ke kontaktu.

**Akce** (liší se podle textu a screenshotu):
- VIP Plus – zvýhodnění nabídky (v textu jako položka lišty akcí; na screenshotu celého formuláře není vidět).
- Náhled – otevře náhled nabídky.
- Uložit – uloží změny; pokud nebyly provedeny žádné změny, je tlačítko nedostupné.
- Inzerovat – přechod na výběr inzerce.

## Uživatelský průběh (kroky)
1. Uživatel ve výpisu nabídek klikne na „+ Nová nabídka“ → otevře se prázdný formulář na jedné stránce s 9 sekcemi a lištou akcí (Náhled / Uložit / Inzerovat).
2. Uživatel postupně vyplňuje sekce shora dolů (Základní údaje → Kde se práce vykonává → Popis nabídky → Nastavení a parametry práce → Vzdělání a praxe → Znalost jazyků → Řidičské oprávnění → Nabízená mzda a benefity → Inzerent a kontakt).
3. Uživatel klikne na „Náhled“ → otevře se náhled nabídky (u konceptu červeně „Povinná položka“ u nevyplněných povinných polí).
4. Uživatel klikne na „Uložit“:
   - Pokud nejsou vyplněné povinné položky → modál „Povinné položky“ s textem „Pro uložení nabídky je nutné vyplnit tyto povinné položky“ a seznamem chybějících položek (viz Modální okna).
   - Pokud jde o novou nabídku → modál „Uložit do konceptů“ („Opravdu si přejete uložit tuto nabídku do konceptů?“), tlačítka Zrušit / Uložit.
   - Po úspěšném uložení → potvrzení „Změny byly uloženy“ (Zavřít / Přejít na výpis).
   - Při selhání → modál „Chyba: (0x200B)“ / „Ukládání nabídky selhalo“ s tlačítkem Opakovat.
   - Tlačítko Uložit je nedostupné (zašedlé), pokud nebyly provedeny žádné změny (popisek „Nebyla udělána žádná změna od posledního uložení uživatelem“).
5. Uživatel klikne na „Inzerovat“ → pokud chybí povinné položky, modál „Povinné položky“ s „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“ (Profese, Kde se práce vykonává, Mzda); jinak modál „Inzerovat“ – „Opravdu si přejete přejít na výběr inzerce?“ se Zrušit / Uložit a přejít → výběr inzerce.
6. Uživatel opustí stránku s neuloženými změnami → modální potvrzení „Odejít ze stránky“: „Opravdu si přejete odejít ze stránky? Všechna neuložená data budou ztracena“ (Odejít / Zůstat). Bez změn se okno nezobrazí.
7. V blokované nabídce (s právem požádat o odblokování) se po uložení zobrazí modál „Uložit změny“ – „Opravdu si přejete uložit změny a pokračovat na odblokování nabídky?“ (Zrušit / Pokračovat) → Odblokování nabídky.
8. V aktivní nabídce je místo Inzerovat akce „Zvýhodnit“; u PLATINUM je Zvýhodnit nedostupné.

## Formuláře, pole a tabulky
Přehled sekcí a polí viditelných na screenshotu celého formuláře:
| Sekce | Pole / ovládání (label, placeholder, stav) |
|---|---|
| Základní údaje * | „Název pozice *“ (placeholder „např. Samostatný kuchař, Programátor, Asistentka Praha atd.“, počítadlo 0/65); „Profese *“ (ikona +, placeholder „např. Kuchař, Asistentka“, počítadlo 0/5) |
| Kde se práce vykonává ( místo práce ) * | select s ikonou pin „- Vyberte místo práce -“ a šipkou |
| Popis nabídky * | velká dashed zóna s ikonou + „Přidat popis nabídky“ (otevře textový editor) |
| Nastavení a parametry práce * | „Pracovní úvazek *“ – dva velké rádiové boxy „Plný úvazek“ (vybraný) a „Částečný úvazek/Brigáda“; „Smluvní vztah *“ (placeholder „Pracovní smlouva, Živnostenský list, Dohoda atp.“); „Směnnost a styl práce“ (placeholder „Flexibilní pracovní doba, Noční provoz, Možnost napracovat hodiny, Práce o víkendu/svátcích atp.“); „Práce vhodná i pro“ (placeholder „Studenti, Důchodci, OZP atp.“); „Zajištěné ubytování“ (select, výchozí „Ne“) |
| Vzdělání a praxe uchazeče | „Požadované minimální vzdělání *“ (select s ikonou školy, placeholder „- Vyberte požadované vzdělání -“); „Požadovaná minimální délka praxe“ – segmentované knoflíky: Nezáleží (vybraný) / 3 měsíce / 6 měsíců / 1 rok / 3 roky / 5 let |
| Znalost jazyků | „Čeština *“ (select „- Vybrat -“) |
| Řidičské oprávnění | „Požadované řidičské oprávnění“ (placeholder „A, B, C1 atp.“); checkbox „Požadujeme profesní průkaz způsobilosti řidiče“ |
| Nabízená mzda a benefity * | „Zobrazení mzdy *“ – segmentované knoflíky „Částka od“ (vybraný) / „Rozpětí“ / „Přesná částka“; „Mzda *“ – input „Částka od“, select měny „Kč“, select období „Měsíc“; checkbox „Skrýt mzdu v inzerátu“; „Benefity“ (placeholder „Brainstorm na prezentaci atp.“ – v mockupu zkomolené) |
| Inzerent a kontakt | „Inzerent *“ (select s kartou KFC / Amrest a.s.); „Kontaktní osoba *“ (select s kartou Zuzana Omáčková, zuzana.omackova@microsoft.cz, +420 789 456 123); „Způsob kontaktu *“ – checkbox „Email“ (popis „Uchazeč může odpovědět přes kontaktní formulář odpovědí. Email není viditelný. Odpověď najdete u jednotlivých nabídek nebo v sekci odpovědí. Informaci o nové odpovědi zasíláme na email kontaktní osoby“) a checkbox „Telefon“ (zaškrtnutý; popis „Uchazeč může reagovat na nabídku prostřednictvím telefonního čísla“); textarea „Poznámka např. Volejte ve všední dny od 9:00 do 17:00“ |

Pozn.: v podrobných stránkách (Základní údaje, Kde se práce vykonává, Nastavení a parametry práce, Vzdělání a praxe, Znalost jazyků, Řidičské oprávnění) jsou další modální výběry a pole (viz jejich vlastní poznámky).

## Pravidla a validace
- Povinné položky musí být vyplněné před uložením i před inzercí – různé seznamy povinných položek před uložením (Název pozice, Kontaktní osoba) a před inzercí (Profese, Kde se práce vykonává, Mzda) – viz Modální okna.
- Dostupnost tlačítek se řídí stavem nabídky – viz Stavy a pravidla.
- Uložit je nedostupné, pokud nebyly provedeny žádné změny.
- Při odchodu ze stránky s neuloženými změnami se zobrazí potvrzení „Všechna neuložená data budou ztracena“.
- Uložení může selhat (kód chyby 0x200B) → nabídne Opakovat.
- Při odchodu bez změn se potvrzení nezobrazí a přejde se rovnou na výběr inzerce (viz Modální okna).

## Navigace a vazby
- Otevíráno z výpisu nabídek tlačítkem „+ Nová nabídka“.
- Odkazy na sekce/stránky: Základní údaje, Kde se práce vykonává, Popis nabídky, Nastavení a parametry práce, Vzdělání a praxe, Jazyky (Znalost jazyků), Řidičské oprávnění a vozidlo uchazeče, Mzda a benefity, Inzerent a kontakt, Modální okna, Stavy a pravidla, Inzerce.
- Kam vede: Náhled nabídky, Uložit → potvrzení „Změny byly uloženy“ s „Přejít na výpis“, Inzerovat → výběr inzerce, odchod → varovný modál / rovnou výběr inzerce.

## Data a entity
Nabídka: název pozice (max 65 znaků), profese (max 5), místo práce, popis, pracovní úvazek (+ počet hodin u částečného), smluvní vztah, směnnost/organizace práce, práce vhodná i pro, zajištěné ubytování, požadované vzdělání, minimální délka praxe, znalost jazyků + úrovně, řidičské oprávnění, profesní průkaz, vlastní vozidlo + druhy vozidla, zobrazení mzdy/částka/období/měna/skrytí mzdy, benefity, inzerent, kontaktní osoba, způsob kontaktu (e-mail/telefon), poznámka ke kontaktu, stav nabídky.

## Obrázky (co na nich skutečně je)
1. **Nová nabídka – celý formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/nova-cely-formular.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nova-cely-formular.png
   Celá dlouhá stránka: hlavička ActiJobs + uživatel „frantisek.novak“, breadcrumb „ActiJobs - ActiJobs - Nová nabídka“, 9 bílých karet sekcí (Základní údaje *, Kde se práce vykonává ( místo práce ) *, Popis nabídky *, Nastavení a parametry práce *, Vzdělání a praxe uchazeče, Znalost jazyků, Řidičské oprávnění, Nabízená mzda a benefity *, Inzerent a kontakt), dole lišta Náhled / Uložit / Inzerovat a patička. Potvrzuje text ve struktuře sekcí a akcí. Rozchází se: (a) text uvádí akci „VIP Plus“, screenshot ji neobsahuje; (b) text názvy sekcí „Vzdělání a praxe“, „Jazyky“, „Řidičské oprávnění a vozidlo uchazeče“, „Mzda a benefity“ vs screenshot „Vzdělání a praxe uchazeče“, „Znalost jazyků“, „Řidičské oprávnění“, „Nabízená mzda a benefity *“; (c) na screenshotu chybí v sekci Řidičské oprávnění pole „Vlastní vozidlo uchazeče“ a v Znalosti jazyků další jazyky (jen Čeština); (d) popis „Popis nabídky“ je na screenshotu jen dashed placeholder „Přidat popis nabídky“ (editor se otevře po kliknutí).

## Rozpory a otevřené otázky
- Chybí tlačítko „VIP Plus“ na screenshotu celého formuláře (text ho uvádí jako akci); není jasné, zda je samostatné, nebo jen v jiném stavu/úpravě.
- Odlišné názvy sekcí mezi textem a screenshotem (Vzdělání a praxe vs Vzdělání a praxe uchazeče; Jazyky vs Znalost jazyků; Řidičské oprávnění a vozidlo uchazeče vs Řidičské oprávnění; Mzda a benefity vs Nabízená mzda a benefity).
- „Nová nabídka – stránka“ popisuje zároveň „úpravu“? Text řeší jen novou nabídku, ale lišta akcí se mění podle stavu (Aktivní → Zvýhodnit, Blokovaná → Odblokovat inzerci) – řešeno na stránce Stavy a pravidla.
- Na screenshotu je u „Benefity“ zkomolený placeholder („Brainstorm na prezentaci atp.“) – mockup.
- „V Inzerent a kontakt“ screenshot ukazuje selecty Inzerent/Kontaktní osoba a Způsob kontaktu; stránka „Inzerent a kontakt“ v batchi není, podrobnosti jinde.
- Chybí popis chování validace přímo v polích (inline chyby) vs jen souhrnný modál povinných položek.

## Poznámka pro kroková vizualizace
- `Výpis nabídek` → klik „+ Nová nabídka“ → `Nová nabídka – stránka (9 sekcí)`.
- `Nová nabídka` → vyplnění sekcí → `Sekce 1 Základní údaje` → `Sekce 2 Kde se práce vykonává` → `Sekce 3 Popis nabídky` → `Sekce 4 Nastavení a parametry práce` → `Sekce 5 Vzdělání a praxe` → `Sekce 6 Znalost jazyků` → `Sekce 7 Řidičské oprávnění` → `Sekce 8 Nabízená mzda a benefity` → `Sekce 9 Inzerent a kontakt`.
- `Nová nabídka` → klik „Náhled“ → `Náhled nabídky / Náhled konceptu`.
- `Nová nabídka` → klik „Uložit“ → [chybí povinné?] → `Modál Povinné položky (před uložením)` → OK; [jinak] → `Modál Uložit do konceptů` → Uložit → `Modál Uložit změny (Změny byly uloženy)` → Zavřít / Přejít na výpis.
- `Ukládání selže` → `Modál Chyba: (0x200B)` → Opakovat.
- `Nová nabídka` → klik „Inzerovat“ → [chybí povinné?] → `Modál Povinné položky (před inzercí)`; [jinak] → `Modál Inzerovat` → „Uložit a přejít“ → `Výběr inzerce`.
- `Nová nabídka (neuložené změny)` → odchod → `Modál Odejít ze stránky` → Odejít / Zůstat.

## Tooling potřeba v Atrium
- Dlouhý jednostránkový formulář s 9 kotvami/sekcemi, farebnými povinnými hvězdičkami a počítadly znaků (0/65, 0/5).
- Dynamické podmíněné sekce (Úvazek → počet hodin; typ práce → adresa/cestování; Mzda → částka/rozpětí).
- Sticky/patiční lišta akcí řízená stavem nabídky a dirty-state (Uložit disabled bez změn) + unsaved-changes guard.
- Modální systém (povinné položky, uložení, chyba, odchod, inzerce) a napojení na stavový automat.
- Sekce-specifické modály s vyhledáváním a vícevýběrem (profese, smluvní vztah, směnnost, jazyky, ŘP, vozidla).
