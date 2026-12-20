# Měny – Smazání měny

- **ID:** `admin/nastaveni-O0t/meny-smazani-meny`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/meny-smazani-meny
- **Důvěryhodnost:** vysoká – tři screenshoty pokrývají chybový stav (měnu nelze smazat), potvrzení i výsledek a text s nimi sedí. Menší nekonzistence: potvrzovací tlačítka **Zrušit**/**Smazat** (u bank **Zpět**/**Smazat**), titulek výsledku „Smazání měny“ (u bank chybně „Úprava banky“).

## Shrnutí
**Smazání měny** se otevírá křížkem **✕** u měny v seznamu měn (**Měny – Výpis**). Pokud měnu využívají některé státy, zobrazí se chybový modál **„Měnu nelze smazat, protože ji využívají některé státy“** a měna v seznamu zůstává. Jinak se zobrazí potvrzení „Opravdu si přejete smazat tuto měnu?“ s tlačítky **Zrušit** / **Smazat** (červené) a po potvrzení výsledek **„Tato měna byla smazána“**.

## Aktéři a oprávnění
- **Admin** v administraci → Nastavení → Měny. Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři do administrace nevstupují.

## Obrazovky a stavy
Všechny tři screenshoty jsou bílé modaly na šedém overlayi se zaoblenými rohy, titulkem **„Smazání měny“** vlevo a teal **✕** vpravo nahoře.
1. **Měnu nelze smazat – chybový stav** (obr. 1, `meny-smazani-01b.png`):
   - Titulek **„Smazání měny“** + teal ✕.
   - Tělo: světle růžový kruh s červeným **✕** (křížek), pod ním text **„Měnu nelze smazat, protože ji využívají některé státy“**, pod ním **„Česká koruna“** tučně + **„CZK“** šedě (na stejném řádku).
   - Patička: teal tlačítko **„OK“** (centrované). Měna zůstává v seznamu.
2. **Smazání měny – potvrzení** (obr. 2, `meny-smazani-02.png`):
   - Titulek **„Smazání měny“** + teal ✕.
   - Tělo: centrovaný text **„Opravdu si přejete smazat tuto měnu ?“** (mezera před otazníkem), pod ním **„Česká koruna“** tučně + **„CZK“** šedě.
   - Patička (světle šedá, oddělená): dvě tlačítka – **„Zrušit“** (bílé outline, teal text) a **„Smazat“** (červené/salmon vyplněné, bílý text).
3. **Smazání měny – výsledek** (obr. 3, `meny-smazani-03.png`):
   - Titulek **„Smazání měny“** + teal ✕.
   - Tělo: světle teal kruh s teal fajfkou ✓, text **„Tato měna byla smazána“**, pod ním **„Česká koruna“** tučně + **„CZK“** šedě.
   - Patička: teal tlačítko **„OK“** (centrované).

## Uživatelský průběh (kroky)
1. Admin v **Měny – Výpis** klikne na červený křížek **✕** u měny (Česká koruna CZK) → systém nejprve ověří, zda měnu využívají nějaké státy.
2. **Větev A – měna je využívána státy:** zobrazí se chybový modál „Měnu nelze smazat, protože ji využívají některé státy“ + Česká koruna CZK + **OK**; po kliknutí OK se modál zavře a měna zůstává v seznamu.
3. **Větev B – měna není využívána:** zobrazí se potvrzení „Opravdu si přejete smazat tuto měnu?“ + Česká koruna CZK + **Zrušit** / **Smazat**.
   - Klik **Zrušit** (nebo **✕**) → zavření bez smazání.
   - Klik **Smazat** → systém měnu smaže → zobrazí výsledek „Tato měna byla smazána“ + Česká koruna CZK → klik **OK** → návrat do výpisu měn bez měny (odvozeno; screenshot výpisu po smazání chybí).
4. Klik **✕** v hlavičce → zavření modalu.

## Formuláře, pole a tabulky
- Žádný formulář; chybový, potvrzovací a výsledkový modál.
- Zobrazení měny: **Česká koruna** (tučně) + **CZK** (šedě).
- Tlačítka:
  - Chyba: **OK**.
  - Potvrzení: **Zrušit**, **Smazat** (červené).
  - Výsledek: **OK**.
