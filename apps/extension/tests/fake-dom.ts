/**
 * Minimal DOM/browser shim for component-testing the vanilla TS side panel under Node without
 * adding jsdom as a dependency (CI extension job installs only existing devDependencies).
 * Implements the small DOM surface used by sidepanel.ts (elements, events, classes, fragments).
 */

export class FakeEvent {
  type: string;
  target: FakeElement | FakeDocument | null = null;
  currentTarget: FakeElement | FakeDocument | null = null;
  defaultPrevented = false;
  detail?: unknown;
  key?: string;
  code?: string;
  repeat = false;
  [key: string]: unknown;

  constructor(type: string, init: Record<string, unknown> = {}) {
    this.type = type;
    Object.assign(this, init);
  }

  preventDefault(): void {
    this.defaultPrevented = true;
  }

  stopPropagation(): void {
    // no bubbling in the shim
  }
}

export class FakeClassList {
  private readonly owner: FakeElement;

  constructor(owner: FakeElement) {
    this.owner = owner;
  }

  private get set(): Set<string> {
    return new Set(this.owner.className.split(/\s+/).filter(Boolean));
  }

  private write(values: Set<string>): void {
    this.owner.className = [...values].join(" ");
  }

  add(...names: string[]): void {
    const values = this.set;
    for (const name of names) values.add(name);
    this.write(values);
  }

  remove(...names: string[]): void {
    const values = this.set;
    for (const name of names) values.delete(name);
    this.write(values);
  }

  toggle(name: string, force?: boolean): boolean {
    const values = this.set;
    const shouldAdd = force === undefined ? !values.has(name) : force;
    if (shouldAdd) values.add(name);
    else values.delete(name);
    this.write(values);
    return shouldAdd;
  }

  contains(name: string): boolean {
    return this.set.has(name);
  }
}

export class FakeStyle {
  [key: string]: unknown;
  setProperty(name: string, value: string): void {
    this[name] = value;
  }
  getPropertyValue(name: string): string {
    return typeof this[name] === "string" ? (this[name] as string) : "";
  }
}

export class FakeElement {
  tagName: string;
  parentNode: FakeElement | null = null;
  children: Array<FakeElement | FakeText> = [];
  attributes = new Map<string, string>();
  listeners = new Map<string, Array<(event: FakeEvent) => void>>();
  dataset: Record<string, string> = {};
  style = new FakeStyle();
  classList: FakeClassList;
  id = "";
  className = "";
  hidden = false;
  disabled = false;
  checked = false;
  value = "";
  type = "";
  placeholder = "";
  title = "";
  href = "";
  download = "";
  rel = "";
  rows = 2;
  maxLength = 0;
  files: Array<{ text(): Promise<string> }> | null = null;
  private text = "";
  /** Arbitrary properties (e.g. tabIndex, aria). */
  [key: string]: unknown;

  constructor(tagName: string) {
    this.tagName = tagName.toUpperCase();
    this.classList = new FakeClassList(this);
  }

  get textContent(): string {
    if (this.children.length === 0) return this.text;
    return this.text + this.children.map((child) => child.textContent).join("");
  }

  set textContent(value: string) {
    this.text = String(value ?? "");
    this.children = [];
  }

  append(...nodes: Array<FakeElement | FakeText | FakeFragment>): void {
    for (const node of nodes) {
      if (node instanceof FakeFragment) {
        for (const child of node.children) {
          child.parentNode = this;
          this.children.push(child);
        }
      } else {
        node.parentNode = this;
        this.children.push(node);
      }
    }
  }

  replaceChildren(...nodes: Array<FakeElement | FakeText | FakeFragment>): void {
    for (const child of this.children) child.parentNode = null;
    this.children = [];
    this.text = "";
    this.append(...nodes);
  }

