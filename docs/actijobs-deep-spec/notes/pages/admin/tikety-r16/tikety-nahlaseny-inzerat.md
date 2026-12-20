# Tikety – Nahlášený inzerát

- **ID:** `admin/tikety-r16/tikety-nahlaseny-inzerat`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-nahlaseny-inzerat
- **Důvěryhodnost:** vysoká – 14 screenshotů pokrývá detail, nápovědu, Zpracovat, důvod, potvrzení, výsledky i všechny stavové varianty; text odpovídá. Rozpory: potvrzovací modaly zamítnutí mají tlačítko „Schválit“ a screenshot „Důvod smazání nabídky“ je veden jako modal souhrnu zamítnutí; text zmiňuje variantu smazání.

## Shrnutí
Tiket Nahlášený inzerát vzniká na Public – Detail nabídky, když někdo nahlásí nevhodný inzerát. Admin posoudí závažnost; pokud je závažný, nabídku zablokuje, případně smaže. Tím vzniká událost v Business – Můj účet → Události, kde firma vidí výsledek.

## Aktéři a oprávnění
- **Nahlašovatel (uchazeč/veřejnost)** – na Public – Detail nabídky odešle nahlášení (důvod + text); v tiketu je vidět jeho e-mail.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, vyplní důvod, schválí (blokace/smazání) nebo zamítne (nabídka zůstane zveřejněná), případně předá k řešení.
- **Inzerent (firma)** – dostává informační e-mail o výsledku; výsledek vidí v Business – Můj účet → Události.

## Obrazovky a stavy
### Detail tiketu (obr. 1, 10)
- Karta/modal „Nahlášený inzerát“ (escape X vpravo nahoře). Popis „Nahlášený inzerát z detailu nabídky“.
- Řádky: Číslo události `#0000006`; Stav badge (Přifazený modrý / V řešení fialový / Schváleno zelený + Vyřízeno šedý / Zamítnuto červený + Vyřízeno šedý); Vytvořeno `01.02.2025 - 11:32`; Převzal (Přifazený) nebo Řeší (V řešení) nebo Vyřízeno + Vyřídil (Vyřízený).
- Odkazy: **Inzerce** „Kuchař do hotelu Orea“; **Historie nahlášení** „60 nahlášení / 2 tikety“.
- Sekce „Další informace a nástroje“ → „Nahlášení:“ karty (štítek důvodu „Nevhodný obsah“ růžový, datum 12.02.2023 vpravo, e-mail frantisek.omacka@seznam.cz, text „Dobrý den, vulgární slova v textu nabídky“), dole odkaz „Všechny nahlášení (2)“.
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení jen **Zavřít**.

### Nápověda (obr. 2)
- Modal „Nahlášený inzerát / Nápověda“: nadpis **Řešení:** „Podívej se na nahlášení. Projdi nabídku a vyhodnoť jestli je třeba nabídku zablokovat.“
- Box „Příklady nahlášení“ (s ikonou): a) Nevhodný obsah (Vulgární slova, rasistické výrazy, nesnášenlivost, politika, nepravdivé informace); b) Nevhodná nabídka práce (multi-level marketing); c) Podvodné jednání; d) Jiný důvod.
- **Rozhodnutí:** 1. Pokud je nabídka v pořádku, tiket můžeš zamítnout. 2. Pokud nabídka není v pořádku, napiš důvod a zablokuj ji (schválení tiketu).
- Dole **Zpět**.

### Zpracování tiketu – Zpracovat (obr. 3)
- Modal „Nahlášený inzerát / Zpracovat“ s akcemi: **Schválit** (podtitul „Zablokovat nabídku“), **Zamítnout** (bez podtitulu), **Předat k řešení** (podtitul „Vyřešit později“), dole **Zpět**.
- Po předání k řešení (stav V řešení) se při dalším otevření Zpracovat zobrazí už jen Schválit a Zamítnout.

### Schválení – Důvod zablokování (obr. 4)
- Modal „Nahlášený inzerát / Důvod“: textarea **Důvod zablokování nabídky** (placeholder „Napiš důvod zablokování nabídky“); checkbox **Bez možnosti odblokování (smazat)**; dole Zpět / Pokračovat.

### Potvrzení schválení (obr. 5)
- Modal „Nahlášený inzerát / Souhrn“: „Opravdu si přejete schválit tento tiket?“ `#0000006`, růžový text „Nabídka bude zablokována a inzerentovi bude odeslán informační email“, dole „Důvod zablokování nabídky:“ + hodnota („Vulgární slova v textu nabídky“); tlačítka Zpět / **Schválit**.

