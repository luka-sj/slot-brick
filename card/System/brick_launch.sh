#!/bin/sh
set -u

root="${1:?slot root}"
base="$(dirname "$root")"
update="$base/.slot-update"
logs="$root/Logs"
GPIO="${BRICK_GPIO_SYS:-/sys/class/gpio}"
TRIMUI="${BRICK_TRIMUI_BIN:-/usr/trimui/bin}"
UPTIME="${BRICK_UPTIME:-/proc/uptime}"
POWEROFF="${BRICK_POWEROFF:-poweroff}"
PAUSE="${BRICK_PAUSE:-1}"
KILLALL="${BRICK_KILLALL:-killall}"
INITD="${BRICK_INITD:-/etc/init.d}"
mkdir -p "$logs"

pin() {
	[ -d "$GPIO/gpio$1" ] || echo "$1" > "$GPIO/export"
	echo "$2" > "$GPIO/gpio$1/direction"
	[ -z "${3:-}" ] || echo "$3" > "$GPIO/gpio$1/value"
}
pin 107 out 1 2> /dev/null
pin 227 out 0 2> /dev/null
pin 243 in 2> /dev/null

case "$("$TRIMUI/systemval" usbmode 2> /dev/null)" in
	dock) "$TRIMUI/usb_dock.sh" ;;
	host) "$TRIMUI/usb_host.sh" ;;
	*) "$TRIMUI/usb_device.sh" ;;
esac > /dev/null 2>&1

$KILLALL -15 wpa_supplicant 2> /dev/null
$KILLALL -9 udhcpc 2> /dev/null
[ -x "$INITD/hciattach" ] && "$INITD/hciattach" stop > /dev/null 2>&1
$KILLALL hciattach 2> /dev/null

say() {
	echo "brick_launch: $*" >> "$logs/slot.log"
}

seconds() {
	cut -d. -f1 "$UPTIME"
}

roll_back() {
	[ -f "$update/pending" ] && [ -d "$update/old" ] || return 0
	(cd "$update/old" && find . -type f) | while read -r f; do
		f="${f#./}"
		mkdir -p "$(dirname "$base/$f")"
		mv -f "$update/old/$f" "$base/$f"
	done
	rm -rf "$update"
	sync
	say "update rolled back"
}

quick=0
while :; do
	[ -f "$logs/slot.log" ] && mv -f "$logs/slot.log" "$logs/slot.previous.log"
	started="$(seconds)"
	(cd "$root/System" && SLOT_ROOT="$root" SLOT_OS=1 exec ./slot) >> "$logs/slot.log" 2>&1
	code=$?
	ran=$(($(seconds) - started))
	say "slot exited with $code after $ran s"
	case "$code" in
		64)
			sync
			$POWEROFF
			exit 0
			;;
		66)
			sync
			quick=0
			continue
			;;
	esac
	roll_back
	if [ "$ran" -lt 10 ]; then
		quick=$((quick + 1))
	else
		quick=0
	fi
	if [ "$quick" -ge 3 ]; then
		say "three quick exits, handing back to TrimUI"
		exit 1
	fi
	sleep "$PAUSE"
done