  remove(): void {
    if (!this.parentNode) return;
    const index = this.parentNode.children.indexOf(this);
    if (index >= 0) this.parentNode.children.splice(index, 1);
    this.parentNode = null;
  }

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, String(value));
    if (name === "id") this.id = String(value);
    if (name === "class") this.className = String(value);
    if (name === "hidden") this.hidden = true;
    if (name === "disabled") this.disabled = true;
    if (name === "value") this.value = String(value);
    if (name === "type") this.type = String(value);
    if (name === "placeholder") this.placeholder = String(value);
    if (name === "title") this.title = String(value);
    if (name === "checked") this.checked = true;
    if (name.startsWith("data-")) {
      const key = name
        .slice(5)
        .replace(/-([a-z])/g, (_match, letter: string) => letter.toUpperCase());
      this.dataset[key] = String(value);
    }
  }

  removeAttribute(name: string): void {
    this.attributes.delete(name);
    if (name === "hidden") this.hidden = false;
    if (name === "disabled") this.disabled = false;
  }

  getAttribute(name: string): string | null {
    return this.attributes.has(name) ? (this.attributes.get(name) as string) : null;
  }

  hasAttribute(name: string): boolean {
    return this.attributes.has(name);
  }

  addEventListener(type: string, listener: (event: FakeEvent) => void): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  removeEventListener(type: string, listener: (event: FakeEvent) => void): void {
    const list = this.listeners.get(type);
    if (!list) return;
    this.listeners.set(
      type,
      list.filter((entry) => entry !== listener),
    );
  }

  dispatchEvent(event: FakeEvent): boolean {
    event.target = this;
    event.currentTarget = this;
    for (const listener of [...(this.listeners.get(event.type) ?? [])]) {
      listener(event);
    }
    return !event.defaultPrevented;
  }

  click(): void {
    this.dispatchEvent(new FakeEvent("click"));
  }

  focus(): void {
    const doc = (globalThis as unknown as { document?: FakeDocument }).document;
    if (doc) doc.activeElement = this;
  }

  matches(selector: string): boolean {
    const trimmed = selector.trim();
    if (!trimmed) return false;
    if (trimmed.startsWith(".")) return this.classList.contains(trimmed.slice(1));
    if (trimmed.startsWith("#")) return this.id === trimmed.slice(1);
    const attrMatch = /^\[([a-zA-Z0-9_-]+)(?:="([^"]*)")?\]$/.exec(trimmed);
    if (attrMatch) {
      if (attrMatch[2] === undefined) {
        if (attrMatch[1] === "data-tool") return this.dataset.tool !== undefined;
        if (attrMatch[1] === "data-color-token") return this.dataset.colorToken !== undefined;
        return this.attributes.has(attrMatch[1]!) || (attrMatch[1]!.startsWith("data-") && this.dataKey(attrMatch[1]!) in this.dataset);
      }
      const value =
        attrMatch[1]!.startsWith("data-")
          ? this.dataset[this.dataKey(attrMatch[1]!)]
          : this.attributes.get(attrMatch[1]!);
      return value === attrMatch[2];
    }
    return this.tagName === trimmed.toUpperCase();
  }

  private dataKey(attr: string): string {
    return attr
      .slice(5)
      .replace(/-([a-z])/g, (_match, letter: string) => letter.toUpperCase());
  }

  querySelectorAll(selector: string): FakeElement[] {
    const result: FakeElement[] = [];
    const parts = selector.split(",").map((part) => part.trim());
    const visit = (node: FakeElement): void => {
      for (const child of node.children) {
        if (child instanceof FakeElement) {
          if (parts.some((part) => child.matches(part))) result.push(child);
          visit(child);
        }
      }
    };
    visit(this);
    return result;
  }

  querySelector(selector: string): FakeElement | null {
    return this.querySelectorAll(selector)[0] ?? null;
  }
}

