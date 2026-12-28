/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * MIFS firmware protocol: requests, reply checks and charge limit codes.
 *
 * Uses no kernel services, so test/protocol-test.c can run it on the host.
 */
#ifndef TWEAKWING_MIFS_PROTOCOL_H
#define TWEAKWING_MIFS_PROTOCOL_H

#ifdef __KERNEL__
#include <linux/errno.h>
#include <linux/string.h>
#include <linux/types.h>
#else
#include <errno.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
typedef uint8_t u8;
#endif

#define MIFS_BUFFER_SIZE	32

#define MIFS_OPERATION_READ	0xfa
#define MIFS_STATUS_OK		0x80
#define MIFS_STATUS_UNSUPPORTED	0xe0

/* Every firmware command this driver can send. All of them are reads. */
enum mifs_read {
	MIFS_READ_PERFORMANCE_MODE,
	MIFS_READ_CHARGE_LIMIT,
	MIFS_READ_ADAPTER_WATTS,
};

struct mifs_command {
	u8 function;
	u8 argument;
	u8 value_offset;
};

static const struct mifs_command mifs_commands[] = {
	[MIFS_READ_PERFORMANCE_MODE] = { 0x08, 0x00, 4 },
	[MIFS_READ_CHARGE_LIMIT] = { 0x10, 0x02, 6 },
	[MIFS_READ_ADAPTER_WATTS] = { 0x10, 0x06, 6 },
};

static inline void mifs_build_request(enum mifs_read read, u8 request[MIFS_BUFFER_SIZE])
{
	memset(request, 0, MIFS_BUFFER_SIZE);
	request[1] = MIFS_OPERATION_READ;
	request[3] = mifs_commands[read].function;
	request[4] = mifs_commands[read].argument;
}

/*
 * Returns the value byte, -EOPNOTSUPP if the firmware rejected the function,
 * or -EPROTO if the reply does not have the expected layout.
 */
static inline int mifs_parse_reply(enum mifs_read read, const u8 *reply, size_t length)
{
	const struct mifs_command *command = &mifs_commands[read];

	if (length <= command->value_offset)
		return -EPROTO;
	if (reply[1] == MIFS_STATUS_UNSUPPORTED)
		return -EOPNOTSUPP;
	if (reply[1] != MIFS_STATUS_OK || reply[3] != command->function)
		return -EPROTO;

	return reply[command->value_offset];
}

/*
 * Returns the charge limit in percent, or -ENODATA for an unknown code.
 * Code 4 is unknown on purpose: sources disagree on whether it is 80 or 90.
 */
static inline int mifs_limit_percent(u8 code)
{
	switch (code) {
	case 0:
		return 100;
	case 1:
		return 80;
	case 5:
		return 70;
	case 6:
		return 60;
	case 7:
		return 50;
	case 8:
		return 40;
	default:
		return -ENODATA;
	}
}

#endif
