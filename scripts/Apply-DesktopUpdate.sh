#!/bin/sh
# The editor verifies the ZIP checksum and app signature before launch.
set -eu
apply_update() {
    target=$1
    payload=$2
    stage=$3
    parent=$(dirname "$target")
    nonce=$(basename "$stage")
    incoming="$parent/.pixelforge-incoming-$nonce.app"
    backup="$parent/.pixelforge-backup-$nonce.app"
    case "$target" in /*.app) ;; *) return 1 ;; esac
    case "$payload" in "$stage"/payload/*.app) ;; *) return 1 ;; esac
    [ -d "$target" ] && [ ! -L "$target" ] && [ ! -e "$incoming" ] && [ ! -e "$backup" ] || return 1
    /usr/bin/ditto "$payload" "$incoming" || return 1
    /usr/bin/codesign --verify --deep --strict "$incoming" || return 1
    /bin/mv "$target" "$backup" || return 1
    if ! /bin/mv "$incoming" "$target"; then
        /bin/mv "$backup" "$target" || return 1
        return 1
    fi
    if ! /usr/bin/codesign --verify --deep --strict "$target"; then
        /bin/mv "$target" "$incoming" || return 1
        /bin/mv "$backup" "$target" || return 1
        return 1
    fi
    case "$backup" in "$parent"/.pixelforge-backup-pixelforge-update-*.app) /bin/rm -rf "$backup" ;; esac
}
if [ "$#" -gt 0 ] && [ "$1" = '--apply' ]; then
    shift
    apply_update "$1" "$2" "$3"
    exit $?
fi
pid=$1
stage=$2
target=$3
payload=$4
error_file=$5
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
[ "$script_dir" = "$stage" ] || exit 1
case "$(basename "$stage")" in pixelforge-update-*) ;; *) exit 1 ;; esac
case "$pid" in ''|*[!0-9]*|0) exit 1 ;; esac
case "$target" in /*.app) ;; *) exit 1 ;; esac
printf 'ready' > "$stage/ready"
count=0
while kill -0 "$pid" 2>/dev/null; do
    count=$((count + 1))
    if [ "$count" -ge 120 ]; then
        mkdir -p "$(dirname "$error_file")"
        printf '%s' 'Update cancelled because PixelForge did not close in time.' > "$error_file"
        exit 1
    fi
    sleep 1
done
parent=$(dirname "$target")
result=0
if [ -w "$parent" ]; then
    apply_update "$target" "$payload" "$stage" > "$stage/apply.log" 2>&1 || result=$?
else
    /usr/bin/osascript -e 'on run argv
        set cmd to "/bin/sh "
        repeat with arg in argv
            set cmd to cmd & quoted form of (contents of arg) & " "
        end repeat
        do shell script cmd with administrator privileges
    end run' "$stage/Apply-DesktopUpdate.sh" --apply "$target" "$payload" "$stage" > "$stage/apply.log" 2>&1 || result=$?
fi
if [ "$result" -ne 0 ]; then
    mkdir -p "$(dirname "$error_file")"
    printf '%s\n' 'The update could not be applied. The previous app was kept. Check permissions and try again.' > "$error_file"
    /usr/bin/open "$target" || true
    exit 1
fi
/usr/bin/open "$target"
case "$stage" in */pixelforge-update-*) /bin/rm -rf "$stage" ;; esac

