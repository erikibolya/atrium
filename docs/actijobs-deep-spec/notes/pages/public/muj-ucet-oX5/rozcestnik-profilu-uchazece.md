# Rozcestník profilu uchazeče

- **ID:** `public/muj-ucet-oX5/rozcestnik-profilu-uchazece`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-oX5/page/rozcestnik-profilu-uchazece
- **Důvěryhodnost:** nízká–střední (text je výrazně nekonzistentní se screenshoty: popisuje dlaždice a stavy, které na obrázcích nejsou, a naopak； screenshoty ukazují dvě různé obrazovky – dashboard „Můj účet“ a „Pracovní profil“)

## Shrnutí
Stránka má popisovat přehled účtu uchazeče a stav jeho profilu. Screenshoty ale ve skutečnosti dokumentují (a) dashboard **Můj účet** s dlaždicemi rychlého přístupu a (b) obrazovku **Pracovní profil** ve třech variantách varovného pruhu při neúplném profilu. Slouží jako rozcestí k částem účtu a k dokončení pracovního profilu, aby ho bylo možné vystavit zaměstnavatelům.

## Aktéři a oprávnění
- Přihlášený uchazeč (hlavička `frantisek.novak` / uživatelský chip + hamburger). Vidí dashboard účtu i stav svého pracovního profilu, může odeslat zaměstnavatelům profil k zobrazení („Hledám práci - Nástup ihned“) a upravovat profil.
- Nepřihlášený přístup nemá; firma/admin se zde neobjevují.
- Zaměstnavatelé jsou jen příjemci vystaveného profilu („Zobrazit zaměstnavatelům můj pracovní profil a povolit jim oslovení s nabídkou práce“), personální agentury a vybrané firmy mají být vyloučeny.

## Obrazovky a stavy
### Stav A – Dashboard účtu „Můj účet“ (obr. 1)
- **Dokazuje obrázek 1.**
- Hlavička: logo ActiJobs vlevo, vpravo chip s uživatelem `frantisek.navak` a hamburger menu.
- Breadcrumb: `ActiJobs · Můj účet`.
- Bílá karta se svislým seznamem dlaždic; každá dlaždice má vlevo světlou čtvercovou ikonu, tučný zelený nadpis, pod ním šedý popis, vpravo stav/počet a chevron `>`:
  1. **Historie odpovědí** — „Vaše odpovědi na nabídky práce“ — `>` (bez počtu).
  2. **Poslední hledání** — „Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč“ — vpravo `125 nabídek >`.
  3. **Naposledy shlédnuté nabídky** — „Nabídky které jste v nedávné době zobrazili“ — `25 nabídek >`.
  4. **ActiAgent** — „Máte 3 uložené agenty“ — vpravo růžový/magenta badge `5 nových nabídek` (bez chevronu).
  5. **Uložené nabídky** — „To nejlepší z vašeho výběru“ — `25 nabídek >`.
  6. **Pracovní profil** — nadpis oranžově, popis zobrazen jako otazníky `?????? ?????? ??? ? ??????????` (rozbité kódování/mockup placeholder), oranžový chevron `>`.
  7. **Kontaktní údaje** — „Jméno, Příjmení, Email, Telefon“ — `>`.
  8. **Nastavení Účtu** — „Změna hesla, Změna emailu, Souhlasy, Zrušení účtu“ — `>`.
- Pod dlaždicemi vycentrované bílé outlined tlačítko s ikonou napájení **Odhlásit se**.
- Pod kartou odkaz s modrou ikonou Facebooku „Staň se naším fanouškem“.
- Patička: `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`; `Copyright © 2015 ActiUnit s.r.o.` + logo ActiUnit.

