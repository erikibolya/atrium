# Odblokování nabídky

- **ID:** `business/nabidky-4To/odblokovani-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/odblokovani-nabidky
- **Důvěryhodnost:** střední — 10 screenshotů věrně dokumentuje dvoukrokový proces, ale na stránce je výslovně uveden rozpor s novějším mockupem FF Náhled nabídky (zjednodušený dialog s jinými názvy) a s vlastním popisem „bez práva“.

## Shrnutí
Proces odblokování nabídky, kterou administrátor zablokoval. Žádost podává uživatel s právem odblokování; proces může převzít jiný uživatel nebo administrátor. Sestává z modalu Možnosti → zahájení procesu (potvrzení) → formuláře žádosti (kroky řešení, poznámka, potvrzení) → odeslání žádosti → převzetí procesu / administrátorský zásah. Žádost může trvat až 48 hodin a do vyřízení nelze nabídku upravovat (resp. pouze přebírající uživatel).

## Aktéři a oprávnění
- **Uživatel s právem požádat o odblokování** – vidí v Možnostech „Odblokovat nabídku“; může zahájit proces a odeslat žádost.
- **Uživatel bez práva** – položka „Odblokovat nabídku“ v Možnostech chybí.
- **Jiný uživatel**, který proces převezme – je uveden jako uživatel, který může nabídku upravovat; ostatní vidí, že nabídka je v procesu odblokování.
- **Administrátor** – může odblokování a opravu nabídky převzít (potvrzovacím checkboxem); tiket v Adminu.
- Blokovanou nabídku nelze upravovat, dokud proces/schválení neprojde (zadání: přes tiket v Adminu).

## Obrazovky a stavy
Všechny dialogy mají hlavičku „Odblokování nabídky“ (s výjimkou Možností) a tyrkysové kulaté X vpravo nahoře. Blok „Obchodní zástupce“ obsahuje ikonu místa „Kocourkova 456/16, Jihlava“ a ikonu uživatele „Vendelín Pizděc“; „Důvod pozastavení: Vulgární slova v textu“.
1. **Možnosti – uživatel s právem odblokovat** (obr. 1, `blk-02-moznosti-uzivatel-s-pravem.png`)
   - Položky: „Odblokovat nabídku“ (ikona fajfky v kroužku), „Náhled“, „Upravit“ (aktivní), „Zvýhodnit“ zešedlé s „Dokud neobnovíte inzerci není možné ji zvýhodnit“, „Odpovědi“ (badge 56 neposouzených), „Kopírovat“ zešedlé s „…ji kopírovat“, „Ukončit“ zešedlé s „…ji ukončit“. Texty jsou v této variantě šedé (v variantě na stránce Možnosti oranžové).
2. **Možnosti – uživatel bez práva odblokovat** (obr. 2, `blk-03-moznosti-bez-prava.png`)
   - „Odblokovat nabídku“ chybí. „Náhled“ aktivní, „Upravit“ zešedlé s „Dokud inzerci neschváleníme není možné ji upravit“, „Zvýhodnit“ zešedlé s „…ji zvýhodnit“, „Odpovědi“ aktivní (badge 56), „Kopírovat“/„Ukončit“ zešedlé s texty „Dokud inzerci neschváleníme není možné ji …“.
3. **Zahájení procesu** (obr. 3 `blk-01-odblokovani-default.png`, obr. 4 `blk-04-odblokovani-potvrzeni.png`)
   - Blok „Obchodní zástupce“ (adresa, „Vendelín Pizděc“), „Důvod pozastavení: Vulgární slova v textu“.
   - Text „Pro zahrání procesu odblokování nabídky, přejděte na další krok.“ (resp. „Pro zahájení procesu odblokování nabídky, přejděte na další krok.“) a fialový text „Pokyny k řešení situace uvidíte v následujícím kroku“.
   - Oranžový checkbox s varovnou trojúhelníkovou ikonou: „Potvrzuji, že chci začít proces odblokování nabídky a uvědomuji si, že do konce procesu ji nebude moci nikdo jiný upravovat.“
   - Dole tlačítka „Zavřít“ (bílé) a „Zahájit proces“ (neaktivní světle tyrkysové bez zaškrtnutí, aktivní tyrkysové po zaškrtnutí – obr. 4).
4. **Formulář žádosti** (obr. 5, `blk-05-odblokovani-zadost.png`)
   - Stejný blok „Obchodní zástupce“ a „Důvod pozastavení“.
   - „Řešení:“ – odrážky s tyrkysovými tečkami: „Upravte nevhodný obsah v nabídce“ + odkaz „Přejít na úpravu nabídky >“; „Potvrďte, že jste odstranili důvod blokace nabídky“; „Klikněte na tlačítko »Odeslat žádost«“; „Pokud bude při naší kontrole vše v pořádku bude nabídka odblokována a inzerce spuštěna tam kde skončila“.
   - Fialový text „Tato akce může trvat až 48 hodin, do vyřízení žádosti nebude možné nabídku upravovat“.
   - Pole „Poznámka“ – velká textarea (prázdná).
   - Oranžový checkbox s trojúhelníkem: „Potvrzuji, že jsem odstranil důvody blokace nabídky“.
   - Tlačítka „Zpět“ / „Odeslat žádost“ (aktivní po zaškrtnutí).
5. **Žádost odeslána** (obr. 6, `blk-06-zadost-odeslana.png`)
   - Zelený kruh s fajfkou, text „Žádost o odblokování této nabídky byla úspěšně odeslána“, tučně „Obchodní zástupce“, tlačítko „Ok“.
6. **Převzetí procesu jiným uživatelem** (obr. 7, `blk-07-proces-prevzeti-jiny-uzivatel.png`)
   - Text „Nabídka je v procesu odblokování. Nabídku může upravovat pouze tento uživatel“, tučně „František Omáčka“, tlačítko „Ok“.
7. **Převzetí administrátorem** (obr. 8 `blk-08-prevzeti-admin.png`, obr. 9 `blk-09-prevzeti-admin-potvrzeno.png`)
   - Stejný text o procesu a uživateli „František Omáčka“, fialový text „Jako administrátor můžete odblokování a opravu nabídky převzít.“
   - Oranžový checkbox: „Potvrzuji, že chci převzít proces odblokování nabídky František Omáčka již nebude moct řešit odblokování této nabídky“.
   - Tlačítka „Zavřít“ / „Převzít“ (po zaškrtnutí aktivní tyrkysové).
8. **Zablokovaná nabídka – upozornění** (obr. 10, `blk-10-nabidka-zablokovana.png`)
   - Růžový kruh s ikonou zákazu, text „Nabídka je zablokována.“ a „Přejete si přejít na proces odblokování nabídky ?“, tlačítka „Zavřít“ / „Přejít“ (tyrkysové).

## Uživatelský průběh (kroky)
1. Uživatel s právem otevře Možnosti u blokované nabídky → klikne „Odblokovat nabídku“ (nebo přichází z hlášky „Nabídka je zablokována“ tlačítkem „Přejít“) → otevře se dialog „Odblokování nabídky – zahájení“.
2. Dialog ukáže obchodní zástupce, důvod pozastavení, pokyn přejít na další krok. Tlačítko „Zahájit proces“ je neaktivní, dokud uživatel nezaškrtne „Potvrzuji, že chci začít proces odblokování nabídky a uvědomuji si, že do konce procesu ji nebude moci nikdo jiný upravovat.“
3. Po zaškrtnutí a kliknutí „Zahájit proces“ → přejde na krok „Formulář žádosti“ s pokyny „Řešení“ (4 kroky, odkaz „Přejít na úpravu nabídky >“), upozorněním „Tato akce může trvat až 48 hodin, do vyřízení žádosti nebude možné nabídku upravovat“, polem „Poznámka“ a checkboxem „Potvrzuji, že jsem odstranil důvody blokace nabídky“.
4. Uživatel opraví nabídku, zaškrtne potvrzení, případně vyplní poznámku a klikne „Odeslat žádost“ (tlačítko aktivní po zaškrtnutí; „Zpět“ se vrací na krok 1).
5. Systém žádost odešle → dialog „Žádost o odblokování této nabídky byla úspěšně odeslána“ + „Obchodní zástupce“ → „Ok“.
6. Do vyřízení (až 48 hodin) nelze nabídku upravovat. Pokud proces převezme jiný uživatel, ten vidí dialog „Nabídka je v procesu odblokování. Nabídku může upravovat pouze tento uživatel“ + jméno přebírajícího.
7. Administrátor vidí stejný stav + „Jako administrátor můžete odblokování a opravu nabídky převzít.“ → zaškrtne „Potvrzuji, že chci převzít proces odblokování nabídky František Omáčka již nebude moct řešit odblokování této nabídky.“ → tlačítko „Převzít“ se aktivuje → převezme proces.
8. Při pokusu o práci se zablokovanou nabídkou se ukáže hláška „Nabídka je zablokována. Přejete si přejít na proces odblokování nabídky?“ → „Zavřít“ / „Přejít“ → „Přejít“ vede na proces odblokování.
9. Bez práva odblokovat: v Možnostech položka „Odblokovat nabídku“ chybí, ostatní akce nedostupné (Náhled, Odpovědi aktivní).

## Formuláře, pole a tabulky
- **Checkbox (krok 1):** „Potvrzuji, že chci začít proces odblokování nabídky a uvědomuji si, že do konce procesu ji nebude moci nikdo jiný upravovat.“ (povinný).
- **Checkbox (krok 2):** „Potvrzuji, že jsem odstranil důvody blokace nabídky“ (povinný).
- **Poznámka:** textarea (nepovinná? není označeno).
- **Checkbox (admin):** „Potvrzuji, že chci převzít proces odblokování nabídky František Omáčka již nebude moct řešit odblokování této nabídky“ (povinný pro Převzít).
- **Tlačítka:** Zavřít / Zahájit proces; Zpět / Odeslat žádost; Ok; Zavřít / Převzít; Zavřít / Přejít.
- **Info bloky:** Obchodní zástupce (adresa, kontakt), Důvod pozastavení, Řešení (4 odrážky), 48h upozornění.

## Pravidla a validace
- Bez zaškrtnutí potvrzení nelze v procesu pokračovat (Zahájit proces neaktivní).
- Žádost může trvat až 48 hodin.
- Do vyřízení žádosti nelze nabídku upravovat (pouze přebírající uživatel).
- Proces může převzít jiný uživatel nebo administrátor; převzetím dosavadní řešitel ztrácí možnost pokračovat.
- Oprávnění: „Odblokovat nabídku“ jen uživatel s právem; bez práva položka chybí a akce jsou nedostupné.
- Schvalovací proces probíhá skrze tikety v Adminu (zadání).
- Poznámka k variantě dialogu: novější mockup FF Náhled nabídky má zjednodušený dialog s jediným potvrzením „Opravdu si přejete zažádat o odblokování nabídky a spuštění dokončení její inzerce?“ a tlačítky „Zpět“ / „Odblokovat inzerci“; dokumentace popisuje úplný dvoukrokový proces. Doporučení: ponechat dvoukrokový proces a sjednotit názvy na „Odblokovat nabídku“ a „Odeslat žádost“.

## Navigace a vazby
- Vstup: Možnosti u blokované nabídky → „Odblokovat nabídku“; hláška „Nabídka je zablokována“ → „Přejít“.
- Odkaz v kroku 2: „Přejít na úpravu nabídky >“ → editor nabídky.
- Související: Proces blokace, Možnosti podle stavu, Výpis blokovaných.
- Admin: tiket / schvalovací proces.

## Data a entity
- Nabídka – stav blokace, důvod pozastavení („Vulgární slova v textu“), obchodní zástupce (jméno, adresa), kontaktní uživatel, poznámka žádosti, čas odeslání, stav procesu (zahájen, žádost odeslána, převzato uživatelem/adminem), lhůta 48 h, tiket v Adminu, oprávnění odblokovat.
- Uživatel – jméno (František Omáčka, Vendelín Pizděc).

## Obrázky (co na nich skutečně je)
1. **Možnosti – uživatel s právem odblokovat** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/blk-02-moznosti-uzivatel-s-pravem.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-02-moznosti-uzivatel-s-pravem.png – Možnosti s „Odblokovat nabídku“, Náhled, Upravit aktivní, Zvýhodnit/Odpovědi/Kopírovat/Ukončit, šedé texty disabled. Potvrzuje text; liší se barvou disabled textů od obr. na stránce Možnosti (tam oranžové).
2. **Možnosti – uživatel bez práva odblokovat** – `.../blk-03-moznosti-bez-prava.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-03-moznosti-bez-prava.png – bez „Odblokovat nabídku“, Náhled a Odpovědi aktivní, Upravit/Zvýhodnit/Kopírovat/Ukončit disabled. Rozchází se s textem „všechny akce jsou nedostupné“ (Náhled a Odpovědi aktivní) a s Procesem blokace (Upravit prý zůstává dostupné).
3. **Odblokování nabídky – zahájení** – `.../blk-01-odblokovani-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-01-odblokovani-default.png – dialog s obchodním zástupcem, důvodem pozastavení, nezaškrtnutým oranžovým checkboxem a neaktivním „Zahájit proces“. Potvrzuje text.
4. **Odblokování nabídky – potvrzeno** – `.../blk-04-odblokovani-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-04-odblokovani-potvrzeni.png – checkbox zaškrtnutý, „Zahájit proces“ aktivní. Potvrzuje text.
5. **Odblokování nabídky – formulář žádosti** – `.../blk-05-odblokovani-zadost.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-05-odblokovani-zadost.png – kroky „Řešení“, fialová 48h informace, textarea Poznámka, checkbox, Zpět/Odeslat žádost. Potvrzuje text.
6. **Žádost odeslána** – `.../blk-06-zadost-odeslana.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-06-zadost-odeslana.png – success modal „Žádost o odblokování této nabídky byla úspěšně odeslána“ + Ok. Potvrzuje text.
7. **Převzetí procesu jiným uživatelem** – `.../blk-07-proces-prevzeti-jiny-uzivatel.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-07-proces-prevzeti-jiny-uzivatel.png – info „Nabídka je v procesu odblokování. Nabídku může upravovat pouze tento uživatel“, František Omáčka, Ok. Potvrzuje text.
8. **Převzetí administrátorem** – `.../blk-08-prevzeti-admin.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-08-prevzeti-admin.png – admin text, checkbox, neaktivní Převzít. Potvrzuje text.
9. **Převzetí administrátorem – potvrzeno** – `.../blk-09-prevzeti-admin-potvrzeno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-09-prevzeti-admin-potvrzeno.png – checkbox zaškrtnutý, Převzít aktivní. Potvrzuje text.
10. **Nabídka je zablokována** – `.../blk-10-nabidka-zablokovana.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/blk-10-nabidka-zablokovana.png – dialog s ikonou zákazu, „Nabídka je zablokována. Přejete si přejít na proces odblokování nabídky?“, Zavřít/Přejít. Potvrzuje text.

