# Inzerent a kontakt

- **ID:** `business/nabidky-4To/inzerent-a-kontakt`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/nabidky-4To/page/inzerent-a-kontakt
- **Důvěryhodnost:** střední — text i 5 screenshotů sedí, ale mezi screenshoty jsou nekonzistentní popisky („Způsob kontaktu“ vs „Způsob kontaktování“), překlep v příjmení (Pracant/Procant) a rozdílné zobrazení pole Poznámka.

## Shrnutí
Sekce „Inzerent a kontakt“ v nové nabídce. Určuje, kdo nabídku inzeruje (inzerent z číselníku firem), zda jde o personální/pracovní agenturu nebo přímého zaměstnavatele, kdo je kontaktní osoba a jak mají uchazeči na nabídku reagovat (e-mailem přes formulář nebo telefonicky). Všechna hlavní pole jsou povinná, poznámka je nepovinná.

## Aktéři a oprávnění
Firma / uživatel business účtu vytvářející nebo upravující nabídku. Inzerent a kontaktní osoba se vybírají z modálních oken (číselník firem a kontaktních osob). Na straně uchazeče: e-mail kontaktní osoby není viditelný, uchazeč odpovídá přes kontaktní formulář; telefon se uchazeči zobrazí. Práva podúčtů stránka neřeší.

## Obrazovky a stavy
1. **Sekce „Inzerent a kontakt“ – výchozí stav s telefonem** (obr. 4, `inz-vychozi.png`)
   - Bílá karta s nadpisem „Inzerent a kontakt“.
   - „Inzerent *“ – karta s ikonou budovy, textem „KFC“ a pod ním „Amrest s.r.o.“.
   - „Kontaktní osoba *“ – karta s ikonou ID karty, „Zuzana Omáčková“, pod ní „zuzana.omackova@microsoft.cz, +420 789 456 123“.
   - „Způsob kontaktování *“ – dva řádky s checkboxy: „Email“ (nezaškrtnutý, popis: „Uchazeč může odpovědět přes kontaktní formulář odpovědí. Email není viditelný. Odpovědi najdete u jednotlivých nabídek nebo v sekci odpovědí. Informaci o nové odpovědi zašleme na email kontaktní osoby.“) a „Telefon“ (zaškrtnutý, popis: „Uchazeč může reagovat na nabídku prostřednictvím telefonního čísla“).
   - Pod řádkem Telefon je oddělené pole „Poznámka: např. Volejte ve všední dny od 9:30 do 17:00“ (placeholder).
2. **Sekce s typem inzerce (agentura) a telefonem** (obr. 2, `inz-agentura.png`)
   - Inzerent je rozbalený/vybraný s šipkou ▾ a pod ním dvě radio volby: „Inzerujeme jako personální / pracovní agentura“ (vybrané, popis „Sháníme zaměstnance za účelem výkonu práce pro jinou právnickou/fyzickou osobu nebo pro jiného zaměstnavatele.“) a „Inzerujeme jako přímý zaměstnavatel“ (popis „Sháníme kmenového zaměstnance pro subjekt Amres s.r.o. k našim vlastním účelům“).
   - Popisek zde je „Způsob kontaktu *“ (starší varianta), zaškrtnutý Telefon, dole pole Poznámka.
3. **Stav s e-mailem** (obr. 5, `inz-email.png`)
   - Inzerent KFC / Amrest s.r.o. a pod ním již jen read-only informace „Inzerujeme jako personální / pracovní agentura“ s popisem (bez radio přepínačů).
   - Zaškrtnutý „Email“, nezaškrtnutý „Telefon“. Pole Poznámka na tomto obrázku není vidět.
4. **Modál „Inzerent“** (obr. 1, `inz-modal-inzerent.png`)
   - Bílý modal, hlavička „Inzerent“, X vpravo nahoře (tyrkysový kruh).
   - Radio seznam: „KFC / Amrest s.r.o.“ (vybrané, černý puntík s tyrkysovým obrysem) a „Burger King / Amrest s.r.o.“.
