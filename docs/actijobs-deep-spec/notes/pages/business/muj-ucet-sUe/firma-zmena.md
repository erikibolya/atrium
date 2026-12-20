# Firma – změna

- **ID:** `business/muj-ucet-sUe/firma-zmena`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/firma-zmena
- **Důvěryhodnost:** vysoká – kompletní 4krokový proces doložený textem i čtyřmi screenshoty modálů; rozpory jsou jen v mockup datech (názvy firem/profilu), které stránka sama přiznává.

## Shrnutí
Proces změny firmy, pod kterou je inzertní profil vedený, spouštěný z detailu profilu přes `Možnosti → Firma`. Protože změna firmy u profilu ruší aktivní nabídky, je celý proces veden jako čtyřkrokový modální průvodce s oranžovým varováním, potvrzovacím checkboxem a výsledkovou obrazovkou. Modály jsou navrženy jako samostatná okna s teal hlavičkou, šedým patičkovým pruhem a tlačítky `Zpět` / `Pokračovat` / `Změnit` / `Ok`.

## Aktéři a oprávnění
- Přihlášený firemní uživatel (Business sekce, hlavička `frantisek.novak`), který má na účtu více firem registrovaných (v mockupu Amrest a.s. a USAREST sro.).
- Vidí jen firmy registrované na svém účtu (radio seznam firem účtu).
- Akce je vázána na konkrétní inzertní profil; mění vazbu profil→firma a ukončuje aktivní nabídky profilu.
- Nepřihlášený uživatel se k této obrazovce nedostane (je za přihlášením Business účtu).

## Obrazovky a stavy
1. **Krok 1 – Volba firmy (modal „Firma“)** – dokládá obrázek 1 (`tRQimage.png`).
   - Bílý modál na šedém pozadí, hlavička vlevo tučně „Firma“, vpravo kulaté teal tlačítko s bílým křížkem (zavřít).
   - Oranžový info banner (oranžový kruhový „i“): nadpis **„Ukončení aktivních nabídek“**, text „Pokud změníte firmu a k inzertnímu profilu existují aktivní nabídky budou po jeho uložení ukončeny“.
   - Radio seznam firem registrovaných na účtu; každá položka má název firmy a pod ním šedě `IČO: 25469874, DIČ: 25469874`. Předvybraná je stávající firma `Amrest a.s.` (vyplněný černý střed radio).
   - Šedý patičkový pruh: `Zpět` (bílý ohraničený) a `Pokračovat` (bledě teal = neaktivní).
2. **Krok 2 – Výběr jiné firmy** – dokládá obrázek 2 (`wYCimage.png`).
   - Stejný modál, vybráno `USAREST sro.`, tlačítko `Pokračovat` je plně teal (aktivní).
3. **Krok 3 – Potvrzení změny (modal „Firma“)** – dokládá obrázek 3 (`iDpimage.png`).
   - Stejná hlavička „Firma“; oranžový banner má změněný text: „Vzhledem k tomu že jste v inzertním profilu změnili firmu budou po jeho uložení ukončeny aktivní nabídky, které patří k tomuto profilu“.
   - Otázka „Opravdu si přejete změnit firmu u tohoto profilu ?“, pod ní název profilu **KFC**, oddělené linkou: původní firma `Amrest s.r.o.` → růžový dvojitý chevron dolů → nová firma `USAREST s.r.o.`.
   - Oranžový text checkboxu `Souhlasím s ukončení aktivních nabídek tohoto profilu` (nezaškrtnutý). Patička `Zpět` (bílý) a `Změnit` (plně teal, na screenshotu aktivní i bez zaškrtnutí).
4. **Krok 4 – Potvrzení výsledku (modal „Firma“)** – dokládá obrázek 4 (`w5Himage.png`).
   - Zelené kruhové potvrzení (fajfka v bledě zeleném kruhu).
   - Text „Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny“; název profilu **Restaurace Amrest**; `Amrest s.r.o.` → chevron → `USAREST s.r.o.`.
   - Jediné tlačítko `Ok` (teal) na šedém patičkovém pruhu.

## Uživatelský průběh (kroky)
1. Detail profilu → `Možnosti` → klik na `Firma` → otevře se modal `Firma` (Krok 1) s předvybranou aktuální firmou a neaktivním `Pokračovat`.
2. Uživatel vybere jinou firmu z radio seznamu → `Pokračovat` se aktivuje (Krok 2).
   - Větev: ponechání stávající firmy → `Pokračovat` zůstává neaktivní (nelze pokračovat).
   - Větev: `Zpět` nebo křížek → zavření modalu bez změny.
3. Klik na `Pokračovat` → potvrzovací modal `Firma` (Krok 3) s otázkou, názvem profilu, původní→novou firmou a povinným checkboxem.
   - Větev: `Zpět` → návrat na výběr firmy.
   - Validace: bez zaškrtnutí `Souhlasím s ukončení aktivních nabídek tohoto profilu` nesmí být změnu možné potvrdit (dle textu; screenshot ukazuje `Změnit` aktivní – viz rozpory).
4. Zaškrtnutí souhlasu + klik `Změnit` → systém v jedné transakci ukončí aktivní nabídky profilu a přenastaví vazbu na novou firmu → zobrazí se výsledkový modal (Krok 4) se zelenou fajfkou a textem o úspěchu a ukončení nabídek.
5. Klik `Ok` → zavření modalu, detail profilu s novou firmou (dle textu se detail překreslí).

