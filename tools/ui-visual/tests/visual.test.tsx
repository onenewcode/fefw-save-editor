import { test } from "nsh/test";
import { labels, openVisual, shot, snap, visualSuffix, workspaceAction } from "./support";

const domains = [
  ["units", "units"],
  ["convoy", "convoy"],
  ["economy", "resources"],
  ["supports", "supports"],
  ["flags", "flags"],
] as const;

const unitSections = ["profile", "inventory", "skills"] as const;

test(`cold start ${visualSuffix}`, async () => {
  const app = await openVisual({ fixture: "studio", cold: true });
  await app.waitFor(`text:${labels.rosterHeading}`);
  await snap(app, shot("startup"));
}, 90_000);

test(`workbench ${visualSuffix}`, async () => {
  const app = await openVisual({ fixture: "rich" });
  await app.waitFor(`text:${labels.rosterHeading}`);
  for (const [domain, heading] of domains) {
    await app.press(`id:nav-domain-${domain} >> role:button`);
    await app.waitFor(`text:${labels.domainHeadings[heading]}`);
    await snap(app, shot(heading));
    if (domain === "units") {
      for (const section of unitSections) {
        await app.press(`id:unit-section-tab-${section} >> role:tab`);
        await app.waitUntil(
          () => app.accessibility(`id:unit-section-tab-${section} >> role:tab`)?.selected === true,
        );
        await snap(app, shot(`units-${section}`));
      }
      await app.press("id:unit-section-tab-profile >> role:tab");
    }
  }

  await workspaceAction(app, "History");
  await app.waitFor("id:history-versions");
  await app.press("role:button[/#2 · /]");
  await app.press(`role:button[${labels.compare}]`);
  await app.waitFor("id:history-comparison-rows");
  await snap(app, shot("history-comparison"));

  await workspaceAction(app, "File details");
  await app.waitFor("id:inspector-sheet >> id:file-details-content");
  await snap(app, shot("file-details"));
  await app.press("id:inspector-sheet-close >> role:button");
  await app.waitFor("id:inspector-sheet", { state: "gone" });

  await workspaceAction(app, "Settings");
  await app.waitFor("id:settings-panel");
  await snap(app, shot("settings"));
  await app.keyboard.press("escape");
  await app.waitFor("id:settings-panel", { state: "gone" });
}, 180_000);
