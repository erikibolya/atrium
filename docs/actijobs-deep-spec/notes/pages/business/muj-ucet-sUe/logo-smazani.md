# Logo – smazání

- **ID:** `business/muj-ucet-sUe/logo-smazani`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-smazani
- **Důvěryhodnost:** vysoká – text přesně odpovídá třem screenshotům; jediná nejasnost je barva destruktivního tlačítka (text „červené“ vs. světle červená/růžová na screenshotu).

## Shrnutí
Proces odstranění loga z profilu (profil má nahrané logo a to není zablokované). Vstupní bod: detail profilu → Možnosti → Logo → Smazat. Po potvrzení v destruktivním dialogu „Smazat logo“ se logo nevratně smaže, v detailu se zobrazí placeholder pro nahrání loga a potvrdí se hláškou „Logo bylo úspěšně smazáno“.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu** – maže logo svého profilu.
- Akce není dostupná, pokud je logo zablokované a probíhá schvalování nového loga (Stavy a pravidla: „Nové logo čeká na schválení“ → Logo ne).
- **Nepřihlášený** – nedostupné.

## Obrazovky a stavy
### Krok 1 – Volba akce s logem
Dokázáno obrázkem 1 (`DIUimage.png`).
- Modal „Logo“ s X: „Upravit“ (tužka) a „Smazat“ (koš); dole bílé tlačítko „Zpět“.
- Stav: profil má nahrané logo, které není zablokované.

### Krok 2 – Potvrzení smazání
Dokázáno obrázkem 2 (`XIvimage.png`).
- Modal „Smazat logo“ s X: text „Opravdu si přejete smazat logo ?“.
- Dole dvě tlačítka vedle sebe: „Zrušit“ (bílé s obrysem, teal text) a „Smazat“ (světle červená/růžová výplň, bílý text – destruktivní akce).

### Krok 3 – Potvrzení výsledku
Dokázáno obrázkem 3 (`keFimage.png`).
- Modal „Smazat logo“ s X: fajfka v kruhu, text „Logo bylo úspěšně smazáno“.
- Dole teal tlačítko „Ok“. Po zavření detail zobrazí placeholder pro nahrání loga.

## Uživatelský průběh (kroky)
1. Detail profilu s logem → Možnosti → Logo → modal „Logo“ (Upravit / Smazat / Zpět).
2. Klik „Smazat“ → potvrzovací modal „Smazat logo“ s otázkou „Opravdu si přejete smazat logo ?“ a tlačítky „Zrušit“ (bílé) a „Smazat“ (červené – destruktivní).
   - „Zrušit“ (nebo X) → akce se ukončí, logo zůstává.
   - „Smazat“ → logo se nevratně odstraní → modal „Smazat logo“ s hláškou „Logo bylo úspěšně smazáno“ + „Ok“.
3. Klik „Ok“ → modal se zavře → detail profilu zobrazí placeholder pro nahrání loga (dropzóna „+“ s pravidly 5 MB / 300×300 px / jpg, jpeg, png).
4. Větev blokace: pokud je logo zablokované a probíhá schvalování nového loga, smazání není dostupné (viz Stavy a pravidla).

## Formuláře, pole a tabulky
- Modal Logo: Upravit, Smazat, Zpět.
- Potvrzovací modal „Smazat logo“: otázka „Opravdu si přejete smazat logo ?“, tlačítka Zrušit (outline) a Smazat (destruktivní barva).
- Výsledkový modal „Smazat logo“: fajfka, „Logo bylo úspěšně smazáno“, Ok.

## Pravidla a validace
- Smazání loga je nevratné; po smazání se v detailu zobrazí placeholder pro nahrání loga.
- Destruktivní akce vyžaduje potvrzení; tlačítko Smazat je odlišené barvou (červená/růžová).
- Mazání není dostupné, když je logo zablokované a běží schvalování nového loga.
- U zablokovaného loga (bez běžícího schvalování) matice Stavy a pravidla povoluje Logo včetně smazání.

## Navigace a vazby
- Do: detail profilu → Možnosti → Logo → Smazat.
- Z: Zrušit/X → zpět (detail / modal Logo); Smazat → výsledek → Ok → detail s placeholderem; placeholder → Logo – přidání.
- Související: Logo – přidání, Logo – úprava, Logo – úprava zablokovaného, Stavy a pravidla.

## Data a entity
Logo profilu (smazání souboru/náhledu), inzertní profil (stav loga → „bez loga“).

## Obrázky (co na nich skutečně je)
1. **Logo – volba akce** – `.../2026-11/scaled-1680-/DIUimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/DIUimage.png – modal „Logo“: Upravit, Smazat, Zpět. Potvrzuje text.
2. **Smazat logo – potvrzení** – `.../2026-11/scaled-1680-/XIvimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/XIvimage.png – modal „Smazat logo“, „Opravdu si přejete smazat logo ?“, Zrušit + světle červené/růžové tlačítko Smazat. Potvrzuje text.
3. **Smazat logo – hotovo** – `.../2026-11/scaled-1680-/keFimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/keFimage.png – fajfka, „Logo bylo úspěšně smazáno“, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text popisuje tlačítko Smazat jako „červené“; na screenshotu je spíš světle červené/růžové (podobný odstín jako Neaktivní štítek) – kosmetická neshoda.
- Není popsáno, zda se při smazání loga zobrazí ještě nějaká následná ztráta (např. v inzerátech) a zda smazání loga ovlivní příznaky „Zobrazení loga“.
- Není popsán případ, kdy logo nejde smazat (blokace schvalováním) – text pouze odkazuje na Stavy a pravidla; chybí screenshot disabled stavu.
- Není popsáno, zda smazání podléhá schválení (u běžného loga ne, u zablokovaného dle matice ano je povoleno).

## Poznámka pro krokovou vizualizaci
Uzly: `Detail profilu (logo) → Možnosti → Logo → Modal Logo (Upravit/Smazat/Zpět)` → `Smazat → Modal Smazat logo – potvrzení (Opravdu smazat logo?)` → `Zrušit → zpět` / `Smazat (destruktivní) → Modal Smazat logo – výsledek „Logo bylo úspěšně smazáno“ (Ok)` → `Detail profilu bez loga (placeholder + pravidla)` → možný přechod na `Logo – přidání`.

## Tooling potřeba v Atrium
Destruktivní potvrzovací dialog s barevně odlišeným potvrzovacím tlačítkem a výsledkový success modal; stav entity „bez média“ s placeholderem a pravidly uploadu; podmíněná dostupnost mazání podle stavu schvalovacího tiketu.
