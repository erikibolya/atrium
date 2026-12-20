# Kde se práce vykonává

- **ID:** `business/nabidky-4To/kde-se-prace-vykonava`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/kde-se-prace-vykonava
- **Důvěryhodnost:** vysoká (podrobný text + 13 screenshotů modálů a variant; v mockupu se objevují poznámky „???“ a náznaky budoucích voleb)

## Shrnutí
Sekce formuláře Nová nabídka, kde se volí místo výkonu práce. Podle charakteru práce se nabízí tři režimy: Práce na pravidelném pracovišti (s adresou a volitelnými doplňky práce z domova / částečného cestování), Práce z domova (bez adresy) a Práce vyžaduje cestování (státy/lokality, kam bude uchazeč cestovat). Součástí je i volba „Kde hledáte uchazeče“ (v okolí adresy, nebo podle lokalit výkonu práce), která určuje, kde se nabídka zobrazí uchazečům.

## Aktéři a oprávnění
- Přihlášený uživatel firmy v Business sekci „Nová nabídka“.
- Volba „V inzerátu nezobrazovat celou adresu“ je dostupná pouze pro VIP členství (zaškrtávací políčko s poznámkou „Pouze pro VIP členství“).
- Validace musí hlídat vazby země → kraj → okres a mazání podřízených celků při změně (poznámka pro vývoj).

## Obrazovky a stavy
**1. Prázdný výběr** (obr. 1, kdp-default):
- Karta „Kde se práce vykonává ( místo práce ) *“ s velkým select boxem: vlevo ikona pin v šedém čtverci, text „- Vyberte místo práce -“, vpravo šipka dolů.

**2. Okno s výběrem místa práce** (obr. 2, kdp-vyber):
- Modál „Kde se práce vykonává“ s X vpravo nahoře. Tři velké karty s ikonou vlevo, tučným názvem, šedým popisem „např. …“:
  1. „Práce na pravidelném pracovišti“ – „např. Prodavačka, Kuchař, Účetník atp.“ (ikona pin). Pod kartou červeně „Můžete také přidat - Možnost práce z domova, Vyžaduje částečné cestování nebo práci v terénu s klienty“.
  2. „Práce z domova“ – „např. Programátor, Copywriter, Virtuální asistentka atp.“ (ikona monitoru).
  3. „Práce vyžaduje cestování“ – „např. Řidič kamionu, Obchodní zástupce, Servisní technik atp.“ (ikona auta).

**3. Práce na pravidelném pracovišti** (obr. 3, kdp-pravidelne):
- Select zobrazuje „Práce na pravidelném pracovišti“ + popis „např. Prodavačka, Kuchař, Účetník atp.“ a šipku.
- Pole „Ulice a číslo *“: adresa s vlajkou „Česká Republika“ na prvním řádku, druhý řádek „Norská 562/17, Praha 4“ a vpravo X (vymazání). Pod tím checkbox „V inzerátu nezobrazovat celou adresu (ulice a č.p. nebude viditelná)“ + šedý text „Pouze pro VIP členství“.
- „Možnost práce z domova“ – přepínač (toggle, zapnutý teal) vpravo; po zapnutí dvě radio volby: „Možnost částečné práce z domova“ (vybraná) a „Možnost plné práce z domova“.
- „Částečně vyžaduje cestování / práci s klienty v terénu“ – samostatný přepínač (toggle, vypnutý) vpravo.

**4. Práce z domova** (obr. 4, kdp-domov):
- Select zobrazuje „Práce z domova“ s popisem „např. Programátor, Copywriter, Virtuální asistentka atp.“; adresa se nezadává (žádná další pole).

**5. Práce s cestováním – Kam bude uchazeč cestovat** (obr. 5, kdp-cestovani):
- Select „Práce vyžaduje cestování“ s popisem „např. Řidič kamionu, Obchodní zástupce, Servisní technik atp.“
- Oddíl „Kam bude uchazeč cestovat / Kde bude pracovat s klienty *“ (popis „např. Řidič sem zaváží zboží, Obchodní zástupce zde nabízí produkt, Servisní technik zde opravuje, atp.“).
- Tlačítka/placeholder karty: „+ Přidat stát“ (ikhona plus, teal text) a „+ Přidat lokalitu“ (stejné). Vybrané položky se zobrazují jako štítky s vlajkou, názvem a nadřazeným celkem (např. „Česká Republika / Evropa ×“) – viz obr. 11–13.

