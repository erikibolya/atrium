import * as React from "react";
import { createHash, webcrypto } from "node:crypto";
import { crc32, deflateSync } from "node:zlib";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BriefApiError } from "../src/modules/brief/api";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ThemeProvider } from "@atrium/ui";
import { BriefModule, createBriefApi, createProxyBriefTransport } from "../src/modules/brief";
import { BRIEF_ID, CAPTURE_ID, PROJECT_ID, createFakeBriefApi } from "./p8_01_brief_fakes";

const artifact = `${CAPTURE_ID.slice(0, -1)}a`;
const round = `${CAPTURE_ID.slice(0, -1)}b`;
const width = 160;
const height = 90;

function chunk(name: string, data: Buffer = Buffer.alloc(0)) {
  const body = Buffer.concat([Buffer.from(name), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), out.length - 4);
  return out;
}

// RGB gradient with stored DEFLATE blocks so pixel changes preserve encoded length.
function raster(mode?: "substitute" | "literal" | "animated") {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width);
  header.writeUInt32BE(height, 4);
  header.set([8, 2], 8);
  const stride = 1 + width * 3;
  const rows = Buffer.alloc(height * stride);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      rows.set([x, y, mode === "substitute" ? 255 : 0], y * stride + 1 + x * 3);
    }
  }
  if (mode === "literal") rows.write("acTL", 1);
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"), chunk("IHDR", header),
    ...(mode === "animated" ? [chunk("acTL", Buffer.from("0000000100000000", "hex"))] : []),
    chunk("IDAT", deflateSync(rows, { level: 0 })), chunk("IEND"),
  ]);
}

