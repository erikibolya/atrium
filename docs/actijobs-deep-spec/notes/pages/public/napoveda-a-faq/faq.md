# FAQ

- **ID:** `public/napoveda-a-faq/faq`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/napoveda-a-faq/page/faq
- **Důvěryhodnost:** nízká (jde o automaticky generovaný „screen-spec“ z Balsamiq mockupu bez dostupného textu i bez obrázku; obsah obrazovky je jen odhadovaný, stránka sama přiznává otevřené otázky)

## Shrnutí
Stránka má specifikovat obrazovku **FAQ / nápovědy** v portálu ActiJobs (časté dotazy). Reálný text dokumentu ani popis mockupu „New Mockup 1“ ale chybí, takže konkrétní obsah, komponenty a chování nelze ověřit. Jde o screen-spec aktuálního stavu (stav: current, zdroj: bmpr / Balsamiq) bez PDF stran a bez obrázků.

## Aktéři a oprávnění
- Pravděpodobně veřejná/nepřihlášená i přihlášená část portálu (nápověda/FAQ), ale není to v zadání výslovně potvrzeno.
- Oprávnění, role firem/admina ani omezení nejsou popsány.

## Obrazovky a stavy
### Stav 1 – FAQ (dle rámcového popisu, nedoloženo screenshotem)
- **Žádný obrázek.** Popis vychází pouze z AI shrnutí / seznamů komponent:
  - **Nadpis stránky** (Title, 40 %) – název obrazovky FAQ obvykle vyžaduje nadpis, ale text z mockupu není dostupný.
  - **Seznam dotazů a odpovědí** (Paragraph, 40 %) – odstavce s dotazy a odpověďmi.
  - **Vyhledávání v nápovědě (pravděpodobné)** – označeno jako pravděpodobné, nikoli potvrzené.
- Stavy uvedené v dossieru: `empty`, `loading`, `error` – bez jakéhokoli popisu jejich vzhledu nebo chování.
- Layout, barvy, hlavička/patička, modaly: neznámé (v mockupu „New Mockup 1“ nebyl text dostupný).

## Uživatelský průběh (kroky)
1. Uživatel otevře **FAQ / nápovědu** → systém zobrazí nadpis stránky a seznam dotazů a odpovědí (pravděpodobně) → uživatel čte odpovědi.
2. (Pravděpodobné, neověřené) Uživatel zadá dotaz do vyhledávání v nápovědě → systém filtruje dotazy/odpovědě → zobrazí výsledky.
3. Stavy `empty` / `loading` / `error`: při načítání, bez výsledků, při chybě – konkrétní reakce systému nejsou specifikovány.
4. Validace, modaly, větve pro nepřihlášeného vs. přihlášeného: nejsou popsány.

## Formuláře, pole a tabulky
- Žádná pole nejsou doložena.
- Možné (nepotvrzené) prvky: vyhledávací pole v nápovědě, seznam/akordeon dotazů a odpovědí, nadpis stránky.
- Není jasné, zda FAQ obsahuje vyhledávání, filtrování nebo kategorie (uvedeno mezi otevřenými otázkami).

## Pravidla a validace
- Žádná business pravidla nejsou v zadání dostupná (text dokumentu chybí).
- Není znám zdroj dat dotazů (statický obsah vs. CMS).

## Navigace a vazby
- Kontext: kniha **Nápověda a FAQ**, modul Nápověda a FAQ, shelf public.
- Příbuzná stránka ve stejné knize: **Nápověda** (`public/napoveda-a-faq/napoveda`) – ta ale popisuje ceník členství a ActiBony, ne tuto FAQ obrazovku.
- Žádné odkazy na obrazovce nejsou v dossieru uvedeny.

## Data a entity
- **FAQ dotaz / odpověď** (pravděpodobně): text dotazu, text odpovědi, případně kategorie.
- Zdroj a správa obsahu (statický vs. CMS) nejsou známy.

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky (0 obrázků, žádný contact sheet). Dossier zmiňuje existenci jednoho aktivního Balsamiq mockupu „New Mockup 1“, ale ten není v dostupných podkladech jako obrázek a jeho text není dostupný.

## Rozpory a otevřené otázky
- Dossier sám uvádí: „Chybí text dokumentu i popis mockupu New Mockup 1 – nelze ověřit konkrétní komponenty.“
- Není jasné, zda FAQ obsahuje vyhledávání, filtrování nebo kategorie.
- Není znám zdroj dat dotazů (statický obsah vs. CMS).
- Komponenty jsou označeny jen pravděpodobnostmi (40 %) – nelze je brát jako potvrzené UI.
- Není znám vztah mezi stránkou „FAQ“ a stránkou „Nápověda“ (ta řeší ceník/ActiBony) – možná dvě různé části jedné nápovědní sekce.
- Chybí popis stavů empty/loading/error a veškerá oprávnění.

## Poznámka pro krokovou vizualizaci
- Jediný obhajitelný uzel: `FAQ (spec neúplná – chybí text i mockup)`; hrany nelze spolehlivě určit.
- Eventuálně hypotetická větev `FAQ → (pravděpodobné) Vyhledávání v nápovědě → Výsledky`, ale nutno označit jako neověřené.
- Doporučeno v diagramu zobrazit jako šedý/neúplný uzel s odkazem na otevřené otázky, ne jako hotový flow.

## Tooling potřeba v Atrium
- Evidence „screen-spec bez obsahu“ (placeholder uzel s důvěryhodností nízká a seznamem otevřených otázek).
- Schopnost vést gap-list (chybějící text mockupu, neznámé stavy, zdroj dat) a párovat s budoucím doplněním.
- Označení pravděpodobnostních komponent (Title/Paragraph 40 %) aby nebyly zaměněny za potvrzené UI.
