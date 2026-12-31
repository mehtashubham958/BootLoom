#!/bin/sh
set -e

ORIG_INSTALLER_DIR="$1"
INSTALLER_DIR="$1"
THEME_DIR="$2"
FLAG="$3"
DISK="$4"
EXTRA_OPTS="$5"

# Revalidate target device identity immediately after privilege elevation before any partition/write operation
REAL_DISK=$(readlink -f "$DISK" 2>/dev/null || true)
[ -n "$REAL_DISK" ] && [ -b "$REAL_DISK" ] || { echo "Post-elevation error: $DISK is not a block device" >&2; exit 1; }
[ -n "${BOOTLOOM_EXPECT_DEV:-}" ] && [ "$REAL_DISK" = "$BOOTLOOM_EXPECT_DEV" ] || { echo "Post-elevation device mismatch ($REAL_DISK != ${BOOTLOOM_EXPECT_DEV:-})" >&2; exit 1; }
DEV_NAME=$(basename "$REAL_DISK")
LIVE_MAJMIN=$(cat "/sys/class/block/$DEV_NAME/dev" 2>/dev/null || true)
[ -n "${BOOTLOOM_EXPECT_MAJMIN:-}" ] && [ "$LIVE_MAJMIN" = "$BOOTLOOM_EXPECT_MAJMIN" ] || { echo "Post-elevation major:minor mismatch ($LIVE_MAJMIN != ${BOOTLOOM_EXPECT_MAJMIN:-})" >&2; exit 1; }
if [ -n "${BOOTLOOM_EXPECT_BY_ID:-}" ]; then
    BYID_TARGET=$(readlink -f "$BOOTLOOM_EXPECT_BY_ID" 2>/dev/null || true)
    [ "$BYID_TARGET" = "$REAL_DISK" ] || { echo "Post-elevation by-id mismatch ($BYID_TARGET != $REAL_DISK)" >&2; exit 1; }
