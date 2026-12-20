# Tikety – Schválení loga

- **ID:** `admin/tikety-r16/tikety-schvaleni-loga`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/tikety-r16/page/tikety-schvaleni-loga
- **Důvěryhodnost:** střední – text je úplný a 12 screenshotů pokrývá celý průběh, ale screenshoty nesou několik nekonzistencí: hlavičky Nápovědy a stavových obrazovek říkají „Odblokování loga“ místo „Schválení loga“; zamítací souhrn má label „Důvod zamítnutí nového názvu inzertního profilu“ a tlačítko „Schválit“; starší obecný detail na stránce Obecné používá label „Zablokované“ místo „Námi smazané“.

## Shrnutí
Tiket Schválení loga vzniká, když inzerent požádá o schválení nového loga. Admin posoudí, zda logo odpovídá pravidlům portálu; podle toho tiket schválí (nové logo bude nasazeno) nebo zamítne s důvodem (např. že mezi požadovaným logem a firmou není souvislost). V detailu se porovnávají dvě varianty loga: „Námi smazané“ (původní) a „Nové“.

## Aktéři a oprávnění
- **Inzerent (firma)** – žádá o schválení nového loga; dostává informační e-mail o výsledku.
- **Interní uživatel Admin portálu (řešitel)** – převezme tiket, otevře Nápovědu, Zpracovat, prohlédne nové logo, schválí/zamítne (s důvodem), případně předá k řešení.

## Obrazovky a stavy
### Detail tiketu (obr. 1, 9)
- Karta/modal „Schválení loga“, popis „Inzerent žádá o schválení loga“.
- Řádky: **Číslo události** `#0000006`; Stav (Přifazený modrý / V řešení fialový / Schváleno + Vyřízeno / Zamítnuto + Vyřízeno); Vytvořeno `01.02.2025 - 11:32`; Převzal / Řeší / Vyřídil (u vyřízených je řádek „Převzal“ na screenshotu? – v obr. 11/12 je vidět „Převzal Lukáš Mára“ a „Vyřídil“ není; viz screenshot: řádky Vytvořeno, Vyřízeno, Převzal).
- Uživatelské údaje: Uživatel „František Omáčka“; Email „frantisek.omacka@amrest.cz“; Telefon „+420 752 569 852“; Inzerent „Amrest a.s.“; Název profilu „Amrest a.s.“.
- Sekce **Logo**: dva náhledové boxy vedle sebe – vlevo **Námi smazané** (červená ikona mínus) s logem AmRest; vpravo **Nové** (zelená ikona plus) s logem KFC.
- Patička před vyřízením: info „i“ + **Zpracovat**; po vyřízení **Zavřít**.

### Nápověda (obr. 2 – hlavička „Odblokování loga“)
- Modal s hlavičkou **Odblokování loga** / podtitul Nápověda (nesouhlasí s názvem tiketu):
- **Řešení:** „Prohlédni si nové logo a vyhodnoť jestli je v pořádku v rámci našich pravidel“.
- **Rozhodnutí:** 1. Pokud je logo v pořádku v rámci našich pravidel tiket schval. 2. Pokud logo není v pořádku v rámci našich pravidel tak tiket zamítni a napiš důvod zablokování.
- Dole **Zpět**.

### Zpracování tiketu (obr. 3)
- Modal „Schválení loga / Zpracovat“: **Schválit** („Schválit nové logo“), **Zamítnout** („Zamítnout nové logo“), **Předat k řešení** („Vyřešit později“), dole **Zpět**.

### Důvod zamítnutí (obr. 4)
- Modal „Schválení loga / Důvod“: textarea **Důvod zamítnutí nového loga** (šedý podtitul „Jazyk komunikace: Němčina“), předvyplněno „Nenašli jsme žádnou souvislost mezi požadovaným logem a vaší firmou“; dole Zpět / Pokračovat.

### Potvrzení schválení (obr. 5)
- Modal „Souhrn“: „Opravdu si přejete schválit tento tiket?“ `#0000006`; růžový text „Nové logo bude schváleno a bude odeslán informační email“; tlačítka Zpět / **Schválit**.

### Výsledek schválení (obr. 6)
- Check, „Tento tiket byl úspěšně schválen“, `#0000006`, **Ok**.

### Zamítnutí – potvrzení (obr. 7)
- Modal „Schválení loga / Souhrn“: „Opravdu si přejete zamítnout tento tiket?“ `#0000006`; růžový text „Nové logo bude zamítnuto a bude odeslán informační email“; dole label (chybně) **Důvod zamítnutí nového názvu inzertního profilu** + hodnota „Nenašli jsme žádnou souvislost mezi požadovaným logem a vaší firmou“; tlačítka Zpět / **Schválit** (chybně místo Zamítnout).

### Výsledek zamítnutí (obr. 8)
- Check, „Tento tiket byl úspěšně zamítnut“, `#0000006`, **Ok**.

