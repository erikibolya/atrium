/**
 * Minimal localization catalogs for Atrium Capture (EN/CS from day one, docs/DESIGN_SYSTEM.md).
 * Pure and framework-free: the side panel and overlay call `t(key, params)` and apply
 * `data-i18n*` attributes after loading the cached language from localStorage.
 */

export const SUPPORTED_LANGUAGES = ["en", "cs"] as const;
export type Language = (typeof SUPPORTED_LANGUAGES)[number];

export const LANGUAGE_STORAGE_KEY = "atrium:lang";

const en = {
  "app.name": "Atrium Capture",
  "app.subtitle": "Visual intake & proof",
  "status.connected": "Connected",
  "status.unverified": "Unverified",
  "status.offline": "Offline",
  "header.theme": "Theme",
  "header.language": "Language",
  "conn.heading": "Connection",
  "conn.summaryDisconnected": "Not connected",
  "conn.summaryConnected": "Connected",
  "conn.summaryUnverified": "Token saved — not verified",
  "conn.serverUrl": "Server URL",
  "conn.token": "Scoped personal access token",
  "conn.tokenPlaceholder": "atr_pat_…",
  "conn.tokenSavedPlaceholder": "Saved token (enter a new one to replace)",
  "conn.tokenHint":
    "Use a least-privilege atr_pat_ token with capture:write (never owner/admin scopes). It is stored only in this browser profile and sent only to the server URL above.",
  "conn.connect": "Connect",
  "conn.disconnect": "Disconnect",
  "conn.checking": "Checking Atrium…",
  "conn.connectedTo": "Connected to {host}{project} ({count} project).",
  "conn.connectedToMany": "Connected to {host}{project} ({count} projects).",
  "conn.savedUnverified": "Saved, but connection failed: {message}",
  "conn.hostPermissionRequired": "Host permission for {origin} is required to connect.",
  "conn.disconnectedStatus": "Disconnected. The saved token was removed from this browser profile.",
  "conn.profileLine": "{name} · {email}",
  "conn.scopes": "Token scopes: {scopes}",
  "conn.patRequired": "Scoped PAT",
  "conn.readOnly": "read-only",
  "conn.tokenSaved": "Token saved (hidden)",
  "project.label": "Project",
  "project.select": "Select project",
  "project.none": "No project selected",
  "project.noProjects": "No projects are available to this token.",
  "project.role": "Role: {role}",
  "project.roleUnknown": "Role: unknown",
  "project.tokenRestricted": "Allowed by token",
  "destination.heading": "Destination",
  "destination.project": "Project",
  "destination.task": "Task",
  "destination.noTask": "No task (project intake only)",
  "destination.createTask": "Create task from capture after upload",
  "destination.taskTitle": "Task title",
  "destination.taskTitlePlaceholder": "What should be fixed?",
  "destination.tasksUnavailable": "Tasks are unavailable for this project ({message}). Upload still works.",
  "destination.loadingTasks": "Loading tasks…",
  "destination.tasksLoaded": "{count} task(s) available.",
  "destination.taskRequired": "Enter a task title or uncheck create task.",
  "capture.heading": "Capture",
  "capture.tabChecking": "Checking the current tab…",
  "capture.noActiveTab": "No active tab.",
  "capture.unsupportedPage": "Cannot capture this page. Open an http(s) page.",
  "capture.tabUnavailable": "Current tab is unavailable.",
  "capture.button": "Screenshot current tab",
  "capture.hint":
    "Freezes the visible tab in an in-page overlay. Notes stay in this panel; shapes are stored as normalized coordinates.",
  "capture.capturing": "Capturing current tab…",
  "capture.overlayOpened": "Overlay opened on the page — draw your annotations.",
  "capture.clickIconFirst":
    "Could not capture this tab. Click the Atrium Capture toolbar icon on the tab, then try again.",
  "capture.draftSavedOverlayFailed":
    "Screenshot saved as a local draft, but the overlay could not open on this page.",
  "capture.sent": "Capture sent to Atrium.",
  "draft.heading": "Draft",
  "draft.listLabel": "Local drafts",
  "draft.none": "No local drafts yet.",
  "draft.context": "{title} — {url}",
  "draft.untitled": "Untitled",
  "draft.meta": "{width}×{height} px · {count} annotation",
  "draft.metaMany": "{width}×{height} px · {count} annotations",
  "draft.offlineNote": "Saved locally in this browser profile. Connect to send it to Atrium.",
  "draft.connectedNote": "Connected. Use Send to Atrium when you are ready to upload this draft.",
  "draft.queueNote": "Queued for upload: {status}",
  "draft.noAnnotations": "No annotations yet. Draw on the page overlay with the open tools.",
  "draft.summaryLabel": "Summary for Atrium",
  "draft.summaryPlaceholder": "What should the agent look at?",
  "draft.editOnPage": "Edit on page",
  "draft.send": "Send to Atrium",
  "draft.discard": "Discard",
  "draft.confirmDiscard": "Confirm discard",
  "draft.openingOverlay": "Opening overlay on the active tab…",
  "draft.overlayOpened": "Overlay opened on the page.",
  "draft.sending": "Sending capture to Atrium…",
  "draft.savedLocally": "Saved locally.",
  "draft.savingNote": "Saving note…",
  "draft.noteSaved": "Note saved locally.",
  "draft.savingSummary": "Saving summary…",
  "draft.discardStatus": "Draft discarded.",
  "draft.lastUploadFailed": "Last upload failed: {message}",
  "draft.notePlaceholder": "Add a note for this annotation…",
  "draft.noteAria": "Note for {shape}",
  "draft.placeholderNoDraft": "No local drafts",
  "draft.count": "{count} / {max} local draft",
  "draft.countMany": "{count} / {max} local drafts",
  "draft.listItem": "{title} · {badge}",
  "draft.selected": "selected",
  "draft.queuedUpload": "Queued upload",
  "annotation.rectangle": "Rectangle",
  "annotation.ellipse": "Ellipse",
  "annotation.arrow": "Arrow",
  "annotation.freehand": "Freehand",
  "annotation.pin": "Pin {number}",
  "badge.rectangle": "RECT",
  "badge.ellipse": "OVAL",
  "badge.arrow": "ARROW",
  "badge.freehand": "PEN",
  "upload.local": "Local",
  "upload.queued": "Queued",
  "upload.uploading": "Uploading",
  "upload.retry_wait": "Retry queued",
  "upload.failed": "Failed",
  "upload.sent": "Sent",
  "receipt.heading": "Last upload",
  "receipt.captureId": "Capture",
  "receipt.roundId": "Round",
  "receipt.createTask": "Create task from capture",
  "receipt.attachTask": "Attach to selected task",
  "receipt.taskTitle": "Task title",
  "receipt.taskTitlePlaceholder": "Fix the visual issue",
  "receipt.taskCreated": "Task created: {title}",
  "receipt.taskAttached": "Capture attached to task.",
  "receipt.selectTaskFirst": "Choose a task in the destination section first.",
  "settings.heading": "Settings",
  "settings.language": "Language",
  "settings.lang.en": "English",
  "settings.lang.cs": "Čeština",
  "settings.theme": "Theme",
  "settings.theme.atrium-dark": "Atrium Dark",
  "settings.theme.atrium-light": "Atrium Light",
  "settings.theme.atrium-brand": "Atrium Brand",
  "settings.theme.atrium-high-contrast": "High Contrast",
  "settings.offlineExport": "Export offline bundle",
  "settings.importLabel": "Import offline bundle",
  "settings.clearDrafts": "Clear local drafts",
  "settings.confirmClearDrafts": "Confirm clear drafts",
  "settings.draftsCleared": "Local drafts cleared.",
  "settings.exported": "Offline bundle exported ({count} draft).",
  "settings.exportedMany": "Offline bundle exported ({count} drafts).",
  "settings.imported": "Imported {count} draft(s) from the offline bundle.",
  "settings.importFailed": "Import failed: {message}",
  "settings.exportEmpty": "No local drafts to export.",
  "settings.queueHeading": "Offline upload queue",
  "settings.retryQueue": "Retry queued uploads",
  "settings.queueEmpty": "Upload queue is empty.",
  "settings.queueSummary": "{count} queued · next retry in {seconds}s",
  "settings.queueSummaryReady": "{count} queued · ready to retry",
  "settings.processingQueue": "Processing upload queue…",
  "footer.noDrafts": "No local drafts",
  "footer.version": "Atrium Capture",
  "time.seconds": "{n}s",
  "error.network": "Atrium is unreachable. The draft stays local and will be queued for retry.",
  "error.authRequired": "Connect Atrium with a scoped PAT first.",
  "error.invalidToken": "The Atrium token is invalid, expired or revoked. Disconnect and connect with a new PAT.",
  "error.invalidCredentials": "Atrium rejected the credentials. Disconnect and connect with a new PAT.",
  "error.sessionExpired": "The Atrium session expired. Connect again.",
  "error.forbidden": "This token or account lacks permission for that action.",
  "error.insufficientScope": "The token lacks the required scope or is read-only. Use a scoped PAT with capture:write and task:write.",
  "error.notFound": "Not found, or this token has no access to it.",
  "error.conflict": "Atrium reported a conflict; refresh and try again.",
  "error.idempotencyConflict": "This draft was already uploaded with different content.",
  "error.payloadTooLarge": "The capture is too large for Atrium's upload cap ({max}).",
  "error.unsupportedMediaType": "Atrium did not accept the capture media type.",
  "error.rateLimited": "Atrium rate limit reached. Retry in {seconds}s.",
  "error.validationFailed": "Atrium rejected the capture data: {message}",
  "error.notConnected": "Connect Atrium in the side panel before sending.",
  "error.notConnectedUnverified": "The Atrium connection is not verified; connect in the side panel first.",
  "error.projectRequired": "No project is selected. Reconnect or choose a project.",
  "error.unsupportedPage": "This page cannot be captured; open an http(s) page.",
  "error.noActiveTab": "No active tab is available.",
  "error.captureUnavailable":
    "Could not capture this tab. Click the Atrium Capture toolbar icon on the tab, then try again.",
  "error.captureFailed": "The browser returned an unreadable screenshot.",
  "error.storageFull": "Local draft storage is full. Discard an old draft and try again.",
  "error.overlayUnavailable": "The page overlay could not be opened on this tab.",
  "error.notFoundDraft": "Draft not found.",
  "error.notFoundAnnotation": "Annotation not found.",
  "error.notFoundDraftForOverlay": "Open the captured http(s) page in the active tab to edit the overlay.",
  "error.tasksUnavailable": "Tasks are unavailable for this project.",
  "error.readOnlyToken": "This PAT is read-only. Use a scoped PAT with capture:write (not read-only).",
  "error.adminToken": "Use a least-privilege PAT without admin scopes (ops:admin, token:manage, audit:read).",
  "error.notPat": "Use a scoped Atrium personal access token (atr_pat_…).",
  "error.missingCaptureScope": "The PAT must include the capture:write scope.",
  "error.unscopedToken": "This PAT has no scopes. Create a least-privilege token with capture:write.",
  "error.invalidBundle": "The file is not a valid Atrium Capture offline bundle.",
  "error.unknown": "Unexpected error.",
  "error.retryAfter": "Retry in {seconds}s.",
  "error.http": "Atrium request failed (HTTP {status}).",
  "overlay.title": "Atrium Capture — annotate",
  "overlay.canvasLabel": "Frozen page annotation canvas",
  "overlay.toolbarLabel": "Annotation tools",
  "overlay.toolsGroup": "Tools",
  "overlay.colorGroup": "Annotation color",
  "overlay.historyGroup": "History",
  "overlay.select": "Select or move",
  "overlay.selectTitle": "Select / move (V)",
  "overlay.rectangle": "Rectangle",
  "overlay.rectangleTitle": "Rectangle (R)",
  "overlay.ellipse": "Ellipse",
  "overlay.ellipseTitle": "Ellipse (E)",
  "overlay.arrow": "Arrow",
  "overlay.arrowTitle": "Arrow (A)",
  "overlay.freehand": "Freehand",
  "overlay.freehandTitle": "Freehand (P)",
  "overlay.pin": "Numbered pin",
  "overlay.pinTitle": "Numbered pin (N)",
  "overlay.color.yellow": "Yellow",
  "overlay.color.orange": "Orange",
  "overlay.color.red": "Red",
  "overlay.color.pink": "Pink",
  "overlay.color.purple": "Purple",
  "overlay.color.blue": "Blue",
  "overlay.color.teal": "Teal",
  "overlay.color.green": "Green",
  "overlay.undo": "Undo",
  "overlay.undoTitle": "Undo (Ctrl+Z)",
  "overlay.redo": "Redo",
  "overlay.redoTitle": "Redo (Ctrl+Shift+Z)",
  "overlay.delete": "Delete selected",
  "overlay.deleteTitle": "Delete selected (Delete)",
  "overlay.clear": "Clear all annotations",
  "overlay.clearTitle": "Clear all annotations (Shift+Delete)",
  "overlay.close": "Close overlay",
  "overlay.closeTitle": "Close overlay",
  "overlay.zoomIn": "Zoom in",
  "overlay.zoomOut": "Zoom out",
  "overlay.zoomReset": "Fit to screen",
  "overlay.hint": "Draw on the frozen page. Notes live in the Atrium Capture side panel.",
  "overlay.missingDraft": "Missing draft id in overlay URL.",
  "overlay.noDraft": "No draft is loaded.",
  "overlay.closing": "Closing overlay…",
  "overlay.previewFailed": "Screenshot preview failed to load; annotations still use the media bounds.",
  "overlay.addedShape": "Added {shape}.",
  "overlay.cleared": "Cleared annotations.",
  "overlay.savedError": "Could not save annotations: {message}",
  "overlay.shape.rectangle": "rectangle",
  "overlay.shape.ellipse": "ellipse",
  "overlay.shape.arrow": "arrow",
  "overlay.shape.freehand": "freehand stroke",
  "overlay.shape.pin": "pin",
  "overlay.statusDraftUnavailable": "Draft unavailable.",
} as const;

