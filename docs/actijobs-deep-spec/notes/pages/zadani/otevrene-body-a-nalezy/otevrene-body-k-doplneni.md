# Otevřené body k doplnění

- **ID:** `zadani/otevrene-body-a-nalezy/otevrene-body-k-doplneni`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/otevrene-body-a-nalezy/page/otevrene-body-k-doplneni
- **Důvěryhodnost:** vysoká – textový souhrn nedodělků (stav k datům 26. 11., 30. 11., 1. 12., 9. 12., 11. 12., 14. 12., 17. 12. a 18. 12. 2026), bez screenshotů; jde o meta-dokumentaci, ne obrazovku aplikace.

## Shrnutí
Souhrnná stránka (kapitola 7) míst, která v zadání nemají definovanou funkcionalitu / chybí k nim podklady, rozdělená podle aplikací Business, Public a Admin a dále tematicky. Slouží jako backlog mezer dokumentace: co je hotové, co čeká na zadání a jaké textové vady je potřeba opravit. Není to UI.

## Aktéři a oprávnění
- Čtenář dokumentace / produktový analytik / vývojář / AI agent. Není to uživatelská role v aplikaci.

## Obrazovky a stavy
- Žádné screenshoty.
- Členění: `7. Otevřené body k doplnění` → `ActiJobs.Business` (+ „Firmy a subjekty – zbývá opravit“), `ActiJobs.Public` (+ „Public – zbývá doplnit“), `ActiJobs.Admin` (Zprávy, Státy, Banky, Měny a měnové kurzy, Uchazeči, Tikety, Události, Nabídky (Business), Inzertní profily, Obecné, Inzerenti, Navigace adminu, Profese, Ze zadání – otevřené body).

## Uživatelský průběh (kroky)
- Není user-flow; jde o evidenci otevřených bodů. Obsah:

**ActiJobs.Business**
- Události – chybí funkcionalita.
- Zprávy – chybí funkcionalita.
- Firmy a subjekty – zpracováno; 7 stránek s 25 obrázky.
- Nastavení účtu – chybí odkazy (změna hesla, změna e-mailu, notifikace, zařízení, zrušení účtu).
- *Firmy a subjekty – zbývá opravit (texty):* „Firmu nebylo možé ověřit“ (možné), „Ičo“ (IČO), „Přidejte si Vaší další firmu“ (svou), „zvlášt“ (zvlášť), „jmenem“ (jménem), „Potvrzuji že“ (čárka), „Ziskoví subjekt“ vs „Ziskový“.

**ActiJobs.Public**
- Zadání je rozpracované přímo u jednotlivých obrazovek na polici Public – samostatná stránka se zadáním už neexistuje.
- *Public – zbývá doplnit:* Rozcestník Public – přidat položku Zprávy.

