#!/bin/sh
SD="${SLOT_ROOT:-/mnt/SDCARD/Slot}"
UDISK="${BRICK_UDISK:-/mnt/UDISK}"
MOUNTS="${BRICK_MOUNTS:-/proc/mounts}"
for pid in $(pidof syncthing); do kill "$pid"; done
n=0
while pidof syncthing > /dev/null && [ "$n" -lt 5 ]; do sleep 1; n=$((n + 1)); done
grep -q " $UDISK " "$MOUNTS" || exit 3
mkdir -p "$UDISK/syncthing" "$SD/Logs"
chmod +x "$SD/System/syncthing/syncthing" 2> /dev/null
export HOME="$SD"
export SSL_CERT_FILE="$SD/System/syncthing/cacert.pem"
cd "$SD" || exit 2
exec "$SD/System/syncthing/syncthing" serve --home="$UDISK/syncthing" --no-browser --no-upgrade \
	--gui-address=0.0.0.0:8384 --log-file="$SD/Logs/syncthing.log" \
	--log-max-size=262144 --log-max-old-files=1 < /dev/null
