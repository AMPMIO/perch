#!/bin/sh
# Read-only full backup of a Car Thing over adb, before Perch changes anything on it:
# every named partition + the eMMC boot areas, plus the writable data partition as files.
# The stock adbd has no exec-out, so each image is gzipped on the device into scratch space on
# the data partition, pulled, verified by SHA-256 against the raw device, then deleted.
#
#   scripts/device-backup.sh            -> ~/Perch Backups/<serial>-<date>/
#   OUT=/some/dir scripts/device-backup.sh
#   ANDROID_SERIAL=<serial> ...          (pick a device when several are plugged in)
set -e
ADB="${ADB:-$(command -v adb || echo /opt/homebrew/bin/adb)}"
sh_() { "$ADB" shell "$@" | tr -d '\r'; }
SERIAL="$("$ADB" get-serialno | tr -d '\r\n')"
[ -n "$SERIAL" ] && [ "$SERIAL" != "unknown" ] || { echo "no Car Thing found over adb"; exit 1; }
D="${OUT:-$HOME/Perch Backups/$SERIAL-$(date +%Y%m%d-%H%M)}"
TMP=/var/perch-backup
mkdir -p "$D"
echo "backing up $SERIAL to $D"
sh_ "mkdir -p $TMP"
sh_ 'cat /proc/partitions' > "$D/partitions.txt"
sh_ 'cat /etc/sw-versions 2>/dev/null; cat /proc/cmdline' > "$D/version.txt"
PARTS="${PARTS:-bootloader reserved env fip_a fip_b logo dtbo_a dtbo_b vbmeta_a vbmeta_b boot_a boot_b misc settings system_a system_b mmcblk0boot0 mmcblk0boot1}"
bad=0
for p in $PARTS; do
  # adbd doesn't pass exit codes through, so ask for an answer instead
  [ "$(sh_ "[ -b /dev/$p ] && echo y")" = "y" ] || continue
  start=$(date +%s)
  echo "reading $p ..."
  sh_ "dd if=/dev/$p bs=1048576 2>/dev/null | gzip -1 > $TMP/$p.img.gz; sha256sum /dev/$p | cut -d' ' -f1 > $TMP/$p.sha"
  "$ADB" pull "$TMP/$p.img.gz" "$D/$p.img.gz" >/dev/null
  dev=$(sh_ "cat $TMP/$p.sha" | tr -d '\n ')
  mac=$(gzip -dc "$D/$p.img.gz" | shasum -a 256 | cut -d' ' -f1)
  raw=$(gzip -dc "$D/$p.img.gz" | wc -c | tr -d ' ')
  if [ "$dev" = "$mac" ]; then ok=OK; else ok=MISMATCH; bad=1; fi
  sh_ "rm -f $TMP/$p.img.gz $TMP/$p.sha"
  echo "$mac  $p.img  ($raw bytes, device check $ok, $(( $(date +%s) - start ))s)" | tee -a "$D/SHA256SUMS"
done
sh_ "cd /var && tar czf /tmp/data-files.tgz --exclude=./perch-backup --exclude=./lib . 2>/dev/null" >/dev/null
"$ADB" pull /tmp/data-files.tgz "$D/data-files.tgz" >/dev/null && sh_ "rm -f /tmp/data-files.tgz"
sh_ "rmdir $TMP 2>/dev/null" >/dev/null || true
echo "verified images: $(grep -c ' OK' "$D/SHA256SUMS")"
[ "$bad" = 0 ] || { echo "some images did not verify; keep this folder and try again"; exit 1; }
echo "backup complete: $D"