### Výsledek – schváleno (obr. 6)
- Modal: zelený kruh s checkem, „Tento tiket byl úspěšně schválen“, `#0000006`, tlačítko **Ok**.

### Zamítnutí – potvrzení (obr. 7)
- Modal „Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`, růžový text „Nabídka bude nadále zveřejněna“; tlačítka Zpět / **Zamítnout**.

### Varianta smazání nabídky (obr. 8, „Důvod smazání nabídky“)
- Modal „Nahlášený inzerát / Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`, růžový text „Nabídka bude **smazána** a inzerentovi bude odeslán informační email“; dole „Důvod smazání nabídky“ + hodnota „Opakovaně nebyly odstraněny vulgární slova v textu“; tlačítka Zpět / **Schválit**.

### Výsledek – zamítnuto (obr. 9)
- Modal: zelený check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, tlačítko **Ok**.

### Stavové varianty (obr. 10–14)
- **Přifazený (obr. 10)**: badge Přifazený; Převzal Lukáš Mára; patička i + Zpracovat. (Totožné s obr. 1.)
- **V řešení (obr. 11)**: badge V řešení (fialový); řádek **Řeší** Lukáš Mára; patička i + Zpracovat.
- **Vyřízený – schváleno – nabídka zablokována (obr. 12)**: zelený popisek „Nahlášení inzerátu z detailu nabídky bylo schváleno a nabídka byla zablokována“ + šedý podtitul „Vulgární slova v textu nabídky“; Stav: badge ✓ Schváleno (zelený) + ✓ Vyřízeno (šedý); Vyřízeno 03.02.2025 - 01:14; Vyřídil Lukáš Mára; patička Zavřít.
- **Vyřízený – schváleno – nabídka smazána (obr. 13)**: popisek „…bylo schváleno a nabídka byla smazána“ + šedý podtitul „Vulgární slova v textu nabídky“; Stav Schváleno + Vyřízeno; datum 03.02.2025 - 01:14; Vyřídil Lukáš Mára; Zavřít.
- **Vyřízený – zamítnuto (obr. 14)**: červený popisek „Nahlášení inzerátu z detailu nabídky bylo zamítnuto“ (bez podtitulu); Stav ✕ Zamítnuto (červený) + ✓ Vyřízeno (šedý); datum 03.02.2025 - 01:14; Vyřídil Lukáš Mára; Zavřít.

## Uživatelský průběh (kroky)
1. Někdo nahlásí inzerát na Public – Detail nabídky (důvod + text) → systém založí tiket Nahlášený inzerát ve stavu Nevyřízené.
2. Řešitel ve Výpisu tiketů klikne na tiket → Převzít → tiket je Přifazený, v detailu se zobrazí Převzal = řešitel.
3. V detailu klikne na **i** → Nápověda s postupem a příklady nahlášení; vrátí se Zpět.
4. Klikne na **Zpracovat** → volby:
   - **Předat k řešení** → souhrn s číslem tiketu → potvrzení → stav V řešení (v detailu Řeší), později se v Zpracovat už jen Schválit/Zamítnout.
   - **Schválit** → modal Důvod: vyplní Důvod zablokování nabídky, případně zaškrtne Bez možnosti odblokování (smazat) → Pokračovat → Souhrn (upozornění „Nabídka bude zablokována a inzerentovi bude odeslán informační email“ + důvod) → Schválit → potvrzení „Tento tiket byl úspěšně schválen“ → Ok → tiket Vyřízený/Schváleno, nabídka zablokována (případně smazána), inzerentovi e-mail, událost v Business.
   - **Zamítnout** → Souhrn „Nabídka bude nadále zveřejněna“ → Zamítnout → potvrzení „Tento tiket byl úspěšně zamítnut“ → Ok → tiket Vyřízený/Zamítnuto, nabídka zůstává zveřejněná, e-mail inzerentovi.
   - Varianta smazání: při zamítnutí (viz obr. 8) souhrn „Nabídka bude smazána a inzerentovi bude odeslán informační email“ + Důvod smazání nabídky → potvrzení → tiket Zamítnut?/Vyřízený (dle popisu je varianta smazání vedena pod zamítnutím, ale výsledkový screenshot pro smazání je „Vyřízený – schváleno – nabídka smazána“; viz Rozpory).
5. V detailu může kliknout na odkaz Inzerce → detail nabídky, Historie nahlášení → historie profilu, „Všechny nahlášení (2)“ → seznam všech nahlášení.
6. Po vyřízení tlačítko **Zavřít**.

## Formuláře, pole a tabulky
- Důvod zablokování nabídky (textarea, placeholder „Napiš důvod zablokování nabídky“); checkbox Bez možnosti odblokování (smazat).
- Důvod smazání nabídky (text, v souhrnu varianty smazání).
- Potvrzovací souhrny s texty a tlačítky Zpět / Schválit|Zamítnout.
- Karty nahlášení: štítek důvodu, datum, e-mail, text.

