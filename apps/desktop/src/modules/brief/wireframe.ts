/**
 * Deterministic static HTML wireframe generator for Atrium Brief v2.
 *
 * Self-contained on purpose: the desktop UI imports it through Vite, and Node scripts import
 * this `.ts` file directly (Node 24 strip-types) to export static mockups. Do not import other
 * project modules or external assets here.
 */

export interface WireframeSourceRef {
  kind: string;
  label: string;
  url?: string;
  path?: string;
  note?: string;
}

export interface WireframeTableSpec {
  headers?: string[];
  rows?: string[][];
}

export interface WireframeSectionSpec {
  id: string;
  kind: string;
  title?: string;
  text?: string;
  items?: string[];
  fields?: string[];
  actions?: string[];
  highlight?: boolean;
  table?: WireframeTableSpec;
}

export interface WireframeScreenSpec {
  id: string;
  app_key: string;
  route: string;
  title: string;
  summary?: string;
  layout: string;
  book_slug?: string;
  page_slug?: string;
  sections: WireframeSectionSpec[];
  actions?: string[];
  states?: string[];
  notes?: string;
  source_refs?: WireframeSourceRef[];
  image_refs?: string[];
  nav_key?: string;
}

export interface WireframeRenderOptions {
  highlightElementId?: string;
  highlightLabel?: string;
  appName?: string;
  /** Optional heading label shown in the static wireframe banner. */
  screenLabel?: string;
}

export const WIREFRAME_HTML_MAX_BYTES = 45 * 1024;
const WIREFRAME_CSP =
  "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'none'";
const MAX_SECTIONS = 14;
const MAX_ITEMS = 12;
const MAX_TEXT = 360;
const MAX_TITLE = 120;

