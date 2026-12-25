import * as React from "react";

type EdgeDraft = { from: string; to: string; label: string };

// Keep unsubmitted inputs with the editor session across workspace tabs and classic view.
// Only an added edge belongs in the document (and therefore in document recovery).
export function useEnvironmentDrafts() {
  const [prompt, setPrompt] = React.useState("");
  const [repoUrl, setRepoUrl] = React.useState("");
  const [edges, setEdges] = React.useState(() => new Map<string, EdgeDraft>());
  const pending = Boolean(prompt || repoUrl) || [...edges.values()].some(edge => edge.label);
  return { prompt, setPrompt, repoUrl, setRepoUrl, edges, setEdges, pending };
}

export const EnvironmentDrafts = React.createContext<ReturnType<typeof useEnvironmentDrafts> | null>(null);

export function useSectionDrafts() {
  const local = useEnvironmentDrafts();
  return React.useContext(EnvironmentDrafts) ?? local;
}
