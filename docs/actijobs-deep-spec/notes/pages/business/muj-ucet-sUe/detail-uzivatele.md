# Detail uživatele

- **ID:** `business/muj-ucet-sUe/detail-uzivatele`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/detail-uzivatele
- **Důvěryhodnost:** střední — 10 screenshotů pokrývá všechny uvedené stavy (čeká na potvrzení, odkaz vypršel + odeslání znovu, aktivní, neaktivní, administrátor, členství neaktivní + Možnosti, členství pozastaveno) a je čitelných; text však vynechává tlačítka Deaktivovat/Aktivovat a modal Možnosti a obsahuje nekonzistentní mock data (jméno vs e-mail) a nejednotný důvod pozastavení členství.

## Shrnutí
Detail uživatelského účtu (podúčtu) zobrazuje údaje uživatele (e-mail, telefon, datum registrace), stav účtu, přehled práv (pět položek se zeleným checkem / červeným křížkem) a akce dostupné v daném stavu (Deaktivovat/Aktivovat, Odeslat znovu při vypršeném odkazu, Možnosti s úpravami a smazáním). Stav „členství neaktivní/pozastaveno“ blokuje úpravy a povoluje jen smazání uživatele.

## Aktéři a oprávnění
- Administrátor firemního účtu (breadcrumb „ActiJobs - Účet společnosti - Uživatelé - Detail uživatele“, chip „frantisek.novak“).
- Běžný uživatel detail jiného uživatele spravovat nemůže (viz „Přidávat nebo upravovat uživatelské účty může pouze administrátor“).
- V detailu se zobrazuje uživatel (podúčet) a stav členství firemního účtu.

## Obrazovky a stavy
1. **Čeká na potvrzení uživatele** (`business-042-clean.png`):
   - Karta „Martina Tahavá“ / „Uživatel“ + teal čtvercové tlačítko s ikonou editace vpravo nahoře.
   - Řádky s ikonami: Email „martina.tahava@dobrafirma.cz“; Telefon „+420 602 356 704“; Datum registrace „22.05.2022“; Stav = oranžový badge s výstražným trojúhelníkem „Čeká se na potvrzení emailu“ + tlačítko „Deaktivovat“ (červený rámeček/text, ikona napájení).
   - Sekce „Práva“ s teal edit tlačítkem: ✓ „Může utrácet ActiBony“; ✗ „Může prohlížet historii objednávek“; ✗ „Může spravovat inzerce všech uživatelů“; odsazené ✗ „Může spravovat odpovědi všech uživatelů“; odsazené ✗ „Může zobrazovat odpovědi všech uživatelů“.
   - Dole široké bílé tlačítko „… Možnosti“.
