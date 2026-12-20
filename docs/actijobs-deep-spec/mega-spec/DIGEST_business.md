# Digest business (128 stránek)

Strukturované výtahy z poznámek (shrnutí, průběh, pravidla, rozpory) pro rychlou syntézu. Plné poznámky jsou v `notes/pages/`.


## Registrace (`business/registrace/registrace`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/registrace · důvěryhodnost: nízká — stránka nemá žádný screenshot (text sám uvádí `!!DOPLNIT!! Obrazový podklad pro tuto obrazovku v knize chybí`) a popis formuláře je jen jeden odstavec.

**Shrnutí**
Vstupní bod registrace firmy (inzerenta) na portál ActiJobs. Uchazeč/firma zadá e-mail a heslo, odsouhlasí obchodní podmínky a odešle formulář; systém pošle na e-mail zprávu s odkazem na potvrzení účtu a dokončení registrace. Do potvrzení e-mailu je účet veden jako nedokončený.


**Uživatelský průběh**
1. Uživatel otevře vstupní registraci firmy → zobrazí se formulář Registrace (e-mail, heslo, souhlas s obchodními podmínkami, tlačítko registrovat) → vyplní údaje.
2. Uživatel odešle formulář → systém založí nedokončený účet a odešle e-mail se zprávou a odkazem na potvrzení účtu a dokončení registrace → uživatel musí otevřít odkaz v e-mailu.
3. Otevření odkazu z e-mailu → přechod na dokončení registrace (základní údaje – stát a IČO; viz `business/registrace/vyplneni-statu-a-ica`).
4. Větev s neplatným/expiravaným odkazem → speciální stav „Registrační odkaz již není platný“ (viz `business/specialni-stavy/registracni-odkaz-jiz-neni-platny`), i když tato stránka na něj přímo neodkazuje.
5. Validace formuláře (formát e-mailu, síla/opakování hesla, povinnost souhlasu) nejsou v textu uvedeny — nutno doplnit.


**Pravidla**
- Po odeslání přijde e-mail s odkazem na potvrzení účtu a dokončení registrace.
- Do potvrzení e-mailu je účet „nedokončený“.
- Další pravidla (existence e-mailu, unikátnost, expirace odkazu, minimální délka hesla) nejsou uvedena.


**Rozpory**
- Chybí screenshot i přesný popis layoutu (hlavička, patička, pole, labely, tlačítko, chybové hlášky).
- Není uvedeno, zda je odkaz zasílán okamžitě, jeho platnost ani co se stane při opakované registraci stejného e-mailu.
- Není popsáno, zda formulář obsahuje potvrzení hesla, captcha, výběr jazyka apod.
- Není doloženo, kam přesně vede odkaz z e-mailu (zda na `vyplneni-statu-a-ica`).


## Vyplnění státu a iča (`business/registrace/vyplneni-statu-a-ica`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/vyplneni-statu-a-ica · důvěryhodnost: střední — dva čisté screenshoty (základní stav + modal) potvrzují formulář, ale text popisuje modal a levý panel odlišně a chybí stav po odeslání i chybový stav API.

**Shrnutí**
První krok dokončení registrace firmy: výběr státu a zadání IČO subjektu, za který chce firma inzerovat. Po odeslání se IČO dotazem ověřuje v rejstříku a podle výsledku vzniká stav „Společnost byla nalezena“, „Společnost nebyla nalezena“ nebo „Společnost byla již zaregistrována“ (viz navazující stránky). Stránka umožňuje stát změnit v modalu a při selhání API zobrazit chybovou hlášku formuláře.


**Uživatelský průběh**
1. Uživatel otevře krok dokončení registrace (po potvrzení e-mailu) → zobrazí se karta „Dokončení registrace / Základní údaje“ s předvyplněným státem „Česká Republika“ a prázdným polem IČO.
2. Uživatel klikne na pole `Stát` → otevře se modal „Naše společnost je z“ se dvěma radio volbami (Česká Republika / Slovensko) a tlačítkem `Uložit`.
3. Uživatel vybere stát a klikne `Uložit` → modal se zavře, vybraný stát se propíše do selectu `Stát` (jiná reakce/validace nezdokumentována); klik na X modal zavře bez uložení.
4. Uživatel zadá do pole `IČO` číslo firmy (příklad `27604977`) → validace formátu IČO není popsána.
5. Uživatel klikne `Pokračovat` → systém odešle dotaz na rejstřík a ověří IČO.
6. **Úspěch (nalezeno, firma není registrovaná):** zobrazí se stav „Subjekt nalezen“ s údaji firmy (viz `spolecnost-byla-nalezena`), tlačítko `Pokračovat` → další krok (smluvní dokumenty).
7. **Nenalezeno:** zobrazí se červené hlášení „Společnost nebyla nalezena“ s IČO a tlačítkem `Zadat znovu` → návrat na zadání státu a IČO.
8. **Firma již zaregistrovaná:** zobrazí se oranžové hlášení „Společnost je již registrována“ s údaji firmy, tlačítkem `Zadat znovu` a odkazem `kontaktujte nás` → formulář pro kontakt podpory.
9. **Selhání API (technická chyba):** formulář zobrazí error hlášku (obsah/text nedoložen) — odlišný stav od „nenalezeno“.


**Pravidla**
- Povinná pole označená hvězdičkou: `Stát *`, `IČO *`.
- Po odeslání se IČO ověřuje externím dotazem (rejstřík) — výsledkem je jeden z navazujících stavů.
- Pokud selže dotaz na API, formulář zobrazí error hlášku; text výslovně odděluje „selhání API“ od „společnost nebyla nalezena“.
- Stát lze vybrat jen z nabídky modalů (na screenshotu ČR/SK).
- Validace konkrétního tvaru IČO (počet číslic, kontrolní součet) není v zadání uvedena.


**Rozpory**
- **Text vs. obrázek 2 (modal):** text popisuje okno „Výběr státu“ se seznamem zemí a tlačítky `Zrušit / Vybrat`; screenshot má modal „Naše společnost je z“ s radio volbami ČR/SK a tlačítkem `Uložit`. Pravděpodobně starší screenshot vs. novější text (nebo naopak).
- **Text vs. obrázek 1 (levý panel):** text: „vlevo postup registrace (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení)“. Screenshot: levý panel obsahuje 3 instrukční odrážky, žádný seznam kroků. Není jasné, zda postup registrace existuje na jiné obrazovce.
- **Nekonzistentní layout mezi obrázky 1 a 2:** jiná hlavička (uživatel+burger vs. Odhlásit/Čeština), jiný breadcrumb, jiný nadpis karty („Dokončení registrace / Základní údaje“ vs. „Základní údaje společnosti“).
- **Chybí screenshot** stavu po odeslání a chybové hlášky při selhání API (text jen říká „Formulář vyhodí error hlášku“).
- Není popsána validace IČO ani chování při přepnutí jazyka (na starším screenshotu je přepínač „Čeština“, na nové maině není).


## Společnost byla nalezena (`business/registrace/spolecnost-byla-nalezena`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena · důvěryhodnost: střední — jeden čistý screenshot potvrzuje stav i údaje, ale text se v detailech rozchází (název potvrzení, editovatelnost údajů, přítomnost tlačítka Zadat znovu).

**Shrnutí**
Stav po úspěšném ověření IČO v rejstříku v rámci kroku „Dokončení registrace – Základní údaje“. Zobrazí se potvrzení nalezení subjektu a údaje firmy načtené z rejstříku; uživatel potvrdí správnost tlačítkem `Pokračovat` a postoupí na smluvní dokumenty. Může také údaje upravit nebo zadat IČO znovu, pokud firma není jeho.


**Uživatelský průběh**
1. Uživatel odešle IČO v kroku Základní údaje → systém ověří IČO v rejstříku → najde subjekt → zobrazí stav `Subjekt nalezen` s kartou firmy a potvrzením.
2. Uživatel zkontroluje údaje (název, adresa, IČO, DIČ, zařazení subjektu).
3. **Pokračování:** klik `Pokračovat` → další krok registrace = Smluvní dokumenty (`business/registrace/dokonceni-registrace-smluvni-dokumenty`).
4. **Není to moje společnost:** klik `Zadat znovu` (nebo `Upravit`) → návrat na zadání státu a IČO (upravení údajů / jiné IČO).
5. **Zobrazení vysvětlení zařazení:** klik na info ikonu u `Zařazení subjektu: Ziskový` → pravděpodobně tooltip (obsah nedoložen).
6. Úprava údajů odkazem `Upravit` → obrazovka/forma úpravy subjektu není na této stránce doložena.


**Pravidla**
- Údaje firmy se načítají/ předvyplňují z rejstříku podle IČO a státu.
- Text: „uživatel je needituje“ — v rozporu s odkazem `Upravit` na screenshotu (možná jen náhled budoucí úpravy nebo úprava jiných údajů).
- Pokračovat lze jen po nalezení subjektu (tento stav je úspěch po ověření).
- Zařazení subjektu je metadata z rejstříku (příklad: `Ziskový`).


**Rozpory**
- Text „zelené potvrzení Společnost nalezena“ vs. screenshot `Subjekt nalezen`.
- Text „údaje se předvyplňují z rejstříku, uživatel je needituje“ vs. přítomný odkaz `Upravit` na kartě firmy.
- Text nezmiňuje `Zařazení subjektu: Ziskový` ani info tooltip.
- Není doloženo, co konkrétně otevírá `Upravit` (jiná obrazovka? modal úprav? jen info?) a zda se jím mění rejstříkové nebo jen doplňované údaje.
- Chybí popis, jak se liší stav „Společnost byla nalezena“ od „Společnost byla nalezena – proces doplnění náležitostí“.


## Společnost nebyla nalezena (`business/registrace/spolecnost-nebyla-nalezena`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-nebyla-nalezena · důvěryhodnost: střední — čistý screenshot potvrzuje chybový stav a text odpovídá; chybí ale screenshot odlišného stavu „selhání API“.

**Shrnutí**
Chybový stav kroku „Dokončení registrace – Základní údaje“, kdy dotaz na rejstřík proběhl, ale společnost podle zadaného IČO nebyla nalezena. Uživatel vidí červené hlášení se zadaným IČO a tlačítko `Zadat znovu`, které ho vrátí na zadání státu a IČO; bez platného IČO nemůže pokračovat v registraci.


**Uživatelský průběh**
1. Uživatel v kroku Základní údaje zadá stát + IČO (např. `27614876`) a klikne `Pokračovat` → systém se dotáže rejstříku.
2. Dotaz proběhne, ale subjekt není nalezen → zobrazí se stav `Společnost nebyla nalezena` s IČO `27614876` a tlačítkem `Zadat znovu`.
3. Uživatel klikne `Zadat znovu` → návrat na formulář zadání státu a IČO (opravení překlepu / jiného čísla).
4. Uživatel zadá platné IČO a odešle → přechod do stavu `Subjekt nalezen` (viz `spolecnost-byla-nalezena`).
5. Větev technické chyby API → zobrazí se chybová hláška formuláře (obsah není na stránce specifikován).


**Pravidla**
- Stav nastává jen tehdy, když dotaz na rejstřík proběhl úspěšně, ale společnost nebyla nalezena.
- Text explicitně rozlišuje: (a) společnost nenalezena vs. (b) selhání API → chybová hláška formuláře.
- Bez nalezení platného IČO nelze pokračovat v registraci.


**Rozpory**
- Chybí screenshot a přesný text chybové hlášky při selhání API (text ho jen zmiňuje).
- Není popsán formát validace IČO před odesláním (zda nečíselné/špatně dlouhé IČO zachytí formulář dřív než API).
- Není jasné, zda je `Zadat znovu` jen návrat na formulář (bez modalů) — dle textu ano, screenshot to potvrzuje nepřímo.
- Dvojí použití labelu `Zadat znovu` (plné teal tlačítko zde vs. outline tlačítko ve stavu „Společnost byla nalezena“) — vizuálně odlišné, funkce stejná.


## Dokončení registrace - Smluvní dokumenty (`business/registrace/dokonceni-registrace-smluvni-dokumenty`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-smluvni-dokumenty · důvěryhodnost: vysoká pro obrazovku a dokument (čistý screenshot odpovídá struktuře), střední pro text checkboxu — text uvádí jiný label než screenshot.

**Shrnutí**
Krok registrace firmy, ve kterém uživatel potvrzuje, že si přečetl smluvní dokumenty (Obchodní podmínky pro zaměstnavatele) a souhlasí s nimi. Bez zaškrtnutí souhlasu nelze pokračovat na poslední krok registrace (vyplnění administrátora). U dokumentů se eviduje verze a datum odsouhlasení.


**Uživatelský průběh**
1. Po stavu `Subjekt nalezen` klikne uživatel `Pokračovat` → zobrazí se krok `Dokončení registrace – Smluvní dokumenty`.
2. Uživatel klikne na kartu `Obchodní podmínky pro zaměstnavatele` (šipka >) → otevře se smluvní dokument (větev „Přečíst dokument“; přesná obrazovka dokumentu není na této stránce doložena).
3. Uživatel zaškrtne checkbox `Souhlasím se všemi výše uvedenými dokumenty`.
4. Uživatel klikne `Pokračovat` → systém zaznamená souhlas (verze dokumentu + datum odsouhlasení) → přechod na poslední krok registrace `Dokončení registrace – Administrátor`.
5. **Validace:** pokud checkbox není zaškrtnutý, pokračování není povoleno (systém zobrazí validaci / nepustí dál — přesný mechanismus není ve screenshotu).
6. Uživatel může kliknout na jiný dokument v seznamu (seznam může mít více položek; na screenshotu je jeden).


**Pravidla**
- Bez zaškrtnutí checkboxu nelze pokračovat.
- U dokumentů se eviduje verze a datum odsouhlasení („Aktuálně platné od 01.12.2024“ na kartě dokumentu).
- Souhlas je jednotný pro všechny výše uvedené dokumenty (checkbox je společný).
- Není uvedeno, zda se při změně verze dokumentu musí uživatel znovu odsouhlasit (pouze poznámka pro vývoj evidovat verzi a datum).


**Rozpory**
- Label checkboxu: text vs. screenshot („Odesláním potvrzujete…“ vs. „Souhlasím se všemi výše uvedenými dokumenty“).
- „Vlevo postup registrace“ v textu je ve skutečnosti instrukční panel (stejný vzor jako v ostatních krocích registrace) — skutečný stepper kroků (Firemní údaje, Fakturační údaje, Smluvní dokumenty, Dokončení) na žádném screenshotu registrace není.
- Není doložena obrazovka otevřeného smluvního dokumentu (jen karta se šipkou).
- Není doloženo, kolik dokumentů se v seznamu může zobrazit (screenshot má 1) a zda lze dokumenty otevřít jen odkazem nebo i celou kartou.
- Vzhled validace při nezaškrtnutém checkboxu není znám (disabled tlačítko / inline chyba / toast).
- Není vysvětleno, zda „Odesláním potvrzujete…“ patří k jinému kroku (např. vstupní registraci) nebo starší verzi designu.


## Společnost byla nalezena - Proces doplnění náležitostí (`business/registrace/spolecnost-byla-nalezena-proces-doplneni-nalezitosti`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena-proces-doplneni-nalezitosti · důvěryhodnost: nízká — stránka nemá žádný obrázek a sama uvádí `!!DOPLNIT!! Chybí obrazový podklad i popis, které údaje se doplňují a jak se ověřují.`

**Shrnutí**
Proces pro případ, kdy je firma v rejstříku nalezena (stav „Společnost byla nalezena“), ale nemá všechny potřebné náležitosti pro dokončení registrace. Uživatel je vyzván k doplnění chybějících údajů, aby mohl pokračovat v registraci. Konkrétní doplňované údaje ani způsob ověření nejsou zadokumentovány.


**Uživatelský průběh**
1. Uživatel zadá IČO → rejstřík firmu najde, ale firma nemá všechny potřebné náležitosti → systém uživatele vyzve k doplnění chybějících údajů (konkrétní obrazovka nedoložena).
2. Uživatel doplní požadované údaje → systém je ověří (způsob ověření nedoložen) → po splnění náležitostí může pokračovat v registraci (pravděpodobně na smluvní dokumenty).
3. Větev neúspěšného ověření doplněných údajů není popsána.
4. Větev, kdy uživatel nedoplní / odejde, není popsána.


**Pravidla**
- Firma je nalezena v rejstříku, ale nemá všechny potřebné náležitosti → nelze standardně pokračovat, dokud je uživatel nedoplní.
- Jaké náležitosti jsou povinné a jak probíhá jejich ověření, není uvedeno.


**Rozpory**
- Chybí screenshot i popis celého procesu (co uživatel vidí, která pole doplňuje, jak se ověřují, co následuje).
- Není jasné, jaké „náležitosti“ se myslí (právní forma? adresa? DIČ? fakturační údaje? kontakt?).
- Není jasné, zda proces automaticky navazuje na „Společnost byla nalezena“ nebo je to samostatná obrazovka/validační větev.
- Odkaz na „Úpravu fakturačních údajů“ může, ale nemusí souviset s doplňováním náležitostí.
- Není jasné, zda se firma po doplnění znovu ověřuje v rejstříku nebo jen uloží doplněná data.


## Dokončení registrace - Inzertní profil (`business/registrace/dokonceni-registrace-inzertni-profil`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-inzertni-profil · důvěryhodnost: střední — 8 screenshotů detailně pokrývá formulář, všechny modaly i souhrn, ale text se v více detailech rozchází s obrázky (labely polí, texty modalu/tlačítek, názvy voleb) a obrázky mají dvě varianty layoutu (starší modal design vs. novější karta).

**Shrnutí**
Krok registrace firmy, ve kterém firma vyplňuje údaje ke svému prvnímu inzertnímu profilu: typ profilu (přímý zaměstnavatel vs. personální/pracovní agentura), počet zaměstnanců a obor(y) činnosti. Před uložením se zobrazí souhrnný potvrzovací modal s rekapitulací; po potvrzení profil vzniká jako neaktivní a čeká na schválení (viz Inzertní profily).


**Uživatelský průběh**
1. Po dokončení předchozích kroků se zobrazí `Dokončení registrace – Inzertní profil` s předvyplněnou firmou (`Amrest a.s.`), needitovatelným názvem profilu a poli `Typ profilu *`, `Počet zaměstnanců *`, `Obor činnosti *`.
2. Uživatel klikne na `Typ profilu *` → otevře se modal „Typ profilu“ → vybere `Přímý zaměstnavatel` nebo `Personální/pracovní agentura` → hodnota se propíše do formuláře; karta firmy se přejmenuje z `Firma` na `Zaměstnavatel`.
3. Uživatel klikne na `Počet zaměstnanců *` → otevře se modal „Počet zaměstnanců“ s mřížkou 15 rozsahů → výběrem rozsahu (např. `500 - 999`) se hodnota propíše do selectu; X modal zavře.
4. Uživatel klikne na `Obor činnosti *` → otevře se modal „Obor činnosti“ se seznamem checkboxů → zaškrtne jeden nebo více oborů (např. `Gastronomie a stravování`) → klik `Uložit` → vybrané obory se zobrazí jako štítky (chips) v poli; křížkem u štítku lze obor odebrat.
5. Uživatel klikne `Pokračovat` → zobrazí se potvrzovací modal `Inzertní profil` s otázkou „Opravdu si přejete uložit tento inzertní profil a pokračovat v registraci?“ a rekapitulací profilu (Zaměstnavatel, Název profilu, Typ profilu, Počet zaměstnanců, Obor činnosti).
6. V souhrnu: klik `Zpět` → zavře modal a vrátí na formulář (možnost úprav); klik `Pokračovat` (v textu „Vytvořit“) → uloží profil → pokračuje na poslední krok registrace (administrátor); profil vzniká jako neaktivní, čeká na schválení.
7. Validace: povinná pole `Typ profilu *`, `Počet zaměstnanců *`, `Obor činnosti *` — pokus pokračovat bez vyplnění pravděpodobně zablokuje/označí chybu (konkrétní validace není na screenshotu).


**Pravidla**
- Povinná pole označená `*`: Typ profilu, Počet zaměstnanců, Obor činnosti.
- Typ profilu je single-choice (přímý zaměstnavatel vs. personální/pracovní agentura) s vysvětlením rozdílu.
- Počet zaměstnanců je single-choice z pevné škály (15 rozsahů).
- Obory činnosti: lze vybrat více (multi-select checkboxy), zobrazené jako štítky; křížkem lze odebrat.
- Název profilu je předvyplněný a nelze ho měnit (poznámka: úprava možná až po dokončení registrace a aktivaci činností v sekci „Inzertní profil“).
- Profil vzniká po potvrzení souhrnu jako **neaktivní** a čeká na schválení.
- Po uložení se pokračuje v registraci (poslední krok – administrátor); v modalu je poznámka, že profil lze později upravit v účtu.


**Rozpory**
- **Chybějící pole z textu:** text zmiňuje „Odkaz k ověření“ a „Poznámka k ověření“ — na žádném ze 8 screenshotů nejsou; místo toho je `Název profilu` s červenou poznámkou. Nejde-li o pole na jiné obrazovce, je text zastaralý/nesprávný.
- **Labely:** text „Obory činnosti“ vs. screenshot `Obor činnosti *`; starý layout měl `Kategorie *`.
- **Souhrnný modal:** text „vytvořit / Vytvořit“ vs. screenshot „uložit … a pokračovat v registraci / Pokračovat“.
- **Název oboru:** `Gastronomie a stravování` (obr. 6, 7) vs. `Gastronomie a pohostinství` (obr. 8 souhrn) — nekonzistence v číselníku/designu.
- **Počet zaměstnanců:** rozsahy `2 000 - 2 499` a `2 499 - 2 999` se překrývají (pravděpodobně má být `2 500 - 2 999`).
- **Varianty layoutu:** modaly (010, 012, 014, 016) uses starší hlavičku s `Odhlásit`/`Čeština` a breadcrumb, zatímco základní obrazovky (009, 011, 013, 015) novější layout s uživatelem `frantisek.navak`; stránka tak míchá dvě generace designu.
- **Pořadí kroků:** text na stránce neuvádí, zda je inzertní profil před nebo po smluvních dokumentech/administrátorovi; instrukce v panelu říkají „Pokračujte na poslední krok registrace, kde vyplníte informace o administrátorovi“, takže inzertní profil je před administrátorem, ale vztah ke smluvním dokumentům není na této stránce výslovný.
- **Levý panel:** první bod „Profil zaměstnavatele je“ je nedokončená věta (placeholder v návrhu).
- Není doložena validace při nevyplněných povinných polích ani chování tlačítka `Pokračovat` před vyplněním.
- Není doloženo, zda se v souhrnu dá editovat (jen `Zpět`), ani zda modal Typ profilu jde zavřít bez výběru (X).
- Otázka: přejmenování karty `Firma` → `Zaměstnavatel` je vázáno na výběr typu profilu (obr. 9 vs 11), i když typ `Personální/pracovní agentura` by možná měl label jiný — n …


## Společnost byla již zaregistrována (`business/registrace/spolecnost-byla-jiz-zaregistrovana`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana · důvěryhodnost: vysoká — čistý screenshot potvrzuje oranžové hlášení, údaje firmy, tlačítko `Zadat znovu` i odkaz `kontaktujte nás`; drobný rozdíl je jen v barvě/typu tlačítka `Zadat znovu` v textu vs. screenshotu (text barvu neřeší).

**Shrnutí**
Stav kroku „Dokončení registrace – Základní údaje“, kdy firma podle zadaného IČO existuje, ale už je na portálu zaregistrovaná. Uživatel vidí oranžové upozornění s údaji firmy, může se vrátit na zadání IČO tlačítkem `Zadat znovu`, nebo pokud tvrdí, že na firmu má právo, kliknout na `kontaktujte nás` a spustit proces kontaktování podpory (vznikne Admin tiket „Převzetí zaregistrované firmy“).


**Uživatelský průběh**
1. Uživatel v kroku Základní údaje zadá stát + IČO a klikne `Pokračovat` → systém ověří IČO v rejstříku.
2. Firma je nalezena, ale již je na portálu zaregistrovaná → zobrazí se oranžové hlášení `Společnost je již registrována` s údaji firmy.
3. **Větev „není to moje společnost“:** klik `Zadat znovu` → návrat na zadání státu a IČO (zadání jiného IČO).
4. **Větev „jedná se o moji společnost“:** uživatel zkontroluje, zda někdo ve firmě účet již nevytvořil; pokud ne, klikne na odkaz `kontaktujte nás` → otevře se formulář `Kontaktujte nás` (modal) → vyplní telefon → `Vytvořit` → vznikne tiket (v Adminu typ „Převzetí zaregistrované firmy“) a zobrazí se potvrzení s číslem tiketu.
5. Uživatel nemůže pokračovat na další krok registrace, dokud se spor nevyřeší přes podporu.


**Pravidla**
- Stav nastane, když je firma v rejstříku nalezena a je platná, ale už existuje registrovaný účet/firma na portálu.
- Pokračovat v registraci nelze; jediné cesty jsou jiné IČO (`Zadat znovu`) nebo kontakt podpory (`kontaktujte nás`).
- Z podnětu vzniká v Adminu tiket typu `Převzetí zaregistrované firmy` (uvedeno na navazující stránce).
- Ověření práva na firmu probíhá přes podporu, ne automaticky.


**Rozpory**
- Není popsán přesný mechanismus ověření vlastnictví firmy (jak podpora rozhodne) ani lhůty — navazující stránka uvádí jen tiket a obecné „do 4 pracovních dnů“ v textu (screenshot to neukazuje).
- Text zmiňuje „Admin tiket Převzetí zaregistrované firmy“ jen na navazující stránce, zde ne.
- Není jasné, zda se stav „již registrována“ váže na existující uživatelský účet, nebo na existující firmu (nebo obojí).
- Chybí informace, zda po vyřešení podporou dostane uživatel přístup k firmě, nebo si musí znovu projít registraci.


## Dokončení registrace - Administrátor (`business/registrace/dokonceni-registrace-administrator`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/dokonceni-registrace-administrator · důvěryhodnost: střední — čistý screenshot potvrzuje pole i layout, ale text tvrdí, že e-mail nelze měnit (na screenshotu vypadá jako běžné editovatelné pole) a chybí doložení validací a chování po odeslání.

**Shrnutí**
Krok registrace, ve kterém se doplňují kontaktní údaje administrátora účtu (jméno, příjmení, e-mail, telefon). Administrátor je hlavní uživatel firemního prostředí: komunikuje s provozovatelem portálu, spravuje uživatele a kontaktní osoby, nastavuje práva a objednává služby. Po odeslání `Pokračovat` registrace přechází k poslednímu potvrzení úspěšné registrace.


**Uživatelský průběh**
1. Uživatel se dostane na poslední krok registrace (po inzertním profilu / smluvních dokumentech) → zobrazí se formulář `Administrátor` s předvyplněným e-mailem z registrace.
2. Uživatel vyplní `Jméno *` (`Josef`), `Příjmení *` (`Šefík`), zkontroluje `Email *` (`josef.sefik@google.com`, neměnitelný), vyplní `Telefon *` včetně předvolby země (`602 356 700`) → klik `Pokračovat`.
3. Validace: povinná pole označená `*` (Jméno, Příjmení, Email, Telefon); pokus odeslat prázdné/neplatné pole → chybová validace (konkrétní hlášky nejsou doloženy).
4. Odeslání → systém uloží administrátora účtu (kontaktní údaje, role admin) → zobrazí se potvrzení `Registrace společnosti proběhla úspěšně` s hlavičkou `J Šefík` a volbami `Objednávka služeb` / `Home`.
5. Větev změny e-mailu: dle textu e-mail zůstává z registrace a nelze ho zde měnit; jeho změna patří do správy uživatelských účtů (`Uživatelské účty`).


**Pravidla**
- Povinná pole: Jméno, Příjmení, Email, Telefon (všechna s `*`).
- E-mail je vázán na registrační účet a nelze ho v tomto kroku změnit; změna patří do správy uživatelských účtů.
- Administrátor je jediná hlavní role firemního prostředí: spravuje uživatele, kontaktní osoby, práva a objednávky služeb; může vystupovat jako kontaktní osoba k uchazečům.
- Není uvedena validace formátu telefonu/e-mailu ani pravidla pro diakritiku jména.


**Rozpory**
- Vizuální odlišení needitovatelného e-mailu není na screenshotu patrné (může být funkčně read-only, ale design to nekomunikuje).
- Chybí chybové stavy validace (prázdná pole, neplatný telefon/e-mail) a chování při odeslání.
- Není na této stránce výslovně doloženo pořadí kroků: administrátor vs. inzertní profil vs. smluvní dokumenty (obsahově je administrátor „poslední krok“, ale odkaz „Související“ míří na `Uživatelské účty`, ne na předchozí krok).
- Není vysvětleno, proč v hlavičce zůstává `frantisek.navak`, když se zakládá administrátor `Josef Šefík` (pravděpodobně zakladatelský účet z registrace vs. nový admin; po dokončení se hlavička mění na `J Šefík` dle obr. 018).
- Text píše „Administrator“ bez diakritiky (přepis v panelu na screenshotu), kosmetika.


## Společnost byla již zaregistrována - Proces pro kontaktování podpory (`business/registrace/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-jiz-zaregistrovana-proces-pro-kontaktovani-podpory · důvěryhodnost: střední — 3 screenshoty pokrývají výchozí stav, formulář i odeslání, ale text popisuje formulářová pole, která na screenshotu nejsou (předmět, zpráva, IČO), a potvrzovací hlášku, která na screenshotu odeslání není.

**Shrnutí**
Proces kontaktování podpory v případě, že firma je již zaregistrovaná a uživatel tvrdí, že na ni má právo. Z výchozího stavu „Společnost je již registrována“ klikne uživatel na `kontaktujte nás`, otevře se modal `Kontaktujte nás` s e-mailem a polem pro telefonní číslo, odešle podnět a systém vytvoří v Adminu tiket `Převzetí zaregistrované firmy` a zobrazí potvrzení s číslem tiketu.


**Uživatelský průběh**
1. Ve stavu `Společnost je již registrována` uživatel klikne na odkaz `kontaktujte nás` → otevře se modal `Kontaktujte nás`.
2. Modal zobrazí e-mail uživatele (z účtu) a povinné pole `Vaše telefonní číslo *` s předvolbou země (ČR) → uživatel zadá telefon (`602 356 700`).
3. **Zrušit / X:** klik `Zrušit` (salmon) nebo X → modal se zavře bez odeslání, uživatel zůstává na stavu „Společnost je již registrována“.
4. **Odeslat:** klik `Vytvořit` → validace telefonu (povinné; formát neurčen) → systém založí podnět/tiket (v Adminu `Převzetí zaregistrované firmy`) → zobrazí se stav `Odesláno` s textem o vytvoření tiketu, e-mailem pro odpověď, číslem tiketu `Tiket 02658941258` a odkazem `ZDE`.
5. Uživatel zůstává na „Dokončení registrace – Základní údaje“ (bez možnosti pokračovat v registraci); čeká na vyjádření podpory e-mailem.
6. **Omyl / odchod:** klik `ZDE` → návrat/přesměrování (text „Pokud jste se zde ocitli omylem kliknete ZDE“; cíl není na stránce specifikován).


**Pravidla**
- Podnět lze odeslat jen z přihlášeného stavu „Společnost je již registrována“.
- Telefon je povinný (`*`); validace formátu není uvedena.
- Z podnětu vzniká v Adminu tiket typu `Převzetí zaregistrované firmy`.
- Po odeslání se zobrazí číslo tiketu (`Tiket 02658941258`) a informace o vyrozumění e-mailem.
- Text dossieru tvrdí, že po odeslání se zobrazí zelené hlášení „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ — na screenshotu odeslání tento text NENÍ (místo toho tiket badge a text o „co nejdříve“).
- Lhůta odpovědi: text 4 pracovní dny, screenshot neuvádí (jen „co nejdříve“).


**Rozpory**
- **Pole formuláře:** text „předmět, zpráva, IČO a e-mail“ vs. screenshot jen e-mail (read-only zobrazení) + `Vaše telefonní číslo *`. Text je pravděpodobně ze starší verze nebo obecného zadání.
- **Potvrzení odeslání:** text zelená hláška „Váš podnět byl úspěšně odeslán. Odpovíme Vám na e-mail do 4 pracovních dnů.“ vs. screenshot text „…vytvořili tiket…“, badge `Tiket 02658941258`, odkaz `ZDE`; o 4 pracovních dnech screenshot nic neříká.
- **E-mail nekonzistentní:** v modalu `frantisek.omacka@google.com`, v odesláno `frantisek.omacka@nejlepsifirmanatrhu.cz`; hlavička uživatele `frantisek.navak`. Designové placeholdery.
- **GDPR text** zmiňuje „portálu Jobs.cz, společnost LMC“ — nesedí k ActiJobs/ActiUnit; zřejmě převzatá šablona. Text mluví o uchovávání e-mailu, ale pole je telefon.
- **Duplikované instrukce** v levém panelu na screenshotu odeslání (3× stejná věta) — chyba designu.
- **Starší vs. novější layout** (006 starý vs. 005/007 nový) a různé nadpisy (`Základní údaje společnosti` vs. `Dokončení registrace / Základní údaje`).
- **Cíl odkazu `ZDE`** není specifikován.
- **Admin tiket** „Převzetí zaregistrované firmy“ je zmíněn jen v poznámce pro vývoj; není doloženo, jaká pole tiket obsahuje (zda přebírá telefon, e-mail, firmu).
- Chybí popis validace telefonu a chování při selhání odeslání.


## Registrace společnosti proběhla úspěšně (`business/registrace/registrace-spolecnosti-probehla-uspesne`)

- URL: https://bookstack.vpn.actijobs.com/books/registrace/page/registrace-spolecnosti-probehla-uspesne · důvěryhodnost: střední — čistý screenshot potvrzuje potvrzovací obrazovku, ale text popisuje tlačítka `Objednávka služeb` a `Domů` s jiným cílem, než jaké jsou na screenshotu (karty `Objednávka služeb` a `Home`).

**Shrnutí**
Poslední krok registrace firmy – potvrzení, že společnost byla zaregistrována. Obrazovka děkuje/ potvrzuje úspěch a nabízí uživateli rozcestí dvou dalších kroků: objednat služby (členství a první inzeráty) nebo přejít na hlavní stránku portálu (`Home`). V hlavičce je uživatel `J Šefík` (nový administrátor).


**Uživatelský průběh**
1. Uživatel odešle poslední krok registrace (administrátor) → systém dokončí registraci společnosti a zobrazí potvrzení `Registrace společnosti proběhla úspěšně` s podtitulem „Vyberte si kam budou směrovat Vaše další kroky“.
2. Uživatel klikne na kartu `Objednávka služeb` → přechod na stránku nákupu služeb (`business/nakup-sluzeb/stranka-nakup-sluzeb-v-defaultnim-stavu`) — nabídka členství a inzerce prvních nabídek práce.
3. Alternativně klikne na kartu `Home` → přechod na hlavní stránku portálu (úvod / přehled funkcí portálu).
4. Pozn.: v hlavičce je již zobrazen nový administrátor `J Šefík` (změna identity po předchozím kroku).
5. Chybové stavy / validace na této obrazovce nejsou (jde o koncový success stav).


**Pravidla**
- Jde o finální stav registrace společnosti (po dokončení administrátora).
- Hlavička odráží přihlášeného uživatele `J Šefík` (nový admin), ne původní registrační účet `frantisek.navak`.
- Žádná validace se zde neuplatňuje.


**Rozpory**
- Label druhé volby: text `Domů` vs. screenshot `Home`.
- Cíl druhé volby: text „Domů → přehled účtu“ vs. screenshot „Home → hlavní stránka portálu“.
- Forma voleb: text říká „tlačítka“ vs. screenshot velké klikací karty s popisem.
- Text neuvádí, zda jsou karty dostupné i později z účtu (pravděpodobně ano, ale není na stránce).
- Není popsán stav při selhání registrace (chybové obrazovky) — jen success stav.


## Návratová stránka po přihlášení na soc. sítě a registraci (`business/specialni-stavy/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci`)

- URL: https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/navratova-stranka-po-prihlaseni-na-soc-site-a-registraci · důvěryhodnost: střední — jde o AI-generovanou screen-spec z PDF s 3 Balsamiq wireframy; obrázky ukazují tři varianty, ale stránka sama přiznává otevřené otázky (kdy která varianta nastane) a text component listu (Menu) nesedí na wireframy.

**Shrnutí**
Potvrzovací a rozcestníková obrazovka po přihlášení (zejména přes sociální sítě) a po registraci na portálu ActiJobs. Zobrazuje potvrzení úspěšného přihlášení/registrace (ikona ✓ v kruhu) a nabízí uživateli další navigační kroky podle kontextu předchozí akce: návrat k nedokončené odpovědi, detail nabídky, výpis nabídek nebo poslední hledání. Na obrázku 1 je místo tlačítek loader (načítací spinner).


**Uživatelský průběh**
1. Uživatel se přihlásí (např. přes sociální síť) nebo dokončí registraci → systém ho přesměruje na tuto návratovou stránku → zobrazí se potvrzení `Byli jste úspěšně přihlášení` (resp. `Registrace proběhla úspěšně`).
2. **Přechodný stav:** ihned po potvrzení se zobrazí loader (spinner) – obrazovka 1 – pravděpodobně po dobu načítání kontextu/redirectu.
3. **Větev A – existuje nedokončená odpověď:** zobrazí se podtitul `Vraťte se k nedokončené odpovědi` a tlačítko `Přejít na odpověď` → klik → návrat k rozpracované odpovědi (obrazovka 2).
4. **Větev B – kontext nabídky/hledání:** zobrazí se tlačítko `Přejít na detail nabídky` v kartě; pod kartou `Přejít na výpis nabídek` a `Přejít na poslední hledání` → klik vede na detail nabídky / výpis nabídek / poslední hledání (obrazovka 3).
5. **Registrační varianta:** po registraci se zobrazí potvrzení `Registrace proběhla úspěšně` (text, bez wireframu) a volba `Přihlásit se` (Balsamiq text stránky 3; na wireframu není).
6. Větev bez existující nedokončené odpovědi, chybové stavy přihlášení/registrace nejsou definovány (viz Otevřené otázky).


**Pravidla**
- Po úspěšném přihlášení se zobrazí potvrzení a nabídka dalších kroků.
- Po registraci se zobrazí potvrzení `Registrace proběhla úspěšně`.
- Pokud existuje nedokončená odpověď, zobrazí se tlačítko pro návrat k ní (`Přejít na odpověď`).
- Nabízí se navigace na detail nabídky, výpis nabídek a poslední hledání.
- Varianty se liší podle kontextu předchozí akce uživatele.
- Přesná pravidla, kdy nastane která varianta (obr. 1 vs 2 vs 3), nejsou specifikována.


**Rozpory**
- **Kdy která varianta nastane** – stránka sama uvádí „Není jasné, kdy přesně se zobrazí která varianta (obr. 1 vs 2 vs 3)“.
- **Chybové stavy přihlášení/registrace** nejsou specifikovány.
- **Loader**: není zřejmé, zda je jen přechodný stav před zobrazením tlačítek (stránka to uvádí jako otevřenou otázku).
- **Chování při neexistující nedokončené odpovědi** není definováno.
- **Menu v hlavičce:** AI spec popisuje horní navigaci s `Přihlášení`, `Registrace`, `Pro firmy` + burger; wireframy mají v hlavičce jen uživatele + burger a uvedené odkazy jsou v patičce.
- **Text `Registrace proběhla úspěšně`** je v Balsamiq textech, ale na žádném ze 3 wireframů není; rovněž `Přihlásit se` není na obrázku.
- Hlavička ukazuje přihlášeného uživatele (`frantisek.navak`) současně s textem „Byli jste úspěšně přihlášení“ – designová zkratka (stav po přihlášení).
- Balsamiq text uvádí „Stan se naším fanouškem“ bez diakritiky, wireframe `Stan` (screenshot bez „ň“); web používá `Staň` (viz stránka Registrační odkaz).
- Adresa v browser chrome `http://www.actijobs.cz` je zjevně wireframe placeholder.
- Datum copyrightu 2015 je starý vzorek.


## Registrační odkaz již není platný (`business/specialni-stavy/registracni-odkaz-jiz-neni-platny`)

- URL: https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/registracni-odkaz-jiz-neni-platny · důvěryhodnost: střední — stránka je AI-generovaná screen-spec z PDF s jedním Balsamiq wireframem; obrázek potvrzuje obsah obrazovky a odhaluje rozdíly v hlavičce/patičce oproti component listu.

**Shrnutí**
Chybová (error) speciální stránka, která se zobrazí po kliknutí na expirovaný nebo neplatný registrační/potvrzovací odkaz z e-mailu (breadcrumb „Potvrzení emailu“). Uživatel vidí vysvětlení, že odkaz vypršel nebo již není platný, a je vyzván k opětovné registraci tlačítkem `Registrovat`. Stránka je určena pro nepřihlášeného uživatele (hlavička nabízí `Přihlášení / Registrace`).


**Uživatelský průběh**
1. Uživatel klikne v e-mailu na registrační/potvrzovací odkaz, který už vypršel nebo je neplatný → systém místo potvrzení zobrazí speciální chybovou stránku `Registrační odkaz již není platný` (stav `error`).
2. Uživatel si přečte vysvětlení „Tento odkaz vypršel nebo již není platny. Zaregistrujte se prosim znovu.“
3. **Opětovná registrace:** klik na teal tlačítko `Registrovat` → přechod na registrační formulář (pravděpodobně vstupní registrace firmy/uchazeče; na této stránce není cíl výslovně popsán, jen „výzva k opětovné registraci“).
4. **Alternativní odchod:** klik `Přihlášení / Registrace` v hlavičce → přihlášení nebo registrace; odkazy v patičce (`Pro firmy`, `Přihlášení`, `Registrace`, `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`) → příslušné stránky portálu; `Stan se naším fanouškem` → Facebook.
5. Chování při opětovné registraci (zda se použije stejný e-mail, zda vznikne nový token) není na stránce specifikováno.


**Pravidla**
- Neplatný nebo expirovaný registrační odkaz vede na tuto chybovou stránku (stav `error`).
- Uživatel je vyzván k opětovné registraci pomocí tlačítka `Registrovat`.
- Není určeno, jaká je platnost odkazu ani co přesně ho invaliduje (použití, čas, nový odkaz).


**Rozpory**
- **Hlavička:** text popisuje dva odkazy `Přihlášení` a `Registrace`; wireframe má jediný odkaz `Přihlášení / Registrace` s ikonou napájení.
- **Menu vs. patička:** component list zmiňuje Menu s položkami v hlavičce (`Přihlášení, Registrace, Pro firmy, Kontakt`); wireframe je má v patičce.
- **Cíl tlačítka `Registrovat`:** stránka sama uvádí otevřenou otázku, zda jde o primární akci vedoucí na registrační formulář.
- **Chování při opětovné registraci:** není jasné, zda se má použít stejný e-mail.
- **Breadcrumb:** není specifikováno, zda se `Potvrzení emailu` mění podle kontextu.
- **Platnost/expirování odkazu:** není definována doba platnosti ani důvod expirace.
- **Chybějící diakritika** v textu (`platny`, `prosim`, `Stan`) — na screenshotu i v Balsamiq textu; pravděpodobně návrhová chyba k opravě.
- **Rok 2015** v copyrightu je starý vzorek; doména `http://www.actijobs.cz` je wireframe placeholder.


## Stránky nemá členství (`business/specialni-stavy/stranky-nema-clenstvi`)

- URL: https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-nema-clenstvi · důvěryhodnost: střední – jde o starší Balsamiq mockupy (2015, „A Web Page“, `http://www.actijobs.cz`) s poznámkami a AI shrnutím; text i screenshoty popisují stejné stavy, ale v několika detailech se rozcházejí (text tlačítek, práva k logu, hlavička s Přihlášení/Registrace).

**Shrnutí**
Sada mockupů speciálních stavů firemního (Business) portálu ActiJobs pro případ, kdy přihlášený uživatel/účet **nemá aktivní členství**. Pokrývá blokaci inzerce a zvýhodnění, blokaci dobití ActiBonů, správu uživatelů, inzertní profil, domovskou stránku účtu a mobilní variantu hlavičky/menu. Ve všech případech systém místo akce zobrazí chybový stav s výzvou k nákupu/objednání členství.


**Uživatelský průběh**
1. Uživatel bez aktivního členství klikne na odkaz/stránku Inzerovat → místo formuláře se zobrazí stav „Momentálně není možné inzerovat / Nemáte aktivní členství“ → tlačítko „Přejít na nákup členství“ vede na nákup členství.
2. Uživatel otevře Peněženku a klikne na „+ Koupit ActiBony“ (dobití) → otevře se modal „Dobití ActiBonů“ s hláškou „…protože nemáte aktivní členství“ → „Zrušit“ modal zavře, „Objednat členství“ vede k objednání členství.
3. Uživatel v Nabídkách klikne na Inzerci nabídky → modal „Inzerce nabídky“ s hláškou „Momentálně není možné inzerovat nabídku, protože nemáte aktivní členství“ → „Zpět“ zavře modal, „Objednat členství“ vede k objednání členství.
4. Uživatel otevře Uživatelé → klikne „+ Přidat uživatele“ → modal s hláškou „…protože nemáte aktivní členství“ → Zrušit / Objednat členství.
5. Uživatel otevře Detail uživatele → „••• Možnosti“ → položky Upravit základní údaje / Upravit práva / Deaktivovat uživatele jsou označeny „Možné pouze s aktivním členstvím“ (akce nedostupné).
6. Uživatel otevře Inzertní profil → „••• Možnosti“ → Firma a Název profilu „Možné pouze s aktivním členstvím“ (u Firmy akce „Upgrade“); Logo je v tomto mockupu editovatelné (rozpor s pravidlem).
7. Uživatel na Home vidí červený pruh „Členství je neaktivní“ a tlačítko „Koupit členství“ → vede k nákupu členství.
8. Na mobilu uživatel otevře hamburger menu → vidí stav „Členství je neaktivní“ a položky menu včetně rychlého přístupu (Přidat nabídku, Dobít ActiBony).


**Pravidla**
- Bez aktivního členství nelze: inzerovat nabídku, dobít ActiBony, přidat uživatele, upravovat vybrané části inzertního profilu (Firma, Název profilu; text tvrdí celý profil včetně loga), upravit práva / deaktivovat uživatele (v detailu uživatele).
- Text pravidla: „Systém zobrazuje výzvu k nákupu členství v místech, kde je členství vyžadováno.“
- Stav je signalizován dvakrát: pill v hlavičce „Členství je neaktivní“ (+ košík) a banner/pruh na Home „Členství je neaktivní“ s tlačítkem „Koupit členství“.
- Na Home je uvedeno „Členství CLASSIC vypršelo 23.07.2025 v 1:59“ (expirace členství = neaktivní stav).
- V právu uživatele jsou neaktivní (✗) práva na cizí inzerci/odpovědi a historii objednávek; aktivní zůstává „Může utrácet ActiBony“.
- Otevřené otázky dle textu: přesné texty tlačítek ve všech jazycích, rozdíly mezi typy členství, zda jsou některé akce dostupné i bez členství (např. prohlížení).


**Rozpory**
- **Text vs. screenshot (Home)**: textový soupis uvádí „červený pruh »Účet není aktivní« a tlačítko Aktivovat členství“ (to je ale na stránce `neaktivni-clenstvi-pohled-administratora`); zde mockupy používají „Členství je neaktivní“ / „Koupit členství“. V „Texty z Balsamiq“ se objevují oba termíny.
- **Právo upravit logo**: pravidlo „nemůže upravovat inzertní profil (logo, údaje)“ vs. obr. 5, kde je u loga „Úprava loga“ bez omezení; naopak na stránce pozastaveného členství II je logo uzamčeno „Možné pouze s aktivním členstvím“.
- **Hlavička/patička mockupů**: zobrazují „Přihlášení“, „Registrace“, „Pro firmy“ i když je uživatel přihlášený (`frantisek.navak`) a v hlavičce má stav členství – legacy Balsamiq šablona.
- **Název obr. 4** „Okno z nabídek - Nemůže koupit ActiBony“ neodpovídá obsahu (modal „Inzerce nabídky“).
- Text AI shrnutí zmiňuje menu „Jobs, Business“ a „AuLayout“, ale screenshoty ukazují logo „ActiJobs Business“, pill stavu členství a uživatelský pill s hamburgerem (bez přepínače Jobs/Business).
- Chybí: přesné texty tlačítek v jazycích, rozdíly stavů mezi typy členství, chování prohlížení bez členství, cílové URL tlačítek (jen obecně „nákup členství“).
- V mockupu peněženky je zobrazena sekce Transakce dvakrát a částka zůstatku v nadpisu (1 000 326 AB) neodpovídá kartě Zůstatek (10 123 523 AB) – mockupová data.


## Stránky pozastavené členství II (`business/specialni-stavy/stranky-pozastavene-clenstvi-ii`)

- URL: https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/stranky-pozastavene-clenstvi-ii · důvěryhodnost: střední–vysoká – stránka obsahuje pouze H1 a 8 screenshotů (žádný textový snapshot ani pravidla), všechny obrázky jsou čitelné; textové vysvětlení stavu je pouze v samotných UI prvcích a poznámkách na obrázcích.

**Shrnutí**
Sada 8 mockupů stavu **pozastaveného členství** (Business portál). Jde o analogii stránky „Stránky nemá členství“, ale s oranžovou výstražnou stylistikou (trojúhelník místo červeného křížku), hlavičkovým pillem „Členství je pozastaveno ⓘ“ a modaly s jediným tlačítkem „Ok“ / „Zpět“. Zahrnuje blokaci inzerce a zvýhodnění (s info modaly důvodu), blokaci dobití ActiBonů, správu uživatelů, okno z nabídek, inzertní profil, nákup služeb, Home a mobilní menu.


**Uživatelský průběh**
1. Uživatel s pozastaveným členstvím otevře Inzerovat (nebo klikne na odkaz stránky) → stav „Momentálně není možné inzerovat nabídky / Členství je pozastaveno“ (bez CTA).
2. Klik na ⓘ v hlavičkovém pillu „Členství je pozastaveno“ → Info modal s důvodem a řešením + seznamem dočasně nedostupných funkcí (dvě varianty: ověření identity firmy; opakované vulgarity).
3. Peněženka → klik „+ Koupit ActiBony“ → modal „Dobití ActiBonů“ s hláškou „…protože máte pozastavené členství“ → „Ok“ modal zavře.
4. Nabídky → Inzerce nabídky → modal „Inzerce nabídky“ s hláškou „…protože máte pozastavené členství“ → „Zpět“ zavře.
5. Uživatelé → „+ Přidat uživatele“ → modal s hláškou „…protože máte pozastavené členství“ → „Ok“.
6. Detail uživatele → „••• Možnosti“ → Upravit údaje/práva, Deaktivovat = „Možné pouze s aktivním členstvím“.
7. Inzertní profil → „••• Možnosti“ → všechny položky (Logo, Firma, Název profilu, Další údaje) uzamčené „Možné pouze s aktivním členstvím“; u Firmy odkaz „Upgrade“.
8. Nákup služeb → stav „Momentálně není možné objednat služby / Členství je pozastaveno“.
9. Home → oranžový pruh „Členství CLASSIC je pozastaveno / Více info“ → info modal(y) s důvodem.
10. Mobil: hamburger menu → stav „Členství je pozastaveno ⓘ“ a menu položky.


**Pravidla**
- Pozastavené členství blokuje dočasně: Inzerce nabídek, Vytvářet uživatelské účty, Upravovat uživatelské účty kromě administrátora, Přihlášení uživatelů kromě Administrátora, Úprava inzertního profilu; dále dobití ActiBonů, přidání uživatele, objednání služeb, inzerci nabídky.
- Všechny akce jsou blokované s oranžovým varováním (trojúhelník) místo červeného křížku; v modalech chybí „Objednat členství“ a je jen „Ok“ nebo „Zpět“.
- Důvody pozastavení na obrázcích: (a) nepodařilo se automaticky ověřit identitu firmy – členství bude po dobu ověření pozastaveno a po ověření prodlouženo, (b) opakované vulgarity v nabídkách.
- Všechny položky v Možnostech inzertního profilu jsou „Možné pouze s aktivním členstvím“.
- Home zůstává vidět (statistiky + peněženka), jen s oranžovým pruhem.


**Rozpory**
- **Stránka nemá vůbec žádný textový obsah** kromě nadpisu – veškeré chování je nutné číst z obrázků; nejsou zde žádná pravidla ani stavový automat.
- **Home.png**: horní proužek říká „Členství CLASSIC je platné ještě 325 dní“, ale pruh i hlavička říkají „Členství je pozastaveno“ – vnitřní rozpor mockupu (pravděpodobně starší/zkopírovaný řádek).
- **Důvod pozastavení**: obr. 1 ukazuje dva různé důvody (ověření identity firmy; vulgární nabídky). Stránka „Pozastavené členství - pohled administrátora“ uvádí jako důvod „neuhrazená platba“. Není jasné, které důvody jsou skutečné a zda se liší podle typu pozastavení.
- **Odkaz na řešení**: text u Home pozastaveného členství říká „odkazem na řešení“ / „Objednávky a faktury“, obr. 1/7 ukazují ⓘ → info modal a „Více info“; fialová poznámka naznačuje, že finální řešení (datová schránka / stránka „O účtu“) ještě není rozhodnuté.
- **Seznam funkcí**: „Inzerce nabídek“ je v info modalu uvedena dvakrát (duplicita v mockupu).
- **Logo v inzertním profilu**: zde je uzamčeno i Logo („Možné pouze s aktivním členstvím“), zatímco na stránce „Stránky nemá členství“ (obr. 5) bylo Logo editovatelné („Úprava loga“).
- Oříznutý stav u Nákup služeb („Máte maximální možné členství“) není vysvětlený.
- Chybí: přesné podmínky prodloužení členství, délka pozastavení, kdo pozastavení zadává, přechody mezi stavy (pozastaveno → aktivní).


## Uživatel nemá práva (`business/specialni-stavy/uzivatel-nema-prava`)

- URL: https://bookstack.vpn.actijobs.com/books/specialni-stavy/page/uzivatel-nema-prava · důvěryhodnost: střední–vysoká – 14 Balsamiq screenshotů pokrývá všechny popsané obrazovky a většina sedí s textem; mockupy jsou starší (2015, „A Web Page“, `http://www.actijobs.cz`) a obsahují drobné překlepy v hláškách; několik rozporů text vs. obrázek (viz Rozpory).

**Shrnutí**
Sada obrazovek a stavů Business portálu ActiJobs pro uživatele bez potřebných oprávnění: omezená práva podúčtu (nemůže spravovat peněženku, uživatele, profily, fakturaci, cizí inzerci/odpovědi), plus přihlašovací chybové stavy (deaktivovaný účet administrátorem, blokovaný účet ActiJobs, účet bez platného členství). Cílem je definovat, jak UI vypadá a jaké hlášky zobrazuje, když uživatel nemá právo akci provést.


**Uživatelský průběh**
1. Uživatel (bez admin práv) otevře Účet společnosti → Nákup služeb, Objednávky a faktury, Peněženka jsou šedé s vysvětlením („Do této sekce má přístup pouze administrátor“ / „Pro přístup do této sekce nemáte dostatečná práva/oprávnění“).
2. Otevře Nastavení účtu → Změna emailu je šedá („Email může měnit pouze administrátor“); ostatní položky jsou dostupné.
3. Otevře Uživatelské účty → vidí info pruh „Přidávat nebo upravovat uživatelské účty může pouze administrátor“ a read-only seznam uživatelů seřazený Admin → odkaz vypršel → čeká na potvrzení → uživatel.
4. Otevře Inzertní profily → info pruh „Upravovat profil může pouze administrátor“ / „Přidávat nebo upravovat profily může pouze administrátor“, vidí karty profilů read-only.
5. Otevře Fakturační údaje → info pruh „Upravovat fakturační údaje může pouze administrátor“, vidí read-only fakturační kartu + stav ověření „Neověřeno“.
6. Odpovědi: otevře Filtry → záložka „Kontaktní osoba“ je nedostupná („Nemá právo zobrazovat cizí odpovědi“); otevře detail cizí odpovědi → tlačítko „Zpracovat“ je ztlumené („Nemá právo spravovat cizí odpovědi“), lze jen listovat Předchozí/Další.
7. Home bez práva dobíjet AB: dlaždice „Dobít ActiBony“ chybí a chybí karty Souhrn ActiBonů / Souhrn placených inzercí.
8. Peněženka: vidí souhrny a transakce, ale bez tlačítka „Koupit ActiBony“ (info „Dobíjet ActiBony může pouze administrátor“).
9. Nabídky: otevře Možnosti u cizí nabídky → všechny akce kromě „Kopírovat“ jsou disabled s vysvětlující hláškou (liší se podle stavu Aktivní/Neaktivní/Koncept/Blokovaná).
10. Zvýhodnění inzerce: vidí aktuální inzerci a přehled variant SILVER/GOLD/PLATINUM, vše disabled, „Pokračovat“ ztlumené (nemůže utrácet AB).
11. Přihlášení deaktivovaného účtu → modal s hláškou o deaktivaci administrátorem + odkaz „zde“ pr …


**Pravidla**
- „Sekce dostupné pouze administrátorovi zobrazují hlášku o nedostatečných právech.“ (v screenshotu formou šedého řádku s popisem, ne samostatná chybová stránka)
- Uživatele, profily a fakturační údaje může upravovat pouze administrátor.
- Dobíjet ActiBony může pouze administrátor (skrytá dlaždice Dobít ActiBony, skryté souhrny peněženky na Home, chybí tlačítko Koupit ActiBony v Peněžence).
- Uživatel nemůže spravovat, zobrazovat odpovědi, ukončovat, mazat ani zvýhodňovat cizí inzerci; jediná povolená akce je **Kopírovat**.
- Nemůže utrácet ActiBony (Zvýhodnění inzerce je read-only).
- Deaktivovaný účet administrátorem znemožňuje přihlášení s informací o deaktivaci.
- Blokovaný účet ActiJobsem znemožňuje přihlášení s informací o blokaci.
- Účet bez platného členství znemožňuje přihlášení s výzvou ke kontaktování administrátora.
- Pořadí uživatelů: Admin, odkaz vypršel, čeká na potvrzení, uživatel.
- Stavy dle textu: error (nedostatečná práva, deaktivovaný účet, blokovaný účet, neplatné členství), empty (žádné položky v seznamu), disabled (akce nepovolené uživateli).


**Rozpory**
- **Chybí tlačítko / modaly v textu vs. obrazovky**: text shrnuje „Tlačítka Odhlásit se, Pokračovat, Ok, Zpracovat, Další, Předchozí“; obr. 8 (Home bez práva) nemá žádný modal, jen chybí dlaždice a karty – to text nepopisuje dostatečně.
- **Přihlašovací modaly na stránce „Přihlášení uchazeče“**: obr. 12–14 používají přihlašovací stránku uchazeče (s levým sloupcem výhod pro uchazeče a „Hledáte zaměstnance? Přejděte na stránku pro firmy“), ne business login. Není jasné, zda jde o společný login nebo jen legacy mockup.
- **Nadpis Home**: obr. 8 má „Přehled firmy Microsoft Czech Republic a.s.“, ostatní Home obrázky používají „Přehled uživatele František Novák“.
- **Dvojí vysvětlení u „Správa profilu“ vs „Správa profilů“** (obr. 4): jedná se o dvě varianty mockupu (detail vs. seznam) v jednom obrázku; není vysvětleno, kdy se která použije.
- **Překlepy v hláškách** (text i obrázek): „Nemůžete uprovovat nabídky jiných uživatelů“, „Nemužete vidět odpovědi…“, „Nemůžete zvýhodńovat…“, „Nemužete ukončovat…“ – pravděpodobně chyby mockupu, pro implementaci sjednotit.
- **Zvýhodnění TOP hodnoty** (obr. 11): GOLD a PLATINUM „Automatický TOP 4x“ vs. Ceník (SILVER 4x, GOLD 6x, PLATINUM 8x).
- **Filtry odpovědí (obr. 6)**: poznámka „Nemá právo zobrazovat cizí odpovědi“ ukazuje na disabled záložku „Kontaktní osoba“; není jasné, zda zákaz zobrazovat cizí odpovědi znamená jen nemožnost filtrovat podle kontaktní osoby, nebo zda by měl být celý výpis/skupina skrytá.
- **Text AI shrnutí** mluví o „Levém/bočním navigačním menu účtu inzerenta“ a „horním menu“, ale screenshoty žádné boční menu neukazují (rozcestník je karta se seznamem).
- Text uvádí „Není jasné, zda se chybové stavy zobrazují jako modal nebo inline alert“ – screenshoty ukazují kombinaci: info pruhy inline, blokace modaly.
- U c …


## Předstránka (`business/predstrankapro-firmy-a-home/predstranka`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/predstranka · důvěryhodnost: střední – text je stručný a screenshot (`business-020-clean.png`) je čistý, ale v několika bodech se obsah textu a screenshotu rozchází (tlačítko v hero, sekce na stránce).

**Shrnutí**
Veřejná „předstránka“ (pre-launch) Business portálu ActiJobs pro firmy, která běží před veřejným spuštěním projektu. Zobrazuje odpočet do spuštění, hlavní sdělení s cenou ročního členství, tlačítko pro registraci firmy, mřížku výhod členství, připravované funkce, dostupnost zemí, loga firem, které se už přidaly, a FAQ. Stránka je pro firmy plně funkční – lze se registrovat i nakupovat členství.


**Uživatelský průběh**
1. Návštěvník otevře předstránku → vidí odpočet „29 dní 34 hodin 03 minut“ (text uvádí příklad „24 dní do 00 hodin 00 minut“) a hlavní sdělení s cenou od 7 999 Kč.
2. Klik „Registrujte vaši firmu“ → registrace firmy (`registrace`).
3. Klik „Kompletní ceník ›“ / „Ceník ›“ → ceník (`business/cenik/prehled`).
4. Klik „Zakoupit členství ›“ → nákup služeb / členství (`nakup-sluzeb`).
5. Klik „Začít inzerovat ›“ → inzerce / registrace (dle kontextu).
6. Klik „Přidat se do ActiJobs ›“ → registrace firmy.
7. Klik „Přihlášení“ v hlavičce → přihlášení; hamburger → menu.
8. Během odpočtu: nová registrace / nákup členství je možný; členství se prodlužuje o dobu odpočtu; inzerce vystavené na portálu se spustí ihned, ale jejich výsledná doba se také prodlužuje o momentální dobu odpočtu (text).


**Pravidla**
- Předstránka je veřejná a běží před spuštěním projektu; pro firmy je plně funkční (registrace i nákup členství).
- **Členství se prodlužuje o dobu odpočtu.**
- **Inzerce vystavené na portálu se spustí ihned, ale výsledná doba inzerce každého inzerátu se také prodlužuje o momentální dobu odpočtu.**
- Poznámka pro vývoj: odpočet musí být společný zdroj (server), ne lokální čas v prohlížeči.
- Aktivace/členství je podmíněná úhradou (souvisí s `neaktivni-clenstvi-pohled-administratora`).


**Rozpory**
- **Text vs. screenshot**: viz výše – hero tlačítko, chybějící doporučené nabídky/výpis zaměstnavatelů/ActiAgent, jiné hodnoty odpočtu. Text „Co je vidět“ pravděpodobně popisuje starší návrh nebo veřejnou homepage, ne tento screenshot.
- **Odpočet**: „29 dní 34 hodin 03 minut“ má 34 hodin (nad 24) – mockupová/ilustrativní hodnota, nebo chyba formátu; text uvádí jen příklad „24 dní do 00 hodin 00 minut“.
- **FAQ**: 6 položek s lorem ipsum a samotným slovem „Otázka“ – není vidět interakce rozbalení (text ji jen předpokládá u Pro firmy).
- **Patička vs. hlavička**: předstránka v patičce nemá odkaz „Pro firmy“ (to dává smysl, je to business předstránka), hlavička má jen Přihlášení + hamburger.
- Není specifikováno: chování po dosažení nuly (přesměrování na Home/Pro firmy?), jazyk odpočtu, přesná pravidla prodlužování členství/inzerce (jen jednou větou).


## Aktivní členství - pohled administrátora (`business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-administratora`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-administratora · důvěryhodnost: střední – screenshot `business-021-clean.png` je čistý a detailní, ale textový popis se v názvech dlaždic, záložek a karet peněženky rozchází se screenshotem (text zřejmě popisuje starší návrh).

**Shrnutí**
Domovská stránka firemního účtu (Business) ve stavu **aktivní členství**, pohled **administrátora účtu**. Ukazuje přehled uživatele/firmy, dvě hlavní záložky (Nabídky / Odpovědi), rychlé dlaždice (nová nabídka, neposouzené odpovědi, dobití ActiBonů) a čtyři souhrnné karty: přehled nabídek, přehled uchazečů, souhrn ActiBonů a souhrn placených inzercí.


**Uživatelský průběh**
1. Administrátor s aktivním členstvím se přihlásí → přistane na Home „Přehled uživatele František Novák / Microsoft Czech Republic a.s.“.
2. Vidí informaci „Členství CLASSIC vyprší za 321 dní 23.07.2025 v 1:59“ → vědomí zbývající platnosti.
3. Klik „Nabídky“ → přehled/seznam nabídek; klik „Odpovědi“ → přehled odpovědí.
4. Klik „Nová nabídka“ (dlaždice nebo řádek „+“ v Přehledu nabídek) → editor nové nabídky.
5. Klik „Neposouzené odpovědi (4 Odpovědi)“ → odpovědi čekající na zpracování.
6. Klik „Dobít ActiBony (12 000 AB)“ → Peněženka / dobití ActiBonů.
7. Klik položky v Přehledu nabídek (Aktivní / Neaktivní / Koncepty / Zablokované) → filtrovaný seznam nabídek.
8. Klik položky v Přehledu uchazečů (Neposouzení / Předvybraní / Užší výběr / Vybraní / Zamítnutí) → filtrovaný seznam odpovědí/uchazečů.
9. Klik na souhrny ActiBonů / placených inzercí → Peněženka (implikováno).
10. Klik na uživatelský pill / hamburger → menu účtu (odhlášení, nastavení…).


**Pravidla**
- Aktivní členství = bez stavového pillu v hlavičce a bez varovného pruhu; zobrazuje se jen informace o expiraci.
- Počty v Přehledu nabídek, Přehledu uchazečů a souhrnech se počítají pro **celý účet**, ne pro přihlášeného uživatele.
- Administrátor má přístup k dobití ActiBonů (dlaždice Dobít ActiBony) i k peněžním souhrnům.
- Typ členství CLASSIC; expirace 23.07.2025 v 1:59; relativní zbývající čas 321 dní.


**Rozpory**
- **Text vs. screenshot** v názvech dlaždic, druhé záložky (Odpočet vs. Odpovědi), názvu karty uchazečů a struktuře peněžních souhrnů – viz výše. Text je pravděpodobně starší specifikace; screenshot je novější čistý render.
- Text uvádí „Odpočet“ jako záložku – možná šlo o odpočet platnosti členství v hero pruhu, který se ve screenshotu zobrazuje jako text „Členství CLASSIC vyprší za 321 dní…“.
- Mockupová data nejsou konzistentní (součet hodnot v Souhrnu ActiBonů neodpovídá zůstatku; Souhrn placených inzercí používá stejné částky v AB jako ActiBony; „Něco něco“ placeholder).
- Není specifikováno, co přesně dělá řádek „Nová nabídka +“ v kartě Přehled nabídek (pravděpodobně rychlé vytvoření).
- Chybí popis dalších dlaždic/akcí („Další faktury“, „Nezobrazená odpověď“ z textu nejsou na screenshotu).


## Neaktivní členství - pohled administrátora (`business/predstrankapro-firmy-a-home/neaktivni-clenstvi-pohled-administratora`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/neaktivni-clenstvi-pohled-administratora · důvěryhodnost: nízká–střední – text a screenshot (`MIHneaktivni-clenstvi.png`, starší Balsamiq mockup v rámu prohlížeče) se výrazně rozcházejí v textu pruhu, názvu tlačítka i hodnotách statistik.

**Shrnutí**
Domovská stránka firemního účtu ve stavu **neaktivní členství** (pohled administrátora). Zobrazuje červený varovný pruh o neaktivním členství s tlačítkem pro nákup členství, dlaždice rychlých akcí a přehledové karty účtu. Aktivace členství je podmíněná úhradou – klik na aktivaci vede do nákupu služeb, kde uživatel vybere členství; bez platby nesmí účet přejít do aktivního stavu.


**Uživatelský průběh**
1. Uživatel se přihlásí na firemní účet s neaktivním členstvím → Home zobrazí červený pill v hlavičce a červený pruh „Členství je neaktivní“ s tlačítkem „Koupit členství“.
2. Klik „Koupit členství“ (dle textu „Aktivovat členství“) → přechod do **Nákupu služeb**, kde uživatel vybere členství.
3. Po výběru členství → objednávka/platba; teprve po uhrazení přejde účet do stavu aktivní členství (pravidlo).
4. Ostatní interakce (dlaždice Nová nabídka / Neposouzené odpovědi, karty Přehled nabídek / Přehled uchazečů, souhrny) → příslušné sekce (implikováno; na Home viditelné).


**Pravidla**
- Stav: členství není aktivní (CLASSIC vypršelo 23.07.2025 v 1:59).
- **Aktivace je podmíněná uhrazením – bez platby nesmí účet přejít do aktivního stavu.**
- Akce: klik na aktivaci/koupi členství → nákup služeb, kde uživatel vybere členství.
- Text tvrdí: „Statistiky jsou nulové, protože účet zatím nic neinzeroval.“ – screenshot ale ukazuje nenulové hodnoty (8 aktivních nabídek, 4 odpovědi, 4 neposouzení, 30 předvybraných, 12 užší výběr, 12 vybraných, zůstatek 10 123 523 AB) – pravděpodobně mockupová data.


**Rozpory**
- **Text vs. screenshot**: název pruhu („Účet není aktivní“ vs. „Členství je neaktivní“), název tlačítka („Aktivovat členství“ vs. „Koupit členství“), nulové vs. nenulové statistiky.
- **Dobít ActiBony dlaždice**: na tomto Home je viditelná i pro neaktivní členství, ale podle `stranky-nema-clenstvi` (obr. 2) klik na dobití ActiBonů zobrazí blokující modal „Momentálně není možné dobit ActiBony, protože nemáte aktivní členství“. Není jasné, zda má být dlaždice viditelná (a jen blokovaná) nebo skrytá.
- **Styl**: screenshot je starý Balsamiq mockup v rámu prohlížeče, zatímco ostatní Home screenshoty (`business-021/022/023-clean.png`) jsou nové čisté rendery – je potřeba sjednotit vzhled a texty.
- Není specifikováno, zda se po kliknutí na „Koupit/Aktivovat členství“ otevírá nákup služeb jako stránka nebo modal, ani jaké členství lze vybrat.
- Chybí: přesný mechanismus prodloužení/aktivace po platbě, notifikace, co se stane s existujícími daty.


## Pozastavené členství - pohled administrátora (`business/predstrankapro-firmy-a-home/pozastavene-clenstvi-pohled-administratora`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pozastavene-clenstvi-pohled-administratora · důvěryhodnost: střední – čistý screenshot `business-022-clean.png` potvrzuje většinu textu, ale důvod pozastavení se v textu a na screenshotu (i v navazující knize Speciální stavy) liší.

**Shrnutí**
Domovská stránka firemního účtu ve stavu **pozastavené členství** (pohled administrátora). Pozastavení je signalizováno oranžovým pillem v hlavičce (s ikonou ⓘ) a oranžovým alert pruhem s důvodem/odkazem na řešení. Statistiky i peněženka zůstávají viditelné. Pozastavení blokuje novou inzerci, ale nesmí smazat existující data.


**Uživatelský průběh**
1. Uživatel s pozastaveným členstvím se přihlásí → Home zobrazí oranžový pill v hlavičce a oranžový pruh „Členství CLASSIC je pozastaveno“ s důvodem a odkazem „Více info zde“.
2. Klik „Více info zde“ (nebo ⓘ v hlavičce) → info modal s důvodem pozastavení a seznamem funkcí, které nelze dočasně využívat (viz `stranky-pozastavene-clenstvi-ii`, obr. 1).
3. Statistiky a peněženka zůstávají viditelné (jen čtení).
4. Pokus o novou inzerci → blokováno hláškou „Momentálně není možné inzerovat nabídky / Členství je pozastaveno“ (viz navazující stránka).
5. Klik na dlaždice/karty (Nová nabídka, Neposouzené odpovědi, přehledy, souhrny) → příslušné sekce, ale akce vyžadující aktivní členství jsou blokované.


**Pravidla**
- Stav: členství je pozastaveno (CLASSIC).
- **Pozastavení musí blokovat novou inzerci, ale nesmí smazat existující data.**
- Text: důvodem je **neuhrazená platba**; screenshot: **„Ověřuje se identita vaší firmy“**; mockup v `stranky-pozastavene-clenstvi-ii` uvádí i „Opakované vulgarity ve vašich nabídkách“.
- Statistiky a peněženka zůstávají viditelné (na rozdíl od skrytí peněženky u podúčtu bez práva).
- Text: „odkazem na řešení“ → v UI „Více info zde“ + ⓘ.
- Poznámka pro vývoj: pozastavení blokuje novou inzerci, nemaže existující data.


**Rozpory**
- **Důvod pozastavení**: text „neuhrazená platba“ vs. screenshot „Ověřuje se identita vaší firmy“ vs. mockup `stranky-pozastavene-clenstvi-ii` „Opakované vulgarity ve vašich nabídkách“. Není jasné, kolik důvodů existuje a zda se zobrazují stejně.
- **Odkaz na řešení**: text odkazuje na „Objednávky a faktury“; UI má „Více info zde“ a ⓘ → info modal (kde je v mockupu fialová poznámka, že finální řešení ověření datovou schránkou/stránkou „O účtu“ ještě není rozhodnuté).
- **Starší mockup** `home.png` v knize Speciální stavy má v horním proužku „Členství CLASSIC je platné ještě 325 dní“ a jen 3 řádky v Přehledu nabídek / 3 v Přehledu uchazečů – rozpor s tímto čistým renderem (4 řádky + Zablokované).
- Není vysvětleno, jak dlouho pozastavení trvá a jak se prodlužuje členství po ověření (řešeno v info modalu druhé stránky).
- Chybí: zda administrátor vidí tlačítko na vyřešení/platbu, či jen info.


## Aktivní členství - pohled uživatele (`business/predstrankapro-firmy-a-home/aktivni-clenstvi-pohled-uzivatele`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/aktivni-clenstvi-pohled-uzivatele · důvěryhodnost: nízká–střední – screenshot `business-023-clean.png` ukazuje Home podúčtu bez peněženky/dlaždice Dobít ActiBony, ale textem popisované okno „Nová pro firmy dodat AB“ na screenshotu vůbec není.

**Shrnutí**
Pohled běžného (pod)uživatele firemního účtu s aktivním členstvím, který má omezená práva – nemůže dobíjet ActiBony ani využívat některé další funkce (peněženka, správa peněženky). Home zobrazuje jen dlaždice Nová nabídka a Neposouzené odpovědi a karty Přehled nabídek a Přehled uchazečů; peněžní souhrny nejsou vidět.


**Uživatelský průběh**
1. Podúčet s aktivním členstvím se přihlásí → Home „Přehled uživatele František Novák / Microsoft Czech Republic a.s.“ s textem „Členství CLASSIC je platné ještě 325 dní“.
2. Vidí jen dlaždice Nová nabídka a Neposouzené odpovědi (4 Odpovědi) a karty Přehled nabídek + Přehled uchazečů.
3. Pokus o dobití ActiBonů (dle textu otevření okna „Nová pro firmy dodat AB“) → hlášení, že dobrovolné kredity může dobíjet pouze administrátor účtu + informace o částce za dobití; dobití provádí administrátor.
4. Klik „Nabídky“ / „Odpovědi“ / dlaždice / karty přehledů → příslušné sekce (implikováno).
5. Změna práv podúčtu se řídí nastavením v „Právech uživatele“ (odkaz).


**Pravidla**
- Stav: přihlášený uživatel je podúčet bez práva spravovat peněženku.
- Podúčet nemůže dobíjet ActiBony; dobití provádí pouze administrátor účtu.
- Podúčet jen vidí stav peněženky (text) – na screenshotu Home nejsou peněžní karty vůbec zobrazené.
- Práva podúčtu se řídí nastavením v „Právech uživatele“.
- Aktivní členství CLASSIC, platné ještě 325 dní.


**Rozpory**
- **Chybí klíčový screenshot modalu** „Nová pro firmy dodat AB“ – text ho popisuje, ale přiložený obrázek ho neobsahuje. Není jasné, kde/čím se okno otevírá (kliknutí na co, když dlaždice Dobít ActiBony na Home není?).
- **Viditelnost peněženky**: text „podúčet jen vidí stav peněženky“ vs. screenshot bez Souhrnu ActiBonů / Souhrnu placených inzercí.
- Formulace „Nová pro firmy dodat AB“ je nejasná (pravděpodobně název tlačítka/okna pro dobití ActiBonů) – chybí přesné UI labely.
- Chybí: jaké další funkce podúčet nemůže (text jen obecně „některé další funkce“), kde se nastavují práva (odkaz „Práva uživatele“), zda je rozdíl mezi „uživatelem“ a „podúčtem“.


## Homepage a přihlášení (`business/predstrankapro-firmy-a-home/homepage-a-prihlaseni`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/homepage-a-prihlaseni · důvěryhodnost: nízká – stránka nemá žádný screenshot (0 obrázků) a text je pouze dvě věty; obsah homepage a přihlášení pro firmy není v podkladech rozpracovaný.

**Shrnutí**
Místo pro specifikaci **homepage a přihlášení pro firmy** (Business portál). Text výslovně uvádí, že popis homepage a přihlášení není v podkladech rozpracovaný. Do spuštění projektu běží na business stránce odpočet – viz stránka Předstránka. Jediný odkaz směřuje na Předstránku.


**Uživatelský průběh**
1. Firma navštíví business vstupní bod před spuštěním projektu → zobrazí se odpočet (Předstránka) → viz `business/predstrankapro-firmy-a-home/predstranka`.
2. Klik na odkaz Předstránka (v textu stránky) → přechod na Předstránku.
3. Přihlášení firmy: krok bez specifikace (na Předstránce je v hlavičce tlačítko „Přihlášení“; cíl není na této stránce popsán).
4. Po spuštění projektu / po přihlášení: cílový stav není v podkladech definován (pravděpodobně Home firemního účtu dle dalších stránek knihy – aktivní/neaktivní/pozastavené členství – ale není to na této stránce potvrzeno).


**Pravidla**
- Text: „Stav: popis homepage a přihlášení není v podkladech rozpracovaný.“
- „Do spuštění projektu běží na business stránce odpočet – viz Předstránka.“
- Žádná další business pravidla, validace ani stavový automat nejsou uvedeny.


**Rozpory**
- **Chybí obrázek** – stránka je zcela bez screenshotů; text sám přiznává, že podklad není rozpracovaný.
- Otevřené otázky:
  - Jak vypadá business homepage po spuštění projektu (rozcestník, landing, přihlášení)?
  - Jak vypadá přihlašovací formulář pro firmy (pole, labely, zapomenuté heslo, „zůstat přihlášen“, registrace, chybové stavy)?
  - Je přihlášení pro firmy oddělené od „Přihlášení uchazeče“? (Mockupy v `uzivatel-nema-prava` obr. 12–14 používají stránku „Přihlášení uchazeče“ pro chybové stavy účtu.)
  - Kam vede přihlášení firmy (Home firemního účtu ve stavu aktivní/neaktivní/pozastavené členství)?
  - Je odpočet na business homepage totožný s Předstránkou, nebo je mezi nimi rozdíl?


## Pro firmy (`business/predstrankapro-firmy-a-home/pro-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/predstrankapro-firmy-a-home/page/pro-firmy · důvěryhodnost: střední – čistý screenshot `business-024-clean.png` je detailní, ale textový popis zmiňuje blok „postup jak to funguje“, který na screenshotu není (místo něj jsou sekce „Kde můžete oslovit uchazeče“ a „Firmy které se k nám už přidali“), a FAQ je jen placeholder.

**Shrnutí**
Prezentační (marketingová) stránka **Pro firmy** na Business portálu ActiJobs – vysvětluje, co portál nabízí (roční členství, ceny, funkce), ukazuje připravované funkce, země, existující firmy a FAQ, a vede k registraci firmy. Je to veřejná landing page před registrací/přihlášením firmy; liší se od Předstránky absencí odpočtu a textem hero.


**Uživatelský průběh**
1. Návštěvník otevře stránku Pro firmy → vidí hero „Roční členství s neomezenou inzerci práce již za 7 999 Kč“ a tlačítko „Registrace inzerenta“.
2. Klik „Registrace inzerenta“ → registrace firmy (`registrace`).
3. Klik „Kompletní ceník ›“ / „Ceník ›“ → ceník (`business/cenik/prehled`).
4. Klik „Zakoupit členství ›“ → nákup služeb / členství.
5. Klik „Začít inzerovat ›“ → registrace / inzerce.
6. Klik „Přidat se do ActiJobs ›“ → registrace firmy.
7. Klik na položku FAQ → rozbalení odpovědi (text; na screenshotu jsou jen placeholdery bez zobrazené interakce).
8. Klik „Pro uchazeče“ v hlavičce → veřejný portál pro uchazeče.
9. Klik „Přihlášení“ → přihlášení firmy; hamburger → menu.


**Pravidla**
- Prezentační stránka pro firmy – vysvětluje nabídku portálu a vede k registraci.
- Ceny v hero/sekci: roční členství od 999 Kč (omezená inzerce) a neomezená inzerce od 7 999 Kč.
- Obsah je marketingový; **texty se musí brát z překladových balíčků, ne napevno** (poznámka pro vývoj).
- Aktivní akce: klik na tlačítko v hero → registrace firmy; klik na položku FAQ → rozbalení odpovědi (text).
- Žádná validace ani stavový automat (veřejná stránka).


**Rozpory**
- **Chybí blok „postup jak to funguje“** (text ho zmiňuje, screenshot ne).
- **FAQ** je v mockupu jen s lorem ipsum a slovem „Otázka“ – nejsou skutečné otázky/odpovědy ani vidět rozbalovací interakce; nelze ověřit chování akordeonu.
- Screenshot je téměř identický s Předstránkou (`business-020-clean.png`) – liší se jen hero (bez odpočtu, text „Roční členství s neomezenou inzerci práce již za 7 999 Kč“, tlačítko „Registrace inzerenta“ místo „Registrujte vaši firmu“) a hlavičkou (přidáno „Pro uchazeče“). Není jasné, zda jde o dvě samostatné stránky, nebo stejnou šablonu v různém stavu (před/po spuštění).
- Text zmiňuje „uživatelé“ ve mřížce výhod, ale dlaždice jsou konkrétně: Inzerce pracovních nabídek, Správa odpovědí, Roční inzerce od 999 Kč, ActiBony, Roční neomezená inzerce od 7 999 Kč, Zvýraznění/zvýhodnění, Správa inzerátů, Transparentní systém kreditů.
- Chybí skutečné texty FAQ, cílové URL tlačítek (jen obecně registrace / ceník / nákup), jazykové varianty.


## Přehled (`business/cenik/prehled`)

- URL: https://bookstack.vpn.actijobs.com/books/cenik/page/prehled · důvěryhodnost: vysoká – text přesně sedí s oběma čistými screenshoty (`business-025-clean.png` na stránce, `business-026-clean.png` v okně); tabulky jsou plně čitelné.

**Shrnutí**
Ceník portálu ActiJobs (Business) – přehled ročních členství (SOLO, TRIO, CLASSIC, PLUS, PREMIUM, MAXI), ceník inzercí (BRONZE/SILVER/GOLD/PLATINUM dle typu členství) a ceník ActiBonů. Stránka je dostupná jednak jako samostatná stránka s hlavičkou a patičkou, jednak jako modální okno (např. při nákupu služeb), aby uživatel neopustil objednávku. Některé položky mají ikonu nápovědy ⓘ otevírající info okno (viz Info a nápověda).


**Uživatelský průběh**
1. Návštěvník otevře Ceník (z patičky / odkazu „Ceník“ / „Kompletní ceník“) → zobrazí se stránka s hlavičkou a patičkou.
2. Uživatel v nákupu služeb klikne na odkaz/ikonu ceníku → otevře se modální okno „Ceník“ se stejným obsahem (neztratí rozpracovanou objednávku).
3. Klik na ikonu ⓘ u položky (např. Inzerce zdarma, ActiBony, Logo v inzerátech…) → otevře se info okno s vysvětlením (viz `info-a-napoveda`).
4. Klik „Porovnání“ (v kartě Ceník ročního členství) → přepne na srovnávací tabulku (`business/cenik/porovnani`).
5. V modálním okně klik „Zavřít“ nebo X → návrat na předchozí obrazovku (objednávku).
6. Odkaz „zde“ u slev pro státní a veřejnou správu → stránka s informacemi o slevách (cíl není na stránce definován).
7. Klik na patičkové odkazy → Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.


**Pravidla**
- Ceny jsou uvedené **bez DPH**; slevy pro subjekty státní a veřejné správy existují (odkaz).
- Roční členství: SOLO 999 Kč, TRIO 3 999 Kč, CLASSIC 7 999 Kč (−20 %), PLUS 15 999 Kč (−20 %), PREMIUM 29 999 Kč (−25 %), MAXI 49 999 Kč (−28 %).
- Inzerce zdarma v rámci členství: SOLO 1× souběžně BRONZE, TRIO 3× souběžně BRONZE, CLASSIC neomezeně BRONZE, PLUS neomezeně SILVER (4× top), PREMIUM neomezeně SILVER (4× top), MAXI neomezeně GOLD (6× top + grafické zvýraznění).
- Ceny v AB dle členství: CLASSIC a nižší platí plnou cenu 500/1 500/3 000 AB (kromě free úrovně), PLUS má SILVER zdarma, PREMIUM má SILVER zdarma + 33 % slevu na GOLD/PLATINUM, MAXI má GOLD zdarma + 50 % slevu na PLATINUM.
- ActiBony: čím větší balíček, tím větší „vyhodnější“ (10 % / 15 % / 20 %); 120 000 AB je „K balíčku AB členství MAXI zdarma“ (růžová tečka).
- Poznámka pro vývoj (ze stránky Porovnání, vztahuje se i sem): řádky i sloupce se generují z definice členství – napevno v šabloně být nemají.
- Ceník je stejný obsah na stránce i v modálním okně.


**Rozpory**
- Menší nekonzistence v názvech: v kartách členství PLUS/PREMIUM je „33% sleva na zvýraznění inzerce“ / MAXI „50% sleva na zvýraznění inzerce“, v Porovnání je řádek „Sleva na zvýhodněnou inzerci“ – terminologie zvýraznění vs. zvýhodnění.
- Ceník inzercí uvádí pro SILVER/GOLD/PLATINUM „Logo“ ✓ jen u GOLD/PLATINUM, „Grafické zvýraznění“ ✓ jen u GOLD/PLATINUM, „Horká nabídka“ jen PLATINUM 14 dní – odpovídá kartám členství? (PLUS/PREMIUM mají „Logo v inzerátech“, MAXI „Významný zaměstnavatel“; karty členství nepopisují Horkou nabídku – je jen v ceníku inzercí.)
- Cena PREMIUM: karta uvádí „33% sleva na zvýraznění inzerce“ a v ceníku inzercí jsou u PREMIUM přeškrtnuté ceny GOLD 1 000 AB (−33 %) a PLATINUM 2 000 AB (−33 %) – sedí.
- Odkaz „zde“ u slev pro státní a veřejnou správu nemá v podkladu cílovou URL.
- Odkazy „Porovnání“ a „Zavřít“ v modálu: není popsáno, zda „Porovnání“ přepne obsah modalu, nebo otevře nové okno/stránku.
- Chybí: informace o DPH sazbě, měně (Kč/AB), platnosti cen, způsobu nákupu/zvýhodnění.


## Porovnání (`business/cenik/porovnani`)

- URL: https://bookstack.vpn.actijobs.com/books/cenik/page/porovnani · důvěryhodnost: vysoká – text sedí s oběma čistými screenshoty (`business-027-clean.png` na stránce, `business-028-clean.png` v okně); tabulky jsou plně čitelné.

**Shrnutí**
Porovnávací tabulka členství a služeb ActiJobs. Zobrazuje se na stránce (s hlavičkou/patičkou) i v modálním okně (stejná tabulka). Nad srovnáním členství (SOLO–MAXI) obsahuje i ceník inzercí a ceník ActiBonů. Hodnoty jsou odlišeny ikonami (✓ / ×) a počtem; řádky i sloupce se generují z definice členství (nemají být napevno v šabloně).


**Uživatelský průběh**
1. Návštěvník klikne v Ceníku na „Porovnání“ → zobrazí se Porovnání jako stránka.
2. V Porovnání klikne na „Přehled“ → přepne zpět na Přehled ceníku (`business/cenik/prehled`).
3. V modálním okně (např. z nákupu služeb) otevře Porovnání → stejná tabulka v modálním okně „Ceník“.
4. Klik „Zavřít“ / X → návrat na předchozí obrazovku.
5. Klik na ikonu ⓘ u řádků (Platnost členství, Inzerce zdarma, ActiBony, Sleva na zvýhodněnou inzerci, Logo v inzerátech, Významný zaměstnavatel, Uživatelský účet, Inzertní profil, Správa inzerátů, Správa odpovědí) → info okno s vysvětlením (viz Info a nápověda).
6. Odkaz „zde“ (slevy pro státní a veřejnou správu) → info/stránka o slevách (URL není uvedena).
7. Patička → Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.


**Pravidla**
- Stejná pravidla jako Přehled: ceny bez DPH; slevy pro státní a veřejné správce; platnost členství 365 dní u všech úrovní.
- **Řádky i sloupce se generují z definice členství – napevno v šabloně být nemají.**
- Stejná tabulka na stránce i v modálním okně.
- Hodnoty odlišeny barvou a ikonami: zaškrtnutí ✓, křížek ×, počet.


**Rozpory**
- Text nazývá řádek „Sleva na zvýraznění inzerce“ (v Přehledu karty členství) vs. „Sleva na zvýhodněnou inzerci“ (tabulka Porovnání) – terminologická nekonzistence.
- Titulek modálního okna je „Ceník“ (ne „Porovnání“) – v modálu není vidět, zda je otevřený Přehled nebo Porovnání kromě obsahu (tabulka vs. karty).
- Hodnoty v tabulce jsou kombinací ✓/×/textu; text zmiňuje „odlišeny barvou“ – na screenshotu jsou převážně šedé/teal odstíny a ✓/×, bez výrazného barevného kódování (kromě přeškrtnutých cen a červených %).
- U řádku „Inzerce zdarma“ je v Porovnání u PREMIUM „Automatický top 4x“ a „Grafické zvýraznění ×“ (shodné s Přehledem); u MAXI „6x“ a ✓. Sedí s Ceníkem inzercí (SILVER 4x, GOLD 6x).
- Není popsáno chování tlačítka „Přehled“ v modálním okně (zda v modálu existuje – na obr. 2 je místo něj jen „Zavřít“).
- Cíl odkazu „zde“ není v podkladu.


## Info a nápověda (`business/cenik/info-a-napoveda`)

- URL: https://bookstack.vpn.actijobs.com/books/cenik/page/info-a-napoveda · důvěryhodnost: vysoká – všech 6 info modálů je čitelně na contact sheetu i v textu a texty sedí; drobná neshoda je v podtitulu modalu č. 2 (text vs. obrázek).

**Shrnutí**
Sada **vysvětlujících info modálů** k jednotlivým položkám ceníku ActiJobs. Otevírají se kliknutím na ikonu nápovědy ⓘ u položky v ceníku (Přehled / Porovnání). Každý modal má titulek „Info“, podtitul s názvem vysvětlované položky, textové odrážky a zavírací X. Témata: inzerce zdarma v rámci členství (limit 1 inzerát), inzerce zdarma – neomezené množství, ActiBony, Logo v inzerátech, Sleva na zvýraznění inzerce, Významný zaměstnavatel.


**Uživatelský průběh**
1. Uživatel je na Ceníku (Přehled nebo Porovnání, na stránce nebo v modálním okně) a klikne na ikonu nápovědy ⓘ u položky (např. „Max. 1 souběžně vystavená inzerce BRONZE zdarma“, „ActiBony“, „Logo v inzerátech“, „Sleva na zvýraznění inzerce“, „Významný zaměstnavatel“).
2. Systém otevře info modal „Info“ s podtitulkem a vysvětlujícím textem k dané položce.
3. Uživatel klikne na X (teal kruh vpravo nahoře) → modal se zavře a vrátí na ceník.


**Pravidla**
- **Inzerce zdarma v rámci členství (limit)**: po dobu 1 roku (365 dní) max. 1 vystavený inzerát zdarma; lze vystavovat opakovaně po dobu 1 roku (365 dní); další nebo zvýrazněné inzerce lze dokoupit za ActiBony (kredity).
- **Inzerce zdarma – neomezené množství**: po dobu 1 roku (365 dní) neomezené množství inzerátů zdarma; zvýrazněné inzerce lze dokoupit za ActiBony (kredity).
- **ActiBony**: kredity pro nákup zvýrazněné inzerce; součást členství nebo lze dokoupit.
- **Logo v inzerátech**: zobrazuje se ve výpisu nabídek a v detailu nabídky.
- **Sleva na zvýraznění inzerce**: sleva na inzerce, které zvýrazňují nabídku ve výpisu a v detailu nabídek.
- **Významný zaměstnavatel**: logo na hlavní stránce (rotující zobrazení), logo ve výpisu nabídek v panelu „Významní zaměstnavatelé“, označení „Významný zaměstnavatel“ v detailu nabídky, grafické zvýraznění ve výpisu inzerentů.
- Modaly se otevírají kliknutím na ikonu nápovědy u položky ceníku.


**Rozpory**
- **Podtitul modalu č. 2**: obrázek má „Inzerce zdarma v rámci členství“, text stránky má nadpis „Inzerce zdarma – neomezené množství“ (v ceníku je tato položka u členství CLASSIC popsaná jako „Neomezený počet inzerci BRONZE zdarma“). Pravděpodobně copy-paste chyba v mockupu.
- **Drobné textové rozdíly**: „Sleva na inzerce…“ (bez čárky) vs. text „Sleva na inzerce, které…“; text u Významného zaměstnavatele používá uvozovky ‚‘ vs. obrázek „“ – kosmetické.
- **Odkazy na další témata**: v Ceníku/Porovnání jsou ikony ⓘ i u položek „Platnost členství“, „Uživatelský účet“, „Inzertní profil“, „Správa inzerátů“, „Správa odpovědí“, „Horká nabídka“, „Automatický top“, „Vystavené“, „Grafické zvýraznění“ – tato stránka obsahuje jen 6 modalů, další témata nejsou zdokumentovaná.
- Není popsáno, zda se modal dá zavřít klikem mimo okno / Esc (na obrázcích jen X).
- Chybí nadpis/podtitul „Inzerce zdarma – neomezené množství“ jako samostatný modalní podtitul.


## Modální okno speciální slevy (`business/cenik/modalni-okno-specialni-slevy`)

- URL: https://bookstack.vpn.actijobs.com/books/cenik/page/modalni-okno-specialni-slevy · důvěryhodnost: vysoká pro vzhled modalu (1 screenshot přesně sedí); střední pro popis právních forem – text zkracuje/přeznačuje názvy oproti screenshotu.

**Shrnutí**
Modální okno `Speciální slevy` vysvětluje, že subjekty státní správy, veřejné správy a neziskového sektoru dostanou slevu na členství automaticky po registraci v nákupu služeb. Zobrazuje přehled slev na členství (přeškrtnutá původní cena vs. zvýhodněná cena) a výčet právních forem subjektů, které na slevu mají nárok. Jde o informační přehled, ne o formulář pro zadání slevového kódu.


**Uživatelský průběh**
1. Uživatel na ceníku / v nákupu služeb otevře odkaz na speciální slevy → systém zobrazí modal `Speciální slevy` (obrázek 1).
2. Uživatel si přečte podmínku automatického uplatnění slevy a přehled slev na členství SOLO/TRIO/CLASSIC a právních forem 100/101/104 → žádný kód se nezadává.
3. Klik na `Zavřít` nebo na teal `X` v hlavičce → modal se zavře a uživatel zůstává na výchozí stránce (odkaz `Související: Přehled ceníku`).
4. Větev uplatnění slevy: subjekt s právní formou 100, 101 nebo 104 se zaregistruje v nákupu služeb → sleva se projeví automaticky (bez ručního kroku uživatele).


**Pravidla**
- Sleva se aplikuje automaticky podle typu subjektu (právní formy), nikoli ručním zadáním kódu.
- Podmínka nároku: subjekt státní správy, veřejné správy nebo neziskového sektoru / právní forma 100, 101, 104; projeví se po registraci v nákupu služeb.
- Sleva na členství dle screenshotu: SOLO 999 → 199 Kč, TRIO 3 999 → 399 Kč, CLASSIC 7 999 → 999 Kč (sleva cca 80 %).
- Žádná validační pravidla (žádné vstupy).


**Rozpory**
- Text zkresluje právní formy: „100 (fyzická osoba)“ vs. screenshot `100. Podnikající osoba tuzemská`; text vynechává „dle živnostenského zákona“ u 101 a „zapsaný v obchodním rejstříku“ u 104.
- Text nazývá 100/101/104 „kódy na míru“, screenshot je prezentuje jako právní formy subjektů s nárokem na slevu (pravděpodobně kódy právních forem, ne slevové kupóny).
- Není uvedeno, odkud se modal otevírá (jaké tlačítko/odkaz na ceníku nebo v nákupu služeb) ani zda je dostupný nepřihlášeným.
- Chybí informace, zda se ceny SOLO/TRIO/CLASSIC vztahují k ročnímu nebo jinému období (screenshot jen částka).


## Stránka nákup služeb v defaultním stavu (`business/nakup-sluzeb/stranka-nakup-sluzeb-v-defaultnim-stavu`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/stranka-nakup-sluzeb-v-defaultnim-stavu · důvěryhodnost: střední – jeden plný screenshot sedí na základní layout, ale popis v textu používá jiné názvy bloků než screenshot a zmiňuje věci (nedokončená objednávka), které na defaultním screenshotu nejsou.

**Shrnutí**
Výchozí (prázdný) stav stránky `Nákup služeb` v prostředí ActiJobs Business: firma zde vybírá členství, balíček ActiBonů, kontroluje fakturační subjekt, případně zadá promo kód a interní číslo objednávky, zvolí platební metodu a vidí průběžný souhrn ceny. Tlačítkem `Pokračovat` přechází k rekapitulaci objednávky. Stránka slouží k sestavení jedné objednávky a jejímu přepočtu podle zvolených položek.


**Uživatelský průběh**
1. Přihlášený uživatel otevře `Účet společnosti → Nákup služeb` → zobrazí se defaultní stav: prázdné selecty `Členství` a `AktiBony`, souhrn 0 Kč, předvyplněný fakturační subjekt `Google Czech Republic s.r.o.` (`IČO: 27604977`), prázdný promo kód a interní číslo, nevybraná platební metoda.
2. Změna `Členství` v selectu → systém přepočítá cenu v souhrnu (`Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`) → hodnoty se propíšou do souhrnu.
3. Změna `AktiBony` v selectu → systém přepočítá cenu v souhrnu → částka se aktualizuje.
4. Zadání `Promo kód` a klik `Uplatnit` → validace na serveru (podle typu kódu pak potvrzovací okno / chyba – viz stránky `Podmíněný`, `Nepodmíněný`, `Souhrn - Promokody`) → výsledek se projeví v souhrnu.
5. Volitelně vyplnění `Vaše interní číslo objednávky` (textové pole).
6. Volba `Platební metoda` (select; nabídka se řídí státem/členstvím, první platba omezuje na bankovní převody – viz stránka `Souhrn - stavy Platební metody`).
7. Klik na `Pokračovat` → přechod na `Rekapitulace objednávky` (modal s tlačítky `Zrušit` / `Objednat a zaplatit`).
8. Klik na `Ceník` v hlavičce karty `Objednávka` → přehled ceníku.
9. Klik na ikonu úpravy u `Fakturační subjekt` → úprava fakturačních údajů (detail na stránce `Fakturační údaje`).


**Pravidla**
- Ceny jsou uvedené bez DPH; DPH je 21 %, celková cena = cena bez DPH + DPH 21 % (0 Kč v defaultu).
- Změna členství nebo počtu ActiBonů okamžitě přepočítá cenu v souhrnu.
- Promo kód se validuje na serveru (ne v prohlížeči).
- Nelze vytvořit více objednávek najednou – dokud visí nedokončená objednávka, musí být viditelná (z textu).
- Fakturační subjekt se bere z účtu; v objednávce se nemění (ikona editace ale existuje – rozpor, viz níže).
- Bez vyplnění povinných voleb (členství, platební metoda) nelze reálně dokončit objednávku – explicitní validační hlášky nejsou na stránce popsány.


**Rozpory**
- Text: „bloky Objednávka (balíček členství, počet ActiBonů), Fakturační údaje, Promo kód, Platební metoda a Souhrn“ vs. screenshot: karta `Objednávka` (Členství, AktiBony) + karta `Souhrn` (ceny, Fakturační subjekt, Promo kód, interní číslo, Platební metoda, Pokračovat).
- Poznámka pro vývoj říká, že fakturační subjekt se v objednávce nemění, ale screenshot u něj ukazuje ikonu úpravy (tužka).
- Text zmiňuje, že dokud visí nedokončená objednávka, musí být viditelná – v defaultním screenshotu žádný blok nedokončené objednávky není (řeší jiné stránky).
- Není popsáno, zda jsou `Členství`/`AktiBony`/`Platební metoda` povinné a jaké chybové hlášky se zobrazí při kliku na `Pokračovat` bez vyplnění.
- Není jasné, co přesně dělá ikona úpravy u fakturačního subjektu (otevírá `Fakturační údaje`?).


## Souhrn (`business/nakup-sluzeb/souhrn`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn · důvěryhodnost: střední – screenshot přesně ukazuje vyplněný souhrn, ale text popisuje řádky `Balíček`, `Délka` a oranžové upozornění „pokud účet není aktivní“, což screenshot nemá (místo toho má oranžové upozornění k ověření identity firmy u první objednávky).

**Shrnutí**
Komponenta/karta `Souhrn` na stránce Nákup služeb je rekapitulace objednávky: vypisuje zvolené členství, počet ActiBonů, cenu bez DPH, DPH 21 % a cenu celkem s DPH, dále fakturační subjekt (s checkboxem veřejné správy), promo kód, interní číslo objednávky a platební metodu. Text ji označuje za jediný zdroj pravdy pro částku – rekapitulace i platba musí vycházet ze souhrnu. Ukázka zachycuje vyplněný stav (Členství CLASSIC + 30 000 AB) s oranžovým upozorněním k první objednávce.


**Uživatelský průběh**
1. Uživatel na stránce Nákup služeb zvolí členství a ActiBony → karta `Souhrn` zobrazí řádky `Členství <tier>` + `<počet> AB` a přepočítá `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`.
2. Systém zobrazí fakturační subjekt z účtu (`Google Czech Republic s.r.o.`, `IČO: 27604977`); pro firmu je dostupný checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`.
3. Uživatel může zaškrtnout checkbox veřejné správy → fakturační subjekt se přepne do režimu osoby nepovinné k dani (checkbox je vidět i v rekapitulaci/objednávce).
4. Uživatel zadá promo kód a klikne `Uplatnit` → serverová validace → kód se zobrazí jako uplatněný nebo chyba (viz `Souhrn - Promokody`).
5. Uživatel vyplní `Vaše interní číslo objednávky`.
6. Uživatel zvolí `Platební metoda` ze selectu → pokud jde o první objednávku a zvolí bankovní převod, zobrazí se oranžové upozornění k ověření identity firmy a yellow label `Pouze u první platby` (viz stránka `Souhrn - stavy Platební metody`).
7. Klik na `Pokračovat` → přechod na `Rekapitulace objednávky`; částka v rekapitulaci a platbě musí vycházet ze souhrnu.


**Pravidla**
- Souhrn je jediný zdroj pravdy pro částku – rekapitulace i platba musí vycházet z něj.
- DPH 21 %: kontrola výpočtu ve screenshotu: 52 999 × 0,21 = 11 129,79 Kč; 52 999 + 11 129,79 = 64 128,79 Kč (sedí).
- Prázdné řádky se nezobrazují (např. promo kód, pokud není zadaný).
- U první objednávky se ověřuje identita firmy pomocí názvu bankovního účtu (Obchodní podmínky článek 8 odstavec 3) → povoleny pouze online a offline bankovní převody; platba musí být z účtu patřícího firmě (ve screenshotu chybně „Microsoft Czech Republic s.r.o.“ – viz Rozpory).
- Checkbox veřejné správy se zobrazuje pouze pokud je subjekt firma (dle stránky `Souhrn - Stavy fakturačního subjektu`).
- Bez zaškrtnutí souhlasu v rekapitulaci nelze objednávku odeslat (viz `Rekapitulace objednávky`).


**Rozpory**
- **Text vs. screenshot – řádky souhrnu:** text `Balíček`, `Délka`, `Cena` vs. screenshot `Členství CLASSIC`, `30 000 AB`, `Cena bez DPH`, `DPH 21%`, `Cena celkem s DPH`; pole/řádek `Délka` na screenshotu není.
- **Text vs. screenshot – warning:** text „oranžové upozornění, pokud účet není aktivní“ vs. screenshot warning k ověření identity firmy u první objednávky.
- **Název firmy ve warningu:** fakturační subjekt `Google Czech Republic s.r.o.` vs. warning „Platbu proveďte z účtu patřící firmě "Microsoft Czech Republic s.r.o."“ (zjevně mockupová nekonzistence).
- **Ikona editace u fakturačního subjektu** vs. pravidlo „fakturační subjekt se bere z účtu; uživatel ho v objednávce nemění“.
- Není vysvětleno, jak se mění souhrn při uplatnění promo kódu (přidává řádek? mění cenu?) – screenshoty jiných stránek ukazují např. `+ 30 000 AB` nebo `- 1 999 Kč`.
- Chybí stav neaktivního účtu, který text zmiňuje.


## Souhrn - Stavy summary listu (`business/nakup-sluzeb/souhrn-stavy-summary-listu`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-summary-listu · důvěryhodnost: nízká – text popisuje zobrazování/skrývání řádků a „stavové pruhy (akce, roční členství)“, ale jediný screenshot ukazuje něco jiného: dva souhrny s variantními žlutými pruhy `Nabídka na míru` a `Sleva na objednávku` (slevy v červené), bez promo kódu a bez „akce / roční členství“. Nejde tedy o dokumentaci stavů skrývání řádků, ale spíš o varianty souhrnu s nabídkou na míru / slevou.

**Shrnutí**
Stránka má dokumentovat, jak se v souhrnném seznamu objednávky zobrazují nebo skrývají jednotlivé řádky podle toho, co uživatel vyplnil (prázdné řádky jako promo kód se nemají zobrazovat). Přiložený screenshot však zachycuje dvě varianty karty `Souhrn`: variantu s žlutým pruhem `Nabídka na míru` (jedna položka 49 999 Kč včetně členství PREMIUM a AB) a variantu s žlutým pruhem `Sleva na objednávku` (dvě položky se slevami v červené). Těžištěm je tedy spíš vizuální označení typu souhrnu a řádků se slevou než skrývání prázdných řádků.


**Uživatelský průběh**
1. Uživatel sestavuje objednávku (členství/ActiBony/promo kód) → komponenta `Souhrn` zobrazuje jen řádky, které mají hodnotu (prázdné řádky se nezobrazují).
2. Varianta s nabídkou na míru: objednávka obsahuje položku `Nabídka na míru` → souhrn zobrazí kartu se žlutým pruhem `Nabídka na míru`, pod názvem složení (`Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`) a ceny bez DPH / DPH 21 % / celkem s DPH.
3. Varianta se slevou: na objednávku se uplatní sleva → souhrn zobrazí kartu se žlutým pruhem `Sleva na objednávku`; u každé položky je původní cena a pod ní červeně odečtená sleva; ceny bez DPH, DPH a celkem vycházejí z už po slevě.
4. Změna obsahu objednávky (přidání/odebrání položky, promo kódu) → řádky souhrnu se přepočítají / prázdné se skryjí.


**Pravidla**
- Prázdné řádky se nezobrazují (text; na screenshotu není žádný prázdný řádek).
- DPH je 21 % z ceny bez DPH; `Cena celkem s DPH` = `Cena bez DPH` + `DPH 21%`.
- Sleva na objednávku se odečítá per položka (zobrazená červeně pod cenou položky) a promítá se do `Cena bez DPH`.
- Nabídka na míru je jedna souhrnná položka (49 999 Kč) nahrazující standardní balíček (viz stránka `Souhrn - Nabídka na míru`: nelze kombinovat).
- Výpočty ve screenshotu sedí: 49 999 × 1,21 = 60 498,79 Kč; 42 300 × 1,21 = 51 183 Kč.


**Rozpory**
- **Hlavní rozpor:** text o skrývání prázdných řádků a pruzích „akce, roční členství“ vs. screenshot variant `Nabídka na míru` / `Sleva na objednávku`.
- Chybí screenshot stavu, kde je řádek skrytý (např. prázdný promo kód) – pravidlo je jen v textu.
- Není vysvětleno, co přesně spouští pruh `Sleva na objednávku` (promo kód? akce? sleva pro vybrané subjekty?) a zda lze kombinovat `Nabídka na míru` a slevu.
- Není uvedeno, zda se sleva počítá z ceny bez DPH (ve screenshotu ano, řádky jsou bez DPH).
- Výraz `summary list` vs. `Souhrn` karta – terminologie.


## Souhrn - Nabídka na míru (`business/nakup-sluzeb/souhrn-nabidka-na-miru`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-nabidka-na-miru · důvěryhodnost: střední – screenshot přesně zachycuje variantu souhrnu s položkou `Nabídka na míru` (a navazujícím formulářem), ale text uvádí jen „souhrn s položkou nabídky na míru a celkovou cenou“ a pravidlo o nekombinovatelnosti se standardním balíčkem; nezmíněné jsou použité AB (60 000), kompenzace +5 600 AB i uplatněný promo kód GTUDI500.

**Shrnutí**
Varianta komponenty `Souhrn` na stránce Nákup služeb, kdy objednávka obsahuje položku `Nabídka na míru` místo standardního členství. Karta ukazuje jednu souhrnnou položku Nabídka na míru (49 999 Kč) s podrobnostmi (Členství PREMIUM, 60 000 AB, + 5 600 AB za kompenzaci), dopočet DPH 21 % a celkovou cenu 60 498,79 Kč. Pod souhrnem následuje blok fakturačního subjektu, uplatněného promo kódu, interního čísla objednávky, platební metody a tlačítko `Pokračovat`.


**Uživatelský průběh**
1. Uživatel zvolí variantu `Nabídka na míru` (místo standardního balíčku členství) → v `Souhrn` se objeví jediná položka `Nabídka na míru` 49 999 Kč s podřádky `Členství PREMIUM`, `60 000 AB`, `+ 5 600 AB za kompenzaci`; nelze kombinovat se standardním balíčkem.
2. Systém dopočítá `Cena bez DPH` 49 999 Kč, `DPH 21%` 10 499,79 Kč, `Cena celkem s DPH` 60 498,79 Kč.
3. Uživatel zadá promo kód `GTUDI500` a klikne `Uplatnit` → server validuje a kód se zobrazí jako uplatněný řádek se zaškrtnutím, popisem `Členství PREMIUM, 50 000 AB` a ikonou koše pro odebrání.
4. Uživatel vyplní `Vaše interní číslo objednávky` (`IO36985214789654123`).
5. Uživatel vybere `Platební metoda` (zde `Fio banka` – `Online bankovní převod`).
6. Klik na `Pokračovat` → rekapitulace objednávky (částka musí vycházet ze souhrnu).
7. Klik na koš u uplatněného promo kódu → kód se odebere a souhrn se přepočítá (implicitní chování ikony koše).
8. Klik na ikonu editace u fakturačního subjektu → úprava fakturačních údajů.


**Pravidla**
- Nabídka na míru nahrazuje standardní balíček – nelze je kombinovat (poznámka pro vývoj).
- DPH 21 %: 49 999 × 0,21 = 10 499,79 Kč; celkem 60 498,79 Kč (sedí).
- Promo kód se validuje vždy na serveru (viz stránka `Souhrn - Promokody`); uplatněný kód lze odebrat košem.
- Souhrn je jediný zdroj pravdy pro částku.
- Nabídka na míru obsahuje `Členství PREMIUM`, `60 000 AB` a kompenzaci `+ 5 600 AB`.
- Pozn.: rozpor v popisu kódu – podřádek kódu říká `Členství PREMIUM, 50 000 AB`, zatímco položka nabídky na míru říká `60 000 AB` (+ 5 600 AB za kompenzaci).


**Rozpory**
- **50 000 AB vs. 60 000 AB:** uplatněný kód GTUDI500 má podřádek `Členství PREMIUM, 50 000 AB`, ale Nabídka na míru obsahuje `60 000 AB` (+ 5 600 AB za kompenzaci). Není jasné, jak kód do složení zasahuje (možná jen popis benefitu kódu).
- Chybí checkbox `Objednáváme službu jako veřejná správa` a oranžový warning „Pouze u první platby“, které jsou na souhrnu jinde – není jasné, zda se na nabídku na míru nevztahují, nebo jde jen o jiný stav/screenshot.
- Není popsáno, jak se nabídka na míru vytváří/konfiguruje (stránka `Nabídka na míru` mimo batch).
- Není vysvětleno, zda lze na nabídku na míru uplatnit slevu (`Sleva na objednávku` na stránce `Souhrn - Stavy summary listu`).
- Není zřejmé, proč je u fakturačního subjektu ikona editace, když se dle vývojové poznámky nemění.


## Offline převod (`business/nakup-sluzeb/offline-prevod`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/offline-prevod · důvěryhodnost: střední – screenshot 1 věrně odpovídá textu (stránka objednávky s proforma fakturou, platebními údaji a QR kódem); textová část `Modální okno` ale nesedí: popisuje modal se stejnými platebními údaji, screenshot 2 však zobrazuje modaly `Storno objednávky` a `Platba online` (výběr banky).

**Shrnutí**
Objednávka s offline platbou (bankovním převodem na proforma fakturu) ve stavu `Čeká na platbu`. Stránka objednávky ukazuje metadata objednávky, souhrn položek a cen, platební údaje (variabilní symbol, číslo účtu, SWIFT, IBAN) s QR kódem k platbě, doklad `Pro forma faktura` ke stažení a akce `Stornovat` / `Zaplatit online`. Uživatel může zůstat u offline převodu, nebo přejít na online platbu přes modal `Platba online` s výběrem banky; stornování se potvrzuje modalem `Storno objednávky`. Po spárování platby se objednávka sama přepne do stavu zaplaceno.


**Uživatelský průběh**
1. Uživatel v rekapitulaci objednávky zvolí offline platbu a odešle objednávku → systém vytvoří objednávku s proforma fakturou a QR kódem; modální okno se zavře a uživatel je zpět na stránce Nákup služeb, kde vidí nedokončenou objednávku (stav `Čeká na platbu`, platební metoda `Bankovním převodem - Pro forma faktura`).
2. Na stránce objednávky uživatel vidí metadata (datum, stav `Čeká na platbu`, interní číslo, splatnost do, platební metoda), souhrn objednávky (Členství CLASSIC 999 Kč, 50 000 AB 45 000 Kč, bez DPH 45 999 Kč, DPH 21 % 9 660 Kč, celkem 55 659 Kč), platební údaje (VS 190000096, účet 2900480379/2010, SWIFT FIOBCZPPXXX, IBAN CZ1820100000002900480379) a QR kód.
3. Uživatel klikne na ikonu stažení u `Pro forma faktura 40825215697` → stáhne se proforma faktura.
4. Uživatel může kliknout na `Zaplatit online` → otevře se modal `Platba online` se seznamem bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank; všechny `On-line bankovní převod`, radio).
5. V modalu `Platba online` uživatel vybere banku (např. `Air Bank`) → radio se označí, tlačítko `Zaplatit` z faded přejde na aktivní teal → klik `Zaplatit` → spustí se proces online platby (přesměrování na platební bránu – viz `Rekapitulace objednávky`).
6. V modalu `Platba online` klik `Zrušit` nebo X → modal se zavře bez platby, objednávka zůstává ve stavu `Čeká na platbu`.
7. Uživatel klikne na `Stornovat` → otevře se modal `Storno objednávky` (`Opravdu si přejete stornovat tuto objednávku`, `Objednávka 203012569`): klik `Ponechat` → zavření bez storna; klik `Stornovat` (červené) → objednávka se stornuje (dle screenshotu; důsledek pro stav není na stránce popsán).
8. Offline převod: uživatel uhradí částku na účet s VS a QR kódem → po spárování platby se objednávka sama přepne do stavu `zaplaceno`; do …


**Pravidla**
- Po zvolení offline platby se okno zavře a uživatel je zpět na Nákup služeb; visí mu nedokončená objednávka s offline platbou (Proforma faktura, QR kód atp.).
- Po spárování platby se objednávka sama přepne do stavu zaplaceno; do té doby zůstává viditelná.
- Dokud nedokončená objednávka existuje, nelze vytvořit novou (stejné pravidlo jako u `Nedokončená online platba`).
- V modalu `Platba online` nelze odeslat platbu bez výběru banky – tlačítko `Zaplatit` je vizuálně faded/neaktivní (obrázek 2 nahoře), po výběru banky se aktivuje (dole).
- Storno vyžaduje potvrzení v modalu `Storno objednávky` (`Ponechat` / `Stornovat`).
- Výpočet ve screenshotu: 999 + 45 000 = 45 999 Kč; 21 % = 9 659,79 → zobrazeno 9 660 Kč; celkem 55 659 Kč.


**Rozpory**
- **Hlavní rozpor:** text „Modální okno: stejné informace v modálním okně (číslo účtu, variabilní symbol, částka, QR)“ vs. screenshot 2 = modaly `Storno objednávky` + `Platba online` (výběr banky). Buď text popisuje starší/plánovaný modal, nebo je popis špatný.
- Text v `Zadání` zmiňuje „okno“ po zvolení offline platby, které se zavře – jaké okno to je (rekapitulace?) není na této stránce vidět.
- Není popsán důsledek `Stornovat` (zmizí nedokončená objednávka? lze pak vytvořit novou?) ani kde se stornovaná objednávka zobrazí.
- Není popsáno, co se stane po kliku `Ponechat` (jen zavření modalu) – implikováno.
- Není vysvětleno, jak přesně probíhá „spárování platby“ (automaticky párování podle VS? ručně? časový limit po splatnosti?).
- Patička ukazuje `Přihlášení`/`Registrace` i při přihlášeném uživateli – mockup nekonzistence.
- Odkaz `Detail objednávky` míří do knihy `muj-ucet-sUe` (`detail-Usw`), ale screenshot je v sekci `Nákup služeb` – vztah mezi stránkou objednávky a detailem objednávky není na stránce popsán.


## Souhrn - Stavy fakturačního subjektu (`business/nakup-sluzeb/souhrn-stavy-fakturacniho-subjektu`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-fakturacniho-subjektu · důvěryhodnost: střední – screenshot ukazuje 3 varianty komponenty `Fakturační subjekt` (dropdown / checkbox nezaškrtnutý / checkbox zaškrtnutý), text ale popisuje „název a adresa subjektu, IČO a DIČ, typ platby“ (screenshot má jen název + IČO) a pravidlo „checkbox se zobrazuje pouze pokud je subjekt firma“ (na screenshotu jsou všechny 3 varianty nad stejnou firmou Google Czech Republic s.r.o.).

**Shrnutí**
Komponenta souhrnu objednávky `Fakturační subjekt` zobrazuje fakturační subjekt vybraný z účtu (název + IČO) s možností otevřít výběr/úpravu (šipka / ikona tužky). Pro subjekty typu firma se zobrazuje checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`, který lze zaškrtnout; screenshot dokumentuje tři varianty této komponenty. Fakturační subjekt se dle vývojové poznámky bere z účtu a v objednávce se nemění.


**Uživatelský průběh**
1. Uživatel na stránce Nákup služeb vidí v souhrnu komponentu `Fakturační subjekt` s předvybraným subjektem z účtu (`Google Czech Republic s.r.o.`, `IČO: 27604977`).
2. Pokud je subjekt firma, zobrazí se checkbox `Objednáváme službu jako veřejná správa (osoba nepovinná k dani)`; uživatel ho může nechat nezaškrtnutý (Stav 2) nebo zaškrtnout (Stav 3).
3. Klik na šipku dropdownu (Stav 1) → otevře se výběr fakturačního subjektu (možnosti nejsou na screenshotu).
4. Klik na ikonu editace (tužka) → přechod na úpravu fakturačních údajů (související stránka `Fakturační údaje`).
5. Zaškrtnutí checkboxu veřejné správy → subjekt se v objednávce/rekapitulaci tváří jako osoba nepovinná k dani (v modalu `Rekapitulace objednávky` se zobrazí řádek se zaškrtnutím `Objednáváme službu jako osoba nepovinná k dani`).


**Pravidla**
- Fakturační subjekt se bere z účtu; uživatel ho v objednávce nemění (poznámka pro vývoj) – v rozporu s ikonou editace/dropdownem.
- Checkbox se zobrazuje pouze pokud je subjekt firma.
- Stav checkboxu se propisuje do objednávky/rekapitulace (osoba nepovinná k dani).
- Žádná validace vstupů (žádné vstupy); není definováno, co se stane při změně subjektu na nefirmu.


**Rozpory**
- **Obsah komponenty:** text („název a adresa subjektu, IČO a DIČ, typ platby“) vs. screenshot (jen název + IČO, žádná adresa/DIČ/typ platby – ty jsou až v rekapitulaci).
- **„Subjekt se v objednávce nemění“** vs. přítomnost dropdown šipky a ikony editace na screenshotu. Možná jde o rozdíl mezi výběrem jiného subjektu z účtu a úpravou fakturačních údajů – není vysvětleno.
- **Viditelnost checkboxu jen pro firmu:** není dodán screenshot ne-firemního subjektu ani vysvětlení, proč má Stav 1 (dropdown) checkbox skrytý a Stav 2/3 viditelný (jiný subjekt? jen skrytý kvůli ukázce?).
- Chybí popis chování po kliku na šipku (seznam subjektů?) a po kliku na editaci.
- Není uvedeno, zda zaškrtnutí checkboxu mění DPH/souhrn (zůstává DPH 21 %) nebo jen textaci dokladu.


## Souhrn - Promokody (`business/nakup-sluzeb/souhrn-promokody`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-promokody · důvěryhodnost: střední – screenshot přesně ukazuje 3 stavy komponenty `Promo kód` (prázdný, neplatný, uplatněný), ale text zmiňuje potvrzovací okno podle typu kódu, které na screenshotu není, a příklad uplatněného kódu se liší od jiné stránky (`+ 30 000 AB` zde vs. `Členství PREMIUM, 50 000 AB` na stránce Nabídka na míru).

**Shrnutí**
Komponenta `Promo kód` v souhrnu objednávky na stránce Nákup služeb: uživatel zadá kód do pole a klikne `Uplatnit`, server kód validuje a podle výsledku buď zobrazí chybu `Promo kód je neplatný`, nebo kód přidá mezi uplatněné (řádek se zaškrtnutím, popisem benefitu a košem na odebrání). Podle typu kódu (Nepodmíněný, Podmíněný, Nabídka na míru) se má otevřít potvrzovací okno. Kód se validuje vždy na serveru, nikdy jen v prohlížeči.


**Uživatelský průběh**
1. Uživatel v souhrnu objednávky vidí prázdné pole `Promo kód` s tlačítkem `Uplatnit`.
2. Uživatel zadá kód (např. `GTUDI500`) a klikne `Uplatnit` → systém odešle požadavek na server → server validuje kód.
3. Větev neplatný kód → input zůstane s červeným rámečkem a zobrazí se hláška `Promo kód je neplatný`.
4. Větev platný kód → podle typu kódu se otevře potvrzovací okno (Nepodmíněný / Podmíněný / Nabídka na míru) → po potvrzení se kód zobrazí jako uplatněný řádek (fajfka, kód, popis benefitu např. `+ 30 000 AB` nebo `Členství PREMIUM, 50 000 AB`, koš).
5. Klik na koš u uplatněného kódu → kód se odebere a souhrn se přepočítá (implicitní chování ikony koše).
6. Uplatněný kód se promítne do karty `Souhrn` (přidá AB / členství / cenu – dle typu kódu).


**Pravidla**
- Kód se validuje vždy na serveru, nikdy jen v prohlížeči.
- Neplatný kód → hláška `Promo kód je neplatný` (červeně).
- Podle typu kódu se otevře potvrzovací okno: `Nepodmíněný`, `Podmíněný`, `Nabídka na míru` (detaily na samostatných stránkách).
- Uplatněný kód lze odebrat (koš).
- Příklad: `GTUDI500` – na této stránce `+ 30 000 AB`; na stránce `Souhrn - Nabídka na míru` `Členství PREMIUM, 50 000 AB` (rozpor v popisu benefitu stejného kódu – viz níže).


**Rozpory**
- **Stejný kód GTUDI500, různý benefit:** zde `+ 30 000 AB` vs. na stránce `Souhrn - Nabídka na míru` `Členství PREMIUM, 50 000 AB`. Možná mockup nekonzistence, nebo kód mění benefit podle kontextu objednávky – není vysvětleno.
- Chybí screenshot potvrzovacích oken pro jednotlivé typy kódů (`Nepodmíněný`, `Podmíněný`, `Nabídka na míru`) – jsou jen odkazy.
- Není ukázáno, jak vypadá „seznam“ více uplatněných kódů (lze kombinovat? jeden koš na kód?).
- Není vysvětleno, co dělá validace při prázdném vstupu nebo při síťové chybě.
- Není popsáno, zda uplatnění kódu mění řádky souhrnu okamžitě nebo až po potvrzení.


## Rekapitulace objednávky (`business/nakup-sluzeb/rekapitulace-objednavky`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/rekapitulace-objednavky · důvěryhodnost: střední – screenshot potvrzuje modal `Rekapitulace objednávky` s tlačítky `Zrušit` a `Objednat a zaplatit` i zaškrtávacím souhlasem, ale částky v ukázce nesedí (Členství PREMIUM 19 999 Kč + 50 000 AB 45 000 Kč ≠ Cena bez DPH 45 999 Kč) a text zmiňuje „členství a dobu“, přičemž doba na screenshotu není.

**Shrnutí**
Rekapitulační modální okno před odesláním objednávky k platbě. Zobrazuje fakturační údaje subjektu (název, adresa, IČO, DIČ), položky objednávky (členství + kompenzační AB, počet AB) s cenami, součet bez DPH, DPH 21 % a celkem s DPH, příznak osoby nepovinné k dani, zvolenou platební metodu a zaškrtávací souhlas se správností fakturačních údajů. Tlačítky `Zrušit` (návrat) a `Objednat a zaplatit` (odeslání) se rozhoduje o dalším průběhu: online platba přesměruje na platební bránu, offline platba vytvoří objednávku s proforma fakturou a QR kódem.


**Uživatelský průběh**
1. Na stránce Nákup služeb uživatel vyplní objednávku (členství, AB, promo kód, fakturační subjekt, platební metoda) a klikne `Pokračovat` → otevře se modal `Rekapitulace objednávky` s předvyplněnými údaji ze souhrnu.
2. Modal zobrazí subjekt (název, adresa, IČO, DIČ), položky (členství + kompenzační AB, AB), ceny bez DPH / DPH 21 % / celkem s DPH, příznak osoby nepovinné k dani a platební metodu.
3. Uživatel zaškrtne checkbox `Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.`
4. Větev nezaškrtnutý checkbox → klik `Objednat a zaplatit` objednávku neodešle (bez zaškrtnutí souhlasu nelze objednávku odeslat).
5. Větev online platební metoda → klik `Objednat a zaplatit` → přesměrování na platební bránu.
6. Větev offline platební metoda → klik `Objednat a zaplatit` → vytvoří se objednávka s proforma fakturou a QR kódem (stav `Čeká na platbu`).
7. Klik `Zrušit` nebo X → modal se zavře a uživatel se vrací k úpravě objednávky bez odeslání.


**Pravidla**
- Bez zaškrtnutí souhlasu nelze objednávku odeslat (validace na potvrzovacím checkboxu).
- Po uhrazení objednávky už nelze fakturační údaje změnit.
- Online platba → přesměrování na platební bránu; offline platba → objednávka s proforma fakturou a QR kódem.
- Částka v rekapitulaci musí vycházet ze souhrnu (souhrn je jediný zdroj pravdy), cena se dopočítává včetně DPH 21 %.
- **Rozpor v aritmetice screenshotu:** `19 999 + 45 000 = 64 999 Kč`, ale screenshot uvádí `Cena bez DPH 45 999 Kč`, `DPH 21% 9 660 Kč`, `Cena celkem s DPH 55 659 Kč` (což odpovídá spíš Členství CLASSIC 999 Kč + 50 000 AB 45 000 Kč).


**Rozpory**
- **Aritmetika:** 19 999 + 45 000 = 64 999 Kč vs. uvedená cena bez DPH 45 999 Kč (rozdíl 19 000 Kč). Čísla 45 999 / 9 660 / 55 659 jsou shodná s objednávkou CLASSIC 999 Kč + 50 000 AB 45 000 Kč na stránce `Offline převod` – jde zjevně o mockupovou nekonzistenci.
- **Chybějící „doba“:** text „členství a doba“ – na screenshotu není délka/období členství.
- **Souhlas:** text obecně „zaškrtávací pole souhlasu“; screenshot konkrétně „Potvrzuji, že fakturační údaje jsou aktuální a beru na vědomí, že po uhrazení objednávky je nebude možné změnit.“ Není zobrazen nezaškrtnutý stav ani validační hláška.
- Není vysvětleno, zda je `Objednáváme službu jako osoba nepovinná k dani` na screenshotu jen zobrazení příznaku nebo další checkbox (vypadá jako text s fajfkou, ne jako interaktivní checkbox – na rozdíl od komponenty souhrnu).
- Text zmiňuje „Délka“ i na stránce Objednávka, ale v rekapitulaci není – nekonzistentní terminologie.
- Chybí screenshot stavu „bez zaškrtnutí souhlasu“ a chování tlačítka `Objednat a zaplatit`.
- Není popsáno, co se stane po kliku `Zrušit` (zavření modalu? návrat na Nákup služeb se zachováním rozepsané objednávky?).


## Souhrn - stavy Platební metody (`business/nakup-sluzeb/souhrn-stavy-platebni-metody`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/souhrn-stavy-platebni-metody · důvěryhodnost: střední – screenshoty ukazují reálné stavy komponenty `Platební metoda` (placeholder, Fio banka, Proforma faktura, Platební karta) a modaly s výběrem banky, ale text popisuje karty „Platba kartou, Bankovní převod, případně Splátky“ a vizuálně odlišené neklikatelné nedostupné metody – to na screenshotu není (žádné `Splátky`).

**Shrnutí**
Komponenta souhrnu `Platební metoda` na stránce Nákup služeb: uživatel vybírá platební metodu ze selectu (výchozí placeholder, online bankovní převod přes konkrétní banku, offline `Proforma faktura`, nebo `Platební karta`), u bankovních převodů se zobrazuje oranžový warning k ověření identity firmy u první objednávky a žlutý štítek `Pouze u první platby`; po otevření výběru banky se zobrazí modal `Platební metoda` se seznamem 6 bank a radio výběrem. Dostupné metody se řídí nastavením státu a členství; nedostupná metoda má být vizuálně odlišená a neklikatelná.


**Uživatelský průběh**
1. Uživatel v souhrnu vidí select `Platební metoda` s placeholderem `- Vyberte platební metodu -`.
2. Klik na select → nabídne dostupné metody podle nastavení státu a členství (online bankovní převod přes banku, Proforma faktura / offline bankovní převod, Platební karta / online platba; případně Splátky dle textu).
3. Volba bankovního převodu (Fio banka nebo Proforma faktura) → zobrazí se oranžový warning `U první objednávky ověřujeme identitu Vaší firmy...` + žlutý štítek `Pouze u první platby`.
4. Volba `Platební karta` → warning se nezobrazí (karta není povolena u první objednávky dle warningu; na screenshotu jen bez warningu).
5. Otevření výběru banky (u online bankovního převodu) → modal `Platební metoda` se seznamem bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank).
6. Výběr banky klikem na řádek/radio → radio se označí (např. `Fio banka`), hodnota se propíše do selectu (`Fio banka` / `Online bankovní převod`) a do souhrnu/rekapitulace.
7. Zavření modalu X → návrat bez změny (nebo se změnou, pokud byla banka vybrána).
8. Klik na nedostupnou metodu (dle textu) → nic se nestane (vizuálně odlišená, neklikatelná).


**Pravidla**
- Dostupné metody se řídí nastavením státu a členství (poznámka pro vývoj).
- Nedostupná metoda musí být vizuálně odlišená a neklikatelná.
- U první objednávky se ověřuje identita firmy podle názvu bankovního účtu (Obchodní podmínky článek 8 odstavec 3) → povoleny pouze online a offline bankovní převody; platba z účtu patřícího firmě (ve screenshotu chybně `Microsoft Czech Republic s.r.o.` místo `Google Czech Republic s.r.o.`).
- Warning + štítek `Pouze u první platby` se zobrazují u bankovních převodů (Fio banka, Proforma faktura), ne u `Platební karta`.
- V modalu `Platební metoda` je vždy vybrána právě jedna banka (radio); výběr se propisuje do selectu.


**Rozpory**
- **Terminologie a obsah:** text „karty Platba kartou, Bankovní převod a případně Splátky, u každé popis a informace o zpracování“ vs. screenshot select s hodnotami `Fio banka`, `Proforma faktura`, `Platební karta`; `Splátky` nikde.
- **Nedostupné metody:** text vyžaduje vizuálně odlišenou a neklikatelnou nedostupnou metodu – žádný screenshot takový stav neukazuje; není známo, které metody jsou za jakých podmínek (stát/členství) nedostupné.
- **Název firmy ve warningu:** `Microsoft Czech Republic s.r.o.` vs. fakturační subjekt `Google Czech Republic s.r.o.` (mockup nekonzistence).
- **Modaly `Platební metoda` vs. `Platba online`:** na této stránce modaly bez tlačítek `Zrušit`/`Zaplatit`; na stránce Offline převod je modal `Platba online` se stejnými bankami a tlačítky. Není jasné, zda jde o stejný modal s variantami, nebo dva různé.
- Není vysvětleno, jak se z modalu `Platební metoda` potvrzuje výběr (klik na řádek banky rovnou zavře modal?).
- Text zmiňuje „informace o zpracování“ u metod – na screenshotu není žádný čas zpracování ani poplatek.
- Chybí stav, kdy je `Platební karta` nedostupná (první objednávka) – na screenshotu je prostě bez warningu.


## Nedokončená online platba (`business/nakup-sluzeb/nedokoncena-online-platba`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nedokoncena-online-platba · důvěryhodnost: střední – screenshot 1 přesně ukazuje objednávku ve stavu `Čeká na platbu` po online platbě (bez platebních údajů, s tlačítky `Zrušit` a `Zaplatit`), ale text u druhého obrázku mluví o „modálním okně s informacemi k objednávce a platebními údaji“, což screenshot 2 neobsahuje (jsou tam modaly `Storno objednávky` a `Platba online`); text také říká „možnost zaplatit znovu nebo pokračovat“, screenshot má `Zrušit` / `Zaplatit`.

**Shrnutí**
Stav po neúspěšné nebo uživatelem zrušené online platbě: objednávka zůstává nedokončená a visí na stránce Nákup služeb. Stránka objednávky ukazuje metadata (datum, stav `Čeká na platbu`, interní číslo, splatnost, platební metoda `Online převodem ČSOB`) a souhrn objednávky (bez platebních údajů a bez dokladů, na rozdíl od offline proforma fakturou) s tlačítky `Zrušit` a `Zaplatit`. Klikem na `Zaplatit` se otevře modal `Platba online` s výběrem banky; klikem na `Zrušit` modal `Storno objednávky`. Dokud nedokončená objednávka existuje, nelze vytvořit novou – uživatel ji musí dokončit nebo zrušit.


**Uživatelský průběh**
1. Online platba selže nebo ji uživatel zruší → na stránce Nákup služeb zůstává nedokončená objednávka (stav `Čeká na platbu`, např. platební metoda `Online převodem ČSOB`).
2. Uživatel otevře objednávku (stránka `Objednávka 203012569`) → vidí datum, stav `Čeká na platbu`, interní číslo, splatnost, platební metodu a souhrn objednávky; dole tlačítka `Zrušit` a `Zaplatit`.
3. Klik `Zaplatit` → otevře se modal `Platba online` se seznamem 6 bank (radio, popis `On-line bankovní převod`).
4. Výběr banky (např. `Air Bank`) → radio se označí, tlačítko `Zaplatit` se aktivuje (z faded na teal) → klik `Zaplatit` → spustí se online platba (platební brána).
5. V modalu `Platba online` klik `Zrušit` nebo X → zavření bez platby, objednávka zůstává nedokončená.
6. Klik `Zrušit` na stránce objednávky → otevře se modal `Storno objednávky` (`Opravdu si přejete stornovat tuto objednávku`, `Objednávka 203012569`): `Ponechat` → zavření bez storna; `Stornovat` → stornování objednávky (důsledek není na stránce popsán).
7. Dokud nedokončená objednávka existuje, nelze vytvořit novou – uživatel ji musí dokončit nebo zrušit (na stránce Nákup služeb blokace nové objednávky).


**Pravidla**
- Stav `Čeká na platbu` = online platba selhala nebo byla zrušena; objednávka zůstává nedokončená.
- Dokud nedokončená objednávka existuje, nelze vytvořit novou – uživatel ji musí dokončit nebo zrušit.
- V modalu `Platba online` nelze odeslat platbu bez výběru banky – tlačítko `Zaplatit` je faded/neaktivní, po výběru banky se aktivuje.
- Storno vyžaduje potvrzení (`Ponechat` / `Stornovat`).
- Částky: 999 + 45 000 = 45 999 Kč; DPH 21 % = 9 660 Kč; celkem 55 659 Kč (sedí, zaokrouhlení DPH).
- Platební metoda `Online převodem ČSOB` na stránce vs. modální výběr banky s předvybranou `Air Bank` v ukázce – není popsáno, zda se předvybírá aktuální banka (ČSOB) nebo výchozí (Air Bank / žádná).


**Rozpory**
- **Hlavní rozpor:** text „modální okno s informacemi k objednávce a platebními údaji“ vs. screenshot 2 = `Storno objednávky` + `Platba online` (výběr banky). Stejný obrázek je i na stránce `Offline převod` (jen s jiným popisem) – pravděpodobně mockupová záměna/textový popis neodpovídá.
- Text „zaplatit znovu nebo pokračovat“ vs. tlačítko `Zrušit` na screenshotu.
- Platební metoda na objednávce `Online převodem ČSOB` vs. modaly s bankami bez předvýběru / s ukázkou `Air Bank` – není vysvětleno.
- Důsledek `Stornovat`: zmizí nedokončená objednávka? přejde do stavu stornováno? lze vytvořit novou? Není popsáno.
- Není popsáno, jak dlouho nedokončená objednávka blokuje novou (splatnost 20.05.2021? expirace?).
- Není popsáno, zda jde o stejný modal `Platba online` jako na stránce Offline převod (tam je popis „Platba online“, tady také; na stránce platebních metod je „Platební metoda“ bez tlačítek).
- Chybí stav po úspěšném opakovaném `Zaplatit` (přechod do `zaplaceno`).


## Objednávka (`business/nakup-sluzeb/objednavka`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka · důvěryhodnost: nízká až střední – 7 screenshotů ukazuje různé stavy bloku `Objednávka` (výběry, aktivní/končící členství, kompenzace AB, „Máte maximální možné členství“), ale textové popisy k obrázkům nesedí: „Základní varianta“ popisuje `Balíček členství, Délka a cena` (screenshot má vyplněné PREMIUM + 15 000 AB, žádnou Délku), „Bez ActiBonů (0 AB)“ ukazuje ve skutečnosti 120 000 AB s členstvím zdarma, „S ActiBony (5 000 AB, 365 dní)“ ukazuje aktivní PREMIUM, maximální členství a prázdné ActiBony.

**Shrnutí**
Blok `Objednávka` na stránce Nákup služeb – volba členství (balíčku) a počtu ActiBonů, s cenami a možností položky odebrat košem. Obsah bloku se mění podle zvoleného balíčku a podle stavu aktivního/končícího členství uživatele: zobrazuje se banner aktivního členství (růžový) nebo končícího členství (oranžový), upozornění na aktivaci vyššího členství s kompenzací 5 600 AB, stav `Máte maximální možné členství`, nebo běžné selecty `Členství` a `AktiBony`. Cena se dopočítává včetně DPH a musí se shodovat se souhrnem i rekapitulací.


**Uživatelský průběh**
1. Uživatel otevře Nákup služeb → blok `Objednávka` podle jeho aktuálního členství zobrazí banner (aktivní růžový / končící oranžový / žádný) a odpovídající volbu členství.
2. Bez aktivního členství (nebo pokud lze měnit) uživatel otevře select `Členství` a vybere balíček → zobrazí se jeho cena (případně přeškrtnutá původní cena a fialová sleva `- 20%`) a ikona koše; cena se propíše do souhrnu.
3. U balíčku, který obsahuje členství zdarma (např. 120 000 AB „O 30% výhodnější, členství PREMIUM zdarma“), se u členství zobrazí badge `Zdarma` a nelze ho košem odebrat.
4. Uživatel otevře select `AktiBony`, vybere počet ActiBonů (např. `15 000 AB` za `14 999 Kč`, `120 000 AB` za `95 999 Kč`) → cena se přepočítá; položku lze odebrat košem.
5. Stav aktivního členství (PREMIUM/TRIO/MAXI): banner `Aktivní členství <TIER>` s `Vyprší za <X> dní <datum> v 1:59`; u TIER (TRIO) se zobrazí info pruh `Aktivace vyššího členství` s kompenzací 5 600 AB (56 AB za každý zbývající den); u MAXI (PREMIUM/MAXI na 321 dní) se zobrazí `Máte maximální možné členství` bez možnosti výběru členství.
6. Stav končícího členství (CLASSIC/MAXI, 29 dní): oranžový banner `Končící členství <TIER>` s výzvou prodloužit/aktivovat vyšší a upozorněním, že nižší členství lze objednat až po vypršení stávajícího; zobrazí se info pruh o aktivaci vyššího členství a selecty `Členství` / `AktiBony`.
7. Uživatel klikne `Ceník` → přehled ceníku.
8. Změny v bloku `Objednávka` se okamžitě propíší do souhrnu (DPH 21 %, celková cena) a následně do rekapitulace objednávky.


**Pravidla**
- Cena se dopočítává včetně DPH 21 %; částka se musí shodovat se souhrnem i s rekapitulací (poznámka pro vývoj).
- Aktivní členství: `Vyprší za <X> dní <datum> v 1:59`.
- Při aktivaci vyššího členství se kompenzuje 5 600 ActiBonů, tj. 56 AB za každý zbývající den stávajícího členství (příklad: 100 dní × 56 = 5 600 AB).
- Nižší členství lze objednat až po vypršení stávajícího členství (text oranžového banneru).
- U nejvyššího členství (MAXI / aktivní PREMIUM v ukázce) se zobrazuje `Máte maximální možné členství` a nelze vybírat členství.
- Balíček ActiBonů může obsahovat členství `Zdarma` (bez koše).
- Sleva na členství se zobrazuje jako `- 20%` a přeškrtnutá původní cena (19 999 Kč → 15 999 Kč).
- Odebrání položky košem (členství, ActiBony) kromě `Zdarma` položky.
- Ceník: tier názvy dle screenshotů: CLASSIC, TRIO, PREMIUM, MAXI (SOLO je na stránce speciálních slev).


**Rozpory**
- **Obr. 1 „Základní varianta“ vs. text:** text `Balíček členství, Délka a cena` – screenshot nemá `Délku` a je vyplněný (PREMIUM −20 %, 15 000 AB).
- **Obr. 2 „Bez ActiBonů“ vs. text:** text 0 AB / cena jen členství – screenshot 120 000 AB (95 999 Kč) + členství PREMIUM `Zdarma`.
- **Obr. 3 „S ActiBony“ vs. text:** text 5 000 AB / 365 dní – screenshot aktivní PREMIUM, `Máte maximální možné členství`, prázdné `- Vyberte ActiBony -`, 321 dní.
- **MAXI jako maximum vs. aktivace vyššího členství:** obr. 5 (`Aktivní členství MAXI` → `Máte maximální možné členství`) vs. obr. 7 (`Končící členství MAXI` → info pruh `Aktivace vyššího členství`).
- **Doba/„Délka“:** text zmiňuje `Délka` a 365 dní; screenshoty ukazují jen expiraci `Vyprší za X dní <datum> v 1:59`, nikde pole pro výběr doby trvání.
- **Čas „v 1:59“** je na všech screenech stejný a datum 23.07.2025; jde o mockup data.
- **Názvy tierů:** PREMIUM / TRIO / CLASSIC / MAXI vs. na stránce speciálních slev SOLO / TRIO / CLASSIC; vztah PREMIUM vs. MAXI (které je vyšší?) není jasný – v obr. 5 je MAXI maximum, v obr. 3 je PREMIUM maximum.
- Chybí popis, jak se vybírá konkrétní členství (select hodnoty a jejich ceny), a zda lze měnit členství během aktivního.
- Chybí stav „žádné členství“ s prázdnými selecty bez banneru (možná odpovídá default stavu na stránce Nákup služeb).


## Objednávka - Výběr actibonů (`business/nakup-sluzeb/objednavka-vyber-actibonu`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-actibonu · důvěryhodnost: nízká – jediný screenshot (`2Wtimage.png`) je totožný s obrázkem 3 stránky `Objednávka` a ukazuje aktivní členství PREMIUM, stav `Máte maximální možné členství` a prázdný select `- Vyberte ActiBony -`. Text ale popisuje „pole Počet ActiBonů s hodnotou a dopočtem ceny; u balíčků se zobrazuje i počet AB zdarma“ a okamžitý přepočet ceny – nic z toho na screenshotu není.

**Shrnutí**
Stránka má dokumentovat výběr počtu ActiBonů v objednávce – ActiBony jsou kredity na doplňkové služby (např. zvýraznění inzerce). Dle textu jde o pole `Počet ActiBonů` s hodnotou a dopočtem ceny, u balíčků se zobrazuje počet AB zdarma a změna počtu okamžitě přepočítá cenu v souhrnu; balíčky ActiBonů mají definované hranice a hodnota mimo rozsah musí být odmítnuta. Přiložený screenshot však zachycuje jen komponentu `AktiBony` ve výchozím stavu (placeholder `- Vyberte ActiBony -`) v situaci aktivního maximálního členství, bez zadaného počtu, ceny nebo AB zdarma.


**Uživatelský průběh**
1. Uživatel na stránce Nákup služeb v bloku `Objednávka` otevře select `AktiBony` (výchozí placeholder `- Vyberte ActiBony -`).
2. Vybere balíček/počet ActiBonů → dle textu se okamžitě dopočítá cena a přepočítá se souhrn objednávky; u balíčků se zobrazí počet AB zdarma (na screenshotu není konkrétní podoba).
3. Při zadání hodnoty mimo definované hranice balíčku → systém hodnotu odmítne (chybový stav/validace; konkrétní hláška není na stránce).
4. V případě aktivního maximálního členství (screenshot) je `Členství` pouze informativní `Máte maximální možné členství` a uživatel může měnit jen `AktiBony`.
5. Odkaz `Info – ActiBony` → vysvětlení ActiBonů (k čemu jsou, jak se používají).


**Pravidla**
- ActiBony = kredity na doplňkové služby (např. zvýraznění inzerce).
- Změna počtu ActiBonů → okamžitý přepočet ceny v souhrnu.
- Balíčky ActiBonů mají definované hranice; hodnota mimo rozsah musí být odmítnuta.
- U balíčků se zobrazuje počet AB zdarma.
- Cena se dopočítává včetně DPH a musí se shodovat se souhrnem i rekapitulací (viz stránka `Objednávka`).


**Rozpory**
- **Hlavní rozpor:** textový popis (pole `Počet ActiBonů`, dopočet ceny, AB zdarma, přepočet) vs. screenshot (prázdný select `- Vyberte ActiBony -`, žádná cena).
- Screenshot je duplicitní s obrázkem 3 stránky `Objednávka` a na obou stránkách je textem popisován jinak, než co skutečně zobrazuje (5 000 AB / 365 dní nikde).
- Chybí screenshot vybraného balíčku ActiBonů s cenou a AB zdarma (existuje jen na stránce `Objednávka`: 15 000 AB / 14 999 Kč, 120 000 AB / 95 999 Kč + členství PREMIUM zdarma).
- Není vysvětleno, zda je `Počet ActiBonů` volný číselný vstup, nebo select balíčků (screenshot má select).
- Nejsou uvedeny konkrétní hranice balíčků ani chybová hláška při hodnotě mimo rozsah.
- Není popsáno, jak se projeví AB zdarma v souhrnu (řádek zdarma? nižší cena?).


## Objednávka - Výběr členství (`business/nakup-sluzeb/objednavka-vyber-clenstvi`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/objednavka-vyber-clenstvi · důvěryhodnost: nízká — text popisuje 4 stavy (akční členství, roční členství, neplatný promo kód, přehled členství), ale žádný screenshot neukazuje „Akce! Zvýhodněná cena členství“ ani chybové hlášení „Zadaný promokód je neplatný“. Obrázek 1 (alt „Výběr členství – akce“) je ve skutečnosti modal ActiAgenti (uložená hledání) a obrázek 4 (alt „Přehled členství“) je „Okno - Ukončené členství + Downgrade“. Screenshoty 2 a 3 ukazují modaly „Roční členství“ (běžící TRIO a končící TRIO).

**Shrnutí**
Stránka dokumentuje okno výběru členství v objednávce (nákup služeb) včetně ročního členství, prodloužení a downgrade scénáře. Cílem je ukázat, jaké balíčky členství (SOLO/TRIO/CLASSIC/PLUS/PREMIUM/MAXI) lze v objednávce vybrat, jaké jsou ceny, slevy a benefity a jak se chová výběr nižšího členství. Text navíc zmiňuje akční členství a neplatný promo kód, pro které ale na stránce není odpovídající screenshot.


**Uživatelský průběh**
1. Uživatel je v objednávce služeb → otevře výběr členství (textově „Akční členství“ / „Roční členství“; přesný spouštěč není na stránce popsán) → zobrazí se modal „Roční členství“ s balíčky.
2. Modal zobrazí stav podle uživatele: „Uživatel má členství TRIO“ (obr. 2) vs „Uživateli končí členství TRIO (30 dní do konce)“ + červené upozornění „Dodat AB za prodloužení u jednotlivých členství“ (obr. 3).
3. Pokud uživatel vybírá nižší členství, než měl dříve (downgrade, obr. 4): systém zobrazí varování „Pozastavení dobíhajících inzercí“ → uživatel klikne „Vybrat“ → členství se vybere; „Zpět“ → návrat k přehledu balíčků.
4. Klik „Zavřít“ → zavření modalu bez výběru.
5. Větev neplatný promo kód (pouze text): zadání neplatného kódu → červené hlášení „Zadaný promokód je neplatný“ nad formulářem; uživatel musí zadat jiný kód.


**Pravidla**
- Každé roční členství obsahuje navíc „Správa vašich inzerátů a odpovědí“ a „Inzertní profil“.
- Při prodloužení členství uživatel získá „5 000 AB navíc“ u všech balíčků (TRIO–MAXI).
- Při výběru nižšího členství než v předchozím období se dobíhající aktivní inzerce zastaví ve chvíli přijetí platby za nové členství (varování v modalu „Vybrané roční členství“).
- Text: neplatný promo kód (neexistuje nebo už nelze použít) → hlášení „Zadaný promokód je neplatný“ nad formulářem.
- Ceny a slevy dle screenshotů: CLASSIC 7 999 Kč (-20 %), PLUS 15 999 Kč (-20 %), PREMIUM 29 999 Kč (-25 %), MAXI 49 999 Kč (-28 %), SOLO 999 Kč, TRIO 3 999 Kč; slevy se zobrazují proti přeškrtnuté ceně 9 999 / 19 999 / 39 999 / 69 999 Kč.


**Rozpory**
- **Obrázek 1 je zcela mimo téma** (ActiAgenti – uložená hledání místo akčního členství). Pravděpodobně chybně vložený obrázek v BookStacku.
- **Textem popsané stavy „Akční členství“ (žlutý pruh „Akce! Zvýhodněná cena členství“) a „Neplatný promo kód“ (červené hlášení „Zadaný promokód je neplatný“) nemají žádný screenshot.** Nelze ověřit jejich vzhled ani přesné chování.
- Text popisuje „modrý pruh Roční členství“ — na screenshotech není modrý pruh, ale černý nadpis + žlutý badge.
- Obrázek 3 má alt „Neplatný promo kód“, ale zobrazuje končící členství; obrázek 4 má alt „Přehled členství“, ale zobrazuje downgrade.
- Není popsáno, jak přesně se výběr členství potvrzuje (klik na balíček? tlačítko?) — na screenshotu 2/3 je jen „Zavřít“; na screenshotu 4 je „Vybrat“.


## Podmíněný (`business/nakup-sluzeb/podmineny`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/podmineny · důvěryhodnost: střední — text a screenshot popisují stejný stav a modal, ale liší se konkrétní hodnoty (minimální balíček 10 000 AB vs 18 000 AB, balíček 100 000 AB vs 120 000 AB) a text zmiňuje potvrzení, které na screenshotu není vidět.

**Shrnutí**
Stránka popisuje chování promo kódu, který je podmíněný nákupem určitého minimálního balíčku ActiBonů. Uživatel při zadání takového kódu dostane modal „Promokód“ s informací o minimálním balíčku a se seznamem balíčků ActiBonů s cenami, ze kterých musí vybrat, aby mohl kód uplatnit.


**Uživatelský průběh**
1. Uživatel v objednávce zadá podmíněný promo kód → systém rozpozná, že kód vyžaduje zakoupení minimálního balíčku AB → otevře modal „Promokód“ s informací o minimálním balíčku a seznamem balíčků.
2. Uživatel klikne na balíček splňující minimum (na screenshotu 30 000 / 60 000 / 120 000 AB; 15 000 AB je pod minimem 18 000 AB) → systém potvrdí výběr → kód se uplatní a objednávka se přepočítá.
3. Pokud uživatel klikne „Zrušit“ (nebo křížek) → modal se zavře, kód se neuplatní, objednávka zůstane bez podmíněné výhody.
4. Větev nesplnění minima (text „Poznámka pro vývoj“): bez zakoupení minimálního balíčku nelze kód uplatnit.


**Pravidla**
- Kód je podmíněný nákupem určitého balíčku ActiBonů; bez splnění minimálního balíčku nelze kód uplatnit.
- Po výběru qualifying balíčku se kód uplatní a objednávka se přepočítá.
- Minimum dle screenshotu: 18 000 AB; minimum dle textu: 10 000 AB (rozpor).
- Bonusové značení dle screenshotu: 30 000 AB „o 10 % výhodnější“, 60 000 AB „o 15 % výhodnější“, 120 000 AB „o 20 % výhodnější“ + členství MAXI zdarma.


**Rozpory**
- **Minimum AB:** text 10 000 AB vs screenshot 18 000 AB.
- **Nejvyšší balíček:** text 100 000 AB vs screenshot 120 000 AB (a ceny v textu nejsou vůbec uvedeny).
- Text popisuje „výběr balíčku AB → potvrzení → kód se uplatní“, ale screenshot neukazuje žádné potvrzovací tlačítko ani způsob výběru řádku (jediné tlačítko je „Zrušit“).
- Screenshot neukazuje, zda lze 15 000 AB balíček (pod minimem 18 000 AB) vůbec vybrat, nebo je zašedlý/neaktivní — řádek vypadá stejně jako ostatní.


## Nepodmíněný (`business/nakup-sluzeb/nepodmineny`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nepodmineny · důvěryhodnost: střední — screenshot potvrzuje potvrzovací modal „Promokód byl přidán“, ale text mluví o „slevě“, zatímco screenshot ukazuje bonus „10 000 AB k objednávce zdarma“; liší se i velikost písmen v kódu (text „CZ-06-24-Ab-1“ vs screenshot „CZ-06-24-AB-1“).

**Shrnutí**
Stránka popisuje nepodmíněný promo kód, který se při zadání v objednávce uplatní ihned bez nutnosti nákupu konkrétního balíčku. Po uplatnění se zobrazí potvrzovací modal s kódem a bonusem a hodnota se ihned projeví v souhrnu i rekapitulaci objednávky.


**Uživatelský průběh**
1. Uživatel zadá nepodmíněný promo kód do formuláře objednávky → systém kód uplatní přímo (bez výběru balíčku) → zobrazí modal „Promokód“ se zeleným checkem, textem „Promokód byl přidán“, kódem „CZ-06-24-AB-1“ a bonusem „10 000 AB k objednávce zdarma“.
2. Uživatel klikne „OK“ (nebo křížek) → modal se zavře → sleva/bonus se ihned projeví v souhrnu i v rekapitulaci objednávky.


**Pravidla**
- Kód není podmíněný nákupem → uplatní se přímo.
- Po uplatnění se výhoda okamžitě projeví v souhrnu i v rekapitulaci objednávky.
- Příklad kódu: CZ-06-24-AB-1 (screenshot) / CZ-06-24-Ab-1 (text).
- Bonus dle screenshotu: „10 000 AB k objednávce zdarma“ (text obecně mluví o „slevě“).


**Rozpory**
- Text: „po uplatnění se **sleva** okamžitě projeví v souhrnu i v rekapitulaci“ vs screenshot: „10 000 AB k objednávce zdarma“ (bonus ActiBonů, ne přímá sleva).
- Kód: text „CZ-06-24-Ab-1“ vs screenshot „CZ-06-24-AB-1“.
- Chybí screenshot formuláře pro zadání kódu a screenshot souhrnu/rekapitulace po uplatnění.


## Nabídka na míru (`business/nakup-sluzeb/nabidka-na-miru`)

- URL: https://bookstack.vpn.actijobs.com/books/nakup-sluzeb/page/nabidka-na-miru · důvěryhodnost: vysoká — screenshot věrně odpovídá textu (modal „Promokód“ s potvrzovací otázkou, rekapitulací členství, ActiBonů a cen; drobné rozdíly jen v diakritice a v názvu banneru „Nabídku na míru“ vs „Nabídka na míru“).

**Shrnutí**
Stránka popisuje speciální promo kód, který nese vlastní nabídku na míru a nahrazuje standardní balíček. Při zadání kódu se zobrazí potvrzovací modal s otázkou, rekapitulací členství, počtu ActiBonů a cenovým rozpisem (bez DPH, DPH 21 %, celkem s DPH); uživatel potvrdí „Přidat“ nebo akci zruší.


**Uživatelský průběh**
1. Uživatel zadá promo kód nesoucí nabídku na míru → systém otevře potvrzovací modal „Promokód“ s otázkou „Opravdu si přejete přidat promokod s nabídkou na míru ?“ (banner „Promokod - Nabídku na míru“), kódem a rekapitulací (členství PREMIUM, 500 000 AB, cena bez DPH, DPH 21 %, cena celkem s DPH).
2. Klik „Přidat“ → nabídka se uplatní (nahradí standardní balíček).
3. Klik „Zrušit“ (nebo křížek) → kód se neuplatní, modal se zavře.


**Pravidla**
- Promo kód s nabídkou na míru nahrazuje standardní balíček (uživatel nevybírá z běžných balíčků).
- Potvrzení je nutné („Přidat“); zrušení kód neuplatní.
- Výpočet DPH dle screenshotu: 249 999 Kč × 21 % = 52 499,79 Kč; celkem 302 498,79 Kč (souhlasí).


**Rozpory**
- Drobná nekonzistence diakritiky v UI („Promokod“, „Nabídku na míru“) vs text.
- Není zdokumentován výsledný souhrn po přidání (odkaz na „Souhrn – nabídka na míru“ není v batchi).
- Není jasné, zda je kód vázán na konkrétního uživatele/firmu (z textu ani obrázku to nevyplývá).


## Rozcestník (`business/muj-ucet-sUe/rozcestnik`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/rozcestnik · důvěryhodnost: střední — screenshot je kompletní hlavní stránka „Můj účet“, ale text stránky uvádí jen 8 kapitol (bez „Zprávy“ a „Nákup služeb“) a v jiném pořadí; na screenshotu jsou navíc zjevné placeholder texty („Něco něco“). Odkaz obrázku v BookStacku míří na jiný soubor (Kl8muj-ucet.png) než lokální kopie (business-038-clean.png).

**Shrnutí**
Rozcestník „Můj účet“ je vstupní obrazovka firemního portálu ActiJobs Business. Po přihlášení nabízí seznam kapitol/sekci (Události, Zprávy, Nákup služeb, Objednávky a faktury, Peněženka, Uživatelské účty, Inzertní profily, Firmy a subjekty, Fakturační údaje, Nastavení účtu) a odhlášení.


**Uživatelský průběh**
1. Přihlášený uživatel otevře „Můj účet“ → zobrazí se rozcestník s 10 položkami.
2. Klik na řádek (např. „Peněženka“) → přechod do příslušné kapitoly (samostatná stránka).
3. Klik na zvonek s číslem 26 → pravděpodobně notifikace (chování není na stránce popsáno).
4. Klik na chip „frantisek.novak“ / hamburger → menu účtu (obsah není na stránce popsán).
5. Klik „Odhlásit se“ → odhlášení z účtu.
6. Klik na odkazy v patičce → Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.


**Pravidla**
- Stránka je přístupná jen přihlášenému uživateli (vyplývá z uživatelského chipu a tlačítka Odhlásit se).
- Žádná další business pravidla nejsou na stránce uvedena.


**Rozpory**
- Text (8 kapitol) vs screenshot (10 položek; chybí Zprávy a Nákup služeb v textu, naopak text zmiňuje jen kapitoly, které jsou na screenshotu).
- Placeholder texty v podtitulcích „Zprávy“ („Něco něco“) a „Firmy a subjekty“ („Vaše firmy a subjekty něco něco“).
- Rozdílný název/URL obrázku v BookStack odkazu (Kl8muj-ucet.png) vs lokální soubor (business-038-clean.png).
- Chování zvonku, uživatelského menu a odkazu „Zprávy“ není zdokumentováno.


## Proces nákupu ActiBonů (`business/muj-ucet-sUe/proces-nakupu-actibonu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/proces-nakupu-actibonu · důvěryhodnost: střední — 8 screenshotů pokrývá celý wizard i blokační stavy, ale text zjednodušuje/posouvá kroky (Krok 3 „souhrn“ vs Krok 4 „Objednávka“), popisuje tlačítka a label, které se liší od screenshotů, a mock čísla jsou mezi screenshoty nekonzistentní.

**Shrnutí**
Stránka dokumentuje proces dobití ActiBonů z firemního účtu (Peněženka → „Koupit ActiBony“) v modálním wizardu „Dobití ActiBonů“: výběr balíčku → platební metoda → fakturační údaje/souhrn → objednávka → hotovo, včetně blokačních stavů (pozastavené objednávky, pozastavené členství kvůli ověření firmy, nevyřízená objednávka).


**Uživatelský průběh**
1. Peněženka → klik „+ Koupit ActiBony“ → systém zkontroluje blokační podmínky:
   - pozastavené objednávky → modal s červeným křížem → OK → zavřeno;
   - pozastavené členství (ověření firmy) → modal s oranžovým vykřičníkem → OK → zavřeno;
   - nevyřízená objednávka → modal s otazníkem → „Zrušit“ (zavře) / „Vyřídit objednávku“ (přejde k vyřízení stávající objednávky).
2. Bez blokace → Krok 1: seznam balíčků → klik na balíček (např. 30 000 AB / 29 999 Kč) → Krok 2; „Zavřít“/křížek → konec.
3. Krok 2: výběr platební metody (Bankovní převod – Pro forma faktura, Air Bank, Creditas, Česká spořitelna, ČSOB, MBank) → pokračování na Krok 3; „Zpět“ → Krok 1.
4. Krok 3: kontrola fakturačních údajů, volba/zaškrtnutí „Objednáváme službu jako osoba nepovinná k dani“, zadání interního čísla objednávky, platební metoda (na screenshotu Fio banka – Online bankovní převod), potvrzení „Fakturační údaje jsou aktuální“; „Zpět“ → Krok 2; „Objednat a zaplatit“ → Krok 4 (potvrzení/objednávka).
5. Krok 4: úprava/konfirmace objednávky (balíček, fakturační subjekt přes edit, interní číslo, platební metoda, checkbox veřejná správa) → „Pokračovat“ → Krok 5; „Zrušit“/křížek → zrušení.
6. Krok 5: hlášení „ActiBony byly přidány do peněženky“ s počtem AB → „Detail objednávky >“ → detail objednávky; „OK“ → zavřeno (zpět do peněženky).
- Poznámka pro vývoj: dokud existuje nevyřízená objednávka, nelze vytvořit novou – uživatel musí dokončit nebo zrušit tu stávající.


**Pravidla**
- Bonusy dle screenshotu: 60 000 AB +10 %, 120 000 AB +30 %, 240 000 AB +40 %, všechny s „+ Členství PREMIUM zdarma“.
- Blokace: pozastavené objednávky; pozastavené členství z důvodů ověření firmy; nevyřízená objednávka (blokuje novou, dokud není dokončena/zrušena).
- DPH 21 %; cena celkem s DPH = cena bez DPH × 1,21 (45 999 → 9 660 DPH → 55 659 Kč; 249 999 × 21 %= 52 499,79).
- Platební metody krok 2: Bankovní převod (Pro forma faktura), Air Bank, Creditas, Česká spořitelna, ČSOB, MBank; na kroku 3/4 je zobrazena Fio banka (Online bankovní převod) — možná další metoda nebo krok-specifická nabídka.
- Checkbox „Objednáváme službu jako … osoba nepovinná k dani“ mění daňový režim (na screenshotu krok 3 zaškrtnuto, krok 4 nezaškrtnuto s textem „veřejná správa (osoba nepovinná k dani)“).


**Rozpory**
- **Krok 3 vs Krok 4:** text říká, že Krok 3 je „Fakturační údaje a souhrn“ (s tlačítky Zpět a Objednat a zaplatit) a Krok 4 „Potvrzení“ (rekapitulace, Zrušit / Pokračovat). Screenshoty to ukazují podobně, ale Krok 4 je editovatelná obrazovka „Objednávka“ (select balíčku, subjektu, platební metody), ne čistě read-only rekapitulace.
- **Label checkboxu:** text „Objednáváme službu jako veřejná správa“ vs screenshot 3 „Objednáváme službu jako osoba nepovinná k dani“ vs screenshot 4 „Objednáváme službu jako veřejná správa (osoba nepovinná k dani)“.
- **Čísla:** Krok 2 vybraný 30 000 AB / 29 999 Kč; Krok 3 50 000 AB / 45 000 Kč (celkem 55 659 Kč); Krok 4 25 000 AB / 22 500 Kč (ale DPH a celkem 55 659 Kč); Krok 5 18 000 AB. Screenshoty nejsou jeden konzistentní průchod.
- **Fio banka:** v Kroku 2 není v seznamu metod, ale v Kroku 3 a 4 je zobrazena jako vybraná platební metoda (Online bankovní převod); seznam metod se tedy mezi kroky liší / mock je nekonzistentní.
- **Text Kroku 3** zmiňuje „IČO“ a „potvrzení aktuálnosti fakturačních údajů“ (checkbox „Fakturační údaje jsou aktuální“), v Kroku 4 odpovídá checkbox už jen „veřejná správa“.
- Chybí obrazovka pro „Vyřídit objednávku“ a průběh po odeslání platby.


## Hlavní stránka + výpis transakcí (`business/muj-ucet-sUe/hlavni-stranka-vypis-transakci`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/hlavni-stranka-vypis-transakci · důvěryhodnost: střední — 3 screenshoty dobře dokládají prázdný stav, stav s daty i samostatný výpis transakcí, ale text tvrdí „výpis všech transakcí s filtry“ (žádné filtry na screenshotu nejsou, jen stránkování) a čísla v mock screenshotu si matematicky neodpovídají.

**Shrnutí**
Stránka popisuje Peněženku firemního účtu: aktuální zůstatek ActiBonů, souhrny ActiBonů a placených inzercí, přehled posledních transakcí a samostatný výpis všech transakcí. Tlačítko „Koupit ActiBony“ otevírá proces vytvoření objednávky na nákup ActiBonů.


**Uživatelský průběh**
1. Přihlášený uživatel otevře Můj účet → Peněženka → vidí stav „bez dat“ nebo „s daty“ podle existence ActiBonů/transakcí.
2. Klik „+ Koupit ActiBony“ → otevře se okno s procesem vytvoření objednávky na nákup ActiBonů (Proces nákupu ActiBonů: výběr balíčku → platební metoda → souhrn → objednávka → hotovo).
3. V kartě Transakce (s daty) klik „Zobrazit vše“ → přechod na samostatný výpis transakcí (breadcrumb … Peněženka - Transakce).
4. Na výpisu transakcí klik „>“ → další stránka (1 / 892); „<“ je na první stránce neaktivní.
5. Odkazy v patičce → Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.


**Pravidla**
- Zůstatek peněženky se zobrazuje v horním pruhu (0 AB nebo 1 000 326 AB).
- Transakce mají znaménko: přírůstky „+“ (Nákup ActiBonů, ActiBony ke členství) zeleně, výdeje „−“ (Inzerce SILVER) červeně.
- Text: klik na „Koupit ActiBony“ otevře proces vytvoření objednávky na nákup ActiBonů.
- **Mock data nekonzistentní:** 11 500 000 + 13 000 − 1 500 000 = 10 013 000 ≠ 10 123 523 AB (Zůstatek i Celkem); horní „Aktuální zůstatek v peněžence je 1 000 326 AB“ ≠ Zůstatek 10 123 523 AB; „Souhrn placených inzercí“ zrcadlí hodnoty ze „Souhrn ActiBonů“ (SILVER=Zakoupených, GOLD=Získaných, PLATINUM=Využitých, Celkem=Zůstatek).


**Rozpory**
- **Filtry:** text „Výpis transakcí … samostatný výpis všech transakcí s filtry“ vs screenshot bez filtrů (pouze stránkování 1 / 892).
- **Čísla v mocku:** nesedí součet Zůstatku, nesedí horní zůstatek vs Zůstatek v kartě, „Souhrn placených inzercí“ kopíruje hodnoty ActiBonů.
- **Hlavička:** bez zvonku/notifikací (jen chip uživatele a hamburger), na rozdíl od Rozcestníku (zvonek 26).
- **Patička:** bez tlačítka „Pro firmy“ (na rozdíl od stránek objednávek), obsahuje „Registrace“.
- Chybí popis, co přesně znamenají kategorie SILVER/GOLD/PLATINUM v „Souhrnu placených inzercí“ (vypadá jako zkopírované hodnoty).


## Výpis (`business/muj-ucet-sUe/vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis · důvěryhodnost: střední — jeden přehledný screenshot „Výpis objednávek“ sedí s textem (filtry nahoře, řádky se stavem/částkou/datem, klik na detail), ale text mluví o „objednávkách a fakturách“ (na výpisu nejsou faktury samostatně vidět), všechny taby mají stejný počet (48) a formát čísel objednávek se liší od detailu.

**Shrnutí**
Výpis objednávek a faktur firemního účtu v sekci „Objednávky a faktury“. Nahoře jsou filtry podle stavu (Nezaplacená / Vše / Zaplacené / Zrušené), dole seznam objednávek s číslem, datem/časem, barevným stavovým štítkem a částkou; klik na objednávku otevře její detail.


**Uživatelský průběh**
1. Přihlášený uživatel otevře Můj účet → Objednávky a faktury → zobrazí se výpis objednávek, aktivně „Vše (48)“.
2. Klik na tab „Nezaplacená“ / „Zaplacené (48)“ / „Zrušené (48)“ → seznam se přefiltruje podle stavu (chování odpovídá stejné komponentě jako na screenshotu, obsah jednotlivých tabů není vyfocen).
3. Klik na řádek objednávky (číslo objednávky) → přechod na **Detail objednávky** (stránka Detail).
4. Odkazy v patičce → Pro firmy / Přihlášení / Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.


**Pravidla**
- Filtrování podle stavu objednávky: Nezaplacená / Zaplacené / Zrušené / Vše.
- Stavy a barvy badge: „Čeká na platbu“ oranžová, „Zaplacená“ zelená, „Zrušená“ červená.
- Klik na objednávku vede na detail objednávky.
- Na screenshotu jsou u všech tabů stejné počty „(48)“ a jen 3 řádky — mock data neodpovídají počtům.


**Rozpory**
- Text „Výpis objednávek a faktur“ vs screenshot: tabulka obsahuje jen objednávky (číslo, datum, stav, částka), žádné faktury ani odkaz na fakturu.
- Všechny taby ukazují „(48)“ a seznam jen 3 řádky — nekonzistentní mock.
- Formát čísla objednávky na výpisu „CZ2030120234897“ vs na detailu „Objednávka 203012569“ a interní číslo „IO36985214789654123“.
- Stav „Čeká na platbu“ (výpis) vs na detailu stejný label, ale částka 55 695 Kč na výpisu vs 55 659 Kč na detailu.
- Není popsáno řazení (nejnovější nahoře? screenshot 16.03.2021 je první, další dvě 02.01.2021).


## Detail (`business/muj-ucet-sUe/detail-Usw`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-Usw · důvěryhodnost: střední — 10 screenshotů detailně pokrývá stavy Zaplacená / Čeká na platbu (proforma i online) / Zrušená a modály platby i storna, ale text se v několika popisech tlačítek a dialogů rozchází se screenshoty (viz Rozpory) a mock čísla dokladů se mezi screenshoty liší.

**Shrnutí**
Detail objednávky firemního účtu zobrazuje přehled objednávky (číslo, datum, stav, interní číslo, platební metoda, fakturační údaje, souhrn položek a doklady) a akce dostupné podle stavu: u nezaplacené objednávky online platbu (výběr banky, potvrzení, změna metody) a storno (potvrzení, úspěch); u zaplacené stažení dokladů; u zrušené jen přehled.


**Uživatelský průběh**
1. Výpis objednávek → klik na objednávku → Detail objednávky se stavem (Zaplacená / Čeká na platbu / Zrušená).
2. **Zaplacená:** uživatel vidí přehled a stahuje doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad) ikonou stažení.
3. **Čeká na platbu – proforma:** uživatel vidí údaje pro převod (VS, číslo účtu, SWIFT, IBAN, QR). Může:
   - klik „Zaplatit online“ → modal „Platba online“ → vybere banku (radio) → „Zaplatit“ → potvrzovací modal „Zaplatit objednávku“ (metoda + částka; „Změnit“ → modal „Platební metoda“ s výběrem banky → „Zpět“) → „Zaplatit“ → provedení platby (výsledek po zaplacení není na stránce vyfocen);
   - „Zrušit“ v modalu Platba online → zavření bez platby;
   - klik „Stornovat“ → modal „Storno objednávky“ → „Ponechat“ (zavře) / „Stornovat“ (červené) → modal „Objednávka byla úspěšně stornována“ → OK → stav Zrušená.
4. **Čeká na platbu – online:** uživatel klikne „Zaplatit“ → modal „Platba online“ → výběr banky → „Zaplatit“ → potvrzení „Zaplatit objednávku“ → „Zaplatit“; nebo „Stornovat“ stejně jako výše.
5. **Zrušená:** uživatel vidí jen přehled a souhrn, žádné akce.
6. Poznámka pro vývoj: storno je nevratné; u zaplacené objednávky musí být storno blokované (blokovaný stav na screenshotu není).


**Pravidla**
- Storno je nevratné; u zaplacené objednávky musí být storno blokované (text poznámky pro vývoj; bez screenshotu blokace).
- Online platba: výběr ze 6 bank (Air Bank, Creditas, Česká spořitelna, ČSOB, Fio banka, MBank), všechny „On-line bankovní převod“; tlačítko „Zaplatit“ je aktivní až po výběru banky.
- Proforma: zobrazí se splatnost do (20.05.2021), platební údaje a QR kód; nabídnuto „Zaplatit online“ i „Stornovat“.
- Online převod: platební metoda „Online převodem FIO“, tlačítko „Zaplatit“.
- Částky: Členství CLASSIC 999 Kč + 50 000 AB 45 000 Kč = 45 999 Kč bez DPH; DPH 21 % = 9 660 Kč; celkem s DPH 55 659 Kč.
- Zaplacená objednávka má 3 doklady ke stažení.


**Rozpory**
- **Tlačítka storna:** text „Pokračovat a Odstranit (červené)“ vs screenshot „Ponechat“ / „Stornovat“ (červené). Text dále uvádí „klik na Stornovat“ → odpovídá.
- **Tlačítko platby:** text „Akce: klik na Zaplatit“ (pro obecný popis) vs proforma screenshot „Zaplatit online“, online screenshot „Zaplatit“.
- **Text „možnost stáhnout fakturu“** vs screenshot 3 doklady (Pro forma faktura, Faktura - daňový doklad, Opravný daňový doklad).
- **Čísla dokladů:** zaplacená „Pro forma faktura PF-203-01-2023-25“ vs čeká na platbu proforma „Pro forma faktura 40825215697“ (různé mock hodnoty).
- **Storno u zaplacené objednávky** má být blokované (poznámka pro vývoj) — chybí screenshot blokovaného stavu / chybové hlášky.
- **Stav po dokončení online platby** (přechod na Zaplacená) není vyfocen; chybí také napojení na „Nedokončená online platba“.
- Částka na výpisu objednávek „Čeká na platbu“ je 55 695 Kč, na detailu 55 659 Kč (mock nekonzistence).


## Výpis (`business/muj-ucet-sUe/vypis-hBL`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL · důvěryhodnost: střední — dva screenshoty (admin vs běžný uživatel) jsou čitelné a ukazují rozdílný layout, ale text tvrdí, že běžný uživatel „vidí jen svůj profil“, což screenshot nepotvrzuje (vidí read-only seznam 4 uživatelů včetně admina); admin screenshot má navíc netypickou hlavičku „Přihlášení / Čeština“ a chybí v něm user chip.

**Shrnutí**
Stránka popisuje výpis uživatelských účtů (podúčtů) firemního účtu. Rozlišuje pohled administrátora (seznam uživatelů se stavovými badge, počtem 5/5, tlačítkem „+ Přidat uživatele“ a klikacími řádky) a pohled běžného uživatele (read-only seznam s informací, že správu účtů může dělat pouze administrátor, bez tlačítka Přidat a bez šipek).


**Uživatelský průběh**
1. Přihlášený administrátor otevře Můj účet → Uživatelské účty → vidí „Přehled uživatelů a jejich práv“, počet „Uživatelé 5/5“, seznam se stavovými badge a tlačítko „+ Přidat uživatele“.
2. Admin klikne „+ Přidat uživatele“ → buď formulář „Nový uživatel“, nebo blokační modal (limit / pozastavené členství / neaktivní členství — viz stránka Nový uživatel - Nelze přidat).
3. Admin klikne na řádek uživatele → Detail uživatele.
4. Běžný uživatel otevře Uživatelské účty → vidí info banner „Přidávat nebo upravovat uživatelské účty může pouze administrátor“ a read-only seznam; nemůže přidávat ani upravovat (bez tlačítka a bez šipek).
5. Odkazy v patičce → Pro firmy / Přihlášení / Registrace / Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt.


**Pravidla**
- Správa uživatelských účtů (přidávání, úpravy) je dostupná pouze administrátorovi.
- Počet uživatelů je omezen členstvím — na screenshotu „Uživatelé 5/5“ (limit 5).
- Stavy uživatelů: Administrátor, Odkaz vypršel, Čeká se na potvrzení emailu, Neaktivní, Aktivní (bez badge na seznamu).
- Text: „Každý uživatel je zároveň kontaktní osoba, která se přidává k nabídce.“


**Rozpory**
- **Text vs screenshot běžného uživatele:** „vidí jen svůj profil“ vs read-only seznam 4 uživatelů.
- **Chybějící uživatel v běžném pohledu:** admin vidí 5 uživatelů (včetně Martiny Tahavé), běžný uživatel 4 (Martina chybí) — není vysvětleno (možná čekající uživatel se nezobrazuje).
- **Hlavička admin screenshotu:** „Přihlášení“ a „Čeština“ místo uživatelského chipu „frantisek.novak“ + hamburger; logo bez „Business“. Pravděpodobně starší/odlišná varianta UI.
- Text říká „seznam uživatelů se stavem a právy“ — screenshot zobrazuje stavové badge, ale ne přehled práv v řádku.
- Název stránky „Výpis“ vs breadcrumb „Uživatelé“ (admin) / „Uživatelské účty“ (běžný uživatel) vs H1 hero „Přehled uživatelů a jejich práv“.


## Nový uživatel (`business/muj-ucet-sUe/novy-uzivatel`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel · důvěryhodnost: střední — 3 screenshoty pokrývají celý 3-krokový tok, ale text se liší od screenshotu v labelu tlačítka („Vytvořit“ vs „Uložit“), v povinnosti telefonu (text neuvádí, screenshot má „Telefon *“) a v počtu/názvech práv (text 4 položky, screenshot 5).

**Shrnutí**
Proces vytvoření nového uživatelského účtu (podúčtu) firemního účtu administrátorem: krok 1 formulář s údaji a právy (tlačítko „Uložit“), krok 2 potvrzovací modal (jméno, e-mail, registrační odkaz s platností 48 hodin), krok 3 potvrzení „Tento uživatel byl vytvořen“ s tlačítkem „Přejít na výpis“. Uživatel vzniká ve stavu čeká na potvrzení, dokud neprojde registrací přes odkaz.


**Uživatelský průběh**
1. Admin na výpisu uživatelů klikne „+ Přidat uživatele“ → zobrazí se formulář „Nový uživatel“ (nebo blokační modal dle stavu účtu — viz stránka Nový uživatel - Nelze přidat).
2. Admin vyplní Jméno, Příjmení, Email, Telefon a zaškrtne práva → klik „Uložit“ → validace (e-mail musí být unikátní; povinná pole) → otevře se potvrzovací modal „Nový uživatel“ se jménem, e-mailem a informací o registračním odkazu (48 hodin).
3. V potvrzovacím modalu: „Vytvořit“ → uživatel se vytvoří ve stavu čeká na potvrzení, na e-mail se odešle registrační odkaz → modal „Tento uživatel byl vytvořen“; „Zrušit“ / křížek → návrat k formuláři bez vytvoření.
4. V success modalu klik „Přejít na výpis“ → návrat na výpis uživatelů (kde je nový uživatel se stavem „Čeká se na potvrzení emailu“).
5. Uživatel klikne na odkaz v e-mailu (do 48 hodin) → potvrzení účtu (mimo tuto stránku).


**Pravidla**
- Povinná pole: Jméno, Příjmení, Email, Telefon (všechna mají hvězdičku; text uvádí jen jméno, příjmení a e-mail).
- E-mail musí být unikátní.
- Registrační odkaz má platnost 48 hodin a odesílá se na e-mail.
- Uživatel vzniká ve stavu „čeká na potvrzení“, dokud neprojde registrací přes odkaz.
- Práva: „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“ (hierarchie: odpovědi jsou podmíněné správou inzercí).


**Rozpory**
- **Tlačítko formuláře:** text „Tlačítko Vytvořit“ vs screenshot „Uložit“ (a „Vytvořit“ je až v potvrzovacím modalu).
- **Povinnost telefonu:** text „povinné je jméno, příjmení a e-mail“ vs screenshot „Telefon *“ s hvězdičkou.
- **Počet a názvy práv:** text „ukládání ActiBonů, historie objednávek, správa inzercí, správa odpovědí“ (4) vs screenshot 5 checkboxů: „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“.
- **Validace unikátního e-mailu** a chybový stav nejsou vyfocené.
- Není popsáno, jak se liší předvolba telefonu (select s vlajkou) při jiné zemi.


## Detail uživatele (`business/muj-ucet-sUe/detail-uzivatele`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele · důvěryhodnost: střední — 10 screenshotů pokrývá všechny uvedené stavy (čeká na potvrzení, odkaz vypršel + odeslání znovu, aktivní, neaktivní, administrátor, členství neaktivní + Možnosti, členství pozastaveno) a je čitelných; text však vynechává tlačítka Deaktivovat/Aktivovat a modal Možnosti a obsahuje nekonzistentní mock data (jméno vs e-mail) a nejednotný důvod pozastavení členství.

**Shrnutí**
Detail uživatelského účtu (podúčtu) zobrazuje údaje uživatele (e-mail, telefon, datum registrace), stav účtu, přehled práv (pět položek se zeleným checkem / červeným křížkem) a akce dostupné v daném stavu (Deaktivovat/Aktivovat, Odeslat znovu při vypršeném odkazu, Možnosti s úpravami a smazáním). Stav „členství neaktivní/pozastaveno“ blokuje úpravy a povoluje jen smazání uživatele.


**Uživatelský průběh**
1. Admin na výpisu uživatelů klikne řádek → Detail uživatele podle stavu (aktivní / čeká na potvrzení / odkaz vypršel / neaktivní / administrátor / členství neaktivní / členství pozastaveno).
2. **Čeká na potvrzení:** admin může kliknout edit údajů/práv, „Deaktivovat“ nebo „Možnosti“; čeká na registraci uživatele.
3. **Odkaz vypršel:** admin klikne „Odeslat znovu“ → modal „Nový registrační odkaz“ s e-mailem a platností 48 h → „Odeslat“ → modal „Nový registrační odkaz byl úspěšně odeslán na email uživatele“ → „Ok“; nebo „Zrušit“ → zavřeno. Dále „Deaktivovat“ / „Možnosti“.
4. **Aktivní:** admin může „Deaktivovat“ (přechod do Neaktivní), editovat údaje/práva, „Možnosti“.
5. **Neaktivní:** admin může „Aktivovat“ (přechod do Aktivní), editovat údaje/práva, „Možnosti“.
6. **Členství neaktivní / pozastaveno:** edit tlačítka jsou vybledlá (nelze upravovat údaje ani práva); admin klikne „Možnosti“ → položky „Upravit základní údaje“, „Upravit práva“, „Deaktivovat uživatele“ jsou šedě s textem „Možné pouze s aktivním členstvím“; jediná aktivní akce je „Smazat uživatele“.
7. **Administrátor:** zobrazení bez řádku Stav a bez akcí (jen přehled a práva).
8. Potvrzení smazání uživatele a průběh úprav (editace údajů/práv) nejsou na stránce vyfoceny (odkazy na samostatné stránky „Možnosti uživatele“ a „Editace údajů uživatele“).


**Pravidla**
- Registrační odkaz má platnost 48 hodin; po vypršení lze odeslat nový (stav „Odkaz vypršel“).
- Stavový automat uživatele: čeká na potvrzení emailu → aktivní (po registraci) ↔ neaktivní (Deaktivovat / Aktivovat); odkaz vypršel (mezistav před novým odesláním).
- Administrátor je role účtu; jeho detail nemá řádek Stav ani akce.
- Při členství neaktivním nebo pozastaveném: úpravy údajů/práv a deaktivace jsou nedostupné („Možné pouze s aktivním členstvím“); jediná akce je „Smazat uživatele“.
- Práva jsou hierarchická: „Může spravovat odpovědi všech uživatelů“ je odsazené pod „Může spravovat inzerce všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“ ještě více odsazené.
- Hlavička při neaktivním/pozastaveném členství zobrazuje výstražný štítek (červený „Členství je neaktivní“ s košíkem / oranžový „Členství je pozastaveno“ s info ikonou).


**Rozpory**
- **Důvod pozastavení členství:** text uvádí „např. z důvodu neuhrazené platby“, jiné stránky (Proces nákupu ActiBonů, Nový uživatel - Nelze přidat) uvádějí „z důvodů ověření identity vaší firmy“.
- **Mock data:** administrátor „Vincent Šefík“ má e-mail „františk.manazirek@dobrafirma.cz“; předtím v seznamu uživatelů byl Vincent Šefík s vincent.sefik@dobrafirma.cz a František Manažírek s františk.manazirek@dobrafirma.cz.
- **Text neuvádí** tlačítka „Deaktivovat“/„Aktivovat“, modal „Možnosti“ s konkrétními položkami, štítky členství v hlavičce ani to, že admin detail nemá řádek Stav.
- **Text u „Odkaz vypršel“** opakuje „Výsledek“ dvakrát (potvrzení odeslání nového odkazu + hlášení, že nový odkaz byl odeslán) — ve skutečnosti jde o dva kroky (potvrzovací modal → success modal).
- Chybí screenshot pro potvrzení smazání uživatele, úpravu údajů a úpravu práv (jsou na samostatných stránkách).
- Stav „Čeká se na potvrzení emailu“ na seznamu vs „Čeká na potvrzení uživatele“ v nadpisu stránky.


## Nový uživatel - Nelze přidat (`business/muj-ucet-sUe/novy-uzivatel-nelze-pridat`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/novy-uzivatel-nelze-pridat · důvěryhodnost: nízká — text popisuje 3 blokační stavy, ale pouze 2 mají odpovídající screenshot (překročený limit, pozastavené členství). Třetí obrázek s altem „Nelze přidat – neaktivní členství“ je ve skutečnosti zcela nesouvisející modal „Uprava názvu profilu“ (Amrest a.s. → Amrest). Pro stav „Neaktivní členství“ (hlášení s tlačítky Zrušit a Objednat členství) tedy chybí jakýkoli obrazový důkaz.

**Shrnutí**
Stránka dokumentuje modální okna, která se zobrazí, když administrátor nemůže přidat nového uživatele: překročený maximální počet uživatelů daný členstvím (s odkazem do nákupu služeb), pozastavené členství z důvodu ověření identity firmy a neaktivní členství (s výzvou k objednání členství).


**Uživatelský průběh**
1. Admin na výpisu uživatelů klikne „+ Přidat uživatele“ → systém zkontroluje podmínky (limit uživatelů dle členství, stav členství):
   - limit překročen → modal „Přidat uživatele“ s červeným pruhem „Překročil jste maximální počet uživatelů“ → „Přejít do nákupu služeb“ (přejde do nákupu služeb / Porovnání členství) nebo „Ok“ (zavře modal);
   - pozastavené členství → modal „Přidat uživatele“ s oranžovým vykřičníkem a textem o pozastaveném členství z důvodů ověření identity firmy → „Ok“ (zavře);
   - neaktivní členství → hlášení s tlačítky „Zrušit“ (zavře) a „Objednat členství“ (přejde k objednání členství);
   - vše OK → otevře se formulář „Nový uživatel“ (stránka Nový uživatel).


**Pravidla**
- Limit uživatelů vychází z členství (viz stránka Porovnání členství v knize Ceník); po jeho překročení nelze přidat uživatele a systém nabídne vyšší členství přes „Přejít do nákupu služeb“.
- Při pozastaveném členství (důvod: ověření identity firmy) nelze přidat uživatele.
- Při neaktivním členství nelze přidat uživatele; nabídne se „Objednat členství“ nebo „Zrušit“.
- Důvod se vždy zobrazí v modálním okně.


**Rozpory**
- **Chybný obrázek 3:** alt i pozice odpovídají stavu „Neaktivní členství“, ale obsah je „Uprava názvu profilu“ (Amrest a.s. → Amrest) — nesouvisející obrazovka.
- **Chybí screenshot pro „Neaktivní členství“** (hlášení s tlačítky Zrušit a Objednat členství) — nelze ověřit jeho titulek, ikonu ani text.
- Text „z důvodu ověření identity vaší firmy“ vs screenshot „z důvodů ověření identity vaší firmy“; jinde na stránkách se objevuje i „ověření vaší firmy“.
- Není popsáno, jaké číslo/limit uživatelů odpovídá kterému členství (odkaz na Porovnání členství mimo batch).
- Není vyfocen stav, kdy limit není překročen (přechod na formulář Nový uživatel).


## Editace údajů uživatele (`business/muj-ucet-sUe/editace-udaju-uzivatele`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/editace-udaju-uzivatele · důvěryhodnost: vysoká — text i 3 screenshoty popisují stejný 3krokový modální tok; rozpor je jen ve znění tlačítek/hlášek proti stránce „Možnosti“ (patrně novější vs starší varianta).

**Shrnutí**
Modální dialog „Úprava základních údajů“ pro změnu jména, příjmení, e-mailu a telefonu uživatelského účtu. Otevírá se ikonou tužky v modulu úpravy základních údajů (v Detailu uživatele). Tok má tři fáze: formulář → potvrzovací dialog → hlášení o uložení.


**Uživatelský průběh**
1. Uživatel v Detailu uživatele klikne na ikonu tužky (modul úpravy základních údajů) → systém otevře modal „Úprava základních údajů“ (Krok 1).
2. Uživatel upraví pole → klikne „Uložit“ → systém zobrazí potvrzovací dialog „Opravdu si přejete uložit úpravy základních údajů ?“ (Krok 2).
3. V potvrzení klikne „Uložit“ → systém uloží změny a zobrazí hlášení „Základní údaje byly uloženy“ s tlačítkem „Ok“ (Krok 3).
4. Klikne „Ok“ → dialog se uzavře, uživatel zůstává v Detailu uživatele (aktualizované údaje).
5. Větev Zrušit: „Zrušit“ ve formuláři nebo v potvrzení → zavření dialogu bez uložení.
6. Větev X: zavírací křížek v hlavičce → zavření dialogu bez uložení.
7. Validace: telefon je označen `*` (povinné pole); chybový stav validace není na screenshotu.


**Pravidla**
- Telefon je povinný (`*`).
- Uložení je vždy dvoukrokové: formulář → potvrzení „Opravdu si přejete uložit úpravy základních údajů ?“.
- Po potvrzení systém uloží změny a potvrdí hlášením „Základní údaje byly uloženy“.
- E-mail je na screenshotu předvyplněný a vizuálně odlišný (šedý) — pravděpodobně needitovatelný, ale text to výslovně neuvádí.
- Žádná jiná validační pravidla (formát e-mailu, formát telefonu, délky) nejsou na stránce uvedena.


**Rozpory**
- Stránka [Možnosti](moznosti-RVw.md) popisuje stejný modal odlišně: tlačítka „Zpět / Uložit“ (zde „Zrušit / Uložit“), potvrzení „Opravdu si přejete uložit změny základních údajů?“ (zde „…uložit úpravy základních údajů ?“), hlášení „Úprava základních údajů proběhla úspěšně“ (zde „Základní údaje byly uloženy“). Jde pravděpodobně o dvě vývojové varianty; na stránce Možnosti navíc obr. „potvrzení“ vůbec neodpovídá (viz její poznámka).
- Není doloženo, zda je Email skutečně needitovatelný, nebo jen předvyplněný (šedý vzhled).
- Chybí screenshot modulu „úprava základních údajů“ s ikonou tužky, není tedy vidět kontextový řádek/ikona na obrazovce Detailu uživatele.
- Není uvedena validace telefonu/e-mailu ani chování při nevyplnění povinného pole.


## Práva uživatele (`business/muj-ucet-sUe/prava-uzivatele`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/prava-uzivatele · důvěryhodnost: vysoká — text i 3 screenshoty popisují shodný 3krokový modální tok; drobný rozpor v textu prvního checkboxu („ukládat“ vs „utrácet“) a v popisu vstupu (ikona tužky vs menu Možnosti).

**Shrnutí**
Modální dialog „Úprava oprávnění“ pro nastavení práv uživatele účtu (ActiBony, historie objednávek, správa inzercí a odpovědí). Otevírá se ikonou tužky v modulu práv (resp. položkou „Upravit práva“ v menu Možnosti uživatele). Tok: zaškrtávací formulář → potvrzení → hlášení o uložení.


**Uživatelský průběh**
1. Administrátor účtu otevře uživatele a klikne na ikonu tužky v modulu práv (nebo v menu Možnosti → „Upravit práva“) → systém otevře modal „Úprava oprávnění“ (Krok 1).
2. Zaškrtne/odškrtne požadovaná práva → klikne „Uložit“ → systém zobrazí potvrzení „Opravdu si přejete uložit úpravy oprávnění ?“ (Krok 2).
3. Potvrdí „Uložit“ → systém uloží práva (platí okamžitě) a zobrazí hlášení „Úprava oprávnění byla uložena“ s tlačítkem „Ok“ (Krok 3).
4. „Ok“ → modal se zavře, uživatel vidí aktualizovaná práva.
5. Větev Zrušit/X → zavření bez uložení.
6. Omezení: pokus odebrat poslednímu administrátorovi administrátorská práva (nebo kombinace, která by nechala účet bez administrátora) musí být zablokován — chybový stav není na screenshotu.


**Pravidla**
- Práva se uplatňují **okamžitě po uložení**.
- Administrátor účtu může měnit práva i sobě.
- **Účet nesmí zůstat bez administrátora** — nelze odebrat poslední administrátorská práva (blokace; přesná hláška není na screenshotu).
- Odsazení checkboxů naznačuje hierarchickou závislost (správa inzercí → správa odpovědí → zobrazení odpovědí), ale text ani screenshot výslovně neuvádějí, zda nadřazené právo podmiňuje podřízená (otevřená otázka).
- Uložení vyžaduje potvrzení dialogem.


**Rozpory**
- Text stránky uvádí první právo jako „Může ukládat ActiBony“, screenshot (i stránka Možnosti) ukazuje „Může utrácet ActiBony“.
- Stránka říká „Otevírá se ikonou tužky v modulu práv“; stránka Možnosti a její screenshoty ukazují vstup přes menu Možnosti → „Upravit práva“. Pravděpodobně existují oba vstupy.
- Není vysvětlena hierarchie odsazení checkboxů (zda je dítě podmíněné rodičem, nebo jen vizuální seskupení).
- Není známa přesná chybová hláška při pokusu nechat účet bez administrátora.
- Text na stránce uvádí titulek „Práva uživatele“, ale modal má titulek „Úprava oprávnění“.


## Možnosti (`business/muj-ucet-sUe/moznosti-RVw`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-RVw · důvěryhodnost: střední — text pokrývá všechny větve a 20 screenshotů je čitelných, ale obr. 4 je chybný (ukazuje jiný modal „Kde hledám práci“ místo potvrzení úpravy základních údajů), v textech tlačítek/hlášek jsou rozdíly proti stránkám Editace údajů uživatele a Práva uživatele a v obr. 12 vs 13 nesedí jméno uživatele.

**Shrnutí**
Modální okno „Možnosti“ u uživatelského účtu (v Detailu uživatele) nabízí akce podle stavu uživatele: Upravit základní údaje, Upravit práva, Deaktivovat/Aktivovat uživatele, Smazat uživatele. Stránka dokumentuje varianty menu (aktivní/neaktivní uživatel) a všechny navazující toky včetně řešení nabídek uživatele (převod nabídek na náhradního uživatele) při deaktivaci a smazání.


**Uživatelský průběh**
1. Správce účtu otevře Detail uživatele a otevře menu „Možnosti“ → vidí položky podle stavu uživatele (aktivní: Upravit základní údaje / Upravit práva / Deaktivovat uživatele / Smazat uživatele; neaktivní: místo deaktivace Aktivovat uživatele).
2. **Upravit základní údaje** → formulář Jméno/Příjmení/Email/Telefon → `Uložit` → potvrzení (není na této stránce korektně vyfoceno) → hlášení „Úprava základních údajů proběhla úspěšně“ + `Ok`.
3. **Upravit práva** → checkboxy práv → `Uložit` → potvrzení „Opravdu si přejete uložit úpravy oprávnění ?“ → hlášení „Úprava oprávnění byla uložena“ + `Ok`.
4. **Deaktivovat uživatele (s nabídkami)** → modal s červeným alertem „K uživateli existují nabídky“ a radio výběrem náhradního uživatele → vybrat náhradníka → `Pokračovat` → potvrzení „Opravdu si přejete deaktivovat tohoto uživatele, zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“ (původní → náhradník) → `Deaktivovat` → hlášení „Tento uživatel byl deaktivován a jeho nabídky byly přiřazeny jinému uživateli“ + `Ok`.
5. **Deaktivovat uživatele (bez nabídek)** → potvrzení „Opravdu si přejete deaktivovat tohoto uživatele a zamezit mu přihlášení do systému ?“ → `Deaktivovat` → hlášení „Tento uživatel byl deaktivován“ + `Ok`.
6. **Aktivovat uživatele** (neaktivní uživatel) → potvrzení „Opravdu si přejete aktivovat tohoto uživatele ?“ → `Aktivovat` → hlášení „Tento uživatel byl aktivován“ + `Ok`.
7. **Smazat uživatele (s nabídkami)** → alert „K uživateli existují nabídky“ + výběr náhradníka → `Pokračovat` → potvrzení „Opravdu si přejete smazat tohoto uživatele a přiřadit jeho nabídky jinému uživateli ?“ + zaškrtnout „Uvědomuji si že smazání uživatele je nevratná akce“ → `Smazat` → hlášení „Tento uživatel byl smazán a jeho nabídky byly přiřazeny jinému uživateli“ …


**Pravidla**
- Nabídka akcí se řídí stavem uživatele: aktivní → `Deaktivovat uživatele`; neaktivní → `Aktivovat uživatele`.
- Pokud k uživateli existují nabídky, nelze ho deaktivovat/smazat bez výběru náhradního uživatele, na kterého se nabídky převedou/přiřadí; tlačítko `Pokračovat` je do výběru neaktivní.
- Smazání vyžaduje zaškrtnutí „Uvědomuji si že smazání uživatele je nevratná akce“ (text: povinné zaškrtnutí nevratnosti).
- Aktivace je možná jen u neaktivního uživatele; deaktivace jen u aktivního.
- Uživatele nelze smazat ani deaktivovat, pokud by v systému nezůstal žádný administrátor účtu.
- Deaktivace zamezí přihlášení uživatele do systému; smazání je nevratné a nabídky se připíšou jinému uživateli.


**Rozpory**
- **Obr. 4 je špatný obsah** (modal „Kde hledám práci“ místo potvrzení „Úprava základních údajů“) — potvrzení je doloženo jen na stránce Editace údajů uživatele.
- Neshoda tlačítek/hlášek mezi stránkami Možnosti vs Editace údajů uživatele: `Zpět/Uložit` vs `Zrušit/Uložit`, „Úprava základních údajů proběhla úspěšně“ vs „Základní údaje byly uloženy“, potvrzení „změny“ vs „úpravy“, „Zpět/Uložit“ vs „Zrušit/Uložit“ u práv.
- Text deaktivačního potvrzení s nabídkami („…změnit mu přiřazení k nabídkám, aby mohl…?“) je v rozporu se screenshotem („…zamezit mu přihlášení do systému a přiřadit jeho nabídky jinému uživateli ?“).
- Text checkboxu u smazání: „Uvědomuji si, že smazání uživatele je nevratné!“ vs screenshot „Uvědomuji si že smazání uživatele je nevratná akce“.
- Obr. 13 (deaktivace bez nabídek hotovo) ukazuje „Martina Tahavá“, ačkoli obr. 12 potvrzuje „Norbert Makaví“; jméno je pravděpodobně jen placeholdrem v mocku.
- Na obr. 19 je checkbox „Uvědomuji si…“ nezaškrtnutý, přesto tlačítko „Smazat“ nevypadá jako disabled (na rozdíl od obr. 1 ve Smazat firmu, kde je světle růžové). Není jasné, zda je validace opravdu vynucená na klientovi.
- Chybí screenshot chybového stavu „poslední administrátor“ (blokace deaktivace/smazání).
- Obr. 16–17 ukazují u výběru převodu tlačítko „Zpět“ a u deaktivace obr. 9 „Zrušit“ — drobná nekonzistence.


## Firmy a subjekty – Výpis (`business/muj-ucet-sUe/firmy-a-subjekty-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firmy-a-subjekty-vypis · důvěryhodnost: vysoká — text odpovídá 4 screenshotům stránky; drobné překlepy v textu („Inzertního“, „ZadáníPo přidání“) a mock data s vymyšlenými IČO.

**Shrnutí**
Přehled firem a subjektů navázaných na přihlášený inzertní účet v ActiJobs Business (breadcrumb `ActiJobs · Účet · Subjekty a firmy`). Umožňuje přidat další firmu k účtu bez nové registrace a zobrazuje stav schvalovacího procesu každé firmy (aktivní / neaktivní / čeká na schválení / nebyla schválena). Firmy se přidávají do inzertního profilu, jehož jménem uživatel inzeruje nabídky.


**Uživatelský průběh**
1. Uživatel otevře `ActiJobs → Účet → Subjekty a firmy` → systém zobrazí výpis firem navázaných na účet a jejich stav.
2. Klik na `Přidat firmu` → přechod na stránku `Registrace nové firmy` (Dokončení registrace).
3. Klik na kartu firmy → otevření `Detailu firmy` (modal) s údaji a akcemi podle stavu.
4. Po odeslání nové firmy registrací → firma se objeví v seznamu jako `Neaktivní` s oranžovým alertem `Firma byla odeslána ke schválení` (schvaluje se ve všední dny, max. 48 h).
5. Schválení → badge se změní na `Aktivní` (alert zmizí).
6. Zamítnutí / nepodařilo se ověřit → badge `Neaktivní` + červený alert `Firma nebyla schválena` s e-mailem `overeni@actijobs.com` a telefonem `+420 123 456 789`.
7. Na pozadí: po přidání další firmy se vytvoří tiket na schválení, zda firma patří / je navázána na hlavní firmu.


**Pravidla**
- Firma je `Aktivní` = zelený (teal) štítek; `Neaktivní` = červený (růžový) štítek.
- `Firma nebyla schválena` = červené upozornění s kontaktem na ověření (`overeni@actijobs.com`, `+420 123 456 789`).
- `Firma byla odeslána ke schválení` = oranžové upozornění; schvaluje se ve všední dny, max. 48 h.
- Po přidání další firmy se vytvoří tiket na schválení vazby firmy na hlavní firmu.
- Firma se nepřidává novou registrací, ale přidáním do inzertního profilu účtu.
- Maximální počet firem není uveden.


**Rozpory**
- Text stránky obsahuje překlepy „Inzertního profilu“ (screenshot „inzertního profilu“) a „ZadáníPo přidání další firmy…“ (spojené nadpisy) — jde jen o formátování zdroje.
- V mocku jsou IČO firem zjevně vymyšlená (89604977, 27604977, 37604977, 61604977, 53604977) a firma „Amrest a.s.“ vs „American restaurant s.r.o.“; nejde o reálná data.
- Text popisuje stav „Firma neprošla schvalovacím procesem“, screenshot alert používá text „Firmu nebylo možné ověřit“ — tj. „neprošla“ = „nepodařilo se ověřit“.
- Není vysvětleno, kdo a kde schvaluje tiket (admin/backoffice), ani zda lze zamítnutou firmu znovu odeslat k ověření (patrně přes kontakt/support).
- Není vidět, zda je na kartu firmy možné kliknout celou plochu, nebo jen na název (detail se otevírá z výpisu firem).


## Registrace nové firmy (`business/muj-ucet-sUe/registrace-nove-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/registrace-nove-firmy · důvěryhodnost: vysoká — text i 5 screenshotů popisují stejný 5krokový tok (země+IČO → načtení z rejstříku → potvrzení → výsledek); drobné rozdíly v pojmenování tlačítek (text „Upravit“ jako tlačítko, screenshot odkaz v kartě).

**Shrnutí**
Stránka `Dokončení registrace` slouží k přidání další firmy k existujícímu inzertnímu účtu bez nové registrace. Uživatel vybere zemi a zadá IČO, systém automaticky načte údaje firmy z rejstříku, uživatel je potvrdí a odešle firmu ke schválení (schvaluje se ve všední dny, max. 48 hodin).


**Uživatelský průběh**
1. Uživatel na `Firmy a subjekty – Výpis` klikne `+ Přidat firmu` → otevře se `Dokončení registrace` (Krok 1).
2. Vybere zemi (`Naše společnost je z *`) a zadá `IČO společnosti *` → klikne `Pokračovat`.
3. Systém vyhledá firmu v rejstříku a automaticky doplní údaje → zobrazí kartu `Společnost nalezena` (Krok 3).
   - Větev `Upravit` → otevře editaci načtených údajů (detail není na screenshotu).
   - Větev `Zadat znovu` („Není to vaše společnost ?“) → návrat na zadání IČO (Krok 1/2).
4. Uživatel klikne `Pokračovat` → systém zobrazí potvrzovací modal `Registrace nové firmy` s oranžovým upozorněním a rekapitulací (Krok 4).
5. Uživatel zaškrtne `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu` → klikne `Registrovat` → systém firmu zaregistruje, odešle ke schválení a zobrazí výsledek `Tato firma byla úspěšně registrována` + `Firma byla odeslána ke schválení` (Krok 5).
6. Klik `Ok` → modal se zavře; firma je ve výpisu jako `Neaktivní` s oranžovým alertem „Firma byla odeslána ke schválení“.
7. Větev `Zrušit` / X → zavření modalu bez registrace, návrat na Krok 3.
8. Validace: nevyplněné/povinné pole země a IČO; nenalezená společnost (chybový stav není na screenshotu).


**Pravidla**
- Údaje firmy se doplní automaticky z rejstříku podle země + IČO.
- Potvrzení vlastnictví/oprávnění je vyžadováno před registrací (checkbox je na screenshotu zaškrtnutý).
- Po registraci je firma odeslána ke schválení; schvaluje se ve všední dny, maximálně 48 hodin; při schvalování se prověřuje, zda firma skutečně patří do portfolia firem uživatele.
- Firma po registraci není okamžitě aktivní — čeká na schválení.
- Chování při neplatném IČO / firmě nenalezené v rejstříku není na stránce popsáno.


**Rozpory**
- Text 3. kroku uvádí „tlačítka Upravit, Pokračovat a Zadat znovu“; ve screenshotu je `Upravit` odkaz v patičce karty (s tužkou), `Pokračovat` teal tlačítko a `Zadat znovu` outline tlačítko. Věcně souhlasí.
- Text 4. kroku zmiňuje „potvrzení vlastnictví“, screenshot má zaškrtnutý checkbox `Potvrzuji že jsem vlastníkem firmy nebo jsem oprávněn přidat firmu k tomuto účtu`; není vidět, zda je nezaškrtnutý stav blokující.
- Krok 4/5 říká „Tlačítka Zrušit a Registrovat“ — odpovídá.
- Není doložena obrazovka pro „Upravit“ (editace načtených údajů) ani chybové stavy (neplatné IČO, firma nenalezena, nenačtení rejstříku).
- Krok 3 text: „Zařazení subjektu: Ziskový“, modal: „Zařazení: Ziskový subjekt“ — drobný rozdíl labelu.
- „Google Czech Republic s.r.o.“, IČO 27604977, adresa Stroupežnického 3191/17 jsou mock data.


## Detail firmy (`business/muj-ucet-sUe/detail-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-firmy · důvěryhodnost: vysoká — text i 5 screenshotů popisují shodný modální detail firmy v 5 variantách; drobná datová nekonzistence (Datum ověření vyplněné i u neschválené firmy).

**Shrnutí**
Modální okno `Detail firmy` zobrazuje základní registrační údaje firmy a její stav (Aktivní / Neaktivní) včetně upozornění na průběh schvalování. Otevírá se z výpisu firem (`Firmy a subjekty – Výpis`). Podle stavu nabízí tlačítka `Zavřít`, `Smazat` nebo `Možnosti` (aktivace/deaktivace/smazání).


**Uživatelský průběh**
1. Uživatel ve výpisu firem klikne na firmu → systém otevře modal `Detail firmy` podle stavu firmy (aktivní / neaktivní / schvaluje se / nebyla schválena).
2. Klik `Zavřít` nebo X → zavření modalu a návrat do výpisu firem.
3. Stav „nebyla schválena“: uživatel může kliknout `Smazat` → přechod do toku [Smazat firmu](smazat-firmu.md); nebo kontaktovat podporu na `overeni@actijobs.com` / `+420 123 456 789`.
4. Stav „schvaluje se“: pouze `Zavřít`; čeká se na schválení (max. 48 h ve všední dny).
5. Stav aktivní/neaktivní: klik `••• Možnosti` → otevře se menu [Možnosti firmy](moznosti-firmy.md) (Aktivovat/Deaktivovat/Smazat).


**Pravidla**
- Stav firmy určuje dostupné akce: neschválená firma → `Smazat`; schvalující se → pouze `Zavřít`; aktivní/neaktivní → `Možnosti`.
- Alert `Firma nebyla schválena` obsahuje kontakt na ověření `overeni@actijobs.com` a `+420 123 456 789`.
- Alert `Firma byla odeslána ke schválení` obsahuje lhůtu „ve všední dny, max. 48h“.
- Aktivní firma má zelený/teal badge `Aktivní`, neaktivní růžový badge `Neaktivní`.
- Detail je pouze read-only přehled; editace údajů není na obrazovce dostupná.


**Rozpory**
- U „Firmy nebyla schválena“ i „Firma se schvaluje“ je vyplněné `Datum ověření 13.02.2022`, což nedává smysl (firma ještě neověřena) — pravděpodobně mock data.
- Všechny varianty ukazují stejné datum ověření i pro aktivní stav; není popsáno, kdy se datum ověření nastavuje.
- Není popsáno, kdy přesně nastane stav „Neaktivní bez alertu“ (obr. 4) vs „Neaktivní – nebyla schválena“ vs „Neaktivní – schvaluje se“ (patrně deaktivovaná dříve aktivní firma).
- Text popisuje „Detail firmy“ jako modal s akcí Možnosti; na obr. 1 chybí tlačítko Možnosti (jen Zavřít).
- Není vysvětleno, proč je u neschválené firmy dostupné Smazat, ale u rozepsané schvalované jen Zavřít.


## Možnosti firmy (`business/muj-ucet-sUe/moznosti-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-firmy · důvěryhodnost: vysoká — text i 2 screenshoty přesně odpovídají; modal má však v hlavičce jen „Možnosti“, ne „Možnosti firmy“.

**Shrnutí**
Malé modální menu `Možnosti` otevírané v Detailu firmy tlačítkem `••• Možnosti`. Nabídka akcí se řídí stavem firmy: neaktivní firma nabízí `Smazat` a `Aktivovat`; aktivní firma `Smazat` a `Deaktivovat`.


**Uživatelský průběh**
1. V `Detailu firmy` uživatel klikne na `••• Možnosti` → otevře se menu `Možnosti` s akcemi podle stavu firmy.
2. Neaktivní firma: klik `Aktivovat` → přechod do toku [Aktivovat firmu](aktivovat-firmu.md); klik `Smazat` → přechod do toku [Smazat firmu](smazat-firmu.md).
3. Aktivní firma: klik `Deaktivovat` → přechod do toku [Deaktivovat firmu](deaktivovat-firmu.md); klik `Smazat` → přechod do toku [Smazat firmu](smazat-firmu.md).
4. Zavření: klik X nebo mimo modal → zavření menu bez akce.


**Pravidla**
- Nabídka akcí závisí na stavu firmy: aktivní vs neaktivní.
- `Smazat` je dostupné v obou stavech; `Aktivovat` jen u neaktivní; `Deaktivovat` jen u aktivní.
- Vlastní pravidla (blokace při přiřazení k inzertnímu profilu, potvrzení) jsou popsána na cílových stránkách aktivace/deaktivace/smazání.


**Rozpory**
- Stránka se jmenuje „Možnosti firmy“, ale modal má v hlavičce jen „Možnosti“.
- Není vidět, zda se modal otevírá jako samostatný dialog nad detailem firmy, nebo nahrazuje obsah detailu (patrně overlay).
- Není doložen stav, kdy je `Smazat` nebo `Aktivovat` nedostupné (blokace se řeší až v potvrzovacím dialogu).


## Aktivovat firmu (`business/muj-ucet-sUe/aktivovat-firmu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/aktivovat-firmu · důvěryhodnost: vysoká — text i 2 screenshoty popisují shodný potvrzovací dialog a výsledek; drobný rozdíl v tečce za hláškou (text ano, screenshot ne).

**Shrnutí**
Potvrzovací a výsledkový dialog pro aktivaci neaktivní firmy z menu `Možnosti` v Detailu firmy. Uživatel potvrdí aktivaci firmy `Google Czech Republic s.r.o.`, systém firmu aktivuje a zobrazí hlášení o úspěchu.


**Uživatelský průběh**
1. Uživatel v Detailu neaktivní firmy otevře `••• Možnosti` → klik `Aktivovat` → systém zobrazí potvrzovací dialog „Aktivovat firmu“.
2. Klik `Aktivovat` → systém firmu aktivuje a zobrazí výsledek `Tato firma byla úspěšně aktivována` + název firmy + `Ok`.
3. Klik `Ok` → zavření dialogu, firma je aktivní (stav Aktivní v Detailu i Výpisu).
4. Větev `Zpět` nebo X → zavření bez aktivace, návrat do Detailu firmy.


**Pravidla**
- Aktivovat lze pouze neaktivní firmu (položka `Aktivovat` se zobrazuje jen u neaktivní firmy v menu Možnosti).
- Aktivace vyžaduje potvrzení dialogem.
- Po aktivaci se stav změní na `Aktivní` (zelený/teal badge).
- Žádné další podmínky (např. blokace) nejsou na stránce uvedeny.


**Rozpory**
- Text uvádí hlášku s tečkou „Tato firma byla úspěšně aktivována.“, screenshot bez tečky.
- Není popsáno, zda je aktivace vázána na nějaké podmínky (např. ověření firmy, členství) — na rozdíl od deaktivace/smazání zde žádná blokace zmíněna není.
- Verze screenshotů (`-v3`, `-v4`) naznačuje opakované úpravy mocku.


## Deaktivovat firmu (`business/muj-ucet-sUe/deaktivovat-firmu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/deaktivovat-firmu · důvěryhodnost: vysoká — text i 3 screenshoty popisují potvrzení, blokaci i výsledek; drobný překlep v textu „přiřazená“ vs screenshot (pravděpodobně „přiřazená“).

**Shrnutí**
Deaktivace aktivní firmy z menu `Možnosti` v Detailu firmy. Uživatel potvrdí deaktivaci; pokud je firma přiřazená k inzertnímu profilu, systém deaktivaci zablokuje s vysvětlením důvodu. Při úspěchu zobrazí hlášení o deaktivaci.


**Uživatelský průběh**
1. Uživatel v Detailu aktivní firmy otevře `••• Možnosti` → klik `Deaktivovat` → systém zobrazí potvrzovací dialog „Deaktivovat firmu“.
2. Klik `Deaktivovat` → systém zkontroluje vazbu na inzertní profil:
   - **Blokace:** firma je přiřazená k inzertnímu profilu → zobrazí se dialog „Tuto firmu není momentálně možné deaktivovat“ s důvodem `Firma je přiřazená k inzertnímu profilu` a tlačítkem `Ok`; firma zůstává aktivní.
   - **Úspěch:** zobrazí se `Tato firma byla úspěšně deaktivována` + název firmy + `Ok`; stav firmy se změní na `Neaktivní`.
3. Klik `Ok` → zavření dialogu, návrat do Detailu firmy (Neaktivní) / výpisu.
4. Větev `Zpět` nebo X v potvrzení → zavření bez deaktivace.


**Pravidla**
- Deaktivovat lze pouze aktivní firmu (položka `Deaktivovat` jen u aktivní firmy).
- **Blokace:** firmu nelze deaktivovat, je-li přiřazená k inzertnímu profilu; důvod se zobrazí v dialogu.
- Deaktivace vyžaduje potvrzení dialogem; po úspěchu se stav změní na `Neaktivní`.


**Rozpory**
- Text uvádí „Firma je přiřazená k inzertnímu profilu“ (s překlepem); screenshot v contact sheetu odpovídá textu (drobné písmo, nelze 100% rozlišit „přiřazená“ vs „přiřazená“).
- Text uvádí hlášku s tečkou „Tato firma byla úspěšně deaktivována.“, screenshot bez tečky.
- Není popsáno, zda lze deaktivovat firmu, která je `Fakturační subjekt` (hlavní firma účtu) — pravděpodobně by mohla být vázána na inzertní profil, ale není doloženo.
- Není vysvětleno, co se stane s nabídkami firmy po deaktivaci (na rozdíl od uživatele).


## Smazat firmu (`business/muj-ucet-sUe/smazat-firmu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/smazat-firmu · důvěryhodnost: vysoká — text i 4 screenshoty popisují potvrzení, blokaci, zaškrtnuté potvrzení i výsledek; drobná neshoda v textu důvodu („přiřazená“).

**Shrnutí**
Smazání firmy z účtu inzerenta z menu `Možnosti` v Detailu firmy. Uživatel musí potvrdit zaškrtnutím „Potvrzuji, že chci smazat firmu“; tlačítko `Smazat` je do zaškrtnutí neaktivní. Pokud je firma přiřazená k inzertnímu profilu, je smazání zablokováno s uvedením důvodu. Po úspěchu se zobrazí hlášení o smazání firmy z účtu.


**Uživatelský průběh**
1. Uživatel otevře `••• Možnosti` firmy → klik `Smazat` (nebo v Detailu neschválené firmy klik `Smazat`) → systém zobrazí dialog `Smazat firmu` s nezaškrtnutým potvrzením a neaktivním tlačítkem `Smazat`.
2. Uživatel zaškrtne `Potvrzuji, že chci smazat firmu` → tlačítko `Smazat` se aktivuje.
3. Klik `Smazat` → systém zkontroluje vazbu na inzertní profil:
   - **Blokace:** firma je přiřazená k inzertnímu profilu → dialog „Tuto firmu není momentálně možné smazat“ s důvodem `Firma je přiřazená k inzertnímu profilu` + `Ok`; firma zůstává.
   - **Úspěch:** dialog `Tato firma byla úspěšně smazána z účtu` + název firmy + `Ok`; firma zmizí z výpisu firem.
4. Klik `Ok` → zavření dialogu, návrat na výpis firem.
5. Větev `Zpět` nebo X → zavření bez smazání.
6. Bez zaškrtnutí checkboxu zůstává `Smazat` neaktivní (nelze pokračovat).


**Pravidla**
- Tlačítko `Smazat` je neaktivní, dokud uživatel nezaškrtne `Potvrzuji, že chci smazat firmu`.
- **Blokace:** firmu nelze smazat, je-li přiřazená k inzertnímu profilu; důvod se zobrazí.
- Smazání je nevratné (z kontextu potvrzení; odstranění firmy z účtu inzerenta).
- Po úspěchu se firma odstraní z účtu (z výpisu firem).


**Rozpory**
- Text uvádí důvod „Firma je přiřazená k inzertnímu profilu“ (překlep); screenshot odpovídá (drobný text).
- Text uvádí výsledek s tečkou „Tato firma byla úspěšně smazána z účtu.“, screenshot bez tečky.
- Není popsáno, zda se smazáním firmy se mažou i její nabídky/historie, nebo jen odpojí od účtu.
- Není doloženo, zda je blokace „přiřazená k inzertnímu profilu“ stejná i pro neschválenou firmu (v Detailu neschválené firmy je tlačítko Smazat dostupné).
- Není vysvětleno, zda může uživatel smazat hlavní `Fakturační subjekt` účtu.


## Detail (`business/muj-ucet-sUe/detail-TBt`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-TBt · důvěryhodnost: střední — 6 screenshotů věrně ukazuje stránku `Fakturační údaje` a její stavy ověření, ale text stránky je stručnější a v detailech se rozchází (překlep „Nevyvěřeno“, „oranžové upozornění“ vs jen žlutý badge, popis tlačítek Ověřit/Vložit ověřovací kód).

**Shrnutí**
Přehled fakturačních údajů subjektu, který zaštiťuje přihlášený účet (stránka `ActiJobs · Účet společnosti · Fakturační údaje`). Zobrazuje údaje firmy načtené z rejstříku, datum aktualizace, stav ověření identity (Neověřeno / Nepodařilo se ověřit / Ověřeno bankovním účtem / Ověřeno datovou schránkou) a barevně odlišuje ručně upravená data a data čekající na schválení. Stav ověření určuje, zda je účet považován za ověřený.


**Uživatelský průběh**
1. Uživatel otevře `ActiJobs → Účet společnosti → Fakturační údaje` → vidí údaje firmy a `Stav ověření`.
2. Stav `Neověřeno`: uživatel může kliknout `Upravit` → ruční úprava fakturačních údajů (stránka Úprava fakturačních údajů).
3. Stav `Nepodařilo se ověřit`: uživatel klikne `Ověřit` → otevře se modal ověření identity (stránka Nepodařilo se ověřit); po odeslání kódu se tlačítka na stránce změní na `Vložit ověřovací kód`; po úspěšném ověření kódem se stav změní na `Ověřeno datovou schránkou` a přibude `Datum ověření`.
4. Úspěšné ověření bankovním účtem → stav `Ověřeno bankovním účtem` (bez zásahu uživatele na této stránce).
5. Ruční úprava fakturačních údajů → změněné hodnoty se zobrazí fialově (`Manuálně upravená data`), hodnoty čekající na schválení oranžově (`Čeká na schválení`); originál z rejstříku zůstává zobrazen černě.
6. Klik `Upravit` → otevře se [Úprava fakturačních údajů](uprava-fakturacnich-udaju.md).


**Pravidla**
- Stav ověření určuje, zda je účet považován za ověřený.
- Tři možné výsledky ověření: `Ověřeno bankovním účtem`, `Ověřeno datovou schránkou`, případně `Nepodařilo se ověřit`; výchozí `Neověřeno`.
- `Datum ověření` se zobrazí pouze u ověřených stavů.
- Ručně upravené údaje se ukládají do **změnové vrstvy** a **nepřepisují originál z rejstříku** (originál i upravená hodnota se zobrazují obě, barevně odlišené).
- Hodnoty čekající na schválení (např. změna DIČ) jsou oranžové; změny DIČ procházejí interní kontrolou až 48 h (viz Úprava fakturačních údajů).
- Při stavu `Nepodařilo se ověřit` je v hlavičce chip `Členství je pozastaveno` (oranžový).
- Po kliknutí na `Ověřit` se tlačítko změní na `Vložit ověřovací kód` (obr. 3/4).


**Rozpory**
- Text nadpisu uvádí „Nevyvěřeno“ (překlep); screenshot má `Neověřeno`.
- Text: „údaje firmy a oranžové upozornění na neověřený stav“ — screenshot 1 žádné upozornění/alert nemá, pouze žlutý badge `Neověřeno`.
- Text popisuje stav „Nepodařilo se ověřit“ jako „účet čeká na ruční ověření“, ale screenshoty i stránka Nepodařilo se ověřit ukazují samoobslužné ověření kódem z datové schránky (tlačítka Ověřit → Vložit ověřovací kód).
- Na screenshotu 2–4 je v hlavičce navíc `Členství je pozastaveno`, což text této stránky vůbec nezmiňuje.
- Screenshot 5 je starší (zachycuje browser chrome a URL `http://www.actijobs.cz`) vs čisté screenshoty 1–4, 6; obsahově ale odpovídá.
- Chybí stav „Ověřeno bankovním účtem s upravenými daty“ popsaný v textu — screenshot 5 ho zobrazuje, ale badge je stále jen `Ověřeno bankovním účtem` + barevná pole (žádný zvláštní stavový štítek).
- Není popsáno, jak se ověření bankovním účtem spouští (automaticky? uživatelem?) — na stránce není žádné tlačítko pro bankovní ověření.
- Text zmiňuje „změnová vrstva“ jen v poznámce pro vývoj; nejsou popsány důsledky pro fakturaci.


## Úprava fakturačních údajů (`business/muj-ucet-sUe/uprava-fakturacnich-udaju`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/uprava-fakturacnich-udaju · důvěryhodnost: střední — 6 screenshotů je čitelných a pokrývá celý 4krokový tok; text se ale rozchází v názvech polí („Název subjektu, Adresa, Typ poplatníka DPH, Stát“ vs skutečné labely ve formuláři) a v tlačítkách („Zpět“ vs „Zrušit“).

**Shrnutí**
Ruční úprava fakturačních údajů firmy (stránka ji popisuje jako krajní řešení, kdy se včas neaktualizovaly údaje z rejstříku). Modal `Úprava fakturačních údajů` má 4 kroky: varovné upozornění → formulář → potvrzení s rekapitulací → hlášení o uložení. Změna se ukládá do změnové vrstvy a vzniká tiket `Schválení fakturačních údajů`.


**Uživatelský průběh**
1. Uživatel na stránce `Fakturační údaje` klikne `Upravit` → otevře se modal `Úprava fakturačních údajů` s varovným upozorněním (Krok 1).
2. Klik `Přesto upravit` → formulář fakturačních údajů předvyplněný z rejstříku (Krok 2); klik `Zrušit`/X → zavření.
3. Uživatel upraví pole (Název společnosti, DIČ / Nejsme plátci DPH, Země sídla, Ulice, Město, PSČ; u Města lze přidat variantu a odebrat křížkem) → klik `Pokračovat` → potvrzovací dialog s rekapitulací (Krok 3).
4. Pokud se mění DIČ → pod rekapitulací se zobrazí oranžové varování o interní kontrole až 48 h.
5. Klik `Uložit` → systém uloží změnu do změnové vrstvy a vytvoří tiket `Schválení fakturačních údajů` → hlášení `Fakturační údaje této firmy byly úspěšně upraveny` + `Ok` (Krok 4).
6. Klik `Ok` → modal se zavře; na stránce Fakturační údaje se změněné hodnoty zobrazí barevně (fialová = manuálně upraveno, oranžová = čeká na schválení).
7. Větev `Zrušit` v potvrzení → návrat na formulář (nebo zavření); X → zavření bez uložení.
8. Validace: povinná pole označená `*` (Země sídla, Ulice a číslo popisné/orientační, Město, PSČ); chybový stav není na screenshotu.


**Pravidla**
- Ruční úprava je určena jen pro výjimečné situace (data se jinak plní automaticky z veřejných rejstříků); uživatel je na to upozorněn před vstupem do formuláře.
- Změna se ukládá do **změnové vrstvy** a **nepřepisuje originál z rejstříku**; vzniká tiket **Schválení fakturačních údajů**.
- Změny týkající se **DIČ** procházejí interní kontrolou, která může trvat až 48 hodin (oranžové varování v potvrzení).
- Manuálně upravené hodnoty se zobrazují fialově; hodnoty čekající na schválení oranžově (viditelné na stránce Fakturační údaje).
- Povinná pole označená `*`: Země sídla, Ulice a číslo popisné/orientační, Město, PSČ.
- Před uložením je vždy potvrzení „Opravdu si přejete upravit tyto údaje ?“.
- Po uložení hlášení `Fakturační údaje této firmy byly úspěšně upraveny`.


**Rozpory**
- Text 2. kroku: „pole Název subjektu, Adresa, IČO, DIČ, Typ poplatníka DPH, Stát... tlačítka Zpět / Pokračovat“ vs screenshot: `Název společnosti`, `IČO`, `DIČ` (+ checkbox `Nejsme plátci DPH`), `Země sídla *`, `Ulice a číslo popisné/orientační *`, `Město *`, `PSČ *`, tlačítka `Zrušit / Pokračovat`. Žádné pole „Typ poplatníka DPH“ ani „Stát“ v tomto znění; „Adresa“ je rozdělena na Ulice/Město/PSČ.
- Text uvádí tlačítko „Zpět“ ve formuláři, screenshot má „Zrušit“.
- Text varování říká „Aktualizovali jste naposledy …“, screenshot `Aktualizováno z rejstříku 04.11.2023 - 15:35`.
- Varování o DIČ (interní kontrola až 48 h) je na screenshotu 5, ale text stránky ho vůbec nezmiňuje.
- Varianta s přidáním města `Praha 6 - Dejvice` a křížkem × není v textu popsána (pravděpodobně našeptávač/validace města proti rejstříku).
- Není popsáno, zda lze měnit i IČO (na screenshotu bez ikony tužky) a kdo schvaluje tiket `Schválení fakturačních údajů`.
- Není popsán chybový stav validace povinných polí.


## Nepodařilo se ověřit (`business/muj-ucet-sUe/nepodarilo-se-overit`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nepodarilo-se-overit · důvěryhodnost: střední — 7 screenshotů pokrývá modal i úspěch/chybu, ale text popisuje „vyplněný kód“ (na screenshotu chybí) a obr. 4 je stránka místo okna s kódem; chybí důkaz omezování počtu pokusů.

**Shrnutí**
Proces ověření identity firmy v případě, že se ji nepodařilo ověřit automaticky (účet je ve stavu `Nepodařilo se ověřit` na stránce Fakturační údaje). Uživatel klikne `Ověřit`, přečte si informační modal, nechá si poslat ověřovací kód do datové schránky firmy a kód vloží. Při správném kódu se účet ověří (stav se změní), při chybném se zobrazí chyba a lze zadat kód znovu.


**Uživatelský průběh**
1. Uživatel je na stránce Fakturační údaje ve stavu `Nepodařilo se ověřit` (červený baner + badge, chip `Členství je pozastaveno`) → klikne `Ověřit` → otevře se modal `Ověření identity společnosti` s informacemi (obr. 2).
2. Klik `Odeslat kód` → systém odešle ověřovací kód do datové schránky firmy a zobrazí pole `Ověřovací kód` (modal s podtitulem `Vložení ověřovacího kódu`); na stránce se tlačítka změní na `Vložit ověřovací kód` (obr. 4).
3. Uživatel vloží kód a klikne `Potvrdit`:
   - **Správný kód** → modal `Ověření společnosti identity proběhlo úspěšně` + `Ok`; po `Ok` se stav účtu změní (na `Ověřeno datovou schránkou`, viz Detail) a účet je ověřený.
   - **Neplatný kód** → modal `Ověřovací kód není správný` + `Zadat znovu`; klik `Zadat znovu` → návrat k zadání kódu (kód lze zadat znovu).
4. Větev `Nepřišel Vám kód ? Klikněte zde` → opětovné odeslání kódu (pravděpodobně; přesné chování není na screenshotu).
5. Větev `Zavřít` / X v informačním modalu → zavření bez odeslání kódu, návrat na stránku ve stavu `Nepodařilo se ověřit`.
6. Limit pokusů: počet pokusů o zadání kódu musí být omezený; po vyčerpání se proces uzavře a je potřeba kontaktovat podporu (text poznámky pro vývoj; chybový stav není na screenshotu).


**Pravidla**
- Ověřovací kód se posílá do **datové schránky registrované firmy**.
- Při správném kódu se účet ověří a stav se změní (na `Ověřeno datovou schránkou`).
- Při neplatném kódu se zobrazí „Ověřovací kód není správný“ a kód lze zadat znovu (`Zadat znovu`).
- Počet pokusů o zadání kódu musí být omezený; po vyčerpání se proces uzavře a uživatel musí kontaktovat podporu (bez kvantifikace limitu na stránce).
- Ověření identity je podmínkou pro spuštění členství a všech funkcí portálu ActiJobs Business (text modalu); ve stavu `Nepodařilo se ověřit` je členství pozastaveno (chip).
- Tlačítko `Ověřit` se po odeslání kódu mění na `Vložit ověřovací kód`.


**Rozpory**
- Text 2. kroku: „Výsledek: pole pro vložení kódu… Co je vidět: stejné okno s vyplněným kódem.“ Obr. 3 ukazuje **prázdné** pole, obr. 4 je stránka s tlačítkem `Vložit ověřovací kód`, ne okno s vyplněným kódem — chybí důkaz stavu s vyplněným kódem.
- Text u Kroku 2 říká „Akce: klik na Odeslat kód → pole pro vložení kódu“; není jasné, zda jde o stejný modal přepnutý na krok 2 (screenshot 3 má podtitulek `Vložení ověřovacího kódu`), nebo nové okno.
- Text o omezení pokusů je jen v poznámce pro vývoj; chybí číslo limitu, hláška po vyčerpání i UI stav.
- Není doloženo chování odkazu `Klikněte zde` (opětovné odeslání kódu? nový kód? cooldown?).
- Není popsáno, zda lze ověření dokončit i jinak (bankovním účtem) z tohoto stavu — tlačítko `Ověřit` vede na kód z datové schránky.
- Text hlášky úspěchu má neobvyklý slovosled „Ověření společnosti identity proběhlo úspěšně“ — přesně dle screenshotu.


## Nastavení účtu (`business/muj-ucet-sUe/nastaveni-uctu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-uctu · důvěryhodnost: nízká – stránka je jen rozcestník s odstavcem zadání, bez screenshotu (0 obrázků) a dvě položky jsou výslovně „čeká na podklad“.

**Shrnutí**
Rozcestník nastavení přihlášeného firemního účtu (vázaného na e-mail). Obsahuje změnu hesla, změnu e-mailu, správu notifikačních e-mailů, správu zařízení a zrušení účtu. Existuje proto, aby uživatel z jedné stránky „Můj účet“ dosáhl na všechny account-level akce.


**Uživatelský průběh**
1. Přihlášený uživatel otevře Můj účet → Nastavení účtu → zobrazí se seznam funkcí účtu.
2. Klik „Správa e-mailů (notifikace)“ → otevře se obrazovka přepínačů notifikačních e-mailů.
3. Klik „Správa zařízení“ → otevře se seznam přihlášených zařízení.
4. Klik „Zrušení účtu“ → otevře se několikařázové potvrzení zrušení účtu.
5. Položky „Změna hesla“ a „Změna e-mailu“ → v zadání zatím bez podkladu (chování neurčeno).
6. Větev podúčet: pokus o změnu e-mailu není povolen; e-mail mění admin v správě uživatelských účtů.


**Pravidla**
- Nastavení patří ke konkrétnímu účtu (e-mailu), ne k firmě jako celku.
- Podúčet nesmí měnit e-mail; změna e-mailu patří adminovi (správa uživatelských účtů).
- Změna hesla a změna e-mailu jsou zatím „čeká na podklad“ (nedefinované UI i validace).


**Rozpory**
- Rozpor v odkazech: tato stránka má URL `.../page/nastaveni-uctu`, ale stránky Sprava e-mailů i Sprava zařízení odkazují „Nastavení účtu“ na `.../page/rozcestnik`. Jde nejspíš o dvě různé/duplicitní stránky nebo přesunutý slug – v BookStacku je potřeba ověřit, která je kanonická.
- „Změna hesla“ a „Změna e-mailu“ nemají žádné zadání (čeká na podklad) – chybí UI, validace, chybové stavy.
- Není popsáno, kdo je „admin“ (admin účtu vs. admin portálu) a kde přesně je „správa uživatelských účtů“.
- Není popsáno, které položky vidí podúčet (jen zákaz změny e-mailu je explicitní).


## Správa zasílaných e-mailů (`business/muj-ucet-sUe/sprava-zasilanych-e-mailu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zasilanych-e-mailu · důvěryhodnost: střední – text i dva nové screenshoty (2026-12) jsou konzistentní v obsahu; rozcházejí se v drobnostech („ve všech dnech“ vs. screenshot, dvě různé hlavičky/patičky).

**Shrnutí**
Obrazovka nastavení, které e-maily má firemní účet dostávat. Přístupná z Můj účet → Nastavení účtu → Správa zasílaných e-mailů. Existuje ve dvou režimech: přihlášený uživatel (v Business shellu) a nepřihlášený/odhlášený odběr (samostatná veřejná stránka s tlačítkem „Přejít na hlavní stránku“).


**Uživatelský průběh**
1. Přihlášený uživatel: Můj účet → Nastavení účtu → klik „Správa e-mailů (notifikace)“ → otevře se obrazovka s třemi kartami.
2. Uživatel přepne přepínač u položky („Slevové kódy a akce“, „Nové funkce a produkty“, „Oznámení o nových odpovědích uchazečů“) → systém uloží volbu odběru (reakce/ukládání není na screenshotu vidět).
3. Systémové emaily: uživatel nemá přepínač → nelze je vypnout.
4. Nepřihlášený / odhlášený: klik na „Zrušit odběr emailů“ v e-mailu → otevře se veřejná varianta se stejným nastavením a e-mailem `jasoe.danecek@seznam.cz` → uživatel může přepnout odběry → klik „Přejít na hlavní stránku“ → návrat na hlavní stránku portálu.
5. Větev „přihlášen jako jiný uživatel“: text říká, že se zobrazí stejné nastavení pro toho druhého uživatele (bez dalšího popisu, jak se k němu dostane).


**Pravidla**
- Systémové e-maily (registrace, změna hesla, ukončení zakoupených služeb) jsou povinné a nelze je zakázat.
- Informační e-maily = marketingové (slevové kódy a akce, nové funkce a produkty), lze vypnout.
- Funkční e-maily = „Oznámení o nových odpovědích uchazečů“ (notifikace odpovědí na inzeráty), lze vypnout.
- Nastavení se týká účtu (e-mailu) – ve veřejném režimu je e-mail zobrazen pod nadpisem.
- Není popsáno, zda má skupinový přepínač vztah k podpoložkám (master switch) a jaký je rozdíl mezi jeho stavem a stavem podpoložek.


**Rozpory**
- Název: stránka i nadpis tvrdí „Správa zasílaných e-mailů“, screenshot breadcrumb i veřejný nadpis mají „zasíláných emailů“ (krátké í) – sjednotit.
- Skupinový přepínač u „Informační emaily“ je na obou screenech vizuálně vypnutý (bílý obrys), ale podpoložky jsou zapnuté (teal). Není vysvětleno chování master toggle (tri-state? nezávislý? jen dekorativní?).
- Text říká, že veřejná varianta je pro „uživatele, který není přihlášen nebo je přihlášen jako jiný uživatel“ – není popsáno, jak se pozná/ověří vlastník odkazu (token v URL?) a zda lze nastavení měnit bez přihlášení.
- Chybí popis ukládání (auto-save po přepnutí? žádné tlačítko Uložit na screenshotu) a chybových stavů.
- V obrázku 1 je „Copyright © 2015 ActiUnit s.r.o.“, v obrázku 2 „©2023 ActiJobs.com“ – různé patičky (starší vs. novější screenshot).


## Správa zařízení (`business/muj-ucet-sUe/sprava-zarizeni`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/sprava-zarizeni · důvěryhodnost: vysoká – text přesně odpovídá pěti screenshotům (2026-12), drobný rozdíl je jen v citaci hlášky „s tohoto“ vs. „z tohoto zařízení“.

**Shrnutí**
Seznam zařízení/prohlížečů, na kterých je firemní účet přihlášen, s možností odhlásit jedno konkrétní zařízení nebo všechna zařízení najednou. Otevírá se v Můj účet → Nastavení účtu → Správa zařízení. Slouží k bezpečnostní správě aktivních sessions účtu.


**Uživatelský průběh**
1. Můj účet → Nastavení účtu → klik „Správa zařízení“ → seznam zařízení; aktuální zařízení má štítek „Toto zařízení“.
2. Klik na power tlačítko u konkrétního zařízení → modální okno „Odhlášení ze zařízení“ s textem „Opravdu si přejete odhlásit se z tohoto zařízení ?“ a názvem zařízení.
   - „Zrušit“ → modal se zavře, nic se nezmění.
   - „Odhlásit“ → systém odhlásí toto zařízení → potvrzovací okno „Byl jste odhlášen s tohoto zařízení“ + název zařízení → „Ok“ → zavřít.
3. Klik na „Odhlásit všechny“ → modální okno „Odhlášení ze všech zařízení“ s textem „Opravdu si přejete odhlásit se ze všech zařízení ?“.
   - „Zrušit“ → návrat bez akce.
   - „Odhlásit“ → systém odhlásí všechna zařízení → potvrzovací okno „Byl jste odhlášen ze všech vašich zařízení“ → „Ok“.
4. Zavření modalu křížkem X → návrat na seznam/předchozí stav.


**Pravidla**
- Aktuální zařízení je rozpoznáno a označeno štítkem „Toto zařízení“; v řádku nemá tlačítko odhlášení.
- Odhlášení jednoho zařízení odhlásí session daného zařízení (název zařízení se v potvrzení i výsledku zobrazuje).
- Odhlášení všech odhlásí všechna zařízení uživatele.
- Každá destruktivní akce (odhlášení) vyžaduje potvrzení „Opravdu si přejete…“ s volbou Zrušit/Odhlásit a následně potvrzovací hlášku.
- Není popsáno, zda lze odhlásit i „Toto zařízení“ přes „Odhlásit všechny“ (screenshot tlačítko obsahuje i aktuální zařízení v seznamu).


**Rozpory**
- Text: „Byl jste odhlášen **z** tohoto zařízení.“ vs. screenshot: „Byl jste odhlášen **s** tohoto zařízení“ (gramatická chyba v UI).
- Není popsáno, odkud se berou data o zařízení (User-Agent parsing OS/prohlížeč/verze) a lokalita (IP geolokace) a jak často se aktualizují.
- Není popsáno, zda „Odhlásit všechny“ odhlásí i aktuální zařízení (tedy odhlásí uživatele i z právě používaného prohlížeče) a co se stane uživateli po odhlášení aktuálního zařízení.
- Chybí popis limitů (max. počet zobrazených zařízení, stránkování) a řazení seznamu.


## Zrušení účtu (`business/muj-ucet-sUe/zruseni-uctu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/zruseni-uctu · důvěryhodnost: nízká – stránka obsahuje jen koncept bez screenshotů (0 obrázků) a výslovně „Stav: čeká na podklad“.

**Shrnutí**
Záměr funkce zrušení firemního účtu: několikařázové potvrzení (přirovnané k mazání repozitáře na GitHubu) a místo okamžitého smazání „uspaný“ účet, který se do 30 dnů dá obnovit přihlášením admina účtu. Obrazovka/funkce zatím není v zadání dotažená.


**Uživatelský průběh**
1. Přihlášený uživatel otevře Můj účet → Nastavení účtu → „Zrušení účtu“ → spustí se několikařázové potvrzení (počet kroků a jejich obsah neuveden).
2. Uživatel potvrdí všechny kroky → účet se „usne“ (navenek vypadá jako smazaný; data zůstávají).
3. Varianta do 30 dnů: admin účtu se přihlásí → systém účet obnoví → zobrazí hlášku „účet je smazaný“ s dotazem, zda ho chce obnovit → volba obnovit / neobnovit (reakce na „ne“ není popsána).
4. Varianta po 30 dnech: text neřeší (pravděpodobně definitivní smazání – nedoloženo).


**Pravidla**
- Zrušení účtu = několikařázové potvrzení (prevence omylu, stejný princip jako mazání repozitáře na GitHubu).
- Po zrušení se účet nesmaže, pouze uspí; navenek se tváří jako smazaný.
- Obnovovací okno 30 dní; obnovu iniciuje přihlášení admina účtu.
- Po přihlášení do 30 dnů systém nejdřív zobrazí informaci, že účet je smazaný, a nabídne obnovení.
- Nejasné: co se stane s navázanými daty (firmy, inzeráty, odpovědi, předplatné), zda se během 30 dnů dá přihlásit i bez obnovy, zda je obnova jen pro admina nebo pro každého uživatele účtu.


**Rozpory**
- „Stav: čeká na podklad“ – celá stránka je jen slovní koncept; chybí obrazovky, kroky několikařázového potvrzení, texty hlášek i tlačítek.
- Není dopsáno, co se stane po uplynutí 30 dnů.
- Není popsáno, co se během uspání stane s daty účtu (zda jsou viditelná pro uchazeče, zda inzeráty zmizí).
- Není popsáno oprávnění: kdo smí účet zrušit (admin vs. každý uživatel vs. podúčet).
- Text „na venek“ je překlep (správně „navenek“).


## Výpis (`business/muj-ucet-sUe/vypis-2Ca`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-2Ca · důvěryhodnost: střední – tři screenshoty pokrývají default, více profilů i modal Možnosti; text a obrázky se rozcházejí v délce schvalování (24/48 h), ve „všech dnech“ vs. „všedních dnech“ a v textu u „Název „…“ nebyl schválen“.

**Shrnutí**
Výpis inzertních profilů firemního účtu (sekce „Inzertní profily“ v Účtu společnosti). Profily jsou zobrazené jako karty s názvem, firmou, počtem zaměstnanců, typem, obory, logem, stavovým štítkem a tlačítkem „…“; nahoře je výzva „Přidejte si inzertní profil“ s tlačítkem „+ Přidat profil“. Při více profilech karty nesou i stavový pruh schvalovacího procesu.


**Uživatelský průběh**
1. Uživatel otevře Účet společnosti → Inzertní profily → zobrazí se výpis karet profilů.
2. Klik „+ Přidat profil“ → otevře se full modální okno „Nový profil“ (viz stránka Přidat profil).
3. Klik „…“ na kartě profilu → modální okno „Možnosti“ s položkami Upravit / Aktivovat (nebo Deaktivovat u aktivního) / Smazat.
4. Klik „Upravit“ → otevře se detail profilu (viz stránka Detail). Text uvádí jen Upravit; chování Aktivovat/Deaktivovat/Smazat odkazuje na stránku Nastavení profilu.
5. Stav profilu Aktivní → v Možnostech je místo „Aktivovat“ položka „Deaktivovat“ (text; screenshot 3 ukazuje Aktivovat pro neaktivní KFC).
6. Klik „více zde ›“ v horním pásu → odkaz na vysvětlení/více informací (cíl není v dossieru uveden).
7. Schvalovací pruhy: uživatel vidí průběh schvalování názvu/profilu (odesláno ke schválení / nebylo schváleno); u „nebylo schváleno“ musí provést nápravu (u názvu je v pruhu e-mail a telefon podpory).


**Pravidla**
- Karta vždy zobrazuje: název profilu, firmu, počet zaměstnanců, typ profilu, obory činnosti, logo, stavový štítek a tlačítko se třemi tečkami.
- Stavový štítek rozlišuje Aktivní / Neaktivní.
- Při více profilech se u karty zobrazuje pruh s aktuálním stavem schvalovacího procesu ve čtyřech variantách:
  1. „Nový název … byl odeslán ke schválení“ – název čeká na kontrolu, do jejího skončení ho nelze měnit.
  2. „Název … nebyl schválen“ – název je závadný, inzerent musí provést nápravu.
  3. „Profil byl odeslán ke schválení“ – nově vytvořený profil čeká na schválení.
  4. „Profil nebyl schválen“ – profil nebyl schválen, důvody jsou uvedeny v pruhu.
- Schvalování probíhá podle textu „ve všech dnech“ a trvá maximálně 48 hodin; podle screenshotů „ve všední dny“ a 48h.
- V Možnostech se nabídka mění podle stavu profilu: aktivní → Deaktivovat, neaktivní → Aktivovat.


**Rozpory**
- Text říká „Schvalování probíhá ve **všech** dnech“, screenshoty (056, detail 065/067/069, modal 059/061) ukazují „ve **všední** dny“ – věcný rozpor (víkendy ano/ne).
- Obrázek 2: karta „Burger King“ má v pruhu „Název "Starbucks" nebyl schválen“ a karta „????“ má „Profil nebyl schválen“ – mock data jsou záměrně promíchaná (název v pruhu neodpovídá názvu karty), je potřeba brát jako ilustraci stavů, ne dat.
- Text u varianty „Profil nebyl schválen“ říká „důvody jsou uvedeny v pruhu“, ale screenshot ukazuje v pruhu jen obecný text o nemožnosti ověření názvu + kontakty (stejný text jako u „Název … nebyl schválen“).
- Odkaz „více zde ›“ nemá v dossieru uvedený cíl.
- Není popsáno, kolik profilů může účet mít (limit) a zda lze profily řadit/stránkovat (při 5 kartách ne).
- Modal Možnosti na screenshotu je pro neaktivní profil (Aktivovat), chybí screenshot aktivního profilu s „Deaktivovat“ (text to tvrdí).


## Přidat profil (`business/muj-ucet-sUe/pridat-profil`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/pridat-profil · důvěryhodnost: střední – postup a všechny 4 obrazovky jsou doložené 5 screenshoty, ale v datech screenshotů jsou nekonzistence (24h vs. 48h, „ve všední dny“ vs. „ve všech dnech“, rozpor mezi vyplněným formulářem a rekapitulací i detailem).

**Shrnutí**
Proces vytvoření nového inzertního profilu (profil, který nemá logo). Z výpisu profilů tlačítkem „+ Přidat profil“ se otevře full modální okno „Nový profil“ s formulářem, po „Pokračovat“ potvrzovací modal „Inzertní profil“ s rekapitulací, po „Vytvořit“ success modal a uživatel zůstává na detailu nového profilu ve stavu Neaktivní + odeslán ke schválení.


**Uživatelský průběh**
1. Výpis inzertních profilů → klik „+ Přidat profil“ → otevře se full modální okno „Nový profil“.
2. Uživatel vyplní povinná pole Firma, Název profilu, Typ profilu, Počet zaměstnanců, Obory činnosti; volitelně Odkaz k ověření („+ Přidat další“ přidá další odkaz) a Poznámku k ověření.
   - Validace: tlačítko „Pokračovat“ je aktivní až po vyplnění povinných údajů (text; na screenshotu je teal i v prázdném stavu – viz Rozpory).
3. Klik „Pokračovat“ → modal „Inzertní profil“ s info boxem o ověření a rekapitulací zadaných údajů + otázkou „Opravdu si přejete vytvořit tento inzertní profil ?“.
4. „Zrušit“ → návrat zpět do vyplněného formuláře (text); „Vytvořit“ → profil se založí a odešle ke schválení → success modal „Tento inzertní profil byl úspěšně vytvořen a odeslán ke schválení“ + název.
5. Klik „Ok“ → modal se zavře → uživatel zůstává na detailu profilu (stav Neaktivní, pruh „Profil byl odeslán ke schválení“, bez loga – placeholder s pravidly).
6. Na detailu nelze profil aktivovat ani smazat; dostupné zůstávají Logo a Další údaje (viz stránka Detail / Stavy a pravidla).
7. Zavření full modalu křížkem X → návrat na výpis (předpoklad z UI, text explicitně neuvádí).


**Pravidla**
- Povinná pole: Firma, Název profilu, Typ profilu, Počet zaměstnanců, Obory činnosti. Nepovinná: Odkaz k ověření (lze přidat více), Poznámka k ověření.
- Tlačítko „Pokračovat“ aktivní až po vyplnění povinných údajů (text stránky; screenshot default je ale teal – rozpor).
- Nový profil se po vytvoření neaktivuje rovnou: je ve stavu Neaktivní a odeslaný ke schválení; schvalování ve všech dnech (text) / ve všední dny (screenshot) a max. 48 h (text i detail) / 24 h (modal na screenshotu 059).
- Po vytvoření nelze profil aktivovat ani smazat; měnit nelze Firma ani Název; Logo a Další údaje zůstávají dostupné.
- Logo placeholder pravidla: max. 5 MB, min. 300 × 300 px, formáty jpg, jpeg, png.
- Samotné „logo zatím není nahrané“ – po vytvoření je v detailu dropzóna s „+“.


**Rozpory**
- Doba schválení: stránka i detail (061) říkají max. 48 h, modal na screenshotu 059 říká „maximálně 24h“; text stránky Detail i Stavy a pravidla tvrdí, že 48 h je všude.
- „ve všední dny“ na screenshotu 059/061 vs. text „ve všech dnech“ (a „ve všechny dny“).
- Tlačítko „Pokračovat“ je na screenshotu 057 (prázdný formulář) teal – text tvrdí, že je aktivní až po vyplnění povinných údajů; chybí screenshot disabled stavu.
- Nekonzistentní mock data mezi krokem 2 (058), rekapitulací (059) a detailem (061): odkazy, poznámka, název profilu v Základních údajích, počet zaměstnanců, obory, label Firma vs. Zaměstnavatel.
- Není popsáno: validace formátu URL u Odkazu k ověření, limity délek, chybové hlášky, chování „+ Přidat další“ (max. počet odkazů, odebírání), co dělá info ikona u Název profilu, co je „Více info“ odkaz.
- Není popsán proces ověření „Odkazu k ověření“ a „Poznámky k ověření“ (jen že se odesílají ke schválení spolu s profilem).
- Chybí popis, co se stane při zavření X u potvrzovacího modalu (vrátí se formulář?) a u success modalu.


## Detail (`business/muj-ucet-sUe/detail`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail · důvěryhodnost: střední až vysoká – 16 screenshotů pokrývá téměř všechny stavy a modaly; rozchází se v detailech (24 vs. 48 h na stránce Logo – úprava zablokovaného, text stránky Stavy a pravidla o chybějícím screenshotu, mock data hlavičky vs. Základních údajů).

**Shrnutí**
Detail inzertního profilu – hlavní řídicí obrazovka jednoho profilu. V hlavičce je název profilu, stavový štítek (Aktivní/Neaktivní) a tlačítko s ozubeným kolečkem (modal Nastavení), pod nimi stavové pruhy (schvalování/zablokování), blok loga se „Zobrazením loga“, blok Základních údajů s ikonou tužky a tlačítko Možnosti. Obsah i dostupné akce se řídí stavem profilu (aktivní, neaktivní, bez loga, odeslaný ke schválení, zablokované logo, čekání na nové logo, neschválené odblokování, čekání na nový název, neschválený nový název).


**Uživatelský průběh**
1. Z výpisu profilů (karta → „…“ → Upravit, nebo přímo) se otevře Detail profilu → podle stavu se zobrazí štítek a případný pruh.
2. **Aktivní**: klik na ozubené kolečko → modal Nastavení (Deaktivovat, Smazat); klik na tužku u Základních údajů → modal Úprava základních údajů (Firma, Název profilu, Další údaje); klik na Možnosti → modal Možnosti (Logo, Firma, Název profilu, Další údaje); klik na tužku/koš u loga → úprava/smazání loga.
3. **Neaktivní (již schválený)**: ozubené kolečko → Nastavení (Aktivovat, Smazat); Možnosti dostupné.
4. **Odeslaný ke schválení**: ozubené kolečko → Nastavení, obě položky nedostupné s oranžovými hláškami (Aktivace/Smazání až po schválení profilu) → nelze aktivovat ani smazat; tužka → Úprava základních údajů, Firma a Název uzamčené (hlášky „… až po schválení profil“), editovat jen Další údaje; Možnosti → Firma a Název nedostupné („Možné až po schválení názvu profilu“), Logo a Další údaje dostupné.
5. **Logo zablokováno**: zobrazí se červený pruh s odkazem na důvody a řešení; profil zůstává Aktivní; uživatel klikne na odkaz nebo Možnosti → Logo → Upravit (náprava viz Logo – úprava zablokovaného).
6. **Nové logo čeká na schválení**: oranžový pruh; logo nelze změnit ani smazat do konce schvalování.
7. **Odblokování loga nebylo schváleno**: červený pruh; uživatel musí nahrát další logo přes Logo – úprava zablokovaného.
8. **Nový název čeká na schválení**: oranžový pruh s novým názvem; hlavička už nese nový název, Základní údaje původní; název nelze měnit do konce schválení.
9. **Nový název nebyl schválen**: červený pruh s kontakty (e-mail overeni@actijobs.com, telefon +420 123 456 789); profil zůstává Aktivní s původním názvem v Základních údajích; uživatel kontaktuje podporu (změna názvu viz Název profilu – změna).
10. **Bez loga**: klik na d …


**Pravidla**
- Obsah a dostupné akce se řídí stavem profilu.
- Schvalování (profil, název, logo) probíhá ve všech dnech (text) / ve všední dny (screenshoty) a trvá max. 48 h (text i pruhy na screenshotech 065, 067, 069); modal u zablokovaného loga uvádí 24 h (rozpor – rozhodnuto sjednotit na 48 h).
- Odeslaný ke schválení: nelze aktivovat, smazat, měnit firmu ani název; Logo a Další údaje zůstávají.
- Logo zablokováno: profil není zablokovaný, blokuje se jen logo; lze logo upravit nebo smazat; po nahrání náhrady se odesílá ke schválení (samostatný tiket).
- Nové logo čeká na schválení: logo nelze změnit ani smazat.
- Nový název čeká na schválení: název nelze měnit; hlavička už zobrazuje nový název, Základní údaje původní.
- Neschválený nový název: nepoužije se, profil zůstává aktivní s původním názvem; řeší se přes podporu (overeni@actijobs.com, +420 123 456 789).
- Blokuje se vždy jen logo nebo název, nikdy celý profil.
- Zběžná kontrola loga/názvu je zpětná (profil se po vytvoření normálně zobrazí, kontrola probíhá následně; při závadě e-mail + hláška na portálu).
- Hlášky k rozhodnutí: „po schválení profil“ (chybí „u“), „po schválení názvu profilu“ (má být „po schválení profilu“).


**Rozpory**
- Doba schvalování: stránka Stavy a pravidla i banner na detailu říkají 48 h, ale modal u zablokovaného loga (stránka Logo – úprava zablokovaného, obr. qUTimage) uvádí 24 h (a potvrzení názvu na Přidat profil též 24 h).
- Text „ve všech dnech“ vs. screenshoty „ve všední dny“.
- Breadcrumb u obrázků 12–14 je „… - Inzertní profil“ místo „… - Detail profilu“.
- Obr. 13: text říká, že u čekajícího nového loga nelze logo změnit ani smazat, ale screenshot zobrazuje ikony tužky a koše; není jasné, zda jsou disabled nebo jen vizuálně přítomné.
- „Zobrazení loga“: text mluví o „přepínačích“ V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel, ale na screenshotu jde o stavové značky ✓/✗ s info ikonou; není jasné, zda jsou klikací (a kdo je mění), ani co přesně znamenají (otevřená otázka i v textu).
- Hlavička vs. Základní údaje: v aktivním/neaktivním detailu (062/063) je v hlavičce „KFC“, ale Název profilu „Amrest a.s.“; u neschváleného názvu text tvrdí, že profil používá původní název, ale hlavička ukazuje KFC.
- Chybí screenshot Úpravy základních údajů u neaktivního profilu (v původní dokumentaci omylem screenshot Možností) – uvádí stránka Stavy a pravidla.
- Stránka Stavy a pravidla tvrdí, že chybí obrazový podklad pro „Nový název nebyl schválen“, ale tato stránka Detail už obrázek 16 (business-070) obsahuje – open question je zastaralá.
- Hlášky „po schválení profil“ (bez „u“) a „Možné až po schválení názvu profilu“ (místo „profilu“) – nekonzistence textací.
- Text stránky Detail nepopisuje interakci s kliknutím na tlačítko Možnosti u neaktivního profilu a u stavů se zablokovaným logem (jen že je dostupné).
- Otevřené otázky přímo v textu: dopad přepínačů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; co se stane s nabídkami a odpověďmi při smazání …


## Možnosti (`business/muj-ucet-sUe/moznosti`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti · důvěryhodnost: vysoká – text přesně sedí na dva screenshoty modalů (ae5image, cKYimage), které jsou shodné s obrázky na stránce Detail.

**Shrnutí**
Modální okno „Možnosti“ je rozcestník úprav inzertního profilu (Logo, Firma, Název profilu, Další údaje). Nabídka dostupných položek se řídí stavem profilu – u profilu čekajícího na schválení jsou Firma a Název profilu uzamčené s vysvětlující hláškou. Zároveň slouží jako rozcestník dokumentace procesů.


**Uživatelský průběh**
1. Na detailu profilu klik „··· Možnosti“ → otevře se modal „Možnosti“.
2. Aktivní / běžně neaktivní profil → všechny čtyři položky dostupné.
3. Profil čeká na schválení → Firma a Název profilu nedostupné s hláškou „Možné až po schválení názvu profilu“; dostupné zůstávají Logo a Další údaje.
4. Klik „Logo“ → procesy Logo – přidání / úprava / úprava zablokovaného / smazání.
5. Klik „Firma“ → Firma – změna; klik „Název profilu“ → Název profilu – změna (Dle firmy i Vlastní).
6. Klik „Další údaje“ → Další údaje – úprava (typ profilu, počet zaměstnanců, obory).
7. Zavření křížkem X → návrat na detail.


**Pravidla**
- Nabídka položek se řídí stavem profilu.
- U profilu čekajícího na schválení jsou Firma a Název profilu uzamčené s textací „Možné až po schválení názvu profilu“; Logo a Další údaje zůstávají.
- U aktivního nebo běžně neaktivního profilu jsou dostupné všechny položky.
- Pozn.: hláška mluví o „schválení názvu profilu“, ale uzamčení se týká schválení celého profilu (nekonzistence – sjednotit na „po schválení profilu“).


**Rozpory**
- Text hlášky „Možné až po schválení názvu profilu“ je v rozporu s logikou (blokace kvůli schvalování profilu, ne jen názvu) – sama stránka Detail to označuje jako nekonzistenci.
- Stránka nepopisuje, zda se u zablokovaného loga / čekajícího nového loga / čekajícího nového názvu mění nabídka Možností (detail ukazuje jen běžné a „čeká na schválení profilu“ stavy).
- Není popsáno, co se stane po kliknutí na disabled položku (žádná akce?) a zda jde o tlačítko nebo jen řádek.
- Rozcestník „Procesy“ na stránce obsahuje i „Nastavení profilu – aktivace, deaktivace, smazání“ a „Stavy a pravidla (interní)“, které na screenshotu modalu nejsou – jsou to jen odkazy v dokumentaci, ne položky UI.


## Stavy a pravidla (`business/muj-ucet-sUe/stavy-a-pravidla`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/stavy-a-pravidla · důvěryhodnost: střední – interní souhrn pravidel bez vlastních screenshotů (0 obrázků); část tvrzení je v rozporu s obrázky na stránkách Detail / Logo / Přidat profil a část otevřených otázek je zastaralá.

**Shrnutí**
Interní stránka pro vývoj a testování (není součástí uživatelské dokumentace). Shrnuje stavový automat inzertního profilu (Aktivní, Neaktivní, Odeslán ke schválení, stavy loga a názvu), matici povolených akcí podle stavu, přechody a business pravidla schvalování a blokací.


**Uživatelský průběh**
Přechody podle textu:
1. Vytvoření profilu → Neaktivní + odesláno ke schválení.
2. Schválení profilem adminem → Aktivní (lze aktivovat a deaktivovat).
3. Deaktivace → Neaktivní.
4. Změna firmy → ukončení aktivních nabídek; profil zůstává.
5. Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu.
6. Změna názvu v režimu Vlastní → odesláno ke schválení → do konce procesu nelze název měnit.
7. Nahrání nového loga u zablokovaného loga → odesláno ke schválení → do konce procesu nelze logo měnit ani smazat.


**Pravidla**
- Schvalování probíhá podle textu „ve všech dnech“ a trvá maximálně 48 h u profilu, názvu i loga. *(Screenshoty jinde: „ve všední dny“; modal zablokovaného loga a potvrzení nového profilu: 24 h.)*
- Blokuje se vždy jen logo nebo název, nikdy celý profil.
- Zběžná kontrola loga/názvu je zpětná – profil se po vytvoření normálně zobrazí a kontrola probíhá až následně; teprve při označení za závadné dojde k blokaci (e-mail + hláška na portálu).
- Schválení loga/názvu je samostatný tiket, který vzniká až při nápravě po blokaci.
- Změna firmy nebo typu profilu má vždy za následek ukončení souvisejících nabídek.
- Změna typu profilu: nejdřív ukončení inzerovaných nabídek, teprve potom výběr typu.


**Rozpory**
- **Tabulka vs. Detail u stavu Neaktivní**: tabulka zakazuje Aktivovat, Firma i Název s hláškou „až po schválení profilu“; stránka Detail ale popisuje Neaktivní (již schválený) profil s modalem Nastavení „Aktivovat“ a Možnosti dostupnými. Tabulka tak slučuje „Neaktivní“ s „ještě neschválený/čeká na schválení“, což je v rozporu s rozdělením stavů (Neaktivní × Odeslán ke schválení).
- **Chybějící řádek** „Nový název nebyl schválen“ v tabulce stavů; navíc otevřená otázka „Chybí obrazový podklad pro stav Nový název nebyl schválen“ je zastaralá – stránka Detail už obsahuje obrázek business-070 (Detail – nový název nebyl schválen).
- **48 h vs. 24 h**: stránka tvrdí 48 h u profilu, názvu i loga (a „poslední rozhodnutí má být 48 h všude“), ale screenshoty modalů (Logo – úprava zablokovaného qUTimage, Přidat profil 059) ukazují 24 h.
- **„ve všech dnech“ vs. „ve všední dny“**: stránka tvrdí všechny dny, screenshoty bannerů a modalů ukazují „ve všední dny“.
- **Chybí obrazový podklad pro Úpravu základních údajů u neaktivního profilu** – potvrzeno, na stránce Detail takový screenshot není.
- Otevřené otázky vypsané na stránce: chybí validace formuláře Nový profil (chybové hlášky, formát odkazu, limity délek); není vysvětlený dopad checkboxů V detailu inzerenta / V inzerátu / Jako významný zaměstnavatel; není popsaný proces ověření u „Odkazu k ověření“ a „Poznámky k ověření“; mazání profilu nemá popsané potvrzení ani důsledky (co s nabídkami a odpověďmi); není stanoven limit počtu profilů na účet.
- Pravidlo „e-mail + hláška na portálu“ při blokaci – e-mailová notifikace není na žádném screenshotu doložena.
- „Změna typu profilu → ukončení inzerovaných nabídek → teprve potom výběr typu“ – není doloženo UI (žádný screenshot).
- Text „Schválení profilem adminem“ je překlep (správně …


## Logo – přidání (`business/muj-ucet-sUe/logo-pridani`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-pridani · důvěryhodnost: vysoká – text i 4 screenshoty přesně sedí (kroky, texty tlačítek, validace), drobný rozdíl je jen v popisu minimální velikosti („loga“ vs. „fotografie“ na detailu).

**Shrnutí**
Proces přidání loga k profilu, který logo zatím nemá. Vstupní bod: detail profilu → Možnosti → Logo → Upravit. Ve čtyřech krocích: prázdná dropzóna → náhled s oříznutím (poměr 1:1 / 2:1, přiblížení) → souhrn → potvrzení „Logo bylo úspěšně přidáno“. Na rozdíl od nápravy zablokovaného loga se logo ukládá přímo (bez schvalovacího tiketu).


**Uživatelský průběh**
1. Detail profilu bez loga → „··· Možnosti“ → klik „Logo“ → (proces Logo) → klik „Upravit“ → otevře se modal „Přidání loga“ (prázdná dropzóna, jen Zrušit).
2. Uživatel klikne na dropzónu (výběr souboru) nebo přetáhne soubor (drag & drop) → proběhne validace (jpg/jpeg/png, max. 5 MB, min. 300×300 px) → okno se přepne na „Nahrané logo“ s náhledem a ořezem.
   - Nevalidní soubor → chybový stav (text neuvádí konkrétní hlášku – otevřená otázka).
3. Uživatel zvolí poměr stran 1:1 / 2:1 a posuvníkem upraví přiblížení → náhled se přizpůsobí.
   - „Zpět“ → návrat na předchozí krok (prázdnou dropzónu / výběr souboru).
   - „Pokračovat“ → modal se přepne na „Souhrn“ s otázkou „Opravdu si přejete uložit toto logo?“ a náhledem.
4. V kroku Souhrn: „Zpět“ → zpět na ořez; „Uložit“ → uloží logo → potvrzovací hlášení „Logo bylo úspěšně přidáno“ + „Ok“.
5. Klik „Ok“ → modal se zavře, detail profilu se překreslí s novým logem (placeholder zmizí, objeví se náhled loga s ikonami úpravy/smazání).
6. Klik X nebo „Zrušit“ → zavření bez uložení (v kroku 1).
7. Větev: pokud je logo nahráváno k profilu, který měl logo zablokované, nejde o tento proces – logo se odesílá ke schválení (viz Logo – úprava zablokovaného).


**Pravidla**
- Formát: jpg, jpeg, png.
- Maximální velikost souboru: 5 MB.
- Minimální velikost: 300 × 300 px.
- Tlačítko „Pokračovat“ se objeví až po nahrání souboru.
- Ořez se aplikuje pouze na zobrazení, originál souboru zůstává nedotčený; poměr stran se ukládá spolu s logem, aby se zobrazoval konzistentně.
- Přidání loga k profilu bez (zablokovaného) loga se ukládá rovnou – bez schvalovacího tiketu; jinak platí cesta přes schválení u zablokovaného loga.
- Text poznámky pro vývoj: po zavření se detail překreslí s novým logem.


**Rozpory**
- Minimální velikost: modal „Minimální velikost loga 300x300px“ vs. placeholder na detailu „Minimální velikost fotografie 300x300px“ (terminologie).
- Není popsána chybová hláška/UI při nevalidním souboru (špatný formát, >5 MB, <300×300 px) – jen seznam validací.
- Není popsáno, co se stane při „Zpět“ z kroku 2 (vrátí se prázdná dropzóna, nebo zůstane náhled?) a při Zrušit po nahrání souboru.
- Není popsáno, kdo/co rozhoduje o tom, že profil „má zablokované logo“ vs. „bez loga“ – plyne to ze stavu profilu.
- Vstupní bod textu „Možnosti → Logo → Upravit“ – u profilu bez loga je položka v modalu Logo stále „Upravit“ (ne „Přidat“), mírně neintuitivní.


## Logo – úprava (`business/muj-ucet-sUe/logo-uprava`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava · důvěryhodnost: střední – 5 screenshotů sedí s textem, ale stránka sama přiznává otevřenou otázku „Zrušit vs. Zpět“ a chybí popis validace při nahrání nového souboru.

**Shrnutí**
Proces změny existujícího loga (profil má nahrané logo, které není zablokované). Vstupní bod: detail profilu → Možnosti → Logo → Upravit. V prvním kroku volba „Upravit“ / „Smazat“, pak modal Úprava loga, kde lze buď přeoříznout stávající logo, nebo nahrát nové; následuje ořez, souhrn a potvrzení „Logo bylo úspěšně uloženo“.


**Uživatelský průběh**
1. Detail profilu → Možnosti → Logo → zobrazí se modal „Logo“ s položkami Upravit a Smazat a tlačítkem Zpět.
2. Klik „Upravit“ → modal „Úprava loga“ se stávajícím logem, tlačítkem „Upravit stávající logo“ a dropzónou „Nahrajte nové logo“ (jen Zrušit).
3. Větev A – přeoříznutí: klik „Upravit stávající logo“ → náhled s ořezovým rámem, přepínač 1:1 / 2:1, slider přiblížení, Zpět / Pokračovat.
4. Větev B – nový soubor: nahrání souboru do dropzóny → validace (jpg/jpeg/png, max. 5 MB, min. 300×300 px) → náhled s ořezem, 1:1 / 2:1, slider, Zpět / Pokračovat.
5. Klik „Pokračovat“ → modal „Úprava loga“ s podtitulem „Souhrn“, otázkou „Opravdu si přejete uložit toto logo?“ a náhledem; tlačítka Zpět / Uložit.
6. Klik „Uložit“ → hlášení „Logo bylo úspěšně uloženo“ + „Ok“ → zavření, detail profilu s upraveným logem.
7. Klik „Zpět“ v kroku 1 → návrat na detail / předchozí modal (Zpět v modalu Logo).
8. Větev zablokované logo: pokud bylo logo zablokované, neuloží se rovnou – odesílá se ke schválení (viz Logo – úprava zablokovaného).


**Pravidla**
- Formát jpg, jpeg, png; max. 5 MB; min. 300 × 300 px.
- Ze stejného okna lze logo buď přeoříznout (Upravit stávající logo), nebo rovnou nahrát jiný soubor.
- Ořez se týká jen zobrazení; ukládá se poměr stran spolu s logem.
- U zablokovaného loga se postup liší (náhrada se odesílá ke schválení).
- Stránka uvádí otevřenou otázku z původních podkladů: při vstupu z okna Možnosti má být místo tlačítka „Zrušit“ tlačítko „Zpět“; na dodaném screenshotu je „Zrušit“ – potvrdit, které platí.


**Rozpory**
- Otevřená otázka přímo v textu: tlačítko „Zrušit“ (screenshot) vs. „Zpět“ (původní podklady) při vstupu z okna Možnosti – potvrdit.
- Chybí popis reakce na nevalidní soubor (chybová hláška, zda lze pokračovat se starým logem).
- Není popsáno, zda „Upravit stávající logo“ jde i u loga, které bylo dříve zablokováno, nebo jen u běžného (u zablokovaného text říká, že volba není dostupná).
- Není popsáno, co přesně znamená „logo není zablokované“ v kontextu stavu profilu (Aktivní/Neaktivní/čeká na schválení).
- Stránka neuvádí, zda změna loga u profilu, který logo mění poprvé po schválení, podléhá nějaké kontrole (pravidla na stránce Stavy a pravidla: zpětná kontrola, tiket jen při nápravě po blokaci).


## Logo – úprava zablokovaného (`business/muj-ucet-sUe/logo-uprava-zablokovaneho`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-uprava-zablokovaneho · důvěryhodnost: vysoká – text i 5 screenshotů sedí; stránka sama výslovně označuje dvě nekonzistence (24 h vs. 48 h, hláška „uloženo“ vs. „odesláno ke schválení“).

**Shrnutí**
Proces nápravy poté, co bylo logo vyhodnoceno jako závadné (stav „Logo bylo zablokováno“). Vstupní bod: detail profilu → Možnosti → Logo → Upravit. U zablokovaného loga nelze přeoříznout stávající logo – jediná cesta je nahrát nový soubor; po ořezu a souhrnu s informačním boxem „Ověření nového loga“ se logo neukládá přímo, ale odesílá se ke schválení (vzniká tiket).


**Uživatelský průběh**
1. Detail profilu se stavem „Logo bylo zablokováno“ (červený pruh) → Možnosti → Logo → modal Logo (Upravit, Smazat, Zpět).
2. Klik „Upravit“ → modal „Úprava loga“: zablokované logo s červeným označením „Zablokované logo“ (bez možnosti přeoříznutí) + dropzóna „Nahrajte nové logo“ + pravidla + Zrušit.
3. Nahrání nového souboru → validace (jpg/jpeg/png, max. 5 MB, min. 300×300 px) → náhled s ořezem (podtitulek „Nové logo“), volba 1:1 / 2:1, posuvník přiblížení, Zpět / Pokračovat.
4. Klik „Pokračovat“ → souhrn s info boxem „Ověření nového loga“ (text o odeslání ke schválení, 24 h, zákaz změny/smazání během schvalování) → otázka „Opravdu si přejete uložit toto logo?“ → Zpět / Uložit.
5. Klik „Uložit“ → systém nevytvoří jen uložení, ale tiket ke schválení → potvrzení „Logo bylo úspěšně uloženo“ + „Ok“ → detail profilu s pruhem „Nové logo bylo odesláno ke schválení“ (do vyřešení tiketu nelze logo měnit ani smazat, profil zůstává vázán na zablokované logo).
6. Klik „Zpět“/„Zrušit“/X → návrat bez odeslání.
7. Po rozhodnutí admina: schváleno → logo odblokováno; neschváleno → pruh „Odblokování loga (nové logo) nebylo schváleno“ → uživatel nahrává další logo (nový průchod tímto procesem).


**Pravidla**
- Formát jpg, jpeg, png; max. 5 MB; min. 300 × 300 px.
- U zablokovaného loga není možnost „Upravit stávající logo“; nutno nahrát nový soubor.
- Nové logo se neukládá přímo: odesílá se ke schválení; vzniká tiket; profil zůstává vázán na zablokované logo; během schvalování nelze logo změnit ani smazat.
- Text info boxu uvádí schvalování „ve všední dny“ a max. 24 h; podle posledního rozhodnutí má být 48 h všude (nekonzistence k rozhodnutí) a stránka Stavy a pravidla tvrdí 48 h u profilu, názvu i loga.
- Hláška po uložení „Logo bylo úspěšně uloženo“ je nekonzistentní s odesláním ke schválení – mělo by znít „Logo bylo odesláno ke schválení“ (nekonzistence k rozhodnutí).


**Rozpory**
- **24 h vs. 48 h**: info box na screenshotu i text stránky uvádějí 24 h; stránky Detail / Stavy a pravidla a rozhodnutí říkají 48 h všude – sjednotit UI text.
- **Hláška „Logo bylo úspěšně uloženo“** u odeslání ke schválení – má být „Logo bylo odesláno ke schválení“ (nekonzistence k rozhodnutí).
- Stránka Detail (obr. 067) ukazuje banner „Nové logo bylo odesláno ke schválení / … 48h“, zatímco tento proces v souhrnu slibuje 24 h.
- Chybí popis chybových hlášek při nevalidním souboru.
- Není popsáno, zda lze zablokované logo smazat (tlačítko Smazat je v modalu Logo přítomné; matice ve Stavy a pravidla u „Logo zablokováno“ povoluje Logo včetně smazání; u „Nové logo čeká na schválení“ je smazání uzamčeno).
- Není popsáno, co se stane, když uživatel místo nahrání nového loga klikne na Zablokované logo (není akce) nebo na odkaz „Důvody a řešení“ v detailu.


## Logo – smazání (`business/muj-ucet-sUe/logo-smazani`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/logo-smazani · důvěryhodnost: vysoká – text přesně odpovídá třem screenshotům; jediná nejasnost je barva destruktivního tlačítka (text „červené“ vs. světle červená/růžová na screenshotu).

**Shrnutí**
Proces odstranění loga z profilu (profil má nahrané logo a to není zablokované). Vstupní bod: detail profilu → Možnosti → Logo → Smazat. Po potvrzení v destruktivním dialogu „Smazat logo“ se logo nevratně smaže, v detailu se zobrazí placeholder pro nahrání loga a potvrdí se hláškou „Logo bylo úspěšně smazáno“.


**Uživatelský průběh**
1. Detail profilu s logem → Možnosti → Logo → modal „Logo“ (Upravit / Smazat / Zpět).
2. Klik „Smazat“ → potvrzovací modal „Smazat logo“ s otázkou „Opravdu si přejete smazat logo ?“ a tlačítky „Zrušit“ (bílé) a „Smazat“ (červené – destruktivní).
   - „Zrušit“ (nebo X) → akce se ukončí, logo zůstává.
   - „Smazat“ → logo se nevratně odstraní → modal „Smazat logo“ s hláškou „Logo bylo úspěšně smazáno“ + „Ok“.
3. Klik „Ok“ → modal se zavře → detail profilu zobrazí placeholder pro nahrání loga (dropzóna „+“ s pravidly 5 MB / 300×300 px / jpg, jpeg, png).
4. Větev blokace: pokud je logo zablokované a probíhá schvalování nového loga, smazání není dostupné (viz Stavy a pravidla).


**Pravidla**
- Smazání loga je nevratné; po smazání se v detailu zobrazí placeholder pro nahrání loga.
- Destruktivní akce vyžaduje potvrzení; tlačítko Smazat je odlišené barvou (červená/růžová).
- Mazání není dostupné, když je logo zablokované a běží schvalování nového loga.
- U zablokovaného loga (bez běžícího schvalování) matice Stavy a pravidla povoluje Logo včetně smazání.


**Rozpory**
- Text popisuje tlačítko Smazat jako „červené“; na screenshotu je spíš světle červené/růžové (podobný odstín jako Neaktivní štítek) – kosmetická neshoda.
- Není popsáno, zda se při smazání loga zobrazí ještě nějaká následná ztráta (např. v inzerátech) a zda smazání loga ovlivní příznaky „Zobrazení loga“.
- Není popsán případ, kdy logo nejde smazat (blokace schvalováním) – text pouze odkazuje na Stavy a pravidla; chybí screenshot disabled stavu.
- Není popsáno, zda smazání podléhá schválení (u běžného loga ne, u zablokovaného dle matice ano je povoleno).


## Firma – změna (`business/muj-ucet-sUe/firma-zmena`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firma-zmena · důvěryhodnost: vysoká – kompletní 4krokový proces doložený textem i čtyřmi screenshoty modálů; rozpory jsou jen v mockup datech (názvy firem/profilu), které stránka sama přiznává.

**Shrnutí**
Proces změny firmy, pod kterou je inzertní profil vedený, spouštěný z detailu profilu přes `Možnosti → Firma`. Protože změna firmy u profilu ruší aktivní nabídky, je celý proces veden jako čtyřkrokový modální průvodce s oranžovým varováním, potvrzovacím checkboxem a výsledkovou obrazovkou. Modály jsou navrženy jako samostatná okna s teal hlavičkou, šedým patičkovým pruhem a tlačítky `Zpět` / `Pokračovat` / `Změnit` / `Ok`.


**Uživatelský průběh**
1. Detail profilu → `Možnosti` → klik na `Firma` → otevře se modal `Firma` (Krok 1) s předvybranou aktuální firmou a neaktivním `Pokračovat`.
2. Uživatel vybere jinou firmu z radio seznamu → `Pokračovat` se aktivuje (Krok 2).
   - Větev: ponechání stávající firmy → `Pokračovat` zůstává neaktivní (nelze pokračovat).
   - Větev: `Zpět` nebo křížek → zavření modalu bez změny.
3. Klik na `Pokračovat` → potvrzovací modal `Firma` (Krok 3) s otázkou, názvem profilu, původní→novou firmou a povinným checkboxem.
   - Větev: `Zpět` → návrat na výběr firmy.
   - Validace: bez zaškrtnutí `Souhlasím s ukončení aktivních nabídek tohoto profilu` nesmí být změnu možné potvrdit (dle textu; screenshot ukazuje `Změnit` aktivní – viz rozpory).
4. Zaškrtnutí souhlasu + klik `Změnit` → systém v jedné transakci ukončí aktivní nabídky profilu a přenastaví vazbu na novou firmu → zobrazí se výsledkový modal (Krok 4) se zelenou fajfkou a textem o úspěchu a ukončení nabídek.
5. Klik `Ok` → zavření modalu, detail profilu s novou firmou (dle textu se detail překreslí).


**Pravidla**
- Tlačítko `Pokračovat` je neaktivní, dokud je vybraná stávající firma; aktivuje se výběrem jiné firmy.
- Změna firmy u profilu ukončí všechny aktivní nabídky profilu (varování v obou krocích).
- Bez zaškrtnutí souhlasu nesmí být změna potvrzena (text stránky); poznámka pro vývoj: změna firmy musí v jedné transakci ukončit aktivní nabídky profilu a přenastavit vazbu na novou firmu.
- Po úspěchu hlášení „Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny“.


**Rozpory**
- Na screenshotu 3 je `Změnit` aktivní i bez zaškrtnutého checkboxu, ačkoliv text tvrdí, že bez zaškrtnutí nesmí být potvrzení možné – potvrdit, zda má být ve výchozím stavu neaktivní.
- Nekonzistentní mockup data: název profilu KFC (obr. 3) vs Restaurace Amrest (obr. 4); firma Amrest a.s. (obr. 1) vs Amrest s.r.o. (obr. 3–4); `USAREST sro.` (text) vs `USAREST sro.`/`USAREST s.r.o.`; IČO i DIČ jsou u obou firem stejné (25469874) včetně DIČ bez prefixu CZ.
- Text stránky má větu banneru s čárkou („existují aktivní nabídky, budou…“), screenshot bez čárky.
- Otázka: co se stane, když profil nemá aktivní nabídky – zobrazí se checkbox i varování? Text to nerozlišuje.


## Název profilu – změna (`business/muj-ucet-sUe/nazev-profilu-zmena`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nazev-profilu-zmena · důvěryhodnost: střední – text popisuje tři varianty (A/B/C) a 12 screenshotů je doložených, ale obrázek 2 („Název – Dle firmy, vybráno“) ve skutečnosti zobrazuje jiný modal („Vybrat uchazeče“), mockup data jsou nekonzistentní a stránka sama přiznává otevřené otázky k rozlišení varianty B vs C.

**Shrnutí**
Proces změny názvu inzertního profilu z detailu profilu přes `Možnosti → Název profilu`. Modal `Úprava názvu profilu` má dvě větve: `Dle firmy` (výběr z názvů firem na účtu, aplikace okamžitě bez schvalování) a `Vlastní` (ruční název – buď přímá úprava existujícího vlastního názvu, nebo nový název odesílaný ke schválení s odkazem a poznámkou k ověření). Vše končí potvrzovacím dialogem a výsledkovým hlášením s `Ok`.


**Uživatelský průběh**
- **Varianta A (Dle firmy):**
  1. Detail profilu → `Možnosti` → `Název profilu` → modal `Úprava názvu profilu`, záložka `Dle firmy`, předvybraný stávající název, `Pokračovat` neaktivní.
  2. Výběr jiného názvu ze seznamu → `Pokračovat` se aktivuje.
  3. Klik `Pokračovat` → potvrzovací modal „Opravdu si přejete upravit název u tohoto profilu?“ s původní→novou hodnotou (`Zpět` / `Upravit`).
  4. Klik `Upravit` → změna se aplikuje okamžitě bez schvalování → hlášení „Název tohoto profilu byl úspěšně změněn“ + `Ok`.
- **Varianta B (Vlastní, existující název):**
  1. Přepnutí na záložku `Vlastní` → zobrazí se pole s aktuálním vlastním názvem `Restaurace Amrest`.
  2. Úprava názvu (tužka) → `Pokračovat` aktivní.
  3. Klik `Pokračovat` → potvrzení „Opravdu si přejete upravit název u tohoto profilu?“ `Amrest a.s.` → `Restaurace Amrest` (`Zpět` / `Upravit`).
  4. Klik `Upravit` → hlášení „Název tohoto profilu byl úspěšně upraven“ + `Ok`.
- **Varianta C (Vlastní, nový název):**
  1. `Možnosti` → `Název profilu` → přepnutí na `Vlastní` → prázdný formulář s info boxem Ověření názvu.
  2. Vyplnění povinného `Název profilu` (volitelně `Odkaz k ověření` + `+ Přidat další`, `Poznámka k ověření`).
  3. Klik `Pokračovat` → (dle textu se název i odkaz ukládají k tiketu) → hlášení „Vlastní název tohoto profilu byl odeslán ke schválení.“ + upozornění o nemožnosti úpravy do konce schvalování + `Ok`.
  4. Následně vzniká událost `Schválení názvu inzertního profilu` (detail události viz jiná stránka).
- Větev `Zpět` vrací vždy na předchozí krok; `X` zavírá modal.


**Pravidla**
- `Pokračovat` neaktivní, dokud je vybraný stávající název (varianta A).
- Změna v režimu `Dle firmy` se aplikuje okamžitě, bez schvalování.
- Vlastní nový název se odesílá ke schválení; doba schvalování dle UI „maximálně 24h“ (ve všední dny), dle poznámky k rozhodnutí má být 48 h – rozpor.
- Po odeslání ke schválení nelze název upravit až do ukončení schvalovacího procesu.
- Povinný je pouze název; odkaz a poznámka jsou nepovinné a ukládají se k tiketu, aby je ověřovatel viděl.
- Hlášky: „Název tohoto profilu byl úspěšně změněn“ (A), „Název tohoto profilu byl úspěšně upraven“ (B), „Vlastní název tohoto profilu byl odeslán ke schválení.“ (C).


**Rozpory**
- **Obrázek 2 je chybný** – místo kroku „Dle firmy, vybráno“ ukazuje „Vybrat uchazeče / Tento uchazeč byl přesunut do sekce "Vybraní" / Lenka Malá“; chybí tak důkaz o aktivním tlačítku `Pokračovat` po výběru jiného názvu.
- Kdy nastane varianta B (přímá úprava existujícího vlastního názvu) a kdy varianta C (odeslání nového vlastního názvu ke schválení)? Z obrazovek není jednoznačné – obojí je režim `Vlastní`.
- Má se i u varianty B zobrazit informační box o schvalování? (obr. 6 ho nemá).
- Potvrdit, že změna v režimu `Dle firmy` neprochází schvalováním.
- Text info boxu uvádí „maximálně 24h“, podle rozhodnutí má být 48 h – sjednotit UI i dokumentaci.
- Nekonzistence mockup dat: potvrzení B ukazuje nový název `Restaurace Amrest`, výsledek B `Amrest`; nadpis modalu jednou `Úprava názvu profilu`, podruhé `Úprava názvu`; seznam firem obsahuje `Amrest a.s.` i `Amrest` (nejasné, zda jde o název firmy vs vlastní název profilu).
- Text info boxu mluví o tlačítku „uložit“, ale UI má tlačítko `Pokračovat`.
- Obr. 9 je duplicitní k výchozímu stavu varianty A – není z něj zřejmé, čím se liší „tvorba“ od „úpravy“.


## Další údaje – úprava (`business/muj-ucet-sUe/dalsi-udaje-uprava`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/dalsi-udaje-uprava · důvěryhodnost: střední – text podrobně popisuje 7 kroků a 6 screenshotů je čitelných, ale modal „Typ profilu“ na screenshotu nemá patičku s potvrzením, rozsahy počtu zaměstnanců se překrývají (2 499) a chybí vysvětlení, zda ukončení nabídek platí jen pro změnu typu profilu.

**Shrnutí**
Proces úpravy doplňkových údajů inzertního profilu – typu profilu (Přímý zaměstnavatel vs Personální/pracovní agentura), počtu zaměstnanců a oborů činnosti – z detailu profilu přes `Možnosti → Další údaje`. Změna typu profilu u profilu s inzerovanými nabídkami vynutí jejich ukončení (potvrzovací modal s checkboxem a červeným tlačítkem `Ukončit`), teprve poté se otevře vlastní výběr typu. Ostatní pole se vybírají v samostatných modálních pickerech a ukládají tlačítkem `Uložit`.


**Uživatelský průběh**
1. Detail profilu → `Možnosti` → `Další údaje` → modal `Úprava dalších údajů` (3 povinná pole, `Zpět` / `Uložit`).
2. Klik na `Typ profilu` → modal `Typ profilu` s dvěma radio možnostmi a vysvětlením; (výběr potvrzení nejasné – chybí patička).
3. Podmínka: mění se typ profilu a k profilu existují inzerované nabídky → modal s varováním a otázkou „Opravdu si přejete ukončit všechny nabídky k tomuto profilu?“ + povinný checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu`, tlačítka `Zpět` / `Ukončit` (červené).
   - Validace: bez zaškrtnutí souhlasu nesmí být ukončení možné. Uložení typu bez ukončení nabídek nesmí projít.
4. Klik `Ukončit` → hlášení „Inzerované nabídky tohoto profilu byly úspěšně ukončeny.“ + tlačítko `Přejít na úpravu typu profilu` → otevře vlastní výběr typu (krok 2).
   - Větev: `Zpět` → návrat bez ukončení.
5. Klik na `Počet zaměstnanců` → modal s dvousloupcovou mřížkou rozsahů; klik na rozsah jej vybere (teal rámeček).
6. Klik na `Obory činnosti` → modal se seznamem oborů a checkboxy; vybrat více oborů → `Uložit` → návrat do `Úprava dalších údajů`, ve štítcích se zobrazí vybrané obory (lze odebrat křížkem).
7. Klik `Uložit` v `Úprava dalších údajů` → uložení, zavření modalu, detail profilu s novými údaji.
- Větev `Zpět` v hlavním modalu = zavření bez uložení.


**Pravidla**
- Všechna tři pole v `Úprava dalších údajů` jsou povinná (hvězdička).
- Změna typu profilu + existence inzerovaných nabídek → povinné ukončení všech nabídek profilu před vlastním výběrem typu; bez zaškrtnutí souhlasu nelze ukončit; samotné uložení typu bez ukončení nabídek nesmí projít.
- Teprve po ukončení nabídek se otevře vlastní výběr typu (přes tlačítko `Přejít na úpravu typu profilu`).
- Obory činnosti: lze vybrat více hodnot, zobrazené jako štítky s křížkem pro odebrání; výběr probíhá v samostatném okně.
- Po uložení se modal zavře a detail profilu se překreslí.


**Rozpory**
- Jak se potvrzuje výběr typu profilu? Screenshot modalu „Typ profilu“ nemá patičku (chybí Zpět/Pokračovat/Uložit) – zda stačí klik na možnost, není jasné.
- Jsou rozsahy počtu zaměstnanců správně? Mezi `2 000 - 2 499` a `2 499 - 2 999` se překrývá hodnota 2 499 – potvrdit, zda je to chyba mockupu.
- Má se ukončení nabídek provést i při změně počtu zaměstnanců nebo oborů, nebo jen při změně typu profilu? Text uvádí jen typ profilu.
- Na screenshotu 3 je červené `Ukončit` aktivní i bez zaškrtnutého checkboxu (obdobně jako u Firmy), text přitom tvrdí, že bez souhlasu ukončení nesmí být možné.
- Neúplný seznam oborů činnosti (screenshot končí na Hutnictví; v textu je „…“).
- Nesoulad mockup dat: obr. 1 má vybraný obor Gastronomie, obr. 6 Administrativu; profil se jmenuje KFC (obr. 3–4), ale v úpravě nefiguruje název profilu.


## Nastavení profilu – aktivace, deaktivace, smazání (`business/muj-ucet-sUe/nastaveni-profilu-aktivace-deaktivace-smazani`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/nastaveni-profilu-aktivace-deaktivace-smazani · důvěryhodnost: vysoká – text i všech 10 screenshotů (4 stavy okna Nastavení + potvrzovací a výsledkové modaly) jsou čitelné a konzistentní; otevřené jsou otázky k 4. stavu a k důsledkům smazání.

**Shrnutí**
Akce dostupné přes ozubené kolečko v hlavičce detailu inzertního profilu. Okno `Nastavení` nabízí podle stavu profilu `Aktivovat` / `Deaktivovat` / `Smazat`, případně je daná položka zašedlá s oranžovou hláškou o nedostupnosti. Každá akce má potvrzovací modal (otázka + název profilu + `Zpět` / `Pokračovat`) a výsledkový modal se zelenou fajfkou a `Ok`.


**Uživatelský průběh**
- **Vstup:** detail profilu → klik na ozubené kolečko v hlavičce → okno `Nastavení` s položkami podle stavu profilu.
- **Aktivace (neaktivní schválený profil):**
  1. `Nastavení` → klik `Aktivovat` → potvrzovací modal „Aktivovat profil“ („Opravdu si přejete aktivovat tento profil?“ + název profilu, `Zpět` / `Pokračovat`).
  2. `Pokračovat` → hlášení „Tento profil byl úspěšně aktivován“ + `Ok` → profil je aktivní.
  3. `Zpět` → návrat do okna Nastavení bez akce.
- **Deaktivace (aktivní profil):**
  1. `Nastavení` → klik `Deaktivovat` → potvrzovací modal „Deaktivovat profil“ („Opravdu si přejete deaktivovat tento profil?“ + název profilu).
  2. `Pokračovat` → hlášení „Tento profil byl úspěšně deaktivován“ + `Ok` → profil je neaktivní; dle poznámky deaktivace neukončuje nabídky – ty zůstávají, jen se pod profilem přestanou zobrazovat nové.
- **Smazání:**
  1. `Nastavení` → klik `Smazat` → potvrzovací modal „Smazání profilu“ („Opravdu si přejete smazat tento profil?“ + název profilu, `Zpět` / `Pokračovat`).
  2. `Pokračovat` → hlášení „Tento profil byl úspěšně smazán“ + `Ok` → profil smazán.
- **Blokované větve:** profil čeká na schválení → `Aktivovat` i `Smazat` neaktivní s oranžovými hláškami (klik nic neudělá). Profil v „aktivace nedostupná“ → `Aktivovat` neaktivní s hláškou, `Smazat` funguje.
- `X` v hlavičce kteréhokoli modalu = zavření.


**Pravidla**
- Obsah okna Nastavení se řídí stavem profilu:
  - Aktivní → `Deaktivovat`, `Smazat`.
  - Neaktivní (schválený) → `Aktivovat`, `Smazat`.
  - Čeká na schválení → `Aktivovat` nedostupné („Aktivace bude možná až po schválení profilu“), `Smazat` nedostupné („Smazání bude možné až po schválení profilu“).
  - Nelze aktivovat → `Aktivovat` nedostupné („Aktivace bude možná až po schválení profilu“), `Smazat` dostupné.
- Deaktivace profilu neukončuje nabídky – zůstávají, jen se pod profilem přestanou zobrazovat nové.
- Hlášky výsledků: „Tento profil byl úspěšně aktivován“ / „Tento profil byl úspěšně deaktivován“ / „Tento profil byl úspěšně smazán“.


**Rozpory**
- Není jasné, který stav zachycuje obrázek 4 (aktivace nedostupná, smazání dostupné) – pravděpodobně neschválený profil; chybí popis, jak se profil do tohoto stavu dostane a čím se liší od „čeká na schválení“.
- Potvrzení smazání je vizuálně stejné jako u aktivace (teal `Pokračovat`), přesto jde o nevratnou akci – doporučeno červené tlačítko a případně potvrzovací checkbox jako u ukončení nabídek.
- Není definováno, co se stane s nabídkami a odpověďmi navázanými na smazaný profil (soft delete vs tvrdé smazání).
- Text říká, že deaktivace neukončuje nabídky, jen se pod profilem přestanou zobrazovat nové – není jasné, zda stávající aktivní nabídky zůstanou veřejně viditelné.


## Možnosti a základní údaje – stavy (`business/muj-ucet-sUe/moznosti-a-zakladni-udaje-stavy`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-a-zakladni-udaje-stavy · důvěryhodnost: vysoká – přehledová stránka stavů dvou menu, doložená 4 čitelnými screenshoty; text sám upozorňuje na dvě jazykové nekonzistence hlášek.

**Shrnutí**
Přehled stavů dvou oken, ze kterých se otevírají dílčí procesy úpravy profilu: okno `Možnosti` a okno `Úprava základních údajů`. Slouží k rychlé orientaci, které položky jsou dostupné u aktivního/běžně neaktivního profilu a které se uzamknou, když profil čeká na schválení. Uzamčené položky jsou šedé s oranžovou hláškou místo popisku.


**Uživatelský průběh**
- Vstup do okna `Možnosti` (z detailu profilu, dle souvisejících stránek přes `Možnosti` v detailu profilu):
  - Stav aktivní/běžně neaktivní: všechny 4 položky dostupné → klik na `Logo` / `Firma` / `Název profilu` / `Další údaje` → otevře příslušný dílčí proces (logo, změna firmy, změna názvu, úprava dalších údajů).
  - Stav čeká na schválení: `Firma` a `Název profilu` šedé s hláškou → nelze otevřít; `Logo` a `Další údaje` fungují.
- Vstup do okna `Úprava základních údajů`:
  - Stav aktivní/běžně neaktivní: `Firma`, `Název profilu`, `Další údaje` dostupné.
  - Stav čeká na schválení: `Firma` a `Název profilu` šedé s hláškou; `Další údaje` dostupné.
- `X` v hlavičce = zavření okna.


**Pravidla**
- Pravidlo dostupnosti:
  - Aktivní / běžně neaktivní profil → vše dostupné v obou oknech.
  - Profil čeká na schválení → v `Možnosti` uzamčeny `Firma` a `Název profilu` s hláškou „Možné až po schválení názvu profilu“; v `Úprava základních údajů` uzamčeny `Firma` a `Název profilu` s hláškami „Úprava firmy bude možná až po schválení profil“ a „Úprava názvu bude možná až po schválení profil“; `Logo` a `Další údaje` vždy dostupné.
- Uzamčení se ve skutečnosti týká celého profilu (čeká na schválení), ne jen názvu profilu.


**Rozpory**
- Nekonzistence hlášky v okně Možnosti: „Možné až po schválení **názvu** profilu“, ale uzamčení se týká celého profilu (čeká na schválení).
- V okně Úprava základních údajů chybí koncovka: „po schválení profil“ místo „po schválení profilu“ (u obou hlášek).
- Okno Úprava základních údajů nemá between obrázky zdroj vstupu (kde přesně se otevírá) – vyplývá jen ze souvisejících stránek.
- Stránka neřeší, jak se profil dostane do stavu „aktivní“ vs „běžně neaktivní“ (řeší stránka Nastavení).


## Události – Odblokování nabídky (`business/muj-ucet-sUe/udalosti-odblokovani-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-odblokovani-nabidky · důvěryhodnost: vysoká – 4 screenshoty detailu události plně odpovídají 4 popsaným stavům; drobné nekonzistence jen v popiscích/datech (název události v hlavičce „Odblokování nabídky“ vs. odstavec „vyřízená událost“ apod.).

**Shrnutí**
Detail události typu `Odblokování nabídky`, která vzniká, když inzerent požádá o odblokování zablokované inzerované nabídky. Detail zobrazuje název události, oznámení (výsledkovou hlášku), číslo události, stav (Vyřizuje se / Schváleno / Zamítnuto + Vyřízeno), řešitele (`Převzal`), uživatele, inzerenta, zablokovanou nabídku (název, lokalita, charakteristiky, mzdový/benefit štítek, zbývající dny), důvod zablokování, poznámku inzerenta a tlačítko `Chat`. Stránka ukazuje čtyři stavy: Vyřizuje se, Schváleno – aktivní nabídka, Zamítnuto, Zamítnuto – smazaná nabídka.


**Uživatelský průběh**
1. Inzerent podá žádost o odblokování zablokované nabídky (mimo tuto stránku) → vznikne událost `Odblokování nabídky` ve stavu `Vyřizuje se` → uživatel ji najde v `Události – Výpis` a otevře detail.
2. Detail ve stavu `Vyřizuje se`: uživatel vidí oznámení o přijetí, číslo události, řešitele, zablokovanou nabídku, důvod blokace, vlastní poznámku; může kliknout `Chat` → otevře se komunikace (modal/chat).
3. Řešitel vyřídí žádost (mimo tuto obrazovku):
   - **Schválení** → detail přejde do stavu `Schváleno` + `Vyřízeno`, oznámení „Nabídka byla odblokována a pokračování inzerce spuštěno.“ / „Je možné jí znovu inzerovat.“ → inzerent může nabídku znovu inzerovat.
   - **Zamítnutí (nabídka existuje)** → stav `Zamítnuto` + `Vyřízeno`, oznámení s odkazem na `Nabídky - Blokované nabídky` + důvod; uživatel může kliknout na odkaz → přejde do sekce blokovaných nabídek.
   - **Zamítnutí + smazání nabídky** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Nabídka nebyla odblokována a byla smazána“; uživatel může kliknout `Blokované nabídky` → přejde na panel blokovaných nabídek.
4. `Chat` je dostupný ve všech stavech.


**Pravidla**
- Stavové dvojice: `Vyřizuje se` (jen modrý štítek), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Schválení = obnovení inzerce (nabídku lze znovu inzerovat).
- Zamítnutí = nabídka zůstává blokovaná (řešení v `Nabídky - Blokované nabídky`); pokud byla mezitím smazána, přibývá tlačítko `Blokované nabídky`.
- Událost vzniká, když inzerent požádá o odblokování nabídky, která byla zablokována; zablokování má důvod (v ukázce „Vulgární slova v textu nabídky“).


**Rozpory**
- Všechny screenshoty mají jako datum „Před 3 hodinami“/stejné číslo `#0000006` a stejná data (mockup) – u detailu událostí chybí pole Datum vyřízení/Vytvořeno, které mají jiné typy událostí (Schválení loga).
- Stav „Vyřízeno“ je na obrazovkách jen jako druhý štítek vedle Schváleno/Zamítnuto, ale `Události – Výpis` ho uvádí jako samostatný stav – není jasné, zda může být událost jen ve stavu `Vyřízeno` bez Schváleno/Zamítnuto.
- Kdo a kde akci Schválit/Zamítnout provádí (admin sekce) není na této stránce popsáno.
- V oznámení se používá odkaz na `Nabídky - Blokované nabídky`, ale v UI knihy Nabídky se kategorie jmenuje `Blokované` / panel blokovaných nabídek – sjednotit název.
- Text uvádí „záložka/sekce“ v uvozovkách; screenshoty ukazují tlačítko `Blokované nabídky` jen ve stavu smazaná, v zamítnutém stavu je jen textový odkaz.


## Události – Ověření identity firmy (`business/muj-ucet-sUe/udalosti-overeni-identity-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-overeni-identity-firmy · důvěryhodnost: vysoká – tři screenshoty detailu odpovídají textu (Schváleno / Vyřizuje se / Zamítnuto); drobné rozdíly v popiscích polí mezi stavy a chybějící datum vyřízení na screenshotu.

**Shrnutí**
Detail události `Ověření identity firmy`, která vzniká při registraci, když se nepodaří automaticky ověřit identitu firmy (např. skrze platební metodu). Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), uživatele, e-mail, ověřovanou firmu (název, adresa, IČO, DIČ) a důvod automatického neschválení/neověření a tlačítko `Chat`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.


**Uživatelský průběh**
1. Registrace firmy → systém se pokusí automaticky ověřit identitu (platební metodou) → pokud selže, vznikne událost `Ověření identity firmy` ve stavu `Vyřizuje se` → uživatel ji uvidí v `Události – Výpis`.
2. Otevření detailu ve stavu `Vyřizuje se`: oznámení „Ověření identity firmy se právě schvaluje“, údaje o ověřované firmě a důvodu neověření; uživatel může kliknout `Chat`.
3. Ověřovatel událost vyřídí:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Ověření identity firmy bylo schváleno“.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Ověření identity firmy nebylo schváleno“ + vysvětlení (nepodařilo se ověřit vlastnictví/zastupování firmy), důvod automatického neshválení.
4. `Chat` je dostupný ve všech stavech; klik → otevře chat s řešitelem (mimo stránku).


**Pravidla**
- Událost vzniká při registraci, když se nepodaří automaticky ověřit identitu firmy.
- Důvod automatického neschválení (mockup): „Nepodařilo se automaticky ověřit identitu vaší firmy skrze platební metodu“.
- Stavy: `Vyřizuje se` (jen modrý štítek), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Text slibuje v detailu schváleného stavu „datum vyřízení a řešitel“ – na screenshotu je jen `Převzal: Lukáš Mára`, datum vyřízení chybí.


**Rozpory**
- Text u stavu Schváleno zmiňuje „datum vyřízení a řešitel“ – na screenshotu datum vyřízení chybí (na rozdíl od události Schválení loga, kde je `Vytvořeno`/`Vyřízeno`).
- Popisek důvodu se v každém stavu jmenuje jinak (`Důvod neověření identity`, `Důvod neschválení identity`, `Důvod automatického neschválení identity`) – sjednotit.
- U schváleného stavu je zobrazen „Důvod neschválení identity“, i když byla žádost schválena – pravděpodobně jde o původní důvod automatického neúspěchu; nejasné, zda má pole u schváleného stavu být.
- Chybí popis, co přesně uživatel při registraci vyplňuje a jak „platební metoda“ ověřuje identitu (mimo rozsah stránky).
- Všechny stavy mají stejné číslo `#0000006` a stejná data (mockup).


## Události – Převzetí již zaregistrované firmy (`business/muj-ucet-sUe/udalosti-prevzeti-jiz-zaregistrovane-firmy`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-prevzeti-jiz-zaregistrovane-firmy · důvěryhodnost: vysoká – tři screenshoty detailu odpovídají textu (Schváleno / Vyřizuje se / Zamítnuto); drobnosti: text slibuje „datum vyřízení“ (na screenshotu není), pole „ověření inzerenta“ z textu není na obrazovce vidět jako samostatné pole.

**Shrnutí**
Detail události `Převzetí již zaregistrované firmy`, která vzniká, když si uživatel nárokuje firmu, jež je už v systému zaregistrovaná. Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), e-mail, telefon, firmu k převzetí (název, adresa, IČO, DIČ) a tlačítko `Chat`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.


**Uživatelský průběh**
1. Uživatel se pokusí převzít/nárokovat firmu, která je již v systému zaregistrovaná → vznikne událost `Převzetí již zaregistrované firmy` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení „Požadavek na převzetí již zaregistrované firmy byl přijat…“, údaje o firmě k převzetí a kontakt; uživatel může kliknout `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Firmu jsme přidali k Vašemu účtu. Nyní můžete pokračovat v registraci.“ → uživatel pokračuje v registraci (související obrazovka mimo stránku).
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Firmu není možné přidat k Vašemu účtu“ + „Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“.
4. `Chat` dostupný ve všech stavech.


**Pravidla**
- Událost vzniká, když si uživatel nárokuje firmu, která už je v systému zaregistrovaná.
- Schválení = firma přidána k účtu, uživatel může pokračovat v registraci.
- Zamítnutí = firmu nelze přidat k účtu („Firma má ověřenou identitu a majitele. Je registrována podle našich pravidel“).
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Text zmiňuje v detailu „datum vyřízení a řešitel“ – na screenshotu je jen `Převzal`, datum vyřízení chybí.


**Rozpory**
- Text uvádí, že detail zobrazuje „datum vyřízení a řešitel“ u Schváleno – screenshot datum vyřízení nemá.
- Text uvádí „ověření inzerenta“ v seznamu polí – na screenshotu není jako samostatné pole (nejspíš jde o e-mail/telefon).
- Mockup: firma k převzetí `Google Czech Republic s.r.o.` má stejnou adresu/IČO/DIČ jako Amrest v jiných událostech (Platnéřská 191/6, IČO 27604977) – mockup data.
- Není popsáno, jaké podmínky vedou ke Schválení vs Zamítnutí převzetí (jen důvod zamítnutí „má ověřenou identitu a majitele“).
- Chybí vazba na obrazovku registrace, kam se po schválení pokračuje (mimo stránku).


## Události – Schválení fakturačních údajů (`business/muj-ucet-sUe/udalosti-schvaleni-fakturacnich-udaju`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-fakturacnich-udaju · důvěryhodnost: vysoká – tři screenshoty detailu (Schváleno / Vyřizuje se / Zamítnuto) odpovídají textu; drobnost: text zmiňuje jen tlačítko `Zobrazit fakturační údaje` u schváleného stavu, ale screenshot ho má ve všech stavech.

**Shrnutí**
Detail události `Schválení fakturačních údajů`, která vzniká, když firma požádá o schválení upravených fakturačních údajů (nejčastěji změny DIČ). Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), uživatele, e-mail, firmu a upravované údaje (původní a nové DIČ s barevnými znaménky mínus/plus) s tlačítkem `Zobrazit fakturační údaje`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.


**Uživatelský průběh**
1. Firma požádá o schválení upravených fakturačních údajů (nejčastěji změna DIČ) → vznikne událost `Schválení fakturačních údajů` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení o přijetí žádosti, přehled upravovaných údajů (staré DIČ mínus → nové DIČ plus), tlačítko `Zobrazit fakturační údaje` → otevře detail fakturačních údajů (mimo tuto stránku); uživatel může kliknout `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Úprava fakturačních údajů byla schválena“.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Úprava fakturačních údajů nebyla schválena“ + důvod „Změněné DIČ jsme nenašli v oficiálních rejstřících“.
4. `Zobrazit fakturační údaje` je dostupné ve všech stavech; `Chat` ve všech stavech.


**Pravidla**
- Událost vzniká, když firma požádá o schválení upravených fakturačních údajů (nejčastěji změny DIČ).
- Zobrazují se původní i nové hodnoty měněného údaje (označení změny mínus/plus).
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Důvod zamítnutí (mockup): „Změněné DIČ jsme nenašli v oficiálních rejstřících“ → validace nového DIČ proti oficiálním rejstříkům.


**Rozpory**
- Text zmiňuje tlačítko `Zobrazit fakturační údaje` jen u stavu Schváleno, ale screenshot ho má ve všech třech stavech – sjednotit popis.
- Rozdíl mezi textem a screenshotem: text „otevře detail“ vs. tlačítko v hlavičce sekce `Upravované údaje`; cílový detail fakturačních údajů není v této stránce specifikován.
- Text uvádí „původní a nové DIČ“; screenshot ukazuje formát `- DIČ: …` / `+ DIČ: …` bez vysvětlení legendy (lze odvodit mínus=staré, plus=nové).
- Mockup: všechny stavy mají stejné číslo události `#0000006` a stejná data; chybí pole data vytvoření/vyřízení (na rozdíl od Schválení loga).
- Není popsáno, které další fakturační údaje (kromě DIČ) lze měnit a zda lze měnit více údajů najednou.


## Události – Schválení loga (`business/muj-ucet-sUe/udalosti-schvaleni-loga`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-loga · důvěryhodnost: vysoká – tři screenshoty detailu (Schváleno / Vyřizuje se / Zamítnuto) odpovídají textu; jediná drobnost: text uvádí „datum vyřízení“ a to je na screenshotu i skutečně vidět (Vytvořeno/Vyřízeno), stejně jako náhled loga.

**Shrnutí**
Detail události `Schválení loga`, která vzniká, když inzerent nahraje nové logo a je potřeba jeho schválení. Detail zobrazuje název události, oznámení, číslo události, stav, datum vytvoření a vyřízení, řešitele (`Převzal`), uživatele, e-mail, inzerenta (profil + firma), náhled schvalovaného loga a tlačítko `Chat`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.


**Uživatelský průběh**
1. Inzerent nahraje nové logo profilu → systém vytvoří událost `Schválení loga` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení o přijetí požadavku, vytvořeno, řešitel, náhled schvalovaného loga; uživatel může kliknout `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, doplní se datum vyřízení, oznámení „Nové logo bylo schváleno“.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení „Nové logo nebylo schváleno“ + důvod („Logo obsahuje erotický symbol“).
4. `Chat` dostupný ve všech stavech.


**Pravidla**
- Událost vzniká, když inzerent nahraje nové logo a je potřeba jeho schválení.
- Schválení = nové logo schváleno; Zamítnutí = nové logo neschváleno s důvodem (např. „Logo obsahuje erotický symbol“).
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.
- Po vyřízení se zobrazí `Vyřízeno` s datem a časem; ve stavu Vyřizuje se chybí.


**Rozpory**
- Mockup: zamítnuté logo je stejné KFC logo jako schválené, přesto je důvodem „erotický symbol“ – jen ukázková data.
- Ve stavu `Vyřizuje se` je `Vytvořeno` bez času (`01.02.2025`), v ostatních stavech s časem (`01.02.2025 - 11:32`) – sjednotit formát.
- Badge zvonku v hlavičce se liší mezi screenshoty (24 vs 26) – mockup.
- Text i screenshot potvrzují „datum vyřízení“ jen po vyřízení; nejasné, zda se datum vyřízení plní automaticky při rozhodnutí.
- Není popsána validace samotného nahrání loga (formáty, velikost) – patří k procesu nahrání loga.


## Události – Schválení názvu inzertního profilu (`business/muj-ucet-sUe/udalosti-schvaleni-nazvu-inzertniho-profilu`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-schvaleni-nazvu-inzertniho-profilu · důvěryhodnost: vysoká – tři screenshoty detailu (Schváleno / Vyřizuje se / Zamítnuto) odpovídají textu včetně původního a nového názvu, odkazů na ověření, poznámky a tlačítka `Zobrazit profil`; drobnost: popisky sekce odkazů se mezi stavy liší („Vaše odkazy…“ vs „Odkazy…“).

**Shrnutí**
Detail události `Schválení názvu inzertního profilu`, která vzniká, když inzerent požádá o schválení nového názvu profilu (varianta C z procesu `Název profilu – změna`). Detail zobrazuje název události, oznámení, číslo události, stav, řešitele (`Převzal`), uživatele, e-mail, firmu, původní a nový název (přehled se znaménky mínus/plus), odkazy na ověření, poznámku inzerenta a tlačítko `Zobrazit profil`. Stránka popisuje tři stavy: Schváleno, Vyřizuje se, Zamítnuto.


**Uživatelský průběh**
1. Inzerent odešle vlastní nový název profilu ke schválení (z `Název profilu – změna`, varianta C, s volitelnými odkazy a poznámkou) → vznikne událost `Schválení názvu inzertního profilu` ve stavu `Vyřizuje se`.
2. Detail `Vyřizuje se`: oznámení o přijetí požadavku, porovnání původní (`- KFC`) → navrhovaný (`+ Kentucky fried chicken`) název, odkazy na ověření, poznámka; tlačítko `Zobrazit profil` → otevře profil; `Chat`.
3. Řešitel rozhodne:
   - **Schválení** → stav `Schváleno` + `Vyřízeno`, oznámení „Nový název inzertního profilu byl schválen“; nový název se aplikuje.
   - **Zamítnutí** → stav `Zamítnuto` + `Vyřízeno`, oznámení o neschválení + důvod („Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“) + druhé oznámení „Profil byl přejmenován na jeho poslední schválený název KFC“; profil se vrací k poslednímu schválenému názvu.
4. `Zobrazit profil` a `Chat` dostupné ve všech stavech.


**Pravidla**
- Událost vzniká, když inzerent požádá o schválení nového názvu profilu (vlastní název).
- Schválení = nový název aplikován; Zamítnutí = nový název zamítnut + profil přejmenován zpět na poslední schválený název (u mockupu `KFC`).
- Důvod zamítnutí (mockup): „Nenašli jsme žádnou souvislost mezi požadovaným názvem a vaší firmou“.
- Stavy: `Vyřizuje se` (jen modrý), `Schváleno` + `Vyřízeno`, `Zamítnuto` + `Vyřízeno`.


**Rozpory**
- Popisek sekce odkazů se liší: ve Schváleno je „Odkazy na ověření názvu profilu“, ve Vyřizuje se „Vaše odkazy na ověření názvu profilu“, v Zamítnuto „Odkazy na ověření názvu profilu“ – sjednotit.
- V zamítnutém stavu je diff otočený (`+ KFC` / `- Kentucky fried chicken`), ve schváleném `- KFC` / `+ Kentucky fried chicken` – odvoditelné jako „aktuální vs. požadovaný“, ale není to nikde popsáno; doporučit vysvětlující legendu.
- Mockup: oba odkazy mají stejnou hodnotu `www.amrest.cz/KFC` (test „Přidat další“).
- Chybí datum vytvoření/vyřízení (na rozdíl od Schválení loga) – sjednotit napříč detaily událostí.
- Není popsána lhůta schvalování (24 h vs 48 h z `Název profilu – změna`).


## Události – Výpis (`business/muj-ucet-sUe/udalosti-vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/udalosti-vypis · důvěryhodnost: vysoká – stránka má jediný plnohodnotný screenshot celé stránky (`udalosti-vypis.png`), který přesně odpovídá textu (6 řádků událostí, stavové štítky, stránkování, hlavička i patička). Drobné nejasnosti jen v překrývání stavů (Schváleno+Wyřízeno vs. samostatné Vyřízeno).

**Shrnutí**
Výpis událostí firemního účtu – přehled všech událostí (žádostí o schválení/ověření/odblokování) s názvem, datem a stavovými štítky; kliknutím na událost se otevře její detail. Stránka je v Business sekci (`ActiJobs – Účet – Události`), používá kartový seznam na světle šedém pozadí, stránkování `1 / 892` a patičku s veřejnými odkazy a logem ActiUnit.


**Uživatelský průběh**
1. Přihlášený uživatel otevře `Účet → Události` → zobrazí se výpis událostí (nejnovější první: „Před 3 hodinami“ na začátku) s názvem, datem a stavovými štítky.
2. Klik na řádek události → otevře se `Detail události` (příslušný typ) → zpět přes breadcrumb `Události` nebo odkaz `Události – Výpis`.
3. Stránkování: klik `>` → další stránka (v mockupu `1 / 892`); `<` je na první stránce neaktivní.
4. Klik na zvonek → notifikace (mimo rozsah stránky); klik na uživatele/hamburger → menu účtu (mimo rozsah).
5. Patička: odkazy na veřejné stránky / přihlášení / registraci / vložení nabídky.
- Prázdný stav výpisu není na stránce popsán ani vyobrazen.


**Pravidla**
- Výpis zobrazuje všechny události účtu firmy, řazené od nejnovějších (první řádek „Před 3 hodinami“).
- Stavy: `Vyřizuje se` (přijatá, čeká na vyřízení), `Schváleno` (kladně vyřízená), `Zamítnuto` (zamítnutá), `Vyřízeno` (uzavřená).
- Typy událostí (6): `Odblokování nabídky`, `Ověření identity firmy`, `Převzetí již zaregistrované firmy`, `Schválení fakturačních údajů`, `Schválení loga`, `Schválení názvu inzertního profilu`.
- Kliknutím na událost se otevře detail události.
- Na screenshotu jsou nevyřízené řádky jen s jedním štítkem (`Vyřizuje se`), vyřízené se dvěma (`Schváleno`/`Zamítnuto` + `Vyřízeno`).


**Rozpory**
- Text uvádí stav `Vyřízeno` jako samostatný stav („událost je uzavřená“), ale na screenshotu je `Vyřízeno` vždy jako druhý štítek vedle `Schváleno`/`Zamítnuto`, nikdy samostatně – není jasné, zda existuje událost jen ve stavu `Vyřízeno`.
- Relativní čas `Před 3 hodinami` vs. absolutní data `DD.MM.RRRR` – není popsáno pravidlo přepnutí formátu.
- Není popsán prázdný stav výpisu ani chování při 0 událostech.
- Není popsáno řazení (odhad: nejnovější první) ani možnost filtrovat podle typu/stavu.
- Chybí vysvětlení badge `26` u zvonku (počet neupozornění? notifikací?).
- Mockup: stránkování `1 / 892` je zřejmě převzaté z knihy Nabídky (stejné číslo 892 jako u výpisu nabídek).


## Výpis (`business/nabidky-4To/vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis · důvěryhodnost: střední – 6 screenshotů je čitelných a pokrývá prázdný stav, Aktivní, Neaktivní, Koncepty, Blokované i filtry; text se však v několika detailech rozchází se screenshoty (tlačítko „Načíst další“ vs. stránkování, „mzdové rozpětí“ a „Hotová nabídka/Vytvořeno/Aktualizováno“ vs. štítky PLATINUM/BRONZE/GOLD/SILVER a „do 16.12.2023 (26 dní)“, „tři tečky“ vs. jen lupa, „Zrušit filtry“ vs. jen křížky na štítcích).

**Shrnutí**
Výpis nabídek firemního účtu v Business sekci (`ActiJobs - Nabídky`). Nabídky jsou rozdělené do záložek `Aktivní`, `Neaktivní`, `Koncepty` (a speciálně `Blokované` jako oranžový panel) s počty, dají se filtrovat (aktivní filtry jako štítky s křížkem) a hledat. Karty nabídek zobrazují název pozice, lokalitu/charakteristiky, kontaktní osobu, počet neposouzených, stupeň balíčku (PLATINUM/BRONZE/GOLD/SILVER), informaci o publikaci (do data / zbývá dní) a akci náhledu (lupa). Stránka obsahuje prázdný stav „Nemáte žádné aktivní nabídky“ a tlačítko `+ Nová nabídka`.


**Uživatelský průběh**
1. Vstup do `Nabídky` → výchozí záložka `Aktivní` → pokud účet nemá aktivní nabídky, zobrazí se prázdný stav „Nemáte žádné aktivní nabídky“ (jen záložky, hledání, `+ Nová nabídka`).
2. Přepnutí záložky `Neaktivní` / `Koncepty` → výpis odpovídající kategorie (Neaktivní = ukončená inzerce; Koncepty = rozpracované nabídky s datem vytvoření a akcemi).
3. Klik `Filtry` → otevře filtrační panel (dle textu filtry Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku); po zvolení se hodnoty zobrazí jako štítky s křížkem nad výpisem; klik na `×` štítek odebere; dle textu `Zrušit filtry` (na screenshotu není vidět).
4. Klik na lupu u karty → otevře `Náhled nabídky` (dle související stránky).
5. Klik `+ Nová nabídka` → založení nové nabídky (mimo tuto stránku).
6. Klik na štítek `1 nabídku` v oranžovém panelu `Blokované nabídky` (nebo přechod do blokovaných) → `Panel blokovaných nabídek` / seznam blokovaných nabídek (související stránka `vypis-panel-blokovanych`).
7. Klik na lupu (hledání) → hledání nabídek (mimo rozsah stránky).
8. Stránkování `>` / `<` mezi stránkami (`1 / 892`).


**Pravidla**
- Kategorie nabídek: Aktivní (běžící inzerce), Neaktivní (ukončená inzerce), Koncepty (rozpracované), Blokované (blokované nabídky vyžadující řešení – oranžový panel s počtem „Máte k řešení N nabídku“).
- Prázdný stav aktivní: „Nemáte žádné aktivní nabídky“.
- Aktivní nabídka nese štítek balíčku (PLATINUM/BRONZE/GOLD/SILVER) a štítek `do <datum> (<n> dní)`; neaktivní a koncepty jen datum `DD.MM.RRRR` bez balíčku; blokovaný náhled `zbývá <n> dní`.
- Vybrané filtry se zobrazují jako štítky s `×` nad výpisem; badge Aktivní se při blokaci mění (`1569/1`).
- Stránkování po 4 nabídkách na stránku (v mockupu „4 nabídky“ / karty 4).
- Kliknutím na kartu/lupu se otevře náhled nabídky.


**Rozpory**
- Text: „stránkováním a tlačítkem Načíst další“ vs. screenshoty: stránkování `< 1 / 892 >`, žádné `Načíst další`.
- Text: karta obsahuje „mzdové rozpětí“, „informaci o publikaci (Hotová nabídka, Vytvořeno, Aktualizováno)“ a „tři tečky pro možnosti“ – na screenshotu nic z toho není: je tam štítek balíčku (PLATINUM/BRONZE/GOLD/SILVER), štítek `do 16.12.2023 (26 dní)` / `16.12.2023` a jen lupa (bez tří teček).
- Text: „tlačítko Zrušit filtry“ – na screenshotu filtry jen jako štítky s `×`, tlačítko Zrušit filtry není.
- Text: kategorie Blokované = „seznam nabídek se stavem blokace“ – screenshot blokované ukazuje oranžový panel a běžné aktivní karty bez stavu `Blokovaná`; badge Aktivní je `1569/1` (neznámý význam, pravděpodobně 1 blokovaná navíc).
- Screenshot Koncepty: hlavička říká „4 nabídky“, ale viditelné jsou 3 karty; záložka říká 19.
- Text: Koncepty mají „akce“ (množné číslo) – screenshot má jen lupu.
- Počet „4 nabídky“ na stránce při stránkování 1/892 (892 stran × 4 = 3568, ale součet záložek 1569+569+19=2157) – mockup čísla nesedí.
- Lokalita „Německo, Belgie, Holansko“ – překlep (Holandsko) v mockupu.
- Chybí popis, jak přesně se otevírá panel blokovaných nabídek (klik na `1 nabídku`? nebo záložka?) a kde je tlačítko pro přechod na `Blokované` (na screenshotu není 4. záložka, jen oranžový panel).
- Text řadí „Blokované“ mezi kategorie vedle Aktivní/Neaktivní/Koncepty, ale UI ho řeší oranžovým panelem.


## Náhled nabídky (`business/nabidky-4To/nahled-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nahled-nabidky · důvěryhodnost: vysoká (ucelený text + 11 screenshotů; některé screenshoty jsou ale mockupy se zjevným duplicitním/placeholder obsahem a liší se v hlavičce/patičce od textu)

**Shrnutí**
Náhled nabídky je full modální okno otevírané ikonou lupy na kartě nabídky ve výpisu („Nabídky“ v Business prostředí). Vypadá stejně jako veřejný detail nabídky, který vidí uchazeč na veřejné stránce – jde o jednu sdílenou komponentu, nesmí vzniknout druhá verze. Slouží k rychlé kontrole nabídky (včetně rozpracovaného konceptu a blokované nabídky) bez opuštění výpisu. Dole v patičce má tlačítko „••• Možnosti“, které otevře akce podle stavu nabídky.


**Uživatelský průběh**
1. Uživatel je ve výpisu nabídek (karta nabídky ve výpisu) → klikne na ikonu lupy na kartě → systém otevře full modální okno s náhledem nabídky (stejná komponenta jako veřejný detail).
2. V náhledu se podle stavu nabídky zobrazí obsah a případný stavový proužek/banner:
   - Koncept → nevyplněné povinné položky červeně „Povinná položka“.
   - Aktivní → proužek s dobou inzerce („Nabídka je inzerovaná do … (Xdní)“) nebo poslední inzercí.
   - Blokovaná → červený banner s datem blokace, odkazem na důvody/řešení a odpočtem do automatického ukončení; pokud běží žádost o odblokování → oranžový banner „Nabídka byla odeslána ke schválení odblokování …“ s info o 48 hodinách a zákazem úprav; pokud bylo odblokování neschváleno → červený banner „Odblokování nabídky nebylo schváleno ke dni …“.
3. Uživatel klikne na odkaz „naleznete zde“ v banneru → přechod na důvody a řešení blokace (blíže nespecifikováno na této stránce).
4. Uživatel klikne na „••• Možnosti“ v patičce → otevře se okno s akcemi podle stavu nabídky (v tomto okně chybí položka „Náhled“).
5. Uživatel zavře náhled křížkem vpravo nahoře → návrat do výpisu nabídek.
6. Vývojová poznámka: náhled používá stejnou komponentu jako detail nabídky na veřejné stránce – nemá vzniknout druhá verze.


**Pravidla**
- Náhled je read-only zobrazení stejné komponenty jako veřejný detail nabídky (jediná verze komponenty).
- Bannery blokace se mění podle fáze procesu: blokováno / odesláno ke schválení / neschváleno; vždy obsahují odkaz na důvody a řešení.
- Odpočet „Zbývá 10 dní do automatického ukončení inzerce“ = po blokaci běží čas do automatického ukončení inzerce; při žádosti o odblokování se místo odpočtu zobrazí informace o 48hodinovém schvalování (a po dobu vyřízení nelze nabídku upravovat); po neschválení se zobrazí datum rozhodnutí, případně opět odpočet.
- Z náhledu otevřené „Možnosti“ neobsahují položku „Náhled“.


**Rozpory**
- Text v úvodu říká, že v hlavičce je vždy titulek „Náhled nabídky“, ale obr. 3 (koncept) má titulek „Náhled konceptu“.
- Text tabulky uvádí jazyky „Angličtina B2, Čeština B2, Němčina, Italština“, screenshoty zobrazují Čeština B2 a Angličtina B2 jako požadované (s úrovní) a Němčina/Italština jako výhodou bez úrovně.
- V náhledu jsou benefity duplicitně ve dvou sloupcích (zjevný mockup artefakt); v konceptu chybí sekce Benefity a jazyky.
- Screenshoty neukazují samotné okno „Možnosti“ (odkazují na stránku Možnosti podle stavu), ani cílovou stránku „důvody a řešení blokace“.
- Odkaz „naleznete zde“ je v textu popsán obecně; není jasné, zda vede na detail blokace, nebo na jinou stránku.
- Není popsáno, zda „Možnosti“ v patičce jsou dostupné i v konceptu (screenshoty konceptu tlačítko Možnosti mají).


## Stavy nabídky (`business/nabidky-4To/stavy-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-nabidky · důvěryhodnost: střední (text je stručný a v rozporu s tabulkou na stránce Stavy a pravidla i s tím, co je vidět na screenshotech výpisu; screenshoty ukazují jen 3 záložky výpisu, ne 4 stavy)

**Shrnutí**
Přehled čtyř stavů nabídky (Aktivní, Neaktivní, Koncept, Blokovaná) a toho, jaké akce jsou v každém stavu dostupné, včetně přechodů mezi stavy. Slouží jako stavový automat nabídky v Business sekci „Nabídky“. Screenshoty ukazují, jak se stavy projevují ve výpisu nabídek (záložky Aktivní / Neaktivní / Koncepty a varovný banner pro blokované nabídky).


**Uživatelský průběh**
1. Přihlášený uživatel otevře „ActiJobs - Nabídky“ → výpis se záložkami Aktivní / Neaktivní / Koncepty, počty, hledání (lupa) a „+ Nová nabídka“.
2. Přepnutí záložky → výpis zobrazí nabídky v daném stavu (Aktivní s badge a dobou inzerce; Neaktivní s datem; Koncepty jen název, kontaktní osoba, datum, lupa).
3. Klik na lupu na kartě → náhled nabídky.
4. Klik na tlačítko „Filtry“ → panel filtrů (viz stránka Filtry a hledání).
5. Klik na „+ Nová nabídka“ → nová nabídka (stránka formuláře).
6. Přechody stavů:
   - Koncept → Aktivní: vystavením inzerce (Inzerce).
   - Aktivní → Neaktivní: ukončením inzerce (Ukončení nabídky).
   - Neaktivní → Aktivní: opětovným vystavením inzerce.
   - Aktivní → Blokovaná: blokací administrátorem (Proces blokace).
   - Blokovaná → Aktivní: vyřízením žádosti o odblokování (Odblokování nabídky).
7. Blokovaná nabídka ve výpisu → banner „Blokované nabídky – Máte k řešení 1 nabídku“ → klik na odkaz → řešení blokace (blíže na stránce Proces blokace / Odblokování nabídky).


**Pravidla**
- Stav určuje dostupné akce (viz tabulka).
- Koncept nemá povinné položky vyplněné → Inzerovat je nedostupné.
- Blokovaná: akce Odblokovat nabídku jen s právem; bez práva jen Náhled, Upravit, Odpovědi.
- Blokace je vždy důsledek blokace administrátorem; odblokování je výsledek vyřízení žádosti o odblokování.


**Rozpory**
- Text tvrdí „Nabídka se může nacházet ve čtyřech stavech“, ale výpis má jen 3 záložky (Blokovaná není záložka, projevuje se bannerem „Blokované nabídky“ v Aktivní).
- Akce podle stavů zde: Aktivní „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit“; Neaktivní „Upravit, Inzerovat, Odpovědi, Kopírovat, Smazat“; Koncept „Upravit, Kopírovat, Smazat; Inzerovat nedostupné“; Blokovaná „Upravit, Odpovědi; Odblokovat nabídku“. To je v rozporu s tabulkou na stránce Stavy a pravidla (lišta akcí Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci a Koncept s tlačítkem Inzerovat).
- Formulace „Odblokovat nabídku“ (zde) vs „Odblokovat inzerci“ (Stavy a pravidla).
- Není vysvětleno, proč má Blokovaná jen akce Náhled/Upravit/Odpovědi a jak se liší od obrazovky úprav (na stránce Stavy a pravidla je lišta Náhled · Uložit · Odblokovat inzerci).
- Počty záložek (1569, 569, 19) a „1/892“ jsou vzorová data.


## Filtry a hledání (`business/nabidky-4To/filtry-a-hledani`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/filtry-a-hledani · důvěryhodnost: vysoká (text + 8 přehledných screenshotů modálů; drobné rozpory v popiscích/datech mockupu)

**Shrnutí**
Filtrování a hledání ve výpisu nabídek Business sekce. Filtry se otevírají modálním oknem „Filtry“ se čtyřmi filtrovacími poli (Kontaktní osoba, Inzertní profil, Typ inzerce, Typ úvazku) a tlačítkem „Zobrazit X nabídek“; hledání je samostatné modální okno „Hledání“ s polem pro fulltext podle pozice, adresy nebo lokality a výsledky seskupenými podle pozice se stavovými štítky.


**Uživatelský průběh**
1. Uživatel ve výpisu nabídek klikne na „Filtry“ → otevře se modál „Filtry“ se 4 poli a tlačítkem „Zobrazit X nabídek“.
2. Klik do pole „Kontaktní osoba“ → modál/seznam kontaktních osob (jméno, e-mail, telefon) → výběr osoby → hodnota se zobrazí jako štítek s křížkem.
3. Klik do pole „Inzertní profil“ → seznam inzertních profilů (KFC, Pizza HUT, Burger King + firma Amrest a.s.) → výběr → štítek s křížkem.
4. Klik do pole „Typ inzerce“ → seznam BRONZE / SILVER / GOLD / PLATINUM → výběr → štítek.
5. Klik do pole „Typ úvazku“ → seznam Plný úvazek / Zkrácený úvazek/Brigáda / Brigáda → výběr → štítek.
6. Klik na křížek u štítku → hodnota filtru se odebere (prázdné pole).
7. Klik na „Zobrazit X nabídek“ → aplikace filtrů na výpis; aktivní filtry se zobrazí jako štítky s křížkem v řádku pod záložkami; počet v tlačítku se mění podle výsledků („135 nabídek“).
8. Klik na lupu (hledání) ve výpisu → modál „Hledání“; zadání výrazu (např. „Kocou“) → výsledky seskupené podle pozice se stavovým štítkem (Aktivní / Neaktivní / Koncept); klik na X → zavření.


**Pravidla**
- Každý filtr má nejvýše jednu vybranou hodnotu zobrazenou jako štítek s křížkem (odebratelný).
- Počet v tlačítku „Zobrazit X nabídek“ odráží počet nabídek odpovídajících filtrům (mockup 135).
- Aplikované filtry se ve výpisu zobrazují jako řádek štítků s křížkem.
- Hledání vrací výsledky seskupené podle pozice (název pozice je nadpis skupiny) a u každé je stavový štítek (Aktivní/Neaktivní/Koncept).
- Prázdné hledání zobrazí modál bez výsledků; výsledky se objeví po zadání výrazu (screenshot „Kocou“).


**Rozpory**
- Label „Inzertní profil“ je oranžový (odlišný od ostatních černých labelů) – význam není vysvětlen (možná zvýraznění/placeholder chyba mockupu).
- V modálu „Kontaktní osoba“ mají všechny tři osoby e-maily s prefixem „frantisek.“ (mockup data), přestože jména jsou Karel/Adam – pravděpodobně kopírovaný placeholder.
- Text říká „tlačítko Zobrazit nabídky“, screenshoty mají dynamický počet „Zobrazit 135 nabídek“.
- Není popsáno, jak se chová filtr „Typ úvazku“ položka „Brigáda“ (oranžová) – zda je to jen vizuální odlišení nebo speciální hodnota.
- Není jasné, zda hledání „Hledání“ je nad všemi stavy (screenshot obsahuje Aktivní, Neaktivní i Koncept) nebo jen nad aktuální záložkou – screenshot ukazuje mix stavů v jednom výsledku, tedy hledání napříč stav.
- Chybí popis chování při nula výsledcích hledání a chování po aplikaci filtrů (reset, počet stránek).


## Nová nabídka – stránka (`business/nabidky-4To/nova-nabidka-stranka`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nova-nabidka-stranka · důvěryhodnost: vysoká (text + celostránkový screenshot `nova-cely-formular.png`; drobné rozdíly mezi názvy sekcí v textu a na screenshotu)

**Shrnutí**
Stránka pro vytvoření (a úpravu) nabídky na jedné dlouhé stránce. Formulář je rozdělen do devíti na sebe navazujících sekcí a dole je lišta s akcemi (Náhled, Uložit, Inzerovat; text zmiňuje i VIP Plus). Slouží k vyplnění všech parametrů pracovní nabídky, uložení konceptu, náhledu a přechodu k inzerci. Průvodce krok za krokem je odložen na upgrade (viz Průvodce (upgrade)).


**Uživatelský průběh**
1. Uživatel ve výpisu nabídek klikne na „+ Nová nabídka“ → otevře se prázdný formulář na jedné stránce s 9 sekcemi a lištou akcí (Náhled / Uložit / Inzerovat).
2. Uživatel postupně vyplňuje sekce shora dolů (Základní údaje → Kde se práce vykonává → Popis nabídky → Nastavení a parametry práce → Vzdělání a praxe → Znalost jazyků → Řidičské oprávnění → Nabízená mzda a benefity → Inzerent a kontakt).
3. Uživatel klikne na „Náhled“ → otevře se náhled nabídky (u konceptu červeně „Povinná položka“ u nevyplněných povinných polí).
4. Uživatel klikne na „Uložit“:
   - Pokud nejsou vyplněné povinné položky → modál „Povinné položky“ s textem „Pro uložení nabídky je nutné vyplnit tyto povinné položky“ a seznamem chybějících položek (viz Modální okna).
   - Pokud jde o novou nabídku → modál „Uložit do konceptů“ („Opravdu si přejete uložit tuto nabídku do konceptů?“), tlačítka Zrušit / Uložit.
   - Po úspěšném uložení → potvrzení „Změny byly uloženy“ (Zavřít / Přejít na výpis).
   - Při selhání → modál „Chyba: (0x200B)“ / „Ukládání nabídky selhalo“ s tlačítkem Opakovat.
   - Tlačítko Uložit je nedostupné (zašedlé), pokud nebyly provedeny žádné změny (popisek „Nebyla udělána žádná změna od posledního uložení uživatelem“).
5. Uživatel klikne na „Inzerovat“ → pokud chybí povinné položky, modál „Povinné položky“ s „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“ (Profese, Kde se práce vykonává, Mzda); jinak modál „Inzerovat“ – „Opravdu si přejete přejít na výběr inzerce?“ se Zrušit / Uložit a přejít → výběr inzerce.
6. Uživatel opustí stránku s neuloženými změnami → modální potvrzení „Odejít ze stránky“: „Opravdu si přejete odejít ze stránky? Všechna neuložená data budou ztracena“ (Odejít / Zůstat). Bez změn se okno nezobrazí.
7. V blokované nabídce (s právem požádat o odblokov …


**Pravidla**
- Povinné položky musí být vyplněné před uložením i před inzercí – různé seznamy povinných položek před uložením (Název pozice, Kontaktní osoba) a před inzercí (Profese, Kde se práce vykonává, Mzda) – viz Modální okna.
- Dostupnost tlačítek se řídí stavem nabídky – viz Stavy a pravidla.
- Uložit je nedostupné, pokud nebyly provedeny žádné změny.
- Při odchodu ze stránky s neuloženými změnami se zobrazí potvrzení „Všechna neuložená data budou ztracena“.
- Uložení může selhat (kód chyby 0x200B) → nabídne Opakovat.
- Při odchodu bez změn se potvrzení nezobrazí a přejde se rovnou na výběr inzerce (viz Modální okna).


**Rozpory**
- Chybí tlačítko „VIP Plus“ na screenshotu celého formuláře (text ho uvádí jako akci); není jasné, zda je samostatné, nebo jen v jiném stavu/úpravě.
- Odlišné názvy sekcí mezi textem a screenshotem (Vzdělání a praxe vs Vzdělání a praxe uchazeče; Jazyky vs Znalost jazyků; Řidičské oprávnění a vozidlo uchazeče vs Řidičské oprávnění; Mzda a benefity vs Nabízená mzda a benefity).
- „Nová nabídka – stránka“ popisuje zároveň „úpravu“? Text řeší jen novou nabídku, ale lišta akcí se mění podle stavu (Aktivní → Zvýhodnit, Blokovaná → Odblokovat inzerci) – řešeno na stránce Stavy a pravidla.
- Na screenshotu je u „Benefity“ zkomolený placeholder („Brainstorm na prezentaci atp.“) – mockup.
- „V Inzerent a kontakt“ screenshot ukazuje selecty Inzerent/Kontaktní osoba a Způsob kontaktu; stránka „Inzerent a kontakt“ v batchi není, podrobnosti jinde.
- Chybí popis chování validace přímo v polích (inline chyby) vs jen souhrnný modál povinných položek.


## Základní údaje (`business/nabidky-4To/zakladni-udaje`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zakladni-udaje · důvěryhodnost: vysoká (text + 9 přehledných screenshotů; známé mockup překlepy a duplicitní podoby dialogu Profese)

**Shrnutí**
První sekce formuláře Nová nabídka – obsahuje název pozice (povinný, limit 65 znaků) a profesi (povinná, až 5 profesí). Profese se vybírají v modálním dialogu „Profese“ buď procházením kategorie → podkategorie → profese (checkboxy), nebo fulltextovým hledáním, které zobrazuje jen profese. Zobrazené „Zařazení nabídky“ ukazuje cestu kategorií k vybrané profesi.


**Uživatelský průběh**
1. Uživatel otevře Novou nabídku → v sekci Základní údaje vyplní „Název pozice *“ (počítadlo průběžně počítá znaky do 65; při překročení limit nedovolí / neošetřeno popisem).
2. Klik do pole „Profese *“ → otevře se dialog „Profese“ se seznamem kategorií a vyhledáváním.
3. Varianta procházení: klik na kategorii (např. „Doprava“) → zobrazí se podkategorie a profese; klik na podkategorie (např. „Dispečeři dopravy“) → profese s checkboxy; zaškrtnutí profese → „Dispečer lodní dopravy“; klik „Hotovo“ → vybraná profese se přidá jako štítek do pole Profese; klik „Zpět“ → návrat na vyšší úroveň.
4. Varianta hledání: do vyhledávacího pole zadá výraz (např. „Specia“) → zobrazí se pouze profese (žádné kategorie) s počty v závorkách a checkboxy; klik „Hotovo“ → přidání vybraných profesí.
5. Hledání bez výsledku (např. „Specialistík“) → text „Vašemu vyhledávanému výrazu neodpovídá žádná položka“ + tlačítko „Smazat“ (vymazání výrazu) + Hotovo.
6. Přidání další profese: klik „+ Přidat další“ → znovu dialog Profese; vybrané profese se zobrazují jako štítky s křížkem; klik na křížek → odebrání profese; max 5 (počítadlo 1/5).
7. Po výběru se pod polem zobrazí „Zařazení nabídky“ s cestou kategorií k profesi (např. Gastronomie a pohostinství › Kuchaři a Kuchařky › Kuchař/ka).
8. Uživatel pokračuje další sekcí („Kde se práce vykonává“).


**Pravidla**
- Název pozice je povinný; počítadlo ukazuje počet znaků (limit 65).
- Profese je povinná; lze vybrat až 5 profesí (počítadlo 1/5) a přidávat další tlačítkem „+ Přidat další“.
- Při procházení strukturou se zobrazují profese i kategorie, ale kategorie nelze vybrat – slouží jen k navigaci (poznámka v Originalu).
- Při hledání se zobrazují pouze profese (poznámka v Originalu).
- Zařazení nabídky zobrazuje cestu kategorií až k vybrané profesi.
- Počty v závorkách u výsledků hledání (např. 65, 5, 0) jsou vzorová data.


**Rozpory**
- Text v poznámkách zmiňuje překlep v mockupu „Základní útaje“ (v exportu/screenshotu je vidět „Základní údaje“).
- Text v poznámkách zmiňuje překlep „Dipečer lodní dopravy“ v popisu kategorie (screenshot kategorie Doprava ukazuje drobný popis; na contact sheetu je „Dipečer“ zmíněn jen v poznámkách, obr. 4 popis nečitelný).
- Poznámka „Skrytý text – v podkladech je Znalost cizých jazyků (cizích), v exportu se nezobrazuje“ – nesouvisí přímo s obrázkem.
- Tlačítko „Smazat“ v dialogu bez výsledku vs „Přidat jako klíčové slovo“ v Hledání na Public – zadání říká sjednotit (rozpor v UX mezi Business a Public).
- V obr. 8 se dvakrát opakuje „Specialista doručovacích služeb“ s různými počty (65 / 5) – pravděpodobně mockup duplicita.
- Není popsáno, co se stane při pokusu přidat 6. profesi (limit 5) – jen počítadlo.


## Kde se práce vykonává (`business/nabidky-4To/kde-se-prace-vykonava`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kde-se-prace-vykonava · důvěryhodnost: vysoká (podrobný text + 13 screenshotů modálů a variant; v mockupu se objevují poznámky „???“ a náznaky budoucích voleb)

**Shrnutí**
Sekce formuláře Nová nabídka, kde se volí místo výkonu práce. Podle charakteru práce se nabízí tři režimy: Práce na pravidelném pracovišti (s adresou a volitelnými doplňky práce z domova / částečného cestování), Práce z domova (bez adresy) a Práce vyžaduje cestování (státy/lokality, kam bude uchazeč cestovat). Součástí je i volba „Kde hledáte uchazeče“ (v okolí adresy, nebo podle lokalit výkonu práce), která určuje, kde se nabídka zobrazí uchazečům.


**Uživatelský průběh**
1. V Nové nabídce klik na select „Kde se práce vykonává ( místo práce ) *“ („- Vyberte místo práce -“) → otevře se modál „Kde se práce vykonává“ se třemi volbami.
2. Volba „Práce na pravidelném pracovišti“ → formulář zobrazí „Ulice a číslo *“ (země + adresa), checkbox „V inzerátu nezobrazovat celou adresu“ (jen VIP), přepínač „Možnost práce z domova“ (po zapnutí radio částečná/plná práce z domova) a přepínač „Částečně vyžaduje cestování / práci s klienty v terénu“.
3. Volba „Práce z domova“ → formulář zobrazí jen výběr „Práce z domova“, adresa se nezadává.
4. Volba „Práce vyžaduje cestování“ → formulář zobrazí „Kam bude uchazeč cestovat / Kde bude pracovat s klienty *“ s tlačítky „+ Přidat stát“ a „+ Přidat lokalitu“.
5. Klik „+ Přidat stát“ → modál „Přidat stát“ se seznamem zemí a vyhledáváním → výběr státu → potvrzovací karta „Přejete si přidat tento stát?“ s varováním „Podřízené administrativní celky budou smazány“ a výčtem dotčených celků → „Zrušit“ (zpět) nebo „Přidat“ (přidá štítek státu; podřízené celky smaže).
6. Klik „+ Přidat lokalitu“ → modál „Přidat lokalitu“ → výběr země (select s vlajkou) + seznam lokalit (nebo vyhledávání výrazem, např. „Plaňany“) → výběr lokality → potvrzení „Přejete si přidat tuto lokalitu?“ s varováním „Nadřazený administrativní celek bude smazán“ → Zrušit / Přidat.
7. Přidáním států/lokalit se vytvoří štítky s křížkem (X) v oddíle „Kam bude uchazeč cestovat…“; klik na X → odebrání.
8. Uživatel zvolí v „Kde hledáte uchazeče *“ buď „V okolí "místa časté docházky"“ → zadá adresu (země + adresa, placeholder Kaprova 14, Praha1) a případně zaškrtne „V inzerátu nezobrazovat celou adresu…“; nebo „Podle lokalit výkonu práce“ → zobrazí se „Vybrané lokality a okolí“ se seznamem lokalit a přepínači pro zapnutí/vypnutí jednotlivých lokalit (příkla …


**Pravidla**
- Pole Kde se práce vykonává je povinné.
- U pravidelného pracoviště je povinná adresa (ulice a číslo).
- U cestování lze kombinovat státy a lokality; systém doplňuje podřízené administrativní celky.
- Při přidání státu se smažou podřízené administrativní celky (varování v potvrzení); při přidání lokality se smaže nadřazený administrativní celek (varování v potvrzení).
- Volba Kde hledáte uchazeče určuje, kde se nabídka zobrazí – buď v okolí adresy, nebo podle vybraných lokalit (s přepínači pro jednotlivé lokality).
- Validace musí hlídat vazby země → kraj → okres a mazání podřízených celků při změně (poznámka pro vývoj).
- Skrytí celé adresy jen pro VIP členství (pravidelné pracoviště); u „v okolí“ checkbox skrytí adresy s poznámkou ??? (mockup).


**Rozpory**
- V obr. 11 je text checkboxu s „???“ („zobrazí se pouze město nebo jeho čtvrť) ???“) – nedokončené zadání.
- V obr. 11 jsou šedé nápovědné řádky (Řidič/Místo častého návratu/Obchodní zástupce…) nejasné – vypadají jako vysvětlivky/placeholder, ne finální volby.
- V příkladu 1 (obr. 12) je v „Kam bude uchazeč cestovat“ Rakousko, ale ve „Vybrané lokality a okolí“ Česká Republika (text to tak popisuje jako „vybraný stát Rakousko a lokalita Česká Republika“) – může být mockup nekonzistence.
- Text u „V okolí místa časté docházky“ říká „Volitelně lze skrýt přesnou adresu v inzerátu“; screenshot má checkbox s otazníky a odlišnou formulací než u pravidelného pracoviště („celou adresu“ vs „celou adresu (zobrazí se pouze město nebo jeho čtvrť)“).
- V obr. 13 jsou u „Vybrané lokality a okolí“ zobrazeny jen Jihomoravský a Zlínský kraj, přestože stát Rakousko je nahoře – Rakousko se v seznamu vybraných lokalit neobjevuje; není jasné, zda stát bez lokalit nestačí.
- Modul místa práce je „stejný jako na veřejné části“ – na této stránce není popsáno, jak přesně se přebírá.


## Nastavení a parametry práce (`business/nabidky-4To/nastaveni-a-parametry-prace`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/nastaveni-a-parametry-prace · důvěryhodnost: vysoká (text + 7 screenshotů včetně vyplněného příkladu; odlišné názvy/labely mezi sekcí a plným formulářem)

**Shrnutí**
Sekce formuláře Nová nabídka, která nastavuje pracovní úvazek (s dynamickým polem počtu hodin), smluvní vztah, směnnost a organizaci práce, vhodnost práce pro skupiny uchazečů a zajištěné ubytování. Většina voleb je vícevýběrová v modálních checkbox/radio seznamech, úvazek a ubytování jsou přímo ve formuláři.


**Uživatelský průběh**
1. V Nové nabídce v sekci Nastavení a parametry práce uživatel vybere „Pracovní úvazek *“: „Plný úvazek“ → pole počtu hodin se skryje; „Částečný úvazek/Brigáda“ → objeví se povinné „Počet odpracovaných hodin *“ se suffixem „za měsíc“.
2. Klik na pole „Smluvní vztah *“ → modál „Smluvní vztah“ s checkboxy Pracovní smlouva / IČO/Živnostenský list / Dohoda → zaškrtnutí jedné/více → „Hotovo“ → vybrané hodnoty se zobrazí jako štítky s křížkem.
3. Klik na pole „Směnnost a organizace práce *“ → modál se třemi skupinami (Organizace práce / Organizace směn / Směny) → zaškrtnutí více položek → „Hotovo“ → štítky s křížkem.
4. Klik na pole „Práce vhodná i pro“ → modál s checkboxy cílových skupin → zaškrtnutí více → „Hotovo“ → štítky.
5. Klik na select „Zajištěné ubytování“ → modál s radio volbami Ne / Zajištěné a nehrazené / Zajištěné a hrazené / Zajištěné a částečně hrazené → výběr → hodnota v selectu (výchozí Ne).
6. Klik na křížek u štítku → odebrání hodnoty z výběru.
7. Uživatel pokračuje další sekcí (Vzdělání a praxe).


**Pravidla**
- Povinné je Pracovní úvazek a Smluvní vztah.
- Počet odpracovaných hodin je povinný pouze u částečného úvazku (dynamické zobrazení pole podle volby úvazku).
- U smluvního vztahu, směnnosti a vhodnosti lze vybrat více položek (ukládají se jako seznam hodnot – chips).
- Zajištěné ubytování je nepovinné, výchozí hodnota je Ne.
- Hodnoty musí odpovídat číselníkům (poznámka pro vývoj).


**Rozpory**
- V plném formuláři (stránka Nová nabídka – stránka, screenshot nova-cely-formular.png) je pole nazvané „Směnnost a styl práce“ s placeholderem „Flexibilní pracovní doba, Noční provoz, Možnost napracovat hodiny, Práce o víkendu/svátcích atp.“ a „Práce vhodná i pro“ s placeholderem „Studenti, Důchodci, OZP atp.“ – tedy starší/jiné názvy a popisy než na této stránce („Směnnost a organizace práce“, přesné číselníkové hodnoty). Rozpor mezi mockupy.
- Sekce „Zajištěné ubytování“ nemá v modálu tlačítko Hotovo (radio výběr), není popsáno, zda se zavírá kliknutím na volbu nebo X.
- Text „Pravidla“ neříká, zda je pole „Směnnost a organizace práce“ povinné (v screenshotu má hvězdičku *, ale pravidla uvádějí jako povinné jen Pracovní úvazek a Smluvní vztah). Rozpor/nejasnost.
- „Práce vhodná i pro“ je označeno bez hvězdičky, ale v plném formuláři sekce „Nastavení a parametry práce *“ má hvězdičku celá – není jasné, které podpole je povinné.
- Validace čísla hodin (rozsah, max) není specifikována.


## Vzdělání a praxe (`business/nabidky-4To/vzdelani-a-praxe`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vzdelani-a-praxe · důvěryhodnost: vysoká (text + 3 screenshoty: výchozí stav, modál vzdělání, vybraný stav; drobný rozdíl v názvu sekce mezi textem a screenshotem)

**Shrnutí**
Sekce formuláře Nová nabídka určující požadované minimální vzdělání (povinné, výběr z modálního seznamu) a minimální délku praxe (nepovinné, segmentované tlačítka, výchozí „Nezáleží“). Obě hodnoty se zobrazují v náhledu nabídky v části „Znalosti a zkušenosti“.


**Uživatelský průběh**
1. V Nové nabídce se uživatel dostane do sekce Vzdělání a praxe → „Požadované minimální vzdělání *“ je prázdné (placeholder „- Vyberte požadované vzdělání -“), praxe výchozí „Nezáleží“.
2. Klik na pole „Požadované minimální vzdělání *“ → otevře se modál „Minimální vzdělání“ se seznamem 9 úrovní.
3. Výběr řádku (např. „Výuční list + maturitní nástavba“) → hodnota se propíše do pole.
4. Volba délky praxe kliknutím na segment (Nezáleží / 3 měsíce / 6 měsíců / 1 rok / 3 roky / 5 let) → vybraný segment se zvýrazní teal rámečkem.
5. Hodnoty se později zobrazí v náhledu v části „Znalosti a zkušenosti“ (Vzdělání jako štítek, Minimální praxe jako štítek).
6. Uživatel pokračuje další sekcí (Znalost jazyků).


**Pravidla**
- Vzdělání je povinné, praxe je nepovinná.
- Výchozí hodnota praxe je Nezáleží.
- Vzdělání i praxe se zobrazují v náhledu nabídky v části „Znalosti a zkušenosti“.
- Vzdělání lze vybrat jen jednu hodnotu (select + seznam bez checkboxů); praxe je jednoduchý výběr jednoho segmentu.


**Rozpory**
- Text v nadpisu i popisu používá „Vzdělání a praxe“, screenshot karty má „Vzdělání a praxe uchazeče“ (a plný formulář také). Drobný rozpor v názvu sekce.
- Modál „Minimální vzdělání“ nemá potvrzovací tlačítko – není přímo ze screenshotu potvrzeno, zda klik na řádek rovnou vybere a zavře, nebo zda je potřeba jiná akce.
- Není popsáno, zda se výběr vzdělání dá zrušit/vymazat (žádné X v selectu na screenshotu).


## Znalost jazyků (`business/nabidky-4To/znalost-jazyku`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/znalost-jazyku · důvěryhodnost: vysoká (text + 6 screenshotů; v mockupu známé chyby – duplicitní A2 místo A1, otazníky v popisu, překlepy)

**Shrnutí**
Sekce formuláře Nová nabídka, která určuje vztah k češtině (povinná volba: požadujeme / nepožadujeme / výhodou / jako jeden z možných jazyků) a další jazyky rozdělené do tří skupin: Požadované jazyky, Alespoň jeden z jazyků a Jazyky výhodou. Ke každému jazyku se zadává úroveň (C2–A2). Slouží k vyjádření jazykových požadavků nabídky a zobrazuje se v náhledu.


**Uživatelský průběh**
1. V Nové nabídce v sekci Znalost jazyků uživatel klikne na „Čeština *“ (výchozí „- Vybrat -“) → modál „Čeština“ s volbou vztahu.
2. Výběr vztahu: Požadujeme / Nepožadujeme / Výhodou / Jako jeden z možných jazyků → pokud je potřeba úroveň, otevře se modál „Úroveň jazyku“ s C2–A2 → výběr úrovně (tlačítko Zpět pro návrat).
3. Po nastavení češtiny se zobrazí oddíly „Požadované jazyky“, „Alespoň jeden z jazyků“ a „Jazyky výhodou“ s add-inputy „+ Angličtina, Němčina ...“.
4. Klik na add-input v oddíle → modál „Jazyk“ (vyhledávací pole + seznam jazyků) → výběr jazyka → výběr úrovně (C2–A2) → jazyk se zobrazí jako štítek s názvem a úrovní.
5. Přidání dalšího jazyka do „Alespoň jeden z jazyků“: s jediným jazykem (např. Angličtina) se zobrazí oranžové varování „Pokud nepřidáte další jazyk bude Angličtina přesunuta do požadovaných jazyků“. Po přidání druhého jazyka varování zmizí; pokud zůstane jen jeden, systém ho automaticky přesune do Požadovaných jazyků.
6. Křížek (X) na štítku → odebrání jazyka.
7. Uživatel pokračuje další sekcí (Řidičské oprávnění).


**Pravidla**
- Čeština je povinná volba vztahu (požadujeme / nepožadujeme / výhodou / jeden z možných).
- Ke každému jazyku se zadává úroveň (C2 až A2).
- „Alespoň jeden z jazyků“ musí obsahovat alespoň dva jazyky, jinak se poslední přesune do požadovaných.
- Jazyky výhodou nejsou podmínkou, pouze zvýhodňují uchazeče; zadávají se stejně (výběr jazyka + úroveň).
- Poznámka pro vývoj: v mockupu je u úrovní dvakrát A2 („A2 – Mírně pokročilý“ a „A2 – Začátečník“) – jedna z hodnot má být A1; dále překlepy „Alespoń“ a „cizých“ v podkladech.


**Rozpory**
- Duplicitní úroveň „A2 – Mírně pokročilý“ a „A2 – Začátečník“ – dle poznámky má být jedna A1 (mockup chyba).
- Popis volby „Jako jeden z možných jazyků“ v modálu končí „???“ (nedokončený text).
- V obr. 4 je v Požadovaných jazycích Bulharština, v obr. 6 Čeština (mockup nekonzistence); text obou variant zmiňuje.
- Text pravidla říká „Ke každému jazyku se zadává úroveň (C2 až A2)“, ale rozsah má být C2–A1 (A2 je v mockupu dvakrát).
- V náhledu (stránka Náhled nabídky) jsou „Jazyky výhodou“ zobrazeny bez úrovně (jen Němčina, Italština), zatímco zde se ke každému jazyku zadává úroveň – není jasné, zda se úroveň u výhod zobrazuje.
- Modál „Úroveň jazyku“ má tlačítko „Zpět“ místo „Hotovo“ – není popsán návrat/validace.
- Překlepy v podkladech: „Alespoń“, „cizých“ (mimo screenshoty).


## Řidičské oprávnění a vozidlo uchazeče (`business/nabidky-4To/ridicske-opravneni-a-vozidlo-uchazece`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ridicske-opravneni-a-vozidlo-uchazece · důvěryhodnost: vysoká (text + 5 přehledných screenshotů; číselník ŘP míchá skupiny oprávnění a druhy vozidel = mockup)

**Shrnutí**
Sekce formuláře Nová nabídka určující požadované řidičské oprávnění (více položek jako štítky), volbu „Požadujeme profesní průkaz způsobilosti řidiče“ (nezávislý checkbox) a nároky na vlastní vozidlo uchazeče (Nepožadujeme / Požadujeme / Může využívat vlastní vozidlo) včetně možných druhů vozidla. Hodnoty se vybírají v modálních seznamech s checkboxy (oprávnění, druhy vozidel) a radio seznamu (vlastní vozidlo).


**Uživatelský průběh**
1. V Nové nabídce v sekci Řidičské oprávnění uživatel klikne na pole „Požadované řidičské oprávnění“ („A, B, C1 atp.“) → modál „Řidičské oprávnění“ s checkboxy.
2. Zaškrtnutí jedné/více položek → „Hotovo“ → vybrané položky se zobrazí jako štítky s křížkem; tlačítkem „+ Přidat další“ lze otevřít modál znovu a přidat další.
3. Volitelně zaškrtne checkbox „Požadujeme profesní průkaz způsobilosti řidiče“ (nezávislé na skupině oprávnění).
4. Klik na select „Vlastní vozidlo uchazeče“ (výchozí Nepožadujeme) → modál s radio volbami Nepožadujeme / Požadujeme / Může využívat vlastní vozidlo → výběr.
5. Pokud je zvolen vztah k vlastnímu vozidlu (např. „Požadujeme“ / „Může využívat vlastní vozidlo“), zobrazí se pole „Možné druhy vozidla“ → klik → modál „Druhy vozidel“ s checkboxy → výběr (např. „Osobní auto (jakékoliv)“) → „Hotovo“ → štítek s křížkem.
6. Klik na X u štítku → odebrání položky.
7. Uživatel pokračuje další sekcí (Nabízená mzda a benefity).


**Pravidla**
- Oprávnění i druhy vozidla lze kombinovat (štítky s křížkem).
- Profesní průkaz je samostatná volba nezávislá na skupině oprávnění.
- Možné druhy vozidla se zadávají podle zvoleného vztahu k vlastnímu vozidlu.
- Hodnoty oprávnění a druhů vozidel musí odpovídat číselníkům (poznámka pro vývoj).
- V mockupu je překlep „způsobolosti“ (správně „způsobilosti“).


**Rozpory**
- Číselník „Řidičské oprávnění“ v modálu míchá skutečné skupiny ŘP (A, B, BE) s druhy vozidel (Osobní auto Střední/Vyšší třída, Pickup, Dodávka, Pickup/Dodávka, Nákladní auto…, Kamion) – pravděpodobně mockup chyba; text to popisuje stejně jako screenshot, takže rozpor není mezi textem a obrázkem, ale v návrhu číselníku.
- Text možnosti uvádí „A – Motocykly, B – Osobní vozidla, BE – Osobní vozidla + přípojné vozidlo, Osobní auto (Střední třída)…“ stejně jako screenshot (bez interpunkce „A - Motocykly“).
- V náhledu je štítek „Skupina B / Osobní automobil“, což neodpovídá hodnotám číselníku zde („B - Osobní vozidla“) – mockup.
- Není popsáno, při které z voleb „Vlastní vozidlo uchazeče“ se pole „Možné druhy vozidla“ přesně zobrazí (screenshot vyplněného příkladu má „Požadujeme“; logicky asi Požadujeme a Může využívat vlastní vozidlo, ne Nepožadujeme).
- Modál „Vlastní vozidlo uchazeče“ bez tlačítka Hotovo (radio výběr).
- Překlep „způsobolosti“ v mockupu.


## Modální okna (`business/nabidky-4To/modalni-okna`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okna · důvěryhodnost: vysoká (text + 8 přesných screenshotů všech modálů; drobné rozdíly v nadpisu/patičce mezi textem a screenshotem)

**Shrnutí**
Přehled modálních oken, která se zobrazují při ukládání, inzerci, odchodu ze stránky a chybách na stránce nabídky. Všechna mají stejnou hlavičku s názvem a zavíracím tlačítkem (teal kolečko s X) a patičku s akčními tlačítky. Pokrývají potvrzovací dialogy (odejít, uložit do konceptů, inzerovat, uložit změny a pokračovat na odblokování), seznamy chybějících povinných položek, potvrzení úspěšného uložení a chybový stav ukládání.


**Uživatelský průběh**
1. Uživatel na stránce nabídky s neuloženými změnami opustí stránku → modál „Odejít ze stránky“ („Všechna neuložená data budou ztracena“) → „Odejít“ (opustí stránku) / „Zůstat“ (setrvá) / X (zavře). Bez změn se modál nezobrazí.
2. Uživatel klikne na „Uložit“ a chybí povinné položky → modál „Povinné položky“ s textem „Pro uložení nabídky je nutné vyplnit tyto povinné položky“ a seznamem (Název pozice, Kontaktní osoba) → „Ok“ → návrat do formuláře.
3. Uživatel klikne na „Inzerovat“ a chybí povinné položky → modál „Povinné položky“ s textem „Pro inzerci nabídky je nutné vyplnit tyto povinné položky“ a seznamem (Profese, Kde se práce vykonává (Místo práce), Mzda) → „Ok“.
4. Uložení nové nabídky jako konceptu → modál „Uložit do konceptů“ („Opravdu si přejete uložit tuto nabídku do konceptů?“) → „Zrušit“ / „Uložit“.
5. Po úspěšném uložení → modál „Uložit změny“ se zelenou fajfkou a „Změny byly uloženy“ → „Zavřít“ (zůstane) / „Přejít na výpis“.
6. U blokované nabídky s právem na odblokování po kliknutí na uložení → modál „Uložit změny“ („Opravdu si přejete uložit změny a pokračovat na odblokování nabídky?“) → „Zrušit“ / „Pokračovat“ → Odblokování nabídky.
7. Při selhání ukládání → modál „Chyba: (0x200B)“ s „Ukládání nabídky selhalo“ → „Opakovat“ (znovu zkusí uložit).
8. Uživatel klikne na „Inzerovat“ se všemi povinnými položkami → modál „Inzerovat“ („Opravdu si přejete přejít na výběr inzerce?“) → „Zrušit“ / „Uložit a přejít“ → výběr inzerce.


**Pravidla**
- Všechna modální okna mají stejnou hlavičku s názvem a zavíracím tlačítkem X.
- „Odejít ze stránky“ se nezobrazí, pokud uživatel neprovedl žádnou změnu; přejde se rovnou na výběr inzerce.
- Seznam povinných položek před uložením je jiný než před inzercí (před uložením: Název pozice, Kontaktní osoba; před inzercí: Profese, Kde se práce vykonává (Místo práce), Mzda). Povinné položky se kontrolují před každou akcí zvlášť.
- Modál „Uložit změny a pokračovat na odblokování“ jen pro blokovanou nabídku s právem požádat o odblokování.
- Po úspěšném uložení je nabídnuto pokračování „Přejít na výpis“.
- Chybový stav ukládání nese kód chyby (0x200B) a umožňuje opakování.


**Rozpory**
- Text u „Chyba ukládání“ popisuje nadpis „Chyba ukládání“, ale screenshot má titulek „Chyba: (0x200B)“ – rozdíl v názvu (obsahově stejné).
- Text u „Odejít ze stránky“ uvádí tlačítka „Odejít a Zůstat“ (potvrzuje screenshot); pravidlo říká, že bez změn se okno nezobrazí a přejde se rovnou na výběr inzerce – není popsáno, na jakou konkrétní akci (zda jen u Inzerovat, nebo i u jiných odchodů).
- Není uvedeno, která pole tvoří úplný seznam povinných položek před uložením vs před inzercí (screenshoty ukazují jen příklad dvou/tří položek; na stránce Stavy a pravidla se mluví i o kontrole před zvýhodněním).
- Není popsáno chování X u potvrzovacích modálů (zda = Zrušit/Zůstat).
- Chybí modál pro úspěšné uložení konceptu vs změn (screenshot „Změny byly uloženy“ je společný).
- Není popsán modál při chybě inzerce/odblokování, jen ukládání.


## Stavy a pravidla (`business/nabidky-4To/stavy-a-pravidla`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/stavy-a-pravidla · důvěryhodnost: střední (jasný text a tabulka, ale bez jediného obrázku; v rozporu s textem na stránce Stavy nabídky ohledně akcí a dostupnosti Inzerovat u Konceptu)

**Shrnutí**
Stránka popisuje lištu akcí na stránce nabídky podle jejího stavu (Nová, Aktivní, Neaktivní, Koncept, Blokovaná) – tlačítka jsou prý v každém stavu stejná, mění se jen dostupnost a to, co se po stisknutí otevře. Doplňuje pravidla pro tlačítko Uložit (dirty-state), oddělené kontroly povinných položek před uložením, inzercí a zvýhodněním, chování u blokované nabídky a omezení u typu inzerce PLATINUM. Screenshoty nejsou – odkazuje na stránku Modální okna.


**Uživatelský průběh**
1. Uživatel otevře nabídku ve stavu Nová → lišta akcí „Náhled · Uložit · Inzerovat“.
2. Klik na „Uložit“:
   - pokud chybí povinné položky → modál „Povinné položky“ (seznam pro uložení) → Ok;
   - pokud jde o novou nabídku → „Uložit do konceptů“ → potvrzení;
   - při selhání → „Chyba: (0x200B)“ s Opakovat.
3. Klik na „Inzerovat“ → pokud chybí povinné položky, modál „Povinné položky“ (seznam pro inzerci) → Ok; jinak potvrzení „Inzerovat“ („Opravdu si přejete přejít na výběr inzerce?“) → výběr inzerce.
4. Nabídka ve stavu Aktivní → lišta „Náhled · Uložit · Zvýhodnit“ → klik na „Zvýhodnit“ zkontroluje povinné položky před zvýhodněním a přejde na zvýhodnění inzerce; pokud je typ inzerce PLATINUM, je „Zvýhodnit“ nedostupné (maximální typ).
5. Nabídka ve stavu Neaktivní → lišta „Náhled · Uložit · Inzerovat“ → inzerce po kontrole povinných položek a potvrzení.
6. Nabídka ve stavu Koncept → lišta „Náhled · Uložit · Inzerovat“ → pro uložení konceptu stačí název pozice; pro inzerci kontrola povinných položek a uložení změn.
7. Nabídka ve stavu Blokovaná → nad lištou banner s důvodem blokace; lišta „Náhled · Uložit · Odblokovat inzerci“ → po uložení (s potvrzením „Uložit změny a pokračovat na odblokování“) → Odblokování nabídky.
8. Po úspěšném uložení v libovolném stavu → potvrzení „Změny byly uloženy“ s tlačítky Zavřít / Přejít na výpis.
9. Pokud uživatel neprovedl žádnou změnu → tlačítko Uložit je zašedlé s popiskem „Nebyla udělána žádná změna od posledního uložení uživatelem“.


**Pravidla**
- Uložit je dostupné jen při změně. Bez změny je tlačítko zašedlé s popiskem „Nebyla udělána žádná změna od posledního uložení uživatelem“.
- Povinné položky se kontrolují před každou akcí zvlášť – jiný seznam chybí před uložením, před inzercí a před zvýhodněním.
- Po úspěšném uložení se zobrazí potvrzení „Změny byly uloženy“ s volbou Přejít na výpis.
- U blokované nabídky se nad lištou zobrazuje banner s důvodem blokace a po uložení se pokračuje na odblokování.
- U typu inzerce PLATINUM je Zvýhodnit nedostupné – nabídka už je na maximálním typu.
- Pro uložení konceptu stačí název pozice (poznámka v tabulce u stavu Koncept).


**Rozpory**
- Rozpor se stránkou `Stavy nabídky`: ta uvádí pro Koncept „Akce: Náhled, Upravit, Kopírovat, Smazat; Inzerovat je nedostupné“, ale tato stránka má v tabulce pro Koncept lištu „Náhled · Uložit · Inzerovat“ s poznámkou „Povinné položky pro uložení konceptu (stačí název pozice) a pro inzerci“. Tedy zda lze z konceptu rovnou inzerovat, nebo je Inzerovat nedostupné.
- Stránka `Stavy nabídky` uvádí akce „Upravit, Zvýhodnit, Odpovědi, Kopírovat, Ukončit / Inzerovat / Smazat / Odblokovat nabídku“; tato stránka mluví jen o liště „Náhled · Uložit · Inzerovat/Zvýhodnit/Odblokovat inzerci“. Jde o dva různé modely (akce na kartě/výpisu vs lišta na stránce nabídky), ale nejsou explicitně provázané.
- Terminologie: „Odblokovat inzerci“ (zde) vs „Odblokovat nabídku“ (Stavy nabídky).
- Chybí stav „Nová“ na stránce Stavy nabídky (ta má jen 4 stavy); zde je Nová jako pátý řádek tabulky.
- Chybí konkrétní seznam povinných položek před zvýhodněním (jen odkaz na Modální okna, kde však modál pro zvýhodnění není vyfocený).
- Chybí vysvětlení, co je „přechod na zvýhodnění inzerce“ (zvýhodnění typu inzerce? VIP Plus?).
- Bez screenshotů nelze ověřit vizuální podobu lišty a banneru; odkaz na `Možnosti podle stavu` (stránka mimo batch).


## Průvodce (upgrade) (`business/nabidky-4To/pruvodce-upgrade`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/pruvodce-upgrade · důvěryhodnost: nízká (stránka obsahuje jen odložené zadání a placeholder „!!DOPLNIT!!“, žádné screenshoty; nejde o popis aktuální obrazovky, ale budoucího upgradu)

**Shrnutí**
Stránka dokumentuje odloženou budoucí funkci: tvorbu nabídky průvodcem krok za krokem (jako e-shopový košík) místo současné jednostránkové Nové nabídky. V aktuální verzi se nic z toho neděje – nová nabídka se vytváří na jedné stránce (viz Nová nabídka – stránka). Zadání průvodce má vzniknout až s upgradem.


**Uživatelský průběh**
Budoucí (upgrade, nikoli aktuální stav):
1. Uživatel klikne na „Nová nabídka“ → místo jednostránkového formuláře se otevře průvodce s krokem 1 (Základní údaje) a nahoře stepperem kroků.
2. Uživatel vyplní krok → po korektním vyplnění krok dostane akcent (fajfku).
3. Uživatel může kliknout na jiný krok vpřed i vzad (volná navigace budoucími i minulými kroky).
4. Kroky: Základní údaje → Místo práce → Popis → Parametry práce → Vzdělání, praxe a znalosti → Mzda a benefity → Inzerent a kontakt (dohromady 7 sekcí sdružujících oblasti; oproti dnešním 9 sekcím).
5. V poslední sekci uživatel zvolí „Uložit do konceptů“ nebo „Inzerovat“.

Aktuální stav: klik na „Nová nabídka“ → jednostránkový formulář (Nová nabídka – stránka), žádný stepper.


**Pravidla**
- „Tvorba nabídky průvodcem (krok za krokem) je odložena na upgrade.“
- „V aktuální verzi se nová nabídka vytváří na jedné stránce – viz Nová nabídka – stránka.“
- „!!DOPLNIT!! Zadání průvodce vznikne až s upgradem.“
- Plánované chování: korektně vyplněné kroky dostanou akcent; lze klikat do budoucnosti i minulosti; v poslední sekci lze uložit do konceptů nebo inzerovat.
- Konkrétní validační pravidla průvodce nejsou zadána.


**Rozpory**
- Stránka je záměrně neúplná: „!!DOPLNIT!! Zadání průvodce vznikne až s upgradem.“ – chybí kompletní zadání, obrazovky, validace.
- Není jasné, zda má průvodce nahradit, nebo doplňovat současnou jednostránkovou Novou nabídku (text říká, že dnes je jednostránková a průvodce je odložen na upgrade).
- Počet/pojmenování sekcí průvodce (7) se liší od dnešních 9 sekcí (např. „Vzdělání, praxe a znalosti“ spojuje Vzdělání, praxe + Znalost jazyků; chybí samostatné „Řidičské oprávnění“ – možná součást Parametrů práce, není uvedeno).
- Není řečeno, zda průvodce bude dostupný i pro úpravu existující nabídky, nebo jen pro novou.


## Mzda a benefity (`business/nabidky-4To/mzda-a-benefity`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/mzda-a-benefity · důvěryhodnost: vysoká — kompletní text zadání (pravidla, poznámka pro vývoj) i 5 čitelných screenshotů všech stavů; drobný rozpor v hlavičce karty mezi obrázkem #1 a #2/#3.

**Shrnutí**
Sekce „Mzda a benefity“ (v hlavičce modulu „Nabízená mzda a benefity“) v nové nabídce. Určuje, jak se má nabízená mzda v nabídce zobrazovat (Částka od / Rozpětí / Přesná částka), v jaké měně a časovém úseku, zda se má mzda v inzerátu skrýt, a jaké benefity nabídka obsahuje. Je to povinná součást formuláře nabídky.


**Uživatelský průběh**
1. Uživatel ve formuláři nové nabídky otevře sekci „Nabízená mzda a benefity“ → vidí výchozí režim „Částka od“, měnu Kč a úsek Měsíc, nezaškrtnuté „Skrýt mzdu v inzerátu“, prázdné Benefity.
2. Klikne na segment „Rozpětí“ → systém zobrazí dvě pole „Částka od“ a „Částka do“ (validace Částka od ≤ Částka do) → uživatel zadá obě hodnoty.
3. Klikne na segment „Přesná částka“ → systém zobrazí jedno pole „Přesná částka“.
4. Klikne na dropdown měny/úseku („Kč ▾“ / „Měsíc ▾“) → otevře se modal „Měna a časový úsek“ → vybere časový úsek (Hodina/Den/Týden/Měsíc/Rok) a měnu (CZK/EUR/USD) → zavřením modalu se změní symbol měny (Kč/€/$) i hodnoty.
5. Zaškrtne/odškrtne „Skrýt mzdu v inzerátu“ → pokud zapnuto, mzda se v inzerátu uchazeči nezobrazí.
6. V části „Benefity“ klikne na pole „+ Stravování na pracovišti atp.“ (resp. „+ Přidat další“) → otevře se celoobrazovkové okno „Benefity“ → zaškrtá benefity napříč kategoriemi → klikne „Hotovo“ → okno se zavře a vybrané benefity se zobrazí jako štítky (např. „Provize z prodeje“).
7. Klikne na × u štítku benefitu → benefit se odebere z nabídky.
8. Odejde/uloží sekci → mzda je povinná; prázdná mzda nebo nevalidní rozsah brání dokončení (koncept nejde inzerovat).


**Pravidla**
- Zobrazení mzdy je povinné.
- Mzda je povinné pole; počet polí se řídí zvoleným režimem.
- Výchozí měna CZK a časový úsek Měsíc; při změně měny se mění symbol i hodnoty.
- Validace rozsahu: Částka od ≤ Částka do (poznámka pro vývoj).
- Skrýt mzdu v inzerátu je nepovinné; zapnutím se mzda v inzerátu nezobrazí.
- Benefity jsou nepovinné, ukládají se jako štítky, lze je odebírat.
- Hodnoty benefitů a kategorie musí odpovídat číselníkům.


**Rozpory**
- Obr. 1 nemá hlavičku „Nabízená mzda a benefity *“, obr. 2 a 3 ji mají – pravděpodobně starší/oseknutý screenshot.
- Poznámka pro vývoj tvrdí, že v mockupu je překlep „Full screan okno benefitů“ a „příspěvky“ – v dodaných screenshotech žádný takový text není (jde o popis staršího mockupu); kategorie je vidět jako „Finanční benefity a příspěvky“.
- Není jasné, jaké jsou přesné ceny/číselníky benefitů a zda výběr benefitu vyžaduje jiné info; zadání odkazuje na číselníky.
- Chybí informace o chování při přepnutí režimu (zda se hodnoty zachovají/smažou) a o přesném formátu částky (desetinná místa, měna).


## Inzerent a kontakt (`business/nabidky-4To/inzerent-a-kontakt`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerent-a-kontakt · důvěryhodnost: střední — text i 5 screenshotů sedí, ale mezi screenshoty jsou nekonzistentní popisky („Způsob kontaktu“ vs „Způsob kontaktování“), překlep v příjmení (Pracant/Procant) a rozdílné zobrazení pole Poznámka.

**Shrnutí**
Sekce „Inzerent a kontakt“ v nové nabídce. Určuje, kdo nabídku inzeruje (inzerent z číselníku firem), zda jde o personální/pracovní agenturu nebo přímého zaměstnavatele, kdo je kontaktní osoba a jak mají uchazeči na nabídku reagovat (e-mailem přes formulář nebo telefonicky). Všechna hlavní pole jsou povinná, poznámka je nepovinná.


**Uživatelský průběh**
1. Uživatel klikne na pole Inzerent → modál „Inzerent“ se seznamem firem → vybere firmu (radio) → modál se zavře a karta zobrazí název firmy + mateřský subjekt.
2. Uživatel zvolí typ inzerce (radio): „Inzerujeme jako personální / pracovní agentura“ nebo „Inzerujeme jako přímý zaměstnavatel“ → volba ovlivní textaci a zobrazení v nabídce.
3. Klikne na pole Kontaktní osoba → modál „Kontaktní osoba“ → vybere osobu → karta zobrazí jméno, e-mail a telefon.
4. Zaškrtne způsob kontaktování: Email (uchazeč odpovídá formulářem, e-mail skrytý, notifikace na e-mail kontaktní osoby) a/nebo Telefon (zobrazí se telefon) → v mockupu je vždy zaškrtnutý právě jeden kanál.
5. Při zvoleném telefonu vyplní nepovinnou Poznámku (např. „Volejte ve všední dny od 9:30 do 17:00“).
6. Odejde/uloží → validace vyžaduje inzerenta, kontaktní osobu a alespoň jeden způsob kontaktování.


**Pravidla**
- Inzerent povinný, výběr z modálu.
- Kontaktní osoba povinná, výběr z modálu.
- Způsob kontaktování povinný; validace má vyžadovat alespoň jeden kanál.
- E-mail není uchazeči viditelný; odpovědi chodí kontaktní osobě; informace o nové odpovědi na e-mail kontaktní osoby.
- Telefon zobrazí uchazeči telefonní číslo kontaktní osoby.
- Volba agentura / přímý zaměstnavatel ovlivňuje textaci a zobrazení v nabídce.
- Poznámka nepovinná.


**Rozpory**
- Nekonzistentní popisek pole: „Způsob kontaktku“ (starší stav zmíněný v textu), „Způsob kontaktu“ (obr. 2), „Způsob kontaktování“ (obr. 4, 5 a text) – sjednotit.
- Překlep v příjmení: text „Karel Procant“ vs screenshot „Karel Pracant“.
- Na obr. 2 je „Amres s.r.o.“ místo „Amrest s.r.o.“.
- Není jasné, zda lze zaškrtnout Email i Telefon současně (checkboxy vs poznámka „vždy jeden“); validace má vyžadovat alespoň jeden.
- Pole Poznámka je vidět jen u telefonu (obr. 2 a 4), u e-mailu (obr. 5) chybí – otázka, zda je vázané na kanál, nebo jen chybí v mockupu.
- Ve stavu s e-mailem je typ inzerce zobrazený jen jako read-only informace bez rádií – ověřit, zda jde o souhrn.
- Amrest s.r.o. je uveden u KFC i Burger King – ověřit vazby v číselníku.


## Popis nabídky (`business/nabidky-4To/popis-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/popis-nabidky · důvěryhodnost: střední — prázdný i vyplněný stav doložen screenshoty, ale klíčový „builder“ (celoobrazovkové modální okno editoru) v podkladech zcela chybí a text to sám přiznává.

**Shrnutí**
Sekce „Popis nabídky“ v nové nabídce. Povinný rich textový editor pro popis pracovní pozice – prázdný stav vyzývá k přidání popisu, vyplněný stav zobrazí naformátovaný text s tlačítkem „Upravit“. Slouží k sepsání náplně práce, požadavků a nabídky uchazeči.


**Uživatelský průběh**
1. Uživatel přijde na prázdnou sekci „Popis nabídky *“ → vidí přerušovanou plochu s výzvou „+ Přidat popis nabídky“.
2. Klikne na plochu nebo výzvu → otevře se editor/builder popisu (celoobrazovkové modální okno – obsah v podkladech chybí).
3. V editoru naformátuje text (formátování, nadpisy, seznamy, odkazy) a uloží → obsah se uloží a zobrazí jako rich text ve vyplněném stavu.
4. Ve vyplněném stavu klikne na „Upravit“ → znovu se otevře editor pro další úpravy.
5. Odejde/uloží nabídku → prázdný popis je nevalidní (povinná položka; nellze inzerovat koncept s nevyplněnými povinnými položkami).


**Pravidla**
- Popis nabídky je povinná položka.
- Prázdný stav zobrazuje výzvu „+ Přidat popis nabídky“; klik otevře editor.
- Vyplněný stav zobrazuje rich text a tlačítko „Upravit“.
- Editor podporuje formátování textu, nadpisy, seznamy a odkazy.
- Obsah popisu se ukládá a zobrazuje v nabídce.
- Validace prázdného popisu a chování při uložení je třeba dořešit (poznámka pro vývoj).


**Rozpory**
- Chybí screenshot celoobrazovkového builderu/editoru – nelze popsat jeho pole, toolbar ani potvrzovací tlačítka.
- V ukázce se stejný seznam odrážek opakuje u všech tří nadpisů – je to placeholder, nebo ukázka reálného obsahu?
- Není popsána validace prázdného popisu (chybová hláška) ani chování při uložení/zrušení.
- Není ověřené zobrazení rich textu v náhledu a detailu nabídky (poznámka pro vývoj).


## Možnosti podle stavu (`business/nabidky-4To/moznosti-podle-stavu`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/moznosti-podle-stavu · důvěryhodnost: vysoká — 8 screenshotů pokrývá všechny stavy (aktivní, max inzerce, neaktivní, bez odpovědí, koncept, blokovaná s právem i bez práva) + náhled; text a obrázky až na drobnosti sedí.

**Shrnutí**
Modální okno „Možnosti“ s akcemi, které lze u nabídky provést. Sada položek a texty u nedostupných akcí se řídí stavem nabídky na serveru a právy uživatele. Otevírá se z karty ve výpisu (tlačítko se třemi tečkami) nebo tlačítkem „Možnosti“ v patičce náhledu nabídky.


**Uživatelský průběh**
1. Uživatel na kartě nabídky ve výpisu klikne na tlačítko se třemi tečkami (nebo v náhledu nabídky na tlačítko „Možnosti“ v patičce) → otevře se modál „Možnosti“ s položkami podle stavu nabídky a práv uživatele.
2. Podle stavu:
   - Aktivní: Náhled → náhled; Upravit → editor; Zvýhodnit → zvýhodnění (u PLATINUM zešedlé s hláškou „Máte maximální možnou inzerci PLATINUM“); Odpovědi → odpovědi (badge s počtem neposouzených); Kopírovat → kopie; Ukončit → potvrzovací dialog ukončení.
   - Neaktivní: Inzerovat → znovu vystavení; Smazat → potvrzovací dialog smazání; Odpovědi chybí, pokud nejsou žádné.
   - Koncept: Inzerovat zešedlé s „Dokud nevyplníte povinné položky není možné inzerovat“; Kopírovat, Smazat.
   - Blokovaná s právem: Odblokovat nabídku → proces odblokování; Zvýhodnit/Kopírovat/Ukončit nedostupné s textem „Dokud neobnovíte inzerci není možné ji …“.
   - Blokovaná bez práva: Odblokovat nabídku chybí; Upravit/Zvýhodnit/Kopírovat/Ukončit nedostupné s textem „Dokud inzerci neschváleníme není možné ji …“; Náhled a Odpovědi dostupné.
3. Klik na X nebo mimo modal → zavření modalu.


**Pravidla**
- Sada akcí i texty u nedostupných položek se řídí stavem nabídky na serveru a právy uživatele.
- Texty se liší podle důvodu: maximální typ inzerce, nevyplněné povinné položky, blokace nabídky, chybějící právo.
- „Odpovědi“ se nezobrazují, pokud nabídka nemá žádné odpovědi.
- „Náhled“ v náhledu nabídky chybí.
- Blokovaná nabídka: s právem → „Odblokovat nabídku“ přítomné, Zvýhodnit/Kopírovat/Ukončit nedostupné s hláškou „Dokud neobnovíte inzerci…“; bez práva → „Odblokovat nabídku“ chybí a Upravit/Zvýhodnit/Kopírovat/Ukončit nedostupné s hláškou „Dokud inzerci neschváleníme…“.
- Koncept: Inzerovat nedostupné do vyplnění povinných položek.
- Aktivní PLATINUM: Zvýhodnit nedostupné (maximální inzerce).


**Rozpory**
- Text u blokované bez práva říká „Upravit … nedostupné“ (souhlasí s obr. 8), ale stránka „Proces blokace“ tvrdí, že „Náhled, Upravit a Odpovědi zůstávají dostupné“ – rozpor mezi stránkami.
- Na stránce „Odblokování nabídky“ je u blokované bez práva zmínka „všechny akce jsou nedostupné“, což neodpovídá aktivnímu Náhledu a Odpovědím na obr. 8.
- Není popsáno, co přesně dělá „Zvýhodnit“ (viz samostatná stránka Zvýhodnění) a jaké jsou konkrétní texty za „…“ (zvýhodnit/kopírovat/ukončit) – v obrázcích jsou plné texty vidět.
- Chybí popis stavu „Smazat“ u aktivní nabídky (není dostupné) a chování tří teček na kartě výpisu.


## Ukončení nabídky (`business/nabidky-4To/ukonceni-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/ukonceni-nabidky · důvěryhodnost: střední — průběh a tři obrazovky jsou doloženy screenshoty, ale text vs screenshot se přímo rozchází v tom, zda se při ukončení vracejí ActiBony, a chybí povinný checkbox ze zadání.

**Shrnutí**
Ukončení inzerce u aktivní nabídky. Nabídka přestane být inzerovaná a přesune se do kategorie Neaktivní; odpovědi zůstávají. Otevírá se z Možností u aktivní nabídky položkou „Ukončit“ a po potvrzení ukáže dialog s typem inzerce, platností a volbou Zpět/Ukončit.


**Uživatelský průběh**
1. Uživatel u aktivní nabídky otevře Možnosti → klikne na „Ukončit“ → otevře se potvrzovací modal „Ukončit inzerci nabídky“ s otázkou, názvem pozice, typem inzerce a platností.
2. Pokud je inzerce hrazená z ActiBonů, zobrazí se navíc info pruh („Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“).
3. Klikne „Zpět“ → modal se zavře bez změny stavu.
4. Klikne „Ukončit“ (případně po zaškrtnutí povinného checkboxu „Uvědomuji si, že akce je nevratná“ dle zadání – v UI na screenshotech není) → systém inzerci ukončí → zobrazí se potvrzení „Inzerce této nabídky byla úspěšně ukončena“ s tlačítkem Ok.
5. Klikne „Ok“ → modal se zavře; nabídka se přesune do kategorie Neaktivní; v Možnostech přibude akce „Inzerovat“; odpovědi zůstávají.


**Pravidla**
- Otevírá se z Možností u aktivní nabídky položkou Ukončit.
- Po ukončení: nabídka → kategorie Neaktivní, v Možnostech akce „Inzerovat“, odpovědi zachované.
- Dle zadání: povinný checkbox „Uvědomuji si, že akce je nevratná“ – bez něj nelze pokračovat.
- Dle textu stránky: u inzerce hrazené z ActiBonů se AB za zbytek doby vrací; dle screenshotu se AB NEVRACEJÍ (rozpor – viz níže).
- Ukončení je u blokované nabídky nedostupné (viz Možnosti podle stavu).


**Rozpory**
- **Zásadní rozpor:** text stránky uvádí „červené upozornění »Pokud ukončíte inzerci nabídku Vám vrátíme AB za zbytek doby!«“, ale screenshot ukazuje šedý info pruh s opačným textem „Pokud ukončíte inzerci nebudou Vám vráceny AB za zbývající období“ (a anotace „Pouze pokud je inzerce za AB“). Je třeba rozhodnout, zda se AB vracejí.
- Povinný checkbox „Uvědomuji si, že akce je nevratná“ ze zadání na žádném screenshotu není – chybí v mockupu.
- Není jasné, zda se info pruh zobrazuje jen u AB inzerce (anotace naznačuje „Pouze pokud je inzerce za AB“).
- Screenshot hotovo ukazuje jen tlačítko Ok; není popsán přesměrování po zavření.


## Smazání nabídky (`business/nabidky-4To/smazani-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/smazani-nabidky · důvěryhodnost: vysoká — 4 screenshoty pokrývají potvrzení i hotovo pro nabídku i koncept, text s nimi sedí.

**Shrnutí**
Smazání nabídky nebo konceptu. Akce je nevratná. U neaktivní nabídky je v Možnostech dostupná položka „Smazat“; u konceptu se maže koncept, který nemá odpovědi. Smazáním nabídky se smažou i všechny její odpovědi. Potvrzuje se modálem a končí hláškou o úspěšném smazání.


**Uživatelský průběh**
1. Uživatel u neaktivní nabídky nebo konceptu otevře Možnosti → klikne na „Smazat“ → otevře se potvrzovací modal.
2. Varianta nabídka: modal „Smazat nabídku“ s varováním „Pokud smažete nabídku budou smazány i všechny její odpovědi“ → uživatel klikne „Zpět“ (zavření bez akce) nebo „Smazat“ → systém smaže nabídku i všechny odpovědi → modal přepne na hotovo „Tato nabídka byla úspěšně smazána“.
3. Varianta koncept: modal „Smazat koncept nabídky“ s otázkou „Opravdu si přejete smazat tento koncept nabídky ?“ → „Zpět“ nebo „Smazat“ → hotovo „Tento koncept nabídky byl úspěšně smazán“.
4. Klik na „Ok“ → modal se zavře, nabídka/koncept zmizí z výpisu.


**Pravidla**
- Smazání je nevratné.
- Smazáním nabídky se smažou i všechny její odpovědi; koncept odpovědi neobsahuje (proto bez varování o odpovědích).
- „Smazat“ je dostupné u neaktivní nabídky a konceptu (viz Možnosti podle stavu – aktivní/blokovaná Smazat nemá).
- X v hlavičce modalu zavírá dialog (ekvivalent Zpět).


**Rozpory**
- Text v sekci „Smazání konceptu“ uvádí „Co je vidět: potvrzení »Opravdu si přejete smazat tento koncept nabídky?«“ – screenshot potvrzuje; drobná nekonzistence je jen v názvu sekce vs. titulek modalu „Smazat koncept nabídky“.
- Není popsán přesun zpět na výpis po kliknutí na Ok ani chování při smazání naposledy otevřené nabídky.
- Chybí zmínka o právu „Smazat“ pro podúčty.


## Kopírování nabídky (`business/nabidky-4To/kopirovani-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kopirovani-nabidky · důvěryhodnost: nízká — stránka nemá žádný screenshot (0 obrázků) a sama uvádí „!!DOPLNIT!! Chybí screenshot výsledku kopírování“; chování je popsáno jen textem.

**Shrnutí**
Kopírování nabídky vytvoří novou nabídku s převzatými údaji. Akce je dostupná v Možnostech u aktivní, neaktivní nabídky i u konceptu (položka „Kopírovat“). U blokované nabídky je nedostupná s odlišnými hláškami podle toho, zda má uživatel právo odblokovat. Samotná obrazovka vytvořené kopie v podkladech chybí.


**Uživatelský průběh**
1. Uživatel otevře Možnosti u nabídky (aktivní / neaktivní / koncept) → klikne „Kopírovat“.
2. Systém zkontroluje stav nabídky na serveru; pokud je blokovaná, akce je nedostupná s příslušnou hláškou (bez práva / s právem).
3. Při dostupné akci → systém přesměruje uživatele do sekce tvorby nabídky (Nová nabídka) s předvyplněnými vstupy podle zdrojové nabídky.
4. Uživatel upraví/zkontroluje předvyplněná pole a uloží novou nabídku (podrobnosti obrazovky nejsou doloženy).


**Pravidla**
- Kopírování musí respektovat stav nabídky na serveru.
- Dostupnost: aktivní, neaktivní, koncept.
- Nedostupnost u blokované:
  - bez práva → „Dokud inzerci neschváleníme není možné ji kopírovat“;
  - s právem → „Dokud neobnovíte inzerci není možné ji kopírovat“.
- Výsledkem je nová nabídka s převzatými údaji (není doloženo, zda se přebírají i odpovědi, inzerce, benefity apod.).


**Rozpory**
- Zcela chybí screenshoty – nelze ověřit vzhled potvrzení, průběh přesměrování ani výslednou předvyplněnou obrazovku.
- Není popsáno, které údaje se přesně kopírují (zda i odpovědi, statistika, inzerce, stav, datum).
- Není jasné, zda kopírování vyžaduje potvrzovací dialog, nebo rovnou přesměruje.
- Není popsána validace předvyplněného formuláře ani chování u neplatných/chybějících dat zdrojové nabídky.


## Výpis + panel blokovaných (`business/nabidky-4To/vypis-panel-blokovanych`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-panel-blokovanych · důvěryhodnost: střední — 1 plný screenshot výpisu s panelem, ale text popisuje odkaz „Zobrazit všechny“, který na screenshotu není (je tam „Máte k řešení 1 nabídku“), a tvrdí zobrazení ve všech kategoriích, což screenshot potvrzuje jen pro Aktivní.

**Shrnutí**
Panel s upozorněním na blokované nabídky, který se zobrazuje nad výpisem nabídek (ve všech kategoriích – aktivní, neaktivní, koncepty). Obsahuje počet blokovaných nabídek a odkaz pro přechod na výpis blokovaných nabídek.


**Uživatelský průběh**
1. Uživatel otevře výpis nabídek (kategorie Aktivní / Neaktivní / Koncepty) → pokud existuje alespoň jedna blokovaná nabídka, nad výpisem se zobrazí oranžový panel „Blokované nabídky“ s počtem („Máte k řešení 1 nabídku“).
2. Uživatel klikne na odkaz „1 nabídku“ (text říká „Zobrazit všechny“) → přejde na výpis blokovaných nabídek.
3. Bez blokovaných nabídek se panel nezobrazuje.


**Pravidla**
- Panel se zobrazuje jen když existuje alespoň jedna blokovaná nabídka.
- Počet musí odpovídat skutečnému stavu.
- Zobrazuje se nad výpisem ve všech kategoriích (aktivní, neaktivní, koncepty) – dle textu.


**Rozpory**
- Text: „oranžový panel s počtem blokovaných nabídek a odkazem Zobrazit všechny“ vs. screenshot: „Máte k řešení 1 nabídku“ (žádný text „Zobrazit všechny“).
- Text tvrdí zobrazení „ve všech kategoriích (aktivní, neaktivní, koncepty)“ – screenshot dokládá jen Aktivní.
- Není popsán případ více blokovaných nabídek (gramatika „1 nabídku“ vs. „N nabídek“).
- Není jasné, zda panel vidí všichni uživatelé účtu, nebo jen uživatel s právem odblokovat.


## Výpis blokovaných (`business/nabidky-4To/vypis-blokovanych`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/vypis-blokovanych · důvěryhodnost: střední — 1 přehledný dlouhý screenshot dokládá všechny stavy panelů, ale text tvrdí „u nabídky lze otevřít odblokování nebo upravit nabídku“, což na screenshotu není vidět jako tlačítka (jen ikona lupy).

**Shrnutí**
Výpis blokovaných nabídek s důvody blokace a možností nápravy. Každá karta nese barevný panel s důvodem blokace / stavem schvalování a informací, co se stane (lhůta do automatického ukončení inzerce nebo smazání nabídky). Blokovaná nabídka má 10 dní na nápravu, po 10 dnech se zneaktivní a do 30 dnů musí být vyřešena, jinak se nevratně smaže (soft delete).


**Uživatelský průběh**
1. Uživatel se dostane na Výpis blokovaných (z panelu na výpisu nabídek) → vidí info box s pravidly 10 dní / 30 dní a seznam blokovaných nabídek.
2. U každé nabídky vidí barevný panel: důvod blokace + odkaz „nalezneta zde“ na důvody a řešení, nebo stav schvalování odblokování.
3. U blokované nabídky může otevřít odblokování nebo upravit nabídku (dle textu; na screenshotu jen tlačítko lupy).
4. Po odeslání žádosti se panel změní na oranžový „Nabídka byla odeslána ke schválení odblokování“ s info o 48 hodinách a zákazem úprav.
5. Po 10 dnech bez nápravy se inzerce automaticky zneaktivní (štítek „Neaktivní“, panel „Zbývá 30 dní do automatického smazání“), po 30 dnech se nabídka nevratně smaže (soft delete).


**Pravidla**
- Blokovaná nabídka má 10 dní na nápravu.
- Po 10 dnech se inzerce automaticky zneaktivní a nabídku nejde inzerovat, dokud se problém nevyřeší.
- Do 30 dnů musí být vyřešena, jinak se nevratně smaže (soft delete – skryje se v business UI, v Adminu zůstává).
- Schvalování odblokování může trvat až 48 hodin; do vyřízení nelze nabídku upravovat.
- Po odblokování se inzerce spustí tam, kde skončila, a prodlouží se o dobu blokace (viz Proces blokace).
- Blokovaná nabídka bez nároku na vrácení AB, pokud je inzerce ukončena (info box).


**Rozpory**
- Text: „u nabídky lze otevřít odblokování nebo upravit nabídku“ – na screenshotu nejsou vidět žádná taková tlačítka, pouze ikona lupy (pravděpodobně náhled/otevření). Není jasné, jak se odtud otevírá odblokování (možná přes Možnosti v náhledu).
- Překlep v odkazu „nalezneta zde“ (správně „naleznete zde“).
- Není popsáno, kdo vidí „Výpis blokovaných“ (právo odblokovat vs. bez práva) a zda se liší obsah karet.
- Stránkování 1/892 je zjevně mockupová hodnota.
- Chybí popis tlačítka lupy a chování karty po kliknutí.


## Proces blokace (`business/nabidky-4To/proces-blokace`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/proces-blokace · důvěryhodnost: střední — pravidla jsou detailní v textu zadání, ale stránka má vnitřní rozpor (zda lze blokovanou nabídku upravovat) a screenshoty jsou jen dva (panel + výpis blokovaných, shodné s jinými stránkami).

**Shrnutí**
Vysvětluje, co znamená blokace nabídky (administrátorem) – nabídka je pozastavená, do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat. Určuje, kde se blokace projeví (panel nad výpisem, výpis blokovaných), co může uživatel v Možnostech a jaké jsou lhůty: 10 dní na nápravu, prodloužení inzerce o dobu blokace, po 10 dnech automatická deaktivace, 30 dní na vyřešení, jinak nevratné smazání (soft delete) + flag systém pro podobné nabídky.


**Uživatelský průběh**
1. Admin zablokuje nabídku → nabídka se pozastaví.
2. Uživatel na výpisu nabídek vidí oranžový panel „Blokované nabídky“ s počtem a odkazem → klik → Výpis blokovaných.
3. Na Výpisu blokovaných vidí důvod blokace a co dělat; může otevřít odblokování (má-li právo) nebo upravit nabídku.
4. Uživatel provede nápravu a požádá o odblokování (proces na stránce Odblokování nabídky; tiket v Adminu).
5. Pokud stihne nápravu do 10 dnů → inzerce se znovu spustí a prodlouží se o dobu blokace.
6. Po 10 dnech bez nápravy → inzerce se automaticky zneaktivní; nabídku nelze inzerovat, dokud se problém nevyřeší.
7. Inzerent má 30 dní na vyřešení blokace → jinak nevratné smazání (soft delete): v UI business účtu skrytá, v Adminu viditelná; data se použijí pro flag systém podobných nabídek.


**Pravidla**
- Blokace = pozastavení nabídky; do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat (úvodní text).
- Blokovaná nabídka má dobu 10 dní; při včasné nápravě se inzerce znovu spustí a prodlouží o dobu blokace.
- Po 10 dnech se inzerce automaticky zneaktivní a nabídka nejde inzerovat, dokud se problém nevyřeší.
- Inzerent má 30 dní na vyřešení blokace, jinak nevratné smazání (soft delete – skryté v business UI, viditelné v Adminu).
- Data smazané nabídky se použijí pro poloautomatizovaný flag systém (identická/velmi podobná nová nabídka → označení a informace adminovi).
- V Možnostech: Náhled, Upravit, Odpovědi zůstávají dostupné (dle textu); Zvýhodnit, Kopírovat, Ukončit nedostupné; uživatel s právem vidí „Odblokovat nabídku“.


**Rozpory**
- **Vnitřní rozpor:** úvod říká „do vyřízení žádosti o odblokování ji nelze upravovat ani s ní dál pracovat“, ale sekce „Co může uživatel“ tvrdí „Náhled, Upravit a Odpovědi zůstávají dostupné“ a screenshot Možností (stránka Možnosti podle stavu) má u blokované bez práva „Upravit“ zešedlé a u s právem aktivní. Je třeba sjednotit, zda je „Upravit“ dostupné (a pro koho).
- Stránka neobsahuje vlastní screenshot Možností blokované nabídky – odkazuje na jiné stránky.
- Není popsáno, kdo a jak blokaci zadává v Adminu, ani detail „důvody a řešení blokace“ (odkaz „nalezneta zde“).
- Není specifikováno, jak přesně funguje flag systém podobných nabídek (UI, notifikace).
- Chybí popis prodloužení inzerce o dobu blokace (jak se projeví v datech Platnost).


## Odblokování nabídky (`business/nabidky-4To/odblokovani-nabidky`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/odblokovani-nabidky · důvěryhodnost: střední — 10 screenshotů věrně dokumentuje dvoukrokový proces, ale na stránce je výslovně uveden rozpor s novějším mockupem FF Náhled nabídky (zjednodušený dialog s jinými názvy) a s vlastním popisem „bez práva“.

**Shrnutí**
Proces odblokování nabídky, kterou administrátor zablokoval. Žádost podává uživatel s právem odblokování; proces může převzít jiný uživatel nebo administrátor. Sestává z modalu Možnosti → zahájení procesu (potvrzení) → formuláře žádosti (kroky řešení, poznámka, potvrzení) → odeslání žádosti → převzetí procesu / administrátorský zásah. Žádost může trvat až 48 hodin a do vyřízení nelze nabídku upravovat (resp. pouze přebírající uživatel).


**Uživatelský průběh**
1. Uživatel s právem otevře Možnosti u blokované nabídky → klikne „Odblokovat nabídku“ (nebo přichází z hlášky „Nabídka je zablokována“ tlačítkem „Přejít“) → otevře se dialog „Odblokování nabídky – zahájení“.
2. Dialog ukáže obchodní zástupce, důvod pozastavení, pokyn přejít na další krok. Tlačítko „Zahájit proces“ je neaktivní, dokud uživatel nezaškrtne „Potvrzuji, že chci začít proces odblokování nabídky a uvědomuji si, že do konce procesu ji nebude moci nikdo jiný upravovat.“
3. Po zaškrtnutí a kliknutí „Zahájit proces“ → přejde na krok „Formulář žádosti“ s pokyny „Řešení“ (4 kroky, odkaz „Přejít na úpravu nabídky >“), upozorněním „Tato akce může trvat až 48 hodin, do vyřízení žádosti nebude možné nabídku upravovat“, polem „Poznámka“ a checkboxem „Potvrzuji, že jsem odstranil důvody blokace nabídky“.
4. Uživatel opraví nabídku, zaškrtne potvrzení, případně vyplní poznámku a klikne „Odeslat žádost“ (tlačítko aktivní po zaškrtnutí; „Zpět“ se vrací na krok 1).
5. Systém žádost odešle → dialog „Žádost o odblokování této nabídky byla úspěšně odeslána“ + „Obchodní zástupce“ → „Ok“.
6. Do vyřízení (až 48 hodin) nelze nabídku upravovat. Pokud proces převezme jiný uživatel, ten vidí dialog „Nabídka je v procesu odblokování. Nabídku může upravovat pouze tento uživatel“ + jméno přebírajícího.
7. Administrátor vidí stejný stav + „Jako administrátor můžete odblokování a opravu nabídky převzít.“ → zaškrtne „Potvrzuji, že chci převzít proces odblokování nabídky František Omáčka již nebude moct řešit odblokování této nabídky.“ → tlačítko „Převzít“ se aktivuje → převezme proces.
8. Při pokusu o práci se zablokovanou nabídkou se ukáže hláška „Nabídka je zablokována. Přejete si přejít na proces odblokování nabídky?“ → „Zavřít“ / „Přejít“ → „Přejít“ vede na proces odblokování.
9. Bez pr …


**Pravidla**
- Bez zaškrtnutí potvrzení nelze v procesu pokračovat (Zahájit proces neaktivní).
- Žádost může trvat až 48 hodin.
- Do vyřízení žádosti nelze nabídku upravovat (pouze přebírající uživatel).
- Proces může převzít jiný uživatel nebo administrátor; převzetím dosavadní řešitel ztrácí možnost pokračovat.
- Oprávnění: „Odblokovat nabídku“ jen uživatel s právem; bez práva položka chybí a akce jsou nedostupné.
- Schvalovací proces probíhá skrze tikety v Adminu (zadání).
- Poznámka k variantě dialogu: novější mockup FF Náhled nabídky má zjednodušený dialog s jediným potvrzením „Opravdu si přejete zažádat o odblokování nabídky a spuštění dokončení její inzerce?“ a tlačítky „Zpět“ / „Odblokovat inzerci“; dokumentace popisuje úplný dvoukrokový proces. Doporučení: ponechat dvoukrokový proces a sjednotit názvy na „Odblokovat nabídku“ a „Odeslat žádost“.


**Rozpory**
- Novější mockup FF Náhled nabídky má zjednodušený jedno-krokový dialog „…Odblokovat inzerci“ místo dvoukrokového procesu – zdokumentovaný rozpor, doporučeno ponechat dvoukrokový.
- Vlastní text stránky: „Výsledek: bez práva položka Odblokovat nabídku chybí a všechny akce jsou nedostupné“ vs. screenshot i text stránky Možnosti: Náhled a Odpovědi zůstávají aktivní, Upravit je nedostupné. Proces blokace naopak tvrdí, že Upravit zůstává dostupné.
- Drobné překlepy v UI: „Pro zahrání procesu…“ na obr. 3 (správně „zahájení“), „Přejít na úpravu nabídky >“; „František Omáčka“ vs. v Možnostech „Vendelín Pizděc“ (různé příklady).
- Není popsána validace/chyba při neúspěšném odeslání žádosti, ani co se stane po schválení/neschválení (viz Výpis blokovaných – stav „nebylo schváleno“).
- Není jasné, zda je pole Poznámka povinné, ani zda je vázané na změnu nabídky.
- Chybí popis administrátorského prostředí (tiket) – odkazováno jen v zadání.


## Inzerce (`business/nabidky-4To/inzerce`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerce · důvěryhodnost: střední — 6 screenshotů pokrývá všechny stavy, ale text se v několika bodech rozchází s tím, co je na obrázcích (zejména „Vyčerpaný limit“ a „tlačítko Pokračovat je nedostupné“ u nedostatku AB).

**Shrnutí**
Obrazovka „Inzerce nabídky“ – výběr typu inzerce (balíčku BRONZE, SILVER, GOLD, PLATINUM) pro nabídku a potvrzení pokračování. Zobrazuje rekapitulaci nabídky, stav peněženky v ActiBonech (AB) a dostupnost jednotlivých typů podle stavu peněženky, limitů vystavení (členství) a práv podúčtu utrácet ActiBony. Po „Pokračovat“ následuje rekapitulace inzerce.


**Uživatelský průběh**
1. Uživatel otevře akci Inzerovat u nabídky (z Možností) → zobrazí se „Inzerce nabídky“ s rekapitulací nabídky, stavem peněženky a typy inzerce.
2. Podle stavu peněženky/limitů/práv:
   - dostupné typy lze vybrat radio tlačítkem (výchozí BRONZE, pokud je dostupný);
   - u omezeného počtu vystavení BRONZE ukazuje „(můžete využít 3x)“;
   - při vyčerpaném limitu BRONZE zešedne s „Dosaženo limitu v rámci členství“ a „(můžete využít 0x)“, uživatel musí zvolit placený typ;
   - při nedostatku AB jsou dražší typy zešedlé s „Nedostatek ActiBonů“; admin může kliknout „Dobít ActiBony“ (běžný uživatel tlačítko nevidí);
   - bez práva utrácet AB jsou placené typy zešedlé s „Nemáte práva na utrácení AB“.
3. Uživatel klikne „Pokračovat“ → pokračuje na Rekapitulaci inzerce (modální okno „Inzerovat“ s cenou a potvrzením).


**Pravidla**
- Typy inzerce: BRONZE (zdarma, 30 dní), SILVER (300 AB, 30 dní + TOP 4×), GOLD (1 500 AB, + grafické zvýraznění 14 dní), PLATINUM (3 000 AB, + grafické zvýraznění 30 dní jako TIP + horká nabídka 14 dní).
- Dostupnost typů se řídí stavem peněženky a právy podúčtu.
- BRONZE má limit vystavení v rámci členství (ukázka 3×; po vyčerpání 0× s hláškou „Dosaženo limitu v rámci členství“).
- Nedostatek AB: typy s cenou nad stav peněženky jsou nedostupné s hláškou „Nedostatek ActiBonů“; admin má možnost „Dobít ActiBony“.
- Bez práva utrácet AB: placené typy nedostupné s hláškou „Nemáte práva na utrácení AB“.
- Po potvrzení se ActiBony odečtou (viz Rekapitulace inzerce).


**Rozpory**
- **Vyčerpaný limit:** text popisuje červené hlášení „Inzerce již byla vyčerpána“, nedostupné volby a nemožnost pokračovat; screenshot 073 ukazuje jen zešedlý BRONZE s oranžovým „Dosaženo limitu v rámci členství“ a ostatní typy včetně Pokračovat dostupné. Pravděpodobně starší text vs. novější mockup.
- **Omezený počet vystavení:** text říká „informace o omezení nad seznamem typů inzerce“; screenshot 072 má poznámku „(můžete využít 3x)“ přímo v řádku BRONZE.
- **Nedostatek AB:** text tvrdí „tlačítko Pokračovat je nedostupné“; na screenshotu 074 i 075 je „Pokračovat“ tyrkysové (aktivní). Není jasné, zda je aktivní, protože je vybraný dostupný typ (SILVER/BRONZE).
- Screenshot 075 má dva vizuálně vyplněné radio bodíky (BRONZE i SILVER) – chyba mockupu.
- Text uvádí „stejný stav pro běžného uživatele“ – screenshot 075 nemá tlačítko Dobít, potvrzeno.
- Chybí popis, kde se peněženka dobíjí („Dobít ActiBony“ vede kam?), a jaké jsou ceny/limity při jiných členských úrovních.
- Není popsán přesný mechanismus „omezený počet vystavení“ (proč 3×, čí je to benefit).


## Modální okno - Rekapitulace inzerce (`business/nabidky-4To/modalni-okno-rekapitulace-inzerce`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-inzerce · důvěryhodnost: vysoká — 1 čitelný screenshot modalu přesně odpovídá textu (až na drobné rozdíly v popisu značek).

**Shrnutí**
Rekapitulace inzerce před vystavením nabídky – potvrzovací modální okno „Inzerovat“, které shrne zvolený typ inzerce, délku vystavení, doplňky (TOP, grafické zvýraznění, horká nabídka) a cenu v ActiBonech. Po potvrzení se ActiBony odečtou a nabídka se vystaví.


**Uživatelský průběh**
1. Na obrazovce Inzerce uživatel vybere typ inzerce a klikne „Pokračovat“ → otevře se modální okno „Inzerovat“ s rekapitulací.
2. Uživatel zkontroluje typ inzerce, délku vystavení, TOP, grafické zvýraznění, horkou nabídku a cenu v AB.
3. Klikne „Zrušit“ (nebo X) → modal se zavře bez vystavení, vrací se na výběr inzerce.
4. Klikne „Inzerovat“ → systém ověří cenu proti typu a ceníku, odečte ActiBony → nabídka se vystaví a přejde do aktivního/inzerovaného stavu (navazující obrazovky nejsou na této stránce).


**Pravidla**
- Cena musí odpovídat zvolenému typu a aktuálnímu ceníku.
- Po potvrzení se ActiBony odečtou.
- Zobrazené benefity odpovídají zvolenému typu inzerce (PLATINUM = 30 dní, TOP 4×, grafické zvýraznění/TIP, horká nabídka 14 dní, 3 000 AB – viz stránka Inzerce).


**Rozpory**
- Text uvádí „grafické zvýraznění (✓)“ – ve skutečnosti je popisek „Grafické zvýraznění (TIP)“ a hodnota je ✓. Kosmetický rozdíl.
- Není zobrazena chybová větev (nedostatek AB mezi krokem Pokračovat a potvrzením, souběžná změna ceníku).
- Není popsána obrazovka po potvrzení (přesměrování, success hláška) – odkaz na „Potvrzující stránka inzerce“.
- Formát „3 000 AB“ vs. jinde „3 000 AB“ – konzistentní, jen „4x“ vs. „4×“.


## Potvrzující stránka - Inzerce (`business/nabidky-4To/potvrzujici-stranka-inzerce`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-inzerce · důvěryhodnost: střední (text i screenshot potvrzují existenci potvrzovací stránky po vystavení inzerce, ale přesné znění hlášení, formát data i název režimu se mezi textem a screenshotem rozcházejí)

**Shrnutí**
Potvrzovací (success) stránka, která se zobrazí po úspěšném vystavení inzerce nabídky v Business sekci. Uživateli potvrdí, v jakém režimu inzerce (BRONZE apod.) a do kdy byla nabídka vystavena, zopakuje název pozice a nabídne jedinou akci – přejít na výpis nabídek. Existuje proto, aby uživatel po dokončení nákupu/inzerce viděl jednoznačný výsledek a měl přímou cestu zpět na přehled nabídek.


**Uživatelský průběh**
1. Uživatel dokončí vystavení inzerce (akce „Inzerovat“ v předchozím kroku – rekapitulace/inzerce) → systém nabídku vystaví a přesměruje na tuto potvrzovací stránku → zobrazí se karta s fajfkou, hlášením o režimu a datu a názvem pozice.
2. Klik na `Přejít na výpis nabídek` → návrat na přehled nabídek (stránka Výpis nabídek).
3. Jiná akce na stránce není (žádné Zavřít/Zpět; pro odchod slouží jen tlačítko na výpis nebo patička/hlavička).


**Pravidla**
- Hlášení zobrazuje režim inzerce v uvozovkách (screenshot: `"BRONZE"`) a datum, do kterého inzerce platí (`do 01.03.2025`).
- Poznámka v zadání: „datum v hlášení je datum vystavení, ne datum vytvoření nabídky“. Screenshot však formátuje datum jako `do 01.03.2025`, což vizuálně odpovídá spíše konci inzerce – rozpor (viz níže).
- Na stránce nejsou žádné validace ani editovatelná pole.


**Rozpory**
- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.02.2012` vs `vystavena jako "BRONZE" do 01.03.2025`).
- Text tvrdí, že datum je datum vystavení; screenshot ukazuje `do 01.03.2025` (pravděpodobně konec inzerce, formát „do“). Není jasné, které datum se má zobrazovat.
- Screenshot nemá podtitul „Business“ pod logem, přestože jde o přihlášenou Business obrazovku (možná starší/obecný layout hlavičky).
- Text zmiňuje „režim“ v uvozovkách jako ‚PLATINUM‘, screenshot používá dvojité uvozovky `"BRONZE"` – sjednotit.


## Zvýhodnění (`business/nabidky-4To/zvyhodneni`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/zvyhodneni · důvěryhodnost: střední (šest screenshotů velmi přesně ukazuje všechny stavy; text je stručný a v dílčích detailech se rozchází – viz Rozpory)

**Shrnutí**
Stránka „Zvýhodnění inzerce“ slouží k navýšení typu inzerce u již aktivní nabídky (BRONZE → SILVER/GOLD/PLATINUM, SILVER → GOLD/PLATINUM) s doplatkem v ActiBonech (AB) a s kompenzací za dosud nevyčerpanou část stávající inzerce. Zobrazuje aktuální režim, přehled vyšších režimů s cenami a podmínkami, stav peněženky a při nedostatku AB nebo chybějícím právu utrácet AB blokuje volbu a nabízí dobití (jen admin). Po potvrzení uživatele vede na rekapitulaci a potvrzovací stránku zvýhodnění.


**Uživatelský průběh**
1. Uživatel na aktivní nabídce zvolí akci Zvýhodnit → systém otevře stránku `Zvýhodnění inzerce` s aktuálním režimem a nabídkou vyšších režimů.
2. Kontrola stavu:
   - Aktuální režim PLATINUM → zobrazí se „Máte maximální možnou inzerci PLATINUM“, konec (nelze zvýhodnit).
   - Účet bez práva utrácet AB → režimy disabled s hláškou `Namáte práva na útracení AB`, konec.
   - Stav peněženky < cena vybraného režimu → režimy disabled s hláškou `Nedostatek ActiBonů`; admin může kliknout na `Dobít ActiBony` (přejde na dobití peněženky), běžný uživatel jen vidí hlášku.
3. Výběr vyššího režimu (radio) → přepočte se cena (původní cena přeškrtnutá, nová cena = cena režimu − kompenzace 10 AB × zbývající dny, celkem 120 AB) → tlačítko `Pokračovat` je aktivní.
4. Klik `Pokračovat` → otevře se modální okno `Rekapitulace zvýhodnění` (viz stránka Modální okno - Rekapitulace zvýhodnění) s rekapitulací (typ inzerce, délka vystavení, TOP, TIP, horká nabídka, cena inzerce, kompenzace, cena celkem) a tlačítky `Zrušit` / `Inzerovat`.
5. Potvrzení `Inzerovat` → systém strhne AB, ukončí/obnoví inzerci v novém režimu → zobrazí se `Potvrzující stránka - Zvýhodnění` (fajfka, režim, datum, název pozice, tlačítko `Přejít na výpis nabídek`).
6. Větev `Zrušit` v rekapitulaci → návrat zpět (na stránku Zvýhodnění / bez změny).
7. Větev `Dobít ActiBony` → dobití peněženky ActiBony (mimo tuto stránku) → po dobití lze režim zvolit.


**Pravidla**
- Zvýhodnit lze jen na vyšší režim než aktuální; BRONZE má na výběr SILVER/GOLD/PLATINUM, SILVER jen GOLD/PLATINUM, PLATINUM nic (maximální režim).
- Ceny režimů (bez kompenzace): SILVER 500 AB, GOLD 1 500 AB, PLATINUM 3 000 AB. V přeškrtnuté/kompenzované variantě: BRONZE→SILVER 300 AB − 120 AB = 180 AB; SILVER→GOLD 1 500 − 120 = 1 380 AB; SILVER→PLATINUM 3 000 − 120 = 2 880 AB. (Pozor: na stránce Zvýhodnění je u vybraného SILVER uvedeno 300 AB jako přeškrtnutá cena, jinde viz Rozpory.)
- Kompenzace = 10 AB za každý zbývající den stávající inzerce (v příkladu 12 zbývajících dní → 120 AB).
- Režimy se zobrazují jako disabled, pokud:
  - stav peněženky nestačí na cenu (hláška `Nedostatek ActiBonů`; admin navíc `Dobít ActiBony`);
  - uživatel nemá právo utrácet AB (hláška `Namáte práva na útracení AB`, bez tlačítka dobití).
- Při aktuálním PLATINUM se nezobrazují žádné režimy (jen informace o maximální inzerci).


**Rozpory**
- Text u PLATINUM uvádí hlášení „Nelze navýšit“; screenshot (obr. 3) říká `Máte maximální možnou inzerci PLATINUM`.
- Text popisuje stav „Nedostatek ActiBonů“ stejně pro admina i uživatele („stejný stav pro běžného uživatele“), ale screenshoty se liší: admin (obr. 4) má u každého režimu tlačítko `Dobít ActiBony`, běžný uživatel (obr. 5) ne.
- Ceny v režimu nedostatku AB (obr. 4–5) jsou uvedeny bez přeškrtnutí a bez kompenzace (500 / 1 500 / 3 000 AB), ačkoli v obr. 1–2 je u vyšších režimů vidět přeškrtnutá cena a dopočet kompenzace (např. BRONZE→SILVER přeškrtnuto 300 AB, ale u nedostatku 500 AB). Není jasné, zda se kompenzace v nedostatkovém stavu neodečítá, nebo jde jen o starší screenshot.
- Popisky režimů v obr. 4–6 jsou jiné než v obr. 1–2 („TOP 4x“ u všech, „Grafické zvýraznění 14 dní“ místo „jako TIP“, „Grafické zvýraznění 30 dní jako TIP“).
- Breadcrumb se liší: obr. 1–3 `ActiJobs - Nabídky - Inzerce`, obr. 4–6 `ActiJobs - Nabídky - Zvýhodnění`.
- Text uvádí „Aktuální režim“ a „Výběr nové inzerce“; screenshoty mají nadpis „Zvýhodnění inzerce“ a v PLATINUM stavu „Výběr inzerce“.
- Překlep v screenshotu: `Namáte práva na útracení AB` (správně „Nemáte práva na utrácení AB“).
- Není vysvětleno, jak se počítá 300 AB u BRONZE→SILVER (cena SILVER je jinde 500 AB); možná jde o starou cenu nebo slevu.


## Potvrzující stránka - Zvýhodnění (`business/nabidky-4To/potvrzujici-stranka-zvyhodneni`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/potvrzujici-stranka-zvyhodneni · důvěryhodnost: střední (screenshot potvrzuje vzhled stránky, ale znění/format data se liší od textu; text sám upozorňuje na nekonzistenci „vystavena“ vs „zvýhodněna“)

**Shrnutí**
Potvrzovací (success) stránka po zvýhodnění nabídky – stejný layout jako potvrzení inzerce, jen s breadcrumbem `Zvýhodnění`. Zobrazí fajfku, hlášení o vystavení v novém režimu (PLATINUM) s datem, název pozice a tlačítko `Přejít na výpis nabídek`. Slouží jako konečný stav po dokončení zvýhodnění (po modální rekapitulaci a potvrzení `Inzerovat`).


**Uživatelský průběh**
1. Uživatel na stránce Zvýhodnění vybere vyšší režim → `Pokračovat` → modální okno Rekapitulace zvýhodnění → `Inzerovat`.
2. Systém strhne ActiBony a provede zvýhodnění → přesměruje na tuto potvrzovací stránku → zobrazí fajfku, nový režim, datum a název pozice.
3. Klik `Přejít na výpis nabídek` → návrat na výpis nabídek.
4. Žádná jiná akce (jen patička/breadcrumb).


**Pravidla**
- Po zvýhodnění se zobrazí nový režim a datum platnosti inzerce (screenshot `do 01.03.202` – neúplné datum).
- Text upozorňuje, že hlášení má správně říkat „zvýhodněna“ místo „vystavena“ a má se sjednotit s textem v rekapitulaci; ve screenshotu je „vystavena“.
- Žádné validace na stránce.


**Rozpory**
- Text vs screenshot: znění hlášení (`úspěšně vystavena v režimu ‚PLATINUM‘ od 01.03.2022` vs `vystavena jako "PLATINUM" do 01.03.202`).
- Screenshot má uříznutý rok (`01.03.202`), pravděpodobně chyba renderu/oseknutí data – není jasné, zda je to jen screenshot, nebo reálný bug.
- Text říká „sjednotit s textem v rekapitulaci“, ale rekapitulace na screenshotu (`FSXimage.png`) mluví o „inzerovat tuto nabídku“ („Aktuální inzerát bude ukončen a znovu vystaven“), ne o zvýhodnění.
- Datum `do` vs text `od` – rozpor v interpretaci data (konec vs začátek platnosti).


## Modální okno - Rekapitulace zvýhodnění (`business/nabidky-4To/modalni-okno-rekapitulace-zvyhodneni`)

- URL: https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/modalni-okno-rekapitulace-zvyhodneni · důvěryhodnost: střední (screenshot ukazuje přesné složení modalu, ale text popisuje mírně odlišné znění otázky i některé hodnoty – viz Rozpory)

**Shrnutí**
Potvrzovací modální okno `Inzerovat` (rekapitulace zvýhodnění), které se otevře po kliknutí na `Pokračovat` na stránce Zvýhodnění. Shrne, že aktuální inzerát bude ukončen a znovu vystaven, a vypíše parametry nové inzerce (typ, délka, TOP, TIP, horká nabídka) včetně ceny inzerce, kompenzace za nevyčerpanou část a celkové ceny. Tlačítky `Zrušit` / `Inzerovat` uživatel potvrdí nebo zruší zvýhodnění.


**Uživatelský průběh**
1. Na stránce Zvýhodnění uživatel vybere režim a klikne `Pokračovat` → otevře se modal `Inzerovat` s rekapitulací.
2. Uživatel zkontroluje parametry (typ, délka, TOP, TIP, horká nabídka) a ceny (cena inzerce − kompenzace = cena celkem).
3. Klik `Inzerovat` → systém strhne `Cena celkem` AB, ukončí stávající inzerát a vystaví nový v režimu PLATINUM → potvrzovací stránka `Potvrzující stránka - Zvýhodnění`.
4. Klik `Zrušit` nebo křížek X → zavře modal bez změny (zpět na stránku Zvýhodnění).
5. Validace: celková cena nesmí být záporná (kompenzace se počítá z dosud nevyčerpané části aktuální inzerce).


**Pravidla**
- Kompenzace = odečtení za již zaplacenou (nevyčerpanou) inzerci; v příkladu `- 300 AB` z ceny `3 000 AB` → `2 700 AB`.
- Celková cena nesmí být záporná (poznámka pro vývoj).
- Po potvrzení se aktuální inzerát ukončí a znovu vystaví v novém režimu.
- Zobrazené parametry musejí odpovídat zvolenému režimu (viz Rozpory u TOP 4x vs. 8x).


**Rozpory**
- Text uvádí otázku „Opravdu si přejete zvýhodnit tuto nabídku?“; screenshot má `Opravdu si přejete inzerovat tuto nabídku ?` (a nadpis `Inzerovat`).
- Text popisuje položky „délka vystavení, automatický TOP, grafické zvýraznění, horká nabídka, Cena inzerce, Kompenzace, Cena celkem“ – screenshot to potvrzuje, ale řádek se jmenuje `Horká nabídky` (překlep) a `Grafické zvýraznění (TIP)`.
- Kompenzace ve screenshotu je `- 300 AB`, na stránce Zvýhodnění je uváděna kompenzace 120 AB (12 dní × 10 AB) a přeškrtnutá cena 3 000 → 2 880 AB. Hodnoty nejsou konzistentní.
- `Automatický TOP 4x` u PLATINUM v modalu vs. `Automatický TOP 8x` u PLATINUM na stránce Zvýhodnění (obr. 1–2) a `4x` v nedostatkových screenshotech (obr. 4–5).
- Text tvrdí, že v rekapitulaci je text „zvýhodněna“, se kterým se má sjednotit potvrzovací stránka; screenshot rekapitulace ale obsahuje „inzerovat“ / „ukončen a znovu vystaven“.


## Výpis (`business/odpovedi-8NE/vypis`)

- URL: https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/vypis · důvěryhodnost: střední (10 screenshotů věrně dokumentuje výpis i filtry; text je stručný, popisky obrázků 1 a 2 jsou prohozené a několik textů neodpovídá screenshotům – viz Rozpory)

**Shrnutí**
Výpis odpovědí (uchazečů) na inzerované nabídky v Business sekci `Odpovědi`. Odpovědi jsou rozdělené do pěti kategorií podle stavu zpracování (Neposouzení, Předvybraní, Užší výběr, Vybraní, Zamítnutí), dají se filtrovat podle nabídky / kontaktní osoby / firmy / inzertního profilu a zobrazují se jako karty uchazečů s datem odpovědi, pozicí, místem, firmou, kontaktní osobou a počtem příloh. Odtud se kliknutím na odpověď otevírá detail odpovědi (full modální okno / stránka).


**Uživatelský průběh**
1. Přihlášený Business uživatel otevře `ActiJobs - Odpovědi` → systém zobrazí výpis odpovědí; výchozí stav může být prázdný (`Zatím zde nemáte žádné odpovědi`) nebo naplněný se seznamem uchazečů.
2. Přepnutí záložky kategorie (`Neposouzení` / `Předvybraní` / `Užší výběr` / `Vybraní` / `Zamítnutí`) → seznam se přefiltruje na odpovědi v daném stavu; u `Vybraní` se zobrazí řádek akcí `Uchazeč nastoupil / Byl přijat` / `Uchazeč nenastoupil / Nebyl přijat` a u karet akční tlačítka.
3. Klik na řádek/uchazeče → otevře se `Detail - Full modální okno` (případně `Detail - Stránka` pro sdílený odkaz).
4. Filtrování:
   - Otevření selectu `- Vyberte nabídku nebo kontaktní osobu -` / modalu `Filtry` → výběr nabídky / kontaktní osoby / inzertního profilu / firmy (viz Modální okno filtrů).
   - Po výběru nabídky → zobrazí se karta nabídky s místem a firmou + `Termín inzerce` select a checkbox `Zobrazit pouze mnou vystavené nabídky (termíny)`; výpis se zúží a zjednoduší.
   - Po výběru kontaktní osoby / firmy / inzertního profilu → zobrazí se `Náhled nabídky` (lupa) a výpis se přefiltruje.
   - Klik na X u vybraného filtru → filtr se zruší a vrátí se výchozí výpis.
   - Zaškrtnutí `Zobrazit pouze odpovědi aktivních inzercí` → skryje odpovědi na neaktivní inzerce.
5. Paginace `1 2 3 4 5` / `< >` → přechod na jinou stránku výpisu.
6. Klik na `Náhled nabídky` → náhled nabídky (public/business náhled).


**Pravidla**
- Odpověď patří vždy do právě jedné z kategorií podle stavu zpracování; počty v záložkách odpovídají počtu odpovědí v kategorii (ve screenshotu ukázková čísla 4/48/48/48/48, celkem `48 Uchazečů`).
- Výchozí stav filtru = všechny odpovědi; prázdný výsledek → `Zatím zde nemáte žádné odpovědi`.
- Checkbox `Zobrazit pouze odpovědi aktivních inzercí` omezuje výpis na aktivní inzerce; u filtru Nabídka existuje varianta `Zobrazit pouze mnou vystavené nabídky (termíny)` (filtruje podle historie inzerce, ne aktuálního stavu).
- Filtr `Termín inzerce` lze vybrat jen u konkrétní nabídky.
- Některé filtry mohou být disabled, pokud účet nemá oprávnění vidět odpovědi všech uživatelů.
- Akce u karty ve stavu Vybraní: fajfka = `Uchazeč nastoupil / Byl přijat`, X = `Uchazeč nenastoupil / Nebyl přijat`.


**Rozpory**
- Dossier popisky obrázků 1 a 2 jsou prohozené: `business-084-clean.png` je prázdný stav, `business-085-clean.png` je naplněný výpis.
- Text uvádí prázdný stav hlášením „Zatím zde nejsou žádné odpovědi“; screenshot má `Zatím zde nemáte žádné odpovědi`.
- Obr. 3 je označen „Výpis – rozbalené filtry“, ale zobrazuje záložku `Vybraní` s akcemi nastoupil/nenastoupil, žádné rozbalené filtry.
- Text u filtru Nabídka: „seznam nabídek; u nabídky lze zvolit termín inzerce (‚Zvolte termín nahoře‘)“ – screenshot má `- Vyberte termín -` a titulek `Termín inzerce`, ne „Zvolte termín nahoře“.
- Text u filtru Kontaktní osoba/Firma/Inzertní profil popisuje jen seznam hodnot, ale screenshoty zachycují i varianty po výběru filtru s odkazem `Náhled nabídky` a bez některých řádků v kartách.
- Text u typu „Práce s cestováním“ uvádí „Praha, 10 (okresy)“, screenshot má `Praha, Středočeský kraj`.
- Datum v naplněném výpisu je oříznuté (`25.11.2018 08:2`) – může být jen chyba screenshotu/šířky sloupce.
- Počty v záložkách jsou v ukázce nerealistické (48 u všech kategorií kromě 4) – demo data.


## Detail - Full modální okno (`business/odpovedi-8NE/detail-full-modalni-okno`)

- URL: https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-full-modalni-okno · důvěryhodnost: střední (6 screenshotů věrně ukazuje všech pět stavů a modál dalších odpovědí; text je stručný a v popisu tlačítek se částečně rozchází s obrázky)

**Shrnutí**
Fullscreen modální okno `Odpověď` s detailem odpovědi uchazeče, které se otevírá kliknutím na odpověď ve výpisu. Zobrazuje kontakt na uchazeče, datum odpovědi, stav (a historii stavů), přílohy, zprávu, nabídku a tlačítka pro zpracování; v patičce lze přepínat na předchozí/další odpověď. Stavově se mění dostupné akce (Zpracovat → volby dalšího stavu; Vybraný → Nastoupil / Nenastoupil; Zamítnutý → jen čtení).


**Uživatelský průběh**
1. Uživatel ve výpisu klikne na odpověď → otevře se full modální okno `Odpověď` s detailem uchazeče.
2. Prohlížení: kopírování telefonu/e-mailu (ikona kopírování), otevření přílohy `Životopis` / externího odkazu, čtení zprávy, náhled nabídky (lupa).
3. Klik `Zobrazit` v pruhu `Tento uchazeč již odpovídal na vaše nabídky` → otevře se modál `Odpovědi na jiné nabídky` (seznam nabídek a datum odpovědi) → X zavře.
4. Přepínání odpovědí: `< Předchozí` / `Další >` v patičce → načte detail předchozího/dalšího uchazeče.
5. Zpracování podle stavu:
   - Stav Neposouzený/Předvybraný/Užší výběr → klik `Zpracovat` → otevře se modál `Zpracování uchazeče` s nabídkou přechodů (Předvybrat / Užší výběr / Zamítnout; pro Užší výběr Vybrat / Zamítnout) → potvrzení s checkboxem nevratnosti → hotovo (viz Modální okna zpracování uchazeče).
   - Stav Vybraný → klik `Nastoupil / Byl přijat` → potvrzovací modál (checkbox nevratnosti) → `Označit` → hotovo `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"`; nebo klik `Nenastoupil / Nebyl přijat` → potvrzovací modál s důvodem (`Vybrali jsme jiného kandidáta` / `Kandidát nabídku nepřijal`) a checkboxem → `Označit` → hotovo.
   - Stav Nastoupil / Nenastoupil / Zamítnutý → žádné akce zpracování, jen Předchozí/Další a zavření X.
6. Zavření X → návrat na výpis odpovědí.


**Pravidla**
- Přílohy jsou dostupné jen po omezenou dobu (`Přílohy budou dostupné do 12.06.2025`); po zamítnutí `Přílohy již nejsou dostupné` (odkazy neaktivní/přeškrtnuté).
- Stav určuje dostupné akce: Neposouzený/Předvybraný/Užší výběr → `Zpracovat`; Vybraný → `Nastoupil / Byl přijat` a `Nenastoupil / Nebyl přijat`; Nastoupil/Nenastoupil/Zamítnutý → jen navigace.
- Přechody stavů jsou nevratné (potvrzuje checkbox v navazujících modálech).
- "Tento uchazeč již odpovídal na vaše nabídky" je informační pruh s odkazem `Zobrazit` na další odpovědi uchazeče.


**Rozpory**
- Text tvrdí, že v detailu jsou „tlačítka pro zpracování (Užší výběr / Zamítnout)“; screenshot (obr. 1) má jediné tlačítko `Zpracovat`, které otevírá modál se seznamem možností.
- Text popisuje otevření modálu „Odpovědi na jiné nabídky“ klikem na „odkaz s počtem dalších odpovědí“; screenshot má odkaz `Zobrazit` v pruhu `Tento uchazeč již odpovídal na vaše nabídky` (bez počtu).
- Text uvádí název stavu `Vybraný`; screenshot badge má `Vybraní`.
- Překlepy v UI: `Před 21 minutam`, `Častečně vyžaduje cestování`.
- V obr. 1 jsou najednou zobrazeny tři badge stavů (`Neposouzený`, `Předvybraný`, `Užší výběr`) – není vysvětleno, zda jde o výběr cílového stavu, historii, nebo jen ukázku všech stavů v mockupu.
- U zamítnutého (obr. 5) text zmiňuje „další zpracování už není dostupné“ – screenshot to potvrzuje (žádná tlačítka).


## Detail - Stránka (`business/odpovedi-8NE/detail-stranka-YrI`)

- URL: https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/detail-stranka-YrI · důvěryhodnost: střední (7 screenshotů věrně zachycuje stavy na samostatné stránce i chybové stavy; text se však v některých zněních a prvcích rozchází se screenshoty – viz Rozpory)

**Shrnutí**
Samostatná stránka s detailem odpovědi (stejný obsah jako full modální okno), určená pro sdílení odkazu na konkrétní odpověď. Obsahuje hlavičku s názvem nabídky, údaje uchazeče, stav, přílohy, zprávu, nabídku a akce podle stavu. Navíc řeší chybové stavy: neexistující odpověď (404 `Stránka neexistuje`) a nedostatečná oprávnění (varovný banner + skryté osobní údaje).


**Uživatelský průběh**
1. Uživatel otevře přímý odkaz na detail odpovědi → systém ověří existenci odpovědi a oprávnění.
   - Odpověď neexistuje / smazána / bez přístupu → stránka `404 Stránka neexistuje` s tlačítkem `Přejít na výpis odpovědí`.
   - Uživatel nemá právo zobrazit odpovědi všech uživatelů / odpověď patří jiné kontaktní osobě → žlutý banner `Nemáte dostatečné oprávnění k této odpovědi / Tato odpověď patří kontaktní osobě: …` + redigované osobní údaje, zůstává nabídka.
   - Oprávněný uživatel → zobrazí se karta detailu.
2. Klik na kopírování telefonu/e-mailu, přílohu `Životopis`, externí odkaz → odpovídající akce (kopírování / otevření).
3. Podle stavu:
   - Neposouzený/Předvybraný/Užší výběr → klik `Zpracovat` → modály zpracování uchazeče (Předvybrat / Užší výběr / Zamítnout; pro Užší výběr Vybrat / Zamítnout).
   - Vybraný → klik `Nastoupil / Byl přijat` nebo `Nenastoupil / Nebyl přijat` → potvrzovací modály (checkbox nevratnosti, u nenastoupil výběr důvodu).
   - Nastoupil/Nenastoupil/Zamítnutý → jen čtení.
4. Po dokončení zpracování na této stránce mají poslední modály jiná tlačítka než ve full modálním okně (poznámka na Podkladech: na konci procesu zpracování jsou jiné tlačítka než u detailu ve Full modálním okně – viz stránka Podklady/Odpovědi a Modální okna zpracování uchazeče).


**Pravidla**
- Stránka slouží pro sdílení odkazů na konkrétní odpověď (trvalý odkaz).
- Existence/oprávnění: pokud odpověď neexistuje nebo je smazaná / bez přístupu → `Stránka neexistuje` (404) s odkazem na výpis odpovědí.
- Oprávnění se řídí právy podúčtu – viz Práva uživatele; bez práva vidět odpovědi všech uživatelů se zobrazí banner `Nemáte dostatečné oprávnění k této odpovědi` (s uvedením kontaktní osoby, které odpověď patří) a osobní údaje se redigují.
- Přílohy po zamítnutí nejsou dostupné (šedé/přeškrtnuté).
- Stavové akce stejné jako v modálním okně: Zpracovat pro první tři stavy, Nastoupil/Nenastoupil pro Vybraného, nic pro koncové stavy.


**Rozpory**
- Text uvádí hlášení „K této stránce nemáte dostatečná oprávnění“; screenshot má `Nemáte dostatečné oprávnění k této odpovědi` + `Tato odpověď patří kontaktní osobě: Františka Omáčková`.
- Text u 404 tvrdí „s odkazem na výpis nabídek“; screenshot má tlačítko `Přejít na výpis odpovědí`.
- Text u detailu zmiňuje „Odpovědi uchazeče, Odpovědi uchazeče na další nabídky“; na screenshotech stránky tato sekce/pruh `Tento uchazeč již odpovídal na vaše nabídky` vůbec není (na rozdíl od full modálního okna).
- Text popisuje hlavičku s názvem nabídky, ale screenshoty hlavičku s názvem nabídky nemají – nahoře je breadcrumb `ActiJobs - Odpovědi - Detail odpovědi` a karta začíná jménem uchazeče; název nabídky je až v sekci Nabídka.
- Text uvádí stav `Vybraný`; screenshot badge má `Vybraný` (na rozdíl od modálního okna, kde je `Vybraní`).
- Text tvrdí, že „Stejný detail odpovědi jako v modálním okně“ – liší se v akčních prvcích (Zpracovat je uvnitř karty, chybí pruh dalších odpovědí, chybí X).
- Překlep v UI: `Před 21 minutam`.


## Modální okno filtrů (`business/odpovedi-8NE/modalni-okno-filtru`)

- URL: https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okno-filtru · důvěryhodnost: střední (6 screenshotů přesně ukazuje záložky, vyhledávání, řádky i termíny inzerce; textové popisky obrázků 3 a 5 jsou nepřesné/prohozené a liší se i názvy firem)

**Shrnutí**
Modální okno `Filtry` pro výpis odpovědí. Umožňuje vybrat hodnotu filtru z kategorií `Nabídka`, `Kontaktní osoba`, `Inzertní profil` a `Firma`; každá kategorie má dole vyhledávací pole a seznam hodnot. Z nabídky lze navíc otevřít výběr `Termín inzerce` (historie inzerce konkrétní nabídky). Filtry mohou být v některých situacích disabled (např. účet bez oprávnění vidět odpovědi všech uživatelů).


**Uživatelský průběh**
1. Uživatel ve výpisu odpovědí otevře filtr (select / modální okno `Filtry`) → zobrazí se modál `Filtry` se záložkou `Nabídka`.
2. Přepnutí záložky (`Nabídka` / `Kontaktní osoba` / `Inzertní profil` / `Firma`) → seznam hodnot se změní; vyhledávací pole zůstává s placeholderem `Název nabídky`.
3. Zadání textu do vyhledávání → filtruje seznam hodnot (vyhledávání podle názvu).
4. Klik na řádek hodnoty → vybere filtr a zavře modál / promítne se do výpisu odpovědí (viz Výpis – filtry Nabídka / Kontaktní osoba / Firma / Inzertní profil).
5. Větev Nabídka: po výběru nabídky se na výpisu zpřístupní `Termín inzerce` → výběr termínu (historie inzerce dané nabídky) → filtr výpisu.
6. Zavření X → zavře modál bez změny.
7. Disabled větev: pokud účet nemá oprávnění vidět odpovědi všech uživatelů, některá záložka (např. `Kontaktní osoba`) je disabled a nelze ji vybrat.


**Pravidla**
- Filtry mohou být disabled, např. pokud účet nemá oprávnění vidět odpovědi všech uživatelů (obr. 4 – disabled `Kontaktní osoba`).
- Termín inzerce lze vybrat jen u konkrétní nabídky – filtruje se podle historie inzerce, ne podle aktuálního stavu (poznámka pro vývoj).
- Termíny mají stav barevnou tečkou (teal = aktuální/aktivní `od …`, červená = ukončené `od … - do …`; význam není v textu výslovně popsán, ale odpovídá to aktivní vs. ukončené inzerci).
- Vyhledávání filtruje hodnoty v aktivní záložce podle názvu.


**Rozpory**
- Text k obr. 3 uvádí firmy „AmRest a.s., AmRest Restaurace a.s.“; screenshot `DtUimage.png` má `Amrest a.s.` a `Americké restaurace a.s.`.
- Text k obr. 5 uvádí „seznam firem (Pizza Hut, KFC, Burger King, AmRest)“; screenshot `wh6image.png` je záložka `Inzertní profil` s dvojicemi profil / firma (`Amrest s.r.o.` vs `Americké restaurace a.s.`).
- Text k obr. 1 uvádí příklad „Pizza Hut…“ v seznamu nabídek; screenshot nabídky má jen `Provozní v hotelové restauraci` (Pizza Hut je firma, ne název nabídky).
- Text k obr. 4 popisuje jen jako „jiná varianta seznamu nabídek“; ve skutečnosti jde o variantu s disabled záložkou `Kontaktní osoba`.
- Placeholder `Název nabídky` zůstává i na záložkách Kontaktní osoba / Inzertní profil / Firma – pravděpodobná UI nekonzistence.
- Význam barevných teček u Termínu inzerce není v textu vysvětlen (teal vs červená).
- Vztah mezi `Amrest s.r.o.` (inzertní profil) a `Amrest a.s.` (firma) není v ukázkách vysvětlen – demo data nejsou konzistentní.


## Modální okna zpracování uchazeče (`business/odpovedi-8NE/modalni-okna-zpracovani-uchazece`)

- URL: https://bookstack.vpn.actijobs.com/books/odpovedi-8NE/page/modalni-okna-zpracovani-uchazece · důvěryhodnost: střední (24 screenshotů detailně pokrývá celý stavový automat; text je stručný a popisky několika obrázků jsou přiřazené k jiným stavům, než co je na obrázku skutečně vidět)

**Shrnutí**
Sada modálních oken pro zpracování uchazeče (odpovědi), kterými se uchazeč posouvá mezi sekcemi `Neposouzení` → `Předvybraní` → `Užší výběr` → `Vybraní` → `Nastoupil / Byl přijat` nebo `Nenastoupil / Nebyl přijat`, případně `Zamítnutí`. Každý přechod má výběrový modál (`Zpracování uchazeče`), potvrzovací modál (často s povinným checkboxem nevratnosti a u zamítnutí/nenastoupil s volbou informování/důvodu) a výsledkový (done) modál s volbou `Přejít na výpis` / `Další uchazeč` / `Zavřít`.


**Uživatelský průběh**
1. Uživatel v detailu odpovědi klikne `Zpracovat` (stav Neposouzený/Předvybraný/Užší výběr) → otevře se modál `Zpracování uchazeče` s možnostmi podle aktuálního stavu:
   - Neposouzený → Předvybrat / Užší výběr / Zamítnout
   - Předvybraný → Užší výběr / Zamítnout
   - Užší výběr → Vybrat / Zamítnout
2. Klik na možnost → potvrzovací modál s otázkou `Opravdu si přejete přesunout tohoto uchazeče do sekce "<Sekce>" ?` a jménem.
   - Pokud je vyžadován checkbox nevratnosti → tlačítko `Přesunout` je disabled, dokud uživatel nezaškrtne `Uvědomuji si, že tato akce je nevratná`.
   - U Zamítnutí navíc volba `Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`.
3. Klik `Přesunout` → systém přesune uchazeče a zobrazí done modál `Tento uchazeč byl přesunut do sekce "<Sekce>"` s volbou:
   - `Zavřít` / `Přejít na výpis` (nebo `Zpět na výpis` / `Přejít na výpis`),
   - `Zpět na výpis` / `Další uchazeč`,
   - `Zpět na výpis` / `Nemáte další uchazeče` (disabled, pokud není další uchazeč).
4. Větev Vybraný:
   - V detailu klik `Nastoupil / Byl přijat` → potvrzovací modál (volitelně checkbox nevratnosti) → `Označit` → done modál `Tento uchazeč byl označen jako "Uchazeč nastoupil / Byl přijat"` + `Ok`.
   - Klik `Nenastoupil / Nebyl přijat` → potvrzovací modál s volbou důvodu (`Vybrali jsme jiného kandidáta` / `Kandidát nabídku nepřijal`) a checkboxem → `Označit` → done modál `Tento uchazeč byl označen jako "Uchazeč nenastoupil / Nebyl přijat"` + `Ok`.
5. Klik `Zrušit` / `Zpět` / X → návrat bez změny stavu.
6. Klik `Ok` / `Zavřít` / `Zpět na výpis` → návrat na výpis odpovědí; `Další uchazeč` → otevře detail dalšího uchazeče; `Přejít na výpis` → výpis odpovědí.
7. Poznámka z Podkladů: na konci procesu zpracování na stránce Detail jsou v posledním okně jiná tlačítka než u d …


**Pravidla**
- Přechody mezi sekcemi jsou nevratné – potvrzuje se zaškrtávacím polem `Uvědomuji si, že tato akce je nevratná` (tlačítko disabled do zaškrtnutí). V některých screenshotech checkbox chybí (varianty bez checkboxu) – pravděpodobně se zobrazuje podmíněně.
- Informování uchazeče e-mailem: u zamítnutí volba ihned / se zpožděním 24 h; done modál ukazuje `Uchazeč bude o zamítnutí informován za 24h`. U užšího výběru text `Uchazeč bude informován, že postoupil do užšího výběru…`.
- Po každé akci se nabízí přechod na výpis nebo na dalšího uchazeče – tok musí zůstat plynulý; pokud není další uchazeč, tlačítko `Další uchazeč` se změní na `Nemáte další uchazeče` a je disabled.
- U nenastoupení nutný výběr důvodu (jedno radio vždy předvybrané: `Vybrali jsme jiného kandidáta`).
- U vybraní info `Kategorie vybraní` vysvětluje význam kategorie.
- Stavový automat: Neposouzení → {Předvybraní, Užší výběr, Zamítnutí}; Předvybraní → {Užší výběr, Zamítnutí}; Užší výběr → {Vybraní, Zamítnutí}; Vybraní → {Nastoupil / Byl přijat, Nenastoupil / Nebyl přijat}; Zamítnutí a konce = terminální.


**Rozpory**
- Popisky obrázků v dossieru jsou u několika záměněné:
  - obr. 5 „Předvybraný – hotovo“ (`S0Jimage.png`) je ve skutečnosti `Vybrat uchazeče` / přesun do `Vybraní`;
  - obr. 7 „Užší výběr – potvrzení s checkboxem“ (`9oRimage.png`) je ve skutečnosti `Zamítnout uchazeče` (radio 24h/ihned, bez checkboxu);
  - checkbox varianta Užší výběru (`9v9image.png`) je až na stránce Podklady/Odpovědi, ne v této sadě.
- Text tvrdí, že „Užší výběr“ potvrzení má povinné zaškrtnutí „Uvědomuji si, že tuto akce je nevratná!“ – na obr. 8 (`kpVimage.png`) checkbox není; existuje ale varianta s checkboxem na Podkladech (`9v9image.png`) s textem `Uvědomuji si, že tato akce je nevratná` (jiné znění než v textu: „tuto akce“ vs „tato akce“).
- Text tvrdí, že „Přesun do Předvybraný … hlášení … s tlačítky Zavřít a Přejít na výpis“; v této sadě je done Předvybraný jen se `Zpět na výpis` / `Další uchazeč` (`HB9image.png`), varianta `Zavřít`/`Přejít na výpis` je na Podkladech (`3BRimage.png`).
- Text popisuje „Přehled zpracování: aktuální stav (zvýrazněný)“ – na screenshotech nejsou stavy zvýrazněné, pouze seznam dostupných akcí podle aktuálního stavu.
- Některé potvrzovací modály mají checkbox nevratnosti a disabled tlačítko, jiné (varianty) bez checkboxu a tlačítko aktivní – není popsáno, na čem závisí (pravděpodobně oprávnění/role nebo starší vs. novější návrh).
- Text u Zamítnutí uvádí tlačítka `Zpět na výpis` a `Nemáte další uchazeče` (neaktivní, pokud už žádný další není) – screenshot `EaIimage.png` to potvrzuje; další varianty jsou `Zavřít`/`Přejít na výpis` a `Zpět na výpis`/`Další uchazeč`.
- Překlepy v UI: `Tento chazeč` (HB9), `nejsplíše` (kpV/28e), `Uvědomuji si, že tato akce je nevratná` vs text „tuto akce“.


## Inzertní profil (`business/podklady/inzertni-profil`)

- URL: https://bookstack.vpn.actijobs.com/books/podklady/page/inzertni-profil · důvěryhodnost: vysoká pro flow (56 screenshotů pokrývá celý životní cyklus nastavení, editace, loga i chyb); nízká pro textovou specifikaci (stránka obsahuje jen názvy sekcí/obrazků bez popisného textu) a v datech jsou nekonzistence (KFC vs Amrest, různé názvy firem)

**Shrnutí**
Sada podkladových screenshotů k obrazovce `Detail profilu` inzertního profilu (v knize Podklady, bez doprovodného textu). Pokrývá nastavení profilu (aktivace/deaktivace/smazání), menu Možnosti a Úprava základních údajů, změnu Firma (včetně ukončení aktivních nabídek), změnu Název profilu (dle firmy / vlastní se schvalovacím procesem), Úprava dalších údajů (typ profilu, počet zaměstnanců, obory činností), správu loga (přidání, úprava, ořez 1:1/2:1, mazání, zablokované logo) a chybové stavy na Detailu profilu (neschválený název, zablokované logo, neschválené odblokování loga).


**Uživatelský průběh**
1. Uživatel na `Detail profilu` klikne na ozubené kolo → `Nastavení` → podle stavu:
   - `Deaktivovat` → potvrzení `Opravdu si přejete deaktivovat tento profil ?` → `Pokračovat` → done `Tento profil byl úspěšně deaktivován` → `Ok`.
   - `Aktivovat` → potvrzení → `Pokračovat` → done `Tento profil byl úspěšně aktivován` → `Ok`.
   - `Smazat` → potvrzení `Opravdu si přejete smazat tento profil ?` → `Pokračovat` → done `Tento profil byl úspěšně smazán` → `Ok`.
   - Pokud profil čeká na schválení → `Aktivovat`/`Smazat` disabled s oranžovou hláškou.
2. Klik na `Možnosti` (na detailu) → modal `Možnosti` (Logo / Firma / Název profilu / Další údaje; po odeslání názvu ke schválení jsou Firma a Název profilu disabled).
3. `Logo` → menu `Upravit`/`Smazat`/`Zpět`:
   - `Upravit` → `Úprava loga` → `Upravit stávající logo` → ořez 1:1/2:1 + zoom → `Pokračovat` → `Souhrn` → `Uložit` → done `Logo bylo úspěšně uloženo`.
   - Pokud je logo zablokované → místo Upravit červeně `Zablokované logo` → nahrát nové logo → ořez → `Souhrn` s info `Ověření nového loga` → `Uložit` → logo odesláno ke schválení → done `Logo bylo úspěšně uloženo`.
   - `Smazat` → `Opravdu si přejete smazat logo ?` → `Smazat` → done.
   - Přidání loga (prázdný profil): `Přidání loga` → nahrát soubor → ořez → `Souhrn` → `Uložit` → done `Logo bylo úspěšně přidáno`.
4. `Úprava základních údajů` → `Firma` / `Název profilu` / `Další údaje` (nebo přímo z `Možnosti`):
   - `Firma`: výběr jiné firmy → `Pokračovat` → potvrzení se seznamem přechodu a checkboxem `Souhlasím s ukončení aktivních nabídek tohoto profilu` → `Změnit` → done `Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny`.
   - `Název profilu`: záložka `Dle firmy` (radio ze seznamu variant) nebo `Vlastní` (input + ověření: název*, odkaz k ověření, p …


**Pravidla**
- Logo: povolené formáty `jpg, jpeg, png`, max. velikost souboru 5 MB, min. velikost 300×300 px; ořez 1:1 nebo 2:1.
- Změna firmy u profilu s aktivními nabídkami → po uložení se aktivní nabídky ukončí; nutný souhlas checkboxem `Souhlasím s ukončení aktivních nabídek tohoto profilu`; potvrzení zobrazí přechod stará → nová firma.
- Vlastní název profilu → odesílá se ke schválení (všední dny, max. 24 h); po dobu schvalování nelze název upravit; do schválení jsou `Firma` a `Název profilu` v Možnostech disabled.
- Neschválený název → banner `Název "<X>" nebyl schválen` s kontaktem `overeni@actijobs.com` / `+420 123 456 789`.
- Zablokované logo → nelze upravit stávající, lze nahrát nové → odesílá se ke schválení (max. 24 h ve všední dny), během schvalování nelze logo změnit ani smazat.
- Změna typu profilu (Přímý zaměstnavatel ↔ Personální/pracovní agentura) → nutné ukončit všechny inzerované nabídky profilu; checkbox `Souhlasím s ukončení inzerovaných nabídek tohoto profilu`; tlačítko `Ukončit` červené.
- Profil čekající na schválení: `Aktivovat`/`Smazat` disabled s hláškou „…bude možné až po schválení profilu“.
- Zobrazení loga: tři místa (`V detailu inzerenta`, `V inzerátu`, `Jako významný zaměstnavatel`) – v ukázce zapnuto jen `V detailu inzerenta`.


**Rozpory**
- Stránka nemá téměř žádný text – všechny popisy jsou jen názvy sekcí typu „Nastavení - První krok“, „Možnosti - První krok“; skutečné chování je pouze na screenshatech.
- Obr. 20 (`s0Jimage.png`) je omylem vložený screenshot z flow Odpovědi (`Vybrat uchazeče` / Lenka Malá), do Inzertního profilu nepatří.
- Demo data jsou nekonzistentní: detail profilu má v obr. 54 název `KFC`, ale pole i logo jsou `Amrest`/`Amrest a.s.`; v obr. 15–16 mají obě firmy stejné IČO i DIČ `25469874`; v obr. 25 je potvrzení `Restaurace Amrest`, ale done obr. 26 ukazuje `Amrest`; v obr. 18 je `Restaurace Amrest`.
- Obr. 35: interval `2 499 - 2 599`? přesně `2 499 - 2 999` překrývá předchozí `2 000 - 2 499` – pravděpodobný překlep v datech (správně 2 500 – 2 999).
- Text „Uprava dalších údajů“ bez diakritiky (překlep v UI).
- Není popsáno, jaké právo/role jsou potřeba pro jednotlivé akce (aktivace, změna firmy, změna typu profilu) – pouze stavy disabled podle schvalování.
- Není vysvětlen rozdíl mezi `Možnosti` (modal) a `Úprava základních údajů` (modal) – oba obsahují Firma/Název profilu/Další údaje (Možnosti navíc Logo).
- Není popsáno, kdy je profil ve stavu „čeká na schválení“ (po odeslání vlastního názvu nebo loga) a jak dlouho trvá, jen text o max. 24 h ve všední dny.
- Chybí popis, co přesně znamenají tři řádky `Zobrazení loga` (`V detailu inzerenta`, `V inzerátu`, `Jako významný zaměstnavatel`) a kdo je přepíná (v ukázce jsou needitovatelné řádky s info ikonami).


## Odpovědi (`business/podklady/odpovedi`)

- URL: https://bookstack.vpn.actijobs.com/books/podklady/page/odpovedi · důvěryhodnost: střední (45 screenshotů je převážně duplicitní sada k knize Odpovědi – obsahují ale několik unikátních variant, které v knize Odpovědi chybí; text stránky tvoří jen názvy sekcí a jedna poznámka o rozdílu tlačítek)

**Shrnutí**
Podkladová stránka (kniha Podklady), která shromažďuje screenshoty celého flow `Odpovědi` – výpis odpovědí (default/prázdný/vybraní), typy nabídek ve výpisu, filtry a termíny inzerce, potvrzení a výsledkové stavy `Uchazeč nastoupil / byl přijat` a `Uchazeč nenastoupil / nebyl přijat` a všechna okna zpracování uchazeče. Většina obrázků se opakuje v knize Odpovědi, ale tato stránka přidává chybějící varianty (checkbox u Užšího výběru, výsledkové modály se `Nemáte další uchazeče` / `Zavřít` / `Přejít na výpis`) a poznámku, že na konci zpracování na stránce Detail jsou jiná tlačítka než v posledním okně Full modálního detailu.


**Uživatelský průběh**
1. `Výpis odpovědí` – výchozí/prázdný stav nebo naplněný výpis; přepínání záložek včetně `Vybraní` s akcemi nastoupil/nenastoupil.
2. `Filtr` – otevření modalu `Filtry` → záložky Nabídka / Kontaktní osoba / Inzertní profil / Firma → vyhledávání a výběr hodnoty; u Nabídky navíc `Termín inzerce`; disabled záložka při chybějícím oprávnění.
3. `Detail odpovědi → Zpracovat → Modál Zpracování uchazeče` → výběr cílové sekce podle aktuálního stavu (Neposouzený: Předvybrat/Užší výběr/Zamítnout; Předvybraný: Užší výběr/Zamítnout; Užší výběr: Vybrat/Zamítnout).
4. Potvrzovací modál (s checkboxem nevratnosti nebo bez; u Zamítnutí radio `Informovat uchazeče se zpožděním 24h` / `Informovat uchazeče ihned`; u Nenastoupil radio důvodu) → `Zpět` / `Přesunout`|`Označit`.
5. Done modál s fajfkou a výsledkem → tlačítka podle varianty:
   - `Zpět na výpis` / `Další uchazeč`,
   - `Zpět na výpis` / `Nemáte další uchazeče` (disabled),
   - `Zavřít` / `Přejít na výpis`,
   - `Zpět na výpis` / `Přejít na výpis`,
   - u Nastoupil/Nenastoupil jen `Ok`.
6. Návrat na výpis / další uchazeč / detail.
7. Poznámka: při zpracování na stránce Detail (ne ve Full modálním okně) mají poslední (done) modály jiná tlačítka.


**Pravidla**
- Stejná pravidla jako v knize Odpovědi: přechody mezi sekcemi jsou nevratné (checkbox nevratnosti, disabled potvrzovací tlačítko do zaškrtnutí), informování e-mailem volitelné (ihned / +24 h), po akci nabídnout výpis nebo dalšího uchazeče; `Nemáte další uchazeče` je disabled varianta `Další uchazeč`.
- Unikátní zjištění: checkbox nevratnosti existuje i pro `Užší výběr` (varianta `9v9image.png`), ne jen pro Vybraní, Zamítnutí, Nastoupil a Nenastoupil; zároveň existují varianty bez checkboxu (pravděpodobně podmíněné oprávněním/role).
- Na konci procesu na stránce Detail jsou jiná tlačítka než ve Full modálním okně (explicitní poznámka v textu stránky).


**Rozpory**
- Stránka je duplicitní sbírka screenshotů k knize Odpovědi – většina obrázků se opakuje; unikátní jsou hlavně varianty `9v9`, `1Sq`, `25f`, `Mvw`, `3BR` (checkbox u Užšího výběru, `Nemáte další uchazeče`, `Zavřít`/`Přejít na výpis` u Předvybraného).
- Text poznámky obsahuje překlep `vyskočínám` a je nejasný: „Pokud klikneme na tlačítko zpracování na Stránce detail ( vyskočínám na konci procesů zpracování v posledním okně jsou jiné tlačítka než u detailu ve Full modalním okně“ – chybí popis, která konkrétní tlačítka se liší (podle screenshotů jde o rozdíl mezi `Zpět na výpis`/`Další uchazeč` vs. `Zavřít`/`Přejít na výpis`/`Nemáte další uchazeče`).
- Název obr. 2 „Výpis + Prázdné filtry“ je zavádějící – zobrazuje naplněný výpis s prázdnými filtry.
- Datum v kartách je oříznuté (`25.11.2018 08:2`), v `ax7nabidka` je `08:25`.
- Stejné nekonzistence jako v knize Odpovědi: text vs. screenshoty u empty state (`nejsou` vs `nemáte`), `Praha, 10 (okresy)` vs `Praha, Středočeský kraj`, popisky některých obrázků v knize Odpovědi prohozené.
