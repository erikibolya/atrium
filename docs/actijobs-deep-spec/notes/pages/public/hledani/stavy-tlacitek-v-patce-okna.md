# Stavy tlačítek v patce okna

- **ID:** `public/hledani/stavy-tlacitek-v-patce-okna`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/stavy-tlacitek-v-patce-okna
- **Důvěryhodnost:** vysoká – 7 výřezů patičky přesně odpovídá 7 popsaným stavům v textu; počty nabídek jsou vzorové.

## Shrnutí
Patička hledacího modálního okna obsahuje dvě tlačítka: vlevo tlačítko pro uložení hledání (nebo „ActiAgent“, pokud filtry odpovídají existujícímu uloženému agentovi) a vpravo primární tlačítko pro zobrazení výsledků. Podoba, text a dostupnost (disabled) obou tlačítek se mění podle vyplněných filtrů a podle toho, zda je určená lokalita.

## Aktéři a oprávnění
- Uchazeč v hledacím modalu (nepřihlášený i přihlášený). Chování tlačítka „Uložit hledání“ se dále větví podle přihlášení (viz Uložit hledání – nepřihlášený / přihlášený).
- Admin/firma – mimo tento modal.

## Obrazovky a stavy
Všech 7 stavů jsou výřezy spodní lišty modalu (bílé pruhy na šedém pozadí) se dvěma tlačítky uprostřed/vpravo.

### 1. Bez vyplněných filtrů (obr. 1)
- Vlevo neaktivní šedé tlačítko „Uložit hledání“ (ikona pin/fajfka? – v mockupu pin).
- Vpravo aktivní tyrkysové tlačítko s lupou „Zobrazit 56 253 nabídek“.
- Text: uživatel nevyplnil žádný filtr → „Uložit hledání“ neaktivní, primární nabízí „Zobrazit 56 253 nabídek“ (všechny nabídky).

### 2. Filtry bez lokality (obr. 2)
- Vlevo aktivní orámované tlačítko „Uložit hledání“ (tyrkysový text + ikona pin).
- Vpravo aktivní tyrkysové „Zobrazit 321 nabídek“ (lupa).

### 3. Lokalita vybraná (obr. 3)
- Vlevo aktivní orámované „Uložit hledání“.
- Vpravo aktivní tyrkysové „Zobrazit nabídky v okolí“ (lupa) – místo počtu nabídek.

### 4. Lokalita nevybraná, hledání podle okolí (obr. 4)
- Vlevo aktivní orámované „Uložit hledání“.
- Vpravo neaktivní šedé „Zobrazit nabídky v okolí“ (lupa) – hledání podle okolí není možné, protože lokalita není určená.

### 5. Filtry odpovídají uloženému agentovi – bez lokality (obr. 5)
- Vlevo místo „Uložit hledání“ orámované tlačítko „ActiAgent“ (ikona obálky/agenta).
- Vpravo aktivní tyrkysové „Zobrazit 321 nabídek“ (lupa).

### 6. Filtry odpovídají agentovi + lokalita vybraná (obr. 6)
- Vlevo orámované „ActiAgent“.
- Vpravo aktivní tyrkysové „Zobrazit nabídky v okolí“.

### 7. Filtry odpovídají agentovi, lokalita neurčená (obr. 7)
- Vlevo orámované „ActiAgent“.
- Vpravo neaktivní šedé „Zobrazit nabídky v okolí“.

## Uživatelský průběh (kroky)
1. Otevření modalu bez filtrů → levá akce neaktivní „Uložit hledání“, pravá „Zobrazit X nabídek“ (všechny nabídky).
2. Uživatel vyplní filtr (bez lokality) → „Uložit hledání“ se aktivuje, pravá hodnota se přepočítá na počet odpovídajících nabídek (např. 321).
3. Uživatel zvolí lokalitu → primární tlačítko se změní z počtu na „Zobrazit nabídky v okolí“ (aktivní).
4. Stav, kdy je potřeba hledat podle okolí, ale lokalita není určená → „Zobrazit nabídky v okolí“ je neaktivní, „Uložit hledání“ zůstává aktivní.
5. Filtry odpovídají již uloženému ActiAgentovi (shoda potvrzená serverem) → levá část se změní na „ActiAgent“; klik otevře okno s nastavením ActiAgenta (uložení, úprava, smazání – viz Vyplněné + Uložený agent / Modální okno uloženého agenta).
6. Stejné varianty s vybranou lokalitou → „ActiAgent“ + aktivní „Zobrazit nabídky v okolí“; bez lokality → „ActiAgent“ + neaktivní „Zobrazit nabídky v okolí“.
7. Klik na primární tlačítko → přechod na výpis nabídek s filtry (viz Výpis nabídek).

## Formuláře, pole a tabulky
| Stav | Levá akce | Pravá primární akce |
|---|---|---|
| Bez filtrů | Uložit hledání (disabled) | Zobrazit X nabídek (aktivní, počet všech) |
| Filtry bez lokality | Uložit hledání (aktivní, outline) | Zobrazit X nabídek (aktivní, počet) |
| Lokalita vybraná | Uložit hledání (aktivní) | Zobrazit nabídky v okolí (aktivní) |
| Okolí bez lokality | Uložit hledání (aktivní) | Zobrazit nabídky v okolí (disabled) |
| Shoda s agentem | ActiAgent (aktivní, outline) | Zobrazit X nabídek (aktivní) |
| Shoda s agentem + lokalita | ActiAgent | Zobrazit nabídky v okolí (aktivní) |
| Shoda s agentem, lokalita neurčená | ActiAgent | Zobrazit nabídky v okolí (disabled) |

