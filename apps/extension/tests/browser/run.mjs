import { capture } from "./capture.mjs";
import { withBrowser } from "./chromium.mjs";
import { exportDrafts } from "./downloads.mjs";
import { intake } from "./intake.mjs";
import { withServer } from "./server.mjs";

function run(credentials) {
  return withBrowser(async browser => {
    const drafts = await capture(browser);
    await exportDrafts(browser, drafts);
    if (credentials) await intake(browser, credentials, drafts);
  });
}

if (process.argv.length === 2) await withServer("all-attach-receipt", data => run({ ...data, attachReceipt: true }));
else if (process.argv.length === 3 && process.argv[2] === "--existing-task") await withServer("all-existing-task", run);
else if (process.argv.length === 3 && process.argv[2] === "--offline") await run();
else throw new Error("Usage: node tests/browser/run.mjs [--offline|--existing-task]");
