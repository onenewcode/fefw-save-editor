import { expect, test } from "nsh/test";
import {
  copySource,
  labels,
  openVisual,
  shot,
  snap,
  visualSuffix,
  workspaceAction,
} from "./support";

const domains = [
  ["units", "units"],
  ["convoy", "convoy"],
  ["economy", "resources"],
  ["supports", "supports"],
  ["flags", "flags"],
] as const;

const unitSections = ["profile", "inventory", "skills"] as const;

test(`real save copy ${visualSuffix}`, async () => {
  const saveDir = copySource();
  if (!saveDir) {
    throw new Error("The copy script requires FEFW_VISUAL_COPY_DIR=/path/to/saves");
  }
  const app = await openVisual({ fixture: "copy", saveDir });
  await app.waitFor("id:workspace-slot-select >> role:combobox");
  await snap(app, shot("copied-workbench"));

  await app.press("id:workspace-slot-select >> role:combobox");
  await app.waitFor("role:listbox");
  let editableOption: number | null = null;
  for (let index = 0; index < app.count("role:option"); index += 1) {
    const option = app.accessibility(`role:option >> nth=${index}`);
    if (option?.label && !option.disabled && !option.label.endsWith(` · ${labels.readOnly}`)) {
      editableOption = index;
      break;
    }
  }
  if (editableOption === null) {
    throw new Error("Copy coverage requires at least one editable save slot");
  }
  await app.press(`role:option >> nth=${editableOption}`);
  await app.waitFor("role:listbox", { state: "gone" });
  await app.waitFor(`label:${labels.level}`);
  const originalLevel = app.value(`label:${labels.level}`);
  if (originalLevel === null) {
    throw new Error("Copy coverage requires a save with at least one editable unit");
  }

  for (const [domain, heading] of domains) {
    await app.press(`id:nav-domain-${domain} >> role:button`);
    await app.waitFor(`text:${labels.domainHeadings[heading]}`);
    await snap(app, shot(`copied-${heading}`));
    if (domain === "units") {
      for (const section of unitSections) {
        await app.press(`id:unit-section-tab-${section} >> role:tab`);
        await app.waitUntil(
          () => app.accessibility(`id:unit-section-tab-${section} >> role:tab`)?.selected === true,
        );
        await snap(app, shot(`copied-units-${section}`));
      }
      await app.press("id:unit-section-tab-profile >> role:tab");
    }
  }

  await app.press("id:nav-domain-units >> role:button");
  await app.press("id:unit-section-tab-profile >> role:tab");
  await app.clear(`label:${labels.level}`);
  await app.type(`label:${labels.level}`, "999");
  await app.submit(`label:${labels.level}`);
  expect(app.value(`label:${labels.level}`)).toBe("999");
  await snap(app, shot("copied-draft"));
  expect(app.enabled("id:workspace-save >> role:button")).toBe(false);
  await app.clear(`label:${labels.level}`);
  await app.type(`label:${labels.level}`, originalLevel);
  await app.submit(`label:${labels.level}`);
  expect(app.value(`label:${labels.level}`)).toBe(originalLevel);
  await app.waitFor("id:commit-dock", { state: "gone" });

  await workspaceAction(app, "File details");
  await app.waitFor("id:inspector-sheet >> id:file-details-content");
  await snap(app, shot("copied-file-details"));
  await app.press("id:inspector-sheet-close >> role:button");
  await app.waitFor("id:inspector-sheet", { state: "gone" });

  await workspaceAction(app, "History");
  await app.waitFor("id:history-versions");
  await snap(app, shot("copied-history"));
}, 180_000);