**ActiJobs.Admin**
- Objednávky – chybí funkcionalita.
- Tikety – stránky a odkazy doplněny; zbývá Přidání další firmy (chybí podklad) a Nápověda u Převzetí již zaregistrované firmy.
- Promokódy – chybí odkazy.
- Zprávy – založena kniha a stránka, čeká na podklady.
- Inzerce – zpracováno; 8 stránek s 19 obrázky.
- Uchazeči – zpracováno; 5 stránek s 7 obrázky.
- Služby – založena kniha se stránkami Členství, ActiBony, Typy inzercí, Ceníky a Inzerce; obsah čeká na zadání.
- Nastavení → Smluvní dokumenty, Hostované služby – CRON – čeká na zadání.
- Datové zdroje – založena kapitola se stránkami Profese, Seznamy, Firmy a Nabídky; obsah čeká na zadání.
- Nastavení → Dokumenty, Lokalizace a Státy – zpracováno; u Států hotovo 10 stránek s 39 obrázky.
- Nastavení → Banky – zpracováno; 4 stránky s 13 obrázky.
- Nastavení → Měny a Měnové kurzy – zpracováno; 5 stránek s 10 obrázky.
- *Zprávy – zbývá dořešit:* Mazání zpráv k odeslání – není dořešené, jak smazat nebo odvolat zprávu zařazenou k odeslání před jejím odesláním.
- *Státy – zbývá doplnit (stav k 30. 11. 2026):* Přidat stát – chybí obrazovka formuláře (v mockupu jen tlačítko); API služby – chybí potvrzení a výsledek po zapnutí služby (doloženo jen vypnutí); Fakturační údaje – chybí plný formulář pro přidání (plný formulář je jen jako Úprava; přidání končí potvrzením s údaji ACTIUNIT s.r.o.); Měna – v podkladech text prázdného stavu „Zatím zde není žádná měna“, ale není k němu screenshot; Výchozí jazyk – text prázdného stavu „Zatím zde není žádný jazyk“, ale není k němu screenshot.
- *Banky – drobnosti k opravě (stav k 30. 11. 2026):* Smazání banky – titulek výsledné obrazovky zůstává „Úprava banky“ a hláška „Úprava údajů banky byla smazána“ (vhodnější „Smazání banky“ a „Banka byla smazána“); Kod banky – doplnit diakritiku („Kód banky“); Potvrzení úpravy – „Opravdu si přejete přidat úpravu údajů banky ?“ přeformulovat a odstranit mezeru před otazníkem; Mezera před otazníkem – také u „Opravdu si přejete přidat tuto banku ?“; Velikost písmen – sjednotit „Air Bank“ / „Air bank“ a „Nova Bank“ / „Nova bank“; Stát – sjednotit „Česká republika“ / „Česká Republika“; Název mockupu – „Smazání banky copy“ (dvojitá mezera a „copy“); Tlačítko – zvážit sjednocení „Přidat položku“ a „Nová banka“; Validace formuláře – chybí chybové stavy pro povinná pole a případné duplicity kódu banky.
- *Měny a měnové kurzy – zbývá doplnit (stav k 30. 11. 2026):* Validace měn – chybí chybové stavy (duplicitní měna, neplatný kód); Měnové kurzy – chybí chybový stav při neúspěšném uložení nebo aktualizaci z API; Rozcestník – placeholder „Něco, Něco atp.“ u Hostovaných služeb a chybný popis „Měny – Název, Kód, SWIFT“.
- *Uchazeči – zbývá doplnit (stav k 1. 12. 2026):* Prázdný stav Odpovědí – chybí stav pro uchazeče bez odpovědí (v Historii odpovědí doložen je); Prázdné stavy Uložených nabídek a ActiAgentů – doloženy jsou jen plné stavy.
- *Tikety – zbývá doplnit (stav k 26. 11. 2026):* Přidání další firmy – chybí podklad/mockup, stránka zatím není vytvořená; Převzetí již zaregistrované firmy – chybí dokončená Nápověda, zbytek stránky je hotový.
- *Události – zbývá dořešit (stav k 26. 11. 2026):* Zablokování nabídky – není jasné, zda zablokování nabídky z Admin tiketu Nahlášený inzerát vytváří samostatnou Business událost, nebo se v Událostech projeví jinak. Dořešit s kolegou.
- *Nabídky (Business):* Možnosti podle stavu nabídky (Aktivní, Neaktivní, Koncept, Blokované) – chybí odkazy; Jednotlivé kroky průvodce vytvořením nabídky – chybí odkazy.
- *Inzertní profily:* Nově zpracovaná kapitola: Inzertní profily (návrh). Otevřené otázky jsou na konci stránky Detail a v Stavy a pravidla.
- *Obecné:* AiDevBoard – není součástí zadání, ale je doporučený nástroj; Zadání v Google Docs – po převodu do BookStacku označit jako archiv.
- *Inzerenti – zbývá doplnit (11. 12. 2026):* Členství – chybí podklad 02. - Detail - Členství, stránka je zatím placeholder; Historie účtu – chybí obrazovka historie (tlačítko Historie je v podkladech pouze u stavu Neověřený); Potvrzení akcí – chybí dialogy pro Ověřit, Odblokovat, Obnovit, Zablokovat účet a Smazat účet; Hledání – chybí stav žádné výsledky; Zadání 6.3 – je zastaralé: popisuje záložky, ale mockupy mají jednostránkový detail s menu Možnosti; Peněženka je nyní ActiBony, Firmy jsou Subjekty, chybí Odpovědi a Objednávky a faktury; Inzertní profily – chybí stav, kdy k profilu existuje tiket (úprava názvu je popsaná v Business); Nabídky – detail nabídky je shodný s knihou Inzerce; chybí prázdný stav seznamu; Odpovědi – chybí prázdný stav; počty v tabelech jsou v mockupu stejné; Fakturace – chybí potvrzení ověření ověřovacím kódem a výsledek ověření; Uživatelé – chybí editace práv a potvrzení změny práv.
- *Navigace adminu – zbývá doplnit (14. 12. 2026):* Levé menu – doložen jen stav s aktivní položkou Nastavení; chybí hover, klávesová navigace, responzivita a viditelnost podle rolí; Rozcestníky – chybí prázdný nebo chybový stav; v podkladech jsou jen plné seznamy.
- *Profese – zbývá doplnit (17. 12. 2026):* Úprava názvu – doložen jen formulář; chybí potvrzení a výsledková zpráva (u ostatních akcí jsou).
- *Ze zadání – otevřené body (18. 12. 2026):* Business – Homepage a přihlášení – popis není v podkladech rozpracovaný; Business – Nastavení účtu – chybí podklad pro změnu hesla a změnu e-mailu; Business – Banky, Měny, Kurzy – otázka ze zadání, zda data tahat z API; Admin – Homepage – obsah dashboardu (KPI, souhrny, moduly) je otevřený, návrh je na vývoji.