function escapeHtml(value: unknown): string {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function clampText(value: unknown, limit: number): string {
  const text = String(value ?? "")
    .replace(/\s+/g, " ")
    .trim();
  return text.length > limit ? `${text.slice(0, limit - 1)}…` : text;
}

function clampList(list: string[] | undefined, limit = MAX_ITEMS): string[] {
  return (list ?? [])
    .map((item) => clampText(item, 220))
    .filter((item) => item.length > 0)
    .slice(0, limit);
}

function splitPair(item: string): [string, string] {
  const colon = item.match(/^([^:]{2,60}):\s*(.+)$/);
  if (colon) return [colon[1]!.trim(), colon[2]!.trim()];
  const dash = item.match(/^([^–—]{2,60})\s[–—]\s(.+)$/);
  if (dash) return [dash[1]!.trim(), dash[2]!.trim()];
  return [item.trim(), ""];
}

function navItems(appKey: string): string[] {
  if (appKey === "admin") {
    return [
      "Dashboard",
      "Tikety",
      "Inzerenti",
      "Uchazeči",
      "Inzerce",
      "Účetnictví",
      "Promo kódy",
      "Zprávy",
      "Služby",
      "Nastavení",
    ];
  }
  return [];
}

function activeAdminNav(screen: WireframeScreenSpec): string {
  const haystack = `${screen.nav_key ?? ""} ${screen.title} ${screen.book_slug ?? ""} ${screen.route ?? ""}`.toLocaleLowerCase("cs");
  const rules: Array<[string, string[]]> = [
    ["Tikety", ["tiket"]],
    ["Inzerenti", ["inzerent"]],
    ["Uchazeči", ["uchaze"]],
    ["Účetnictví", ["účetnict", "ucetnict", "objednávk", "doklad", "transakc"]],
    ["Promo kódy", ["promo"]],
    ["Zprávy", ["zpráv", "zprav"]],
    ["Služby", ["služb", "sluzb"]],
    ["Nastavení", ["nastaven", "profe", "pravni", "právní", "obory", "banky", "měny", "meny", "kurzy", "státy", "staty", "lokalizace", "dokumenty", "rozcestník"]],
    ["Inzerce", ["inzerce", "inz-"]],
    ["Dashboard", ["homepage", "dashboard"]],
  ];
  for (const [label, needles] of rules) {
    if (needles.some((needle) => haystack.includes(needle))) return label;
  }
  return "Dashboard";
}

function layoutClass(layout: string): string {
  const safe = layout.replace(/[^a-z0-9_]/gi, "_");
  return `layout-${safe}`;
}

function renderDataTable(
  table: WireframeTableSpec | undefined,
  sectionId: string,
  highlightElementId?: string,
): string {
  if (!table || typeof table !== "object") return "";
  const rawHeaders = Array.isArray(table.headers) ? table.headers : [];
  const rawRows: unknown[] = Array.isArray(table.rows) ? (table.rows as unknown[]) : [];
  const headers = rawHeaders.slice(0, 8).map((header) => clampText(header, 80));
  const rows = rawRows
    .filter((row): row is unknown[] => Array.isArray(row))
    .slice(0, 12)
    .map((row) => row.slice(0, 8).map((cell) => clampText(cell, 160)));
  if (headers.length === 0 && rows.length === 0) return "";
  const columnCount = Math.max(headers.length, ...rows.map((row) => row.length), 1);
  const head = headers.length
    ? `<thead><tr>${Array.from({ length: columnCount }, (_, index) => `<th>${escapeHtml(headers[index] ?? "")}</th>`).join("")}</tr></thead>`
    : "";
  const body = rows.length
    ? `<tbody>${rows
        .map((row, rowIndex) => {
          const elementId = `${sectionId}-row-${rowIndex}`;
          const lit = highlightElementId === elementId;
          return `<tr data-filter-item="true" data-atrium-el="${escapeHtml(elementId)}"${lit ? ' class="wireframe-highlight" data-atrium-highlight="true"' : ""}>${Array.from(
            { length: columnCount },
            (_, index) => `<td>${escapeHtml(row[index] ?? "")}</td>`,
          ).join("")}</tr>`;
        })
        .join("")}</tbody>`
    : "";
  const hiddenNote =
    rawRows.length > rows.length
      ? `<p class="w-muted">Zobrazeno prvních ${rows.length} z ${rawRows.length} řádků tabulky.</p>`
      : "";
  return `<div class="w-datatable-wrap"><table class="w-datatable" data-brief-table="true">${head}${body}</table></div>${hiddenNote}`;
}

function renderPlaceholderList(
  items: string[],
  sectionId: string,
  containerId: string,
  highlight: boolean,
  highlightElementId?: string,
): string {
  return `<div class="w-table" data-atrium-el="${escapeHtml(containerId)}"${highlight ? ' data-atrium-highlight="true"' : ""}>
    <div class="w-tr w-th"><span>Položka</span><span>Stav / hodnota</span><span></span></div>
    ${items
      .map((item, index) => {
        const [left, right] = splitPair(item);
        const elementId = `${sectionId}-item-${index}`;
        const lit = highlightElementId === elementId;
        return `<div class="w-tr${lit ? " wireframe-highlight" : ""}" data-filter-item="true" data-atrium-el="${escapeHtml(elementId)}"${lit ? ' data-atrium-highlight="true"' : ""}><span><strong>${escapeHtml(left)}</strong></span><span class="w-muted">${escapeHtml(right || (index % 3 === 0 ? "Aktivní" : index % 3 === 1 ? "Koncept" : "—"))}</span><span class="w-chev">›</span></div>`;
      })
      .join("")}
  </div>`;
}

function renderFormFields(fields: string[], sectionId: string, highlight: boolean): string {
  return `<div class="w-form-grid" data-atrium-el="${escapeHtml(sectionId)}"${highlight ? ' data-atrium-highlight="true"' : ""}>
    ${fields
      .map((field, index) => {
        const [label, value] = splitPair(field);
        const isFull = index === fields.length - 1 && fields.length > 2;
        return `<label class="w-field${isFull ? " w-full" : ""}"><span>${escapeHtml(label)}</span>${
          index % 4 === 2
            ? `<select><option>${escapeHtml(value || "Vyberte možnost…")}</option></select>`
            : `<input type="text" value="${escapeHtml(value)}" placeholder="${escapeHtml(value ? "" : "Vyplňte údaj…")}" />`
        }</label>`;
      })
      .join("")}
  </div>`;
}

function renderActions(actions: string[], highlightId: string | undefined, highlightLabel: string | undefined): string {
  if (actions.length === 0) return "";
  return `<div class="w-actions">${actions
    .slice(0, 8)
    .map((action, index) => {
      const id = `act-${index}`;
      const isHighlight =
        highlightId === id || (highlightLabel && action.toLocaleLowerCase("cs").includes(highlightLabel.toLocaleLowerCase("cs")));
      return `<button type="button" class="w-btn${index === 0 ? " w-primary" : ""}${isHighlight ? " wireframe-highlight" : ""}" data-action="${escapeHtml(action)}" data-atrium-el="${id}"${isHighlight ? ' data-atrium-highlight="true"' : ""}>${escapeHtml(action)}</button>`;
    })
    .join("")}</div>`;
}

function renderSection(
  section: WireframeSectionSpec,
  options: WireframeRenderOptions,
): string {
  const highlight =
    Boolean(section.highlight) ||
    options.highlightElementId === section.id ||
    Boolean(options.highlightLabel && section.title && section.title.toLocaleLowerCase("cs").includes(options.highlightLabel.toLocaleLowerCase("cs")));
  const kind = section.kind || "text";
  const title = section.title ? `<h3>${escapeHtml(clampText(section.title, MAX_TITLE))}</h3>` : "";
  const text = section.text ? `<p>${escapeHtml(clampText(section.text, MAX_TEXT))}</p>` : "";
  const items = clampList(section.items);
  const fields = clampList(section.fields ?? section.items, 10);
  const actions = clampList(section.actions, 6);
  const highlightAttr = highlight ? ' data-atrium-highlight="true"' : "";
  const itemAttrs = (index: number) => {
    const elementId = `${section.id}-item-${index}`;
    const lit = options.highlightElementId === elementId;
    return {
      elementId,
      lit,
      el: `data-atrium-el="${escapeHtml(elementId)}"`,
      highlight: lit ? ' data-atrium-highlight="true"' : "",
      className: lit ? " wireframe-highlight" : "",
    };
  };

  if (kind === "hero") {
    return `<section class="w-section w-hero" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>
      ${section.title ? `<h2>${escapeHtml(clampText(section.title, 140))}</h2>` : ""}
      ${text}
      ${items.length ? `<p class="w-hero-sub">${escapeHtml(items.slice(0, 3).join(" · "))}</p>` : ""}
      <div class="w-hero-actions">${actions
        .map((action, index) => {
          const id = `act-${index}`;
          const isHighlight =
            options.highlightElementId === id ||
            Boolean(options.highlightLabel && action.toLocaleLowerCase("cs").includes(options.highlightLabel.toLocaleLowerCase("cs")));
          return `<button type="button" class="w-btn${index === 0 ? " w-primary" : ""}${isHighlight ? " wireframe-highlight" : ""}" data-action="${escapeHtml(action)}" data-atrium-el="${id}"${isHighlight ? ' data-atrium-highlight="true"' : ""}>${escapeHtml(action)}</button>`;
        })
        .join("")}</div>
    </section>`;
  }
  if (kind === "notice") {
    return `<div class="w-notice" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${section.text ? escapeHtml(clampText(section.text, 240)) : escapeHtml(items.join(" · "))}</div>`;
  }
  if (kind === "stats" || kind === "metrics") {
    const cards = items.length ? items : [section.title ?? "Hodnota"];
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}<div class="w-stats">${cards
      .slice(0, 8)
      .map((item, index) => {
        const [label, value] = splitPair(item);
        const attr = itemAttrs(index);
        return `<div class="w-stat${attr.className}" ${attr.el}${attr.highlight}><span>${escapeHtml(label)}</span><strong>${escapeHtml(value || "—")}</strong></div>`;
      })
      .join("")}</div></section>`;
  }
  if (kind === "cards" || kind === "tiles" || kind === "menu" || kind === "options") {
    const cards = items.length ? items : fields;
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}${text}<div class="w-cards">${cards
      .slice(0, 9)
      .map((item, index) => {
        const [label, desc] = splitPair(item);
        const attr = itemAttrs(index);
        return `<button type="button" class="w-card w-clickable${attr.className}" data-action="${escapeHtml(label)}" ${attr.el}${attr.highlight}><span class="w-card-icon">${index + 1}</span><span><strong>${escapeHtml(label)}</strong>${desc ? `<small>${escapeHtml(desc)}</small>` : ""}</span><span class="w-chev">›</span></button>`;
      })
      .join("")}</div></section>`;
  }
  if (kind === "form" || kind === "fields" || kind === "wizard" || kind === "filters") {
    const formFields = fields.length ? fields : items.length ? items : ["Název", "Popis", "Stav"];
    return `<section class="w-section w-panel" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}${text}${renderFormFields(formFields, `${section.id}-fields`, false)}${renderActions(actions, options.highlightElementId, options.highlightLabel)}</section>`;
  }
  if (kind === "detail" || kind === "kv") {
    const rows = items.length ? items : fields;
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}${text}<div class="w-kv">${rows
      .slice(0, 12)
      .map((item, index) => {
        const [label, value] = splitPair(item);
        const attr = itemAttrs(index);
        return `<div class="w-kv-row${attr.className}" ${attr.el}${attr.highlight}><span>${escapeHtml(label)}</span><strong>${escapeHtml(value || "—")}</strong></div>`;
      })
      .join("")}</div></section>`;
  }
  if (kind === "list" || kind === "table" || kind === "rows") {
    const dataTable = renderDataTable(section.table, section.id, options.highlightElementId);
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}${text}${
      dataTable ||
      (items.length
        ? renderPlaceholderList(items, section.id, `${section.id}-list`, false, options.highlightElementId)
        : `<div class="w-empty">Zatím zde nejsou žádné položky.</div>`)
    }${renderActions(actions, options.highlightElementId, options.highlightLabel)}</section>`;
  }
  if (kind === "tabs") {
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}<div class="w-tabs">${(items.length ? items : fields)
      .slice(0, 6)
      .map((item, index) => {
        const attr = itemAttrs(index);
        return `<button type="button" class="w-tab${index === 0 ? " active" : ""}${attr.className}" data-tab="${escapeHtml(item)}" ${attr.el}${attr.highlight}>${escapeHtml(item)}</button>`;
      })
      .join("")}</div>${text}</section>`;
  }
  if (kind === "timeline") {
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}<div class="w-timeline">${(items.length ? items : fields)
      .slice(0, 8)
      .map((item, index) => {
        const attr = itemAttrs(index);
        return `<div class="w-timeline-row${attr.className}" ${attr.el}${attr.highlight}><span class="w-dot"></span><span>${escapeHtml(item)}</span></div>`;
      })
      .join("")}</div></section>`;
  }
  if (kind === "faq" || kind === "accordion") {
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}<div class="w-faq">${(items.length ? items : fields)
      .slice(0, 8)
      .map((item, index) => {
        const attr = itemAttrs(index);
        return `<details class="${attr.className.trim()}" ${attr.el}${attr.highlight}><summary>${escapeHtml(item)}</summary><p class="w-muted">Statický náčrt odpovědi / rozbaleného obsahu.</p></details>`;
      })
      .join("")}</div></section>`;
  }
  if (kind === "pricing") {
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}<div class="w-cards w-pricing">${(items.length ? items : fields)
      .slice(0, 4)
      .map((item, index) => {
        const [plan, desc] = splitPair(item);
        const attr = itemAttrs(index);
        return `<div class="w-card w-price${attr.className}" ${attr.el}${attr.highlight}><strong>${escapeHtml(plan)}</strong><div class="w-price-value">${escapeHtml(desc || "—")}</div><button type="button" class="w-btn${index === 1 ? " w-primary" : ""}" data-action="${escapeHtml(plan)}">Vybrat</button></div>`;
      })
      .join("")}</div></section>`;
  }
  if (kind === "actions") {
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}${text}${renderActions(actions.length ? actions : items, options.highlightElementId, options.highlightLabel)}</section>`;
  }
  if (kind === "modal" || kind === "dialog") {
    return `<section class="w-section w-modal" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}><div class="w-modal-head"><strong>${escapeHtml(section.title ?? "Potvrzení akce")}</strong><button type="button" data-action="Zavřít">×</button></div>${text}${
      items.length
        ? `<ul>${items
            .map((item, index) => {
              const attr = itemAttrs(index);
              return `<li class="${attr.className.trim()}" ${attr.el}${attr.highlight}>${escapeHtml(item)}</li>`;
            })
            .join("")}</ul>`
        : ""
    }${renderActions(actions.length ? actions : ["Potvrdit", "Zrušit"], options.highlightElementId, options.highlightLabel)}</section>`;
  }
  if (kind === "wizard_steps") {
    return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}><div class="w-steps">${items
      .map((item, index) => {
        const attr = itemAttrs(index);
        return `<span class="w-step${index === 0 ? " active" : ""}${attr.className}" ${attr.el}${attr.highlight}>${index + 1}. ${escapeHtml(item)}</span>`;
      })
      .join("")}</div></section>`;
  }
  return `<section class="w-section" data-atrium-el="${escapeHtml(section.id)}"${highlightAttr}>${title}${text}${
    items.length
      ? `<ul class="w-list">${items
          .map((item, index) => {
            const attr = itemAttrs(index);
            return `<li class="${attr.className.trim()}" ${attr.el}${attr.highlight}>${escapeHtml(item)}</li>`;
          })
          .join("")}</ul>`
      : ""
  }${actions.length ? renderActions(actions, options.highlightElementId, options.highlightLabel) : ""}</section>`;
}

