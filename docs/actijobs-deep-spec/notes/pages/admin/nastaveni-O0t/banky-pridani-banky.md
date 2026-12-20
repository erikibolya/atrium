# Banky – Přidání banky

- **ID:** `admin/nastaveni-O0t/banky-pridani-banky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-pridani-banky
- **Důvěryhodnost:** střední – 4 screenshoty pokrývají celý tok (prázdný formulář → vyplněný → potvrzení → výsledek), ale mají drobné nekonzistence: label „Kod banky“ bez diakritiky vs. text „Kód banky“, název „Air bank“ vs. „Air Bank“, tlačítko „Ok“ vs. jinde „OK“, a chybí chybové/validační stavy.

## Shrnutí
**Přidání banky** se otevírá tlačítkem **Přidat položku** v seznamu bank (**Banky – Výpis**). Formulář **Nová banka** má tři povinná pole – **Název banky**, **Kod banky**, **SWIFT** – a tlačítka **Zrušit** / **Pokračovat**. Po kliknutí na Pokračovat následuje potvrzení „Opravdu si přejete přidat tuto banku?“ s rekapitulací údajů a tlačítky **Zpět** / **Uložit**, poté výsledková hláška **„Banka byla přidána“**.

## Aktéři a oprávnění
- **Admin** v administraci → Nastavení → Banky (číselník bank pro stát). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace nevstupují.

## Obrazovky a stavy
Všechny stavy jsou bílé modaly na šedém overlayi se zaoblenými rohy, titulkem vlevo nahoře a teal **✕** vpravo nahoře, hlavička oddělená linkou.
1. **Nová banka – prázdný formulář** (obr. 1, `banky-nova-01.png`):
   - Titulek **„Nová banka“** + teal ✕.
   - Tři pole pod sebou, každé s tučným tmavým labelem a teal hvězdičkou (povinné): **„Název banky *“**, **„Kod banky *“** (bez diakritiky), **„SWIFT *“**. Inputy bílé, šedý rámeček, zaoblené, prázdné.
   - Patička (světle šedá, oddělená): dvě tlačítka vedle sebe – **„Zrušit“** (bílé outline, teal text) a **„Pokračovat“** (teal vyplněné, bílý text).
2. **Nová banka – vyplněný formulář** (obr. 2, `banky-nova-02.png`):
   - Stejný modál, vyplněno: Název banky **„Air bank“**, Kod banky **„3030“**, SWIFT **„AIRACZPP“**. Tlačítka Zrušit / Pokračovat.
3. **Nová banka – potvrzení** (obr. 3, `banky-nova-03.png`):
   - Titulek **„Nová banka“** + ✕.
   - Centrovaný dotaz **„Opravdu si přejete přidat tuto banku ?“** (mezera před otazníkem), odděleno linkou.
   - Rekapitulace vlevo: tučně tmavě **„Air Bank“** (velké B), pod ním šedě **„3030“**, pod ním šedě **„AIRACZPP“** (každý na vlastním řádku).
   - Patička: **„Zpět“** (bílé outline, teal text) a **„Uložit“** (teal vyplněné).
4. **Banka byla přidána – výsledek** (obr. 4, `banky-nova-04.png`):
   - Titulek **„Nová banka“** + ✕.
   - Světle teal kruh s teal fajfkou ✓, pod ním text **„Banka byla přidána“**.
   - Patička: teal tlačítko **„Ok“** (bílý text, centrované; pozn. „Ok“, nikoli „OK“).

## Uživatelský průběh (kroky)
1. Admin v **Banky – Výpis** klikne na **+ Přidat položku** → systém otevře modál **Nová banka** s prázdnými povinnými poli.
2. Admin vyplní **Název banky** (Air bank), **Kod banky** (3030), **SWIFT** (AIRACZPP).
   - Klik **Zrušit** → zavření formuláře bez uložení (předpoklad; text neuvádí).
   - Klik **✕** → zavření bez uložení.
3. Admin klikne **Pokračovat** → systém přejde na potvrzení **„Opravdu si přejete přidat tuto banku ?“** s rekapitulací Air Bank / 3030 / AIRACZPP.
4. V potvrzení:
   - **Zpět** → návrat na vyplněný formulář (údaje zůstávají).
   - **Uložit** → systém uloží banku → zobrazí výsledek „Banka byla přidána“.
5. Admin klikne **Ok** → zavření modalu → návrat do seznamu bank (nová banka přibude; samotný návrat není na screenshotu, jen důsledek).
6. Chybový stav (nevyplněné povinné pole / neplatný formát) není na screenshotu – nelze popsat hlášky.

## Formuláře, pole a tabulky
- **Nová banka** (formulář):
  - `Název banky *` – text, povinné (příklad „Air bank“ / v potvrzení „Air Bank“).
  - `Kod banky *` – text/kód, povinné (příklad „3030“).
  - `SWIFT *` – text, povinné (příklad „AIRACZPP“).
- Tlačítka formuláře: **Zrušit**, **Pokračovat**.
- Potvrzení: otázka + rekapitulace (název, kód, SWIFT), tlačítka **Zpět**, **Uložit**.
- Výsledek: hláška **Banka byla přidána**, tlačítko **Ok**.
- Zavírací **✕**.

## Pravidla a validace
- Všechna tři pole jsou povinná (hvězdička * u labelu, text „vše povinné“).
- Před uložením je vždy mezikrok potvrzení s rekapitulací.
- Po uložení hláška „Banka byla přidána“.
- Formát validace (kód banky 4 číslice? SWIFT 8/11 znaků?) není v textu ani na screenshotech popsán.
- Pozn.: v seznamu bank je „Air Bank“; na formuláři uživatel zadal „Air bank“, potvrzení zobrazuje „Air Bank“ – pravděpodobně jen nekonzistentní mock, ne automatická úprava case.

## Navigace a vazby
- Vstup: **Banky – Výpis** → tlačítko **+ Přidat položku**.
- Související stránky: **Banky – Výpis**, **Banky – Úprava banky**, **Banky – Smazání banky**.
- Po **Ok** návrat do výpisu bank (odvozeno).

## Data a entity
- **Banka**: název (Air bank / Air Bank), kód (3030), SWIFT (AIRACZPP), vazba na vybraný stát v seznamu bank (Česká Republika).
- **Potvrzení** – rekapitulace zadaných hodnot.

## Obrázky (co na nich skutečně je)
1. **Nová banka – prázdný formulář** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/banky-nova-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-nova-01.png
   - Modál „Nová banka“, ✕, prázdná pole „Název banky *“, „Kod banky *“, „SWIFT *“, dole „Zrušit“ a „Pokračovat“. Potvrzuje text (povinná pole, tlačítka), ale label je „Kod banky“ bez diakritiky vs. text „Kód banky“.
2. **Nová banka – vyplněný formulář** – `.../2026-11/banky-nova-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-nova-02.png
   - Vyplněno „Air bank“, „3030“, „AIRACZPP“, tlačítka Zrušit/Pokračovat. Potvrzuje text.
