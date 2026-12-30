import test from "node:test";
import assert from "node:assert/strict";
import {
  DRAFTS_SCHEMA_VERSION,
  DRAFTS_STORAGE_KEY,
  MAX_LOCAL_DRAFTS,
  activeDraft,
  clearAllDrafts,
  deleteDraft,
  emptyDraftStore,
  getDraft,
  loadDraft,
  loadDraftStore,
  normalizeDraftStore,
  persistDraftStore,
  removeDraft,
  saveDraft,
  setActiveDraft,
  upsertDraft,
  type DraftStore,
} from "../src/lib/drafts.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { BASE_TIME, IDS, makeDraft } from "./helpers.ts";

function draftWithId(draftId: string, overrides: Record<string, unknown> = {}) {
  return { ...makeDraft({ draft_id: draftId }), ...overrides } as ReturnType<typeof makeDraft>;
}

const ID_3 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e52";
const ID_4 = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e53";

test("saveDraft refuses a fourth capture without evicting drafts and still permits edits", async () => {
  const storage = createMemoryStorage();
  for (const id of [IDS.draft, IDS.draft2, ID_3]) await saveDraft(draftWithId(id), {}, storage);
  const before = await loadDraftStore(storage);
  await assert.rejects(saveDraft(draftWithId(ID_4), {}, storage), /limit/i);
  assert.deepEqual(await loadDraftStore(storage), before);
  await saveDraft(draftWithId(IDS.draft, { summary: "edited" }), {}, storage);
  assert.equal((await loadDraft(IDS.draft, storage))?.summary, "edited");
  assert.equal((await loadDraftStore(storage)).drafts.length, MAX_LOCAL_DRAFTS);
});

test("empty and normalizeDraftStore sanitize corrupt stores and cap drafts", () => {
  assert.deepEqual(emptyDraftStore(), {
    schema_version: DRAFTS_SCHEMA_VERSION,
    active_draft_id: null,
    drafts: [],
  });
  assert.deepEqual(normalizeDraftStore(null), emptyDraftStore());
  assert.deepEqual(normalizeDraftStore("junk"), emptyDraftStore());
  assert.deepEqual(normalizeDraftStore({ drafts: "nope" }), emptyDraftStore());

  const valid = draftWithId(IDS.draft);
  const invalid = { ...valid, draft_id: "bad" };
  const normalized = normalizeDraftStore({
    active_draft_id: IDS.draft2,
    drafts: [invalid, valid, draftWithId(IDS.draft2), draftWithId(ID_3), draftWithId(ID_4)],
  });
  assert.equal(normalized.schema_version, 1);
  assert.equal(normalized.drafts.length, MAX_LOCAL_DRAFTS);
  assert.deepEqual(normalized.drafts.map((d) => d.draft_id), [IDS.draft, IDS.draft2, ID_3]);
  assert.equal(normalized.active_draft_id, IDS.draft2);

  const repaired = normalizeDraftStore({ active_draft_id: "missing", drafts: [valid] });
  assert.equal(repaired.active_draft_id, IDS.draft);
  const noDrafts = normalizeDraftStore({ active_draft_id: IDS.draft, drafts: [invalid] });
  assert.equal(noDrafts.active_draft_id, null);
  assert.deepEqual(noDrafts.drafts, []);
});

test("upsertDraft replaces, orders newest first, caps and keeps active pointer valid", () => {
  const store = emptyDraftStore();
  const d1 = draftWithId(IDS.draft);
  const d2 = draftWithId(IDS.draft2);
  const d3 = draftWithId(ID_3);
  const d4 = draftWithId(ID_4);
  let next = upsertDraft(store, d1);
  assert.equal(next.active_draft_id, IDS.draft);
  next = upsertDraft(next, d2);
  assert.deepEqual(next.drafts.map((d) => d.draft_id), [IDS.draft2, IDS.draft]);
  assert.equal(next.active_draft_id, IDS.draft2);

  // Updating an older draft moves it to the front but does not steal active when activate=false.
  const updatedD1 = { ...d1, summary: "edited" };
  next = upsertDraft(next, updatedD1, { activate: false });
  assert.deepEqual(next.drafts.map((d) => d.draft_id), [IDS.draft, IDS.draft2]);
  assert.equal(next.active_draft_id, IDS.draft2);
  assert.equal(getDraft(next, IDS.draft)?.summary, "edited");

  next = upsertDraft(next, d3);
  next = upsertDraft(next, d4);
  assert.equal(next.drafts.length, MAX_LOCAL_DRAFTS);
  assert.deepEqual(next.drafts.map((d) => d.draft_id), [ID_4, ID_3, IDS.draft]);
  assert.equal(next.active_draft_id, ID_4);
  assert.equal(getDraft(next, IDS.draft2), null);

  const bounded = upsertDraft(store, d1, { maxDrafts: 1 });
  assert.equal(bounded.drafts.length, 1);
  assert.throws(() => upsertDraft(store, d1, { maxDrafts: 0 }), RangeError);
  assert.throws(
    () => upsertDraft(store, { ...d1, draft_id: "bad" }),
    /Invalid/,
  );
});