const WIREFRAME_CSS = `
*{box-sizing:border-box}html,body{margin:0;padding:0;background:#f5f7f8;color:#24313a;font-family:"Open Sans","Segoe UI",Arial,sans-serif;font-size:14px;line-height:1.45;overflow-x:hidden}/* atrium-allow-raw-color */
button,input,select{font:inherit}.w-top{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:10px 24px;background:#fff;border-bottom:1px solid #e4e8ea}/* atrium-allow-raw-color */
.w-logo{display:flex;align-items:center;gap:8px;font-size:17px;font-weight:700;color:#1a9a9b;letter-spacing:.01em}.w-logo-mark{width:30px;height:30px;border-radius:50% 50% 4px 4px;background:linear-gradient(135deg,#1a9a9b 55%,#922176 55%)}/* atrium-allow-raw-color */
.w-logo small{font-weight:600;font-size:11px;color:#7a878e;text-transform:uppercase;letter-spacing:.08em}.w-top-links{display:flex;gap:18px;align-items:center;color:#1a9a9b;font-size:13px;font-weight:600}/* atrium-allow-raw-color */
.w-btn{border:1px solid #cfdcdf;background:#fff;color:#1a9a9b;border-radius:4px;padding:7px 13px;cursor:pointer;font-weight:600;font-size:13px}.w-btn:hover{border-color:#1a9a9b}.w-btn.w-primary{background:#1a9a9b;border-color:#1a9a9b;color:#fff}/* atrium-allow-raw-color */
.w-pill{display:inline-block;border-radius:999px;padding:2px 8px;background:#e7f5f5;color:#1a9a9b;font-size:11px;font-weight:600}.w-pill.warn{background:#fff4e2;color:#9a5b00}/* atrium-allow-raw-color */
.w-static{display:inline-flex;align-items:center;gap:6px;border:1px dashed #c6d3d6;background:#fffef6;color:#7b6a33;border-radius:4px;padding:3px 8px;font-size:10px;font-weight:700;letter-spacing:.05em;text-transform:uppercase}/* atrium-allow-raw-color */
.w-admin-wrap{display:flex;min-height:calc(100vh - 52px)}.w-side{width:200px;flex:0 0 200px;background:#fff;border-right:1px solid #e4e8ea;padding:14px 0}/* atrium-allow-raw-color */
.w-side button{display:block;width:100%;text-align:left;border:0;background:transparent;color:#1a9a9b;padding:9px 20px;font-weight:600;font-size:13px;cursor:pointer}.w-side button:hover{background:#f1fafa}.w-side button.active{background:#1a9a9b;color:#fff}/* atrium-allow-raw-color */
.w-main{flex:1;min-width:0;padding:24px 32px 48px}.w-content{max-width:1100px;margin:0 auto;padding:20px 24px 44px}.w-biz-top{background:#fff}.w-biz-top .w-btn{color:#1a9a9b}.w-membership{background:#f8fafb;border-bottom:1px solid #e4e8ea;padding:9px 24px;color:#6b7a82;font-size:12px}.w-dot{display:inline-block;width:6px;height:6px;border-radius:50%;background:#1a9a9b;margin-right:6px}/* atrium-allow-raw-color */
.w-pub-actions{display:flex;gap:8px;align-items:center}.w-pub-actions .w-btn{padding:6px 11px}.w-burger{border:1px solid #1a9a9b;color:#1a9a9b;background:#fff;border-radius:4px;padding:5px 9px;cursor:pointer}/* atrium-allow-raw-color */
.w-hero{background:linear-gradient(135deg,#eef8f8,#e8f4f5);border:1px solid #dfeaec;text-align:center;padding:34px 24px;border-radius:4px}.w-hero h2{margin:0 0 8px;font-size:24px;color:#1d2b33}.w-hero p{color:#5f7078;margin:0}.w-hero-sub{font-size:12px!important;margin-top:6px!important}.w-hero-actions{display:flex;gap:8px;justify-content:center;margin-top:16px;flex-wrap:wrap}/* atrium-allow-raw-color */
.w-page-head{display:flex;align-items:flex-start;justify-content:space-between;gap:16px;margin-bottom:16px;min-width:0}.w-page-head>div{min-width:0}.w-page-head h1{margin:0;font-size:21px;color:#1f2c33;overflow-wrap:anywhere}.w-page-head p{margin:4px 0 0;color:#708089;font-size:12px}.w-actions{display:flex;gap:8px;flex-wrap:wrap;margin-top:12px}/* atrium-allow-raw-color */
.w-section{background:#fff;border:1px solid #e1e6e9;border-radius:4px;padding:16px 18px;margin:12px 0;overflow-wrap:anywhere;min-width:0}.w-section h3{margin:0 0 10px;font-size:14px;color:#26343b}.w-section p{margin:0 0 8px;color:#4e5e66;font-size:13px}.w-muted{color:#7d8a91;font-size:12px}.w-list{margin:8px 0 0;padding-left:18px;color:#42515a;font-size:13px}.w-list li{margin:4px 0}/* atrium-allow-raw-color */
.w-notice{border:1px solid #f0d7a6;background:#fff9ec;color:#7d5a13;border-radius:4px;padding:9px 12px;margin:10px 0;font-size:12px}.w-empty{border:1px dashed #d6dfe2;color:#7d8a91;padding:18px;text-align:center;border-radius:4px;font-size:12px;margin-top:8px}/* atrium-allow-raw-color */
.w-table{border:1px solid #e4e8ea;border-radius:4px;overflow:hidden;word-break:break-word}.w-tr{display:grid;grid-template-columns:1.6fr 1fr 20px;gap:10px;align-items:center;padding:9px 12px;border-bottom:1px solid #edf0f2;font-size:12px}.w-tr:last-child{border-bottom:0}.w-th{background:#f7f9fa;color:#708089;font-size:10px;text-transform:uppercase;letter-spacing:.05em}.w-chev{color:#8ca0a6;font-size:15px;text-align:right}/* atrium-allow-raw-color */
.w-datatable-wrap{overflow-x:auto;margin-top:8px}.w-datatable{width:100%;border-collapse:collapse;font-size:12px}.w-datatable th,.w-datatable td{border:1px solid #e4e8ea;padding:6px 8px;text-align:left;vertical-align:top;overflow-wrap:anywhere}.w-datatable th{background:#f7f9fa;color:#708089;font-size:10px;text-transform:uppercase;letter-spacing:.05em}/* atrium-allow-raw-color */
.w-stats{display:grid;grid-template-columns:repeat(auto-fit,minmax(140px,1fr));gap:10px}.w-stat{border:1px solid #e4e8ea;border-radius:4px;padding:10px 12px;background:#fbfcfc}.w-stat span{display:block;color:#708089;font-size:11px}.w-stat strong{display:block;font-size:19px;color:#1a9a9b;margin-top:2px}/* atrium-allow-raw-color */
.w-cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:10px}.w-card{border:1px solid #e1e6e9;border-radius:4px;padding:11px 12px;background:#fff;display:flex;gap:10px;align-items:flex-start;text-align:left}.w-clickable{cursor:pointer;width:100%;font:inherit}.w-card strong{display:block;font-size:13px;color:#26343b}.w-card small{display:block;color:#7d8a91;font-size:11px;margin-top:2px}.w-card-icon{width:24px;height:24px;flex:0 0 24px;border-radius:4px;background:#eef7f7;color:#1a9a9b;display:inline-flex;align-items:center;justify-content:center;font-size:11px;font-weight:700}.w-card .w-chev{margin-left:auto}/* atrium-allow-raw-color */
.w-form-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px 14px;margin-top:8px}.w-field{display:grid;gap:4px;font-size:11px;color:#62727a;font-weight:600}.w-field.w-full{grid-column:1/-1}.w-field input,.w-field select{border:1px solid #cfdadd;border-radius:4px;padding:7px 9px;background:#fff;color:#27353c;font-size:12px;width:100%}/* atrium-allow-raw-color */
.w-kv{border-top:1px solid #edf0f2}.w-kv-row{display:grid;grid-template-columns:minmax(120px,.8fr) 1.4fr;gap:14px;padding:8px 0;border-bottom:1px solid #edf0f2;font-size:12px}.w-kv-row span{color:#74838b}.w-kv-row strong{color:#2c3a42;font-weight:600}/* atrium-allow-raw-color */
.w-tabs{display:flex;gap:0;border-bottom:1px solid #dfe6e8;margin-bottom:8px;flex-wrap:wrap}.w-tab{border:1px solid #dfe6e8;border-bottom:0;background:#fff;padding:7px 14px;font-size:12px;color:#62727a;cursor:pointer;font-weight:600}.w-tab.active{background:#1a9a9b;color:#fff;border-color:#1a9a9b;border-radius:4px 4px 0 0}/* atrium-allow-raw-color */
.w-timeline{border-left:2px solid #dfe8ea;margin-left:6px;padding-left:14px}.w-timeline-row{position:relative;padding:5px 0;font-size:12px;color:#3f5058}.w-dot{position:absolute;left:-20px;top:10px;width:9px;height:9px;border-radius:50%;background:#1a9a9b;border:2px solid #fff}/* atrium-allow-raw-color */
.w-faq details{border-bottom:1px solid #edf0f2;padding:8px 0}.w-faq summary{cursor:pointer;font-weight:600;font-size:12px;color:#26343b}/* atrium-allow-raw-color */
.w-pricing .w-price{display:flex;flex-direction:column;gap:6px}.w-price-value{font-size:18px;font-weight:700;color:#1a9a9b}/* atrium-allow-raw-color */
.w-steps{display:flex;gap:6px;flex-wrap:wrap}.w-step{border:1px solid #dfe6e8;border-radius:999px;padding:4px 10px;font-size:11px;color:#62727a}.w-step.active{background:#1a9a9b;border-color:#1a9a9b;color:#fff}/* atrium-allow-raw-color */
.w-modal{border:1px dashed #b9c8cc;background:#fffefb}.w-modal-head{display:flex;justify-content:space-between;align-items:center;margin-bottom:8px}.w-modal-head button{border:0;background:transparent;font-size:18px;cursor:pointer;color:#7d8a91}/* atrium-allow-raw-color */
.w-highlight,.wireframe-highlight{outline:2px solid #d97706!important;outline-offset:2px;background-color:#fffbeb!important;position:relative}.w-datatable tr.wireframe-highlight td{background-color:#fffbeb!important}/* atrium-allow-raw-color */
.w-focus-note{background:#fffbeb;border:1px solid #f0d7a6;color:#7a5310;border-radius:4px;padding:7px 10px;font-size:11px;margin:0 0 10px}/* atrium-allow-raw-color */
.w-footer{border-top:1px solid #e4e8ea;background:#fff;padding:14px 24px;color:#7d8a91;font-size:10px;margin-top:22px}.w-footer strong{color:#5d6d75}.w-source-line{display:flex;gap:8px;flex-wrap:wrap;margin-top:4px}.w-source{border:1px solid #e4e8ea;border-radius:3px;padding:1px 6px;background:#fafcfc}/* atrium-allow-raw-color */
.w-bc{font-size:11px;color:#7b8a92;margin-bottom:8px;overflow-wrap:anywhere;max-width:100%}.w-bc strong{color:#1a9a9b}.w-toast{position:fixed;right:16px;bottom:16px;background:#23323a;color:#fff;border-radius:4px;padding:9px 13px;font-size:12px;opacity:0;transform:translateY(8px);transition:.18s;pointer-events:none;max-width:320px}.w-toast.show{opacity:1;transform:none}/* atrium-allow-raw-color */
.w-search{border:1px solid #cfdadd;border-radius:4px;padding:8px 10px;width:100%;margin:8px 0;font-size:12px}/* atrium-allow-raw-color */

.w-sf{border-top:1px solid #e4e8ea;background:#fff;padding:12px 24px;text-align:center;color:#1a9a9b;font-size:11px}/* atrium-allow-raw-color */
.w-sf button{border:0;background:transparent;color:#1a9a9b;margin:0 6px;font-size:11px;cursor:pointer}/* atrium-allow-raw-color */
.w-sf small{display:block;color:#8a979d;margin-top:5px;font-size:9px}/* atrium-allow-raw-color */
@media(max-width:760px){.w-admin-wrap{display:block}.w-side{width:100%;display:flex;overflow:auto;padding:0;border-right:0;border-bottom:1px solid #e4e8ea}.w-side button{white-space:nowrap;width:auto;padding:9px 12px}.w-main,.w-content{padding:14px}.w-form-grid{grid-template-columns:1fr}.w-top{padding:9px 14px}.w-top-links{display:none}}/* atrium-allow-raw-color */
`;

