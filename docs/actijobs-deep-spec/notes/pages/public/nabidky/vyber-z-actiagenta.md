# Výběr z ActiAgenta

- **ID:** `public/nabidky/vyber-z-actiagenta`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky/page/vyber-z-actiagenta
- **Důvěryhodnost:** střední — stránka má jedinou větu textu a jeden screenshot; přesný ovládací prvek „Zobrazit v okně ActiAgenta“ na screenshotu není (screenshot zachycuje výsledný výpis s hlavičkou uloženého agenta).

## Shrnutí
Stránka popisuje přechod z ActiAgenta do výpisu nabídek: „Po kliknutí na Zobrazit v okně ActiAgenta se uživatel přesměruje na výpis nabídek se zadanými filtry.“ Screenshot dokládá výsledný stav – výpis nabídek s hlavičkou uloženého hledání (název profesí + parametry), tlačítkem „✓ Actiagent“, tlačítkem „Upravit hledání“, informací „Toto hledání je uloženo jako agent.“ a odkazem „Zobrazit ActiAgenty >“.

## Aktéři a oprávnění
- **Přihlášený uchazeč** (na screenshotu hlavička se uživatelem „frantisek.novak“, zvonek s badge „10“ a hamburger menu). ActiAgent je vázán na účet, proto nepřihlášený tento stav nevidí.
- Admin/firma nevystupují.

## Obrazovky a stavy
### Výpis nabídek s aktivním uloženým agentem (obr. 1)
- **Header:** logo ActiJobs (kruhová teal/černá ikona + teal text), vpravo zvonek s maroon badge „10“, hamburger menu a uživatelská pilulka s ikonou osoby a jménem „frantisek.novak“.
- **Breadcrumb:** domeček „- Nabídky“ na světlém pásu.
- **Hlavička hledání (světlý pás):** centrovaně tučný nadpis „Asistentka, Recepční, Administrativní pracovník, Referent“; pod ním šedý řádek parametrů „Od 25 000,Kč, Jihlava + 25km, Velké mezíříčí + 25km, Od 25 000 Kč, Plný úvazek, Pracovní smlouva,řčo“ (text působí jako testovací/placeholder data).
- **Tlačítka:** vlevo bílé outlined tlačítko s teal fajfkou „Actiagent“ (stav uloženého agenta), vpravo teal tlačítko „Upravit hledání“ s ikonou filtrů.
- **Info řádek:** „Toto hledání je uloženo jako agent.“ (šedě, s malou ikonou), pod ním odkaz „Zobrazit ActiAgenty >“ (teal).
- **Meta řádek výpisu:** vlevo „35 697 nabídek“, vpravo outlined select „Podle relevance“ s ikonou řazení.
- **Karty nabídek (8 viditelných):** bílé řádky s oddělovači, vlevo teal název pozice, řádky s ikonami (lokalita/Online, „Vyžaduje cestování“, firma, mzda), vpravo logo firmy, štítky „tip“ / „Horká nabídka“, šedý čas „Přidáno dnes/včera/12.01.2023“, hvězda. Karty: „Asistentka Ředitelky“ (Veleslavínova 8, Praha; Invia a.s.; 35 000 - 45 000 Kč / měsíc; tip, Horká nabídka; logo invia), „Řidič nákladního vozu“ (Praha; Vyžaduje cestování: Německo, Belgie, Holandsko; Česká Pošta n.p.; 40 000 Kč / měsíc; tip, Horká nabídka; logo Česká pošta; **vyplněná teal hvězda**), „Kurýr pro rozvoz jídla“ (Praha; Vyžaduje cestování: Česká Republika; Pizza Hut a.s.; 25 000 Kč / měsíc; Přidáno dnes; logo Pizza Hut), „Řidič vozu skupiny C“ (Praha; Vyžaduje cestování: Česká Republika; Motoran s.r.o.; 35 000 - 45 000 Kč / měsíc; Přidáno včera), „Šéfkuchař“ (Praha; Pizza Hut a.s.; 30 000 - 45 000 Kč / měsíc; tip, Horká nabídka; logo Pizza Hut), „Vkládání dat PC“ (Online/Z domova; Motoran s.r.o.; 160 Kč / hodina; Přidáno včera), „Programátor PHP“ (Online/Z domova; Motoran s.r.o.; 45 000 Kč / měsíc; Přidáno včera), „Truhlář“ (Ostrovní 25, Praha 1; Motoran s.r.o.; 28 000 Kč / měsíc; Přidáno 12.01.2023).
- **Stránkování:** „< 1 / 892 >“ (prostřední aktivní tlačítko teal).
- **Fanoušek:** „Stan se naším fanouškem“ s modrou FB ikonou.
- **Footer:** teal pilulka „Pro firmy“, odkazy „Přihlášení“, „Registrace“, „Podmínky užívání“, „Vložit nabídku“, „Obchodní podmínky“, „Provozovatel“, „Kontakt“; „Copyright © 2015 ActiUnit s.r.o.“ a logo ActiUnit.

