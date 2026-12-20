# Uchazeči – Detail – Uložené nabídky

- **ID:** `admin/uchazeci/uchazeci-detail-ulozene-nabidky`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/uchazeci/page/uchazeci-detail-ulozene-nabidky
- **Důvěryhodnost:** vysoká – plný screenshot (`uchazeci-ulozene-full.png`) potvrzuje text a ukazuje detaily karet včetně log firem.

## Shrnutí
Druhý tab detailu uchazeče v administraci (**Uložené nabídky**) zobrazuje nabídky práce, které si uchazeč uložil. Každá nabídka je karta s názvem pozice, lokalitou, případným požadavkem na cestování, firmou, mzdou, logem firmy a relativním/absolutním datem uložení.

## Aktéři a oprávnění
- Přihlášený admin (Admin → Uchazeči → Detail → tab Uložené nabídky).
- Pasivní náhled – žádné akce (mazání, odznačení, editace) nejsou na obrazovce vidět.

## Obrazovky a stavy
**Admin shell:** shodný s ostatními stránkami – topbar „Logo napis“ / Oznámení / Odhlášení; levé menu s aktivní položkou **Uchazeči** (teal pruh); dole Uživatelé.

**Hlavička detailu (obr. 1):**
- Breadcrumb `Výpis - Detail` (Výpis teal, Detail šedý).
- Karta **Lenka Malá**; řádky Telefon `+420 789 456 123` a Email `lenka.mala@seznam.cz`, oba s ikonou kopírování.
- Taby: `Odpovědi`, **`Uložené nabídky`** (aktivní – teal orámování), `ActiAgenti`.

**Obsah tabu Uložené nabídky (obr. 1):** bílá karta se 3 řádky oddělenými linkou (bez stavových chipů, které má tab Odpovědi):
1. **Asistentka Ředitelky** (teal tučně) — pin `Veleslavínova 8, Praha`; budova `Motoran s.r.o.`; bankovka `35 000 - 45 000 Kč / měsíc`; vpravo nahoře logo **invia** (světle teal) v bílém rámečku a pod ním šedý štítek `Uloženo dnes`.
2. **Řidič nákladního vozu** — pin `Praha`; ikona cestování `Vyžaduje cestování: Německo, Belgie, Holandsko`; firma `Motoran s.r.o.` (na screenshotu je řádek firmy **dvakrát** – viz Rozpory); `35 000 - 45 000 Kč / měsíc`; vpravo bez loga a štítek `Uloženo včera`.
3. **Řidič nákladního vozu** — pin `Praha`; `Vyžaduje cestování: Česká Republika`; `Motoran s.r.o.`; `35 000 - 45 000 Kč / měsíc`; vpravo logo **Česká pošta** (žluté) a štítek `Uloženo 02.03.2023`.

Prázdný stav (žádné uložené nabídky) není vyobrazen.

## Uživatelský průběh (kroky)
1. Admin na Detailu uchazeče klikne na tab **Uložené nabídky** → zobrazí se karty uložených nabídek (obr. 1).
2. Admin si prohlédne karty (pozice, místo, cestování, firma, mzda, logo, datum uložení).
3. Klik na tab **Odpovědi** → přepne na odpovědi uchazeče; klik na **ActiAgenti** → přepne na uložená hledání.
4. Klik na `Výpis` v breadcrumbu → návrat na výpis uchazečů.
5. Žádná další akce (ulovení/odstranění nabídky) zde není dostupná; případné prokliky na detail nabídky nejsou na screenshotu vidět.

## Formuláře, pole a tabulky
- **Taby:** `Odpovědi`, `Uložené nabídky`, `ActiAgenti`.
- **Karta uložené nabídky:** název pozice; místo (pin); volitelně řádek `Vyžaduje cestování: …`; firma (budova); mzda ve tvaru `35 000 - 45 000 Kč / měsíc`; logo firmy (obrázek v rámečku vpravo); štítek data uložení (`Uloženo dnes`, `Uloženo včera`, `Uloženo 02.03.2023`).
- **Karta uchazeče:** jméno, telefon, e-mail s ikonami kopírování.
- Stránkování/seznam bez čísel stránek (na screenshotu 3 karty).