- Zavírací **✕** v hlavičce.

## Pravidla a validace
- Měnu **nelze smazat, pokud ji využívají některé státy** – zobrazí se chyba „Měnu nelze smazat, protože ji využívají některé státy“ a měna zůstává v seznamu.
- Smazání nevyužívané měny vyžaduje potvrzení (destruktivní akce s červeným tlačítkem).
- Po smazání hláška „Tato měna byla smazána“.
- Není uvedeno, jaké další vazby brání smazání (např. měnové kurzy), ani oprávnění.

## Navigace a vazby
- Vstup: **Měny – Výpis** → křížek **✕** u měny.
- Související stránky: **Měny – Výpis**, **Měny – Přidání měny**.
- Po **OK** (chyba/výsledek) návrat do výpisu měn (odvozeno).

## Data a entity
- **Měna** – název (Česká koruna), kód (CZK).
- **Stát** – vazba „měnu využívají některé státy“ (blokuje smazání).
- **Chybový/výsledkový modál** – ikona křížku (chyba) vs. fajfky (úspěch).

## Obrázky (co na nich skutečně je)
1. **Měnu nelze smazat** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/meny-smazani-01b.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/meny-smazani-01b.png
   - Modál „Smazání měny“ s teal ✕, světle růžový kruh s červeným křížkem, text „Měnu nelze smazat, protože ji využívají některé státy“, „Česká koruna CZK“, dole teal „OK“. Potvrzuje text (chyba „Měnu nelze smazat…“, měna zůstává).
2. **Smazání měny – potvrzení** – `.../2026-11/meny-smazani-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/meny-smazani-02.png
   - Modál „Smazání měny“, „Opravdu si přejete smazat tuto měnu?“, „Česká koruna CZK“, tlačítka „Zrušit“ (outline) a „Smazat“ (červené). Potvrzuje text.
3. **Smazání měny – výsledek** – `.../2026-11/meny-smazani-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/meny-smazani-03.png
   - Modál „Smazání měny“, světle teal kruh s fajfkou, text „Tato měna byla smazána“, „Česká koruna CZK“, dole teal „OK“. Potvrzuje text.
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/meny-smazani-meny-contact.jpg`.

## Rozpory a otevřené otázky
- Není vysvětleno, **kdy** se zobrazí chybový modál místo potvrzovacího – na prvních dvou screenshotech je stejná měna (Česká koruna CZK) jednou ne-smazatelná (obr. 1) a podruhé v potvrzovacím dialogu (obr. 2). Jde o dva různé scénáře (státy ji používají / nepoužívají), ale není řečeno, zda se využití kontroluje před potvrzením, nebo až po něm.
- Tlačítka potvrzení jsou **Zrušit / Smazat** (měny) vs. **Zpět / Smazat** (banky) – nejednotné pojmenování.
- Chybí chování po **OK** u chyby (jen zavření) a screenshot výpisu po smazání.
- Není popsáno, zda blokaci smazání způsobují jen státy (v textu ano), nebo i měnové kurzy.

## Poznámka pro krokovou vizualizaci
- `Měny – Výpis → Klik ✕ u měny Česká koruna CZK`.
- Větev chyba: `Měny používá stát → Chybový modál „Měnu nelze smazat, protože ji využívají některé státy“ → Klik OK → Výpis (měna zůstává)`.
- Větev smazání: `Měna nevyužívaná → Potvrzení „Opravdu si přejete smazat tuto měnu?“ → Klik Zrušit → Zavřeno` / `Klik Smazat → Výsledek „Tato měna byla smazána“ → Klik OK → Výpis (bez měny)`.
- `Klik ✕ v hlavičce → Zavřeno`.

## Tooling potřeba v Atrium
- Stavový automat modalu: chybový stav (ikona křížku) / potvrzení (červené tlačítko) / úspěch (fajfka).
- Validační pravidlo „měna využívaná státem nelze smazat“ navázané na vazbu Měna–Stát.
- Vzor pro zobrazení názvu entity + kódu vedle sebe (tučně + šedě).