**6. Přidat stát – seznam** (obr. 6, kdp-pridat-stat-seznam):
- Modál „Přidat stát“ s X, prázdným vyhledávacím polem, seznamem států: Česká Republika, Albánie, Belgie, Dánsko, Etiopie, Francie (atd. – scroll).

**7. Přidat stát – potvrzení** (obr. 7, kdp-pridat-stat-potvrzeni):
- Modál „Přidat stát“: „Přejete si přidat tento stát?“, karta „Česká Republika / Evropa“, šedý text „Podřízené administrativní celky budou smazány“, pod tím štítky existujících podřízených celků „Kolín / Středočeský Kraj“ a „Nymburk / Středočeský Kraj“; tlačítka „Zrušit“ (bílý) a „Přidat“ (teal).

**8. Přidat lokalitu – seznam** (obr. 8, kdp-pridat-lokalitu-seznam):
- Modál „Přidat lokalitu“ s X, nahoře select s vlajkou (Česká Republika) a šipkou, seznam lokalit: „Kolín / Středočeský kraj“, „Kolinec / Okres Klatovy, Plzeňský Kraj“, „Okres Kolín / Středočeský Kraj“.

**9. Přidat lokalitu – vyhledávání** (obr. 9, kdp-pridat-lokalitu-hledani):
- Select země s vlajkou, vyhledávací pole s výrazem „Plaňa…“; výsledky: „Plaňany / Okres Kolín, Středočeský Kraj“, „Planá nad Lužnicí / Okres Tábor, Jihočeský Kraj“.

**10. Přidat lokalitu – potvrzení** (obr. 10, kdp-pridat-lokalitu-potvrzeni):
- Modál „Přidat lokalitu“: „Přejete si přidat tuto lokalitu?“, karta „Kolín / Středočeský Kraj“, šedý text „Nadřazený administrativní celek bude smazán“, pod tím „Česká Republika / Evropa“; tlačítka „Zrušit“ a „Přidat“.

**11. Kde hledáte uchazeče – v okolí místa časté docházky** (obr. 11, kdp-v-okoli):
- Nad tím select „Práce vyžaduje cestování“; oddíl „Kam bude uchazeč cestovat / Kde bude pracovat s klienty *“ se štítkem „Česká Republika / Evropa ×“, tlačítkem „+ Přidat stát“ a pod tím „+ Přidat lokalitu“.
- Oddíl „Kde hledáte uchazeče *“ (popis „Lokalita/y kde se budou zobrazovat nabídky práce“). Dvě velké volby vedle sebe:
  - „V okolí "místa časté docházky"“ – popis „např. sídlo/pobočka firmy, místo vyzvednutí vozidla atp.“ – vybraná (teal rámeček + fajfka v teal kolečku vpravo nahoře).
  - „Podle lokalit výkonu práce“ – popis „Automaticky vybrané lokality podle zadaných parametrů“ – nevybraná.
- Při vybrané první volbě: pole „Adresa“ – select země „Česká Republika“ + adresa (placeholder „Kaprova 14, Praha1“), checkbox „V inzerátu nezobrazovat celou adresu (zobrazí se pouze město nebo jeho čtvrť) ???“ (s otazníky v mockupu). Pod tím šedý panel s nápovědnými důvody (radio-vzhled, šedé): „Řidič zde často vyzvedává a vrací vozidlo“, „Místo častého návratu“, „Obchodní zástupce často dojíždí na školení/vyzvánění“ (mockup návrh).

**12. Kde hledáte uchazeče – podle lokalit, příklad 1** (obr. 12, kdp-podle-lokalit-1):
- Select „Práce vyžaduje cestování / Práce s klienty v terénu“; „Kam bude uchazeč cestovat…“ obsahuje „Rakousko / Evropa ×“ a „+ Přidat stát“, „+ Přidat lokalitu“.
- „Kde hledáte uchazeče *“: vybraná volba „Podle lokalit výkonu práce“ (teal rámeček + fajfka). Pod ní „Vybrané lokality a okolí“ s kartou „Česká Republika / Evropa“ a přepínačem (toggle, zapnutý/vypnutý? – zobrazen jako světlý toggle vpravo).

