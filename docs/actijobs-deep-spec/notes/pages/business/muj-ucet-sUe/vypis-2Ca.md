# Výpis

- **ID:** `business/muj-ucet-sUe/vypis-2Ca`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-2Ca
- **Důvěryhodnost:** střední – tři screenshoty pokrývají default, více profilů i modal Možnosti; text a obrázky se rozcházejí v délce schvalování (24/48 h), ve „všech dnech“ vs. „všedních dnech“ a v textu u „Název „…“ nebyl schválen“.

## Shrnutí
Výpis inzertních profilů firemního účtu (sekce „Inzertní profily“ v Účtu společnosti). Profily jsou zobrazené jako karty s názvem, firmou, počtem zaměstnanců, typem, obory, logem, stavovým štítkem a tlačítkem „…“; nahoře je výzva „Přidejte si inzertní profil“ s tlačítkem „+ Přidat profil“. Při více profilech karty nesou i stavový pruh schvalovacího procesu.

## Aktéři a oprávnění
- **Přihlášený uživatel firemního účtu (Účet společnosti)** – vidí své inzertní profily, může přidat profil, otevřít Možnosti (Upravit / Aktivovat / Deaktivovat / Smazat).
- **Nepřihlášený** – stránka není veřejná (breadcrumb Účet společnosti).

## Obrazovky a stavy
### 1. Default (jeden profil)
Dokázáno obrázkem 1 (`business-055-clean.png`).
- Hlavička ActiJobs (logo vlevo, user pill „frantisek.novak“ + hamburger vpravo), breadcrumb `ActiJobs - Účet společnosti - Inzertní profily`.
- Horní pás (světle šedozelené pozadí): centrovaný nadpis „Přidejte si inzertní profil“, pod ním text „Pokud máte pobočky/značky s různými názvy nebo více poboček/značek a chcete vystavovat nabídky jejich jménem a prezentovat pobočku/značku můžete si je nastavit zde (např. Název, Logo atp.) více zde ›“ a velké teal tlačítko „+ Přidat profil“.
- Karta profilu (bílá, zaoblený rám): vlevo nahoře tučně teal název profilu „Amrest a.s.“; pod ním řádky s ikonami:
  - firma (ikona budovy): „Amrest a.s.“
  - počet zaměstnanců (ikona lidí): „1000 - 1500“
  - typ profilu (ikona kufříku): „Přímý zaměstnavatel“
  - obory (ikona složky): „Gastronomie, Cestovní ruch a ubytování, Elektrotechnika ...“ (zkráceno třemi tečkami)
  - Vpravo nahoře logo v bílé zaoblené kostičce (zde AmRest), pod ním stavový štítek „Aktivní“ (světle teal se zelenou fajfkou v kruhu) a tlačítko „…“ (tři tečky).
- Patička: „Staň se naším fanouškem“ (FB), patičkové odkazy (Pro firmy aktivní), Copyright © 2015 ActiUnit s.r.o., logo ActiUnit.

### 2. Více profilů
Dokázáno obrázkem 2 (`business-056-clean.png`).
- Stejná horní výzva i breadcrumb, pod ní 5 karet:
  1. **Amrest a.s.** – Amrest a.s., 1000 - 1500, Přímý zaměstnavatel, obory…, logo AmRest, štítek Aktivní, „…“, bez pruhu.
  2. **La Tagliatella** – Amrest a.s., …, logo La Tagliatella, štítek Aktivní, „…“; dole oranžový pruh s ikonou „i“: „Nový název "Pizza Tagliatella" byl odeslán ke schválení / Název se schvaluje ve všední dny a trvá maximálně 48h“.
  3. **Burger King** – Amrest a.s., …, logo Burger King, štítek Aktivní, „…“; dole červený pruh s ikonou „!“: „Název "Starbucks" nebyl schválen / Název profilu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“
  4. **KFC** – Amrest a.s., …, logo KFC, štítek Neaktivní (světle růžový s červenou přeškrtnutou ikonou), „…“; dole oranžový pruh: „Profil byl odeslán ke schválení / Profil se schvaluje ve všední dny a trvá maximálně 48h“.
  5. **????** – firma USAREST, 1000 - 1500, Přímý zaměstnavatel, obory…, logo (červené), štítek Neaktivní, „…“; dole červený pruh: „Profil nebyl schválen / Název profilu nebylo možné ověřit. Kontaktujte nás prosím na emailu overeni@actijobs.com nebo na čísle +420 123 456 789 abychom situaci co nejrychleji vyřešili.“
