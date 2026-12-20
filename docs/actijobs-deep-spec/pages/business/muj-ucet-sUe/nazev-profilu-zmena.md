# Název profilu – změna

- **ID:** `business/muj-ucet-sUe/nazev-profilu-zmena`
- **Shelf:** business
- **Kniha:** Můj účet (`muj-ucet-sUe`)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nazev-profilu-zmena
- **Počet znaků textu:** 3345
- **Obrázků:** 12

## Struktura nadpisů

- H1: Název profilu – změna
- H2: Varianta A — Dle firmy
- H3: Krok 1 — Otevření okna
- H3: Krok 2 — Výběr jiného názvu
- H3: Krok 3 — Potvrzení
- H3: Krok 4 — Potvrzení výsledku
- H2: Varianta B — Vlastní (existující název)
- H3: Krok 1 — Přepnutí na vlastní název
- H3: Krok 2 — Úprava názvu
- H3: Krok 3 — Potvrzení
- H3: Krok 4 — Potvrzení výsledku
- H2: Varianta C — Vlastní (nový název, odesílá se ke schválení)
- H3: Krok 1 — Přepnutí na vlastní název
- H3: Krok 2 — Vyplnění formuláře
- H3: Krok 3 — Vyplněný formulář
- H3: Krok 4 — Odesláno ke schválení
- H2: Otevřené otázky
- H2: Související

## Strukturované seznamy

### Seznam 1
- Kdy nastane varianta B (přímá úprava) a kdy varianta C (odeslání ke schválení)? Z obrazovek to není jednoznačné – obojí je režim Vlastní.
- Má se i u varianty B zobrazit informační box o schvalování?
- Potvrdit, že změna v režimu Dle firmy neprochází schvalováním.

### Seznam 2
- Firma – změna, Další údaje – úprava
- Stavy a pravidla

## Plný text stránky (snapshot)

```text
Název profilu – změna

    

            Proces změny názvu profilu. Vstupní bod: detail profilu → Možnosti → Název profilu.
Okno Úprava názvu profilu má dvě větve: Dle firmy (název se vybírá z názvů firem na účtu) a Vlastní (název se zadává ručně).
Varianta A — Dle firmy
Krok 1 — Otevření okna

Stav: profil má název Amrest a.s., který je v seznamu předvybraný.
Akce: klik na Název profilu v okně Možnosti.
Výsledek: okno Úprava názvu profilu s přepínačem Dle firmy / Vlastní a se seznamem názvů firem. Tlačítko Pokračovat je neaktivní, dokud je vybraný stávající název.
Krok 2 — Výběr jiného názvu

Akce: výběr jiného názvu ze seznamu (zde Amrest).
Výsledek: tlačítko Pokračovat se aktivuje.
Krok 3 — Potvrzení

Akce: klik na Pokračovat.
Výsledek: potvrzovací okno „Opravdu si přejete upravit název u tohoto profilu?“ s porovnáním původního a nového názvu. Tlačítka Zpět a Upravit.
Krok 4 — Potvrzení výsledku

Výsledek: hlášení „Název tohoto profilu byl úspěšně změněn“ a tlačítko Ok.
Poznámka pro vývoj: změna v režimu Dle firmy se aplikuje okamžitě, bez schvalování.
Varianta B — Vlastní (existující název)
Krok 1 — Přepnutí na vlastní název

Akce: klik na záložku Vlastní.
Výsledek: zobrazí se pole s aktuálním vlastním názvem.
Krok 2 — Úprava názvu

Stav: okno Úprava názvu (bez slova „profilu“) s polem Název profilu a ikonou tužky pro editaci.
Akce: úprava názvu (zde Restaurace Amrest).
Výsledek: tlačítko Pokračovat je aktivní.
Krok 3 — Potvrzení

Akce: klik na Pokračovat.
Výsledek: potvrzení „Opravdu si přejete upravit název u tohoto profilu?“ s porovnáním Amrest a.s. → Restaurace Amrest; tlačítka Zpět a Upravit.
Krok 4 — Potvrzení výsledku

Výsledek: hlášení „Název tohoto profilu byl úspěšně upraven“ a tlačítko Ok.
Nekonzistence: v potvrzení je nový název Restaurace Amrest, ve výsledku je uvedeno Amrest – sjednotit data v mockupu. Také nadpis okna je jednou Úprava názvu profilu a podruhé Úprava názvu.
Varianta C — Vlastní (nový název, odesílá se ke schválení)
Krok 1 — Přepnutí na vlastní název

Akce: klik na Název profilu v okně Možnosti a přepnutí na záložku Vlastní.
Výsledek: prázdný formulář pro nový vlastní název.
Krok 2 — Vyplnění formuláře

Stav: nad formulářem je informační box Ověření názvu: „Po kliknutí na tlačítko uložit bude vlastní název odeslán ke schválení. Název se schvaluje ve všech dnech a trvá maximálně 24 h.“
Pole: Název profilu (povinné), Odkaz k ověření (nepovinné, lze přidat další), Poznámka k ověření (nepovinné).
Krok 3 — Vyplněný formulář

Akce: vyplnění názvu Restaurace Amrest a odkazu www.amrest.com, poté klik na Pokračovat.
Poznámka pro vývoj: název i odkaz se ukládají k tiketu, aby je ověřovatel viděl. Povinný je pouze název.
Krok 4 — Odesláno ke schválení

Výsledek: hlášení „Vlastní název tohoto profilu byl odeslán ke schválení.“ s upozorněním „Název bude možné upravit až po ukončení schvalovacího procesu“ a tlačítkem Ok.
Nekonzistence k rozhodnutí: text uvádí 24 h, podle rozhodnutí má být 48 h – sjednotit v UI i v dokumentaci.
Otevřené otázky

Kdy nastane varianta B (přímá úprava) a kdy varianta C (odeslání ke schválení)? Z obrazovek to není jednoznačné – obojí je režim Vlastní.
Má se i u varianty B zobrazit informační box o schvalování?
Potvrdit, že změna v režimu Dle firmy neprochází schvalováním.

Související

Firma – změna, Další údaje – úprava
Stavy a pravidla
```

## Obrázky na stránce

### Obrázek 1: Název – Dle firmy, výchozí
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/GbKimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/GbKimage.png

### Obrázek 2: Název – Dle firmy, vybráno
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/s0Jimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/s0Jimage.png

### Obrázek 3: Název – potvrzení změny
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/zSmimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/zSmimage.png

### Obrázek 4: Název – hotovo
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/kgUimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/kgUimage.png

### Obrázek 5: Název – přepínač
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/HaSimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HaSimage.png

### Obrázek 6: Název – vlastní pole
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/eWDimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/eWDimage.png

### Obrázek 7: Název – potvrzení vlastního
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/akBimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/akBimage.png

### Obrázek 8: Název – vlastní hotovo
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/oUVimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/oUVimage.png

### Obrázek 9: Název – tvorba, výchozí
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ME1image.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ME1image.png

### Obrázek 10: Název – prázdný formulář
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/1Qgimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1Qgimage.png

### Obrázek 11: Název – vyplněno
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/ciNimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/ciNimage.png

### Obrázek 12: Název – odesláno ke schválení
- **Lokální soubor:** `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/yVFimage.png` (OK)
- **BookStack URL:** https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yVFimage.png

- **Kontaktní list (všechny obrázky stránky):** `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/business/muj-ucet-sUe/nazev-profilu-zmena-contact.jpg`
