# Náhled nabídky

- **ID:** `business/nabidky-4To/nahled-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nahled-nabidky
- **Důvěryhodnost:** vysoká (ucelený text + 11 screenshotů; některé screenshoty jsou ale mockupy se zjevným duplicitním/placeholder obsahem a liší se v hlavičce/patičce od textu)

## Shrnutí
Náhled nabídky je full modální okno otevírané ikonou lupy na kartě nabídky ve výpisu („Nabídky“ v Business prostředí). Vypadá stejně jako veřejný detail nabídky, který vidí uchazeč na veřejné stránce – jde o jednu sdílenou komponentu, nesmí vzniknout druhá verze. Slouží k rychlé kontrole nabídky (včetně rozpracovaného konceptu a blokované nabídky) bez opuštění výpisu. Dole v patičce má tlačítko „••• Možnosti“, které otevře akce podle stavu nabídky.

## Aktéři a oprávnění
- Přihlášený uživatel firmy/inzerent v Business sekci (výpis „Nabídky“; v hlavičce je uživatelský chip „frantisek.novak“).
- Náhled je jen pro čtení – v náhledu nelze editovat. Akce se dělají přes „Možnosti“.
- V okně „Možnosti“ otevřeném z náhledu chybí položka „Náhled“ (protože už v náhledu jste) – viz stránka Možnosti podle stavu.
- „Možnosti“/akce se řídí stavem nabídky (Aktivní, Neaktivní, Koncept, Blokovaná) a oprávněním (např. odblokování).

## Obrazovky a stavy
Komponenty společné pro všechny stavy (dokládá obr. 1, 2, 7):
- Full modální okno přes celou plochu, bílá karta, nahoře hlavička s titulem vlevo a kulatým teal zavíracím tlačítkem s bílým X vpravo nahoře. Patička je oddělená linkou, uprostřed tlačítko s ikonou tří teček „••• Možnosti“ (bílý button, teal text).
- Pod hlavičkou stavový proužek s barevnou čtvereční značkou a textem (např. „Nabídka byla naposledy inzerovaná 15.03.2023 - 14.04.2023“ fialový čtverec / „Nabídka je inzerovaná do 15.03.2023 (12dní)“ teal čtverec).
- Bílá karta nabídky: název pozice (tučně), oddělovač, hlavička inzerenta (logo nebo placeholder budovy, název firmy „KFC“, „Amrest a.s.“, „Přímý zaměstnavatel“).
- Levý sloupec ikon + label, pravý sloupec hodnota:
  - „Typ práce“ → „Práce na stálém pracovišti“ + teal odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“ (jen u pravidelného pracoviště s doplňky)
  - „Místo pracoviště“ → „Vršovická 150/56, Vršovice - Praha 10“
  - „Plat“ → „30 000 - 50 000 Kč“ (tučně)
  - „Pracovní úvazek“ → „Plný úvazek“
  - „Smluvní vztah“ → „Pracovní smlouva“
  - „Směnnost“ → „Krátký/dlouhý týden, Dvousměnný provoz“
  - „Vhodné i pro“ → „Student, Důchodce“
  - „Ubytování“ → „Ano ( Zajištěné a hrazené )“
  - „Zařazeno“ → „Administrativa, Asistentka“
- Sekce „Znalosti a zkušenosti“ (šedý pás s ikonou hvězdy): „Vzdělání“ → štítek „Středoškolské“; „Minimální praxe“ → štítek „3 měsíce“; „Požadované jazyky“ → štítky „Čeština / Mírně pokročilý (B2)“, „Angličtina / Mírně pokročilý (B2)“; „Jazyky výhodou“ → štítky „Němčina“, „Italština“; „Požadované řidičské oprávnění“ → štítek „Skupina B / Osobní automobil“.
- Sekce „Benefity“ (šedý pás s ikonou palce): zaškrtnuté teal checkboxy „13.plat“, „Auto i pro soukromé účely“, „Příspěvek na sport“ (ve screenshotu jsou benefity omylem vypsané 2× ve dvou sloupcích – mockup artefakt).
- Sekce „Popis nabídky“ (šedý pás s ikonou dokumentu): nadpisy „Co vás čeká“ a „Co požadujeme“ s odrážkami.
- Sekce „Inzerent a kontakt“ (šedý pás): vlevo karta inzerenta (ikona budovy, „KFC / Amrest a.s.“), vpravo karta kontaktní osoby (ikona uživatele, „Evelína Šikovná / Kontaktní osoba“).

Stavy/varianty:
1. **Náhled bez loga** (obr. 1, 7): placeholder ikona budovy místo loga; proužek „Nabídka byla naposledy inzerovaná 15.03.2023 - 14.04.2023“ (fialový čtverec); bez štítků Horká nabídka/tip.
2. **Náhled s logem a významným zaměstnavatelem** (obr. 2): logo KFC (červené), u firmy navíc fialový čtvereček a „Významný inzerent“; vpravo nahoře štítky „tip“ (světle teal) a „Horká nabídka“ (tmavě magenta/fialová); proužek „Nabídka je inzerovaná do 15.03.2023 (12dní)“.
3. **Náhled konceptu** (obr. 3): titulek hlavičky je „Náhled konceptu“; nevyplněné povinné položky jsou červeně kurzívou „Povinná položka“ – u řádků „Typ a místo výkonu práce“ (spojený řádek místo Typ práce + Místo pracoviště), „Plat“, „Pracovní úvazek“, „Smluvní vztah“, „Zařazeno“; sekce Znalosti a zkušenosti: „vzdělání“ (malé v) = „Povinná položka“, „Minimální praxe“ = štítek „Nezáleží“; sekce Popis nabídky obsahuje jen červené „Povinná položka“; chybí sekce Benefity a Požadované jazyky/řidičské oprávnění; Inzerent a kontakt vyplněn (KFC, Evelína Šikovná). Titulek pozice „Asistentka administrativy“.
4. **Místo práce – Práce na pravidelném pracovišti** (obr. 4, detail obr. misto-prace-pravidelne): řádky „Typ práce“ = „Práce na stálém pracovišti“ s teal odrážkami „Částečně z domova/online“ a „Částečně vyžaduje cestování“; „Místo pracoviště“ = adresa.
5. **Místo práce – Práce vyžadující cestování** (obr. 5, misto-prace-cestovani): „Typ práce“ = „Vyžaduje cestování / Práce s klienty v terénu“; „Lokality výkonu práce“ (ikona auta) = „Praha, Středočeský kraj“; „Výjezdní místo/Pobočka/Kancelář“ = „Vršovická 150/56, Vršovice - Praha 10“.
6. **Místo práce – Práce z domova** (obr. 6, misto-prace-domov): jediný řádek „Typ a místo výkonu práce“ = „Z domova“.
7. **Blokovaná nabídka** (obr. 7, zablokovana-page): nad kartou červený (světle růžový) banner: červená ikona zákazu, „Nabídka byla zablokována 12.3.2024“, druhý řádek „Důvody a řešení blokace  naleznete zde“ (teal odkaz), třetí řádek „Zbývá 10 dní do automatického ukončení inzerce“ (10 dní červeně). Zbytek karty je stejný jako běžný náhled (bez loga, placeholder budovy).
8. **Bannery dalších stavů blokace** (obr. 8–11, samostatné výřezy bannerů):
   - odblokování neschváleno (stav-blokace-1): světle růžový banner, červená ikona zákazu, „Odblokování nabídky nebylo schváleno ke dni 12.11.2024“, „Důvody a řešení blokace  naleznete zde“, „Zbývá 10 dní do automatického ukončení inzerce“.
   - odesláno ke schválení (stav-blokace-2): oranžový banner, oranžová ikona otazníku, „Nabídka byla odeslána ke schválení odblokování 15.03.2024“, „Schvalování může trvat až 48 hodin. Do vyřízení nebude možné nabídku upravovat.“
   - zablokována (stav-blokace-3): světle růžový banner, „Nabídka byla zablokována 12.3.2024“, „Důvody a řešení blokace  naleznete zde“, „Nabídku není možné inzerovat dokud nebude úspěšně odblokována“.
   - odblokování neschváleno, nelze inzerovat (stav-blokace-4): „Odblokování nabídky nebylo schváleno ke dni 12.11.2024“, odkaz, „Nabídku není možné inzerovat dokud nebude úspěšně odblokována“ (bez odpočtu).

## Uživatelský průběh (kroky)
1. Uživatel je ve výpisu nabídek (karta nabídky ve výpisu) → klikne na ikonu lupy na kartě → systém otevře full modální okno s náhledem nabídky (stejná komponenta jako veřejný detail).
2. V náhledu se podle stavu nabídky zobrazí obsah a případný stavový proužek/banner:
   - Koncept → nevyplněné povinné položky červeně „Povinná položka“.
   - Aktivní → proužek s dobou inzerce („Nabídka je inzerovaná do … (Xdní)“) nebo poslední inzercí.
   - Blokovaná → červený banner s datem blokace, odkazem na důvody/řešení a odpočtem do automatického ukončení; pokud běží žádost o odblokování → oranžový banner „Nabídka byla odeslána ke schválení odblokování …“ s info o 48 hodinách a zákazem úprav; pokud bylo odblokování neschváleno → červený banner „Odblokování nabídky nebylo schváleno ke dni …“.
3. Uživatel klikne na odkaz „naleznete zde“ v banneru → přechod na důvody a řešení blokace (blíže nespecifikováno na této stránce).
4. Uživatel klikne na „••• Možnosti“ v patičce → otevře se okno s akcemi podle stavu nabídky (v tomto okně chybí položka „Náhled“).
5. Uživatel zavře náhled křížkem vpravo nahoře → návrat do výpisu nabídek.
6. Vývojová poznámka: náhled používá stejnou komponentu jako detail nabídky na veřejné stránce – nemá vzniknout druhá verze.

## Formuláře, pole a tabulky
Tabulka „Struktura náhledu“ (Sekce | Obsah – příklad z podkladů):
| Sekce | Obsah (příklad) |
|---|---|
| Název pozice | Asistentka sekretariátu generálního ředitele |
| Plat | 30 000 – 50 000 Kč |
| Pracovní úvazek | Plný úvazek |
| Zařazeno | Administrativa, Asistentka |
| Ubytování | Ano (zajištěné a hrazené) |
| Vhodné i pro | Student, Důchodce |
| Smluvní vztah | Pracovní smlouva |
| Vzdělání / Minimální praxe | Středoškolské / 3 měsíce |
| Směnnost | Krátký/dlouhý týden, Dvousměnný provoz |
| Požadované jazyky | Angličtina B2, Čeština B2, Němčina, Italština |
| Benefity | 13. plat, Auto i pro soukromé účely, Příspěvek na sport |
| Typ práce | Práce na stálém pracovišti |
| Místo pracoviště | Vršovická 150/56, Vršovice – Praha 10 |
| Požadované řidičské oprávnění | Skupina B, Osobní automobil |
| Kontaktní osoba | Evelína Šikovná (Amrest a.s., KFC) |
| Popis nabídky | Co vás čeká / Co požadujeme |

Interaktivní prvky: ikona lupy na kartě (otevření), X vpravo nahoře (zavření), odkaz „naleznete zde“ v banneru, tlačítko „••• Možnosti“ v patičce.

## Pravidla a validace
- Náhled je read-only zobrazení stejné komponenty jako veřejný detail nabídky (jediná verze komponenty).
- Bannery blokace se mění podle fáze procesu: blokováno / odesláno ke schválení / neschváleno; vždy obsahují odkaz na důvody a řešení.
- Odpočet „Zbývá 10 dní do automatického ukončení inzerce“ = po blokaci běží čas do automatického ukončení inzerce; při žádosti o odblokování se místo odpočtu zobrazí informace o 48hodinovém schvalování (a po dobu vyřízení nelze nabídku upravovat); po neschválení se zobrazí datum rozhodnutí, případně opět odpočet.
- Z náhledu otevřené „Možnosti“ neobsahují položku „Náhled“.

## Navigace a vazby
- Zdroj: karta nabídky ve výpisu `Výpis nabídek` (ikona lupy).
- Odtud: modal „Možnosti podle stavu“; odkaz na „důvody a řešení blokace“; související stránky `Stavy nabídky`, `Možnosti podle stavu`, `Výpis nabídek`.
- Stejná komponenta je použita na veřejném detailu nabídky (Public).

## Data a entity
Nabídka (inzerát) s atributy: název pozice, typ práce (+ doplňky práce z domova / cestování), místo pracoviště / lokality výkonu práce / výjezdní místo / „Z domova“, plat, pracovní úvazek, smluvní vztah, směnnost, vhodné i pro, ubytování, zařazení (kategorie/profese), vzdělání, minimální praxe, požadované jazyky (+ úroveň), jazyky výhodou, požadované řidičské oprávnění (+ vozidlo), benefity, popis nabídky, inzerent (název, firma, typ inzerenta, logo, příznak Významný inzerent), kontaktní osoba, štítky (Horká nabídka, tip), stav inzerce (datum poslední inzerce / „inzerovaná do“), stav blokace (datum blokace, datum rozhodnutí o odblokování, datum odeslání žádosti, zbývající dny do automatického ukončení).

## Obrázky (co na nich skutečně je)
1. **Náhled nabídky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/nahled-bez-loga.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nahled-bez-loga.png
   Full modál „Náhled nabídky“ s X, proužek „Nabídka byla naposledy inzerovaná 15.03.2023 - 14.04.2023“, karta bez loga (placeholder budova, KFC / Amrest a.s. / Přímý zaměstnavatel), všechny sekce (Typ práce s doplňky, Místo pracoviště, Plat, Pracovní úvazek, Smluvní vztah, Směnnost, Vhodné i pro, Ubytování, Zařazeno, Znalosti a zkušenosti, Benefity, Popis nabídky, Inzerent a kontakt), dole „••• Možnosti“. Potvrzuje text; rozchází se v detailech: benefity jsou vypsané dvakrát (duplicita), štítky řidičského oprávnění „Skupina B / Osobní automobil“ vs text tabulky. Titulek „Náhled nabídky“.
2. **Náhled nabídky s logem** – `…/2026-11/nahled-s-logem.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nahled-s-logem.png
   Stejný náhled, ale logo KFC, „Významný inzerent“ (fialový čtvereček), štítky „tip“ (světle teal) a „Horká nabídka“ (magenta) vpravo nahoře, proužek „Nabídka je inzerovaná do 15.03.2023 (12dní)“. Potvrzuje text „Varianta s logem a významným zaměstnavatelem“.
