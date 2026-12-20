# Společnost byla nalezena - Proces doplnění náležitostí

- **ID:** `business/registrace/spolecnost-byla-nalezena-proces-doplneni-nalezitosti`
- **BookStack URL:** https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena-proces-doplneni-nalezitosti
- **Důvěryhodnost:** nízká — stránka nemá žádný obrázek a sama uvádí `!!DOPLNIT!! Chybí obrazový podklad i popis, které údaje se doplňují a jak se ověřují.`

## Shrnutí
Proces pro případ, kdy je firma v rejstříku nalezena (stav „Společnost byla nalezena“), ale nemá všechny potřebné náležitosti pro dokončení registrace. Uživatel je vyzván k doplnění chybějících údajů, aby mohl pokračovat v registraci. Konkrétní doplňované údaje ani způsob ověření nejsou zadokumentovány.

## Aktéři a oprávnění
- **Přihlášený firemní uživatel v procesu registrace**, jehož firmu rejstřík našel, ale chybí jí náležitosti. Je vyzván k doplnění.
- Bližší oprávnění nejsou uvedena (chybí popis i screenshot).

## Obrazovky a stavy
- **Výzva k doplnění chybějících náležitostí** — dle textu se uživateli zobrazí výzva k doplnění údajů, aby mohl pokračovat v registraci. Vzhled, pole, texty ani tlačítka nejsou doloženy (0 obrázků).
- Žádné další stavy (úspěch/chyba/validace) nejsou popsány.
- Žádné obrázky neexistují, nelze vizuálně ověřit.

## Uživatelský průběh (kroky)
1. Uživatel zadá IČO → rejstřík firmu najde, ale firma nemá všechny potřebné náležitosti → systém uživatele vyzve k doplnění chybějících údajů (konkrétní obrazovka nedoložena).
2. Uživatel doplní požadované údaje → systém je ověří (způsob ověření nedoložen) → po splnění náležitostí může pokračovat v registraci (pravděpodobně na smluvní dokumenty).
3. Větev neúspěšného ověření doplněných údajů není popsána.
4. Větev, kdy uživatel nedoplní / odejde, není popsána.

## Formuláře, pole a tabulky
- Neznámé — stránka výslovně uvádí, že chybí popis, které údaje se doplňují. Nelze bezpečně určit pole, typy hodnot ani validace.
- Nápověda: odkaz „Úprava fakturačních údajů“ naznačuje, že mezi doplňované/upravované údaje mohou patřit fakturační údaje, ale není to na této stránce potvrzeno (pouze odkaz „Související“).

## Pravidla a validace
- Firma je nalezena v rejstříku, ale nemá všechny potřebné náležitosti → nelze standardně pokračovat, dokud je uživatel nedoplní.
- Jaké náležitosti jsou povinné a jak probíhá jejich ověření, není uvedeno.

## Navigace a vazby
- Související: [Společnost byla nalezena](https://bookstack.vpn.actijobs.com/books/registrace/page/spolecnost-byla-nalezena) (`business/registrace/spolecnost-byla-nalezena`).
- Související: [Úprava fakturačních údajů](https://bookstack.vpn.actijobs.com/books/muj-ucet-sUe/page/uprava-fakturacnich-udaju) — kniha „Můj účet“ (`muj-ucet-sUe`), stránka úpravy fakturačních údajů; pravděpodobně navazující správa údajů firmy.

## Data a entity
- **Firma / subjekt z rejstříku** s neúplnými náležitostmi (konkrétní chybějící atributy nejdou ze stránky určit).
- **Registrační proces** — blokované pokračování do doby doplnění.

## Obrázky (co na nich skutečně je)
Stránka nemá žádné obrázky (0), contact sheet neexistuje. Text obsahuje explicitní poznámku `!!DOPLNIT!! Chybí obrazový podklad i popis, které údaje se doplňují a jak se ověřují.`

## Rozpory a otevřené otázky
- Chybí screenshot i popis celého procesu (co uživatel vidí, která pole doplňuje, jak se ověřují, co následuje).
- Není jasné, jaké „náležitosti“ se myslí (právní forma? adresa? DIČ? fakturační údaje? kontakt?).
- Není jasné, zda proces automaticky navazuje na „Společnost byla nalezena“ nebo je to samostatná obrazovka/validační větev.
- Odkaz na „Úpravu fakturačních údajů“ může, ale nemusí souviset s doplňováním náležitostí.
- Není jasné, zda se firma po doplnění znovu ověřuje v rejstříku nebo jen uloží doplněná data.

## Poznámka pro krokovou vizualizaci
- `Ověření IČO → Subjekt nalezen, ale chybí náležitosti` → `Výzva k doplnění náležitostí (TBD screen)`.
- Z ní hypotetická hrana `Doplnit údaje` → `Ověření doplněných údajů (TBD)` → `Pokračovat k Smluvním dokumentům`.
- Alternativní hrana (odkaz související stránky) → `Úprava fakturačních údajů`.
- Uzly označit jako nedoložené/placeholder, dokud nebudou doplněny.

## Tooling potřeba v Atrium
- Možnost vést „placeholder / DOPLNIT“ uzel s viditelným varováním, že chybí screen i specifikace.
- Vazba na existující entitu firmy a na samostatnou stránku úpravy fakturačních údajů.
- Označení neúplné specifikace v checklistu (otevřené otázky) pro pozdější doplnění.
