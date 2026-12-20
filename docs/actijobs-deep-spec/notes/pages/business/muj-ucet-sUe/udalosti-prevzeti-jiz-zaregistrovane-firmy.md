# Události – Převzetí již zaregistrované firmy

- **ID:** `business/muj-ucet-sUe/udalosti-prevzeti-jiz-zaregistrovane-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-prevzeti-jiz-zaregistrovane-firmy
- **Důvěryhodnost:** vysoká – tři screenshoty detailu odpovídají textu (Schváleno / Vyřizuje se / Zamítnuto); drobnosti: text slibuje „datum vyřízení“ (na screenshotu není), pole „ověření inzerenta“ z textu není na obrazovce vidět jako samostatné pole.

## Shrnutí
Detail události `Převzetí již zaregistrované firmy`, která vzniká, když si uživatel nárokuje firmu, jež je už v systému zaregistrovaná. Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), e-mail, telefon, firmu k převzetí (název, adresa, IČO, DIČ) a tlačítko `Chat`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business) – hlavička `frantisek.novak`, zvonek s badge `26`, breadcrumb `ActiJobs – Účet – Události – Detail události`.
- Událost vzniká při nárokování již existující firmy uživatelem; řeší ji interní řešitel (`Převzal: Lukáš Mára`).
- Uživatel vidí výsledek a může komunikovat přes `Chat`.

## Obrazovky a stavy
1. **Schváleno** (obr. 1 `udalosti-prevzeti-schvaleno.png`).
   - Karta „Převzetí již zaregistrované firmy“, vpravo nahoře malé tlačítko s bublinou (Chat).
   - Oznámení (teal tečka): „Firmu jsme přidali k Vašemu účtu. Nyní můžete pokračovat v registraci.“
   - Metadata: `Číslo události` `#0000006`, `Stav` zelený štítek `Schváleno` + šedý `Vyřízeno`, `Převzal` `Lukáš Mára`; `Email` `frantisek.omacka@amrest.cz`, `Telefon` `+420 752 569 852`.
   - Sekce `Firma k převzetí`: `Google Czech Republic s.r.o.`, `Platnéřská 191/6`, `110 00 Praha 1 - Staré město`, `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604977`.
   - Dole široké bílé tlačítko `Chat`.
2. **Vyřizuje se** (obr. 2 `udalosti-prevzeti-vyrizuje.png`).
   - Oznámení (šedá tečka): „Požadavek na převzetí již zaregistrované firmy byl přijat. V nejbližší možné době ho budeme řešit.“
   - `Stav`: modrý štítek `Vyřizuje se`.
   - Ostatní shodné.
3. **Zamítnuto** (obr. 3 `udalosti-prevzeti-zamitnuto.png`).
   - Oznámení (červená tečka): „Firmu není možné přidat k Vašemu účtu“; pod tím šedě „Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“.
   - `Stav`: červený štítek `Zamítnuto` + šedý `Vyřízeno`.
   - Ostatní shodné (bez samostatné sekce důvodu – důvod je v oznámení).

## Uživatelský průběh (kroky)
1. Uživatel se pokusí převzít/nárokovat firmu, která je již v systému zaregistrovaná → vznikne událost `Převzetí již zaregistrované firmy` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení „Požadavek na převzetí již zaregistrované firmy byl přijat…“, údaje o firmě k převzetí a kontakt; uživatel může kliknout `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Firmu jsme přidali k Vašemu účtu. Nyní můžete pokračovat v registraci.“ → uživatel pokračuje v registraci (související obrazovka mimo stránku).
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Firmu není možné přidat k Vašemu účtu“ + „Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“.
4. `Chat` dostupný ve všech stavech.

## Formuláře, pole a tabulky
- Detailní karta události. Metadata řádky s ikonami:
  - `Číslo události` (`#0000006`), `Stav` (štítky), `Převzal` (`Lukáš Mára`), `Email` (`frantisek.omacka@amrest.cz`), `Telefon` (`+420 752 569 852`).
