# Detail - v modálním okně

- **ID:** `public/nabidky/detail-v-modalnim-okne`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-v-modalnim-okne
- **Důvěryhodnost:** vysoká — 4 screenshoty přesně pokrývají 4 deklarované stavy (bez loga, s logem, neexistující do 30 dnů, po 30 dnech); drobné nesrovnalosti v názvech („Významný inzerent“ vs text „významný zaměstnavatel“) a v demo datech inzerenta mezi obrázky.

## Shrnutí
Detail nabídky se zobrazuje ve fullscreen modálním okně a prezentuje nabídku v grafické formě – stejně jako náhled v business prostředí. V patičce má uchazeč navigaci na předchozí/další nabídku a možnost reagovat („Zavolat“, „Odpovědět“) podle nastavení dané nabídky. Řeší stavy bez loga / s logem a označením / ukončenou nabídku do 30 dnů / ukončenou nabídku po 30 dnech.

## Aktéři a oprávnění
- **Uchazeč (veřejný web)** – prohlíží si detail nabídky v modálním okně; na screenshotech není vidět hlavní header (jde o fullscreen modal s vlastní hlavičkou „Detail nabídky“), takže není rozlišeno přihlášený/nepřihlášený. Akce „Zavolat“, „Odpovědět“ jsou dostupné v patičce podle nastavení nabídky.
- „Business prostředí“ je zmíněno jen jako vizuální předloha náhledu (stejná grafická forma).
- Admin/firma zde nevystupují.

## Obrazovky a stavy
### Sdílený layout modalu (obr. 1–4)
- Overlay: šedozelené pozadí s jemnou čtverečkovou mřížkou, přes něj velká bílá karta (fullscreen modal) se zaoblenými rohy.
- **Horní lišta:** vlevo tučný nadpis „Detail nabídky“, vpravo kulaté teal tlačítko s bílým „×“.
- **Obsah (scrollovatelný):**
  - History hláška (jen u aktivní/do 30 dnů): malá barevná čtverečková ikona + text („Tuto nabídku jste zobrazil/a naposledy 15.03.2023“ nebo modře „Na tuto nabídku jste odpověděl/a 15.03.2023“).
  - Bílá karta nabídky:
    - řádek s názvem pozice (tučně, např. „Asistentka sekretariátu generálního ředitele“) + vpravo malé outlined tlačítko s hvězdou;
    - hlavička firmy: vlevo box s logem nebo placeholderem (šedá ikona budovy v zaobleném čtverci), vpravo název firmy („KFC“), právní název („Amrest a.s.“ / „GARANT TRADING INVESTMENTS Ltd, odštěpný závod v České republice“), šedý čtvereček + „Přímý zaměstnavatel“; ve variantě s logem navíc maroon čtvereček + „Významný inzerent“ a vpravo štítky „tip“ (světle modrá) a „Horká nabídka“ (maroon s plamínkem);
    - **tabulka parametrů** (label vlevo šedě s ikonou, hodnota vpravo tmavě):
      - „Typ práce“ → „Práce na stálém pracovišti“ + odrážky s teal tečkami „Částečně z domova/online“, „Částečně vyžaduje cestování“
      - „Místo pracoviště“ → „Vršovická 150/56, Vršovice - Praha 10“
      - „Plat“ → **„30 000 - 50 000 Kč“** (tučně)
      - „Pracovní úvazek“ → „Plný úvazek“
      - „Smluvní vztah“ → „Pracovní smlouva“
      - „Směnnost“ (v obr. 2 „Směnnost a styl práce“) → „Krátký/dlouhý týden, Dvousměnný provoz“
      - „Vhodné i pro“ → „Student, Důchodce“
      - „Ubytování“ → „Ano ( Zajištěné a hrazené )“
      - „Zařazeno“ → „Administrativa, Asistentka“
    - **Sekce „Znalosti a zkušenosti“** (šedý pruh s ikonou hvězdy): řádky s teal-bordered pill hodnotami:
      - „Vzdělání“ → `Středoškolské`
      - „Minimální praxe“ → `3 měsíce`
      - „Požadované jazyky“ → `Čeština / Mírně pokročilá (B2)`, `Angličtina / Mírně pokročilá (B2)`
      - „Jazyky výhodou“ → `Němčina`, `Italština`
      - „Požadované řidičské oprávnění“ → `Skupina B / Osobní automobil`
    - **Sekce „Benefity“** (šedý pruh s ikonou palce): zaškrtnuté teal checkboxy ve dvou sloupcích: „13.plat“, „Auto i pro soukromé účely“, „Příspěvek na sport“ (v screenshotu duplicitně v obou sloupcích).
    - **Sekce „Popis nabídky“** (šedý pruh s ikonou dokumentu): nadpis „Co vás čeká“ + 5 odrážek s teal tečkami; nadpis „Co požadujeme“ + 2 odrážky:
      - Co vás čeká: „Nemine Vás komunikace se zákazníky, se kterými budete v každodenním kontaktu“, „Budete se starat o korespondenci a běžnou administrativu“, „Budete se podílet na tvorbě prezentačních materiálů“, „Budete také vyhledávat a zpracovávat různá data a informace z interního systému“, „Budete se podílet na přípravě a organizaci schůzek kolegů z obchodního týmu“.
      - Co požadujeme: „Radost z komunikace“, „Chuť učit se a posouvat se dál“.
    - **Sekce „Inzerent a kontakt“** (šedý pruh s ikonou karty): vlevo placeholder/logo + „KFC / Inzerent“, vpravo placeholder osoby + „Evelina Šikovná / Kontaktní osoba“.
    - **Spodní řádek karty:** vlevo outlined tlačítko se seznamovou ikonou „Další nabídky inzerenta“, vpravo dvě malá outlined čtvercová tlačítka: „…“ (možnosti) a hvězda.
