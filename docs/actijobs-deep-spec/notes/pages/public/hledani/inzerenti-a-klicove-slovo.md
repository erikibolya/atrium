# Inzerenti a klíčové slovo

- **ID:** `public/hledani/inzerenti-a-klicove-slovo`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/hledani/page/inzerenti-a-klicove-slovo
- **Důvěryhodnost:** střední–vysoká – text i 4 screenshoty sedí; text sám přiznává mockupové nesrovnalosti (výsledky „Trad“ obsahují KFC, položka s počtem 0) a nekonzistenci + Inzerent vs + Firma.

## Shrnutí
Doplňkové vstupy sekce „Jakou hledám práci“ – výběr inzerenta (firmy/značky/pobočky) přes dialog „Inzerenti“ a zadání klíčového slova přes dialog „Klíčové slovo“. Vybrané hodnoty se zobrazí jako štítky v sekci.

## Aktéři a oprávnění
- Nepřihlášený i přihlášený uchazeč – veřejná část hledacího modalu.
- Admin/firma – mimo tento dialog.

## Obrazovky a stavy
### 1. Dialog Inzerenti – prázdný stav (obr. 1)
- Bílý modální dialog na šedém okolí: nadpis „Inzerenti“, vpravo tyrkysové kruhové „X“.
- Vyhledávací pole s placeholderem „např. ActiUnit ...“.
- Uprostřed šedá ikona lupy a text „Hledejte inzerenta nebo firmu“. Žádné výsledky.

### 2. Dialog Inzerenti – výsledky hledání (obr. 2)
- Po zadání „Trad“ do pole (s tlačítkem „×“ vpravo) se zobrazí seznam řádků oddělených linkami (scrollbar):
  - **Bank trade** (29) – Banktrade a.s. (shoda „trade“ zvýrazněna tyrkysově)
  - **Restaurace Tradice** (65) – Tradice Originál s.r.o.
  - **Trade form s.r.o.** (0)
  - **KFC** (130) – Značka - všichni inzerenti
  - **KFC** (65) – Amrest a.s.
  - **KFC** (65) – KFC Polska a.s.
  - **KFC - Florenc** (2) – KFC Polska a.s.
  - **KFC - Můstek** (4) – Amlok s.r.o.
- Formát řádku: tučný název, v závorce šedý počet nabídek, pod názvem šedý doplňující popis (firma nebo „Značka - všichni inzerenti“).

### 3. Dialog Inzerenti – nenalezeno (obr. 3)
- Po zadání „Specia“ (s „×“): uprostřed ikona kroužku, text „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ a `"Specia"`. Bez tlačítka Přidat (na rozdíl od dialogu Profese a obory).

### 4. Dialog Klíčové slovo (obr. 4)
- Bílý dialog: nadpis „Klíčové slovo“ + „X“.
- Label „Zadat klíčové slovo“, input s placeholderem „např. Stravenky“.
- Patička: orámované tlačítko „Zavřít“ (tyrkysový text) a plné tyrkysové tlačítko „Přidat“.

## Uživatelský průběh (kroky)
1. V sekci „Jakou hledám práci“ uživatel klikne na „+ Inzerent“ (v prázdném stavu) nebo „+ Firma“ (ve vyplněném stavu) → otevře se dialog „Inzerenti“ s prázdným polem.
2. Uživatel píše (např. „Trad“) → výsledky se našeptávají průběžně při psaní; zobrazí se značky, firmy a pobočky s počty a popisem (např. KFC, KFC - Florenc, KFC - Můstek).
3. Klik na výsledek → vybraný inzerent se zobrazí jako štítek v sekci (dialog se zavře – text).
4. Když výrazu nic neodpovídá („Specia“) → hláška „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ + zobrazený výraz.
5. Klik na „+ Klíčové slovo“ → dialog „Klíčové slovo“; uživatel zadá text (placeholder „např. Stravenky“) → „Přidat“ → hodnota se zobrazí jako štítek v sekci; „Zavřít“ nebo „X“ → zavření bez přidání.
6. Větev: v dialogu Inzerenti „X“ → zavření dialogu.

## Formuláře, pole a tabulky
| Prvek | Typ | Chování |
|---|---|---|
| Inzerenti – vyhledávání | text | placeholder „např. ActiUnit ...“; „×“ mazání; našeptávání při psaní |
| Výsledek inzerenta | řádek | název + (počet) + popis (firma / „Značka - všichni inzerenti“); klik = výběr |
| Klíčové slovo – input | text | label „Zadat klíčové slovo“, placeholder „např. Stravenky“ |
| Přidat / Zavřít | tlačítka | Přidat potvrdí, Zavřít zavře dialog |