### Stav B – Pracovní profil, neúplný (červený varovný pruh) (obr. 2)
- **Dokazuje obrázek 2.**
- Breadcrumb: `ActiJobs · Můj účet · Pracovní profil`.
- Horní karta: `Hledám práci - Nástup ihned` se zelenou fajfkou `✔`; pod tím dva šedé řádky: „Zobrazit zaměstnavatelům můj pracovní profil a povolit jim oslovení s nabídkou práce“ a „Nezobrazovat personálním agenturám a vybraným firmám“; vpravo odkaz `Upravit >`.
- Červený (světle růžový) varovný pruh s červenou ikonou vykřičníku v kruhu: tučně **Pracovní profil není možné vystavit zaměstnavatelům**, pod tím „Pro vystavení pracovního profilu je nutné vyplnit profil a požadovanou práci“.
- Bílá karta s 2 řádky:
  - **Úprava profilu** (ikona tužky) — „O mně, vzdělání, praxe, znalost jazyků atp.“ — `>`.
  - **Požadovaná práce** s červeným vykřičníkem — „Zde si vytvoříte ........“ — `>`.
- Dole v kartě dvě vycentrovaná bílá outlined tlačítka: **Životopis** (ikona dokumentu) a **Náhled profilu** (ikona oka).
- Stejný Facebook odkaz „Staň se naším fanouškem“ a patička jako Stav A.

### Stav C – Pracovní profil, oranžový varovný pruh (obr. 3)
- **Dokazuje obrázek 3.**
- Stejná struktura jako Stav B, ale varovný pruh je oranžový (světle oranžový) a má vpravo nahoře zavírací křížek `×`; text: „Pracovní profil není možné vystavit zaměstnavatelům“ / „Pro vystavení pracovního profilu je nutné vytvořit profil a vyplnit požadovanou práci“.
- První řádek karty je místo „Úprava profilu“ pojmenován **Tvorba profilu** (stejný popis „O mně, vzdělání, praxe, znalost jazyků atp.“).
- Druhý řádek **Požadovaná práce** — „Zde si vytvoříte nový email“ (zjevně chybný/placeholder text v mockupu).
- Tlačítka **Životopis**, **Náhled profilu**; stejná patička.

### Stav D – Pracovní profil bez varovného pruhu (obr. 4)
- **Dokazuje obrázek 4.**
- Horní karta „Hledám práci - Nástup ihned ✔“ + `Upravit >` zůstává.
- Varovný pruh není zobrazen.
- Karta obsahuje **Úprava profilu** a **Požadovaná práce** („Zde si vytvoříte nový email“), tlačítka **Životopis** a **Náhled profilu**.
- Stejná patička a Facebook odkaz.

## Uživatelský průběh (kroky)
1. Přihlášený uchazeč otevře **Můj účet** → systém zobrazí dashboard s dlaždicemi (Historie odpovědí, Poslední hledání, Naposledy shlédnuté nabídky, ActiAgent, Uložené nabídky, Pracovní profil, Kontaktní údaje, Nastavení Účtu) a tlačítkem Odhlásit se (obr. 1).
2. Klik na dlaždici (např. `Pracovní profil`) → přechod na příslušnou sekci účtu.
3. Na **Pracovní profil** systém vyhodnotí stav profilu:
   - neúplný profil → zobrazí varovný pruh „Pracovní profil není možné vystavit zaměstnavatelům“ s výzvou vyplnit/dokončit profil a požadovanou práci (obr. 2 červený, obr. 3 oranžový se zavíracím `×`); řádek je „Tvorba profilu“ (dosud nevytvořeno) nebo „Úprava profilu“ (rozpracováno) a „Požadovaná práce“ s vykřičníkem.
   - vyřešený/varování skryté → pruh zmizí (obr. 4), zůstane „Úprava profilu“ + „Požadovaná práce“.
4. Uchazeč klikne na `Upravit` u hlavičky „Hledám práci - Nástup ihned“ → může nastavit, zda chce zobrazit profil zaměstnavatelům a povolit oslovení nabídkou práce / nezobrazovat personálním agenturám a vybraným firmám (modal/stránka není na stránce popsána).
5. Uchazeč klikne na `Úprava profilu`/`Tvorba profilu` → přechod do editace profilu (O mně, vzdělání, praxe, znalost jazyků atp.).
6. Uchazeč klikne na `Požadovaná práce` → přechod k vytvoření/úpravě požadované práce.
7. Uchazeč klikne na `Životopis` → přechod k životopisu; `Náhled profilu` → náhled veřejného profilu.
8. Klik na `Odhlásit se` na dashboardu → odhlášení uživatele (návrat na veřejnou část).
9. Zavření varovného pruhu křížkem `×` (oranžová varianta, obr. 3) → pruh se skryje (obr. 4).

