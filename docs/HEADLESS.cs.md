# Ovládání Atria bez desktopu

Pro běžnou práci používej MCP (`POST /mcp`) a pro explicitní operace REST přes
`atrium-cli`. Seznam nástrojů vrátí `tools/list`; jejich popis je také v
[registru](../schemas/mcp-tools.json). MCP používá osobní token (PAT).
Token workeru patří pouze workeru. Pro každý projekt používej samostatné oprávnění.

## Připojení ve Windows

V kořeni repozitáře sestav `cargo build -p atrium-cli`. Pro ověření dostupnosti
přidej k následujícímu příkazu `-CheckOnly`. Samotná kontrola nevyžaduje přihlášení.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/connect-atrium.ps1 -Server https://atrium.example.org -Project PROJECT_UUID -Email EMAIL
```

Nahraď adresu, UUID a e-mail. Skript je určen pro vlastní účet Windows v důvěryhodném
repozitáři. Heslo se zadává ve skryté výzvě a jde přes standardní vstup do CLI.
Skript požádá server o sedmidenní PAT pro jediný projekt s oprávněními
`project:read,project:write,task:read,task:write,task:queue,run:read`.
`project:write` dovoluje měnit nastavení, rozpočet i smyčku. Pro pouhé čtení
zvol vlastní token jen s odpovídajícími čtecími oprávněními.

Token je nešifrovaný soubor v `%LOCALAPPDATA%\AtriumAccess\PROJECT_UUID\operator.pat`.
Přístup omezuje Windows ACL na aktuálního uživatele. Projektový soubor
`.opencode/opencode.jsonc` obsahuje jen odkaz `{file:...}` a adresu serveru.
Při ztrátě počítače token odvolej. Neposílej ho do chatu, logů ani Gitu.
Po expiraci je potřeba nový token. Skript nepřepisuje existující konfiguraci.

## Použití

```powershell
$project = 'PROJECT_UUID'
$env:ATRIUM_SERVER_URL = 'https://atrium.example.org'
$env:ATRIUM_TOKEN_FILE = "$env:LOCALAPPDATA\AtriumAccess\$project\operator.pat"
$cli = '.\target\debug\atrium-cli.exe'
& $cli --json mcp check $project
& $cli --json loop show $project
& $cli --json budget show $project
& $cli --json task list --project $project --status backlog
```

`ATRIUM_TOKEN` má přednost před souborem. Kontrola MCP provede inicializaci a přečte
stav smyčky. Neověřuje právo zapisovat. `atrium_task_create` a `task create`
založí úkol do Backlogu. `task queue TASK_UUID --expected-revision R` výslovně
předá úkol ke zpracování. Při aktivní smyčce může ihned začít placený běh
a při `full_autonomy` i automatická integrace.

`loop pause PROJECT_UUID --expected-revision R` a `loop resume PROJECT_UUID
--expected-revision R` používají revizi smyčky. Příkaz `budget set-daily-tokens
PROJECT_UUID COUNT --expected-revision R` mění pouze denní počet tokenů,
zachová ostatní limity a kontroluje revizi rozpočtu. Při konfliktu nejprve
znovu načti stav. Přerušení spojení samo o sobě nedokazuje neúspěch zápisu.
