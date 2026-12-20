# Inzerenti – Prodloužit služby

- **ID:** `admin/inzerenti-vap/inzerenti-prodlouzit-sluzby`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-prodlouzit-sluzby
- **Důvěryhodnost:** vysoká – 7 mockupů pokrývá obě větve (výpadek i vlastní prodloužení), potvrzení, výsledek i chybový stav formuláře; text s nimi sedí. Drobná neúplnost: chybí validace prázdných „Výpadek od/do“ a vysvětlení výpočtu Celkem kromě příkladu.

## Shrnutí
Hromadné prodloužení členství a inzerce nabídek všem inzerentům. Otevírá se z menu Hromadné akce (modal Možnosti) položkou „Prodloužit služby“. Administrátor volí mezi prodloužením na základě výpadku (přičte 3 dny k oběma službám) nebo vlastním prodloužením (zadá počet dní pro členství/inzerci + povinný důvod). Následuje potvrzení s rekapitulací a informací o odeslání e-mailu, poté výsledková obrazovka.

## Aktéři a oprávnění
- **Přihlášený administrátor** – vyplňuje formulář, potvrzuje hromadnou akci.
- **Všichni inzerenti** – příjemci prodloužení a informačního e-mailu.
- **Nepřihlášený** – bez přístupu.

## Obrazovky a stavy
Všechny kroky jsou v modálním okně „Prodloužit služby“ (bílé, zaoblené rohy, teal X vpravo nahoře, světle šedá patička s tlačítky Zpět / Pokračovat nebo Zpět / Prodloužit nebo jen Ok).

1. **Formulář – prodloužení na základě výpadku (přepínač ON)** (obr. 1)
   - Řádek „Prodloužení na základě výpadku“ s teal přepínačem (zapnuto).
   - Dvě pole vedle sebe: „Výpadek od *“ a „Výpadek do *“ (prázdná; hvězdička = povinné).
   - Růžovo-mauve info pruh s ikonou „i“: „Členství a inzerce budou na základě výpadku prodlouženy o 3 dny“.
   - „Členství *“ – input `11`, suffix „dní“, vedle read-only box „Celkem 14 dní“ (11 + 3).
   - „Inzerci nabídek *“ – input `0`, suffix „dní“, vedle read-only box „Celkem 3 dny“ (0 + 3).
   - Dole „Zpět“ (bílé) a „Pokračovat“ (teal).
2. **Formulář – vlastní prodloužení (přepínač OFF)** (obr. 2)
   - Řádek „Prodloužení na základě výpadku“ s šedým přepínačem (vypnuto); pole Výpadek od/do a info pruh zmizí.
   - „Členství *“ – input `183`, suffix „dní“ (bez boxu Celkem).
   - „Inzerci nabídek *“ – input `0`, suffix „dní“.
   - „Důvod *“ – textarea s placeholderem „Napiš důvod“.
   - Dole „Zpět“ / „Pokračovat“.
3. **Potvrzení – výpadek** (obr. 3)
   - „Opravdu si přejete všem inzerentům na základě výpadku prodloužit služby ?“
   - „**Členství o 14 dní**“, „**Inzerce nabídek o 3 dny**“; bordó „Bude odeslán informační email“. Dole „Zpět“ / „Prodloužit“.
4. **Potvrzení – vlastní prodloužení** (obr. 4)
   - „Opravdu si přejete všem inzerentům prodloužit služby ?“, „**Členství o 183 dní**“, bordó „Bude odeslán informační email“.
   - Sekce „Důvod prodloužení služeb:“ se zadaným textem (v mockupu dlouhý důvod o spuštění portálu v Německu a kompenzaci půl roku členství).
   - Dole „Zpět“ / „Prodloužit“.
5. **Hotovo – výpadek** (obr. 5)
   - Zelený check v kruhu; „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“; „**Členství o 14 dní**“, „**Inzerce nabídek o 3 dny**“; dole teal „Ok“.
6. **Hotovo – vlastní prodloužení** (obr. 6)
   - Check; „Všem inzerentům bylo úspěšně prodloužené členství“; „**Členství o 183 dní**“; dole „Ok“ (inzerce nabídek se nezobrazuje, protože byla 0).
7. **Chyba formuláře** (obr. 7)
   - Přepínač výpadku OFF; Členství `0`, Inzerci nabídek `0`, Důvod prázdný; dole nad patičkou červený pruh s ikonou vykřičníku: „**Chybně vyplněný formulář**“ / „Členství a inzerce nesmí být zároveň nula“ a vpravo X na zavření hlášky. Tlačítka Zpět / Pokračovat zůstávají.

