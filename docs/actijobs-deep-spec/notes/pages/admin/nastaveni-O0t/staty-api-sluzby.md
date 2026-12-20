# Státy – API služby

- **ID:** `admin/nastaveni-O0t/staty-api-sluzby`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nastaveni-O0t/page/staty-api-sluzby
- **Důvěryhodnost:** střední – text popisuje 4 API služby a screenshoty dokládají vypnutí služby Registrace (potvrzení + výsledek), ale chybí screenshot přehledu služeb v detailu státu, zapínání služby a ošetření chyb.

## Shrnutí
**API služby** zapínají nebo vypínají jednotlivé funkce portálu pro daný stát: **Registrace**, **Přihlášení**, **Nákup služeb** a **Zveřejnění inzerce**. Stav se přepíná v detailu státu. Stránka dokumentuje průběh **vypnutí** služby: potvrzovací dialog → výsledková hláška.

## Aktéři a oprávnění
- **Admin** v Nastavení → Státy → Detail státu (přepínání stavu API služby). Konkrétní role/práva nejsou specifikována.
- Ostatní aktéři (firmy, uchazeči, nepřihlášení) do administrace Nastavení nevstupují; API služby ovlivňují dostupnost funkcí portálu pro daný stát (nepřímo tedy všechny uživatele portálu v daném státě).

## Obrazovky a stavy
1. **Potvrzení vypnutí API služby** (obr. 1, `ns-st-api-01.png`):
   - Bílý modál na šedém overlayi, zaoblené rohy.
   - Hlavička: vlevo tučně **„Vypnutí API služby“**, vpravo kulaté teal **✕**, odděleno linkou.
   - Tělo: centrovaný text **„Opravdu si přejete vypnout tuto službu ?“** (mezera před otazníkem), pod ním tučně název služby **„Registrace“**.
   - Patička (světle šedá, oddělená linkou): dvě tlačítka vedle sebe – **„Ponechat“** (bílé/outline, teal text) a **„Vypnout“** (červené/salmon vyplněné, bílý text).
2. **Výsledek – služba vypnuta** (obr. 2, `ns-st-api-02.png`):
   - Stejný modál s titulkem **„Vypnutí API služby“** a teal **✕** vpravo nahoře.
   - Tělo: světle teal kruh s teal fajfkou ✓, pod ním text **„Tato API služba byla úspěšně vypnuta“** a tučně **„Registrace“**.
   - Patička (světle šedá): jedno velké teal tlačítko **„OK“** (bílý text, centrované).
3. **Detail státu s přepínači API služeb (nevyfoceno):** text uvádí jen, že stav se přepíná v detailu státu; seznam 4 služeb (Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce) je pouze v textu.

## Uživatelský průběh (kroky)
1. Admin otevře **Detail státu** → v sekci API služeb přepne službu (např. **Registrace**) → systém otevře potvrzovací dialog **Vypnutí API služby** s dotazem „Opravdu si přejete vypnout tuto službu ?“ a názvem služby.
2. Admin klikne **Vypnout** → systém službu vypne → zobrazí výsledkový modál „Tato API služba byla úspěšně vypnuta“ + název služby → tlačítko **OK**.
3. Admin klikne **OK** → zavření výsledkového modálu → návrat do detailu státu (služba je vypnutá).
4. V potvrzovacím dialogu admin klikne **Ponechat** → zavření dialogu bez změny stavu služby.
5. Klik na **✕** v hlavičce → zavření dialogu bez změny (předpoklad UI vzoru).
6. Zapnutí služby: text jen říká, že stav se přepíná; průběh zapnutí (potvrzení/hláška) není zdokumentován.

## Formuláře, pole a tabulky
- Žádná formulářová pole; jde o potvrzovací a výsledkové modaly.
- Služby (číselník): **Registrace**, **Přihlášení**, **Nákup služeb**, **Zveřejnění inzerce**.
- Tlačítka potvrzení: **Ponechat** / **Vypnout**.
- Tlačítko výsledku: **OK**.
- Zavírací **✕**.

