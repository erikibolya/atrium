# Banky – Úprava banky

- **ID:** `admin/nastaveni-O0t/banky-uprava-banky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-uprava-banky
- **Důvěryhodnost:** střední – 4 screenshoty pokrývají celý tok (předvyplněný formulář → úprava → potvrzení → uloženo) a text s nimi sedí; nekonzistence: label „Kod banky“ bez diakritiky, název „Nova Bank“ vs. „Nova bank“, v potvrzení je název banky zvýrazněn růžovo-vínovou barvou, tlačítko „Ok“. Chybí validace a chybové stavy.

## Shrnutí
**Úprava banky** se otevírá z menu **Možnosti** na řádku banky (akce **Upravit**; menu popsáno na stránce **Banky – Výpis**). Formulář **Úprava banky** je předvyplněný původními údaji (Air bank, 3030, AIRACZPP), uživatel je může změnit (Nova Bank, 3030, AIRACZPP), pokračuje na potvrzení „Opravdu si přejete přidat úpravu údajů banky?“ a po uložení vidí hlášku **„Úprava údajů banky byla uložena“**.

## Aktéři a oprávnění
- **Admin** v administraci → Nastavení → Banky → Možnosti → Upravit. Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace nevstupují.

## Obrazovky a stavy
Všechny stavy jsou bílé modaly na šedém overlayi, zaoblené rohy, titulek vlevo + teal **✕** vpravo nahoře.
1. **Úprava banky – původní údaje** (obr. 1, `banky-uprava-01.png`):
   - Titulek **„Úprava banky“** + teal ✕.
   - Tři předvyplněná pole s povinnými labely „Název banky *“, „Kod banky *“ (bez diakritiky), „SWIFT *“: hodnoty **„Air bank“**, **„3030“**, **„AIRACZPP“**.
   - Patička: **„Zrušit“** (bílé outline, teal text) a **„Pokračovat“** (teal vyplněné).
2. **Úprava banky – nové údaje** (obr. 2, `banky-uprava-02.png`):
   - Stejný modál, upraveno: Název banky **„Nova Bank“**, Kod banky **„3030“**, SWIFT **„AIRACZPP“**. Tlačítka Zrušit / Pokračovat.
3. **Úprava banky – potvrzení** (obr. 3, `banky-uprava-03.png`):
   - Titulek **„Úprava banky“** + ✕.
   - Centrovaný text **„Opravdu si přejete přidat úpravu údajů banky ?“** (mezera před otazníkem; formulace „přidat úpravu“).
   - Odděleno linkou; rekapitulace vlevo: tučně **vínovo/růžovou barvou „Nova bank“** (malé b!), pod ním šedě **„3030“**, pod ním šedě **„AIRACZPP“**.
   - Patička: **„Zpět“** (outline, teal text) a **„Uložit“** (teal vyplněné).
4. **Úprava banky – uloženo** (obr. 4, `banky-uprava-04.png`):
   - Titulek **„Úprava banky“** + ✕.
   - Světle teal kruh s teal fajfkou ✓, text **„Úprava údajů banky byla uložena“**.
   - Patička: teal tlačítko **„Ok“** (centrované).

## Uživatelský průběh (kroky)
1. Admin v **Banky – Výpis** klikne na řádek banky → modál **Možnosti** → klikne **Upravit** → systém otevře **Úprava banky** s předvyplněnými údaji (Air bank, 3030, AIRACZPP).
2. Admin upraví pole (např. název na **Nova Bank**).
   - **Zrušit** / **✕** → zavření bez uložení (předpoklad UI vzoru, text neuvádí).
3. Admin klikne **Pokračovat** → systém zobrazí potvrzení **„Opravdu si přejete přidat úpravu údajů banky ?“** s rekapitulací Nova bank / 3030 / AIRACZPP.
4. V potvrzení:
   - **Zpět** → návrat na formulář s upravenými údaji.
   - **Uložit** → systém uloží změnu → zobrazí výsledek **„Úprava údajů banky byla uložena“**.
5. Admin klikne **Ok** → zavření modalu → návrat do seznamu bank (řádek banky nese nový název – odvozeno, screenshot návratu chybí).
6. Chybové stavy (nevyplněné pole, duplicita) nejsou zdokumentovány.

## Formuláře, pole a tabulky
- **Úprava banky** (formulář):
  - `Název banky *` – text, povinné, předvyplněno „Air bank“ → upraveno „Nova Bank“.
  - `Kod banky *` – text/kód, povinné, předvyplněno „3030“ (nezměněno).
  - `SWIFT *` – text, povinné, předvyplněno „AIRACZPP“ (nezměněno).
- Tlačítka formuláře: **Zrušit**, **Pokračovat**.
- Potvrzení: otázka „Opravdu si přejete přidat úpravu údajů banky ?“ + rekapitulace (název vínovou barvou, kód, SWIFT), tlačítka **Zpět**, **Uložit**.
- Výsledek: hláška **„Úprava údajů banky byla uložena“**, tlačítko **Ok**.
- Zavírací **✕**.

## Pravidla a validace
- Formulář je předvyplněn aktuálními údaji banky; měnit lze všechna tři pole (v ukázce jen název).
- Všechna pole jsou povinná (hvězdička *).
- Změna vyžaduje mezikrok potvrzení tlačítkem **Uložit**.
- Po uložení hláška „Úprava údajů banky byla uložena“.
- Validace formátu kódu/SWIFT ani duplicit nejsou uvedeny.
- Pozn.: text potvrzení říká „přidat úpravu údajů banky“ (zvláštní formulace – pravděpodobně šablona pro přidání).

## Navigace a vazby
- Vstup: **Banky – Výpis** → klik na řádek banky → **Možnosti** → **Upravit**.
- Související stránky: **Banky – Výpis**, **Banky – Přidání banky**, **Banky – Smazání banky**.
- Po **Ok** návrat do výpisu bank (odvozeno).

## Data a entity
- **Banka**: název (Air bank → Nova Bank / v potvrzení „Nova bank“), kód (3030), SWIFT (AIRACZPP), stát (Česká Republika – z výpisu bank).
- **Potvrzení** – rekapitulace upravených hodnot.

## Obrázky (co na nich skutečně je)
1. **Úprava banky – původní údaje** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/banky-uprava-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-uprava-01.png
   - Modál „Úprava banky“, ✕, předvyplněno Air bank / 3030 / AIRACZPP, labely „Název banky *“, „Kod banky *“, „SWIFT *“, tlačítka Zrušit / Pokračovat. Potvrzuje text; „Kod banky“ bez diakritiky vs. text „Kód banky“.
2. **Úprava banky – nové údaje** – `.../2026-11/banky-uprava-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-uprava-02.png
   - Vyplněno „Nova Bank“, 3030, AIRACZPP, tlačítka Zrušit/Pokračovat. Potvrzuje text.
