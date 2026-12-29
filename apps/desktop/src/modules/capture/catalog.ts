/**
 * Atrium Capture message catalogs (EN/CS from day one). Components must read every visible
 * string through these catalogs; Czech is typed as a complete record so missing keys fail
 * typecheck.
 */
import type { CaptureLocale } from "./types";

const en = {
  "capture.title": "Atrium Capture",
  "capture.subtitle": "Mark up a screenshot to create a task or a design study",
  "capture.connection.aria": "Capture connection status",
  "capture.status.online": "Online",
  "capture.status.offline": "Offline",
  "capture.status.reconnecting": "Reconnecting",
  "capture.status.auth.loading": "Checking sign-in…",
  "capture.status.auth.authenticated": "Signed in",
  "capture.status.auth.signed_out": "Sign in required",
  "capture.status.auth.offline": "Server offline",
  "capture.status.auth.keyring_unavailable": "Keyring unavailable",
  "capture.status.auth.unconfigured": "No server profile",
  "capture.status.profile": "Profile: {profile}",
  "capture.status.noProfile": "No server profile",
  "capture.status.queue": "{queued} queued · {failed} failed",
  "capture.status.draft": "1 draft",
  "capture.status.drafts": "{count} drafts",
  "capture.status.hotkey": "Hotkey: {hotkey}",
  "capture.status.hotkeyNone": "No hotkey",
  "capture.status.offlineBanner":
    "You are offline. Captures stay in local drafts and upload after reconnecting.",
  "capture.status.authBanner": "Sign in to upload captures. Drafts and offline export still work.",

  "capture.setup.title": "New capture",
  "capture.setup.subtitle":
    "Choose a source. Capture and recording start only after you click.",
  "capture.mode.label": "Capture mode",
  "capture.mode.screen": "Screen",
  "capture.mode.window": "Window",
  "capture.mode.region": "Region",
  "capture.sources.aria": "Capture sources",
  "capture.sources.loading": "Loading capture sources…",
  "capture.sources.empty": "No capture sources available.",
  "capture.sources.error": "Capture sources could not be loaded.",
  "capture.sources.retry": "Retry sources",
  "capture.sources.primary": "Primary",
  "capture.sources.thumbnailAlt": "Live preview of {title}",
  "capture.sources.thumbnailUnavailable": "Preview unavailable",
  "capture.sources.unavailable": "Screen capture is unavailable on this build.",
  "capture.portal.hint": "Choose a mode, then confirm the screen or window in the system dialog.",
  "capture.portal.cropHint": "Choose a screen first. Drag on the frozen image to capture just the part you need.",
  "capture.portal.choose": "Choose screen…",
  "capture.portal.discard": "Discard preview",
  "capture.portal.videoConsent": "Record the source I select, without audio.",
  "capture.portal.starting": "Waiting for screen sharing…",
  "capture.portal.unavailable": "Check the desktop portal, PipeWire and the GStreamer PipeWire plugin, then retry.",
  "capture.portal.codecs": "Install gst-plugins-good for WebM recording and playback.",
  "capture.portal.cancelled": "Screen sharing was cancelled.",
  "capture.portal.timeout": "Screen sharing timed out. Choose a source again.",
  "capture.portal.busy": "Another capture is in progress.",
  "capture.capture.button": "Capture {mode}",
  "capture.capture.screen": "Capture screen",
  "capture.capture.window": "Capture window",
  "capture.capture.region": "Capture region",
  "capture.capture.capturing": "Capturing…",
  "capture.capture.failed": "Capture failed.",
  "capture.capture.selectSource": "Select a source first.",
  "capture.capture.sourceChanged": "The capture source changed. Select the source again.",

  "capture.import.title": "Add an existing screenshot",
  "capture.import.hint":
    "Paste with Ctrl+V or choose a PNG, JPEG or WebP file up to 25 MiB.",
  "capture.import.button": "Choose screenshot…",
  "capture.import.importing": "Importing screenshot…",
  "capture.import.inputLabel": "Screenshot file",
  "capture.import.success": "Screenshot imported for annotation.",
  "capture.import.pastedName": "Pasted screenshot",
  "capture.import.fallbackName": "Imported screenshot",
  "capture.import.invalidType": "Choose a PNG, JPEG or WebP image.",
  "capture.import.tooLarge": "The image exceeds the 25 MiB limit.",
  "capture.import.decodeFailed": "The image could not be read.",
  "capture.import.dimensions": "The image dimensions are invalid.",

  "capture.region.title": "Select region",
  "capture.region.hint": "Drag on the preview to mark the region to capture.",
  "capture.region.selected": "Region {width}% × {height}%",
  "capture.region.clear": "Clear region",
  "capture.region.capture": "Capture region",
  "capture.region.invalid": "Drag a non-empty region first.",
  "capture.region.aria": "Region picker",
  "capture.region.previewMissing": "No source preview is available; drag relative to the source bounds.",

  "capture.video.title": "Record video",
  "capture.video.consent": "I confirm I want to record the selected source.",
  "capture.video.start": "Start recording",
  "capture.video.stop": "Stop recording",
  "capture.video.cancel": "Cancel recording",
  "capture.video.stopUnconfirmed": "Could not confirm that recording stopped. Try stopping or cancelling again.",
  "capture.video.recording": "Recording… {elapsed}",
  "capture.video.unavailable": "Video recording is unavailable in this build.",
  "capture.video.caps": "Up to {duration}, {width}×{height} at {fps} fps, {size}.",
  "capture.video.consentRequired": "Confirm recording consent first.",
  "capture.video.failed": "Recording failed.",
  "capture.video.finished": "Recording finished.",
  "capture.video.indicator": "Recording indicator",
  "capture.video.preview": "Local video preview",
  "capture.video.overlay": "Annotations on this video frame",
  "capture.video.play": "Play video",
  "capture.video.pause": "Pause video",
  "capture.video.position": "Video position",
  "capture.video.privacy": "The preview is muted. Creating a task or study uploads the clip with its original audio, if present. Design uses only text and timed notes.",
  "capture.video.playbackFailed": "Video could not be played. Check the original file. You can still save the draft and notes locally.",

  "capture.editor.title": "Annotate capture",
  "capture.editor.noCapture": "Capture a screen, window or region to start annotating.",
  "capture.editor.noSelection": "Nothing selected",
  "capture.editor.tools.aria": "Annotation tools",
  "capture.tool.select": "Select",
  "capture.tool.rectangle": "Rectangle",
  "capture.tool.ellipse": "Ellipse",
  "capture.tool.arrow": "Arrow",
  "capture.tool.freehand": "Freehand",
  "capture.tool.pin": "Pin",
  "capture.editor.undo": "Undo",
  "capture.editor.redo": "Redo",
  "capture.editor.delete": "Delete annotation",
  "capture.editor.zoomIn": "Zoom in",
  "capture.editor.zoomOut": "Zoom out",
  "capture.editor.zoomReset": "Fit to window",
  "capture.editor.zoomValue": "Zoom {percent}%",
  "capture.editor.color": "Annotation color",
  "capture.editor.colors.aria": "Annotation colors",
  "capture.editor.color.red": "Red",
  "capture.editor.color.yellow": "Yellow",
  "capture.editor.color.green": "Green",
  "capture.editor.color.blue": "Blue",
  "capture.editor.summary": "Summary",
  "capture.editor.summaryPlaceholder": "Describe what to fix or review (plain text).",
  "capture.editor.notes.title": "Notes",
  "capture.editor.notes.empty": "Annotations appear here with plain-text notes.",
  "capture.editor.note.label": "Note for {name}",
  "capture.editor.note.placeholder": "Plain-text note for the agent…",
  "capture.editor.annotation.rectangle": "Rectangle",
  "capture.editor.annotation.ellipse": "Ellipse",
  "capture.editor.annotation.arrow": "Arrow",
  "capture.editor.annotation.freehand": "Freehand",
  "capture.editor.annotation.pin": "Pin {number}",
  "capture.editor.selected": "Selected: {name}",
  "capture.editor.keyboardHint":
    "Shortcuts: V select · R rectangle · E ellipse · A arrow · F freehand · P pin · Z undo · Y redo · Delete remove",
  "capture.editor.media": "{width}×{height} {mime} · {size}",
  "capture.editor.captured": "Captured {when}",
  "capture.canvas.aria": "Frozen capture preview",
  "capture.canvas.scrim": "Frozen capture",

  "capture.draft.title": "Drafts & queue",
  "capture.draft.save": "Save draft",
  "capture.draft.saveCopy": "Save a copy",
  "capture.draft.retryStorage": "Retry storage",
  "capture.draft.saved": "Draft saved locally.",
  "capture.draft.saveFailed": "Draft could not be saved.",
  "capture.draft.restore": "Restore",
  "capture.recovery.found": "Unsaved edits from {when}. Restore as a new local copy?",
  "capture.recovery.restore": "Restore edits",
  "capture.recovery.discard": "Discard edits",
  "capture.recovery.error": "Could not update local recovery. Save your draft before leaving.",
  "capture.draft.delete": "Delete draft",
  "capture.draft.deleteTitle": "Delete this draft?",
  "capture.draft.discardTitle": "Discard unsaved changes?",
  "capture.draft.discardDesc": "You’ll lose any unsaved capture, notes, summary and project changes.",
  "capture.draft.discardConfirm": "Discard changes",
  "capture.draft.discardCancel": "Cancel",
  "capture.draft.deleteDesc":
    "The local draft and its annotations will be removed. Uploaded captures remain on the server.",
  "capture.draft.consequences": "Consequences",
  "capture.draft.deleteConsequence1": "Local media and annotations are removed.",
  "capture.draft.deleteConsequence2": "Any queued upload for this draft is cancelled.",
  "capture.draft.deleteConfirm": "Delete draft",
  "capture.draft.new": "New capture",
  "capture.draft.local": "Local draft",
  "capture.draft.queued": "Queued",
  "capture.draft.uploading": "Uploading…",
  "capture.draft.uploaded": "Uploaded",
  "capture.draft.failed": "Upload failed",
  "capture.draft.waitingOffline": "Waiting for connection",
  "capture.draft.waitingAuth": "Waiting for sign-in",
  "capture.draft.retry": "Retry upload",
  "capture.draft.cancel": "Cancel queued upload",
  "capture.draft.empty": "No local drafts. Capture something to get started.",
  "capture.draft.emptyImport": "No local drafts. Import a screenshot to get started.",
  "capture.draft.loading": "Loading local drafts…",
  "capture.draft.updated": "Updated {when}",
  "capture.draft.offlineNote":
    "Offline: drafts stay on this device and upload when you reconnect.",
  "capture.draft.untitled": "Untitled capture",

  "capture.destination.title": "Destination",
  "capture.destination.project": "Project",
  "capture.destination.projectPlaceholder": "Select a project",
  "capture.destination.projectRequired": "Select a project before submitting.",
  "capture.destination.task": "Task (optional)",
  "capture.destination.taskPlaceholder": "Attach to an existing task ID or leave blank",
  "capture.destination.taskHint": "Create or attach a task from the receipt after upload.",
  "capture.destination.noProjects": "No projects available from the shell.",

  "capture.submit.title": "Submit",
  "capture.submit.button": "Submit to Atrium",
  "capture.submit.saving": "Saving…",
  "capture.submit.queued": "Capture queued for upload.",
  "capture.submit.uploading": "Uploading capture…",
  "capture.submit.success": "Capture uploaded",
  "capture.submit.receipt": "Receipt",
  "capture.submit.captureId": "Capture",
  "capture.submit.roundId": "Round",
  "capture.submit.roundNumber": "Round {number}",
  "capture.submit.openHub": "Open Hub",
  "capture.submit.failed": "Upload failed.",
  "capture.submit.retryHint": "Use Retry in the drafts panel to try again.",
  "capture.submit.uploadedWarning":
    "Submitted captures are immutable. Editing creates a new local draft.",
  "capture.submit.editForked": "Editing created a new local draft.",

  "capture.actions.title": "Actions",
  "capture.actions.createTask": "Create task",
  "capture.actions.createTaskWorking": "Creating task…",
  "capture.actions.createTaskQueued": "Task created and queued.",
  "capture.actions.createTaskHeld": "Task saved. Awaiting approval.",
  "capture.actions.createStudy": "Create design study",
  "capture.actions.createStudyWorking": "Creating design study…",
  "capture.actions.createStudyDone": "Design study created.",
  "chat.open": "Upload and discuss with AI",
  "chat.question": "Question about this screenshot",
  "chat.send": "Send question",
  "chat.draft": "Draft documentation",
  "chat.review": "Documentation",
  "chat.criteria": "Acceptance criteria",
  "chat.approve": "Include the reviewed text and criteria in the task",
  "chat.queued": "Waiting for a worker…",
  "chat.running": "Preparing a response…",
  "chat.cancelled": "Question cancelled.",
  "chat.budget": "Project budget insufficient.",
  "chat.unsupported_image": "Image unavailable or unsupported. Try a smaller screenshot.",
  "chat.unavailable": "AI unavailable. You can create a task without AI.",
  "chat.retry": "Retry discussion",
  "chat.privacy": "Sending shares the image and project context with the configured model. Only approved text goes into the task.",
  "chat.close": "Close discussion",

  "capture.receipt.createTaskTitle": "Create task from capture",
  "capture.receipt.taskTitle": "Task title",
  "capture.receipt.taskTitlePlaceholder": "e.g. Fix overlapping checkout button",
  "capture.receipt.createTask": "Create visual task",
  "capture.receipt.createTaskWorking": "Creating task…",
  "capture.receipt.createTaskDone": "Task created",
  "capture.receipt.attachTitle": "Attach to existing task",
  "capture.receipt.taskId": "Task ID",
  "capture.receipt.taskIdPlaceholder": "UUID of an existing task",
  "capture.receipt.attach": "Attach capture",
  "capture.receipt.attachWorking": "Attaching…",
  "capture.receipt.attachDone": "Capture attached",
  "capture.receipt.actionFailed": "Task action failed.",
  "capture.receipt.taskActionRequiresUpload":
    "Upload the capture before creating or attaching a task.",
  "capture.receipt.taskIdRequired": "Enter a task ID.",
  "capture.receipt.taskTitleRequired": "Enter a task title.",
  "capture.receipt.linkKind": "Link",
  "capture.receipt.openTask": "Open task",

  "capture.receipt.createDesignStudyTitle": "Create design study",
  "capture.receipt.createDesignStudyDesc":
    "Starts automatic AI generation of 2–3 design variants in Studio. A human selects and approves the variant before an implementation task is created.",
  "capture.designStudy.titleLabel": "Study title",
  "capture.designStudy.sourceUnavailable": "The capture or project is unavailable. Check your access or start a text study in Studio.",
  "capture.designStudy.textContext": "The generator uses the selected screenshot’s description and notes. The original image stays out of generation. For a study without a capture, start in Studio.",
  "capture.designStudy.titlePlaceholder": "e.g. Checkout redesign",
  "capture.designStudy.titleRequired": "Enter a study title.",
  "capture.designStudy.briefHint":
    "The generator receives this screenshot’s description and notes as text. No DesignStudy task is created.",
  "capture.designStudy.create": "Create design study",
  "capture.designStudy.creating": "Creating study…",
  "capture.designStudy.created": "Design study created — generating variants",
  "capture.designStudy.generating": "Generating variants",
  "capture.designStudy.ready": "Variants ready",
  "capture.designStudy.failed": "Generation failed",
  "capture.designStudy.saved": "Study saved",
  "capture.designStudy.restore": "The local draft changed. Restore it before creating another study.",
  "capture.designStudy.pending": "Studio confirmed the study. Retry storage to save the confirmation locally.",
  "capture.designStudy.expired": "The earlier request may have succeeded. Check the project in Studio before creating a new study.",
  "capture.designStudy.replaceExpired": "I checked Studio. Create a new study",
  "capture.designStudy.open": "Open design study",
  "capture.designStudy.openHint":
    "Opens the Studio study detail. Variants stay unapproved until a human selects one there; no branch is merged automatically.",
  "capture.designStudy.error": "Could not create the design study.",
  "capture.designStudy.unavailable":
    "Creating a design study is not available in this build.",
  "capture.designStudy.studyId": "Study",

  "capture.offline.export": "Export offline bundle",
  "capture.offline.import": "Import offline bundle",
  "capture.offline.exportTitle": "Export offline bundle",
  "capture.offline.exportDesc":
    "Captured evidence and annotations only. Tokens, profile settings and queue credentials are never included.",
  "capture.offline.importTitle": "Import offline bundle",
  "capture.offline.importDesc": "Paste a bundle exported from Atrium Capture Desktop. Each item is saved as a new local copy.",
  "capture.offline.bundleJson": "Bundle JSON",
  "capture.offline.download": "Download JSON",
  "capture.offline.importAction": "Import bundle",
  "capture.offline.importPlaceholder": "Paste offline bundle JSON…",
  "capture.offline.close": "Close",
  "capture.offline.exported": "Bundle ready ({size}).",
  "capture.offline.exportEmpty": "No drafts to export.",
  "capture.offline.exportLimit": "These drafts are too large for one offline bundle. Nothing was exported. Your local drafts are unchanged.",
  "capture.offline.exportFailed": "Could not export the bundle. Your local drafts are unchanged.",
  "capture.offline.imported": "Imported {count} draft(s).",
  "capture.offline.importInvalid": "The offline bundle is invalid.",

  "capture.error.auth": "Sign in again to continue.",
  "capture.error.forbidden": "You do not have permission for this action.",
  "capture.error.forbiddenScope": "This token lacks the required scope.",
  "capture.error.notFound": "The project, task or capture was not found.",
  "capture.error.conflict": "This capture conflicts with an earlier request.",
  "capture.error.taskAlreadyRequested": "Check the project for an existing task from this capture. No new task was created.",
  "capture.error.tooLarge": "The capture exceeds the server size limit.",
  "capture.error.rateLimited": "Too many uploads. Try again in {seconds}s.",
  "capture.error.network": "The server is unreachable. The draft is saved locally.",
  "capture.error.validation": "The capture data is invalid.",
  "capture.error.generic": "The request failed.",
  "capture.error.invalidResponse": "The server confirmation doesn’t match this capture. Check the project before retrying.",
  "capture.error.projectRequired": "Select a project before uploading.",
  "capture.error.server": "The server failed to process the capture. Try again later.",
  "capture.error.unsupportedMedia": "The server rejected the media type.",
  "capture.error.storage": "Local draft storage failed.",
  "capture.error.draftChanged": "This draft changed in another window. Save your edits as a copy.",
  "capture.error.draftRemoved": "This draft was deleted in another window.",
  "capture.error.draftBusy": "An upload is already in progress for this draft.",
  "capture.error.draftMedia": "The saved media does not match this draft.",
  "capture.error.draftQuota": "Local storage is full. Delete an unused draft and try again.",
  "capture.error.partialImport": "Import stopped. Some copies may remain in the draft list. Check them before importing again.",
  "capture.error.captureBackend": "Screen capture is unavailable on this build.",
  "capture.error.hotkey": "Global hotkey is unavailable.",
  "capture.error.videoUnavailable": "Video recording is unavailable on this build.",
  "capture.error.videoBusy": "A recording is already in progress. Stop it in the window where you started it.",
  "capture.error.videoEnded": "This recording is no longer active.",
  "capture.error.videoRejected": "Recording stopped. The video was invalid or exceeded the recording limits and could not be saved.",
  "capture.error.videoConsent": "Recording requires explicit consent.",
  "capture.error.videoLimit": "Recording settings exceed the allowed caps.",
  "capture.error.videoDuration": "Recording reached the maximum duration.",
  "capture.error.provider": "Capture failed. Check the selected source and try again.",
  "capture.error.offlineBundle": "The offline bundle is invalid.",
  "capture.error.designStudyNetwork":
    "The server is unreachable. The capture is saved locally; retry creating the design study.",
  "capture.error.designStudyServer":
    "The server failed to create the design study. Try again later.",
  "capture.error.designStudyValidation": "The design study request is invalid.",
  "capture.error.designStudyGeneric": "Creating the design study failed. Try again.",
} as const;

