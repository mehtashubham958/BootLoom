import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { DiskPartitionInfo } from "../../types";

type RescueMode = "bitlocker" | "luks" | "winpass";

export function RecoveryToolkitCard({ onStatus }: { onStatus: (msg: string) => void }) {
  const { t } = useI18n();
  const [rescueMode, setRescueMode] = useState<RescueMode>("bitlocker");
  const [partitions, setPartitions] = useState<DiskPartitionInfo[]>([]);
  const [rescueDevice, setRescueDevice] = useState("");
  const [rescueKey, setRescueKey] = useState("");
  const [rescueMount, setRescueMount] = useState("");
  const [rescueUser, setRescueUser] = useState("");
  const [isRescuing, setIsRescuing] = useState(false);

  const devPlaceholder = rescueDevice.trim() || "<PARTITION_OR_IMAGE>";
  const mntDir = rescueMount.trim() || "/mnt/rescue";

  const rescueScript =
    rescueMode === "bitlocker"
      ? [
          `# Unlock BitLocker volume with 48-digit recovery key`,
          `sudo mkdir -p /mnt/bootloom-bitlocker-raw ${mntDir}`,
          `sudo dislocker -V ${devPlaceholder} -p${rescueKey.trim() || "<48-DIGIT-RECOVERY-KEY>"} -- /mnt/bootloom-bitlocker-raw`,
          `sudo mount -o loop /mnt/bootloom-bitlocker-raw/dislocker-file ${mntDir}`,
        ].join("\n")
      : rescueMode === "luks"
      ? [
          `# Unlock LUKS / LUKS2 encrypted drive or vault`,
          `sudo cryptsetup luksOpen ${devPlaceholder} bootloom_unlocked`,
          `sudo mkdir -p ${mntDir}`,
          `sudo mount /dev/mapper/bootloom_unlocked ${mntDir}`,
        ].join("\n")
      : [
          `# Unlock/clear local Windows SAM password`,
          `sudo chntpw -u "${rescueUser.trim() || "<USERNAME>"}" ${devPlaceholder}`,
        ].join("\n");

  function scanPartitions() {
    invoke<DiskPartitionInfo[]>("list_partitions")
      .then((list) => {
        setPartitions(list);
        onStatus(`Scanned ${list.length} partition(s)`);
      })
      .catch(() => setPartitions([]));
  }

  return (
    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
        <h3 style={{ fontSize: 14 }}>{t("rescueTitle")}</h3>
        <div className="seg-toggle" style={{ width: 225 }}>
          <button
            type="button"
            className={rescueMode === "bitlocker" ? "active" : ""}
            onClick={() => setRescueMode("bitlocker")}
          >
            BitLocker
          </button>
          <button
            type="button"
            className={rescueMode === "luks" ? "active" : ""}
            onClick={() => setRescueMode("luks")}
          >
            LUKS2
          </button>
          <button
            type="button"
            className={rescueMode === "winpass" ? "active" : ""}
            onClick={() => setRescueMode("winpass")}
          >
            Win Pass
          </button>
        </div>
      </div>

      <div style={{ display: "flex", gap: 6 }}>
        <select
          value=""
          onChange={(e) => {
            if (e.target.value) setRescueDevice(e.target.value);
          }}
          style={{ flex: 1 }}
        >
          <option value="">-- Optional: Pick scanned partition --</option>
          {partitions.map((p) => (
            <option key={p.path} value={p.path}>
              {p.path} ({p.fstype || "raw"} • {p.size}
              {p.label ? ` • ${p.label}` : ""})
            </option>
          ))}
        </select>
        <button className="btn-secondary" onClick={scanPartitions}>
          Scan
        </button>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
        <input
          type="text"
          value={rescueDevice}
          onChange={(e) => setRescueDevice(e.target.value)}
          placeholder={
            rescueMode === "winpass"
              ? "SAM path (e.g. /mnt/win/.../SAM)"
              : rescueMode === "bitlocker"
              ? "Partition (e.g. /dev/sda3 or D:)"
              : "Partition or .img path"
          }
        />
        {rescueMode === "bitlocker" && (
          <input
            type="password"
            value={rescueKey}
            onChange={(e) => setRescueKey(e.target.value)}
            placeholder="48-digit Recovery Key"
          />
        )}
        {rescueMode === "luks" && (
          <input
            type="password"
            value={rescueKey}
            onChange={(e) => setRescueKey(e.target.value)}
            placeholder="LUKS Passphrase"
          />
        )}
        {rescueMode === "winpass" && (
          <input
            type="text"
            value={rescueUser}
            onChange={(e) => setRescueUser(e.target.value)}
            placeholder="Windows username"
          />
        )}
      </div>

      {rescueMode !== "winpass" && (
        <input
          type="text"
          value={rescueMount}
          onChange={(e) => setRescueMount(e.target.value)}
          placeholder="Mount folder (optional, default /mnt/rescue)"
        />
      )}

      <pre
        className="mono"
        style={{
          background: "var(--bg)",
          padding: 8,
          borderRadius: 6,
          height: 68,
          overflow: "auto",
          whiteSpace: "pre-wrap",
          wordBreak: "break-all",
        }}
      >
        {rescueScript}
      </pre>

      <div style={{ display: "flex", gap: 6 }}>
        <button
          className="btn-secondary"
          style={{ flex: 1 }}
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(rescueScript);
              onStatus("Copied recovery commands to clipboard.");
            } catch {
              onStatus("Copy selected commands from the preview box above.");
            }
          }}
        >
          Copy Cmds
        </button>
        {rescueMode === "bitlocker" && (
          <button
            className="btn-accent"
            style={{ flex: 1 }}
            disabled={isRescuing || !rescueDevice.trim() || !rescueKey.trim()}
            onClick={async () => {
              setIsRescuing(true);
              try {
                const out = await invoke<string>("unlock_bitlocker_device", {
                  device: rescueDevice,
                  recoveryKey: rescueKey,
                  mountDir: mntDir,
                });
                onStatus(out);
              } catch (e) {
                onStatus(`BitLocker error: ${e}`);
              } finally {
                setIsRescuing(false);
              }
            }}
          >
            {isRescuing ? "Unlocking..." : "Unlock BitLocker"}
          </button>
        )}
        {rescueMode === "luks" && (
          <button
            className="btn-accent"
            style={{ flex: 1 }}
            disabled={isRescuing || !rescueDevice.trim() || !rescueKey}
            onClick={async () => {
              setIsRescuing(true);
              try {
                const out = await invoke<string>("unlock_luks_device", {
                  device: rescueDevice,
                  mapperName: "bootloom_unlocked",
                  mountDir: mntDir,
                  passphrase: rescueKey,
                });
                onStatus(out);
              } catch (e) {
                onStatus(`LUKS error: ${e}`);
              } finally {
                setIsRescuing(false);
              }
            }}
          >
            {isRescuing ? "Unlocking..." : "Unlock LUKS2"}
          </button>
        )}
        {rescueMode === "winpass" && (
          <button
            className="btn-accent"
            style={{ flex: 1 }}
            disabled={isRescuing || !rescueDevice.trim() || !rescueUser.trim()}
            onClick={async () => {
              setIsRescuing(true);
              try {
                const out = await invoke<string>("reset_windows_password", {
                  samPath: rescueDevice,
                  username: rescueUser,
                });
                onStatus(out);
              } catch (e) {
                onStatus(`Password reset error: ${e}`);
              } finally {
                setIsRescuing(false);
              }
            }}
          >
            {isRescuing ? "Resetting..." : "Clear Password"}
          </button>
        )}
      </div>
    </div>
  );
}
