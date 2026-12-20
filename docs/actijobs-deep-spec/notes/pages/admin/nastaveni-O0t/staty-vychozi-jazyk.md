# Státy – Výchozí jazyk

- **ID:** `admin/nastaveni-O0t/staty-vychozi-jazyk`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vychozi-jazyk
- **Důvěryhodnost:** vysoká – 6 screenshotů pokrývá globální seznam, seznam lokalizací pro Švýcarsko, potvrzení (včetně varování) i výsledky pro Deutsch i English; text s nimi sedí. Nejistota je jen v tom, jak se mezi oběma seznamy přepíná.

## Shrnutí
**Výchozí jazyk** určuje lokalizaci, která se pro daný stát použije. Dialog **Jazyky** se otevírá z detailu státu v sekci **Výchozí jazyk**. Obsahuje buď lokalizace přímo pro stát (Švýcarsko: DE/FR/IT - CHF), nebo globální seznam jazyků (Čeština, English, Deutsch AT/DE, Magyar, Polski, Slovenčina) s upozorněním, pokud stát nemá vlastní lokalizaci. Volba jazyka vede na potvrzení (u cizí lokalizace s varováním „Vybíráte lokalizaci nepatřící státu Švýcarsko“) a výsledkovou hlášku.

## Aktéři a oprávnění
- **Admin** v Nastavení → Státy → Detail státu (sekce Výchozí jazyk). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace Nastavení nevstupují.

## Obrazovky a stavy
1. **Jazyky – globální seznam** (obr. 1, `ns-st-jazyk-01.png`):
   - Bílý modál na šedém overlayi, hlavička **„Jazyky“** + teal **✕** vpravo nahoře.
   - Pod hlavičkou oranžový banner (světle oranžové pozadí, oranžový text): **„Pro stát Švýcarsko nemáte naimplementovanou žádnou lokalizaci. Vyberte nejbližší nebo globální lokalizaci.“**
   - Seznam 7 řádků (jazyk + kód země menším šedým písmem): Čeština (CS - CZ), English (EN - GB), Deutsch (DE - AT), Deutsch (DE - DE), Magyar (HU - HU), Polski (PL - PL), Slovenčina (SK - SK).
   - Patička (světle šedá, oddělená): bílé outline tlačítko **„Zpět“** (teal text, centrované, cca polovina šířky).
2. **Jazyky – lokalizace pro Švýcarsko** (obr. 2, `ns-st-jazyk-02.png`):
   - Stejný modál „Jazyky“ bez banneru.
   - Seznam 3 řádků: Deutsch (DE - CHF), Français (FR - CHF), Italiano (IT - CHF).
   - Patička: bílé outline tlačítko **„Zavřít“** (teal text, centrované).
3. **Potvrzení – jiná (globální) lokalizace English** (obr. 3, `ns-st-jazyk-03.png`):
   - Modál **„Jazyky“** s teal ✕.
   - Oranžový banner: **„Vybíráte lokalizaci nepatřící státu Švýcarsko“**.
   - Text: **„Opravdu si přejete nastavit tento jazyk jako výchozí ke  státu Švýcarsko?“** (dvojitá mezera „ke  státu“).
   - Pod ním **„English“** tučně tmavě + **„EN - GB“** šedě.
   - Patička: dvě tlačítka vedle sebe – **„Zpět“** (bílé outline, teal text) a **„Přidat“** (teal vyplněné, bílý text).
4. **Potvrzení – lokalizace státu Deutsch (DE - CHF)** (obr. 4, `ns-st-jazyk-04.png`):
   - Modál **„Jazyky“** bez banneru (lokalizace patří státu).
   - Text stejná otázka **„Opravdu si přejete nastavit tento jazyk jako výchozí ke státu Švýcarsko?“**, pod ním **„Deutsch“** tučně + **„DE - CHF“** šedě.
   - Tlačítka **„Zpět“** (outline) a **„Přidat“** (teal).
5. **Výsledek – Deutsch nastaven** (obr. 5, `ns-st-jazyk-05.png`):
   - Modál **„Jazyky“** s teal ✕.
   - Světle teal kruh s teal fajfkou ✓.
   - Text **„Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“**, pod ním **„Deutsch“** + **„DE - CHF“**.
   - Patička: teal tlačítko **„OK“** (centrované).
