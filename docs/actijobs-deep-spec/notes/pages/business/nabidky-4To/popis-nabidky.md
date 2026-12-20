# Popis nabídky

- **ID:** `business/nabidky-4To/popis-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/popis-nabidky
- **Důvěryhodnost:** střední — prázdný i vyplněný stav doložen screenshoty, ale klíčový „builder“ (celoobrazovkové modální okno editoru) v podkladech zcela chybí a text to sám přiznává.

## Shrnutí
Sekce „Popis nabídky“ v nové nabídce. Povinný rich textový editor pro popis pracovní pozice – prázdný stav vyzývá k přidání popisu, vyplněný stav zobrazí naformátovaný text s tlačítkem „Upravit“. Slouží k sepsání náplně práce, požadavků a nabídky uchazeči.

## Aktéři a oprávnění
Firma / uživatel business účtu vyplňující novou nabídku (případně její úpravu). Pole je povinné („Popis nabídky *“). Kdo smí editovat (role podúčtu) stránka neřeší.

## Obrazovky a stavy
1. **Prázdný stav** (obr. 1, `popis-prazdny.png`)
   - Bílá karta s nadpisem „Popis nabídky *“.
   - Uvnitř velká plocha s přerušovaným rámečkem, uprostřed šedá ikona plus v kroužku a text „Přidat popis nabídky“.
   - Kliknutí na plochu nebo výzvu otevře editor/builder.
2. **Vyplněný stav** (obr. 2, `popis-vyplneny.png`)
   - Karta „Popis nabídky *“ s naformátovaným rich textem: úvodní odstavec („Společnost PODA a.s. hledá na pozici technik telekomunikačních zařízení nové kolegy. Pokud jste technicky zaměření a v tomto oboru se chcete stále zdokonalovat, pak neváhejte a přidejte se k nám do týmu. Rádi vás přivítáme co nejdříve.“).
   - Tři nadpisy „Co vás na pozici čeká“, „Co od vás požadujeme“, „Co vám můžeme nabídnout“, každý se seznamem odrážek (v mockupu se opakuje stejný seznam: Instalace optických kabelů, Zajištění pokládky strukturované kabeláže, Spojování optických vláken (páteřní sítě, přístupové GPON sítě), Stavba a servis mikrovinnych spojů, metalických sítí, Instalace a servis HW, Realizace přípojek – budete v kontaktu s klientem).
   - Dole pod obsahem je tlačítko „Upravit“ s ikonou tužky.
3. **Builder – nutno doplnit** – celoobrazovkové modální okno s builderem popisu v podkladech chybí (text to výslovně uvádí jako chybějící část dokumentace i mockupu).

## Uživatelský průběh (kroky)
1. Uživatel přijde na prázdnou sekci „Popis nabídky *“ → vidí přerušovanou plochu s výzvou „+ Přidat popis nabídky“.
2. Klikne na plochu nebo výzvu → otevře se editor/builder popisu (celoobrazovkové modální okno – obsah v podkladech chybí).
3. V editoru naformátuje text (formátování, nadpisy, seznamy, odkazy) a uloží → obsah se uloží a zobrazí jako rich text ve vyplněném stavu.
4. Ve vyplněném stavu klikne na „Upravit“ → znovu se otevře editor pro další úpravy.
5. Odejde/uloží nabídku → prázdný popis je nevalidní (povinná položka; nellze inzerovat koncept s nevyplněnými povinnými položkami).

## Formuláře, pole a tabulky
- **Popis nabídky \*** – povinné rich text pole.
- Prázdný stav: klikatelná plocha „+ Přidat popis nabídky“.
- Vyplněný stav: renderovaný rich text (odstavce, nadpisy, odrážky) + tlačítko „Upravit“.
- Editor/builder: podporuje formátování textu, nadpisy, seznamy, odkazy (konkrétní toolbar není zdokumentován).

## Pravidla a validace
- Popis nabídky je povinná položka.
- Prázdný stav zobrazuje výzvu „+ Přidat popis nabídky“; klik otevře editor.
- Vyplněný stav zobrazuje rich text a tlačítko „Upravit“.
- Editor podporuje formátování textu, nadpisy, seznamy a odkazy.
- Obsah popisu se ukládá a zobrazuje v nabídce.
- Validace prázdného popisu a chování při uložení je třeba dořešit (poznámka pro vývoj).

## Navigace a vazby
- Součást formuláře „Nová nabídka - stránka“.
- Související sekce: „Kde se práce vykonává“, „Nastavení a parametry práce“, „Mzda a benefity“, „Inzerent a kontakt“.
- Builder je celoobrazovkové modální okno nad formulářem (chybí v podkladech).

## Data a entity
- Nabídka – atribut popis nabídky (rich text HTML/strukturovaný obsah: odstavce, nadpisy, seznamy, odkazy).

## Obrázky (co na nich skutečně je)
1. **Popis nabídky – prázdný stav** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/popis-prazdny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/popis-prazdny.png – karta „Popis nabídky *“ s přerušovaným rámečkem, šedou ikonou plus a textem „Přidat popis nabídky“. Potvrzuje text.
2. **Popis nabídky – vyplněný stav** – `.../popis-vyplneny.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/popis-vyplneny.png – karta s úvodním odstavcem PODA a.s., třemi nadpisy se stejnými odrážkami a tlačítkem „Upravit“ s ikonou tužky. Potvrzuje text; potvrzuje i podezření na placeholder (identický seznam u všech tří nadpisů).

## Rozpory a otevřené otázky
- Chybí screenshot celoobrazovkového builderu/editoru – nelze popsat jeho pole, toolbar ani potvrzovací tlačítka.
- V ukázce se stejný seznam odrážek opakuje u všech tří nadpisů – je to placeholder, nebo ukázka reálného obsahu?
- Není popsána validace prázdného popisu (chybová hláška) ani chování při uložení/zrušení.
- Není ověřené zobrazení rich textu v náhledu a detailu nabídky (poznámka pro vývoj).

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Nová nabídka → sekce Popis nabídky (prázdný stav)`.
- `Klik na + Přidat popis nabídky → Builder popisu (fullscreen modal, chybí detail)`.
- `Naformátování a uložení → Vyplněný stav (rich text)`.
- `Klik Upravit → Builder popisu (re-editace)`.
- `Prázdný popis → validace → blokace dokončení/inzerce`.

## Tooling potřeba v Atrium
Rich text editor/builder (nadpisy, seznamy, odkazy, formátování) v fullscreen modalu, renderovaný rich text v kartě, prázdný stav s dashed drop-zónou, validace povinnosti a evidence obsahu pro náhled/detail nabídky.

