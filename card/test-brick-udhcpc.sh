#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/brick_udhcpc.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

reset() {
	rm -rf "$TMP/bin" "$TMP"/*.log "$TMP/routes"
	mkdir -p "$TMP/bin"
	printf '#!/bin/sh\necho "$*" >> "%s"\n' "$TMP/ifconfig.log" > "$TMP/bin/ifconfig"
	{
		echo '#!/bin/sh'
		echo "echo \"\$*\" >> \"$TMP/route.log\""
		echo 'if [ "$1" = del ]; then'
		echo "	n=\$(cat \"$TMP/routes\" 2>/dev/null || echo 0)"
		echo '	[ "$n" -gt 0 ] || exit 1'
		echo "	echo \$((n - 1)) > \"$TMP/routes\""
		echo 'fi'
		echo 'exit 0'
	} > "$TMP/bin/route"
	chmod 755 "$TMP/bin/ifconfig" "$TMP/bin/route"
	echo 'nameserver 10.0.0.53' > "$TMP/resolv.conf"
	: > "$TMP/ifconfig.log"
	: > "$TMP/route.log"
	LEASE_IP=192.168.1.50
	LEASE_SUBNET=255.255.255.0
	LEASE_BROADCAST=192.168.1.255
	LEASE_ROUTER=192.168.1.1
	LEASE_DNS="192.168.1.1 8.8.8.8"
	LEASE_DOMAIN=lan
}

event() {
	BRICK_IFCONFIG="$TMP/bin/ifconfig" BRICK_ROUTE="$TMP/bin/route" \
		BRICK_RESOLV_CONF="$TMP/resolv.conf" \
		interface=wlan0 ip="$LEASE_IP" subnet="$LEASE_SUBNET" broadcast="$LEASE_BROADCAST" \
		router="$LEASE_ROUTER" dns="$LEASE_DNS" domain="$LEASE_DOMAIN" \
		sh "$SCRIPT" "$1"
}

reset
event deconfig && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "deconfig exited $rc"
[ "$(cat "$TMP/ifconfig.log")" = "wlan0 0.0.0.0" ] || fail "deconfig did not clear the address: $(cat "$TMP/ifconfig.log")"
[ -s "$TMP/route.log" ] && fail "deconfig touched the routes"
[ "$(cat "$TMP/resolv.conf")" = "nameserver 10.0.0.53" ] || fail "deconfig rewrote resolv.conf"

reset
echo 1 > "$TMP/routes"
event bound && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "bound exited $rc"
[ "$(cat "$TMP/ifconfig.log")" = "wlan0 192.168.1.50 netmask 255.255.255.0 broadcast 192.168.1.255" ] \
	|| fail "bound set the wrong address: $(cat "$TMP/ifconfig.log")"
[ "$(cat "$TMP/route.log")" = "del default gw 0.0.0.0 dev wlan0
del default gw 0.0.0.0 dev wlan0
add default gw 192.168.1.1 dev wlan0 metric 0" ] \
	|| fail "bound did not replace the default route: $(cat "$TMP/route.log")"
[ "$(cat "$TMP/resolv.conf")" = "search lan
nameserver 192.168.1.1
nameserver 8.8.8.8" ] || fail "bound wrote the wrong resolv.conf: $(cat "$TMP/resolv.conf")"

reset
LEASE_IP=192.168.1.51
event renew && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "renew exited $rc"
grep -q '^wlan0 192.168.1.51 netmask 255.255.255.0' "$TMP/ifconfig.log" || fail "renew did not set the address"
grep -q '^add default gw 192.168.1.1 dev wlan0' "$TMP/route.log" || fail "renew did not set the route"
grep -q '^nameserver 8.8.8.8$' "$TMP/resolv.conf" || fail "renew did not write resolv.conf"

reset
LEASE_ROUTER="192.168.1.1 192.168.1.2"
event bound || fail "bound with two routers failed"
grep -q '^add default gw 192.168.1.1 dev wlan0 metric 0$' "$TMP/route.log" || fail "the first router is not metric 0"
grep -q '^add default gw 192.168.1.2 dev wlan0 metric 1$' "$TMP/route.log" || fail "the second router is not metric 1"

reset
LEASE_SUBNET=
LEASE_BROADCAST=
LEASE_ROUTER=
LEASE_DOMAIN=
event bound || fail "a bare lease failed"
[ "$(cat "$TMP/ifconfig.log")" = "wlan0 192.168.1.50" ] || fail "a bare lease set more than the address: $(cat "$TMP/ifconfig.log")"
[ -s "$TMP/route.log" ] && fail "a lease with no router touched the routes"
grep -q '^search' "$TMP/resolv.conf" && fail "a lease with no domain wrote a search line"
grep -q '^nameserver 192.168.1.1$' "$TMP/resolv.conf" || fail "a bare lease lost its nameservers"

for verb in leasefail nak; do
	reset
	event "$verb" && rc=0 || rc=$?
	[ "$rc" = 0 ] || fail "$verb exited $rc"
	[ -s "$TMP/ifconfig.log" ] && fail "$verb touched the address"
	[ -s "$TMP/route.log" ] && fail "$verb touched the routes"
	[ "$(cat "$TMP/resolv.conf")" = "nameserver 10.0.0.53" ] || fail "$verb rewrote resolv.conf"
done

if [ "$FAILS" -eq 0 ]; then
	echo "brick_udhcpc: all passed"
else
	echo "brick_udhcpc: $FAILS failed"
	exit 1
fi
