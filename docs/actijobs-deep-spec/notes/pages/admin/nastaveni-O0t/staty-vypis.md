# Státy – Výpis

- **ID:** `admin/nastaveni-O0t/staty-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-vypis
- **Důvěryhodnost:** vysoká – text přesně odpovídá jedinému screenshotu (seznam dvou států s vlajkami + Přidat stát), jde o jednoduchou vstupní obrazovku do nastavení států.

## Shrnutí
Vstupní obrazovka **nastavení států** v administraci. Určuje, pro které země lze nabízet služby a jak se chovají fakturační, bankovní a platební údaje. Admin zde vidí seznam dostupných států s vlajkou a názvem, může přidat nový stát a kliknutím na řádek se dostane do detailu státu s veškerým nastavením.

## Aktéři a oprávnění
- **Admin** v administraci – sidebar: Dashboard, **Tikety, Firmy, Inzerce, Promo kódy, Editace položek, Nastavení** (aktivní teal pruh), **Uživatelé**; nahoře vlevo „Logo napis“, vpravo **Oznámení**, **Odhlášení**.
- Může prohlížet státy, přidat stát a otevřít detail státu.
- Firmy/uchazeči tuto obrazovku nevidí.

## Obrazovky a stavy
1. **Výpis států** (obr. 1 `staty-vypis.png`):
   - Breadcrumb **„Nastavení - Nastavení států“**.
   - Vpravo nahoře teal tlačítko **„＋ Přidat stát“**.
   - Bílá karta se seznamem států (řádky oddělené linkou): **Česká Republika** (vlajka ČR + teal název) a **Slovensko** (vlajka SR + teal název).
   - Žádné další sloupce ani akce – řádek je klikatelný (otevírá detail).

## Uživatelský průběh (kroky)
1. Admin v sidebaru klikne **Nastavení** → otevře se **Nastavení států** (výpis států).
2. Admin klikne na řádek státu (např. **Česká Republika**) → otevře se **Detail státu** s veškerým nastavením (API služby, Výchozí jazyk, Měna, Fakturační údaje ActiUnit, Formáty faktur, Bankovní údaje ActiUnit, Sazby DPH, Platební metody).
3. Admin klikne **„＋ Přidat stát“** → založí/otevře přidání nového státu (konkrétní modal na této stránce není vyfocený; navazuje na nastavení států).

## Formuláře, pole a tabulky
- Tlačítko **＋ Přidat stát**.
- Seznam států: vlajka + název (Česká Republika, Slovensko), bez hlavičky tabulky.

## Pravidla a validace
- Státy určují, pro které země lze v administraci nabízet služby a jak se chovají fakturační, bankovní a platební údaje.
- Kliknutím na řádek státu se otevře jeho detail s veškerým nastavením.
- Viditelné jsou jen státy, které jsou v systému založené (v mocku Česká Republika a Slovensko).

## Navigace a vazby
- Klik řádek → **Státy – Detail státu**.
- Související stránky: Státy – Detail státu, Státy – Bankovní údaje, Státy – Fakturační údaje.
- Dialog „Přidat stát“ (není na screenshotu) – souvisí s nastavením státu.

## Data a entity
- **Stát**: vlajka, název (Česká Republika, Slovensko), veškeré navazující nastavení (služby, jazyk, měna, fakturace, banka, DPH, platební metody – viz Detail státu).

## Obrázky (co na nich skutečně je)
1. **#1 Nastavení států – výpis** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/staty-vypis.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/staty-vypis.png
   - Admin Nastavení, breadcrumb „Nastavení - Nastavení států“, tlačítko „＋ Přidat stát“, karta se dvěma řádky (vlajka ČR + Česká Republika, vlajka SR + Slovensko). Potvrzuje text.

## Rozpory a otevřené otázky
- Na stránce chybí contact sheet; k dispozici je jen 1 screenshot, který je plně čitelný.
- Není vyfocené, co se stane po kliknutí na **„＋ Přidat stát“** (dialog/pole) – ani text to nepopisuje.
- Text ukazuje na stránky Státy – Bankovní údaje a Fakturační údaje, ale ne na samostatnou stránku „Státy – Formáty faktur / Sazby DPH / Platební metody / Měna“ (ty existují v knize Nastavení).
- Chybí informace o pořadí/řazení států, počtu a tom, zda lze stát smazat (na výpisu žádná akce není).

## Poznámka pro krokovou vizualizaci
- `Admin → Sidebar Nastavení → Nastavení států (výpis)`.
- `Klik řádek státu (Česká Republika / Slovensko) → Detail státu`.
- `Klik ＋ Přidat stát → přidání nového státu`.
- `Detail státu → Bankovní údaje / Fakturační údaje / Formáty faktur / Sazby DPH / Platební metody / Měna`.

## Tooling potřeba v Atrium
- Přehledová stránka seznamu států s vlajkami, tlačítkem Přidat stát a proklikem na detail; vazba na nastavení služeb, jazyků, měn, fakturace a plateb.