- **Patička modalu (fixní lišta):** vlevo outlined „‹ Předchozí“, uprostřed dvě teal tlačítka „📞 Zavolat“ a „💬 Odpovědět“, vpravo outlined „Další ›“.

### Stav 1 — Bez loga (obr. 1)
- History hláška šedá: „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“.
- Placeholder místo loga; firma „KFC / Amrest a.s. / Přímý zaměstnavatel“; bez štítků tip/Horká nabídka; patička „Předchozí / Zavolat / Odpovědět / Další“.

### Stav 2 — S logem a označením významný zaměstnavatel/inzerent (obr. 2)
- History hláška modrá: „Na tuto nabídku jste odpověděl/a 15.03.2023“.
- Logo KFC (červené) v boxu; firma „KFC / GARANT TRADING INVESTMENTS Ltd, odštěpný závod v České republice“; štítky „Přímý zaměstnavatel“ (šedý čtvereček) a **„Významný inzerent“** (maroon čtvereček); vpravo štítky „tip“ a „Horká nabídka“; řádek „Směnnost a styl práce“; ostatní shodné.

### Stav 3 — Neexistující nabídka do 30 dnů od ukončení (obr. 3)
- Nahoře červený alert banner (světle růžové pozadí, červený text): ikona × + **„Tato nabídka už není aktuální“**.
- Obsah nabídky je zobrazen vyšedlý (faded), včetně history hlášky „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“, karty firmy (placeholder, „KFC / Amrest a.s. / Přímý zaměstnavatel“), všech sekcí (Znalosti a zkušenosti, Benefity, Popis, Inzerent a kontakt „Evelina Šikovná“).
- **Chybí** spodní řádek karty („Další nabídky inzerenta“, „…“, hvězda); **patička** obsahuje jen „‹ Předchozí“ a „Další ›“ – bez „Zavolat“/„Odpovědět“.

### Stav 4 — Neexistující nabídka po 30 dnech (obr. 4)
- Žádný obsah nabídky. Uprostřed světlý kruh s červeným „×“, tučně **„Tato nabídka už není aktuální“**, šedý podtitul s názvem pozice „Asistentka sekretariátu generálního ředitele“, teal tlačítko **„Přejít na výpis nabídek“**.
- Patička modalu: centrované bílé outlined tlačítko **„Zavřít“** (teal text).

## Uživatelský průběh (kroky)
1. Uživatel na výpisu klikne na kartu nabídky → otevře se **fullscreen modální okno „Detail nabídky“** (obr. 1/2 dle loga a štítků).
2. Prohlíží obsah (scroll): parametry, znalosti a zkušenosti, benefity, popis, inzerent a kontakt.
3. Klik **„Zavolat“** → zobrazí se telefonní kontakt (viz „Modální okno – Telefoní kontakt“).
4. Klik **„Odpovědět“** → reakce na nabídku (odeslání odpovědi; detail mimo tuto stránku).
5. Klik **„Předchozí“** / **„Další“** → přepnutí na předchozí/další nabídku v modalu.
6. Klik **„…“** → modal „Možnosti“ (Sdílet / Stáhnout / Nahlásit).
7. Klik **hvězda** → uložení nabídky (přihlášený) / výzva k přihlášení (nepřihlášený) – vztaženo k výpisu.
8. Klik **„Další nabídky inzerenta“** → přehled dalších nabídek daného inzerenta.
9. **Nabídka ukončena < 30 dnů:** při otevření se zobrazí banner „Tato nabídka už není aktuální“, obsah je vyšedlý, patička jen „Předchozí / Další“ (bez reakcí).
10. **Nabídka ukončena > 30 dnů:** obsah se nezobrazí, jen hlášení „Tato nabídka už není aktuální“ + název pozice + „Přejít na výpis nabídek“; patička „Zavřít“.
11. Klik **„×“** v hlavičce / „Zavřít“ → zavření modalu.