## Pravidla a validace
- Tiket vzniká nahlášením na Public – Detail nabídky.
- Schválení = zablokování nabídky (a odeslání info e-mailu inzerentovi); Volba **Bez možnosti odblokování (smazat)** určí, že nabídku nelze později odblokovat; varianta se smazáním používá Důvod smazání nabídky.
- Zamítnutí = ponechání nabídky zveřejněné; e-mail inzerentovi.
- Samostatné pole „Důvod schválení“ neexistuje – při schválení se vyplňuje Důvod zablokování nabídky.
- Po předání k řešení se již nedá znovu Předat k řešení (jen Schválit/Zamítnout).
- Vyřízením vzniká událost v Business – Můj účet → Události.
- Důvody nahlášení: Nevhodný obsah (vulgární slova, rasistické výrazy, nesnášenlivost, politika, nepravdivé informace), Nevhodná nabídka práce (multi-level marketing), Podvodné jednání, Jiný důvod.
- Přiřazený tiket = převzatý řešitelem, čeká na zpracování; V řešení = předán/odložen; Vyřízený = Schváleno/Zamítnuto + Vyřízeno.

## Navigace a vazby
- Z Public – Detail nabídky (nahlášení) → vznik tiketu.
- Detail tiketu → Inzerce (detail nabídky), Historie nahlášení (historie profilu), Nápověda (i), Zpracovat (modaly), Zavřít.
- Výsledek → Business – Můj účet → Události (pohled firmy).
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Historie nahlášení.

