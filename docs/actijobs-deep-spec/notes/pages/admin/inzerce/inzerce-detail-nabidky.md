# Inzerce – Detail nabídky

- **ID:** `admin/inzerce/inzerce-detail-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-detail-nabidky
- **Důvěryhodnost:** střední – text je detailní, ale jediný screenshot (`inz-detail.png`) je **starší** (okno starého prohlížeče „A Web Page“ s URL `http://www.actijobs.cz`, mobilní/narrow šířka). Některé prvky (tlačítko „Další nabídky inzerenta“ vs nový tab Inzerenti → Nabídky) se liší od popsaného nového chování.

## Shrnutí
Detail inzerované pracovní nabídky v administraci (Admin → Inzerce → klik na nabídku). Zobrazuje název pozice, firmu/inzerenta (KFC / Amrest a.s., přímý zaměstnavatel), štítky inzerenta (počet inzercí a nahlášení) a ikony způsobu odpovědi (telefon, chat), dále strukturované údaje o pozici (typ práce, místo, plat, úvazek, smluvní vztah, směnnost, vhodné pro, ubytování, zařazení), znalosti a zkušenosti, benefity, popis nabídky, inzerenta a kontakt a další nabídky inzerenta. Dole navigace Předchozí / Možnosti / Další.

## Aktéři a oprávnění
- Přihlášený admin/operátor v sekci Inzerce.
- Může procházet nabídky (Předchozí/Další), otevřít menu Možnosti (→ Odpovědi, Historie nahlášení, Zablokovat/Odblokovat), kliknout na inzerenta (→ detail inzerenta v adminu).
- Nemá tlačítko hvězdy na uložení nabídky ani tlačítko se třemi tečkami vedle hvězdy (rozdíl proti Public).

## Obrazovky a stavy
**Screenshot (starší varianta, obr. 1):** úzké okno prohlížeče (titulní lišta „A Web Page“, adresní řádek `http://www.actijobs.cz`), uvnitř bílý panel:
- Hlavička: titulek **Detail nabídky** tučně vlevo, vpravo kulaté teal tlačítko s bílým křížkem (zavření). Pod hlavičkou oddělovací linka.
- Horní lišta štítků vlevo: červený (lososový) štítek **`2 inzerce / 60 nahlášení`**, vedle dva malé fialové čtvercové štítky s ikonami: telefon a chat (bublina).
- Bílá karta:
  - Titulek pozice: **Asistentka sekretariátu generálního ředitele** (tučně).
  - Firma box: vlevo placeholder logo (budova v šedém rámečku), vpravo **KFC** (tučně), `Amrest a.s.`, a s ikonou budovy šedě `Přímý zaměstnavatel`.
  - Svislý seznam řádků s ikonami (šedý label vlevo, hodnota vpravo):
    - **Typ práce:** `Práce na stálém pracovišti` + dva teal odrážky: `Částečně z domova/online`, `Částečně vyžaduje cestování`.
    - **Místo pracoviště:** `Vršovická 150/56, Vršovice - Praha 10`.
    - **Plat:** `30 000 - 50 000 Kč`.
    - **Pracovní úvazek:** `Plný úvazek`.
    - **Smluvní vztah:** `Pracovní smlouva`.
    - **Směnnost:** `Krátký/dlouhý týden, Dvousměnný provoz`.
    - **Vhodné i pro:** `Student, Důchodce`.
    - **Ubytování:** `Ano ( Zajištěné a hrazené )`.
    - **Zařazeno:** `Administrativa, Asistentka`.
  - Sekce **Znalosti a zkušenosti** (hlavička se šedým pruhem a ikonou hvězdy):
    - Vzdělání: chip `Středoškolské` (teal rámeček).
    - Minimální praxe: chip `3 měsíce`.
    - Požadované jazyky: chipy `Čeština / Mírně pokročilá (B2)`, `Angličtina / Mírně pokročilá (B2)`.
    - Jazyky výhodou: chipy `Němčina`, `Italština`.
    - Požadované řidičské oprávnění: chip `Skupina B / Osobní automobil`.
  - Sekce **Benefity** (hlavička s palcem): zaškrtnuté teal checkboxy `13.plat`, `Auto i pro soukromé účely`, `Příspěvek na sport` (na screenshotu jsou vykreslené dvakrát ve dvou sloupcích – mock duplicita).
  - Sekce **Popis nabídky** (hlavička s dokumentem): nadpisy `Co vás čeká` a `Co požadujeme` s odrážkami (5 bodů „Co vás čeká“, 2 body „Co požadujeme“).
  - Sekce **Inzerent a kontakt** (hlavička s ikonou): vlevo logo placeholder + `KFC` / `Inzerent`; vpravo avatar placeholder + `Evelina Šikovná` / `Kontaktní osoba`.
  - Tlačítko **Další nabídky inzerenta** (outline, s ikonou, teal text) – ve starším screenshotu; dle textu jsou dnes další nabídky inzerenta nový tab Inzerenti → Nabídky.