### Stavové varianty (obr. 9–12 – hlavičky „Odblokování loga“)
- **Přifazený (obr. 9)**: Přifazený, Převzal Lukáš Mára, sekce Logo (Námi smazané | Nové), i + Zpracovat.
- **V řešení (obr. 10)**: V řešení, Lukáš Mára, i + Zpracovat.
- **Vyřízený – schváleno (obr. 11)**: hlavička „Odblokování loga“; zelený popisek „Logo bylo schváleno.“; badge ✓ Schváleno + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Převzal Lukáš Mára; dole **Zavřít**.
- **Vyřízený – zamítnuto (obr. 12)**: hlavička „Odblokování loga“; červený popisek „Logo nebylo schváleno“ + šedý podtitul „Nové logo také obsahuje erotický symbol“; badge ✕ Zamítnuto + ✓ Vyřízeno; Vyřízeno 03.02.2025 - 01:14; Převzal Lukáš Mára; dole **Zavřít**.

## Uživatelský průběh (kroky)
1. Inzerent požádá o schválení nového loga → vznikne tiket Schválení loga (Nevyřízené).
2. Řešitel tiket převezme (Přifazený) → otevře detail → v sekci Logo vidí „Námi smazané“ (původní) a „Nové“ (žádané) logo.
3. Klikne **i** → Nápověda (prohlédni nové logo, rozhodnutí schválit/zamítnout s důvodem) → Zpět.
4. Klikne **Zpracovat**:
   - **Schválit** → Souhrn „Nové logo bude schváleno a bude odeslán informační email“ → Schválit → „Tento tiket byl úspěšně schválen“ → Ok → Vyřízený/Schváleno, nové logo schváleno, e-mail.
   - **Zamítnout** → Důvod: vyplní Důvod zamítnutí nového loga (např. „Nenašli jsme žádnou souvislost mezi požadovaným logem a vaší firmou“) → Pokračovat → Souhrn „Nové logo bude zamítnuto a bude odeslán informační email“ + důvod → potvrdit → „Tento tiket byl úspěšně zamítnut“ → Ok → Vyřízený/Zamítnuto, logo zamítnuto, e-mail.
   - **Předat k řešení** → souhrn + potvrzení → V řešení.
5. Po vyřízení tlačítko **Zavřít**.

## Formuláře, pole a tabulky
- Důvod zamítnutí nového loga (textarea, předvyplněný text; podtitul „Jazyk komunikace: Němčina“).
- Sekce Logo – dva náhledy: Námi smazané (mínus, červeně) / Nové (plus, zeleně).
- Souhrnné modaly s texty a tlačítky Zpět / potvrzovací.

## Pravidla a validace
- Logo v pořádku (v rámci pravidel) → tiket schválit (nové logo bude schváleno).
- Logo není v pořádku → tiket zamítnout a napsat důvod zamítnutí (Např. „mezi požadovaným logem a firmou není žádná souvislost“).
- Při schválení/zamítnutí odeslán informační e-mail inzerentovi.
- V detailu jsou vždy dvě varianty loga k porovnání (původní námi smazané vs. nové).
- Po předání k řešení (obecné pravidlo) už jen Schválit/Zamítnout.

## Navigace a vazby
- Vzniká z žádosti inzerenta o schválení nového loga (Business – profil inzerenta; přesná obrazovka zde není).
- Detail → Inzerent, Název profilu (odkazy), Nápověda, Zpracovat.
- Související: Tikety – Obecné, Tikety – Výpis tiketů, Tikety – Inzerent.
- Existují i typy „Zběžná kontrola loga“ a „Schválení názvu inzertního profilu“ (analogické).

## Data a entity
- **Tiket**: číslo události, stav/výsledek, data vytvoření/vyřízení, řešitel, popis výsledku, důvod zamítnutí.
- **Inzerent / Profil**: název, uživatel, e-mail, telefon, logo původní (námi smazané) a nové.
- **Logo** – dva obrázkové soubory v náhledech.

