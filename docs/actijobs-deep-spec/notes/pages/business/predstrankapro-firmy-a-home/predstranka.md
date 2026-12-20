# Předstránka

- **ID:** `business/predstrankapro-firmy-a-home/predstranka`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/predstranka
- **Důvěryhodnost:** střední – text je stručný a screenshot (`business-020-clean.png`) je čistý, ale v několika bodech se obsah textu a screenshotu rozchází (tlačítko v hero, sekce na stránce).

## Shrnutí
Veřejná „předstránka“ (pre-launch) Business portálu ActiJobs pro firmy, která běží před veřejným spuštěním projektu. Zobrazuje odpočet do spuštění, hlavní sdělení s cenou ročního členství, tlačítko pro registraci firmy, mřížku výhod členství, připravované funkce, dostupnost zemí, loga firem, které se už přidaly, a FAQ. Stránka je pro firmy plně funkční – lze se registrovat i nakupovat členství.

## Aktéři a oprávnění
- Nepřihlášený návštěvník / firma: vidí předstránku s odpočtem a marketingovým obsahem; v hlavičce jen „Přihlášení“ a hamburger.
- Registrující se firma: tlačítko „Registrujte vaši firmu“ → registrace; odkazy „Kompletní ceník“ / „Ceník“, „Zakoupit členství“, „Začít inzerovat“, „Přidat se do ActiJobs“ → ceník / nákup členství / registrace.
- Přihlášený uživatel: dle textu lze nakupovat členství; screenshot přihlášený stav nezobrazuje.

## Obrazovky a stavy
### 1. Předstránka s odpočtem (obr. 1 – business-020-clean.png)
- **Hlavička**: vlevo logo „ActiJobs Business“ (modrý půlkruh + text); vpravo teal tlačítko „Přihlášení“ s ikonou a orámované hamburger tlačítko.
- **Hero** (světle šedozelené pozadí): text „Zcela nový pracovní portál ActiJobs.com s neomezenou roční inzercí od 7 999 Kč startuje za“; velký tučný odpočet **„29 dní 34 hodin 03 minut“**; teal tlačítko **„Registrujte vaši firmu“**; pod ním odkaz „Kompletní ceník ›“.
- **Sekce „Co můžete získat zakoupením ročního členství“** (bílá karta): mřížka 2 sloupce × 4 řádky s teal čtvercovými ikonami:
  - levý sloupec: „Inzerci pracovních nabídek“, „Roční inzerce od 999 Kč“, „Roční neomezenou inzerci od 7 999 Kč“, „Správu vašich inzerátů“;
  - pravý sloupec: „Správa odpovědí na vaše inzeráty“, „ActiBony k členství“, „Možnost zvýraznění a zvýhodnění inzerátů“, „Transparentní systém kreditů ActiBonů“.
  - Uvnitř karty šedý box **„Co chystáme:“** s odrážkami: Brigády, Pobočky a značky, Firemní prezentace, Logo ve výpisu inzerátů, Logo v detailu inzerátu, Logo ve výpisu zaměstnavatelů, Logo v detailu zaměstnavatelů, Logo na hlavní stránce, Vystavení jako významný zaměstnavatel.
  - Vpravo dole odkazy „Ceník ›“ a „Zakoupit členství ›“.
- **Sekce „Kde můžete oslovit uchazeče“**: tři sloupce s obrázky: „Česká Republika“ (obrys mapy ČR s teal kruhem CZ), „Slovensko připravujeme“ (obrys SK, světle šedý kruh SK), „Další země budeme postupně přidávat“ (teal glóbus). Vpravo dole „Ceník ›“ a „Začít inzerovat ›“.
- **Sekce „Firmy které se k nám už přidali“**: mřížka 5×2 log (CGI, ComAp, COMMERZBANK, DHL, zelené „go“, invia, malé černé logo, Česká pošta, ICZ, PROFINIT); vpravo dole „Ceník ›“ a „Přidat se do ActiJobs ›“.
- **Sekce „Často kladené otázky“**: 6 položek „Otázka“ s lorem ipsum textem (placeholdery, bez ikon rozbalení).
- **Patička**: odkazy Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; „Copyright © 2015 ActiUnit s.r.o.“; logo ActiUnit.

## Uživatelský průběh (kroky)
1. Návštěvník otevře předstránku → vidí odpočet „29 dní 34 hodin 03 minut“ (text uvádí příklad „24 dní do 00 hodin 00 minut“) a hlavní sdělení s cenou od 7 999 Kč.
2. Klik „Registrujte vaši firmu“ → registrace firmy (`registrace`).
3. Klik „Kompletní ceník ›“ / „Ceník ›“ → ceník (`business/cenik/prehled`).
4. Klik „Zakoupit členství ›“ → nákup služeb / členství (`nakup-sluzeb`).
5. Klik „Začít inzerovat ›“ → inzerce / registrace (dle kontextu).
6. Klik „Přidat se do ActiJobs ›“ → registrace firmy.
7. Klik „Přihlášení“ v hlavičce → přihlášení; hamburger → menu.
8. Během odpočtu: nová registrace / nákup členství je možný; členství se prodlužuje o dobu odpočtu; inzerce vystavené na portálu se spustí ihned, ale jejich výsledná doba se také prodlužuje o momentální dobu odpočtu (text).

## Formuláře, pole a tabulky
- Žádný formulář; jen tlačítka/odkazy.
- Odpočet: formát „X dní Y hodin Z minut“ (na screenshotu 29 / 34 / 03 – hodiny > 24, pravděpodobně mockupová hodnota).
- Mřížka výhod 2×4, seznam „Co chystáme“ (bullets), 3 sloupce zemí, mřížka log 5×2, FAQ seznam 6× „Otázka“ + odstavec.

