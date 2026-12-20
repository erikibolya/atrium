# Další údaje – úprava

- **ID:** `business/muj-ucet-sUe/dalsi-udaje-uprava`
- **Shelf:** business
- **Kniha:** Můj účet (`muj-ucet-sUe`)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/dalsi-udaje-uprava
- **Počet znaků textu:** 3274
- **Obrázků:** 6

## Struktura nadpisů

- H1: Další údaje – úprava
- H2: Krok 1 — Otevření okna
- H2: Krok 2 — Výběr typu profilu
- H2: Krok 3 — Ukončení inzerovaných nabídek
- H2: Krok 4 — Potvrzení ukončení
- H2: Krok 5 — Počet zaměstnanců
- H2: Krok 6 — Obory činnosti
- H2: Krok 7 — Uložení
- H2: Otevřené otázky
- H2: Související

## Strukturované seznamy

### Seznam 1
- Přímý zaměstnavatel – „Zaměstnance sháníme pouze pro naši firmu jako přímý zaměstnavatel“.
- Personální/pracovní agentura – „Zaměstnance sháníme za účelem výkonu práce pro jinou právnickou/fyzickou osobu nebo pro jiného zaměstnavatele“.

### Seznam 2
- Jak se potvrzuje výběr typu profilu (chybí patička)?
- Jsou rozsahy počtu zaměstnanců správně? Mezi 2 000–2 499 a 2 499–2 999 se překrývá hodnota 2 499.
- Má se ukončení nabídek provést i při změně počtu zaměstnanců nebo oborů, nebo jen u typu profilu?

### Seznam 3
- Firma – změna, Název profilu – změna
- Stavy a pravidla

## Plný text stránky (snapshot)

```text
Další údaje – úprava

    

            Proces úpravy typu profilu, počtu zaměstnanců a oborů činnosti. Vstupní bod: detail profilu → Možnosti → Další údaje.
Krok 1 — Otevření okna

Akce: klik na Další údaje v okně Možnosti.
Výsledek: okno Úprava dalších údajů s poli Typ profilu, Počet zaměstnanců a Obory činnosti. Všechna tři pole jsou povinná. Tlačítka Zpět a Uložit.
Poznámka pro vývoj: obory činnosti se zobrazují jako štítky s křížkem pro odebrání; výběr probíhá v samostatném okně.
Krok 2 — Výběr typu profilu

Akce: klik na pole Typ profilu.
Výsledek: okno Typ profilu se dvěma možnostmi a vysvětlením:

Přímý zaměstnavatel – „Zaměstnance sháníme pouze pro naši firmu jako přímý zaměstnavatel“.
Personální/pracovní agentura – „Zaměstnance sháníme za účelem výkonu práce pro jinou právnickou/fyzickou osobu nebo pro jiného zaměstnavatele“.

Otevřená otázka: na screenshotu chybí patička s potvrzovacím tlačítkem – doplnit, jak se výběr potvrzuje (zda stačí klik na možnost).
Krok 3 — Ukončení inzerovaných nabídek

Podmínka: mění se typ profilu a k profilu existují inzerované nabídky.
Výsledek: okno s upozorněním „Vzhledem k tomu že chcete upravit typ profilu je nutné ukončit všechny inzerované nabídky, které patří k tomuto profilu“, otázkou „Opravdu si přejete ukončit všechny nabídky k tomuto profilu?“, názvem profilu a povinným zaškrtávacím polem Souhlasím s ukončením inzerovaných nabídek tohoto profilu. Tlačítka Zpět a Ukončit (červené).
Poznámka pro vývoj: bez zaškrtnutí souhlasu nesmí být ukončení možné.
Krok 4 — Potvrzení ukončení

Výsledek: hlášení „Inzerované nabídky tohoto profilu byly úspěšně ukončeny.“ a tlačítko Přejít na úpravu typu profilu, které otevře výběr typu (krok 2).
Poznámka pro vývoj: teprve po ukončení nabídek se otevře vlastní výběr typu – uživatel se k němu dostane přes toto tlačítko.
Krok 5 — Počet zaměstnanců

Akce: klik na pole Počet zaměstnanců.
Výsledek: okno s výběrem rozsahu ve dvou sloupcích: 0–9, 10–19, 20–49, 50–99, 100–249, 250–499, 500–999, 1 000–1 499, 1 500–1 999, 2 000–2 499, 2 499–2 999, 3 000–3 999, 4 000–4 499, 5 000–9 999, 10 000 +. Vybraný rozsah je orámovaný.
Poznámka pro vývoj: rozsahy nejsou spojité (2 499–2 999 navazuje na 2 000–2 499) – potvrdit, zda jde o chybu v mockupu.
Krok 6 — Obory činnosti

Akce: klik na pole Obory činnosti.
Výsledek: okno se seznamem oborů (Administrativa, Bankovnictví, Bezpečnost a ochrana, Cestovní ruch, Doprava, Ekologie a životní prostředí, Ekonomika a podnikové finance, Elektrotechnika, Energetika, Farmacie, Gastronomie a stravování, Hutnictví…) se zaškrtávacími políčky a tlačítkem Uložit. Lze vybrat více oborů.
Krok 7 — Uložení
Akce: návrat do okna Úprava dalších údajů a klik na Uložit.
Výsledek: změny se uloží a okno se zavře; detail profilu se překreslí s novými údaji.
Poznámka pro vývoj: pokud se měnil typ profilu, musí před uložením proběhnout krok 3 a 4 – samotné uložení typu bez ukončení nabídek nesmí projít.
Otevřené otázky

Jak se potvrzuje výběr typu profilu (chybí patička)?
Jsou rozsahy počtu zaměstnanců správně? Mezi 2 000–2 499 a 2 499–2 999 se překrývá hodnota 2 499.
Má se ukončení nabídek provést i při změně počtu zaměstnanců nebo oborů, nebo jen u typu profilu?

Související

Firma – změna, Název profilu – změna
Stavy a pravidla
```

## Obrázky na stránce

### Obrázek 1: Úprava dalších údajů
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/gaYimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/gaYimage.png

### Obrázek 2: Typ profilu
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/9gGimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/9gGimage.png

### Obrázek 3: Typ profilu – ukončení nabídek
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Eiwimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Eiwimage.png

### Obrázek 4: Typ profilu – nabídky ukončeny
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/mEvimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/mEvimage.png

### Obrázek 5: Počet zaměstnanců
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/wnRimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wnRimage.png

### Obrázek 6: Obory činnosti
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/Ur9image.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Ur9image.png

- **Kontaktní list (všechny obrázky stránky):** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/muj-ucet-sUe/dalsi-udaje-uprava-contact.jpg`