- Dole fixní patička se třemi tlačítky: vlevo outline `‹ Předchozí`, uprostřed outline s tečkami `••• Možnosti`, vpravo outline `Další ›`.

## Uživatelský průběh (kroky)
1. Admin ve Výpisu inzerce klikne na kartu nabídky → otevře se **Detail nabídky** (obr. 1).
2. Admin prohlíží údaje; klik na název inzerenta (KFC / Amrest a.s.) → přechod na detail inzerenta v adminu (dle textu).
3. Klik na štítek/ikony telefonu a chatu vysvětluje, jak lze na inzerci odpovědět (nejde o akci admina, jen indikace; dle textu).
4. Červený štítek `2 inzerce / 60 nahlášení` = počet nabídek a nahlášení inzerenta.
5. Klik na **Možnosti** → otevře se menu Možnosti (Odpovědi, Historie nahlášení, Zablokovat / Odblokovat – stránka `inzerce-moznosti`).
6. Klik na **Předchozí** / **Další** → přechod na předchozí/následující nabídku ve výpisu (detail se překreslí).
7. Klik na **Další nabídky inzerenta** (starší varianta) / tab Inzerenti → Nabídky (nová varianta) → seznam dalších nabídek téhož inzerenta.
8. Klik na X → zavření detailu, návrat na výpis.

## Formuláře, pole a tabulky
**Pole/sekce detailu:**
- Hlavička: název pozice; firma (`KFC`, `Amrest a.s.`, `Přímý zaměstnavatel`), logo; štítek `X inzerce / Y nahlášení`; ikony telefon a chat.
- Typ práce (+ podbody `Částečně z domova/online`, `Částečně vyžaduje cestování`), Místo pracoviště, Plat, Pracovní úvazek, Smluvní vztah, Směnnost, Vhodné i pro, Ubytování, Zařazeno.
- Znalosti a zkušenosti: Vzdělání, Minimální praxe, Požadované jazyky, Jazyky výhodou, Požadované řidičské oprávnění.
- Benefity (checkboxy): 13.plat, Auto i pro soukromé účely, Příspěvek na sport.
- Popis nabídky: Co vás čeká, Co požadujeme.
- Inzerent a kontakt: Inzerent (KFC), Kontaktní osoba (Evelina Šikovná).
- Akce: Další nabídky inzerenta; Předchozí / Možnosti / Další.
- Žádná hvězda, žádné tři tečky vedle hvězdy (rozdíl proti Public).

## Pravidla a validace
- Admin varianta: bez ukládání nabídky (hvězda) a bez tlačítka tří teček vedle hvězdy.
- Štítek s fialovou ikonou telefonu a chatu indikuje, jak lze na inzerci odpovědět (telefon / chat).
- Červený štítek udává počet inzercí a nahlášení inzerenta (`2 inzerce / 60 nahlášení`).
- Klik na inzerenta vede na detail inzerenta v adminu; další nabídky inzerenta jsou dnes tab `Inzerenti → Nabídky`.
- Ikony/checkboxy benefitů jsou v screenshotu duplikované (mock chyba) – reálně jde o seznam benefitů.

## Navigace a vazby
- Vstup: `Inzerce – Výpis` klikem na kartu nabídky.
- `Možnosti` → `Inzerce – Možnosti` (→ `Inzerce – Odpovědi`, `Inzerce – Historie nahlášení`, `Inzerce – Zablokovat nabídku`, varianta `Inzerce – Odblokovat nabídku`).
- Klik na inzerenta → detail inzerenta v adminu (Inzerenti → detail; mimo rozsah této stránky).
- Další nabídky inzerenta → tab `Inzerenti → Nabídky` (nově) / tlačítko `Další nabídky inzerenta` (starší screenshot).
- Předchozí / Další → sousední nabídky ve výpisu.
- Související: `Inzerce – Možnosti`, `Inzerce – Odpovědi`.