## Data a entity
- **Tiket**: číslo události (#0000006), stav, výsledek, datum vytvoření/vyřízení, řešitel, popis výsledku, důvod zablokování/smazání, příznak bez možnosti odblokování.
- **Nahlášení**: důvod (Nevhodný obsah…), datum, e-mail nahlašovatele, text.
- **Nabídka** (Inzerce) – zablokování/smazání; **Inzerent**; **Historie nahlášení** (počty).

## Obrázky (co na nich skutečně je)
1. **Detail tiketu Nahlášený inzerát** – `.../2026-11/admin-tikety-nahlaseny-detail.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-nahlaseny-detail.png – viz Detail tiketu (Přifazený, #0000006, Kuchař do hotelu Orea, 60 nahlášení / 2 tikety, 1 karta nahlášení Nevhodný obsah 12.02.2023 od frantisek.omacka@seznam.cz). Potvrzuje text.
2. **Nápověda** – `.../admin-tikety-nahlaseny-napoveda.png` – přesně text Nápovědy (Řešení, Příklady nahlášení a–d, Rozhodnutí 1–2). Potvrzuje text.
3. **Zpracování tiketu** – `.../admin-tikety-nahlaseny-zpracovani.png` – Schválit/Zablokovat nabídku, Zamítnout, Předat k řešení/Vyřešit později, Zpět. Potvrzuje text.
4. **Důvod zablokování nabídky** – `.../admin-tikety-nahlaseny-duvod.png` – textarea, checkbox Bez možnosti odblokování (smazat), Zpět/Pokračovat. Potvrzuje text.
5. **Potvrzení schválení tiketu** – `.../admin-tikety-nahlaseny-potvrzeni.png` – Souhrn „Nabídka bude zablokována…“, Důvod zablokování nabídky „Vulgární slova v textu nabídky“, Zpět/Schválit. Potvrzuje text.
6. **Tiket byl úspěšně schválen** – `.../admin-tikety-nahlaseny-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Potvrzení zamítnutí tiketu** – `.../admin-tikety-nahlaseny-zamitnuti.png` – Souhrn „Nabídka bude nadále zveřejněna“, Zpět/Zamítnout. Potvrzuje text.
8. **Důvod smazání nabídky** – `.../admin-tikety-nahlaseny-duvod-smazani.png` – Souhrn zamítnutí „Nabídka bude smazána a inzerentovi bude odeslán informační email“, Důvod smazání nabídky, Zpět/**Schválit**. Rozchází se s běžným zamítnutím (tlačítko Schválit, text o smazání).
9. **Tiket byl úspěšně zamítnut** – `.../admin-tikety-nahlaseny-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
10. **Přifazený** – `.../admin-tikety-nahlaseny-stav-prirazeny.png` – Přifazený, Převzal Lukáš Mára, i + Zpracovat. Potvrzuje text.
11. **V řešení** – `.../admin-tikety-nahlaseny-stav-v-reseni.png` – V řešení, Řeší Lukáš Mára. Potvrzuje text.
12. **Vyřízený, schváleno, blokace** – `.../admin-tikety-nahlaseny-stav-schvaleno-blokace.png` – zelený popisek „…bylo schváleno a nabídka byla zablokována“ + šedý důvod, Schváleno + Vyřízeno, Vyřízeno 03.02.2025 - 01:14, Vyřídil Lukáš Mára, Zavřít. Potvrzuje text.
13. **Vyřízený, schváleno, smazána** – `.../admin-tikety-nahlaseny-stav-schvaleno-smazani.png` – popisek „…bylo schváleno a nabídka byla smazána“, Schváleno + Vyřízeno, Zavřít. Potvrzuje text.
14. **Vyřízený, zamítnuto** – `.../admin-tikety-nahlaseny-stav-zamitnuto.png` – červený popisek „…bylo zamítnuto“, Zamítnuto + Vyřízeno, Zavřít. Potvrzuje text.

## Rozpory a otevřené otázky
- **Varianta smazání je nejednoznačná:** text ji popisuje v sekci „Zamítnutí tiketu“ (souhrn „Nabídka bude smazána…“, vyplní se Důvod smazání nabídky, potvrzení „tiket byl úspěšně zamítnut“), ale screenshot obr. 8 má v souhrnu tlačítko **Schválit** a stavový screenshot obr. 13 je „Vyřízený – **schváleno** – nabídka smazána“. Není jasné, zda je smazání výsledkem Schválit (se zaškrtnutým Bez možnosti odblokování), nebo Zamítnout.
- Jak se uživatel dostane k modalu Důvod smazání nabídky (která volba/checkbox) není na screenshotu – chybí krok mezi Zpracovat a tímto modalem.
- V modalu Zamítnutí (obr. 7) nejsou žádná pole, ačkoli text říká „Před potvrzením se zobrazí souhrn…“; kde se vyplňuje případný důvod zamítnutí bez smazání, není zřejmé.
- Tlačítko „Schválit“ u zamítacího souhrnu (obr. 8) a „Schválit“ u zamítnutí v jiných tiketech je nejednotné (viz i další stránky).
- Detailní screenshoty ukazují „Přifazený“ (bez diakritiky „Přiřazený“) a v obecném detailu „Převzal“, ve stavu V řešení „Řeší“; text používá různé názvy.
- Datum nahlášení 12.02.2023 vs. vytvoření tiketu 01.02.2025 (mockup nekonzistence).
- Není popsáno, co znamená odkaz „Všechny nahlášení (2)“ – zda otevře seznam všech nahlášení tiketu.

## Poznámka pro krokovou vizualizaci
- `Public – Detail nabídky` → „Nahlásit inzerát“ → vznik tiketu `Nevyřízené`.
- `Výpis tiketů (Nevyřízené)` → tiket → `Převzít` → `Detail tiketu (Přifazený)`.
- `Detail tiketu` → `i` → `Nápověda` → `Zpět`.
- `Detail tiketu` → `Zpracovat` → `Modal Zpracovat`:
  - `Schválit` → `Důvod zablokování nabídky` (textarea + checkbox Bez možnosti odblokování) → `Pokračovat` → `Souhrn schválení (blokace + e-mail)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno + Vyřízeno, Zavřít)`.
  - `Zamítnout` → `Souhrn zamítnutí (Nabídka bude nadále zveřejněna)` → `Zamítnout` → `Úspěšně zamítnuto` → `Detail (Vyřízený, Zamítnuto + Vyřízeno)`.
  - `Předat k řešení` → `Souhrn číslo tiketu` → potvrzení → `Detail (V řešení, Řeší …, Zpracovat jen Schválit/Zamítnout)`.
  - Varianta smazání (rozpor): `Souhrn (Nabídka bude smazána…)` + Důvod smazání → potvrzení → `Detail (Vyřízený, Schváleno – nabídka smazána)`.
- Z detailu: `Inzerce` → `Detail nabídky`; `Historie nahlášení` → `Historie nahlášení profilu`; `Všechny nahlášení (2)` → seznam nahlášení.
- Po vyřízení: `Detail` → `Zavřít` → `Výpis tiketů`.

## Tooling potřeba v Atrium
- Vícekrokový modalní wizard Zpracovat → Důvod → Souhrn → Výsledek → Ok.
- Knihovna polí: textarea, checkbox s důsledkem (trvalá blokace/smazání), read-only souhrn důvodu.
- Stavové badge (Přifazený/V řešení/Schváleno/Zamítnuto/Vyřízeno), sekce s popiskem výsledku (zelený/červený) a timeline řádky Vytvořeno/Vyřízeno/Vyřídil.
- Vazby na Public nahlášení a Business Události jako externí uzly.