3. **Nová banka – potvrzení** – `.../2026-11/banky-nova-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-nova-03.png
   - „Opravdu si přejete přidat tuto banku ?“, rekapitulace „Air Bank“ / „3030“ / „AIRACZPP“, tlačítka „Zpět“ a „Uložit“. Potvrzuje text; název je „Air Bank“ (velké B) vs. „Air bank“ v předchozím kroku.
4. **Banka byla přidána** – `.../2026-11/banky-nova-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-nova-04.png
   - Fajfka v kruhu, „Banka byla přidána“, teal „Ok“. Potvrzuje text; tlačítko je „Ok“ (ne „OK“).
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/banky-pridani-banky-contact.jpg`.

## Rozpory a otevřené otázky
- Label na obrázcích **„Kod banky“** (bez diakritiky) vs. text **„Kód banky“**.
- Název banky: formulář **„Air bank“**, potvrzení **„Air Bank“** – text v odstavci říká „Air bank, 3030, AIRACZPP“ a potvrzení „Air Bank / 3030 / AIRACZPP“, takže text obě varianty věrně přebírá; nejde vysvětleno, zda systém mění velikost písmen.
- Tlačítko výsledku **„Ok“** vs. **„OK“** na jiných stránkách (Výchozí jazyk, API služby, Měny).
- Chybí validace (prázdná pole, formát kódu/SWIFT, duplicita) a chování tlačítka **Zrušit** / **✕** (zda se rovnou zavře).
- Není vyfocený návrat do seznamu bank s novou bankou.

## Poznámka pro krokovou vizualizaci
- `Banky – Výpis → Klik + Přidat položku → Modál Nová banka (prázdný formulář)`.
- `Nová banka → Vyplnit Název banky / Kod banky / SWIFT → Klik Pokračovat → Potvrzení „Opravdu si přejete přidat tuto banku?“ (rekapitulace)`.
- `Potvrzení → Klik Zpět → Nová banka (vyplněný formulář)`; `Potvrzení → Klik Uložit → Výsledek „Banka byla přidána“ → Klik Ok → Banky – Výpis`.
- `Nová banka → Klik Zrušit / ✕ → Zavřeno (bez uložení)`.
- Chybová větev (validace) není specifikována.

## Tooling potřeba v Atrium
- Vícekrokový modálový formulář (form → potvrzení s rekapitulací → výsledek) se společnou hlavičkou a patičkou.
- Povinná pole s povinnými markery (*), dvoutlačítkový footer (outline + primární teal).
- Model banky (název, kód, SWIFT, stát) a napojení na seznam bank.
- Zachycení nekonzistencí labelů/velikosti písmen jako metadat (pro budoucí sjednocení).
