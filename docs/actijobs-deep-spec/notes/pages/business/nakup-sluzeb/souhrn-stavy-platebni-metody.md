# Souhrn - stavy Platební metody

- **ID:** `business/nakup-sluzeb/souhrn-stavy-platebni-metody`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-platebni-metody
- **Důvěryhodnost:** střední – screenshoty ukazují reálné stavy komponenty `Platební metoda` (placeholder, Fio banka, Proforma faktura, Platební karta) a modaly s výběrem banky, ale text popisuje karty „Platba kartou, Bankovní převod, případně Splátky“ a vizuálně odlišené neklikatelné nedostupné metody – to na screenshotu není (žádné `Splátky`).

## Shrnutí
Komponenta souhrnu `Platební metoda` na stránce Nákup služeb: uživatel vybírá platební metodu ze selectu (výchozí placeholder, online bankovní převod přes konkrétní banku, offline `Proforma faktura`, nebo `Platební karta`), u bankovních převodů se zobrazuje oranžový warning k ověření identity firmy u první objednávky a žlutý štítek `Pouze u první platby`; po otevření výběru banky se zobrazí modal `Platební metoda` se seznamem 6 bank a radio výběrem. Dostupné metody se řídí nastavením státu a členství; nedostupná metoda má být vizuálně odlišená a neklikatelná.

## Aktéři a oprávnění
- Přihlášený zástupce firmy v Business prostředí (komponenta souhrnu na stránce Nákup služeb).
- Uživatel vybírá platební metodu; u první objednávky jsou povoleny jen online a offline bankovní převody (warning).
- Dostupnost metod závisí na nastavení státu a členství (dle textu); nedostupné metody jsou neklikatelné.

## Obrazovky a stavy
### Stav 1 – Placeholder `- Vyberte platební metodu -` (obrázek 1, první ukázka)
- Label `Platební metoda` tučně.
- Select s ikonou bankovky vlevo, placeholder `- Vyberte platební metodu -`, šipka dolů vpravo.

### Stav 2 – Vybraná `Fio banka` / `Online bankovní převod` (obrázek 1, druhá ukázka)
- Select: vlevo logo Fio banky, text `Fio banka` (tučně) a pod ním `Online bankovní převod` (šedě), vpravo šipka dolů.
- Pod selectem oranžový warning box (text oranžový, odkaz `Obchodní podmínky` teal): `U první objednávky ověřujeme identitu Vaší firmy pomocí názvu bankovního účtu, viz Obchodní podmínky článek 8 odstavec 3. Z toho důvodu jsou povoleny pouze online a offline bankovní převody. Platbu proveďte z účtu patřící firmě "Microsoft Czech Republic s.r.o.".`
- Pod warningem vystředěný žlutý (jakoby ručně zvýrazněný) štítek `Pouze u první platby`.

### Stav 3 – Vybraná `Proforma faktura` / `Offline bankovní převod` (obrázek 1, třetí ukázka)
- Select: vlevo ikona dokumentu, text `Proforma faktura` (tučně) a `Offline bankovní převod` (šedě), šipka dolů.
- Stejný oranžový warning box jako ve Stav 2 + žlutý štítek `Pouze u první platby`.

### Stav 4 – Vybraná `Platební karta` / `Online platba` (obrázek 1, čtvrtá ukázka)
- Select: vlevo ikona platební karty, text `Platební karta` (tučně) a `Online platba` (šedě), šipka dolů.
- Bez oranžového warningu a bez štítku `Pouze u první platby`.

### Stav 5 – Modal `Platební metoda` – výběr banky, nevybráno (obrázek 2 vlevo)
- Bílý modal na šedém pozadí, hlavička `Platební metoda` + teal kulaté X.
- Seznam 6 bank s ikonou platební karty, názvem (tučně) a šedým podtextem `On-line bankovní převod`: `Air Bank`, `Creditas`, `Česká spořitelna`, `ČSOB`, `Fio banka`, `MBank`; vpravo prázdné radio kruhy.
- Bez patičkových tlačítek (na rozdíl od modalu `Platba online` na stránce Offline převod).

### Stav 6 – Modal `Platební metoda` – vybraná banka (obrázek 2 vpravo)
- Stejný seznam, u `Fio banka` vyplněné radio (černý střed s teal obručí).
- Ostatní banky nevybrané.

### Dle textu (bez screenshotu)
- Karty `Platba kartou`, `Bankovní převod` a případně `Splátky`, u každé popis a informace o zpracování.
- Varianty karet (Platba kartou, Platba převodem, Splátky) s poznámkami, které metody nejsou dostupné; nedostupná metoda vizuálně odlišená a neklikatelná.
- `Splátky` se na žádném screenshotu nevyskytují.

