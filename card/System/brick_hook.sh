#!/bin/sh
set -u

STOCK="${BRICK_HOOK_STOCK:-/usr/trimui/bin/runtrimui-stock.sh}"
ROOTS="${BRICK_HOOK_ROOTS:-/mnt/SDCARD/Slot /mnt/UDISK/Slot}"
CARD_DEV="${BRICK_HOOK_CARD_DEV:-/dev/mmcblk1}"
CARD="${BRICK_HOOK_CARD:-/mnt/SDCARD}"
UDISK="${BRICK_HOOK_UDISK:-/mnt/UDISK}"
MOUNTS="${BRICK_HOOK_MOUNTS:-/proc/mounts}"
WAITS="${BRICK_HOOK_WAITS:-60}"
LOG="${BRICK_HOOK_LOG:-/tmp/brick_hook.log}"

say() {
	echo "$(cut -d' ' -f1 /proc/uptime) $*" >> "$LOG"
}

mounted() {
	n=0
	while ! grep -q " $1 " "$MOUNTS" && [ "$n" -lt "$WAITS" ]; do
		sleep 0.5
		n=$((n + 1))
	done
	grep -q " $1 " "$MOUNTS"
}

mounted "$UDISK" || say "$UDISK not mounted"
if [ -b "$CARD_DEV" ]; then
	mounted "$CARD" || say "card in but $CARD not mounted"
fi

for root in $ROOTS; do
	if [ -f "$root/System/brick_launch.sh" ] && [ ! -f "$root/DISABLE_BOOT" ]; then
		say "starting slot-brick from $root"
		sh "$root/System/brick_launch.sh" "$root"
		say "slot-brick handed back with $?"
		break
	fi
done

[ -f "$STOCK" ] || STOCK="${BRICK_HOOK_ROM:-/rom}/usr/trimui/bin/runtrimui.sh"
say "starting TrimUI"
exec /bin/sh "$STOCK"