## Formuláře, pole a tabulky
- Žádné vstupní pole; modální okno read-only s akčními tlačítky.
- **Tabulka parametrů (label → hodnota):** Typ práce → Práce na stálém pracovišti (+ odrážky Částečně z domova/online, Částečně vyžaduje cestování); Místo pracoviště → Vršovická 150/56, Vršovice - Praha 10; Plat → 30 000 - 50 000 Kč; Pracovní úvazek → Plný úvazek; Smluvní vztah → Pracovní smlouva; Směnnost (a styl práce) → Krátký/dlouhý týden, Dvousměnný provoz; Vhodné i pro → Student, Důchodce; Ubytování → Ano ( Zajištěné a hrazené ); Zařazeno → Administrativa, Asistentka.
- **Znalosti a zkušenosti:** Vzdělání `Středoškolské`; Minimální praxe `3 měsíce`; Požadované jazyky `Čeština / Mírně pokročilá (B2)`, `Angličtina / Mírně pokročilá (B2)`; Jazyky výhodou `Němčina`, `Italština`; Požadované řidičské oprávnění `Skupina B / Osobní automobil`.
- **Benefity:** checkboxy „13.plat“, „Auto i pro soukromé účely“, „Příspěvek na sport“.
- **Akce:** Předchozí, Další, Zavolat, Odpovědět, „…“, hvězda, Další nabídky inzerenta, Přejít na výpis nabídek, Zavřít, ×.

## Pravidla a validace
- Detail v modálním okně = grafická forma shodná s náhledem v business prostředí.
- „Zavolat“ a „Odpovědět“ se zobrazují **podle nastavení dané nabídky**.
- **30denní pravidlo po ukončení nabídky:** do 30 dnů → nabídka se zobrazí vyšedlá s bannerem „Tato nabídka už není aktuální“ a jen navigací Předchozí/Další; po 30 dnech → nabídka se nezobrazuje vůbec, jen obecné hlášení s názvem pozice a CTA „Přejít na výpis nabídek“ + „Zavřít“.
- History hlášky se liší: „Tuto nabídku jste zobrazil/a naposledy …“ vs „Na tuto nabídku jste odpověděl/a …“ (barevně odlišeno).
- Štítky „tip“ a „Horká nabídka“ se zobrazují jen u některých nabídek (obr. 2), logo vs placeholder podle vyplnění.

## Navigace a vazby
- **Detail – na stránce** (`/books/nabidky/page/detail-na-strance`) – stejný obsah na samostatné URL pro sdílení.
- **Modální okno – Možnosti** (`tlačítko …`).
- **Modální okno – Telefoní kontakt** (`Zavolat`), reakce `Odpovědět`.
- Výpis nabídek, „Další nabídky inzerenta“, přihlášení.

## Data a entity
- **Nabídka:** název pozice; inzerent (název, právní název, logo/placeholder, „Přímý zaměstnavatel“, „Významný inzerent“); typ práce + home-office/cestování; místo pracoviště; plat; pracovní úvazek; smluvní vztah; směnnost a styl práce; vhodné i pro; ubytování; zařazení; vzdělání; minimální praxe; požadované jazyky (úroveň); jazyky výhodou; řidičské oprávnění; benefity; popis (Co vás čeká / Co požadujeme); kontaktní osoba; štítky tip/Horká nabídka; datum ukončení nabídky.
- **Uživatel:** historie zobrazení/odpovědi na nabídku (datum).
- **Inzerent:** další nabídky inzerenta.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Detail – bez loga“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/8805919f6471b24c85d88b62-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/8805919f6471b24c85d88b62-crop.png
  - Modal „Detail nabídky“ s placeholderem loga, firma „KFC / Amrest a.s. / Přímý zaměstnavatel“, kompletní tabulka parametrů, Znalosti a zkušenosti, Benefity, Popis, Inzerent a kontakt (Evelina Šikovná), „Další nabídky inzerenta“, „…“, hvězda, patička „Předchozí / Zavolat / Odpovědět / Další“. History hláška „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“. Potvrzuje stav bez loga.
