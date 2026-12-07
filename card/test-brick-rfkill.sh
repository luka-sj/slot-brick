#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/brick_rfkill.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

radio() {
	mkdir -p "$TMP/sys/$1"
	echo "$2" > "$TMP/sys/$1/type"
	echo "$3" > "$TMP/sys/$1/soft"
}

soft() {
	cat "$TMP/sys/$1/soft"
}

reset() {
	rm -rf "$TMP/sys" "$TMP/old"
	mkdir -p "$TMP/sys"
	radio rfkill0 bluetooth 1
	radio rfkill1 wlan 0
}

run() {
	BRICK_RFKILL_SYS="$TMP/sys" sh "$SCRIPT" "$@"
}

reset
run block wifi && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "block wifi exited $rc"
[ "$(soft rfkill1)" = 1 ] || fail "block wifi left wlan unblocked"
[ "$(soft rfkill0)" = 1 ] || fail "block wifi touched bluetooth"

reset
radio rfkill1 wlan 1
run unblock wifi && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "unblock wifi exited $rc"
[ "$(soft rfkill1)" = 0 ] || fail "unblock wifi left wlan blocked"
[ "$(soft rfkill0)" = 1 ] || fail "unblock wifi unblocked bluetooth"

reset
run unblock bluetooth && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "unblock bluetooth exited $rc"
[ "$(soft rfkill0)" = 0 ] || fail "unblock bluetooth left bluetooth blocked"
[ "$(soft rfkill1)" = 0 ] || fail "unblock bluetooth touched wlan"

reset
radio rfkill0 bluetooth 0
run block bluetooth && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "block bluetooth exited $rc"
[ "$(soft rfkill0)" = 1 ] || fail "block bluetooth left bluetooth unblocked"
[ "$(soft rfkill1)" = 0 ] || fail "block bluetooth blocked wlan"

reset
radio rfkill2 wlan 0
run block wifi || fail "block wifi with two wlan radios failed"
[ "$(soft rfkill1)" = 1 ] && [ "$(soft rfkill2)" = 1 ] || fail "block wifi missed a second wlan radio"

reset
touch -t 200001010000 "$TMP/sys/rfkill1/soft" "$TMP/old"
run unblock wifi && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "unblocking an unblocked radio exited $rc"
[ "$TMP/sys/rfkill1/soft" -nt "$TMP/old" ] && fail "unblocking an unblocked radio rewrote its soft"

reset
touch -t 200001010000 "$TMP/sys/rfkill0/soft" "$TMP/old"
run block bluetooth || fail "blocking a blocked radio failed"
[ "$TMP/sys/rfkill0/soft" -nt "$TMP/old" ] && fail "blocking a blocked radio rewrote its soft"

reset
rm "$TMP/sys/rfkill1/soft"
mkdir "$TMP/sys/rfkill1/soft"
run block wifi && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "a soft that cannot be written exited $rc, want 1"

rm -rf "$TMP/sys"
mkdir -p "$TMP/sys"
run block wifi && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "no radios at all exited $rc"

reset
run block 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "a missing radio exited $rc, want 2"
run block nfc 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "an unknown radio exited $rc, want 2"
run toggle wifi 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "an unknown verb exited $rc, want 2"
[ "$(soft rfkill0)" = 1 ] && [ "$(soft rfkill1)" = 0 ] || fail "a bad call changed a radio"

if [ "$FAILS" -eq 0 ]; then
	echo "brick_rfkill: all passed"
else
	echo "brick_rfkill: $FAILS failed"
	exit 1
fi
