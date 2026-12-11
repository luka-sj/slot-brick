#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
LAUNCH="$HERE/System/brick_launch.sh"
HOOK="$HERE/System/brick_hook.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

slot_at() {
	mkdir -p "$1/System"
	cat > "$1/System/slot" <<-'EOF'
		#!/bin/sh
		echo "run root=$SLOT_ROOT os=$SLOT_OS" >> "$FAKE/runs"
		next="$(head -n 1 "$FAKE/plan")"
		sed -i '1d' "$FAKE/plan"
		set -- $next
		echo "$(($(cut -d. -f1 "$FAKE/uptime") + $2)).00 0.00" > "$FAKE/uptime"
		exit "$1"
	EOF
	chmod +x "$1/System/slot"
}

reset() {
	rm -rf "$TMP/card" "$TMP/fake"
	mkdir -p "$TMP/fake/gpio/gpio107" "$TMP/fake/gpio/gpio227" "$TMP/fake/gpio/gpio243" "$TMP/fake/trimui"
	: > "$TMP/fake/gpio/export"
	echo "100.00 0.00" > "$TMP/fake/uptime"
	: > "$TMP/fake/runs"
	printf '#!/bin/sh\necho data\n' > "$TMP/fake/trimui/systemval"
	printf '#!/bin/sh\necho device >> "%s"\n' "$TMP/fake/usb" > "$TMP/fake/trimui/usb_device.sh"
	printf '#!/bin/sh\necho off >> "%s"\n' "$TMP/fake/poweroff" > "$TMP/fake/off"
	: > "$TMP/fake/mounts"
	printf '#!/bin/sh\necho "$*" >> "%s"\n' "$TMP/fake/mounted" > "$TMP/fake/mount"
	chmod +x "$TMP/fake/mount"
	mkdir -p "$TMP/fake/initd"
	for service in hciattach wpa_supplicant; do
		printf '#!/bin/sh\necho "%s $1" >> "%s"\n' "$service" "$TMP/fake/services" > "$TMP/fake/initd/$service"
		chmod +x "$TMP/fake/initd/$service"
	done
	chmod +x "$TMP/fake/trimui/systemval" "$TMP/fake/trimui/usb_device.sh" "$TMP/fake/off"
	slot_at "$TMP/card/Slot"
	echo "#!/bin/sh" > "$TMP/card/Slot/System/brick_udhcpc.sh"
	chmod 644 "$TMP/card/Slot/System/brick_udhcpc.sh"
}

plan() {
	printf '%s\n' "$@" > "$TMP/fake/plan"
}

launch() {
	FAKE="$TMP/fake" BRICK_GPIO_SYS="$TMP/fake/gpio" BRICK_TRIMUI_BIN="$TMP/fake/trimui" \
		BRICK_UPTIME="$TMP/fake/uptime" BRICK_POWEROFF="$TMP/fake/off" BRICK_PAUSE=0 \
		BRICK_KILLALL=true BRICK_INITD="$TMP/fake/initd" BRICK_ROM="$TMP/fake/rom" BRICK_WATCH=0 BRICK_RUN="$TMP/fake/run" \
		BRICK_MOUNTS="$TMP/fake/mounts" BRICK_MOUNT="$TMP/fake/mount" sh "$LAUNCH" "$TMP/card/Slot"
}

runs() {
	wc -l < "$TMP/fake/runs" | tr -d ' '
}

reset
plan "66 3" "64 40"
launch && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "an update then power off exited $rc"
[ "$(runs)" = 2 ] || fail "an update did not restart slot once: $(runs) runs"
[ -f "$TMP/fake/poweroff" ] || fail "exit 64 did not power off"
grep -q "run root=$TMP/card/Slot os=1" "$TMP/fake/runs" || fail "slot did not get SLOT_ROOT and SLOT_OS=1"
[ "$(cat "$TMP/fake/gpio/gpio107/value")" = 1 ] || fail "the 5 V rail pin was not set high"
[ "$(cat "$TMP/fake/gpio/gpio227/value")" = 0 ] || fail "the rumble pin was not set low"
[ "$(cat "$TMP/fake/gpio/gpio243/direction")" = in ] || fail "the FN pin was not set to input"
[ "$(cat "$TMP/fake/usb")" = device ] || fail "the USB port was not put in device mode"
grep -qx "hciattach stop" "$TMP/fake/services" || fail "TrimUI's hciattach was not stopped"
grep -qx "wpa_supplicant stop" "$TMP/fake/services" || fail "TrimUI's Wi-Fi service was not stopped"
[ -x "$TMP/card/Slot/System/brick_udhcpc.sh" ] || fail "the launcher did not make the card scripts executable"
[ -d "$TMP/fake/run" ] || fail "the launcher did not make /run"
grep -q "tmpfs.*$TMP/fake/run" "$TMP/fake/mounted" || fail "the launcher did not mount a tmpfs on /run"