2. **Odkaz vypršel** (`business-043-clean.png`): stejný layout; Stav = červený badge „Odkaz vypršel“ (ikona !) + tlačítko „Odeslat znovu“ (teal outline, ikona řetězu) + tlačítko „Deaktivovat“ (červené). Práva stejná (1 ✓, 4 ✗). Dole „Možnosti“.
3. **Odeslat znovu – potvrzení** (`4LMimage.png`): modal „Nový registrační odkaz“ s teal křížkem: „Opravdu si přejete odeslat nový registrační odkaz na email uživatele ?“; „martina.tahava@dobrafirma.cz“; fialově „Platnost odkazu je 48 hodin“; tlačítka „Zrušit“ (bílé) a „Odeslat“ (teal).
4. **Odeslat znovu – hotovo** (`IBIimage.png`): modal „Nový registrační odkaz“; zelený check; „Nový registrační odkaz byl úspěšně odeslán na email uživatele“; „martina.tahava@dobrafirma.cz“; tlačítko „Ok“.
5. **Aktivní uživatel** (`business-044-clean.png`): Stav = zelený badge „Aktivní“ (ikona check) + tlačítko „Deaktivovat“ (červené); ostatní stejné.
6. **Neaktivní uživatel** (`detail-neaktivni-uzivatel.png`): Stav = šedý badge „Neaktivní“ (ikona zákazu) + tlačítko „Aktivovat“ (teal outline, ikona napájení); žádné „Deaktivovat“. Screenshot je vložený s rámečkem prohlížeče (adresa http://www.actijobs.cz) a modrým štítkem nahoře „Detail - Neaktivní uživatel“ (prezentační popisek, ne UI).
7. **Administrátor** (`business-045-clean.png`): karta „Vincent Šefík“ / „Administrátor“ + edit tlačítko; Email „františk.manazirek@dobrafirma.cz“; Telefon „+420 602 356 701“; Datum registrace „22.05.2022“; **žádný řádek Stav** a žádné tlačítko Deaktivovat; Práva bez edit tlačítka, všech 5 položek ✓; žádné tlačítko Možnosti.
8. **Členství je neaktivní** (`business-046-clean.png`): v hlavičce vpravo (vedle chipu uživatele) červený štítek s výstražným trojúhelníkem „Členství je neaktivní“ a ikonou košíku; Stav = šedý badge „Neaktivní členství“; edit tlačítka uživatele i Práv jsou vybledlá (disabled); „Možnosti“ aktivní. Práva stejná (1 ✓, 4 ✗).
9. **Možnosti – členství neaktivní** (`EoCimage.png`): modal „Možnosti“ s teal křížkem; položky: „Upravit základní údaje“ (šedě) + oranžově „Možné pouze s aktivním členstvím“; „Upravit práva“ (šedě) + „Možné pouze s aktivním členstvím“; „Deaktivovat uživatele“ (šedě) + „Možné pouze s aktivním členstvím“; „Smazat uživatele“ (černě, ikona koše, aktivní).
10. **Členství je pozastaveno** (`business-047-clean.png`): v hlavičce oranžový štítek s výstražným trojúhelníkem „Členství je pozastaveno“ + info ikona; Stav = šedý badge „Pozastavené členství“; edit tlačítka vybledlá; „Možnosti“ aktivní; Práva stejná.

## Uživatelský průběh (kroky)
1. Admin na výpisu uživatelů klikne řádek → Detail uživatele podle stavu (aktivní / čeká na potvrzení / odkaz vypršel / neaktivní / administrátor / členství neaktivní / členství pozastaveno).
2. **Čeká na potvrzení:** admin může kliknout edit údajů/práv, „Deaktivovat“ nebo „Možnosti“; čeká na registraci uživatele.
3. **Odkaz vypršel:** admin klikne „Odeslat znovu“ → modal „Nový registrační odkaz“ s e-mailem a platností 48 h → „Odeslat“ → modal „Nový registrační odkaz byl úspěšně odeslán na email uživatele“ → „Ok“; nebo „Zrušit“ → zavřeno. Dále „Deaktivovat“ / „Možnosti“.
4. **Aktivní:** admin může „Deaktivovat“ (přechod do Neaktivní), editovat údaje/práva, „Možnosti“.
5. **Neaktivní:** admin může „Aktivovat“ (přechod do Aktivní), editovat údaje/práva, „Možnosti“.
6. **Členství neaktivní / pozastaveno:** edit tlačítka jsou vybledlá (nelze upravovat údaje ani práva); admin klikne „Možnosti“ → položky „Upravit základní údaje“, „Upravit práva“, „Deaktivovat uživatele“ jsou šedě s textem „Možné pouze s aktivním členstvím“; jediná aktivní akce je „Smazat uživatele“.
7. **Administrátor:** zobrazení bez řádku Stav a bez akcí (jen přehled a práva).
8. Potvrzení smazání uživatele a průběh úprav (editace údajů/práv) nejsou na stránce vyfoceny (odkazy na samostatné stránky „Možnosti uživatele“ a „Editace údajů uživatele“).

## Formuláře, pole a tabulky
- Karta uživatele: Jméno Příjmení (titulek), role/podtitul („Uživatel“ / „Administrátor“), edit tlačítko; pole Email, Telefon, Datum registrace, Stav (badge + případná akční tlačítka Deaktivovat / Aktivovat / Odeslat znovu).
- Sekce Práva (5 řádků s ✓/✗ a hierarchickým odsazením): „Může utrácet ActiBony“, „Může prohlížet historii objednávek“, „Může spravovat inzerce všech uživatelů“, „Může spravovat odpovědi všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“.
- Tlačítko „Možnosti“ (otevírá modal „Možnosti“ se 4 položkami).
- Modaly: „Nový registrační odkaz“ (potvrzení: Zrušit/Odeslat; úspěch: Ok); „Možnosti“ (Upravit základní údaje, Upravit práva, Deaktivovat uživatele, Smazat uživatele).

## Pravidla a validace
- Registrační odkaz má platnost 48 hodin; po vypršení lze odeslat nový (stav „Odkaz vypršel“).
- Stavový automat uživatele: čeká na potvrzení emailu → aktivní (po registraci) ↔ neaktivní (Deaktivovat / Aktivovat); odkaz vypršel (mezistav před novým odesláním).
- Administrátor je role účtu; jeho detail nemá řádek Stav ani akce.
- Při členství neaktivním nebo pozastaveném: úpravy údajů/práv a deaktivace jsou nedostupné („Možné pouze s aktivním členstvím“); jediná akce je „Smazat uživatele“.
- Práva jsou hierarchická: „Může spravovat odpovědi všech uživatelů“ je odsazené pod „Může spravovat inzerce všech uživatelů“, „Může zobrazovat odpovědi všech uživatelů“ ještě více odsazené.
- Hlavička při neaktivním/pozastaveném členství zobrazuje výstražný štítek (červený „Členství je neaktivní“ s košíkem / oranžový „Členství je pozastaveno“ s info ikonou).

## Navigace a vazby
- Vstup: Uživatelské účty / Výpis uživatelů (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/vypis-hBL`).
- Související stránky: **Možnosti uživatele** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/moznosti-RVw`), **Editace údajů uživatele** (`https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/editace-udaju-uzivatele`).
- Patička: Pro firmy (aktivní), Přihlášení, Registrace, Podmínky užívání, Vložit nabídku, Obchodní podmínky, Provozovatel, Kontakt; Facebook „Staň se naším fandou“.
- Modaly v rámci stránky: „Nový registrační odkaz“, „Možnosti“.

## Data a entity
- Uživatel (podúčet): jméno, příjmení, role (Uživatel/Administrátor), e-mail, telefon, datum registrace, stav (Čeká se na potvrzení emailu / Odkaz vypršel / Aktivní / Neaktivní / Neaktivní členství / Pozastavené členství), práva (5 booleanů).
- Registrační odkaz (platnost 48 h, e-mail).
- Stav členství firemního účtu: aktivní / neaktivní / pozastavené.

## Obrázky (co na nich skutečně je)
1. **Detail – čeká na potvrzení** — local `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/business-042-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-042-clean.png — Martina Tahavá / Uživatel; Email, Telefon, Datum registrace 22.05.2022; Stav oranžový „Čeká se na potvrzení emailu“ + „Deaktivovat“; Práva (1 ✓, 4 ✗); „Možnosti“. **Potvrzuje** text (údaje a čekající registrace); text nezmňuje tlačítko Deaktivovat.
2. **Detail – odkaz vypršel** — local `.../business-043-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-043-clean.png — Stav červený „Odkaz vypršel“ + „Odeslat znovu“ + „Deaktivovat“; jinak stejné. **Potvrzuje** text.
3. **Odeslat znovu** — local `.../scaled-1680-/4LMimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/4LMimage.png — modal „Nový registrační odkaz“ s e-mailem, „Platnost odkazu je 48 hodin“, Zrušit / Odeslat. **Potvrzuje** text (potvrzení odeslání nového odkazu).
4. **Odeslat – potvrzení** — local `.../scaled-1680-/IBIimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/IBIimage.png — modal „Nový registrační odkaz“, zelený check, „Nový registrační odkaz byl úspěšně odeslán na email uživatele“, e-mail, „Ok“. **Potvrzuje** text (hlášení, že nový odkaz byl odeslán).
5. **Detail – aktivní** — local `.../business-044-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-044-clean.png — Stav zelený „Aktivní“ + „Deaktivovat“; Práva; „Možnosti“. **Potvrzuje** text.
6. **Detail – neaktivní** — local `.../scaled-1680-/detail-neaktivni-uzivatel.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/detail-neaktivni-uzivatel.png — Stav šedý „Neaktivní“ + „Aktivovat“; screenshot s rámečkem prohlížeče a modrým popiskem „Detail - Neaktivní uživatel“. **Potvrzuje** text.
7. **Detail – administrátor** — local `.../business-045-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-045-clean.png — „Vincent Šefík / Administrátor“; e-mail františk.manazirek@dobrafirma.cz (nekonzistentní se jménem), telefon, datum registrace; bez řádku Stav; všech 5 práv ✓; bez Možnosti. **Potvrzuje** text (role administrátora), ale chybí Stav a mock e-mail nepatří ke jménu.
8. **Detail – členství neaktivní** — local `.../business-046-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-046-clean.png — štítek v hlavičce „Členství je neaktivní“ (červený, ikona košíku); Stav šedý „Neaktivní členství“; edit tlačítka vybledlá; Možnosti. **Potvrzuje** text (členství není aktivní).
9. **Detail – členství neaktivní, možnosti** — local `.../scaled-1680-/EoCimage.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/EoCimage.png — modal „Možnosti“: Upravit základní údaje / Upravit práva / Deaktivovat uživatele (šedě + „Možné pouze s aktivním členstvím“), Smazat uživatele (aktivní). **Potvrzuje** text (lze pouze smazat) a doplňuje přesné položky a text.
10. **Detail – členství pozastaveno** — local `.../business-047-clean.png` — URL https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/business-047-clean.png — štítek v hlavičce „Členství je pozastaveno“ (oranžový, info ikona); Stav šedý „Pozastavené členství“; edit tlačítka vybledlá; Možnosti. **Potvrzuje** text (stav pozastaveného členství, lze pouze smazat).

## Rozpory a otevřené otázky
- **Důvod pozastavení členství:** text uvádí „např. z důvodu neuhrazené platby“, jiné stránky (Proces nákupu ActiBonů, Nový uživatel - Nelze přidat) uvádějí „z důvodů ověření identity vaší firmy“.
- **Mock data:** administrátor „Vincent Šefík“ má e-mail „františk.manazirek@dobrafirma.cz“; předtím v seznamu uživatelů byl Vincent Šefík s vincent.sefik@dobrafirma.cz a František Manažírek s františk.manazirek@dobrafirma.cz.
- **Text neuvádí** tlačítka „Deaktivovat“/„Aktivovat“, modal „Možnosti“ s konkrétními položkami, štítky členství v hlavičce ani to, že admin detail nemá řádek Stav.
- **Text u „Odkaz vypršel“** opakuje „Výsledek“ dvakrát (potvrzení odeslání nového odkazu + hlášení, že nový odkaz byl odeslán) — ve skutečnosti jde o dva kroky (potvrzovací modal → success modal).
- Chybí screenshot pro potvrzení smazání uživatele, úpravu údajů a úpravu práv (jsou na samostatných stránkách).
- Stav „Čeká se na potvrzení emailu“ na seznamu vs „Čeká na potvrzení uživatele“ v nadpisu stránky.

## Poznámka pro kroková vizualizace
- `Výpis uživatelů → klik řádek → Detail uživatele`.
- `Detail (Čeká se na potvrzení emailu) → Deaktivovat → Neaktivní`.
- `Detail (Odkaz vypršel) → Odeslat znovu → Modal „Nový registrační odkaz“ → Odeslat → Modal „Nový registrační odkaz byl úspěšně odeslán…“ → Ok`.
- `Detail (Aktivní) → Deaktivovat → Detail (Neaktivní)`; `Detail (Neaktivní) → Aktivovat → Detail (Aktivní)`.
- `Detail (Aktivní) → edit údajů / edit práv / Možnosti`.
- `Detail (Členství neaktivní) → štítek „Členství je neaktivní“ + Stav „Neaktivní členství“ → Možnosti → jen „Smazat uživatele“ aktivní (ostatní „Možné pouze s aktivním členstvím“)`.
- `Detail (Členství pozastaveno) → štítek „Členství je pozastaveno“ + Stav „Pozastavené členství“ → Možnosti → jen „Smazat uživatele“`.
- `Detail (Administrátor) → role Administrátor, bez Stav, všech 5 práv ✓`.

## Tooling potřeba v Atrium
- Detail entity uživatele se stavovým automatem (čeká na potvrzení / odkaz vypršel / aktivní / neaktivní), právy s ✓/✗ a stavem členství účtu (blokace úprav).
- Modaly „Nový registrační odkaz“ (potvrzení + úspěch) a „Možnosti“ s disabled položkami a vysvětlujícím textem.
- Hlavičkové výstražné štítky stavu členství a render podle role uživatele (admin vs běžný).