3. **Náhled konceptu** – `…/2026-11/nahled-koncept.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/nahled-koncept.png
   Titulek „Náhled konceptu“, pozice „Asistentka administrativy“, červené „Povinná položka“ u Typ a místo výkonu práce, Plat, Pracovní úvazek, Smluvní vztah, Zařazeno, vzdělání, Popis nabídky; Minimální praxe = „Nezáleží“; chybí Benefity i jazyky/ŘP; dole Možnosti. Potvrzuje text.
4. **Náhled – práce na pravidelném pracovišti** – `…/2026-11/misto-prace-pravidelne.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/misto-prace-pravidelne.png
   Výřez: „Typ práce“ = „Práce na stálém pracovišti“ + teal odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“; „Místo pracoviště“ = „Vršovická 150/56, Vršovice - Praha 10“. Potvrzuje text.
5. **Náhled – práce vyžadující cestování** – `…/2026-11/misto-prace-cestovani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/misto-prace-cestovani.png
   Výřez: „Typ práce“ = „Vyžaduje cestování / Práce s klienty v terénu“; „Lokality výkonu práce“ = „Praha, Středočeský kraj“; „Výjezdní místo/Pobočka/Kancelář“ = „Vršovická 150/56, Vršovice - Praha 10“. Potvrzuje text.
6. **Náhled – práce z domova** – `…/2026-11/misto-prace-domov.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/misto-prace-domov.png
   Výřez: jediný řádek „Typ a místo výkonu práce“ = „Z domova“. Potvrzuje text.