## Pravidla a validace
- Tlačítkem + Inzerent / + Firma se otevře dialog Inzerenti; vybraný inzerent se zobrazí jako štítek v sekci.
- Tlačítkem + Klíčové slovo se otevře dialog pro zadání klíčového slova; hodnota se zobrazí jako štítek v sekci.
- Hledání inzerentů našeptává výsledky průběžně při psaní a rozlišuje značky, firmy a pobočky.
- Výsledky zahrnují i položky s počtem nabídek 0 („Trade form s.r.o. (0)“ je zobrazená).
- Prázdný stav inzerentů zobrazuje instrukci „Hledejte inzerenta nebo firmu“.
- Není popsáno, jak se u klíčového slova validuje prázdný vstup ani duplicita.

## Navigace a vazby
- Otevírá se z tlačítek „+ Klíčové slovo“ a „+ Inzerent“/„+ Firma“ v sekci „Jakou hledám práci“ (`public/hledani/jakou-hledam-praci`).
- Související: Jakou hledám práci, Hledání – modální okno (`default`), Další filtry.

## Data a entity
- Inzerent: název (firma/značka/pobočka), počet nabídek, doplňující popis (právní firma nebo „Značka - všichni inzerenti“), typ (značka / firma / pobočka).
- Klíčové slovo: text.
- Štítek vybraného filtru v sekci.

## Obrázky (co na nich skutečně je)
1. **Inzerenti – prázdný stav** – `…/gallery/2026-12/inzr-hledani-inzerenti-01.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-inzerenti-01.png – dialog s placeholderem „např. ActiUnit ...“ a hláškou „Hledejte inzerenta nebo firmu“. Potvrzuje text.
2. **Inzerenti – výsledky hledání** – `…/gallery/2026-12/inzr-hledani-inzerenti-02.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-inzerenti-02.png – výsledky pro „Trad“ včetně KFC položek a Trade form s.r.o. (0). Potvrzuje text; rozpor v datech (KFC neodpovídá výrazu „Trad“, položka s 0) – text to označuje jako vzorová data.
3. **Inzerenti – nenalezeno** – `…/gallery/2026-12/inzr-hledani-inzerenti-03.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-inzerenti-03.png – „Specia“ + hláška. Potvrzuje text.
4. **Klíčové slovo – dialog** – `…/gallery/2026-12/inzr-hledani-klicove-slovo.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-hledani-klicove-slovo.png – dialog s polem „Zadat klíčové slovo“ (placeholder „např. Stravenky“) a tlačítky Zavřít/Přidat. Potvrzuje text.

## Rozpory a otevřené otázky
- + Inzerent (prázdný stav) vs. + Firma (vyplněný stav), dialog se jmenuje „Inzerenti“ – text sám označuje jako nekonzistenci k sjednocení.
- Výsledky pro „Trad“ obsahují položky KFC, které hledanému výrazu neodpovídají (vzorová data); položka Trade form s.r.o. má počet (0), přesto se zobrazuje.
- Text poznámky zmiňuje skrytý text „Znalost cizých jazyků“ v podkladech, který se v exportu nezobrazuje – na screenshotu není.
- Není jasné, zda klik na výsledek dialog zavře okamžitě, nebo je potřeba potvrzení (text říká „vybraný inzerent se zobrazí jako štítek v sekci“).
- Chybí chování při výběru „Značka - všichni inzerenti“ vs. konkrétní firma/pobočka (filtrování nabídek podle značky/firmy/pobočky) a maximální počet výsledků.
- Chybí validace klíčového slova (prázdné, příliš dlouhé, duplicitní).

## Poznámka pro krokovou vizualizaci
Uzly: `Sekce Jakou hledám práci` → `Dialog Inzerenti (prázdný)` → `Výsledky hledání` → `Vybrán inzerent (štítek)`; `Dialog Inzerenti (nenalezeno)`; `Dialog Klíčové slovo` → `Přidáno klíčové slovo (štítek)`.
Hrany: „+ Inzerent“/„+ Firma“ → dialog Inzerenti; psaní → našeptávání; klik na výsledek → štítek v sekci; „+ Klíčové slovo“ → dialog Klíčové slovo; „Přidat“ → štítek; „Zavřít“/„X“ → zavření.

## Tooling potřeba v Atrium
- Našeptávač/autocomplete s průběžným hledáním inzerentů (značka/firma/pobočka), počty a zvýrazněním shody, prázdný a nenalezený stav.
- Jednoduchý textový dialog pro klíčové slovo s Přidat/Zavřít a napojením na štítky sekce.
