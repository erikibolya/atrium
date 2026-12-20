# Tikety – Zběžná kontrola loga

- **ID:** `admin/tikety-r16/tikety-zbezna-kontrola-loga`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-zbezna-kontrola-loga
- **Důvěryhodnost:** střední – text a všech 12 mockupů jsou vzájemně konzistentní v tokách i labelech; jde ale o statické modaly bez okolní stránky (není vidět, odkud se modal otevírá) a v nápovědě je copy „důvod zablokování“, přestože stránka sama říká, že nejde o blokaci. Chybí validace prázdného důvodu smazání.

## Shrnutí
Tiket typu „Zběžná kontrola loga“ vzniká, když inzerent přidá nebo změní logo inzertního profilu. Nejde o blokaci účtu, ale o zpětnou kontrolu, zda logo odpovídá pravidlům portálu. Administrátor (řešitel) v modálním detailu prohlédne náhled loga, přečte nápovědu a tiket buď schválí, nebo zamítne se zdůvodněním (logo se smaže a inzerentovi odejde informační e-mail), případně jej předá k pozdějšímu řešení.

## Aktéři a oprávnění
- **Přihlášený administrátor / řešitel** – vidí detail tiketu, náhled loga, může tiket schválit, zamítnout, předat k řešení; v hlavičce je vidět, kdo tiket převzal („Převzal Lukáš Mára“).
- **Inzerent (původce podnětu)** – v detailu jen jako datová pole Uživatel / Email / Telefon / Inzerent / Název profilu; sám tiket neřeší. Dostává informační e-mail při zamítnutí.
- **Nepřihlášený** – nemá přístup (admin sekce).
- Konkrétní role (admin vs řešitel) ani důsledky změny stavu na profil nejsou na stránce specifikované.

## Obrazovky a stavy
Všechny obrazovky jsou modální okna s bílým pozadím, zaoblenými rohy, titulkem „Zběžná kontrola loga“ vlevo nahoře, podtitulkem stavu/kroku pod ním a kruhovým teal tlačítkem s bílým X vpravo nahoře. Patička je světle šedá s tlačítky.

1. **Detail tiketu – stav „Přiřazený“** (obr. 1, 9; detailně ověřeno na obr. 1)
   - Podtitul „Zběžná kontrola nově přidaného loga“ s šedou tečkou.
   - Řádky s ikonami: „Číslo události“ `#0000006` (teal), „Stav“ chip „Přiřazený“ (světle modrý/modrofialový), „Vytvořeno“ `01.02.2025 - 11:32`, „Převzal“ `Lukáš Mára`.
   - Blok uživatele: „Uživatel“ `František Omáčka`, „Email“ `frantisek.omacka@amrest.cz`, „Telefon“ `+420 752 569 852`, „Inzerent“ `Amrest a.s.` (teal odkaz), „Název profilu“ `Amrest a.s.`.
   - Sekce „Logo“ (šedý pruh nadpisu) s bílou kartou náhledu loga AmRest (žluto-červený plamínek + černý text AmRest).
   - Dole: malé bílé tlačítko s ikonou „i“ (nápověda) a velké teal tlačítko „Zpracovat“.
2. **Detail tiketu – stav „V řešení“** (obr. 10)
   - Stejný layout jako Přiřazený, jen chip Stav je světle fialový „V řešení“. Tlačítka dole zůstávají „i“ + „Zpracovat“ (tiket je stále zpracovatelný).
3. **Nápověda** (obr. 2)
   - Klik na „i“/detail nápovědy: titulek „Zběžná kontrola loga“, podtitul „Nápověda“.
   - Text: „**Řešení:** Prohlédni si logo a vyhodnoť jestli je v pořádku v rámci našich pravidel“; „**Rozhodnutí:** 1. Pokud je logo v pořádku v rámci našich pravidel tiket schval; 2. Pokud logo není v pořádku v rámci našich pravidel tak tiket zamítni a napiš důvod zablokování“.
   - Dole tlačítko „Zpět“.
4. **Zpracování tiketu** (obr. 3)
   - Klik na „Zpracovat“: podtitul „Zpracovat“, tři řádky-akce oddělené linkami: „**Schválit** / Logo je v pořádku“, „**Zamítnout** / Smazat logo“, „**Předat k řešení** / Vyřešit později“. Dole „Zpět“.
5. **Důvod smazání loga** (obr. 4)
   - Krok po volbě „Zamítnout“: podtitul „Důvod“, label „Důvod smazání loga“, velká textarea s placeholderem „Napiš důvod smazání loga“. Dole „Zpět“ a teal „Pokračovat“.
