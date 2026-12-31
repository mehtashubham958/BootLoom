#!/bin/bash

keyfile=""
freeloop=""
mapper_name=""
tmpmnt=""

cleanup() {
    set +e
    if [ -n "$tmpmnt" ] && mountpoint -q "$tmpmnt" 2>/dev/null; then
        umount "$tmpmnt" 2>/dev/null || true
    fi
    [ -n "$tmpmnt" ] && rm -rf "$tmpmnt" 2>/dev/null || true
    if [ -n "$mapper_name" ] && [ -e "/dev/mapper/$mapper_name" ]; then
        cryptsetup luksClose "$mapper_name" 2>/dev/null || true
    fi
    if [ -n "$freeloop" ]; then
        losetup -d "$freeloop" 2>/dev/null || true
    fi
    [ -n "$keyfile" ] && rm -f "$keyfile" 2>/dev/null || true
}
trap cleanup EXIT

print_usage() {
    echo 'Usage:  ExtendPersistentImg.sh file size'
    echo '   file   persistent dat file'
    echo '   size   extend size in MB'
    echo 'Examples:'
    echo '   sh ExtendPersistentImg.sh ubuntu.dat 2048 - This command would extend ubuntu.dat by 2048MB (2GB)'
    echo '   sh ExtendPersistentImg.sh ubuntu.dat -2048 - This command reduces ubuntu.dat by 2048MB (-2GB)'
    echo ''
}

if [ -z "$1" ] || [ "$1" = "-h" ]; then
    print_usage
    exit 1
fi

if [ -z "$2" ]; then
    print_usage
    exit 1
fi

uid=$(id -u)
if [ "$uid" -ne 0 ]; then
    echo "Please use sudo or run the script as root." >&2
    exit 1
fi

if [ "$1" = "__vbash__" ]; then
    shift
else
    if ! readlink /bin/sh | grep -q bash; then
        exec /bin/bash "$0" "__vbash__" "$@"
    fi
fi

file=$1
size=$2

if [ ! -f "$file" ]; then
    echo "$file not exist." >&2
    exit 1
fi

if echo "$size" | grep -q "^-"; then
    mode="Shrink"
    size=${size:1}
else
    mode="Extend"
fi

if [ -z "$size" ] || echo "$size" | grep -q "[^0-9]"; then
    print_usage
    exit 1
fi

fsize=$(stat -c '%s' "$file")
fsmod=$((fsize % 1024))
if [ "$fsmod" -ne 0 ]; then
    echo "File size of $file is not aligned by 1KB, please check." >&2
    exit 1
fi

fsMB=$((fsize / 1024 / 1024))
if [ "$mode" = "Extend" ]; then
    total=$((fsMB + size))
else
    if [ "$fsMB" -le "$size" ]; then
        echo "File size of $file is less than ${size}MB." >&2
        exit 1
    fi
    total=$((fsMB - size))
fi

magic3=$(hexdump -n3 -e '3/1 "%02X"' "$file")
magic4=$(hexdump -n4 -e '4/1 "%02X"' "$file")
is_luks=0
cmd=""

if [ "$magic4" = "4C554B53" ]; then
    is_luks=1
    if [ "$mode" = "Shrink" ]; then
        echo "Shrinking LUKS encrypted persistence containers is unsupported." >&2
        exit 1
    fi
    if ! command -v cryptsetup >/dev/null 2>&1; then
        echo "cryptsetup is required to extend LUKS persistence." >&2
        exit 1
    fi
    umask 077
    keyfile=$(mktemp /tmp/bl_ekey_XXXXXX)
    if [ -t 0 ]; then
        IFS= read -r -s -p "LUKS Passphrase: " pass
        echo
        printf '%s' "$pass" > "$keyfile"
        unset pass
    else
        cat > "$keyfile"
    fi
    if [ ! -s "$keyfile" ]; then
        echo "Encrypted LUKS2 persistence detected: supply the container passphrase to extend it safely." >&2
        exit 1
    fi
    if ! cryptsetup luksOpen --test-passphrase --key-file "$keyfile" "$file" 2>/dev/null; then
        echo "Incorrect LUKS2 passphrase for $file; aborted without modifying the container." >&2
        exit 1
    fi
    probe_mapper="persist_probe_$$"
    cryptsetup -q luksOpen --readonly --key-file "$keyfile" "$file" "$probe_mapper" || exit 1
    mapper_name="$probe_mapper"
    probe_magic3=$(hexdump -n3 -e '3/1 "%02X"' "/dev/mapper/$probe_mapper" 2>/dev/null || true)
    cryptsetup luksClose "$probe_mapper" || exit 1
    mapper_name=""
    if [ "$probe_magic3" = "584653" ]; then
        if ! command -v xfs_growfs >/dev/null 2>&1; then
            echo "xfs_growfs is required to extend LUKS+XFS persistence (install xfsprogs)." >&2
            exit 1
        fi
    else
        if ! command -v resize2fs >/dev/null 2>&1; then
            echo "resize2fs is required to extend LUKS+ext persistence (install e2fsprogs)." >&2
            exit 1
        fi
    fi
