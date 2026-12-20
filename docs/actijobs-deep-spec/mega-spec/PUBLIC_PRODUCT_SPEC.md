# ActiJobs Public — produktová specifikace (v0.1, z 52/52 stránek)

Toto je syntetizovaný popis fungování veřejného portálu pro uchazeče. Vychází z poznámek
všech 52 stránek knihy Public; detailní stránkové poznámky a obrazové důkazy jsou v
`notes/pages/public/**` a `MEGA_SPEC.md`. Odkazy na screenshoty jsou u jednotlivých stránek.

## 1. Účel a aktéři

- **Nepřihlášený uchazeč**: může hledat, prohlížet výpis a detail nabídek, otevřít odpověď
  (s výzvou k přihlášení), prohlížet nápovědu/FAQ. Rychlé funkce (ActiAgent, Uložené nabídky,
  historie) jsou zamčené.
- **Přihlášený uchazeč**: navíc ukládá nabídky hvězdičkou, ukládá hledání jako ActiAgenty,
  má předvyplněné kontaktní údaje v odpovědích, historii odpovědí, zprávy, správu účtu.
- **Systém / e-maily**: potvrzovací e-mail registrace (odkaz + 6místný kód), upozornění
  ActiAgenta, e-maily k odpovědím, servisní zprávy v účtu.

## 2. Moduly a obrazovky

### 2.1 Home
- Hero „Vyberte si z X aktuálních nabídek práce“, tlačítka **Hledat práci** (fullscreen
  hledání) a **Všechny nabídky** (výpis bez filtrů).
- Rychlé funkce: **ActiAgent**, **Uložené nabídky**; stavy nepřihlášený (zamčeno, výzva
  „přihlaste“), přihlášený bez historie (nulové počty + „Zatím zde nemáte“), přihlášený
  s historií (Poslední hledání, Naposledy shlédnuté nabídky s počty).
- **Doporučené nabídky**: karty pozic (název, lokalita, úvazek, cestování, firma, mzda,
  štítky Horká nabídka / tip, hvězdička, čas přidání/aktualizace), tlačítko Zobrazit všechny.
- **Zaměstnavatelé**: mřížka log s počtem nabídek; klik vede na výpis nabídek firmy.
- Hlavička: nepřihlášený = Přihlášení + Pro firmy + hamburger; přihlášený = jméno uživatele
  a zvonek. Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku,
  Obchodní podmínky, Provozovatel, Kontakt, sociální sítě.

### 2.2 Hledání — fullscreen modální okno
- Otevírá se z Home tlačítkem Hledat práci; nahoře nadpis „Hledání“ a X.
- **Jakou hledám práci**: input profese/obory (dialog s kategoriemi, vyhledáváním a
  checkboxy), štítky + Klíčové slovo, + Inzerent (v textu místy + Firma).
- **Kde hledám práci**: lokalita (dialog s historií, kraj/okres/obec, volba polohy,
  okolí + km), volby Podle vaší polohy / Práce z domova / Práce v zahraničí, varovný dialog.
- **Mzda a úvazek**: minimální mzda chipy (Nezáleží, Od 5 000 … Od 100 000 Kč) + měna
  (CZK) + období (Měsíc); pracovní úvazek radio Nezáleží / Plný / Zkrácený–Brigáda.
- **Další filtry**: Vzdělání, Smluvní vztah, Vhodné pro, Typ inzerenta (multi-select dialogy).
- **Patička**: vlevo Uložit hledání (bez filtrů neaktivní; při shodě s uloženým agentem
  ActiAgent), vpravo primární Zobrazit X nabídek (průběžný serverový počet, během načítání
  neaktivní; při vybrané lokalitě „Zobrazit nabídky v okolí“).

### 2.3 Výpis nabídek
- Karty nabídek, filtry a řazení (podle relevance / mzdy / vzdálenosti / ActiAgenta),
  vybrané parametry, stránkování, Načíst další.
- Stavy: nepřihlášený (hvězdička vyzývá k přihlášení), přihlášený (ukládání + ActiAgent),
  prázdný stav (Uložit hledání jako ActiAgenta / Nabídky v okolí), málo nabídek (rozšířit
  okolí), různé stavy ActiAgenta v hlavičce.
