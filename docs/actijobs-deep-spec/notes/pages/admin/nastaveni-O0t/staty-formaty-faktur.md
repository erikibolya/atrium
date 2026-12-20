# Státy – Formáty faktur

- **ID:** `admin/nastaveni-O0t/staty-formaty-faktur`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-formaty-faktur
- **Důvěryhodnost:** střední – jednovětý text + jeden screenshot modalu; chybí screenshot detailu státu se štítky a popis ukládání/validace. Drobný rozpor v labelu formátu („.PDF“ na obrázku vs. „PDF“ v textu).

## Shrnutí
Dialog **Formáty faktur** určuje, v jakých formátech se pro daný stát vystavují faktury. Otevírá se z detailu státu v sekci **Formáty faktur**. Uživatel zaškrtne povolené formáty a uloží tlačítkem **Hotovo**; zvolené formáty se pak v detailu státu zobrazují jako štítky.

## Aktéři a oprávnění
- **Admin** v sekci Nastavení → Státy → Detail státu (otevření dialogu u sekce Formáty faktur). Konkrétní role/práva nejsou specifikována.
- Ostatní role (firma, uchazeč, nepřihlášený) do administrace Nastavení nepřístupují – mimo rozsah stránky.

## Obrazovky a stavy
1. **Dialog Formáty faktur** (obr. 1, `ns-st-formaty-01.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy.
   - Hlavička: vlevo tučně **„Formáty faktur“**, vpravo kulaté teal tlačítko s bílým **✕** (zavřít), oddělené linkou.
   - Tělo: dva řádky oddělené linkami, každý s prázdným čtverečkovým checkboxem vlevo:
     1. **„.PDF“** (s tečkou na začátku),
     2. **„ISDOC“**.
     V ukázce jsou oba nezaškrtnuté.
   - Patička: jedno velké teal tlačítko **„Hotovo“** (bílý text, cca polovina šířky modalu, centrované).
2. **Detail státu (nevyfoceno, jen text):** zvolené formáty se zobrazují jako **štítky** v sekci Formáty faktur. Screenshot detailu státu chybí.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail státu** → najde sekci **Formáty faktur** → klikne na její otevření (odkaz/řádek) → systém otevře dialog **Formáty faktur**.
2. Admin zaškrtne/odškrtne **.PDF** a/nebo **ISDOC** → checkbox se přepne.
3. Admin klikne **Hotovo** → systém uloží zvolené formáty → dialog se zavře a v detailu státu se zobrazí vybrané formáty jako štítky. (Přesný mechanismus ukládání/zavření není na screenshotu popsán.)
4. Klik na **✕** v hlavičce → zavření dialogu bez uložení (předpoklad z běžného UI vzoru, text neuvádí).

## Formuláře, pole a tabulky
- **Formáty faktur** (dialog):
  - `.PDF` – checkbox (zaškrtávací pole).
  - `ISDOC` – checkbox (zaškrtávací pole).
  - Tlačítko **Hotovo** (uložení).
  - Zavírací **✕** v hlavičce.

## Pravidla a validace
- Formáty určují, v jakých formátech se faktury pro daný stát vystavují.
- Hodnoty jsou výběrové (checkboxy) – lze vybrat žádný, jeden nebo oba formáty (text ani obrázek neuvádí validaci „alespoň jeden“).
- Zvolené formáty se propisují do detailu státu jako štítky.
- Žádná další pravidla (limity, výchozí hodnoty) nejsou uvedena.

## Navigace a vazby
- Vstup: **Státy – Detail státu** (sekce Formáty faktur).
- Související stránky: **Státy – Detail státu**, **Státy – Bankovní údaje**, **Státy – Sazby DPH**.
- Dialog lze zavřít křížkem **✕** nebo uložit **Hotovo**.

## Data a entity
- **Stát** – sekce Formáty faktur (množina vybraných formátů: PDF, ISDOC).
- **Formát faktury** (číselník hodnot: `.PDF`, `ISDOC`), zobrazení jako štítek v detailu státu.

## Obrázky (co na nich skutečně je)
1. **Formáty faktur** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-formaty-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-formaty-01.png
   - Modál „Formáty faktur“ (bílá karta, šedý overlay), teal ✕ vpravo nahoře, dva nezaškrtnuté checkboxy „.PDF“ a „ISDOC“, dole teal tlačítko „Hotovo“.
   - Potvrzuje text (checkboxy PDF a ISDOC, tlačítko Hotovo), ale label prvního je **„.PDF“** s tečkou, text píše „PDF“; obrázek zachycuje nezaškrtnutý stav, text neříká, které jsou výchozí.

## Rozpory a otevřené otázky
- Text: „zaškrtávací pole PDF a ISDOC“ vs. screenshot: **„.PDF“** (s tečkou) a **„ISDOC“**.
- Chybí screenshot detailu státu se štítky a informace, zda musí být vybrán alespoň jeden formát, jaké jsou výchozí hodnoty a zda změna vyžaduje potvrzení.
- Není popsáno, zda klik na ✕ ukládá, nebo ruší změny.
- Není uvedeno, kdo přesně může dialog otevřít (jaká admin role).

## Poznámka pro krokovou vizualizaci
- `Detail státu → Sekce Formáty faktur → Klik (otevřít dialog) → Dialog Formáty faktur`.
- `Dialog Formáty faktur → Zaškrtnout .PDF / ISDOC → Klik Hotovo → Uloženo → Detail státu (zobrazí štítky formátů)`.
- `Dialog Formáty faktur → Klik ✕ → Zavřeno`.
- Poznámka: hranu „Detail státu – štítky“ lze nakreslit jen jako textovou (bez screenshotu).

## Tooling potřeba v Atrium
- Reprezentace modalu s checkboxovou multi-volbou (formáty faktur) a potvrzovacím tlačítkem.
- Vazba na detail entity „Stát“ a renderování vybraných hodnot jako štítků (tagů).
- Možnost zobrazit „nevyfocený“ stav (detail státu) jako odvozený stav s poznámkou, že chybí důkaz.
