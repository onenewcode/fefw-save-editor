import { expect, test } from "nsh/test";
import { captureConfirmation, labels, openVisual, shot, snap, workspaceAction } from "./support";

test("slot popup, read-only file and archive navigation", async () => {
  const app = await openVisual();
  await app.waitFor(`text:${labels.rosterHeading}`);
  await app.press("id:workspace-slot-select >> role:combobox");
  await app.waitFor("role:listbox");
  expect(app.shows("role:option[/Read_Only/]")).toBe(true);
  await snap(app, shot("slot-popup"));
  await app.press("role:option[/Read_Only/]");
  await app.waitFor("id:workspace-canvas >> id:file-details-content");
  await snap(app, shot("read-only-slot"));
  await app.press("id:workspace-slot-select >> role:combobox");
  await app.press("role:option[/^Auto/]");
  await app.waitFor(`text:${labels.rosterHeading}`);
  await workspaceAction(app, "History");
  await app.waitFor("id:history-versions");
  await snap(app, shot("history-navigation"));
  await workspaceAction(app, "Files");
  await app.waitFor(`text:${labels.filesRegistry}`);
  await snap(app, shot("files-navigation"));
}, 90_000);

test("invalid draft, save tooltip and dirty confirmations", async () => {
  const app = await openVisual();
  await app.waitFor(`label:${labels.level}`);
  await app.clear(`label:${labels.level}`);
  await app.type(`label:${labels.level}`, "999");
  await app.keyboard.press("return");
  await app.waitFor("id:commit-dock");
  expect(app.value(`label:${labels.level}`)).toBe("999");
  expect(app.enabled("id:workspace-save >> role:button")).toBe(false);
  await snap(app, shot("invalid-level-draft"));
  await captureConfirmation(
    app,
    labels.closeConfirm,
    shot("dirty-window-close-confirmation"),
    () => app.window("main").pressClose(),
  );
  expect(app.windowIds()).toEqual(["main"]);
  expect(app.value(`label:${labels.level}`)).toBe("999");
  expect(app.shows(`text:${labels.blockedSaveHint}`)).toBe(false);
  await app.hover("id:workspace-save");
  await app.waitFor(`text:${labels.blockedSaveHint}`);
  await snap(app, shot("save-blocked-tooltip"));
  await app.keyboard.press("tab");
  await snap(app, shot("keyboard-focus-ring"));
  await captureConfirmation(
    app,
    labels.changeFolderConfirm,
    shot("dirty-folder-confirmation"),
    () => app.press("id:workspace-open-folder >> role:button"),
  );
  expect(app.value(`label:${labels.level}`)).toBe("999");
  await app.clear(`label:${labels.level}`);
  expect(app.value(`label:${labels.level}`)).toBe("");
  await app.type(`label:${labels.level}`, "42");
  expect(app.value(`label:${labels.level}`)).toBe("42");
  await app.submit(`label:${labels.level}`);
  await app.waitUntil(() => app.enabled("id:workspace-save >> role:button"));
  await app.press("id:nav-changes-count >> role:button");
  await app.waitFor(`text:${labels.pendingFields}`);
  await snap(app, shot("pending-level-diff"));
}, 120_000);

