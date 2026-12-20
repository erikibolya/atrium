# Uchazeči – Detail – Odpovědi

- **ID:** `admin/uchazeci/uchazeci-detail-odpovedi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-odpovedi
- **Důvěryhodnost:** vysoká – plný screenshot (`uchazeci-odpovedi-full.png`) potvrzuje text, layout i stavy; chování ostatních stavových záložek je odkázáno na dokument Historie odpovědí (mimo tento dossier).

## Shrnutí
První tab detailu uchazeče v administraci (**Odpovědi**) zobrazuje odpovědi uchazeče na inzeráty práce, rozdělené do stavových chipů (Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem). Oproti uživatelské Historii odpovědí v Můj účet zde administrátor jen pasivně vidí stav odpovědi – nemá akci „Jak to dopadlo?“ ani okno Stav nabídky a nemůže stav měnit.

## Aktéři a oprávnění
- Přihlášený admin (Admin → Uchazeči → Detail → tab Odpovědi).
- Vidí kontakt na uchazeče, počty odpovědí ve stavech a karty odpovědí; může pouze přepínat stavy/taby, měnit stav odpovědi nesmí (žádná akce „Jak to dopadlo?“, žádné okno Stav nabídky).

## Obrazovky a stavy
**Admin shell:** stejný jako u výpisu – topbar „Logo napis“ / Oznámení / Odhlášení, levé menu s aktivní položkou **Uchazeči** (teal pruh), dole Uživatelé.

**Hlavička detailu (obr. 1):**
- Breadcrumb `Výpis - Detail` (Výpis teal odkaz, Detail šedý).
- Bílá karta: titulek **Lenka Malá** (tučný černý).
- Řádky kontaktu s ikonou: Telefon `+420 789 456 123` + teal ikona kopírování; Email `lenka.mala@seznam.cz` + teal ikona kopírování.
- Taby (pilulková/outline tlačítka s ikonami): **Odpovědi** (aktivní – teal orámování a teal text), **Uložené nabídky**, **ActiAgenti**.

**Obsah tabu Odpovědi:**
- Řada stavových chipů (outline tlačítka s ikonou): **Nezpracováno (2)** – aktivní teal rámeček; **Užší výběr (48)** – hvězda; **Nevybrán (48)** – křížek; **Odmítl jsem (0)** – čtvereček s mínusem; **Nastoupil jsem (3)** – čapka/ikonka.
- Stav **Nezpracováno**: oranžová tečka + tučně `Čeká na zpracování`, pod tím šedá hláška `Personalista společnosti se k vaší odpovědi jistě brzy dostane`; odděleno přerušovanou linkou.
- Karty odpovědí (řádky oddělené linkou, bez obalu): titulek pozice teal tučně (`Asistentka Ředitelky`), řádky s ikonami (pin lokace, budova firmy, bankovka mzdy) a vpravo šedý pilulkový štítek s relativním datem (`Dnes`, `Včera`):
  - `Asistentka Ředitelky` — `Veleslavínova 8, Praha`; `Motoran s.r.o.`; `35 000 - 45 000 Kč / měsíc`; štítek `Dnes`.
  - `Řidič nákladního vozu` — `Praha`; ikona cestování `Vyžaduje cestování: Německo, Belgie, Holandsko`; `Motoran s.r.o.`; `35 000 - 45 000 Kč / měsíc`; štítek `Včera`.
  - Třetí karta na screenshotu jen částečně viditelná: `Řidič nákladního vozu` — `Praha` (dole odříznuto).
- Karty v ostatních stavech (Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem) se dle textu chovají stejně jako v dokumentu Historie odpovědí a nejsou samostatně vyobrazené.

## Uživatelský průběh (kroky)
1. Admin ve výpisu uchazečů klikne na jméno uchazeče → otevře se Detail uchazeče, výchozí tab **Odpovědi** (obr. 1), breadcrumb `Výpis - Detail`.
2. Admin vidí hlavní kartu s kontaktem a taby; může kliknout na ikonu kopírovat u telefonu/e-mailu → zkopíruje hodnotu (předpoklad z ikony).
3. Klik na stavový chip (např. **Nezpracováno (2)**) → zobrazí odpovědi v daném stavu; u Nezpracováno je hlavička `Čeká na zpracování` + hláška personalisty.
4. Klik na jiný chip (**Užší výběr (48)**, **Nevybrán (48)**, **Odmítl jsem (0)**, **Nastoupil jsem (3)**) → zobrazí karty odpovědí v daném stavu (stejné chování jako Historie odpovědí, bez administrátorské akce).
5. Přepnutí tabu **Uložené nabídky** → seznam uložených nabídek; **ActiAgenti** → uložená hledání.
6. Klik na `Výpis` v breadcrumbu → návrat na výpis uchazečů.
7. Admin nemůže stav odpovědi měnit – chybí akce „Jak to dopadlo?“ i okno Stav nabídky (rozdíl proti Můj účet → Historie odpovědí).

## Formuláře, pole a tabulky
- **Breadcrumb:** `Výpis - Detail`.
- **Karta uchazeče:** jméno (`Lenka Malá`), Telefon (`+420 789 456 123`, ikona telefonu, ikona kopírování), Email (`lenka.mala@seznam.cz`, ikona @, ikona kopírování).
- **Taby:** `Odpovědi`, `Uložené nabídky`, `ActiAgenti`.
- **Stavové chips (label + počet):** `Nezpracováno (2)`, `Užší výběr (48)`, `Nevybrán (48)`, `Odmítl jsem (0)`, `Nastoupil jsem (3)`.
- **Hlavička stavu Nezpracováno:** `Čeká na zpracování` + `Personalista společnosti se k vaší odpovědi jistě brzy dostane`.
- **Karta odpovědi:** název pozice; místo (pin); případně řádek `Vyžaduje cestování: …`; firma (budova); mzda `35 000 - 45 000 Kč / měsíc` (bankovka); relativní datum vpravo (`Dnes`, `Včera`).

## Pravidla a validace
- Administrace je jen pro čtení odpovědí: **žádná akce „Jak to dopadlo?“**, **žádné okno Stav nabídky**, admin nemůže měnit stav odpovědi.
- Stavy odpovědi jsou fixní množina: Nezpracováno, Užší výběr, Nevybrán, Odmítl jsem, Nastoupil jsem, s počty v závorce.
- Pro stav Nezpracováno platí zobrazení hlášky „Čeká na zpracování“ (čeká na personalistu).
- Karty v ostatních stavech se chovají shodně s dokumentem `Historie odpovědí` (Můj účet); tato administrační verze nepřidává akce.
- Datum u karet relativně (`Dnes`, `Včera`), starší data pravděpodobně absolutní (viz dokument Historie odpovědí).

## Navigace a vazby
- Vstup: `Uchazeči – Výpis` klikem na jméno uchazeče.
- Breadcrumb `Výpis` → `Uchazeči – Výpis`.
- Taby: `Uchazeči – Detail – Uložené nabídky`, `Uchazeči – Detail – ActiAgenti`.
- Související dokument: `Historie odpovědí` (Můj účet) – uživatelská verze se stavem náboru a akcí „Jak to dopadlo?“, která v adminu chybí.
- Levé menu: Dashboard, Tikety, Inzerenti, Uchazeči (aktivní), Inzerce, Účetnictví, Promo kódy, Nastavení, Uživatelé.

## Data a entity
- **Uchazeč:** jméno, telefon, e-mail.
- **Odpověď uchazeče na inzerát:** název pozice, místo, požadavek cestování, firma, mzda, datum odpovědi, stav odpovědi (Nezpracováno / Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem), případně příznak čekání na personalistu.
- **Inzerát/firma:** Motoran s.r.o., pozice Asistentka Ředitelky, Řidič nákladního vozu.

## Obrázky (co na nich skutečně je)
1. **Detail uchazeče – Odpovědi** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/uchazeci-odpovedi-full.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-odpovedi-full.png – admin detail Lenka Malá, kontakt s ikonou kopírování, 3 taby (aktivní Odpovědi), 5 stavových chipů s počty, hlavička „Čeká na zpracování“ + hláška personalisty, karty Asistentka Ředitelky (Dnes) a Řidič nákladního vozu (Včera), třetí karta částečně. Potvrzuje text; navíc ukazuje breadcrumb, přesné ikony, relativní štítky a částečnou třetí kartu (text uvádí jen 2 karty).

## Rozpory a otevřené otázky
- Text uvádí jen dvě karty odpovědí; screenshot má navíc třetí částečně viditelnou kartu `Řidič nákladního vozu — Praha` (pravděpodobně stejná jako v Uložených nabídkách).
- Chybí screenshoty stavů Užší výběr / Nevybrán / Odmítl jsem / Nastoupil jsem a prázdného stavu (0 odpovědí, např. Odmítl jsem (0) je aktuálně aktivní jen jako chip).
- Není vyobrazena akce ikony kopírování (potvrzení/toast) ani chování při kliknutí na kartu odpovědi (zda je klikací).
- Dossier zmiňuje „Rozdíl proti Historii odpovědí“ s odkazem na dokument, který v batchi není – přesné uživatelské chování je mimo rozsah.

## Poznámka pro kroková vizualizace
- `Uchazeči – Výpis` → klik na jméno → `Detail uchazeče (tab Odpovědi)`.
- `Detail uchazeče – Odpovědi` → klik chip `Nezpracováno (2)` → `Seznam odpovědí – Nezpracováno` (hlavička Čeká na zpracování + hláška + karty).
- `Detail uchazeče – Odpovědi` → klik chip `Užší výběr (48)` / `Nevybrán (48)` / `Odmítl jsem (0)` / `Nastoupil jsem (3)` → `Seznam odpovědí – daný stav` (bez admin akcí).
- `Detail uchazeče` → klik tab `Uložené nabídky` → `Detail – Uložené nabídky`; klik tab `ActiAgenti` → `Detail – ActiAgenti`.
- `Detail uchazeče` → klik `Výpis` v breadcrumbu → `Uchazeči – Výpis`.
- (Rozdíl) `Můj účet – Historie odpovědí` má navíc `Jak to dopadlo?` → `Stav nabídky`; v admin větvi tento uzel NENÍ.

## Tooling potřeba v Atrium
- Sdílená komponenta hlavičky detailu uchazeče s breadcrumbem, kontaktními řádky (ikona kopírování) a taby – znovupoužitelná pro všechny 3 detail stránky.
- Model stavového automatu odpovědi (5 stavů + počty) a karet odpovědí; možnost označit read-only režim adminu vs uživatelský režim s akcí „Jak to dopadlo?“.
- Mock data odpovědí a firem/pozic; relativní formátování data (Dnes/Včera) a absolutní fallback.
- Krokový model s větvením na taby a stavové chipy.