- Klik na kartu otevře detail (modální okno; musí fungovat i samostatná URL).

### 2.4 Detail nabídky
- Dostupné jako fullscreen modal i samostatná stránka (sdílení, HTTP status + noindex pro
  ukončené nabídky).
- Hlavička: název pozice, firma, logo / štítek Významný inzerent (text místy „Významný
  zaměstnavatel“), hvězdička.
- Atributy: Typ práce, Místo pracoviště, Plat, Pracovní úvazek, Smluvní vztah, Směnnost,
  Vhodné i pro, Ubytování, Zařazení, Znalosti a zkušenosti (Vzdělání, Minimální praxe…),
  Benefity (checkboxy), Popis nabídky, historie (zobrazeno/odpověděl).
- Fixní lišta: **Zavolat** (modal telefonního kontaktu), **Odpovědět** (fullscreen odpověď),
  Možnosti (modal: Uložit, Sdílet, Nahlásit…).
- Stavy ukončené nabídky: do 30 dnů faded s navigací, po 30 dnech prázdný stav.

### 2.5 Odpověď na nabídku a odeslání
- Fullscreen modal „Odpověď“: modul kontaktních údajů (nepřihlášený výzva k přihlášení/
  registraci; přihlášený předvyplněno z profilu, možnost upravit), přílohy (výběr souborů,
  seznam), text zprávy; tlačítko Odeslat.
- **Proces odeslání**: potvrzení („Opravdu si přejete odeslat odpověď…“ + shrnutí +
  přílohy), průběh „Odpověď se odesílá, nezavírejte prosím toto okno“ s kontrolním seznamem
  příloh, možnost Zrušit odesílání, chybový stav s opakováním, výsledek „Odpověď na tuto
  nabídku byla odeslána.“
- **Rozpor k rozhodnutí**: text + vývojová poznámka tvrdí atomické odeslání (buď vše, nebo
  nic); screenshot chybového stavu říká, že firma už odpověď dostala, ale nepodařilo se
  donahrát přílohy, s tlačítkem Obnovit.

### 2.6 Registrace a přihlášení
- **Registrace**: levý panel výhod, vpravo Facebook/Google/LinkedIn, e-mail, heslo, heslo
  znovu, checkbox „Souhlasím s obchodníma podmínkama“, Registrovat, odkaz na přihlášení
  a Pro firmy. Po odeslání e-mail s odkazem na potvrzení + 6místný kód; potvrzení účtu.
- **Přihlášení**: stejný layout, e-mail, heslo, „Zůstat přihlášen/a“ (text říká Zapamatovat
  si mě), Přihlásit, Zapomenuté heslo, Registrace, poskytovatelé. Po přihlášení return link
  na původní akci. Screenshot má chybný placeholder u hesla.

### 2.7 Můj účet
- **Rozcestník**: dlaždice Historie odpovědí, Poslední hledání, Naposledy shlédnuté
  nabídky, Uložené nabídky, ActiAgent, Kontaktní údaje, Pracovní profil, Nastavení účtu;
  Odhlásit se. Screenshot vs. text se liší v položkách a rozbitém popisku.
- **Historie odpovědí**: prázdný stav / seznam karet odpovědí; detail odpovědi; modální
  okno Stav nabídky / Stav náboru (výběr výsledku: užší výběr, nevybraný, odmítl, nastoupil
  — přesné názvy se v textu a screenshotech rozcházejí).
- **Kontaktní údaje**: Jméno, Příjmení, E-mail, Telefon, odkaz Upravit. Screenshot editace
  ukazuje editovatelný e-mail proti textu, který tvrdí, že e-mail patří do nastavení účtu.
- **Nastavení účtu**: Správa zasílaných e-mailů (Systémové nelze zakázat, Marketingové:
  Nová funkce / Nový produkt, Funkční: Uchazeč v užším výběru / Nevybraný uchazeč; přepínače;
  odhlášený odběr ze e-mailu), Správa zařízení (seznam, Toto zařízení, Odhlásit všechny +
  potvrzení), Změna e-mailu, Změna hesla, Zrušení účtu (uspání, 30denní obnova). Poslední tři
  jsou bez screenshotu a s `!!DOPLNIT!!`.
