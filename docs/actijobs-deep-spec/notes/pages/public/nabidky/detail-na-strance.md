# Detail - na stránce

- **ID:** `public/nabidky/detail-na-strance`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/detail-na-strance
- **Důvěryhodnost:** vysoká — 4 screenshoty pokrývají všechny deklarované stavy na samostatné stránce; text je stručný, doplněn poznámkou o HTTP statusu a vyhledávačích; drobné nesrovnalosti v označení inzerenta.

## Shrnutí
Stejný detail nabídky jako v modálním okně, ale na samostatné stránce (veřejná URL) – slouží pro sdílení odkazů. Stránka musí vracet správný HTTP status a nesmí unikat do vyhledávačů. Řeší 4 stavy: bez loga, s logem a označením, neexistující nabídka do 30 dnů, neexistující nabídka po 30 dnech.

## Aktéři a oprávnění
- **Nepřihlášený uživatel** (obr. 1–2): header s teal tlačítkem „Přihlášení“, outlined „Pro firmy“ a hamburgerem.
- **Přihlášený uživatel** (obr. 3–4): header pouze s hamburgerem a uživatelskou pilulkou „frantisek.novak“ (bez tlačítek Přihlášení/Pro firmy a bez zvonku).
- Stránka je tedy dostupná oběma stavům; obsah je veřejný kvůli sdílení.

## Obrazovky a stavy
### Sdílený layout stránky
- **Header:** vlevo logo ActiJobs (kruhová ikona + teal text). Vpravo dle přihlášení:
  - nepřihlášený (obr. 1, 2): teal „Přihlášení“ s ikonou, outlined „Pro firmy“ s ikonou, čtvercové hamburger tlačítko;
  - přihlášený (obr. 3, 4): outlined box s hamburgerem | ikona osoby + „frantisek.novak“.
- **Breadcrumb:** „ActiJobs - Nabídky - Detail nabídky“ (odkazy teal, aktuální stránka tmavě).
- **Bílá karta nabídky** – stejná struktura jako v modálním okně, ale bez modální hlavičky „Detail nabídky“ a bez tlačítka ×:
  - řádek název pozice „Asistentka sekretariátu generálního ředitele“ + outlined hvězda vpravo;
  - firma (logo/placeholder, „KFC“, „Amrest a.s.“, „■ Přímý zaměstnavatel“, případně „■ Významný inzerent“ a štítky „tip“ / „Horká nabídka“);
  - tabulka parametrů (Typ práce → Práce na stálém pracovišti + odrážky „Částečně z domova/online“, „Částečně vyžaduje cestování“; Místo pracoviště → Vršovická 150/56, Vršovice - Praha 10; Plat → 30 000 - 50 000 Kč; Pracovní úvazek → Plný úvazek; Smluvní vztah → Pracovní smlouva; Směnnost → Krátký/dlouhý týden, Dvousměnný provoz; Vhodné i pro → Student, Důchodce; Ubytování → Ano ( Zajištěné a hrazené ); Zařazeno → Administrativa, Asistentka);
  - sekce „Znalosti a zkušenosti“ (Vzdělání Středoškolské, Minimální praxe 3 měsíce, Požadované jazyky Čeština/Angličtina – Mírně pokročilá (B2), Jazyky výhodou Němčina/Italština, Požadované řidičské oprávnění Skupina B / Osobní automobil);
  - sekce „Benefity“ (13.plat, Auto i pro soukromé účely, Příspěvek na sport);
  - sekce „Popis nabídky“ (Co vás čeká / Co požadujeme);
  - sekce „Inzerent a kontakt“ (KFC / Inzerent; Evelina Šikovná / Kontaktní osoba).
- **Spodní akční lišta (obr. 1–2):** fixní bílá lišta přes šířku s dvěma teal tlačítky uprostřed: „📞 Zavolat“ a „💬 Odpovědět“ (bez Předchozí/Další, protože jde o samostatnou stránku).
- **Footer:** teal pilulka „Pro firmy“, odkazy „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“ + logo ActiUnit.

### Stav 1 — Bez loga (obr. 1)
- Nepřihlášený header (Přihlášení / Pro firmy / hamburger).
- Karta bez loga (placeholder budovy), firma „KFC / Amrest a.s. / Přímý zaměstnavatel“, bez štítků tip/Horká nabídka; viditelná horní část karty (po „Minimální praxe 3 měsíce“ je snímek useknutý), dole fixní lišta „Zavolat / Odpovědět“ a footer.

### Stav 2 — S logem a označením (obr. 2)
- Nepřihlášený header.
- Logo KFC; „KFC / Amrest a.s. / ■ Přímý zaměstnavatel“; vpravo štítky „tip“ a „Horká nabídka“; zbytek shodný; useknuto nad „Minimální praxe“, fixní lišta „Zavolat / Odpovědět“.
- Pozn.: štítek „Významný inzerent“ není na obr. 2 vidět (na rozdíl od modalu a od obr. 3).

