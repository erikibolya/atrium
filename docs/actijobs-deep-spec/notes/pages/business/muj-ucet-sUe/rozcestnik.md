# Rozcestník

- **ID:** `business/muj-ucet-sUe/rozcestnik`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/rozcestnik
- **Důvěryhodnost:** střední — screenshot je kompletní hlavní stránka „Můj účet“, ale text stránky uvádí jen 8 kapitol (bez „Zprávy“ a „Nákup služeb“) a v jiném pořadí; na screenshotu jsou navíc zjevné placeholder texty („Něco něco“). Odkaz obrázku v BookStacku míří na jiný soubor (Kl8muj-ucet.png) než lokální kopie (business-038-clean.png).

## Shrnutí
Rozcestník „Můj účet“ je vstupní obrazovka firemního portálu ActiJobs Business. Po přihlášení nabízí seznam kapitol/sekci (Události, Zprávy, Nákup služeb, Objednávky a faktury, Peněženka, Uživatelské účty, Inzertní profily, Firmy a subjekty, Fakturační údaje, Nastavení účtu) a odhlášení.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (na screenshotu chip „frantisek.novak“). Vidí všech 10 položek seznamu.
- Nepřihlášený uživatel rozcestník nevidí (jde o „Můj účet“ po přihlášení do Business).
- Oprávnění na jednotlivé kapitoly (role admin/běžný uživatel) nejsou na stránce popsána.

## Obrazovky a stavy
1. **Rozcestník „Můj účet“** (obr. 1 `business-038-clean.png`):
   - **Hlavička:** vlevo logo „ActiJobs Business“ (teal „ActiJobs“, červené „Business“), vpravo zvonek s magenta badge „26“ a uživatelský blok s ikonou osoby, textem „frantisek.novak“ a hamburger menu (teal rámeček).
   - **Drobečková navigace:** „ActiJobs - Můj účet“.
   - **Hlavní karta:** bílý seznam 10 řádků oddělených linkou; každý řádek má vlevo šedou ikonu, teal tučný název, šedý podtitul a vpravo teal šipku „>“:
     1. **Události** — „Vaše tikety a požadavky“
     2. **Zprávy** — „Něco něco“ (placeholder)
     3. **Nákup služeb** — „Nákup členství nebo actibonů“
     4. **Objednávky a faktury** — „Objednávky, faktury, dobropisy atp.“
     5. **Peněženka** — „Správa vašich ActiBonů“
     6. **Uživatelské účty** — „Uživatelé a práva uživatelů“
     7. **Inzertní profily** — „Pobočky/Značky, O společnosti, Logo, Proč u nás pracovat, Nabízené benefity atd.“
     8. **Firmy a subjekty** — „Vaše firmy a subjekty něco něco“ (placeholder)
     9. **Fakturační údaje** — „Adresa firmy, právní forma, ověření účtu atp.“
     10. **Nastavení Účtu** — „Změna hesla, změna emailu, správa emailů a zrušení účtu“
   - **Odhlášení:** dole uprostřed karty bílé tlačítko s ikonou napájení „Odhlásit se“.
   - **Patička:** Facebook ikona + odkaz „Staň se naším fandou“; odkazy „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“ a logo „ActiUnit“.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře „Můj účet“ → zobrazí se rozcestník s 10 položkami.
2. Klik na řádek (např. „Peněženka“) → přechod do příslušné kapitoly (samostatná stránka).
3. Klik na zvonek s číslem 26 → pravděpodobně notifikace (chování není na stránce popsáno).
4. Klik na chip „frantisek.novak“ / hamburger → menu účtu (obsah není na stránce popsán).
5. Klik „Odhlásit se“ → odhlášení z účtu.
6. Klik na odkazy v patičce → Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.

## Formuláře, pole a tabulky
- Žádné formuláře. Seznam položek (ikona, název, podtitul, chevron).
- Hlavička: notifikační zvonek s počtem (26), uživatelský chip (jméno), hamburger.
- Tlačítko „Odhlásit se“.

## Pravidla a validace
- Stránka je přístupná jen přihlášenému uživateli (vyplývá z uživatelského chipu a tlačítka Odhlásit se).
- Žádná další business pravidla nejsou na stránce uvedena.

