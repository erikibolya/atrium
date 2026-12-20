# Tikety – Inzerent

- **ID:** `admin/tikety-r16/tikety-inzerent`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-inzerent
- **Důvěryhodnost:** vysoká – text sedí na jediný screenshot detailu inzerenta (Amrest a.s.); drobné rozdíly (placeholder e-mailu, počet nabídek) jsou jen ilustrativní.

## Shrnutí
Detail inzerenta (firmy) v Admin portálu, otevíraný z tiketu přes odkaz na inzerenta. Zobrazuje základní údaje o firmě a stav účtu, kontaktní, fakturační a platební údaje a dole akce Historie a Možnosti. Slouží jako referenční karta firmy při posuzování tiketů.

## Aktéři a oprávnění
- **Interní uživatel Admin portálu (řešitel)** – čte detail, přidává/odebírá bankovní účty, otvírá detail fakturačních údajů, otevírá Historii a Možnosti.
- **Otevření z tiketu** – odkazem na inzerenta v detailu tiketu (typicky Ověření identity firmy, Převzetí firmy, Schválení fakturačních údajů, Schválení loga/názvu).
- Firmy/uchazeči tuto obrazovku nevidí (jde o Admin portál).

## Obrazovky a stavy
### Detail inzerenta (obr. 1)
- Layout Admin portálu: bílý topbar s „Logo napis“ vlevo, „Oznámení“ a „Odhlášení“ vpravo; levé menu (bílé) s položkami Dashboard, Tikety, **Firmy** (aktivní, tyrkysový blok s bílým textem), Inzerce, Promo kódy, Editace položek, Nastavení.
- Drobečková navigace nad kartou: `Firmy · Detail inzerenta` (Firmy tyrkysově).
- Bílá karta firmy:
  - Hlavička: **Amrest a.s.**
  - **Základní údaje** (řádky s ikonami): Typ firmy „Ziskový subjekt“; Stát „Česká Republika“; Datum registrace „17.01.2022“; Stav účtu – zelený/tyrkysový štítek s check ikonou „Ověřený“; Nabídky „36x“; Členství „PREMIUM »“; ActiBony „25 600 AB »“.
  - **Kontaktní údaje** (šedý pruh s ikonou): Kontaktní osoba „František Novák“; Email „frantisek.novak@seznam.cz“ (tyrkysový odkaz); Telefon „-“.
  - **Fakturační údaje** (šedý pruh, vpravo tyrkysové tlačítko „»“): Název „Amrest a.s.“; adresa „Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika“; IČO: 27604977; DIČ: CZ27604977. Tlačítko vpravo otevírá detail fakturačních údajů.
  - **Platební údaje** (šedý pruh, vpravo tyrkysové tlačítko „+“): seznam bankovních účtů – každý blok má Název účtu („Amrest a.s.“ / „Amrest“), Číslo účtu (2900480379/2010), SWIFT (TATBCZPPXXX), IBAN (CZ1820100000002900480379), vpravo dole červená ikona koše (odebrání účtu).
  - Patička karty: dvě velká bílá tlačítka s tyrkysovým textem/ikonou – **Historie** (ikona hodin/Historie) a **Možnosti** (ikona „…“).

## Uživatelský průběh (kroky)
1. V detailu tiketu klikne uživatel na odkaz inzerenta (např. „Amrest a.s.“) → otevře se `Firmy · Detail inzerenta` pro danou firmu.
2. Prohlédne základní údaje (typ, stát, datum registrace, stav účtu Ověřený, počet nabídek, členství, ActiBony).
3. Klikne na tyrkysové „»“ v řádku Fakturační údaje → otevře se detail fakturačních údajů.
4. Klikne na tyrkysové „+“ v řádku Platební údaje → přidá nový bankovní účet (formulář není na screenshotu); kliknutím na červený koš účet odebere.
5. Dole klikne na **Historie** → otevře se historie (obsah není na této stránce popsán); nebo **Možnosti** → otevře se nabídka možností (obsah není popsán).

