# Společnost byla již zaregistrována - Proces pro kontaktování podpory

- **ID:** `business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory
- **Důvěryhodnost:** střední — 3 screenshoty pokrývají výchozí stav, formulář i odeslání, ale text popisuje formulářová pole, která na screenshotu nejsou (předmět, zpráva, IČO), a potvrzovací hlášku, která na screenshotu odeslání není.

## Shrnutí
Proces kontaktování podpory v případě, že firma je již zaregistrovaná a uživatel tvrdí, že na ni má právo. Z výchozího stavu „Společnost je již registrována“ klikne uživatel na `kontaktujte nás`, otevře se modal `Kontaktujte nás` s e-mailem a polem pro telefonní číslo, odešle podnět a systém vytvoří v Adminu tiket `Převzetí zaregistrované firmy` a zobrazí potvrzení s číslem tiketu.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu registrace** (`frantisek.navak` v hlavičce): může odeslat podnět podpoře; nemůže sám pokračovat v registraci.
- **Podpora / Admin:** obdrží tiket typu `Převzetí zaregistrované firmy` a řeší ověření vlastnictví firmy; odpovídá uživateli na e-mail.
- Uživatel může podnět zrušit (`Zrušit`) nebo zavřít modal (X).

## Obrazovky a stavy
### 1. Výchozí stav „Společnost je již registrována“ (business-005-clean.png)
- Stejná obrazovka jako `business/registrace/spolecnost-byla-jiz-zaregistrovana`: hlavička `frantisek.navak`, karta `Dokončení registrace / Základní údaje`, levý instrukční panel, oranžový pruh `Společnost je již registrována` + karta `Google Czech Republic s.r.o.` (Stroupežnického 3191/17, 150 00 Praha 5 - Smíchov, IČO 27604977, DIČ CZ27604977), text `Není to vaše společnost ? Zadejte IČO znovu`, teal `Zadat znovu`, linka, `Jedná se o Vaší společnost ?` se dvěma body a odkazem `kontaktujte nás`.
- Detail: v tomto screenshotu je `IČO: 27604977` a `DIČ: CZ27604977` (shodné s business-004), text věty `1) Zkontrolujte jestli, už někdo ve Vaší společnosti nevytvořil účet`.

### 2. Modal „Kontaktujte nás“ – formulář (business-006-clean-v2.png)
- Pozadí ztmavené overlayem; pod ním starší layout stránky (`Odhlásit` + `Čeština` v hlavičce, breadcrumb `🏠 - Dokončení registrace`, nadpis `Základní údaje společnosti`).
- **Modal:** bílá karta, nadpis `Kontaktujte nás` vlevo nahoře, vpravo teal kroužek s bílým X.
  - Text: `Vaši žádosti o prověření již zaregistrované firmy vytvoříme tiket, který budeme co nejdříve řešit. O průběhu a výsledku vás budeme informovat na Váš email`
  - Tučně e-mail: `frantisek.omacka@google.com`.
  - Pole `Vaše telefonní číslo *` — vlevo select s vlaječkou ČR a šipkou, vpravo hodnota `602 356 700`.
  - Šedý GDPR text pod polem: `Za účelem GDPR budou provozovatel portálu Jobs.cz, společnost LMC a další společnosti z jeho obchodní skupiny, jakožto společní správci uchovávat Vámi zadaný e-mail.` (text zjevně šablonovitý/placeholder — zmiňuje Jobs.cz/LMC místo ActiJobs/ActiUnit).
  - Dole dvě tlačítka vedle sebe: `Zrušit` (červeno-salmonové, bílý text) a `Vytvořit` (teal, bílý text).

### 3. Odesláno (business-007-clean.png)
- Nový layout: hlavička s `frantisek.navak`, karta `Dokončení registrace / Základní údaje`.
- **Levý panel** — v tomto screenshotu jsou všechny tři odrážky omylem shodné: „Zadejte v jaké zemi Vaše společnost podniká a má sídlo“ (3×) — zjevně placeholder/chyba designu.
- **Pravý sloupec (bez oranžového pruhu a karty firmy):**
  - Text: `Vaši žádosti o prověření již zaregistrované firmy jsme vytvořili tiket, který budeme co nejdříve řešit. O průběhu a výsledku Vás budeme informovat na email`
  - Tučně e-mail: `frantisek.omacka@nejlepsifirmanatrhu.cz` (jiný než v modalu `@google.com` — vzorek/nekonzistence dat).
  - Světle teal badge/pruh: ikona tiketu + tučný teal text `Tiket 02658941258`.
  - Šedý text `Pokud jste se zde ocitli omylem kliknete ZDE` (`ZDE` teal odkaz).
- **Patička:** Podmínky užívání, Obchodní podmínky, Provozovatel; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Ve stavu `Společnost je již registrována` uživatel klikne na odkaz `kontaktujte nás` → otevře se modal `Kontaktujte nás`.
2. Modal zobrazí e-mail uživatele (z účtu) a povinné pole `Vaše telefonní číslo *` s předvolbou země (ČR) → uživatel zadá telefon (`602 356 700`).
3. **Zrušit / X:** klik `Zrušit` (salmon) nebo X → modal se zavře bez odeslání, uživatel zůstává na stavu „Společnost je již registrována“.
4. **Odeslat:** klik `Vytvořit` → validace telefonu (povinné; formát neurčen) → systém založí podnět/tiket (v Adminu `Převzetí zaregistrované firmy`) → zobrazí se stav `Odesláno` s textem o vytvoření tiketu, e-mailem pro odpověď, číslem tiketu `Tiket 02658941258` a odkazem `ZDE`.
5. Uživatel zůstává na „Dokončení registrace – Základní údaje“ (bez možnosti pokračovat v registraci); čeká na vyjádření podpory e-mailem.
6. **Omyl / odchod:** klik `ZDE` → návrat/přesměrování (text „Pokud jste se zde ocitli omylem kliknete ZDE“; cíl není na stránce specifikován).

## Formuláře, pole a tabulky
- **Modal `Kontaktujte nás`:**
  - Zobrazený e-mail uživatele (read-only text, `frantisek.omacka@google.com`).
  - `Vaše telefonní číslo *` — povinné, s předvolbou země (select s vlaječkou ČR), hodnota `602 356 700`.
  - Tlačítka `Zrušit` (červené) / `Vytvořit` (teal), X pro zavření.
  - GDPR informační text (šablona Jobs.cz/LMC).
- Text stránky uvádí pole „pro předmět, zprávu, IČO a e-mail“ — na screenshotu NEJSOU (viz rozpory); jediné vstupní pole je telefon.
- Tabulky: žádné.

## Pravidla a validace
- Podnět lze odeslat jen z přihlášeného stavu „Společnost je již registrována“.
- Telefon je povinný (`*`); validace formátu není uvedena.
- Z podnětu vzniká v Adminu tiket typu `Převzetí zaregistrované firmy`.
- Po odeslání se zobrazí číslo tiketu (`Tiket 02658941258`) a informace o vyrozumění e-mailem.
- Text dossieru tvrdí, že po odeslání se zobrazí zelené hlášení „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ — na screenshotu odeslání tento text NENÍ (místo toho tiket badge a text o „co nejdříve“).
- Lhůta odpovědi: text 4 pracovní dny, screenshot neuvádí (jen „co nejdříve“).

## Navigace a vazby
- Předchozí stav: `business/registrace/spolecnost-byla-jiz-zaregistrovana` (`kontaktujte nás`).
- Po odeslání: zůstává karta `Dokončení registrace / Základní údaje` se stavem „Odesláno“ (tiket).
- Odkaz `ZDE` v odeslaném stavu → blíže neurčený návrat (pravděpodobně domů / jiná stránka; není specifikováno).
- Admin aplikace: tiket `Převzetí zaregistrované firmy` (řeší podpora).
- Související: `business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory` pouze tato stránka.

## Data a entity
- **Tiket podpory:** typ `Převzetí zaregistrované firmy`, číslo `02658941258`, stav (vytvořen/otevřený), předmět/obsah (v textu zmíněno, na screenshotu ne), kontaktní e-mail uživatele (`frantisek.omacka@google.com` / v odesláno `frantisek.omacka@nejlepsifirmanatrhu.cz`), telefon `602 356 700` (s předvolbou ČR).
- **Firma:** `Google Czech Republic s.r.o.`, IČO `27604977` (na výchozím stavu; odkaz na existující zaregistrovanou firmu).
- **Uživatel:** `frantisek.navak` v hlavičce vs. e-mail `frantisek.omacka@…` (rozdílná jména ve vzorcích — design placeholder, nikoli reálná vazba).

## Obrázky (co na nich skutečně je)
- **1. Již zaregistrovaná – výchozí stav** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-005-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-005-clean.png
  - Stejné UI jako business-004: oranžové hlášení `Společnost je již registrována`, karta `Google Czech Republic s.r.o.` s adresou/IČO/DIČ, `Zadat znovu`, `Jedná se o Vaší společnost ?` s teal odkazem `kontaktujte nás`.
  - **Potvrzuje text** (výchozí stav s odkazem kontaktujte nás).
- **2. Kontaktujte nás – formulář** — `local`: `.../2026-11/business-006-clean-v2.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-006-clean-v2.png
  - Starší layout pod overlayem (`Odhlásit`/`Čeština`, breadcrumb, `Základní údaje společnosti`). Modal `Kontaktujte nás` s textem o vytvoření tiketu, e-mailem `frantisek.omacka@google.com`, polem `Vaše telefonní číslo *` (vlaječka ČR + `602 356 700`), GDPR textem (Jobs.cz/LMC) a tlačítky `Zrušit` (salmon) / `Vytvořit` (teal).
  - **Rozchází se s textem:** text popisuje pole pro předmět, zprávu, IČO a e-mail; screenshot má jen zobrazený e-mail a pole telefon. Text zmiňuje tlačítka `Zrušit / Vytvořit` (sedí).
