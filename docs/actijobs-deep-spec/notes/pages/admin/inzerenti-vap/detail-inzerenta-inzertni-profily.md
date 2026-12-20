# Detail inzerenta – Inzertní profily

- **ID:** `admin/inzerenti-vap/detail-inzerenta-inzertni-profily`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-inzertni-profily
- **Důvěryhodnost:** střední (text + 13 screenshotů/contact sheet; text sám přiznává duplicitní breadcrumb a překlep v názvu mockupu; některé texty pruhů jsou na screenshotu kratší než jejich popis v textu)

## Shrnutí
Tab **Inzertní profily** v detailu inzerenta zobrazuje profily vytvořené pod účtem inzerenta (firmy/známky zaměstnavatele). Každý profil má název, firmu, počet zaměstnanců, typ profilu, obory, logo, stav Aktivní/Neaktivní a schvalovací stavy názvu, loga a celého profilu. Detail profilu ukazuje logo s nastavením zobrazení (V detailu inzerenta, V inzerátu, Jako významný zaměstnavatel), základní údaje a menu Možnosti (Smazat logo, Úprava názvu profilu). Otevírá se z detailu inzerenta nebo z menu Možnosti.

## Aktéři a oprávnění
- **Admin** – vidí profily inzerenta, otevírá detail profilu, maže logo, spravuje název profilu (větev Dle firmy / Vlastní, v administraci navíc varianta s aktuálním a novým názvem a stavem tiketu).
- **Inzerent / firma** – vlastník profilů; schvalování názvu a loga podléhá schválení (admin/ověření).
- **Veřejnost / uchazeč** – neaktivní profil se nezobrazuje uživatelům; logo může být vidět v detailu inzerenta, v inzerátu a jako významný zaměstnavatel.

## Obrazovky a stavy
### 1. Výpis profilů – Obr. 1 (inzr-profily-vypis.png)
- Header „Logo napis“ / breadcrumb „Inzerenti · Detail inzerenta · Inzertní profily“ / „Oznámení Odhlášení“; levé menu Dashboard, Tikety, **Inzerenti**, Inzerce, Promo kódy, Editace položek, Nastavení.
- Karty profilů (bílá karta, oddělené linkami): název (teal tučně), řádky s ikonami: firma, počet zaměstnanců, typ profilu, obory (zkráceně „Gastronomie, Cestovní ruch a ubytování, Elektrotechnika …“); vpravo logo (u některých), štítek stavu a tlačítko „…“ (menu). Některé karty mají pod tím barevný pruh.
  - **Amrest a.s.** – Amrest a.s., 1000 - 1500, Přímý zaměstnavatel, Gastro…; logo AmRest; **Aktivní**; „…“.
  - **American restaurant** – stejné údaje; bez loga; **Neaktivní**; „…“.
  - **La Tagliatella** – aktivní, logo; oranžový pruh „Nový název "Pizza Tagliatela" byl odeslán ke schválení“ / „Název se schvaluje ve všední dny a trvá maximálně 48h“.
  - **Burger King** – aktivní, logo Burger King; červený pruh „Název "Starbucks" nebyl schválen“ / „Název profilu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“
  - **KFC** – neaktivní, logo; oranžový pruh „Profil byl odeslán ke schválení“ / „Profil se schvaluje ve všední dny a trvá maximálně 48h“.
  - **????** (firma USAREST) – neaktivní, logo; červený pruh „Profil nebyl schválen“ / „Název profilu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“

### 2. Detail profilu – aktivní – Obr. 2 (inzr-profily-detail-aktivni.png)
- Breadcrumb **„Inzerenti · Detail inzerenta · Detail inzertního profilu · Detail inzertního profilu“** (duplicitní – text to přiznává).
- Karta: vlevo nahoře název („KFC“ v mockupu, zatímco v Základních údajích je „Amrest a.s.“), vpravo štítek **Aktivní** (zelený).
- **Logo blok:** náhled loga AmRest + vpravo nahoře tlačítko s ikonou koše (smazat logo); vedle nadpis „Zobrazení loga“ a tři řádky: „V detailu inzerenta ✔ (i)“, „V inzerátu ✘ (i)“, „Jako významný zaměstnavatel ✘ (i)“ (nesplněné volby šedě).
- **Základní údaje:** sekce s ikonou dokumentu, vpravo nahoře tlačítko tužka (editace); řádky: Název profilu (Amrest a.s.), Firma (Amrest a.s.), Typ profilu (Přímý zaměstnavatel), Počet zaměstnanců (1 000 - 1 500), Obory (Gastronomie).
- Dole široké tlačítko **„… Možnosti“**.