- Pruhy jsou tedy uvnitř karty pod jejím obsahem, barevně oranžové (čeká na schválení) a červené (nebylo schváleno), s ikonou a dvouřádkovým textem (tučný titulek + vysvětlení).

### 3. Modální okno Možnosti
Dokázáno obrázkem 3 (`Gwfimage.png`).
- Modal na šedém pozadí: nadpis „Možnosti“ vlevo, teal kruhové X vpravo.
- Tři řádky s ikonami (oddělené linkou):
  - „Upravit“ (ikona tužky v rámečku)
  - „Aktivovat“ (ikona napájení)
  - „Smazat“ (ikona koše)
- Na tomto screenshotu je u neaktivního profilu položka „Aktivovat“ (text stránky říká, že u aktivního profilu je místo „Aktivovat“ položka „Deaktivovat“).

## Uživatelský průběh (kroky)
1. Uživatel otevře Účet společnosti → Inzertní profily → zobrazí se výpis karet profilů.
2. Klik „+ Přidat profil“ → otevře se full modální okno „Nový profil“ (viz stránka Přidat profil).
3. Klik „…“ na kartě profilu → modální okno „Možnosti“ s položkami Upravit / Aktivovat (nebo Deaktivovat u aktivního) / Smazat.
4. Klik „Upravit“ → otevře se detail profilu (viz stránka Detail). Text uvádí jen Upravit; chování Aktivovat/Deaktivovat/Smazat odkazuje na stránku Nastavení profilu.
5. Stav profilu Aktivní → v Možnostech je místo „Aktivovat“ položka „Deaktivovat“ (text; screenshot 3 ukazuje Aktivovat pro neaktivní KFC).
6. Klik „více zde ›“ v horním pásu → odkaz na vysvětlení/více informací (cíl není v dossieru uveden).
7. Schvalovací pruhy: uživatel vidí průběh schvalování názvu/profilu (odesláno ke schválení / nebylo schváleno); u „nebylo schváleno“ musí provést nápravu (u názvu je v pruhu e-mail a telefon podpory).

## Formuláře, pole a tabulky
- Karta profilu – zobrazené atributy: název profilu (nadpis karty), firma, počet zaměstnanců, typ profilu, obory činnosti, logo (thumbnail), stavový štítek (Aktivní / Neaktivní), tlačítko „…“, případně stavový pruh.
- Modal Možnosti – položky: Upravit, Aktivovat/Deaktivovat, Smazat.
- Horní pás – tlačítko „+ Přidat profil“, odkaz „více zde ›“.

## Pravidla a validace
- Karta vždy zobrazuje: název profilu, firmu, počet zaměstnanců, typ profilu, obory činnosti, logo, stavový štítek a tlačítko se třemi tečkami.
- Stavový štítek rozlišuje Aktivní / Neaktivní.
- Při více profilech se u karty zobrazuje pruh s aktuálním stavem schvalovacího procesu ve čtyřech variantách:
  1. „Nový název … byl odeslán ke schválení“ – název čeká na kontrolu, do jejího skončení ho nelze měnit.
  2. „Název … nebyl schválen“ – název je závadný, inzerent musí provést nápravu.
  3. „Profil byl odeslán ke schválení“ – nově vytvořený profil čeká na schválení.
  4. „Profil nebyl schválen“ – profil nebyl schválen, důvody jsou uvedeny v pruhu.
