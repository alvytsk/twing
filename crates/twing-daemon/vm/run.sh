#!/bin/bash
# Tests twingd and twingctl in a VM with the real systemd, D-Bus, Polkit and logind, the
# twing-mifs driver and fake firmware. Uses the running kernel and shares only
# /usr with the VM, read-only. Changes nothing on the host.
#
# Usage: run.sh IASL
#   IASL is the ACPI compiler from acpica-tools. Also needs kernel-devel, QEMU,
#   KVM, busybox (static) next to IASL, and cpio.
set -euo pipefail

iasl=$(realpath "${1:?usage: run.sh IASL}")
busybox=$(dirname "$iasl")/busybox
here=$(dirname "$(realpath "$0")")
crate=$(dirname "$here")
repository=$(realpath "$crate/../..")
driver=$repository/kernel/twing-mifs
release=$(uname -r)
modules=/usr/lib/modules/$release
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work"/{driver,fakectl,initrd/{bin,proc,sys,dev,root,lower,rw,twing/modules}}
cp "$driver"/{twing-mifs.c,protocol.h,Makefile} "$work/driver"
cp "$driver/test/vm/fakectl.c" "$work/fakectl"
echo 'obj-m := fakectl.o' > "$work/fakectl/Makefile"

make -s -C "$modules/build" M="$work/driver" modules > "$work/driver.log" 2>&1 &
first=$!
make -s -C "$modules/build" M="$work/fakectl" modules > "$work/fakectl.log" 2>&1 &
second=$!
(cd "$repository" && cargo build --quiet --release --locked -p twing-daemon -p twing-cli)
wait $first || { cat "$work/driver.log"; exit 1; }
wait $second || { cat "$work/fakectl.log"; exit 1; }
"$iasl" -p "$work/fake" "$driver/test/vm/fake-firmware.asl" > "$work/iasl.log" ||
	{ cat "$work/iasl.log"; exit 1; }

stage=$work/initrd/twing
cp "$work"/{driver/twing-mifs.ko,fakectl/fakectl.ko} "$stage/modules"
for module in $(modprobe --show-depends -S "$release" -a 9p 9pnet_virtio overlay wmi |
	awk '$1 == "insmod" { print $2 }' | awk '!seen[$0]++'); do
	name=$(basename "$module" .xz)
	xz -dc "$module" > "$stage/modules/$name"
	echo "$name" >> "$stage/modules/order"
done
cp "$repository"/target/release/{twingd,twingctl} "$here/test.sh" "$crate"/data/* "$stage"
cp "$here/init" "$work/initrd/init"
cp "$busybox" "$work/initrd/bin/busybox"
chmod +x "$work/initrd/init"
(cd "$work/initrd" && find . | cpio -o -H newc --quiet) > "$work/initrd.img"

timeout 90 qemu-system-x86_64 -machine q35,accel=kvm -cpu host -smp 4 -m 2G \
	-nodefaults -display none -vga std -serial stdio -no-reboot -nic none \
	-kernel "$modules/vmlinuz" -initrd "$work/initrd.img" \
	-append "console=ttyS0 quiet panic=-1 selinux=0 systemd.unit=twing-test.target systemd.show_status=false" \
	-virtfs local,path=/usr,mount_tag=usr,security_model=none,readonly=on,multidevs=remap \
	-smbios type=1,manufacturer=XIAOMI -smbios type=2,manufacturer=XIAOMI,product=TM2424 \
	-acpitable file="$work/fake.aml" < /dev/null > "$work/console.log" 2>&1 || true

if grep -q "RESULT passed" "$work/console.log"; then
	grep -aE "ok   |RESULT|finished after" "$work/console.log"
else
	cat "$work/console.log"
	exit 1
fi