### 3. Stavy profilu – Obr. 3–10
- **Neaktivní (Obr. 3)** – červený štítek Neaktivní, jinak stejné údaje jako aktivní.
- **Název čeká na schválení (Obr. 4)** – oranžový pruh „Nový název "KFC" byl odeslán ke schválení“; stav Aktivní; (v mockupu název v hlavičce KFC vs Název profilu Amrest a.s.).
- **Nové logo odesláno ke schválení (Obr. 5)** – oranžový pruh „Nové logo bylo odesláno ke schválení“; stav Aktivní.
- **Profil odeslán ke schválení (Obr. 6)** – oranžový pruh „Profil byl odeslán ke schválení“; stav Neaktivní (červený štítek).
- **Bez loga (Obr. 7)** – prázdné místo místo loga, místo něj jen tlačítko pro nahrání loga.
- **Logo bylo zablokováno (Obr. 8)** – červený pruh „Logo bylo zablokováno“ (na screenshotu jen titulek, bez dalšího textu); stav Aktivní.
- **Název nebyl schválen (Obr. 9)** – červený pruh „Název "KFC" nebyl schválen“ (na screenshotu jen titulek); stav Aktivní.
- **Odblokování loga nebylo schváleno (Obr. 10)** – červený pruh „Odblokování loga (nové logo) nebylo schváleno“; stav Aktivní.

### 4. Smazání loga – Obr. 11–13
- **Menu Možnosti (Obr. 11):** modal „Možnosti“ s X, položky **Smazat logo** a **Úprava názvu profilu**.
- **Potvrzení (Obr. 12):** modal „Smazat logo“ s X: „Opravdu si přejete smazat logo ?“; tlačítka **Zrušit** (bílé) a **Smazat** (červené).
- **Hotovo (Obr. 13):** modal „Smazat logo“: zelená fajfka, „Logo bylo úspěšně smazáno“, tlačítko **Ok** (teal).

### 5. Úprava názvu profilu (text)
- Dvě větve: **Dle firmy** (výběr z názvů firem) a **Vlastní** (ruční zadání). Detailní popis v knize Můj účet – Název profilu – změna.
- V administraci navíc varianta s aktuálním a novým názvem a stav, kdy k profilu existuje tiket.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail inzerenta → Inzertní profily** (nebo Možnosti inzerenta) → výpis karet profilů se stavem Aktivní/Neaktivní, případně pruhem čeká/neschváleno.
2. Klikne na **profil / jeho menu „…“** → otevře se Detail inzertního profilu (logo + Zobrazení loga, Základní údaje, Možnosti).
3. V detailu profilu zkontroluje **Zobrazení loga** (V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel – fajfka/křížek) a může upravit **Základní údaje** tlačítkem tužka.
4. Klikne na **„… Možnosti“** → modal Možnosti → **Úprava názvu profilu** → větev **Dle firmy** (výběr názvu firmy) nebo **Vlastní** (ruční název) → název se odešle ke schválení (pruh „Nový název … byl odeslán ke schválení“; v administraci varianta s aktuálním/novým názvem a existence tiketu).
5. Klikne na **„… Možnosti“** → **Smazat logo** → potvrzení „Opravdu si přejete smazat logo?“ → **Smazat** → výsledek „Logo bylo úspěšně smazáno“ + Ok (nevratné).
6. Alternativně klikne na ikonu koše u loga → stejný dialog smazání.
7. Zobrazení stavů: při odeslání názvu/loga/profilu ke schválení → oranžový pruh + 48h ve všední dny; při zamítnutí → červený pruh s kontaktem na ověření (v seznamu) nebo stručný titulek (v detailu).
8. Neaktivní profil se uživatelům nezobrazuje; při nahrání loga bez loga je místo náhledu tlačítko nahrání.

## Formuláře, pole a tabulky
- **Karta výpisu:** název, firma, počet zaměstnanců (1000 - 1500), typ profilu (Přímý zaměstnavatel), obory, logo, stav (Aktivní/Neaktivní), tlačítko „…“, případně pruh.
- **Detail:** název, štítek stavu, logo + tlačítko koš, Zobrazení loga (3 volby s ✔/✘ a info ikonou), Základní údaje (Název profilu, Firma, Typ profilu, Počet zaměstnanců, Obory), tlačítko Možnosti.
- **Modal Možnosti:** Smazat logo, Úprava názvu profilu.
- **Smazat logo:** potvrzení + Zrušit / Smazat; výsledek + Ok.
- **Úprava názvu:** Dle firmy (výběr z firem) / Vlastní (ruční zadání); v adminu aktuální a nový název + tiket.