## Formuláře, pole a tabulky
- Žádný klasický formulář; jde o navigační dlaždice a nastavení profilu.
- Dashboard dlaždice: ikona, název, popis, případně počítadlo (`125 nabídek`, `25 nabídek`, badge `5 nových nabídek`) a chevron.
- Pracovní profil – horní karta: přepínač/věta „Hledám práci - Nástup ihned ✔“ + dvě informační věty o viditelnosti + odkaz `Upravit`.
- Varovný banner (2 barevné varianty: červená s ikonou `!`, oranžová s ikonou `!` a `×`).
- Akční odkazy/tlačítka: `Úprava profilu` / `Tvorba profilu`, `Požadovaná práce`, `Životopis`, `Náhled profilu`, `Odhlásit se`.

## Pravidla a validace
- Pracovní profil nelze vystavit zaměstnavatelům, dokud není vyplněn profil a požadovaná práce (podmínka zobrazená ve varovném pruhu).
- Profil může být nastaven tak, aby se zobrazoval zaměstnavatelům a povolil oslovení nabídkou práce, a zároveň „Nezobrazovat personálním agenturám a vybraným firmám“ (dvě věty v horní kartě).
- Červený pruh = nový/nevyplněný stav („nutné vyplnit profil a požadovanou práci“, řádek „Tvorba profilu“); oranžový pruh = varianta s možností zavřít `×` („nutné vytvořit profil a vyplnit požadovanou práci“); bez pruhu = varování není zobrazeno.
- Dashboard zobrazuje počty: Poslední hledání 125 nabídek, Naposledy shlédnuté 25 nabídek, Uložené nabídky 25 nabídek, ActiAgent „Máte 3 uložené agenty“ + badge 5 nových nabídek.
- (Dle textu, ale bez obrazového důkazu) profil určuje relevanci nabídek; nedokončený profil snižuje přesnost doporučení.

## Navigace a vazby
- Breadcrumb `Můj účet` (dashboard) a `Můj účet · Pracovní profil`.
- Z dashboardu na: Historie odpovědí, Poslední hledání (výpis 125 nabídek), Naposledy shlédnuté nabídky (25), ActiAgent (3 agenti, 5 nových nabídek), Uložené nabídky (25), Pracovní profil, Kontaktní údaje, Nastavení Účtu (Změna hesla, Změna emailu, Souhlasy, Zrušení účtu), Odhlásit se, Facebook „Staň se naším fanouškem“.
- Z Pracovního profilu na: editaci profilu (O mně, vzdělání, praxe, znalost jazyků), Požadovanou práci, Životopis, Náhled profilu, `Upravit` nastavení viditelnosti.
- Související stránky dle dossieru: **Profil uchazeče** (`public/muj-ucet-oX5/profil-uchazece`), **Rozcestník účtu** (`public/muj-ucet-oX5/rozcestnik`).
- Patička: `Podmínky užívání`, `Vložit nabídku`, `Obchodní podmínky`, `Provozovatel`, `Kontakt`.

## Data a entity
- **Uchazeč / účet**: přihlášený uživatel, dlaždice účtu, odhlášení.
- **Pracovní profil**: stav vyplnění (neúplný/úplný), viditelnost zaměstnavatelům, vyloučení personálních agentur a vybraných firem, řádky Úprava/Tvorba profilu, Požadovaná práce, Životopis, Náhled profilu.
- **Hledání / nabídky**: poslední hledání (Asistentka, Sekretářka Jihlava, Plný úvazek, Od 35 000 Kč; 125 nabídek), naposledy shlédnuté (25), uložené nabídky (25), ActiAgent (3 uložení agenti, 5 nových nabídek), historie odpovědí.
- **Kontaktní údaje** a **Nastavení účtu** (heslo, e-mail, souhlasy, zrušení účtu).