5. **Modál „Kontaktní osoba“** (obr. 3, `inz-modal-kontaktni-osoba.png`)
   - Hlavička „Kontaktní osoba“ + X.
   - Radio seznam: „Zuzana Omáčková / zuzana.omackova@microsoft.cz, +420 789 456 123“ (vybrané), „Karel Pracant / karel.pracant@microsoft.cz, +420 789 456 123“.

## Uživatelský průběh (kroky)
1. Uživatel klikne na pole Inzerent → modál „Inzerent“ se seznamem firem → vybere firmu (radio) → modál se zavře a karta zobrazí název firmy + mateřský subjekt.
2. Uživatel zvolí typ inzerce (radio): „Inzerujeme jako personální / pracovní agentura“ nebo „Inzerujeme jako přímý zaměstnavatel“ → volba ovlivní textaci a zobrazení v nabídce.
3. Klikne na pole Kontaktní osoba → modál „Kontaktní osoba“ → vybere osobu → karta zobrazí jméno, e-mail a telefon.
4. Zaškrtne způsob kontaktování: Email (uchazeč odpovídá formulářem, e-mail skrytý, notifikace na e-mail kontaktní osoby) a/nebo Telefon (zobrazí se telefon) → v mockupu je vždy zaškrtnutý právě jeden kanál.
5. Při zvoleném telefonu vyplní nepovinnou Poznámku (např. „Volejte ve všední dny od 9:30 do 17:00“).
6. Odejde/uloží → validace vyžaduje inzerenta, kontaktní osobu a alespoň jeden způsob kontaktování.

## Formuláře, pole a tabulky
- **Inzerent \*** – povinný výběr z modálu (radio seznam firem; firma + nadřazený subjekt, např. KFC / Amrest s.r.o.).
- **Typ inzerce** – povinná radio volba: „Inzerujeme jako personální / pracovní agentura“ / „Inzerujeme jako přímý zaměstnavatel“; u každé možnosti vysvětlující popis.
- **Kontaktní osoba \*** – povinný výběr z modálu (jméno, e-mail, telefon).
- **Způsob kontaktování \*** – checkboxy „Email“ a „Telefon“ s dlouhými popisky; v mockupu vždy jeden zaškrtnutý.
- **Poznámka** – nepovinné textové pole (placeholder „Volejte ve všední dny od 9:30 do 17:00“); na obr. 5 (email) není vidět.
- **Modály:** „Inzerent“ (radio seznam, X), „Kontaktní osoba“ (radio seznam s kontaktními údaji, X).

## Pravidla a validace
- Inzerent povinný, výběr z modálu.
- Kontaktní osoba povinná, výběr z modálu.
- Způsob kontaktování povinný; validace má vyžadovat alespoň jeden kanál.
- E-mail není uchazeči viditelný; odpovědi chodí kontaktní osobě; informace o nové odpovědi na e-mail kontaktní osoby.
- Telefon zobrazí uchazeči telefonní číslo kontaktní osoby.
- Volba agentura / přímý zaměstnavatel ovlivňuje textaci a zobrazení v nabídce.
- Poznámka nepovinná.

## Navigace a vazby
- Součást formuláře „Nová nabídka - stránka“.
- Související sekce: „Mzda a benefity“, „Vzdělání a praxe“, „Znalost jazyků“, „Řidičské oprávnění a vozidlo uchazeče“.
- Modály Inzerent a Kontaktní osoba jsou překryvy nad formulářem; odkaz na sekci odpovědí u nabídky (mimo tuto stránku).

## Data a entity
- Nabídka – vazba na inzerenta (firma), typ inzerce (agentura/přímý zaměstnavatel), kontaktní osoba, způsob kontaktování (email/telefon), poznámka.
- Číselník firem/inzerentů (KFC, Burger King; mateřský subjekt Amrest s.r.o.), číselník kontaktních osob (jméno, e-mail, telefon).
- Odpovědi uchazečů (notifikace na e-mail kontaktní osoby).