export type CaptureMessageKey = keyof typeof en;
export type CaptureMessageParams = Record<string, string | number>;

/** Czech catalog is a complete record; missing or extra keys fail typecheck. */
const cs: Record<CaptureMessageKey, string> = {
  "capture.title": "Atrium Capture",
  "capture.subtitle": "Vyznačte změny na snímku a vytvořte úkol nebo studii",
  "capture.connection.aria": "Stav připojení Capture",
  "capture.status.online": "Online",
  "capture.status.offline": "Offline",
  "capture.status.reconnecting": "Připojování…",
  "capture.status.auth.loading": "Kontrola přihlášení…",
  "capture.status.auth.authenticated": "Přihlášeno",
  "capture.status.auth.signed_out": "Vyžaduje přihlášení",
  "capture.status.auth.offline": "Server je offline",
  "capture.status.auth.keyring_unavailable": "Keyring není dostupný",
  "capture.status.auth.unconfigured": "Žádný profil serveru",
  "capture.status.profile": "Profil: {profile}",
  "capture.status.noProfile": "Žádný profil serveru",
  "capture.status.queue": "{queued} ve frontě · {failed} selhalo",
  "capture.status.draft": "1 koncept",
  "capture.status.drafts": "Koncepty: {count}",
  "capture.status.hotkey": "Zkratka: {hotkey}",
  "capture.status.hotkeyNone": "Bez zkratky",
  "capture.status.offlineBanner":
    "Jste offline. Snímky zůstávají v lokálních konceptech a odešlou se po obnovení připojení.",
  "capture.status.authBanner":
    "Pro odesílání se přihlaste. Koncepty a offline export fungují i bez přihlášení.",

  "capture.setup.title": "Nový snímek",
  "capture.setup.subtitle": "Vyberte zdroj. Zachytávání i nahrávání začne až po kliknutí.",
  "capture.mode.label": "Režim zachytávání",
  "capture.mode.screen": "Obrazovka",
  "capture.mode.window": "Okno",
  "capture.mode.region": "Oblast",
  "capture.sources.aria": "Zdroje zachytávání",
  "capture.sources.loading": "Načítání zdrojů…",
  "capture.sources.empty": "Nejsou dostupné žádné zdroje zachytávání.",
  "capture.sources.error": "Zdroje zachytávání se nepodařilo načíst.",
  "capture.sources.retry": "Zkusit znovu",
  "capture.sources.primary": "Hlavní",
  "capture.sources.thumbnailAlt": "Živý náhled: {title}",
  "capture.sources.thumbnailUnavailable": "Náhled není dostupný",
  "capture.sources.unavailable": "Zachytávání obrazovky není v této sestavě dostupné.",
  "capture.portal.hint": "Zvolte režim a poté v systémovém dialogu potvrďte obrazovku nebo okno.",
  "capture.portal.cropHint": "Nejprve vyberte obrazovku. Na pořízeném snímku pak tažením označte požadovanou oblast.",
  "capture.portal.choose": "Vybrat obrazovku…",
  "capture.portal.discard": "Zahodit náhled",
  "capture.portal.videoConsent": "Nahrát vybraný zdroj bez zvuku.",
  "capture.portal.starting": "Čeká se na sdílení obrazovky…",
  "capture.portal.unavailable": "Zkontrolujte portál pracovní plochy, PipeWire a zásuvný modul PipeWire pro GStreamer a zkuste to znovu.",
  "capture.portal.codecs": "Pro nahrávání a přehrávání videa WebM nainstalujte balíček gst-plugins-good.",
  "capture.portal.cancelled": "Sdílení obrazovky bylo zrušeno.",
  "capture.portal.timeout": "Čas pro potvrzení sdílení vypršel. Vyberte zdroj znovu.",
  "capture.portal.busy": "Právě probíhá jiné snímání.",
  "capture.capture.button": "Zachytit {mode}",
  "capture.capture.screen": "Zachytit obrazovku",
  "capture.capture.window": "Zachytit okno",
  "capture.capture.region": "Zachytit oblast",
  "capture.capture.capturing": "Zachytávání…",
  "capture.capture.failed": "Zachycení selhalo.",
  "capture.capture.selectSource": "Nejprve vyberte zdroj.",
  "capture.capture.sourceChanged": "Zdroj snímku se změnil. Vyberte ho znovu.",

  "capture.import.title": "Přidat existující snímek",
  "capture.import.hint":
    "Vložte snímek pomocí Ctrl+V nebo vyberte soubor PNG, JPEG či WebP do 25 MiB.",
  "capture.import.button": "Vybrat snímek…",
  "capture.import.importing": "Načítání snímku…",
  "capture.import.inputLabel": "Soubor se snímkem",
  "capture.import.success": "Snímek byl načten k anotaci.",
  "capture.import.pastedName": "Vložený snímek",
  "capture.import.fallbackName": "Importovaný snímek",
  "capture.import.invalidType": "Vyberte obrázek PNG, JPEG nebo WebP.",
  "capture.import.tooLarge": "Obrázek překračuje limit 25 MiB.",
  "capture.import.decodeFailed": "Obrázek se nepodařilo načíst.",
  "capture.import.dimensions": "Rozměry obrázku jsou neplatné.",

  "capture.region.title": "Vyberte oblast",
  "capture.region.hint": "Tažením v náhledu označte oblast ke zachycení.",
  "capture.region.selected": "Oblast {width} % × {height} %",
  "capture.region.clear": "Zrušit oblast",
  "capture.region.capture": "Zachytit oblast",
  "capture.region.invalid": "Nejprve tažením označte neprázdnou oblast.",
  "capture.region.aria": "Výběr oblasti",
  "capture.region.previewMissing":
    "Náhled zdroje není dostupný; tahejte relativně k hranicím zdroje.",

  "capture.video.title": "Nahrát video",
  "capture.video.consent": "Potvrzuji, že chci nahrát vybraný zdroj.",
  "capture.video.start": "Spustit nahrávání",
  "capture.video.stop": "Zastavit nahrávání",
  "capture.video.cancel": "Zrušit nahrávání",
  "capture.video.stopUnconfirmed": "Ukončení nahrávání se nepodařilo potvrdit. Zkuste ho znovu zastavit nebo zrušit.",
  "capture.video.recording": "Nahrávání… {elapsed}",
  "capture.video.unavailable": "Nahrávání videa není v této sestavě dostupné.",
  "capture.video.caps": "Max. {duration}, {width}×{height} při {fps} snímcích/s, {size}.",
  "capture.video.consentRequired": "Nejprve potvrďte souhlas s nahráváním.",
  "capture.video.failed": "Nahrávání selhalo.",
  "capture.video.finished": "Nahrávání dokončeno.",
  "capture.video.indicator": "Indikátor nahrávání",
  "capture.video.preview": "Místní náhled videa",
  "capture.video.overlay": "Anotace na tomto snímku videa",
  "capture.video.play": "Přehrát video",
  "capture.video.pause": "Pozastavit video",
  "capture.video.position": "Pozice ve videu",
  "capture.video.privacy": "Náhled je ztlumený. Při vytvoření úkolu nebo studie se video nahraje včetně případného původního zvuku. Design použije jen text a časované poznámky.",
  "capture.video.playbackFailed": "Video se nepodařilo přehrát. Zkontrolujte původní soubor. Koncept i poznámky můžete dál uložit místně.",

  "capture.editor.title": "Okomentovat snímek",
  "capture.editor.noCapture": "Zachyťte obrazovku, okno nebo oblast a začněte kreslit.",
  "capture.editor.noSelection": "Nic není vybráno",
  "capture.editor.tools.aria": "Nástroje anotací",
  "capture.tool.select": "Vybrat",
  "capture.tool.rectangle": "Obdélník",
  "capture.tool.ellipse": "Elipsa",
  "capture.tool.arrow": "Šipka",
  "capture.tool.freehand": "Volná ruka",
  "capture.tool.pin": "Špendlík",
  "capture.editor.undo": "Zpět",
  "capture.editor.redo": "Vpřed",
  "capture.editor.delete": "Smazat anotaci",
  "capture.editor.zoomIn": "Přiblížit",
  "capture.editor.zoomOut": "Oddálit",
  "capture.editor.zoomReset": "Přizpůsobit oknu",
  "capture.editor.zoomValue": "Přiblížení {percent} %",
  "capture.editor.color": "Barva anotace",
  "capture.editor.colors.aria": "Barvy anotací",
  "capture.editor.color.red": "Červená",
  "capture.editor.color.yellow": "Žlutá",
  "capture.editor.color.green": "Zelená",
  "capture.editor.color.blue": "Modrá",
  "capture.editor.summary": "Shrnutí",
  "capture.editor.summaryPlaceholder": "Popište, co opravit nebo zkontrolovat (čistý text).",
  "capture.editor.notes.title": "Poznámky",
  "capture.editor.notes.empty": "Anotace se zobrazí zde s poznámkami v čistém textu.",
  "capture.editor.note.label": "Poznámka pro {name}",
  "capture.editor.note.placeholder": "Poznámka v čistém textu pro agenta…",
  "capture.editor.annotation.rectangle": "Obdélník",
  "capture.editor.annotation.ellipse": "Elipsa",
  "capture.editor.annotation.arrow": "Šipka",
  "capture.editor.annotation.freehand": "Volná ruka",
  "capture.editor.annotation.pin": "Špendlík {number}",
  "capture.editor.selected": "Vybráno: {name}",
  "capture.editor.keyboardHint":
    "Zkratky: V vybrat · R obdélník · E elipsa · A šipka · F volná ruka · P špendlík · Z zpět · Y vpřed · Delete smazat",
  "capture.editor.media": "{width}×{height} {mime} · {size}",
  "capture.editor.captured": "Zachyceno {when}",
  "capture.canvas.aria": "Zmrazený náhled snímku",
  "capture.canvas.scrim": "Zmrazený snímek",

  "capture.draft.title": "Koncepty a fronta",
  "capture.draft.save": "Uložit koncept",
  "capture.draft.saveCopy": "Uložit kopii",
  "capture.draft.retryStorage": "Zkusit úložiště znovu",
  "capture.draft.saved": "Koncept byl uložen lokálně.",
  "capture.draft.saveFailed": "Koncept se nepodařilo uložit.",
  "capture.draft.restore": "Obnovit",
  "capture.recovery.found": "Neuložené změny z {when}. Obnovit jako novou místní kopii?",
  "capture.recovery.restore": "Obnovit změny",
  "capture.recovery.discard": "Zahodit úpravy",
  "capture.recovery.error": "Místní kopii pro obnovení se nepodařilo aktualizovat. Před odchodem uložte koncept.",
  "capture.draft.delete": "Smazat koncept",
  "capture.draft.deleteTitle": "Smazat tento koncept?",
  "capture.draft.discardTitle": "Zahodit neuložené změny?",
  "capture.draft.discardDesc": "Přijdete o neuložený snímek nebo záznam, poznámky, shrnutí i změny výběru projektu.",
  "capture.draft.discardConfirm": "Zahodit změny",
  "capture.draft.discardCancel": "Zrušit",
  "capture.draft.deleteDesc":
    "Lokální koncept a jeho anotace budou odstraněny. Odeslané snímky zůstávají na serveru.",
  "capture.draft.consequences": "Důsledky",
  "capture.draft.deleteConsequence1": "Lokální média a anotace budou odstraněny.",
  "capture.draft.deleteConsequence2": "Čekající upload tohoto konceptu bude zrušen.",
  "capture.draft.deleteConfirm": "Smazat koncept",
  "capture.draft.new": "Nový snímek",
  "capture.draft.local": "Lokální koncept",
  "capture.draft.queued": "Ve frontě",
  "capture.draft.uploading": "Odesílání…",
  "capture.draft.uploaded": "Odesláno",
  "capture.draft.failed": "Odeslání selhalo",
  "capture.draft.waitingOffline": "Čeká na připojení",
  "capture.draft.waitingAuth": "Čeká na přihlášení",
  "capture.draft.retry": "Zkusit odeslání znovu",
  "capture.draft.cancel": "Zrušit čekající upload",
  "capture.draft.empty": "Žádné lokální koncepty. Začněte zachycením snímku.",
  "capture.draft.emptyImport": "Žádné lokální koncepty. Začněte importem snímku.",
  "capture.draft.loading": "Načítání lokálních konceptů…",
  "capture.draft.updated": "Upraveno {when}",
  "capture.draft.offlineNote":
    "Offline: koncepty zůstávají v tomto zařízení a odešlou se po obnovení připojení.",
  "capture.draft.untitled": "Snímek bez názvu",

  "capture.destination.title": "Cíl",
  "capture.destination.project": "Projekt",
  "capture.destination.projectPlaceholder": "Vyberte projekt",
  "capture.destination.projectRequired": "Před odesláním vyberte projekt.",
  "capture.destination.task": "Úkol (volitelné)",
  "capture.destination.taskPlaceholder": "ID existujícího úkolu nebo prázdné",
  "capture.destination.taskHint": "Úkol vytvořte nebo připojte z potvrzení po odeslání.",
  "capture.destination.noProjects": "Shell neposkytl žádné projekty.",

  "capture.submit.title": "Odeslat",
  "capture.submit.button": "Odeslat do Atrium",
  "capture.submit.saving": "Ukládání…",
  "capture.submit.queued": "Snímek byl zařazen do fronty.",
  "capture.submit.uploading": "Odesílání snímku…",
  "capture.submit.success": "Snímek odeslán",
  "capture.submit.receipt": "Potvrzení",
  "capture.submit.captureId": "Snímek",
  "capture.submit.roundId": "Kolo",
  "capture.submit.roundNumber": "Kolo {number}",
  "capture.submit.openHub": "Otevřít Hub",
  "capture.submit.failed": "Odeslání selhalo.",
  "capture.submit.retryHint": "Zkuste znovu tlačítkem Zkusit odeslání znovu v panelu konceptů.",
  "capture.submit.uploadedWarning":
    "Odeslané snímky jsou neměnné. Úprava vytvoří nový lokální koncept.",
  "capture.submit.editForked": "Úprava vytvořila nový lokální koncept.",

  "capture.actions.title": "Akce",
  "capture.actions.createTask": "Vytvořit úkol",
  "capture.actions.createTaskWorking": "Vytváření úkolu…",
  "capture.actions.createTaskQueued": "Úkol vytvořen a zařazen do fronty.",
  "capture.actions.createTaskHeld": "Úkol uložen. Čeká na schválení.",
  "capture.actions.createStudy": "Vytvořit designovou studii",
  "capture.actions.createStudyWorking": "Vytváření designové studie…",
  "capture.actions.createStudyDone": "Designová studie vytvořena.",
  "chat.open": "Nahrát a probrat s AI",
  "chat.question": "Otázka ke snímku",
  "chat.send": "Odeslat otázku",
  "chat.draft": "Navrhnout dokumentaci",
  "chat.review": "Dokumentace",
  "chat.criteria": "Kritéria přijetí",
  "chat.approve": "Připojit zkontrolovaný text a kritéria k úkolu",
  "chat.queued": "Čekám na worker…",
  "chat.running": "Připravuji odpověď…",
  "chat.cancelled": "Dotaz byl zrušen.",
  "chat.budget": "Nedostatečný rozpočet projektu.",
  "chat.unsupported_image": "Obrázek není dostupný nebo podporovaný. Zkuste menší snímek.",
  "chat.unavailable": "AI není dostupná. Úkol lze vytvořit i bez AI.",
  "chat.retry": "Zkusit diskusi znovu",
  "chat.privacy": "Odesláním sdílíte obrázek a kontext projektu s nastaveným modelem. Do úkolu se přenese jen schválený text.",
  "chat.close": "Zavřít diskusi",

  "capture.receipt.createTaskTitle": "Vytvořit úkol ze snímku",
  "capture.receipt.taskTitle": "Název úkolu",
  "capture.receipt.taskTitlePlaceholder": "např. Opravit překrývající se tlačítko",
  "capture.receipt.createTask": "Vytvořit vizuální úkol",
  "capture.receipt.createTaskWorking": "Vytváření úkolu…",
  "capture.receipt.createTaskDone": "Úkol vytvořen",
  "capture.receipt.attachTitle": "Připojit k existujícímu úkolu",
  "capture.receipt.taskId": "ID úkolu",
  "capture.receipt.taskIdPlaceholder": "UUID existujícího úkolu",
  "capture.receipt.attach": "Připojit snímek",
  "capture.receipt.attachWorking": "Připojování…",
  "capture.receipt.attachDone": "Snímek připojen",
  "capture.receipt.actionFailed": "Akce s úkolem selhala.",
  "capture.receipt.taskActionRequiresUpload":
    "Před vytvořením nebo připojením úkolu snímek odešlete.",
  "capture.receipt.taskIdRequired": "Zadejte ID úkolu.",
  "capture.receipt.taskTitleRequired": "Zadejte název úkolu.",
  "capture.receipt.linkKind": "Propojení",
  "capture.receipt.openTask": "Otevřít úkol",

  "capture.receipt.createDesignStudyTitle": "Vytvořit designovou studii",
  "capture.receipt.createDesignStudyDesc":
    "Spustí automatické AI generování 2–3 designových variant ve Studiu. Implementační úkol vznikne až po lidském výběru a schválení varianty.",
  "capture.designStudy.titleLabel": "Název studie",
  "capture.designStudy.sourceUnavailable": "Snímek nebo projekt není dostupný. Zkontrolujte přístup nebo založte textovou studii ve Studiu.",
  "capture.designStudy.textContext": "Generátor použije popis a poznámky vybraného snímku. Původní obrázek nedostane. Studii bez snímku můžete založit přímo ve Studiu.",
  "capture.designStudy.titlePlaceholder": "např. Redesign pokladny",
  "capture.designStudy.titleRequired": "Zadejte název studie.",
  "capture.designStudy.briefHint":
    "Generátor dostane popis a poznámky tohoto snímku jako text. Nevzniká žádný úkol DesignStudy.",
  "capture.designStudy.create": "Vytvořit designovou studii",
  "capture.designStudy.creating": "Vytváření studie…",
  "capture.designStudy.created": "Designová studie vytvořena — generuji varianty",
  "capture.designStudy.generating": "Generování variant",
  "capture.designStudy.ready": "Varianty jsou připravené",
  "capture.designStudy.failed": "Generování selhalo",
  "capture.designStudy.saved": "Studie je uložená",
  "capture.designStudy.restore": "Místní koncept se změnil. Před vytvořením další studie ho obnovte.",
  "capture.designStudy.pending": "Studio potvrdilo vytvoření studie. Zkuste potvrzení znovu uložit do místního úložiště.",
  "capture.designStudy.expired": "Předchozí pokus mohl uspět. Než vytvoříte novou studii, zkontrolujte projekt ve Studiu.",
  "capture.designStudy.replaceExpired": "Kontrola hotová. Vytvořit novou studii",
  "capture.designStudy.open": "Otevřít designovou studii",
  "capture.designStudy.openHint":
    "Otevře detail studie ve Studiu. Varianty zůstávají neschválené, dokud některou člověk nevybere; žádná větev se neslučuje automaticky.",
  "capture.designStudy.error": "Designovou studii se nepodařilo vytvořit.",
  "capture.designStudy.unavailable":
    "Vytvoření designové studie není v této sestavě dostupné.",
  "capture.designStudy.studyId": "Studie",

  "capture.offline.export": "Exportovat offline balíček",
  "capture.offline.import": "Importovat offline balíček",
  "capture.offline.exportTitle": "Exportovat offline balíček",
  "capture.offline.exportDesc":
    "Pouze zachycené důkazy a anotace. Tokeny, nastavení profilu ani údaje fronty se nikdy neukládají.",
  "capture.offline.importTitle": "Importovat offline balíček",
  "capture.offline.importDesc": "Vložte JSON balíčku z Atrium Capture Desktop. Každá položka se uloží jako nový místní koncept.",
  "capture.offline.bundleJson": "JSON balíčku",
  "capture.offline.download": "Stáhnout JSON",
  "capture.offline.importAction": "Importovat balíček",
  "capture.offline.importPlaceholder": "Vložte JSON offline balíčku…",
  "capture.offline.close": "Zavřít",
  "capture.offline.exported": "Balíček je připraven ({size}).",
  "capture.offline.exportEmpty": "Nejsou žádné koncepty k exportu.",
  "capture.offline.exportLimit": "Koncepty se do jednoho offline balíčku nevejdou. Nic se neexportovalo. Místní koncepty zůstaly beze změny.",
  "capture.offline.exportFailed": "Balíček se nepodařilo exportovat. Místní koncepty zůstaly beze změny.",
  "capture.offline.imported": "Importováno {count} konceptů.",
  "capture.offline.importInvalid": "Offline balíček je neplatný.",

  "capture.error.auth": "Pro pokračování se znovu přihlaste.",
  "capture.error.forbidden": "K této akci nemáte oprávnění.",
  "capture.error.forbiddenScope": "Tomuto tokenu chybí požadované oprávnění.",
  "capture.error.notFound": "Projekt, úkol nebo snímek nebyl nalezen.",
  "capture.error.conflict": "Tento snímek koliduje s dřívějším požadavkem.",
  "capture.error.taskAlreadyRequested": "Zkontrolujte v projektu, jestli už úkol existuje. Nový úkol se nevytvořil.",
  "capture.error.tooLarge": "Snímek překračuje velikostní limit serveru.",
  "capture.error.rateLimited": "Příliš mnoho uploadů. Zkuste to znovu za {seconds} s.",
  "capture.error.network": "Server je nedostupný. Koncept je uložen lokálně.",
  "capture.error.validation": "Data snímku jsou neplatná.",
  "capture.error.generic": "Požadavek selhal.",
  "capture.error.invalidResponse": "Potvrzení serveru neodpovídá tomuto záznamu. Před dalším pokusem zkontrolujte projekt.",
  "capture.error.projectRequired": "Před odesláním vyberte projekt.",
  "capture.error.server": "Server snímek nezpracoval. Zkuste to později.",
  "capture.error.unsupportedMedia": "Server odmítl typ média.",
  "capture.error.storage": "Lokální úložiště konceptů selhalo.",
  "capture.error.draftChanged": "Koncept se změnil v jiném okně. Uložte své úpravy jako kopii.",
  "capture.error.draftRemoved": "V jiném okně byl tento koncept smazán.",
  "capture.error.draftBusy": "Tento koncept se právě odesílá.",
  "capture.error.draftMedia": "Uložené médium neodpovídá tomuto konceptu.",
  "capture.error.draftQuota": "Místní úložiště je plné. Smažte nepotřebný koncept a zkuste to znovu.",
  "capture.error.partialImport": "Import se zastavil. Některé kopie mohly zůstat v seznamu konceptů. Před dalším importem je zkontrolujte.",
  "capture.error.captureBackend": "Zachytávání obrazovky není v této sestavě dostupné.",
  "capture.error.hotkey": "Globální zkratka není dostupná.",
  "capture.error.videoUnavailable": "Nahrávání videa není v této sestavě dostupné.",
  "capture.error.videoBusy": "Nahrávání už probíhá. Zastavte ho v okně, ve kterém jste ho spustili.",
  "capture.error.videoEnded": "Toto nahrávání už skončilo.",
  "capture.error.videoRejected": "Nahrávání skončilo. Video se nepodařilo uložit, protože je poškozené nebo překročilo povolené limity.",
  "capture.error.videoConsent": "Nahrávání vyžaduje výslovný souhlas.",
  "capture.error.videoLimit": "Nastavení nahrávání překračuje povolené limity.",
  "capture.error.videoDuration": "Nahrávání dosáhlo maximální délky.",
  "capture.error.provider": "Zachycení selhalo. Zkontrolujte vybraný zdroj a zkuste to znovu.",
  "capture.error.offlineBundle": "Offline balíček je neplatný.",
  "capture.error.designStudyNetwork":
    "Server je nedostupný. Snímek je uložen lokálně; zkuste designovou studii vytvořit znovu.",
  "capture.error.designStudyServer":
    "Server designovou studii nevytvořil. Zkuste to později.",
  "capture.error.designStudyValidation": "Požadavek na designovou studii je neplatný.",
  "capture.error.designStudyGeneric": "Vytvoření designové studie selhalo. Zkuste to znovu.",
};

