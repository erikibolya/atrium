# Promokódy – Přidání firmy

- **ID:** `admin/promokody/promokody-pridani-firmy`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-pridani-firmy
- **Důvěryhodnost:** střední – flow i modaly jsou na screenshotech čitelné, ale text nedodává, odkud se modal otevírá (dovozujeme z obr. 5 – Nastavení v tvorbě kódu), a jsou zde mock nekonzistence v IČO a vizuální rozdíl mezi tvrzeným a skutečným stavem tlačítka Pokračovat.

## Shrnutí
Modální průvodce, kterým admin v tvorbě promokódu vybere **konkrétní firmu**, pro kterou má kód platit (volba **Vybraná firma** v části Nastavení). Umožňuje najít firmu podle IČO nebo vybrat ze seznamu, výběr potvrdit a firmu pak zobrazit v nastavení kódu. Slouží k vázání promokódu na jednu firmu.

## Aktéři a oprávnění
- **Admin** v administraci (sekce Promo kódy → tvorba kódu → Nastavení → Typ zaměstnavatele = Vybraná firma). Přidává/vybírá firmu, odebírá ji košem.
- Firmy ani uchazeči tuto obrazovku nevidí. Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
1. **Modal „Firma“ – zadání IČO** (obr. 1 `promo-prid-01.png`, obr. 2 `promo-prid-02.png`):
   - Bílý modal na šedém pozadí, header **„Firma“** vlevo, teal kruhové tlačítko **×** vpravo.
   - Label **„Firma podle IČO“**, vstupní pole s placeholderem **„Napiš ičo“**.
   - Pod polem odkaz **„Vybrat firmu“** (teal text s ikonou lupy).
   - Dole dvě tlačítka: **„Zpět“** (bílé/outline) a **„Pokračovat“** (teal plné).
   - Stav prázdné IČO (obr. 1) vs. vyplněné IČO `24736759` (obr. 2) – text tvrdí, že Pokračovat je aktivní až po vyplnění; na obou screenshotech je ale tlačítko vykreslené stejně teal (viz Rozpory).
2. **Modal „Firma“ – seznam nalezených firem** (obr. 3 `promo-prid-03.png`):
   - Stejný header „Firma“ + ×; nahoře vyhledávací pole s hodnotou **„A“**.
   - Seznam 5 firem (řádky oddělené linkou): název + šedý řádek `IČO 45273634, DIČ CZ45273634` – **ActiUnit s.r.o., Allianz pojišťovna, a.s., Amora a.s., Anertos a.s., Azos s.r.o.**
   - Dole jen tlačítko **„Zpět“**.
3. **Modal „Firma“ – potvrzení výběru** (obr. 4 `promo-prid-04.png`):
   - Header „Firma“ + ×; text **„Opravdu si přejete vybrat tuto firmu ?“**
   - Karta firmy: **Amora a.s.**, `Platnéřská 191/6`, `110 00 Praha 1 - Staré město`, `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604977`.
   - Dole **„Zpět“** a teal **„Vybrat“**.
4. **Nastavení kódu s přidanou firmou** (obr. 5 `promo-pridana-firma.png`):
   - Karta **„Nastavení“** (šedý header strip), uvnitř:
     - **„Typ zaměstnavatele“** – 4 tlačítka v řadě: **Vše / Ziskové / Neziskové / Vybraná firma**; vybrané „Vybraná firma“ má teal rámeček.
     - **„Firma“** – karta s ikonou budovy, názvem **Amora a.s.** a šedým `IČO 45273634, DIČ CZ45273634`, vpravo ikona koše (odebrat firmu).
     - **„Platnost do *“** – pole s ikonou kalendáře, placeholder „Datum do“ (vizuálně zešedlé/disabled).
     - **„Počet použití“** – pole s placeholderem „Neomezeně“.
   - Dole široké teal tlačítko **„Uložit“** s ikonou dvojité šipky dolů.

