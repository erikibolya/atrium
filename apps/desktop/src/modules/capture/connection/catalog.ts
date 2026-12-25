/**
 * Atrium Capture pairing/connection catalog (EN/CS). Owned by the P6-05 connection surface so the
 * pairing wizard stays self-contained while sharing the capture window locale.
 */
import type { CaptureLocale } from "../types";

const en = {
  "pairing.open": "Connect extension",
  "pairing.title": "Connect Atrium Capture extension",
  "pairing.description":
    "Create a least-privilege personal access token for the browser extension. The token is shown once and only grants capture access to the projects you select.",
  "pairing.serverLabel": "Server URL",
  "pairing.serverHint":
    "Paste this URL into the extension Connection screen. The extension requests host permission only for this origin.",
  "pairing.copyUrl": "Copy URL",
  "pairing.copiedUrl": "Server URL copied.",
  "pairing.scopesLabel": "Scoped permissions",
  "pairing.scopesHint":
    "Only these non-admin capture scopes are requested. Admin, owner, token management and audit scopes are never included.",
  "pairing.projectsLabel": "Project allowlist",
  "pairing.projectsHint":
    "The token can only access the selected projects. Select at least one visible project.",
  "pairing.projectArchived": "archived",
  "pairing.projectActive": "current",
  "pairing.noProjects":
    "No visible projects are available. Open Hub and make sure you are a member of a project first.",
  "pairing.projectRequired": "Select at least one project for the capture token.",
  "pairing.nameLabel": "Token name",
  "pairing.namePlaceholder": "Atrium Capture on Desktop",
  "pairing.nameRequired": "Enter a token name.",
  "pairing.create": "Create connection token",
  "pairing.creating": "Creating token…",
  "pairing.tokenOnceTitle": "Copy this token now — it is shown only once",
  "pairing.tokenOnceWarning":
    "Paste the server URL and token into the Atrium Capture extension Connection screen. The extension stores the token only in chrome.storage.local for this browser profile. Closing this dialog hides the token permanently.",
  "pairing.tokenValue": "One-time extension token",
  "pairing.copyToken": "Copy token",
  "pairing.copiedToken": "Token copied to the clipboard.",
  "pairing.copyFailed": "Clipboard is unavailable. Select the token and copy it manually.",
  "pairing.hideToken": "Hide token",
  "pairing.revoke": "Revoke token",
  "pairing.revokeWorking": "Revoking…",
  "pairing.revokeTitle": "Revoke token “{name}”?",
  "pairing.revokeBody":
    "The extension using this token can no longer upload captures or read projects immediately.",
  "pairing.revokeConfirm": "Revoke token",
  "pairing.cancel": "Cancel",
  "pairing.revokedNotice": "Token revoked. The extension connection is now inactive.",
  "pairing.extensionStepsTitle": "Extension steps",
  "pairing.extensionSteps.1": "Open the Atrium Capture side panel in your browser.",
  "pairing.extensionSteps.2": "Enter the server URL above and paste the one-time token.",
  "pairing.extensionSteps.3": "Click Connect and allow host permission for this server origin only.",
  "pairing.extensionSteps.4":
    "The extension verifies the token, shows scopes and projects, and stores it only in chrome.storage.local.",
  "pairing.statusVocabTitle": "Draft & upload status",
  "pairing.statusVocabHint":
    "Desktop Capture and the extension use the same status vocabulary for local drafts and the upload queue.",
  "pairing.status.local": "Local draft",
  "pairing.status.queued": "Queued",
  "pairing.status.uploading": "Uploading",
  "pairing.status.retry_wait": "Retry queued",
  "pairing.status.failed": "Upload failed",
  "pairing.status.sent": "Uploaded",
  "pairing.existingTitle": "Active capture tokens",
  "pairing.existingLoading": "Loading capture tokens…",
  "pairing.existingEmpty": "No active capture tokens for this account yet.",
  "pairing.existingError": "Capture tokens could not be loaded.",
  "pairing.retry": "Retry",
  "pairing.existingScopes": "Scopes: {scopes}",
  "pairing.existingProjects": "Projects: {count}",
  "pairing.existingCreated": "Created {when}",
  "pairing.existingLastUsed": "Last used {when}",
  "pairing.existingNeverUsed": "Never used",
  "pairing.close": "Done",
  "pairing.closeDialog": "Close pairing dialog",
  "pairing.error.projectRequired": "Select at least one project for the capture token.",
  "pairing.error.projectNotVisible": "Only projects visible to this profile can be selected.",
  "pairing.error.forbiddenScope": "Pairing tokens only accept least-privilege capture scopes.",
  "pairing.error.validation": "The token request is invalid. Check the name and project selection.",
  "pairing.error.auth": "Sign in again before creating a capture token.",
  "pairing.error.forbidden": "You do not have permission to create a token with these scopes.",
  "pairing.error.rateLimited": "Too many attempts. Wait a moment and try again.",
  "pairing.error.network": "The server is unreachable. The token was not created.",
  "pairing.error.invalidResponse": "The server returned an unexpected token response. No token was shown.",
  "pairing.error.generic": "Creating the connection token failed.",
  "pairing.keyboardHint":
    "Tab moves through the wizard. Esc closes the dialog and clears any one-time token from the screen.",
} as const;