## Rozpory a otevřené otázky
- Novější mockup FF Náhled nabídky má zjednodušený jedno-krokový dialog „…Odblokovat inzerci“ místo dvoukrokového procesu – zdokumentovaný rozpor, doporučeno ponechat dvoukrokový.
- Vlastní text stránky: „Výsledek: bez práva položka Odblokovat nabídku chybí a všechny akce jsou nedostupné“ vs. screenshot i text stránky Možnosti: Náhled a Odpovědi zůstávají aktivní, Upravit je nedostupné. Proces blokace naopak tvrdí, že Upravit zůstává dostupné.
- Drobné překlepy v UI: „Pro zahrání procesu…“ na obr. 3 (správně „zahájení“), „Přejít na úpravu nabídky >“; „František Omáčka“ vs. v Možnostech „Vendelín Pizděc“ (různé příklady).
- Není popsána validace/chyba při neúspěšném odeslání žádosti, ani co se stane po schválení/neschválení (viz Výpis blokovaných – stav „nebylo schváleno“).
- Není jasné, zda je pole Poznámka povinné, ani zda je vázané na změnu nabídky.
- Chybí popis administrátorského prostředí (tiket) – odkazováno jen v zadání.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Možnosti (blokovaná, s právem) → Odblokovat nabídku` / `Hláška „Nabídka je zablokována“ → Přejít`.
- `Dialog Zahájení → checkbox „Potvrzuji, že chci začít proces…“ → Zahájit proces` (disabled bez checkboxu).
- `Formulář žádosti: Řešení → odkaz Přejít na úpravu nabídky → Poznámka → checkbox „Potvrzuji, že jsem odstranil důvody blokace“ → Odeslat žádost`; `Zpět → Zahájení`.
- `Odesláno → Success modal „Žádost… úspěšně odeslána“ → Ok → stav „v procesu odblokování“ (48 h, nelze upravovat)`.
- `Jiný uživatel převezme → info modal „…pouze tento uživatel“ → Ok`.
- `Administrátor → checkbox převzetí → Převzít → převzal proces`.
- `Možnosti (bez práva): bez Odblokovat nabídku; Náhled/Odpovědi aktivní; ostatní disabled`.
- Varianta dle novějšího mockupu: `Dialog „Opravdu si přejete zažádat o odblokování…“ → Zpět | Odblokovat inzerci`.

## Tooling potřeba v Atrium
Vícekrokový modal/wizard se stavem (disabled tlačítka vázaná na checkbox), formulář s textarea a odkazy na editor nabídky, success/info dialogy, model vlastnictví procesu (kdo převzal → jen ten může upravovat), administrátorská role s převzetím, tiketová evidence, časovače 48 h, oprávnění „může odblokovat“, verzování dialogu (dvoukrokový vs. zjednodušený).

