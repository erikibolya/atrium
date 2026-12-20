# Detail inzerenta – Členství

- **ID:** `admin/inzerenti-vap/detail-inzerenta-clenstvi`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerenti-vap/page/detail-inzerenta-clenstvi
- **Důvěryhodnost:** nízká – stránka je jen placeholdera čeká na dodání mockupů („soubor 02. - Detail - Členství nebyl dodán“); 0 obrázků. Lze použít jen jako seznam toho, co má obrazovka obsahovat, ne jako popis skutečného UI.

## Shrnutí
Stránka popisuje zamýšlený tab „Členství“ v detailu inzerenta: má zobrazovat stav a historii členství inzerenta a umožňovat členství upravit. Otevírá se z detailu inzerenta nebo z menu Možnosti (položka Členství). Žádná obrazovka ani mockup ale v podkladech není – jde o otevřené místo v zadání.

## Aktéři a oprávnění
- **Přihlášený administrátor** – měl by vidět stav a historii členství a upravovat/prodlužovat členství (z textu vyplývá, že obrazovka patří do admin detailu inzerenta; konkrétní oprávnění nejsou doložena).
- **Inzerent** – subjekt členství.
- **Nepřihlášený** – bez přístupu.
- Pozn.: dle stránky Možnosti inzerenta je položka Členství nedostupná (šedá) u stavů Neověřený / Nepodařilo se ověřit („Možné až po ověření identity“) a u Nedokončené registrace („Možné až po dokončení registrace“).

## Obrazovky a stavy
- **Očekávaný tab „Členství“** (bez screenshotu): přehled aktuálního členství a jeho platnosti, historie změn členství, formulář pro úpravu nebo prodloužení členství, potvrzovací a výsledkové obrazovky.
- **Skutečný stav podkladu:** v sekci „Stav“ stojí „Podklad pro tuto obrazovku zatím není k dispozici (soubor 02. - Detail - Členství nebyl dodán). Stránka bude doplněna po dodání mockupů.“
- Žádné obrázky (0), žádný contact sheet.

## Uživatelský průběh (kroky)
Známo jen z textu (bez obrazovek):
1. Admin otevře detail inzerenta (ze výpisu klikem na kartu) → tlačítko „⋯ Možnosti“ → položka „Členství“ (nebo přímo šipka » u řádku Členství v kartě detailu) → otevře se tab Členství (chování neověřeno).
2. Tab má zobrazit přehled aktuálního členství a jeho platnosti.
3. Tab má zobrazit historii změn členství.
4. Admin má mít možnost přes formulář členství upravit nebo prodloužit → potvrzovací obrazovka → výsledková obrazovka (vše jen zamýšlené, bez detailů).
- Všechny dílčí kroky (validace, potvrzení, chybové stavy) jsou nedoložené.

## Formuláře, pole a tabulky
- **Přehled členství:** aktuální členství + platnost (labely/hodnoty neznámé; v detailu inzerenta je vidět hodnota „PREMIUM“ / „Žádné“).
- **Historie změn členství:** sloupce/obsah neznámé.
- **Formulář pro úpravu nebo prodloužení členství:** pole, typy hodnot, validace neznámé.
- **Potvrzovací a výsledková obrazovka:** obsah neznámý.

## Pravidla a validace
- Žádná konkrétní pravidla nejsou na stránce uvedena (jen že členství lze upravit/prodloužit přes formulář).
- Z jiných stránek kontext: v detailu inzerenta je stav členství „PREMIUM“ / „Žádné“ s odkazem » na tab Členství; hromadné prodloužení členství řeší samostatná stránka Inzerenti – Prodloužit služby (přičtení dní k členství i inzerci).

## Navigace a vazby
- Otevírá se z **Detail inzerenta – Stavy** (řádek Členství » nebo tab) nebo z menu **Možnosti inzerenta** (položka Členství).
- Související: **Detail inzerenta – Stavy**, **Možnosti inzerenta**.
- Návrat zpět na detail inzerenta (předpoklad, ne doloženo).

## Data a entity
- **Členství inzerenta:** aktuální typ/úroveň (v detailu vidět PREMIUM / Žádné), platnost, historie změn (datum, změna, kdo – nedoloženo).
- **Úprava/prodloužení členství:** formulářové akce (nedoloženo).

## Obrázky (co na nich skutečně je)
- Žádné obrázky (0). Stránka nemá screenshot ani contact sheet; v dossieru není žádná položka „Obrázky na stránce“.

## Rozpory a otevřené otázky
- **Chybí celá obrazovka** – „soubor 02. - Detail - Členství nebyl dodán“; jde o největší mezeru této stránky.
- Nevíme: jak vypadá přehled členství a platnost, jak je řešená historie změn, jaká pole má formulář úpravy/prodloužení, jaké jsou validace, potvrzení, výsledkové obrazovky a chybové stavy.
- Není jasné, zda je tab Členství jen pro čtení, nebo zda umožňuje i ruční změnu typu členství (nejen prodloužení).
- Není doloženo, zda se úprava členství liší podle stavu účtu (ověřený vs ostatní) – menu Možnosti ukazuje Členství nedostupné u neověřených stavů, ale nebylo to ověřeno na samotné obrazovce.
- Není vazba na stránku „Detail inzerenta – Fakturační údaje“ (zmíněná v Souvisejících na stránce Stavy), která v batchi není.

## Poznámka pro krokovou vizualizaci
- `Detail inzerenta – <stav>` → klik `Členství` (v kartě řádek „Členství“ » nebo `⋯ Možnosti` → `Členství`) → `Tab Členství` [obrazovka chybí – placeholder uzel].
- Navrhované poduzly pouze podle seznamu „Co bude potřeba doložit“ (označit jako neověřené): `Přehled členství + platnost`, `Historie změn členství`, `Formulář úpravy/prodloužení členství` → `Potvrzení` → `Výsledek`.
- Hrana omezení: z `Možnosti` u stavu Neověřený / Nepodařilo se ověřit / Nedokončená registrace je položka Členství nedostupná (šedá s poznámkou).

## Tooling potřeba v Atrium
- Místo pro obrazovku „Tab Členství“ označené jako „čeká na podklad / mockup“ (gap), se seznamem očekávaných komponent (přehled + platnost, historie změn, formulář úpravy/prodloužení, potvrzení, výsledek).
- Vazba na řádek Členství v detailu inzerenta a na položku menu Možnosti (včetně disabled stavu podle stavu účtu).
- Datový model členství (typ/úroveň, platnost, historie) připravený k doplnění.
