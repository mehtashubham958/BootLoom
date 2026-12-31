#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_ISO="${1:-$PROJECT_ROOT/resources/bootloom-diag.iso}"
CACHE_DIR="${BOOTLOOM_APK_CACHE:-/tmp/bootloom-alpine-apk-cache}"

mkdir -p "$(dirname "$OUT_ISO")" "$CACHE_DIR"

OUT_DIR="$(cd "$(dirname "$OUT_ISO")" && pwd)"

echo "[BootLoom] Building Alpine-based bootloom-diag.iso via Docker..."
echo "[BootLoom] Output ISO: $OUT_ISO"

docker run --rm -i --privileged \
  -e HOST_UID="$(id -u)" \
  -e HOST_GID="$(id -g)" \
  -v "$OUT_DIR:/out" \
  -v "$CACHE_DIR:/var/cache/apk" \
  alpine:latest sh -s -- "$(basename "$OUT_ISO")" <<'EOF'
set -eu
ISO_NAME="$1"

echo "[1/5] Installing host ISO build packages & Alpine linux-lts kernel..."
apk --cache-dir /var/cache/apk update
apk --cache-dir /var/cache/apk add --no-scripts \
  linux-firmware-none \
  linux-lts \
  grub \
  grub-bios \
  grub-efi \
  xorriso \
  mtools \
  kmod \
  cpio \
  gzip

KVER=$(ls /lib/modules | head -n 1)
echo "[2/5] Preparing clean Alpine rootfs (/work/rootfs) for kernel $KVER..."
rm -rf /work
mkdir -p /work/rootfs /work/iso/boot/grub

# Share package cache and create clean initramfs root filesystem
mkdir -p /work/rootfs/etc/apk
cp /etc/apk/repositories /work/rootfs/etc/apk/repositories
cp -a /etc/apk/keys /work/rootfs/etc/apk/keys
apk --root /work/rootfs --keys-dir /etc/apk/keys --cache-dir /var/cache/apk --initdb add -U \
  alpine-baselayout \
  musl \
  busybox \
  busybox-binsh \
  kmod \
  blkid \
  lsblk \
  smartmontools \
  pciutils \
  ethtool \
  dmidecode

echo "[3/5] Resolving essential storage, FS, input, battery, and NIC modules..."
MOD_SRC="/lib/modules/$KVER"
MOD_DST="/work/rootfs/lib/modules/$KVER"
mkdir -p "$MOD_DST"
cp -a "$MOD_SRC/modules.order" "$MOD_SRC/modules.builtin"* "$MOD_DST/" 2>/dev/null || true

WANTED_MODS="ahci libahci ata_piix ata_generic nvme nvme-core nvme_core sd_mod sr_mod sg usb-storage usb_storage uas xhci-pci xhci_pci xhci-hcd xhci_hcd ehci-pci ehci_pci ohci-pci ohci_pci uhci-hcd uhci_hcd virtio_blk virtio_scsi virtio_pci virtio_net virtio_gpu bochs bochs-drm simpledrm vfat fat msdos exfat ntfs3 ext4 isofs squashfs loop nls_cp437 nls_iso8859-1 nls_utf8 dm-mod dm_mod atkbd i8042 hid-generic hid_generic usbhid battery ac efivarfs e1000 e1000e igb igc r8169 tg3 alx atl1c sky2 8139cp 8139too"

