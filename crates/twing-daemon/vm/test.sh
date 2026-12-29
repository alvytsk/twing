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
ctl() { # user ID and arguments of twingctl; prints its output and exit code on one line
	{ as "$1" twingctl "${@:2}" 2>&1; echo "exit $?"; } | paste -sd'|'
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
	{ twingctl $line 2>&1; echo "exit $?"; } | paste -sd'|' > /tmp/reply
	mv /tmp/reply /tmp/result
done
END
systemd-run --quiet --unit=login --uid=user -p PAMName=twing-test -p TTYPath=/dev/tty1 \
	-p StandardInput=tty -E XDG_SEAT=seat0 -E XDG_VTNR=1 bash /tmp/session
session() { # arguments of twingctl, called by the user in the active session
	rm -f /tmp/result
	echo "$*" > /tmp/commands
	wait_for yes sh -c '[ -e /tmp/result ] && echo yes' > /dev/null
	cat /tmp/result
}
check "no session: twingctl explains (CTL-004)" \
	"twingctl: not allowed: only root and the user of the active local session may change the charge limit|exit 1" \
	"$(ctl 1001 set 60)"
normal="Limit: 60%|Mode:  normal|exit 0"
check "active session: allowed without a password (CTL-005)" "$normal" "$(session set 60)"
check "limit is applied" "limited 60 60 60" "$(shown)"
check "another user is still denied" "$denied" "$(call 1001 StartFullCharge)"
check "root is allowed" ok "$(call 0 SetLimit y 70)"
check "unsupported level (DMN-007)" "Call failed: the hardware does not support 90%" \
	"$(call 0 SetLimit y 90)"
check "twingctl lists the levels (CTL-004)" \
	"twingctl: the hardware does not support 90%. Supported: 40%, 50%, 60%, 70%, 80%, 100%|exit 1" \
	"$(session set 90)"
check "a user cannot take the name" 1 \
	"$(as 1000 busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus \
		RequestName su io.github.alvytsk.Twing 0 > /dev/null 2>&1; echo $?)"

# DMN-004
session set 60 > /dev/null
full="Limit: 100%|Mode:  full charge, returns to 60% when AC is disconnected|exit 0"
check "start full charge (CTL-002)" "$full" "$(session full)"
check "cancel (CTL-002)" "$normal" "$(session cancel)"
check "start again" "$full" "$(session full)"
check "full charge is active" "full-charge 100 60 100" "$(shown)"
systemctl restart twingd
check "full charge survives a restart (DMN-003)" "full-charge 100 60 100" \
	"$(wait_for "full-charge 100 60 100" shown)"
echo 0 > $fake/FACP
check "unplugging restores the limit" "limited 60 60 60" "$(wait_for "limited 60 60 60" shown)"

check "start on battery (CTL-002)" \
	"Limit: 100%|Mode:  full charge starts when AC is connected|exit 0" "$(session full)"
check "waits for AC" "waiting-for-ac 100 60 100" "$(shown)"
echo 1 > $fake/FACP
check "AC is noticed" full-charge "$(wait_for full-charge get State)"
systemctl stop twingd
check "stopping leaves the limit (DMN-012)" 100 "$(cat $limit)"
echo 0 > $fake/FACP
systemctl mask --runtime --quiet twingd
check "no daemon (CTL-004)" \
	"twingctl: twingd is not running. Check \`systemctl status twingd\`|exit 1" "$(ctl 1000 status)"
systemctl unmask --runtime --quiet twingd
check "twingctl starts the daemon" "exit 0" "$(ctl 1000 status | grep -o "exit .*")"
check "unplugged while stopped (DMN-003)" "limited 60 60 60" \
	"$(wait_for "limited 60 60 60" shown)"

echo 1 > $fake/FACP
session full > /dev/null
echo 2 > $fake/FREJ
echo 0 > $fake/FACP
check "failed restore is shown (DMN-004)" "restore-failed 100 60 100" \
	"$(wait_for "restore-failed 100 60 100" shown)"
check "twingctl says what to do (CTL-001)" "Mode:  could not return to 60%; run \`twingctl retry\`" \
	"$(ctl 1001 status | tr '|' '\n' | grep Mode)"
check "retry works (CTL-002)" "$normal" "$(session retry)"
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
check "reason is shown (CTL-001)" \
	"Limit: unavailable|Mode:  charge limit unavailable|Problem: the twing-mifs driver is not loaded|exit 0" \
	"$(ctl 1001 status)"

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
