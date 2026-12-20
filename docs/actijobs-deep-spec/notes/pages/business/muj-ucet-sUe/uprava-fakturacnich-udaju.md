# Úprava fakturačních údajů

- **ID:** `business/muj-ucet-sUe/uprava-fakturacnich-udaju`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/uprava-fakturacnich-udaju
- **Důvěryhodnost:** střední — 6 screenshotů je čitelných a pokrývá celý 4krokový tok; text se ale rozchází v názvech polí („Název subjektu, Adresa, Typ poplatníka DPH, Stát“ vs skutečné labely ve formuláři) a v tlačítkách („Zpět“ vs „Zrušit“).

## Shrnutí
Ruční úprava fakturačních údajů firmy (stránka ji popisuje jako krajní řešení, kdy se včas neaktualizovaly údaje z rejstříku). Modal `Úprava fakturačních údajů` má 4 kroky: varovné upozornění → formulář → potvrzení s rekapitulací → hlášení o uložení. Změna se ukládá do změnové vrstvy a vzniká tiket `Schválení fakturačních údajů`.

## Aktéři a oprávnění
- Přihlášený uživatel ActiJobs Business (správce účtu společnosti) na stránce `Fakturační údaje`, tlačítko `Upravit`.
- Použití jen v krajních situacích (text); žádné jiné oprávnění není specifikováno.

## Obrazovky a stavy
1. **Krok 1 — Upozornění** (obr. 1): bílý modální dialog na šedém pozadí, hlavička `Úprava fakturačních údajů` + teal kruhové X. Oranžový alert pruh s výstražnou ikonou a textem `Upozornění`. Pod ním šedé `Aktualizováno z rejstříku 04.11.2023 - 15:35` a odstavec: „Veškeré údaje jsou automaticky vyplňované z veřejných rejstříků, aby se předešlo chybám. Údaje byste měli měnit pouze v případě, že zde nevidíte údaje shodné s veřejným rejstříkem nebo jste v nedávné době dělali změny, které se ještě nestihly promítnout.“ Patička: `Zrušit` (outline) / `Přesto upravit` (teal).
2. **Krok 2 — Formulář** (obr. 2): modal `Úprava fakturačních údajů`; pole:
   - `Název společnosti` — hodnota `Google Czech Republic s.r.o.`, vpravo v poli ikona tužky (edit),
   - `IČO` — `27604977` (bez ikony tužky, read-only vzhled),
   - `DIČ` — řádek s prefixem `CZ` a číslem `27604977`; pod ním checkbox `Nejsme plátci DPH` (nezaškrtnutý),
   - `Země sídla *` — select s vlajkou, hodnota `Česká Republika`,
   - `Ulice a číslo popisné/orientační *` — `Stroupežnického 3191/17` + ikona tužky,
   - `Město *` — `Praha 5 - Smíchov` + ikona tužky,
   - `PSČ *` — `150 00` + ikona tužky.
   Patička: `Zrušit` (outline) / `Pokračovat` (teal).
3. **Krok 2 — varianta formuláře (rozpracované Město)** (obr. 3): stejný formulář; u pole `Město *` je pod původní hodnotou `Praha 5 - Smíchov` přidaný řádek `Praha 6 - Dejvice` s ikonou `×` pro odebrání (našeptávač/alternativa); ostatní pole stejná.
4. **Krok 3 — Potvrzení** (obr. 4): modal `Úprava fakturačních údajů`; text `Opravdu si přejete upravit tyto údaje ?`; bílá karta s rekapitulací: `Google Czech Republic s.r.o.`, `Stroupežnického 3191/17`, `150 00 Praha 6 - Dejvice` („Praha 6 - Dejvice“ fialově = manuálně upravená hodnota), `Česká Republika`, `IČO: 27604977`, `DIČ: CZ27604977`. Patička: `Zrušit` / `Uložit` (teal).
5. **Krok 3 — varianta potvrzení (změna DIČ)** (obr. 5): stejné potvrzení, ale `DIČ: CZ27604977` je fialově a pod kartou oranžové varování s trojúhelníkem: „Změny týkající se DIČ procházejí naší interní kontrolou, která může trvat až 48 hodin.“ Tlačítka `Zrušit` / `Uložit`.
6. **Krok 4 — Hotovo** (obr. 6): modal `Úprava fakturačních údajů`; mentolové kolečko s fajfkou, hlášení `Fakturační údaje této firmy byly úspěšně upraveny`, tlačítko `Ok` (teal, na šířku).

