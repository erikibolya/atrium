import * as React from "react";
import { RefreshCw, Save } from "lucide-react";
import { Button, ConfirmDialog, Input, Select, useToast } from "@atrium/ui";

import { AtriumApiError } from "../../lib/api/errors";
import { useI18n } from "../../lib/i18n";
import type { AuthSessionView } from "../../lib/runtime/types";
import {
  CUSTOM_MODEL_OPTION,
  MODEL_DEFAULT_ROLE_KEYS,
  MODEL_PROVIDER_CATALOG,
  MODEL_VARIANT_SUGGESTIONS,
  catalogModelsForProvider,
  composeModelReference,
  modelDefaultsPermission,
  parseModelReference,
  validateModelProviderId,
  validateRoleModelDefault,
  type InstanceModelDefaultsView,
  type ModelDefaultRoleKey,
  type ModelDefaultsApi,
  type RoleModelDefault,
  type RoleModelDefaults,
  type RoleModelValidationError,
} from "../../lib/models/model-defaults";

const CUSTOM = CUSTOM_MODEL_OPTION;

interface RoleDraft {
  providerSelect: string;
  customProvider: string;
  modelSelect: string;
  customModel: string;
  variantSelect: string;
  customVariant: string;
}

type RoleDrafts = Record<ModelDefaultRoleKey, RoleDraft>;
type RoleErrors = Partial<Record<ModelDefaultRoleKey, RoleModelValidationError>>;

interface SaveErrorState {
  code: string;
  message: string;
}

function draftFromRole(role: RoleModelDefault): RoleDraft {
  const { provider, modelId } = parseModelReference(role.model);
  const providerKnown = MODEL_PROVIDER_CATALOG.some((entry) => entry.id === provider);
  const providerSelect = provider && providerKnown ? provider : CUSTOM;
  const customProvider = provider && providerKnown ? "" : provider;
  const catalogModels = providerKnown ? catalogModelsForProvider(provider) : [];
  const modelKnown = Boolean(modelId) && catalogModels.includes(modelId);
  const variant = role.variant ?? "";
  const variantKnown =
    variant === "" ||
    (MODEL_VARIANT_SUGGESTIONS as readonly string[]).includes(variant);
  return {
    providerSelect,
    customProvider,
    modelSelect: modelKnown ? modelId : CUSTOM,
    customModel: modelKnown ? "" : modelId,
    variantSelect: variantKnown ? variant : CUSTOM,
    customVariant: variantKnown ? "" : variant,
  };
}

function draftsFromView(view: InstanceModelDefaultsView): RoleDrafts {
  return {
    orchestrator: draftFromRole(view.roles.orchestrator),
    reviewer: draftFromRole(view.roles.reviewer),
    programmer: draftFromRole(view.roles.programmer),
    qa: draftFromRole(view.roles.qa),
  };
}

function resolvedModel(draft: RoleDraft): string {
  const provider =
    draft.providerSelect === CUSTOM ? draft.customProvider.trim() : draft.providerSelect;
  const modelId = draft.modelSelect === CUSTOM ? draft.customModel.trim() : draft.modelSelect;
  // A custom provider must be named explicitly; otherwise a nested model id such as
  // "anthropic/claude-sonnet-4-5" would be silently re-parsed as provider "anthropic".
  if (draft.providerSelect === CUSTOM && !provider) return "";
  return composeModelReference(provider, modelId);
}

function resolvedVariant(draft: RoleDraft): string | null {
  if (draft.variantSelect === "") return null;
  if (draft.variantSelect === CUSTOM) {
    const custom = draft.customVariant.trim();
    return custom ? custom : null;
  }
  return draft.variantSelect;
}

function rolesFromDrafts(drafts: RoleDrafts): RoleModelDefaults {
  const roles = {} as RoleModelDefaults;
  for (const roleKey of MODEL_DEFAULT_ROLE_KEYS) {
    roles[roleKey] = {
      model: resolvedModel(drafts[roleKey]),
      variant: resolvedVariant(drafts[roleKey]),
    };
  }
  return roles;
}

function modelOptionsFor(draft: RoleDraft): readonly string[] {
  if (draft.providerSelect === CUSTOM) return [];
  return catalogModelsForProvider(draft.providerSelect);
}