- Schvalování probíhá podle textu „ve všech dnech“ a trvá maximálně 48 hodin; podle screenshotů „ve všední dny“ a 48h.
- V Možnostech se nabídka mění podle stavu profilu: aktivní → Deaktivovat, neaktivní → Aktivovat.

## Navigace a vazby
- Do: Účet společnosti → Inzertní profily.
- Z: „Přidat profil“ → modal Nový profil; „…“ → modal Možnosti → Upravit → detail profilu; Aktivovat/Deaktivovat/Smazat → stránka Nastavení profilu (aktivace, deaktivace, smazání); „více zde ›“ → bližší info (neznámý cíl).
- Související stránky v knize: Přidat profil, Detail, Možnosti, Logo – *, Firma – změna, Název profilu – změna, Další údaje – úprava, Nastavení profilu – aktivace, deaktivace, smazání, Stavy a pravidla.

## Data a entity
Inzertní profil: název, firma, počet zaměstnanců, typ profilu, obory činnosti, logo, stav (Aktivní/Neaktivní), stav schvalovacího procesu (odesláno ke schválení / neschváleno pro profil i název), důvod zamítnutí; schvalovací tiket.

## Obrázky (co na nich skutečně je)
1. **Výpis – default** – `.../2026-11/business-055-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-055-clean.png – jedna karta Amrest a.s., horní pás „Přidejte si inzertní profil“ + „+ Přidat profil“, štítek Aktivní, „…“. Potvrzuje text.
2. **Výpis – více profilů** – `.../2026-11/business-056-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-056-clean.png – 5 karet (Amrest a.s., La Tagliatella, Burger King, KFC, ????) se všemi čtyřmi variantami pruhů; délka schvalování „48h“ a „ve všední dny“. Potvrzuje text až na formulaci dnů.
3. **Výpis – modální okno Možnosti** – `.../2026-11/scaled-1680-/Gwfimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/Gwfimage.png – modal „Možnosti“ s Upravit / Aktivovat / Smazat. Potvrzuje text.

## Rozpory a otevřené otázky
- Text říká „Schvalování probíhá ve **všech** dnech“, screenshoty (056, detail 065/067/069, modal 059/061) ukazují „ve **všední** dny“ – věcný rozpor (víkendy ano/ne).
- Obrázek 2: karta „Burger King“ má v pruhu „Název "Starbucks" nebyl schválen“ a karta „????“ má „Profil nebyl schválen“ – mock data jsou záměrně promíchaná (název v pruhu neodpovídá názvu karty), je potřeba brát jako ilustraci stavů, ne dat.
- Text u varianty „Profil nebyl schválen“ říká „důvody jsou uvedeny v pruhu“, ale screenshot ukazuje v pruhu jen obecný text o nemožnosti ověření názvu + kontakty (stejný text jako u „Název … nebyl schválen“).
- Odkaz „více zde ›“ nemá v dossieru uvedený cíl.
- Není popsáno, kolik profilů může účet mít (limit) a zda lze profily řadit/stránkovat (při 5 kartách ne).
- Modal Možnosti na screenshotu je pro neaktivní profil (Aktivovat), chybí screenshot aktivního profilu s „Deaktivovat“ (text to tvrdí).

## Poznámka pro krokovou vizualizaci
Uzly: `Účet společnosti → Inzertní profily (výpis karet)`; `Karta profilu (Aktivní/Neaktivní + případný pruh)`; `+ Přidat profil → modal Nový profil`; `… → modal Možnosti`; z modalu větve `Upravit → Detail profilu`, `Aktivovat/Deaktivovat → změna stavu`, `Smazat → potvrzení (mimo tento dossier)`; stavové pruhy jako stavy karty: `Profil odeslán ke schválení`, `Profil nebyl schválen`, `Nový název odeslán ke schválení`, `Název nebyl schválen`.

## Tooling potřeba v Atrium
Karty entit s metadaty, logem, stavovým štítkem a kontextovým menu; stavové banner pruhy na kartě (oranžový info / červený error) s textem a odkazem; modální kontextové menu s položkami závislými na stavu entity.