test("removeDraft falls back to the next draft when the active one is removed", () => {
  let store: DraftStore = emptyDraftStore();
  store = upsertDraft(store, draftWithId(IDS.draft));
  store = upsertDraft(store, draftWithId(IDS.draft2));
  assert.equal(activeDraft(store)?.draft_id, IDS.draft2);
  const removed = removeDraft(store, IDS.draft2);
  assert.equal(removed.active_draft_id, IDS.draft);
  assert.equal(activeDraft(removed)?.draft_id, IDS.draft);
  const removedOther = removeDraft(store, IDS.draft);
  assert.equal(removedOther.active_draft_id, IDS.draft2);
  const emptied = removeDraft(removeDraft(store, IDS.draft2), IDS.draft);
  assert.equal(emptied.active_draft_id, null);
  assert.equal(activeDraft(emptied), null);
  assert.deepEqual(getDraft(explodedStore(), "missing"), null);
});

function explodedStore(): DraftStore {
  return { schema_version: 1, active_draft_id: "missing", drafts: [draftWithId(IDS.draft)] };
}

test("storage adapters persist drafts, active selection and deletions under atrium.drafts.v1", async () => {
  const storage = createMemoryStorage();
  assert.deepEqual(await loadDraftStore(storage), emptyDraftStore());
  assert.equal(await loadDraft(IDS.draft, storage), null);

  const d1 = draftWithId(IDS.draft);
  const d2 = draftWithId(IDS.draft2);
  await saveDraft(d1, {}, storage);
  await saveDraft(d2, {}, storage);
  const raw = await storage.get(DRAFTS_STORAGE_KEY);
  const stored = raw[DRAFTS_STORAGE_KEY] as DraftStore;
  assert.equal(stored.schema_version, 1);
  assert.equal(stored.drafts.length, 2);
  assert.equal(stored.active_draft_id, IDS.draft2);

  await setActiveDraft(IDS.draft, storage);
  assert.equal((await loadDraftStore(storage)).active_draft_id, IDS.draft);
  assert.equal((await loadDraft(IDS.draft, storage))?.draft_id, IDS.draft);
  await assert.rejects(() => setActiveDraft("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99", storage), /not found/i);

  const afterDelete = await deleteDraft(IDS.draft, storage);
  assert.equal(afterDelete.drafts.length, 1);
  assert.equal(afterDelete.active_draft_id, IDS.draft2);
  assert.equal((await loadDraftStore(storage)).drafts.length, 1);

  // persisted store reloads through normalizeDraftStore even if raw data contains junk
  await storage.set({ [DRAFTS_STORAGE_KEY]: { drafts: [d1, { bad: true }], active_draft_id: "missing" } });
  const sanitized = await loadDraftStore(storage);
  assert.equal(sanitized.drafts.length, 1);
  assert.equal(sanitized.active_draft_id, IDS.draft);
  assert.equal((await persistDraftStore(emptyDraftStore(), storage)).drafts.length, 0);
  assert.equal((await loadDraftStore(storage)).active_draft_id, null);
  assert.equal(BASE_TIME.length, 24);

  await saveDraft(draftWithId(IDS.draft), {}, storage);
  const cleared = await clearAllDrafts(storage);
  assert.equal(cleared.drafts.length, 0);
  assert.equal(cleared.active_draft_id, null);
  assert.equal((await loadDraftStore(storage)).drafts.length, 0);
});