export const CAPTURE_CATALOGS: Record<CaptureLocale, Record<CaptureMessageKey, string>> = {
  en,
  cs,
};

export const CAPTURE_LOCALES: readonly CaptureLocale[] = ["en", "cs"];
export const CAPTURE_DEFAULT_LOCALE: CaptureLocale = "en";

export function interpolateCapture(
  template: string,
  params?: CaptureMessageParams,
): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, key: string) =>
    Object.prototype.hasOwnProperty.call(params, key) ? String(params[key]) : match,
  );
}

export function translateCapture(
  locale: CaptureLocale,
  key: CaptureMessageKey,
  params?: CaptureMessageParams,
): string {
  const catalog = CAPTURE_CATALOGS[locale] ?? CAPTURE_CATALOGS[CAPTURE_DEFAULT_LOCALE];
  const template =
    catalog[key] ?? CAPTURE_CATALOGS[CAPTURE_DEFAULT_LOCALE][key] ?? String(key);
  return interpolateCapture(template, params);
}

function intlLocale(locale: CaptureLocale): string {
  return locale === "cs" ? "cs-CZ" : "en-US";
}

export function formatCaptureDateTime(
  locale: CaptureLocale,
  value: Date | string | number,
): string {
  const date = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(date.getTime())) return "—";
  try {
    return new Intl.DateTimeFormat(intlLocale(locale), {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(date);
  } catch {
    return date.toISOString();
  }
}

export function formatCaptureNumber(locale: CaptureLocale, value: number): string {
  if (!Number.isFinite(value)) return "—";
  try {
    return new Intl.NumberFormat(intlLocale(locale)).format(value);
  } catch {
    return String(value);
  }
}

export function formatCaptureBytes(locale: CaptureLocale, bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  const units = ["B", "KiB", "MiB", "GiB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const formatted =
    unit === 0
      ? formatCaptureNumber(locale, Math.round(value))
      : new Intl.NumberFormat(intlLocale(locale), {
          maximumFractionDigits: value >= 10 ? 0 : 1,
        }).format(value);
  return `${formatted} ${units[unit]}`;
}

export function formatCaptureDuration(locale: CaptureLocale, ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "—";
  const totalSeconds = Math.floor(ms / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  void locale;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(minutes)}:${pad(seconds)}`;
}

export interface CaptureI18n {
  locale: CaptureLocale;
  t: (key: CaptureMessageKey, params?: CaptureMessageParams) => string;
  formatDate: (value: Date | string | number) => string;
  formatNumber: (value: number) => string;
  formatBytes: (bytes: number) => string;
  formatDuration: (ms: number) => string;
}

export function createCaptureI18n(locale: CaptureLocale): CaptureI18n {
  const safeLocale: CaptureLocale = CAPTURE_LOCALES.includes(locale)
    ? locale
    : CAPTURE_DEFAULT_LOCALE;
  return {
    locale: safeLocale,
    t: (key, params) => translateCapture(safeLocale, key, params),
    formatDate: (value) => formatCaptureDateTime(safeLocale, value),
    formatNumber: (value) => formatCaptureNumber(safeLocale, value),
    formatBytes: (bytes) => formatCaptureBytes(safeLocale, bytes),
    formatDuration: (ms) => formatCaptureDuration(safeLocale, ms),
  };
}