6. **Výsledek – English nastaven** (obr. 6, `ns-st-jazyk-06.png`):
   - Stejný výsledkový modál, text „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“, **„English“** + **„EN - GB“**, teal **„OK“**.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail státu** (Švýcarsko) → klikne na sekci **Výchozí jazyk** → systém otevře dialog **Jazyky**.
2. **Větev A – stát nemá vlastní lokalizaci:** dialog zobrazí globální seznam (7 jazyků) + oranžový banner „Pro stát Švýcarsko nemáte naimplementovanou žádnou lokalizaci. Vyberte nejbližší nebo globální lokalizaci.“ + tlačítko **Zpět**.
3. Admin klikne na řádek jazyka (např. **English EN - GB**) → systém otevře potvrzení s oranžovým bannerem **„Vybíráte lokalizaci nepatřící státu Švýcarsko“**, otázkou „Opravdu si přejete nastavit tento jazyk jako výchozí ke státu Švýcarsko?“ a rekapitulací English EN - GB.
   - Klik **Zpět** → návrat na seznam jazyků.
   - Klik **Přidat** → systém nastaví jazyk jako výchozí → zobrazí výsledek „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“ (English EN - GB) → klik **OK** → návrat do detailu státu.
4. **Větev B – stát má vlastní lokalizaci:** dialog zobrazí seznam lokalizací pro Švýcarsko (Deutsch DE - CHF, Français FR - CHF, Italiano IT - CHF) + tlačítko **Zavřít**.
5. Admin klikne na řádek (např. **Deutsch DE - CHF**) → potvrzení bez banneru: „Opravdu si přejete nastavit tento jazyk jako výchozí ke státu Švýcarsko?“ + Deutsch DE - CHF + **Zpět** / **Přidat**.
6. Klik **Zpět** → návrat na seznam; klik **Přidat** → výsledek „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“ (Deutsch DE - CHF) → **OK** → detail státu.
7. Klik **✕** v hlavičce → zavření dialogu (v kterémkoli kroku).

## Formuláře, pole a tabulky
- **Jazyky** – výběrový seznam řádků:
  - Globální: Čeština (CS - CZ), English (EN - GB), Deutsch (DE - AT), Deutsch (DE - DE), Magyar (HU - HU), Polski (PL - PL), Slovenčina (SK - SK).
  - Švýcarsko: Deutsch (DE - CHF), Français (FR - CHF), Italiano (IT - CHF).
- Bannery:
  - Oranžový info banner „Pro stát Švýcarsko nemáte naimplementovanou žádnou lokalizaci. Vyberte nejbližší nebo globální lokalizaci.“
  - Oranžový varovný banner „Vybíráte lokalizaci nepatřící státu Švýcarsko“.
- Tlačítka: **Zpět** (návrat na seznam / zrušení potvrzení), **Zavřít** (zavření seznamu lokalizací), **Přidat** (potvrzení nastavení jazyka), **OK** (zavření výsledku).
- Zavírací **✕** v hlavičce.

## Pravidla a validace
- Výchozí jazyk určuje lokalizaci použitou pro daný stát.
- Stát může mít vlastní lokalizace (Švýcarsko: DE-CHF, FR-CHF, IT-CHF) – pak se nabízí jen ty a bez varování.
- Pokud stát nemá žádnou lokalizaci, nabídne se globální seznam (7 jazyků) s upozorněním vybrat nejbližší nebo globální lokalizaci.
- Výběr lokalizace, která nepatří státu (např. English EN - GB pro Švýcarsko), je povolen, ale s varováním „Vybíráte lokalizaci nepatřící státu Švýcarsko“.
- Nastavení vyžaduje potvrzení tlačítkem **Přidat** (i pro existující lokalizaci).
- Po uložení se zobrazí hláška „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“ s názvem a kódem jazyka.

## Navigace a vazby
- Vstup: **Státy – Detail státu** (sekce Výchozí jazyk).
- Související stránky: **Státy – Detail státu**, **Státy – Bankovní údaje**, **Státy – Formáty faktur**, **Státy – Sazby DPH**.
- Dialog **Jazyky** je jedna komponenta s více stavy (seznam globální / seznam státní / potvrzení / výsledek).

## Data a entity
- **Stát** – výchozí jazyk/lokalizace; příznak, zda má stát vlastní lokalizace.
- **Jazyk / lokalizace** – název (Čeština, English, Deutsch, Français, Italiano, Magyar, Polski, Slovenčina) + kód (CS - CZ, EN - GB, DE - AT, DE - DE, DE - CHF, FR - CHF, IT - CHF, HU - HU, PL - PL, SK - SK).
- **Varování** – banner pro chybějící lokalizaci státu a pro výběr cizí lokalizace.