## Obrázky (co na nich skutečně je)
- **Obrázek 1 — alt „Můj účet – dashboard“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/491221ada343072884ac7a8d-crop.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/491221ada343072884ac7a8d-crop.png
  - Zobrazuje: dashboard `ActiJobs · Můj účet` s 8 dlaždicemi (Historie odpovědí; Poslední hledání … 125 nabídek; Naposledy shlédnuté nabídky … 25 nabídek; ActiAgent „Máte 3 uložené agenty“ s magenta badge „5 nových nabídek“; Uložené nabídky … 25 nabídek; Pracovní profil oranžově s popisem `??????`; Kontaktní údaje; Nastavení Účtu), tlačítko `Odhlásit se`, odkaz „Staň se naším fanouškem“ s FB ikonou, patička Podmínky užívání / Vložit nabídku / Obchodní podmínky / Provozovatel / Kontakt + Copyright © 2015 ActiUnit s.r.o. + logo ActiUnit.
  - **Rozchází se s textem:** text tvrdí, že dlaždice obsahují „seznam dovedností, blok Přizpůsobte si priority a tlačítko Dokončit profil“ (to na dashboardu není); text připisuje „5 nových nabídek“ dlaždici Uložené nabídky, ale na screenshotu je badge `5 nových nabídek` u ActiAgent a Uložené nabídky mají `25 nabídek`; text uvádí dlaždici „Uložené nabídky (5 nových nabídek)“ a „Kontaktní údaje a odhlášení“ – reálně je tam 8 dlaždic včetně Nastavení Účtu. Text také nazývá dlaždici „Pracovní profil“ bez oranžového zvýraznění a bez `??????`.
- **Obrázek 2 — alt „Profil uchazeče – neúplný“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/page1072-profile-01-clean.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/page1072-profile-01-clean.png
  - Zobrazuje: `ActiJobs · Můj účet · Pracovní profil`; kartu „Hledám práci - Nástup ihned ✔“ s dvěma řádky o zobrazování zaměstnavatelům / nezobrazování personálním agenturám + `Upravit >`; červený pruh „Pracovní profil není možné vystavit zaměstnavatelům / Pro vystavení pracovního profilu je nutné vyplnit profil a požadovanou práci“; řádky `Úprava profilu` („O mně, vzdělání, praxe, znalost jazyků atp.“) a `Požadovaná práce` s červeným `!` („Zde si vytvoříte ........“); tlačítka `Životopis`, `Náhled profilu`; patička jako obr. 1.
  - **Rozchází se s textem:** text popisuje „seznam dovedností, blok Přizpůsobte si priority a tlačítko Dokončit profil“ a „červený pruh Vytvořte si profil“ – nic z toho na obrázku není; pruh má text „Pracovní profil není možné vystavit zaměstnavatelům“, tlačítka jsou Životopis/Náhled profilu.
- **Obrázek 3 — alt „Profil uchazeče – varianta“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/page1072-profile-02-clean.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/page1072-profile-02-clean.png
  - Zobrazuje: stejnou obrazovku Pracovní profil s oranžovým varovným pruhem se zavíracím `×` (text „…nutné vytvořit profil a vyplnit požadovanou práci“), řádkem `Tvorba profilu` místo `Úprava profilu` a `Požadovaná práce` s popisem „Zde si vytvoříte nový email“ (bez červeného `!`); tlačítka Životopis/Náhled profilu.
  - **Rozchází se s textem:** text říká „stejný stav s oranžovým pruhem – varování před dokončením“, ale screenshot navíc mění label na „Tvorba profilu“, přidává zavírací `×` a má placeholder „Zde si vytvoříte nový email“.
- **Obrázek 4 — alt „Profil uchazeče – bez varování“** — local: `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/page1072-profile-03-clean.png` — URL: https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/page1072-profile-03-clean.png
  - Zobrazuje: stejnou obrazovku Pracovní profil bez varovného pruhu; karta „Hledám práci - Nástup ihned ✔“ + `Upravit >`, řádky `Úprava profilu` a `Požadovaná práce` („Zde si vytvoříte nový email“), tlačítka `Životopis`, `Náhled profilu`.
  - Potvrzuje text v tom, že „varovný pruh už není zobrazený“. **Rozchází se** v tom, že text tento stav popisuje jako dokončený/úplný profil, ale screenshot stále ukazuje placeholder „Zde si vytvoříte nový email“ a chybí jakýkoli indikátor dokončení.

