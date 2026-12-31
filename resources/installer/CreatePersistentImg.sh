#!/bin/bash
set -o pipefail

size=1024
fstype=ext4
label=casper-rw
config=''
outputfile=persistence.dat
use_luks=0
keyfile=""
freeloop=""
mapper_name=""
tmpmnt=""
created_output=0
setup_done=0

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
    if [ "$created_output" -eq 1 ] && [ "$setup_done" -ne 1 ] && [ -n "$outputfile" ] && [ -f "$outputfile" ]; then
        rm -f "$outputfile" 2>/dev/null || true
    fi
}
trap cleanup EXIT

print_usage() {
    echo 'Usage:  sudo ./CreatePersistentImg.sh [ -s size ] [ -t fstype ] [ -l LABEL ] [ -c CFG ] [ -e ]'
    echo '  OPTION: (optional)'
    echo '   -s size in MB, default is 1024'
    echo '   -t filesystem type, default is ext4  ext2/ext3/ext4/xfs are supported now'
    echo '   -l label, default is casper-rw'
    echo '   -c configfile name inside the persistence file. File content is "/ union"'
    echo '   -o outputfile name, default is persistence.dat'
    echo '   -e enable encryption, disabled by default (only few distros support this)'
    echo ''
}

print_err() {
    echo "" >&2
    echo "$*" >&2
    echo "" >&2
}

uid=$(id -u)
if [ "$uid" -ne 0 ]; then
    print_err "Please use sudo or run the script as root."
    exit 1
fi

while [ -n "$1" ]; do
    if [ "$1" = "-s" ]; then
        shift
        size=$1
    elif [ "$1" = "-t" ]; then
        shift
        fstype=$1
    elif [ "$1" = "-l" ]; then
        shift
        label=$1
    elif [ "$1" = "-c" ]; then
        shift
        config=$1
    elif [ "$1" = "-o" ]; then
        shift
        outputfile=$1
    elif [ "$1" = "-e" ]; then
        use_luks=1
    elif [ "$1" = "-h" ] || [ "$1" = "--help" ]; then
        setup_done=1
        print_usage
        exit 0
    else
        print_usage
        exit 1
    fi
    shift
done

if [ -z "$label" ]; then
    print_err "The label can NOT be empty."
    exit 1
fi

if echo "$size" | grep -q "^[0-9][0-9]*$"; then
    vtMinSize=1
    if [ "$fstype" = "xfs" ]; then
        vtMinSize=16
    fi
    if [ "$size" -lt "$vtMinSize" ]; then
        print_err "size too small ($size)"
        exit 1
    fi
else
    print_err "Invalid size $size"
    exit 1
fi

if echo "$fstype" | grep -q '^ext[234]$'; then
    fsopt='-E nodiscard'
elif [ "$fstype" = "xfs" ]; then
    fsopt='-K'
else
    print_err "unsupported file system $fstype"
    exit 1
fi

if [ "$use_luks" -eq 1 ]; then
    old_umask=$(umask)
    umask 077
    keyfile=$(mktemp /tmp/bl_pkey_XXXXXX)
    if [ -t 0 ]; then
        IFS= read -r -s -p "Encryption passphrase: " passphrase
        echo
        printf '%s' "$passphrase" > "$keyfile"
        unset passphrase
    else
        cat > "$keyfile"
    fi
    umask "$old_umask"
    if [ ! -s "$keyfile" ]; then
        print_err "Empty encryption passphrase."
        exit 1
    fi
fi

mkdir -p "$(dirname "$outputfile")"

# 00->ff avoid sparse file
created_output=1
dd if=/dev/zero bs=1M count="$size" status=none | tr '\000' '\377' > "$outputfile" || exit 1
sync

freeloop=$(losetup -f --show "$outputfile") || exit 1
target_dev="$freeloop"

if [ "$use_luks" -eq 1 ]; then
    mapper_name="persist_decrypted_$$"
    cryptsetup -q luksFormat --type luks2 --key-file "$keyfile" "$freeloop" || exit 1
    cryptsetup -q luksOpen --key-file "$keyfile" "$freeloop" "$mapper_name" || exit 1
    target_dev="/dev/mapper/$mapper_name"
fi

mkfs -t "$fstype" $fsopt -L "$label" "$target_dev" || exit 1
sync

if [ -n "$config" ]; then
    tmpmnt=$(mktemp -d /tmp/bl_pmnt_XXXXXX)
    mount "$target_dev" "$tmpmnt" || { print_err "Failed to mount persistence image to write $config"; exit 1; }
    echo '/ union' > "$tmpmnt/$config" || { print_err "Failed to write $config inside persistence image"; exit 1; }
    sync
    umount "$tmpmnt" || exit 1
    rmdir "$tmpmnt" || exit 1
    tmpmnt=""
fi

if [ -n "$mapper_name" ]; then
    cryptsetup luksClose "$mapper_name" || exit 1
    mapper_name=""
fi

losetup -d "$freeloop" || exit 1
freeloop=""
setup_done=1
