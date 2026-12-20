# Inzerce – Výpis

- **ID:** `admin/inzerce/inzerce-vypis`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/inzerce/page/inzerce-vypis
- **Důvěryhodnost:** vysoká – plný screenshot (`inz-vypis.png`) potvrzuje text, štítky i počty; drobná nejistota u prázdného místa/ikony oka na 4. kartě.

## Shrnutí
Výpis inzerovaných pracovních nabídek v administraci (Admin → Inzerce). Nahoře je panel „Všechny nabídky práce“ s tlačítkem **Upravit hledání**, pod ním počet nabídek, řazení **Podle relevance** a karty nabídek se štítky (tip, Horká nabídka, Přidáno dnes/včera), logem firmy a datem přidání. Oproti Public verzi chybí hvězdička (uložení), ActiAgent a jeho stavy.

## Aktéři a oprávnění
- Přihlášený admin v sekci Inzerce.
- Může procházet výpis, změnit hledání (Upravit hledání → Inzerce – Hledání), měnit řazení, otevřít detail nabídky. Nemá zde akce ukládání (hvězda) ani ActiAgent.

## Obrazovky a stavy
**Admin shell (nový design, obr. 1):**
- Topbar: vlevo „Logo napis“ (teal), vpravo `Oznámení`, `Odhlášení`.
- Levá navigace: Dashboard, Tikety, Inzerenti, Uchazeči, **Inzerce** (aktivní – plný teal pruh, bílý tučný text), Účetnictví, Promo kódy, Nastavení; dole `Uživatelé`.
- Obsah vpravo: nahoře světlý tealovo-šedý pruh s centrálním titulkem **Všechny nabídky práce** a pod ním plné teal tlačítko s ikonou filtrů **Upravit hledání**.
- Pod panelem: vlevo tučně `35 697 nabídek`, vpravo outline tlačítko s ikonou řazení **Podle relevance**.
- Seznam nabídek = bílá karta s řádky oddělenými linkou. Každý řádek: vlevo teal tučný název pozice, pod ním ikonové řádky (pin lokality, případně ikona cestování, budova firmy, bankovka mzdy); vpravo nahoře logo firmy v bílém rámečku, vpravo dole štítky.

**Konkrétní řádky na screenshotu (obr. 1):**
1. **Asistentka Ředitelky** — `Veleslavínova 8, Praha`; `Invia a.s.`; `35 000 - 45 000 Kč / měsíc`; logo `invia`; štítky: světle modrý `tip`, světle růžový s fialovým plamenem `Horká nabídka`.
2. **Řidič nákladního vozu** — `Praha`; `Vyžaduje cestování: Německo, Belgie, Holandsko`; `Česká Pošta n.p.`; `40 000 Kč / měsíc`; logo `Česká pošta`; štítky `tip`, `Horká nabídka`.
3. **Kurýr pro rozvoz jídla** — `Praha`; `Vyžaduje cestování: Česká Republika`; `Pizza Hut a.s.`; `25 000 Kč / měsíc`; logo `Pizza Hut`; štítek šedý `Přidáno dnes`.
4. **Řidič vozu skupiny C** — `Praha`; `Vyžaduje cestování: Česká Republika`; `Motoran s.r.o.`; `35 000 - 45 000 Kč / měsíc`; bez loga; štítky světle modrý `tip` a šedý `Přidáno včera`; v levém horním rohu karty je vidět malá šedá ikonka oka.

**Štítky (dle textu i screenshotu):**
- `tip` – světle modrý/tyrkysový štítek, doporučená nabídka.
- `Horká nabídka` – světle růžový štítek s fialovým plamínkem, zvýrazněná/prioritní nabídka (text uvádí „fialový“).
- `Přidáno dnes` / `Přidáno včera` – šedý štítek, datum přidání nabídky.
- Loga firem: Invia, Česká pošta, Pizza Hut.

## Uživatelský průběh (kroky)
1. Admin klikne v levém menu na **Inzerce** → otevře se Výpis nabídek s panelem „Všechny nabídky práce“ (obr. 1).
2. Klik na **Upravit hledání** → otevře se formulář Hledání nabídek (stránka `inzerce-hledani`), kde admin upraví filtry; po odeslání se vrátí na výpis s výsledky.
3. Klik na **Podle relevance** → otevře se volba řazení (možnosti nejsou na této stránce vyobrazeny).
4. Klik na kartu nabídky → otevře se Detail nabídky (stránka `inzerce-detail-nabidky`, s tlačítky Předchozí / Možnosti / Další).
5. Scroll stránky → další nabídky (částka 35 697 nabídek; stránkování není na screenshotu vidět – pravděpodobně infinite scroll/načítání dalších, není doloženo).

