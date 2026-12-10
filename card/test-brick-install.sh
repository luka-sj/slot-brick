#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/trimui/app/MainUI"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

reset() {
	rm -rf "$TMP/card" "$TMP/bin" "$TMP/rebooted"
	mkdir -p "$TMP/card/Slot/System" "$TMP/bin"
	echo "#!/bin/sh brick_launch.sh, the hook" > "$TMP/card/Slot/System/brick_hook.sh"
	echo "TrimUI's own start-up" > "$TMP/bin/runtrimui.sh"
	printf '#!/bin/sh\n: > "%s"\n' "$TMP/rebooted" > "$TMP/reboot"
	chmod +x "$TMP/reboot"
}

install() {
	BRICK_CARD="$TMP/card" BRICK_TRIMUI_BIN="$TMP/bin" BRICK_REBOOT="$TMP/reboot" sh "$SCRIPT"
}

reset
install && rc=0 || rc=$?
cmp -s "$TMP/card/Slot/System/brick_hook.sh" "$TMP/bin/runtrimui.sh" || fail "the hook was not installed"
[ "$(cat "$TMP/bin/runtrimui-stock.sh")" = "TrimUI's own start-up" ] || fail "TrimUI's start-up was not kept"
[ -x "$TMP/bin/runtrimui.sh" ] || fail "the installed hook is not executable"
[ -f "$TMP/rebooted" ] || fail "the install did not restart the Brick"

reset
cp "$TMP/card/Slot/System/brick_hook.sh" "$TMP/bin/runtrimui.sh"
echo "TrimUI's own start-up" > "$TMP/bin/runtrimui-stock.sh"
install && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "with the hook installed the installer returned $rc, not 1"
[ "$(cat "$TMP/bin/runtrimui-stock.sh")" = "TrimUI's own start-up" ] || fail "a second run overwrote TrimUI's saved start-up"
[ ! -f "$TMP/rebooted" ] || fail "with the hook installed the installer restarted the Brick"

reset
: > "$TMP/card/Slot/UNINSTALL"
install && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "with UNINSTALL the installer returned $rc, not 1"
[ "$(cat "$TMP/bin/runtrimui.sh")" = "TrimUI's own start-up" ] || fail "UNINSTALL did not stop the install"
[ ! -f "$TMP/rebooted" ] || fail "with UNINSTALL the installer restarted the Brick"

reset
rm "$TMP/card/Slot/System/brick_hook.sh"
install && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "with no slot-brick on the card the installer returned $rc, not 1"
[ "$(cat "$TMP/bin/runtrimui.sh")" = "TrimUI's own start-up" ] || fail "with no slot-brick the start-up was changed"
[ ! -f "$TMP/rebooted" ] || fail "with no slot-brick the installer restarted the Brick"

if [ "$FAILS" -gt 0 ]; then
	echo "brick_install: $FAILS failed"
	exit 1
fi
echo "brick_install: all passed"