## Pravidla a validace
- Zobrazení je read-only (žádné akce nad uloženými nabídkami).
- Datum uložení relativně (`dnes`, `včera`), starší absolutně `DD.MM.RRRR`.
- Karty se řadí od nejnověji uložené (dnes, včera, 02.03.2023) – odpovídá pořadí na screenshotu.
- Loga firem se zobrazují vpravo nahoře karty; u prostřední karty logo chybí (nebo není načtené) – viz Rozpory.

## Navigace a vazby
- Vstup: `Uchazeči – Výpis` → Detail uchazeče → tab `Uložené nabídky`.
- Příbuzné taby: `Uchazeči – Detail – Odpovědi`, `Uchazeči – Detail – ActiAgenti`.
- Breadcrumb `Výpis` → `Uchazeči – Výpis`.
- Levé menu: Dashboard, Tikety, Inzerenti, Uchazeči (aktivní), Inzerce, Účetnictví, Promo kódy, Nastavení, Uživatelé.
- Pozadí: `Uloženo` odpovídá funkcionalitě ukládání nabídek na Public / v Můj účet (mimo rozsah této stránky).

## Data a entity
- **Uchazeč:** Lenka Malá, telefon, e-mail.
- **Nabídka práce:** pozice (`Asistentka Ředitelky`, `Řidič nákladního vozu`), lokalita (`Veleslavínova 8, Praha`, `Praha`), požadavek cestování (Německo, Belgie, Holandsko / Česká Republika), firma (`Motoran s.r.o.`), mzda (`35 000 - 45 000 Kč / měsíc`), logo firmy (invia, Česká pošta), datum uložení.
- **Uložení nabídky uchazečem:** vazba uchazeč ↔ nabídka + čas uložení.

## Obrázky (co na nich skutečně je)
1. **Detail uchazeče – Uložené nabídky** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-12/uchazeci-ulozene-full.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-12/uchazeci-ulozene-full.png – admin detail Lenka Malá s aktivním tabem Uložené nabídky; tři karty (Asistentka Ředitelky s logem invia a štítkem „Uloženo dnes“; Řidič nákladního vozu s cestováním Německo/Belgie/Holandsko a „Uloženo včera“, firma Motoran s.r.o. dvakrát; Řidič nákladního vozu s cestováním Česká Republika, logem Česká pošta a „Uloženo 02.03.2023“). Potvrzuje text; navíc ukazuje konkrétní loga (invia, Česká pošta), přesné relativní texty štítků a duplicitní řádek firmy.

## Rozpory a otevřené otázky
- **Duplicitní řádek `Motoran s.r.o.`** u druhé karty na screenshotu (dvě stejné řádky s ikonou budovy) – pravděpodobně chyba mocku/renderu; text uvádí jen jednu firmu.
- Dossier u druhé karty píše „cestování Německo, Belgie, Holandsko“, screenshot přesně `Vyžaduje cestování: Německo, Belgie, Holandsko`; u třetí karty text „cestování Česká Republika“, screenshot `Vyžaduje cestování: Česká Republika` (bez „Vyžaduje“ v seznamu).
- Text vyjmenovává „logem firmy“ u všech karet, ale druhá karta logo nemá (jen prázdné místo).
- Nejsou doloženy: prázdný stav, počet karet na stránce, řazení (odvozeno z dat), proklik z karty na detail nabídky, přepínání stránek.

## Poznámka pro kroková vizualizace
- `Uchazeči – Výpis` → klik jméno → `Detail uchazeče` → klik tab `Uložené nabídky` → `Detail – Uložené nabídky (karty: Dnes, Včera, 02.03.2023)`.
- `Detail – Uložené nabídky` → klik tab `Odpovědi` → `Detail – Odpovědi`; klik tab `ActiAgenti` → `Detail – ActiAgenti`.
- `Detail – Uložené nabídky` → klik `Výpis` (breadcrumb) → `Uchazeči – Výpis`.
- Žádný další akční uzel (read-only).

## Tooling potřeba v Atrium
- Znovupoužitelná hlavička detailu uchazeče (breadcrumb, kontakt s kopírováním, taby) – stejná jako u Odpovědí a ActiAgentů.
- Karta nabídky s volitelnými řádky (cestování), logem firmy a datem uložení (relativní/absolutní formátování).
- Data: vazba uchazeč–nabídka (uložené nabídky) + číselník firem s logy.
- Podpora evidence vizuálních anomálií (duplicitní řádek, chybějící logo) pro věrné mocky.