## Formuláře, pole a tabulky
- Detail firmy – read-only řádky viz výše; interaktivní: odkaz na e-mail, tlačítko „»“ (fakturační údaje), tlačítko „+“ (přidat účet), koš (odebrat účet), tlačítka Historie/Možnosti.
- Bankovní účet: Název účtu, Číslo účtu, SWIFT, IBAN.
- Fakturační údaje: Název firmy, adresa, IČO, DIČ.
- Kontakt: kontaktní osoba, e-mail, telefon.
- Chybí popis formuláře pro přidání účtu, detailu fakturačních údajů, Historie a Možností.

## Pravidla a validace
- Základní údaje obsahují stav účtu (např. „Ověřený“), počet nabídek, členství a stav ActiBonů.
- Účty lze přidávat i odebírat.
- Fakturační údaje se needitují přímo zde; tlačítkem vpravo se otevírá jejich detail (odkud se zřejmě schvalují změny – viz Tiket Schválení fakturačních údajů).
- Ostatní validace nejsou uvedeny.

## Navigace a vazby
- Z tiketu (odkaz na inzerenta) → tento Detail inzerenta.
- Z detailu: „»“ → Detail fakturačních údajů; „+“/koš → správa platebních účtů; Historie; Možnosti.
- Související stránka: Tikety – Obecné; odkazy na „Firmy“ v levém menu.
- Z tiketu Ověření identity firmy vede zamítnutí na „Přejít na detail firmy“ (detail firmy v Admin portálu).

## Data a entity
- **Inzerent/Firma**: název, typ firmy (Ziskový subjekt), stát, datum registrace, stav účtu (Ověřený), počet nabídek (36x), členství (PREMIUM), ActiBony (25 600 AB), kontaktní osoba, e-mail, telefon, fakturační údaje (název, adresa, IČO, DIČ), bankovní účty (název účtu, číslo účtu, SWIFT, IBAN).

## Obrázky (co na nich skutečně je)
1. **Detail inzerenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/admin-tikety-inzerent-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-inzerent-v2.png
   - Celá stránka `Firmy · Detail inzerenta` pro Amrest a.s. se všemi sekcemi (Základní, Kontaktní, Fakturační s tlačítkem „»“, Platební se dvěma účty a koši, dole Historie a Možnosti). Potvrzuje text. Drobné odchylky: text uvádí e-mail jako příklad, screenshot „frantisek.novak@seznam.cz“; obrázek ukazuje 2 bankovní účty se stejným číslem (mockup).

## Rozpory a otevřené otázky
- Není popsán obsah tlačítek **Historie** a **Možnosti**, ani formulář pro přidání bankovního účtu a obsah detailu fakturačních údajů.
- Není vysvětleno, co se stane po odebrání účtu (validace, potvrzení).
- Text říká „Tlačítkem vpravo se otevírá detail fakturačních údajů“ – screenshot má vpravo jen ikonu „»“, bez textu.
- Není jasné, zda jsou ActiBony a Členství odkazy (šipka » naznačuje proklik).

## Poznámka pro krokovou vizualizaci
- `Detail tiketu` → klik na odkaz Inzerent → `Firmy – Detail inzerenta`.
- `Detail inzerenta` → klik „»“ u Fakturačních údajů → `Detail fakturačních údajů`.
- `Detail inzerenta` → klik „+“ u Platebních údajů → `Přidat bankovní účet`; klik koš → `Odebrat účet`.
- `Detail inzerenta` → `Historie` / `Možnosti` (obsah TODO – označit jako nezdokumentované).

## Tooling potřeba v Atrium
- Karta entity firmy se sekcemi (ikony + klíč-hodnota řádky), badge stavu účtu, seznam podřízených bankovních účtů s add/remove akcemi.
- Vazba z tiketu na entitu firmy (deep link) a zpět.
- Modul pro TODO/nezdokumentované akce (Historie/Možnosti) bez vymýšlení obsahu.
