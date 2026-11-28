import { expect, test } from "nsh/test";
import { openVisual, shot, snap, visual, visualSuffix, workspaceAction } from "./support";

const appearanceLabels = {
  "en-US": { light: "Light", dark: "Dark", system: "System" },
  "zh-CN": { light: "浅色", dark: "深色", system: "跟随系统" },
  "ja-JP": { light: "ライト", dark: "ダーク", system: "システム準拠" },
};

test(`native preferences ${visualSuffix}`, async () => {
  const app = await openVisual({ fixture: "catalog" });
  await app.waitFor("id:workspace-slot-select >> role:combobox");
  await app.press("id:workspace-slot-select >> role:combobox");
  await app.waitFor("role:listbox");
  await snap(app, shot("preferences-slot-popup"));
  await app.keyboard.press("escape");
  await app.waitFor("role:listbox", { state: "gone" });
  await app.waitFor("id:open-settings");
  await workspaceAction(app, "Settings");
  await app.waitFor("id:settings-panel");
  expect(app.shows("id:settings-appearance >> role:combobox")).toBe(true);
  expect(app.shows("id:settings-language >> role:combobox")).toBe(true);
  expect(app.shows("role:link")).toBe(true);

  for (const mode of ["light", "dark", "system"] as const) {
    const label = appearanceLabels[visual.lang][mode];
    await app.press("id:settings-appearance >> role:combobox");
    await app.waitFor("role:listbox");
    await app.press(`role:option[${label}]`);
    await app.waitFor(`id:settings-appearance >> text:${label}`);
    await snap(app, shot(`preferences-${mode}`));
    await app.press("id:settings-appearance >> role:combobox");
    await app.waitFor("role:listbox");
    expect(app.accessibility(`role:option[${label}]`)?.selected).toBe(true);
    await snap(app, shot(`preferences-appearance-popup-${mode}`));
    await app.keyboard.press("escape");
    await app.waitFor("role:listbox", { state: "gone" });
    expect(app.shows("id:settings-panel")).toBe(true);
  }

  await app.press("id:settings-language >> role:combobox");
  await app.waitFor("role:listbox");
  await snap(app, shot("preferences-language-popup"));
  await app.keyboard.press("escape");
  await app.waitFor("role:listbox", { state: "gone" });
  expect(app.shows("id:settings-panel")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:settings-panel", { state: "gone" });
}, 90_000);
