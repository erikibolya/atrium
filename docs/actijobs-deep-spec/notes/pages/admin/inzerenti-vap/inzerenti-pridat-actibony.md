# Inzerenti – Přidat ActiBony

- **ID:** `admin/inzerenti-vap/inzerenti-pridat-actibony`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/inzerenti-pridat-actibony
- **Důvěryhodnost:** střední – 4 mockupy pokrývají tok (výběr země → formulář → potvrzení → hotovo) a text je popisuje, ale mockupy obsahují dvě zjevné chyby: formulář ukazuje 0 AB, potvrzení pracuje s 5 000 AB; výsledková obrazovka omylem zobrazuje „Členství o 183 dní“ z akce Prodloužit služby. Chybí chybový/validační stav.

## Shrnutí
Hromadné přidání ActiBonů inzerentům z vybrané země, otevírané z menu Hromadné akce (modal Možnosti) položkou „Přidat ActiBony“. Administrátor nejprve vybere zemi (Česká republika – CZK, Slovensko – EUR), poté zadá počet ActiBonů (AB) a povinný důvod, potvrdí souhrn s upozorněním na informační e-mail a dostane výsledkovou obrazovku. Země určuje měnu, ve které se ActiBony připisují.

## Aktéři a oprávnění
- **Přihlášený administrátor** – vybírá zemi, zadává počet a důvod, potvrzuje.
- **Inzerenti z vybrané země** – příjemci ActiBonů a informačního e-mailu.
- **Nepřihlášený** – bez přístupu.

## Obrazovky a stavy
Modální okno „Přidat ActiBony“ (bílé, zaoblené rohy, teal kruhové X vpravo nahoře, světle šedá patička s tlačítky).

1. **Výběr země** (obr. 1)
   - Titulek „Přidat ActiBony“; podtitul/sekce „Přidat inzerentům ze země“.
   - Dva řádky (volby) s vlajkovou ikonou v rámečku: „**Česká Republika**“ / „CZK - Česká Koruna“; „**Slovensko**“ / „EUR - Euro“.
   - Dole jediné široké bílé tlačítko „Zpět“ (teal text); žádné tlačítko Pokračovat (výběr země je zřejmě kliknutím na řádek).
2. **Formulář** (obr. 2)
   - „Země“ – dropdown s vlajkou, vybranou „Česká Republika / CZK - Česká Koruna“ a šipkou dolů.
   - „Počet ActiBonů *“ – číselný input s hodnotou `0` a suffixem „AB“.
   - „Důvod *“ – textarea s placeholderem „Napiš důvod“.
   - Dole „Zpět“ (bílé) a „Pokračovat“ (teal).
3. **Potvrzení** (obr. 3)
   - „Opravdu si přejete všem inzerentům z České Republiky přidat 5 000 ActiBonů ?“
   - Bordó „Bude odeslán informační email“.
   - Blok „Důvod přidání ActiBonů:“ + text „Dárek od společnosti ActiUnit :)“.
   - Dole „Zpět“ / „Přidat“ (teal).
   - Pozn.: potvrzení pracuje s 5 000 AB, i když formulář ukazoval 0 AB.
4. **Hotovo** (obr. 4)
   - Zelený check v kruhu; „Všem inzerentům bylo úspěšně přidáno 5 000 AB“; pod tím chybně „**Členství o 183 dní**“ (text patří k akci Prodloužit služby); dole teal „Ok“.

## Uživatelský průběh (kroky)
1. Admin v menu Hromadné akce klikne „Přidat ActiBony“ → otevře se dialog „Přidat ActiBony – Přidat inzerentům ze země“ se dvěma možnostmi (Česká Republika, Slovensko) a tlačítkem Zpět (obr. 1).
2. Admin klikne na řádek země → přejde na formulář se vybranou zemí → zadá „Počet ActiBonů *“ (AB) a „Důvod *“ → „Pokračovat“ (obr. 2).
3. Systém zobrazí potvrzení „Opravdu si přejete všem inzerentům z České Republiky přidat N ActiBonů ?“ + „Bude odeslán informační email“ + důvod → „Přidat“ (obr. 3).
4. Systém zobrazí hotovo „Všem inzerentům bylo úspěšně přidáno N AB“ (+ chybně Členství o 183 dní) → „Ok“ (obr. 4).
5. „Zpět“ ve formuláři → zpět na výběr země; „Zpět“ v potvrzení → zpět na formulář; X → zavření modalu.
- **Chybí:** validace prázdného počtu/důvodu (pole jsou označená * povinná, ale chybová hláška není doložena), validace nuly/záporného čísla, chování při nevybrané zemi.

## Formuláře, pole a tabulky
- **Výběr země:** dvě volby (vlajka + název země + měna): Česká Republika (CZK - Česká Koruna), Slovensko (EUR - Euro); tlačítko Zpět.
- **Země:** dropdown (stejné dvě možnosti s vlajkou a měnou).
- **Počet ActiBonů \*:** číselný vstup, jednotka „AB“.
- **Důvod \*:** textarea, placeholder „Napiš důvod“.
- **Potvrzení:** otázka s počtem a zemí, upozornění na informační e-mail, „Důvod přidání ActiBonů:“ + text; Zpět / Přidat.
- **Hotovo:** check, text s počtem AB, (chybně) Členství o 183 dní, Ok.

