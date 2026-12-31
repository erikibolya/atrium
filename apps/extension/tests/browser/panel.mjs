// A Chromium side panel is a separate CDP target, outside Playwright's tab
// collection. Attach to this exact panel so the specimen stays the active tab.
export async function connectPanel(cdp, url) {
  const isPanel = item => item.type === "page" && item.url === url;
  await cdp.send("Target.setDiscoverTargets", { discover: true });
  const { promise, resolve, reject } = Promise.withResolvers();
  const check = ({ targetInfo }) => { if (isPanel(targetInfo)) resolve(targetInfo); };
  cdp.on("Target.targetCreated", check);
  cdp.on("Target.targetInfoChanged", check);
  const timeout = setTimeout(() => reject(new Error("Toolbar did not open the panel")), 10_000);
  const target = await Promise.race([
    promise,
    cdp.send("Target.getTargets").then(({ targetInfos }) => targetInfos.find(isPanel) ?? promise),
  ]).finally(() => {
    clearTimeout(timeout);
    cdp.off("Target.targetCreated", check);
    cdp.off("Target.targetInfoChanged", check);
  });
  let loaded;
  const { send } = await attachTarget(cdp, target.targetId, reply => {
    if (reply.method === "Page.loadEventFired") loaded?.();
  });
  return panelControls(send, callback => { loaded = callback; });
}

export async function attachTarget(cdp, targetId, onEvent) {
  const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: false });
  let sequence = 0;
  const pending = new Map();
  const receive = event => {
    if (event.sessionId !== sessionId) return;
    const reply = JSON.parse(event.message);
    if (reply.method) onEvent(reply);
    pending.get(reply.id)?.(reply);
  };
  cdp.on("Target.receivedMessageFromTarget", receive);
  async function send(method, params = {}) {
    const id = ++sequence;
    let timer;
    const acknowledged = new Promise((ok, fail) => {
      pending.set(id, ok);
      timer = setTimeout(() => fail(new Error(`CDP timeout: ${method}`)), 15_000);
    });
    try {
      const [, reply] = await Promise.all([
        cdp.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id, method, params }) }),
        acknowledged,
      ]);
      if (reply.error) throw new Error(`CDP ${method}: ${reply.error.message}`);
      return reply.result;
    } finally {
      clearTimeout(timer);
      pending.delete(id);
    }
  }
  async function detach() {
    cdp.off("Target.receivedMessageFromTarget", receive);
    await cdp.send("Target.detachFromTarget", { sessionId });
  }
  return { send, detach };
}

function panelControls(send, onLoad) {
  async function execute(expression) {
    const { result, exceptionDetails } = await send("Runtime.evaluate", {
      expression, awaitPromise: true, returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? "Panel evaluation failed");
    return result.value;
  }
  const evaluate = (fn, value) => execute(`(${fn})(${JSON.stringify(value)})`);
  async function waitFor(fn, value) {
    const until = async (predicate, value) => {
      const end = performance.now() + 10_000;
      while (performance.now() < end) {
        if (await predicate(value)) return true;
        await new Promise(resolve => setTimeout(resolve, 40));
      }
      return false;
    };
    const result = await execute(`(${until})(${fn},${JSON.stringify(value)})`);
    if (!result) throw new Error(`Panel did not satisfy ${fn}${typeof value === "string" && value.startsWith("#") ? `: ${value}` : ""}`);
  }
  async function click(selector) {
    const pos = await evaluate(async sel => {
      // The panel may still be opening when its video becomes playable.
      // Recheck the rendered hit target through layout changes. Never retry
      // the mouse gesture itself: a second click could confirm a discard.
      const deadline = performance.now() + 10_000;
      let previous;
      do {
        const el = document.querySelector(sel);
        if (el && !el.disabled) {
          el.scrollIntoView({ block: "center", behavior: "instant" });
          const rect = el.getBoundingClientRect();
          const x = rect.x + rect.width / 2;
          const y = rect.y + rect.height / 2;
          if (rect.width && rect.height && el.contains(document.elementFromPoint(x, y))) {
            if (previous?.el === el && previous.x === x && previous.y === y) return { x, y };
            previous = { el, x, y };
          } else previous = undefined;
        } else previous = undefined;
        await new Promise(resolve => requestAnimationFrame(resolve));
      } while (performance.now() < deadline);
      throw new Error(`Inaccessible control: ${sel} in ${innerWidth}×${innerHeight}`);
    }, selector);
    for (const type of ["mousePressed", "mouseReleased"]) {
      await send("Input.dispatchMouseEvent", { ...pos, type, button: "left", clickCount: 1 });
    }
  }
  async function fill(selector, text) {
    await click(selector);
    await evaluate(sel => document.querySelector(sel).select(), selector);
    await send("Input.insertText", { text });
    await evaluate(sel => document.querySelector(sel).blur(), selector);
  }
  async function reload() {
    await send("Page.enable");
    const { promise, resolve, reject } = Promise.withResolvers();
    onLoad(resolve);
    const timeout = setTimeout(() => reject(new Error("Panel reload timed out")), 10_000);
    try {
      await Promise.all([send("Page.reload"), promise]);
      await waitFor(() => document.getElementById("tab-context")?.textContent.includes("Sample checkout"));
    } finally {
      onLoad(undefined);
      clearTimeout(timeout);
    }
  }
  const text = sel => evaluate(s => document.querySelector(s).textContent, sel);
  return { evaluate, waitFor, click, fill, reload, text, send };
}
