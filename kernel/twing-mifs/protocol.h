/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * MIFS firmware protocol: requests, reply checks, charge limit and mode codes.
 *
 * Uses no kernel services, so test/protocol-test.c can run it on the host.
 */
#ifndef TWING_MIFS_PROTOCOL_H
#define TWING_MIFS_PROTOCOL_H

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
#define MIFS_OPERATION_WRITE	0xfb
#define MIFS_STATUS_OK		0x80
#define MIFS_STATUS_UNSUPPORTED	0xe0

/*
 * Every read this driver can send. The only writes are built by
 * mifs_build_limit_request() and mifs_build_mode_request().
 */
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

/*
 * Returns the supported level nearest to a percentage, or -EINVAL if it is out
 * of range. A tie selects the lower level.
 */
static inline int mifs_round_limit(int percent)
{
	if (percent < 0 || percent > 100)
		return -EINVAL;
	if (percent <= 45)
		return 40;
	if (percent <= 55)
		return 50;
	if (percent <= 65)
		return 60;
	if (percent <= 75)
		return 70;
	if (percent <= 90)
		return 80;
	return 100;
}

/* Leaves the request untouched and returns -EINVAL for an unsupported level. */
static inline int mifs_build_limit_request(int level, u8 request[MIFS_BUFFER_SIZE])
{
	u8 code;

	switch (level) {
	case 100:
		code = 0;
		break;
	case 80:
		code = 1;
		break;
	case 70:
		code = 5;
		break;
	case 60:
		code = 6;
		break;
	case 50:
		code = 7;
		break;
	case 40:
		code = 8;
		break;
	default:
		return -EINVAL;
	}

	memset(request, 0, MIFS_BUFFER_SIZE);
	request[1] = MIFS_OPERATION_WRITE;
	request[3] = mifs_commands[MIFS_READ_CHARGE_LIMIT].function;
	request[4] = mifs_commands[MIFS_READ_CHARGE_LIMIT].argument;
	request[6] = code;
	return 0;
}

struct mifs_mode {
	u8 code;
	const char *name;
};

/* Every performance mode this driver can set, from the least power to the most. */
static const struct mifs_mode mifs_modes[] = {
	{ 0x0a, "eco" },
	{ 0x02, "quiet" },
	{ 0x09, "auto" },
	{ 0x03, "turbo" },
	{ 0x04, "full-speed" },
};

#define MIFS_MODE_COUNT	(sizeof(mifs_modes) / sizeof(mifs_modes[0]))

/* Returns NULL for an unknown code. */
static inline const char *mifs_mode_name(u8 code)
{
	size_t i;

	for (i = 0; i < MIFS_MODE_COUNT; i++) {
		if (mifs_modes[i].code == code)
			return mifs_modes[i].name;
	}

	return NULL;
}

/* Leaves the request untouched and returns -EINVAL for an unknown code. */
static inline int mifs_build_mode_request(u8 code, u8 request[MIFS_BUFFER_SIZE])
{
	if (!mifs_mode_name(code))
		return -EINVAL;

	memset(request, 0, MIFS_BUFFER_SIZE);
	request[1] = MIFS_OPERATION_WRITE;
	request[3] = mifs_commands[MIFS_READ_PERFORMANCE_MODE].function;
	request[4] = code;
	return 0;
}

/*
 * Returns 0 if the firmware accepted a write. Only the status byte is known for
 * writes. It does not prove that the setting changed; read it back.
 */
static inline int mifs_check_write_reply(const u8 *reply, size_t length)
{
	if (length < 2)
		return -EPROTO;
	if (reply[1] == MIFS_STATUS_UNSUPPORTED)
		return -EOPNOTSUPP;

	return reply[1] == MIFS_STATUS_OK ? 0 : -EPROTO;
}

#endif