## Pravidla a validace
- Země určuje měnu, ve které se ActiBony připisují (CZK pro Českou republiku, EUR pro Slovensko).
- Počet ActiBonů a důvod jsou povinné (hvězdička; bez doložené chybové hlášky).
- Po potvrzení se odesílá informační e-mail všem inzerentům z vybrané země.
- Akce je hromadná nad všemi inzerenty vybrané země (ne nad jednotlivcem).
- Částka se připíše jako AB (ActiBony) příjemcům; transakce se pravděpodobně propíše do historie ActiBonů (vazba na Detail inzerenta – ActiBony, na této stránce explicitně ne).

## Navigace a vazby
- Otevírá se z **Inzerenti – Hromadné akce** (modal Možnosti) položkou „Přidat ActiBony“.
- Související: **Inzerenti – Hromadné akce**, **Inzerenti – Prodloužit služby**, **Inzerenti – Výpis**.
- Po „Ok“ → zpět na výpis / menu (není na screenshotu).

## Data a entity
- **Země:** Česká Republika (CZK), Slovensko (EUR).
- **ActiBony:** počet AB, důvod přidání, měna podle země.
- **Příjemci:** všichni inzerenti z vybrané země.
- **Notifikace:** informační e-mail všem inzerentům z vybrané země.

## Obrázky (co na nich skutečně je)
Soubory v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/`, URL `https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/<soubor>`.
1. **Přidat ActiBony – výběr země** – `inzr-actibony-01-zeme.png` – modal „Přidat ActiBony“, „Přidat inzerentům ze země“, dva řádky s vlajkami: Česká Republika / CZK - Česká Koruna, Slovensko / EUR - Euro; dole Zpět. Potvrzuje text.
2. **Přidat ActiBony – formulář** – `inzr-actibony-02-formular.png` – Země dropdown (Česká Republika / CZK - Česká Koruna), Počet ActiBonů * = 0 AB, Důvod * (placeholder „Napiš důvod“), Zpět / Pokračovat. Potvrzuje text (včetně hodnoty 0 AB).
3. **Přidat ActiBony – potvrzení** – `inzr-actibony-03-potvrzeni.png` – „Opravdu si přejete všem inzerentům z České Republiky přidat 5 000 ActiBonů ?“, „Bude odeslán informační email“, „Důvod přidání ActiBonů: Dárek od společnosti ActiUnit :)“, Zpět / Přidat. **Rozchází se s obr. 2** – potvrzení zobrazuje 5 000 AB, ačkoli formulář měl 0 AB.
4. **Přidat ActiBony – hotovo** – `inzr-actibony-04-hotovo.png` – check, „Všem inzerentům bylo úspěšně přidáno 5 000 AB“, „Členství o 183 dní“ (chyba – patří k Prodloužit služby), Ok. **Rozchází se** s textem stránky (text tuto chybu přiznává v Poznámce).

## Rozpory a otevřené otázky
- **0 AB ve formuláři vs 5 000 AB v potvrzení/hotovo** – mockup nekonzistence (přiznáno v Poznámce).
- **Hotovo zobrazuje „Členství o 183 dní“** – omylem převzato z Prodloužit služby (přiznáno v Poznámce); správně by výsledek neměl mít řádek o členství.
- **Chybí validační stav** (prázdný počet, 0, nečíselná hodnota, prázdný důvod) a chybí stav „žádní inzerenti v zemi“.
- **Měna vs AB:** text říká, že země určuje měnu, ve které se ActiBony připisují; screenshoty zobrazují jen jednotku „AB“ a částku bez měnového symbolu – není jasné, jak se měna projeví v UI (přepočet 1 AB = 1 CZK/EUR?).
- **Slovenská větev není nakreslená** (žádný screenshot s EUR/ Slovenskem ve formuláři/potvrzení).
- **Terminologie:** „Česká Republika“ (velké R) vs „České Republiky“ v potvrzení (2. pád) vs jinde „Česká republika“.
- **Co se stane po Ok** a zda se transakce propíše všem inzerentům (včetně neověřených/nedokončených) není na stránce vysvětleno.

## Poznámka pro krokovou vizualizaci
- `Hromadné akce → Modal Možnosti` → klik `Přidat ActiBony` → `Dialog Přidat ActiBony – výběr země` (2 řádky s vlajkou a měnou + Zpět).
- `Výběr země` → klik `Česká Republika` (nebo `Slovensko`) → `Formulář (Země dropdown, Počet ActiBonů * [AB], Důvod *)` → `Pokračovat`.
- `Formulář` → validace (chybí mockup – místo pro chybový stav) → `Potvrzení (Opravdu si přejete všem inzerentům z <země> přidat <N> ActiBonů? + Bude odeslán informační email + Důvod přidání ActiBonů)` → `Přidat`.
- `Potvrzení` → `Hotovo (Všem inzerentům bylo úspěšně přidáno <N> AB)` → `Ok`.
- Zpět-hrany: Potvrzení → Zpět → Formulář; Formulář → Zpět → Výběr země; X → Modal Možnosti.
- Efekt: připsání AB všem inzerentům vybrané země + informační e-mail (měna CZK/EUR podle země).

## Tooling potřeba v Atrium
- Multi-step modal wizard: krok výběru země (karty/řádky s vlajkou a měnou) → formulář (dropdown země, číselný input s jednotkou AB, textarea důvodu) → potvrzení s rekapitulací → výsledek s check ikonou.
- Podmíněná měna podle země (CZK/EUR) a model hromadné akce nad skupinou inzerentů podle země.
- Zviditelnění mockup nekonzistencí (0 vs 5 000 AB, chybný řádek Členství) v datech, aby se nepřevzaly jako pravidlo.
