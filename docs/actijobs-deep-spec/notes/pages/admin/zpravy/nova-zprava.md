# Nová zpráva

- **ID:** `admin/zpravy/nova-zprava`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zpravy/page/nova-zprava
- **Důvěryhodnost:** střední – 8 screenshotů dobře dokumentuje vznik zprávy, prázdný detail, editor, náhled i detail s akcemi; rozchází se však se stránkou „Editor zpráv“ (blok „Kód“ vs. „Promo kód“, tlačítko „Uložit“ vs. „Hotovo“).

## Shrnutí
Flow **založení nové e-mailové zprávy** v administraci: admin z výpisu zpráv otevře dialog „Nová zpráva“, zadá název/předmět, systém vytvoří zprávu ve stavu k odeslání s prázdným obsahem, admin ji vyplní v blokovém editoru, zkontroluje v náhledu a poté ji může odeslat. Pokrývá přípravu zprávy od názvu po detail s akcemi Upravit / Odeslat.

## Aktéři a oprávnění
- **Admin** v administraci (sidebar Zprávy; Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Účetnictví, Promo kódy, Zprávy – aktivní, Služby, Nastavení; nahoře Logo napis, Oznámení, Odhlášení).
- Může vytvořit zprávu, editovat obsah, prohlížet náhled, odeslat.
- Firmy/uchazeči nevidí.

## Obrazovky a stavy
1. **Výpis zpráv** (obr. 1 `zpravy-nova-01.png`): shodný s Odeslané zprávy – záložky Odeslané (4) / K odeslání (4), tlačítko **„＋ Nová zpráva“**, 125 698 zpráv, řazení + filtr, seznam, stránkování 1/3.
2. **Dialog Nová zpráva – prázdný** (obr. 2 `zpravy-nova-02.png`):
   - Modal **„Nová zpráva“** + teal ×; pole **„Název zprávy/Předmět emailu*“** (prázdné).
   - Dole **„Zrušit“** (outline) a **„Vytvořit“** (teal).
3. **Dialog Nová zpráva – vyplněný** (obr. 3 `zpravy-nova-03.png`): pole vyplněno **„Plánovaná odstávka služeb“**.
4. **Detail nové zprávy – prázdný** (obr. 4 `zpravy-nova-04.png`):
   - Breadcrumb **„Zprávy - Detail zprávy k odeslání“**, karta s názvem „Plánovaná odstávka služeb“.
   - Místo obsahu velký **dashed** obdélník s ikonou **＋** a textem **„Vyplnit zprávu“**.
5. **Editor – prázdný** (obr. 5 `zpravy-nova-05-v2.png`):
   - Horní lišta: záložky **„Editace“** (aktivní, teal rámeček) a **„Náhled“** (oko), vpravo teal ×.
   - Karta: blok **„Nadpis emailu“** (šedý header strip + prázdné pole); pod ním řada 5 ikonových tlačítek pro vložení bloku (T, T, seznam, kód, tlačítko); blok **„Text“** se šedým headerem, polem „Nadpis“ a velkou textovou oblastí, vpravo nahoře × (odebrat blok).
   - Dole v kartě lišta pro přidání bloku: **„Rich text“**, **„Text“**, **„Seznam“**, **„Kód“**, **„Tlačítko“**.
   - Úplně dole mimo kartu teal tlačítko **„Uložit“**.
6. **Editor – vyplněný** (obr. 6 `zpravy-nova-06-v3.png`):
   - „Nadpis emailu“ = **„Plánovaná odstávka služeb“**; v bloku Text vyplněno: „Dobrý den, / Dovolujeme si Vás informovat o plánované odstávce služeb portálu ActiJobs od 11.12.2022 23:00 do 12.12.2022 01:00. Vaše členství bude o dobu odstávky prodlouženo. Omlouváme se za případné komplikace. / Děkujeme za pochopení / S přáním úspěšného dne / Váš team ActiJobs“. Pole „Nadpis“ prázdné. Dole „Uložit“.