type CatalogKey = keyof typeof en;

const cs: Record<CatalogKey, string> = {
  "app.name": "Atrium Capture",
  "app.subtitle": "Vizuální sběr a důkazy",
  "status.connected": "Připojeno",
  "status.unverified": "Neověřeno",
  "status.offline": "Offline",
  "header.theme": "Motiv",
  "header.language": "Jazyk",
  "conn.heading": "Připojení",
  "conn.summaryDisconnected": "Nepřipojeno",
  "conn.summaryConnected": "Připojeno",
  "conn.summaryUnverified": "Token uložen — neověřen",
  "conn.serverUrl": "URL serveru",
  "conn.token": "Omezený osobní přístupový token",
  "conn.tokenPlaceholder": "atr_pat_…",
  "conn.tokenSavedPlaceholder": "Uložený token (pro nahrazení zadejte nový)",
  "conn.tokenHint":
    "Použijte token atr_pat_ s minimálními právy a scope capture:write (nikdy správcovské scope). Ukládá se pouze do tohoto profilu prohlížeče a odesílá se jen na výše uvedenou adresu serveru.",
  "conn.connect": "Připojit",
  "conn.disconnect": "Odpojit",
  "conn.checking": "Ověřuji Atrium…",
  "conn.connectedTo": "Připojeno k {host}{project} ({count} projekt).",
  "conn.connectedToMany": "Připojeno k {host}{project} ({count} projektů).",
  "conn.savedUnverified": "Uloženo, ale připojení selhalo: {message}",
  "conn.hostPermissionRequired": "Pro připojení je potřeba oprávnění k {origin}.",
  "conn.disconnectedStatus": "Odpojeno. Uložený token byl z tohoto profilu prohlížeče odstraněn.",
  "conn.profileLine": "{name} · {email}",
  "conn.scopes": "Scope tokenu: {scopes}",
  "conn.patRequired": "Omezený PAT",
  "conn.readOnly": "jen pro čtení",
  "conn.tokenSaved": "Token uložen (skrytý)",
  "project.label": "Projekt",
  "project.select": "Vyberte projekt",
  "project.none": "Není vybrán žádný projekt",
  "project.noProjects": "Tomuto tokenu nejsou dostupné žádné projekty.",
  "project.role": "Role: {role}",
  "project.roleUnknown": "Role: neznámá",
  "project.tokenRestricted": "Povoleno tokenem",
  "destination.heading": "Cíl",
  "destination.project": "Projekt",
  "destination.task": "Úkol",
  "destination.noTask": "Bez úkolu (jen projektový sběr)",
  "destination.createTask": "Po nahrání vytvořit úkol ze snímku",
  "destination.taskTitle": "Název úkolu",
  "destination.taskTitlePlaceholder": "Co je potřeba opravit?",
  "destination.tasksUnavailable": "Úkoly pro tento projekt nejsou dostupné ({message}). Nahrání bude fungovat.",
  "destination.loadingTasks": "Načítám úkoly…",
  "destination.tasksLoaded": "Dostupné úkoly: {count}.",
  "destination.taskRequired": "Zadejte název úkolu nebo zrušte vytvoření úkolu.",
  "capture.heading": "Snímek",
  "capture.tabChecking": "Kontroluji aktuální kartu…",
  "capture.noActiveTab": "Žádná aktivní karta.",
  "capture.unsupportedPage": "Tuto stránku nelze zachytit. Otevřete stránku http(s).",
  "capture.tabUnavailable": "Aktuální karta není dostupná.",
  "capture.button": "Zachytit aktuální kartu",
  "capture.hint":
    "Zmrazí viditelnou kartu v překryvu na stránce. Poznámky zůstávají v tomto panelu; tvary se ukládají v normalizovaných souřadnicích.",
  "capture.capturing": "Zachytávám aktuální kartu…",
  "capture.overlayOpened": "Překryv je otevřen na stránce — nakreslete anotace.",
  "capture.clickIconFirst":
    "Kartu se nepodařilo zachytit. Klikněte na ikonu Atrium Capture na panelu nástrojů a zkuste to znovu.",
  "capture.draftSavedOverlayFailed":
    "Snímek byl uložen jako místní koncept, ale překryv na této stránce nešlo otevřít.",
  "capture.sent": "Snímek odeslán do Atria.",
  "draft.heading": "Koncept",
  "draft.listLabel": "Místní koncepty",
  "draft.none": "Zatím žádné místní koncepty.",
  "draft.context": "{title} — {url}",
  "draft.untitled": "Bez názvu",
  "draft.meta": "{width}×{height} px · {count} anotace",
  "draft.metaMany": "{width}×{height} px · {count} anotací",
  "draft.offlineNote": "Uloženo místně v tomto profilu prohlížeče. Pro odeslání do Atria se připojte.",
  "draft.connectedNote": "Připojeno. Až budete připraveni, koncept odešlete pomocí Odeslat do Atria.",
  "draft.queueNote": "Zařazeno k odeslání: {status}",
  "draft.noAnnotations": "Zatím žádné anotace. Nakreslete je v překryvu na stránce.",
  "draft.summaryLabel": "Shrnutí pro Atrium",
  "draft.summaryPlaceholder": "Na co se má agent zaměřit?",
  "draft.editOnPage": "Upravit na stránce",
  "draft.send": "Odeslat do Atria",
  "draft.discard": "Zahodit",
  "draft.confirmDiscard": "Potvrdit zahození",
  "draft.openingOverlay": "Otevírám překryv na aktivní kartě…",
  "draft.overlayOpened": "Překryv je otevřen na stránce.",
  "draft.sending": "Odesílám snímek do Atria…",
  "draft.savedLocally": "Uloženo místně.",
  "draft.savingNote": "Ukládám poznámku…",
  "draft.noteSaved": "Poznámka uložena místně.",
  "draft.savingSummary": "Ukládám shrnutí…",
  "draft.discardStatus": "Koncept zahozen.",
  "draft.lastUploadFailed": "Poslední odeslání selhalo: {message}",
  "draft.notePlaceholder": "Přidejte poznámku k této anotaci…",
  "draft.noteAria": "Poznámka k {shape}",
  "draft.placeholderNoDraft": "Žádné místní koncepty",
  "draft.count": "{count} / {max} místní koncept",
  "draft.countMany": "{count} / {max} místních konceptů",
  "draft.listItem": "{title} · {badge}",
  "draft.selected": "vybráno",
  "draft.queuedUpload": "Odeslání ve frontě",
  "annotation.rectangle": "Obdélník",
  "annotation.ellipse": "Elipsa",
  "annotation.arrow": "Šipka",
  "annotation.freehand": "Volnou rukou",
  "annotation.pin": "Špendlík {number}",
  "badge.rectangle": "RECT",
  "badge.ellipse": "OVAL",
  "badge.arrow": "ARROW",
  "badge.freehand": "PEN",
  "upload.local": "Místní",
  "upload.queued": "Ve frontě",
  "upload.uploading": "Nahrává se",
  "upload.retry_wait": "Čeká na opakování",
  "upload.failed": "Selhalo",
  "upload.sent": "Odesláno",
  "receipt.heading": "Poslední odeslání",
  "receipt.captureId": "Snímek",
  "receipt.roundId": "Kolo",
  "receipt.createTask": "Vytvořit úkol ze snímku",
  "receipt.attachTask": "Připojit k vybranému úkolu",
  "receipt.taskTitle": "Název úkolu",
  "receipt.taskTitlePlaceholder": "Opravit vizuální problém",
  "receipt.taskCreated": "Úkol vytvořen: {title}",
  "receipt.taskAttached": "Snímek připojen k úkolu.",
  "receipt.selectTaskFirst": "Nejprve vyberte úkol v sekci Cíl.",
  "settings.heading": "Nastavení",
  "settings.language": "Jazyk",
  "settings.lang.en": "English",
  "settings.lang.cs": "Čeština",
  "settings.theme": "Motiv",
  "settings.theme.atrium-dark": "Atrium Dark",
  "settings.theme.atrium-light": "Atrium Light",
  "settings.theme.atrium-brand": "Atrium Brand",
  "settings.theme.atrium-high-contrast": "Vysoký kontrast",
  "settings.offlineExport": "Exportovat offline balíček",
  "settings.importLabel": "Importovat offline balíček",
  "settings.clearDrafts": "Vymazat místní koncepty",
  "settings.confirmClearDrafts": "Potvrdit vymazání konceptů",
  "settings.draftsCleared": "Místní koncepty vymazány.",
  "settings.exported": "Offline balíček exportován ({count} koncept).",
  "settings.exportedMany": "Offline balíček exportován ({count} konceptů).",
  "settings.imported": "Z offline balíčku importováno {count} koncept(ů).",
  "settings.importFailed": "Import selhal: {message}",
  "settings.exportEmpty": "Nejsou žádné místní koncepty k exportu.",
  "settings.queueHeading": "Fronta offline odeslání",
  "settings.retryQueue": "Zopakovat odeslání z fronty",
  "settings.queueEmpty": "Fronta odeslání je prázdná.",
  "settings.queueSummary": "{count} ve frontě · další pokus za {seconds}s",
  "settings.queueSummaryReady": "{count} ve frontě · připraveno k opakování",
  "settings.processingQueue": "Zpracovávám frontu odeslání…",
  "footer.noDrafts": "Žádné místní koncepty",
  "footer.version": "Atrium Capture",
  "time.seconds": "{n}s",
  "error.network": "Atrium není dostupné. Koncept zůstává místně a bude zařazen k opakování.",
  "error.authRequired": "Nejprve se k Atriu připojte omezeným PAT.",
  "error.invalidToken": "Token Atria je neplatný, vypršel nebo byl zrušen. Odpojte se a připojte nový PAT.",
  "error.invalidCredentials": "Atrium odmítlo přihlašovací údaje. Odpojte se a připojte nový PAT.",
  "error.sessionExpired": "Relace Atria vypršela. Připojte se znovu.",
  "error.forbidden": "Tento token nebo účet nemá pro tuto akci oprávnění.",
  "error.insufficientScope": "Tokenu chybí potřebný scope nebo je jen pro čtení. Použijte omezený PAT s capture:write a task:write.",
  "error.notFound": "Nenalezeno nebo k tomu tento token nemá přístup.",
  "error.conflict": "Atrium hlásí konflikt; obnovte a zkuste to znovu.",
  "error.idempotencyConflict": "Tento koncept už byl nahrán s jiným obsahem.",
  "error.payloadTooLarge": "Snímek je příliš velký pro limit nahrávání Atria ({max}).",
  "error.unsupportedMediaType": "Atrium nepřijalo tento typ média.",
  "error.rateLimited": "Dosažen limit požadavků Atria. Zkuste to znovu za {seconds}s.",
  "error.validationFailed": "Atrium odmítlo data snímku: {message}",
  "error.notConnected": "Před odesláním se připojte k Atriu v postranním panelu.",
  "error.notConnectedUnverified": "Připojení k Atriu není ověřené; nejprve se připojte v postranním panelu.",
  "error.projectRequired": "Není vybrán žádný projekt. Připojte se znovu nebo vyberte projekt.",
  "error.unsupportedPage": "Tuto stránku nelze zachytit; otevřete stránku http(s).",
  "error.noActiveTab": "Žádná aktivní karta.",
  "error.captureUnavailable":
    "Kartu se nepodařilo zachytit. Klikněte na ikonu Atrium Capture na kartě a zkuste to znovu.",
  "error.captureFailed": "Prohlížeč vrátil nečitelný snímek.",
  "error.storageFull": "Místní úložiště konceptů je plné. Zahoďte starý koncept a zkuste to znovu.",
  "error.overlayUnavailable": "Překryv na této kartě nešlo otevřít.",
  "error.notFoundDraft": "Koncept nenalezen.",
  "error.notFoundAnnotation": "Anotace nenalezena.",
  "error.notFoundDraftForOverlay": "Pro úpravu překryvu otevřete zachycenou stránku http(s) v aktivní kartě.",
  "error.tasksUnavailable": "Úkoly pro tento projekt nejsou dostupné.",
  "error.readOnlyToken": "Tento PAT je jen pro čtení. Použijte omezený PAT s capture:write (ne jen pro čtení).",
  "error.adminToken": "Použijte PAT s minimálními právy bez správcovských scope (ops:admin, token:manage, audit:read).",
  "error.notPat": "Použijte omezený osobní přístupový token Atria (atr_pat_…).",
  "error.missingCaptureScope": "PAT musí obsahovat scope capture:write.",
  "error.unscopedToken": "Tento PAT nemá žádné scope. Vytvořte token s minimálními právy a scope capture:write.",
  "error.invalidBundle": "Soubor není platný offline balíček Atrium Capture.",
  "error.unknown": "Neočekávaná chyba.",
  "error.retryAfter": "Zkuste to znovu za {seconds}s.",
  "error.http": "Požadavek na Atrium selhal (HTTP {status}).",
  "overlay.title": "Atrium Capture — anotace",
  "overlay.canvasLabel": "Plátno anotací zmrazené stránky",
  "overlay.toolbarLabel": "Nástroje anotací",
  "overlay.toolsGroup": "Nástroje",
  "overlay.colorGroup": "Barva anotace",
  "overlay.historyGroup": "Historie",
  "overlay.select": "Vybrat nebo přesunout",
  "overlay.selectTitle": "Vybrat / přesunout (V)",
  "overlay.rectangle": "Obdélník",
  "overlay.rectangleTitle": "Obdélník (R)",
  "overlay.ellipse": "Elipsa",
  "overlay.ellipseTitle": "Elipsa (E)",
  "overlay.arrow": "Šipka",
  "overlay.arrowTitle": "Šipka (A)",
  "overlay.freehand": "Volnou rukou",
  "overlay.freehandTitle": "Volnou rukou (P)",
  "overlay.pin": "Číslovaný špendlík",
  "overlay.pinTitle": "Číslovaný špendlík (N)",
  "overlay.color.yellow": "Žlutá",
  "overlay.color.orange": "Oranžová",
  "overlay.color.red": "Červená",
  "overlay.color.pink": "Růžová",
  "overlay.color.purple": "Fialová",
  "overlay.color.blue": "Modrá",
  "overlay.color.teal": "Tyrkysová",
  "overlay.color.green": "Zelená",
  "overlay.undo": "Zpět",
  "overlay.undoTitle": "Zpět (Ctrl+Z)",
  "overlay.redo": "Vpřed",
  "overlay.redoTitle": "Vpřed (Ctrl+Shift+Z)",
  "overlay.delete": "Smazat vybrané",
  "overlay.deleteTitle": "Smazat vybrané (Delete)",
  "overlay.clear": "Vymazat všechny anotace",
  "overlay.clearTitle": "Vymazat všechny anotace (Shift+Delete)",
  "overlay.close": "Zavřít překryv",
  "overlay.closeTitle": "Zavřít překryv",
  "overlay.zoomIn": "Přiblížit",
  "overlay.zoomOut": "Oddálit",
  "overlay.zoomReset": "Přizpůsobit obrazovce",
  "overlay.hint": "Kreslete na zmrazené stránce. Poznámky jsou v postranním panelu Atrium Capture.",
  "overlay.missingDraft": "V URL překryvu chybí id konceptu.",
  "overlay.noDraft": "Není načten žádný koncept.",
  "overlay.closing": "Zavírám překryv…",
  "overlay.previewFailed": "Náhled snímku se nepodařilo načíst; anotace dál používají rozměry média.",
  "overlay.addedShape": "Přidáno: {shape}.",
  "overlay.cleared": "Anotace vymazány.",
  "overlay.savedError": "Anotace se nepodařilo uložit: {message}",
  "overlay.shape.rectangle": "obdélník",
  "overlay.shape.ellipse": "elipsa",
  "overlay.shape.arrow": "šipka",
  "overlay.shape.freehand": "tah volnou rukou",
  "overlay.shape.pin": "špendlík",
  "overlay.statusDraftUnavailable": "Koncept není dostupný.",
};