**13. Kde hledáte uchazeče – podle lokalit, příklad 2** (obr. 13, kdp-podle-lokalit-2):
- „Kam bude uchazeč cestovat…“: štítek „Rakousko / Evropa ×“, „+ Přidat stát“; druhý řádek štítky „Jihomoravský Kraj / Česká Republika ×“ a „Zlínský Kraj / Česká Republika ×“, „+ Přidat lokalitu“.
- „Kde hledáte uchazeče *“: vybraná volba „Podle lokalit výkonu práce“. „Vybrané lokality a okolí“: dvě karty „Jihomoravský Kraj / Česká Republika“ a „Zlínský Kraj / Česká Republika“, každá s teal přepínačem (zapnuto).

## Uživatelský průběh (kroky)
1. V Nové nabídce klik na select „Kde se práce vykonává ( místo práce ) *“ („- Vyberte místo práce -“) → otevře se modál „Kde se práce vykonává“ se třemi volbami.
2. Volba „Práce na pravidelném pracovišti“ → formulář zobrazí „Ulice a číslo *“ (země + adresa), checkbox „V inzerátu nezobrazovat celou adresu“ (jen VIP), přepínač „Možnost práce z domova“ (po zapnutí radio částečná/plná práce z domova) a přepínač „Částečně vyžaduje cestování / práci s klienty v terénu“.
3. Volba „Práce z domova“ → formulář zobrazí jen výběr „Práce z domova“, adresa se nezadává.
4. Volba „Práce vyžaduje cestování“ → formulář zobrazí „Kam bude uchazeč cestovat / Kde bude pracovat s klienty *“ s tlačítky „+ Přidat stát“ a „+ Přidat lokalitu“.
5. Klik „+ Přidat stát“ → modál „Přidat stát“ se seznamem zemí a vyhledáváním → výběr státu → potvrzovací karta „Přejete si přidat tento stát?“ s varováním „Podřízené administrativní celky budou smazány“ a výčtem dotčených celků → „Zrušit“ (zpět) nebo „Přidat“ (přidá štítek státu; podřízené celky smaže).
6. Klik „+ Přidat lokalitu“ → modál „Přidat lokalitu“ → výběr země (select s vlajkou) + seznam lokalit (nebo vyhledávání výrazem, např. „Plaňany“) → výběr lokality → potvrzení „Přejete si přidat tuto lokalitu?“ s varováním „Nadřazený administrativní celek bude smazán“ → Zrušit / Přidat.
7. Přidáním států/lokalit se vytvoří štítky s křížkem (X) v oddíle „Kam bude uchazeč cestovat…“; klik na X → odebrání.
8. Uživatel zvolí v „Kde hledáte uchazeče *“ buď „V okolí "místa časté docházky"“ → zadá adresu (země + adresa, placeholder Kaprova 14, Praha1) a případně zaškrtne „V inzerátu nezobrazovat celou adresu…“; nebo „Podle lokalit výkonu práce“ → zobrazí se „Vybrané lokality a okolí“ se seznamem lokalit a přepínači pro zapnutí/vypnutí jednotlivých lokalit (příklad 1: Česká Republika; příklad 2: Jihomoravský Kraj, Zlínský Kraj – obě zapnuté).
9. Uživatel pokračuje další sekcí (Popis nabídky).

