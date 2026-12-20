# Editor zpráv

- **ID:** `admin/zpravy/editor-zprav`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/editor-zprav
- **Důvěryhodnost:** střední – 2 screenshoty plně ukazují editor i náhled včetně proměnných, ale liší se od stránky „Nová zpráva“ (blok Promo kód vs. Kód, tlačítko Hotovo vs. Uložit).

## Shrnutí
**Editor e-mailové zprávy** (blokový builder obsahu) a **náhled výsledného e-mailu** s hlavičkou a patičkou ActiJobs. Admin v něm skládá tělo zprávy z bloků (Text, Rich text, Seznam, Promo kód, Tlačítko), může vkládat proměnné jako `@DatumOd` a `@DatumDo`, přepnout na náhled a potvrdit tlačítkem Hotovo.

## Aktéři a oprávnění
- **Admin** – editor se otevírá z detailu/úpravy zprávy ( bez admin sidebaru; jen horní lišta s taby a zavřením). Může skládat bloky, mazat je, přepínat náhled a uložit Hotovo.
- Firmy/uchazeči nevidí.

## Obrazovky a stavy
1. **Editor** (obr. 1 `zpravy-editor-v2.png`):
   - Horní lišta: taby **„Editace“** (aktivní, teal rámeček, ikona tužky) a **„Náhled“** (oko), vpravo teal kruhové **×**.
   - Karta: blok **„Nadpis emailu“** (šedý pruh s labelem + prázdné pole).
   - Mezi bloky vždy řada 5 malých ikonových tlačítek (T, T, seznam, kód, tlačítko) na tečkované lince.
   - Bloky v pořadí:
     - **Text** – header strip „Text“ + × vpravo; pole „Nadpis“; text: „Dobrý den, / Dovolujeme si Vás informovat o plánované odstávce služeb portálu ActiJobs od @DatumOd do @DatumDo. Vaše členství bude o dobu odstávky prodlouženo. Omlouváme se za případné komplikace. / Děkujeme za pochopení / S přáním úspěšného dne / Váš team ActiJobs“.
     - **Rich text** – × vpravo; toolbar **B I U** + ikona řetězu/odkazu + ikona?; prázdné pole.
     - **Seznam** – × vpravo; pole „Nadpis“; odrážky „Rozvoz vozidlem Fiat Doblo“, „Rozvoz vozidlem Fiat Doblo“, „＋ přidat položky“.
     - **Promo kód** – × vpravo; prázdný blok (bez viditelných polí).
     - **Tlačítko** – × vpravo; pole „Text v tlačítku“ a „Odkaz“.
   - Dole v kartě lišta pro přidání bloku: **„Rich text“**, **„Text“**, **„Seznam“**, **„Kód“**, **„Tlačítko“**.
   - Dole mimo kartu teal tlačítko **„Hotovo“**.
2. **Náhled** (obr. 2 `zpravy-nahled-v2.png`):
   - Aktivní tab **„Náhled“**, × vpravo.
   - Karta s vykresleným e-mailem na šedém pozadí: logo **ActiJobs** (kruh + text), bílý blok s předmětem **„Plánovaná odstávka služeb“**, oddělovač, tělo kde jsou proměnné nahrazeny konkrétními daty („… portálu ActiJobs od 11.12.2022 23:00 do 12.12.2022 01:00. …“), odkaz „Pokud se Vám e-mail nezobrazuje správně klikněte zde“, patička „©2023 ActiJobs.com / ActiUnit s.r.o., Kaprova 42/14, 110 00 Praha 1, Česká republika / IČO: 24736759, DIČ: CZ24736759“.
   - Dole tlačítko **„Hotovo“**.

## Uživatelský průběh (kroky)
1. Admin otevře editor zprávy (z detailu zprávy / tlačítka Upravit) → výchozí tab **Editace**.
2. Vyplní **Nadpis emailu** (předmět e-mailu).
3. Píše obsah do bloku **Text** (nadpis + tělo) a vkládá proměnné `@DatumOd`, `@DatumDo`.
4. Tlačítky **Rich text / Text / Seznam / Kód / Tlačítko** (nebo ikonami mezi bloky) přidává další bloky; × blok odstraní; v Seznamu přidává položky „＋ přidat položky“.
5. V bloku **Tlačítko** vyplní „Text v tlačítku“ a „Odkaz“; v bloku **Promo kód** vloží promokód.
6. Přepne na **Náhled** → systém vykreslí výsledný e-mail s hlavičkou ActiJobs, textem a patičkou; proměnné jsou nahrazeny hodnotami.
7. Klikne **Hotovo** → uloží obsah zprávy.