## Rozpory a otevřené otázky
- **Název stránky „Rozcestník profilu uchazeče“ vs. screenshoty:** obr. 1 je dashboard „Můj účet“, obr. 2–4 jsou „Pracovní profil“ – žádná obrazovka s názvem „Profil uchazeče“ ani „Rozcestník profilu uchazeče“.
- **Text vs. obrázky:** text zmiňuje „seznam dovedností, blok Přizpůsobte si priority a tlačítko Dokončit profil“ a pruh „Vytvořte si profil“ – na žádném screenshotu nejsou.
- **Počty v dashboardu:** text říká, že Uložené nabídky mají „5 nových nabídek“; screenshot má 5 nových nabídek u ActiAgenta a Uložené nabídky 25 nabídek; text vynechává dlaždici Nastavení Účtu a nezmiňuje oranžový Pracovní profil s `??????`.
- **Význam barev pruhů:** text jen říká červený = neúplný, oranžový = varování před dokončením, bez pruhu = bez varování. Není jasné, zda jde o 3 různé stavy téhož uživatele v čase, nebo varianty designu (mockupy). Obr. 3 a 4 mají „Zde si vytvoříte nový email“ (zřejmě copy-paste chyba, správně asi „nový profil“/„novou požadovanou práci“).
- **Jak se má profil „dokončit“** (které sekce, validace, míra dokončení) není na této stránce popsáno; odkaz na `Profil uchazeče` je jen v Související.
- Chybí popis chování tlačítek `Životopis`, `Náhled profilu`, `Upravit` a `Odhlásit se` (kam přesně vedou).
- Není popsáno, co zobrazí dlaždice ActiAgent (5 nových nabídek) a zda je badge počítadlo nepřečtených/nových položek.

## Poznámka pro krokovou vizualizaci
- Uzly: `Přihlášení uchazeče` → `Můj účet (dashboard)`; z něj hrany na: `Historie odpovědí`, `Poslední hledání (125)`, `Naposledy shlédnuté nabídky (25)`, `ActiAgent (3 agenti, 5 nových)`, `Uložené nabídky (25)`, `Pracovní profil`, `Kontaktní údaje`, `Nastavení Účtu`, `Odhlásit se`.
- Větev Pracovní profil: `Pracovní profil – neúplný (červený pruh, Tvorba/Úprava profilu + Požadovaná práce !)` → `Pracovní profil – oranžový pruh (lze zavřít ×)` → `Pracovní profil – bez varování (Úprava profilu + Požadovaná práce)`.
- Z Pracovního profilu hrany: `Upravit (viditelnost: zobrazit zaměstnavatelům / nezobrazovat personálním agenturám)`, `Úprava/Tvorba profilu (O mně, vzdělání, praxe, znalost jazyků)`, `Požadovaná práce`, `Životopis`, `Náhled profilu`.
- Poznámka k obr. 1: dashboard → dlaždice Pracovní profil je oranžová (pravděpodobně upozornění na nedokončený profil – domněnka, není potvrzeno).

## Tooling potřeba v Atrium
- Evidence dvou entit/obrazovek na jedné stránce (dashboard Můj účet + Pracovní profil) s jasným mapováním, která obrazovka patří ke kterému kroku.
- Model stavů „neúplný profil“ (červený/oranžový banner, dismiss `×`) → „bez varování“ jako stavového automatu s vazbou na vyplnění profilu a požadované práce.
- Karty dlaždic s ikonou, titulkem, popisem, počítadlem/badge a chevronem; podpora badge (5 nových) a zvýraznění (oranžový label).
- Flagování rozporů mezi textem a screenshotem (text o dovednostech/prioritách/Dokončit profil vs. realita) pro pozdější rozhodnutí.
