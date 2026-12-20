# Společnost byla již zaregistrována

- **ID:** `business/registrace/spolecnost-byla-jiz-zaregistrovana`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana
- **Důvěryhodnost:** vysoká — čistý screenshot potvrzuje oranžové hlášení, údaje firmy, tlačítko `Zadat znovu` i odkaz `kontaktujte nás`; drobný rozdíl je jen v barvě/typu tlačítka `Zadat znovu` v textu vs. screenshotu (text barvu neřeší).

## Shrnutí
Stav kroku „Dokončení registrace – Základní údaje“, kdy firma podle zadaného IČO existuje, ale už je na portálu zaregistrovaná. Uživatel vidí oranžové upozornění s údaji firmy, může se vrátit na zadání IČO tlačítkem `Zadat znovu`, nebo pokud tvrdí, že na firmu má právo, kliknout na `kontaktujte nás` a spustit proces kontaktování podpory (vznikne Admin tiket „Převzetí zaregistrované firmy“).

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu dokončení registrace** (`frantisek.navak` v hlavičce).
- Nemůže pokračovat v registraci, protože firma je již registrovaná; může jen zadat jiné IČO nebo kontaktovat podporu.
- **Podpora/Admin** přebírá tiket vzniklý z odkazu `kontaktujte nás` (viz navazující stránka).

## Obrazovky a stavy
### Stav „Společnost je již registrována“ (business-004-clean.png)
- **Hlavička:** logo ActiJobs vlevo, vpravo blok burger + uživatel `frantisek.navak`.
- **Karta:** `Dokončení registrace` / `Základní údaje`.
- **Levý instrukční panel** (světle šedá karta, 3 teal odrážky): „Zadejte v jaké zemi Vaše společnost podniká a má sídlo“, „Zadejte IČO Vaší společnosti a my Vám automaticky vyplníme údaje společnosti“, „Potvrďte správnost údajů a pokračujte v dokončení registrace na druhý krok, kde vyplníte nastavení společnosti.“
- **Pravý sloupec:**
  - **Oranžové upozornění** (světle oranžový pruh v horní části karty): oranžová ikona křížku v kroužku + text `Společnost je již registrována` (oranžově).
  - **Karta firmy** (bílá, šedý rámeček): tučně `Google Czech Republic s.r.o.`; `Stroupežnického 3191/17`; `150 00 Praha 5 - Smíchov`; `IČO: 27604977`; `DIČ: CZ27604977`.
  - Text `Není to vaše společnost ? Zadejte IČO znovu` (tučně).
  - Teal tlačítko `Zadat znovu` (plná šířka).
  - Vodorovná oddělovací linka.
  - Blok `Jedná se o Vaší společnost ?` (tučně):
    1. `1) Zkontrolujte jestli, už někdo ve Vaší společnosti nevytvořil účet`
    2. `2) Pokud nikdo z Vaší společnosti nevytvořil účet kontaktujte nás a společně to vyřešíme` — kde `kontaktujte nás` je teal odkaz.
- **Patička:** Podmínky užívání, Obchodní podmínky, Provozovatel; Copyright © 2015 ActiUnit s.r.o.; logo ActiUnit.

### Navazující stav – proces kontaktování podpory (samostatná stránka)
- Klik na `kontaktujte nás` otevře formulář „Kontaktujte nás“ (viz `spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory`) → po odeslání stav s číslem tiketu.

## Uživatelský průběh (kroky)
1. Uživatel v kroku Základní údaje zadá stát + IČO a klikne `Pokračovat` → systém ověří IČO v rejstříku.
2. Firma je nalezena, ale již je na portálu zaregistrovaná → zobrazí se oranžové hlášení `Společnost je již registrována` s údaji firmy.
3. **Větev „není to moje společnost“:** klik `Zadat znovu` → návrat na zadání státu a IČO (zadání jiného IČO).
4. **Větev „jedná se o moji společnost“:** uživatel zkontroluje, zda někdo ve firmě účet již nevytvořil; pokud ne, klikne na odkaz `kontaktujte nás` → otevře se formulář `Kontaktujte nás` (modal) → vyplní telefon → `Vytvořit` → vznikne tiket (v Adminu typ „Převzetí zaregistrované firmy“) a zobrazí se potvrzení s číslem tiketu.
5. Uživatel nemůže pokračovat na další krok registrace, dokud se spor nevyřeší přes podporu.