function saveErrorCode(error: unknown): string {
  if (error instanceof AtriumApiError) return error.code;
  if (error && typeof error === "object" && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && code) return code;
  }
  return "request_failed";
}

function permissionMessageKey(reason: string | null): string {
  switch (reason) {
    case "not_admin":
      return "settings.aiModels.permission.notAdmin";
    case "missing_scope":
      return "settings.aiModels.permission.missingScope";
    case "read_only":
      return "settings.aiModels.permission.readOnly";
    default:
      return "settings.aiModels.permission.unsupported";
  }
}

function validationMessageKey(error: RoleModelValidationError): string {
  switch (error) {
    case "model_required":
      return "settings.aiModels.error.invalidModelRequired";
    case "provider_invalid":
      return "settings.aiModels.error.invalidProvider";
    case "variant_invalid":
      return "settings.aiModels.error.invalidVariant";
    default:
      return "settings.aiModels.error.invalidModel";
  }
}

export interface AiModelsSettingsProps {
  api: ModelDefaultsApi;
  session: AuthSessionView | null;
  /** Refresh saved defaults on entry, preserving edits across tab switches. */
  active: boolean;
}

export function AiModelsSettings({ api, session, active }: AiModelsSettingsProps) {
  const { t } = useI18n();
  const { toast } = useToast();
  const permission = React.useMemo(() => modelDefaultsPermission(session), [session]);

  const [view, setView] = React.useState<InstanceModelDefaultsView | null>(null);
  const [drafts, setDrafts] = React.useState<RoleDrafts | null>(null);
  const [loading, setLoading] = React.useState(false);
  const [saving, setSaving] = React.useState(false);
  const [loadError, setLoadError] = React.useState<string | null>(null);
  const [saveError, setSaveError] = React.useState<SaveErrorState | null>(null);
  const [roleErrors, setRoleErrors] = React.useState<RoleErrors>({});
  const [notice, setNotice] = React.useState<string | null>(null);
  const [confirmOpen, setConfirmOpen] = React.useState(false);
  const requestSeq = React.useRef(0);

  const applyView = React.useCallback((next: InstanceModelDefaultsView) => {
    setView(next);
    setDrafts(draftsFromView(next));
    setRoleErrors({});
  }, []);

  const loadDefaults = React.useCallback(
    async (mode: "initial" | "manual" | "latest") => {
      const seq = ++requestSeq.current;
      setLoading(true);
      setLoadError(null);
      try {
        const next = await api.get();
        if (seq !== requestSeq.current) return;
        applyView(next);
        if (mode !== "initial") {
          setSaveError(null);
          setNotice(mode === "latest" ? "settings.aiModels.reloaded" : null);
        }
      } catch (error) {
        if (seq !== requestSeq.current) return;
        const code = saveErrorCode(error);
        if (!view) {
          setLoadError(code);
          return;
        }
        setSaveError({
          code,
          message: error instanceof AtriumApiError ? error.message : "",
        });
      } finally {
        if (seq === requestSeq.current) setLoading(false);
      }
    },
    [api, applyView, view],
  );

  const pending = saving || Boolean(view && drafts && JSON.stringify(drafts) !== JSON.stringify(draftsFromView(view)));
  React.useEffect(() => {
    if (!active || pending) return;
    setSaveError(null);
    setNotice(null);
    setConfirmOpen(false);
    void loadDefaults("initial");
    // Reload only when the settings tab/dialog opens, not on every local state change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, api]);

  const updateRoleDraft = (
    roleKey: ModelDefaultRoleKey,
    updater: (current: RoleDraft) => RoleDraft,
  ) => {
    setDrafts((previous) => {
      if (!previous) return previous;
      return { ...previous, [roleKey]: updater(previous[roleKey]) };
    });
    setRoleErrors((previous) => {
      if (!(roleKey in previous)) return previous;
      const next = { ...previous };
      delete next[roleKey];
      return next;
    });
    setNotice(null);
    setSaveError(null);
  };

  const setRoleField = (
    roleKey: ModelDefaultRoleKey,
    patch: Partial<RoleDraft>,
  ) => {
    updateRoleDraft(roleKey, (current) => ({ ...current, ...patch }));
  };

  const handleProviderChange = (roleKey: ModelDefaultRoleKey, value: string) => {
    updateRoleDraft(roleKey, (current) => {
      if (value === CUSTOM) {
        const currentModelId = parseModelReference(resolvedModel(current)).modelId;
        return {
          ...current,
          providerSelect: CUSTOM,
          customProvider: current.providerSelect === CUSTOM ? current.customProvider : "",
          modelSelect: CUSTOM,
          customModel: currentModelId,
        };
      }
      const models = catalogModelsForProvider(value);
      const currentModel = resolvedModel(current);
      const currentModelId = parseModelReference(currentModel).modelId;
      const keep = models.includes(currentModelId);
      const nextModel = keep ? currentModelId : (models[0] ?? "");
      return {
        ...current,
        providerSelect: value,
        customProvider: "",
        modelSelect: nextModel,
        customModel: "",
      };
    });
  };

  const handleModelChange = (roleKey: ModelDefaultRoleKey, value: string) => {
    updateRoleDraft(roleKey, (current) => {
      if (value === CUSTOM) {
        const currentModelId = parseModelReference(resolvedModel(current)).modelId;
        return { ...current, modelSelect: CUSTOM, customModel: currentModelId };
      }
      return { ...current, modelSelect: value, customModel: "" };
    });
  };

  const handleVariantChange = (roleKey: ModelDefaultRoleKey, value: string) => {
    updateRoleDraft(roleKey, (current) => {
      if (value === CUSTOM) {
        const currentVariant = resolvedVariant(current) ?? "";
        return { ...current, variantSelect: CUSTOM, customVariant: currentVariant };
      }
      return { ...current, variantSelect: value, customVariant: "" };
    });
  };

  const validateDrafts = (): RoleModelDefaults | null => {
    if (!drafts) return null;
    const roles = rolesFromDrafts(drafts);
    const errors: RoleErrors = {};
    for (const roleKey of MODEL_DEFAULT_ROLE_KEYS) {
      const draft = drafts[roleKey];
      const providerError =
        draft.providerSelect === CUSTOM
          ? validateModelProviderId(draft.customProvider)
          : null;
      const error =
        providerError ?? validateRoleModelDefault(roles[roleKey].model, roles[roleKey].variant);
      if (error) errors[roleKey] = error;
    }
    setRoleErrors(errors);
    if (Object.keys(errors).length > 0) {
      setNotice(null);
      setSaveError(null);
      return null;
    }
    return roles;
  };

  const openConfirm = () => {
    if (!permission.canManage || saving || loading) return;
    const roles = validateDrafts();
    if (!roles) return;
    setConfirmOpen(true);
  };

  const handleSave = async () => {
    if (!permission.canManage || !view || saving) return;
    const roles = validateDrafts();
    if (!roles) return;
    setSaving(true);
    setSaveError(null);
    setNotice(null);
    try {
      const saved = await api.update({ expected_revision: view.revision, roles });
      applyView(saved);
      setNotice("settings.aiModels.saved");
      toast({ title: t("settings.aiModels.saved"), variant: "success" });
    } catch (error) {
      setSaveError({
        code: saveErrorCode(error),
        message: error instanceof AtriumApiError ? error.message : "",
      });
    } finally {
      setSaving(false);
    }
  };

  const handleLoadLatest = () => {
    if (loading || saving) return;
    void loadDefaults("latest");
  };

  const errorMessage = (code: string, context: "load" | "save"): string => {
    switch (code) {
      case "revision_conflict":
        return t("settings.aiModels.error.conflict");
      case "forbidden":
        return t("settings.aiModels.error.forbidden");
      case "insufficient_scope":
      case "csrf_failed":
        return t("settings.aiModels.error.scope");
      case "validation_failed":
      case "malformed_request":
      case "invalid_server_response":
        return t("settings.aiModels.error.validation");
      case "network_error":
      case "timeout":
        return t("settings.aiModels.error.network");
      case "rate_limited":
        return t("settings.aiModels.error.rateLimited");
      case "auth_required":
      case "session_expired":
      case "invalid_token":
        return t("settings.aiModels.error.auth");
      default:
        return context === "load"
          ? t("settings.aiModels.loadError")
          : t("settings.aiModels.error.save");
    }
  };

  const roleLabel = (roleKey: ModelDefaultRoleKey): string =>
    t(`settings.aiModels.role.${roleKey}`);

  const controlsDisabled = !permission.canManage || loading || saving;

  return (
    <div data-settings-tab="ai-models" data-update-pending={pending} className="grid gap-3">
      <div className="space-y-1">
        <h3 className="text-xs font-semibold text-primary">{t("settings.aiModels.title")}</h3>
        <p className="text-xs leading-relaxed text-secondary">
          {t("settings.aiModels.intro")}
        </p>
      </div>

      {!permission.canManage ? (
        <p
          role="status"
          data-slot="model-defaults-permission"
          className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-xs text-warning"
        >
          {t(permissionMessageKey(permission.reason))}
        </p>
      ) : null}

      {loadError && !view ? (
        <div
          role="alert"
          data-slot="model-defaults-load-error"
          className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          <span>{t("settings.aiModels.loadError")}</span>
          <Button
            variant="secondary"
            size="xs"
            onClick={() => void loadDefaults("manual")}
            disabled={loading}
          >
            <RefreshCw className="size-3" aria-hidden="true" />
            {t("settings.aiModels.retry")}
          </Button>
        </div>
      ) : null}

      {loading && !view ? (
        <p role="status" className="text-xs text-muted">
          {t("settings.aiModels.loading")}
        </p>
      ) : null}

      {notice ? (
        <p
          role="status"
          data-slot="model-defaults-notice"
          data-notice={notice}
          className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
        >
          {t(notice)}
        </p>
      ) : null}

      {saveError ? (
        <div
          role="alert"
          data-slot="model-defaults-error"
          data-error-code={saveError.code}
          className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          <span>{errorMessage(saveError.code, "save")}</span>
          {saveError.code === "revision_conflict" ? (
            <Button
              variant="secondary"
              size="xs"
              onClick={handleLoadLatest}
              disabled={loading || saving}
            >
              {t("settings.aiModels.loadLatest")}
            </Button>
          ) : null}
        </div>
      ) : null}

      {view && drafts ? (
        <>
          <p
            className="text-xs text-muted"
            data-slot="model-defaults-revision"
            data-revision={view.revision}
          >
            {t("settings.aiModels.revision", { revision: view.revision })}
          </p>

          <div className="grid gap-2">
            {MODEL_DEFAULT_ROLE_KEYS.map((roleKey) => {
              const draft = drafts[roleKey];
              const roleError = roleErrors[roleKey];
              const options = modelOptionsFor(draft);
              const roleName = roleLabel(roleKey);
              const providerId = `ai-model-${roleKey}-provider`;
              const modelId = `ai-model-${roleKey}-model`;
              const variantId = `ai-model-${roleKey}-variant`;
              return (
                <fieldset
                  key={roleKey}
                  data-slot="model-default-role"
                  data-role={roleKey}
                  className="grid gap-2 rounded-sm border border-subtle bg-panel-raised p-2.5"
                >
                  <legend className="px-1 text-xs font-semibold text-primary">{roleName}</legend>
                  <p className="text-xs leading-relaxed text-muted">
                    {t(`settings.aiModels.roleHint.${roleKey}`)}
                  </p>
                  <div className="grid gap-2 sm:grid-cols-3">
                    <div className="space-y-1">
                      <label className="block text-xs text-secondary" htmlFor={providerId}>
                        {t("settings.aiModels.provider")}
                      </label>
                      <Select
                        id={providerId}
                        aria-label={t("settings.aiModels.providerFor", { role: roleName })}
                        value={draft.providerSelect}
                        disabled={controlsDisabled}
                        onChange={(event) =>
                          handleProviderChange(roleKey, event.target.value)
                        }
                      >
                        {MODEL_PROVIDER_CATALOG.map((entry) => (
                          <option key={entry.id} value={entry.id}>
                            {entry.id}
                          </option>
                        ))}
                        <option value={CUSTOM}>{t("settings.aiModels.customOption")}</option>
                      </Select>
                      {draft.providerSelect === CUSTOM ? (
                        <Input
                          id={`${providerId}-custom`}
                          aria-label={t("settings.aiModels.customProviderFor", {
                            role: roleName,
                          })}
                          placeholder="openai"
                          value={draft.customProvider}
                          disabled={controlsDisabled}
                          onChange={(event) =>
                            setRoleField(roleKey, { customProvider: event.target.value })
                          }
                        />
                      ) : null}
                    </div>

                    <div className="space-y-1">
                      <label className="block text-xs text-secondary" htmlFor={modelId}>
                        {t("settings.aiModels.model")}
                      </label>
                      <Select
                        id={modelId}
                        aria-label={t("settings.aiModels.modelFor", { role: roleName })}
                        value={draft.modelSelect}
                        disabled={controlsDisabled}
                        onChange={(event) => handleModelChange(roleKey, event.target.value)}
                      >
                        {options.map((model) => (
                          <option key={model} value={model}>
                            {model}
                          </option>
                        ))}
                        <option value={CUSTOM}>{t("settings.aiModels.customOption")}</option>
                      </Select>
                      {draft.modelSelect === CUSTOM ? (
                        <Input
                          id={`${modelId}-custom`}
                          aria-label={t("settings.aiModels.customModelFor", { role: roleName })}
                          placeholder="gpt-6.3-astra"
                          value={draft.customModel}
                          disabled={controlsDisabled}
                          onChange={(event) =>
                            setRoleField(roleKey, { customModel: event.target.value })
                          }
                        />
                      ) : null}
                    </div>

                    <div className="space-y-1">
                      <label className="block text-xs text-secondary" htmlFor={variantId}>
                        {t("settings.aiModels.variant")}
                      </label>
                      <Select
                        id={variantId}
                        aria-label={t("settings.aiModels.variantFor", { role: roleName })}
                        value={draft.variantSelect}
                        disabled={controlsDisabled}
                        onChange={(event) => handleVariantChange(roleKey, event.target.value)}
                      >
                        <option value="">{t("settings.aiModels.variantDefault")}</option>
                        {MODEL_VARIANT_SUGGESTIONS.map((variant) => (
                          <option key={variant} value={variant}>
                            {variant}
                          </option>
                        ))}
                        <option value={CUSTOM}>{t("settings.aiModels.customOption")}</option>
                      </Select>
                      {draft.variantSelect === CUSTOM ? (
                        <Input
                          id={`${variantId}-custom`}
                          aria-label={t("settings.aiModels.customVariantFor", {
                            role: roleName,
                          })}
                          placeholder="high"
                          value={draft.customVariant}
                          disabled={controlsDisabled}
                          onChange={(event) =>
                            setRoleField(roleKey, { customVariant: event.target.value })
                          }
                        />
                      ) : null}
                    </div>
                  </div>
                  {roleError ? (
                    <p
                      role="alert"
                      data-slot="model-default-role-error"
                      className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
                    >
                      {t(validationMessageKey(roleError))}
                    </p>
                  ) : null}
                </fieldset>
              );
            })}
          </div>

          <p className="text-xs leading-relaxed text-muted" data-slot="model-defaults-hint">
            {t("settings.aiModels.exceptionsHint")}
          </p>

          <div className="flex flex-wrap items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => void loadDefaults("manual")}
              disabled={loading || saving}
            >
              <RefreshCw className="size-3.5" aria-hidden="true" />
              {loading ? t("settings.aiModels.reloading") : t("settings.aiModels.reload")}
            </Button>
            {permission.canManage ? (
              <Button
                type="button"
                variant="primary"
                size="sm"
                onClick={openConfirm}
                disabled={controlsDisabled}
              >
                <Save className="size-3.5" aria-hidden="true" />
                {saving ? t("settings.aiModels.saving") : t("settings.aiModels.save")}
              </Button>
            ) : null}
          </div>
        </>
      ) : null}

      <ConfirmDialog
        open={confirmOpen}
        onOpenChange={setConfirmOpen}
        title={t("settings.aiModels.confirmTitle")}
        description={t("settings.aiModels.confirmDescription")}
        consequencesTitle={t("settings.aiModels.confirmConsequencesTitle")}
        consequences={[
          t("settings.aiModels.confirmConsequenceInherit"),
          t("settings.aiModels.confirmConsequenceExceptions"),
          t("settings.aiModels.confirmConsequenceScope"),
        ]}
        confirmLabel={t("settings.aiModels.confirmSave")}
        cancelLabel={t("settings.aiModels.cancel")}
        loading={saving}
        onConfirm={() => {
          setConfirmOpen(false);
          void handleSave();
        }}
        onCancel={() => setConfirmOpen(false)}
      />
    </div>
  );
}