6. **Potvrzení schválení** (obr. 5)
   - Podtitul „Souhrn“; uprostřed „Opravdu si přejete schválit tento tiket ?“, `#0000006`, bordó text „Logo je v pořádku“. Dole „Zpět“ a teal „Schválit“.
7. **Hotovo – schváleno** (obr. 6)
   - Zelený check v kruhu, „Tento tiket byl úspěšně schválen“, `#0000006`, dole teal „Ok“.
8. **Potvrzení zamítnutí** (obr. 7)
   - Podtitul „Souhrn“; „Opravdu si přejete zamítnout tento tiket ?“, `#0000006`, bordó „Logo bude smazáno a inzerentovi bude odeslán informační email“; sekce „Důvod smazání loga“ s vyplněným textem „Nové logo obsahuje erotický symbol“. Dole „Zpět“ a teal „Zamítnout“.
9. **Hotovo – zamítnuto** (obr. 8)
   - Zelený check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, dole „Ok“.
10. **Vyřízený – schváleno** (obr. 11)
    - Podtitul „Logo je v pořádku“ s teal tečkou; Stav: chip „✓ Schváleno“ (teal) + chip „✓ Vyřízeno“ (šedý); přibyl řádek „Vyřízeno“ `03.02.2025 - 01:14`; stejná pole uživatele i náhled loga. Dole jen bílé tlačítko „Zavřít“ (bez „i“ a „Zpracovat“).
11. **Vyřízený – zamítnuto** (obr. 12)
    - Podtitul „Logo bylo smazáno“ s červenou tečkou a pod ním šedý text důvodu „Nové logo obsahuje erotický symbol“; Stav: chip „✕ Zamítnuto“ (červeno-růžový) + „✓ Vyřízeno“ (šedý); řádek „Vyřízeno“ `03.02.2025 - 01:14`. Dole „Zavřít“.
    - Pozn.: náhled loga je zobrazený i u zamítnutého tiketu (mockup).

## Uživatelský průběh (kroky)
1. Systém vytvoří tiket „Zběžná kontrola loga“ → tiket je přiřazen řešiteli (stav „Přiřazený“, vidět „Převzal“) → admin otevře detail tiketu (obr. 1/9).
2. Admin klikne na „i“ → Nápověda s pravidly (Řešení + Rozhodnutí) → „Zpět“ zpět na detail (obr. 2).
3. Admin klikne „Zpracovat“ → nabídka tří možností: Schválit / Zamítnout / Předat k řešení (obr. 3).
4. **Větev Schválit:** → Souhrn „Opravdu si přejete schválit tento tiket ?“ + „Logo je v pořádku“ → klik „Schválit“ → Hotovo „Tento tiket byl úspěšně schválen“ → „Ok“ → detail ve stavu Vyřízený – schváleno (chipy Schváleno + Vyřízeno, datum Vyřízeno, jen „Zavřít“) (obr. 5 → 6 → 11). „Zpět“ na souhrnu vrací o krok zpět.
5. **Větev Zamítnout:** → krok „Důvod“ s textarea „Důvod smazání loga“ → „Pokračovat“ → Souhrn „Opravdu si přejete zamítnout tento tiket ?“ + hláška „Logo bude smazáno a inzerentovi bude odeslán informační email“ + zobrazený důvod → klik „Zamítnout“ → Hotovo „Tento tiket byl úspěšně zamítnut“ → „Ok“ → detail ve stavu Vyřízený – zamítnuto (chipy Zamítnuto + Vyřízeno, podtitul „Logo bylo smazáno“ + důvod) (obr. 4 → 7 → 8 → 12). „Zpět“ na důvodu vrací na výběr akce, „Zpět“ na souhrnu na důvod.
6. **Větev Předat k řešení:** → tiket přejde do stavu „V řešení“ (chip V řešení), detail zůstává se tlačítky „i“ + „Zpracovat“ (obr. 10); později lze znovu otevřít „Zpracovat“ a dokončit schválení/zamítnutí.
7. Po vyřízení detail zobrazuje jen „Zavřít“ (obr. 11, 12); náhled loga zůstává.

## Formuláře, pole a tabulky
- **Detail tiketu (read-only):** Číslo události, Stav (chip), Vytvořeno (datum + čas), Vyřízeno (jen po vyřízení), Převzal, Uživatel, Email, Telefon, Inzerent (odkaz), Název profilu, Logo (náhled obrázku).
- **Nápověda:** statický text, jen tlačítko Zpět.
- **Zpracování:** výběr jedné ze 3 akcí (řádky s titulkem a popisem).
- **Důvod smazání loga:** label „Důvod smazání loga“, víceřádkové textové pole, placeholder „Napiš důvod smazání loga“; tlačítka Zpět / Pokračovat.
- **Potvrzení:** read-only souhrn (otázka, číslo tiketu, důvod/hláška), tlačítka Zpět / Schválit nebo Zpět / Zamítnout.
- **Hotovo:** ikona check, text, číslo tiketu, tlačítko Ok.
- **Vyřízený detail:** stejná pole + řádek „Vyřízeno“, chipy stavu, tlačítko Zavřít.