## Pravidla a validace
- Profil může být aktivní nebo neaktivní; **neaktivní profil se nezobrazuje uživatelům**.
- Logo lze zobrazit v **detailu inzerenta**, **v inzerátu** (text Poznámky: v jiných částech dokumentace „v inzerci“ – sjednotit terminologii) a jako **významného zaměstnavatele**.
- Změna názvu a nové logo podléhají **schválení**; schvalování názvu/profilu probíhá ve **všední dny, max. 48 h**.
- Smazání loga je **nevratné** a potvrzuje se dialogem.
- Neschválený název/profil nese kontakt `overeni@actijobs.com`, `+420 123 456 789`.
- Údaje v mockupu jsou nekonzistentní (KFC hlavička vs Amrest název; „Pizza Tagliatela“ vs La Tagliatella; „Starbucks“ vs Burger King; „????“ vs USAREST) – vzorová data.

## Navigace a vazby
- Odkaz **Můj účet – Název profilu – změna** (`muj-ucet-sUe/page/nazev-profilu-zmena`), **Můj účet – Inzertní profily** (`muj-ucet-sUe/chapter/inzertni-profily`).
- Související: Detail inzerenta – Stavy, Možnosti inzerenta.
- Modaly: Možnosti, Smazat logo (potvrzení/hotovo).

