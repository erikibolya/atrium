import * as React from "react";
import {
  BUILT_IN_THEMES,
  THEME_SCHEMA_VERSION,
  TOKEN_SCHEMA,
  checkThemeContrast,
  formatContrastRatio,
  getBuiltInTheme,
  themeToCssVariables,
  validateTheme,
  type PartialThemeTokens,
  type Theme,
  type ThemeInput,
  type ThemeValidationError,
} from "@atrium/tokens";
import {
  Badge,
  Button,
  Input,
  Select,
  Textarea,
  cn,
} from "@atrium/ui";
import { Palette, Plus, RefreshCw, Save, Trash2, Upload, Download } from "lucide-react";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import { useHubPreferences } from "./theme";
import type { HubApi, HubLocale, PreferencesDensity, ThemeDocument } from "./types";

export interface ThemeSettingsPanelProps {
  api: HubApi;
}

type Draft = ThemeInput;

interface Notice {
  key: HubMessageKey;
  params?: TranslateParams;
}

function cloneTokens(tokens: unknown): PartialThemeTokens {
  return JSON.parse(JSON.stringify(tokens)) as PartialThemeTokens;
}

function copyBuiltIn(theme: Theme): Draft {
  return {
    schemaVersion: THEME_SCHEMA_VERSION,
    id: theme.id,
    name: theme.name,
    ...(theme.description ? { description: theme.description } : {}),
    appearance: theme.appearance,
    tokens: cloneTokens(theme.tokens),
  };
}

function docToDraft(doc: ThemeDocument): Draft | null {
  const validated = validateTheme(doc);
  if (!validated.ok) return null;
  const theme = validated.theme;
  return {
    schemaVersion: THEME_SCHEMA_VERSION,
    id: theme.id,
    name: theme.name,
    ...(theme.description ? { description: theme.description } : {}),
    ...(theme.extends ? { extends: theme.extends } : {}),
    appearance: theme.appearance,
    tokens: cloneTokens(theme.tokens),
  };
}

function draftToDocument(draft: Draft, resolved: Theme): ThemeDocument {
  return {
    schemaVersion: 1,
    id: draft.id.trim(),
    name: draft.name.trim(),
    ...(draft.description?.trim() ? { description: draft.description.trim() } : {}),
    ...(draft.extends ? { extends: draft.extends } : {}),
    appearance: draft.appearance ?? resolved.appearance,
    tokens: JSON.parse(JSON.stringify(resolved.tokens)) as Record<
      string,
      Record<string, string | number>
    >,
  };
}

function nextCustomThemeId(existing: readonly ThemeDocument[]): string {
  const used = new Set<string>(existing.map((theme) => theme.id));
  for (let index = 1; index < 1000; index += 1) {
    const candidate = `custom-theme-${index}`;
    if (!used.has(candidate)) return candidate;
  }
  return `custom-theme-${Date.now()}`;
}

function setDraftToken(
  draft: Draft,
  group: string,
  key: string,
  value: string | number,
): Draft {
  const tokens = { ...(draft.tokens ?? {}) } as Record<string, Record<string, string | number>>;
  tokens[group] = { ...(tokens[group] ?? {}), [key]: value };
  return { ...draft, tokens: tokens as PartialThemeTokens };
}