- Sekce `Firma k převzetí`: název (`Google Czech Republic s.r.o.`), ulice (`Platnéřská 191/6`), město/PSČ (`110 00 Praha 1 - Staré město`), stát (`Česká Republika`), `IČO: 27604977`, `DIČ: CZ27604977`.
- Akce: `Chat` (v hlavičce i dole).

## Pravidla a validace
- Událost vzniká, když si uživatel nárokuje firmu, která už je v systému zaregistrovaná.
- Schválení = firma přidána k účtu, uživatel může pokračovat v registraci.
- Zamítnutí = firmu nelze přidat k účtu („Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“).
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Text zmiňuje v detailu „datum vyřízení a řešitel“ – na screenshotu je jen `Převzal`, datum vyřízení chybí.

## Navigace a vazby
- Breadcrumb: `ActiJobs – Účet – Události – Detail události`.
- Odkazy: `Události – Výpis`, `Události – přehled`, `Chat`.
- Schválený stav odkazuje na pokračování v registraci (mimo rozsah stránky).

## Data a entity
- Událost `Převzetí již zaregistrované firmy` (číslo `#0000006`, stav, řešitel).
- Kontakt uživatele: e-mail `frantisek.omacka@amrest.cz`, telefon `+420 752 569 852`.
- Firma k převzetí (`Google Czech Republic s.r.o.`, adresa, `IČO: 27604977`, `DIČ: CZ27604977`).

## Obrázky (co na nich skutečně je)
1. **Událost Převzetí firmy - Schváleno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-prevzeti-schvaleno.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-prevzeti-schvaleno.png – štítky `Schváleno` + `Vyřízeno`, oznámení „Firmu jsme přidali k Vašemu účtu. Nyní můžete pokračovat v registraci.“, firma Google Czech Republic s.r.o., e-mail/telefon, Chat. Potvrzuje text; chybí datum vyřízení.
2. **Událost Převzetí firmy - Vyřizuje se** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-prevzeti-vyrizuje.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-prevzeti-vyrizuje.png – štítek `Vyřizuje se`, oznámení „Požadavek na převzetí již zaregistrované firmy byl přijat. V nejbližší možné době ho budeme řešit.“, stejné údaje, Chat. Potvrzuje text.
3. **Událost Převzetí firmy - Zamítnuto** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/udalosti-prevzeti-zamitnuto.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/udalosti-prevzeti-zamitnuto.png – štítky `Zamítnuto` + `Vyřízeno`, oznámení „Firmu není možné přidat k Vašemu účtu“ / „Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“, stejné údaje, Chat. Potvrzuje text.

## Rozpory a otevřené otázky
- Text uvádí, že detail zobrazuje „datum vyřízení a řešitel“ u Schváleno – screenshot datum vyřízení nemá.
- Text uvádí „ověření inzerenta“ v seznamu polí – na screenshotu není jako samostatné pole (nejspíš jde o e-mail/telefon).
- Mockup: firma k převzetí `Google Czech Republic s.r.o.` má stejnou adresu/IČO/DIČ jako Amrest v jiných událostech (Platnéřská 191/6, IČO 27604977) – mockup data.
- Není popsáno, jaké podmínky vedou ke Schválení vs Zamítnutí převzetí (jen důvod zamítnutí „má ověřenou identitu a majitele“).
- Chybí vazba na obrazovku registrace, kam se po schválení pokračuje (mimo stránku).

## Poznámka pro krokovou vizualizaci
- Uzel `Registrace / nárokování firmy` → podmínka `Firma již zaregistrována` → `Událost Převzetí již zaregistrované firmy – Vyřizuje se`.
- Z detailu hrana `Chat` → `Chat`.
- Hrana `Vyřízení řešitelem` → `Schválit` → `Detail – Schváleno + Vyřízeno` → `Pokračovat v registraci`; `Zamítnout` → `Detail – Zamítnuto + Vyřízeno (Firma má ověřenou identitu a majitele)`.
- Návrat na `Události – Výpis`.

## Tooling potřeba v Atrium
- Stejná šablona detailu události jako ostatní typy (oznámení, metadata, sekce firmy k převzetí, Chat), stavové štítky, vazba na registrační tok; entita firma s adresou/IČO/DIČ.
