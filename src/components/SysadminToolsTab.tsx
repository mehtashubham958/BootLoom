import type { BootLoomProfile, DriveInfo, SelectedLivePkg } from "../types";
import { FormatterWtgCard } from "./tools/FormatterWtgCard";
import { HashAndTrueFlashCards } from "./tools/HashAndTrueFlashCards";
import { MultiUsbSyncCloneCard } from "./tools/MultiUsbSyncCloneCard";
import { ProfilesVaultCard, VirtualLinkCard } from "./tools/ProfilesVaultVlnkCard";
import { RecoveryToolkitCard } from "./tools/RecoveryToolkitCard";
import { VerifyFlashCard } from "./tools/VerifyFlashCard";

interface Props {
  drives: DriveInfo[];
  selectedDrive: DriveInfo | null;
  selectedAppIds: string[];
  selectedLivePkgs: SelectedLivePkg[];
  linuxPm: string;
  onApplyProfile: (profile: BootLoomProfile) => void;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}

export function SysadminToolsTab({
  drives,
  selectedDrive,
  selectedAppIds,
  selectedLivePkgs,
  linuxPm,
  onApplyProfile,
  onTransferBusy,
  onStatus,
}: Props) {
  const usbRoot = selectedDrive?.mountpoints[0] || "";

  return (
    <div className="tab-container">
      <div className="tools-grid-2x2">
        <VerifyFlashCard
          usbRoot={usbRoot}
          onTransferBusy={onTransferBusy}
          onStatus={onStatus}
        />

        <FormatterWtgCard
          selectedDrive={selectedDrive}
          usbRoot={usbRoot}
          onTransferBusy={onTransferBusy}
          onStatus={onStatus}
        />
      </div>

      <div className="tools-grid-2x2">
        <MultiUsbSyncCloneCard
          drives={drives}
          usbRoot={usbRoot}
          onTransferBusy={onTransferBusy}
          onStatus={onStatus}
        />

        <ProfilesVaultCard
          usbRoot={usbRoot}
          selectedAppIds={selectedAppIds}
          selectedLivePkgs={selectedLivePkgs}
          linuxPm={linuxPm}
          onApplyProfile={onApplyProfile}
          onTransferBusy={onTransferBusy}
          onStatus={onStatus}
        />

        <VirtualLinkCard
          usbRoot={usbRoot}
          onTransferBusy={onTransferBusy}
          onStatus={onStatus}
        />

        <RecoveryToolkitCard onStatus={onStatus} />
      </div>

      <div className="tools-grid-2x2">
        <HashAndTrueFlashCards
          selectedDrive={selectedDrive}
          onTransferBusy={onTransferBusy}
          onStatus={onStatus}
        />
      </div>
    </div>
  );
}