awk -v wanted="$WANTED_MODS" '
BEGIN {
  n = split(wanted, arr, /[ \t]+/)
  for (i = 1; i <= n; i++) {
    gsub(/-/, "_", arr[i])
    need[arr[i]] = 1
  }
}
{
  line = $0
  sub(/#.*/, "", line)
  split(line, kv, ":")
  modpath = kv[1]
  gsub(/^[ \t]+|[ \t]+$/, "", modpath)
  if (modpath == "") next

  fname = modpath
  sub(/^.*\//, "", fname)
  sub(/\.ko.*$/, "", fname)
  gsub(/-/, "_", fname)

  deps[modpath] = kv[2]
  by_name[fname] = modpath
  all_paths[NR] = modpath
}
END {
  for (name in need) {
    if (name in by_name) queue[by_name[name]] = 1
  }
  changed = 1
  while (changed) {
    changed = 0
    for (p in queue) {
      if (done[p]) continue
      done[p] = 1
      n = split(deps[p], darr, /[ \t]+/)
      for (i = 1; i <= n; i++) {
        d = darr[i]
        if (d != "" && !(d in queue)) {
          queue[d] = 1
          changed = 1
        }
      }
    }
  }
  for (p in queue) print p
}
' "$MOD_SRC/modules.dep" > /tmp/selected_mods.txt

while IFS= read -r relpath; do
  [ -f "$MOD_SRC/$relpath" ] || continue
  mkdir -p "$MOD_DST/$(dirname "$relpath")"
  cp -a "$MOD_SRC/$relpath" "$MOD_DST/$relpath"
done < /tmp/selected_mods.txt

depmod -b /work/rootfs "$KVER"

# Strip unnecessary docs/caches inside initramfs
rm -rf /work/rootfs/usr/share/man \
       /work/rootfs/usr/share/doc \
       /work/rootfs/usr/share/info \
       /work/rootfs/var/cache/apk/* \
       /work/rootfs/boot

echo "[4/5] Writing BootLoom diagnostic init and collector..."
cat > /work/rootfs/usr/bin/bootloom-diag-collect <<'DIAG_EOF'
#!/bin/sh
export PATH=/sbin:/bin:/usr/sbin:/usr/bin

json_escape() {
  printf '%s' "$1" | tr '\r\n\t' '   ' | sed 's/\\/\\\\/g; s/"/\\"/g'
}

out_msg() {
  printf '%s\n' "$1"
  if [ -c /dev/ttyS0 ] && [ -w /dev/ttyS0 ]; then
    printf '%s\n' "$1" > /dev/ttyS0 2>/dev/null || true
  fi
}

DMI_VENDOR=$(cat /sys/class/dmi/id/sys_vendor 2>/dev/null | tr -d '\r\n' || true)
DMI_PROD=$(cat /sys/class/dmi/id/product_name 2>/dev/null | tr -d '\r\n' || true)
HOST=$(hostname 2>/dev/null || echo "bootloom-diag")
if [ -n "$DMI_VENDOR$DMI_PROD" ]; then
  HOST=$(printf '%s %s' "$DMI_VENDOR" "$DMI_PROD" | xargs)
fi
[ -z "$HOST" ] && HOST="bootloom-diag"

CPU=$(grep -m1 "model name" /proc/cpuinfo 2>/dev/null | cut -d: -f2- | xargs || true)
[ -z "$CPU" ] && CPU=$(uname -m)

RAM=$(awk '/MemTotal/ {print int($2/1024)}' /proc/meminfo 2>/dev/null || echo 0)
[ -z "$RAM" ] && RAM=0

DISKS_JSON="["
DISKS_HTML=""
DFIRST=1
if command -v lsblk >/dev/null 2>&1; then
  TMP_LSBLK=$(mktemp)
  lsblk -dn -o NAME,SIZE,TYPE,MODEL 2>/dev/null | grep -E -v '^(loop|ram|zram)' > "$TMP_LSBLK" || true
  while IFS= read -r LINE; do
    CLEAN=$(printf '%s' "$LINE" | xargs)
    [ -z "$CLEAN" ] && continue
    ESC=$(json_escape "$CLEAN")
    [ $DFIRST -eq 0 ] && DISKS_JSON="$DISKS_JSON,"
    DISKS_JSON="$DISKS_JSON\"$ESC\""
    DISKS_HTML="$DISKS_HTML<li>$ESC</li>"
    DFIRST=0
  done < "$TMP_LSBLK"
  rm -f "$TMP_LSBLK"
fi
DISKS_JSON="$DISKS_JSON]"

SMART_JSON="["
SMART_HTML=""
SFIRST=1
if command -v smartctl >/dev/null 2>&1; then
  for DEV in /dev/sd[a-z] /dev/nvme[0-9]n[0-9]; do
    [ -b "$DEV" ] || continue
    ST=$(smartctl -H "$DEV" 2>/dev/null | grep -iE "overall-health|health status|result:" | head -n 1 | xargs || true)
    [ -z "$ST" ] && ST="SMART status unavailable"
    ENTRY="$DEV: $ST"
    ESC=$(json_escape "$ENTRY")
    [ $SFIRST -eq 0 ] && SMART_JSON="$SMART_JSON,"
    SMART_JSON="$SMART_JSON\"$ESC\""
    SMART_HTML="$SMART_HTML<li>$ESC</li>"
    SFIRST=0
  done
fi
SMART_JSON="$SMART_JSON]"

BAT_JSON="null"
BAT_TEXT="N/A"
for B in /sys/class/power_supply/BAT*; do
  [ -d "$B" ] || continue
  CAP=$(cat "$B/capacity" 2>/dev/null || echo "?")
  STAT=$(cat "$B/status" 2>/dev/null || echo "?")
  BAT_TEXT="$(basename "$B"): ${CAP}% (${STAT})"
  ESC=$(json_escape "$BAT_TEXT")
  BAT_JSON="\"$ESC\""
  break
done

NICS_JSON="["
NICS_HTML=""
NFIRST=1
for N in /sys/class/net/*; do
  [ -e "$N" ] || continue
  NAME=$(basename "$N")
  [ "$NAME" = "lo" ] && continue
  MAC=$(cat "$N/address" 2>/dev/null || echo "unknown")
  STATE=$(cat "$N/operstate" 2>/dev/null || echo "unknown")
  SPEED=""
  if command -v ethtool >/dev/null 2>&1; then
    SP=$(ethtool "$NAME" 2>/dev/null | awk -F: '/Speed:/ {gsub(/^[ \t]+/, "", $2); print $2}' | head -n 1 || true)
    [ -n "$SP" ] && [ "$SP" != "Unknown!" ] && SPEED=", $SP"
  fi
  ENTRY="$NAME ($STATE, $MAC$SPEED)"
  ESC=$(json_escape "$ENTRY")
  [ $NFIRST -eq 0 ] && NICS_JSON="$NICS_JSON,"
  NICS_JSON="$NICS_JSON\"$ESC\""
  NICS_HTML="$NICS_HTML<li>$ESC</li>"
  NFIRST=0
done
NICS_JSON="$NICS_JSON]"

ESC_HOST=$(json_escape "$HOST")
ESC_CPU=$(json_escape "$CPU")
ESC_BAT=$(json_escape "$BAT_TEXT")

JSON_PAYLOAD=$(printf '{\n  "hostname": "%s",\n  "cpu_model": "%s",\n  "ram_mb": %s,\n  "disks": %s,\n  "smart_health": %s,\n  "battery": %s,\n  "nics": %s\n}\n' \
  "$ESC_HOST" "$ESC_CPU" "$RAM" "$DISKS_JSON" "$SMART_JSON" "$BAT_JSON" "$NICS_JSON")

HTML_PAYLOAD="<!doctype html><html><body style=\"font-family:sans-serif;background:#0b0f17;color:#eef2f7;padding:24px\"><h2>BootLoom Pre-Boot Hardware Report — ${ESC_HOST}</h2><p><b>CPU:</b> ${ESC_CPU}</p><p><b>RAM:</b> ${RAM} MB</p><p><b>Battery:</b> ${ESC_BAT}</p><h3>Disks</h3><ul>${DISKS_HTML}</ul><h3>SMART Health</h3><ul>${SMART_HTML}</ul><h3>Network Interfaces</h3><ul>${NICS_HTML}</ul></body></html>"

printf '%s\n' "$JSON_PAYLOAD" > /tmp/bootloom_diag_report.json
printf '%s\n' "$HTML_PAYLOAD" > /tmp/bootloom_diag_report.html

SAVED_TO=""
mkdir -p /mnt/usb_probe

find_and_save_usb() {
  PARTS=$(awk 'NR>2 {print $4}' /proc/partitions 2>/dev/null | grep -E '^(sd[a-z][0-9]+|nvme[0-9]+n[0-9]+p[0-9]+|vd[a-z][0-9]+)$' || true)
  RAW_DISKS=$(awk 'NR>2 {print $4}' /proc/partitions 2>/dev/null | grep -E '^(sd[a-z]|vd[a-z])$' || true)
  ALL_TARGETS="$PARTS $RAW_DISKS"
  # Pass 1: BootLoom / Ventoy labeled data partition or existing BootLoom directory
  # Pass 2: Any removable writable partition/disk
  for PASS in 1 2; do
    for P in $ALL_TARGETS; do
      [ -n "$P" ] || continue
      DEV="/dev/$P"
      BASE=$(printf '%s' "$P" | sed -E 's/p?[0-9]+$//')
      [ -b "$DEV" ] || continue

      FS=$(blkid -o value -s TYPE "$DEV" 2>/dev/null || true)
      LBL=$(blkid -o value -s LABEL "$DEV" 2>/dev/null || true)
      case "$FS" in
        iso9660|udf|swap|"" ) continue ;;
      esac
      case "$LBL" in
        VTOYEFI|EFI|ESP) continue ;;
      esac

      if [ "$PASS" = "1" ]; then
        case "$LBL" in
          BootLoom|Ventoy) ;;
          *)
            if [ "$(cat "/sys/block/$BASE/removable" 2>/dev/null || echo 0)" != "1" ]; then
              continue
            fi
            ;;
        esac
      else
        [ "$(cat "/sys/block/$BASE/removable" 2>/dev/null || echo 0)" = "1" ] || continue
      fi

      if mount -o rw "$DEV" /mnt/usb_probe 2>/dev/null; then
        IS_TARGET=0
        if [ -d /mnt/usb_probe/BootLoom-Diag ] || [ -d /mnt/usb_probe/ventoy ] || [ "$LBL" = "BootLoom" ] || [ "$LBL" = "Ventoy" ]; then
          IS_TARGET=1
        elif [ "$PASS" = "2" ]; then
          IS_TARGET=1
        fi
        if [ "$IS_TARGET" = "1" ] && mkdir -p /mnt/usb_probe/BootLoom-Diag 2>/dev/null; then
          printf '%s\n' "$JSON_PAYLOAD" > /mnt/usb_probe/BootLoom-Diag/bootloom_diag_report.json
          printf '%s\n' "$HTML_PAYLOAD" > /mnt/usb_probe/BootLoom-Diag/bootloom_diag_report.html
          sync
          SAVED_TO="$DEV (/BootLoom-Diag/bootloom_diag_report.json)"
          umount /mnt/usb_probe 2>/dev/null || true
          return 0
        fi
        umount /mnt/usb_probe 2>/dev/null || true
      fi
    done
  done
  return 1
}

find_and_save_usb || true

out_msg ""
out_msg "================================================================"
out_msg "  BootLoom Pre-Boot Hardware & SMART Diagnostics (Alpine Live)"
out_msg "================================================================"
out_msg "System : $HOST"
out_msg "CPU    : $CPU"
out_msg "RAM    : ${RAM} MB"
out_msg "Battery: $BAT_TEXT"
if [ -n "$SAVED_TO" ]; then
  out_msg "Saved  : $SAVED_TO"
else
  out_msg "Saved  : /tmp/bootloom_diag_report.json (no writable USB partition found)"
fi
out_msg "--- JSON Report ---"
out_msg "$JSON_PAYLOAD"
out_msg "BOOTLOOM_DIAG_COMPLETE"
DIAG_EOF
chmod +x /work/rootfs/usr/bin/bootloom-diag-collect

cat > /work/rootfs/init <<'INIT_EOF'
#!/bin/sh
export PATH=/sbin:/bin:/usr/sbin:/usr/bin

mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
mkdir -p /dev/pts /tmp /run /mnt
mount -t devpts devpts /dev/pts 2>/dev/null || true

echo /sbin/mdev > /proc/sys/kernel/hotplug 2>/dev/null || true
mdev -s

# Load essential storage, filesystem, input, battery, and Ethernet modules
modprobe -a \
  ahci libahci ata_piix ata_generic \
  nvme sd_mod sr_mod \
  xhci-pci xhci-hcd ehci-pci ohci-pci uhci-hcd usb-storage uas \
  virtio_blk virtio_scsi virtio_pci virtio_net \
  vfat fat msdos exfat ntfs3 ext4 isofs nls_cp437 nls_iso8859-1 nls_utf8 \
  atkbd i8042 hid-generic usbhid battery ac \
  e1000 e1000e igb r8169 2>/dev/null || true

# Trigger PCI/USB modalias coldplug
MODALIASES=$(find /sys -name modalias -exec cat {} + 2>/dev/null | sort -u || true)
if [ -n "$MODALIASES" ]; then
  printf '%s\n' "$MODALIASES" | xargs modprobe -abq 2>/dev/null || true
fi
sleep 2
mdev -s

/usr/bin/bootloom-diag-collect

while true; do
  printf '\nBootLoom Diag Menu: [r] Re-scan  [s] Root shell  [b] Reboot  [p] Poweroff\n> '
  if ! IFS= read -r CHOICE; then
    exec /bin/sh
  fi
  case "$CHOICE" in
    r|R) /usr/bin/bootloom-diag-collect ;;
    s|S) /bin/sh ;;
    b|B) sync; reboot -f ;;
    p|P) sync; poweroff -f ;;
    *) /usr/bin/bootloom-diag-collect ;;
  esac
done
INIT_EOF
chmod +x /work/rootfs/init

echo "[5/5] Packing initramfs and creating hybrid BIOS+UEFI ISO..."
(cd /work/rootfs && find . -print0 | cpio --null -o --format=newc 2>/dev/null | gzip -9 > /work/iso/boot/initramfs-diag.gz)
cp /boot/vmlinuz-lts /work/iso/boot/vmlinuz-lts

cat > /work/iso/boot/grub/grub.cfg <<'GRUB_EOF'
set timeout=1
set default=0

menuentry "BootLoom Hardware & SMART Diagnostics (Live)" {
    linux /boot/vmlinuz-lts quiet loglevel=3 nokaslr console=ttyS0,115200 console=tty0
    initrd /boot/initramfs-diag.gz
}

menuentry "BootLoom Diagnostics (Verbose Kernel Console)" {
    linux /boot/vmlinuz-lts nokaslr console=ttyS0,115200 console=tty0
    initrd /boot/initramfs-diag.gz
}
GRUB_EOF

grub-mkrescue -V "BOOTLOOM_DIAG" -o "/out/$ISO_NAME" /work/iso
chmod 644 "/out/$ISO_NAME"
chown "${HOST_UID:-0}:${HOST_GID:-0}" "/out/$ISO_NAME"
ls -lh "/out/$ISO_NAME"
EOF

echo "[BootLoom] Built $OUT_ISO successfully."