## Uživatelský průběh (kroky)
1. Admin v tvorbě kódu zvolí v Nastavení **Typ zaměstnavatele = Vybraná firma** → zobrazí se pole Firma s prázdným stavem / tlačítkem pro výběr → otevře se modal **Firma**.
2. Admin zadá do pole **Firma podle IČO** IČO (placeholder „Napiš ičo“) → klikne **Pokračovat** → systém vyhledá firmu / přejde na další krok (na screenshotech není zachycen výsledek hledání podle IČO, jen seznam).
3. Alternativa: Admin klikne na odkaz **„Vybrat firmu“** (ikona lupy) → otevře se seznam firem s vyhledávacím polem; zadáním např. „A“ se zobrazí firmy začínající na A → klik na řádek firmy → pokračuje na potvrzení.
4. Systém zobrazí **„Opravdu si přejete vybrat tuto firmu ?“** s údaji o firmě → **Vybrat** firmu potvrdí (nebo **Zpět** návrat k výběru).
5. Po potvrzení se modal zavře → v části **Nastavení** je u **Firma** vybraná firma (název, IČO, DIČ) s ikonou koše pro odebrání; **Platnost do *** a **Počet použití** zůstávají k dispozici → **Uložit** uloží kód.
6. Kód s vybranou firmou se ve **výpisu promokódů** zobrazí s označením konkrétní firmy.

## Formuláře, pole a tabulky
- **Firma podle IČO** – textové pole, placeholder „Napiš ičo“; v seznamu firem nahrazeno hledacím polem (prefixové hledání, např. „A“).
- **Odkaz Vybrat firmu** – otevře seznam firem (název, IČO, DIČ).
- **Potvrzení výběru** – readonly údaje: název, adresa, země, IČO, DIČ; tlačítka Zpět / Vybrat.
- **Nastavení**: Typ zaměstnavatele (Vše | Ziskové | Neziskové | Vybraná firma), Firma (karta + koš), Platnost do * (datum, placeholder „Datum do“), Počet použití („Neomezeně“), tlačítko Uložit.

## Pravidla a validace
- Firmu lze najít podle IČO nebo vybrat ze seznamu (prefixovým hledáním podle názvu).
- Výběr se potvrzuje; teprve po potvrzení (**Vybrat**) se firma použije v nastavení kódu.
- Vybranou firmu lze z nastavení odebrat košem.
- Kód s vybranou firmou se ve výpisu zobrazí s označením konkrétní firmy.
- **Platnost do** je označena hvězdičkou (povinné pole), ale na obr. 5 je vizuálně zešedlé; **Počet použití** má placeholder „Neomezeně“ (prázdné = neomezeně).

## Navigace a vazby
- Vstup: **Promokódy – Tvorba kódu** (volba Typ zaměstnavatele = Vybraná firma → přidání firmy).
- Výstup: návrat do **Nastavení** v tvorbě kódu; uložení → **Promokódy – Detail kódu** / výpis promokódů (kód s označením firmy).
- Související stránky: Promokódy – Tvorba kódu, Promokódy – Detail kódu.

## Data a entity
- **Firma**: název, adresa (ulice, PSČ, město), země, IČO, DIČ.
- **Promokód – Nastavení**: Typ zaměstnavatele (Vše/Ziskové/Neziskové/Vybraná firma), vazba na Firmu, Platnost do, Počet použití (Neomezeně).

## Obrázky (co na nich skutečně je)
1. **#1 Přidání firmy – prázdné IČO** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/promo-prid-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-prid-01.png
   - Modal „Firma“: pole „Firma podle IČO“ s placeholderem „Napiš ičo“, odkaz „Vybrat firmu“ s lupou, tlačítka Zpět / Pokračovat (teal). Potvrzuje text; **rozchází se** v tom, že Pokračovat je vykreslené jako aktivní (teal) i při prázdném IČO.
2. **#2 Přidání firmy – vyplněné IČO** – `.../2026-11/promo-prid-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-prid-02.png
   - Stejný modal, IČO `24736759`, Pokračovat teal. Potvrzuje text.
