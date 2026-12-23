#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
START="$HERE/System/syncthing/start.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

reset() {
	rm -rf "$TMP/card" "$TMP/udisk" "$TMP/bin" "$TMP/out"
	mkdir -p "$TMP/card/System/syncthing" "$TMP/udisk" "$TMP/bin"
	cat > "$TMP/card/System/syncthing/syncthing" <<-'FAKE'
		#!/bin/sh
		echo "$*" > "$OUT"
		echo "home=$HOME" >> "$OUT"
		echo "certs=$SSL_CERT_FILE" >> "$OUT"
	FAKE
	chmod +x "$TMP/card/System/syncthing/syncthing"
	printf '#!/bin/sh\nexit 1\n' > "$TMP/bin/pidof"
	chmod +x "$TMP/bin/pidof"
}

run_start() {
	PATH="$TMP/bin:$PATH" OUT="$TMP/out" SLOT_ROOT="$TMP/card" BRICK_UDISK="$TMP/udisk" \
		BRICK_MOUNTS="$TMP/mounts" sh "$START" > /dev/null 2>&1
}

reset
echo "tmpfs $TMP/udisk ext4 rw 0 0" > "$TMP/mounts"
code=0
run_start || code=$?
[ "$code" = 0 ] || fail "start exited $code with the internal storage mounted"
[ -f "$TMP/out" ] || fail "the program did not run"
args="$(head -n 1 "$TMP/out" 2> /dev/null || true)"
want="serve --home=$TMP/udisk/syncthing --no-browser --no-upgrade --gui-address=0.0.0.0:8384 --log-file=$TMP/card/Logs/syncthing.log --log-max-size=262144 --log-max-old-files=1"
[ "$args" = "$want" ] || fail "arguments were: $args"
grep -qxF "home=$TMP/card" "$TMP/out" || fail "HOME was not the card root"
grep -qxF "certs=$TMP/card/System/syncthing/cacert.pem" "$TMP/out" || fail "SSL_CERT_FILE was not the bundled CA list"
[ -d "$TMP/udisk/syncthing" ] || fail "the home folder was not made"
[ -d "$TMP/card/Logs" ] || fail "the log folder was not made"

reset
: > "$TMP/mounts"
code=0
run_start || code=$?
[ "$code" = 3 ] || fail "start exited $code without the internal storage mounted, wanted 3"
[ ! -e "$TMP/out" ] || fail "the program ran without the internal storage mounted"
[ ! -e "$TMP/udisk/syncthing" ] || fail "the home folder was made without the internal storage mounted"

if [ "$FAILS" -ne 0 ]; then
	echo "$FAILS failure(s)"
	exit 1
fi
echo "syncthing: all passed"