## Uživatelský průběh (kroky)
1. Uživatel na stránce `Fakturační údaje` klikne `Upravit` → otevře se modal `Úprava fakturačních údajů` s varovným upozorněním (Krok 1).
2. Klik `Přesto upravit` → formulář fakturačních údajů předvyplněný z rejstříku (Krok 2); klik `Zrušit`/X → zavření.
3. Uživatel upraví pole (Název společnosti, DIČ / Nejsme plátci DPH, Země sídla, Ulice, Město, PSČ; u Města lze přidat variantu a odebrat křížkem) → klik `Pokračovat` → potvrzovací dialog s rekapitulací (Krok 3).
4. Pokud se mění DIČ → pod rekapitulací se zobrazí oranžové varování o interní kontrole až 48 h.
5. Klik `Uložit` → systém uloží změnu do změnové vrstvy a vytvoří tiket `Schválení fakturačních údajů` → hlášení `Fakturační údaje této firmy byly úspěšně upraveny` + `Ok` (Krok 4).
6. Klik `Ok` → modal se zavře; na stránce Fakturační údaje se změněné hodnoty zobrazí barevně (fialová = manuálně upraveno, oranžová = čeká na schválení).
7. Větev `Zrušit` v potvrzení → návrat na formulář (nebo zavření); X → zavření bez uložení.
8. Validace: povinná pole označená `*` (Země sídla, Ulice a číslo popisné/orientační, Město, PSČ); chybový stav není na screenshotu.

## Formuláře, pole a tabulky
| Label (screenshot) | Povinné | Typ / hodnota | Poznámka |
|---|---|---|---|
| `Název společnosti` | neoznačeno | text, `Google Czech Republic s.r.o.` | ikona tužky (edit) |
| `IČO` | neoznačeno | `27604977` | bez ikony editace (read-only?) |
| `DIČ` | neoznačeno | prefix `CZ` + `27604977` | checkbox `Nejsme plátci DPH` |
| `Země sídla *` | ano | select, `Česká Republika` | vlajka |
| `Ulice a číslo popisné/orientační *` | ano | text, `Stroupežnického 3191/17` | ikona tužky |
| `Město *` | ano | text, `Praha 5 - Smíchov` | ikona tužky; varianta s přidaným `Praha 6 - Dejvice` + × |
| `PSČ *` | ano | text, `150 00` | ikona tužky |

Tlačítka: `Zrušit`, `Přesto upravit`, `Pokračovat`, `Uložit`, `Ok`; X. Rekapitulace v potvrzení: název, ulice, PSČ + město, země, IČO, DIČ.

## Pravidla a validace
- Ruční úprava je určena jen pro výjimečné situace (data se jinak plní automaticky z veřejných rejstříků); uživatel je na to upozorněn před vstupem do formuláře.
- Změna se ukládá do **změnové vrstvy** a **nepřepisuje originál z rejstříku**; vzniká tiket **Schválení fakturačních údajů**.
- Změny týkající se **DIČ** procházejí interní kontrolou, která může trvat až 48 hodin (oranžové varování v potvrzení).
- Manuálně upravené hodnoty se zobrazují fialově; hodnoty čekající na schválení oranžově (viditelné na stránce Fakturační údaje).
- Povinná pole označená `*`: Země sídla, Ulice a číslo popisné/orientační, Město, PSČ.
- Před uložením je vždy potvrzení „Opravdu si přejete upravit tyto údaje ?“.
- Po uložení hlášení `Fakturační údaje této firmy byly úspěšně upraveny`.

## Navigace a vazby
- Vstup: [Detail](detail-TBt.md) (stránka Fakturační údaje) → tlačítko `Upravit`.
- Související: [Detail fakturačních údajů](detail-TBt.md).
- Po `Ok` návrat na stránku Fakturační údaje s aktualizovanými (barevně odlišenými) hodnotami.

## Data a entity
- Firma / fakturační údaje: název společnosti, IČO, DIČ, příznak `Nejsme plátci DPH`, země sídla, ulice a číslo, město, PSČ.
- Změnová vrstva (manuální úpravy), tiket `Schválení fakturačních údajů`, stav čeká na schválení.
- Metadata: `Aktualizováno z rejstříku 04.11.2023 - 15:35`.