const image = raster();
const png = image.toString("base64");
const hash = (bytes: Buffer) => `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
const media = { artifact_id: artifact, sha256: hash(image), size_bytes: image.length, mime: "image/png" };
const preview = `/api/v1/artifacts/${artifact}/preview`;
const binary = { status: 200, preview_state: "available", content_type: media.mime, body_base64: png, body: "" };

function setup(kind?: "round" | "capture") {
  vi.stubGlobal("crypto", webcrypto);
  const api = createFakeBriefApi(kind === "round" ? { status: "approved" } : {});
  if (kind) api.state.links.set(BRIEF_ID, [{
    id: "visual", brief_id: BRIEF_ID, revision: 1, kind, broken: false, created_at: "2026-12-15T10:01:00Z",
    target_id: kind === "round" ? round : CAPTURE_ID, target_revision: kind === "round" ? 3 : undefined,
    target_title: "Summary", target_excerpt: "Plain <script> text",
  }]);
  const capture = { id: CAPTURE_ID, project_id: PROJECT_ID, media: { ...media, width, height }, status: "submitted" };
  const roundView = { id: round, project_id: PROJECT_ID, status: "submitted", capture_id: CAPTURE_ID,
    round_number: 3, artifacts: [{ artifact_id: artifact, sha256: media.sha256, kind: "screenshot" }] };
  const descriptor = { ...media, project_id: PROJECT_ID, state: "available", preview_url: "https://invalid/secret" };
  const rawBinary = vi.fn(async (_method: string, _path: string) => binary);
  const raw = vi.fn(async (method: string, path: string, _body?: unknown) => {
    expect(method).toBe("GET");
    const body = path.endsWith("/links") ? await api.listLinks(PROJECT_ID, BRIEF_ID)
      : path === `/api/v1/captures/${CAPTURE_ID}` ? capture
      : path === `/api/v1/rounds/${round}` ? roundView
      : path === `${preview}/descriptor` ? descriptor : null;
    return { status: body ? 200 : 404, body: JSON.stringify(body) };
  });
  api.getLinkPreview = createBriefApi(createProxyBriefTransport({ raw, rawBinary })).getLinkPreview;
  const create = vi.fn(() => "blob:local");
  const revoke = vi.fn();
  vi.stubGlobal("URL", Object.assign(class extends URL {}, { createObjectURL: create, revokeObjectURL: revoke }));
  const view = (accountId = "one", locale: "cs" | "en" = "en", initialRevision?: number,
    authStatus: "authenticated" | "offline" = "authenticated") => (
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefModule api={api} authStatus={authStatus} accountId={accountId} locale={locale}
        project={{ id: PROJECT_ID, name: "Checkout" }} initialBriefId={BRIEF_ID} initialRevision={initialRevision} />
    </ThemeProvider>
  );
  return { api, capture, roundView, descriptor, raw, rawBinary, create, revoke, view };
}

afterEach(() => vi.unstubAllGlobals());

describe("Brief visual links", () => {
  it.each(["revision", "access"])("releases the displayed image when review detects changed %s", async reason => {
    const { api, view, revoke } = setup("capture");
    const user = userEvent.setup();
    const brief = api.state.briefs.get(BRIEF_ID)!;
    brief.status = "in_review";
    render(view("one", "cs"));
    const toggle = await screen.findByLabelText("Zobrazit náhled: Summary");
    toggle.focus();
    await user.keyboard("{Enter}");
    const image = await screen.findByAltText("Náhled: Summary");
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    screen.getByRole("button", { name: "Schválit zadání" }).focus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Zrušit" })).toHaveFocus();
    if (reason === "revision") brief.revision++;
    else vi.spyOn(api, "getBrief").mockRejectedValueOnce(new BriefApiError(403, {
      code: "forbidden", message: "Rejected",
    }));
    await user.tab();
    await user.keyboard("{Enter}");
    await screen.findByText(/Zadání nebo vaše oprávnění se změnily/);
    expect(revoke).toHaveBeenCalledExactlyOnceWith("blob:local");
    expect(image).not.toBeInTheDocument();
    expect(screen.queryByText("Plain <script> text")).toBeNull();
    expect(api.state.reviews.get(BRIEF_ID)).toEqual([]);
  });

  it("keeps only the selected round after a late capture and releases it on offline auth", async () => {
    const { api, view, rawBinary, create, revoke } = setup("capture");
    const links = api.state.links.get(BRIEF_ID)!;
    links.push({ ...links[0]!, id: "second", kind: "round", target_id: round,
      target_title: "Revision", target_revision: 3 });
    let finish!: (value: typeof binary) => void;
    rawBinary.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
    const { rerender } = render(view());
    fireEvent.click(await screen.findByLabelText("Show preview: Summary"));
    await waitFor(() => expect(rawBinary).toHaveBeenCalledOnce());
    fireEvent.click(screen.getByLabelText("Show preview: Revision"));
    await screen.findByAltText("Preview: Revision");
    await act(async () => finish(binary));
    expect(create).toHaveBeenCalledOnce();
    expect(screen.queryByAltText("Preview: Summary")).toBeNull();
    expect(screen.getByAltText("Preview: Revision")).toBeVisible();
    rerender(view("one", "en", undefined, "offline"));
    expect(screen.queryByAltText("Preview: Revision")).toBeNull();
    expect(revoke).toHaveBeenCalledWith("blob:local");
    expect(links).toHaveLength(2);
  });

  it.each(["substitute", "literal", "animated"] as const)("checks PNG structure and actual SHA-256: %s", async mode => {
    const { capture, descriptor, rawBinary, view, create } = setup("capture");
    const bytes = raster(mode);
    if (mode === "substitute") {
      expect(bytes.length).toBe(image.length);
      expect(hash(bytes)).not.toBe(media.sha256);
    } else {
      expect(bytes.includes("acTL")).toBe(true);
      descriptor.sha256 = capture.media.sha256 = hash(bytes);
      descriptor.size_bytes = capture.media.size_bytes = bytes.length;
    }
    rawBinary.mockResolvedValue({ ...binary, body_base64: bytes.toString("base64") });
    render(view());
    fireEvent.click(await screen.findByText("Show preview"));
    if (mode === "literal") await screen.findByAltText("Preview: Summary");
    else {
      await screen.findByText("Preview unavailable");
      expect(create).not.toHaveBeenCalled();
    }
    expect(rawBinary).toHaveBeenCalledOnce();
  });

  it("removes a previous URL immediately and times out a replacement transport", async () => {
    const { api, view, revoke } = setup("capture");
    const { rerender } = render(view());
    fireEvent.click(await screen.findByText("Show preview"));
    await screen.findByAltText("Preview: Summary");
    vi.useFakeTimers();
    try {
      let signal!: AbortSignal;
      api.getLinkPreview = (_project, _link, nextSignal) => {
        signal = nextSignal;
        return new Promise(() => {});
      };
      rerender(view());
      expect(revoke).toHaveBeenCalledWith("blob:local");
      expect(screen.queryByAltText("Preview: Summary")).toBeNull();
      expect(screen.getByText("Loading preview…")).toBeInTheDocument();
      await act(async () => { await vi.advanceTimersByTimeAsync(15_000); });
      expect(signal.aborted).toBe(true);
      expect(screen.getByText("Preview unavailable")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("previews only a persisted, visible capture via the authorized proxy and releases it on removal", async () => {
    const { api, view, rawBinary, revoke } = setup();
    render(view());
    fireEvent.change(await screen.findByLabelText("Link target kind"), { target: { value: "capture" } });
    fireEvent.change(screen.getByLabelText("Target id"), { target: { value: CAPTURE_ID } });
    fireEvent.click(screen.getByText("Add link"));
    await screen.findByText("Checkout capture");
    expect(api.state.links.get(BRIEF_ID)?.at(-1)).toMatchObject({ target_id: CAPTURE_ID, revision: 1, broken: false });
    expect(rawBinary).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Show preview"));
    const image = await screen.findByAltText("Preview: Checkout capture");
    expect(image).toHaveAttribute("src", "blob:local");
    expect(image).toHaveClass("object-contain", "w-full");
    expect(rawBinary).toHaveBeenCalledWith("GET", preview);
    expect(document.body.innerHTML).not.toContain("https://invalid");
    fireEvent.click(screen.getByLabelText("Remove link: Checkout capture"));
    await waitFor(() => expect(revoke).toHaveBeenCalledWith("blob:local"));
    expect(api.state.links.get(BRIEF_ID)?.some(link => link.target_id === CAPTURE_ID && !link.broken)).toBe(false);
    expect(image).not.toBeInTheDocument();
  });

  it("uses the immutable round on a read-only approved brief and handles image decode errors in Czech", async () => {
    const { api, view, raw, revoke } = setup("round");
    render(view("one", "cs"));
    const show = await screen.findByText("Zobrazit náhled");
    expect(show).toHaveClass("max-w-full", "whitespace-normal", "h-auto");
    fireEvent.click(show);
    const image = await screen.findByAltText("Náhled: Summary");
    expect(raw).toHaveBeenCalledWith("GET", `/api/v1/rounds/${round}`, undefined);
    expect(raw.mock.calls.some(([, path]) => path.includes("/captures/"))).toBe(false);
    expect(screen.queryByLabelText("Id cíle")).toBeNull();
    fireEvent.error(image);
    expect(await screen.findByText("Náhled není dostupný")).toBeInTheDocument();
    expect(revoke).toHaveBeenCalledWith("blob:local");
    expect(api.state.briefs.get(BRIEF_ID)?.status).toBe("approved");
    expect(api.state.links.get(BRIEF_ID)?.[0]?.target_revision).toBe(3);
  });

  it("uses the round's own ready PNG thumbnail when the screenshot follows other artifacts", async () => {
    const { roundView, rawBinary, view } = setup("round");
    const source = `${CAPTURE_ID.slice(0, -1)}c`;
    roundView.artifacts = [
      { kind: "trace", artifact_id: BRIEF_ID, sha256: hash(Buffer.from("trace")) },
      { kind: "screenshot", artifact_id: source, sha256: hash(Buffer.from("source")) },
    ];
    Object.assign(roundView, { derivation: { status: "ready", artifacts: [{
      ...media, width, height, status: "ready", kind: "thumbnail", source_artifact_id: source,
    }] } });
    render(view());
    fireEvent.click(await screen.findByText("Show preview"));
    await screen.findByAltText("Preview: Summary");
    expect(rawBinary).toHaveBeenCalledWith("GET", preview);
  });

  it("does not substitute the current image for an unavailable deep-linked revision", async () => {
    const { view, raw, api } = setup("capture");
    api.state.briefs.get(BRIEF_ID)!.status = "in_review";
    render(view("one", "en", 2));
    await screen.findByText("Plain <script> text");
    expect(screen.queryByText("Show preview")).toBeNull();
    expect(screen.getByRole("button", { name: "Approve brief" })).toBeDisabled();
    expect(screen.getByText("Brief changed from revision 2 to revision 1.")).toBeVisible();
    expect(raw).not.toHaveBeenCalled();
  });

  it("drops the open preview when access disappears on focus", async () => {
    const { view, api, revoke } = setup("capture");
    render(view());
    fireEvent.click(await screen.findByText("Show preview"));
    await screen.findByAltText("Preview: Summary");
    api.listLinks = async () => { throw new Error("forbidden"); };
    fireEvent.focus(window);
    await waitFor(() => expect(revoke).toHaveBeenCalledWith("blob:local"));
    await waitFor(() => expect(screen.queryByText("Plain <script> text")).toBeNull());
    expect(screen.queryByAltText("Preview: Summary")).toBeNull();
  });

  it("uses a ready thumbnail only for the linked source and cancels before further reads", async () => {
    const { view, capture, raw, rawBinary, create, api } = setup("capture");
    const source = `${CAPTURE_ID.slice(0, -1)}c`;
    capture.media.artifact_id = source;
    const thumbnail = { ...media, kind: "thumbnail", status: "ready", source_artifact_id: source };
    Object.assign(capture, { derivation: { status: "ready", artifacts: [
      { ...thumbnail, source_artifact_id: round, artifact_id: BRIEF_ID }, thumbnail,
    ] } });
    const { unmount } = render(view());
    let finish!: () => void;
    raw.mockImplementationOnce(() => new Promise(resolve => {
      finish = () => resolve({ status: 200, body: JSON.stringify({ items: api.state.links.get(BRIEF_ID) }) });
    }));
    fireEvent.click(await screen.findByText("Show preview"));
    fireEvent.click(await screen.findByText("Hide preview"));
    await act(async () => finish());
    expect(raw).toHaveBeenCalledOnce();
    expect(create).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Show preview"));
    await screen.findByAltText("Preview: Summary");
    expect(rawBinary).toHaveBeenCalledWith("GET", preview);
    unmount();
  });

  it.each(["wrong project", "wrong descriptor", "oversize", "wrong hash", "revoked", "SVG", "bad dimensions", "missing"] as const)(
    "keeps only safe link metadata for %s", async reason => {
      const { view, capture, descriptor, rawBinary, create } = setup("capture");
      switch (reason) {
        case "wrong project": capture.project_id = BRIEF_ID; break;
        case "wrong descriptor": descriptor.project_id = BRIEF_ID; break;
        case "oversize": descriptor.size_bytes = capture.media.size_bytes = 6 * 1024 * 1024; break;
        case "wrong hash": descriptor.sha256 = `sha256:${"b".repeat(64)}`; break;
        case "revoked": rawBinary.mockRejectedValue(new Error("secret-token")); break;
        case "SVG": rawBinary.mockResolvedValue({ ...binary, body_base64: btoa("<svg/>".padEnd(media.size_bytes)) }); break;
        case "bad dimensions": {
          const bytes = atob(png);
          rawBinary.mockResolvedValue({ ...binary, body_base64: btoa(bytes.slice(0, 16) + "\xff" + bytes.slice(17)) });
          break;
        }
        case "missing": rawBinary.mockResolvedValue({ ...binary, preview_state: "missing" }); break;
      }
      render(view());
      fireEvent.click(await screen.findByText("Show preview"));
      await screen.findByText("Preview unavailable");
      if (["wrong project", "wrong descriptor", "oversize", "wrong hash"].includes(reason)) {
        expect(rawBinary).not.toHaveBeenCalled();
      }
      expect(create).not.toHaveBeenCalled();
      expect(screen.getByText("Plain <script> text")).toBeInTheDocument();
      expect(document.body.innerHTML).not.toContain("secret-token");
    },
  );

  it.each(["broken", "deleted", "revision", "target", "session"] as const)(
    "discards a late binary response after a change: %s", async reason => {
      const { api, view, rawBinary, create, raw } = setup("capture");
      let finish!: (value: typeof binary) => void;
      rawBinary.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
      const { rerender } = render(view());
      fireEvent.click(await screen.findByText("Show preview"));
      await waitFor(() => expect(rawBinary).toHaveBeenCalledOnce());
      const link = api.state.links.get(BRIEF_ID)![0]!;
      switch (reason) {
        case "broken": link.broken = true; break;
        case "deleted": api.state.links.set(BRIEF_ID, []); break;
        case "revision": link.revision++; break;
        case "target": link.target_id = round; break;
        case "session": rerender(view("two")); break;
      }
      await act(async () => finish(binary));
      if (reason !== "session") {
        await waitFor(() => expect(raw.mock.calls.filter(([, path]) => path.endsWith("/links"))).toHaveLength(2));
        await waitFor(() => expect(screen.queryByText("Loading preview…")).toBeNull());
      }
      expect(create).not.toHaveBeenCalled();
      expect(screen.queryByAltText(/Preview:/)).toBeNull();
      if (reason === "session") expect(raw.mock.calls.filter(([, path]) => path.endsWith("/links"))).toHaveLength(1);
      if (reason === "broken" || reason === "deleted" || reason === "revision") {
        expect(screen.queryByText("Plain <script> text")).toBeNull();
      }
    },
  );
});