7. **Náhled** (obr. 7 `zpravy-nova-07-v2.png`):
   - Aktivní tab **„Náhled“** (oko), × vpravo; bílá karta s vykresleným e-mailem: hlavička ActiJobs, předmět „Plánovaná odstávka služeb“, tělo, spodní odkaz „Pokud se Vám e-mail nezobrazuje správně klikněte zde“, patička. Dole tlačítko **„Uložit“**.
8. **Detail s akcemi** (obr. 8 `zpravy-nova-08.png`):
   - Stejný detail jako #4, ale s vyplněným náhledem e-mailu a dole tlačítky **„Upravit“** (outline, ikona tužky) a **„Odeslat“** (teal).

## Uživatelský průběh (kroky)
1. Admin na výpisu zpráv klikne **„＋ Nová zpráva“** → modal **Nová zpráva**.
2. Admin vyplní **Název zprávy/Předmět emailu\*** (např. „Plánovaná odstávka služeb“) → **Vytvořit** (nebo **Zrušit**/×) → systém vytvoří zprávu a otevře **Detail zprávy k odeslání** s prázdným obsahem („＋ Vyplnit zprávu“).
3. Admin klikne na **Vyplnit zprávu** → otevře se **Editor** se záložkou Editace.
4. V editoru vyplní **Nadpis emailu** a obsah bloku **Text**; další bloky přidá tlačítky **Rich text / Text / Seznam / Kód / Tlačítko** (nebo ikonami mezi bloky); nepotřebný blok odstraní ×.
5. Přepne na **Náhled** → systém vykreslí e-mail s hlavičkou a patičkou ActiJobs.
6. Klikne **Uložit** → zpráva se uloží a detail zobrazí náhled s tlačítky **Upravit** / **Odeslat**.
7. **Odeslat** → pokračuje flow odeslání (viz Zprávy k odeslání); **Upravit** → zpět do editoru.

## Formuláře, pole a tabulky
- Dialog: **Název zprávy/Předmět emailu\*** (povinné), tlačítka Zrušit / Vytvořit.
- Editor: **Nadpis emailu**; bloky:
  - **Text** – pole „Nadpis“ + textarea.
  - **Rich text** – WYSIWYG toolbar (B, I, U, odkaz, …).
  - **Seznam** – odrážkové položky (v Editoru zpráv ukázka „Rozvoz vozidlem Fiat Doblo“, „+ přidat položky“).
  - **Kód** – HTML blok (viz Editor zpráv / Smluvní dokumenty).
  - **Tlačítko** – pole „Text v tlačítku“ a „Odkaz“.
- Tlačítka pro přidání bloku: Rich text, Text, Seznam, Kód, Tlačítko; tlačítko **Uložit** (v Editoru zpráv **Hotovo**).
- Taby **Editace** | **Náhled**.

## Pravidla a validace
- Název zprávy je zároveň **předmětem e-mailu** (pole „Název zprávy/Předmět emailu*“).
- Nová zpráva vzniká prázdná – v detailu se zobrazí výzva „Vyplnit zprávu“, dokud se nevyplní obsah.
- Obsah se skládá z bloků, každý blok lze odebrat (×) a mezi bloky vkládat další.
- Náhled vykresluje e-mail s hlavičkou ActiJobs a patičkou (ActiUnit s.r.o., Kaprova 42/14, 110 00 Praha 1, Česká republika, IČO 24736759, DIČ CZ24736759, ©2023 ActiJobs.com).
- Po uložení se v detailu zobrazí akce Upravit / Odeslat.

## Navigace a vazby
- Vstup: **Odeslané zprávy / Zprávy k odeslání** → **＋ Nová zpráva**.
- Výstup: **Detail zprávy k odeslání** → **Editor zpráv** → **Náhled** → **Odeslání** (Zprávy k odeslání).
- Související stránky: Editor zpráv, Zprávy k odeslání, Odeslané zprávy.

## Data a entity
- **Zpráva**: název = předmět e-mailu, bloky obsahu (Text/Rich text/Seznam/Kód/Tlačítko), náhled, stav k odeslání, historie úprav.
- **Blok obsahu**: typ, nadpis, text, položky seznamu, HTML, text tlačítka + odkaz.

