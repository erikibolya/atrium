# Inzerenti – Hromadné akce

- **ID:** `admin/inzerenti-vap/inzerenti-hromadne-akce`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-hromadne-akce
- **Důvěryhodnost:** střední – menu je doložené screenshotem a text popisuje obě akce a jejich společné chování; samotné formuláře/potvrzení/výsledky jsou až na samostatných podstránkách (Prodloužit služby, Přidat ActiBony).

## Shrnutí
Tlačítko „Hromadné akce“ na výpisu inzerentů otevírá menu „Možnosti“ s akcemi, které se provedou pro všechny inzerenty na portále (ne pro jednoho inzerenta): „Prodloužit služby“ (hromadné prodloužení členství a inzerce nabídek) a „Přidat ActiBony“ (hromadné přidání ActiBonů inzerentům z vybrané země). Obě akce mají formulář, potvrzení a výsledkovou obrazovku a odesílají informační e-mail všem zúčastněným inzerentům.

## Aktéři a oprávnění
- **Přihlášený administrátor** – otevírá menu z výpisu a spouští hromadné akce nad celým portálem.
- **Všichni inzerenti (případně z vybrané země)** – pasivní příjemci akce a informačního e-mailu.
- **Nepřihlášený** – bez přístupu.

## Obrazovky a stavy
**Menu Možnosti (obr. 1):**
- Malý bílý modální dialog se zaoblenými rohy na šedém dimovaném pozadí.
- Hlavička: vlevo titulek „Možnosti“ (tučný), vpravo kulaté teal tlačítko s bílým X (zavření). Pod hlavičkou tenká linka.
- Dva řádky-akce, každý s ikonou vlevo a textem:
  1. ikona kalendáře s plusem – „Prodloužit služby“.
  2. ikona plus v kruhu – „Přidat ActiBony“.
- Žádné tlačítko „Zpět“ v patičce (na rozdíl od jiných modalů); zavírá se X.
- Žádná okolní stránka není na screenshotu vidět (jen modal).

**Navazující obrazovky (nejsou na této stránce, jen odkazy):**
- Prodloužit služby: formulář (přepínač výpadek/vlastní, pole Výpadek od/do, Členství, Inzerci nabídek, Důvod, Celkem) → potvrzení → hotovo; chybový stav formuláře.
- Přidat ActiBony: výběr země → formulář (Země, Počet ActiBonů, Důvod) → potvrzení → hotovo.

## Uživatelský průběh (kroky)
1. Admin na výpisu inzerentů klikne na tlačítko „Hromadné akce“ → otevře se menu „Možnosti“ s položkami „Prodloužit služby“ a „Přidat ActiBony“ (obr. 1).
2. Admin klikne na „Prodloužit služby“ → přejde na obrazovku Inzerenti – Prodloužit služby (formulář → potvrzení → hotovo; volba výpadek vs vlastní prodloužení).
3. Admin klikne na „Přidat ActiBony“ → přejde na obrazovku Inzerenti – Přidat ActiBony (výběr země → formulář → potvrzení → hotovo).
4. Admin zavře menu X → zpět na výpis inzerentů.
- Obě akce po potvrzení odešlou informační e-mail všem zúčastněným inzerentům.

## Formuláře, pole a tabulky
- **Menu Možnosti:** dvě akce (ikona + label): „Prodloužit služby“, „Přidat ActiBony“; zavření X.
- **Prodloužit služby (odkaz):** hromadné prodloužení členství a inzerce nabídek, buď podle výpadku, nebo vlastním počtem dní a důvodem.
- **Přidat ActiBony (odkaz):** hromadné přidání ActiBonů inzerentům z vybrané země.

## Pravidla a validace
- Obě akce mají formulář, potvrzení a výsledkovou obrazovku.
- U obou se odesílá informační e-mail všem zúčastněným inzerentům.
- Akce se vztahují na celý portál, ne na jednoho inzerenta (hromadný dopad).
- Konkrétní pravidla (3 dny u výpadku, povinný důvod, měna podle země) jsou na podstránkách Prodloužit služby a Přidat ActiBony.

## Navigace a vazby
- Otevírá se z **Inzerenti – Výpis** tlačítkem „Hromadné akce“.
- Položka „Prodloužit služby“ → **Inzerenti – Prodloužit služby**.
- Položka „Přidat ActiBony“ → **Inzerenti – Přidat ActiBony**.
- Související: **Inzerenti – Výpis**.
- Zavření X → zpět na výpis.

## Data a entity
- **Hromadná akce:** typ (Prodloužit služby / Přidat ActiBony).
- **Cíl akce:** všichni inzerenti portálu (u ActiBonů filtrováno zemí: Česká republika / Slovensko).
- **Notifikace:** informační e-mail všem zúčastněným inzerentům.

## Obrázky (co na nich skutečně je)
1. **Inzerenti – hromadné akce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-hromadne-moznosti.png` – URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hromadne-moznosti.png` – malý modal „Možnosti“ na šedém pozadí, teal X vpravo nahoře, dva řádky s ikonami: „Prodloužit služby“ (kalendář s plusem) a „Přidat ActiBony“ (plus v kruhu). Potvrzuje text („menu s položkami Prodloužit služby a Přidat ActiBony“). Není na něm vidět tlačítko Zpět ani okolní stránka.

## Rozpory a otevřené otázky
- **Kolize názvů „Možnosti“:** měsíční menu hromadných akcí na výpisu má stejný titulek „Možnosti“ jako per-inzerent menu v detailu (stránka Možnosti inzerenta) – snadno zaměnitelné.
- **Chybí tlačítko Zpět** v patičce modalu (na rozdíl od jiných modalů).
- **Odkud přesně se modal otevírá:** text říká tlačítko Hromadné akce na výpisu; screenshot je jen modal bez pozadí.
- **Potvrzení akcí** („provedou se pro všechny inzerenty“) – není na screenshotu vidět žádné varování před spuštěním hromadné akce nad celým portálem; to řeší až potvrzovací krok na podstránkách.
- Není popsáno, zda jsou akce dostupné jen pro roli admin nebo i pro jiné role.

## Poznámka pro krokovou vizualizaci
- `Inzerenti – Výpis` → klik `Hromadné akce` → `Modal Možnosti (hromadné)` se dvěma akcemi.
- `Modal Možnosti` → klik `Prodloužit služby` → `Inzerenti – Prodloužit služby – formulář` → `Potvrzení` → `Hotovo`.
- `Modal Možnosti` → klik `Přidat ActiBony` → `Inzerenti – Přidat ActiBony – výběr země` → `Formulář` → `Potvrzení` → `Hotovo`.
- `Modal Možnosti` → klik X → zpět `Inzerenti – Výpis`.
- Společná hrana/efekt: `Potvrzení` → odeslání informačního e-mailu všem zúčastněným inzerentům.

## Tooling potřeba v Atrium
- Jednoduché akční menu (modal s titulkem, X a řádky s ikonou + labelem) bez patičky.
- Vazby na dva samostatné multi-step wizardy (Prodloužit služby, Přidat ActiBony) a jejich společné chování (potvrzení + e-mail).
- Rozlišení názvů/kontextu „Možnosti (hromadné akce nad portálem)“ vs „Možnosti (detail inzerenta)“, aby v modelu nedošlo k záměně.
