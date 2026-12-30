import { createRoot } from "react-dom/client";
import { ThemeProvider } from "@atrium/ui";
import { BriefModule, createBriefApi, createFetchBriefTransport } from "../../src/modules/brief";
import "../../src/styles.css";

async function openBrief() {
  const session = await fetch("/api/v1/auth/session");
  if (!session.ok) throw new Error("Missing test session");
  const { account, csrf_token } = await session.json();
  if (!csrf_token) throw new Error("Missing CSRF token");
  // The shared fixture scopes HttpOnly cookies to /api. Supply the session
  // token to the production fetch transport without exposing the session cookie.
  const api = createBriefApi(createFetchBriefTransport({
    fetchImpl(input, init) {
      const headers = new Headers(init?.headers);
      if (init?.method !== "GET") headers.set("X-CSRF-Token", csrf_token);
      return fetch(input, { ...init, headers, mode: "same-origin" });
    },
  }));
  const id = new URLSearchParams(location.search).get("project")!;
  createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus="authenticated" connection="online" accountId={account.id}
        project={{ id, name: "Checkout" }} showContents canReviewBrief locale="en" className="h-screen" />
    </ThemeProvider>,
  );
}

void openBrief();