- **3. Kontaktujte nás – odesláno** — `local`: `.../2026-11/business-007-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-007-clean.png
  - Nový layout; text „Vaši žádosti … jsme vytvořili tiket…“, e-mail `frantisek.omacka@nejlepsifirmanatrhu.cz`, světle teal badge `Tiket 02658941258` s ikonou tiketu, text `Pokud jste se zde ocitli omylem kliknete ZDE`. Levý panel s 3× zduplikovanou první instrukcí.
  - **Rozchází se s textem:** text uvádí zelené hlášení „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ — nic takového na screenshotu není; je tam tiket badge a text o „co nejdříve“. Dále text neuvádí odkaz `ZDE`.
- **Contact sheet:** `.../contact-sheets/business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory-contact.jpg` — 3 obrázky vedle sebe, čitelný, potvrzuje výše uvedené.

## Rozpory a otevřené otázky
- **Pole formuláře:** text „předmět, zpráva, IČO a e-mail“ vs. screenshot jen e-mail (read-only zobrazení) + `Vaše telefonní číslo *`. Text je pravděpodobně ze starší verze nebo obecného zadání.
- **Potvrzení odeslání:** text zelená hláška „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ vs. screenshot text „…vytvořili tiket…“, badge `Tiket 02658941258`, odkaz `ZDE`; o 4 pracovních dnech screenshot nic neříká.
- **E-mail nekonzistentní:** v modalu `frantisek.omacka@google.com`, v odesláno `frantisek.omacka@nejlepsifirmanatrhu.cz`; hlavička uživatele `frantisek.navak`. Designové placeholdery.
- **GDPR text** zmiňuje „portálu Jobs.cz, společnost LMC“ — nesedí k ActiJobs/ActiUnit; zřejmě převzatá šablona. Text mluví o uchovávání e-mailu, ale pole je telefon.
- **Duplikované instrukce** v levém panelu na screenshotu odeslání (3× stejná věta) — chyba designu.
- **Starší vs. novější layout** (006 starý vs. 005/007 nový) a různé nadpisy (`Základní údaje společnosti` vs. `Dokončení registrace / Základní údaje`).
- **Cíl odkazu `ZDE`** není specifikován.
- **Admin tiket** „Převzetí zaregistrované firmy“ je zmíněn jen v poznámce pro vývoj; není doloženo, jaká pole tiket obsahuje (zda přebírá telefon, e-mail, firmu).
- Chybí popis validace telefonu a chování při selhání odeslání.

## Poznámka pro krokovou vizualizaci
- `Společnost je již registrována` → klik `kontaktujte nás` → `Modal Kontaktujte nás` (e-mail read-only + `Vaše telefonní číslo *` s předvolbou země).
- Z modalu: `Zrušit` / X → zpět na `Společnost je již registrována`.
- Z modalu: `Vytvořit` → validace telefonu → `Odesláno: tiket vytvořen` (text, e-mail, `Tiket 02658941258`, odkaz `ZDE`) → (Admin) `Tiket Převzetí zaregistrované firmy` → čekání na odpověď podpory e-mailem.
- Z odeslaného stavu: klik `ZDE` → `Návrat (cíl TBD)`.

## Tooling potřeba v Atrium
- Modálový formulář s read-only zobrazením e-mailu, polem telefonu s předvolbou země, dvěma tlačítky (destruktivní/salmon Zrušit vs. teal Vytvořit) a info textem.
- Stavová obrazovka „tiket vytvořen“ s badge čísla tiketu a odkazem na návrat; evidence vytvořeného tiketu v Adminu (typ Převzetí zaregistrované firmy).
- Zachycení rozporů text vs. screenshot (chybějící pole, jiná potvrzovací hláška, placeholder GDPR text, nekonzistentní e-maily).