## Pravidla a validace
- Tiket vzniká při přidání nebo změně loga inzerentem; jde o zpětnou kontrolu, ne blokaci.
- Schválení = logo je v pořádku (logo zůstává); zamítnutí = logo bude smazáno + inzerent dostane informační e-mail; předání k řešení = vyřešit později (stav „V řešení“).
- Stavový automat: Přiřazený → V řešení (nebo rovnou vyřízení akcí) → Vyřízený – schváleno / Vyřízený – zamítnuto. Vyřízené tiktety jsou readonly (jen Zavřít).
- Při zamítnutí se vyplňuje „Důvod smazání loga“ (příklad: logo obsahuje erotický symbol). Povinnost pole není v textu výslovně potvrzena ani demonstrovaná validační hláškou.
- Datum/čas formát `DD.MM.YYYY - HH:MM`; číslo tiketu `#0000006`.
- Řešitel je vidět v detailu („Převzal“).

## Navigace a vazby
- Otevírá se z knihy Tikety (související stránky: **Tikety – Obecné**, **Tikety – Výpis tiketů**, **Tikety – Inzerent**).
- V detailu je odkaz na inzerenta `Amrest a.s.` (teal, pravděpodobně detail inzerenta – neověřeno na této stránce).
- Modální stack: Detail → Nápověda / Zpracování → Důvod → Souhrn → Hotovo → zpět na Detail.

## Data a entity
- **Tiket:** číslo (`#0000006`), typ „Zběžná kontrola loga“, stav (Přiřazený / V řešení / Vyřízený – schváleno / Vyřízený – zamítnuto), vytvořeno, vyřízeno, převzal (řešitel), důvod smazání loga.
- **Uživatel:** jméno, e-mail, telefon.
- **Inzerent / inzertní profil:** název (Amrest a.s.), logo (náhled).
- **Notifikace:** informační e-mail inzerentovi při zamítnutí (obsah e-mailu není na stránce).