## Obrázky (co na nich skutečně je)
1. **Jazyky – globální seznam** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-jazyk-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-jazyk-01.png
   - Modál „Jazyky“, oranžový banner o chybějící lokalizaci Švýcarska, 7 jazyků (CS - CZ, EN - GB, DE - AT, DE - DE, HU - HU, PL - PL, SK - SK), dole „Zpět“. Potvrzuje text (bod „Volba jazyka“).
2. **Jazyky – lokalizace pro Švýcarsko** – `.../2026-11/ns-st-jazyk-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-jazyk-02.png
   - Modál „Jazyky“ bez banneru, 3 řádky DE - CHF / FR - CHF / IT - CHF, dole „Zavřít“. Potvrzuje text („lokalizace pro Švýcarsko“).
3. **Nastavení výchozího jazyka – jiná lokalizace** – `.../2026-11/ns-st-jazyk-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-jazyk-03.png
   - Modál „Jazyky“, oranžový banner „Vybíráte lokalizaci nepatřící státu Švýcarsko“, otázka na nastavení výchozího jazyka, „English EN - GB“, tlačítka „Zpět“ a „Přidat“. Potvrzuje text.
4. **Nastavení výchozího jazyka – potvrzení** – `.../2026-11/ns-st-jazyk-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-jazyk-04.png
   - Modál „Jazyky“ bez banneru, stejná otázka, „Deutsch DE - CHF“, „Zpět“ a „Přidat“. Potvrzuje text.
5. **Výchozí jazyk nastaven – Deutsch** – `.../2026-11/ns-st-jazyk-05.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-jazyk-05.png
   - Modál „Jazyky“, světle teal fajfka, „Tento jazyk byl nastaven jako výchozí ke státu Švýcarsko“, „Deutsch DE - CHF“, teal „OK“. Potvrzuje text.
6. **Výchozí jazyk nastaven – English** – `.../2026-11/ns-st-jazyk-06.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-jazyk-06.png
   - Stejný výsledkový modál pro „English EN - GB“, teal „OK“. Potvrzuje text.
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/staty-vychozi-jazyk-contact.jpg`.

## Rozpory a otevřené otázky
- Není popsáno, **jak** se v dialogu přepíná mezi globálním seznamem (obr. 1) a seznamem lokalizací pro Švýcarsko (obr. 2) – oba mají titulek „Jazyky“, obr. 1 má „Zpět“, obr. 2 „Zavřít“; chybí vysvětlení (jiný vstup? odkaz? přepínač?).
- Text u výsledku píše „Výsledek: stejné potvrzení pro English (EN - GB)“ – myšleno výsledkový modál (obr. 6).
- Text popisuje tlačítka potvrzení jako „Přidat“ i u existující státní lokalizace Deutsch (DE - CHF), což je mírně neintuitivní, ale screenshot to potvrzuje.
- Dvojitá mezera „ke  státu“ na obr. 3 (drobnost).
- Chybí chování pro „Zpět“ u globálního seznamu (odkud se tam uživatel dostal) a validace, zda je výchozí jazyk povinný.

## Poznámka pro krokovou vizualizaci
- `Detail státu (Švýcarsko) → Sekce Výchozí jazyk → Dialog Jazyky`.
- `Dialog Jazyky (globální seznam + banner „nemáte naimplementovanou lokalizaci“) → Klik English EN - GB → Potvrzení s bannerem „Vybíráte lokalizaci nepatřící státu Švýcarsko“ → Přidat → Výsledek „Tento jazyk byl nastaven…“ → OK`.
- `Dialog Jazyky (lokalizace Švýcarska DE/FR/IT - CHF) → Klik Deutsch DE - CHF → Potvrzení bez banneru → Přidat → Výsledek (Deutsch) → OK`.
- `Potvrzení → Zpět → seznam jazyků`; `Seznam → Zavřít/Zpět/✕ → Detail státu`.

## Tooling potřeba v Atrium
- Komponenta modalu s vícestavovým tokem (seznam → potvrzení → výsledek) a variacemi bannerů (informační/varovný).
- Datový model jazyků/lokalizací (název, kód, země) a mapování stát → dostupné lokalizace / globální fallback.
- Pravidlo varování při výběru lokalizace nepatřící státu + zobrazení výsledkové hlášky s fajfkou.
