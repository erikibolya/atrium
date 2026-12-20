# Potvrzující stránka - Inzerce

- **ID:** `business/nabidky-4To/potvrzujici-stranka-inzerce`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-inzerce
- **Důvěryhodnost:** střední (text i screenshot potvrzují existenci potvrzovací stránky po vystavení inzerce, ale přesné znění hlášení, formát data i název režimu se mezi textem a screenshotem rozcházejí)

## Shrnutí
Potvrzovací (success) stránka, která se zobrazí po úspěšném vystavení inzerce nabídky v Business sekci. Uživateli potvrdí, v jakém režimu inzerce (BRONZE apod.) a do kdy byla nabídka vystavena, zopakuje název pozice a nabídne jedinou akci – přejít na výpis nabídek. Existuje proto, aby uživatel po dokončení nákupu/inzerce viděl jednoznačný výsledek a měl přímou cestu zpět na přehled nabídek.

## Aktéři a oprávnění
- Přihlášený uživatel Business (v hlavičce chip `frantisek.navak`), který právě dokončil vystavení inzerce.
- Stránka je pouze informační (read-only potvrzení) – nemá žádné editační akce.
- Bez přihlášení není dostupná (vyplývá z přihlášeného chipu; stránka sama o sobě oprávnění neřeší).

## Obrazovky a stavy
Jediný stav – **Potvrzení inzerce** (důkaz: obr. 1 `business-077-clean.png`):
- Hlavička: bílé pozadí, vlevo logo „ActiJobs“ (teal text + tmavě zeleno-modrý kruhový znak; bez podtitulku „Business“), vpravo zaoblený chip přihlášeného uživatele `frantisek.navak` s ikonou osoby a oddělenou ikonou hamburger menu.
- Breadcrumb pod hlavičkou: `ActiJobs - Nabídky - Inzerce` (teal odkazy, aktuální položka „Inzerce“ tučně černě).
- Hlavní bílá karta (zaoblené rohy, jemný stín, cca 1000 px široká, na světle šedém pozadí):
  - Nahoře uprostřed teal kruh s bílou fajfkou.
  - Text `Tato nabídka byla vystavena jako "BRONZE" do 01.03.2025` (tmavě šedá, střed).
  - Pod ním tučně název pozice `Obchodní zástupce`.
  - Spodní část karty oddělená linkou: vycentrované bílé tlačítko s teal rámečkem a ikonou „external link“ + text `Přejít na výpis nabídek`.
- Patička: odkaz `Stan se naším fanouškem` s Facebook ikonou, pod tím bílý pruh s odkazy `Přihlášení  Registrace  Podmínky užívání  Vložit nabídku  Obchodní podmínky  Provozovatel  Kontakt`, pod tím `Copyright © 2015 ActiUnit s.r.o.` a logo `ActiUnit` (červeno-modrá půlkruhová ikona + text).
- Na stránce chybí podtitul „Business“ pod logem (na rozdíl od přihlášených Business obrazovek v knize Odpovědi).

## Uživatelský průběh (kroky)
1. Uživatel dokončí vystavení inzerce (akce „Inzerovat“ v předchozím kroku – rekapitulace/inzerce) → systém nabídku vystaví a přesměruje na tuto potvrzovací stránku → zobrazí se karta s fajfkou, hlášením o režimu a datu a názvem pozice.
2. Klik na `Přejít na výpis nabídek` → návrat na přehled nabídek (stránka Výpis nabídek).
3. Jiná akce na stránce není (žádné Zavřít/Zpět; pro odchod slouží jen tlačítko na výpis nebo patička/hlavička).

## Formuláře, pole a tabulky
- Žádné formuláře.
- Textové prvky: hlášení `Tato nabídka byla vystavena jako "<REŽIM>" do <DATUM>`, název pozice, tlačítko `Přejít na výpis nabídek`, breadcrumb `ActiJobs - Nabídky - Inzerce`.

## Pravidla a validace
- Hlášení zobrazuje režim inzerce v uvozovkách (screenshot: `"BRONZE"`) a datum, do kterého inzerce platí (`do 01.03.2025`).
- Poznámka v zadání: „datum v hlášení je datum vystavení, ne datum vytvoření nabídky“. Screenshot však formátuje datum jako `do 01.03.2025`, což vizuálně odpovídá spíše konci inzerce – rozpor (viz níže).
- Na stránce nejsou žádné validace ani editovatelná pole.

## Navigace a vazby
- `Výpis nabídek` (tlačítko `Přejít na výpis nabídek` i odkaz v sekci Související).
- Hlavička/patička: odkazy na Přihlášení, Registraci, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatele, Kontakt; Facebook „Stan se naším fanouškem“.
- Předchozí krok (mimo tuto stránku): rekapitulace inzerce → Inzerovat.

## Data a entity
- Nabídka: název pozice (`Obchodní zástupce`), režim inzerce (`BRONZE`/`SILVER`/`GOLD`/`PLATINUM`), datum vystavení/platnosti inzerce.
- Přihlášený uživatel (chip `frantisek.navak`).

## Obrázky (co na nich skutečně je)
1. **Potvrzení inzerce** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-077-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-077-clean.png
   Screenshot potvrzovací stránky: breadcrumb `ActiJobs - Nabídky - Inzerce`, karta s teal fajfkou, text `Tato nabídka byla vystavena jako "BRONZE" do 01.03.2025`, tučné `Obchodní zástupce`, tlačítko `Přejít na výpis nabídek`, patička s „Stan se naším fanouškem“ a copyrightem 2015.
   - Potvrzuje existenci potvrzovací stránky, fajfky, názvu pozice a tlačítka na výpis.
   - Rozchází se s textem: text uvádí hlášení „Tato nabídka byla úspěšně vystavena v režimu ‚PLATINUM‘ od 01.02.2012“ (jiný režim, datum i formulace „od“/„do“, chybí slovo „úspěšně“, režim v uvozovkách místo ‚‘). Screenshot ukazuje `do 01.03.2025`, tedy datum konce, ne data vystavení, jak tvrdí poznámka v textu.

## Rozpory a otevřené otázky
- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.02.2012` vs `vystavena jako "BRONZE" do 01.03.2025`).
- Text tvrdí, že datum je datum vystavení; screenshot ukazuje `do 01.03.2025` (pravděpodobně konec inzerce, formát „do“). Není jasné, které datum se má zobrazovat.
- Screenshot nemá podtitul „Business“ pod logem, přestože jde o přihlášenou Business obrazovku (možná starší/obecný layout hlavičky).
- Text zmiňuje „režim“ v uvozovkách jako ‚PLATINUM‘, screenshot používá dvojité uvozovky `"BRONZE"` – sjednotit.

## Poznámka pro krokovou vizualizaci
- `Rekapitulace / Inzerce → Klik „Inzerovat“ → Potvrzující stránka – Inzerce (fajfka, režim + datum, název pozice) → Klik „Přejít na výpis nabídek“ → Výpis nabídek`.
- Alternativní větev: `Potvrzující stránka → odkaz v patičce/breadcrumbu`.
- Popisek uzlu: „Potvrzení, že nabídka byla vystavena (režim, do kdy, pozice)“.

## Tooling potřeba v Atrium
- Vzor „success/confirmation“ obrazovky s ikonou fajfky, dynamickým textem (režim, datum), názvem entity a jedním CTA tlačítkem.
- Možnost modelovat datumové pravidlo (vystavení vs. platnost „do“) a formátování data.
- Sdílená hlavička/patička (bez „Business“ sublabelu) a breadcrumb.