/** Tests advance currentTime explicitly; no wall clock or implicit decoding. */
export class FakeVideo extends FakeElement {
  get currentSrc(): string { return this.src; }
  videoWidth = 1280;
  videoHeight = 720;
  readyState = 2;
  seekable = { length: 1, start: () => 0, end: () => 2 };
  currentTime = 0;
  paused = true;
  ended = false;
  duration = Infinity;
  get src(): string { return this.getAttribute("src") ?? ""; }
  set src(value: string) { this.setAttribute("src", value); }
  load(): void {
    this.currentTime = 0;
    this.ended = false;
  }
  async play(): Promise<void> {
    if (!this.src) throw new Error("Missing source");
    this.paused = false;
    this.dispatchEvent(new FakeEvent("play"));
  }
  pause(): void {
    if (this.paused) return;
    this.paused = true;
    this.dispatchEvent(new FakeEvent("pause"));
  }
}

export class FakeCanvas extends FakeElement {
  width = 0;
  height = 0;
  draws: Array<{ source: FakeVideo; seconds: number; width: number; height: number }> = [];
  getContext() {
    return {
      drawImage: (source: FakeVideo, _x: number, _y: number, width: number, height: number) => {
        this.draws.push({ source, seconds: source.currentTime, width, height });
      },
    };
  }
}

export class FakeText {
  parentNode: FakeElement | null = null;
  textContent: string;

  constructor(textContent: string) {
    this.textContent = textContent;
  }
}

export class FakeFragment {
  children: Array<FakeElement | FakeText> = [];
  append(...nodes: Array<FakeElement | FakeText | FakeFragment>): void {
    for (const node of nodes) {
      if (node instanceof FakeFragment) this.children.push(...node.children);
      else this.children.push(node);
    }
  }
}

export class FakeDocument {
  elementsById = new Map<string, FakeElement>();
  allElements: FakeElement[] = [];
  documentElement = new FakeElement("html");
  body = new FakeElement("body");
  activeElement: FakeElement | null = null;
  title = "";
  hidden = false;
  listeners = new Map<string, Array<(event: FakeEvent) => void>>();

  constructor() {
    this.documentElement.parentNode = null;
    this.body.parentNode = this.documentElement;
    this.documentElement.children.push(this.body);
    this.allElements.push(this.documentElement, this.body);
  }

  register(element: FakeElement): FakeElement {
    this.allElements.push(element);
    if (element.id) this.elementsById.set(element.id, element);
    return element;
  }

  getElementById(id: string): FakeElement | null {
    return this.elementsById.get(id) ?? null;
  }

  createElement(tag: string): FakeElement {
    const element = tag === "video" ? new FakeVideo(tag) : tag === "canvas" ? new FakeCanvas(tag) : new FakeElement(tag);
    this.register(element);
    return element;
  }

  createDocumentFragment(): FakeFragment {
    return new FakeFragment();
  }

  addEventListener(type: string, listener: (event: FakeEvent) => void): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  dispatchEvent(event: FakeEvent): boolean {
    for (const listener of [...(this.listeners.get(event.type) ?? [])]) listener(event);
    return true;
  }

  querySelectorAll(selector: string): FakeElement[] {
    const parts = selector.split(",").map((part) => part.trim());
    return this.allElements.filter((element) => parts.some((part) => element.matches(part)));
  }

  querySelector(selector: string): FakeElement | null {
    return this.querySelectorAll(selector)[0] ?? null;
  }
}

/** Parse tag/id/attributes from an HTML page into the fake DOM (enough for sidepanel.ts). */
export function parseHtmlIntoDocument(html: string, doc: FakeDocument): void {
  const tagPattern = /<(canvas|legend|input|select|textarea|button|span|p|div|section|h1|h2|h3|video|output|form|label|footer|main|header|option|details|a)\b([^>]*)>/gi;
  for (const match of html.matchAll(tagPattern)) {
    const tag = match[1]!;
    const attrs = match[2] ?? "";
    const element = tag === "video" ? new FakeVideo(tag) : new FakeElement(tag);
    const attrPattern = /([a-zA-Z0-9_-]+)(?:="([^"]*)")?/g;
    for (const attr of attrs.matchAll(attrPattern)) {
      const name = attr[1]!;
      const value = attr[2] ?? "";
      element.setAttribute(name, value);
    }
    doc.register(element);
  }
}
