import { expect, test, type Locator, type Page } from "@playwright/test";

const url = "/tests/e2e/brief.html";
const inspect = (page: Page) => page.evaluate(() => (window as unknown as {
  inspectBrief(): {requests: string[]; revision: number; intact: boolean};
}).inspectBrief());

test("a small shared PNG keeps a decodable workspace preview after the original is lost", async ({ page }) => {
  await page.goto(`${url}?small`);
  const select = async () => {
    const search = page.getByRole("searchbox", {name:"Search"});
    await search.fill("Screen 0");
    await search.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.locator("aside h3")).toHaveText("Screen 0");
  };
  await select();
  const image = page.getByAltText("Preview 0.0");
  const pixels = () => image.evaluate(async (img: HTMLImageElement) => {
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth;
    canvas.height = img.naturalHeight;
    const context = canvas.getContext("2d")!;
    context.drawImage(img, 0, 0);
    const data = context.getImageData(0, 0, canvas.width, canvas.height).data;
    return [canvas.width, canvas.height, data.filter((a, i) => i % 4 === 3 && a > 0).length];
  });
  await expect(image).toHaveAttribute("src", /^data:image\/png/);
  expect(await pixels()).toEqual([44, 32, 240]);
  await page.getByRole("button", { name: "Share original" }).click();
  await page.getByRole("button", { name: "Save", exact:true }).click();
  await expect(page.locator("[data-brief-revision]")).toHaveAttribute("data-brief-revision","2");
  await page.getByRole("button", {name:"Project contents"}).click();
  expect(await page.evaluate(() => (window as unknown as {loseOriginal(): boolean}).loseOriginal())).toBe(true);
  await page.getByRole("button", {name:/^Open brief:/}).click();
  await select();
  await expect(image).toHaveAttribute("src", /^data:image\/webp/);
  const [width, height, ink] = await pixels();
  expect([width, height]).toEqual([320, 180]);
  expect(ink).toBeGreaterThan(10);
  expect((await inspect(page)).requests.at(-1)).toMatch(/da001\/content$/);
  await expect(page.getByRole("button", {name:"Share original"})).toHaveCount(0);
});

test("large map timings and bounded rendering", async ({page}) => {
  console.log("browser", page.context().browser()?.version());
  const samples: Record<string, number[]> = { open: [], search: [], frame: [], map: [], filter: [] };
  for (let run = 0; run < 6; run++) {
    await page.goto(url);
    await expect(page.getByRole("heading", {name: "Synthetic portfolio"})).toBeVisible();
    const times = await page.evaluate(async () => {
      // Measure event through committed DOM and synchronous layout, excluding automation latency.
      async function change(selector: string, value: string, result: string) {
        const field = document.querySelector<HTMLInputElement | HTMLSelectElement>(selector)!;
        const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value")!.set!;
        const start = performance.now();
        setter.call(field, value);
        field.dispatchEvent(new Event(field instanceof HTMLInputElement ? "input" : "change", { bubbles: true }));
        await Promise.resolve();
        document.querySelector(result)!.getBoundingClientRect();
        return performance.now() - start;
      }
      const open = performance.getEntriesByName("opened")[0]!.duration;
      let search = 0;
      for (const q of ["S","Sc","Scr","Scre","Scree","Screen","Screen 2","Screen 29","Screen 299","Screen 2997"]) {
        search += await change("input[type=search]", q, "input[type=search] + div button");
      }
      document.querySelector<HTMLButtonElement>("input[type=search] + div button")!.click();
      await Promise.resolve();
      let frame = 0;
      for (let i=0; i<10; i++) {
        const f = 1 - i%2;
        frame += await change('select[aria-label="Screen state"]', String(f), `img[alt="Preview 2997.${f}"]`);
      }
      const start = performance.now();
      document.querySelector<HTMLButtonElement>('[data-brief-nav="map"]')!.click();
      await Promise.resolve();
      document.querySelector("[data-map-toolbar]")!.getBoundingClientRect();
      const map = performance.now() - start;
      let filter = 0;
      for (let i=0; i<10; i++) {
        filter += await change('[data-map-filter="status"]', i%2 ? "draft" : "approved", `[data-map-result="state-${i%2}"]`);
      }
      return {open, search, frame, map, filter};
    });
    if (run) for (const [k,v] of Object.entries(times)) samples[k]!.push(v);
    expect((await inspect(page)).requests.length).toBeLessThanOrEqual(11);
    await expect(page.locator("[data-map-result]")).toHaveCount(50);
  }
  for (const [name, values] of Object.entries(samples)) {
    console.log(name, values.map(v => v.toFixed(1)), "median ms", values.sort((a,b)=>a-b)[2]!.toFixed(1));
  }
});