## Formuláře, pole a tabulky
- **Panel:** titulek `Všechny nabídky práce`, tlačítko `Upravit hledání` (ikona filtrů).
- **Hlavička výsledků:** počet `35 697 nabídek`; řazení `Podle relevance` (outline tlačítko s ikonou).
- **Karta nabídky:** název pozice (teal), lokalita (pin), `Vyžaduje cestování: …` (nepovinné), firma (budova), mzda (`X Kč / měsíc` nebo rozpětí), logo firmy vpravo, štítky (`tip`, `Horká nabídka`, `Přidáno dnes`/`Přidáno včera`).
- Žádné checkboxy, žádná hvězda, žádné tři tečky, žádný ActiAgent.

## Pravidla a validace
- Rozdíl proti Public: v adminu nejsou tlačítka s ikonou hvězdy (uložení nabídky) ani ActiAgent a jeho související stavy.
- Štítky se kombinují (např. `tip` + `Horká nabídka`, `tip` + `Přidáno včera`); `Horká nabídka` a `Přidáno dnes` se na screenshotu nevyskytují společně.
- Výchozí řazení je `Podle relevance`.
- Počet nabídek je dynamický (na screenshotu 35 697; na stránce Hledání je tlačítko „Zobrazit 236 514 nabídek“ – jiný mock/kontext).

## Navigace a vazby
- Vstup: levé menu `Inzerce`.
- `Upravit hledání` → `Inzerce – Hledání`.
- Karta nabídky → `Inzerce – Detail nabídky`.
- Související: `Inzerce – Hledání`, `Inzerce – Detail nabídky`.
- Levé menu: Dashboard, Tikety, Inzerenti, Uchazeči, Inzerce (aktivní), Účetnictví, Promo kódy, Nastavení, Uživatelé; topbar Oznámení, Odhlášení.

## Data a entity
- **Nabídka práce (inzerát):** název pozice, lokalita, požadavek cestování, firma, mzda, logo firmy, štítky (tip / Horká nabídka), relativní datum přidání.
- **Firma/inzerent:** Invia a.s., Česká Pošta n.p., Pizza Hut a.s., Motoran s.r.o. (s logy).
- **Výsledková sada:** počet nabídek, řazení (relevance), hledané filtry (převzaté z Hledání).

## Obrázky (co na nich skutečně je)
1. **Inzerce – výpis nabídek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/inz-vypis.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/inz-vypis.png – celá admin obrazovka: levé menu s aktivní Inzerce, panel „Všechny nabídky práce“ + teal tlačítko „Upravit hledání“, „35 697 nabídek“ vlevo a „Podle relevance“ vpravo, 4 karty nabídek se štítky (tip/Horká nabídka/Přidáno dnes/Přidáno včera) a logy (invia, Česká pošta, Pizza Hut). Potvrzuje text; navíc ukazuje 4. kartu bez loga s ikonou oka a přesné barvy štítků.

## Rozpory a otevřené otázky
- Text popisuje štítek `tip` jako zelený a `Horká nabídka` jako fialový; na screenshotu je `tip` světle tyrkysový/modrozelený a `Horká nabídka` světle růžový štítek s fialovým plamenem/textem.
- Na 4. kartě je v levém horním rohu malá šedá ikona oka – není vysvětlená (pravděpodobně hover/„zobrazit“ prvek nebo artefakt screenshotu).
- Není vidět stránkování ani „načíst další“, přestože je 35 697 nabídek.
- Nejsou vyobrazeny možnosti řazení „Podle relevance“, prázdný stav ani stav načítání.
- Mock počty jsou nekonzistentní mezi stránkami (35 697 zde vs 236 514 na Hledání).

## Poznámka pro kroková vizualizace
- `Admin – levé menu` → klik `Inzerce` → `Inzerce – Výpis (Všechny nabídky práce, 35 697 nabídek, Podle relevance)`.
- `Inzerce – Výpis` → klik `Upravit hledání` → `Inzerce – Hledání (formulář)` → `Zobrazit N nabídek` → `Inzerce – Výpis (výsledky)`.
- `Inzerce – Výpis` → klik `Podle relevance` → `Volba řazení` (neznámé možnosti) → `Inzerce – Výpis (seřazeno)`.
- `Inzerce – Výpis` → klik karta nabídky → `Inzerce – Detail nabídky`.

## Tooling potřeba v Atrium
- Admin shell šablona + horní barevný panel s nadpisem a CTA tlačítkem.
- Karta nabídky se štítkovým systémem (kombinovatelné badge: tip, Horká nabídka, Přidáno dnes/včera), logem firmy a volitelným řádkem cestování.
- Filtrační/řadicí stav sdílený mezi Hledáním a Výpisem; mock dataset s počtem nabídek.
- Rozlišení admin vs public akcí (v adminu skrýt hvězdu a ActiAgenta).