## Formuláře, pole a tabulky
- Žádná editovatelná pole na této obrazovce (jen read-only karta firmy a akce).
- **Akce:** `Zadat znovu` (teal tlačítko), `kontaktujte nás` (teal inline odkaz).
- **Karta firmy:** název, ulice + číslo, PSČ + město, `IČO`, `DIČ`.

## Pravidla a validace
- Stav nastane, když je firma v rejstříku nalezena a je platná, ale už existuje registrovaný účet/firma na portálu.
- Pokračovat v registraci nelze; jediné cesty jsou jiné IČO (`Zadat znovu`) nebo kontakt podpory (`kontaktujte nás`).
- Z podnětu vzniká v Adminu tiket typu `Převzetí zaregistrované firmy` (uvedeno na navazující stránce).
- Ověření práva na firmu probíhá přes podporu, ne automaticky.

## Navigace a vazby
- Předchozí krok: `business/registrace/vyplneni-statu-a-ica` (zadání státu a IČO).
- `Zadat znovu` → zpět na zadání IČO (krok Základní údaje).
- `kontaktujte nás` → `business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory` (modal Kontaktujte nás → odesláno).
- Související stavy: `business/registrace/spolecnost-byla-nalezena`, `spolecnost-nebyla-nalezena`.
- Admin aplikace: tiket `Převzetí zaregistrované firmy`.

## Data a entity
- **Firma / subjekt z rejstříku:** `Google Czech Republic s.r.o.`, adresa `Stroupežnického 3191/17, 150 00 Praha 5 - Smíchov`, `IČO: 27604977`, `DIČ: CZ27604977`.
- **Registrace firmy (existující):** příznak, že firma již má na portálu účet.
- **Tiket podpory** (vzniká odkazem `kontaktujte nás`, v Adminu jako `Převzetí zaregistrované firmy`).

## Obrázky (co na nich skutečně je)
- **1. Společnost byla již zaregistrována** — `local`: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-004-clean.png`, URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-004-clean.png
  - Zobrazuje přesně popsaný stav: hlavička s `frantisek.navak`, karta `Dokončení registrace / Základní údaje`, levý instrukční panel, oranžový pruh `Společnost je již registrována` s ikonou křížku, kartu `Google Czech Republic s.r.o.` s adresou, IČO a DIČ, text `Není to vaše společnost ? Zadejte IČO znovu`, teal tlačítko `Zadat znovu`, linku, blok `Jedná se o Vaší společnost ?` se dvěma body a teal odkazem `kontaktujte nás`, patičku.
  - **Potvrzuje text** (oranžové hlášení, údaje firmy, odkaz kontaktujte nás, tlačítko Zadat znovu).
  - Drobnost: text píše „odkaz kontaktujte nás“ (screenshot: teal odkaz uprostřed věty „…nevytvořil účet kontaktujte nás a společně…“), text nezmiňuje, že tlačítko `Zadat znovu` je plné teal (ve stavu „Společnost byla nalezena“ je outline).

## Rozpory a otevřené otázky
- Není popsán přesný mechanismus ověření vlastnictví firmy (jak podpora rozhodne) ani lhůty — navazující stránka uvádí jen tiket a obecné „do 4 pracovních dnů“ v textu (screenshot to neukazuje).
- Text zmiňuje „Admin tiket Převzetí zaregistrované firmy“ jen na navazující stránce, zde ne.
- Není jasné, zda se stav „již registrována“ váže na existující uživatelský účet, nebo na existující firmu (nebo obojí).
- Chybí informace, zda po vyřešení podporou dostane uživatel přístup k firmě, nebo si musí znovu projít registraci.

## Poznámka pro krokovou vizualizaci
- `Základní údaje (Stát + IČO)` → `Pokračovat` → `Ověření v rejstříku` → hrana `nalezeno, ale již registrována` → `Společnost je již registrována (oranžové hlášení)`.
- Z tohoto uzlu hrana `Zadat znovu` → `Základní údaje`.
- Z tohoto uzlu hrana `kontaktujte nás` → `Modal Kontaktujte nás (telefon)` → `Odesláno – tiket + číslo` → (Admin) `Tiket Převzetí zaregistrované firmy`.
- Blokující stav: z uzlu nelze pokračovat na Smluvní dokumenty.

## Tooling potřeba v Atrium
- Warning-stav karta (oranžový pruh, ikona křížku) s read-only daty firmy a dvěma akcemi (primární tlačítko + inline odkaz).
- Model blokující stavové větve registrace (duplicita firmy) s návratovou smyčkou na zadání IČO.
- Napojení na ticketovací entitu v Adminu (typ tiketu, číslo tiketu) a proces kontaktování podpory.
