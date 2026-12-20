# Promokódy – Detail kódu

- **ID:** `admin/promokody/promokody-detail-kodu`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/promokody/page/promokody-detail-kodu
- **Důvěryhodnost:** vysoká – text přesně popisuje obsah modalu Detail kódu, obě varianty Možností (aktivní vs. ukončený) i průběh ukončení; všech 5 screenshotů tomu odpovídá. Drobný textový artefakt je jen „ZadáníPromokódy jsou immutable…“ (slepené „Zadání“ + „Promokódy“).

## Shrnutí
**Detail promokódu** zobrazuje všechny údaje o kódu a akce, které s ním lze provést. Otevírá se kliknutím na kód ve výpisu. Obsahuje kód, typ promokódu (Sleva %, ActiBony, Na míru), datum vytvoření a konce platnosti, typ zaměstnavatele, firmu, počet použití na firmu a celkem, v části Obsah výši slevy/ActiBonů a podmínku. Přes tlačítko **Možnosti** lze kód ukončit (jen aktivní), kopírovat nebo zobrazit jeho využití. Promokódy jsou immutable – po vytvoření se nedají editovat.

## Aktéři a oprávnění
- **Admin** v sekci Promo kody – otevírá detail kódu z výpisu, spouští Možnosti (ukončení, kopírování, využití).
- Firmy/uchazeči nevidí; kód pouze uplatňují v nákupu.
- Konkrétní oprávnění nejsou specifikována.

## Obrazovky a stavy
Všechny modaly: bílý modal na šedém pozadí, titulek vlevo, vpravo kulaté teal ×.

1. **Detail kódu** (obr. 1, `promo-det-detail.png`):
   - Titulek **„Detail kódu“**; pod hlavičkou uprostřed tučně kód **`912-09-24-PS-20%`**.
   - Řádky s ikonami (label vlevo šedě, hodnota vpravo): **Typ promokódu** `Sleva %`; **Vytvořeno** `26.11.2018 08:25`; **Končí** `26.12.2018 08:25`; **Typ zaměstnavatele** `Vše`; **Firma** `Všechny`; **Použití na firmu** `1x`; **Použití celkem** `1x`.
   - Sekce **„Obsah“** (šedý pruh): **Výše slevy** `20%`; **Podmíněno** `Jakýkoliv nákup`.
   - Patička: tlačítko **„Možnosti“** (bílý, teal text).
2. **Možnosti u aktivního kódu** (obr. 2, `promo-det-moznosti.png`):
   - Titulek **„Možnosti“**; tři řádky: **„Ukončit promokód“**, **„Kopírovat promokód“**, **„Využití promokódu“**; dole tlačítko **„Zpět“**.
3. **Možnosti u ukončeného kódu** (obr. 3, `promo-det-moznosti-ukoncene.png`):
   - Titulek **„Možnosti“**; jen dva řádky: **„Kopírovat promokód“**, **„Využití promokódu“**; dole **„Zpět“**. Akce „Ukončit promokód“ již není dostupná.
4. **Potvrzení ukončení** (obr. 4, `promo-det-ukoncit.png`):
   - Titulek **„Ukončit promokód“**; text **„Opravdu si přejete ukončit tento promokód ?“**, tučně kód `912-09-24-PS-20%`.
   - Patička: **Zpět** (bílé) a **Ukončit** (coral/červené, destruktivní).
5. **Kód ukončen – výsledek** (obr. 5, `promo-det-ukonceno.png`):
   - Titulek **„Ukončit promokód“**, fajfka v kolečku, **„Tento promokód byl úspěšně ukončen“**, tučně kód `912-09-24-PS-20%`; tlačítko **Ok**.

## Uživatelský průběh (kroky)
1. Admin klikne na kód ve **Výpisu promokódů** → systém otevře modal **Detail kódu** s údaji a tlačítkem **Možnosti**.
2. Admin klikne **Možnosti** → podle stavu kódu:
   - **Aktivní kód:** Možnosti nabídnou Ukončit promokód / Kopírovat promokód / Využití promokódu / Zpět.
   - **Ukončený kód:** Možnosti nabídnou Kopírovat promokód / Využití promokódu / Zpět.
3. **Kopírovat promokód** → zkopíruje kód do schránky (bez další obrazovky).
4. **Využití promokódu** → otevře seznam firem, kterým byl kód přidělen (viz Promokódy – Přidání firmy).
5. **Ukončit promokód** (jen aktivní):
   1. Klik → potvrzení „Opravdu si přejete ukončit tento promokód?“ s kódem a tlačítky Zpět / Ukončit.
   2. **Zpět** → návrat do Možností/detailu; **Ukončit** (coral) → systém kód ukončí → výsledek „Tento promokód byl úspěšně ukončen“ s kódem → **Ok** → kód je ukončen (přesunut do Ukončených, Možnosti už neobsahují Ukončit).
6. **Zpět** v Možnostech → návrat do Detailu kódu; × zavře modal.

## Formuláře, pole a tabulky
- **Detail kódu** (label–hodnota): kód, Typ promokódu, Vytvořeno, Končí, Typ zaměstnavatele, Firma, Použití na firmu, Použití celkem; sekce Obsah: Výše slevy (nebo počet ActiBonů / členství + AB + cena bez DPH u Na míru), Podmíněno.
- **Možnosti**: seznam akcí (Ukončit promokód / Kopírovat promokód / Využití promokódu), tlačítko Zpět.
- **Ukončit promokód**: potvrzovací text + kód, tlačítka Zpět / Ukončit; výsledek s Ok.
- Žádná editace polí – kód je immutable.

