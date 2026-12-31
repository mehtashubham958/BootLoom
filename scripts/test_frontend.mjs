import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");

test("Modular React UI components and sub-views exist cleanly", () => {
  const required = [
    "src/App.tsx",
    "src/components/CatalogTab.tsx",
    "src/components/UsbWorkspaceTab.tsx",
    "src/components/PostInstallAppsTab.tsx",
    "src/components/UnattendedConfigTab.tsx",
    "src/components/SysadminToolsTab.tsx",
    "src/components/AppModals.tsx",
    "src/components/modals/PersistenceModal.tsx",
    "src/components/modals/ThemeVaultQemuModals.tsx",
    "src/components/modals/InstallNetbootLocalModals.tsx",
    "src/components/unattended/AnswerFileWizard.tsx",
    "src/components/unattended/VentoyJsonEditor.tsx",
    "src/components/unattended/CloudInitWizard.tsx",
    "src/components/tools/VerifyFlashCard.tsx",
    "src/components/tools/FormatterWtgCard.tsx",
    "src/components/tools/MultiUsbSyncCloneCard.tsx",
    "src/components/tools/ProfilesVaultVlnkCard.tsx",
    "src/components/tools/RecoveryToolkitCard.tsx",
    "src/components/tools/HashAndTrueFlashCards.tsx",
  ];
  for (const rel of required) {
    assert.ok(fs.existsSync(path.join(root, rel)), `Missing modular component: ${rel}`);
  }
});

test("Persistence modal uses mode='dat' picker and VentoyJsonEditor includes DUD/allowlist/remove controls", () => {
  const persistSrc = fs.readFileSync(
    path.join(root, "src/components/modals/PersistenceModal.tsx"),
    "utf8"
  );
  assert.ok(persistSrc.includes('mode: "dat"'), "PersistenceModal must pass mode: 'dat' to pick_iso_file");
  assert.ok(persistSrc.includes("FAT32"), "PersistenceModal must surface FAT32 4GB cap warning");

  const vjsonSrc = fs.readFileSync(
    path.join(root, "src/components/unattended/VentoyJsonEditor.tsx"),
    "utf8"
  );
  assert.ok(vjsonSrc.includes("bootloom-usb-isos"), "VentoyJsonEditor must provide USB ISO datalist");
  assert.ok(vjsonSrc.includes("RemoveChip"), "VentoyJsonEditor must allow removing array entries");
  assert.ok(vjsonSrc.includes("Add DUD"), "VentoyJsonEditor must expose DUD plugin editor");
  assert.ok(vjsonSrc.includes("+Allow"), "VentoyJsonEditor must expose image_list editor");
});

test("FormatterWtgCard integrates Windows WIM edition inspector", () => {
  const fmtSrc = fs.readFileSync(
    path.join(root, "src/components/tools/FormatterWtgCard.tsx"),
    "utf8"
  );
  assert.ok(fmtSrc.includes("list_wim_editions_cmd"), "FormatterWtgCard must call list_wim_editions_cmd");
});