7. **Náhled blokované nabídky** – `…/2026-11/zablokovana-page.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/zablokovana-page.png
   Plný náhled s červeným bannerem „Nabídka byla zablokována 12.3.2024 / Důvody a řešení blokace naleznete zde / Zbývá 10 dní do automatického ukončení inzerce“, zbytek karty standardní. Potvrzuje text.
8. **Stav – odblokování nebylo schváleno** – `…/2026-11/stav-blokace-1.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/stav-blokace-1.png
   Výřez červeného banneru „Odblokování nabídky nebylo schváleno ke dni 12.11.2024 / Důvody a řešení blokace naleznete zde / Zbývá 10 dní do automatického ukončení inzerce“. Potvrzuje text.
9. **Stav – odesláno ke schválení** – `…/2026-11/stav-blokace-2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/stav-blokace-2.png
   Výřez oranžového banneru „Nabídka byla odeslána ke schválení odblokování 15.03.2024 / Schvalování může trvat až 48 hodin. Do vyřízení nebude možné nabídku upravovat.“ Potvrzuje text.
10. **Stav – nabídka byla zablokována** – `…/2026-11/stav-blokace-3.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/stav-blokace-3.png
    Výřez červeného banneru „Nabídka byla zablokována 12.3.2024 / Důvody a řešení blokace naleznete zde / Nabídku není možné inzerovat dokud nebude úspěšně odblokována“. Potvrzuje text.