## Pravidla a validace
- Promokódy jsou **immutable** – po vytvoření je nelze editovat (žádné tlačítko Upravit).
- **Ukončit promokód** je dostupné jen u aktivního kódu; u ukončeného se položka nezobrazuje.
- Ukončení vyžaduje potvrzení (destruktivní coral tlačítko) a končí hláškou „Tento promokód byl úspěšně ukončen“.
- **Využití promokódu** otevírá seznam firem, kterým byl kód přidělen.
- Typ promokódu je Sleva % / ActiBony / Na míru (v ukázce Sleva %, Výše slevy 20 %, Podmíněno Jakýkoliv nákup; Použití na firmu 1x, Použití celkem 1x).

## Navigace a vazby
- Vstup: **Promokódy – Výpis** (klik na kód).
- **Využití promokódu** → **Promokódy – Přidání firmy** (seznam firem, kterým byl kód přidělen).
- **Kopírovat promokód** → systémová schránka.
- Související stránky: Promokódy – Výpis, Promokódy – Tvorba kódu, Promokódy – Přidání firmy.
- Po ukončení se kód přesune mezi Ukončené (viz Promokódy – Výpis).

## Data a entity
- **Promokód**: kód (`912-09-24-PS-20%`), typ promokódu (Sleva %, ActiBony, Na míru), Vytvořeno, Končí, Typ zaměstnavatele (Vše), Firma (Všechny), Použití na firmu (1x), Použití celkem (1x), Obsah – Výše slevy (20 %), Podmíněno (Jakýkoliv nákup).
- **Využití promokódu**: seznam firem s přiděleným kódem.

## Obrázky (co na nich skutečně je)
1. **Promokódy – detail kódu** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/promo-det-detail.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-det-detail.png
   - Modal Detail kódu s kódem 912-09-24-PS-20%, Typ promokódu Sleva %, Vytvořeno/Končí 26.11./26.12.2018 08:25, Typ zaměstnavatele Vše, Firma Všechny, Použití na firmu 1x, Použití celkem 1x, Obsah: Výše slevy 20 %, Podmíněno Jakýkoliv nákup, tlačítko Možnosti. Potvrzuje text.
2. **Promokódy – možnosti u aktivního kódu** – `.../2026-11/promo-det-moznosti.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-det-moznosti.png
   - Modal Možnosti: Ukončit promokód, Kopírovat promokód, Využití promokódu, Zpět. Potvrzuje text.
3. **Promokódy – možnosti u ukončeného kódu** – `.../2026-11/promo-det-moznosti-ukoncene.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-det-moznosti-ukoncene.png
   - Modal Možnosti: Kopírovat promokód, Využití promokódu, Zpět (bez Ukončit). Potvrzuje text.
4. **Promokódy – potvrzení ukončení** – `.../2026-11/promo-det-ukoncit.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-det-ukoncit.png
   - Modal Ukončit promokód: „Opravdu si přejete ukončit tento promokód ?“, kód 912-09-24-PS-20%, Zpět / Ukončit (coral). Potvrzuje text.
5. **Promokódy – kód ukončen** – `.../2026-11/promo-det-ukonceno.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/promo-det-ukonceno.png
   - Modal Ukončit promokód s fajfkou, „Tento promokód byl úspěšně ukončen“, kód 912-09-24-PS-20%, Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text uvádí typy promokódu „(Sleva %, ActiBony, Na míru)“ – screenshot detailu ukazuje jen variantu Sleva %; detaily pro ActiBony a Na míru nejsou na této stránce vyfocené (částečně je ukazují Potvrzovací okna).
- Text u Možností u aktivního kódu: „Ukončit promokód“, screenshot potvrzuje.
- V textu je slepenec „ZadáníPromokódy jsou immutable…“ – jde jen o chybu formátování, pravidlo je jasné.
- Není popsán výsledek akce „Kopírovat promokód“ (toast?) ani přesný obsah seznamu „Využití promokódu“ (je na stránce Přidání firmy).
- Není popsáno, zda ukončení kódu ovlivní již přidělené firmy nebo probíhající nákupy.

## Poznámka pro krokovou vizualizaci
- `Výpis promokódů → Klik kód → Modal Detail kódu` → `Klik Možnosti → Modal Možnosti`.
- Větev aktivní: `Ukončit promokód → Potvrzení „Opravdu si přejete ukončit tento promokód?“ → Zpět` | `Ukončit (coral) → „Tento promokód byl úspěšně ukončen“ → Ok → kód v Ukončených`.
- Větev ukončený: `Možnosti bez Ukončit (Kopírovat promokód / Využití promokódu)`.
- `Kopírovat promokód → kopie kódu`; `Využití promokódu → Promokódy – Přidání firmy (seznam firem)`.

## Tooling potřeba v Atrium
- Detailová karta entity (label–hodnota s ikonami, sekce Obsah) + akční menu závislé na stavu entity (aktivní vs. ukončený).
- Potvrzovací destruktivní modal (coral) a success výsledek; copy-to-clipboard akce.
- Pravidlo immutability (žádná editace) a vazba na seznam firem (Využití).
