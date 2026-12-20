# Potvrzující stránka - Zvýhodnění

- **ID:** `business/nabidky-4To/potvrzujici-stranka-zvyhodneni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-zvyhodneni
- **Důvěryhodnost:** střední (screenshot potvrzuje vzhled stránky, ale znění/format data se liší od textu; text sám upozorňuje na nekonzistenci „vystavena“ vs „zvýhodněna“)

## Shrnutí
Potvrzovací (success) stránka po zvýhodnění nabídky – stejný layout jako potvrzení inzerce, jen s breadcrumbem `Zvýhodnění`. Zobrazí fajfku, hlášení o vystavení v novém režimu (PLATINUM) s datem, název pozice a tlačítko `Přejít na výpis nabídek`. Slouží jako konečný stav po dokončení zvýhodnění (po modální rekapitulaci a potvrzení `Inzerovat`).

## Aktéři a oprávnění
- Přihlášený Business uživatel (chip `frantisek.navak`), který právě potvrdil zvýhodnění (má právo utrácet ActiBony).
- Stránka je read-only potvrzení bez dalších akcí kromě přechodu na výpis nabídek.

## Obrazovky a stavy
Jediný stav – **Potvrzení zvýhodnění** (důkaz: obr. 1 `business-083-clean.png`):
- Hlavička: logo „ActiJobs“ (bez podtitulu Business), vpravo chip `frantisek.navak` + hamburger.
- Breadcrumb: `ActiJobs - Nabídky - Zvýhodnění`.
- Bílá karta: teal kruh s bílou fajfkou, text `Tato nabídka byla vystavena jako "PLATINUM" do 01.03.202` (v screenshotu je rok uříznutý/neúplný – `01.03.202`), tučný název pozice `Obchodní zástupce`, oddělená spodní část s tlačítkem `Přejít na výpis nabídek` (bílé, teal rámeček, ikona external link).
- Patička: `Stan se naším fanouškem` (Facebook), odkazy Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt, `Copyright © 2015 ActiUnit s.r.o.`, logo ActiUnit.

## Uživatelský průběh (kroky)
1. Uživatel na stránce Zvýhodnění vybere vyšší režim → `Pokračovat` → modální okno Rekapitulace zvýhodnění → `Inzerovat`.
2. Systém strhne ActiBony a provede zvýhodnění → přesměruje na tuto potvrzovací stránku → zobrazí fajfku, nový režim, datum a název pozice.
3. Klik `Přejít na výpis nabídek` → návrat na výpis nabídek.
4. Žádná jiná akce (jen patička/breadcrumb).

## Formuláře, pole a tabulky
- Bez formulářů. Texty: hlášení `Tato nabídka byla vystavena jako "<REŽIM>" do <DATUM>`, název pozice, tlačítko `Přejít na výpis nabídek`, breadcrumb `ActiJobs - Nabídky - Zvýhodnění`.

## Pravidla a validace
- Po zvýhodnění se zobrazí nový režim a datum platnosti inzerce (screenshot `do 01.03.202` – neúplné datum).
- Text upozorňuje, že hlášení má správně říkat „zvýhodněna“ místo „vystavena“ a má se sjednotit s textem v rekapitulaci; ve screenshotu je „vystavena“.
- Žádné validace na stránce.

## Navigace a vazby
- `Zvýhodnění` (Související odkaz) – stránka zvýhodnění.
- `Výpis nabídek` (tlačítko `Přejít na výpis nabídek`).
- Hlavička/patička odkazy.

## Data a entity
- Nabídka: název pozice (`Obchodní zástupce`), nový režim inzerce (`PLATINUM`), datum platnosti inzerce.
- Přihlášený uživatel (`frantisek.navak`).

## Obrázky (co na nich skutečně je)
1. **Potvrzení zvýhodnění** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-083-clean.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-083-clean.png
   Breadcrumb `ActiJobs - Nabídky - Zvýhodnění`, fajfka, text `Tato nabídka byla vystavena jako "PLATINUM" do 01.03.202`, tučné `Obchodní zástupce`, tlačítko `Přejít na výpis nabídek`, patička s copyrightem 2015.
   - Potvrzuje shodný layout s potvrzením inzerce a fakt, že hlášení říká „vystavena“.
   - Rozchází se s textem: text uvádí `Tato nabídka byla úspěšně vystavena v režimu ‚PLATINUM‘ od 01.03.2022` (chybí „úspěšně“, formát uvozovek a „od“ vs „do“, text uvádí celý rok 2022, screenshot neúplný `202`).

## Rozpory a otevřené otázky
- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.03.2022` vs `vystavena jako "PLATINUM" do 01.03.202`).
- Screenshot má uříznutý rok (`01.03.202`), pravděpodobně chyba renderu/oseknutí data – není jasné, zda je to jen screenshot, nebo reálný bug.
- Text říká „sjednotit s textem v rekapitulaci“, ale rekapitulace na screenshotu (`FSXimage.png`) mluví o „inzerovat tuto nabídku“ („Aktuální inzerát bude ukončen a znovu vystaven“), ne o zvýhodnění.
- Datum `do` vs text `od` – rozpor v interpretaci data (konec vs začátek platnosti).

## Poznámka pro krokovou vizualizaci
- `Zvýhodnění inzerce → Pokračovat → Modál Rekapitulace zvýhodnění → Inzerovat → Potvrzující stránka – Zvýhodnění (fajfka, „vystavena jako PLATINUM do …“, pozice) → Přejít na výpis nabídek → Výpis nabídek`.
- Alternativně `Rekapitulace → Zrušit → zpět na Zvýhodnění`.

## Tooling potřeba v Atrium
- Stejný success-screen vzor jako Potvrzující stránka – Inzerce, ale s breadcrumbem `Zvýhodnění` a novým režimem.
- Možnost definovat text hlášení per akce (inzerce vs zvýhodnění) a dynamicky vkládat režim + datum.
- Evidence, že zvýhodnění vede na stejnou komponentu potvrzení jako inzerce.