3. **#3 Přidání firmy – seznam firem** – `.../2026-11/promo-prid-03.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-prid-03.png
   - Modal „Firma“ s polem „A“ a 5 firmami (ActiUnit, Allianz, Amora, Anertos, Azos), všedvě mají v mocku shodné `IČO 45273634, DIČ CZ45273634`; jen tlačítko Zpět. Potvrzuje seznam firem; **rozchází se** s popisem „podle IČO“ – v poli je písmeno „A“ (hledání podle názvu).
4. **#4 Přidání firmy – potvrzení** – `.../2026-11/promo-prid-04.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-prid-04.png
   - „Opravdu si přejete vybrat tuto firmu ?“, Amora a.s., Platnéřská 191/6, 110 00 Praha 1 - Staré město, Česká Republika, IČO 27604977, DIČ CZ27604977, tlačítka Zpět / Vybrat. Potvrzuje text.
5. **#5 Přidaná firma v nastavení kódu** – `.../2026-11/promo-pridana-firma.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-pridana-firma.png
   - Karta Nastavení: Typ zaměstnavatele (Vše, Ziskové, Neziskové, Vybraná firma – vybraná), Firma Amora a.s. `IČO 45273634, DIČ CZ45273634` + koš, Platnost do * (Datum do), Počet použití (Neomezeně), Uložit. Potvrzuje text; **rozchází se** v IČO firmy (45273634 vs. 27604977 v potvrzení) a v selectu/checkboxu – jde o segmented tlačítka, ne select.

## Rozpory a otevřené otázky
- **IČO firmy Amora**: v seznamu i v Nastavení `45273634`, v potvrzovacím modalu `27604977` (mock nekonzistence; v seznamu mají všechny firmy stejné IČO/DIČ).
- **Tlačítko Pokračovat**: text tvrdí „Stav: IČO je vyplněné a tlačítko Pokračovat je aktivní“ (pro obr. 2), ale na obr. 1 je Pokračovat vykreslené stejně teal jako na obr. 2 – nelze vizuálně ověřit disabled stav.
- **Hledání**: label je „Firma podle IČO“, ale obr. 3 ukazuje hledání podle začátku názvu („A“). Není popsán průběh po stisku Pokračovat s vyplněným IČO (zda rovnou najde firmu nebo přejde na seznam).
- **Odkud se modal otevírá**: text to neříká přímo, jen „Přidání konkrétní firmy k promokódu… (v tvorbě kódu volba Vybraná firma)“; obr. 5 ukazuje kartu Nastavení.
- Chybí popis validace neplatného/neexistujícího IČO a chování při více výsledcích.
- Na obr. 5 je pole „Platnost do *“ zešedlé, ačkoli je povinné – nejasné, zda se aktivuje až po jiné volbě.

## Poznámka pro krokovou vizualizaci
- `Tvorba kódu → Nastavení → Typ zaměstnavatele: Vybraná firma → pole Firma → Přidat firmu`.
- `Modal Firma (IČO) → [Vyplnit IČO → Pokračovat]` ∨ `[Odkaz Vybrat firmu → Seznam firem (hledání) → Výběr řádku]`.
- `Potvrzení „Opravdu si přejete vybrat tuto firmu ?“ → Zpět (krok 1) | Vybrat`.
- `Vybrat → Nastavení kódu: Firma = Amora a.s. (IČO/DIČ, koš) → Platnost do / Počet použití → Uložit`.
- `Uložit → výpis promokódů: kód je označen firmou`.

## Tooling potřeba v Atrium
- Model modálového průvodce s více kroky (zadání → seznam/hledání → potvrzení) a vracením se přes Zpět.
- Entita Firma (IČO, DIČ, adresa, země) a napojení na nastavení promokódu (Typ zaměstnavatele, Platnost do, Počet použití, odebraní vazby).
- Validace povinných polí (Platnost do *) a disabled stav tlačítek podle vyplnění.