## Data a entity
- **Inzertní profil:** název, firma, typ profilu (Přímý zaměstnavatel), počet zaměstnanců (pásmo 1 000 - 1 500), obory, logo, zobrazení loga (3 příznaky), stav (Aktivní/Neaktivní), stav schvalování názvu/loga/profilu, tiket, historie názvů.

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta – Inzertní profily** — `.../2026-12/inzr-profily-vypis.png` — výpis 6 profilů (Amrest a.s. Aktivní, American restaurant Neaktivní, La Tagliatella Aktivní + oranžový pruh „Nový název "Pizza Tagliatela"…“, Burger King Aktivní + červený pruh „Název "Starbucks" nebyl schválen…“, KFC Neaktivní + oranžový pruh „Profil byl odeslán ke schválení…“, ???? Neaktivní + červený pruh „Profil nebyl schválen…“). Potvrzuje text.
2. **Detail inzertního profilu – aktivní** — `.../2026-12/inzr-profily-detail-aktivni.png` — hlavička KFC, Aktivní, logo AmRest s košem, Zobrazení loga (V detailu inzerenta ✔, V inzerátu ✘, Jako významný zaměstnavatel ✘), Základní údaje (Amrest a.s., Amrest a.s., Přímý zaměstnavatel, 1 000 - 1 500, Gastronomie) s tužkou, Možnosti; duplicitní breadcrumb „… · Detail inzertního profilu · Detail inzertního profilu“. Potvrzuje text (vč. duplicity breadcrumbu).
3. **Inzertní profil – neaktivní** — `.../2026-12/inzr-profily-detail-neaktivni.png` — červený štítek Neaktivní, stejné údaje. Potvrzuje text.
4. **Inzertní profil – název čeká na schválení** — `.../2026-12/inzr-profily-detail-nazev-ceka.png` — oranžový pruh „Nový název "KFC" byl odeslán ke schválení“, stav Aktivní, název v hlavičce KFC vs Název profilu Amrest a.s. Potvrzuje text (mockup nekonzistence).
5. **Inzertní profil – nové logo ke schválení** — `.../2026-12/inzr-profily-detail-nove-logo.png` — oranžový pruh „Nové logo bylo odesláno ke schválení“, stav Aktivní. Potvrzuje text.
6. **Inzertní profil – profil odeslán ke schválení** — `.../2026-12/inzr-profily-detail-profil-odeslan.png` — oranžový pruh „Profil byl odeslán ke schválení“, stav Neaktivní. Potvrzuje text.
7. **Inzertní profil – bez loga** — `.../2026-12/inzr-profily-detail-bez-loga.png` — prázdné místo loga + tlačítko nahrání. Potvrzuje text.
8. **Inzertní profil – logo zablokováno** — `.../2026-12/inzr-profily-detail-logo-zablokovano.png` — červený pruh „Logo bylo zablokováno“ (jen titulek), stav Aktivní. **Částečně se rozchází** – text popisuje „informaci o zablokování loga a výzvu k nápravě“, na screenshotu je jen titulek.
9. **Inzertní profil – název nebyl schválen** — `.../2026-12/inzr-profily-detail-nazev-neschvalen.png` — červený pruh „Název "KFC" nebyl schválen“ (jen titulek); text popisuje „s kontaktem pro ověření“ – ten je vidět jen ve výpisu, nikoli v detailu.
10. **Inzertní profil – odblokování loga nebylo schváleno** — `.../2026-12/inzr-profily-detail-odblokovani-loga.png` — červený pruh „Odblokování loga (nové logo) nebylo schváleno“. Potvrzuje text.
11. **Smazání loga – menu** — `.../2026-12/inzr-profily-smazani-menu.png` — modal Možnosti (Smazat logo, Úprava názvu profilu). Potvrzuje text.
12. **Smazání loga – potvrzení** — `.../2026-12/inzr-profily-smazani-potvrzeni.png` — modal „Smazat logo“, „Opravdu si přejete smazat logo ?“, Zrušit / Smazat (červené). Potvrzuje text.
13. **Smazání loga – hotovo** — `.../2026-12/inzr-profily-smazani-hotovo.png` — „Logo bylo úspěšně smazáno“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- **Duplicitní breadcrumb** „Detail inzertního profilu · Detail inzertního profilu“ – přiznáno v textu i na Obr. 2–10.
- **Překlep v mockupu:** text zmiňuje název mockupu „Deatail - Profil byl odeslán ke schválení“ – na screenshotu Obr. 6 je vidět breadcrumb bez „Deatail“ (jen „… · Detail inzertního profilu · Detail inzertního profilu“); překlad/artefakt v původním mockupu.
- **Terminologie:** „V inzerátu“ (detail) vs „V inzerci“ (jiné části dokumentace) – sjednotit.
- **Pruhy v detailu jsou kratší než text:** u „Logo bylo zablokováno“ a „Název nebyl schválen“ text popisuje výzvu k nápravě / kontakt pro ověření, ale screenshoty ukazují jen titulek pruhu (kontakt je ve výpisu).
- **Smíchání dat:** hlavička „KFC“ vs Základní údaje „Amrest a.s.“; logo AmRest u KFC; v seznamu „Pizza Tagliatela“ vs La Tagliatella, „Starbucks“ vs Burger King, „????“.
- Není popsáno, co přesně zobrazuje stav s tiketem (text jen říká, že v administraci existuje varianta s aktuálním/novým názvem a stavem, kdy k profilu existuje tiket).

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta` → tab **Inzertní profily** → `Výpis profilů` (karty s logem, firmou, počtem zaměstnanců, typem, obory, štítkem Aktivní/Neaktivní, menu „…“ a pruhy čeká/neschváleno).
- `Výpis profilů` → klik profil / „…“ → `Detail inzertního profilu` (logo + koš, Zobrazení loga ✔/✘, Základní údaje s tužkou, tlačítko Možnosti).
- `Detail profilu` → **Možnosti** → `Modal Možnosti`:
  - `Smazat logo` → `Potvrzení Smazat logo` → `Smazat` → `Hotovo: Logo bylo úspěšně smazáno`.
  - `Úprava názvu profilu` → větev `Dle firmy` (výběr firmy) | `Vlastní` (ruční název) → odeslání ke schválení → pruh „Nový název … byl odeslán ke schválení“ (v adminu varianta aktuální/nový název + tiket).
- Stavy detailu jako větve: Neaktivní | Název čeká na schválení | Nové logo ke schválení | Profil odeslán ke schválení | Bez loga | Logo zablokováno | Název neschválen | Odblokování loga neschváleno.
- `Detail profilu` → `Možnosti → Úprava názvu` → odkaz na `Můj účet – Název profilu – změna`.

## Tooling potřeba v Atrium
- Karty profilů s logem, metadaty, barevným stavovým štítkem, „…“ menu a inline pruhy (oranžové čeká / červené neschváleno s kontaktem).
- Detailní karta s bloky (logo + nastavení zobrazení se symboly ✔/✘ a info tooltip, Základní údaje s edit ikonou, bottom Možnosti).
- Modaly Možnosti / potvrzení mazání (destruktivní červené tlačítko) / výsledkový modal s fajfkou.
- Stavový automat schvalování názvu/loga/profilu (čeká → schváleno/neschváleno, 48h) a vazba na tiket.
