window.PROTOTYPE_TOOLING = [
  {
    title: "Produktový model místo BookStack hierarchie",
    priority: "P0",
    why: "BookStack je jen zadání. Funkční mapa musí začínat na aplikaci a produktových modulech (Vyhledávání, Detail nabídky, Můj účet…), ne na policích a knihách BookStacku.",
    needs: [
      "workspace schema v3: apps / modules / screens / states / journeys",
      "provenance (zdrojová stránka + screenshot) jen jako odkaz v detailu, ne jako uzel pavouka",
      "validátor a MCP read/update pro nový tvar workspace",
    ],
  },
  {
    title: "Krokové průběhy uživatele (journey map)",
    priority: "P0",
    why: "Flows musí odpovídat na otázku „co může uživatel v tomto kroku udělat a kam ho to posune“. Hlavní cesta a vedlejší větve měly být oddělené.",
    needs: [
      "uzel kroku = akce/rozhodnutí uživatele + odkaz na obrazovku a stav",
      "hlavní linka zvlášť od modálů/větví; větve pro nepřihlášený/přihlášený, chyby, prázdné stavy, oprávnění",
      "step-through režim s reálným screenshotem a „Co uživatel vidí / Co může udělat“",
    ],
  },
  {
    title: "Stavy obrazovek + screenshot evidence",
    priority: "P0",
    why: "Jedna obrazovka má mnoho stavů (nepřihlášený, prázdný, chyba, potvrzení, modal…). Mockupy musí vycházet z reálného layoutu screenshotu, ne z generických šablon.",
    needs: [
      "model screens → states s vlastním screenshotem, popisem a pravidly",
      "uložení/odkazování screenshotů (kapacitně oddělené od workspace JSON) a zobrazení reference vs. mockup",
      "věrné HTML/CSS šablony vycházející z reálných barev, hlaviček, karet, tabulek a modálů",
    ],
  },
  {
    title: "Registr rozporů a chybějících podkladů",
    priority: "P1",
    why: "V zadání jsou desítky rozporů text vs. screenshot a míst s !!DOPLNIT!!. Bez jejich evidence vznikne aplikace podle nekonzistentního zadání.",
    needs: [
      "entita contradiction / gap s vazbou na stránku, obrazovku, krok a screenshoty",
      "stav needs_decision a viditelný badge v mapě, průběhu i mockupu",
      "rozhodovací workflow (kdo a jak rozhodl) a přehled otevřených bodů",
    ],
  },
  {
    title: "Doménový datový model (místo jedné pavučiny)",
    priority: "P1",
    why: "46 entit v jednom grafu je nepřehledných. Uživatel potřebuje vidět domény (Uchazeč, Nabídky, Firma, Služby/Peníze, Administrace) a otevřít detail jen vybrané domény/entity.",
    needs: [
      "clustery entit podle domén + výchozí přehled domén",
      "focused ER okolí vybrané entity, mapování entit na obrazovky a kroky",
      "lidské popisky a vazby (1:N, N:M) místo surového DB schématu",
    ],
  },
  {
    title: "Multi-app cross-linky",
    priority: "P1",
    why: "Public akce vytváří Admin tiket a ten vytváří Business událost (nahlášení nabídky, schválení loga, ověření firmy). To musí být vidět jako propojený tok.",
    needs: [
      "cross-app odkazy mezi krokem veřejné aplikace, tiketem v Adminu a událostí v Business",
      "zobrazení dopadu rozhodnutí v Adminu do Business/Public",
      "propojení přes společné entity (Advertisement, BusinessAccount, BusinessProfile)",
    ],
  },
  {
    title: "Page-by-page import pipeline a schvalování",
    priority: "P1",
    why: "Ruční čtení 299 stránek a 1236 screenshotů nejde udržet; proces musí být opakovatelný a auditovatelný.",
    needs: [
      "dossier (text + strukturované tabulky/seznamy + obrázky + contact sheet) na stránku",
      "dávkové zpracování na strukturované poznámky, agregace do mega-zadání a produktového modelu",
      "lidské schválení / oprava poznámek před publikací do briefu",
    ],
  },
  {
    title: "Fulltext, galerie a deep-link mezi artefakty",
    priority: "P2",
    why: "Je potřeba rychle najít „kde je řečeno X“, přejít ze screenshotu na obrazovku, z obrazovky na krok a z pravidla na entitu.",
    needs: [
      "fulltext přes labely, stavy, pravidla, texty zadání a screenshoty",
      "deep-link obrazovka ↔ stav ↔ krok ↔ pravidlo ↔ entita",
      "galerie screenshotů s filtrem podle aplikace/modulu/stavu",
    ],
  },
  {
    title: "Kontrola pokrytí a kvality zadání",
    priority: "P2",
    why: "Musí být vidět, co je doložené screenshotem, co jen textem a co úplně chybí.",
    needs: [
      "coverage dashboard: stránka → poznámka → obrazovka → stav → krok → screenshot",
      "varování na krok bez obrazovky/stavu nebo na rozpor v zadání",
      "export mega-zadání a produktového modelu (JSON/Markdown/HTML)",
    ],
  },
];
