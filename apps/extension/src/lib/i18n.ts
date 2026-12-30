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
  "pair.heading": "Connect from Atrium Desktop",
  "pair.intro":
    "Create a one-time scoped token in Atrium Desktop: Capture → Connect extension. Then enter the server URL and token in Connection below.",
  "pair.aria": "Pairing instructions",
  "pair.step1": "In Atrium Desktop open Capture and choose Connect extension.",
  "pair.step2": "Select the project allowlist and copy the one-time token (it is shown only once).",
  "pair.step3": "Paste the server URL and token into Connection and click Connect.",
  "pair.step4":
    "Allow host permission for the server origin only. The token is stored only in this browser profile's local extension storage and is never put in URLs or logs.",
  "pair.status.offline":
    "Not paired. Create a scoped token in Atrium Desktop → Capture → Connect extension.",
  "pair.status.unverified":
    "Token saved for {host} — verify the connection with Connect.",
  "pair.status.connected":
    "Paired with {host}. Uploads use the scoped token saved in this browser profile.",
  "pair.security":
    "Host permission is requested only for the configured server origin. Tokens are never rendered back or logged after save.",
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
  "destination.refresh": "Refresh tasks",
  "destination.searchLabel": "Find a task by title or description",
  "destination.search": "Search",
  "destination.archived": "This project is archived. You can read comments and keep local drafts.",
  "destination.captureDenied": "Uploads are unavailable. Check the project and reconnect with capture:write.",
  "destination.roleDenied": "Your project role allows captures and comments. Ask a project member or manager to create or link a task.",
  "destination.writeScope": "You can upload to the project. Creating or linking tasks requires task:write.",
  "destination.readScope": "You can create a task. Finding and linking existing tasks requires task:read.",
  "destination.detach": "This draft still targets a task. Select “No task” to send it to the project only.",
  "destination.searchInvalid": "Check your search. Use up to 200 characters and leave out secrets.",
  "destination.matches": "Matches shown: {matches}. Saved tasks outside the results: {saved}. Refresh tasks to clear the search.",
  "destination.screenshotTask": "Task for this screenshot",
  "destination.recordTask": "Task for this recording or trace",
  "destination.receiptTask": "Existing task for this upload",
  "destination.select": "Choose a task",
  "destination.unavailable": "Saved destination unavailable",
  "destination.missingTask": "The saved task isn’t in this list. Refresh tasks, choose another task or select “No task” to unlink it.",
  "destination.otherProject": "The saved project is different. Switch back or select a destination for this draft in the current project.",
  "destination.noTask": "No task (project intake only)",
  "destination.createTask": "Create task from capture after upload",
  "destination.taskTitle": "Task title",
  "destination.taskTitlePlaceholder": "What should be fixed?",
  "destination.tasksUnavailable": "Tasks are unavailable for this project ({message}). You can still send drafts without a task.",
  "destination.loadingTasks": "Loading tasks…",
  "destination.tasksLoaded": "{count} task(s) available.",
  "destination.taskRequired": "Enter a task title or uncheck create task.",
  "task.details": "Task details · Visual task · Backlog",
  "task.review": "Review the suggested text before sending. You can queue the task later in Hub.",
  "task.clipped": "Some notes did not fit. Review the annotations on the capture as well.",
  "task.description": "Description",
  "task.criteria": "Acceptance criteria",
  "task.priority": "Priority",
  "task.role": "Role key",
  "task.defaultRole": "Project default",
  "task.roleHint": "Use an active role key such as designer, programmer or qa. Leave it blank for the default.",
  "task.invalidTitle": "Enter a task title of 1–200 characters.",
  "task.invalidText": "Check the text. Each field accepts up to 16,000 characters.",
  "task.invalidPriority": "Priority must be a whole number from −1,000,000 to 1,000,000.",
  "task.invalidRole": "Use a role key of up to 64 lowercase letters, digits or underscores. Start with a letter or underscore.",
  "task.conflictingCriteria": "The approved AI draft includes criteria. Clear the manual criteria or uncheck approval.",
  "task.sensitive": "Remove sensitive information from this field before sending.",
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
  "receipt.heading": "Upload history",
  "receipt.history": "Successful uploads in this project: {count}",
  "receipt.capacity": "This browser keeps the last {limit} uploads across all connections.",
  "receipt.latest": "Latest",
  "receipt.readOnly": "Only the latest upload can be edited.",
  "receipt.video": "Video",
  "receipt.trace": "Trace",
  "receipt.screenshot": "Screenshot",
  "receipt.unknown": "Upload",
  "receipt.link": "Task: {title}",
  "receipt.noLink": "No linked task recorded",
  "receipt.showSheet": "Show video frames",
  "receipt.hideSheet": "Hide video frames",
  "receipt.loadingSheet": "Loading video frames…",
  "receipt.sheetUnavailable": "Video preview unavailable. Try again later.",
  "receipt.sheetAlt": "Four frames from the uploaded video, ordered left to right, then top to bottom.",
  "receipt.captureId": "Capture",
  "receipt.roundId": "Round",
  "chat.open": "Discuss with AI",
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
  "receipt.createTask": "Create task from capture",
  "receipt.attachTask": "Attach to selected task",
  "receipt.taskTitle": "Task title",
  "receipt.taskTitlePlaceholder": "Fix the visual issue",
  "receipt.taskCreated": "Task created: {title}",
  "receipt.taskAttached": "Capture attached to task.",
  "receipt.linkConflict": "This capture may already be linked. Check the project for the task before taking further action.",
  "receipt.linkUnsaved": "The server confirmed the task link. Free local storage and repeat the same action to save the receipt.",
  "receipt.linkUnconfirmed": "Could not confirm the task link. Check the project or repeat the same action with the original details.",
  "receipt.selectTaskFirst": "Choose an existing task for this upload first.",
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
  "settings.reviewExport": "Download review ZIP",
  "settings.reviewReady": "Review ZIP ready · {count} local draft(s).",
  "settings.reviewHint": "ZIP includes the original images and videos. Check visible personal data before sharing. Only JSON can be imported.",
  "settings.reviewFailed": "Could not build a complete ZIP. Check the original media and the 640 MiB limit.",
  "settings.preparing": "Preparing local files…",
  "settings.omitted": "JSON downloaded without {count} video file(s). Use the review ZIP to include local videos.",
  "settings.tooLarge": "The JSON bundle exceeds 48 MiB. Use a smaller bundle or download a review ZIP.",
  "settings.storagePartial": "{count} screenshot(s) unavailable. Reopen the panel to retry. Clearing drafts also deletes unavailable items.",
  "settings.otherQueue": "Some drafts are queued for another connection. Switch back to manage them or disconnect to see all local drafts.",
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
  "settings.queueHeld": "Check {count} paused upload(s) before sending.",
  "settings.queueSent": "Uploaded: {count}.",
  "settings.queueCancel": "Remove from queue",
  "settings.queueConfirm": "Confirm removal · keep draft",
  "settings.queueRemoved": "Removed from queue. The draft stays on this device.",
  "settings.hold.edited": "Draft changed. Review it and send again.",
  "settings.hold.cancelled": "Upload cancelled. Draft kept. The server may have received it. Retry to check.",
  "upload.preparing": "Preparing upload…",
  "upload.sending": "Sending to Atrium…",
  "upload.confirming": "Checking Atrium’s confirmation…",
  "upload.cancel": "Cancel upload",
  "upload.retry": "Retry upload",
  "upload.interrupted": "Upload interrupted. Retry to check whether Atrium received it.",
  "upload.paused": "Paused",
  "upload.stopped": "Upload cancelled. Draft kept.",
  "settings.hold.expired": "This upload may already have arrived. Check Atrium before removing it from the queue and sending again.",
  "settings.hold.unverified": "Cannot verify the original upload. Check Atrium before sending again.",
  "settings.hold.missing": "The local file is unavailable. Check the draft before sending again.",
  "settings.processingQueue": "Processing upload queue…",
  "footer.noDrafts": "No local drafts",
  "footer.version": "Atrium Capture",
  "time.seconds": "{n}s",
  "record.heading": "Recording & trace",
  "record.diagnostics": "Diagnostics",
  "record.consentHint": "Check the tab before you start recording.",
  "record.reviewVideo": "Record {origin} without audio? Everything visible in this tab will be saved locally.",
  "record.reviewTrace": "Capture a trace for {origin}?",
  "record.confirmVideo": "Start recording",
  "record.confirmTrace": "Start trace",
  "record.limitsHint": "Up to 120 s · 1920×1080 · 30 fps · 500 MiB",
  "record.traceConsent": "Include a trace with video",
  "record.start": "Record tab",
  "record.stop": "Stop",
  "record.cancel": "Cancel",
  "record.traceStart": "Capture trace",
  "record.traceOnlyHint": "Chrome debugger records network metadata, console text and action times. URLs and messages may contain sensitive data.",
  "record.media.loading": "Opening local video…",
  "record.media.missing": "Local video is missing. You can still edit annotations.",
  "record.media.omitted": "Video was omitted from this bundle. You can still edit annotations.",
  "record.media.failed": "Unable to open the video. Annotations are still available.",
  "record.media.mismatch": "The video source, dimensions or duration differ from the draft. Upload disabled.",
  "record.media.blocked": "Playback could not start. Try Play again.",
  "record.state.idle": "Idle",
  "record.state.recording": "Recording",
  "record.state.processing": "Processing",
  "record.state.ready": "Ready",
  "record.state.error": "Error",
  "record.indicatorRecording": "Recording tab… {time}",
  "record.indicatorTrace": "Trace capture active… {time}",
  "record.indicatorProcessing": "Processing recording…",
  "record.indicatorReady": "Recording ready as a local draft.",
  "record.debuggerBanner": "Debugger attached by Atrium Capture for trace capture. Stop the trace to detach.",
  "record.draftListLabel": "Recording and trace drafts",
  "record.listEmpty": "No recording or trace drafts yet.",
  "record.draftVideo": "Video",
  "record.draftTrace": "Trace",
  "record.metaVideo": "{width}×{height} px · {duration} · {count} annotation(s)",
  "record.metaTrace": "{console} console · {network} network · {actions} actions",
  "record.noAnnotations": "No timeline annotations yet. Add a marker or time range at the playhead.",
  "record.timelineLabel": "Video timeline",
  "record.timelineScrub": "Timeline position",
  "record.timelineTrack": "Timeline markers and ranges",
  "record.play": "Play",
  "record.pause": "Pause",
  "record.prevFrame": "Step back",
  "record.nextFrame": "Step forward",
  "record.zoomIn": "Zoom in timeline",
  "record.zoomOut": "Zoom out timeline",
  "record.zoomReset": "Reset timeline zoom",
  "record.rangeStart": "Range start (ms)",
  "record.rangeInteger": "Enter whole milliseconds for both times.",
  "record.rangeBounds": "Range must stay within the video duration.",
  "record.rangeOrder": "Range start must be before range end.",
  "record.rangeEnd": "Range end (ms)",
  "record.addMarker": "Add marker at playhead",
  "record.addRange": "Add time range",
  "record.undo": "Undo annotation",
  "record.redo": "Redo annotation",
  "record.deleteAnnotation": "Delete annotation",
  "record.annotationTimeMarker": "Marker {time}",
  "record.annotationTimeRange": "Range {start}–{end}",
  "record.frames.show": "Show local frames",
  "record.frames.hide": "Hide frames",
  "record.frames.label": "Video frames decoded on this device",
  "record.frames.jump": "Jump to {time}",
  "record.frames.loading": "Reading frames locally…",
  "record.frames.ready": "Frames: {count}",
  "record.frames.resolution": "Resolution too high for local frames. Limit: 1080p.",
  "record.frames.unseekable": "This video has no usable seek range for frames.",
  "record.frames.failed": "Could not read frames locally. Try again.",
  "record.traceScrubNote": "Review before sending. Filters can miss sensitive data in URLs, messages and click targets.",
  "record.tracePreviewHeading": "Filtered trace",
  "record.tracePage": "Entries {start}–{end} of {total}",
  "record.traceNext": "Next",
  "record.tracePrev": "Previous",
  "record.traceEmpty": "No events recorded.",
  "record.confirmDiscard": "Confirm discard",
  "record.discard": "Discard recording",
  "record.send": "Send to Atrium",
  "record.sending": "Sending recording to Atrium…",
  "record.sent": "Recording sent to Atrium.",
  "record.savedLocally": "Recording saved as a local draft.",
  "record.timelineDifference": "Recording time: {elapsed}. The video timeline ends at {end}. Check the last frames before sending.",
  "record.timelineEstimated": "The video duration is an estimate based on recording time. Check playback before sending.",
  "record.estimatedDuration": "{time} (estimated)",
  "record.frameInterval": "Longest interval between frames: {start}–{end}. The picture may stay still.",
  "record.reviewGap": "Go to interval start",
  "record.nearDuration": "Recording will stop soon.",
  "record.nearSize": "Recording is close to the size limit. Stop now to save it.",
  "record.durationReached": "Recording stopped at the time limit.",
  "record.sizeReached": "Recording exceeded the size limit.",
  "record.traceDetached": "The debugger disconnected. The trace may be incomplete.",
  "record.workerRecovered": "Capture restarted. Check the recording and any trace before sending.",
  "record.cleanupFailed": "The recording session could not be cleared. Reopen Capture before recording again.",
  "record.discarded": "Recording draft discarded.",
  "record.traceStopped": "Trace captured as a local draft.",
  "record.recordingStarted": "Recording started — explicit stop or a cap ends it.",
  "record.traceStarted": "Trace capture started — stop to detach the debugger.",
  "record.permissionNeeded": "Recording permission was not granted.",
  "record.duration": "{seconds}s",
  "record.annotationNoteAria": "Note for {shape}",
  "record.timelineStatus": "Timeline updated.",
  "error.consentRequired": "Start recording or trace capture with an explicit click.",
  "error.alreadyRecording": "A recording or trace capture is already active.",
  "error.recordingChanged": "The previous recording has ended. Check the current recording before trying again.",
  "error.permissionDenied": "Recording permission was not granted.",
  "error.recordingUnavailable": "Recording is unavailable in this browser context.",
  "error.tabCaptureUnavailable": "Could not capture this tab for recording. Try again from the toolbar icon.",
  "error.recordingEmpty": "The recording did not contain any video data.",
  "error.recordingTooLarge": "The recording exceeded the size cap and was stopped.",
  "error.recordingResolutionExceeded": "This tab is larger than the configured recording resolution cap.",
  "error.recordingFinalizeFailed": "The recording could not be saved as a draft.",
  "error.recordingInterrupted": "Recording was interrupted before it could be saved.",
  "error.debuggerUnavailable": "The debugger could not attach for trace capture.",
  "error.traceUnavailable": "The active trace collector is unavailable.",
  "error.recordingMediaMissing": "The recorded video is no longer available locally.",
  "error.recordingStopFailed": "The recording could not stop cleanly.",
  "error.recordingInvalidMetadata": "The recorder returned invalid video metadata.",
  "error.traceFinalizeFailed": "The trace could not be saved as a draft.",
  "error.recordingFailed": "Recording failed.",
  "error.recordingQuotaExceeded": "The browser storage limit was reached. This recording wasn’t saved. Try a shorter recording or free up space outside Atrium.",
  "error.network": "Atrium is unreachable. The draft stays local and will be queued for retry.",
  "error.authRequired": "Connect Atrium with a scoped PAT first.",
  "error.hostPermission": "Reconnect to Atrium and allow access to the server in Chrome.",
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
  "error.adminToken": "Use a scoped PAT without Ops, token management or audit permissions.",
  "error.notPat": "Use a scoped Atrium personal access token (atr_pat_…).",
  "error.missingCaptureScope": "The PAT must include the capture:write scope.",
  "error.unscopedToken": "This PAT has no scopes. Create a least-privilege token with capture:write.",
  "error.invalidBundle": "The file is not a valid Atrium Capture offline bundle.",
  "error.importConflict": "Import would replace a draft or exceed the local draft limit. Existing drafts are unchanged.",
  "error.uploadBusy": "An upload is already in progress for this draft.",
  "error.uploadChanged": "The draft or connection changed. Check the destination and try again.",
  "error.uploadReview": "Review this upload in the offline queue before sending again.",
  "error.invalidResponse": "Atrium returned an incomplete or inconsistent response. Check the upload in Atrium.",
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
  "pair.heading": "Připojení z Atrium Desktop",
  "pair.intro":
    "Vytvořte jednorázový omezený token v Atrium Desktop: Capture → Připojit rozšíření. Poté zadejte URL serveru a token do Připojení níže.",
  "pair.aria": "Pokyny pro spárování",
  "pair.step1": "V Atrium Desktop otevřete Capture a zvolte Připojit rozšíření.",
  "pair.step2": "Vyberte povolené projekty a zkopírujte jednorázový token (zobrazí se pouze jednou).",
  "pair.step3": "Vložte URL serveru a token do Připojení a klikněte na Připojit.",
  "pair.step4":
    "Povolte oprávnění hostitele pouze pro původ serveru. Token se ukládá pouze do místního úložiště rozšíření v tomto profilu prohlížeče a nikdy se nevkládá do URL ani logů.",
  "pair.status.offline":
    "Nespárováno. Vytvořte omezený token v Atrium Desktop → Capture → Připojit rozšíření.",
  "pair.status.unverified": "Token uložen pro {host} — ověřte připojení tlačítkem Připojit.",
  "pair.status.connected":
    "Spárováno s {host}. Nahrávání používá omezený token uložený v tomto profilu prohlížeče.",
  "pair.security":
    "Oprávnění hostitele se vyžaduje pouze pro nastavený původ serveru. Tokeny se po uložení znovu nezobrazují ani nezapisují do logů.",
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
  "destination.refresh": "Obnovit úkoly",
  "destination.searchLabel": "Najít úkol podle názvu nebo popisu",
  "destination.search": "Hledat",
  "destination.archived": "Projekt je archivovaný. Můžete číst komentáře a uchovávat místní koncepty.",
  "destination.captureDenied": "Odesílání není dostupné. Zkontrolujte projekt a připojte se znovu s oprávněním capture:write.",
  "destination.roleDenied": "Vaše role v projektu umožňuje odesílat záznamy a komentáře. Vytvářet a propojovat úkoly mohou členové a správci.",
  "destination.writeScope": "Můžete odesílat do projektu. Vytvoření nebo propojení úkolu vyžaduje oprávnění task:write.",
  "destination.readScope": "Můžete vytvořit úkol. Hledání a propojení existujících úkolů vyžaduje oprávnění task:read.",
  "destination.detach": "Tento koncept je stále určený pro úkol. Pro odeslání pouze do projektu zvolte „Bez úkolu“.",
  "destination.searchInvalid": "Zkontrolujte hledaný text. Použijte nejvýše 200 znaků a vynechte citlivé údaje.",
  "destination.matches": "Zobrazené výsledky: {matches}. Uložené úkoly mimo výsledky: {saved}. Vyhledávání zrušíte obnovením úkolů.",
  "destination.screenshotTask": "Úkol pro tento snímek",
  "destination.recordTask": "Úkol pro tuto nahrávku nebo stopu",
  "destination.receiptTask": "Existující úkol pro tento záznam",
  "destination.select": "Vyberte úkol",
  "destination.unavailable": "Uložený cíl není dostupný",
  "destination.missingTask": "Uložený úkol v seznamu chybí. Obnovte seznam, vyberte jiný úkol nebo vazbu zrušte volbou „Bez úkolu“.",
  "destination.otherProject": "Uložený projekt se liší. Přepněte zpět nebo vyberte cíl tohoto konceptu v aktuálním projektu.",
  "destination.noTask": "Bez úkolu (jen projektový sběr)",
  "destination.createTask": "Po nahrání vytvořit nový úkol",
  "destination.taskTitle": "Název úkolu",
  "destination.taskTitlePlaceholder": "Co je potřeba opravit?",
  "destination.tasksUnavailable": "Úkoly pro tento projekt nejsou dostupné ({message}). Koncepty bez úkolu lze dál odesílat.",
  "destination.loadingTasks": "Načítám úkoly…",
  "destination.tasksLoaded": "Dostupné úkoly: {count}.",
  "destination.taskRequired": "Zadejte název úkolu nebo zrušte vytvoření úkolu.",
  "task.details": "Podrobnosti · Vizuální úkol · Backlog",
  "task.review": "Před odesláním zkontrolujte navržený text. Úkol můžete později zařadit do fronty v Hubu.",
  "task.clipped": "Některé poznámky se nevešly. Zkontrolujte také anotace u záznamu.",
  "task.description": "Popis",
  "task.criteria": "Kritéria přijetí",
  "task.priority": "Priorita",
  "task.role": "Klíč role",
  "task.defaultRole": "Výchozí v projektu",
  "task.roleHint": "Zadejte klíč aktivní role, například designer, programmer nebo qa. Prázdné pole ponechá výchozí roli.",
  "task.invalidTitle": "Zadejte název úkolu o délce 1 až 200 znaků.",
  "task.invalidText": "Zkontrolujte text. Každé pole může mít nejvýše 16 000 znaků.",
  "task.invalidPriority": "Priorita musí být celé číslo od −1 000 000 do 1 000 000.",
  "task.invalidRole": "Klíč role může mít až 64 malých písmen bez diakritiky, číslic nebo podtržítek. Začněte písmenem nebo podtržítkem.",
  "task.conflictingCriteria": "Schválený návrh AI už obsahuje kritéria. Vymažte ručně zadaná kritéria nebo zrušte schválení.",
  "task.sensitive": "Před odesláním z tohoto pole odstraňte citlivé údaje.",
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
  "receipt.heading": "Historie odesílání",
  "receipt.history": "Úspěšná odeslání v projektu: {count}",
  "receipt.capacity": "Prohlížeč uchovává posledních {limit} potvrzení napříč všemi připojeními.",
  "receipt.latest": "Nejnovější",
  "receipt.readOnly": "Upravovat lze pouze nejnovější odeslání.",
  "receipt.video": "Video",
  "receipt.trace": "Diagnostická stopa",
  "receipt.screenshot": "Snímek",
  "receipt.unknown": "Odeslání",
  "receipt.link": "Úkol: {title}",
  "receipt.noLink": "Bez záznamu o propojení s úkolem",
  "receipt.showSheet": "Zobrazit snímky videa",
  "receipt.hideSheet": "Skrýt snímky videa",
  "receipt.loadingSheet": "Načítám snímky videa…",
  "receipt.sheetUnavailable": "Náhled videa není dostupný. Zkuste to později.",
  "receipt.sheetAlt": "Čtyři snímky z odeslaného videa v pořadí zleva doprava a shora dolů.",
  "receipt.captureId": "Snímek",
  "receipt.roundId": "Kolo",
  "chat.open": "Probrat s AI",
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
  "receipt.createTask": "Vytvořit úkol ze snímku",
  "receipt.attachTask": "Připojit k vybranému úkolu",
  "receipt.taskTitle": "Název úkolu",
  "receipt.taskTitlePlaceholder": "Opravit vizuální problém",
  "receipt.taskCreated": "Úkol vytvořen: {title}",
  "receipt.taskAttached": "Snímek připojen k úkolu.",
  "receipt.linkConflict": "Záznam už může být připojen k úkolu. Než budete pokračovat, zkontrolujte úkoly v projektu.",
  "receipt.linkUnsaved": "Server potvrdil propojení s úkolem. Uvolněte místo v místním úložišti a opakováním stejné akce uložte potvrzení.",
  "receipt.linkUnconfirmed": "Propojení s úkolem se nepodařilo potvrdit. Zkontrolujte projekt nebo zopakujte stejnou akci s původními údaji.",
  "receipt.selectTaskFirst": "Nejprve pro tento záznam vyberte existující úkol.",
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
  "settings.reviewExport": "Stáhnout ZIP k revizi",
  "settings.reviewReady": "ZIP k revizi je připravený. Počet konceptů: {count}.",
  "settings.reviewHint": "ZIP obsahuje původní snímky a videa. Před sdílením zkontrolujte viditelné osobní údaje. Importovat lze jen JSON.",
  "settings.reviewFailed": "Úplný ZIP se nepodařilo vytvořit. Zkontrolujte původní soubory a limit 640 MiB.",
  "settings.preparing": "Připravuji místní soubory…",
  "settings.omitted": "V souboru JSON chybí videa v počtu {count}. Místní videa stáhnete v ZIPu k revizi.",
  "settings.tooLarge": "Balíček JSON překračuje 48 MiB. Použijte menší balíček nebo stáhněte ZIP k revizi.",
  "settings.storagePartial": "Nedostupné snímky: {count}. Znovu otevřete panel. Vymazání konceptů odstraní i nedostupné položky.",
  "settings.otherQueue": "Některé koncepty čekají na jiné připojení. Pro jejich správu se k němu vraťte. Po odpojení uvidíte všechny místní koncepty.",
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
  "settings.queueHeld": "Pozastavená odeslání ke kontrole: {count}.",
  "settings.queueSent": "Odesláno: {count}.",
  "settings.queueCancel": "Odebrat z fronty",
  "settings.queueConfirm": "Potvrdit odebrání · koncept zůstane",
  "settings.queueRemoved": "Odebráno z fronty. Koncept zůstává na tomto zařízení.",
  "settings.hold.edited": "Koncept se změnil. Zkontrolujte ho a znovu odešlete.",
  "settings.hold.cancelled": "Odesílání zrušeno. Koncept zůstal uložený. Server už mohl data přijmout. Ověřte to opakováním.",
  "upload.preparing": "Připravuji odeslání…",
  "upload.sending": "Odesílám do Atria…",
  "upload.confirming": "Ověřuji potvrzení z Atria…",
  "upload.cancel": "Zrušit odesílání",
  "upload.retry": "Opakovat odeslání",
  "upload.interrupted": "Odesílání přerušeno. Opakováním ověříte, zda Atrium data přijalo.",
  "upload.paused": "Pozastaveno",
  "upload.stopped": "Odesílání zrušeno. Koncept zůstal uložený.",
  "settings.hold.expired": "Soubor mohl už dorazit. Před odebráním z fronty a novým odesláním to ověřte v Atriu.",
  "settings.hold.unverified": "Původní odeslání nelze ověřit. Před dalším pokusem ho zkontrolujte v Atriu.",
  "settings.hold.missing": "Místní soubor není dostupný. Před odesláním zkontrolujte koncept.",
  "settings.processingQueue": "Zpracovávám frontu odeslání…",
  "footer.noDrafts": "Žádné místní koncepty",
  "footer.version": "Atrium Capture",
  "time.seconds": "{n}s",
  "record.heading": "Nahrávání a stopa",
  "record.diagnostics": "Diagnostika",
  "record.consentHint": "Před zahájením nahrávání zkontrolujte kartu.",
  "record.reviewVideo": "Nahrát {origin} bez zvuku? Vše viditelné na této kartě se uloží do zařízení.",
  "record.reviewTrace": "Zachytit stopu pro {origin}?",
  "record.confirmVideo": "Spustit nahrávání",
  "record.confirmTrace": "Zahájit sběr stopy",
  "record.limitsHint": "Až 120 s · 1920×1080 · 30 fps · 500 MiB",
  "record.traceConsent": "Připojit k videu diagnostickou stopu",
  "record.start": "Nahrávat kartu",
  "record.stop": "Zastavit",
  "record.cancel": "Zrušit",
  "record.traceStart": "Zachytit stopu",
  "record.traceOnlyHint": "Ladicí nástroj Chromu zaznamená údaje o síti, text konzole a časy akcí. Adresy a zprávy mohou obsahovat citlivé údaje.",
  "record.media.loading": "Načítám místní video…",
  "record.media.missing": "Místní video chybí. Anotace můžete dál upravovat.",
  "record.media.omitted": "Balíček neobsahuje video. Anotace můžete dál upravovat.",
  "record.media.failed": "Video nelze otevřít. Anotace zůstávají dostupné.",
  "record.media.mismatch": "Zdroj, rozměry nebo délka videa neodpovídají konceptu. Odeslání je zakázáno.",
  "record.media.blocked": "Přehrávání se nespustilo. Zkuste znovu tlačítko Přehrát.",
  "record.state.idle": "Nečinné",
  "record.state.recording": "Nahrávání",
  "record.state.processing": "Zpracování",
  "record.state.ready": "Připraveno",
  "record.state.error": "Chyba",
  "record.indicatorRecording": "Nahrávání karty… {time}",
  "record.indicatorTrace": "Sběr stopy aktivní… {time}",
  "record.indicatorProcessing": "Zpracování nahrávky…",
  "record.indicatorReady": "Nahrávka je připravena jako místní koncept.",
  "record.debuggerBanner": "Debugger připojen rozšířením Atrium Capture pro sběr stopy. Zastavte stopu pro odpojení.",
  "record.draftListLabel": "Koncepty nahrávek a stop",
  "record.listEmpty": "Zatím žádné koncepty nahrávek ani stop.",
  "record.draftVideo": "Video",
  "record.draftTrace": "Stopa",
  "record.metaVideo": "{width}×{height} px · {duration} · {count} anotace",
  "record.metaTrace": "{console} konzole · {network} síť · {actions} akce",
  "record.noAnnotations": "Zatím žádné anotace časové osy. Přidejte značku nebo časový rozsah na pozici přehrávání.",
  "record.timelineLabel": "Časová osa videa",
  "record.timelineScrub": "Pozice na časové ose",
  "record.timelineTrack": "Značky a rozsahy časové osy",
  "record.play": "Přehrát",
  "record.pause": "Pozastavit",
  "record.prevFrame": "Krok zpět",
  "record.nextFrame": "Krok vpřed",
  "record.zoomIn": "Přiblížit časovou osu",
  "record.zoomOut": "Oddálit časovou osu",
  "record.zoomReset": "Obnovit zoom časové osy",
  "record.rangeStart": "Začátek rozsahu (ms)",
  "record.rangeInteger": "Zadejte oba časy v celých milisekundách.",
  "record.rangeBounds": "Rozsah musí být v mezích délky videa.",
  "record.rangeOrder": "Začátek rozsahu musí být před jeho koncem.",
  "record.rangeEnd": "Konec rozsahu (ms)",
  "record.addMarker": "Přidat značku na pozici přehrávání",
  "record.addRange": "Přidat časový rozsah",
  "record.undo": "Zpět anotaci",
  "record.redo": "Vpřed anotaci",
  "record.deleteAnnotation": "Smazat anotaci",
  "record.annotationTimeMarker": "Značka {time}",
  "record.annotationTimeRange": "Rozsah {start}–{end}",
  "record.frames.show": "Zobrazit místní snímky",
  "record.frames.hide": "Skrýt snímky",
  "record.frames.label": "Snímky videa načtené v tomto zařízení",
  "record.frames.jump": "Přejít na čas {time}",
  "record.frames.loading": "Načítám místní snímky…",
  "record.frames.ready": "Počet snímků: {count}",
  "record.frames.resolution": "Rozlišení je pro místní snímky příliš vysoké. Limit: 1080p.",
  "record.frames.unseekable": "Ve videu nelze vyhledat časy náhledových snímků.",
  "record.frames.failed": "Snímky nelze načíst. Zkuste to znovu.",
  "record.traceScrubNote": "Před odesláním zkontrolujte adresy, zprávy a cíle kliknutí. I po filtrování mohou obsahovat citlivé údaje.",
  "record.tracePreviewHeading": "Filtrovaná stopa",
  "record.tracePage": "Záznamy {start}–{end} z {total}",
  "record.traceNext": "Další",
  "record.tracePrev": "Předchozí",
  "record.traceEmpty": "Žádné zaznamenané události.",
  "record.confirmDiscard": "Potvrdit zahození",
  "record.discard": "Zahodit nahrávku",
  "record.send": "Odeslat do Atria",
  "record.sending": "Odesílám nahrávku do Atria…",
  "record.sent": "Nahrávka odeslána do Atria.",
  "record.savedLocally": "Nahrávka uložena jako místní koncept.",
  "record.timelineDifference": "Nahrávání trvalo {elapsed}. Časová osa videa končí v {end}. Před odesláním zkontrolujte poslední snímky.",
  "record.timelineEstimated": "Délka videa je odhad podle doby nahrávání. Před odesláním zkontrolujte přehrávání.",
  "record.estimatedDuration": "{time} (odhad)",
  "record.frameInterval": "Nejdelší interval mezi snímky: {start}–{end}. Obraz se během něj nemusí měnit.",
  "record.reviewGap": "Přejít na začátek intervalu",
  "record.nearDuration": "Nahrávání se brzy zastaví.",
  "record.nearSize": "Nahrávka se blíží limitu velikosti. Zastavte ji teď, aby se uložila.",
  "record.durationReached": "Nahrávání skončilo po dosažení časového limitu.",
  "record.sizeReached": "Nahrávka překročila limit velikosti.",
  "record.traceDetached": "Debugger se odpojil. Stopa může být neúplná.",
  "record.workerRecovered": "Capture se restartoval. Před odesláním zkontrolujte nahrávku i případnou stopu.",
  "record.cleanupFailed": "Relaci nahrávání se nepodařilo vymazat. Před dalším nahráváním znovu otevřete Capture.",
  "record.discarded": "Koncept nahrávky zahozen.",
  "record.traceStopped": "Stopa uložena jako místní koncept.",
  "record.recordingStarted": "Nahrávání spuštěno — ukončí ho explicitní zastavení nebo limit.",
  "record.traceStarted": "Sběr stopy spuštěn — zastavením odpojíte debugger.",
  "record.permissionNeeded": "Oprávnění k nahrávání nebylo uděleno.",
  "record.duration": "{seconds}s",
  "record.annotationNoteAria": "Poznámka k {shape}",
  "record.timelineStatus": "Časová osa aktualizována.",
  "error.consentRequired": "Nahrávání nebo sběr stopy spusťte explicitním kliknutím.",
  "error.alreadyRecording": "Nahrávání nebo sběr stopy už probíhá.",
  "error.recordingChanged": "Předchozí záznam skončil. Před dalším pokusem zkontrolujte aktuální záznam.",
  "error.permissionDenied": "Oprávnění k nahrávání nebylo uděleno.",
  "error.recordingUnavailable": "Nahrávání není v tomto kontextu prohlížeče dostupné.",
  "error.tabCaptureUnavailable": "Kartu se nepodařilo zachytit pro nahrávání. Zkuste to znovu z ikony na panelu nástrojů.",
  "error.recordingEmpty": "Nahrávka neobsahovala žádná video data.",
  "error.recordingTooLarge": "Nahrávka překročila velikostní limit a byla zastavena.",
  "error.recordingResolutionExceeded": "Tato karta je větší než nakonfigurovaný limit rozlišení nahrávky.",
  "error.recordingFinalizeFailed": "Nahrávku se nepodařilo uložit jako koncept.",
  "error.recordingInterrupted": "Nahrávání bylo přerušeno před uložením.",
  "error.debuggerUnavailable": "Debugger se nepodařilo připojit pro sběr stopy.",
  "error.traceUnavailable": "Aktivní sběrač stopy není dostupný.",
  "error.recordingMediaMissing": "Nahrané video už není místně dostupné.",
  "error.recordingStopFailed": "Nahrávku se nepodařilo čistě zastavit.",
  "error.recordingInvalidMetadata": "Nahrávač vrátil neplatná metadata videa.",
  "error.traceFinalizeFailed": "Stopu se nepodařilo uložit jako koncept.",
  "error.recordingFailed": "Nahrávání selhalo.",
  "error.recordingQuotaExceeded": "Úložiště prohlížeče dosáhlo svého limitu. Nahrávka se neuložila. Zkuste kratší nahrávku nebo uvolněte místo mimo Atrium.",
  "error.network": "Atrium není dostupné. Koncept zůstává místně a bude zařazen k opakování.",
  "error.authRequired": "Nejprve se k Atriu připojte omezeným PAT.",
  "error.hostPermission": "Připojte se znovu k Atriu a povolte v Chromu přístup k serveru.",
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
  "error.adminToken": "Použijte PAT bez oprávnění k Ops, správě tokenů a auditu.",
  "error.notPat": "Použijte omezený osobní přístupový token Atria (atr_pat_…).",
  "error.missingCaptureScope": "PAT musí obsahovat scope capture:write.",
  "error.unscopedToken": "Tento PAT nemá žádné scope. Vytvořte token s minimálními právy a scope capture:write.",
  "error.invalidBundle": "Soubor není platný offline balíček Atrium Capture.",
  "error.importConflict": "Import by přepsal koncept nebo překročil místní limit. Stávající koncepty zůstaly beze změn.",
  "error.uploadBusy": "Tento koncept se už odesílá.",
  "error.uploadChanged": "Koncept nebo připojení se změnilo. Zkontrolujte cíl a zkuste to znovu.",
  "error.uploadReview": "Před dalším odesláním zkontrolujte položku v offline frontě.",
  "error.invalidResponse": "Odpověď Atria je neúplná nebo nesouhlasí s odeslanými daty. Ověřte odeslání v Atriu.",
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
    case "host_permission_required":
      return t("error.hostPermission", undefined, language);
    case "invalid_token":
      return t("error.invalidToken", undefined, language);
    case "invalid_credentials":
      return t("error.invalidCredentials", undefined, language);
    case "session_expired":
      return t("error.sessionExpired", undefined, language);
    case "forbidden":
      return t("error.forbidden", undefined, language);
    case "project_archived":
      return t("destination.archived", undefined, language);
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
    case "import_conflict":
      return t("error.importConflict", undefined, language);
    case "bundle_too_large":
      return t("settings.tooLarge", undefined, language);
    case "invalid_response":
      return t("error.invalidResponse", undefined, language);
    case "upload_scope":
      return t("settings.otherQueue", undefined, language);
    case "upload_busy":
      return t("error.uploadBusy", undefined, language);
    case "upload_cancelled":
      return t("settings.hold.cancelled", undefined, language);
    case "upload_review":
      return t("error.uploadReview", undefined, language);
    case "connection_changed":
    case "upload_changed":
      return t("error.uploadChanged", undefined, language);
    case "consent_required":
      return t("error.consentRequired", undefined, language);
    case "already_recording":
      return t("error.alreadyRecording", undefined, language);
    case "recording_changed":
      return t("error.recordingChanged", undefined, language);
    case "permission_denied":
      return t("error.permissionDenied", undefined, language);
    case "recording_unavailable":
      return t("error.recordingUnavailable", undefined, language);
    case "tab_capture_unavailable":
      return t("error.tabCaptureUnavailable", undefined, language);
    case "recording_empty":
      return t("error.recordingEmpty", undefined, language);
    case "recording_too_large":
      return t("error.recordingTooLarge", undefined, language);
    case "recording_resolution_exceeded":
      return t("error.recordingResolutionExceeded", undefined, language);
    case "recording_finalize_failed":
      return t("error.recordingFinalizeFailed", undefined, language);
    case "recording_interrupted":
      return t("error.recordingInterrupted", undefined, language);
    case "debugger_unavailable":
      return t("error.debuggerUnavailable", undefined, language);
    case "trace_unavailable":
      return t("error.traceUnavailable", undefined, language);
    case "recording_media_missing":
      return t("error.recordingMediaMissing", undefined, language);
    case "recording_stop_failed":
      return t("error.recordingStopFailed", undefined, language);
    case "recording_invalid_metadata":
      return t("error.recordingInvalidMetadata", undefined, language);
    case "trace_finalize_failed":
      return t("error.traceFinalizeFailed", undefined, language);
    case "recording_quota_exceeded":
      return t("error.recordingQuotaExceeded", undefined, language);
    case "recording_failed":
    case "recording_chunk_failed":
      return t("error.recordingFailed", undefined, language);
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