const WIREFRAME_JS = `
(function(){
  var toast=document.getElementById('w-toast');
  function show(msg){if(!toast)return;toast.textContent=msg;toast.classList.add('show');clearTimeout(show._t);show._t=setTimeout(function(){toast.classList.remove('show')},1800);}
  document.addEventListener('click',function(ev){
    var el=ev.target&&ev.target.closest?ev.target.closest('[data-action],[data-tab],[data-close]'):null;
    if(!el)return;
    if(el.hasAttribute('data-tab')){
      var group=el.parentElement;if(!group)return;
      group.querySelectorAll('[data-tab]').forEach(function(b){b.classList.remove('active')});
      el.classList.add('active');show('Přepnuto: '+el.textContent.trim());return;
    }
    if(el.hasAttribute('data-close')){show('Zavřeno (statický náčrt)');return;}
    show('Akce (statický náčrt): '+(el.getAttribute('data-action')||el.textContent||'').trim());
  });
  document.addEventListener('input',function(ev){
    var input=ev.target;
    if(!input||!input.matches||!input.matches('[data-filter]'))return;
    var q=(input.value||'').toLocaleLowerCase('cs').trim();
    document.querySelectorAll('[data-filter-item]').forEach(function(row){
      row.style.display=!q||(row.textContent||'').toLocaleLowerCase('cs').indexOf(q)>=0?'':'none';
    });
  });
})();
`;

