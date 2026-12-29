#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Tests the driver in a VM against fake firmware. Changes nothing on the host.
#
# Usage: run.sh ROOT
#   ROOT holds the unpacked packages kernel-debug-core, kernel-debug-modules-core,
#   kernel-debug-devel, busybox and acpica-tools. Also needs QEMU, KVM and cpio.
set -euo pipefail

root=$(realpath "${1:?usage: run.sh ROOT}")
here=$(dirname "$(realpath "$0")")
headers=$(echo "$root"/usr/src/kernels/*+debug)
modules=$(echo "$root"/lib/modules/*+debug)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work"/{driver,fakectl,initrd/{bin,etc,proc,sys,dev}}
cp "$here"/../../{twing-mifs.c,protocol.h,Makefile} "$work/driver"
cp "$here/fakectl.c" "$work/fakectl"
echo 'obj-m := fakectl.o' > "$work/fakectl/Makefile"

make -s -C "$headers" M="$work/driver" modules &
driver=$!
make -s -C "$headers" M="$work/fakectl" modules &
fakectl=$!
wait $driver
wait $fakectl
"$root/usr/bin/iasl" -p "$work/fake" "$here/fake-firmware.asl" > "$work/iasl.log" ||
	{ cat "$work/iasl.log"; exit 1; }

xz -dc "$modules/kernel/drivers/platform/wmi/wmi.ko.xz" > "$work/initrd/wmi.ko"
cp "$work"/{driver/twing-mifs.ko,fakectl/fakectl.ko} "$here/init" "$work/initrd"
cp "$root/usr/bin/busybox" "$work/initrd/bin"
chmod +x "$work/initrd/init"
(cd "$work/initrd" && find . | cpio -o -H newc --quiet) > "$work/initrd.img"

run_vm() {
	timeout 100 qemu-system-x86_64 -machine q35,accel=kvm -cpu host -smp 4 -m 2G \
		-nodefaults -display none -serial stdio -no-reboot -nic none \
		-kernel "$modules/vmlinuz" -initrd "$work/initrd.img" \
		-append "console=ttyS0 quiet kmemleak=on panic=-1 part=$1" \
		-smbios type=1,manufacturer=XIAOMI \
		-smbios type=2,manufacturer=XIAOMI,product=TM2424 \
		-acpitable file="$work/fake.aml" < /dev/null > "$work/$1.log" 2>&1
}

run_vm limits &
run_vm modes &
run_vm lifecycle &
wait

status=0
for part in limits modes lifecycle; do
	echo "== $part"
	cat "$work/$part.log"
	grep -q "^RESULT passed" "$work/$part.log" || status=1
done
exit $status