export type MessageKey = CatalogKey;
export type MessageParams = Record<string, string | number>;

const catalogs: Record<Language, Record<CatalogKey, string>> = { en, cs };

let activeLanguage: Language = "en";

export function normalizeLanguage(value: unknown): Language {
  return value === "cs" ? "cs" : "en";
}

export function getLanguage(): Language {
  return activeLanguage;
}

export function setLanguage(language: unknown): Language {
  activeLanguage = normalizeLanguage(language);
  try {
    localStorage.setItem(LANGUAGE_STORAGE_KEY, activeLanguage);
  } catch {
    // localStorage may be unavailable in locked-down profiles
  }
  return activeLanguage;
}

export function loadLanguage(): Language {
  try {
    activeLanguage = normalizeLanguage(localStorage.getItem(LANGUAGE_STORAGE_KEY));
  } catch {
    activeLanguage = "en";
  }
  return activeLanguage;
}

export function interpolate(template: string, params?: MessageParams): string {
  if (!params) return template;
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (match, key: string) => {
    const value = params[key];
    return value === undefined ? match : String(value);
  });
}

/** Translate a catalog key; unknown keys return the key so missing strings are visible in tests. */
export function t(key: MessageKey, params?: MessageParams, language: Language = activeLanguage): string {
  const catalog = catalogs[language] ?? catalogs.en;
  const template = catalog[key] ?? en[key] ?? key;
  return interpolate(template, params);
}

