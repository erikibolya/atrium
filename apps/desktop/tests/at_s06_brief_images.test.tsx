import * as React from "react";
import { createHash, webcrypto } from "node:crypto";
import { deflateSync } from "node:zlib";
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { createApiClient } from "../src/lib/api/client";
import { createTauriNativeBridge } from "../src/lib/runtime/tauri";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";
import {
  BriefModule,
  createBriefApi,
  createFetchBriefTransport,
  createProxyBriefTransport,
  type BriefImageView,
} from "../src/modules/brief";
import { parseJourney } from "../src/modules/brief/journeyImport";
import {
  BRIEF_ID,
  PROJECT_ID,
  createFakeBriefApi,
} from "./p8_01_brief_fakes";

const PROJECT = { id: PROJECT_ID, name: "Checkout Revamp" };
const IMAGE_ONE = "0193b7a2-5c1e-7f30-9a44-2b8f1c6da001";
const IMAGE_NEW = "0193b7a2-5c1e-7f30-9a44-2b8f1c6da003";

function concatBytes(...parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const result = new Uint8Array(total);
  let offset = 0;
  for (const part of parts) {
    result.set(part, offset);
    offset += part.length;
  }
  return result;
}

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit += 1) {
      crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type: string, data: Uint8Array): Uint8Array {
  const typeBytes = new TextEncoder().encode(type);
  const length = new Uint8Array(4);
  new DataView(length.buffer).setUint32(0, data.length, false);
  const crc = new Uint8Array(4);
  new DataView(crc.buffer).setUint32(0, crc32(concatBytes(typeBytes, data)), false);
  return concatBytes(length, typeBytes, data, crc);
}

/** Builds a genuinely valid synthetic PNG (correct CRCs, zlib IDAT and IEND) in code. */
function syntheticPng(width: number, height: number, seed = 7): Uint8Array {
  const signature = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = new Uint8Array(13);
  const ihdrView = new DataView(ihdr.buffer);
  ihdrView.setUint32(0, width, false);
  ihdrView.setUint32(4, height, false);
  ihdr.set([8, 2, 0, 0, 0], 8);
  const rowLength = 1 + width * 3;
  const raw = new Uint8Array(rowLength * height);
  for (let y = 0; y < height; y += 1) {
    const rowStart = y * rowLength;
    raw[rowStart] = 0;
    for (let x = 0; x < width; x += 1) {
      const offset = rowStart + 1 + x * 3;
      raw[offset] = (x + seed) & 0xff;
      raw[offset + 1] = (y * 3 + seed) & 0xff;
      raw[offset + 2] = (x ^ y ^ seed) & 0xff;
    }
  }
  const idat = new Uint8Array(deflateSync(raw));
  return concatBytes(
    signature,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", idat),
    pngChunk("IEND", new Uint8Array()),
  );
}

