#!/bin/sh
set -u

SYS="${BRICK_RFKILL_SYS:-/sys/class/rfkill}"

case "${1:-}" in
block) want=1 ;;
unblock) want=0 ;;
*) want= ;;
esac

case "${2:-}" in
wifi) type=wlan ;;
bluetooth) type=bluetooth ;;
*) type= ;;
esac

if [ -z "$want" ] || [ -z "$type" ]; then
	echo "usage: brick_rfkill.sh block|unblock wifi|bluetooth" >&2
	exit 2
fi

status=0
for dev in "$SYS"/rfkill*; do
	[ -f "$dev/type" ] || continue
	[ "$(cat "$dev/type" 2>/dev/null)" = "$type" ] || continue
	[ "$(cat "$dev/soft" 2>/dev/null)" = "$want" ] && continue
	{ echo "$want" > "$dev/soft"; } 2>/dev/null || status=1
done
exit "$status"