export function ThemeSettingsPanel({ api }: ThemeSettingsPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const {
    preferences,
    source,
    loading,
    syncing,
    offline,
    conflictRevision,
    error,
    updatePreferences,
    reload,
  } = useHubPreferences();
  const [locale, setLocale] = React.useState<HubLocale>(preferences.locale);
  const [density, setDensity] = React.useState<PreferencesDensity>(preferences.density);
  const [accent, setAccent] = React.useState(preferences.accent_override ?? "");
  const [inspectorWidth, setInspectorWidth] = React.useState(
    preferences.layout.inspector_width !== undefined
      ? String(preferences.layout.inspector_width)
      : "",
  );
  const [inspectorPercent, setInspectorPercent] = React.useState(
    preferences.layout.inspector_percent !== undefined
      ? String(preferences.layout.inspector_percent)
      : "",
  );
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const [draft, setDraft] = React.useState<Draft | null>(null);
  const [savedDraft, setSavedDraft] = React.useState<Draft | null>(null);
  const [editingOriginalId, setEditingOriginalId] = React.useState<string | null>(null);
  const [jsonText, setJsonText] = React.useState("");
  const [jsonError, setJsonError] = React.useState<string | null>(null);
  const [jsonErrors, setJsonErrors] = React.useState<ThemeValidationError[]>([]);

  React.useEffect(() => {
    setLocale(preferences.locale);
    setDensity(preferences.density);
    setAccent(preferences.accent_override ?? "");
    setInspectorWidth(
      preferences.layout.inspector_width !== undefined
        ? String(preferences.layout.inspector_width)
        : "",
    );
    setInspectorPercent(
      preferences.layout.inspector_percent !== undefined
        ? String(preferences.layout.inspector_percent)
        : "",
    );
  }, [preferences]);

  const themeOptions = React.useMemo(() => {
    const custom = preferences.custom_themes
      .map((doc) => {
        const result = validateTheme(doc);
        return result.ok ? result.theme : null;
      })
      .filter((theme): theme is Theme => theme !== null);
    return { custom };
  }, [preferences.custom_themes]);

  const validation = React.useMemo(() => (draft ? validateTheme(draft) : null), [draft]);
  const resolvedTheme = validation && validation.ok ? validation.theme : null;
  const liveErrors: ThemeValidationError[] =
    validation && !validation.ok ? validation.errors : jsonErrors;
  const contrastReport = React.useMemo(
    () => (resolvedTheme ? checkThemeContrast(resolvedTheme, { profile: "aa" }) : null),
    [resolvedTheme],
  );
  const previewVars = React.useMemo(
    () => (resolvedTheme ? themeToCssVariables(resolvedTheme) : null),
    [resolvedTheme],
  );

  const handleSelectTheme = (themeId: string) => {
    setNotice(null);
    void updatePreferences({ theme_id: themeId });
  };

  const handleSavePreferences = () => {
    setNotice(null);
    const parseOptionalInt = (raw: string): number | undefined => {
      const trimmed = raw.trim();
      if (!/^\d+$/.test(trimmed)) return undefined;
      const value = Number.parseInt(trimmed, 10);
      return Number.isFinite(value) ? value : undefined;
    };
    const layout = {
      ...preferences.layout,
      inspector_width: parseOptionalInt(inspectorWidth),
      inspector_percent: parseOptionalInt(inspectorPercent),
    };
    void updatePreferences({
      locale,
      density,
      accent_override: accent.trim() ? accent.trim() : null,
      layout,
    }).then((ok) => {
      if (ok) setNotice({ key: "theme.saved" });
    });
  };

  const startNewTheme = () => {
    const base =
      getBuiltInTheme(preferences.theme_id) ??
      getBuiltInTheme("atrium-dark") ??
      BUILT_IN_THEMES[0]!;
    const id = nextCustomThemeId(preferences.custom_themes);
    const draftTheme: Draft = {
      ...copyBuiltIn(base),
      id,
      name: t("theme.editor.defaultName", { number: id.replace("custom-theme-", "") }),
      description: undefined,
    };
    setDraft(draftTheme);
    setSavedDraft(null);
    setEditingOriginalId(null);
    setJsonText(JSON.stringify(draftTheme, null, 2));
    setJsonError(null);
    setJsonErrors([]);
    setNotice(null);
  };

  const startEditTheme = (doc: ThemeDocument) => {
    const next = docToDraft(doc);
    if (!next) return;
    setDraft(next);
    setSavedDraft(next);
    setEditingOriginalId(doc.id);
    setJsonText(JSON.stringify(next, null, 2));
    setJsonError(null);
    setJsonErrors([]);
    setNotice(null);
  };

  const handleDeleteTheme = (themeId: string) => {
    const nextThemes = preferences.custom_themes.filter((theme) => theme.id !== themeId);
    const nextThemeId =
      preferences.theme_id === themeId ? "atrium-dark" : preferences.theme_id;
    if (editingOriginalId === themeId) {
      setDraft(null);
      setEditingOriginalId(null);
      setJsonText("");
    }
    void updatePreferences({
      custom_themes: nextThemes,
      theme_id: nextThemeId,
    }).then((ok) => {
      if (ok) setNotice({ key: "theme.editor.deleted" });
    });
  };

  const handleLoadJson = () => {
    setJsonError(null);
    setJsonErrors([]);
    let parsed: unknown;
    try {
      parsed = JSON.parse(jsonText) as unknown;
    } catch {
      setJsonError(t("theme.editor.invalidJson"));
      return;
    }
    const result = validateTheme(parsed);
    if (!result.ok) {
      setJsonErrors(result.errors);
      return;
    }
    const theme = result.theme;
    const normalized: Draft = {
      schemaVersion: THEME_SCHEMA_VERSION,
      id: theme.id,
      name: theme.name,
      ...(theme.description ? { description: theme.description } : {}),
      ...(theme.extends ? { extends: theme.extends } : {}),
      appearance: theme.appearance,
      tokens: cloneTokens(theme.tokens),
    };
    setDraft(normalized);
    setJsonText(JSON.stringify(normalized, null, 2));
  };

  const handleExportJson = () => {
    if (!draft) return;
    setJsonText(JSON.stringify(draft, null, 2));
    setJsonError(null);
  };

  const handleResetDraft = () => {
    if (!draft) return;
    const base =
      (draft.extends ? getBuiltInTheme(draft.extends) : undefined) ??
      getBuiltInTheme("atrium-dark") ??
      BUILT_IN_THEMES[0]!;
    const reset: Draft = {
      ...copyBuiltIn(base),
      id: draft.id,
      name: draft.name,
      ...(draft.description ? { description: draft.description } : {}),
      ...(draft.extends ? { extends: draft.extends } : {}),
    };
    setDraft(reset);
    setJsonText(JSON.stringify(reset, null, 2));
    setJsonErrors([]);
    setNotice({ key: "theme.editor.resetDone" });
  };

  const handleSaveCustomTheme = () => {
    if (!draft || !resolvedTheme) return;
    const document = draftToDocument(draft, resolvedTheme);
    const existing = preferences.custom_themes;
    const withoutOriginal = editingOriginalId
      ? existing.filter((theme) => theme.id !== editingOriginalId)
      : existing;
    const withoutCurrent = withoutOriginal.filter((theme) => theme.id !== document.id);
    const nextThemes = [...withoutCurrent, document];
    setEditingOriginalId(document.id);
    setJsonText(JSON.stringify(draft, null, 2));
    void updatePreferences({ custom_themes: nextThemes }).then((ok) => {
      if (ok) {
        setSavedDraft(draft);
        setNotice({ key: "theme.editor.saved" });
      }
    });
  };

  const themeLabel = (theme: Theme): string => {
    switch (theme.id) {
      case "atrium-dark":
        return theme.name;
      case "atrium-light":
        return theme.name;
      case "atrium-brand":
        return theme.name;
      case "atrium-high-contrast":
        return theme.name;
      default:
        return theme.name || theme.id;
    }
  };

  const issueList =
    error && error.issues && error.issues.length > 0
      ? error.issues.map((issue) => `${issue.path ?? ""}: ${issue.message ?? issue.code ?? ""}`)
      : [];

  const preferencesChanged = locale !== preferences.locale || density !== preferences.density ||
    accent !== (preferences.accent_override ?? "") ||
    inspectorWidth !== String(preferences.layout.inspector_width ?? "") ||
    inspectorPercent !== String(preferences.layout.inspector_percent ?? "");
  const themeChanged = Boolean(draft && (JSON.stringify(draft) !== JSON.stringify(savedDraft) ||
    jsonText !== JSON.stringify(draft, null, 2)));

  return (
    <section
      data-hub-view="theme"
      data-update-pending={syncing || preferencesChanged || themeChanged}
      aria-label={t("theme.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <Palette className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("theme.title")}</h2>
        {syncing ? (
          <span role="status" className="text-xs text-muted">
            {t("theme.saving")}
          </span>
        ) : null}
        {source === "cache" || source === "default" ? (
          <span className="ml-auto text-xs text-muted">{t("theme.loading")}</span>
        ) : null}
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-3">
        <div className="mx-auto grid max-w-5xl gap-3">
          {notice ? (
            <div
              role="status"
              aria-live="polite"
              data-theme-notice={notice.key}
              className="rounded-md border border-success-border bg-success-bg px-3 py-2 text-xs text-success"
            >
              {t(notice.key, notice.params)}
            </div>
          ) : null}
          {loading && source !== "server" ? (
            <div role="status" className="rounded-md border border-subtle bg-panel px-3 py-2 text-xs text-secondary">
              {t("theme.loading")}
            </div>
          ) : null}
          {offline ? (
            <div
              role="status"
              data-theme-offline="true"
              className="rounded-md border border-warning-border bg-warning-bg px-3 py-2 text-xs text-warning"
            >
              {source === "cache" ? t("theme.offlineCached") : t("theme.offlineFallback")}
            </div>
          ) : null}
          {conflictRevision !== undefined ? (
            <div
              role="alert"
              data-theme-conflict={conflictRevision}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
            >
              <span>{t("theme.conflict", { revision: conflictRevision })}</span>
              <Button
                variant="secondary"
                size="xs"
                onClick={() => void reload()}
                className="motion-reduce:transition-none"
              >
                <RefreshCw className="size-3" aria-hidden="true" />
                {t("theme.reload")}
              </Button>
            </div>
          ) : null}
          {error && !offline && conflictRevision === undefined ? (
            <div
              role="alert"
              className="rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
            >
              <p>
                {t("theme.syncError")} {localizedError(i18n, error)}
              </p>
              {issueList.length > 0 ? (
                <ul className="mt-1 list-disc pl-4">
                  {issueList.map((issue) => (
                    <li key={issue}>{issue}</li>
                  ))}
                </ul>
              ) : null}
            </div>
          ) : null}

          <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("theme.appearance")}>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("theme.appearance")}
            </h3>
            <div role="radiogroup" aria-label={t("theme.select")} className="grid gap-1.5">
              <ThemeRadioOption
                id="system"
                name={t("theme.system")}
                description={t("theme.systemDescription")}
                checked={preferences.theme_id === "system"}
                onSelect={() => handleSelectTheme("system")}
              />
              {BUILT_IN_THEMES.map((theme) => (
                <ThemeRadioOption
                  key={theme.id}
                  id={theme.id}
                  name={themeLabel(theme)}
                  description={theme.description}
                  theme={theme}
                  checked={preferences.theme_id === theme.id}
                  onSelect={() => handleSelectTheme(theme.id)}
                />
              ))}
              {themeOptions.custom.map((theme) => (
                <ThemeRadioOption
                  key={theme.id}
                  id={theme.id}
                  name={themeLabel(theme)}
                  description={theme.description ?? theme.id}
                  theme={theme}
                  checked={preferences.theme_id === theme.id}
                  onSelect={() => handleSelectTheme(theme.id)}
                />
              ))}
            </div>
          </section>

          <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("theme.title")}>
            <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-locale">
                {t("theme.locale")}
                <Select
                  id="hub-theme-locale"
                  value={locale}
                  onChange={(event) => setLocale(event.target.value as HubLocale)}
                >
                  <option value="en">{t("theme.locale.en")}</option>
                  <option value="cs">{t("theme.locale.cs")}</option>
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-density">
                {t("theme.density")}
                <Select
                  id="hub-theme-density"
                  value={density}
                  onChange={(event) => setDensity(event.target.value as PreferencesDensity)}
                >
                  <option value="compact">{t("theme.density.compact")}</option>
                  <option value="comfortable">{t("theme.density.comfortable")}</option>
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-accent">
                {t("theme.accent")}
                <Input
                  id="hub-theme-accent"
                  value={accent}
                  placeholder={t("theme.accentPlaceholder")}
                  onChange={(event) => setAccent(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-inspector-width">
                {t("theme.inspectorWidth")}
                <Input
                  id="hub-theme-inspector-width"
                  inputMode="numeric"
                  value={inspectorWidth}
                  onChange={(event) => setInspectorWidth(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-inspector-percent">
                {t("theme.inspectorPercent")}
                <Input
                  id="hub-theme-inspector-percent"
                  inputMode="numeric"
                  value={inspectorPercent}
                  onChange={(event) => setInspectorPercent(event.target.value)}
                />
              </label>
            </div>
            <div className="mt-2">
              <Button
                variant="primary"
                size="sm"
                onClick={handleSavePreferences}
                disabled={syncing}
                className="motion-reduce:transition-none"
              >
                <Save className="size-3.5" aria-hidden="true" />
                {t("theme.savePreferences")}
              </Button>
            </div>
          </section>

          <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("theme.custom")}>
            <div className="mb-2 flex flex-wrap items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("theme.custom")}
              </h3>
              <Button
                variant="secondary"
                size="xs"
                onClick={startNewTheme}
                className="motion-reduce:transition-none"
              >
                <Plus className="size-3" aria-hidden="true" />
                {t("theme.editor.new")}
              </Button>
            </div>
            {preferences.custom_themes.length === 0 ? (
              <p className="text-xs text-muted">{t("theme.customEmpty")}</p>
            ) : (
              <ul className="grid gap-1.5" role="list">
                {preferences.custom_themes.map((theme) => (
                  <li
                    key={theme.id}
                    data-custom-theme={theme.id}
                    className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs"
                  >
                    <span className="min-w-0 flex-1 truncate font-medium text-primary">{theme.name}</span>
                    <span className="font-mono text-xs text-muted">{theme.id}</span>
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => startEditTheme(theme)}
                      className="motion-reduce:transition-none"
                    >
                      {t("theme.editor.edit")}
                    </Button>
                    <Button
                      variant="danger"
                      size="xs"
                      onClick={() => handleDeleteTheme(theme.id)}
                      className="motion-reduce:transition-none"
                    >
                      <Trash2 className="size-3" aria-hidden="true" />
                      {t("theme.editor.delete")}
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section
            className="rounded-md border border-subtle bg-panel p-3"
            aria-label={t("theme.editor.title")}
          >
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("theme.editor.title")}
            </h3>
            {!draft ? (
              <p className="text-xs text-muted">{t("theme.editor.selectToEdit")}</p>
            ) : (
              <div className="grid gap-3">
                <div className="grid gap-2 sm:grid-cols-2">
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-edit-id">
                    {t("theme.editor.id")}
                    <Input
                      id="hub-theme-edit-id"
                      value={draft.id}
                      onChange={(event) => setDraft({ ...draft, id: event.target.value })}
                    />
                  </label>
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-edit-name">
                    {t("theme.editor.name")}
                    <Input
                      id="hub-theme-edit-name"
                      value={draft.name}
                      onChange={(event) => setDraft({ ...draft, name: event.target.value })}
                    />
                  </label>
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-edit-description">
                    {t("theme.editor.description")}
                    <Input
                      id="hub-theme-edit-description"
                      value={draft.description ?? ""}
                      onChange={(event) =>
                        setDraft({
                          ...draft,
                          description: event.target.value || undefined,
                        })
                      }
                    />
                  </label>
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-edit-extends">
                    {t("theme.editor.extends")}
                    <Select
                      id="hub-theme-edit-extends"
                      value={draft.extends ?? ""}
                      onChange={(event) => {
                        const value = event.target.value;
                        const base = value ? getBuiltInTheme(value) : undefined;
                        setDraft({
                          ...draft,
                          extends: value || undefined,
                          appearance: base ? base.appearance : (draft.appearance ?? "dark"),
                        });
                      }}
                    >
                      <option value="">{t("theme.editor.extendsNone")}</option>
                      {BUILT_IN_THEMES.map((theme) => (
                        <option key={theme.id} value={theme.id}>
                          {theme.name}
                        </option>
                      ))}
                    </Select>
                  </label>
                  <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-theme-edit-appearance">
                    {t("theme.editor.appearance")}
                    <Select
                      id="hub-theme-edit-appearance"
                      value={draft.appearance ?? "dark"}
                      onChange={(event) =>
                        setDraft({
                          ...draft,
                          appearance: event.target.value as Theme["appearance"],
                        })
                      }
                    >
                      <option value="dark">{t("theme.editor.appearance.dark")}</option>
                      <option value="light">{t("theme.editor.appearance.light")}</option>
                      <option value="high-contrast">
                        {t("theme.editor.appearance.high-contrast")}
                      </option>
                    </Select>
                  </label>
                </div>

                <div className="flex flex-wrap gap-2">
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={handleSaveCustomTheme}
                    disabled={!resolvedTheme || syncing}
                    className="motion-reduce:transition-none"
                  >
                    <Save className="size-3.5" aria-hidden="true" />
                    {t("theme.editor.save")}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={handleResetDraft}
                    className="motion-reduce:transition-none"
                  >
                    {t("theme.editor.reset")}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={handleExportJson}
                    className="motion-reduce:transition-none"
                  >
                    <Download className="size-3.5" aria-hidden="true" />
                    {t("theme.editor.export")}
                  </Button>
                </div>

                <div className="grid gap-3 lg:grid-cols-2">
                  <div className="grid gap-2">
                    <h4 className="text-xs font-semibold text-secondary">{t("theme.editor.tokens")}</h4>
                    <div className="max-h-72 overflow-auto rounded-sm border border-subtle bg-canvas p-2">
                      {(Object.keys(TOKEN_SCHEMA) as Array<keyof typeof TOKEN_SCHEMA>).map((group) => (
                        <fieldset key={group} className="mb-2 last:mb-0">
                          <legend className="mb-1 text-xs font-semibold uppercase tracking-wide text-muted">
                            {t(`theme.editor.tokenGroup.${group}`)}
                          </legend>
                          <div className="grid gap-1 sm:grid-cols-2">
                            {(Object.entries(TOKEN_SCHEMA[group]) as Array<[string, string]>).map(
                              ([key, kind]) => {
                                const groupTokens = (draft.tokens?.[group] ?? {}) as Record<
                                  string,
                                  string | number | undefined
                                >;
                                const current = groupTokens[key];
                                return (
                                  <label
                                    key={key}
                                    className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] items-center gap-1 text-xs text-secondary"
                                  >
                                    <span className="truncate font-mono" title={key}>
                                      {key}
                                    </span>
                                    <Input
                                      aria-label={`${group}.${key}`}
                                      type={kind === "integer" ? "number" : "text"}
                                      inputSize="sm"
                                      className="h-6 font-mono text-xs"
                                      value={current === undefined ? "" : String(current)}
                                      onChange={(event) => {
                                        if (kind === "integer") {
                                          const parsed = Number.parseInt(event.target.value, 10);
                                          setDraft(
                                            setDraftToken(
                                              draft,
                                              group,
                                              key,
                                              Number.isFinite(parsed) ? parsed : 0,
                                            ),
                                          );
                                        } else {
                                          setDraft(setDraftToken(draft, group, key, event.target.value));
                                        }
                                      }}
                                    />
                                  </label>
                                );
                              },
                            )}
                          </div>
                        </fieldset>
                      ))}
                    </div>
                  </div>

                  <div className="grid content-start gap-2">
                    <h4 className="text-xs font-semibold text-secondary">{t("theme.editor.json")}</h4>
                    <Textarea
                      aria-label={t("theme.editor.json")}
                      rows={6}
                      value={jsonText}
                      onChange={(event) => setJsonText(event.target.value)}
                      className="font-mono text-xs"
                    />
                    <div>
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={handleLoadJson}
                        className="motion-reduce:transition-none"
                      >
                        <Upload className="size-3.5" aria-hidden="true" />
                        {t("theme.editor.import")}
                      </Button>
                    </div>
                    {jsonError ? (
                      <p role="alert" className="text-xs text-danger">
                        {jsonError}
                      </p>
                    ) : null}
                    <h4 className="mt-2 text-xs font-semibold text-secondary">
                      {t("theme.editor.preview")}
                    </h4>
                    <div
                      data-theme-preview=""
                      style={(previewVars ?? {}) as React.CSSProperties}
                      className="grid gap-2 rounded-md border border-default bg-panel p-3 text-primary"
                    >
                      <p className="text-xs text-primary">{t("theme.editor.previewText")}</p>
                      <div className="flex flex-wrap items-center gap-2">
                        <Button variant="primary" size="sm" className="motion-reduce:transition-none">
                          {t("theme.editor.previewPrimary")}
                        </Button>
                        <Badge variant="success">{t("theme.editor.previewBadge")}</Badge>
                      </div>
                    </div>
                  </div>
                </div>

                {liveErrors.length > 0 ? (
                  <div
                    role="alert"
                    data-theme-validation-errors={liveErrors.length}
                    className="rounded-sm border border-danger-border bg-danger-bg p-2 text-xs text-danger"
                  >
                    <p className="font-semibold">
                      {t("theme.editor.validationErrors")} ·{" "}
                      {t("theme.editor.errorCount", { count: liveErrors.length })}
                    </p>
                    <ul className="mt-1 list-disc pl-4">
                      {liveErrors.map((issue, index) => (
                        <li key={`${issue.path}-${index}`}>
                          <span className="font-mono">{issue.path}</span>: {issue.message}
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}

                {contrastReport ? (
                  <div
                    data-theme-contrast={contrastReport.ok ? "pass" : "warnings"}
                    className={cn(
                      "rounded-sm border p-2 text-xs",
                      contrastReport.ok
                        ? "border-success-border bg-success-bg text-success"
                        : "border-warning-border bg-warning-bg text-warning",
                    )}
                  >
                    <p className="font-semibold">{t("theme.editor.contrast")}</p>
                    {contrastReport.ok ? (
                      <p>{t("theme.editor.contrastPass")}</p>
                    ) : (
                      <ul className="mt-1 list-disc pl-4">
                        {contrastReport.results
                          .filter((result) => !result.passes)
                          .slice(0, 24)
                          .map((result) => (
                            <li
                              key={result.id}
                              data-contrast-failure={`${result.foregroundToken} on ${result.backgroundToken}`}
                              data-contrast-ratio={result.ratio.toFixed(2)}
                            >
                              {t("theme.editor.contrastFail", {
                                fg: result.foregroundToken,
                                bg: result.backgroundToken,
                                ratio: formatContrastRatio(result.ratio),
                                required: `${result.required.toFixed(2)}:1`,
                              })}
                            </li>
                          ))}
                      </ul>
                    )}
                  </div>
                ) : null}
              </div>
            )}
          </section>
        </div>
      </div>
    </section>
  );
}

function ThemeRadioOption({
  id,
  name,
  description,
  theme,
  checked,
  onSelect,
}: {
  id: string;
  name: string;
  description?: string;
  theme?: Theme;
  checked: boolean;
  onSelect: () => void;
}) {
  const { t } = useHubI18n();
  const vars = theme ? themeToCssVariables(theme) : null;
  return (
    <label
      data-theme-option={id}
      className={cn(
        "flex cursor-pointer items-center gap-2 rounded-sm border px-2 py-1.5 text-xs transition-colors focus-within:ring-2 focus-within:ring-focus-ring motion-reduce:transition-none",
        checked ? "border-brand bg-selected" : "border-subtle bg-panel-raised hover:bg-hover",
      )}
    >
      <input
        type="radio"
        name="hub-theme"
        value={id}
        checked={checked}
        onChange={onSelect}
        className="size-3.5 accent-[var(--atrium-brand)]"
      />
      {vars ? (
        <span
          aria-hidden="true"
          data-theme-swatch={id}
          className="inline-flex h-4 w-4 shrink-0 overflow-hidden rounded-sm border"
          style={{
            borderColor: vars["--atrium-border-strong"],
            backgroundColor: vars["--atrium-bg-window"],
          }}
        >
          <span
            className="h-full w-1.5"
            style={{ backgroundColor: vars["--atrium-brand"] }}
          />
        </span>
      ) : (
        <span aria-hidden="true" className="inline-flex size-5 shrink-0 items-center justify-center rounded-sm border border-default bg-input text-xs text-muted">
          {t("theme.editor.osBadge")}
        </span>
      )}
      <span className="min-w-0 flex-1">
        <span className="block truncate font-medium text-primary">{name}</span>
        {description ? <span className="block truncate text-xs text-muted">{description}</span> : null}
      </span>
    </label>
  );
}
