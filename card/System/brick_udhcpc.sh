#!/bin/sh
set -u

IFCONFIG="${BRICK_IFCONFIG:-/bin/busybox ifconfig}"
ROUTE="${BRICK_ROUTE:-/bin/busybox route}"
RESOLV_CONF="${BRICK_RESOLV_CONF:-/etc/resolv.conf}"

iface="${interface:-wlan0}"

bound() {
	set -- "$iface" "${ip:-}"
	[ -n "${subnet:-}" ] && set -- "$@" netmask "$subnet"
	[ -n "${broadcast:-}" ] && set -- "$@" broadcast "$broadcast"
	$IFCONFIG "$@"
	if [ -n "${router:-}" ]; then
		while $ROUTE del default gw 0.0.0.0 dev "$iface" 2>/dev/null; do
			:
		done
		metric=0
		for r in $router; do
			$ROUTE add default gw "$r" dev "$iface" metric "$metric"
			metric=$((metric + 1))
		done
	fi
	{
		[ -n "${domain:-}" ] && echo "search $domain"
		for d in ${dns:-}; do
			echo "nameserver $d"
		done
	} > "$RESOLV_CONF"
}

case "${1:-}" in
deconfig) $IFCONFIG "$iface" 0.0.0.0 ;;
bound | renew) bound ;;
esac
exit 0