## Uživatelský průběh (kroky)
1. Admin v menu Hromadné akce klikne „Prodloužit služby“ → otevře se formulář „Prodloužit služby“ (výchozí stav: přepínač výpadku zapnutý, obr. 1).
2. **Větev výpadek (přepínač ON):** admin vyplní „Výpadek od *“ a „Výpadek do *“ a počty dní Členství / Inzerci nabídek → boxy „Celkem“ dopočítají hodnotu + 3 dny (read-only) → „Pokračovat“ → potvrzení „Opravdu si přejete všem inzerentům na základě výpadku prodloužit služby ?“ s rekapitulací Členství o 14 dní / Inzerce nabídek o 3 dny + „Bude odeslán informační email“ → „Prodloužit“ → hotovo „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“ + rekapitulace → „Ok“ (obr. 1 → 3 → 5). „Zpět“ na potvrzení vrací k formuláři.
3. **Větev vlastní (přepínač OFF):** admin vypne přepínač → zmizí pole výpadku i info pruh, objeví se pole „Důvod *“ → zadá Členství / Inzerci nabídek (alespoň jedno > 0) a Důvod → „Pokračovat“ → potvrzení „Opravdu si přejete všem inzerentům prodloužit služby ?“ s rekapitulací + „Důvod prodloužení služeb:“ → „Prodloužit“ → hotovo „Všem inzerentům bylo úspěšně prodloužené členství“ + rekapitulace → „Ok“ (obr. 2 → 4 → 6).
4. **Chybová větev:** při vlastním prodloužení s Členství 0, Inzerci nabídek 0 (a prázdným důvodem) klik „Pokračovat“ → zobrazí se červená hláška „Chybně vyplněný formulář / Členství a inzerce nesmí být zároveň nula“ (lze zavřít X) → admin opraví hodnoty → pokračuje (obr. 7).
5. Klik „Zpět“ ve formuláři → návrat do menu Hromadné akce / na výpis; klik X → zavření modalu.
6. Po potvrzení systém odešle informační e-mail všem inzerentům a prodlouží služby (vedlejší efekt, v UI jen textové upozornění).

## Formuláře, pole a tabulky
- **Přepínač** „Prodloužení na základě výpadku“ (ON/OFF, teal/šedý).
- **Výpadek od \***, **Výpadek do \*** – pole (datum; zobrazená jen při ON, povinná).
- **Info pruh** (pouze ON): „Členství a inzerce budou na základě výpadku prodlouženy o 3 dny“.
- **Členství \*** – číselný input + suffix „dní“ + read-only box „Celkem N dní“ (pouze ON).
- **Inzerci nabídek \*** – číselný input + suffix „dní“ + read-only box „Celkem N dní“ (pouze ON).
- **Důvod \*** – textarea, placeholder „Napiš důvod“ (pouze OFF – vlastní prodloužení).
- **Potvrzení:** read-only rekapitulace („Členství o N dní“, případně „Inzerce nabídek o M dní“), „Bude odeslán informační email“, u vlastního i „Důvod prodloužení služeb: …“; tlačítka Zpět / Prodloužit.
- **Hotovo:** check, text, rekapitulace, Ok.
- **Chyba:** červený pruh s názvem chyby a popisem + X.

## Pravidla a validace
- Při prodloužení na základě výpadku se k oběma službám přičtou **3 dny**; pole „Celkem“ jsou pouze pro čtení (11 → 14, 0 → 3).
- Při vlastním prodloužení je **povinný důvod** a **alespoň jedna z hodnot musí být větší než nula**; jinak chyba „Chybně vyplněný formulář / Členství a inzerce nesmí být zároveň nula“.
- Po potvrzení se odesílá informační e-mail všem inzerentům.
- Akce je hromadná nad celým portálem.
- Výsledková obrazovka zobrazuje jen služby, které byly prodlouženy (př. vlastní s Inzerci 0 → jen Členství).
- Formát data/času není na obrazovkách použit; čísla dní jsou celá.

## Navigace a vazby
- Otevírá se z **Inzerenti – Hromadné akce** (modal Možnosti) položkou „Prodloužit služby“.
- Související: **Inzerenti – Hromadné akce**, **Inzerenti – Přidat ActiBony**, **Inzerenti – Výpis**.
- Po dokončení Ok → zpět na výpis / menu (není na screenshotu).
- Zpět ve formuláři → zpět do menu Možnosti.