test("catalog pickers with keyboard highlights and previews", async () => {
  const app = await openVisual({ fixture: "catalog" });
  await app.press("id:unit-section-tab-skills >> role:tab");
  await app.waitFor("id:unit-skills-arts");
  await app.press(`id:unit-skills-arts >> role:button[${labels.edit}] >> nth=0`);
  await app.waitFor("id:catalog-search");
  await app.type("id:catalog-search", "Battle");
  await app.waitFor("id:skill-option-0");
  await app.keyboard.press("down");
  expect(app.accessibility("id:skill-option-0")?.selected).toBe(false);
  await snap(app, shot("skill-search-highlight"));
  await app.clear("id:catalog-search");
  await app.type("id:catalog-search", "0x61294D78");
  await app.waitFor("id:skill-option-0");
  expect(app.count("role:option")).toBe(1);
  await app.keyboard.press("down");
  await app.keyboard.press("return");
  await app.waitFor("id:catalog-description");
  expect(app.enabled(`role:button[/^${labels.apply}/]`)).toBe(false);
  await snap(app, shot("skill-unavailable-candidate"));
  await app.keyboard.press("escape");
  await app.waitFor("id:catalog-search", { state: "gone" });
  await app.press("id:unit-section-tab-inventory >> role:tab");
  await app.waitFor("id:unit-inventory-slot-3");
  await app.press(`id:unit-inventory-slot-3 >> role:button[${labels.inventoryAdd}]`);
  await app.waitFor("id:catalog-search");
  await app.type("id:catalog-search", "Sword");
  await app.waitFor("id:item-option-0");
  await app.waitFor("role:option[/0x36753534/]");
  await app.waitFor("role:option[/0x36753537/]");
  await app.keyboard.press("down");
  expect(app.accessibility("id:item-option-0")?.selected).toBe(false);
  await snap(app, shot("item-search-highlight"));
  await app.keyboard.press("return");
  await app.waitUntil(() => app.accessibility("id:item-option-0")?.selected === true);
  await app.waitFor(`role:button[/^${labels.apply}/]`);
  expect(app.enabled(`role:button[/^${labels.apply}/]`)).toBe(true);
  await snap(app, shot("item-candidate-preview"));
  await app.keyboard.press("escape");
}, 120_000);

test("convoy previews and history confirmations", async () => {
  const app = await openVisual({ fixture: "rich" });
  await app.press("id:nav-domain-convoy >> role:button");
  await app.waitFor(`text:${labels.domainHeadings.convoy}`);
  await app.press("role:button[/^#1 /]");
  await app.press(`role:button[${labels.preview}]`);
  await app.waitUntil(
    () =>
      app.shows(`text:${labels.previewRejected}`) ||
      app.shows(`text:${labels.previewReady}`),
  );
  await snap(app, shot("convoy-regular-preview"));
  await app.keyboard.press("escape");
  await app.press(`role:radio[${labels.materials}]`);
  await app.waitFor("role:button[/^#1000 /]");
  await snap(app, shot("convoy-stack-rows"));
  expect(app.layout("text:#1000")?.height).toBeLessThanOrEqual(20);
  expect(app.layout("text:12 / 999")?.height).toBeLessThanOrEqual(20);
  await app.press(`role:button[${labels.actions}] >> nth=0`);
  await app.waitFor("role:menu");
  await captureConfirmation(
    app,
    labels.clearConfirm,
    shot("convoy-clear-confirmation"),
    () => app.press(`role:menu >> role:menuitem[${labels.clear}]`),
  );
  await app.press("role:button[/^#1000 /]");
  await app.press(`role:button[${labels.preview}]`);
  await app.waitFor(`text:${labels.previewReady}`);
  await snap(app, shot("convoy-stack-preview"));
  await app.keyboard.press("escape");
  await app.press(`role:button[${labels.batchMaterials}]`);
  await app.waitFor(`role:dialog[${labels.batchMaterialsTitle}]`);
  await snap(app, shot("convoy-batch-stacks"));
  await app.keyboard.press("escape");

  await workspaceAction(app, "History");
  await app.waitFor("id:history-versions");
  await app.press("role:button[/#2 · /]");
  expect(app.enabled(`role:button[${labels.delete}]`)).toBe(true);
  await snap(app, shot("history-selected-version"));
  await captureConfirmation(
    app,
    labels.deleteConfirm,
    shot("history-delete-confirmation"),
    () => app.press(`role:button[${labels.delete}]`),
  );
  expect(app.shows("role:button[/#2 · /]")).toBe(true);
  await app.press(`role:button[${labels.compare}]`);
  await app.waitFor("id:history-comparison-rows");
  await snap(app, shot("history-comparison"));
}, 150_000);