## Navigace a vazby
- Klik na řádky → kapitoly knihy Můj účet:
  - Události → `chapter/udalosti`
  - Zprávy → (v textu není odkaz; na screenshotu je)
  - Nákup služeb → (v textu není odkaz; na screenshotu je; odpovídá knize Nákup služeb)
  - Objednávky a faktury → `chapter/objednavky-a-faktury`
  - Peněženka → `chapter/penezenka`
  - Uživatelské účty → `chapter/uzivatelske-ucty`
  - Inzertní profily → `chapter/inzertni-profily`
  - Firmy a subjekty → `chapter/firmy-a-subjekty`
  - Fakturační údaje → `chapter/fakturacni-udaje`
  - Nastavení účtu → `chapter/nastaveni-uctu`
- Odkazy v patičce: Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Facebook „Staň se naším fandou“.
- Tlačítko „Odhlásit se“ → odhlášení.

## Data a entity
- Uživatelský účet (jméno „frantisek.novak“), počet notifikací (26), kapitoly rozcestníku.
- Navazující entity dle podtitulů: tikety/požadavky (Události), zprávy, členství a ActiBony (Nákup služeb), objednávky/faktury/dobropisy, ActiBony (Peněženka), uživatelské účty a práva, inzertní profily (pobočky/značky, o společnosti, logo, benefity), firmy a subjekty, fakturační údaje (adresa, právní forma, ověření účtu), nastavení účtu (heslo, e-mail, správa e-mailů, zrušení účtu).

## Obrázky (co na nich skutečně je)
1. **Můj účet .png** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-038-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-038-clean.png
   - (V BookStack odkazu je URL obrázku `/uploads/images/gallery/2026-11/Kl8muj-ucet.png`, lokální soubor dossieru je `business-038-clean.png`.)
   - **Co je na obrázku:** hlavička ActiJobs Business, zvonek s badge 26, chip „frantisek.novak“ s hamburgerem, breadcrumb „ActiJobs - Můj účet“; karta s 10 řádky (Události, Zprávy, Nákup služeb, Objednávky a faktury, Peněženka, Uživatelské účty, Inzertní profily, Firmy a subjekty, Fakturační údaje, Nastavení Účtu) s ikonami, podtituly a šipkami; tlačítko „Odhlásit se“; patička s Facebookem, právními odkazy, copyrightem a logem ActiUnit.
   - **Částečně se rozchází s textem:** text uvádí 8 kapitol (Peněženka, Objednávky a faktury, Uživatelské účty, Firmy a subjekty, Inzertní profily, Fakturační údaje, Nastavení účtu, Události) a chybí v něm „Nákup služeb“ a „Zprávy“; screenshot ukazuje 10 položek v jiném pořadí. Podtituly „Něco něco“ a „Vaše firmy a subjekty něco něco“ jsou zjevné placeholdery.

## Rozpory a otevřené otázky
- Text (8 kapitol) vs screenshot (10 položek; chybí Zprávy a Nákup služeb v textu, naopak text zmiňuje jen kapitoly, které jsou na screenshotu).
- Placeholder texty v podtitulcích „Zprávy“ („Něco něco“) a „Firmy a subjekty“ („Vaše firmy a subjekty něco něco“).
- Rozdílný název/URL obrázku v BookStack odkazu (Kl8muj-ucet.png) vs lokální soubor (business-038-clean.png).
- Chování zvonku, uživatelského menu a odkazu „Zprávy“ není zdokumentováno.

## Poznámka pro kroková vizualizace
- `Login (Business) → Můj účet / Rozcestník`.
- `Rozcestník → klik řádek → kapitola (Události / Zprávy / Nákup služeb / Objednávky a faktury / Peněženka / Uživatelské účty / Inzertní profily / Firmy a subjekty / Fakturační údaje / Nastavení Účtu)`.
- `Rozcestník → Odhlásit se → odhlášen`.
- `Rozcestník → zvonek (26) → notifikace` / `uživatelský chip → menu účtu` (nezdokumentované detaily).
- `Patička → Podmínky / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt / Facebook`.

## Tooling potřeba v Atrium
- Vizuální model firemního portálu s hlavičkou (logo, notifikace, uživatelský chip, hamburger), breadcrumbem, kartovým seznamem sekcí a patičkou.
- Routing na kapitoly a přihlašovací stav uživatele.