## Obrázky (co na nich skutečně je)
1. **#1 Nová zpráva – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/zpravy-nova-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-01.png
   - Výpis Odeslané/K odeslání s tlačítkem + Nová zpráva. Potvrzuje text.
2. **#2 Nová zpráva – dialog** – `.../2026-12/zpravy-nova-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-02.png
   - Modal Nová zpráva, pole „Název zprávy/Předmět emailu*“ prázdné, Zrušit / Vytvořit. Potvrzuje text.
3. **#3 Nová zpráva – vyplněný název** – `.../2026-12/zpravy-nova-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-03.png
   - Vyplněno „Plánovaná odstávka služeb“. Potvrzuje text.
4. **#4 Nová zpráva – prázdný detail** – `.../2026-12/zpravy-nova-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-04.png
   - Detail zprávy k odeslání s dashed placeholderem „＋ Vyplnit zprávu“. Potvrzuje text.
5. **#5 Nová zpráva – prázdný editor** – `.../2026-12/zpravy-nova-05-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-05-v2.png
   - Editor: taby Editace/Náhled, ×, blok Nadpis emailu, blok Text, lišta Rich text/Text/Seznam/Kód/Tlačítko, dole Uložit. Potvrzuje text; ukazuje „Kód“ (na stránce Editor zpráv je „Promo kód“).
6. **#6 Nová zpráva – vyplněný editor** – `.../2026-12/zpravy-nova-06-v3.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-06-v3.png
   - Vyplněný Nadpis emailu a text zprávy. Potvrzuje text.
7. **#7 Nová zpráva – náhled** – `.../2026-12/zpravy-nova-07-v2.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-07-v2.png
   - Náhled e-mailu s hlavičkou ActiJobs, patičkou a tlačítkem Uložit. Potvrzuje text.
8. **#8 Nová zpráva – detail s akcemi** – `.../2026-12/zpravy-nova-08.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/zpravy-nova-08.png
   - Detail s náhledem, dole Upravit / Odeslat. Potvrzuje text.

## Rozpory a otevřené otázky
- **Blok „Kód“ vs. „Promo kód“**: tato stránka (text i screenshoty #5/#6) uvádí blok **Kód**; stránka Editor zpráv uvádí a zobrazuje **Promo kód**. Pravděpodobně starší/novější verze editoru.
- **Tlačítko Uložit vs. Hotovo**: zde „Uložit“, na stránce Editor zpráv „Hotovo“.
- **Proměnné**: tato stránka je nezmiňuje; Editor zpráv ukazuje vkládání proměnných `@DatumOd`, `@DatumDo`.
- Není popsána validace prázdného názvu při kliku na Vytvořit, chování × (neuložené změny) ani maximální počet bloků.
- Screenshot #7 „Náhled“ má stále dole tlačítko „Uložit“ (ne Hotovo).

## Poznámka pro krokovou vizualizaci
- `Výpis zpráv → ＋ Nová zpráva → Modal Nová zpráva (Název zprávy/Předmět emailu*) → Vytvořit`.
- `Vytvořit → Detail zprávy k odeslání – prázdný (＋ Vyplnit zprávu)`.
- `Vyplnit zprávu → Editor (Editace): Nadpis emailu + bloky [Rich text/Text/Seznam/Kód/Tlačítko]`.
- `Editor → tab Náhled → e-mail s hlavičkou ActiJobs → Uložit`.
- `Uložit → Detail s akcemi → Upravit (zpět do editoru) | Odeslat (flow odeslání)`.

## Tooling potřeba v Atrium
- Blokový editor e-mailové šablony (typy bloků, přidání/odebrání, náhled s hlavičkou/patičkou) a dialog pro založení zprávy.
- Stavový model zprávy: prázdný koncept („Vyplnit zprávu“) → vyplněný koncept → detail s akcemi Upravit/Odeslat.
- Ukládání verzí/obsahu bloků a render náhledu.
