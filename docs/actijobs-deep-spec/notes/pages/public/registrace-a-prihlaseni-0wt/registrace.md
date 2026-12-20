# Registrace

- **ID:** `public/registrace-a-prihlaseni-0wt/registrace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/registrace
- **Důvěryhodnost:** vysoká – text i dva screenshoty (formulář + odesláno) si odpovídají; drobné rozpory jen ve formulaci (checkbox, 6místný kód).

## Shrnutí
Registrace uchazeče o práci na veřejném portálu ActiJobs. Uživatel zadá e-mail, heslo (dvakrát), potvrdí obchodní podmínky a odešle registraci, případně se zaregistruje přes Google/Facebook/LinkedIn. Po odeslání systém zobrazí potvrzení, že na e-mail odeslal odkaz pro potvrzení registrace.

## Aktéři a oprávnění
- Nepřihlášený návštěvník (uchazeč) – vidí a používá celou stránku.
- Přihlášený uživatel – v hlavičce vidí tlačítko „Přihlášení“ (resp. odkaz na přihlášení), patička nabízí „Přihlášení“; stránka registrace je určena nepřihlášeným.
- Firma – v hlavičce/patičce odkaz „Pro firmy“ (jiná část portálu), žádná oprávnění k registraci uchazeče.

## Obrazovky a stavy
### 1. Formulář registrace (obr. 1)
- Hlavička: logo „ActiJobs“ (vlevo), vpravo zelená/tyrkysová tlačítka „Přihlášení“ (s ikonou), „Pro firmy“ (orámované, ikona budovy) a hamburger menu.
- Drobečková navigace: `ActiJobs › Registrace uchazeče`.
- Bílá karta na světle šedém pozadí, rozdělená na 2 sloupce:
  - **Levý sloupec** – nadpis „Registrace uchazeče“, oddělovač tečkovanou linkou, podnadpis „Po přihlášení můžete :“ a seznam 7 výhod se zelenými fajfkami v kroužku: „Ukládat oblíbené nabídky práce“, „Vytvořit si ActiAgenty kteří za Vás hledají nabídky práce“, „Ukládat ActiAgenty přímo z vašeho hledání“, „Nechat se od ActiAgenta upozornit na nové pracovní nabídky“, „Máte předvyplněné údaje pro každou odpověď na pracovní nabídku“, „Ukládat dokumenty jako je Váš životopis“, „Přikládat uložené dokumenty k odpovědi na pracovní nabídku“.
  - **Pravý sloupec** – tři social tlačítka (modré „f“, červené „G“, modré „in“), oddělovač „Nebo“, pole „Váš e-mail *“ (vyplněno `petrpracant@seznam.cz`), „Heslo *“ (tečkované), „Heslo znovu *“ (tečkované), zaškrtnutý checkbox „Souhlasím s obchodníma podmínkama“, plné tyrkysové tlačítko „Registrovat“, oddělovač „Máte již účet ?“, orámované tlačítko „Přihlásit se“, text „Hledáte zaměstnance ? Přejděte na stránku pro firmy“ (odkaz tyrkysově).
- Patička: zelený obláček „Pro firmy“ + odkazy „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Kontakt“; ikony Facebook a Instagram; „Copyright © 2015 ActiUnit s.r.o“.

### 2. Registrace odeslána (obr. 2)
- Stejná hlavička, drobečková navigace i levá karta s výhodami.
- Pravý sloupec karty: zelený kruh s fajfkou, text „Na Váš email jsme odeslali odkaz pro potvrzení registrace“ a pod ním tučně `petrpracant@seznam.cz`. Žádná pole, jen potvrzení.
- Patička stejná jako u obr. 1.

## Uživatelský průběh (kroky)
1. Uživatel otevře stránku Registrace → systém zobrazí formulář s levým panelem výhod a pravým panelem social loginu + e-mail/heslo.
2. Uživatel vyplní `Váš e-mail`, `Heslo`, `Heslo znovu` → hodnoty se maskují.
3. Uživatel zaškrtne „Souhlasím s obchodníma podmínkama“ (výchozí stav na obrázku je zaškrtnuto).
4. Uživatel klikne „Registrovat“ → systém odešle registraci a přepne pravý panel na stav „Registrace odeslána“ s textem „Na Váš email jsme odeslali odkaz pro potvrzení registrace“ a zobrazeným e-mailem.
5. (Podle textu) Uživatel ověří e-mail odkazem (případně 6místným kódem – poznámka pro vývoj) → dostane se na stránku s potvrzením účtu a výběrem, kam chce přejít (stejně jako u dokončení firemní registrace).
6. Větve:
   - Klik na social tlačítko f/G/in → registrace přes Google / Facebook / LinkedIn (text).
   - Uživatel již účet má → klik „Přihlásit se“ → stránka Přihlášení.
   - Firma → klik „Přejděte na stránku pro firmy“ nebo „Pro firmy“ → firemní část portálu.

## Formuláře, pole a tabulky
| Pole | Povinné | Typ / chování |
|---|---|---|
| Social login f / G / in | – | tlačítka poskytovatelů (Google, Facebook, LinkedIn) |
| Váš e-mail * | ano | e-mail, placeholder v registraci není vidět (na přihlášení „napište váš email“) |
| Heslo * | ano | heslo, maskované tečkami |
| Heslo znovu * | ano | kontrola shody s Heslem (v textu jen pole, pravidlo shody je implikované) |
| Souhlasím s obchodníma podmínkama | ano (odeslání) | checkbox; na screenshotu zaškrtnutý |
| Registrovat | – | submit tlačítko (plná tyrkysová) |

## Pravidla a validace
- Registrace uchazeče vyžaduje e-mail, heslo, heslo znovu a souhlas s obchodními podmínkami (hvězdičky u polí; text „potvrzením obchodních podmínek“).
- Po odeslání přijde e-mail s odkazem na potvrzení v kombinaci s 6místným kódem; uživatel si může vybrat, jak se verifikuje (pouze poznámka pro vývoj, na screenshotu není).
- Po ověření e-mailu následuje stránka s potvrzením účtu a výběrem dalšího cíle (stejně jako u dokončení firemní registrace).
- Social login je alternativní cesta ke klasické registraci.

## Navigace a vazby
- Hlavička: logo ActiJobs (domů), „Přihlášení“ → stránka Přihlášení, „Pro firmy“ → firemní portál, hamburger menu.
- Formulář: „Přihlásit se“ → Přihlášení; „Přejděte na stránku pro firmy“ → firemní portál; social tlačítka → OAuth poskytovatel.
- Patička: Pro firmy, Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Kontakt; Facebook/Instagram.
- Související stránka: Přihlášení (`public/registrace-a-prihlaseni-0wt/prihlaseni`).

## Data a entity
- Uchazeč (uživatelský účet): e-mail, heslo (hash), souhlas s obchodními podmínkami, stav ověření e-mailu.
- Ověřovací token / odkaz a 6místný kód (vázaný na e-mail).
- Seznam výhod účtu (statický UI obsah).

## Obrázky (co na nich skutečně je)
1. **Registrace uchazeče** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/dP7image.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/dP7image.png
   - Celá stránka registrace: hlavička, drobečky, karta 2 sloupců, vyplněný e-mail `petrpracant@seznam.cz`, maskovaná hesla, zaškrtnutý checkbox „Souhlasím s obchodníma podmínkama“, tlačítka Registrovat/Přihlásit se, patička. Potvrzuje text; liší se přesná formulace checkboxu (text: „potvrzením obchodních podmínek“, screenshot: „Souhlasím s obchodníma podmínkama“).
2. **Registrace uchazeče – odesláno** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/Gmtimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/Gmtimage.png
   - Stav po odeslání: zelená fajfka v kruhu, „Na Váš email jsme odeslali odkaz pro potvrzení registrace“ + `petrpracant@seznam.cz`. Potvrzuje text. Nezobrazuje 6místný kód ani výběr dalšího kroku (to je jen v poznámce pro vývoj).

## Rozpory a otevřené otázky
- Text: checkbox „potvrzením obchodních podmínek“ vs. screenshot „Souhlasím s obchodníma podmínkama“; screenshot navíc ukazuje zaškrtnutý stav.
- 6místný kód a výběr způsobu verifikace nejsou na žádném screenshotu – pouze poznámka pro vývoj; otázka, zda je to už implementované, nebo budoucí požadavek.
- Stránka „potvrzení účtu a výběr kam přejít“ není vyfocená; odkazuje na „dokončení firemní registrace“, což je mimo tento batch.
- Placeholder e-mailu v registraci není na screenshotu vidět (na přihlášení ano).
- Nejsou vidět validační chybové stavy (prázdné pole, neshoda hesel, neplatný e-mail, nezaškrtnutý souhlas).

## Poznámka pro krokovou vizualizaci
Uzly: `Registrace (formulář)` → [social] → `OAuth Google/Facebook/LinkedIn`; [submit] → `Registrace odeslána`; odkazy: `Registrace` → `Přihlášení`, `Registrace` → `Pro firmy`.
Hrany: `Registrace` — klik „Registrovat“ (validace e-mail/hesla/souhlasu) → `Registrace odeslána`; `Registrace odeslána` — ověření e-mailu (odkaz / 6místný kód) → `Potvrzení účtu + výběr cíle` (mimo tuto stránku); `Registrace` — „Přihlásit se“ → `Přihlášení`; `Registrace` — „Přejděte na stránku pro firmy“ → `Firemní portál`.

## Tooling potřeba v Atrium
- Model auth obrazovek (layout 2 sloupců: benefit panel + formulář), social login tlačítka, stav „odesláno“ s e-mailem.
- Validace formuláře (povinná pole, shoda hesel, checkbox podmínek) a chybové stavy.
- Vazby na Přihlášení a firemní portál; přepínání stavů bez reloadu (potvrzení nahradí formulář).