function renderFooter(screen: WireframeScreenSpec, options: WireframeRenderOptions): string {
  const refs = (screen.source_refs ?? []).slice(0, 5);
  const sourceHtml = refs.length
    ? `<div class="w-source-line">${refs
        .map((ref) => `<span class="w-source">${escapeHtml(ref.kind)} · ${escapeHtml(clampText(ref.label, 80))}${ref.url ? ` · ${escapeHtml(clampText(ref.url, 120))}` : ref.path ? ` · ${escapeHtml(clampText(ref.path, 100))}` : ""}</span>`)
        .join("")}</div>`
    : "";
  const imageCount = (screen.image_refs ?? []).length;
  return `<footer class="w-footer"><strong>Statický HTML náčrt · Atrium Brief v2</strong> · ${escapeHtml(screen.title)} · route <code>${escapeHtml(screen.route)}</code>${options.appName ? ` · ${escapeHtml(options.appName)}` : ""}${imageCount ? ` · ${imageCount} odkazů na BookStack screenshoty` : ""}${sourceHtml}</footer>`;
}

function renderTopbar(appKey: string, screen: WireframeScreenSpec, options: WireframeRenderOptions): string {
  const appName = options.appName || (appKey === "admin" ? "ActiJobs Admin" : appKey === "business" ? "ActiJobs Business" : "ActiJobs");
  if (appKey === "admin") {
    return `<header class="w-top"><div class="w-logo"><span class="w-logo-mark"></span>${escapeHtml(appName)}</div><div class="w-top-links"><span>Oznámení</span><span>Odhlášení</span><span class="w-static">Statický náčrt</span></div></header>`;
  }
  if (appKey === "business") {
    return `<header class="w-top w-biz-top"><div class="w-logo"><span class="w-logo-mark"></span>ActiJobs <small>Business</small></div><div class="w-top-links"><button type="button" class="w-btn" data-action="Uživatelské menu">frantisek.novak ▾</button><span class="w-static">Statický náčrt</span></div></header><div class="w-membership"><span class="w-dot"></span>Členství CLASSIC vyprší za 321 dní 23.07.2025 v 15:9 · ${escapeHtml(appName)}</div>`;
  }
  if (screen.layout === "search_modal") {
    return "";
  }
  if (appKey === "public") {
    return `<header class="w-top"><div class="w-logo"><span class="w-logo-mark"></span>ActiJobs</div><div class="w-pub-actions"><button type="button" class="w-btn w-primary" data-action="Přihlášení">Přihlášení</button><button type="button" class="w-btn" data-action="Pro firmy">Pro firmy</button><button type="button" class="w-burger" data-action="Menu">☰</button><span class="w-static">Statický náčrt</span></div></header>`;
  }
  return `<header class="w-top"><div class="w-logo"><span class="w-logo-mark"></span>${escapeHtml(appName)}</div><div class="w-top-links"><span class="w-static">Statický náčrt</span></div></header>`;
}