## Pravidla a validace
- Předstránka je veřejná a běží před spuštěním projektu; pro firmy je plně funkční (registrace i nákup členství).
- **Členství se prodlužuje o dobu odpočtu.**
- **Inzerce vystavené na portálu se spustí ihned, ale výsledná doba inzerce každého inzerátu se také prodlužuje o momentální dobu odpočtu.**
- Poznámka pro vývoj: odpočet musí být společný zdroj (server), ne lokální čas v prohlížeči.
- Aktivace/členství je podmíněná úhradou (souvisí s `neaktivni-clenstvi-pohled-administratora`).

## Navigace a vazby
- Hlavička: logo → Home; „Přihlášení“ → přihlášení; hamburger → menu.
- Hero: „Registrujte vaši firmu“ → registrace; „Kompletní ceník ›“ → ceník.
- Sekce odkazy: „Ceník“ → `business/cenik/prehled`; „Zakoupit členství“ → nákup služeb (`stranka-nakup-sluzeb-v-defaultnim-stavu`); „Začít inzerovat“ → inzerce/registrace; „Přidat se do ActiJobs“ → registrace.
- Patička: Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt.
- Související: Ceník (`business/cenik/prehled`), Nákup služeb, Registrace.

## Data a entity
- Odpočet do spuštění (dny, hodiny, minuty; serverový čas).
- Členství (roční ceny od 999 Kč / od 7 999 Kč, prodloužení o dobu odpočtu), ActiBony, inzerce (výsledná doba prodloužena o dobu odpočtu).
- Firmy (loga: CGI, ComAp, COMMERZBANK, DHL, go, invia, Česká pošta, ICZ, PROFINIT…), země (Česká Republika, Slovensko připravujeme, další země), připravované funkce (Brigády, Pobočky a značky, Firemní prezentace, logo na různých místech, Vystavení jako významný zaměstnavatel).

## Obrázky (co na nich skutečně je)
1. **Předstránka s odpočtem** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-020-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-020-clean.png – čistý render předstránky: hlavička ActiJobs Business + Přihlášení + hamburger, hero s odpočtem „29 dní 34 hodin 03 minut“ a tlačítkem „Registrujte vaši firmu“, sekce výhod s „Co chystáme“, sekce zemí, loga firem, FAQ (lorem ipsum), patička.
   - **Rozchází se s textem**: text popisuje „tlačítko Hledat práci, mřížka výhod (registrace, nákup inzerce, ActiAgent…), doporučené nabídky a výpis zaměstnavatelů“ a odpočet „24 dní do 00 hodin 00 minut“; screenshot má tlačítko „Registrujte vaši firmu“, žádné „Hledat práci“, žádné doporučené nabídky, žádný ActiAgent a místo toho mřížku výhod členství + „Co chystáme“ + země + loga + FAQ + odpočet 29/34/03.

## Rozpory a otevřené otázky
- **Text vs. screenshot**: viz výše – hero tlačítko, chybějící doporučené nabídky/výpis zaměstnavatelů/ActiAgent, jiné hodnoty odpočtu. Text „Co je vidět“ pravděpodobně popisuje starší návrh nebo veřejnou homepage, ne tento screenshot.
- **Odpočet**: „29 dní 34 hodin 03 minut“ má 34 hodin (nad 24) – mockupová/ilustrativní hodnota, nebo chyba formátu; text uvádí jen příklad „24 dní do 00 hodin 00 minut“.
- **FAQ**: 6 položek s lorem ipsum a samotným slovem „Otázka“ – není vidět interakce rozbalení (text ji jen předpokládá u Pro firmy).
- **Patička vs. hlavička**: předstránka v patičce nemá odkaz „Pro firmy“ (to dává smysl, je to business předstránka), hlavička má jen Přihlášení + hamburger.
- Není specifikováno: chování po dosažení nuly (přesměrování na Home/Pro firmy?), jazyk odpočtu, přesná pravidla prodlužování členství/inzerce (jen jednou větou).

## Poznámka pro kroková vizualizace
- `Předstránka (veřejná, odpočet)` → [Registrujte vaši firmu] → `Registrace firmy`.
- `Předstránka` → [Kompletní ceník / Ceník] → `Ceník (na stránce)`.
- `Předstránka` → [Zakoupit členství] → `Nákup služeb / členství`.
- `Předstránka` → [Začít inzerovat] → `Registrace / Inzerce`.
- `Předstránka` → [Přidat se do ActiJobs] → `Registrace firmy`.
- `Předstránka` → [Přihlášení] → `Přihlášení firmy`.
- `Předstránka` → [hamburger] → `Menu`.
- Časová větev: `Odpočet > 0` → zobrazuje se předstránka; `Odpočet = 0` → (nedefinováno) spuštění portálu / Home firemního účtu.

## Tooling potřeba v Atrium
- Serverový (sdílený) zdroj odpočtu a jeho formátování (dny/hodiny/minuty) + pravidla prodlužování členství a inzerce podle zbývajícího odpočtu.
- Landing-page komponenty: hero s odpočtem, feature mřížka s ikonami, „Co chystáme“ box, sekce zemí s mapami, logo strip, FAQ akordeon s překladovými balíčky.
- Překladové balíčky pro marketingové texty (text výslovně říká: texty brát z překladových balíčků, ne napevno).
- Vazby na registraci, ceník, nákup služeb a přihlášení.