3. **Úprava banky – potvrzení** – `.../2026-11/banky-uprava-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-uprava-03.png
   - „Opravdu si přejete přidat úpravu údajů banky ?“, rekapitulace „Nova bank“ (vínově/růžově tučně), 3030, AIRACZPP, tlačítka Zpět / Uložit. Potvrzuje text; název „Nova bank“ (malé b) vs. „Nova Bank“ ve formuláři.
4. **Úprava banky – uloženo** – `.../2026-11/banky-uprava-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-uprava-04.png
   - Fajfka v kruhu, „Úprava údajů banky byla uložena“, teal „Ok“. Potvrzuje text.
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/banky-uprava-banky-contact.jpg`.

## Rozpory a otevřené otázky
- Název banky: formulář **„Nova Bank“** vs. potvrzení **„Nova bank“**; text v odstavci „Nova Bank“ a v potvrzení „Nova bank“ – přebírá obě varianty (mock nekonzistence).
- Label **„Kod banky“** na screenshotech vs. **„Kód banky“** v textu.
- V potvrzení má název banky **vínovou/růžovou barvu** (jinde v potvrzení přidání banky je tmavý) – není vysvětleno, zda jde o zvýraznění změny, nebo mock chybu.
- Formulace „Opravdu si přejete **přidat úpravu** údajů banky ?“ je gramaticky zvláštní (šablona po přidání).
- Tlačítko **„Ok“** vs. „OK“ jinde.
- Chybí validace, chybové stavy a screenshot návratu do seznamu po uložení.
- V seznamu souvisejících odkazů je dvakrát „Banky – Výpis“ (duplicita v původní stránce).

## Poznámka pro krokovou vizualizaci
- `Banky – Výpis → Klik řádek banky → Možnosti → Klik Upravit → Modál Úprava banky (předvyplněný: Air bank / 3030 / AIRACZPP)`.
- `Úprava banky → Změnit Název banky na Nova Bank → Klik Pokračovat → Potvrzení „Opravdu si přejete přidat úpravu údajů banky?“`.
- `Potvrzení → Klik Zpět → Úprava banky (nové údaje)`; `Potvrzení → Klik Uložit → Výsledek „Úprava údajů banky byla uložena“ → Klik Ok → Banky – Výpis`.
- `Úprava banky → Klik Zrušit / ✕ → Zavřeno`.

## Tooling potřeba v Atrium
- Stejný vícekrokový modálový formulář jako u přidání banky, ale s předvyplněnými hodnotami entity (edit mode).
- Diff/změna hodnot v potvrzení (volitelně zvýraznění změněného pole) a výsledková hláška.
- Vazba na existující záznam banky a refresh seznamu po uložení.