grep -q "exited with 64" "$TMP/card/Slot/Logs/slot.log" || fail "the last run's exit is not in slot.log"
grep -q "exited with 66" "$TMP/card/Slot/Logs/slot.previous.log" || fail "the run before is not in slot.previous.log"

reset
mkdir -p "$TMP/fake/run"
echo "tmpfs $TMP/fake/run tmpfs rw 0 0" > "$TMP/fake/mounts"
plan "64 40"
launch && rc=0 || rc=$?
[ ! -f "$TMP/fake/mounted" ] || fail "the launcher mounted /run a second time"

reset
plan "0 30" "64 40"
launch && rc=0 || rc=$?
[ "$(runs)" = 2 ] || fail "a restart did not start slot again: $(runs) runs"

reset
plan "1 2" "1 2" "1 2" "64 40"
launch && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "three quick exits returned $rc, not 1"
[ "$(runs)" = 3 ] || fail "three quick exits ran slot $(runs) times"
[ ! -f "$TMP/fake/poweroff" ] || fail "three quick exits powered off"
grep -q "handing back to TrimUI" "$TMP/card/Slot/Logs/slot.log" || fail "the hand back is not logged"

reset
plan "1 2" "1 2" "0 30" "1 2" "1 2" "64 40"
launch && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "a long run between quick exits did not reset the count: exited $rc"
[ "$(runs)" = 6 ] || fail "a long run between quick exits ran slot $(runs) times, not 6"

reset
mkdir -p "$TMP/card/.slot-update/old/Slot/System"
echo old > "$TMP/card/.slot-update/old/Slot/System/core.so"
echo new > "$TMP/card/Slot/System/core.so"
: > "$TMP/card/.slot-update/pending"
plan "1 2" "64 40"
launch && rc=0 || rc=$?
[ "$(cat "$TMP/card/Slot/System/core.so")" = old ] || fail "a failed update was not rolled back"
[ ! -d "$TMP/card/.slot-update" ] || fail "the rollback left .slot-update"
[ "$(runs)" = 2 ] || fail "slot did not start again after the rollback"

reset
mkdir -p "$TMP/card/.slot-update/old/Slot/System"
echo old > "$TMP/card/.slot-update/old/Slot/System/core.so"
echo new > "$TMP/card/Slot/System/core.so"
: > "$TMP/card/.slot-update/pending"
plan "66 3" "64 40"
launch && rc=0 || rc=$?
[ "$(cat "$TMP/card/Slot/System/core.so")" = new ] || fail "exit 66 rolled back the new files"

echo "#!/bin/sh brick_launch.sh, the new hook" > "$TMP/hook-new"
reset
cp "$TMP/hook-new" "$TMP/card/Slot/System/brick_hook.sh"
echo "#!/bin/sh brick_launch.sh, an older hook" > "$TMP/fake/trimui/runtrimui.sh"
plan "64 40"
launch && rc=0 || rc=$?
cmp -s "$TMP/hook-new" "$TMP/fake/trimui/runtrimui.sh" || fail "an older installed hook was not replaced"
grep -q "boot hook updated" "$TMP/card/Slot/Logs/slot.log" || fail "the hook update is not logged"

reset
cp "$TMP/hook-new" "$TMP/card/Slot/System/brick_hook.sh"
echo "TrimUI's own start-up" > "$TMP/fake/trimui/runtrimui.sh"
plan "64 40"
launch && rc=0 || rc=$?
[ "$(cat "$TMP/fake/trimui/runtrimui.sh")" = "TrimUI's own start-up" ] || fail "TrimUI's own start-up was replaced without the hook installed"