## Formuláře, pole a tabulky
- **Modal Krok 1/2:** radio seznam firem účtu (název firmy + `IČO: …, DIČ: …`), předvybraná aktuální firma. Tlačítka `Zpět`, `Pokračovat` (disabled dokud výběr ≠ aktuální firma).
- **Modal Krok 3:** statické shrnutí (otázka, název profilu, původní firma, nová firma), checkbox `Souhlasím s ukončení aktivních nabídek tohoto profilu` (povinný, oranžový label). Tlačítka `Zpět`, `Změnit`.
- **Modal Krok 4:** ikona úspěchu, text výsledku, název profilu, původní→nová firma, tlačítko `Ok`.

## Pravidla a validace
- Tlačítko `Pokračovat` je neaktivní, dokud je vybraná stávající firma; aktivuje se výběrem jiné firmy.
- Změna firmy u profilu ukončí všechny aktivní nabídky profilu (varování v obou krocích).
- Bez zaškrtnutí souhlasu nesmí být změna potvrzena (text stránky); poznámka pro vývoj: změna firmy musí v jedné transakci ukončit aktivní nabídky profilu a přenastavit vazbu na novou firmu.
- Po úspěchu hlášení „Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny“.

## Navigace a vazby
- Vstup: detail profilu → `Možnosti` → `Firma`.
- Související stránky: `Název profilu – změna`, `Další údaje – úprava`, `Stavy a pravidla`.
- Křížek v hlavičce modalu = zavření; `Zpět` = krok zpět; `Ok` = návrat na detail profilu.

## Data a entity
- Inzertní profil (název, vazba na firmu), firma (název, IČO, DIČ), seznam firem registrovaných na účtu, nabídky profilu (stav aktivní → ukončené), uživatelský účet firemní.

## Obrázky (co na nich skutečně je)
1. **Firma – výběr** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/tRQimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/tRQimage.png – modal „Firma“: oranžový banner „Ukončení aktivních nabídek“, radio Amrest a.s. (selected, IČO/DIČ 25469874) a USAREST sro. (IČO/DIČ 25469874), Zpět + neaktivní Pokračovat. Potvrzuje text kroku 1 (drobná odchylka: „budou po jeho uložení ukončeny“ bez čárky).
2. **Firma – vybraná jiná firma** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/wYCimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/wYCimage.png – stejný modal, vybrán USAREST sro., Pokračovat aktivní (teal). Potvrzuje krok 2.
3. **Firma – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/iDpimage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/iDpimage.png – potvrzovací modal: změněný banner „Vzhledem k tomu že jste v inzertním profilu změnili firmu…“, otázka „Opravdu si přejete změnit firmu u tohoto profilu ?“, profil „KFC“, `Amrest s.r.o.` → `USAREST s.r.o.`, nezaškrtnutý oranžový checkbox „Souhlasím s ukončení aktivních nabídek tohoto profilu“, Zpět + aktivní Změnit. Potvrzuje krok 3; rozchází se v tom, že `Změnit` je aktivní bez checkboxu, a v názvu firmy `Amrest s.r.o.` místo `Amrest a.s.`.
4. **Firma – hotovo** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/w5Himage.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/w5Himage.png – výsledkový modal se zelenou fajfkou, text „Změna firmy u tohoto profilu proběhla úspěšně a nabídky byly ukončeny“, profil „Restaurace Amrest“, `Amrest s.r.o.` → `USAREST s.r.o.`, tlačítko Ok. Potvrzuje krok 4; název profilu nekonzistentní s obrázkem 3 (KFC vs Restaurace Amrest).

## Rozpory a otevřené otázky
- Na screenshotu 3 je `Změnit` aktivní i bez zaškrtnutého checkboxu, ačkoliv text tvrdí, že bez zaškrtnutí nesmí být potvrzení možné – potvrdit, zda má být ve výchozím stavu neaktivní.
- Nekonzistentní mockup data: název profilu KFC (obr. 3) vs Restaurace Amrest (obr. 4); firma Amrest a.s. (obr. 1) vs Amrest s.r.o. (obr. 3–4); `USAREST sro.` (text) vs `USAREST sro.`/`USAREST s.r.o.`; IČO i DIČ jsou u obou firem stejné (25469874) včetně DIČ bez prefixu CZ.
- Text stránky má větu banneru s čárkou („existují aktivní nabídky, budou…“), screenshot bez čárky.
- Otázka: co se stane, když profil nemá aktivní nabídky – zobrazí se checkbox i varování? Text to nerozlišuje.

## Poznámka pro krokovou vizualizaci
- Uzel `Detail profilu` → akce `Možnosti → Firma` → uzel `Modal Firma – výběr (Pokračovat disabled)`.
- Hrana `Vybrat jinou firmu` → `Modal Firma – výběr (Pokračovat enabled)`; hrana `Ponechat stávající` → setrvání (disabled).
- Hrana `Pokračovat` → `Modal Firma – potvrzení (checkbox Souhlasím…)`; hrana `Zpět` → `Výběr`.
- Hrana `Zaškrtnout souhlas + Změnit` → `Modal Firma – hotovo (zelená fajfka, Ok)`; hrana `Ok` → `Detail profilu (nová firma, nabídky ukončeny)`.
- Alternativní hrana `X / Zavřít` z každého modalu → `Detail profilu`.

## Tooling potřeba v Atrium
- Model modálního průvodce s více kroky a historií `Zpět`, včetně disabled stavů tlačítek podle výběru, oranžových varovných bannerů, povinného checkboxu a výsledkového stavu se zelenou fajfkou.
- Demo data firem s IČO/DIČ a vazba profil→firma; schopnost zobrazit "před → po" přechod (šipka) a vázané vedlejší efekty (ukončení nabídek).
