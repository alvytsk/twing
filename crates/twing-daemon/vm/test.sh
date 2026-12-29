#!/bin/bash
# Runs as root inside the VM. Prints one line per check and a final result.
limit=/sys/class/power_supply/BAT0/charge_control_end_threshold
fake=/sys/kernel/debug/fake
state=/var/lib/twing/state.toml
failed=0

check() { # name, expected, actual
	if [ "$2" = "$3" ]; then
		echo "ok   $1"
	else
		echo "FAIL $1: expected '$2', got '$3'"
		failed=$((failed + 1))
	fi
}
service=(io.github.alvytsk.Twing /io/github/alvytsk/Twing io.github.alvytsk.Twing.Charge1)
get() { busctl get-property "${service[@]}" "$1" | cut -d' ' -f2- | tr -d '"'; }
as() { setpriv --reuid="$1" --regid="$1" --clear-groups "${@:2}"; }
call() { # user ID, method and arguments; prints ok or the error
	local text
	if text=$(as "$1" busctl call "${service[@]}" "${@:2}" 2>&1); then echo ok; else echo "$text"; fi
}
wait_for() { # expected, command
	for _ in $(seq 50); do
		[ "$("${@:2}")" = "$1" ] && break
		sleep 0.1
	done
	"${@:2}"
}
shown() { echo "$(get State) $(get Limit) $(get WantedLimit) $(cat $limit)"; }

check "service is running" active "$(wait_for active systemctl is-active twingd)"
check "remembered limit is applied at boot (DMN-001)" "limited 70 70 70" \
	"$(wait_for "limited 70 70 70" shown)"

# DMN-006 with the real Polkit and logind
denied="Call failed: not allowed to change the charge limit"
check "no session: denied" "$denied" "$(call 1001 SetLimit y 60)"
check "no session: can read" "y 70" \
	"$(as 1001 busctl get-property "${service[@]}" Limit)"
mkfifo -m 666 /tmp/commands
cat > /tmp/session <<'END'
while read -r line < /tmp/commands; do
	eval "busctl call $line" > /tmp/reply 2>&1 && echo ok > /tmp/reply
	mv /tmp/reply /tmp/result
done
END
systemd-run --quiet --unit=login --uid=user -p PAMName=twing-test -p TTYPath=/dev/tty1 \
	-p StandardInput=tty -E XDG_SEAT=seat0 -E XDG_VTNR=1 bash /tmp/session
session() { # method and arguments, called by the user in the active session
	rm -f /tmp/result
	echo "${service[*]} $*" > /tmp/commands
	wait_for yes sh -c '[ -e /tmp/result ] && echo yes' > /dev/null
	cat /tmp/result
}
check "active session: allowed without a password" ok "$(session SetLimit y 60)"
check "limit is applied" "limited 60 60 60" "$(shown)"
check "another user is still denied" "$denied" "$(call 1001 StartFullCharge)"
check "root is allowed" ok "$(call 0 SetLimit y 70)"
check "unsupported level (DMN-007)" "Call failed: the hardware does not support 90%" \
	"$(session SetLimit y 90)"
check "a user cannot take the name" 1 \
	"$(as 1000 busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus \
		RequestName su io.github.alvytsk.Twing 0 > /dev/null 2>&1; echo $?)"

# DMN-004
session SetLimit y 60 > /dev/null
check "start full charge" ok "$(session StartFullCharge)"
check "full charge is active" "full-charge 100 60 100" "$(shown)"
systemctl restart twingd
check "full charge survives a restart (DMN-003)" "full-charge 100 60 100" \
	"$(wait_for "full-charge 100 60 100" shown)"
echo 0 > $fake/FACP
check "unplugging restores the limit" "limited 60 60 60" "$(wait_for "limited 60 60 60" shown)"

check "start on battery" ok "$(session StartFullCharge)"
check "waits for AC" "waiting-for-ac 100 60 100" "$(shown)"
echo 1 > $fake/FACP
check "AC is noticed" full-charge "$(wait_for full-charge get State)"
systemctl stop twingd
check "stopping leaves the limit (DMN-012)" 100 "$(cat $limit)"
echo 0 > $fake/FACP
systemctl start twingd
check "unplugged while stopped (DMN-003)" "limited 60 60 60" \
	"$(wait_for "limited 60 60 60" shown)"

echo 1 > $fake/FACP
session StartFullCharge > /dev/null
echo 2 > $fake/FREJ
echo 0 > $fake/FACP
check "failed restore is shown (DMN-004)" "restore-failed 100 60 100" \
	"$(wait_for "restore-failed 100 60 100" shown)"
check "retry works" ok "$(session RetryRestore)"
check "limit is back" "limited 60 60 60" "$(shown)"

# DMN-005 with a real logind sleep. The kernel only freezes processes, because
# the shared /usr does not survive suspending devices.
echo freezer > /sys/power/pm_test
echo s2idle > /sys/power/mem_sleep
echo 0 > $fake/FLIM
systemctl suspend
check "limit lost during sleep is restored (DMN-005)" "limited 60 60 60" \
	"$(sleep 7; wait_for "limited 60 60 60" shown)"
check "the laptop did sleep" 1 "$(dmesg | grep -c 'PM: suspend exit')"

# DMN-009
rmmod twing-mifs
busctl --quiet call "${service[@]}" SetLimit y 60 2> /dev/null
check "driver removed (DMN-009)" "unavailable 0" "$(get State) $(get Limit)"
check "reason is shown" "the twing-mifs driver is not loaded" "$(get Problem)"

# DMN-012
check "no capabilities" 0000000000000000 \
	"$(awk '/CapEff/ { print $2 }' "/proc/$(systemctl show -P MainPID twingd)/status")"
check "state is private" "700 600" "$(stat -c %a /var/lib/twing $state | xargs)"
check "state content" "version = 1 limit = 60" "$(xargs < $state)"
check "no crash or restart by itself" 0 "$(systemctl show -P NRestarts twingd)"
check "journal: only the provoked failure" 1 \
	"$(journalctl -u twingd -o cat | grep -cE 'WARN|ERROR|panic')"
check "journal: no serial numbers (SEC-006)" 0 \
	"$(journalctl -u twingd -o cat | grep -ci serial)"
check "fake firmware saw only known commands" 0 "$(cat $fake/FBAD)"

[ $failed = 0 ] || journalctl -b --no-pager -o short-monotonic -u twingd -u polkit -u login \
	-u twing-test -u dbus-broker | tail -60
echo "     finished after $(cut -d' ' -f1 /proc/uptime) s"
[ $failed = 0 ] && echo "RESULT passed" || echo "RESULT $failed failed"
systemctl poweroff --force --force
