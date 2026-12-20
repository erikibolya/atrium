# Vzdělání a praxe

- **ID:** `business/nabidky-4To/vzdelani-a-praxe`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vzdelani-a-praxe
- **Důvěryhodnost:** vysoká (text + 3 screenshoty: výchozí stav, modál vzdělání, vybraný stav; drobný rozdíl v názvu sekce mezi textem a screenshotem)

## Shrnutí
Sekce formuláře Nová nabídka určující požadované minimální vzdělání (povinné, výběr z modálního seznamu) a minimální délku praxe (nepovinné, segmentované tlačítka, výchozí „Nezáleží“). Obě hodnoty se zobrazují v náhledu nabídky v části „Znalosti a zkušenosti“.

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nová nabídka“.
- Bez zvláštního oprávnění.

## Obrazovky a stavy
**Nevybrané vzdělání (výchozí stav)** (obr. 1, vzdel-nevybrane2):
- Karta sekce „Vzdělání a praxe uchazeče“ (text stránky nadpis „Vzdělání a praxe“).
- „Požadované minimální vzdělání *“ – select s ikonou školy v šedém čtverci vlevo, placeholder „- Vyberte požadované vzdělání -“, vpravo šipka dolů.
- „Požadovaná minimální délka praxe“ – řada 6 segmentových tlačítek: „Nezáleží“ (vybrané, teal rámeček/text), „3 měsíce“, „6 měsíců“, „1 rok“, „3 roky“, „5 let“ (bílé buttony s šedým rámečkem).

**Modál „Minimální vzdělání“** (obr. 2, vzdel-modal):
- Bílé modální okno, titulek „Minimální vzdělání“ tučně, X vpravo nahoře (teal kolečko).
- Seznam řádků oddělených linkami: Bez vzdělání, Základní, Výuční list, Výuční list + maturitní nástavba, Středoškolské s maturitou, Vyšší odborné studium, Bakalářské, Vysokoškolské / Univerzitní, Doktorandské.
- Bez tlačítka Hotovo (klik na řádek pravděpodobně vybere hodnotu a zavře modál).

**Vybraný stav** (obr. 3, vzdel-vybrane2):
- „Požadované minimální vzdělání *“ = „Výuční list + maturitní nástavba“ (ikona školy + text, šipka).
- „Požadovaná minimální délka praxe“ = vybrané „Nezáleží“ (teal).

## Uživatelský průběh (kroky)
1. V Nové nabídce se uživatel dostane do sekce Vzdělání a praxe → „Požadované minimální vzdělání *“ je prázdné (placeholder „- Vyberte požadované vzdělání -“), praxe výchozí „Nezáleží“.
2. Klik na pole „Požadované minimální vzdělání *“ → otevře se modál „Minimální vzdělání“ se seznamem 9 úrovní.
3. Výběr řádku (např. „Výuční list + maturitní nástavba“) → hodnota se propíše do pole.
4. Volba délky praxe kliknutím na segment (Nezáleží / 3 měsíce / 6 měsíců / 1 rok / 3 roky / 5 let) → vybraný segment se zvýrazní teal rámečkem.
5. Hodnoty se později zobrazí v náhledu v části „Znalosti a zkušenosti“ (Vzdělání jako štítek, Minimální praxe jako štítek).
6. Uživatel pokračuje další sekcí (Znalost jazyků).

## Formuláře, pole a tabulky
| Pole | Label | Typ / možnosti | Povinnost / výchozí |
|---|---|---|---|
| Vzdělání | „Požadované minimální vzdělání *“ | select otevírající modál „Minimální vzdělání“ s 9 možnostmi | povinné; výchozí nevybráno |
| Praxe | „Požadovaná minimální délka praxe“ | segmentované knoflíky: Nezáleží, 3 měsíce, 6 měsíců, 1 rok, 3 roky, 5 let | nepovinné; výchozí „Nezáleží“ |

