import { expect, open, type App } from "nsh/test";
import { randomUUID } from "crypto";
import { join } from "path";
import process from "process";
import { fileURLToPath } from "url";

const translations = {
  "en-US": {
    rosterHeading: "Character Roster",
    filesRegistry: "Workspace Files Registry",
    domainHeadings: {
      units: "Character Roster",
      convoy: "Storage Warehouse Operations",
      resources: "Treasury & Game Currencies",
      supports: "Relationship Matrix Operations",
      flags: "Flag Registry Explorer",
    },
    level: "Level",
    blockedSaveHint: "/1 pending input.*apply or discard inputs first/",
    pendingFields: "/Modified fields/",
    edit: "Edit",
    inventoryAdd: "Add",
    apply: "Apply",
    preview: "Preview",
    previewReady: "/Ready to submit/",
    previewRejected: "/no slot was changed/",
    actions: "Actions",
    materials: "Materials & Supplies",
    batchMaterials: "Batch Materials…",
    batchMaterialsTitle: "Batch Set Held Stacks",
    clear: "Clear",
    clearConfirm: "Clear Convoy Slot?",
    delete: "Delete…",
    deleteConfirm: "Confirm delete",
    compare: "Compare",
    closeConfirm: "Discard Unsaved Changes?",
    changeFolderConfirm: "Change Save Folder?",
    readOnly: "Read only",
    cancel: "Cancel",
  },
  "zh-CN": {
    rosterHeading: "角色阵容",
    filesRegistry: "工作区文件清单",
    domainHeadings: {
      units: "角色阵容",
      convoy: "仓库操作与统计",
      resources: "财政国库与游戏代币",
      supports: "羁绊关系矩阵操作",
      flags: "全局标记检索器",
    },
    level: "等级",
    blockedSaveHint: "/1 项未确认输入.*请先确认或取消输入/",
    pendingFields: "/已修改字段/",
    edit: "编辑",
    inventoryAdd: "添加",
    apply: "应用",
    preview: "预览",
    previewReady: "/已就绪/",
    previewRejected: "/未更改任何槽位/",
    actions: "操作",
    materials: "材料与物资",
    batchMaterials: "批量调整材料…",
    batchMaterialsTitle: "批量设置已持有堆叠数量",
    clear: "清空",
    clearConfirm: "确认清空仓库槽位？",
    delete: "删除…",
    deleteConfirm: "确认删除",
    compare: "比较",
    closeConfirm: "放弃未保存的变更？",
    changeFolderConfirm: "更换存档目录？",
    readOnly: "只读",
    cancel: "取消",
  },
  "ja-JP": {
    rosterHeading: "ユニット一覧",
    filesRegistry: "ワークスペースファイル一覧",
    domainHeadings: {
      units: "ユニット一覧",
      convoy: "輸送隊倉庫の操作と統計",
      resources: "財政・ゲーム内通貨",
      supports: "支援関係マトリクス操作",
      flags: "フラグ登録簿",
    },
    level: "レベル",
    blockedSaveHint: "/1 件の未確定入力.*先に確定または取り消してください/",
    pendingFields: "/変更フィールド/",
    edit: "編集",
    inventoryAdd: "追加",
    apply: "適用",
    preview: "プレビュー",
    previewReady: "/適用できます/",
    previewRejected: "/スロットは変更されていません/",
    actions: "操作",
    materials: "素材と物資",
    batchMaterials: "素材一括設定…",
    batchMaterialsTitle: "所持スタック数量を一括設定",
    clear: "空にする",
    clearConfirm: "倉庫スロットを空にしますか？",
    delete: "削除…",
    deleteConfirm: "削除を確定",
    compare: "比較",
    closeConfirm: "未保存の変更を破棄しますか？",
    changeFolderConfirm: "セーブフォルダーを変更しますか？",
    readOnly: "読み取り専用",
    cancel: "キャンセル",
  },
} as const;

export type VisualLanguage = keyof typeof translations;
export type VisualTheme = "light" | "dark" | "system";

function language(): VisualLanguage {
  const value = process.env.FEFW_VISUAL_LANG ?? "zh-CN";
  if (!(value in translations)) {
    throw new Error(`FEFW_VISUAL_LANG must be en-US, zh-CN or ja-JP; got ${value}`);
  }
  return value as VisualLanguage;
}

function theme(): VisualTheme {
  const value = process.env.FEFW_VISUAL_THEME ?? "system";
  if (value !== "light" && value !== "dark" && value !== "system") {
    throw new Error(`FEFW_VISUAL_THEME must be light, dark or system; got ${value}`);
  }
  return value;
}

function dimension(name: string, fallback: number): number {
  const raw = process.env[name];
  if (raw === undefined) return fallback;
  const value = Number(raw);
  if (!Number.isInteger(value) || value <= 0) {
    throw new Error(`${name} must be a positive integer; got ${raw}`);
  }
  return value;
}

