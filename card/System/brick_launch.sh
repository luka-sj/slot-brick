#!/bin/sh
set -u

root="${1:?slot root}"
base="$(dirname "$root")"
update="$base/.slot-update"
logs="$root/Logs"
GPIO="${BRICK_GPIO_SYS:-/sys/class/gpio}"
TRIMUI="${BRICK_TRIMUI_BIN:-/usr/trimui/bin}"
ROM="${BRICK_ROM:-/rom}"
UPTIME="${BRICK_UPTIME:-/proc/uptime}"
POWEROFF="${BRICK_POWEROFF:-poweroff}"
PAUSE="${BRICK_PAUSE:-1}"
KILLALL="${BRICK_KILLALL:-killall}"
INITD="${BRICK_INITD:-/etc/init.d}"
WATCH="${BRICK_WATCH:-30}"
RUNDIR="${BRICK_RUN:-/run}"
MOUNTS="${BRICK_MOUNTS:-/proc/mounts}"
MOUNT="${BRICK_MOUNT:-mount}"
hook_at="$TRIMUI/runtrimui.sh"
stock_at="$TRIMUI/runtrimui-stock.sh"
mkdir -p "$logs"
[ -f "$logs/slot.log" ] && mv -f "$logs/slot.log" "$logs/slot.previous.log"

say() {
	echo "brick_launch: $*" >> "$logs/slot.log"
}

seconds() {
	cut -d. -f1 "$UPTIME"
}

put_hook() {
	cp "$1" "$hook_at.new" && chmod 755 "$hook_at.new" && mv -f "$hook_at.new" "$hook_at" && sync
}

if grep -q brick_launch.sh "$hook_at" 2> /dev/null; then
	if [ -f "$root/UNINSTALL" ]; then
		stock="$stock_at"
		[ -f "$stock" ] || stock="$ROM$TRIMUI/runtrimui.sh"
		put_hook "$stock" && say "boot hook removed, TrimUI starts from now on"
		exit 1
	fi
	cmp -s "$root/System/brick_hook.sh" "$hook_at" ||
		{ put_hook "$root/System/brick_hook.sh" && say "boot hook updated"; }
fi

[ -d "$RUNDIR" ] || mkdir -p "$RUNDIR"
grep -q " $RUNDIR " "$MOUNTS" || $MOUNT -t tmpfs -o mode=0755,nosuid,nodev tmpfs "$RUNDIR"
chmod 755 "$root/System/slot" "$root/System/"*.sh 2> /dev/null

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

stop_service() {
	[ -x "$INITD/$1" ] && "$INITD/$1" stop > /dev/null 2>&1
}

trimui_wifi() {
	for p in $(pidof wpa_supplicant); do
		grep -q /etc/wifi/ "/proc/$p/cmdline" 2> /dev/null && return 0
	done
	return 1
}

stop_service wpa_supplicant
stop_service hciattach
$KILLALL -15 wpa_supplicant 2> /dev/null
$KILLALL -9 udhcpc 2> /dev/null
$KILLALL hciattach 2> /dev/null

(
	n=0
	while [ "$n" -lt "$WATCH" ]; do
		sleep 1
		if trimui_wifi; then
			stop_service wpa_supplicant
			say "stopped TrimUI's Wi-Fi again"
		fi
		if pidof hciattach > /dev/null; then
			stop_service hciattach
			say "stopped TrimUI's hciattach again"
		fi
		n=$((n + 1))
	done
) < /dev/null > /dev/null 2>&1 &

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
first=1
while :; do
	[ "$first" = 1 ] || mv -f "$logs/slot.log" "$logs/slot.previous.log"
	first=0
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