Možnosti vzdělání (přesně ze screenshotu i textu):
Bez vzdělání, Základní, Výuční list, Výuční list + maturitní nástavba, Středoškolské s maturitou, Vyšší odborné studium, Bakalářské, Vysokoškolské / Univerzitní, Doktorandské.

Možnosti praxe: Nezáleží (výchozí), 3 měsíce, 6 měsíců, 1 rok, 3 roky, 5 let.

## Pravidla a validace
- Vzdělání je povinné, praxe je nepovinná.
- Výchozí hodnota praxe je Nezáleží.
- Vzdělání i praxe se zobrazují v náhledu nabídky v části „Znalosti a zkušenosti“.
- Vzdělání lze vybrat jen jednu hodnotu (select + seznam bez checkboxů); praxe je jednoduchý výběr jednoho segmentu.

## Navigace a vazby
- Sekce Nové nabídky; související `Nová nabídka – stránka`, `Znalost jazyků`, `Řidičské oprávnění a vozidlo uchazeče`.
- Modál „Minimální vzdělání“.
- Zobrazení v Náhledu nabídky (sekce Znalosti a zkušenosti: Vzdělání, Minimální praxe).

## Data a entity
Nabídka: požadované minimální vzdělání (enum 9 hodnot), požadovaná minimální délka praxe (enum 6 hodnot včetně Nezáleží).

## Obrázky (co na nich skutečně je)
1. **Vzdělání a praxe – nevybrané vzdělání** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/vzdel-nevybrane2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/vzdel-nevybrane2.png
   Karta „Vzdělání a praxe uchazeče“: select „Požadované minimální vzdělání *“ s placeholderem „- Vyberte požadované vzdělání -“ a nevybranou praxí se segmenty Nezáleží (vybrané teal), 3 měsíce, 6 měsíců, 1 rok, 3 roky, 5 let. Potvrzuje text.
2. **Výběr minimálního vzdělání** – `…/2026-11/vzdel-modal.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/vzdel-modal.png
   Modál „Minimální vzdělání“ se seznamem 9 úrovní (Bez vzdělání → Doktorandské) a X. Potvrzuje text.
3. **Vzdělání a praxe – vybrané vzdělání** – `…/2026-11/vzdel-vybrane2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/vzdel-vybrane2.png
   Vyplněné vzdělání „Výuční list + maturitní nástavba“, praxe „Nezáleží“ (teal). Potvrzuje text.

## Rozpory a otevřené otázky
- Text v nadpisu i popisu používá „Vzdělání a praxe“, screenshot karty má „Vzdělání a praxe uchazeče“ (a plný formulář také). Drobný rozpor v názvu sekce.
- Modál „Minimální vzdělání“ nemá potvrzovací tlačítko – není přímo ze screenshotu potvrzeno, zda klik na řádek rovnou vybere a zavře, nebo zda je potřeba jiná akce.
- Není popsáno, zda se výběr vzdělání dá zrušit/vymazat (žádné X v selectu na screenshotu).

## Poznámka pro kroková vizualizace
- `Nová nabídka – Vzdělání a praxe (výchozí)` → klik „Požadované minimální vzdělání *“ → `Modál Minimální vzdělání (9 možností)` → výběr → `Hodnota v poli`.
- `Požadovaná minimální délka praxe` → klik segment → `Zvýrazněný segment (Nezáleží / 3 měsíce / … / 5 let)`.
- `Vzdělání a praxe` → další sekce → `Znalost jazyků`.
- `Náhled nabídky` ← zobrazení štítků Vzdělání a Minimální praxe v části Znalosti a zkušenosti.

## Tooling potřeba v Atrium
- Select pole s modálním číselníkem (single-choice list bez checkboxů) a segmentované button-group pro malý výběr (praxe).
- Datový číselník úrovní vzdělání a délek praxe, výchozí hodnota a povinnost.
- Mapování na náhledovou sekci „Znalosti a zkušenosti“.
