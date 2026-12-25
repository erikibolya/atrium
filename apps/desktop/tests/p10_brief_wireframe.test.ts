import { describe, expect, it } from "vitest";
import { buildPrototypeSrcDoc } from "../src/modules/brief/workspace";
import {
  renderWireframeHtml,
  WIREFRAME_HTML_MAX_BYTES,
  type WireframeScreenSpec,
} from "../src/modules/brief/wireframe";

function screen(overrides: Partial<WireframeScreenSpec> = {}): WireframeScreenSpec {
  return {
    id: "screen-admin-tikety-vypis",
    app_key: "admin",
    route: "/admin/tikety-r16/tikety-vypis-tiketu",
    title: "Tikety – Výpis tiketů",
    summary: "Výpis tiketů je výchozí obrazovka správy tiketů.",
    layout: "list",
    sections: [
      { id: "sec-1", kind: "text", title: "Stavy tiketů", text: "Nahoře jsou přepínače stavů a tlačítko Filtry." },
      { id: "sec-2", kind: "list", title: "Tikety", items: ["T-000001 – Nevyřízené", "T-000006 – Přiřazené"] },
      { id: "sec-3", kind: "cards", title: "Akce", items: ["Převzít", "Vyřešit", "Předat"] },
    ],
    actions: ["Filtry", "Hledat"],
    states: ["Nevyřízené", "Přiřazené"],
    source_refs: [{ kind: "bookstack", label: "BookStack: Tikety – Výpis tiketů", url: "https://bookstack.example/page" }],
    ...overrides,
  };
}