export const visual = {
  lang: language(),
  theme: theme(),
  width: dimension("FEFW_VISUAL_WIDTH", 1180),
  height: dimension("FEFW_VISUAL_HEIGHT", 740),
};

export const labels = translations[visual.lang];
export const visualSuffix = `${visual.lang}-${visual.theme}-${visual.width}x${visual.height}`;
export const shot = (name: string): string => `${name}-${visualSuffix}`;

export const outputDirectory =
  process.env.FEFW_VISUAL_OUTPUT_DIR ??
  fileURLToPath(new URL(`../.cache/ui-snap/direct/${randomUUID()}/`, sourceFileUrl(import.meta.url)));

function sourceFileUrl(moduleUrl: string): string {
  let value = moduleUrl.replace(/^asset:/, "file:");
  if (/^[A-Za-z]:\\/.test(value)) {
    value = `file:///${value.slice(0, 2)}${encodeRawPath(value.slice(2))}`;
  } else if (/^[A-Za-z]:\//.test(value)) {
    value = `file:///${value}`;
  } else if (value.startsWith("\\\\")) {
    value = `file://${encodeRawPath(value.slice(2))}`;
  }
  const source = new URL(value);
  if (source.protocol !== "file:") {
    throw new Error(`Visual screenshots require a native source file URL: ${moduleUrl}`);
  }
  return source.href;
}

function encodeRawPath(path: string): string {
  return path
    .replace(/\\/g, "/")
    .split("/")
    .map((segment) => encodeURIComponent(segment))
    .join("/");
}

interface VisualOptions {
  fixture?: string;
  lang?: VisualLanguage;
  theme?: VisualTheme;
  width?: number;
  height?: number;
  saveDir?: string;
  cold?: boolean;
}

type NativeDialogHandler = Parameters<App["onDialog"]>[0];
type NativeDialog = Parameters<NativeDialogHandler>[0];

export async function openVisual(options: VisualOptions = {}): Promise<App> {
  const width = options.width ?? visual.width;
  const height = options.height ?? visual.height;
  const selectedTheme = options.theme ?? visual.theme;
  const app = await open("../App.tsx", {
    width,
    height,
    ...(options.cold
      ? {}
      : { colorScheme: selectedTheme === "dark" ? "dark" : "light" }),
    host: {
      params: {
        fixture: options.fixture ?? "studio",
        lang: options.lang ?? visual.lang,
        theme: selectedTheme,
        saveDir: options.saveDir,
        screenshotDir: outputDirectory,
      },
    },
  });
  await app.waitUntil(
    () => app.shows("id:app-root") || app.shows("id:visual-fixture-error"),
    { timeout: 30_000 },
  );
  if (app.shows("id:visual-fixture-error")) {
    throw new Error(app.texts().join("\n"));
  }
  await app.waitFor("id:app-root");
  const windows = app.windowIds();
  if (windows.length !== 1 || windows[0] !== "main") {
    throw new Error(`Expected one editor window named main; found ${JSON.stringify(windows)}`);
  }
  if (!options.cold) {
    await app.setViewport(width, height);
  }
  return app;
}

export async function snap(app: App, name: string): Promise<void> {
  if (!/^[A-Za-z0-9_-]+$/.test(name)) {
    throw new Error("Screenshot names may contain only letters, digits, '-' and '_'");
  }
  await app.screenshot(join(outputDirectory, `${name}.png`));
}

export async function workspaceAction(
  app: App,
  name: "History" | "Files" | "Settings" | "File details",
): Promise<void> {
  if (name === "File details") {
    await app.press("id:nav-files >> role:button");
    await app.waitFor("id:file-details-action");
    await app.press("id:file-details-action >> role:button");
    return;
  }
  if (name === "Settings") {
    await app.press("id:open-settings >> role:button");
    return;
  }
  await app.press(`id:nav-${name.toLowerCase()} >> role:button`);
}

export async function captureConfirmation(
  app: App,
  title: string,
  name: string,
  openConfirmation: () => Promise<unknown>,
  answer = labels.cancel,
): Promise<void> {
  let captured = false;
  const capture = async (dialog: NativeDialog): Promise<string> => {
    expect(dialog.title).toBe(title);
    expect(dialog.buttons.includes(answer)).toBe(true);
    await snap(app, name);
    captured = true;
    return answer;
  };
  app.onDialog(capture as unknown as NativeDialogHandler);
  await openConfirmation();
  expect(captured).toBe(true);
  app.onDialog((dialog) => {
    throw new Error(`Unexpected native confirmation: ${dialog.title}`);
  });
}

export const copySource = (): string | null => process.env.FEFW_VISUAL_COPY_DIR || null;
