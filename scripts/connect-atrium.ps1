param(
  [Parameter(Mandatory=$true)][string]$Server,
  [Parameter(Mandatory=$true)][guid]$Project,
  [Parameter(Mandatory=$true)][string]$Email,
  [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$cli = Join-Path $root 'target\debug\atrium-cli.exe'
$config = Join-Path $root '.opencode\opencode.jsonc'
$Server = $Server.TrimEnd('/')
if ($Server -notmatch '^https://[a-zA-Z0-9.-]+(:[0-9]+)?$' -or $Project -eq [guid]::Empty) {
  throw 'Expected an HTTPS origin and a project UUID.'
}
$dir = Join-Path $env:LOCALAPPDATA "AtriumAccess\$Project"
$token = Join-Path $dir 'operator.pat'
$scopes = 'project:read,project:write,task:read,task:write,task:queue,run:read'
$configText = [ordered]@{
  '$schema' = 'https://opencode.ai/config.json'
  mcp = @{servers = @{atrium = [ordered]@{
    type = 'remote'; url = "$Server/mcp"; oauth = $false; protocol = 'legacy'
    headers = @{Authorization = 'Bearer {file:' + $token.Replace('\','/') + '}'}
  }}}
} | ConvertTo-Json -Depth 8
if (!(Test-Path $cli)) { throw 'Build atrium-cli first.' }
if ($env:ATRIUM_TOKEN -or $env:ATRIUM_TOKEN_FILE) {
  throw 'Existing Atrium credentials in this shell. Use a clean terminal for initial setup.'
}
if ((Test-Path $config) -and (Get-Content $config -Raw).Trim() -ne $configText.Trim()) {
  throw 'Existing project MCP configuration differs. No files changed.'
}
if ($CheckOnly) {
  & $cli --server $Server --json health
  if ($LASTEXITCODE) {throw 'Server readiness check failed.'}
  return
}
if (!(Test-Path $token)) {
  if ((Test-Path $dir) -and ((Get-Item $dir).Attributes -band [IO.FileAttributes]::ReparsePoint -or
      (Get-ChildItem -Force $dir | Measure-Object).Count -ne 0)) {throw 'Expected empty access directory.'}
  $secret = Read-Host "Atrium password for $Email on $Server" -AsSecureString
  if (!$secret.Length) {throw 'No password entered.'}
  $expires = [DateTime]::UtcNow.AddDays(7).ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'",[Globalization.CultureInfo]::InvariantCulture)
  if (!(Test-Path $dir)) { $null = New-Item $dir -ItemType Directory }
  $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
  & icacls.exe $dir '/inheritance:r' '/grant:r' "*${sid}:(OI)(CI)F" | Out-Null
  if ($LASTEXITCODE) {throw 'Could not restrict the token directory.'}
  $OutputEncoding = [Text.UTF8Encoding]::new($false)
  $ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
  try {
    [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr) |
      & $cli --server $Server --json token create --name 'Atrium operator' --projects $Project `
        --scopes $scopes --expires-at $expires --login-email $Email --password-stdin --output-token-file $token | Out-Null
    if ($LASTEXITCODE) {throw 'Token creation failed.'}
  } finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)
    $secret.Dispose()
  }
} elseif (!(Test-Path $config)) {
  throw 'Existing token without matching server configuration. Check the original server before reuse.'
}
& $cli --server $Server --token-file $token --json mcp check $Project
if ($LASTEXITCODE) {throw 'MCP access check failed.'}
if (!(Test-Path $config)) {
  $null = [IO.Directory]::CreateDirectory((Split-Path $config))
  $file = [IO.File]::Open($config,[IO.FileMode]::CreateNew)
  try {
    $bytes = [Text.Encoding]::UTF8.GetBytes($configText)
    $file.Write($bytes,0,$bytes.Length)
  } finally { $file.Dispose() }
}
Write-Host 'Project MCP ready. No tasks queued.'