reset
echo "#!/bin/sh brick_launch.sh, the hook" > "$TMP/fake/trimui/runtrimui.sh"
echo "TrimUI's own start-up" > "$TMP/fake/trimui/runtrimui-stock.sh"
: > "$TMP/card/Slot/UNINSTALL"
plan "64 40"
launch && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "UNINSTALL returned $rc, not 1"
[ "$(cat "$TMP/fake/trimui/runtrimui.sh")" = "TrimUI's own start-up" ] || fail "UNINSTALL did not put TrimUI's start-up back"
[ "$(runs)" = 0 ] || fail "UNINSTALL still started slot"
[ ! -f "$TMP/fake/services" ] || fail "UNINSTALL stopped TrimUI's services: $(cat "$TMP/fake/services")"

reset
echo "#!/bin/sh brick_launch.sh, the hook" > "$TMP/fake/trimui/runtrimui.sh"
mkdir -p "$TMP/fake/rom$TMP/fake/trimui"
echo "TrimUI's factory start-up" > "$TMP/fake/rom$TMP/fake/trimui/runtrimui.sh"
: > "$TMP/card/Slot/UNINSTALL"
plan "64 40"
launch && rc=0 || rc=$?
[ "$(cat "$TMP/fake/trimui/runtrimui.sh")" = "TrimUI's factory start-up" ] || fail "UNINSTALL without a saved start-up did not use the factory copy"

hook_root() {
	mkdir -p "$1/System"
	printf '#!/bin/sh\necho "%s $1" >> "%s"\n' "$2" "$TMP/hook" > "$1/System/brick_launch.sh"
}

hook() {
	printf '#!/bin/sh\necho stock >> "%s"\n' "$TMP/hook" > "$TMP/stock.sh"
	BRICK_HOOK_STOCK="$TMP/stock.sh" BRICK_HOOK_ROOTS="$TMP/h/card/Slot $TMP/h/udisk/Slot" \
		BRICK_HOOK_CARD_DEV="$TMP/no-card" BRICK_HOOK_MOUNTS="$TMP/mounts" BRICK_HOOK_WAITS=0 \
		BRICK_HOOK_LOG="$TMP/hook.log" sh "$HOOK"
}

echo "/dev/by-name/UDISK /mnt/UDISK ext4 rw 0 0" > "$TMP/mounts"
rm -rf "$TMP/h" "$TMP/hook"
hook_root "$TMP/h/card/Slot" card
hook_root "$TMP/h/udisk/Slot" udisk
hook
[ "$(head -n 1 "$TMP/hook")" = "card $TMP/h/card/Slot" ] || fail "the hook did not start the card's slot first: $(head -n 1 "$TMP/hook")"
[ "$(tail -n 1 "$TMP/hook")" = stock ] || fail "the hook did not start TrimUI after slot handed back"
[ "$(wc -l < "$TMP/hook" | tr -d ' ')" = 2 ] || fail "the hook started more than one slot"

rm -rf "$TMP/hook"
: > "$TMP/h/card/Slot/DISABLE_BOOT"
hook
[ "$(head -n 1 "$TMP/hook")" = "udisk $TMP/h/udisk/Slot" ] || fail "DISABLE_BOOT on the card did not move to internal storage"

rm -rf "$TMP/h" "$TMP/hook"
hook
[ "$(cat "$TMP/hook")" = stock ] || fail "with no slot-brick the hook did not start TrimUI"

rm -rf "$TMP/hook"
mkdir -p "$TMP/rom/usr/trimui/bin"
printf '#!/bin/sh\necho factory >> "%s"\n' "$TMP/hook" > "$TMP/rom/usr/trimui/bin/runtrimui.sh"
BRICK_HOOK_STOCK="$TMP/missing.sh" BRICK_HOOK_ROM="$TMP/rom" BRICK_HOOK_ROOTS="$TMP/h/card/Slot" \
	BRICK_HOOK_CARD_DEV="$TMP/no-card" BRICK_HOOK_MOUNTS="$TMP/mounts" BRICK_HOOK_WAITS=0 \
	BRICK_HOOK_LOG="$TMP/hook.log" sh "$HOOK"
[ "$(cat "$TMP/hook")" = factory ] || fail "without a saved start-up the hook did not start TrimUI's factory copy"
grep -q "starting TrimUI" "$TMP/hook.log" || fail "the hook did not log starting TrimUI"

if [ "$FAILS" -gt 0 ]; then
	echo "brick_launch: $FAILS failed"
	exit 1
fi
echo "brick_launch: all passed"
