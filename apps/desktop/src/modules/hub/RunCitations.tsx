import { useHubI18n } from "./i18n";
import type { RunPromptEvidenceView } from "./types";

/** Citation markers are scoped to a prompt; both roles may cite the same document. */
export function RunCitations({ prompt }: { prompt: RunPromptEvidenceView }) {
  const { t } = useHubI18n();
  if (!prompt.agent_citations.length && !prompt.reviewer_citations.length) return null;
  const groups = [
    ["runs.agentPrompt", prompt.agent_citations],
    ["runs.reviewerPrompt", prompt.reviewer_citations],
  ] as const;
  return (
    <div data-run-citations="true">
      <h5 className="text-xs uppercase tracking-wide text-muted">
        {t("runs.knowledgeCitations")}
      </h5>
      <ul className="list-disc pl-4 text-xs text-primary">
        {groups.flatMap(([role, citations]) => citations.map((citation) => (
          <li key={`${role}-${citation.marker}-${citation.document_id}`}>
            <span className="text-secondary">{t(role)}: </span>
            <span className="font-mono">{citation.marker}</span> {citation.title}
          </li>
        )))}
      </ul>
    </div>
  );
}