11. **Stav – odblokování neschváleno, nabídku nelze inzerovat** – `…/2026-11/stav-blokace-4.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/stav-blokace-4.png
    Výřez červeného banneru „Odblokování nabídky nebylo schváleno ke dni 12.11.2024 / Důvody a řešení blokace naleznete zde / Nabídku není možné inzerovat dokud nebude úspěšně odblokována“ (bez odpočtu). Potvrzuje text.

## Rozpory a otevřené otázky
- Text v úvodu říká, že v hlavičce je vždy titulek „Náhled nabídky“, ale obr. 3 (koncept) má titulek „Náhled konceptu“.
- Text tabulky uvádí jazyky „Angličtina B2, Čeština B2, Němčina, Italština“, screenshoty zobrazují Čeština B2 a Angličtina B2 jako požadované (s úrovní) a Němčina/Italština jako výhodou bez úrovně.
- V náhledu jsou benefity duplicitně ve dvou sloupcích (zjevný mockup artefakt); v konceptu chybí sekce Benefity a jazyky.
- Screenshoty neukazují samotné okno „Možnosti“ (odkazují na stránku Možnosti podle stavu), ani cílovou stránku „důvody a řešení blokace“.
- Odkaz „naleznete zde“ je v textu popsán obecně; není jasné, zda vede na detail blokace, nebo na jinou stránku.
- Není popsáno, zda „Možnosti“ v patičce jsou dostupné i v konceptu (screenshoty konceptu tlačítko Možnosti mají).

## Poznámka pro kroková vizualizace
- `Výpis nabídek – karta nabídky` → klik na ikonu lupy → `Náhled nabídky (full modál)`.
- `Náhled nabídky` → podmíněně: `Stavový proužek (poslední inzerce / inzerovaná do)` | `Banner: zablokováno (červený, odpočet)` | `Banner: odesláno ke schválení (oranžový, 48 h)` | `Banner: odblokování neschváleno (červený)` | `Koncept: Povinná položka u nevyplněných řádků`.
- `Náhled – banner blokace` → klik „naleznete zde“ → `Důvody a řešení blokace`.
- `Náhled nabídky` → klik „••• Možnosti“ → `Okno Možnosti podle stavu (bez položky Náhled)`.
- `Náhled nabídky` → klik X → `Výpis nabídek`.
- `Výpis nabídek – karta` → lupa → `Náhled (varianta bez loga)` vs `Náhled s logem/Významný inzerent` vs `Náhled konceptu` vs `Náhled blokované` jako větve podle dat nabídky.

## Tooling potřeba v Atrium
- Model jedné sdílené komponenty „detail/náhled nabídky“ použitelné v modálu i na veřejné stránce (varianty: logo/bez loga, Významný inzerent, štítky Horká nabídka/tip).
- Podmíněné renderování sekcí podle vyplnění (koncept → červené „Povinná položka“) a podle typu práce (pravidelné pracoviště / cestování / z domova).
- Stavové bannery blokace (červený/oranžový) s odkazem a odpočtem, včetně mock režimu data.
- Modál s patičkou a tlačítkem „Možnosti“ napojeným na stavový automat akcí (bez rekurzivního Náhledu).
- Náhledová galerie/lightbox komponenta pro zobrazení full modálu nad výpisem.