## Formuláře, pole a tabulky
- **Nadpis emailu** – textové pole (předmět).
- Bloky:
  - **Text**: Nadpis + textarea; podporuje proměnné `@DatumOd`, `@DatumDo`.
  - **Rich text**: WYSIWYG toolbar (B, I, U, odkaz, …).
  - **Seznam**: Nadpis + odrážkové položky s „＋ přidat položky“.
  - **Promo kód**: vložení promokódu.
  - **Tlačítko**: „Text v tlačítku“, „Odkaz“.
- Lišta přidání bloku: Rich text, Text, Seznam, Kód, Tlačítko.
- Tlačítka: Editace/Náhled, × (zavřít), Hotovo.

## Pravidla a validace
- Tělo e-mailu je složené z bloků; každý blok lze odebrat ×.
- Do textu lze vkládat proměnné (např. `@DatumOd`, `@DatumDo`), které se v náhledu vyplní konkrétními hodnotami.
- Náhled vždy obalí obsah hlavičkou ActiJobs (logo + předmět) a patičkou firmy ActiUnit (adresa, IČO, DIČ) + odkazem „klikněte zde“.
- Potvrzení editoru tlačítkem **Hotovo**.

## Navigace a vazby
- Vstup: Detail zprávy → **Upravit** (nebo „Vyplnit zprávu“ u prázdné zprávy) → Editor zpráv.
- Výstup: **Hotovo** → návrat do detailu zprávy (s akcemi Upravit / Odeslat).
- Související stránky: Nová zpráva, Zprávy k odeslání, Odeslané zprávy.

## Data a entity
- **Zpráva**: předmět (Nadpis emailu), bloky obsahu.
- **Bloky**: Text (nadpis, text s proměnnými), Rich text (formátovaný text), Seznam (položky), Promo kód, Tlačítko (text, odkaz).
- **Proměnné**: `@DatumOd`, `@DatumDo`.
- **Šablona e-mailu**: hlavička ActiJobs, patička ActiUnit.

## Obrázky (co na nich skutečně je)
1. **#1 Editor zpráv** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/zpravy-editor-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-editor-v2.png
   - Editor s taby Editace/Náhled, ×, bloky Text (s @DatumOd/@DatumDo), Rich text, Seznam, Promo kód, Tlačítko, lišta Rich text/Text/Seznam/Kód/Tlačítko, dole Hotovo. Potvrzuje text (bloky Text, Rich text, Seznam, Promo kód, Tlačítko; Hotovo; proměnné).
2. **#2 Náhled zprávy** – `.../2026-12/zpravy-nahled-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nahled-v2.png
   - Náhled e-mailu s hlavičkou ActiJobs, textem a patičkou, dole Hotovo. Potvrzuje text.

## Rozpory a otevřené otázky
- **Lišta přidání bloku vs. existující bloky**: dole je tlačítko **Kód**, ale blok v editoru se jmenuje **Promo kód**; text stránky uvádí bloky „Text, Rich text, Seznam, Promo kód a Tlačítko“. Není vysvětleno, co blok Promo kód dělá (jaké pole obsahuje – na screenshotu prázdný).
- **Hotovo vs. Uložit**: zde Hotovo, na stránce Nová zpráva Uložit.
- **Kód vs. Promo kód**: Nová zpráva má blok Kód, Editor zpráv Promo kód.
- Screenshot #1 má URL řádek? Ne (jen vzhled editoru); v sekci Smluvní dokumenty je vidět, že editor běží na `http://www.actijobs.cz`.
- Text nepopisuje validace (povinný předmět, prázdné bloky) ani co se stane s neuloženými změnami při kliku ×.

## Poznámka pro krokovou vizualizaci
- `Detail zprávy → Upravit / Vyplnit zprávu → Editor zpráv (Editace)`.
- `Editor: Nadpis emailu → blok Text (@DatumOd, @DatumDo) → přidat bloky [Rich text | Text | Seznam | Kód | Tlačítko] → × odebrat blok`.
- `Editor → tab Náhled → e-mail s hlavičkou ActiJobs, proměnné vyplněné, patička`.
- `Hotovo → Detail zprávy (Upravit / Odeslat)`.

## Tooling potřeba v Atrium
- Blokový editor šablony zprávy s knihovnou bloků (Text, Rich text, Seznam, Promo kód, Tlačítko), proměnnými (`@DatumOd`, `@DatumDo`) a náhledem renderu s hlavičkou/patičkou.
- Model uložení/otevření editoru a předání zpět do detailu zprávy.
