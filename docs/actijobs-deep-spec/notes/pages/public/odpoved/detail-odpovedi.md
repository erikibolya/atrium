# Detail odpovědi

- **ID:** `public/odpoved/detail-odpovedi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/odpoved/page/detail-odpovedi
- **Důvěryhodnost:** střední – 3 screenshoty jsou detailní a čitelné, ale text je velmi stručný a v několika bodech se rozchází se screenshoty (stav „první odpověď“ vs. banner „již odpověděl/a“, vyplněné údaje už u nepřihlášeného).

## Shrnutí
Fullscreen modální okno `Odpověď` pro reakci na nabídku práce. Otevírá se z detailu nabídky tlačítkem `Odpovědět`. Obsahuje rekapitulaci nabídky (název pozice, inzerent, kontaktní osoba), modul kontaktních údajů, modul příloh a zprávy, text zprávy, souhlasy s podmínkami používání a tlačítko `Odpovědět`.

## Aktéři a oprávnění
- Uchazeč – nepřihlášený (obr. 1, 2) i přihlášený (obr. 3).
- Přihlášený uživatel: kontaktní údaje se předvyplní z profilu (text); na obr. 3 jsou zobrazeny vyplněné údaje s tlačítkem `Upravit` a bez výzvy k přihlášení.
- Nepřihlášený uživatel: kontaktní údaje může vyplnit ručně (pole formuláře), pod nimi je odkaz `Přihlásit se nebo Registrovat`; po vyplnění údajů (obr. 2) jsou údaje zobrazeny v read-only podobě s `Upravit`, ale výzva k přihlášení/registraci zůstává.
- Firma/inzerent na této obrazovce nevystupuje jako aktér.

## Obrazovky a stavy
### Stav A – Nepřihlášený uživatel, první odpověď, prázdné údaje (obrázek 1)
- Fullscreen modal: bílý panel přes celou šířku, hlavička `Odpověď` vlevo a teal kulaté zavírací X vpravo nahoře.
- Nahoře nad kartou nabídky řádek s teal čtverečkem: `Na tuto nabídku jste odpověděl/a 15.03.2023` (na obr. 1 je stejný banner jako u dalších stavů – viz rozpory).
- Karta nabídky: nadpis `Asistentka administrativy`; řádky s ikonami: `Inzerent` → `KFC` (s teal tečkou `Amrest s.r.o.` pod ním), `Kontaktní osoba` → `Evelína Zastrašená`.
- Sekce `Kontaktní údaje` (ikona karty): pole `Jméno *`, `Příjmení *`, `Email *`, `Telefon` (s výběrem předvolby – česká vlajka + šipka). Vše prázdné. Pod poli odkaz `Přihlásit se nebo Registrovat`.
- Sekce `Přílohy a zpráva` (ikona papírového kroužku/sponky):
  - `Životopis` – velký dropzone s teal `+ Přidat životopis` a šedým hintem `Přidávejte soubory do 2 MB - PDF,JPG,D`.
  - `Další přílohy` – dva dropzóny vedle sebe `+ Přidat přílohu` s hintem `Přidávejte soubory do 2 MB - PDF,JPG,D`, pod každým teal odkaz `Výběr z uložených` s ikonou seznamu.
- `Zpráva` – velké prázdné textarea.
- Sekce `Souhlasy` (ikona fajfky): text `Odesláním odpovědi souhlasíte s podmínkami používání` (odkaz teal) a pod ním GDPR/processing text: `Pro výběrové řízení na tuto pracovní pozici bude společnost Amrest a.s., IČO: 123456789, Pražská 346, 281 04, Plaňany jakožto správce, zpracovávat Vámi poskytnuté (či z veřejných zdrojů získané) osobní údaje, a to v souladu s obecným nařízením o ochraně osobních údajů (EU) 2016/679. Zpracování osobních údajů bude pro správce provádět společnost ActiUnit s.r.o., prostřednictvím svých elektronických systémů.`
- Dole uprostřed teal tlačítko `Odpovědět`.

### Stav B – Nepřihlášený uživatel, další odpověď s vybranými soubory (obrázek 2)
- Stejná hlavička i karta nabídky; kontaktní údaje jsou v read-only zobrazení: hlavička `Kontaktní údaje` s tlačítkem `Upravit` (ikona tužky) vpravo; řádky s ikonami: `Jméno a příjmení` → `František Omajda`, `Email` → `frantisek.omajda@seznam.cz`, `Telefon` → `+420 731 2569 8452`. Pod nimi stále zobrazený odkaz `Přihlásit se nebo Registrovat`.
- Sekce `Přílohy a zpráva`:
  - `Životopis`: karta souboru `Můj životopis.pdf`, `PDF - 1,5 MB`, vpravo X pro odebrání; pod ní zaškrtnutý checkbox `Uložit dokument na později`.
  - `Další přílohy`: karta `Průvodní dopis`, `PDF - 1,5 MB` s X; vedle prázdný dropzone `+ Přidat přílohu`; pod prvním slotem checkbox `Uložit dokument na později` (zaškrtnutý), pod druhým odkaz `Výběr z uložených`.
- `Zpráva` (prázdné), `Souhlasy`, tlačítko `Odpovědět`.
- Text k obrázku 2 zmiňuje „vybrané přílohy a průběh odeslání“ – průběh odesílání na obrázku není, jde jen o vybrané soubory.

### Stav C – Přihlášený uživatel, vybrané soubory (obrázek 3)
- Stejná hlavička `Odpověď` + banner `Na tuto nabídku jste odpověděl/a 15.03.2023`.
- Karta nabídky stejná (`Asistentka administrativy`, `KFC` / `Amrest s.r.o.`, `Evelína Zastrašená`).
- Kontaktní údaje read-only s `Upravit`, hodnoty `František Omajda`, `frantisek.omajda@seznam.cz`, `+420 731 2569 8452`. **Chybí** řádek `Přihlásit se nebo Registrovat` (rozdíl proti obr. 2).
- Přílohy: `Můj životopis.pdf` (PDF - 1,5 MB, X, `Uložit dokument na později` zaškrtnuto); `Další přílohy`: `Průvodní dopis` (PDF - 1,5 MB, X, `Uložit dokument na později`), vedle `+ Přidat přílohu` a `Výběr z uložených`.
- `Zpráva`, `Souhlasy` a tlačítko `Odpovědět`.

## Uživatelský průběh (kroky)
1. Na detailu nabídky klikne uchazeč na `Odpovědět` → otevře se fullscreen modální okno `Odpověď` → načte se rekapitulace nabídky (pozice, inzerent, kontaktní osoba).
2. **Nepřihlášený + první odpověď:** v `Kontaktní údaje` vidí prázdná pole `Jméno *`, `Příjmení *`, `Email *`, `Telefon` → může vyplnit ručně, nebo kliknout na `Přihlásit se nebo Registrovat` (modal Přihlášení/Registrace – viz navazující stránky) → po registraci se vrací zpět do odpovědi.
3. **Přihlášený:** systém předvyplní kontaktní údaje z profilu → uživatel může kliknout na `Upravit` → otevře se modal `Upravit kontaktní údaje` → uložením se změní údaje v odpovědi i v profilu uchazeče (dle `modul-kontaktni-udaje`).
4. **Přílohy:** uživatel klikne na `+ Přidat životopis` / `+ Přidat přílohu` → vybere soubor z počítače (PDF/JPG, max 2 MB dle hintu; skutečná karta ukazuje PDF - 1,5 MB) → soubor se zobrazí jako karta s názvem, typem, velikostí a X pro odebrání; lze zaškrtnout `Uložit dokument na později` (uloží se do profilu) → nebo klikne na `Výběr z uložených` → otevře se modal `Uložené dokumenty` → vybere dříve uložený soubor.
5. Vyplnění/ kontrola `Zpráva` (textarea).
6. Přečtení `Souhlasy` (odkaz `podmínkami používání` + GDPR text správce a zpracovatele).
7. Klik na `Odpovědět` → otevře se potvrzovací dialog `Odeslání odpovědi` (viz `proces-odeslani-odpovedi`) → potvrzení `Odeslat` → průběh odesílání → úspěch / chyba → `Zpět na výpis nabídek`.
8. Zavření celého modalu křížkem X vpravo nahoře → návrat na detail nabídky (bez odeslání).

## Formuláře, pole a tabulky
- **Kontaktní údaje (editovatelný stav):** `Jméno *` (text, povinné), `Příjmení *` (text, povinné), `Email *` (text, povinné), `Telefon` (nepovinné, výběr předvolby s vlajkou + číslo). Chybová validace e-mailu: `Na tento email je již registrovaný účet. Přihlaste se nebo použijte jiný email.` (viz modul Kontaktní údaje).
- **Kontaktní údaje (read-only stav):** `Jméno a příjmení`, `Email`, `Telefon` + tlačítko `Upravit`.
- **Přílohy:** `Životopis` (dropzone `+ Přidat životopis`), `Další přílohy` (dva sloty `+ Přidat přílohu`), odkazy `Výběr z uložených`, karta souboru (název, `PDF - 1,5 MB`, X), checkbox `Uložit dokument na později`.
- **Zpráva:** víceřádkové textové pole.
- **Souhlasy:** text s odkazem `podmínkami používání`, bez checkboxu (souhlas je implicitní odesláním).
- **Akce:** `Odpovědět` (teal, dole uprostřed), `Upravit`, `Přihlásit se nebo Registrovat`, X zavřít.

## Pravidla a validace
- `Jméno *`, `Příjmení *`, `Email *` jsou povinné (hvězdička); `Telefon` bez hvězdičky.
- Přílohy: text hintu `Přidávejte soubory do 2 MB - PDF,JPG,D`; karta souboru ukazuje formát a velikost (`PDF - 1,5 MB`).
- Dokumenty se ukládají k profilu uchazeče (`Uložit dokument na později`), ne k jednotlivé odpovědi (dle `modul-a-modalni-okna-prilohy-a-zpravy`).
- Změna kontaktních údajů v odpovědi se propisuje do profilu uchazeče (poznámka pro vývoj v `modul-kontaktni-udaje`).
- Přihlášenému se údaje předvyplní z profilu.
- Odesláním odpovědi uživatel souhlasí s podmínkami používání; správce osobních údajů je inzerující firma, zpracovatelem ActiUnit s.r.o.
- Po odeslání se odpověď nedá částečně uložit (viz `proces-odeslani-odpovedi` – v rozporu se screenshotem chyby).

## Navigace a vazby
- Vstup: detail nabídky → tlačítko `Odpovědět`.
- Modaly: `Přihlášení`, `Registrace` (odkaz `Přihlásit se nebo Registrovat`), `Upravit kontaktní údaje` (`Upravit`), `Uložené dokumenty` (`Výběr z uložených`), `Odeslání odpovědi` (`Odpovědět`).
- Související stránky: `Modul – Kontaktní údaje`, `Proces odeslání odpovědi`, `Modul a modální okna – Přílohy a zprávy`, `Modul kontaktní údaje – Přihlášení a Registrace`.
- Po úspěšném odeslání `Zpět na výpis nabídek`.

## Data a entity
- **Odpověď (reakce na nabídku):** vazba na nabídku, datum odpovědi (`15.03.2023`), stav odeslání, zpráva, přílohy, kontaktní údaje v době odpovědi.
- **Nabídka:** název pozice (`Asistentka administrativy`), inzerent (`KFC` / `Amrest s.r.o.`), kontaktní osoba (`Evelína Zastrašená`).
- **Uchazeč / profil:** jméno, příjmení, e-mail, telefon, uložené dokumenty, přihlášení.
- **Dokument/příloha:** název (`Můj životopis.pdf`, `Průvodní dopis`, `Průvodní dopis.pdf`), typ (`PDF`), velikost (`1,5 MB`), příznak `Uložit dokument na později`, příznak životopis vs. další příloha.

## Obrázky (co na nich skutečně je)
1. **Odpověď – nepřihlášený** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/24c8cebddb70ff1dda198325-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/24c8cebddb70ff1dda198325-crop.png
   - Fullscreen `Odpověď`, prázdná pole kontaktních údajů, odkaz `Přihlásit se nebo Registrovat`, prázdné dropzóny životopisu a dvou dalších příloh, `Zpráva`, `Souhlasy` (GDPR text), tlačítko `Odpovědět`. Nahoře banner `Na tuto nabídku jste odpověděl/a 15.03.2023`.
   - Potvrzuje text (kontaktní údaje s výzvou k přihlášení/registraci, přílohy, text odpovědi). **Rozchází se:** text říká „odpovídá poprvé“, ale screenshot už nese banner „Na tuto nabídku jste odpověděl/a 15.03.2023“.
2. **Odpověď – nepřihlášený, vybrané soubory** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/c50a45a0215ecdc34b81154c-fix.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/c50a45a0215ecdc34b81154c-fix.png
   - Kontaktní údaje vyplněné (`František Omajda`, e-mail, telefon) v read-only režimu s `Upravit`, ale stále s odkazem `Přihlásit se nebo Registrovat`; vybrané soubory `Můj životopis.pdf` a `Průvodní dopis` (PDF - 1,5 MB) s X a zaškrtnutým `Uložit dokument na později`; zbytek stejný.
   - **Rozchází se s textem:** text popisuje „vybrané přílohy a průběh odeslání“ – na obrázku žádný průběh odeslání není. Screenshot je „fix“ varianta.
3. **Odpověď – přihlášený, vybrané soubory** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/042bb12477ac3bc6b35a1338-crop.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/042bb12477ac3bc6b35a1338-crop.png
   - Téměř identické s obr. 2, ale **bez** řádku `Přihlásit se nebo Registrovat`; kontaktní údaje předvyplněné s `Upravit`, vybrané soubory a `Uložit dokument na později`.
   - Potvrzuje text (přihlášený uživatel, předvyplněné údaje). Detail: `Uložit dokument na později` zaškrtnuto u obou souborů; stále banner „Na tuto nabídku jste odpověděl/a 15.03.2023“.

## Rozpory a otevřené otázky
- Text u obr. 1 říká „odpovídá poprvé“, ale všechny 3 screenshoty mají nahoře banner `Na tuto nabídku jste odpověděl/a 15.03.2023` – buď jde o mockupový artefakt, nebo se banner zobrazuje i u první odpovědi (pak by text byl chybný).
- Text u obr. 2 zmiňuje „průběh odeslání“, ale obrázek zobrazuje jen vybrané soubory bez průběhu.
- Nepřihlášený uživatel s vyplněnými údaji (obr. 2) má read-only údaje + `Upravit`, ale zároveň výzvu `Přihlásit se nebo Registrovat`; není vysvětleno, odkud se údaje vzaly (uložené z předchozí odpovědi bez účtu?).
- Text zmiňuje modul „kontaktních údajů“ s odkazem na přihlášení, ale neřeší, zda lze odeslat odpověď nepřihlášený (na obr. 1 tlačítko `Odpovědět` je aktivní).
- Formát příloh v hintu `PDF,JPG,D` je nejasný (pravděpodobně PDF, JPG, DOC/DOCX?), velikost `do 2 MB` vs. reálné soubory 1,5 MB (konzistentní).
- V hlavičce stránky je X jen vizuální; text neřeší, zda se při zavření s rozepsanou odpovědí zobrazí potvrzení.

## Poznámka pro kroková vizualizace
- `Detail nabídky → Klik „Odpovědět“ → Fullscreen modal Odpověď (nepřihlášený, prázdné údaje)`.
- `Odpověď (nepřihlášený) → Klik „Přihlásit se nebo Registrovat“ → Modal Přihlášení / Registrace → Návrat do odpovědi` (dvě větve: přihlášení vs. registrace).
- `Odpověď (přihlášený) → Předvyplněné kontaktní údaje → Klik „Upravit“ → Modal Upravit kontaktní údaje → Uložit → Aktualizované údaje v odpovědi i profilu`.
- `Odpověď (nepřihlášený) → Vyplnit Jméno/Příjmení/Email/Telefon → Klik „Přihlásit se nebo Registrovat“ (volitelně)`.
- `Odpověď → Klik „+ Přidat životopis“ / „+ Přidat přílohu“ → Výběr souboru → Karta souboru + checkbox „Uložit dokument na později“`.
- `Odpověď → Klik „Výběr z uložených“ → Modal Uložené dokumenty → Vybrat dokument → Karta souboru v příloze`.
- `Odpověď → Klik „Odpovědět“ → Modal Odeslání odpovědi → Odeslat → Průběh → Úspěch/Chyba → Zpět na výpis nabídek`.
- `Odpověď → Klik X → Zavření modalu → Detail nabídky`.

## Tooling potřeba v Atrium
- Model fullscreen modalu s vnořenými modaly (přihlášení, registrace, úprava kontaktních údajů, uložené dokumenty, odeslání).
- Stavové přepínání modulu kontaktních údajů (empty/edit/read-only s `Upravit`), včetně rozdílu přihlášený/nepřihlášený.
- Upload dropzóny s omezením formátu/velikosti, karta souboru s odebráním, checkbox „Uložit dokument na později“ a napojení na knihovnu uložených dokumentů.
- Vazba na business pravidla (předvyplnění z profilu, propagace změn do profilu, GDPR text správce/zpracovatele).