## Formuláře, pole a tabulky
| Prvek | Label / text | Typ / pravidla |
|---|---|---|
| Místo práce | „Kde se práce vykonává ( místo práce ) *“ | povinný select; otevírá modál se 3 volbami |
| Volby místa | Práce na pravidelném pracovišti / Práce z domova / Práce vyžaduje cestování | karty s ikonou, názvem a popisem „např. …“ |
| Adresa (pravidelné pracoviště) | „Ulice a číslo *“ | země + adresa; povinné; X pro vymazání |
| Skrytí adresy | „V inzerátu nezobrazovat celou adresu (ulice a č.p. nebude viditelná)“ | checkbox; „Pouze pro VIP členství“ |
| Práce z domova | „Možnost práce z domova“ | toggle; po zapnutí radio „Možnost částečné práce z domova“ / „Možnost plné práce z domova“ |
| Cestování | „Částečně vyžaduje cestování / práci s klienty v terénu“ | samostatný toggle |
| Kam cestovat | „Kam bude uchazeč cestovat / Kde bude pracovat s klienty *“ | štítky zemí a lokalit s X; „+ Přidat stát“, „+ Přidat lokalitu“ |
| Kde hledáte uchazeče | „Kde hledáte uchazeče *“ („Lokalita/y kde se budou zobrazovat nabídky práce“) | dvě karty voleb: „V okolí "místa časté docházky"“ / „Podle lokalit výkonu práce“ |
| Adresa (v okolí) | „Adresa“ | země + adresa (placeholder „Kaprova 14, Praha1“); checkbox „V inzerátu nezobrazovat celou adresu (zobrazí se pouze město nebo jeho čtvrť) ???“ |
| Vybrané lokality | „Vybrané lokality a okolí“ | karty lokalit s přepínačem (zapnout/vypnout) |

## Pravidla a validace
- Pole Kde se práce vykonává je povinné.
- U pravidelného pracoviště je povinná adresa (ulice a číslo).
- U cestování lze kombinovat státy a lokality; systém doplňuje podřízené administrativní celky.
- Při přidání státu se smažou podřízené administrativní celky (varování v potvrzení); při přidání lokality se smaže nadřazený administrativní celek (varování v potvrzení).
- Volba Kde hledáte uchazeče určuje, kde se nabídka zobrazí – buď v okolí adresy, nebo podle vybraných lokalit (s přepínači pro jednotlivé lokality).
- Validace musí hlídat vazby země → kraj → okres a mazání podřízených celků při změně (poznámka pro vývoj).
- Skrytí celé adresy jen pro VIP členství (pravidelné pracoviště); u „v okolí“ checkbox skrytí adresy s poznámkou ??? (mockup).

## Navigace a vazby
- Sekce Nové nabídky; související `Nová nabídka – stránka`, `Náhled nabídky` (zobrazuje řádky podle zvoleného typu práce – viz náhled: Typ práce + Místo pracoviště / Lokality výkonu práce + Výjezdní místo / „Z domova“), `Inzerce`.
- Modály: „Kde se práce vykonává“ (výběr), „Přidat stát“, „Přidat lokalitu“ a jejich potvrzení.
- Poznámka: modul místa práce je stejný jako na veřejné části (Public).

## Data a entity
Nabídka: typ místa práce (pravidelné pracoviště / z domova / vyžaduje cestování), adresa (země, ulice a číslo, skrytí adresy, VIP příznak), možnost práce z domova (částečná/plná), částečné cestování (bool), cestovní státy a lokality (administrativní celky země → kraj → okres), volba „Kde hledáte uchazeče“ (v okolí adresy / podle lokalit), adresa místa časté docházky, seznam vybraných lokalit a jejich přepínače.

## Obrázky (co na nich skutečně je)
1. **Kde se práce vykonává – prázdný výběr** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/kdp-default.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-default.png
   Prázdný select „Kde se práce vykonává ( místo práce ) *“ s „- Vyberte místo práce -“. Potvrzuje text.
2. **Okno s výběrem místa práce** – `…/2026-11/kdp-vyber.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-vyber.png
   Modál „Kde se práce vykonává“ se 3 kartami (Práce na pravidelném pracovišti / Práce z domova / Práce vyžaduje cestování) s popisy „např.“ a červenou poznámkou o možnosti přidat práci z domova/cestování. Potvrzuje text.
3. **Práce na pravidelném pracovišti** – `…/2026-11/kdp-pravidelne.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-pravidelne.png
   Select s „Práce na pravidelném pracovišti“, „Ulice a číslo *“ s vlajkou ČR a adresou „Norská 562/17, Praha 4“ (X), checkbox „V inzerátu nezobrazovat celou adresu… Pouze pro VIP členství“, toggle „Možnost práce z domova“ (zapnutý) s radio „Možnost částečné práce z domova“ (vybraná) / „Možnost plné práce z domova“, toggle „Částečně vyžaduje cestování / práci s klienty v terénu“ (vypnutý). Potvrzuje text.