## Uživatelský průběh (kroky)
1. Uživatel v souhrnu vidí select `Platební metoda` s placeholderem `- Vyberte platební metodu -`.
2. Klik na select → nabídne dostupné metody podle nastavení státu a členství (online bankovní převod přes banku, Proforma faktura / offline bankovní převod, Platební karta / online platba; případně Splátky dle textu).
3. Volba bankovního převodu (Fio banka nebo Proforma faktura) → zobrazí se oranžový warning `U první objednávky ověřujeme identitu Vaší firmy...` + žlutý štítek `Pouze u první platby`.
4. Volba `Platební karta` → warning se nezobrazí (karta není povolena u první objednávky dle warningu; na screenshotu jen bez warningu).
5. Otevření výběru banky (u online bankovního převodu) → modal `Platební metoda` se seznamem bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank).
6. Výběr banky klikem na řádek/radio → radio se označí (např. `Fio banka`), hodnota se propíše do selectu (`Fio banka` / `Online bankovní převod`) a do souhrnu/rekapitulace.
7. Zavření modalu X → návrat bez změny (nebo se změnou, pokud byla banka vybrána).
8. Klik na nedostupnou metodu (dle textu) → nic se nestane (vizuálně odlišená, neklikatelná).

## Formuláře, pole a tabulky
- Select `Platební metoda`: hodnoty dle screenshotů:
  - placeholder `- Vyberte platební metodu -` (ikona bankovky)
  - `Fio banka` / `Online bankovní převod` (logo banky)
  - `Proforma faktura` / `Offline bankovní převod` (ikona dokumentu)
  - `Platební karta` / `Online platba` (ikona karty)
- Warning box (oranžový): text o ověření identity firmy, odkazu `Obchodní podmínky` článek 8 odstavec 3, povolených online/offline bankovních převodech a názvu účtu firmy.
- Žlutý štítek `Pouze u první platby`.
- Modal `Platební metoda`: radio seznam 6 bank s popisem `On-line bankovní převod`, X.
- Dle textu karty s popisem a informací o zpracování + `Splátky` (nedostupné na screenshotu).

## Pravidla a validace
- Dostupné metody se řídí nastavením státu a členství (poznámka pro vývoj).
- Nedostupná metoda musí být vizuálně odlišená a neklikatelná.
- U první objednávky se ověřuje identita firmy podle názvu bankovního účtu (Obchodní podmínky článek 8 odstavec 3) → povoleny pouze online a offline bankovní převody; platba z účtu patřícího firmě (ve screenshotu chybně `Microsoft Czech Republic s.r.o.` místo `Google Czech Republic s.r.o.`).
- Warning + štítek `Pouze u první platby` se zobrazují u bankovních převodů (Fio banka, Proforma faktura), ne u `Platební karta`.
- V modalu `Platební metoda` je vždy vybrána právě jedna banka (radio); výběr se propisuje do selectu.

## Navigace a vazby
- Související stránka: `Offline převod` (`/books/nakup-sluzeb/page/offline-prevod`) – zde jsou modaly `Platba online` se stejnými bankami + tlačítka `Zrušit`/`Zaplatit`.
- Je součástí karty `Souhrn` na stránce `Nákup služeb`; promítá se do `Rekapitulace objednávky` (řádek platební metody).
- Odkaz `Obchodní podmínky` ve warningu.

## Data a entity
- **Platební metoda:** typ (online bankovní převod / offline bankovní převod – Proforma faktura / platební karta; případně Splátky), banka (`Fio banka`, `Air Bank`, `Creditas`, `Česká spořitelna`, `ČSOB`, `MBank`), popis (`Online bankovní převod`, `Offline bankovní převod`, `Online platba`).
- **Příznak první objednávky/platby:** zobrazuje warning + štítek `Pouze u první platby`.
- **Podmínky:** Obchodní podmínky článek 8 odstavec 3; název bankovního účtu firmy.