### Stav 3 — Neexistující nabídka do 30 dnů (obr. 3)
- Přihlášený header (hamburger + frantisek.novak).
- Breadcrumb „ActiJobs - Nabídky - Detail nabídky“.
- Červený alert banner: „✖ Tato nabídka už není aktuální“ + pod ním odkaz **„Přejít na výpis nabídek“** (uvnitř banneru).
- Celá karta nabídky vyšedlá: logo KFC, „KFC / Amrest a.s.“, štítky „Přímý zaměstnavatel“ + „Významný inzerent“; všechny sekce včetně Znalostí, Benefity, Popisu, Inzerent a kontakt (Evelina Šikovná).
- Pod kartou centrované teal tlačítko **„Přejít na výpis nabídek“**.
- Bez fixní lišty „Zavolat / Odpovědět“; dole footer.

### Stav 4 — Neexistující nabídka po 30 dnech (obr. 4)
- Přihlášený header.
- Breadcrumb „ActiJobs - Nabídky - Detail nabídky“.
- Prázdná šedá plocha s centrovaným obsahem: světlý kruh s červeným ×, tučně „Tato nabídka už není aktuální“, šedý podtitul „Asistentka sekretariátu generálního ředitele“, teal tlačítko „Přejít na výpis nabídek“.
- Dole footer; žádný obsah nabídky, žádná akční lišta.

## Uživatelský průběh (kroky)
1. Uživatel otevře sdílený odkaz / URL detailu nabídky → načte se **samostatná stránka** s breadcrumbem „ActiJobs - Nabídky - Detail nabídky“ a stejnou kartou jako v modálním okně.
2. **Aktivní nabídka (obr. 1/2):** uživatel vidí kompletní kartu a fixní lištu „Zavolat“ / „Odpovědět“; klik „Zavolat“ → telefonní kontakt; „Odpovědět“ → reakce; hvězda → uložení / přihlášení; klik na „AktiJobs“ / „Nabídky“ v breadcrumbu → homepage / výpis.
3. **Nabídka ukončena < 30 dnů (obr. 3):** zobrazí se červený banner „Tato nabídka už není aktuální“ s odkazem „Přejít na výpis nabídek“, obsah je vyšedlý, bez tlačítek Zavolat/Odpovědět; klik na „Přejít na výpis nabídek“ (v banneru nebo pod kartou) → výpis nabídek.
4. **Nabídka ukončena > 30 dnů (obr. 4):** karta se vůbec nezobrazí; zobrazí se jen hlášení „Tato nabídka už není aktuální“ + název pozice + tlačítko „Přejít na výpis nabídek“ → výpis.
5. V obou neexistujících stavech musí stránka vrátit správný HTTP status a nesmí být indexovatelná vyhledávači (text).

## Formuláře, pole a tabulky
- Žádný formulář – read-only stránka.
- **Akce:** Zavolat, Odpovědět (fixní lišta), hvězda, odkazy v breadcrumbu (ActiJobs, Nabídky), „Přejít na výpis nabídek“ (banner i pod kartou / v empty stavu), footer odkazy.
- **Tabulka parametrů:** shodná s modálním oknem (Typ práce, Místo pracoviště, Plat, Pracovní úvazek, Smluvní vztah, Směnnost, Vhodné i pro, Ubytování, Zařazeno).

## Pravidla a validace
- Stejný obsah jako detail v modálním okně, ale na samostatné stránce (kvůli sdílení odkazů).
- **HTTP status:** obě stránky neexistující nabídky musí vracet správný HTTP status (konkrétní kódy neuvedeny).
- **SEO:** stránky nesmí unikat do vyhledávačů (noindex).
- **30denní pravidlo:** do 30 dnů od ukončení = banner + vyšedlý obsah + CTA „Přejít na výpis nabídek“ (bez Zavolat/Odpovědět); po 30 dnech = pouze obecné hlášení + název pozice + CTA „Přejít na výpis nabídek“.
- Stránka dostupná nepřihlášenému i přihlášenému (liší se jen header).

## Navigace a vazby
- **Detail – v modálním okně** (`/books/nabidky/page/detail-v-modalnim-okne`) – stejný obsah v modalu.
- **Výpis nabídek** – CTA „Přejít na výpis nabídek“ a breadcrumb „Nabídky“.
- Modály „Telefoní kontakt“ (Zavolat), „Možnosti“ (…/hvězda – dle modalu).
- Header: Přihlášení / Pro firmy / uživatelský účet.
- Footer odkazy (Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt).