- **Obrázek 2 — „Detail – logo a významný zaměstnavatel“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/22f6a6c8403bfff8fba9b463-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/22f6a6c8403bfff8fba9b463-fix.png
  - Logo KFC, firma „KFC / GARANT TRADING INVESTMENTS Ltd, odštěpný závod v České republice“, štítky „Přímý zaměstnavatel“ + „Významný inzerent“, „tip“ + „Horká nabídka“, history hláška „Na tuto nabídku jste odpověděl/a 15.03.2023“, řádek „Směnnost a styl práce“. Potvrzuje variantu s logem a označením; text označení nazývá „významný zaměstnavatel“, screenshot „Významný inzerent“.
- **Obrázek 3 — „Detail – neexistující nabídka do 30 dnů“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/3b344111bb75100b663bd2d8-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/3b344111bb75100b663bd2d8-crop.png
  - Červený banner „Tato nabídka už není aktuální“, vyšedlý obsah nabídky vč. history hlášky, patička jen „Předchozí / Další“. Potvrzuje stav do 30 dnů.
- **Obrázek 4 — „Detail – neexistující nabídka po 30 dnech“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ca29b59cf629ddd7d2fef056-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ca29b59cf629ddd7d2fef056-fix.png
  - Prázdný modal: červené × v kruhu, „Tato nabídka už není aktuální“, „Asistentka sekretariátu generálního ředitele“, teal „Přejít na výpis nabídek“, patička „Zavřít“. Potvrzuje stav po 30 dnech.
- **Contact sheet:** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/public/nabidky/detail-v-modalnim-okne-contact.jpg`.

## Rozpory a otevřené otázky
- **Text vs screenshot:** text říká „označení významný zaměstnavatel“, štítek na screenshotu je „Významný inzerent“ (stejně na stránce Detail na stránce).
- **Inzerent v demo datech:** obr. 1 a 3 mají „KFC / Amrest a.s.“, obr. 2 „KFC / GARANT TRADING INVESTMENTS Ltd…“ – nekonzistentní testovací data.
- **History hláška:** obr. 2 „Na tuto nabídku jste odpověděl/a 15.03.2023“ vs obr. 1/3 „Tuto nabídku jste zobrazil/a naposledy 15.03.2023“; není vysvětleno, kdy která nastane (očividně podle historie uživatele).
- **Duplicitní benefity:** „13.plat“ a „Auto i pro soukromé účely“ jsou na screenshotu v obou sloupcích.
- **Stav do 30 dnů:** text říká „s možností zobrazit další nabídky“; na obr. 3 je jen navigace Předchozí/Další (bez tlačítka „Přejít na výpis nabídek“, to je až v obr. 4). Není jasné, zda banner v obr. 3 má odkaz na výpis (na rozdíl od Detailu na stránce, kde banner odkaz „Přejít na výpis nabídek“ obsahuje).
- Není popsáno, co dělá „Odpovědět“ (formulář? přihlášení? e-mail?).

## Poznámka pro kroková vizualizace
- `Výpis / karta nabídky` → klik → `Fullscreen modal Detail nabídky (aktivní: bez loga / s logem)`.
- `Detail nabídky (aktivní)` → `Zavolat` → `Modal Telefoní kontakt`; `Odpovědět` → reakce; `…` → `Modal Možnosti`; `hvězda` → uložení; `Další nabídky inzerenta` → výpis inzerenta; `Předchozí / Další` → jiná nabídka v modalu; `×` → zavření.
- `Detail nabídky` → (nabídka ukončena < 30 dní) → `Banner Tato nabídka už není aktuální + faded obsah + Předchozí/Další`.
- `Detail nabídky` → (nabídka ukončena > 30 dní) → `Hlášení Tato nabídka už není aktuální + název pozice + Přejít na výpis nabídek + Zavřít`.
- `Přejít na výpis nabídek` → Výpis; `Zavřít / ×` → předchozí obrazovka.

## Tooling potřeba v Atrium
- Šablona detailu nabídky s sekcemi, ikonami, pill hodnotami, checkbox benefity a dvousloupcovým popisem.
- Fullscreen modal s fixní patičkou akcí a historii hláškou.
- Stavový automat ukončené nabídky (do 30 dnů faded + navigace; po 30 dnech empty hlášení) a rozdílné akční lišty.
- Modelování vazeb na další modaly (Možnosti, Telefoní kontakt).