## Pravidla a validace
- Bez vyplněných filtrů je „Uložit hledání“ neaktivní.
- Počet nabídek v primárním tlačítku odpovídá aktuálním filtrům (průběžný serverový přepočet).
- Pokud je zvolená lokalita, primární tlačítko neukazuje počet, ale text „Zobrazit nabídky v okolí“.
- „Zobrazit nabídky v okolí“ je neaktivní, když není určená lokalita (hledání podle okolí není možné).
- Shoda filtrů s uloženým ActiAgentem (serverové vyhodnocení) přepne levé tlačítko „Uložit hledání“ na „ActiAgent“; nesmí se překlopit dřív, než je shoda potvrzená (viz Vyplněné + Uložený agent).

## Navigace a vazby
- Patička hledacího modalu (`public/hledani/default`).
- Levá akce → Uložit hledání – přihlášený / nepřihlášený, Modální okno uloženého agenta (`public/hledani/vyplnene-ulozeny-agent`, `modalni-okno-ulozeneho-agenta`).
- Pravá akce → Výpis nabídek (`nabidky/vypis`).
- Související: Vyplněné + uložený agent.

## Data a entity
- Stav filtrů (prázdné / vyplněné / lokalita vybraná / režim okolí).
- Počet odpovídajících nabídek.
- Uložený ActiAgent (shoda filtrů).

## Obrázky (co na nich skutečně je)
1. **Patička – bez filtrů** – `…/2026-11/scaled-1680-/NGhimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/NGhimage.png – disabled „Uložit hledání“ + „Zobrazit 56 253 nabídek“. Potvrzuje text.
2. **Patička – filtry bez lokality** – `…/2026-11/scaled-1680-/ksiimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ksiimage.png – aktivní outline „Uložit hledání“ + „Zobrazit 321 nabídek“. Potvrzuje text.
3. **Patička – lokalita vybraná** – `…/2026-11/scaled-1680-/xS0image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/xS0image.png – „Uložit hledání“ + aktivní „Zobrazit nabídky v okolí“. Potvrzuje text.
4. **Patička – okolí neaktivní** – `…/2026-11/scaled-1680-/qShimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/qShimage.png – „Uložit hledání“ + disabled „Zobrazit nabídky v okolí“. Potvrzuje text.
5. **Patička – ActiAgent s počtem** – `…/2026-11/scaled-1680-/e96image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/e96image.png – outline „ActiAgent“ + „Zobrazit 321 nabídek“. Potvrzuje text.
6. **Patička – ActiAgent a okolí** – `…/2026-11/scaled-1680-/ZKEimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ZKEimage.png – „ActiAgent“ + aktivní „Zobrazit nabídky v okolí“. Potvrzuje text.
7. **Patička – ActiAgent a neaktivní okolí** – `…/2026-11/scaled-1680-/rbiimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/rbiimage.png – „ActiAgent“ + disabled „Zobrazit nabídky v okolí“. Potvrzuje text.

## Rozpory a otevřené otázky
- Počty jsou vzorové a liší se od default screenshotu (236 514) i Home (62 464).
- Není vysvětleno, jak se uživatel dostane do stavu „lokalita nevybraná, hledání podle okolí“ (pravděpodobně zvolený režim „Zobrazit nabídky v okolí“ bez lokality / po odebrání lokality) – otevřená otázka.
- Ikona tlačítka ActiAgent je na výřezech malá/nečitelná (vypadá jako obálka), na screenshotu Vyplněné + Uložený agent má tlačítko „ActiAgent“ ikonu fajfky – drobná nekonzistence mockupů.
- Otázka, zda je klik na „ActiAgent“ při shodě stejný pro přihlášeného i nepřihlášeného (u nepřihlášeného pravděpodobně login).

## Poznámka pro krokovou vizualizaci
Stavový automat patičky: `Bez filtrů` —(vyplnění filtru)→ `Filtry bez lokality` —(výběr lokality)→ `Lokalita vybraná (Zobrazit nabídky v okolí)`; `Okolí bez lokality (disabled)`; —(shoda s agentem)→ `ActiAgent + počet` / `ActiAgent + okolí` / `ActiAgent + okolí disabled`.
Hrany: klik „Uložit hledání“ → `Uložit hledání (nepřihlášený/přihlášený)`; klik „ActiAgent“ → `Modální okno uloženého agenta`; klik „Zobrazit X nabídek“ / „Zobrazit nabídky v okolí“ → `Výpis nabídek`.

## Tooling potřeba v Atrium
- Stavový automat patičky hledacího modalu: disabled/enabled, přepínání textu podle lokality a podle serverově potvrzené shody s uloženým agentem.
- Vizuální styly tlačítek (outline vs. plné tyrkysové vs. disabled šedé) a ikony.