## Obrázky (co na nich skutečně je)
Všechny lokální soubory leží v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/`, URL mají tvar `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/<soubor>`.
1. **Detail tiketu Zběžná kontrola loga** – `admin-tikety-zb-loga-detail.png` – modal detailu ve stavu Přiřazený (Číslo události #0000006, Převzal Lukáš Mára, Uživatel František Omáčka, firma Amrest a.s., náhled loga AmRest, tlačítka „i“ a „Zpracovat“). Potvrzuje text.
2. **Nápověda k tiketu Zběžná kontrola loga** – `admin-tikety-zb-loga-napoveda.png` – modal Nápověda s textem Řešení/Rozhodnutí a tlačítkem Zpět. Potvrzuje text; rozchází se v tom, že mluví o „důvodu zablokování“, ačkoli jde o smazání loga (ne blokaci účtu).
3. **Zpracování tiketu Zběžná kontrola loga** – `admin-tikety-zb-loga-zpracovani.png` – nabídka Schválit / Zamítnout / Předat k řešení + Zpět. Potvrzuje text.
4. **Důvod smazání loga** – `admin-tikety-zb-loga-duvod.png` – modal „Důvod“ s prázdnou textareou „Napiš důvod smazání loga“, Zpět / Pokračovat. Potvrzuje text.
5. **Potvrzení schválení loga** – `admin-tikety-zb-loga-schvaleno-potvrzeni.png` – Souhrn „Opravdu si přejete schválit tento tiket ?“ #0000006, „Logo je v pořádku“, Zpět / Schválit. Potvrzuje text.
6. **Tiket Zběžná kontrola loga byl úspěšně schválen** – `admin-tikety-zb-loga-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“ #0000006, Ok. Potvrzuje text.
7. **Zamítnutí loga** – `admin-tikety-zb-loga-zamitnuti.png` – Souhrn zamítnutí s hláškou o smazání a e-mailu, vyplněný důvod „Nové logo obsahuje erotický symbol“, Zpět / Zamítnout. Potvrzuje text.
8. **Tiket Zběžná kontrola loga byl úspěšně zamítnut** – `admin-tikety-zb-loga-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“ #0000006, Ok. Potvrzuje text.
9. **Tiket Zběžná kontrola loga - Přiřazený** – `admin-tikety-zb-loga-stav-prirazeny.png` – detail se chipem Přiřazený, i + Zpracovat. Potvrzuje text.
10. **Tiket Zběžná kontrola loga - V řešení** – `admin-tikety-zb-loga-stav-v-reseni.png` – detail s fialovým chipem V řešení, Převzal Lukáš Mára, i + Zpracovat. Potvrzuje text.
11. **Tiket Zběžná kontrola loga - Vyřízený, schváleno** – `admin-tikety-zb-loga-stav-schvaleno.png` – podtitul „Logo je v pořádku“, chipy ✓ Schváleno + ✓ Vyřízeno, řádek Vyřízeno `03.02.2025 - 01:14`, náhled loga, jen Zavřít. Potvrzuje text.
12. **Tiket Zběžná kontrola loga - Vyřízený, zamítnuto** – `admin-tikety-zb-loga-stav-zamitnuto.png` – podtitul „Logo bylo smazáno“ + „Nové logo obsahuje erotický symbol“, chipy ✕ Zamítnuto + ✓ Vyřízeno, Vyřízeno `03.02.2025 - 01:14`, náhled loga, jen Zavřít. Potvrzuje text.

## Rozpory a otevřené otázky
- **„Důvod zablokování“ vs smazání loga:** Nápověda na obr. 2 i text říkají „napiš důvod zablokování“, ale stránka sama deklaruje „Nejde o blokaci“ a mluví o smazání loga (pole „Důvod smazání loga“). Pravděpodobně starší copy.
- **Povinnost důvodu smazání:** text říká „Při zamítnutí se vyplňuje Důvod smazání loga“, ale není doložená validace prázdného pole ani chybová hláška.
- **Odkud se modal otevírá:** všechny screenshoty jsou jen modaly bez okolní stránky; není vidět řádek ve výpisu tiketů ani tlačítko na otevření (patrně z „Tikety – Výpis tiketů“).
- **Předat k řešení:** není doloženo, zda akce vyžaduje potvrzení ani zda mění řešitele; screenshot V řešení ukazuje stejného řešitele.
- **Náhled loga u zamítnutého tiketu:** na obr. 12 je logo stále zobrazené, i když text říká „Logo bylo smazáno“; není jasné, zda jde jen o historický náhled.
- **Bez okolního admin layoutu** (sidebar/header) není zřejmé, zda jde o modal nad výpisem tiketů nebo samostatnou stránku; X v pravém horním rohu.

## Poznámka pro krokovou vizualizaci
- `Tikety – Výpis tiketů` → (vznik tiketu: inzerent přidá/změní logo) → `Detail tiketu – Zběžná kontrola loga [Přiřazený]` (uzel s náhledem loga a poli Číslo události/Stav/Převzal/Uživatel/Inzerent/Název profilu).
- Z detailu 2 hrany: `Detail` → `Nápověda (i)` → `Zpět` → `Detail`; `Detail` → `Zpracovat` → `Nabídka akcí (Schválit / Zamítnout / Předat k řešení)`.
- `Nabídka akcí` → `Schválit` → `Souhrn schválení` → `Schválit` → `Hotovo: tiket úspěšně schválen` → `Ok` → `Detail [Vyřízený – Schváleno + Vyřízeno]` → `Zavřít`.
- `Nabídka akcí` → `Zamítnout` → `Důvod smazání loga (textarea)` → `Pokračovat` → `Souhrn zamítnutí (upozornění na smazání + e-mail)` → `Zamítnout` → `Hotovo: tiket úspěšně zamítnut` → `Ok` → `Detail [Vyřízený – Zamítnuto + Vyřízeno, podtitul Logo bylo smazáno + důvod]` → `Zavřít`.
- `Nabídka akcí` → `Předat k řešení` → `Detail [V řešení]` (stále i + Zpracovat) → `Zpracovat` → … (navazuje na schvalovací/zamítací větev).
- Zpět-hrany: `Souhrn` → `Zpět` → předchozí krok (`Důvod` / `Nabídka akcí`); `Důvod` → `Zpět` → `Nabídka akcí`; `Nápověda` → `Zpět` → `Detail`.

## Tooling potřeba v Atrium
- Model modálního wizardu nad tiketem: stohy modálů (detail → nápověda / akční menu → formulář důvodu → souhrn → výsledek), sdílený layout s titulkem, podtitulkem a X.
- Stavový automat tiketu s chipy (Přiřazený / V řešení / Schváleno / Zamítnuto / Vyřízeno) a podmíněnými patičkovými tlačítky (i + Zpracovat vs jen Zavřít).
- Náhled obrázku (logo) v detailu, read-only pole s ikonami, datum+čas, odkaz na inzerenta, textarea důvodu s placeholderem, validační/disabled stavy tlačítek.
- Knihovní vazby na související stránky Tikety a evidence e-mailové notifikace jako vedlejší efekt akce.
