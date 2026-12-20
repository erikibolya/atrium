# Možnosti inzerenta

- **ID:** `admin/inzerenti-vap/moznosti-inzerenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/moznosti-inzerenta
- **Důvěryhodnost:** střední – 5 screenshotů pokrývá stavy Ověřený, Neověřený, Nedokončená registrace, Zablokovaný, Smazaný; chybí samostatný screenshot pro „Nepodařilo se ověřit“ (text tvrdí, že nabídka je stejná jako u Neověřeného). Text věrně popisuje i přiznává terminologické a logické nesrovnalosti (Odpovědi „po dokončení registrace“ u Neověřeného, chybějící položka Platební údaje).

## Shrnutí
Menu „Možnosti“ se otevírá tlačítkem ve spodní části detailu inzerenta. Nabídka položek (odkazy na taby detailu) a akcí (změna stavu účtu, impersonace) se mění podle stavu účtu. Nedostupné položky jsou šedé s oranžovou poznámkou, která říká podmínku dostupnosti. Akce „Přihlásit se za firmu“ je impersonace: otevře business stránku s identitou daného účtu v novém tabu.

## Aktéři a oprávnění
- **Přihlášený administrátor** – otevírá menu z detailu inzerenta; může procházet taby, měnit stav účtu (Ověřit / Zablokovat / Odblokovat / Obnovit / Smazat) a přihlásit se za firmu (impersonace).
- **Inzerent** – subjekt akcí (blokace, smazání, ověření, obnovení); při impersonaci admin jedná s jeho identitou v business aplikaci.
- **Nepřihlášený** – bez přístupu.

## Obrazovky a stavy
Menu je modální dialog „Možnosti“ (bílé, zaoblené rohy, teal kruhové X vpravo nahoře); položky mají vlevo černé ikony (u nedostupných šedé), mezi sekcemi je šedý pruh „Akce“. Bez tlačítka Zpět v patičce.

1. **Ověřený** (obr. 1): dostupné položky Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje. Akce: Přihlásit se za firmu, Zablokovat účet, Smazat účet. Nic není šedé.
2. **Neověřený** (obr. 2; text tvrdí stejná nabídka i pro „Nepodařilo se ověřit“):
   - Nedostupné (šedé + oranžová poznámka): Členství („Možné až po ověření identity“), ActiBony („Možné až po ověření identity“), Nabídky („Možné až po ověření identity“), Odpovědi („Možné až po dokončení registrace“).
   - Dostupné: Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje.
   - Akce: Ověřit účet (ikona check), Přihlásit se za firmu, Zablokovat účet, Smazat účet.
3. **Nedokončená registrace** (obr. 3): všech 9 položek (Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje) šedých s oranžovou poznámkou „Možné až po dokončení registrace“. Akce: Přihlásit se za firmu, Zablokovat účet, Smazat účet (bez Ověřit účet).
4. **Zablokovaný** (obr. 4): dostupné Členství, ActiBony, Nabídky, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje. **Položka Odpovědi v menu úplně chybí.** Akce: Odblokovat inzerenta (ikona odemčeného zámku), Přihlásit se za firmu, Smazat účet.
5. **Smazaný** (obr. 5): dostupné stejné položky jako u zablokovaného (Členství, ActiBony, Nabídky, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje; bez Odpovědí). Akce: Obnovit inzerenta (ikona kruhové šipky); Přihlásit se za firmu je šedá s oranžovou poznámkou „Možné po obnovení inzerenta“; **akce Smazat účet zde není**.
6. **Nepodařilo se ověřit** – bez samostatného screenshotu; text uvádí stejnou nabídku jako u Neověřeného (včetně akce Ověřit účet a poznámek).

## Uživatelský průběh (kroky)
1. Admin v detailu inzerenta klikne na tlačítko „⋯ Možnosti“ → otevře se modal „Možnosti“ s nabídkou podle stavu účtu (obr. 1–5).
2. Admin klikne na dostupnou položku menu (např. Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje) → otevře se příslušný tab detailu inzerenta (modal se zavře / přejde na tab – není na screenshotech).
3. Admin klikne na nedostupnou (šedou) položku → nic se nestane (položka je disabled, ukazuje oranžovou poznámku s podmínkou).
4. **Akce podle stavu:**
   - Ověřený: Přihlásit se za firmu → otevře business stránku s identitou dané firmy v novém tabu (impersonace); Zablokovat účet → zablokuje účet (stav Zablokovaný; potvrzení není na screenshotu); Smazat účet → smaže účet (stav Smazaný; potvrzení není na screenshotu).
   - Neověřený / Nepodařilo se ověřit: Ověřit účet → ověří účet (cílový stav Ověřený – logicky); dále Přihlásit se za firmu, Zablokovat účet, Smazat účet.
   - Nedokončená registrace: Přihlásit se za firmu, Zablokovat účet, Smazat účet (bez Ověřit účet).
   - Zablokovaný: Odblokovat inzerenta → odblokuje (cílový stav není doložen); Přihlásit se za firmu; Smazat účet.
   - Smazaný: Obnovit inzerenta → obnoví účet (cílový stav není doložen); Přihlásit se za firmu je nedostupné („Možné po obnovení inzerenta“); bez Smazat účtu.
5. Admin klikne na X → modal se zavře, zpět na detail inzerenta.

## Formuláře, pole a tabulky
- **Menu Možnosti (modal):**
  - Sekce odkazů na taby (9 položek, u zablokovaného/smazaného 8 bez Odpovědí): Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje. Pozn.: **Platební údaje v menu nejsou**, i když jsou součástí detailu.
  - Sekce „Akce“: Přihlásit se za firmu, Ověřit účet (jen Neověřený/Nepodařilo se ověřit), Zablokovat účet, Odblokovat inzerenta (Zablokovaný), Obnovit inzerenta (Smazaný), Smazat účet (všude kromě Smazaného).
  - Stavy položek: dostupná (černý text + černá ikona), nedostupná (šedý text + šedá ikona + oranžová poznámka pod názvem).
  - Zavření: X vpravo nahoře.

## Pravidla a validace
- Položky menu otevírají příslušné taby detailu inzerenta.
- Nedostupné položky jsou šedé a mají oranžovou poznámku s podmínkou dostupnosti.
- Podmínky: „Možné až po ověření identity“ (Členství, ActiBony, Nabídky u Neověřeného/Nepodařilo se ověřit), „Možné až po dokončení registrace“ (Odpovědi u Neověřeného/Nepodařilo se ověřit; všechny položky u Nedokončené registrace), „Možné po obnovení inzerenta“ (Přihlásit se za firmu u Smazaného).
- Sekce Akce obsahuje akce, které mění stav účtu nebo přihlašují administrátora za firmu.
- Přihlásit se za firmu = impersonace: otevře business stránku s identitou daného účtu v novém tabu.
- Matice dostupnosti podle stavu (viz Obrazovky a stavy); u Zablokovaného a Smazaného položka Odpovědi v menu chybí úplně; u Smazaného chybí akce Smazat účet.
- Text přiznává nesrovnalosti: u Neověřeného je u Odpovědí „Možné až po dokončení registrace“, i když registrace již dokončená je; terminologie akcí není sjednocená (Zablokovat účet vs Odblokovat inzerenta vs Obnovit inzerenta); menu neobsahuje Platební údaje.

## Navigace a vazby
- Otevírá se z detailu inzerenta tlačítkem „⋯ Možnosti“ (viz **Detail inzerenta – Stavy**).
- Položky menu → taby detailu: Členství (**Detail inzerenta – Členství**), ActiBony (**Detail inzerenta – ActiBony**), Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje.
- Akce Přihlásit se za firmu → business aplikace (nový tab, identita inzerenta).
- Změny stavu → **Detail inzerenta – Stavy** (Blokovaný, Smazaný, Ověřený…), **Inzerenti – Blokovaní inzerenti**, **Inzerenti – Smazaní inzerenti**.
- Související stránky: **Detail inzerenta – Stavy**, **Inzerenti – Blokovaní inzerenti**, **Inzerenti – Smazaní inzerenti**.

## Data a entity
- **Inzerent / účet:** stav účtu (Ověřený, Neověřený, Nepodařilo se ověřit, Nedokončená registrace, Zablokovaný, Smazaný), identita firmy pro impersonaci.
- **Taby detailu:** Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje (a Platební údaje v detailu, ale bez menu položky).
- **Akce:** Přihlásit se za firmu (impersonace), Ověřit účet, Zablokovat účet, Odblokovat inzerenta, Obnovit inzerenta, Smazat účet.

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Možnosti inzerenta – ověřený** – `inzr-moznosti-overeny.png` – modal Možnosti: 9 dostupných položek (Členství … Fakturační údaje), sekce Akce: Přihlásit se za firmu, Zablokovat účet, Smazat účet. Potvrzuje text.
2. **Možnosti inzerenta – neověřený** – `inzr-moznosti-neovereny.png` – Členství/ActiBony/Nabídky šedé s „Možné až po ověření identity“, Odpovědi šedé s „Možné až po dokončení registrace“; Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje dostupné; Akce: Ověřit účet, Přihlásit se za firmu, Zablokovat účet, Smazat účet. Potvrzuje text.
3. **Možnosti inzerenta – nedokončená registrace** – `inzr-moznosti-nedokoncena.png` – všech 9 položek šedých s „Možné až po dokončení registrace“; Akce: Přihlásit se za firmu, Zablokovat účet, Smazat účet. Potvrzuje text.
4. **Možnosti inzerenta – zablokovaný** – `inzr-moznosti-zablokovany.png` – dostupné Členství, ActiBony, Nabídky, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje (bez Odpovědí); Akce: Odblokovat inzerenta, Přihlásit se za firmu, Smazat účet. Potvrzuje text.
5. **Možnosti inzerenta – smazaný** – `inzr-moznosti-smazany.png` – stejné dostupné položky bez Odpovědí; Akce: Obnovit inzerenta, šedé Přihlásit se za firmu s „Možné po obnovení inzerenta“; bez Smazat účtu. Potvrzuje text.
- Chybí obrázek pro stav „Nepodařilo se ověřit“ (text ho slučuje s Neověřeným).

## Rozpory a otevřené otázky
- **Chybí screenshot pro „Nepodařilo se ověřit“** – tvrzení o shodné nabídce s Neověřeným je jen textové.
- **Odpovědi u Neověřeného:** poznámka „Možné až po dokončení registrace“, i když registrace je již dokončená (text to sám označuje za nesrovnalost); správně by mělo být stejně jako u ostatních „Možné až po ověření identity“.
- **Terminologie akcí:** „Zablokovat účet“ (detail/menu) vs „Odblokovat inzerenta“ vs „Obnovit inzerenta“ vs „Smazat účet“ – míchá účet/inzerent; navíc v detailu je inline tlačítko „Odblokovat“/„Obnovit“ (bez slova inzerenta).
- **Chybějící položka „Platební údaje“** v menu, i když jsou platební údaje součástí detailu.
- **Odblokovat inzerenta vs Zablokovat účet:** u Zablokovaného chybí možnost znovu zablokovat nebo ověřit; u Smazaného chybí Smazat účet.
- **Přihlásit se za firmu je dostupné i u Nedokončené registrace, Neověřeného, Zablokovaného** (šedé jen u Smazaného) – není vysvětleno, zda je impersonace bezpečná u neověřených účtů.
- **Chybí potvrzení a výsledky akcí** (Zablokovat účet, Smazat účet, Odblokovat, Obnovit, Ověřit účet, Přihlásit se za firmu) – nejsou na žádném screenshotu.
- **Chybí chování po kliknutí na dostupnou položku menu** (zda modal zmizí a otevře se tab, nebo jen změní obsah).
- **U Smazaného** je v Akcích jen Obnovit inzerenta + šedé Přihlásit se za firmu; chybí potvrzení, že Smazat účet opravdu není dostupné ani v jiné podobě.

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta – <stav>` → klik `⋯ Možnosti` → `Modal Možnosti` (větev podle `Stav účtu`).
- Větev `Ověřený`: Dostupné taby (Členství, ActiBony, Nabídky, Odpovědi, Uživatelé, Objednávky a faktury, Subjekty, Inzertní profily, Fakturační údaje) → klik → příslušný tab; Akce: `Přihlásit se za firmu` → Business app (nový tab, impersonace), `Zablokovat účet` → stav Blokovaný, `Smazat účet` → stav Smazaný.
- Větev `Neověřený / Nepodařilo se ověřit`: šedé Členství/ActiBony/Nabídky s poznámkou „Možné až po ověření identity“; šedé Odpovědi „Možné až po dokončení registrace“; dostupné Uživatelé/Objednávky a faktury/Subjekty/Inzertní profily/Fakturační údaje; Akce `Ověřit účet` → stav Ověřený, + Přihlásit se za firmu, Zablokovat účet, Smazat účet.
- Větev `Nedokončená registrace`: všech 9 položek šedých „Možné až po dokončení registrace“; Akce Přihlásit se za firmu, Zablokovat účet, Smazat účet.
- Větev `Zablokovaný`: dostupné bez Odpovědí; Akce `Odblokovat inzerenta` → odblokováno, Přihlásit se za firmu, Smazat účet.
- Větev `Smazaný`: dostupné bez Odpovědí; Akce `Obnovit inzerenta` → obnoveno; šedé Přihlásit se za firmu „Možné po obnovení inzerenta“; bez Smazat účet.
- Zavření X → zpět `Detail inzerenta – <stav>`.

## Tooling potřeba v Atrium
- Akční modal-menu řízené stavem entity (matice stav × dostupné položky/akce), položky s ikonou, disabled stav + oranžová poznámka podmínky, sekce „Akce“.
- Model impersonace (Přihlásit se za firmu) jako akce otevírající externí business aplikaci v novém tabu.
- Vazby na taby detailu a stavové akce (Ověřit, Zablokovat, Odblokovat, Obnovit, Smazat) včetně evidence terminologických rozdílů a chybějících potvrzení.