4. **Práce z domova** – `…/2026-11/kdp-domov.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-domov.png
   Select „Práce z domova“ s popisem „např. Programátor, Copywriter, Virtuální asistentka atp.“, bez adresy. Potvrzuje text.
5. **Práce s cestováním – kam bude uchazeč cestovat** – `…/2026-11/kdp-cestovani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-cestovani.png
   Select „Práce vyžaduje cestování“, oddíl „Kam bude uchazeč cestovat / Kde bude pracovat s klienty *“ s tlačítky „+ Přidat stát“ a „+ Přidat lokalitu“ (prázdné). Potvrzuje text.
6. **Přidat stát – seznam** – `…/2026-11/kdp-pridat-stat-seznam.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-pridat-stat-seznam.png
   Modál „Přidat stát“: vyhledávací pole, seznam států (Česká Republika, Albánie, Belgie, Dánsko, Etiopie, Francie). Potvrzuje text.
7. **Přidat stát – potvrzení** – `…/2026-11/kdp-pridat-stat-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-pridat-stat-potvrzeni.png
   „Přejete si přidat tento stát?“, karta „Česká Republika / Evropa“, „Podřízené administrativní celky budou smazány“, štítky „Kolín / Středočeský Kraj“, „Nymburk / Středočeský Kraj“, tlačítka Zrušit / Přidat. Potvrzuje text.
8. **Přidat lokalitu – seznam** – `…/2026-11/kdp-pridat-lokalitu-seznam.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-pridat-lokalitu-seznam.png
   Modál „Přidat lokalitu“: select země s vlajkou, seznam „Kolín / Středočeský kraj“, „Kolinec / Okres Klatovy, Plzeňský Kraj“, „Okres Kolín / Středočeský Kraj“. Potvrzuje text.
9. **Přidat lokalitu – vyhledávání** – `…/2026-11/kdp-pridat-lokalitu-hledani.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-pridat-lokalitu-hledani.png
   Select země + vyhledávací pole se zadávaným výrazem „Plaňa…“; výsledky „Plaňany / Okres Kolín, Středočeský Kraj“, „Planá nad Lužnicí / Okres Tábor, Jihočeský Kraj“. Potvrzuje text (text uvádí Plaňany).
10. **Přidat lokalitu – potvrzení** – `…/2026-11/kdp-pridat-lokalitu-potvrzeni.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-pridat-lokalitu-potvrzeni.png
    „Přejete si přidat tuto lokalitu?“, karta „Kolín / Středočeský Kraj“, „Nadřazený administrativní celek bude smazán“, „Česká Republika / Evropa“, Zrušit / Přidat. Potvrzuje text.
11. **Kde hledáte uchazeče – v okolí místa časté docházky** – `…/2026-11/kdp-v-okoli.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-v-okoli.png
    Select cestování, štítek „Česká Republika / Evropa ×“, + Přidat stát / + Přidat lokalitu, oddíl „Kde hledáte uchazeče *“ s vybranou volbou „V okolí "místa časté docházky"“ a nevybranou „Podle lokalit výkonu práce“, pole Adresa (Česká Republika, placeholder Kaprova 14, Praha1), checkbox „V inzerátu nezobrazovat celou adresu (zobrazí se pouze město nebo jeho čtvrť) ???“, šedé nápovědné řádky (Řidič zde často vyzvedává a vrací vozidlo / Místo častého návratu / Obchodní zástupce často dojíždí na školení/vyzvánění). Potvrzuje text a přidává mockup poznámky „???“ a šedé příklady.
