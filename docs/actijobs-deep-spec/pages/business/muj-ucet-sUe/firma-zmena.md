# Firma – změna

- **ID:** `business/muj-ucet-sUe/firma-zmena`
- **Shelf:** business
- **Kniha:** Můj účet (`muj-ucet-sUe`)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firma-zmena
- **Počet znaků textu:** 1818
- **Obrázků:** 4

## Struktura nadpisů

- H1: Firma – změna
- H2: Krok 1 — Volba firmy
- H2: Krok 2 — Výběr jiné firmy
- H2: Krok 3 — Potvrzení změny
- H2: Krok 4 — Potvrzení výsledku
- H2: Související

## Strukturované seznamy

### Seznam 1
- Název profilu – změna, Další údaje – úprava
- Stavy a pravidla

## Plný text stránky (snapshot)

```text
Firma – změna

    

            Proces změny firmy, pod kterou je profil vedený. Vstupní bod: detail profilu → Možnosti → Firma.
Krok 1 — Volba firmy

Stav: profil je navázaný na firmu Amrest a.s., která je v seznamu předvybraná.
Akce: klik na Firma v okně Možnosti.
Výsledek: modální okno Firma s oranžovým upozorněním Ukončení aktivních nabídek („Pokud změníte firmu a k inzertnímu profilu existují aktivní nabídky, budou po jeho uložení ukončeny.“) a se seznamem firem registrovaných na účtu (radio, u každé IČO a DIČ).
Poznámka pro vývoj: dokud je vybraná stávající firma, je tlačítko Pokračovat neaktivní.
Krok 2 — Výběr jiné firmy

Akce: výběr jiné firmy (zde USAREST sro).
Výsledek: tlačítko Pokračovat se aktivuje.
Krok 3 — Potvrzení změny

Akce: klik na Pokračovat.
Výsledek: potvrzovací okno Firma s upozorněním, otázkou „Opravdu si přejete změnit firmu u tohoto profilu?“, názvem profilu, přehledem původní a nové firmy (šipka mezi nimi) a povinným zaškrtávacím polem Souhlasím s ukončením aktivních nabídek tohoto profilu. Tlačítka Zpět a Změnit.
Validace: bez zaškrtnutí souhlasu nesmí být možné změnu potvrdit.
Otevřená otázka: na screenshotu je tlačítko Změnit aktivní i bez zaškrtnutého pole – potvrdit, zda má být ve výchozím stavu neaktivní.
Krok 4 — Potvrzení výsledku

Akce: zaškrtnutí souhlasu a klik na Změnit.
Výsledek: hlášení „Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny“ s přehledem původní a nové firmy a tlačítkem Ok.
Poznámka pro vývoj: změna firmy musí v jedné transakci ukončit aktivní nabídky profilu a přenastavit vazbu na novou firmu.
Nekonzistence: na obrazovce s potvrzením je název profilu KFC, na výsledkové obrazovce Restaurace Amrest – v mockupu jde o rozdílná data, sjednotit.
Související

Název profilu – změna, Další údaje – úprava
Stavy a pravidla
```

## Obrázky na stránce

### Obrázek 1: Firma – výběr
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/tRQimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/tRQimage.png

### Obrázek 2: Firma – vybraná jiná firma
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/wYCimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wYCimage.png

### Obrázek 3: Firma – potvrzení
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/iDpimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/iDpimage.png

### Obrázek 4: Firma – hotovo
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/w5Himage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/w5Himage.png

- **Kontaktní list (všechny obrázky stránky):** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/muj-ucet-sUe/firma-zmena-contact.jpg`