async function reachable(locator: Locator) {
  await locator.scrollIntoViewIfNeeded();
  await expect(locator).toBeInViewport({ratio: 0.99});
  await expect(locator).toBeEnabled();
  expect(await locator.evaluate(el => (el as HTMLElement).tabIndex)).toBeGreaterThanOrEqual(0);
  expect(await locator.evaluate(el => {
    const box = el.getBoundingClientRect();
    return el.contains(document.elementFromPoint(box.x + box.width/2, box.y + box.height/2));
  })).toBe(true);
}

for (const zoom of [1.25, 1.5]) test.describe(`1280×720 at ${zoom*100}%`, () => {
  test.use({viewport:{width:Math.floor(1280/zoom),height:Math.floor(720/zoom)}, deviceScaleFactor:zoom});
  test("keyboard selection, frame, history, save, reopen and map", async ({page}) => {
    await page.goto(url);
    const search = page.getByRole("searchbox", {name:"Search"});
    const review = page.getByRole("button", {name:"Review", exact:true});
    const back = page.getByRole("button", {name:"Previous selection"});
    const save = page.getByRole("button", {name:"Save", exact:true});
    const checkWidths = async () => {
      expect(await page.locator("html, [data-brief-module], [data-brief-workspace-view], [role=tabpanel], [data-journeys], [data-brief-map]").evaluateAll(
        nodes => nodes.filter(el => el.scrollWidth > el.clientWidth + 1).map(el => el.outerHTML.slice(0,100)),
      )).toEqual([]);
    };
    const choose = async (id: number) => {
      await reachable(search);
      await search.fill(`Screen ${id}`);
      await search.press("ArrowDown");
      const target = page.getByRole("button", {name:`Screen ${id}`, exact:true});
      await expect(target).toBeFocused();
      await reachable(target);
      await page.keyboard.press("Enter");
      await expect(page.locator("aside h3")).toHaveText(`Screen ${id}`);
      await expect(page.locator("aside h3")).toBeFocused();
    };
    await choose(2997);
    const frames = page.getByRole("combobox",{name:"Screen state"});
    await reachable(frames);
    await frames.press("End");
    await expect(page.getByAltText("Preview 2997.1")).toBeVisible();
    await reachable(review);
    await review.press("Enter");
    await checkWidths();
    const note = page.getByRole("textbox");
    await page.keyboard.press("Tab");
    await expect(note).toBeFocused();
    await reachable(note);
    await page.keyboard.type("Keep this change");
    await choose(2996);
    await reachable(back);
    await back.press("Enter");
    await expect(page.getByRole("textbox")).toHaveValue("Keep this change");
    await expect(frames).toHaveValue("1");
    await reachable(save);
    await save.press("Enter");
    await expect(page.locator("[data-brief-revision]")).toHaveAttribute("data-brief-revision","2");
    expect(await inspect(page)).toMatchObject({intact:true,revision:2});
    const contents = page.getByRole("button",{name:"Project contents"});
    await reachable(contents);
    await contents.press("Enter");
    await page.getByRole("button",{name:/^Open brief:/}).press("Enter");
    await choose(2997);
    await review.press("Enter");
    await expect(page.getByRole("textbox")).toHaveValue("Keep this change");
    await page.getByRole("tab",{name:"User journeys"}).press("ArrowDown");
    await expect(page.getByRole("tab",{name:"Functional map"})).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(search).toBeFocused();
    await search.fill("Screen 2997");
    await search.press("ArrowDown");
    await expect(page.locator("[data-map-result]")).toBeFocused();
    await reachable(page.locator("[data-map-result]"));
    await checkWidths();
    await page.keyboard.press("Escape");
    await expect(search).toBeFocused();
    await expect(page.locator("[data-map-result]")).toHaveCount(0);
    await search.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.locator("[data-brief-map] aside")).toBeFocused();
    await expect(page.locator("[data-map-breadcrumb]").last()).toHaveText("Screen 2997");
    await checkWidths();
    const up = page.getByRole("button",{name:"Up one level"});
    await reachable(up);
    await up.press("Enter");
    await expect(page.locator("[data-map-breadcrumb]").last()).toHaveText("Checkout path");
    await checkWidths();
    expect((await inspect(page)).requests).toEqual(["screen-1194","screen-1195","screen-1192","screen-1195","screen-1194"]);
    await page.getByRole("tab",{name:"Functional map"}).press("ArrowUp");
    const graph = page.getByRole("button",{name:"Flow graph"});
    await reachable(graph);
    await graph.press("Enter");
    await checkWidths();
    const node = page.locator('.react-flow__node[data-id="state-2996"]');
    await expect(node).toBeVisible();
    await node.press("Enter");
    await expect(page.locator("aside h3")).toHaveText("Screen 2996");
    await expect(page.locator("aside h3")).toBeFocused();
    await back.press("Enter");
    await expect(page.locator("aside h3")).toHaveText("Screen 2997");
    await page.getByRole("button",{name:"All branches"}).press("Enter");
    await expect(page.locator('[data-map-node-id="state-2997"]')).toHaveAttribute("data-map-node-selected","true");
    expect(await page.locator("[data-map-node-id]").count()).toBeLessThanOrEqual(70);
  });
});