function renderBody(screen: WireframeScreenSpec, options: WireframeRenderOptions): string {
  const sections = (screen.sections ?? []).slice(0, MAX_SECTIONS);
  const actionList = clampList(screen.actions, 6);
  const highlightNote = options.highlightLabel
    ? `<div class="w-focus-note">Zdůrazněný krok: <strong>${escapeHtml(clampText(options.highlightLabel, 120))}</strong></div>`
    : "";
  const bodySections = sections.map((section) => renderSection(section, options)).join("");
  const head = `<div class="w-page-head"><div><div class="w-bc">${escapeHtml(screen.route)}${screen.page_slug ? ` · <strong>${escapeHtml(screen.page_slug)}</strong>` : ""}</div><h1>${escapeHtml(clampText(screen.title, 140))}</h1>${screen.summary ? `<p>${escapeHtml(clampText(screen.summary, 320))}</p>` : ""}</div><div>${(screen.states ?? []).slice(0, 3).map((state, index) => `<span class="w-pill${index > 0 ? " warn" : ""}">${escapeHtml(clampText(state, 30))}</span>`).join(" ")}</div></div>${highlightNote}`;
  const actionBar = actionList.length ? renderActions(actionList, options.highlightElementId, options.highlightLabel) : "";
  const hasFilterableRows = sections.some(
    (section) =>
      ["list", "table", "rows"].includes(section.kind || "") &&
      ((section.items?.length ?? 0) > 0 || (section.table?.rows?.length ?? 0) > 0),
  );
  const filterInput = hasFilterableRows
    ? `<input type="search" class="w-search" data-filter="true" placeholder="Filtrovat položky náčrtu…" aria-label="Filtrovat položky náčrtu">`
    : "";
  const footer = `<div class="w-footer" style="border:0;padding:0;background:transparent;margin-top:12px">${screen.notes ? `<p class="w-muted" style="margin:0 0 6px">${escapeHtml(clampText(screen.notes, 400))}</p>` : ""}</div>`;
  const content = `${head}${actionBar}${filterInput}${bodySections}${footer}`;

  if (screen.layout === "search_modal") {
    return `<div class="w-top"><div class="w-logo">Hledání</div><button type="button" class="w-burger" data-close="1" aria-label="Zavřít hledání">×</button></div><main class="w-content" style="max-width:1040px"><div class="w-section" style="padding:0 18px">${content}</div></main>`;
  }
  if (screen.layout === "public_home") {
    const hero = sections.find((section) => section.kind === "hero");
    const rest = sections.filter((section) => section.kind !== "hero");
    const heroHtml = hero
      ? renderSection(hero, options)
      : `<section class="w-section w-hero"><h2>Vyberte si z aktuálních nabídek práce</h2><div class="w-hero-actions"><button type="button" class="w-btn w-primary" data-action="Hledat práci">Hledat práci</button><button type="button" class="w-btn" data-action="Všechny nabídky">Všechny nabídky</button></div></section>`;
    return `<main class="w-content">${head.replace(/<div class="w-bc">.*?<\/div>/, "")}${heroHtml}${rest.map((section) => renderSection(section, options)).join("")}${footer}</main>`;
  }
  if (screen.layout === "auth") {
    return `<main class="w-content" style="max-width:520px">${head}<div class="w-section">${content}</div></main>`;
  }
  return `<main class="w-content">${content}</main>`;
}