## Obrázky (co na nich skutečně je)
1. **Platební metoda – přehled** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/cZakomponenta-souhrnu-platebni-metoda.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/cZakomponenta-souhrnu-platebni-metoda.png (contact sheet: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/nakup-sluzeb/souhrn-stavy-platebni-metody-contact.jpg`)
   - Modrá stužka `Komponenta souhrnu - platebni metoda`; čtyři ukázky komponenty: placeholder `- Vyberte platební metodu -`; `Fio banka / Online bankovní převod` + oranžový warning + žlutý štítek `Pouze u první platby`; `Proforma faktura / Offline bankovní převod` + stejný warning + štítek; `Platební karta / Online platba` bez warningu.
   - Potvrzuje existenci selectu, hodnot, warningu a štítku `Pouze u první platby`. **Rozchází se s textem:** text popisuje karty `Platba kartou`, `Bankovní převod`, případně `Splátky` a vizuálně odlišené neklikatelné nedostupné metody – screenshot má select (dropdown) s popsanými hodnotami, žádné `Splátky`, žádná vizuálně odlišená nedostupná metoda. Warning odkazuje na `Microsoft Czech Republic s.r.o.`, i když fakturační subjekt je jinde `Google Czech Republic s.r.o.`.
2. **Platební metoda – okna** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/okna-souhrnu-platebni-metoda.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/okna-souhrnu-platebni-metoda.png (contact sheet výše)
   - Modrá stužka `Okna souhrnu - Platební metoda`; dva modaly `Platební metoda` s X a seznamem 6 bank (`Air Bank`, `Creditas`, `Česká spořitelna`, `ČSOB`, `Fio banka`, `MBank`, popis `On-line bankovní převod`, radio): vlevo nevybráno, vpravo vybrána `Fio banka`. Bez patičkových tlačítek.
   - Potvrzuje existenci výběru banky a stavů nevybráno/vybráno. **Chybí dle textu:** varianty karet `Platba kartou`, `Platba převodem`, `Splátky` s poznámkami o nedostupných metodách – modal je jen seznam bank; chybí také vysvětlení, které metody jsou nedostupné a jak vypadá jejich vizuální odlišení.

## Rozpory a otevřené otázky
- **Terminologie a obsah:** text „karty Platba kartou, Bankovní převod a případně Splátky, u každé popis a informace o zpracování“ vs. screenshot select s hodnotami `Fio banka`, `Proforma faktura`, `Platební karta`; `Splátky` nikde.
- **Nedostupné metody:** text vyžaduje vizuálně odlišenou a neklikatelnou nedostupnou metodu – žádný screenshot takový stav neukazuje; není známo, které metody jsou za jakých podmínek (stát/členství) nedostupné.
- **Název firmy ve warningu:** `Microsoft Czech Republic s.r.o.` vs. fakturační subjekt `Google Czech Republic s.r.o.` (mockup nekonzistence).
- **Modaly `Platební metoda` vs. `Platba online`:** na této stránce modaly bez tlačítek `Zrušit`/`Zaplatit`; na stránce Offline převod je modal `Platba online` se stejnými bankami a tlačítky. Není jasné, zda jde o stejný modal s variantami, nebo dva různé.
- Není vysvětleno, jak se z modalu `Platební metoda` potvrzuje výběr (klik na řádek banky rovnou zavře modal?).
- Text zmiňuje „informace o zpracování“ u metod – na screenshotu není žádný čas zpracování ani poplatek.
- Chybí stav, kdy je `Platební karta` nedostupná (první objednávka) – na screenshotu je prostě bez warningu.

## Poznámka pro krokovou vizualizaci
- `Souhrn → Select Platební metoda (placeholder „- Vyberte platební metodu -“) → Rozbalení nabídky metod (dle státu a členství)`.
- `Volba Fio banka / Online bankovní převod → Zobrazí se oranžový warning „U první objednávky ověřujeme identitu...“ + štítek „Pouze u první platby“`.
- `Volba Proforma faktura / Offline bankovní převod → Stejný warning + štítek „Pouze u první platby“`.
- `Volba Platební karta / Online platba → Bez warningu a bez štítku`.
- `Online bankovní převod → Otevře se modal Platební metoda (6 bank, radio) → Výběr banky (Fio banka) → Propis do selectu`.
- `Nedostupná metoda (dle státu/členství) → Vizuálně odlišená, neklikatelná (dle textu, bez screenshotu)`.
- `Pokračovat → Platební metoda se propíše do Rekapitulace objednávky`.

## Tooling potřeba v Atrium
- Select platební metody s ikonou, názvem a popisem; hodnoty pro bankovní převod (konkrétní banka), offline Proforma faktura a Platební karta.
- Podmíněný warning box (první objednávka, bankovní převody) s odkazem na obchodní podmínky a žlutý štítek `Pouze u první platby`.
- Modal výběr banky (radio seznam 6 bank) s vazbou na vybranou hodnotu; případně sjednotit s modalem `Platba online` (tlačítka Zrušit/Zaplatit).
- Pravidlo dostupnosti metod podle státu a členství + vizuálně odlišený disabled stav (chybí vizuál).
- Evidence rozporů: chybějící Splátky, Microsoft vs. Google, dvojí modal.