## Obrázky (co na nich skutečně je)
1. **Výběr inzerenta** – `C:/Users/eriki/AppData/Local/Temp/opencode/bookstack-images/uploads/images/gallery/2026-11/inz-modal-inzerent.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/inz-modal-inzerent.png – modál „Inzerent“ s radio volbami KFC/Amrest s.r.o. (vybráno) a Burger King/Amrest s.r.o. Potvrzuje text.
2. **Inzerent a kontakt – typ inzerce** – `.../inz-agentura.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/inz-agentura.png – sekce s oběma radio volbami typu inzerce, popisek „Způsob kontaktu *“, vybraný Telefon, pole Poznámka, popisek „Amres s.r.o.“ (překlep). Rozchází se s textem v popisku pole („Způsob kontaktování“).
3. **Výběr kontaktní osoby** – `.../inz-modal-kontaktni-osoba.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/inz-modal-kontaktni-osoba.png – modál „Kontaktní osoba“: Zuzana Omáčková (vybráno), Karel Pracant, oba s e-mailem a telefonem. Text uvádí „Karel Procant“ – rozpor v příjmení.
4. **Inzerent a kontakt – telefon** – `.../inz-vychozi.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/inz-vychozi.png – výchozí stav: Inzerent KFC, kontaktní osoba, popisek „Způsob kontaktování *“, zaškrtnutý Telefon, nezaškrtnutý Email, pole Poznámka. Potvrzuje text.
5. **Inzerent a kontakt – email** – `.../inz-email.png` – https://bookstack.vpn.actijobs.com/uploads/images/gallery/2026-11/inz-email.png – vybraný Email, nezaškrtnutý Telefon, nad kontaktní osobou read-only informace o agentuře bez radio tlačítek, bez viditelného pole Poznámka. Částečně se rozchází (informace bez rádií, chybí Poznámka).

## Rozpory a otevřené otázky
- Nekonzistentní popisek pole: „Způsob kontaktku“ (starší stav zmíněný v textu), „Způsob kontaktu“ (obr. 2), „Způsob kontaktování“ (obr. 4, 5 a text) – sjednotit.
- Překlep v příjmení: text „Karel Procant“ vs screenshot „Karel Pracant“.
- Na obr. 2 je „Amres s.r.o.“ místo „Amrest s.r.o.“.
- Není jasné, zda lze zaškrtnout Email i Telefon současně (checkboxy vs poznámka „vždy jeden“); validace má vyžadovat alespoň jeden.
- Pole Poznámka je vidět jen u telefonu (obr. 2 a 4), u e-mailu (obr. 5) chybí – otázka, zda je vázané na kanál, nebo jen chybí v mockupu.
- Ve stavu s e-mailem je typ inzerce zobrazený jen jako read-only informace bez rádií – ověřit, zda jde o souhrn.
- Amrest s.r.o. je uveden u KFC i Burger King – ověřit vazby v číselníku.

## Poznámka pro krokovou vizualizaci
Uzly/hrany:
- `Nová nabídka → sekce Inzerent a kontakt`.
- `Pole Inzerent → Modál Inzerent (radio KFC/Burger King) → výběr → karta firmy`.
- `Radio Typ inzerce: agentura / přímý zaměstnavatel → změna textace`.
- `Pole Kontaktní osoba → Modál Kontaktní osoba (radio Zuzana/Karel) → karta osoby`.
- `Checkbox Email ↔ Checkbox Telefon` → podmíněné zobrazení Poznámky (nejasné) → validace alespoň jednoho kanálu.
- `Uložení sekce → pokračování na další sekce nabídky`.

## Tooling potřeba v Atrium
Karty s modálním výběrem (radio seznam s podtitulkem), radio volby s vysvětlujícím popisem, checkboxy s dlouhým popiskem, podmíněná pole, evidence vazeb firma → mateřský subjekt, kontaktní osoba → e-mail/telefon, validace povinných voleb.