## Data a entity
- **Nabídka práce:** název pozice, inzerent/firma (KFC, Amrest a.s.), přímý zaměstnavatel, typ práce (stálé pracoviště / z domova / cestování), adresa pracoviště, platové rozpětí, úvazek, smluvní vztah, směnnost, vhodné pro (Student, Důchodce), ubytování (zajištěné a hrazené), zařazení (Administrativa, Asistentka), vzdělání, praxe, jazyky požadované/výhodou, řidičské oprávnění, benefity, popis (Co vás čeká / Co požadujeme), kontaktní osoba (Evelina Šikovná), logo firmy, způsob odpovědi (telefon/chat).
- **Inzerent:** KFC / Amrest a.s., počet inzercí (2), počet nahlášení (60).
- **Nahlášení:** vazba na inzerenta/nabídku (historie nahlášení).

## Obrázky (co na nich skutečně je)
1. **Inzerce – detail nabídky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-detail.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-detail.png – starší úzké okno prohlížeče `http://www.actijobs.cz`, panel „Detail nabídky“ s teal X: červený štítek `2 inzerce / 60 nahlášení`, fialové ikony telefonu a chatu, titulek `Asistentka sekretariátu generálního ředitele`, firma `KFC / Amrest a.s. / Přímý zaměstnavatel`, všechny sekce (Typ práce … Zařazeno, Znalosti a zkušenosti, Benefity, Popis nabídky, Inzerent a kontakt), tlačítko `Další nabídky inzerenta`, dole `Předchozí`, `Možnosti`, `Další`. Potvrzuje většinu textu; rozchází se v „Další nabídky inzerenta“ (text říká nový tab Inzerenti → Nabídky) a ukazuje starý prohlížeč/design.

## Rozpory a otevřené otázky
- **Starší screenshot vs novější text:** text popisuje nové chování (Další nabídky inzerenta = nový tab `Inzerenti → Nabídky`, klik na inzerenta → detail inzerenta v adminu); screenshot má tlačítko `Další nabídky inzerenta` a staré okno prohlížeče.
- **Duplicita benefitů** na screenshotu (13.plat, Auto i pro soukromé účely, Příspěvek na sport vykreslené 2×).
- Text zmiňuje „červený štítek 2 inzerce / 60 nahlášení a ikony telefonu a chatu“ – na screenshotu jsou ikony v samostatných fialových čtvercích vedle červeného štítku, potvrzeno.
- Není vyobrazeno nové umístění „dalších nabídek inzerenta“ v tabu Inzerenti → Nabídky, ani detail inzerenta po kliknutí na KFC.
- Chybí chování při chybějícím kontaktu/benefitu, délka popisu, zda jsou Předchozí/Další vázány na aktuální filtrovaný výpis, a přesný vzhled nového (širokého) admin layoutu této stránky.

## Poznámka pro kroková vizualizace
- `Inzerce – Výpis` → klik karta nabídky → `Inzerce – Detail nabídky`.
- `Detail nabídky` → klik `Možnosti` → `Inzerce – Možnosti` → `Odpovědi` / `Historie nahlášení` / `Zablokovat` / `Odblokovat`.
- `Detail nabídky` → klik inzerent (`KFC`) → `Detail inzerenta (admin)` → tab `Nabídky`.
- `Detail nabídky` → klik `Předchozí` / `Další` → `Detail předchozí/následující nabídky`.
- `Detail nabídky` → klik X → `Inzerce – Výpis`.
- `Detail nabídky` → štítky inzerce/nahlášení a ikony telefon/chat = informační uzel (jak odpovědět).

## Tooling potřeba v Atrium
- Detailová stránka s hlavičkou (název, firma s logem, štítky, badge počtů) a sekcemi s ikonovými hlavičkami (Znalosti, Benefity, Popis, Inzerent a kontakt).
- Komponenty pro chipy (bílá/teal outline) a checkbox benefity; fixní spodní lišta s Předchozí / Možnosti / Další.
- Datový model nabídky s bohatými atributy a vazbou na inzerenta + nahlášení; přepínání admin/public režim (skrýt hvězdu a tři tečky).
- Rozlišení verzí screenshotu vs textu (starší screenshot s tlačítkem Další nabídky inzerenta).
- Krokový model s overlay menu Možnosti a sousedními nabídkami.