## Data a entity
- **Prodloužení služeb (hromadná akce):** režim (výpadek / vlastní), Výpadek od–do, počet dní Členství, počet dní Inzerce nabídek, Celkem (vypočtené), Důvod.
- **Služby:** Členství, Inzerce nabídek.
- **Notifikace:** informační e-mail všem inzerentům.

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Prodloužit služby – výpadek** – `inzr-prodlouzit-01-vypadek.png` – modal, přepínač ON, Výpadek od/do, info pruh o 3 dnech, Členství 11 dní / Celkem 14 dní, Inzerci nabídek 0 dní / Celkem 3 dny, Zpět / Pokračovat. Potvrzuje text.
2. **Prodloužit služby – vlastní počet dní** – `inzr-prodlouzit-02-custom.png` – přepínač OFF, Členství 183 dní, Inzerci nabídek 0 dní, Důvod * (placeholder „Napiš důvod“), Zpět / Pokračovat. Potvrzuje text.
3. **Prodloužit služby – potvrzení výpadku** – `inzr-prodlouzit-03-potvrzeni-vypadek.png` – otázka „…na základě výpadku prodloužit služby ?“, Členství o 14 dní, Inzerce nabídek o 3 dny, „Bude odeslán informační email“, Zpět / Prodloužit. Potvrzuje text.
4. **Prodloužit služby – potvrzení vlastního prodloužení** – `inzr-prodlouzit-04-potvrzeni-custom.png` – „…prodloužit služby ?“, Členství o 183 dní, informační email, blok „Důvod prodloužení služeb:“ s dlouhým textem o Německu, Zpět / Prodloužit. Potvrzuje text.
5. **Prodloužit služby – hotovo výpadek** – `inzr-prodlouzit-05-hotovo-vypadek.png` – check, „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“, Členství o 14 dní, Inzerce nabídek o 3 dny, Ok. Potvrzuje text.
6. **Prodloužit služby – hotovo vlastní prodloužení** – `inzr-prodlouzit-06-hotovo-custom.png` – check, „Všem inzerentům bylo úspěšně prodloužené členství“, Členství o 183 dní, Ok. Potvrzuje text.
7. **Prodloužit služby – chyba formuláře** – `inzr-prodlouzit-07-chyba.png` – formulář s 0/0 a prázdným důvodem, červený pruh „Chybně vyplněný formulář / Členství a inzerce nesmí být zároveň nula“ s X, Zpět / Pokračovat. Potvrzuje text.

## Rozpory a otevřené otázky
- **Validace u větve výpadek:** hvězdičky u Výpadek od/do a Členství/Inzerci naznačují povinnost, ale chybí screenshot validace prázdných dat výpadku; u výpadkové větve se důvod nevyplňuje.
- **Co dělá pole Členství/Inzerci při výpadku:** v obr. 1 je editovatelné (11) a Celkem = 11 + 3; text říká jen, že se přičtou 3 dny. Není jasné, zda jde o základní dny, které admin může měnit, nebo jen dopočet.
- **Výsledkový text:** „Všem inzerentům bylo úspěšně prodloužené členství a inzerce nabídek“ (gramatika mockupu).
- **Popis hotovo – vlastní** v textu říká jen „bylo prodlouženo členství“ (bez inzerce) – odpovídá screenshotu, protože inzerce byla 0; není doloženo, jak vypadá hotovo při vlastním prodloužení s oběma službami > 0.
- **Důvod u výpadku:** text říká, že důvod je povinný jen při vlastním prodloužení; u výpadku se neukládá (není potvrzeno, zda se automaticky negeneruje nějaký důvod).
- **Jak se pozná „výpadek“:** admin zadává ručně datum od–do; není popsáno, zda se podle něj něco validuje (např. překryv, budoucnost) ani jaká je délka výpadku vs fixní 3 dny.
- **Po dokončení:** není doloženo, zda se modal zavře na výpis, nebo zda se stav propíše do karet inzerentů.
- **Terminologie:** „Inzerci nabídek“ (4. pád v labelu) vs „Inzerce nabídek“ v textu.

## Poznámka pro krokovou vizualizaci
- `Hromadné akce → Modal Možnosti` → klik `Prodloužit služby` → `Formulář Prodloužit služby`.
- `Formulář` – přepínač `Prodloužení na základě výpadku`:
  - ON → pole `Výpadek od/do` + info pruh „o 3 dny“ + Členství/Inzerci s dopočtem `Celkem` (read-only) → `Pokračovat` → `Potvrzení – výpadek (rekapitulace + info e-mail)` → `Prodloužit` → `Hotovo – výpadek` → `Ok`.
  - OFF → pole Členství/Inzerci (bez Celkem) + `Důvod *` → validace: pokud obě 0 → `Chyba formuláře (Členství a inzerce nesmí být zároveň nula)` → oprava → `Pokračovat` → `Potvrzení – vlastní (rekapitulace + důvod + info e-mail)` → `Prodloužit` → `Hotovo – vlastní` → `Ok`.
- Zpět-hrany: Potvrzení → Zpět → Formulář; Formulář → Zpět → Modal Možnosti.
- Vedlejší efekt: Potvrzení → odeslání informačního e-mailu všem inzerentům + prodloužení služeb.

## Tooling potřeba v Atrium
- Multi-step modal wizard s přepínačem, který podmíněně zobrazuje/skrývá pole (výpadek od/do + info pruh + sloupec Celkem read-only).
- Numerické inputy se suffixem jednotky (dní), dopočet read-only hodnot (+3), textarea důvodu, inline chybový banner s X.
- Potvrzovací krok s dynamickou rekapitulkou (jen nenulové služby), výsledkový krok s check ikonou, hromadná akce s e-mailovou notifikací.