## Data a entity
- **Nabídka** (stejné atributy jako u detailu v modálním okně: pozice, inzerent, logo, štítky, typ práce, místo pracoviště, plat, úvazek, smluvní vztah, směnnost, vhodné pro, ubytování, zařazení, vzdělání, praxe, jazyky, řidičské oprávnění, benefity, popis, kontaktní osoba, datum ukončení).
- **Inzerent** („Přímý zaměstnavatel“, „Významný inzerent“).
- **Uživatel** (přihlášený/nepřihlášený stav headeru), **Kontaktní osoba**.

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Detail na stránce – bez loga“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/5ce400c5877690c74332e2be-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/5ce400c5877690c74332e2be-fix.png
  - Header nepřihlášeného (Přihlášení / Pro firmy / hamburger), breadcrumb, karta s placeholderem loga, „KFC / Amrest a.s. / Přímý zaměstnavatel“, tabulka parametrů, začátek Znalostí a zkušeností, fixní lišta „Zavolat / Odpovědět“. Potvrzuje stav bez loga na samostatné stránce.
- **Obrázek 2 — „Detail na stránce – logo a významný zaměstnavatel“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/6259accfc75b1800b157a78c-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/6259accfc75b1800b157a78c-fix.png
  - Stejná stránka s logem KFC, „KFC / Amrest a.s. / Přímý zaměstnavatel“, štítky „tip“ a „Horká nabídka“; fixní lišta „Zavolat / Odpovědět“. **Pozn.:** štítek „Významný inzerent“ na obrázku není, ačkoli alt/text ho zmiňují.
- **Obrázek 3 — „Detail na stránce – do 30 dnů“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/258c7b0c7d625a80b8a4d5df-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/258c7b0c7d625a80b8a4d5df-fix.png
  - Přihlášený header (frantisek.novak), červený banner „Tato nabídka už není aktuální“ + odkaz „Přejít na výpis nabídek“, vyšedlá kompletní karta (KFC/Amrest, Přímý zaměstnavatel + Významný inzerent, všechny sekce, kontakt Evelina Šikovná), dole teal „Přejít na výpis nabídek“ a footer. Potvrzuje stav do 30 dnů.
- **Obrázek 4 — „Detail na stránce – po 30 dnech“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/81478d5dc1a7c3d8d650b456-fix.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/81478d5dc1a7c3d8d650b456-fix.png
  - Přihlášený header, breadcrumb, prázdná plocha s červeným × v kruhu, „Tato nabídka už není aktuální“, „Asistentka sekretariátu generálního ředitele“, teal „Přejít na výpis nabídek“, footer. Potvrzuje stav po 30 dnech.
- **Contact sheet:** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/public/nabidky/detail-na-strance-contact.jpg`.

## Rozpory a otevřené otázky
- **Označení:** text/alt „významný zaměstnavatel“ vs štítek na screenshotu „Významný inzerent“.
- **Obr. 2:** alt říká „logo a významný zaměstnavatel“, ale na obrázku chybí štítek „Významný inzerent“ (je jen „Přímý zaměstnavatel“ + tip/Horká nabídka); na obr. 3 je „Významný inzerent“ přítomen.
- **Hlavička:** obr. 3/4 mají přihlášeného uživatele bez zvonku (jen hamburger + jméno) – není vysvětleno, proč na rozdíl od výpisu chybí zvonek.
- **HTTP statusy:** text říká „správný HTTP status“, ale neuvádí konkrétní kódy (pravděpodobně 410/404 pro po 30 dnech, 200/410 pro do 30 dnů – nejasné).
- **Useknuté screenshoty:** obr. 1/2 nezobrazují spodní polovinu karty (Benefity, Popis, Inzerent a kontakt nejsou vidět) – potvrzeno jen z modálního okna / obr. 3.
- Na rozdíl od modalu nejsou na stránce vidět tlačítka „Předchozí/Další“, „…“, „Další nabídky inzerenta“ (jsou specifická pro modal).

## Poznámka pro kroková vizualizace
- `Sdílený odkaz / URL detailu` → `Detail na stránce (aktivní, nepřihlášený: Přihlášení/Pro firmy)`.
- `Detail na stránce (aktivní)` → `Zavolat` → `Telefoní kontakt`; `Odpovědět` → reakce; `hvězda` → uložení; breadcrumb `Nabídky` → Výpis.
- `Detail na stránce` → (ukončeno < 30 dní) → `Banner Tato nabídka už není aktuální + Přejít na výpis nabídek + faded karta`.
- `Detail na stránce` → (ukončeno > 30 dní) → `Tato nabídka už není aktuální + název pozice + Přejít na výpis nabídek`.
- `Přejít na výpis nabídek` → Výpis.

## Tooling potřeba v Atrium
- Sdílená šablona karty nabídky pro modal i samostatnou stránku (single source of truth).
- Modelování veřejné URL, HTTP statusů a noindex metadat pro stavy ukončené nabídky.
- Fixní akční lišta Zavolat/Odpovědět vs banner + CTA u neaktivních stavů.
- Zobrazení přihlášeného/nepřihlášeného headeru na veřejné stránce.
