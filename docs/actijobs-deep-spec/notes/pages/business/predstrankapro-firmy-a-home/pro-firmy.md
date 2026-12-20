# Pro firmy

- **ID:** `business/predstrankapro-firmy-a-home/pro-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pro-firmy
- **Důvěryhodnost:** střední – čistý screenshot `business-024-clean.png` je detailní, ale textový popis zmiňuje blok „postup jak to funguje“, který na screenshotu není (místo něj jsou sekce „Kde můžete oslovit uchazeče“ a „Firmy které se k nám už přidali“), a FAQ je jen placeholder.

## Shrnutí
Prezentační (marketingová) stránka **Pro firmy** na Business portálu ActiJobs – vysvětluje, co portál nabízí (roční členství, ceny, funkce), ukazuje připravované funkce, země, existující firmy a FAQ, a vede k registraci firmy. Je to veřejná landing page před registrací/přihlášením firmy; liší se od Předstránky absencí odpočtu a textem hero.

## Aktéři a oprávnění
- Nepřihlášený návštěvník / firma: vidí celou prezentační stránku, v hlavičce „Přihlášení“ a „Pro uchazeče“ + hamburger.
- Firma jdoucí k registraci: tlačítko „Registrace inzerenta“ v hero → registrace firmy.
- Odkazy „Ceník“ / „Kompletní ceník“ vedou na ceník; „Zakoupit členství“, „Začít inzerovat“, „Přidat se do ActiJobs“ na další kroky.

## Obrazovky a stavy
### 1. Pro firmy – prezentační stránka (obr. 1 – business-024-clean.png)
- **Hlavička**: vlevo logo „ActiJobs Business“; vpravo teal tlačítko „Přihlášení“ s ikonou, orámované tlačítko **„Pro uchazeče“** s ikonou (kalkulačka/dokument) a orámované hamburger tlačítko.
- **Hero** (světle šedo-zelené pozadí): tučný nadpis **„Roční členství s neomezenou inzerci práce již za 7 999 Kč“**; teal tlačítko **„Registrace inzerenta“**; pod ním odkaz „Kompletní ceník ›“.
- **Sekce „Co můžete získat zakoupením ročního členství“** (bílá karta): mřížka 2 sloupce × 4 řádky s teal čtvercovými ikonami:
  - levý sloupec: „Inzerci pracovních nabídek“, „Roční inzerce od 999 Kč“, „Roční neomezenou inzerci od 7 999 Kč“, „Správu vašich inzerátů“;
  - pravý sloupec: „Správa odpovědí na vaše inzeráty“, „ActiBony k členství“, „Možnost zvýraznění a zvýhodnění inzerátů“, „Transparentní systém kreditů ActiBonů“.
  - Uvnitř karty šedý box **„Co chystáme:“** s odrážkami: Brigády, Pobočky a značky, Firemní prezentace, Logo ve výpisu inzerátů, Logo v detailu inzerátu, Logo ve výpisu zaměstnavatelů, Logo v detailu zaměstnavatelů, Logo na hlavní stránce, Vystavení jako významný zaměstnavatel.
  - Vpravo dole odkazy „Ceník ›“ a „Zakoupit členství ›“.
- **Sekce „Kde můžete oslovit uchazeče“**: tři sloupce s obrázky: „Česká Republika“ (obrys mapy ČR s teal kruhem CZ), „Slovensko připravujeme“ (obrys SK, světle šedý kruh SK), „Další země budeme postupně přidávat“ (teal glóbus). Vpravo dole „Ceník ›“ a „Začít inzerovat ›“.
- **Sekce „Firmy které se k nám už přidali“**: mřížka 5×2 log (CGI, ComAp, COMMERZBANK, DHL, zelené „go“, invia, malé černé logo, Česká pošta, ICZ, PROFINIT); vpravo dole „Ceník ›“ a „Přidat se do ActiJobs ›“.
- **Sekce „Často kladené otázky“**: 6 položek „Otázka“ s lorem ipsum odstavci (placeholdery, bez viditelných ikon rozbalení).
- **Patička**: odkazy Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Návštěvník otevře stránku Pro firmy → vidí hero „Roční členství s neomezenou inzerci práce již za 7 999 Kč“ a tlačítko „Registrace inzerenta“.
2. Klik „Registrace inzerenta“ → registrace firmy (`registrace`).
3. Klik „Kompletní ceník ›“ / „Ceník ›“ → ceník (`business/cenik/prehled`).
4. Klik „Zakoupit členství ›“ → nákup služeb / členství.
5. Klik „Začít inzerovat ›“ → registrace / inzerce.
6. Klik „Přidat se do ActiJobs ›“ → registrace firmy.
7. Klik na položku FAQ → rozbalení odpovědi (text; na screenshotu jsou jen placeholdery bez zobrazené interakce).
8. Klik „Pro uchazeče“ v hlavičce → veřejný portál pro uchazeče.
9. Klik „Přihlášení“ → přihlášení firmy; hamburger → menu.

## Formuláře, pole a tabulky
- Žádný formulář; jen tlačítka/odkazy a marketingové sekce.
- Mřížka výhod 2×4 (ikona + text), seznam „Co chystáme“ (bullets), 3 sloupce zemí, mřížka log 5×2, FAQ 6× „Otázka“ + odstavec lorem ipsum.

## Pravidla a validace
- Prezentační stránka pro firmy – vysvětluje nabídku portálu a vede k registraci.
- Ceny v hero/sekci: roční členství od 999 Kč (omezená inzerce) a neomezená inzerce od 7 999 Kč.
- Obsah je marketingový; **texty se musí brát z překladových balíčků, ne napevno** (poznámka pro vývoj).
- Aktivní akce: klik na tlačítko v hero → registrace firmy; klik na položku FAQ → rozbalení odpovědi (text).
- Žádná validace ani stavový automat (veřejná stránka).

## Navigace a vazby
- Hlavička: logo → Home; „Přihlášení“ → přihlášení; „Pro uchazeče“ → veřejný uchazečský portál; hamburger → menu.
- Hero: „Registrace inzerenta“ → registrace firmy; „Kompletní ceník ›“ → ceník.
- Sekce odkazy: „Ceník ›“ → `business/cenik/prehled`; „Zakoupit členství ›“ → nákup služeb; „Začít inzerovat ›“ → registrace/inzerce; „Přidat se do ActiJobs ›“ → registrace.
- FAQ položky → rozbalení odpovědi (akordeon).
- Patička: Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.
- Související stránky: **Registrace** (`kniha registrace`, stránka `registrace`), **Předstránka** (`business/predstrankapro-firmy-a-home/predstranka`), Ceník (`business/cenik/prehled`), Nákup služeb.

## Data a entity
- Nabídka členství: roční ceny 999 Kč / 7 999 Kč, ActiBony, zvýraznění/zvýhodnění inzerátů, správa inzerátů a odpovědí, uživatelské účty, logo, významný zaměstnavatel (připravované).
- Připravované funkce: Brigády, Pobočky a značky, Firemní prezentace, logo na různých místech, Vystavení jako významný zaměstnavatel.
- Země: Česká Republika, Slovensko (připravujeme), další země.
- Firmy: loga CGI, ComAp, COMMERZBANK, DHL, go, invia, Česká pošta, ICZ, PROFINIT.
- FAQ: 6 placeholder položek „Otázka“ + lorem ipsum.

## Obrázky (co na nich skutečně je)
1. **Pro firmy** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-024-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-024-clean.png – čistý render landing page: hlavička ActiJobs Business + Přihlášení + Pro uchazeče + hamburger; hero „Roční členství s neomezenou inzerci práce již za 7 999 Kč“ + „Registrace inzerenta“ + „Kompletní ceník ›“; sekce „Co můžete získat zakoupením ročního členství“ s 8 dlaždicemi a boxem „Co chystáme“; sekce „Kde můžete oslovit uchazeče“ (3 mapy); sekce „Firmy které se k nám už přidali“ (10 log); FAQ (6× Otázka + lorem ipsum); patička.
   - **Rozchází se s textem**: text uvádí „blok s postupem jak to funguje“ – na screenshotu není; dále text zmiňuje „mřížka výhod a funkcí (inzerce, správa nabídek, odpovědi, uživatelé)“ – screenshot má konkrétní 8 dlaždic + „Co chystáme“ + země + loga (bez samostatné sekce „uživatelé“); text „klik na položku FAQ → rozbalení odpovědi“ není na screenshotu vidět (jen placeholdery).
   - **Potvrzuje**: hero s hlavním sdělením a tlačítkem k registraci, mřížka výhod, výpis zaměstnavatelů, FAQ.

## Rozpory a otevřené otázky
- **Chybí blok „postup jak to funguje“** (text ho zmiňuje, screenshot ne).
- **FAQ** je v mockupu jen s lorem ipsum a slovem „Otázka“ – nejsou skutečné otázky/odpovědy ani vidět rozbalovací interakce; nelze ověřit chování akordeonu.
- Screenshot je téměř identický s Předstránkou (`business-020-clean.png`) – liší se jen hero (bez odpočtu, text „Roční členství s neomezenou inzerci práce již za 7 999 Kč“, tlačítko „Registrace inzerenta“ místo „Registrujte vaši firmu“) a hlavičkou (přidáno „Pro uchazeče“). Není jasné, zda jde o dvě samostatné stránky, nebo stejnou šablonu v různém stavu (před/po spuštění).
- Text zmiňuje „uživatelé“ ve mřížce výhod, ale dlaždice jsou konkrétně: Inzerce pracovních nabídek, Správa odpovědí, Roční inzerce od 999 Kč, ActiBony, Roční neomezená inzerce od 7 999 Kč, Zvýraznění/zvýhodnění, Správa inzerátů, Transparentní systém kreditů.
- Chybí skutečné texty FAQ, cílové URL tlačítek (jen obecně registrace / ceník / nákup), jazykové varianty.

## Poznámka pro kroková vizualizace
- `Pro firmy (veřejná)` → [Registrace inzerenta v hero] → `Registrace firmy`.
- `Pro firmy` → [Kompletní ceník / Ceník] → `Ceník (na stránce)`.
- `Pro firmy` → [Zakoupit členství] → `Nákup služeb / členství`.
- `Pro firmy` → [Začít inzerovat] → `Registrace / Inzerce`.
- `Pro firmy` → [Přidat se do ActiJobs] → `Registrace firmy`.
- `Pro firmy` → [Pro uchazeče] → `Veřejný portál uchazeče (Home)`.
- `Pro firmy` → [Přihlášení] → `Přihlášení firmy`.
- `Pro firmy` → [klik na položku FAQ] → `Rozbalená odpověď` (dle textu; screenshot jen placeholder).

## Tooling potřeba v Atrium
- Landing page komponenty: hero, feature mřížka s ikonami, „Co chystáme“ box, sekce zemí s mapami, logo strip, FAQ akordeon.
- Překladové balíčky pro marketingové texty (text výslovně vyžaduje, ne napevno).
- Sdílená šablona s Předstránkou (stejný layout, konfigurovatelný hero/odpočet/hlavička) – možnost přepínat stav před/po spuštění.
- Vazby na registraci, ceník, nákup služeb, uchazečský portál a přihlášení.
