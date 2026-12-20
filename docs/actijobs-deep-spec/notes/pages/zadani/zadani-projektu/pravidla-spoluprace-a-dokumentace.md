# Pravidla spolupráce a dokumentace

- **ID:** `zadani/zadani-projektu/pravidla-spoluprace-a-dokumentace`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/zadani-projektu/page/pravidla-spoluprace-a-dokumentace
- **Důvěryhodnost:** vysoká – čistě textová procesní stránka (kapitola 3), bez screenshotů; popisuje pravidla práce s dokumentací a nástrojem AiDevBoard, ne UI aplikace.

## Shrnutí
Procesní pravidla projektu: fázi po fázi postupovat podle plánu a opravovat codebase včetně testů (unit, integrační, E2E); BookStack je dokumentace stránek i celých procesů a je potřeba projít všechny odkázané podklady včetně obrázků; otázky klást přes OpenCode UI s uzavřenými možnostmi; zřídit přehledový web **AiDevBoard** (devboard.vpn.actijobs.com) pro vizualizaci hotových funkcí a požadavků.

## Aktéři a oprávnění
- Čtenář dokumentace / vývojář / AI agent; není to obrazovka ActiJobs.
- AiDevBoard je samostatná plánovaná aplikace (veřejný GitHub), ne součást runtime ActiJobs.

## Obrazovky a stavy
- Žádné screenshoty.
- Kapitoly: `3.1 Plán a kvalita`, `3.2 BookStack a flow diagramy`, `3.3 Způsob kladení otázek`, `3.4 AiDevBoard`.

## Uživatelský průběh (kroky)
Procesní tok (nejde o UI tok aplikace):
1. Z kompletního popisu projektu (shelve Business, Public, Admin) vytvořit plán postupu fázi po fázi.
2. Podle výsledného plánu opravovat aktuální codebase; součástí jsou testy – unit, integrační a E2E (některé už jsou přítomné).
3. Při čtení BookStacku projít všechny odkázané podklady (i stránku jen s nadpisem/popiskem obrázku, kapitolu/knihu), zobrazit obrázky, přečíst a zpracovat kroky a stavy – projít vše, ne jen první informaci.
4. Když není přesně jasné, jak proces funguje, vygenerovat flow graf se všemi větvemi, nechat okomentovat a vyjasnit; flow v dobrém formátu pro zobrazení a úpravu v online opensource nástroji.
5. Po zpracování direktivních odkazů projít celý BookStack (další flow, texty, obrázky, které nebyly poslány) a zařadit do funkcí webu; věci navíc konzultovat.
6. Při dotazech používat model otázek v OpenCode UI – uzavřené možnosti, poslední možnost „napiš vlastní text“.
7. Vygenerovat přehledový web AiDevBoard: flow struktura funkcí webu, všechny funkcionality, stav hotové/chybí/čeká na rozhodnutí; možnost pushovat notifikace o nových funkcích; napojení AI přes pravděpodobně MCP server.

## Formuláře, pole a tabulky
- Žádné formuláře.
- Seznam funkcí AiDevBoardu: flow struktura funkcí webu; všechny funkcionality popsané níže; které funkce jsou hotové, které chybí a u kterých se čeká na rozhodnutí; push notifikací o nových funkcích.

## Pravidla a validace
- Plán a kvalita: podle plánu se opravuje aktuální codebase; součástí jsou testy (unit, integrační, E2E).
- BookStack = dokumentace jednotlivých stránek a stránek s celými procesy (fotografie, nadpisy, texty). Může odkazovat na stránku jen s nadpisem, stránku s více záznamy, kapitolu či knihu. Je důležité projít vše, zobrazit (computer vision), přečíst, zaznamenat a zpracovat.
- Fotky jsou občas namíchané dohromady; flow lze vygenerovat a následně komentovat/vyjasnit.
- Flow ve formátu vhodném pro zobrazení a úpravu v online opensource nástroji.
- Otázky: model otázek v OpenCode UI – uzavřené možnosti, poslední možnost „napiš vlastní text“.
- AiDevBoard: kompletní technologický dashboard pro AI vývoj – **ne pro zadávání úkolů**. Na každém projektu by mělo jít AI říct, že existuje tahle aplikace, kde může vizualizovat svoji práci, hotové věci a požadavky z chatu; ty se tam mají automaticky promítat – pravděpodobně nějaký MCP server. Bude to velká produkční aplikace – vystavit na veřejném GitHubu.
- Název: `AiDevBoard`, doména `devboard.vpn.actijobs.com`.

## Navigace a vazby
- Odkazy na shelve Business/Public/Admin, na Otevřené body a související kapitoly.
- AiDevBoard je externí nástroj doporučený (v otevřených bodech označen jako „není součástí zadání, ale je doporučený nástroj“).

## Data a entity
- **Plán vývoje** (fáze), **testy** (unit/integration/E2E), **flow diagram** (uzly/hrany funkcí), **funkcionalita** (stav: hotová / chybí / čeká na rozhodnutí), **notifikace** o nových funkcích, **požadavky z chatu** (automaticky promítané do AiDevBoardu).

## Obrázky (co na nich skutečně je)
- Stránka neobsahuje žádné obrázky.

## Rozpory a otevřené otázky
- AiDevBoard je v této kapitole popsán jako součást doporučení („Celkově by bylo dobré vygenerovat přehledový web“), v otevřených bodech je uvedeno, že není součástí zadání, ale je doporučený nástroj – mírný rozdíl v závaznosti.
- MCP server pro automatické promítání je jen pravděpodobný návrh, ne hotové rozhodnutí.
- Není určen konkrétní opensource nástroj pro flow.

## Poznámka pro kroková vizualizace
- Procesní (ne UI) flow:
  - `Dokumentace (BookStack)` → `Projít všechny odkázané podklady + obrázky` → `Vygenerovat flow graf` → `Komentáře/vyjasnění` → `Plán fázi po fázi` → `Oprava codebase + testy (unit, integrace, E2E)`.
  - `Otázka nejasnosti` → `OpenCode UI otázka (uzavřené možnosti + vlastní text)`.
  - `Hotová funkce` → `Push notifikace` → `AiDevBoard (flow + funkcionality + stavy)`.

## Tooling potřeba v Atrium
- Brief workspace jako „AiDevBoard-like“ přehled: flow graf funkcí, seznam funkcionalit se stavem (hotovo/chybí/čeká na rozhodnutí), notifikace o nových funkcích, evidence otevřených otázek.
- Schopnost generovat flow diagramy ve formátu vhodném pro zobrazení i úpravu.