function renderAdminSidebar(screen: WireframeScreenSpec): string {
  const active = activeAdminNav(screen);
  return `<aside class="w-side">${navItems("admin")
    .map((item) => `<button type="button" data-action="${escapeHtml(item)}" class="${item === active ? "active" : ""}">${escapeHtml(item)}</button>`)
    .join("")}</aside>`;
}

function renderSiteFooter(appKey: string): string {
  if (appKey === "public") {
    return `<div class="w-sf"><button type="button" data-action="Pro firmy">Pro firmy</button><button type="button" data-action="Přihlášení">Přihlášení</button><button type="button" data-action="Registrace">Registrace</button><button type="button" data-action="Podmínky užívání">Podmínky užívání</button><button type="button" data-action="Vložit nabídku">Vložit nabídku</button><button type="button" data-action="Obchodní podmínky">Obchodní podmínky</button><button type="button" data-action="Kontakt">Kontakt</button><small>Copyright © 2015 ActiUnit s.r.o. · ActiUnit</small></div>`;
  }
  if (appKey === "business") {
    return `<div class="w-sf"><button type="button" data-action="Pro uchazeče">Pro uchazeče</button><button type="button" data-action="Obchodní podmínky">Obchodní podmínky</button><button type="button" data-action="Ceník">Ceník</button><button type="button" data-action="Kontakt">Kontakt</button><small>Copyright © 2015 ActiUnit s.r.o. · ActiUnit</small></div>`;
  }
  return "";
}

function renderHtml(screen: WireframeScreenSpec, options: WireframeRenderOptions): string {
  const appKey = screen.app_key || "cross";
  const bare = screen.layout === "search_modal";
  const top = bare ? "" : renderTopbar(appKey, screen, options);
  const body = renderBody(screen, options);
  const shell = appKey === "admin" && !bare ? `<div class="w-admin-wrap">${renderAdminSidebar(screen)}<div class="w-main">${body}</div></div>` : body;
  const siteFooter = bare ? "" : renderSiteFooter(appKey);
  const footer = renderFooter(screen, options);
  return `<!doctype html>
<html lang="cs">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${WIREFRAME_CSP}">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${escapeHtml(screen.title)} · Atrium Brief náčrt</title>
<style>${WIREFRAME_CSS}</style>
</head>
<body class="${escapeHtml(layoutClass(screen.layout ?? "generic"))} app-${escapeHtml(appKey)}">
${top}${shell}${siteFooter}${footer}
<div class="w-toast" id="w-toast" role="status" aria-live="polite"></div>
<script>${WIREFRAME_JS}</script>
</body>
</html>`;
}