export function hasMessageKey(key: string): key is MessageKey {
  return Object.prototype.hasOwnProperty.call(en, key);
}

export function catalogKeys(language: Language = "en"): string[] {
  return Object.keys(catalogs[language]).sort();
}

/** Maps an extension/API error code or HTTP status to a localized, non-secret message. */
export function describeError(
  error: { code?: string; status?: number; message?: string; details?: unknown },
  language: Language = activeLanguage,
): string {
  const code = String(error.code ?? "").toLowerCase();
  const status = typeof error.status === "number" ? error.status : undefined;
  const details = (error.details && typeof error.details === "object"
    ? (error.details as Record<string, unknown>)
    : {}) ?? {};
  const retryAfterMs =
    typeof details.retry_after_ms === "number"
      ? details.retry_after_ms
      : typeof details.retry_after_ms === "string"
        ? Number(details.retry_after_ms)
        : undefined;
  const seconds =
    retryAfterMs !== undefined && Number.isFinite(retryAfterMs) && retryAfterMs > 0
      ? Math.max(1, Math.ceil(retryAfterMs / 1000))
      : undefined;
  switch (code) {
    case "network_error":
    case "extension_error":
      return t("error.network", undefined, language);
    case "auth_required":
      return t("error.authRequired", undefined, language);
    case "invalid_token":
      return t("error.invalidToken", undefined, language);
    case "invalid_credentials":
      return t("error.invalidCredentials", undefined, language);
    case "session_expired":
      return t("error.sessionExpired", undefined, language);
    case "forbidden":
      return t("error.forbidden", undefined, language);
    case "insufficient_scope":
      return t("error.insufficientScope", undefined, language);
    case "not_found":
    case "not_found_draft":
      return code === "not_found_draft"
        ? t("error.notFoundDraft", undefined, language)
        : t("error.notFound", undefined, language);
    case "not_found_annotation":
      return t("error.notFoundAnnotation", undefined, language);
    case "conflict":
      return t("error.conflict", undefined, language);
    case "idempotency_conflict":
      return t("error.idempotencyConflict", undefined, language);
    case "payload_too_large": {
      const maxBytes = typeof details.max_bytes === "number" ? details.max_bytes : undefined;
      const max = maxBytes ? `${Math.round(maxBytes / (1024 * 1024))} MiB` : "limit";
      return t("error.payloadTooLarge", { max }, language);
    }
    case "unsupported_media_type":
      return t("error.unsupportedMediaType", undefined, language);
    case "rate_limited": {
      const wait = seconds ?? (status === 429 ? 30 : 5);
      return t("error.rateLimited", { seconds: wait }, language);
    }
    case "validation_failed": {
      const message = String(error.message ?? "").trim();
      return message
        ? t("error.validationFailed", { message }, language)
        : t("error.validationFailed", { message: t("error.unknown", undefined, language) }, language);
    }
    case "not_connected":
      return t("error.notConnected", undefined, language);
    case "not_connected_unverified":
      return t("error.notConnectedUnverified", undefined, language);
    case "project_required":
      return t("error.projectRequired", undefined, language);
    case "unsupported_page":
      return t("error.unsupportedPage", undefined, language);
    case "no_active_tab":
      return t("error.noActiveTab", undefined, language);
    case "capture_unavailable":
      return t("error.captureUnavailable", undefined, language);
    case "capture_failed":
      return t("error.captureFailed", undefined, language);
    case "storage_full":
      return t("error.storageFull", undefined, language);
    case "overlay_unavailable":
      return t("error.overlayUnavailable", undefined, language);
    case "not_found_draft_for_overlay":
      return t("error.notFoundDraftForOverlay", undefined, language);
    case "tasks_unavailable":
      return t("error.tasksUnavailable", undefined, language);
    case "read_only_token":
      return t("error.readOnlyToken", undefined, language);
    case "admin_token":
      return t("error.adminToken", undefined, language);
    case "not_pat":
      return t("error.notPat", undefined, language);
    case "missing_capture_scope":
      return t("error.missingCaptureScope", undefined, language);
    case "unscoped_token":
      return t("error.unscopedToken", undefined, language);
    case "invalid_bundle":
      return t("error.invalidBundle", undefined, language);
    default:
      if (code.startsWith("http_") && typeof status === "number") {
        if (status === 401) return t("error.authRequired", undefined, language);
        if (status === 403) return t("error.forbidden", undefined, language);
        if (status === 404) return t("error.notFound", undefined, language);
        if (status === 409) return t("error.conflict", undefined, language);
        if (status === 413) return t("error.payloadTooLarge", { max: "limit" }, language);
        if (status === 429) return t("error.rateLimited", { seconds: 30 }, language);
        return t("error.http", { status }, language);
      }
      if (code === "failed" || code === "") {
        const message = String(error.message ?? "").trim();
        return message || t("error.unknown", undefined, language);
      }
      return String(error.message ?? "").trim() || t("error.unknown", undefined, language);
  }
}
