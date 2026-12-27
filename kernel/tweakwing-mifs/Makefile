# SPDX-License-Identifier: GPL-2.0-only
obj-m := tweakwing-mifs.o

ifeq ($(KERNELRELEASE),)

KDIR ?= /lib/modules/$(shell uname -r)/build
HOSTCC ?= cc

all:
	$(MAKE) -C $(KDIR) M=$(CURDIR) W=1 modules

test: test/protocol-test
	./test/protocol-test

test/protocol-test: test/protocol-test.c protocol.h
	$(HOSTCC) -std=gnu11 -Wall -Wextra -Werror -o $@ $<

sparse:
	$(MAKE) -C $(KDIR) M=$(CURDIR) C=2 modules

checkpatch:
	perl $(KDIR)/scripts/checkpatch.pl --no-tree --strict --file \
		protocol.h tweakwing-mifs.c test/protocol-test.c

clean:
	$(MAKE) -C $(KDIR) M=$(CURDIR) clean
	$(RM) test/protocol-test

.PHONY: all test sparse checkpatch clean

endif