describe("Brief v2 static wireframe generator", () => {
  it("renders a faithful admin shell with BookStack labels, actions and source footer", () => {
    const html = renderWireframeHtml(screen());
    expect(html).toContain("<!doctype html>");
    expect(html).toContain("ActiJobs Admin");
    expect(html).toContain("Dashboard");
    expect(html).toContain("Tikety");
    expect(html).toContain("Inzerenti");
    expect(html).toContain("Účetnictví");
    expect(html).toContain("Nastavení");
    expect(html).toContain('class="active">Tikety</button>');
    expect(html).toContain("Tikety – Výpis tiketů");
    expect(html).toContain("T-000001");
    expect(html).toContain("Filtry");
    expect(html).toContain("data-action=");
    expect(html).toContain("Statický HTML náčrt");
    expect(html).toContain("BookStack: Tikety – Výpis tiketů");
    expect(html).toContain("Tikety");
  });

  it("renders public home hero, public detail and business shell according to app and layout", () => {
    const home = renderWireframeHtml(
      screen({
        app_key: "public",
        layout: "public_home",
        title: "Home",
        sections: [
          { id: "sec-1", kind: "hero", title: "Vyberte si z aktuálních nabídek práce", text: "Hero popis", actions: ["Hledat práci", "Všechny nabídky"] },
          { id: "sec-2", kind: "cards", title: "Doporučené nabídky", items: ["Sekretářka – Praha", "Řidič kamionů – Brno"] },
        ],
        actions: ["Hledat práci", "Všechny nabídky"],
      }),
      { appName: "ActiJobs Public" },
    );
    expect(home).toContain("Hledat práci");
    expect(home).toContain("Všechny nabídky");
    expect(home).toContain("Pro firmy");
    expect(home).not.toContain('<div class="w-admin-wrap">');

    const business = renderWireframeHtml(
      screen({
        app_key: "business",
        layout: "dashboard",
        title: "Aktivní členství – pohled administrátora",
        sections: [{ id: "sec-1", kind: "stats", items: ["Aktivní nabídky | 8", "Koncepty | 4"] }],
        actions: ["Nová nabídka"],
      }),
      { appName: "ActiJobs Business" },
    );
    expect(business).toContain("ActiJobs");
    expect(business).toContain("Business");
    expect(business).toContain("Členství CLASSIC");
    expect(business).toContain("Aktivní nabídky");
    expect(business).toContain("Nová nabídka");

    const search = renderWireframeHtml(
      screen({
        app_key: "public",
        layout: "search_modal",
        title: "Hledání",
        sections: [{ id: "sec-1", kind: "form", title: "Jakou hledám práci", fields: ["Profese", "Lokalita"] }],
        actions: ["Zobrazit nabídky"],
      }),
    );
    expect(search).toContain("close");
    expect(search).toContain("Jakou hledám práci");
    expect(search).toContain("Profese");
  });

  it("escapes untrusted content and highlights a linked action or section", () => {
    const html = renderWireframeHtml(
      screen({
        title: "<script>alert('x')</script>",
        sections: [
          { id: "sec-1", kind: "text", title: "Bezpečnost", text: "<img src=x onerror=alert(1)>" },
          { id: "sec-2", kind: "list", title: "Položky", items: ["<b>Item</b>"] },
        ],
        actions: ["Filtry", "Smazat"],
      }),
      { highlightElementId: "act-1", highlightLabel: "Smazat" },
    );
    expect(html).not.toContain("<script>alert('x')</script>");
    expect(html).not.toContain("<img src=x");
    expect(html).toContain("&lt;script&gt;");
    expect(html).toContain("&lt;img src=x onerror=alert(1)&gt;");
    expect(html).toContain("wireframe-highlight");
    expect(html).toContain('data-atrium-highlight="true"');
    expect(html).toContain("Smazat");
    expect(html).toContain("Zdůrazněný krok");
  });

  it("is deterministic and compacts oversized screens below the 45 KiB preview cap", () => {
    const first = renderWireframeHtml(screen());
    const second = renderWireframeHtml(screen());
    expect(first).toBe(second);

    const huge = screen({
      sections: Array.from({ length: 40 }, (_, sectionIndex) => ({
        id: `sec-${sectionIndex}`,
        kind: "list",
        title: `Sekce ${sectionIndex} ${"Dlouhý nadpis ".repeat(10)}`,
        text: "Popis ".repeat(80),
        items: Array.from({ length: 30 }, (_, itemIndex) => `Položka ${itemIndex} ${"text ".repeat(30)}`),
      })),
    });
    const html = renderWireframeHtml(huge);
    expect(new TextEncoder().encode(html).length).toBeLessThanOrEqual(WIREFRAME_HTML_MAX_BYTES);
    expect(html).toContain("Statický HTML náčrt");
  });

  it("renders structured BookStack tables with escaped headers/cells and bounded rows", () => {
    const withTable = screen({
      sections: [
        {
          id: "sec-states",
          kind: "table",
          title: "Tabulka stavů",
          table: {
            headers: ["Stav", "Akce <script>alert(1)</script>"],
            rows: [
              ["Aktivní", "ano (Deaktivovat)"],
              ["Neaktivní", "ne"],
              ...Array.from({ length: 20 }, (_, index) => [`Stav ${index}`, "ano"]),
            ],
          },
        },
      ],
    });
    const html = renderWireframeHtml(withTable);
    expect(html).toContain('data-brief-table="true"');
    expect(html).toContain("<table class=\"w-datatable\"");
    expect(html).toContain('data-filter="true"');
    expect(html).toContain("Filtrovat položky náčrtu…");
    expect(html).toContain('<tr data-filter-item="true"');
    expect(html).toContain("<th>Stav</th>");
    expect(html).toContain("Akce &lt;script&gt;alert(1)&lt;/script&gt;");
    expect(html).not.toContain("<script>alert(1)</script>");
    expect(html).toContain("<td>Aktivní</td>");
    expect(html).toContain("Zobrazeno prvních 12 z 22 řádků tabulky.");
    expect((html.match(/<tr[ >]/g) ?? []).length).toBe(13);
    expect(new TextEncoder().encode(html).length).toBeLessThanOrEqual(WIREFRAME_HTML_MAX_BYTES);

    const malformedTable = screen({
      sections: [
        {
          id: "sec-bad",
          kind: "table",
          table: { headers: "bad", rows: { broken: true } } as unknown as {
            headers?: string[];
            rows?: string[][];
          },
        },
      ],
    });
    expect(() => renderWireframeHtml(malformedTable)).not.toThrow();
  });

  it("highlights a specific list item or table row anchor instead of the whole section", () => {
    const withSections = screen({
      sections: [
        {
          id: "sec-rules",
          kind: "list",
          title: "Pravidla",
          items: ["První pravidlo", "Druhé pravidlo", "Třetí pravidlo"],
          table: {
            headers: ["Stav", "Akce"],
            rows: [
              ["Nová", "Náhled"],
              ["Blokovaná", "Odblokovat"],
            ],
          },
        },
        {
          id: "sec-cards",
          kind: "cards",
          title: "Karty",
          items: ["Karta A", "Karta B"],
        },
      ],
    });
    const rowHtml = renderWireframeHtml(withSections, {
      highlightElementId: "sec-rules-row-1",
    });
    expect(rowHtml).toContain('data-atrium-el="sec-rules-row-1"');
    expect(rowHtml).toMatch(/<tr data-filter-item="true" data-atrium-el="sec-rules-row-1" class="wireframe-highlight" data-atrium-highlight="true">/);
    expect(rowHtml.match(/data-atrium-highlight="true"/g) ?? []).toHaveLength(1);
    expect(rowHtml).toContain("<td>Blokovaná</td>");

    const itemHtml = renderWireframeHtml(withSections, {
      highlightElementId: "sec-cards-item-1",
    });
    expect(itemHtml).toMatch(/class="w-card w-clickable wireframe-highlight" data-action="Karta B" data-atrium-el="sec-cards-item-1" data-atrium-highlight="true"/);
    expect(itemHtml.match(/data-atrium-highlight="true"/g) ?? []).toHaveLength(1);
  });

  it("survives malformed screens without throwing and clamps every field", () => {
    const malformed = {
      id: 42,
      title: null,
      route: { path: "/bad" },
      layout: "detail",
      sections: { not: "an array" },
      actions: "not-an-array",
      states: { bad: true },
      source_refs: [null, { kind: "doc", label: 123 }, { kind: "doc", label: "Valid" }],
      image_refs: [null, 42, "https://example.com/a.png"],
    } as unknown as WireframeScreenSpec;
    expect(() => renderWireframeHtml(malformed, { appName: "ActiJobs" })).not.toThrow();
    const html = renderWireframeHtml(malformed, { appName: "ActiJobs" });
    expect(html).toContain("Náčrt obrazovky");
    expect(html).toContain("Valid");
    expect(new TextEncoder().encode(html).length).toBeLessThanOrEqual(WIREFRAME_HTML_MAX_BYTES);
  });

  it("keeps the final CSP-injected srcDoc under the 45 KiB cap even with long routes and ids", () => {
    const oversized = screen({
      route: `/${"very-long-route-segment/".repeat(260)}`,
      page_slug: "slug-".repeat(80),
      sections: Array.from({ length: 60 }, (_, sectionIndex) => ({
        id: `sec-${sectionIndex}-${"id".repeat(120)}`,
        kind: "list",
        title: `Sekce ${sectionIndex} ${"Dlouhý nadpis ".repeat(8)}`,
        text: "Popis ".repeat(90),
        items: Array.from({ length: 30 }, (_, itemIndex) => `Položka ${itemIndex} ${"text ".repeat(30)}`),
      })),
    });
    const html = renderWireframeHtml(oversized);
    const srcDoc = buildPrototypeSrcDoc(html);
    expect(new TextEncoder().encode(html).length).toBeLessThanOrEqual(WIREFRAME_HTML_MAX_BYTES);
    expect(new TextEncoder().encode(srcDoc).length).toBeLessThanOrEqual(WIREFRAME_HTML_MAX_BYTES);
    expect(srcDoc.match(/Content-Security-Policy/g) ?? []).toHaveLength(1);
    expect(srcDoc).toContain("default-src 'none'");
    expect(srcDoc).toContain("connect-src 'none'");
  });

  it("exposes interactive data-action, tab, filter and close hooks in the static JS", () => {
    const html = renderWireframeHtml(
      screen({
        layout: "modal",
        sections: [
          { id: "sec-1", kind: "tabs", items: ["Přehled", "Historie"] },
          { id: "sec-2", kind: "modal", title: "Potvrzení", text: "Opravdu?", actions: ["Potvrdit", "Zrušit"] },
        ],
      }),
    );
    expect(html).toContain("data-tab=");
    expect(html).toContain("data-action=");
    expect(html).toContain("Potvrzení");
    expect(html).toContain("w-toast");
    expect(html).toContain("data-filter");
  });
});