fi
LIVE_RM=$(lsblk -dn -o RM "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' || true)
LIVE_HOT=$(lsblk -dn -o HOTPLUG "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' || true)
LIVE_TRAN=$(lsblk -dn -o TRAN "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' | tr '[:upper:]' '[:lower:]' || true)
if [ "$LIVE_TRAN" != "usb" ] && [ "$LIVE_RM" != "1" ] && [ "$LIVE_HOT" != "1" ]; then
    echo "Post-elevation block: $REAL_DISK is not removable USB media" >&2
    exit 1
fi
while IFS= read -r MNT; do
    [ -n "$MNT" ] || continue
    case "$MNT" in
        /var/run/media/*) ;;
        /|/boot|/boot/*|/home|/home/*|/usr|/usr/*|/var|/var/*|/etc|/etc/*|/efi|/efi/*)
            echo "Post-elevation block: $REAL_DISK mounts protected OS path $MNT" >&2
            exit 1
            ;;
    esac
done <<EOF_BL_MNTS
$(lsblk -ln -o MOUNTPOINT "$REAL_DISK" 2>/dev/null || true)
EOF_BL_MNTS
LIVE_SIZE=$(lsblk -bdn -o SIZE "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' || true)
[ "$LIVE_SIZE" = "${BOOTLOOM_EXPECT_SIZE:-}" ] || { echo "Post-elevation size mismatch ($LIVE_SIZE != ${BOOTLOOM_EXPECT_SIZE:-})" >&2; exit 1; }
if [ -n "${BOOTLOOM_EXPECT_SERIAL:-}" ]; then
    LIVE_SER=$(lsblk -dn -o SERIAL "$REAL_DISK" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//' || true)
    [ "$LIVE_SER" = "$BOOTLOOM_EXPECT_SERIAL" ] || { echo "Post-elevation serial mismatch" >&2; exit 1; }
fi
if [ -n "${BOOTLOOM_EXPECT_WWN:-}" ]; then
    LIVE_WWN=$(lsblk -dn -o WWN "$REAL_DISK" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//' || true)
    [ "$LIVE_WWN" = "$BOOTLOOM_EXPECT_WWN" ] || { echo "Post-elevation WWN mismatch" >&2; exit 1; }
fi
DISK="$REAL_DISK"

TMP_STAGE=$(mktemp -d /tmp/bootloom_inst_XXXXXX)
TEMP_MNT=""
cleanup_inst() {
    set +e
    if [ -n "$TEMP_MNT" ]; then
        umount "$TEMP_MNT" 2>/dev/null || true
        rmdir "$TEMP_MNT" 2>/dev/null || true
    fi
    [ -n "$TMP_STAGE" ] && rm -rf "$TMP_STAGE" 2>/dev/null || true
}
trap cleanup_inst EXIT
chmod 700 "$TMP_STAGE"
cp -a "$INSTALLER_DIR/." "$TMP_STAGE/"
chmod -R u+rwX "$TMP_STAGE" 2>/dev/null || true
rm -f "$TMP_STAGE/log.txt"
INSTALLER_DIR="$TMP_STAGE"

cd "$INSTALLER_DIR"

echo "BOOTLOOM_STAGE:35:Running BootLoom bootloader installer..."
# Run Ventoy2Disk.sh non-interactively (user already confirmed in BootLoom UI)
printf "y\ny\n" | sh ./Ventoy2Disk.sh $FLAG $EXTRA_OPTS "$DISK"

echo "BOOTLOOM_STAGE:75:Provisioning BootLoom theme, Netboot & ESP layout..."

# Determine first partition (/dev/sdX1 or /dev/nvme0n1p1 / /dev/mmcblk0p1)
case "$DISK" in
    *[0-9]) PART="${DISK}p1" ;;
    *)      PART="${DISK}1" ;;
esac

# Wait briefly for kernel partition table rescan
sleep 2
if [ ! -b "$PART" ]; then
    partprobe "$DISK" 2>/dev/null || true
    sleep 2
fi

if [ -b "$PART" ]; then
    EXISTING_MNT=$(lsblk -no MOUNTPOINT "$PART" | head -n 1)
    TEMP_MNT=""
    if [ -n "$EXISTING_MNT" ]; then
        MNT="$EXISTING_MNT"
    else
        TEMP_MNT=$(mktemp -d /tmp/bootloom_mnt_XXXXXX)
        mount "$PART" "$TEMP_MNT"
        MNT="$TEMP_MNT"
    fi

    mkdir -p "$MNT/ventoy/theme"
    cp -f "$THEME_DIR"/*.png "$MNT/ventoy/theme/" 2>/dev/null || true
    cp -f "$THEME_DIR/theme.txt" "$MNT/ventoy/theme/theme.txt"
    cp -f "$THEME_DIR/ventoy_grub.cfg" "$MNT/ventoy/ventoy_grub.cfg"
    for F in ipxe.krn ipxe.efi wimboot version; do
        if [ -f "$INSTALLER_DIR/ventoy/$F" ]; then
            cp -f "$INSTALLER_DIR/ventoy/$F" "$MNT/ventoy/$F"
        fi
    done

    # Write ventoy.json with BootLoom theme on fresh install or if not present
    if [ "$FLAG" != "-u" ] || [ ! -f "$MNT/ventoy/ventoy.json" ]; then
        cat > "$MNT/ventoy/ventoy.json" << 'EOF'
{
  "theme": {
    "file": "/ventoy/theme/theme.txt",
    "display_mode": "GUI",
    "gfxmode": "1024x768"
  }
}
EOF
    fi

    echo "BOOTLOOM_STAGE:95:Syncing disk caches..."
    sync
    if [ -n "$TEMP_MNT" ]; then
        umount "$TEMP_MNT"
        rmdir "$TEMP_MNT"
        TEMP_MNT=""
    fi
fi