## Pravidla a validace
- API služby jsou per-stát přepínače funkcí portálu: Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce.
- Vypnutí vyžaduje potvrzení (dvoukrokový tok: potvrzení → výsledek).
- Po vypnutí se zobrazí hláška „Tato API služba byla úspěšně vypnuta“ s názvem služby.
- Není uvedeno, zda jsou některé služby závislé (např. Přihlášení vs. Registrace), zda lze vypnout všechny, ani kdo změnu uvidí.

## Navigace a vazby
- Vstup: **Státy – Detail státu** (sekce API služeb / přepínač stavu).
- Související stránky: **Státy – Detail státu**, **Státy – Bankovní údaje**, **Státy – Formáty faktur**, **Státy – Sazby DPH**.
- Modaly: potvrzení „Vypnutí API služby“ → výsledek „Vypnutí API služby“ → OK zpět do detailu státu.

## Data a entity
- **Stát** – příznaky API služeb (Registrace, Přihlášení, Nákup služeb, Zveřejnění inzerce – zapnuto/vypnuto).
- **API služba** – název služby, stav (vypnutá/zapnutá), vazba na stát.

## Obrázky (co na nich skutečně je)
1. **Vypnutí API služby – potvrzení** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-api-01.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-api-01.png
   - Modál „Vypnutí API služby“ s teal ✕, text „Opravdu si přejete vypnout tuto službu ?“, tučně „Registrace“, dole tlačítka „Ponechat“ (outline) a „Vypnout“ (červené).
   - Potvrzuje text (potvrzení pro službu Registrace s volbami Ponechat a Vypnout).
2. **Vypnutí API služby – výsledek** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/ns-st-api-02.png`, https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/ns-st-api-02.png
   - Modál „Vypnutí API služby“ s teal ✕, světle teal kruh s fajfkou, text „Tato API služba byla úspěšně vypnuta“, tučně „Registrace“, dole teal tlačítko „OK“.
   - Potvrzuje text (výsledek „Tato API služba byla úspěšně vypnuta“ s názvem služby Registrace).
- Kontaktní list: `C:/Users/eriki/AppData/Local/Temp/opencode/actijobs-deep-spec/contact-sheets/admin/nastaveni-O0t/staty-api-sluzby-contact.jpg` (shrnuje oba obrázky).

## Rozpory a otevřené otázky
- Text: „s volbami Ponechat a Vypnout“ – screenshot potvrzuje.
- Chybí screenshot **detailu státu** s přepínači všech 4 služeb (jak jsou uspořádané, jak vypadá zapnutý/vypnutý stav).
- Zcela chybí průběh **zapnutí** API služby (potvrzení? hláška „Tato API služba byla úspěšně zapnuta“?).
- Není popsáno, zda je vypnutí okamžité nebo s dopadem na běžící uživatele, ani oprávnění.
- Otazník s mezerou „tuto službu ?“ je v UI screenshotů konzistentní (stejné i u jiných modals na této knize).

## Poznámka pro krokovou vizualizaci
- `Detail státu → Sekce API služby → Přepnout službu Registrace → Potvrzení Vypnutí API služby (Ponechat / Vypnout)`.
- `Potvrzení → Klik Ponechat → Zavřeno (beze změny)`.
- `Potvrzení → Klik Vypnout → Výsledek: Tato API služba byla úspěšně vypnuta (Registrace) → Klik OK → Detail státu (služba vypnuta)`.
- Chybějící uzel: `Přepnutí na Zapnuto` (doplnit jako neznámé/otevřené).

## Tooling potřeba v Atrium
- Model přepínačů funkcí per stát (4 API služby) a jejich stavu.
- Vzor potvrzovacího modalu s destruktivní akcí (červené tlačítko) a výsledkového modalu s fajfkou a OK.
- Vazba na detail státu a evidence otevřených otázek (zapnutí služby, detailní UI).
