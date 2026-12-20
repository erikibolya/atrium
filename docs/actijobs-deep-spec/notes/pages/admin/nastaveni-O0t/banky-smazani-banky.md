# Banky – Smazání banky

- **ID:** `admin/nastaveni-O0t/banky-smazani-banky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/banky-smazani-banky
- **Důvěryhodnost:** střední – dva screenshoty (potvrzení + výsledek) a text sedí v obsahu hlášek, ale výsledkový modál má chybný titulek **„Úprava banky“** (místo „Smazání banky“) a hlášku „Úprava údajů banky byla smazána“; chybí chybové stavy (např. vazba banky na záznamy).

## Shrnutí
**Smazání banky** se otevírá z menu **Možnosti** na řádku banky (akce **Smazat**; menu popsáno na stránce **Banky – Výpis**). Systém zobrazí potvrzení „Opravdu si přejete smazat tuto banku?“ s názvem banky a tlačítky **Zpět** / **Smazat** (červené). Po potvrzení se zobrazí výsledek s hláškou **„Úprava údajů banky byla smazána“** a tlačítkem **Ok**.

## Aktéři a oprávnění
- **Admin** v administraci → Nastavení → Banky → Možnosti → Smazat. Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace nevstupují.

## Obrazovky a stavy
1. **Smazání banky – potvrzení** (obr. 1, `banky-smazani-01.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy. Hlavička: vlevo tučně **„Smazání banky“**, vpravo teal **✕**.
   - Tělo: centrovaný text **„Opravdu si přejete smazat tuto banku ?“** (mezera před otazníkem), pod ním tučně název banky **„Air bank“**.
   - Patička (světle šedá, oddělená): dvě tlačítka – **„Zpět“** (bílé outline, teal text) a **„Smazat“** (červené/salmon vyplněné, bílý text).
2. **Smazání banky – výsledek** (obr. 2, `banky-smazani-02b.png`):
   - Bílý modál, ale titulek je **„Úprava banky“** (nikoli „Smazání banky“) + teal **✕**.
   - Tělo: světle teal kruh s teal fajfkou ✓, text **„Úprava údajů banky byla smazána“**, pod ním tučně **„Air bank“**.
   - Patička: teal tlačítko **„Ok“** (centrované).

## Uživatelský průběh (kroky)
1. Admin v **Banky – Výpis** klikne na řádek banky → modál **Možnosti** → klikne **Smazat** → systém otevře potvrzení **Smazání banky** „Opravdu si přejete smazat tuto banku?“ s názvem banky (Air bank).
2. V potvrzení:
   - **Zpět** (nebo **✕**) → zavření bez smazání (předpoklad UI vzoru).
   - **Smazat** → systém banku smaže → zobrazí výsledkový modál se světle teal fajfkou, hláškou „Úprava údajů banky byla smazána“ a názvem Air bank.
3. Admin klikne **Ok** → zavření modalu → návrat do seznamu bank, kde banka už není (odvozeno; screenshot seznamu po smazání chybí).
4. Chybový stav (např. banka použitá u fakturačních údajů) není zdokumentován.

## Formuláře, pole a tabulky
- Žádný formulář; potvrzovací a výsledkový modál.
- Potvrzení: název banky („Air bank“), tlačítka **Zpět**, **Smazat**, zavírací **✕**.
- Výsledek: hláška **„Úprava údajů banky byla smazána“**, název banky, tlačítko **Ok**.

## Pravidla a validace
- Smazání vyžaduje potvrzení (destruktivní akce s červeným tlačítkem Smazat).
- Po smazání se zobrazí hláška „Úprava údajů banky byla smazána“ (textově chybně – „úprava“ místo „banka“).
- Není uvedeno, zda lze smazat banku, která je použita (vazby na inzerenty/fakturační údaje) – žádné omezení není popsáno.
- Text uvádí „potvrzení smazání s hláškou“ – screenshot výsledku je modál s fajfkou.

## Navigace a vazby
- Vstup: **Banky – Výpis** → řádek banky → **Možnosti** → **Smazat**.
- Související stránky: **Banky – Výpis**, **Banky – Přidání banky**, **Banky – Úprava banky**.
- Po **Ok** návrat do výpisu bank (odvozeno).

## Data a entity
- **Banka** – název (Air bank); záznam se maže z číselníku bank daného státu.
- **Stát** – kontext výpisu (Česká Republika, z Banky – Výpis).

## Obrázky (co na nich skutečně je)
1. **Smazání banky – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/banky-smazani-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-smazani-01.png
   - Modál „Smazání banky“ s teal ✕, text „Opravdu si přejete smazat tuto banku ?“, tučně „Air bank“, tlačítka „Zpět“ (outline) a „Smazat“ (červené). Potvrzuje text.
2. **Smazání banky – výsledek** – `.../2026-11/banky-smazani-02b.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/banky-smazani-02b.png
   - Modál s titulkem **„Úprava banky“**, fajfka v kruhu, text „Úprava údajů banky byla smazána“, tučně „Air bank“, teal „Ok“. Potvrzuje text hlášky, ale **rozchází se** v titulku modalu (Úprava banky místo Smazání banky) i v použití slova „Úprava“ v hlášce.
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/banky-smazani-banky-contact.jpg`.

## Rozpory a otevřené otázky
- Výsledkový modál má titulek **„Úprava banky“**, přestože jde o smazání (pravděpodobně zkopírovaná šablona z úpravy banky).
- Hláška **„Úprava údajů banky byla smazána“** je textově nekonzistentní (správně „Banka byla smazána“); text stránky ji ale cituje stejně.
- Název banky je v potvrzení i výsledku **„Air bank“** (malé b), zatímco v seznamu bank je **„Air Bank“**.
- Tlačítko **„Ok“** vs. „OK“ jinde.
- Chybí chování při **Zpět**, chybové stavy (vazby banky) a screenshot seznamu po smazání.
- Text: „Výsledek: potvrzení smazání s hláškou…“ – nejde o potvrzení, ale o výsledkový modál (terminologie).

## Poznámka pro krokovou vizualizaci
- `Banky – Výpis → Klik řádek banky (Air Bank) → Možnosti → Klik Smazat → Potvrzení „Opravdu si přejete smazat tuto banku?“ (Air bank)`.
- `Potvrzení → Klik Zpět / ✕ → Zavřeno (banka zůstává)`.
- `Potvrzení → Klik Smazat → Výsledek „Úprava údajů banky byla smazána“ (Air bank) → Klik Ok → Banky – Výpis (banka odstraněna)`.
- Chybová větev (vazby) není zadána.

## Tooling potřeba v Atrium
- Destruktivní potvrzovací modál (červené tlačítko) a výsledkový modál s fajfkou.
- Mazání entity banka s vazbou na stát a refresh seznamu.
- Evidence textových nekonzistencí (titulek/hláška) pro sjednocení v cílovém produktu.