## Formuláře, pole a tabulky
- Žádné formuláře. Evidence otevřených bodů po aplikacích a tématech (viz výše).

## Pravidla a validace
- Jde o seznam mezer/vad k doplnění – žádná aplikační validační pravidla. Z textu vyplývají dílčí požadavky na opravy (překlepy, mezery před otazníky, sjednocení terminologie, chybějící chybové a prázdné stavy).

## Navigace a vazby
- Odkazy: shelve `public`, `Inzertní profily (návrh)` (kniha muj-ucet-sUe/chapter/inzertni-profily), `Detail` (muj-ucet-sUe/page/detail), `Stavy a pravidla` (muj-ucet-sUe/page/stavy-a-pravidla).
- Související: `Nálezy z dokumentace` (otevrene-body-a-nalezy/nalezy-z-dokumentace), `Pravidla spolupráce a dokumentace`.
- Propojení na konkrétní kapitoly/stránky: Služby (Členství, ActiBony, Typy inzercí, Ceníky, Inzerce), Datové zdroje (Profese, Seznamy, Firmy, Nabídky), Nastavení (Smluvní dokumenty, Hostované služby – CRON, Státy, Banky, Měny, Měnové kurzy, Dokumenty, Lokalizace), Navigace adminu, Inzerenti, Tikety, Události, Nabídky (Business), Inzertní profily, Profese.

## Data a entity
- **Otevřený bod / mezera**: aplikace (Business/Public/Admin), téma/modul, stav (chybí funkcionalita / chybí podklad / čeká na zadání / chybí validace / textová oprava), datum zápisu, vlastník/poznámka.
- Napříč: Inzerent (Členství, Historie účtu, Uživatelé, Fakturace, Odpovědi, Nabídky, Inzertní profily), Tikety, Události, Nabídky, Státy/Banky/Měny/Kurzy, Rozcestníky, Levé menu.

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- Stránka je sama souhrnem otevřených otázek; klíčové produktové nejasnosti k rozhodnutí:
  - Události: vzniká při zablokování nabídky z Admin tiketu `Nahlášený inzerát` samostatná Business událost, nebo se projeví jinak?
  - Zprávy: jak smazat/odvolat zprávu zařazenou k odeslání před jejím odesláním?
  - Business: tahat Banky/Měny/Kurzy z API? Obsah Admin dashboardu (KPI, souhrny, moduly) je otevřený, návrh ve vývoji; Business Homepage a přihlášení nedopracované.
  - Datové zdroje: stránky Profese, Seznamy, Firmy, Nabídky čekají na zadání (pozn.: kapitola Datové zdroje je jinde zmíněna jako „zpracováno“ pro Státy/Banky/Měny, ale Datové zdroje samotné čekají).
  - Inzerenti: zadání 6.3 je zastaralé (záložky vs jednostránkový detail s menu Možnosti; Peněženka → ActiBony; Firmy → Subjekty; chybí Odpovědi a Objednávky a faktury).
  - Rozpor v názvosloví: `Promokódy` vs `Promo kódy`; `Členství – chybí podklad 02. - Detail - Členství` – může jít o detail inzerenta, ne stránku Služby Členství.
  - Některé stránky označené jako „zpracováno“ mají přesto výslovně uvedené chybějící podklady (např. Státy, Banky, Měny).

## Poznámka pro kroková vizualizace
- Není user-flow aplikace; v Brief workspace vhodné jako:
  - `Backlog mezer dokumentace` seskupený po aplikacích `Business / Public / Admin` → modul → stav (`chybí funkcionalita`, `chybí podklad`, `čeká na zadání`, `textová oprava`, `rozhodnutí`).
  - Uzel `Otevřený bod` → odkaz na cílovou stránku/modul (např. `Události – zablokování nabídky` → rozhodnutí „samostatná Business událost?“).
  - Datované snapshoty stavu (26. 11., 30. 11., 1. 12., 9. 12., 11. 12., 14. 12., 17. 12., 18. 12. 2026).

## Tooling potřeba v Atrium
- Evidence otevřených bodů/mezer s filtrem podle aplikace, modulu, stavu a data; odznak „čeká na zadání / chybí podklad / rozhodnutí“.
- Prolinkování z backlogu na příslušné stránky obrazovek a na nálezy (`Nálezy z dokumentace`).
- Přehled „co je hotové / co chybí / o čem se rozhoduje“ (stejný účel jako plánovaný AiDevBoard).
