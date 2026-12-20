# Projít celý systém a udělat nápovědy kromě ceníku a tiketů

- **ID:** `public/napoveda-a-faq/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/projit-cely-system-a-udelat-napovedy-krome-ceniku-a-tiketu
- **Důvěryhodnost:** vysoká co do obsahu stránky (je krátká a jednoznačná), ale **nízká jako produktová specifikace** – nejde o obrazovku aplikace, nýbrž o interní úkolový záznam bez popisu, bez obrazovky a bez uživatelského chování

## Shrnutí
Toto není obrazovka aplikace ActiJobs, ale interní úkol/issue: „Projít celý systém a udělat nápovědy kromě ceníku a tiketů“ z projektu **ActiJobs / Lukáš úkoly**, stav **otevřeno**, bez popisu, migrováno z Vikunji (task ID 178). Z produktového hlediska pouze naznačuje, že v systému mají být doplněny nápovědy napříč systémem s výjimkou ceníku a tiketů.

## Aktéři a oprávnění
- Interní řešitel/člen týmu (Lukášovy úkoly) – zadání úkolu.
- Žádný koncový uživatel aplikace zde nevystupuje; oprávnění nejsou řešena.

## Obrazovky a stavy
- **Žádná obrazovka aplikace.** Dokument má hlavičku s metadaty:
  - `Projekt: ActiJobs / Lukáš úkoly`
  - `Stav: otevřeno`
  - Sekce `Popis`: „Bez popisu.“
  - Sekce `Původ`: „Migrováno z Vikunji, task ID 178.“
- Žádné screenshoty (0 obrázků), žádný layout, komponenty ani stavy aplikace.

## Uživatelský průběh (kroky)
- Není uživatelský průběh aplikace. Jediný „tok“ je interní úkolový stav: `otevřeno` (založeno migrací z Vikunji, task ID 178), bez dalších kroků.
- Z názvu lze odvodit budoucí pracovní náplň: projít celý systém a vytvořit nápovědy ke všem částem kromě ceníku a tiketů (bez dalších detailů).

## Formuláře, pole a tabulky
- Žádné.

## Pravidla a validace
- Žádná business pravidla.
- Z názvu vyplývá rozsah: nápovědy se mají udělat pro celý systém **kromě ceníku a tiketů** (ceník a tikety jsou vyjmuty – pravděpodobně mají vlastní nápovědu nebo se neřeší).

## Navigace a vazby
- Kontext: kniha **Nápověda a FAQ** (shelf public), ale obsahem jde o interní úkol, ne o uživatelskou nápovědu.
- Související produktové stránky knihy: **Nápověda** (ceník členství / ActiBony) a **FAQ** (neúplný screen-spec) – s tímto úkolem sdílí knihu, ale nejsou na něj přímo odkazované.

## Data a entity
- **Úkol (task)**: název, projekt (`ActiJobs / Lukáš úkoly`), stav (`otevřeno`), popis (prázdný), původ (`Vikunji`, task ID `178`).

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky (0 obrázků, žádný contact sheet).

## Rozpory a otevřené otázky
- Není to produktová specifikace – chybí popis, rozsah jednotlivých nápověd, forma (tooltip, modální okno, stránka, text v UI) i cílové obrazovky.
- Není známo, co přesně znamená „kromě ceníku a tiketů“ (které moduly jsou vynechané a proč).
- Není jasné, zda úkol patří do produktové dokumentace ActiJobs (shelf public), nebo jde o omylem zařazený interní task.
- Chybí jakýkoli termín, zodpovědná osoba nebo odkaz na tiket.

## Poznámka pro krokovou vizualizaci
- Nedoporučuje se zahrnout jako uzel uživatelského flow aplikace.
- Pokud má být vidět v přehledu, zařadit jako samostatnou kartu „Interní úkol (mimo UI): Projít systém a doplnit nápovědy (mimo ceník a tikety), stav otevřeno“ s poznámkou „migrováno z Vikunji, task 178“, bez hran na obrazovky.

## Tooling potřeba v Atrium
- Rozlišení mezi obrazovkovou specifikací a interním úkolem/poznámkou (typ dokumentu = task/issue), aby se task nezobrazoval jako obrazovka ve user-flow.
- Evidence stavu úkolu (`otevřeno`) a zdroje (Vikunji task ID) a možnost zařadit do gap-listu „chybí nápovědy v systému“.
