# Rozcestník Nastavení

- **ID:** `admin/navigace-adminu/rozcestnik-nastaveni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/navigace-adminu/page/rozcestnik-nastaveni
- **Důvěryhodnost:** vysoká – screenshot `inzr-rozcestnik-nastaveni-v3.png` přesně potvrzuje všech 8 karet, jejich popisy, šipky i levé menu; jediná nejistota je chování po kliknutí (doloženo jen textem).

## Shrnutí
Rozcestník sekce **Nastavení** v administraci – jedna karta (řádek) na každou sekci nastavení (Státy, Banky, Měny, Kurzy, Lokalizace, Smluvní dokumenty, Hostované služby (CRON), Datové zdroje). Otevírá se položkou `Nastavení` v levém menu. Každá karta má název, krátký popis a šipku vpravo; karty jsou v jednom sloupci bez filtrů a vyhledávání.

## Aktéři a oprávnění
- Přihlášený administrátor; v levém menu je aktivní `Nastavení`.
- Může kliknout na kartu a přejít do příslušné sekce. Oprávnění podle rolí nejsou řešena.

## Obrazovky a stavy
**Rozcestník Nastavení (obr. 1):**
- Admin shell: topbar `Logo napis` vlevo (teal), `Oznámení` a `Odhlášení` vpravo (teal), tenká spodní linka.
- Levé menu: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce, Učetnictví, Promo kódy, Zprávy, Služby, **Nastavení** (aktivní: plný teal pruh, bílý tučný text).
- Obsah na světle šedém pozadí: **bez nadpisu stránky a bez breadcrumbu**, vycentrovaná bílá karta (jeden sloupec, cca polovina šířky obsahu) s 8 řádky oddělenými světlou linkou.
- Řádek karty: vlevo nahoře teal tučný název, pod ním menší šedý popis; vpravo svisle vycentrovaná teal šipka `>` (chevron). Žádné filtry, vyhledávání, tlačítka ani stránkování.
- Pořadí a přesné texty karet (shora dolů):
  1. **Státy** – `API služby, DPH, Formát faktur, Platební metody, Fakturační údaje atp.`
  2. **Banky** – `Název, Kód, SWIFT`
  3. **Měny** – `Název, Kód, SWIFT`
  4. **Kurzy** – `CZK vs EUR, CZK vs PLN atp.`
  5. **Lokalizace** – `Čeština, Slovenština atp.`
  6. **Smluvní dokumenty** – `Obchodní podmínky, Podmínky užívání atp.`
  7. **Hostované služby (CRON)** – `Něco, Něco atp.`
  8. **Datové zdroje** – `Profese, Firmy, Seznamy`
- Prázdný/chybový stav není v podkladech doložen.

## Uživatelský průběh (kroky)
1. Admin klikne v levém menu na `Nastavení` → otevře se Rozcestník Nastavení (aktivní pruh na `Nastavení`, karty sekcí, obr. 1).
2. Klik na kartu `Státy` → otevře se sekce Státy (API služby, DPH, Formát faktur, Platební metody, Fakturační údaje…).
3. Klik na kartu `Banky` → sekce Banky (Název, Kód, SWIFT).
4. Klik na kartu `Měny` → sekce Měny (Název, Kód, SWIFT).
5. Klik na kartu `Kurzy` → sekce Kurzy (CZK vs EUR, CZK vs PLN…).
6. Klik na kartu `Lokalizace` → sekce Lokalizace (jazyky – Čeština, Slovenština…).
7. Klik na kartu `Smluvní dokumenty` → sekce Smluvní dokumenty (Obchodní podmínky, Podmínky užívání…).
8. Klik na kartu `Hostované služby (CRON)` → sekce Hostované služby (CRON).
9. Klik na kartu `Datové zdroje` → otevře se Rozcestník Datové zdroje (`admin/navigace-adminu/rozcestnik-datove-zdroje`).
- Jiné větve (nepřihlášený, chyba, prázdný seznam) nejsou doloženy.

## Formuláře, pole a tabulky
- Nejde o formulář; jde o seznam kartovníků v jednom sloupci: `název` (teal tučný), `popis` (šedý), `chevron >` (teal).
- Bez hlavičky tabulky, bez filtrů a vyhledávání.

## Pravidla a validace
- Kliknutím na kartu se otevře příslušná sekce; šipka vpravo značí průchod do detailu sekce.
- Karty jsou v jednom sloupci; mezi položkami nejsou žádné filtry ani vyhledávání.
- V rozcestníku je vždy aktivní položka `Nastavení` (platí i pro Rozcestník Datové zdroje).
- Žádná validační pravidla.

## Navigace a vazby
- Vstup: levé menu `Nastavení`.
- Karty vedou do sekcí: Státy, Banky, Měny, Kurzy (Měnové kurzy), Lokalizace, Smluvní dokumenty (kapitola Dokumenty), Hostované služby (CRON), Datové zdroje → `Rozcestník Datové zdroje`.
- Související stránky: `Rozcestník Datové zdroje`, `Levé menu – finální podoba`, `Nastavení`, `Nastavení – Datové zdroje`.
- Poznámky k mapování: `Smluvní dokumenty` odpovídá kapitole `Dokumenty` v knize Nastavení (stránky Smluvní dokumenty, Smluvní dokumenty – Verze, Typy dokumentu); `Kurzy` odpovídají kapitole `Měnové kurzy`; `Hostované služby (CRON)` v knize Nastavení zatím nemají kapitolu.

## Data a entity
- **Sekce nastavení** (karta): název, popis, cílová sekce/stránka, pořadí.
- Viditelné sekce: Státy, Banky, Měny, Kurzy, Lokalizace, Smluvní dokumenty, Hostované služby (CRON), Datové zdroje.

## Obrázky (co na nich skutečně je)
1. **Rozcestník Nastavení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inzr-rozcestnik-nastaveni-v3.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inzr-rozcestnik-nastaveni-v3.png – celá admin obrazovka: topbar `Logo napis` / `Oznámení` / `Odhlášení`, levé menu s aktivním `Nastavení`, vpravo jedna bílá karta s 8 řádky (Státy … Datové zdroje) s teal názvem, šedým popisem a teal `>` vpravo; bez nadpisu a breadcrumbu. Potvrzuje text 1:1 včetně popisů (včetně placeholderu `Něco, Něco atp.` a popisu Měn se SWIFT).

## Rozpory a otevřené otázky
- **Banky a Měny mají stejný popis `Název, Kód, SWIFT`** – SWIFT patří bankám, ne měnám (text to označuje za chybu).
- **Hostované služby (CRON)** mají v popisu placeholder `Něco, Něco atp.` a v knize Nastavení pro ně zatím není kapitola (viz Otevřené body).
- **Kurzy vs Měnové kurzy** – sjednotit název s kapitolou v knize Nastavení.
- **Smluvní dokumenty** – karta odpovídá kapitole `Dokumenty` (obsahuje stránky Smluvní dokumenty, Smluvní dokumenty – Verze, Typy dokumentu); zvážit sjednocení názvu.
- Chybí prázdný nebo chybový stav rozcestníku; v podkladech je jen plný seznam.
- Chybí hover stav karet a responzivní chování.

## Poznámka pro kroková vizualizace
- `Admin – levé menu` → klik `Nastavení` → `Rozcestník Nastavení (8 karet, aktivní Nastavení)`.
- `Rozcestník Nastavení` → klik `Státy` → `Nastavení – Státy`.
- `Rozcestník Nastavení` → klik `Banky` → `Nastavení – Banky`.
- `Rozcestník Nastavení` → klik `Měny` → `Nastavení – Měny`.
- `Rozcestník Nastavení` → klik `Kurzy` → `Nastavení – Měnové kurzy`.
- `Rozcestník Nastavení` → klik `Lokalizace` → `Nastavení – Lokalizace`.
- `Rozcestník Nastavení` → klik `Smluvní dokumenty` → `Nastavení – Dokumenty`.
- `Rozcestník Nastavení` → klik `Hostované služby (CRON)` → `Nastavení – Hostované služby (CRON)`.
- `Rozcestník Nastavení` → klik `Datové zdroje` → `Rozcestník Datové zdroje`.

## Tooling potřeba v Atrium
- Admin shell s levým menu (aktivní `Nastavení`) a topbarem.
- Komponenta rozcestníku: karty v jednom sloupci, `název + popis + chevron`, bez hlavičky/breadcrumbu/filtrů; klikatelná celá karta; možnost zobrazit placeholder popisy a „known issue“ anotace (SWIFT u Měn, Něco Něco atp.).
- Propojení karet na cílové sekce/knihy a evidence mapování názvů (Kurzy ↔ Měnové kurzy, Smluvní dokumenty ↔ Dokumenty).