12. **Kde hledáte uchazeče – podle lokalit, příklad 1** – `…/2026-11/kdp-podle-lokalit-1.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-podle-lokalit-1.png
    Štítek „Rakousko / Evropa ×“ v „Kam bude uchazeč cestovat…“, vybraná volba „Podle lokalit výkonu práce“, „Vybrané lokality a okolí“ s kartou „Česká Republika / Evropa“ a toggle. Potvrzuje text (příklad 1: Rakousko + Česká Republika).
13. **Kde hledáte uchazeče – podle lokalit, příklad 2** – `…/2026-11/kdp-podle-lokalit-2.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/kdp-podle-lokalit-2.png
    Štítek „Rakousko / Evropa ×“, štítky „Jihomoravský Kraj / Česká Republika ×“ a „Zlínský Kraj / Česká Republika ×“, vybraná volba „Podle lokalit výkonu práce“, „Vybrané lokality a okolí“ s kartami Jihomoravský Kraj a Zlínský Kraj s teal toggly (zapnuté). Potvrzuje text.

## Rozpory a otevřené otázky
- V obr. 11 je text checkboxu s „???“ („zobrazí se pouze město nebo jeho čtvrť) ???“) – nedokončené zadání.
- V obr. 11 jsou šedé nápovědné řádky (Řidič/Místo častého návratu/Obchodní zástupce…) nejasné – vypadají jako vysvětlivky/placeholder, ne finální volby.
- V příkladu 1 (obr. 12) je v „Kam bude uchazeč cestovat“ Rakousko, ale ve „Vybrané lokality a okolí“ Česká Republika (text to tak popisuje jako „vybraný stát Rakousko a lokalita Česká Republika“) – může být mockup nekonzistence.
- Text u „V okolí místa časté docházky“ říká „Volitelně lze skrýt přesnou adresu v inzerátu“; screenshot má checkbox s otazníky a odlišnou formulací než u pravidelného pracoviště („celou adresu“ vs „celou adresu (zobrazí se pouze město nebo jeho čtvrť)“).
- V obr. 13 jsou u „Vybrané lokality a okolí“ zobrazeny jen Jihomoravský a Zlínský kraj, přestože stát Rakousko je nahoře – Rakousko se v seznamu vybraných lokalit neobjevuje; není jasné, zda stát bez lokalit nestačí.
- Modul místa práce je „stejný jako na veřejné části“ – na této stránce není popsáno, jak přesně se přebírá.

## Poznámka pro kroková vizualizace
- `Nová nabídka – Kde se práce vykonává (prázdné)` → klik select → `Modál Kde se práce vykonává (3 volby)`.
- `Modál` → `Práce na pravidelném pracovišti` → `Formulář: Ulice a číslo * + checkbox VIP + toggle Práce z domova (částečná/plná) + toggle Částečné cestování`.
- `Modál` → `Práce z domova` → `Formulář: jen výběr Práce z domova (bez adresy)`.
- `Modál` → `Práce vyžaduje cestování` → `Kam bude uchazeč cestovat …` → `+ Přidat stát` → `Modál Přidat stát (seznam)` → výběr → `Potvrzení Přejete si přidat tento stát? (varování: podřízené celky smazány)` → Přidat → `Štítek státu ×`.
- `+ Přidat lokalitu` → `Modál Přidat lokalitu (seznam / vyhledávání)` → výběr → `Potvrzení Přejete si přidat tuto lokalitu? (varování: nadřazený celek smazán)` → Přidat → `Štítek lokality ×`.
- `Kde hledáte uchazeče *` → `V okolí "místa časté docházky"` → `Adresa + checkbox skrytí adresy` ; nebo `Podle lokalit výkonu práce` → `Vybrané lokality a okolí (karty s toggly)`.
- `Krok potvrzení` → Zrušit → návrat do seznamu; Přidat → zpět do formuláře se štítkem.

## Tooling potřeba v Atrium
- Conditional field engine podle tří typů místa práce (pravidelné / domov / cestování) + dynamické toggly a radio volby.
- Hierarchický administrativní číselník (stát → kraj → okres → lokalita) s vyhledáváním, výběrem země, štítky a potvrzovacím dialogem o mazání podřízených/nadřazených celků.
- Adresní komponenta se selectem země + našeptávačem adresy a checkboxem skrytí adresy vázaným na VIP členství.
- Volba „Kde hledáte uchazeče“ jako dvě velké karty a seznam „Vybrané lokality a okolí“ s per-lokalita toggly.
- Unikátní UI pattern: potvrzovací dialog se seznamem dotčených administrativních celků.
