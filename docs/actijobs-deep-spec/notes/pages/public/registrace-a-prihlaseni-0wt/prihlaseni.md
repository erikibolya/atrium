# Přihlášení

- **ID:** `public/registrace-a-prihlaseni-0wt/prihlaseni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace-a-prihlaseni-0wt/page/prihlaseni
- **Důvěryhodnost:** vysoká – text i jediný screenshot sedí; drobné rozpory v názvu checkboxu a placeholderu pole Heslo.

## Shrnutí
Přihlášení uchazeče e-mailem a heslem nebo přes Google/Facebook/LinkedIn. Po přihlášení se uživatel vrací na stránku, ze které přihlášení vyvolal (return link). Stránka vlevo vysvětluje výhody účtu, vpravo obsahuje přihlašovací formulář.

## Aktéři a oprávnění
- Nepřihlášený návštěvník (uchazeč) – hlavní uživatel stránky.
- Přihlášený uživatel – může se odhlásit / jít na účet (zde jen hlavní tlačítko „Přihlášení“).
- Firma – odkaz „Pro firmy“ v hlavičce (firemní portál).

## Obrazovky a stavy
### Přihlášení uchazeče (obr. 1)
- Hlavička: logo „ActiJobs“ vlevo; vpravo plné tyrkysové tlačítko „Přihlášení“ s ikonou, orámované tlačítko „Pro firmy“ s ikonou budovy, hamburger menu.
- Drobečková navigace: `ActiJobs › Přihlášení uchazeče`.
- Bílá karta na světle šedém pozadí, 2 sloupce:
  - **Levý sloupec** – nadpis „Přihlášení uchazeče“, tečkovaný oddělovač, „Po přihlášení můžete :“ + 7 výhod se zelenými fajfkami (stejný seznam jako u registrace): Ukládat oblíbené nabídky práce; Vytvořit si ActiAgenty kteří za Vás hledají nabídky práce; Ukládat ActiAgenty přímo z vašeho hledání; Nechat se od ActiAgenta upozornit na nové pracovní nabídky; Máte předvyplněné údaje pro každou odpověď na pracovní nabídku; Ukládat dokumenty jako je Váš životopis; Přikládat uložené dokumenty k odpovědi na pracovní nabídku.
  - **Pravý sloupec** – social tlačítka „f“ (modrá), „G“ (červená), „in“ (modrá); oddělovač „Nebo“; pole „Váš e-mail *“ s placeholderem „napište váš email“; pole „Heslo *“ s placeholderem „napište váš email“ (zjevná kopírovací chyba v mockupu); řádek s checkboxem „Zůstat přihlášen/a“ vlevo a odkazem „Zapomenuté heslo“ vpravo; plné tyrkysové tlačítko „Přihlásit“; oddělovač „Nemáte ještě účet ?“; orámované tlačítko „Registrace“; text „Hledáte zaměstnance ? Přejděte na stránku pro firmy“.
- Patička: odkazy „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Kontakt“; ikony Facebook, Instagram; „Copyright © 2015 ActiUnit s.r.o“. (Oproti registraci zde chybí zelený obláček „Pro firmy“.)

## Uživatelský průběh (kroky)
1. Uživatel je přesměrován na Přihlášení (např. z Home klikem na „přihlaste“) → systém zobrazí formulář a případně si pamatuje return link.
2. Uživatel zadá „Váš e-mail“ a „Heslo“.
3. Volitelně zaškrtne „Zůstat přihlášen/a“ → prodloužená session (implikováno názvem).
4. Uživatel klikne „Přihlásit“ → při úspěchu se vrací na stránku, ze které přihlášení vyvolal (return link).
5. Větve:
   - Klik social f/G/in → přihlášení přes Google/Facebook/LinkedIn.
   - Klik „Zapomenuté heslo“ → obnova hesla (cíl není na stránce specifikován).
   - Klik „Registrace“ (tlačítko nebo odkaz v patičce) → stránka Registrace.
   - „Přejděte na stránku pro firmy“ / „Pro firmy“ → firemní portál.

## Formuláře, pole a tabulky
| Pole | Povinné | Typ / chování |
|---|---|---|
| Social f / G / in | – | přihlášení přes poskytovatele |
| Váš e-mail * | ano | e-mail, placeholder „napište váš email“ |
| Heslo * | ano | heslo, placeholder „napište váš email“ (chyba mockupu) |
| Zůstat přihlášen/a | ne | checkbox, výchozí zaškrtnutý na screenshotu |
| Zapomenuté heslo | – | odkaz vpravo od checkboxu |
| Přihlásit | – | submit, plné tyrkysové tlačítko |
| Registrace | – | orámované tlačítko pod oddělovačem „Nemáte ještě účet ?“ |

## Pravidla a validace
- Přihlášení e-mailem a heslem; alternativně social login (Google, Facebook, LinkedIn).
- Po úspěšném přihlášení návrat na původní stránku (return link).
- Konkrétní chybové hlášky (špatné heslo, neexistující e-mail, neověřený účet) nejsou na stránce ani na screenshotu – otevřená otázka.

## Navigace a vazby
- Hlavička: logo → Home; „Přihlášení“ (aktuální stránka); „Pro firmy“ → firemní portál; hamburger menu.
- Formulář: „Zapomenuté heslo“ → obnova hesla; „Registrace“ → `public/registrace-a-prihlaseni-0wt/registrace`; „Přejděte na stránku pro firmy“ → firemní portál.
- Patička: Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Kontakt.

## Data a entity
- Uchazeč (e-mail, heslo, příznak trvalého přihlášení / session).
- Return URL (stránka, odkud bylo přihlášení vyvoláno).
- Externí identity Google/Facebook/LinkedIn.

## Obrázky (co na nich skutečně je)
1. **Přihlášení uchazeče** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/VHdimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/VHdimage.png
   - Kompletní stránka přihlášení: hlavička, drobečky, karta se 7 výhodami vlevo, social tlačítka a formulář vpravo, checkbox „Zůstat přihlášen/a“, odkaz „Zapomenuté heslo“, tlačítka „Přihlásit“ a „Registrace“, text pro firmy a patička. Potvrzuje text až na název checkboxu (text „Zapamatovat si mě“ vs. screenshot „Zůstat přihlášen/a“) a placeholder pole Heslo („napište váš email“).

## Rozpory a otevřené otázky
- Text uvádí volbu „Zapamatovat si mě“, screenshot ukazuje „Zůstat přihlášen/a“ – pravděpodobně novější UI/screenshot než text.
- Placeholder pole „Heslo“ je na screenshotu chybně „napište váš email“ (stejný jako e-mail).
- Chybí screenshot stavů: chyba validace, zapomenuté heslo, social login flow, návrat po přihlášení.
- Text říká „vlevo přehled výhod účtu“ – nadpis vlevo je „Přihlášení uchazeče“.
- V patičce přihlášení chybí tlačítko „Pro firmy“, které je na screenshotu registrace – možná nekonzistence mockupů.

## Poznámka pro krokovou vizualizaci
Uzly: `Home / chráněná akce (nepřihlášený)` → `Přihlášení` → `Původní stránka (return link)`; větve: `Social login (Google/Facebook/LinkedIn)`, `Zapomenuté heslo`, `Registrace`.
Hrany: `Přihlášení` — „Přihlásit“ (validace) → `Return link cíl`; `Přihlášení` — „Registrace“ → `Registrace`; `Přihlášení` — social tlačítko → `OAuth`; `Přihlášení` — „Zapomenuté heslo“ → `Obnova hesla`; `Přihlášení` — „Přejděte na stránku pro firmy“ → `Firemní portál`.

## Tooling potřeba v Atrium
- Stejný auth layout jako registrace (benefit panel + formulář), return-link chování, checkbox „Zůstat přihlášen/a“, odkaz na obnovu hesla.
- Model social login tlačítek a přesměrování; validace a chybové stavy přihlášení.