## Obrázky (co na nich skutečně je)
1. **Detail tiketu** – `.../2026-11/admin-tikety-loga-detail-v2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/admin-tikety-loga-detail-v2.png – Schválení loga, Přifazený, #0000006, František Omáčka, Amrest a.s., Název profilu Amrest a.s., Logo: Námi smazané (AmRest) | Nové (KFC), i + Zpracovat. Potvrzuje text.
2. **Nápověda** – `.../admin-tikety-loga-napoveda-v2.png` – hlavička **Odblokování loga**, text Řešení a Rozhodnutí 1–2. Text odpovídá, hlavička je chybná („Odblokování loga“ místo „Schválení loga“).
3. **Zpracování tiketu** – `.../admin-tikety-loga-zpracovani.png` – Schválit/Schválit nové logo, Zamítnout/Zamítnout nové logo, Předat k řešení/Vyřešit později. Potvrzuje text.
4. **Důvod zamítnutí nového loga** – `.../admin-tikety-loga-duvod.png` – Důvod zamítnutí nového loga, podtitul „Jazyk komunikace: Němčina“, text „Nenašli jsme žádnou souvislost mezi požadovaným logem a vaší firmou“, Zpět/Pokračovat. Potvrzuje text.
5. **Potvrzení schválení loga** – `.../admin-tikety-loga-schvaleno-potvrzeni.png` – Souhrn „Nové logo bude schváleno a bude odeslán informační email“, Zpět/Schválit. Potvrzuje text.
6. **Úspěšně schválen** – `.../admin-tikety-loga-schvaleno-ok.png` – check, „Tento tiket byl úspěšně schválen“, #0000006, Ok. Potvrzuje text.
7. **Zamítnutí nového loga** – `.../admin-tikety-loga-zamitnuti.png` – Souhrn „Nové logo bude zamítnuto a bude odeslán informační email“, label **Důvod zamítnutí nového názvu inzertního profilu** (chybně), hodnota o logu, tlačítka Zpět / **Schválit** (chybně). **Rozchází se** (copy-paste chyby).
8. **Úspěšně zamítnut** – `.../admin-tikety-loga-zamitnuto-ok.png` – check, „Tento tiket byl úspěšně zamítnut“, #0000006, Ok. Potvrzuje text.
9. **Přifazený** – `.../admin-tikety-loga-stav-prirazeny.png` – Přifazený, Převzal Lukáš Mára, Logo. Potvrzuje text.
10. **V řešení** – `.../admin-tikety-loga-stav-v-reseni.png` – V řešení, Lukáš Mára. Potvrzuje text.
11. **Vyřízený, schváleno** – `.../admin-tikety-loga-stav-schvaleno.png` – hlavička **Odblokování loga**, popisek „Logo bylo schváleno.“, Schváleno + Vyřízeno, Zavřít. Text odpovídá, hlavička chybná.
12. **Vyřízený, zamítnuto** – `.../admin-tikety-loga-stav-zamitnuto.png` – hlavička **Odblokování loga**, červený popisek „Logo nebylo schváleno“ + šedý podtitul „Nové logo také obsahuje erotický symbol“, Zamítnuto + Vyřízeno, Zavřít. Text odpovídá, hlavička chybná.

## Rozpory a otevřené otázky
- **Hlavičky Nápovědy (obr. 2) a stavových obrazovek (obr. 11, 12) nesou „Odblokování loga“** místo „Schválení loga“ – pravděpodobně kopírování z tiketu Odblokování nabídky / starší verze; v rozporu s názvem tiketu i s titulkem detailu.
- **Zamítací souhrn (obr. 7)** má label „Důvod zamítnutí nového názvu inzertního profilu“ a tlačítko „Schválit“ – obojí chybně (copy-paste z tiketu Schválení názvu).
- Text stránky říká, že v sekci Logo jsou varianty „Námi smazané“ a „Nové“; starší obecný detail na stránce Tikety – Obecné (obr. 1 tam) má label „Zablokované“ – rozpor mezi stránkami.
- Podtitul „Jazyk komunikace: Němčina“ v modalu Důvod – není vysvětleno, co znamená (pravděpodobně jazyk, ve kterém se odešle e-mail inzerentovi) a jak se určuje.
- Není popsáno, co se stane s původním logem po schválení nového (zda se „Námi smazané“ jen archivuje).
- Není popsán rozdíl mezi „Zběžná kontrola loga“ a „Schválení loga“ (dvě různé typy v seznamu typů).
- U vyřízených stavů (obr. 11/12) je řádek „Převzal Lukáš Mára“ místo „Vyřídil“ – drobná nekonzistence labelu.
- Věrnost screenshotů: jde o mockupy (KFC logo na Amrest účtu).

## Poznámka pro krokovou vizualizaci
- `Business – žádost o schválení nového loga` → vznik tiketu `Schválení loga (Nevyřízené)`.
- `Výpis tiketů` → `Převzít` → `Detail tiketu (Přifazený)` (Logo: Námi smazané | Nové).
- `Detail` → `i` → `Nápověda` → `Zpět`.
- `Detail` → `Zpracovat`:
  - `Schválit` → `Souhrn (nové logo schváleno + e-mail)` → `Schválit` → `Úspěšně schváleno` → `Detail (Vyřízený, Schváleno, Zavřít)`.
  - `Zamítnout` → `Důvod zamítnutí nového loga` (textarea) → `Pokračovat` → `Souhrn (nové logo zamítnuto + e-mail + důvod)` → potvrdit → `Úspěšně zamítnuto` → `Detail (Vyřízený, Zamítnuto, Zavřít)`.
  - `Předat k řešení` → `Souhrn` → potvrzení → `V řešení`.
- Rozhodovací uzel: `Logo odpovídá pravidlům?` → Ano → Schválit; Ne → Zamítnout + důvod.

## Tooling potřeba v Atrium
- Komponenta pro porovnání dvou obrázků (původní mínus / nové plus) v detailu tiketu.
- Stejná modalní mechanika jako ostatní tikety; evidence chyb v labelech (možnost označit známý nesoulad screenshot vs. text).
- Model typu „kontrola/schválení“ s dvěma výsledky a důvodem.