function sha256Hex(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

function readPngDimensions(bytes: Uint8Array): { width: number; height: number } {
  if (bytes.length < 24 || bytes[0] !== 137 || bytes[1] !== 80 || bytes[2] !== 78 || bytes[3] !== 71) {
    throw new Error("not a PNG");
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return { width: view.getUint32(16, false), height: view.getUint32(20, false) };
}

function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const buffer = new ArrayBuffer(bytes.byteLength);
  new Uint8Array(buffer).set(bytes);
  return buffer;
}

function dataUrlBytes(src: string): Uint8Array {
  const comma = src.indexOf(",");
  if (!src.startsWith("data:image/png;base64,") || comma < 0) {
    throw new Error(`unexpected image source: ${src.slice(0, 32)}`);
  }
  return new Uint8Array(Buffer.from(src.slice(comma + 1), "base64"));
}

function makeImage(overrides: Partial<BriefImageView> = {}): BriefImageView {
  const id = overrides.id ?? IMAGE_ONE;
  return {
    id,
    brief_id: BRIEF_ID,
    project_id: PROJECT_ID,
    artifact_id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6db${id.slice(-3)}`,
    sha256: "sha256:" + "a".repeat(64),
    filename: `${id}.png`,
    mime: "image/png",
    size_bytes: 512,
    width: 552,
    height: 368,
    title: `Reference ${id.slice(-1)}`,
    available: true,
    preview_available: true,
    content_url: `/api/v1/projects/${PROJECT_ID}/briefs/${BRIEF_ID}/images/${id}/content`,
    preview_url: `/api/v1/projects/${PROJECT_ID}/briefs/${BRIEF_ID}/images/${id}/preview`,
    regions: [
      {
        id: `region-${id.slice(-1)}`,
        label: "Primary card",
        note: "Initial note",
        active: true,
        html_selector: "main > .card",
        x: 0.1,
        y: 0.2,
        width: 0.3,
        height: 0.4,
        pixel_x: 55,
        pixel_y: 74,
        pixel_width: 166,
        pixel_height: 147,
      },
    ],
    revision: 1,
    created_at: "2026-12-15T10:00:00.000Z",
    updated_at: "2026-12-15T10:00:00.000Z",
    ...overrides,
  };
}

describe("AT-S06 Brief reference images", () => {
  it("uses credentialed fetch for multipart import and rejects active content", async () => {
    const bytes = syntheticPng(5, 6);
    const fetchImpl = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(Response.json({image:makeImage(),deduplicated:false}))
      .mockResolvedValueOnce(new Response(toArrayBuffer(bytes), {headers:{"Content-Type":"image/png"}}))
      .mockResolvedValueOnce(new Response("<svg/>", {headers:{"Content-Type":"image/svg+xml"}}));
    const api = createBriefApi(createFetchBriefTransport({fetchImpl}));
    await api.importBriefImage!(PROJECT_ID,BRIEF_ID,{
      file:new Blob([toArrayBuffer(bytes)],{type:"image/png"}),filename:"original.png",
    });
    expect(fetchImpl.mock.calls[0]?.[1]).toMatchObject({
      method:"POST",credentials:"include",body:expect.any(FormData),
    });
    const load = () => api.loadBriefImageAsset!(PROJECT_ID,BRIEF_ID,IMAGE_ONE,"content");
    expect(dataUrlBytes(await load())).toEqual(bytes);
    await expect(load()).rejects.toMatchObject({code:"invalid_server_response"});
  });
  function exampleJourney() {
    return createFakeBriefApi(parseJourney(JSON.stringify({
      title:"Example", workspace:{
        schema_version:2,mode:"existing_project",overview:{apps:[{key:"public",name:"Public"}]},
        journey_images:["home.png","other.png"],journey_previews:["UklGRg==","UklGRw=="],
        spec_nodes:[
          {id:"flow",title:"Apply",kind:"journey",main:["home","login"]},
          {id:"home",title:"Home",kind:"state",parent_id:"flow",reference:"screen",frame:0},
          {id:"login",title:"Login",kind:"state",parent_id:"flow",reference:"screen",frame:1},
          {id:"screen",title:"Access",kind:"screen",frames:[{image:0,label:"First"},{image:1,label:"Second"}],html_template:"<h1>Access</h1>"},
        ],
        spec_edges:[{id:"a",from:"home",to:"login",kind:"navigation",label:"Sign in",spot:[10,20,30,40]}],
      }
    })));
  }
  it("saves two different journey sources when the second upload reuses the first attachment", async () => {
    const user = userEvent.setup();
    const api = exampleJourney();
    const png = syntheticPng(44,32);
    const source = `data:image/png;base64,${Buffer.from(png).toString("base64")}`;
    const image = makeImage({sha256:`sha256:${sha256Hex(png)}`});
    const upload = vi.fn().mockResolvedValueOnce({image,deduplicated:false})
      .mockResolvedValueOnce({image,deduplicated:true});
    Object.assign(api,{importBriefImage:upload,loadBriefImageAsset:async()=>source});
    vi.stubGlobal("__TAURI_INTERNALS__", {invoke:vi.fn(async () => source)});
    try {
      render(<ThemeProvider defaultTheme="atrium-dark">
        <BriefModule api={api} authStatus="authenticated" connection="online" project={PROJECT}/>
      </ThemeProvider>);
      await user.click(await screen.findByRole("button",{name:/Open brief:/}));
      for (const [index,label] of ["First","Second"].entries()) {
        if (index) await user.click(screen.getByRole("button",{name:"Sign in"}));
        await user.click(await screen.findByRole("button",{name:"Share original"}));
        await user.click(screen.getByRole("button",{name:"Save"}));
        await waitFor(()=>expect(api.state.briefs.get(BRIEF_ID)?.workspace?.journey_original_ids?.[index]).toBe(IMAGE_ONE));
        expect(screen.getByAltText(label)).toHaveAttribute("src",source);
      }
      expect(upload).toHaveBeenCalledTimes(2);
      const saved = api.state.briefs.get(BRIEF_ID)?.workspace;
      expect(saved?.journey_original_ids).toEqual({0:IMAGE_ONE,1:IMAGE_ONE});
      expect(saved?.journey_images).toEqual(["home.png","other.png"]);
      expect(saved?.journey_original_sha256).toEqual({0:image.sha256,1:image.sha256});
    } finally { vi.unstubAllGlobals(); }
  });
  it("shares only the selected local original, reopens on another client, keeps hotspots and falls back", async () => {
    const user = userEvent.setup();
    const source = `data:image/png;base64,${Buffer.from(syntheticPng(320,200)).toString("base64")}`;
    const api = exampleJourney();
    const hash = `sha256:${sha256Hex(dataUrlBytes(source))}`;
    const upload = vi.fn(async () => ({image:makeImage({sha256:hash}),deduplicated:false}));
    const load = vi.fn(async () => source);
    Object.assign(api,{importBriefImage:upload,loadBriefImageAsset:load});
    async function open() {
      const ui = render(<ThemeProvider defaultTheme="atrium-dark">
        <BriefModule api={api} authStatus="authenticated" connection="online" project={PROJECT}/>
      </ThemeProvider>);
      await user.click(await screen.findByRole("button",{name:/Open brief:/}));
      await screen.findByAltText("First");
      return ui;
    }
    vi.stubGlobal("__TAURI_INTERNALS__", {invoke:vi.fn(async () => source)});
    try {
      const first = await open();
      expect(upload).not.toHaveBeenCalled();
      await user.click(await screen.findByRole("button",{name:"Share original"}));
      expect(upload).toHaveBeenCalledTimes(1);
      await user.click(screen.getByRole("button",{name:"Save"}));
      await waitFor(()=>expect(JSON.stringify(api.state.briefs.get(BRIEF_ID)?.workspace)).toContain(IMAGE_ONE));
      expect(JSON.stringify(api.state.briefs.get(BRIEF_ID))).not.toContain(source.slice(25));
      first.unmount();
    } finally { vi.unstubAllGlobals(); }
    load.mockClear();
    const second = await open();
    const img = screen.getByAltText("First");
    await waitFor(()=>expect(img).toHaveAttribute("src",source));
    expect(load.mock.calls).toEqual([[PROJECT_ID,BRIEF_ID,IMAGE_ONE,"content"]]);
    Object.defineProperties(img,{naturalWidth:{value:320},naturalHeight:{value:200}});
    fireEvent.load(img);
    await user.click(screen.getByRole("button",{name:"1:1"}));
    expect(img.parentElement).toHaveStyle({width:"320px",maxWidth:"none"});
    expect(screen.getByRole("button",{name:"Sign in"})).toHaveStyle({left:"10%",width:"30%"});
    await user.click(screen.getByRole("button",{name:"HTML draft"}));
    await user.click(screen.getByRole("button",{name:"Compare"}));
    expect(screen.getAllByAltText("First").every(el=>el.getAttribute("src")===source)).toBe(true);
    second.unmount();
    load.mockRejectedValueOnce(new Error("unavailable"));
    const unavailable = await open();
    await waitFor(()=>expect(load).toHaveBeenCalledTimes(2));
    expect(screen.getByAltText("First")).toHaveAttribute("src","data:image/webp;base64,UklGRg==");
    unavailable.unmount();

    // The local file name alone is not proof of identity. Only matching bytes may
    // replace the preview when a linked original is offline.
    const wrong = `data:image/png;base64,${Buffer.from(syntheticPng(8,8)).toString("base64")}`;
    const cache = vi.fn().mockResolvedValueOnce(source).mockResolvedValue(wrong);
    vi.stubGlobal("crypto",webcrypto);
    vi.stubGlobal("__TAURI_INTERNALS__", {invoke:cache});
    try {
      load.mockRejectedValue(new Error("offline"));
      const cached = await open();
      await waitFor(()=>expect(screen.getByAltText("First")).toHaveAttribute("src",source));
      expect(cache).toHaveBeenCalledWith("brief_original",expect.objectContaining({imageKey:"home.png"}),undefined);
      cached.unmount();
      const attached = await open();
      await waitFor(()=>expect(cache).toHaveBeenCalledTimes(2));
      expect(screen.getByAltText("First")).toHaveAttribute("src","data:image/webp;base64,UklGRg==");
      const file = (url:string) => {
        const html = new File([], "index.html", {type:"text/html"});
        Object.defineProperty(html,"text",{value:async()=>`images["home.png"]="${url}";\nimages["other.png"]="${wrong}";`});
        return html;
      };
      const input = screen.getByLabelText("Attach original index.html locally");
      fireEvent.change(input,{target:{files:[file(wrong)]}});
      await screen.findByRole("alert");
      expect(screen.getByAltText("First")).toHaveAttribute("src","data:image/webp;base64,UklGRg==");
      fireEvent.change(input,{target:{files:[file(source)]}});
      await waitFor(()=>expect(screen.getByAltText("First")).toHaveAttribute("src",source));
      expect(upload).toHaveBeenCalledTimes(1);
      attached.unmount();

      cache.mockClear().mockResolvedValue(source);
      load.mockClear().mockRejectedValueOnce({status:403});
      const forbidden = await open();
      await waitFor(()=>expect(load).toHaveBeenCalledTimes(1));
      expect(cache).not.toHaveBeenCalled();
      expect(screen.getByAltText("First")).toHaveAttribute("src","data:image/webp;base64,UklGRg==");
      forbidden.unmount();
    } finally { vi.unstubAllGlobals(); }

    // Both frames now have shared originals. A late first response cannot replace frame two.
    api.state.briefs.get(BRIEF_ID)!.workspace!.journey_original_ids!["1"] = IMAGE_NEW;
    let resolve!: (value:string) => void;
    const late = new Promise<string>(done => { resolve = done; });
    load.mockClear().mockReturnValueOnce(late).mockRejectedValueOnce(new Error("offline"));
    await open();
    await waitFor(()=>expect(load.mock.calls).toEqual([[PROJECT_ID,BRIEF_ID,IMAGE_ONE,"content"]]));
    await user.click(screen.getByRole("button",{name:"Sign in"}));
    await waitFor(()=>expect(load.mock.calls[1]).toEqual([PROJECT_ID,BRIEF_ID,IMAGE_NEW,"content"]));
    await act(async () => { resolve(source); await late; });
    expect(screen.getByAltText("Second")).toHaveAttribute("src","data:image/webp;base64,UklGRw==");
  });
  it("routes image import/content/preview through the production desktop proxy transport as base64 multipart and binary payloads", async () => {
    const original = syntheticPng(320, 200, 21);
    const preview = syntheticPng(160, 100, 22);
    const requests: ProxyRequest[] = [];
    let mode: "ok" | "missing" = "ok";
    const response = (body: unknown, status = 200, extra: Partial<ApiResponse> = {}): ApiResponse => ({
      status,
      body: typeof body === "string" ? body : JSON.stringify(body),
      content_type: "application/json",
      ...extra,
    });
    const archive = (bytes: Uint8Array) =>
      Buffer.from(bytes).toString("base64");
    const view = makeImage({
      id: IMAGE_NEW,
      title: "Proxy reference",
      filename: "proxy-reference.png",
      width: 320,
      height: 200,
      size_bytes: original.length,
      content_url: `/api/v1/projects/${PROJECT_ID}/briefs/${BRIEF_ID}/images/${IMAGE_NEW}/content`,
      preview_url: `/api/v1/projects/${PROJECT_ID}/briefs/${BRIEF_ID}/images/${IMAGE_NEW}/preview`,
      preview_available: true,
      regions: [],
    });
    const base = `/api/v1/projects/${PROJECT_ID}/briefs/${BRIEF_ID}/images`;
    const apiClient = createApiClient(
      createTauriNativeBridge({
        listen: vi.fn(),
        createChannel: () => ({onmessage:null}),
        invoke: async (command, args) => {
          expect(command).toBe("api_request");
          expect(args?.profileId).toBe("profile-1");
          const request = args?.request as ProxyRequest;
          requests.push(request);
          if (request.method === "POST" && request.path === base) {
            expect(request.body).toBeUndefined();
            expect(request.multipart?.fields).toEqual(
              expect.arrayContaining([
                { name: "title", value: "Proxy reference" },
                expect.objectContaining({ name: "regions" }),
              ]),
            );
            const file = request.multipart?.files.find((part) => part.name === "file");
            const previewPart = request.multipart?.files.find((part) => part.name === "preview");
            expect(file?.filename).toBe("proxy-reference.png");
            expect(file?.content_type).toBe("image/png");
            expect(sha256Hex(new Uint8Array(Buffer.from(file!.data_base64, "base64")))).toBe(
              sha256Hex(original),
            );
            expect(previewPart?.filename).toBe("proxy-reference-preview.png");
            expect(sha256Hex(new Uint8Array(Buffer.from(previewPart!.data_base64, "base64")))).toBe(
              sha256Hex(preview),
            );
            return response({ image: view, deduplicated: false }, 201, { etag: 'W/"1"' });
          }
          if (request.path === `${base}/${IMAGE_NEW}/content`) {
            expect(request.response_binary).toBe(true);
            if (mode === "missing") {
              throw {
                code: "not_found",
                message: "Image content is unavailable.",
                status: 404,
                retryable: false,
                request_id: "req-proxy-404",
              };
            }
            return {
              status: 200,
              body: "",
              body_base64: archive(original),
              content_type: "image/png",
              etag: `"sha256:${sha256Hex(original)}"`,
            };
          }
          if (request.path === `${base}/${IMAGE_NEW}/preview`) {
            expect(request.response_binary).toBe(true);
            return {
              status: 200,
              body: "",
              body_base64: archive(preview),
              content_type: "image/png",
            };
          }
          return response({ error: { code: "not_found", message: "Not found." } }, 404);
        },
      }),
      () => "profile-1",
    );
    const api = createBriefApi(createProxyBriefTransport(apiClient));
    const imported = await api.importBriefImage!(PROJECT_ID, BRIEF_ID, {
      file: new File([toArrayBuffer(original)], "proxy-reference.png", { type: "image/png" }),
      filename: "proxy-reference.png",
      title: "Proxy reference",
      regions: [{ label: "Card", note: "Region", active: true, x: 0.1, y: 0.1, width: 0.3, height: 0.2 }],
      preview: {
        file: new File([toArrayBuffer(preview)], "proxy-reference-preview.png", {
          type: "image/png",
        }),
        filename: "proxy-reference-preview.png",
      },
    });
    expect(imported.deduplicated).toBe(false);
    expect(requests).toHaveLength(1);
    expect(requests[0]).not.toHaveProperty("body");

    const contentUrl = await api.loadBriefImageAsset!(PROJECT_ID, BRIEF_ID, IMAGE_NEW, "content");
    expect(contentUrl).toMatch(/^data:image\/png;base64,/);
    expect(sha256Hex(dataUrlBytes(contentUrl))).toBe(sha256Hex(original));
    const previewUrl = await api.loadBriefImageAsset!(PROJECT_ID, BRIEF_ID, IMAGE_NEW, "preview");
    expect(sha256Hex(dataUrlBytes(previewUrl))).toBe(sha256Hex(preview));

    mode = "missing";
    await expect(
      api.loadBriefImageAsset!(PROJECT_ID, BRIEF_ID, IMAGE_NEW, "content"),
    ).rejects.toMatchObject({
      name: "BriefApiError",
      status: 404,
      code: "not_found",
    });
    expect(await api.loadBriefImageAsset!(PROJECT_ID, BRIEF_ID, IMAGE_NEW, "preview")).toContain(
      "data:image/png;base64,",
    );
  });
});