## Obrázky (co na nich skutečně je)
Všechny v `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/scaled-1680-/`:
1. **Fakturační údaje – upozornění** — `kQFimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/kQFimage.png — modal „Úprava fakturačních údajů“ s oranžovým `Upozornění`, textem o automatickém plnění z rejstříků, `Aktualizováno z rejstříku 04.11.2023 - 15:35`, tlačítky Zrušit / Přesto upravit. Potvrzuje text.
2. **Úprava fakturačních údajů** — `nZ4image.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/nZ4image.png — formulář s poli Název společnosti, IČO, DIČ (CZ 27604977, checkbox Nejsme plátci DPH), Země sídla *, Ulice a číslo popisné/orientační *, Město * (Praha 5 - Smíchov), PSČ *; tlačítka Zrušit / Pokračovat. **Rozchází se s textem** v názvech polí (text: Název subjektu, Adresa, IČO, DIČ, Typ poplatníka DPH, Stát; screenshot: Název společnosti, IČO, DIČ + Nejsme plátci DPH, Země sídla, Ulice, Město, PSČ) a v tlačítku Zrušit vs Zpět.
3. **Úprava fakturačních údajů – varianta** — `HtLimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/HtLimage.png — formulář s pod polem Město přidanou hodnotou `Praha 6 - Dejvice` a křížkem × pro odebrání. Text tuto variantu nezmiňuje (jen „Město“).
4. **Úprava fakturačních údajů – potvrzení** — `LGzimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/LGzimage.png — „Opravdu si přejete upravit tyto údaje ?“, rekapitulace Google Czech Republic s.r.o., Stroupežnického 3191/17, 150 00 Praha 6 - Dejvice (fialově), Česká Republika, IČO 27604977, DIČ CZ27604977; tlačítka Zrušit / Uložit. Potvrzuje text.
5. **Úprava fakturačních údajů – potvrzení varianta** — `1uYimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/1uYimage.png — stejné potvrzení s fialovým `DIČ: CZ27604977` a oranžovým varováním „Změny týkající se DIČ procházejí naší interní kontrolou, která může trvat až 48 hodin.“ Text to zmiňuje jen nepřímo („tiket Schválení fakturačních údajů“), varování 48 h na této stránce není.
6. **Úprava fakturačních údajů – uloženo** — `yaoimage.png` — https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/scaled-1680-/yaoimage.png — fajfka, „Fakturační údaje této firmy byly úspěšně upraveny“, tlačítko Ok. Potvrzuje text.

## Rozpory a otevřené otázky
- Text 2. kroku: „pole Název subjektu, Adresa, IČO, DIČ, Typ poplatníka DPH, Stát... tlačítka Zpět / Pokračovat“ vs screenshot: `Název společnosti`, `IČO`, `DIČ` (+ checkbox `Nejsme plátci DPH`), `Země sídla *`, `Ulice a číslo popisné/orientační *`, `Město *`, `PSČ *`, tlačítka `Zrušit / Pokračovat`. Žádné pole „Typ poplatníka DPH“ ani „Stát“ v tomto znění; „Adresa“ je rozdělena na Ulice/Město/PSČ.
- Text uvádí tlačítko „Zpět“ ve formuláři, screenshot má „Zrušit“.
- Text varování říká „Aktualizovali jste naposledy …“, screenshot `Aktualizováno z rejstříku 04.11.2023 - 15:35`.
- Varování o DIČ (interní kontrola až 48 h) je na screenshotu 5, ale text stránky ho vůbec nezmiňuje.
- Varianta s přidáním města `Praha 6 - Dejvice` a křížkem × není v textu popsána (pravděpodobně našeptávač/validace města proti rejstříku).
- Není popsáno, zda lze měnit i IČO (na screenshotu bez ikony tužky) a kdo schvaluje tiket `Schválení fakturačních údajů`.
- Není popsán chybový stav validace povinných polí.

## Poznámka pro kroková vizualizaci
- Uzly: `Fakturační údaje (Detail)` → `Úprava fakturačních údajů – upozornění` → `Formulář fakturačních údajů` → (volba `Město` varianta s našeptávačem) → `Potvrzení rekapitulace` → [změna DIČ?] `Varování DIČ 48 h` → `Uloženo: Fakturační údaje této firmy byly úspěšně upraveny` → `Ok` → `Fakturační údaje (barevné hodnoty)`.
- Hrany: `Přesto upravit` → formulář; `Zrušit`/X → Detail; `Pokračovat` → potvrzení; `Uložit` → uloženo; `Ok` → Detail; zpět v potvrzení `Zrušit` → formulář/Detail.

## Tooling potřeba v Atrium
- Vícekrokový modální wizard (warning → form → confirm → success) s přesnými labely a povinnými poli.
- Modelace změnové vrstvy a tiketu na schválení (vazba na stránku Fakturační údaje a barevné zobrazení hodnot).
- Varování specifická pro pole (DIČ → interní kontrola 48 h) a našeptávač/vícenásobná hodnota pole (Město).
- Evidence přesných textů a rozporů text vs screenshot.
