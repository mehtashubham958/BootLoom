export type TabId = "usb" | "catalog" | "apps" | "unattended" | "tools";

export interface DriveInfo {
  id: string;
  name: string;
  model: string;
  size_bytes: number;
  transport: string;
  mountpoints: string[];
  is_removable?: boolean;
  serial?: string | null;
  wwn?: string | null;
  bootloom_installed?: boolean;
  bootloom_version?: string | null;
}

export interface IsoEntry {
  id: string;
  name: string;
  version: string;
  category: "linux" | "windows" | "rescue" | "bsd";
  filename: string;
  description: string;
  url: string;
  sha256_url?: string | null;
  size_hint_gb: number;
}

export interface DownloadProgress {
  id: string;
  downloaded_bytes: number;
  total_bytes: number;
  speed_mbps: number;
  verified?: boolean | null;
  trust?: "gpg_and_checksum_verified" | "checksum_only_unsigned" | "unverified" | null;
  phase?: string | null;
}

export function detectCategoryFromFilename(name: string): IsoEntry["category"] {
  const low = name.toLowerCase();
  if (low.includes("win") || low.includes("hbcd") || low.endsWith(".wim")) return "windows";
  if (low.includes("bsd") || low.includes("opnsense") || low.includes("pfsense")) return "bsd";
  if (
    low.includes("gparted") ||
    low.includes("clonezilla") ||
    low.includes("rescue") ||
    low.includes("shred") ||
    low.includes("memtest") ||
    low.includes("finnix")
  ) {
    return "rescue";
  }
  return "linux";
}

export interface AppCatalogEntry {
  id: string;
  name: string;
  category: "devtools" | "browsers" | "utilities" | "security" | "media" | "runtimes";
  description: string;
  winget_id?: string | null;
  linux_apt?: string | null;
  linux_dnf?: string | null;
  linux_pacman?: string | null;
  popular: boolean;
}

export interface LivePackageResult {
  id: string;
  name: string;
  version: string;
  description: string;
  source: "winget" | "pacman" | "aur" | "apt" | "dnf" | "flatpak";
}

export interface SelectedLivePkg {
  id: string;
  source: "winget" | "pacman" | "aur" | "apt" | "dnf" | "flatpak";
}

export interface DiskPartitionInfo {
  path: string;
  fstype: string;
  size: string;
  label: string;
}

export interface MenuAlias {
  image: string;
  alias: string;
}

export interface PersistenceEntry {
  image: string;
  backend: string[];
}

export interface AutoInstallEntry {
  image: string;
  template: string[];
}

export interface MenuTipEntry {
  image: string;
  tip: string;
}

export interface MenuTipConfig {
  left?: string;
  top?: string;
  color?: string;
  tips: MenuTipEntry[];
}

export interface MenuClassEntry {
  key?: string;
  dir?: string;
  class: string;
}

export interface InjectionEntry {
  image: string;
  archive: string;
}

export interface ConfReplaceEntry {
  iso: string;
  org: string;
  new: string;
}

export interface DudEntry {
  image: string;
  dud: string[];
}

export interface BootLoomConfig {
  menu_alias: MenuAlias[];
  persistence: PersistenceEntry[];
  auto_install: AutoInstallEntry[];
  menu_class?: MenuClassEntry[];
  menu_tip?: MenuTipConfig | null;
  injection?: InjectionEntry[];
  conf_replace?: ConfReplaceEntry[];
  dud?: DudEntry[];
  image_list?: string[];
  image_blacklist?: string[];
  theme?: Record<string, unknown> | null;
  password?: { bootpwd?: string; isopwd?: string } | null;
  control?: Record<string, unknown> | Array<Record<string, unknown>> | null;
  [key: string]: unknown;
}

export interface BootLoomProfile {
  name: string;
  version: string;
  iso_ids: string[];
  persistence_mb?: number | null;
  app_ids: string[];
  live_pkgs: SelectedLivePkg[];
  linux_pm: string;
  config: BootLoomConfig;
}

export interface IsoUpdateCandidate {
  local_filename: string;
  latest: IsoEntry;
}

export interface FlashVerifyReport {
  tested_mb: number;
  write_mbps: number;
  read_mbps: number;
  mismatched_bytes: number;
  passed: boolean;
  summary: string;
}

export interface FileHashes {
  size_bytes: number;
  md5: string;
  sha1: string;
  sha256: string;
  sha512: string;
}

export interface HardwareReport {
  hostname: string;
  cpu_model: string;
  ram_mb: number;
  disks: string[];
  smart_health: string[];
  battery?: string | null;
  nics: string[];
}

export interface UefiMediaCheckReport {
  passed: boolean;
  fstype: string;
  efi_binaries: string[];
  secure_boot_mok_present: boolean;
  ventoy_json_valid: boolean;
  iso_checked_count: number;
  warnings: string[];
  summary: string;
}