function htmlBytes(html: string): number {
  return new TextEncoder().encode(html).length;
}

function shrinkScreen(screen: WireframeScreenSpec, level: number): WireframeScreenSpec {
  if (level <= 0) return screen;
  const maxSections = level === 1 ? 10 : level === 2 ? 7 : 5;
  const maxItems = level === 1 ? 8 : level === 2 ? 5 : 4;
  return {
    ...screen,
    summary: screen.summary ? clampText(screen.summary, 200) : undefined,
    notes: screen.notes ? clampText(screen.notes, 260) : undefined,
    sections: (screen.sections ?? []).slice(0, maxSections).map((section) => ({
      ...section,
      text: section.text ? clampText(section.text, level === 1 ? 220 : 140) : undefined,
      items: section.items ? section.items.slice(0, maxItems).map((item) => clampText(item, 100)) : undefined,
      fields: section.fields ? section.fields.slice(0, maxItems).map((item) => clampText(item, 80)) : undefined,
      actions: section.actions ? section.actions.slice(0, 4).map((item) => clampText(item, 50)) : undefined,
      table: section.table
        ? {
            headers: (section.table.headers ?? []).slice(0, 8).map((item) => clampText(item, 60)),
            rows: (section.table.rows ?? [])
              .slice(0, level === 1 ? 8 : level === 2 ? 5 : 4)
              .map((row) => row.slice(0, 8).map((cell) => clampText(cell, 90))),
          }
        : undefined,
    })),
  };
}

/**
 * Renders a deterministic self-contained wireframe. If the page exceeds the 45 KiB atriumproto
 * cap (for example after loading a huge hand-edited brief), later sections/items are compacted.
 */
function stringArray(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];
}

export function renderWireframeHtml(screen: WireframeScreenSpec, options: WireframeRenderOptions = {}): string {
  const rawSections = Array.isArray(screen.sections)
    ? screen.sections.filter(
        (section): section is WireframeScreenSpec["sections"][number] =>
          Boolean(section && typeof section === "object"),
      )
    : [];
  const rawRefs = Array.isArray(screen.source_refs)
    ? screen.source_refs.filter(
        (ref): ref is NonNullable<WireframeScreenSpec["source_refs"]>[number] =>
          Boolean(ref && typeof ref === "object" && typeof ref.label === "string"),
      )
    : [];
  const input: WireframeScreenSpec = {
    ...screen,
    id: clampText(typeof screen.id === "string" && screen.id ? screen.id : "screen", 80),
    route: clampText(typeof screen.route === "string" && screen.route ? screen.route : "/", 180),
    book_slug: typeof screen.book_slug === "string" && screen.book_slug ? clampText(screen.book_slug, 80) : undefined,
    page_slug: typeof screen.page_slug === "string" && screen.page_slug ? clampText(screen.page_slug, 80) : undefined,
    title: clampText(typeof screen.title === "string" && screen.title ? screen.title : "Náčrt obrazovky", 160),
    summary: typeof screen.summary === "string" && screen.summary ? clampText(screen.summary, 360) : undefined,
    notes: typeof screen.notes === "string" ? screen.notes : undefined,
    sections: rawSections.slice(0, MAX_SECTIONS).map((section, index) => ({
      ...section,
      id: clampText(typeof section.id === "string" && section.id ? section.id : `sec-${index + 1}`, 64),
      title: typeof section.title === "string" && section.title ? clampText(section.title, 120) : undefined,
      text: typeof section.text === "string" && section.text ? clampText(section.text, 360) : undefined,
      items: Array.isArray(section.items)
        ? section.items.filter((item): item is string => typeof item === "string").slice(0, MAX_ITEMS).map((item) => clampText(item, 220))
        : undefined,
      fields: Array.isArray(section.fields)
        ? section.fields.filter((item): item is string => typeof item === "string").slice(0, 10).map((item) => clampText(item, 80))
        : undefined,
      actions: Array.isArray(section.actions)
        ? section.actions.filter((item): item is string => typeof item === "string").slice(0, 6).map((item) => clampText(item, 60))
        : undefined,
      table:
        section.table && typeof section.table === "object"
          ? {
              headers: stringArray(section.table.headers).slice(0, 8).map((item) => clampText(item, 80)),
              rows: Array.isArray(section.table.rows)
                ? (section.table.rows as unknown[])
                    .filter((row): row is unknown[] => Array.isArray(row))
                    .map((row) => row.slice(0, 8).map((cell) => clampText(cell, 160)))
                : [],
            }
          : undefined,
    })),
    actions: stringArray(screen.actions).slice(0, 8).map((action) => clampText(action, 60)),
    source_refs: rawRefs.slice(0, 5).map((ref) => ({
      ...ref,
      label: clampText(ref.label, 140),
      url: typeof ref.url === "string" && ref.url ? clampText(ref.url, 220) : undefined,
      path: typeof ref.path === "string" && ref.path ? clampText(ref.path, 160) : undefined,
    })),
    states: stringArray(screen.states).slice(0, 6).map((state) => clampText(state, 40)),
    image_refs: stringArray(screen.image_refs),
  };
  let html = renderHtml(input, options);
  for (let level = 0; htmlBytes(html) > WIREFRAME_HTML_MAX_BYTES - 64 && level < 3; level += 1) {
    html = renderHtml(shrinkScreen(input, level + 1), options);
  }
  return html;
}
