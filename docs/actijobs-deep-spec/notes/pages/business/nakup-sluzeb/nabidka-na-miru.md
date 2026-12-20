# Nabídka na míru

- **ID:** `business/nakup-sluzeb/nabidka-na-miru`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nabidka-na-miru
- **Důvěryhodnost:** vysoká — screenshot věrně odpovídá textu (modal „Promokód“ s potvrzovací otázkou, rekapitulací členství, ActiBonů a cen; drobné rozdíly jen v diakritice a v názvu banneru „Nabídku na míru“ vs „Nabídka na míru“).

## Shrnutí
Stránka popisuje speciální promo kód, který nese vlastní nabídku na míru a nahrazuje standardní balíček. Při zadání kódu se zobrazí potvrzovací modal s otázkou, rekapitulací členství, počtu ActiBonů a cenovým rozpisem (bez DPH, DPH 21 %, celkem s DPH); uživatel potvrdí „Přidat“ nebo akci zruší.

## Aktéři a oprávnění
- Přihlášený zástupce firmy (ActiJobs Business) v objednávce, který zadá promo kód s nabídkou na míru.
- Nepřihlášený uživatel obrazovku nevidí; role admin/běžný uživatel stránka neřeší.

## Obrazovky a stavy
1. **Modal „Promokód – Nabídka na míru“** (obr. 1 `0Rnimage.png`): nad modalem žlutý štítek „Promokod - Nabídku na míru“. Modal má hlavičku „Promokód“ + teal zavírací křížek. Obsah:
   - otázka „Opravdu si přejete přidat promokod s nabídkou na míru ?“,
   - kód „CZ-06-24-AB-1“ (tučně),
   - blok položek s ikonami: „Členství“ → hodnota „PREMIUM“; „ActiBony“ → hodnota „500 000 AB“,
   - cenový rozpis v řádcích: „Cena bez DPH“ — „249 999 Kč“; „DPH 21%“ — „52 499,79 Kč“; tučně „Cena celkem s DPH“ — „302 498,79 Kč“,
   - dole dvě tlačítka: „Zrušit“ (bílé) a „Přidat“ (teal).
2. **Stav po potvrzení** (pouze text/navazující stránka): nabídka se uplatní a nahradí standardní balíček; existuje navazující stránka „Souhrn – nabídka na míru“ (mimo tento batch).

## Uživatelský průběh (kroky)
1. Uživatel zadá promo kód nesoucí nabídku na míru → systém otevře potvrzovací modal „Promokód“ s otázkou „Opravdu si přejete přidat promokod s nabídkou na míru ?“ (banner „Promokod - Nabídku na míru“), kódem a rekapitulací (členství PREMIUM, 500 000 AB, cena bez DPH, DPH 21 %, cena celkem s DPH).
2. Klik „Přidat“ → nabídka se uplatní (nahradí standardní balíček).
3. Klik „Zrušit“ (nebo křížek) → kód se neuplatní, modal se zavře.

## Formuláře, pole a tabulky
- Potvrzovací modal (read-only rekapitulace): kód, položka Členství (PREMIUM), položka ActiBony (500 000 AB), cenové řádky Cena bez DPH / DPH 21% / Cena celkem s DPH.
- Tlačítka „Zrušit“ a „Přidat“; zavírací křížek v hlavičce.

## Pravidla a validace
- Promo kód s nabídkou na míru nahrazuje standardní balíček (uživatel nevybírá z běžných balíčků).
- Potvrzení je nutné („Přidat“); zrušení kód neuplatní.
- Výpočet DPH dle screenshotu: 249 999 Kč × 21 % = 52 499,79 Kč; celkem 302 498,79 Kč (souhlasí).

## Navigace a vazby
- Modal v rámci objednávky/nákupu služeb (kniha Nákup služeb).
- Související stránka: **Souhrn – nabídka na míru** (`https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-nabidka-na-miru`).
- Po „Přidat“ → objednávka se souhrnem nabídky na míru.

## Data a entity
- Promo kód (nabídka na míru), členství (PREMIUM), počet ActiBonů (500 000 AB), ceny (bez DPH, DPH 21 %, s DPH), objednávka.

## Obrázky (co na nich skutečně je)
1. **Nabídka na míru** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/0Rnimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/0Rnimage.png
   - **Co je na obrázku:** žlutý štítek „Promokod - Nabídku na míru“; modal „Promokód“ s křížkem; „Opravdu si přejete přidat promokod s nabídkou na míru ?“; kód „CZ-06-24-AB-1“; Členství PREMIUM; ActiBony 500 000 AB; Cena bez DPH 249 999 Kč; DPH 21% 52 499,79 Kč; Cena celkem s DPH 302 498,79 Kč; tlačítka Zrušit / Přidat.
   - **Potvrzuje** text (otázka, rekapitulace členství/ActiBonů/cen, tlačítka Přidat/Zrušit). Drobné rozdíly: screenshot píše „promokod“/„Nabídku na míru“ bez diakritiky, text „promokód“/„Nabídka na míru“.

## Rozpory a otevřené otázky
- Drobná nekonzistence diakritiky v UI („Promokod“, „Nabídku na míru“) vs text.
- Není zdokumentován výsledný souhrn po přidání (odkaz na „Souhrn – nabídka na míru“ není v batchi).
- Není jasné, zda je kód vázán na konkrétního uživatele/firmu (z textu ani obrázku to nevyplývá).

## Poznámka pro kroková vizualizace
- `Zadání promo kódu (nabídka na míru) → Modal „Promokód“ (banner „Promokod - Nabídku na míru“)`.
- `Modal → „Opravdu si přejete přidat promokod s nabídkou na míru ?“ / CZ-06-24-AB-1 / Členství PREMIUM / ActiBony 500 000 AB / ceny`.
- `Klik Přidat → nabídka uplatněna (nahrazuje standardní balíček) → Souhrn – nabídka na míru`.
- `Klik Zrušit / křížek → kód neuplatněn → zpět do objednávky`.

## Tooling potřeba v Atrium
- Speciální typ promo kódu s vlastní rekapitulací (členství + ActiBony + cenový rozpis) a náhradou standardního balíčku.
- Obecný potvrzovací modal promo kódu s dvěma akcemi a výpočtem DPH.