elif [ "$magic3" = "584653" ]; then
    if [ "$mode" = "Shrink" ]; then
        echo "Shrink is not supported for XFS filesystem." >&2
        exit 1
    fi
    if command -v xfs_growfs >/dev/null 2>&1; then
        cmd=xfs_growfs
    else
        echo 'xfs_growfs not found, please install xfsprogs first' >&2
        exit 1
    fi
else
    if command -v resize2fs >/dev/null 2>&1; then
        cmd=resize2fs
    else
        echo 'resize2fs not found, please install e2fsprogs first' >&2
        exit 1
    fi
fi

if [ "$mode" = "Extend" ]; then
    echo "$mode dat file... (current is ${fsMB}MB, append ${size}MB, total ${total}MB)"
    dd if=/dev/zero bs=1M count="$size" status=none >> "$file" || exit 1
    sync
else
    if [ "$((fsize % 1048576))" -ne 0 ]; then
        echo "File size of $file is not 1 MiB aligned; refusing shrink to prevent truncation." >&2
        exit 1
    fi
    echo "$mode dat file... (current is ${fsMB}MB, reduce ${size}MB, finally ${total}MB)"
fi

freeloop=$(losetup -f --show "$file") || exit 1

if [ "$is_luks" -eq 1 ]; then
    mapper_name="persist_extend_$$"
    cryptsetup -q luksOpen --key-file "$keyfile" "$freeloop" "$mapper_name" || exit 1
    cryptsetup resize --key-file "$keyfile" "$mapper_name" || exit 1
    inner_magic3=$(hexdump -n3 -e '3/1 "%02X"' "/dev/mapper/$mapper_name" 2>/dev/null || true)
    if [ "$inner_magic3" = "584653" ]; then
        tmpmnt=$(mktemp -d /tmp/bl_xfs_XXXXXX)
        mount "/dev/mapper/$mapper_name" "$tmpmnt" || exit 1
        xfs_growfs "$tmpmnt"
        ret=$?
        if umount "$tmpmnt" && rm -rf "$tmpmnt"; then
            tmpmnt=""
        else
            ret=1
        fi
    else
        e2fsck -fp "/dev/mapper/$mapper_name"
        e2_rc=$?
        if [ "$e2_rc" -lt 4 ]; then
            resize2fs "/dev/mapper/$mapper_name"
            ret=$?
        else
            ret=$e2_rc
        fi
    fi
    if cryptsetup luksClose "$mapper_name"; then
        mapper_name=""
    else
        ret=1
    fi
elif [ "$cmd" = "resize2fs" ]; then
    echo "$mode ext filesystem by resize2fs ..."
    e2fsck -fp "$freeloop"
    e2_rc=$?
    if [ "$e2_rc" -lt 4 ]; then
        resize2fs "$freeloop" "${total}M"
        ret=$?
    else
        ret=$e2_rc
    fi
else
    echo "$mode xfs filesystem by xfs_growfs ..."
    tmpmnt=$(mktemp -d /tmp/bl_xfs_XXXXXX)
    mount "$freeloop" "$tmpmnt" || exit 1
    xfs_growfs "$tmpmnt"
    ret=$?
    if umount "$tmpmnt" && rm -rf "$tmpmnt"; then
        tmpmnt=""
    else
        ret=1
    fi
fi

if losetup -d "$freeloop"; then
    freeloop=""
else
    ret=1
fi

if [ "$ret" -eq 0 ] && [ "$mode" = "Shrink" ]; then
    echo "truncate persistent file ..."
    truncate "$file" -s "${total}M"
    ret=$?
fi

echo ""
if [ "$ret" -eq 0 ]; then
    echo "======= SUCCESS ========="
else
    echo "======= FAILED ========="
fi
echo ""
exit "$ret"