export type PairingMessageKey = keyof typeof en;
export type PairingMessageParams = Record<string, string | number>;

const cs: Record<PairingMessageKey, string> = {
  "pairing.open": "Připojit rozšíření",
  "pairing.title": "Připojit rozšíření Atrium Capture",
  "pairing.description":
    "Vytvořte osobní přístupový token s minimálními oprávněními pro rozšíření prohlížeče. Token se zobrazí jednou a povolí zachytávání pouze ve vybraných projektech.",
  "pairing.serverLabel": "URL serveru",
  "pairing.serverHint":
    "Vložte tuto URL do obrazovky Připojení v rozšíření. Rozšíření si vyžádá oprávnění hostitele pouze pro tento původ.",
  "pairing.copyUrl": "Kopírovat URL",
  "pairing.copiedUrl": "URL serveru zkopírována.",
  "pairing.scopesLabel": "Omezená oprávnění",
  "pairing.scopesHint":
    "Vyžádány jsou pouze tyto neadministratorské scopes pro zachytávání. Administrátorské, vlastnické, správní a auditní scopes se nikdy nepřidávají.",
  "pairing.projectsLabel": "Povolené projekty",
  "pairing.projectsHint":
    "Token může přistupovat pouze k vybraným projektům. Vyberte alespoň jeden viditelný projekt.",
  "pairing.projectArchived": "archivováno",
  "pairing.projectActive": "aktuální",
  "pairing.noProjects":
    "Nejsou dostupné žádné viditelné projekty. Otevřete Hub a ověřte, že jste členem projektu.",
  "pairing.projectRequired": "Pro token zachytávání vyberte alespoň jeden projekt.",
  "pairing.nameLabel": "Název tokenu",
  "pairing.namePlaceholder": "Atrium Capture na ploše",
  "pairing.nameRequired": "Zadejte název tokenu.",
  "pairing.create": "Vytvořit token připojení",
  "pairing.creating": "Vytváření tokenu…",
  "pairing.tokenOnceTitle": "Zkopírujte token nyní — zobrazí se pouze jednou",
  "pairing.tokenOnceWarning":
    "Vložte URL serveru a token do obrazovky Připojení v rozšíření Atrium Capture. Rozšíření ukládá token pouze do chrome.storage.local tohoto profilu prohlížeče. Zavřením dialogu se token trvale skryje.",
  "pairing.tokenValue": "Jednorázový token rozšíření",
  "pairing.copyToken": "Kopírovat token",
  "pairing.copiedToken": "Token zkopírován do schránky.",
  "pairing.copyFailed": "Schránka není dostupná. Vyberte token a zkopírujte ho ručně.",
  "pairing.hideToken": "Skrýt token",
  "pairing.revoke": "Zrušit token",
  "pairing.revokeWorking": "Rušení…",
  "pairing.revokeTitle": "Zrušit token „{name}“?",
  "pairing.revokeBody":
    "Rozšíření používající tento token okamžitě přestane moci nahrávat snímky nebo číst projekty.",
  "pairing.revokeConfirm": "Zrušit token",
  "pairing.cancel": "Zrušit",
  "pairing.revokedNotice": "Token zrušen. Připojení rozšíření je nyní neaktivní.",
  "pairing.extensionStepsTitle": "Kroky v rozšíření",
  "pairing.extensionSteps.1": "Otevřete postranní panel Atrium Capture v prohlížeči.",
  "pairing.extensionSteps.2": "Zadejte URL serveru výše a vložte jednorázový token.",
  "pairing.extensionSteps.3": "Klikněte na Připojit a povolte oprávnění hostitele pouze pro tento původ serveru.",
  "pairing.extensionSteps.4":
    "Rozšíření ověří token, zobrazí scopes a projekty a uloží ho pouze do chrome.storage.local.",
  "pairing.statusVocabTitle": "Stav konceptů a nahrávání",
  "pairing.statusVocabHint":
    "Desktop Capture a rozšíření používají stejný slovník stavů pro místní koncepty a frontu nahrávání.",
  "pairing.status.local": "Místní koncept",
  "pairing.status.queued": "Ve frontě",
  "pairing.status.uploading": "Nahrávání",
  "pairing.status.retry_wait": "Čeká na opakování",
  "pairing.status.failed": "Nahrání selhalo",
  "pairing.status.sent": "Nahráno",
  "pairing.existingTitle": "Aktivní tokeny zachytávání",
  "pairing.existingLoading": "Načítání tokenů zachytávání…",
  "pairing.existingEmpty": "Pro tento účet zatím nejsou žádné aktivní tokeny zachytávání.",
  "pairing.existingError": "Tokeny zachytávání se nepodařilo načíst.",
  "pairing.retry": "Zkusit znovu",
  "pairing.existingScopes": "Scopes: {scopes}",
  "pairing.existingProjects": "Projekty: {count}",
  "pairing.existingCreated": "Vytvořeno {when}",
  "pairing.existingLastUsed": "Naposledy použito {when}",
  "pairing.existingNeverUsed": "Nikdy nepoužito",
  "pairing.close": "Hotovo",
  "pairing.closeDialog": "Zavřít dialog párování",
  "pairing.error.projectRequired": "Pro token zachytávání vyberte alespoň jeden projekt.",
  "pairing.error.projectNotVisible": "Vybrat lze pouze projekty viditelné pro tento profil.",
  "pairing.error.forbiddenScope": "Tokeny párování přijímají pouze scopes s minimálními oprávněními.",
  "pairing.error.validation": "Požadavek na token je neplatný. Zkontrolujte název a výběr projektů.",
  "pairing.error.auth": "Před vytvořením tokenu zachytávání se znovu přihlaste.",
  "pairing.error.forbidden": "Nemáte oprávnění vytvořit token s těmito scopes.",
  "pairing.error.rateLimited": "Příliš mnoho pokusů. Chvíli počkejte a zkuste to znovu.",
  "pairing.error.network": "Server je nedostupný. Token nebyl vytvořen.",
  "pairing.error.invalidResponse": "Server vrátil neočekávanou odpověď tokenu. Žádný token nebyl zobrazen.",
  "pairing.error.generic": "Vytvoření tokenu připojení selhalo.",
  "pairing.keyboardHint":
    "Klávesa Tab prochází průvodce. Esc zavře dialog a odstraní jednorázový token z obrazovky.",
};

export const PAIRING_CATALOGS: Record<CaptureLocale, Record<PairingMessageKey, string>> = {
  en,
  cs,
};

export function interpolatePairing(template: string, params?: PairingMessageParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_match, name: string) => {
    const value = params[name];
    return value === undefined ? `{${name}}` : String(value);
  });
}

export function translatePairing(
  locale: CaptureLocale,
  key: PairingMessageKey,
  params?: PairingMessageParams,
): string {
  const safeLocale: CaptureLocale = locale === "cs" ? "cs" : "en";
  return interpolatePairing(PAIRING_CATALOGS[safeLocale][key] ?? PAIRING_CATALOGS.en[key], params);
}