## Uživatelský průběh (kroky)
1. Přihlášený uživatel otevře ActiAgenta (modální okno „ActiAgenti“ / stránka ActiAgenti) a klikne na **„Zobrazit“** (v okně ActiAgenta) → systém ho přesměruje na **výpis nabídek se zadanými filtry** daného agenta.
2. Výpis zobrazí hlavičku s názvem profesí a parametry agenta, tlačítko **„✓ Actiagent“**, tlačítko **„Upravit hledání“**, hlášku **„Toto hledání je uloženo jako agent.“** a odkaz **„Zobrazit ActiAgenty >“**.
3. Uživatel může: kliknout na kartu nabídky → detail nabídky (modal / samostatná stránka); přepnout řazení „Podle relevance“; stránkovat „< 1 / 892 >“; uložit hvězdičkou (aktivní teal hvězda); otevřít „Upravit hledání“; otevřít „Zobrazit ActiAgenty >“; otevřít zvonek (10 notifikací); otevřít uživatelské menu.

## Formuláře, pole a tabulky
- Žádný formulář; ovládací prvky obrazovky:
  - Select řazení „Podle relevance“ (s ikonou).
  - Tlačítko „✓ Actiagent“ (bílé, outlined, teal text).
  - Tlačítko „Upravit hledání“ (teal, ikona filtrů).
  - Odkaz „Zobrazit ActiAgenty >“.
  - Tlačítka stránkování „< 1 / 892 >“.
  - Hvězdička u karty (plná teal = uloženo, prázdná = neuloženo).
  - Zvonek s badge „10“, uživatelská pilulka „frantisek.novak“, hamburger.

## Pravidla a validace
- Klik na „Zobrazit“ u ActiAgenta přesměruje na výpis se **zadanými filtry** agenta.
- Stránka je jen pro přihlášeného uživatele (zobrazený uživatel v hlavičce).
- Hlavička výpisu zobrazuje název agenta složený z profesí + parametry hledání.

## Navigace a vazby
- Zdroj: modální okno / stránka **ActiAgenti** (tlačítko „Zobrazit“).
- Cíl: **Výpis** nabídek s filtry agenta.
- Z výpisu dále: **Detail – v modálním okně**, **Detail – na stránce**, **Upravit hledání**, **Zobrazit ActiAgenty >**, uživatelský účet.

## Data a entity
- **ActiAgent** – uložené hledání: název (profese), parametry (mzda od, lokalita + vzdálenost, úvazek, smluvní vztah…), příznak uložení, notifikace.
- **Nabídka** – pozice, lokalita/Online, cestování, firma, logo, mzda + jednotka, štítky (tip, Horká nabídka), čas přidání, oblíbenost (hvězda).
- Uchazeč (přihlášený), notifikace (badge zvonku „10“).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — „Výběr z ActiAgenta.png“** — `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/dd84c69ebbfa8618b7944361-crop.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/dd84c69ebbfa8618b7944361-crop.png
  - Celá stránka výpisu po přihlášení: header se zvonkem „10“ a uživatelem „frantisek.novak“, breadcrumb „- Nabídky“, hlavička agenta „Asistentka, Recepční, Administrativní pracovník, Referent“ + řádek parametrů (s placeholder textem „Velké mezíříčí“, „řčo“), tlačítka „✓ Actiagent“ a „Upravit hledání“, text „Toto hledání je uloženo jako agent.“, odkaz „Zobrazit ActiAgenty >“, „35 697 nabídek“, řazení „Podle relevance“, 8 karet, stránkování „1 / 892“, FB řádek, footer.
  - **Potvrzuje** text v tom, že uživatel je na výpisu nabídek s filtry agenta a je přihlášený; **nedokládá** samotné tlačítko „Zobrazit“ v okně ActiAgenta (to na obrázku není).

## Rozpory a otevřené otázky
- Text mluví o „Zobrazit v okně ActiAgenta“; na screenshotu je jen výsledný výpis s tlačítkem „✓ Actiagent“ a odkazem „Zobrazit ActiAgenty >“. Přesná podoba a umístění tlačítka „Zobrazit“ nejsou doloženy (pravděpodobně v modálu „ActiAgenti“ / na stránce ActiAgenti).
- Počet „35 697 nabídek“ je shodný s výchozím výpisem „Všechny nabídky práce“ (obr. 3 na stránce Výpis) – není jasné, zda byly filtry agenta v screenshotu skutečně aplikované, nebo jde jen o demo data.
- Řádek parametrů obsahuje zjevně testovací text („Velké mezíříčí“, „Od 25 000,Kč“, „,řčo“) – nelze z něj odvodit standardní formátování parametrů.
- Karta „Řidič nákladního vozu“ má vyplněnou teal hvězdu – odpovídá uložené nabídce přihlášeného uživatele.

## Poznámka pro kroková vizualizace
- `Modální okno / stránka ActiAgenti` → výběr agenta → klik `Zobrazit` → `Výpis nabídek s filtry agenta` (hlavička s názvem + parametry, tlačítko `✓ Actiagent`, `Upravit hledání`, `Toto hledání je uloženo jako agent.`, `Zobrazit ActiAgenty >`).
- Z výpisu: `karta nabídky` → `Detail nabídky`; `Upravit hledání` → editace filtrů; `Zobrazit ActiAgenty >` → `ActiAgenti`; `hvězda` → uložení nabídky; `stránkování` → další strana.

## Tooling potřeba v Atrium
- Cross-page přechod z přehledu agentů do výpisu s předvyplněnými filtry (návaznost dat: agent → filtry → výsledky).
- Hlavička „aktivní uložený agent“ s tlačítkem stavu (✓ Actiagent) a odkazem na správu agentů.
- Karty nabídek a řazení/stránkování jako sdílené komponenty výpisu.