- **Zprávy**: výpis (Nová funkce, Změna podmínek užívání, Plánovaná odstávka; tečka =
  nepřečtená) a detail zprávy.
- **Naposledy zobrazené nabídky**: prázdný stav, neexistující/neaktuální nabídka (retence
  30 vs. 60 dnů v textu vs. liště), mazání položky, breadcrumb rozdíly.
- **Nápověda a FAQ**: FAQ je pouze AI shrnutí bez obsahu mockupu; Nápověda obsahuje mockup
  ceníku (MINI/STANDARD/PLUS/PREMIUM) vs. text zmiňující TRIO; otevřené otázky.

### 2.8 ActiAgent
- Uložené hledání: z hledacího modalu Uložit hledání → nepřihlášený Přihlášení/Registrace
  s return linkem → přihlášený modal Uložit ActiAgenta (název generovaný z profesí, volba
  Zasílat upozornění jednou denně / Nezasílat); tlačítka Uložit / Zrušit (text: Uložit /
  Přenastavit agenta, upravitelný název — rozpor).
- Seznam ActiAgentů (prázdný / seznam), Přidat Agenta (formulář), Nastavení agenta /
  Úprava ActiAgenta (modal s frekvencí, Smazat agenta, Ponechat / Přenastavit).

### 2.9 Nápověda / statické stránky
- FAQ, Nápověda (mockup ceníku), interní úkol „Projít celý systém…“ (není obrazovka
  aplikace, nedoporučuji modelovat jako user-flow).

## 3. Klíčová business pravidla
- Vyhledávací počet nabídek je serverový a průběžně se přepočítává; primární tlačítko je
  během načítání neaktivní.
- Uložit hledání je bez filtrů neaktivní; shoda filtrů s uloženým ActiAgentem přepíná
  levé tlačítko patičky na ActiAgent.
- Nepřihlášený uživatel vždy prochází přihlášením/registrací s return linkem na původní akci.
- Odpověď je zamýšlená atomická (celá/nic), ale screenshoty naznačují možný částečný stav
  při selhání uploadu příloh — rozhodnout před implementací.
- Zrušení účtu je soft-delete (uspání) s obnovou do 30 dnů přihlášením.
- Systémové e-maily nelze vypnout; marketingové/funkční lze přepínat.

## 4. Hlavní průběhy (kroková mapa)
1. **Najít a odpovědět**: Home → Hledání (filtry) → Výpis → Detail → Odpověď → Odeslání →
   Potvrzení; větve: Přihlášení/Registrace, modaly Zavolat/Možnosti/Sdílení/Nahlásit,
   prázdný/málo výsledků.
2. **Uložit hledání / ActiAgent**: Hledání → Uložit hledání → Přihlášení/Registrace →
   Nastavení ActiAgenta → Seznam ActiAgentů → Nastavení/Úprava/Smazání.
3. **Můj účet**: Rozcestník → Kontaktní údaje / Nastavení účtu → E-maily / Zařízení /
   Změna e-mailu / Změna hesla / Zrušení účtu; Zprávy; Profil uchazeče.
4. **Historie odpovědí**: Rozcestník → Historie odpovědí → Detail odpovědi → Změna stavu.

## 5. Otevřené rozpory (top)
- Atomické odeslání odpovědi vs. screenshot chybového stavu (částečné odeslání).
- Terminologie stavů odpovědí (Stav nabídky vs. Stav náboru; Nevybraný vs. Nenastoupil).
- Editovatelnost e-mailu v kontaktních údajích vs. vázanost e-mailu na účet.
- Různé názvy/labely tlačítek (Zapamatovat si mě vs. Zůstat přihlášen/a; Přenastavit vs.
  Ponechat agenta; Uložit / Přenastavit; různá diakritika a překlepy v zadání).
- Chybějící screenshoty: změna e-mailu, změna hesla, zrušení účtu, profil uchazeče, FAQ.
- Nekonzistentní demo počty nabídek a data ve screenshotech; starší vs. novější patičky.

Plný seznam 52 stránek a všech rozporů: `CONTRADICTIONS.md` a `notes/pages/public/**`.
