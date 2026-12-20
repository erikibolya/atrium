# Homepage a přihlášení

- **ID:** `business/predstrankapro-firmy-a-home/homepage-a-prihlaseni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/homepage-a-prihlaseni
- **Důvěryhodnost:** nízká – stránka nemá žádný screenshot (0 obrázků) a text je pouze dvě věty; obsah homepage a přihlášení pro firmy není v podkladech rozpracovaný.

## Shrnutí
Místo pro specifikaci **homepage a přihlášení pro firmy** (Business portál). Text výslovně uvádí, že popis homepage a přihlášení není v podkladech rozpracovaný. Do spuštění projektu běží na business stránce odpočet – viz stránka Předstránka. Jediný odkaz směřuje na Předstránku.

## Aktéři a oprávnění
- Firma / firemní uživatel (nepřihlášený i přihlášený) – cílová skupina Business portálu.
- Konkrétní oprávnění a chování přihlášení nejsou v textu ani na obrázcích specifikována.
- Do spuštění projektu: na business stránce běží odpočet (Předstránka) – veřejná předstránka pro firmy.
- Pro přihlašovací chybové stavy (deaktivovaný uživatel, blokovaný účet, účet bez platného členství) existují mockupy v knize Speciální stavy (`uzivatel-nema-prava`, obr. 12–14, na stránce „Přihlášení uchazeče“).

## Obrazovky a stavy
- **Žádné screenshoty** – stránka nemá obrázky, nelze popsat layout, barvy, komponenty ani stavy.
- Textově jediný definovaný stav: **do spuštění projektu běží na business stránce odpočet** → stav odpovídá obrazovce Předstránka (hero s odpočtem, registrace firmy, ceník, výhody, FAQ – viz `business/predstrankapro-firmy-a-home/predstranka`, obr. `business-020-clean.png`).
- Homepage po spuštění / přihlášení pro firmy: **nespecifikováno** (text: „popis homepage a přihlášení není v podkladech rozpracovaný“).
- Přihlášení firmy: nespecifikováno (žádný screenshot, žádné labely polí, žádný popis modalů).

## Uživatelský průběh (kroky)
1. Firma navštíví business vstupní bod před spuštěním projektu → zobrazí se odpočet (Předstránka) → viz `business/predstrankapro-firmy-a-home/predstranka`.
2. Klik na odkaz Předstránka (v textu stránky) → přechod na Předstránku.
3. Přihlášení firmy: krok bez specifikace (na Předstránce je v hlavičce tlačítko „Přihlášení“; cíl není na této stránce popsán).
4. Po spuštění projektu / po přihlášení: cílový stav není v podkladech definován (pravděpodobně Home firemního účtu dle dalších stránek knihy – aktivní/neaktivní/pozastavené členství – ale není to na této stránce potvrzeno).

## Formuláře, pole a tabulky
- Žádné – stránka neobsahuje žádný formulář, pole ani tabulku.
- Přihlašovací formulář firmy není specifikován (žádné labely, validace, chybové hlášky).

## Pravidla a validace
- Text: „Stav: popis homepage a přihlášení není v podkladech rozpracovaný.“
- „Do spuštění projektu běží na business stránce odpočet – viz Předstránka.“
- Žádná další business pravidla, validace ani stavový automat nejsou uvedeny.

## Navigace a vazby
- **Předstránka** – https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/predstranka (jediný odkaz na stránce, v sekci Související i v textu).
- Business vstupní bod před spuštěním → Předstránka (odpočet).
- Přihlášení firmy → cíl nespecifikován.
- Související stránky v knize: Předstránka (předstránka, `business-020-clean.png`), Pro firmy, Aktivní/Neaktivní/Pozastavené členství – pohled administrátora, Aktivní členství – pohled uživatele.

## Data a entity
- Žádné konkrétní entity nejsou na této stránce definovány.
- Kontextově: firma (registrace, přihlášení), odpočet do spuštění projektu (sdílený serverový čas – viz Předstránka), členství firmy (aktivní/neaktivní/pozastavené – viz ostatní stránky knihy).

## Obrázky (co na nich skutečně je)
- **Stránka neobsahuje žádné obrázky** (0 obrázků, žádný contact sheet). Nelze ověřit žádné UI prvky, texty ani layout.
- Chybí screenshot homepage pro firmy i přihlašovací obrazovky pro firmy; veškeré tvrzení o vzhledu by bylo vymyšlené.

## Rozpory a otevřené otázky
- **Chybí obrázek** – stránka je zcela bez screenshotů; text sám přiznává, že podklad není rozpracovaný.
- Otevřené otázky:
  - Jak vypadá business homepage po spuštění projektu (rozcestník, landing, přihlášení)?
  - Jak vypadá přihlašovací formulář pro firmy (pole, labely, zapomenuté heslo, „zůstat přihlášen“, registrace, chybové stavy)?
  - Je přihlášení pro firmy oddělené od „Přihlášení uchazeče“? (Mockupy v `uzivatel-nema-prava` obr. 12–14 používají stránku „Přihlášení uchazeče“ pro chybové stavy účtu.)
  - Kam vede přihlášení firmy (Home firemního účtu ve stavu aktivní/neaktivní/pozastavené členství)?
  - Je odpočet na business homepage totožný s Předstránkou, nebo je mezi nimi rozdíl?

## Poznámka pro kroková vizualizace
- `Business vstup (před spuštěním)` → `Předstránka s odpočtem` (existující obrazovka dle `predstranka`).
- `Předstránka` → [Přihlášení] → `Business přihlášení` (obsah nespecifikován – placeholder uzel „Přihlášení firemního účtu (TBD)“).
- `Business přihlášení` → [úspěch] → `Home firemního účtu` (aktivní / neaktivní / pozastavené členství – dle dalších stránek knihy, zde nepotvrzeno).
- `Business přihlášení` → [chyba: deaktivován / blokován / bez členství] → chybové modaly (dle `uzivatel-nema-prava`, obr. 12–14, pokud platí i pro firmy).
- `Business homepage po spuštění` → uzel „TBD – není v podkladech“ (nedoporučuje se vizualizovat jako hotovou obrazovku).

## Tooling potřeba v Atrium
- Evidence „TBD / chybí podklad“ pro stránky bez screenshotů a s nedostatečným popisem (zobrazit ve spec workspace jako neúplné, ne domýšlet UI).
- Vazba na Předstránku (sdílený odpočet) a na stavy firemního účtu (aktivní/neaktivní/pozastavené členství).
- Placeholder uzel pro přihlášení firmy, který lze později doplnit o skutečný screenshot/specifikaci.
- Oddělení přihlášení uchazeče vs. firmy (ověřit, zda chybové modaly v `uzivatel-nema-prava` patří firmám nebo uchazečům).
