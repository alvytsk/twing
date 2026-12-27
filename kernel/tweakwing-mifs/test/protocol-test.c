// SPDX-License-Identifier: GPL-2.0-only
/* Host tests for protocol.h. Run with "make test". */
#include <stdio.h>

#include "../protocol.h"

static int failures;

#define CHECK(condition)						\
	do {								\
		if (!(condition)) {					\
			printf("%s:%d: %s\n", __func__, __LINE__, #condition); \
			failures++;					\
		}							\
	} while (0)

static const enum mifs_read all_reads[] = {
	MIFS_READ_PERFORMANCE_MODE,
	MIFS_READ_CHARGE_LIMIT,
	MIFS_READ_ADAPTER_WATTS,
};

/* DRV-002 */
static void test_requests(void)
{
	static const u8 expected[][MIFS_BUFFER_SIZE] = {
		[MIFS_READ_PERFORMANCE_MODE] = { 0, 0xfa, 0, 0x08, 0x00 },
		[MIFS_READ_CHARGE_LIMIT] = { 0, 0xfa, 0, 0x10, 0x02 },
		[MIFS_READ_ADAPTER_WATTS] = { 0, 0xfa, 0, 0x10, 0x06 },
	};

	for (size_t i = 0; i < 3; i++) {
		u8 request[MIFS_BUFFER_SIZE];

		/* Stale buffer content must not reach the firmware. */
		memset(request, 0xfb, sizeof(request));
		mifs_build_request(all_reads[i], request);
		CHECK(!memcmp(request, expected[all_reads[i]], sizeof(request)));
		CHECK(!memchr(request, 0xfb, sizeof(request)));
	}
}

/* DRV-001, DRV-011, DRV-014, DRV-016 */
static void test_valid_replies(void)
{
	const u8 mode[MIFS_BUFFER_SIZE] = { 0, 0x80, 0, 0x08, 0x09, 0x55, 0x66 };
	const u8 unknown_mode[MIFS_BUFFER_SIZE] = { 0, 0x80, 0, 0x08, 0xee };
	const u8 limit[MIFS_BUFFER_SIZE] = { 0, 0x80, 0, 0x10, 0x02, 0x55, 0x05 };
	const u8 watts[MIFS_BUFFER_SIZE] = { 0, 0x80, 0, 0x10, 0x06, 0x55, 140 };
	const u8 no_adapter[MIFS_BUFFER_SIZE] = { 0, 0x80, 0, 0x10, 0x06 };

	CHECK(mifs_parse_reply(MIFS_READ_PERFORMANCE_MODE, mode, sizeof(mode)) == 0x09);
	CHECK(mifs_parse_reply(MIFS_READ_PERFORMANCE_MODE, unknown_mode,
			       sizeof(unknown_mode)) == 0xee);
	CHECK(mifs_parse_reply(MIFS_READ_CHARGE_LIMIT, limit, sizeof(limit)) == 5);
	CHECK(mifs_parse_reply(MIFS_READ_ADAPTER_WATTS, watts, sizeof(watts)) == 140);
	CHECK(mifs_parse_reply(MIFS_READ_ADAPTER_WATTS, no_adapter, sizeof(no_adapter)) == 0);
}

/* DRV-001, DRV-016 */
static void test_rejected_replies(void)
{
	static const u8 function[] = {
		[MIFS_READ_PERFORMANCE_MODE] = 0x08,
		[MIFS_READ_CHARGE_LIMIT] = 0x10,
		[MIFS_READ_ADAPTER_WATTS] = 0x10,
	};
	/* The value is in byte 4 or 6, so this many bytes are needed. */
	static const size_t needed[] = {
		[MIFS_READ_PERFORMANCE_MODE] = 5,
		[MIFS_READ_CHARGE_LIMIT] = 7,
		[MIFS_READ_ADAPTER_WATTS] = 7,
	};

	for (size_t i = 0; i < 3; i++) {
		enum mifs_read read = all_reads[i];
		u8 reply[MIFS_BUFFER_SIZE] = { 0 };

		CHECK(mifs_parse_reply(read, reply, sizeof(reply)) == -EPROTO);
		CHECK(mifs_parse_reply(read, NULL, 0) == -EPROTO);

		reply[1] = 0xe0;
		reply[3] = function[read];
		CHECK(mifs_parse_reply(read, reply, sizeof(reply)) == -EOPNOTSUPP);

		reply[1] = 0x81;
		CHECK(mifs_parse_reply(read, reply, sizeof(reply)) == -EPROTO);

		reply[1] = 0x80;
		for (size_t length = 0; length < needed[read]; length++)
			CHECK(mifs_parse_reply(read, reply, length) == -EPROTO);
		CHECK(mifs_parse_reply(read, reply, needed[read]) == 0);

		reply[3] = function[read] ^ 0x18;
		CHECK(mifs_parse_reply(read, reply, sizeof(reply)) == -EPROTO);
	}
}

/* DRV-012, DRV-013 */
static void test_limit_codes(void)
{
	int known = 0;

	for (int code = 0; code < 256; code++) {
		int expected = -ENODATA;

		switch (code) {
		case 0:
			expected = 100;
			break;
		case 1:
			expected = 80;
			break;
		case 5:
			expected = 70;
			break;
		case 6:
			expected = 60;
			break;
		case 7:
			expected = 50;
			break;
		case 8:
			expected = 40;
			break;
		}
		CHECK(mifs_limit_percent(code) == expected);
		known += mifs_limit_percent(code) > 0;
	}
	CHECK(known == 6);
}

int main(void)
{
	test_requests();
	test_valid_replies();
	test_rejected_replies();
	test_limit_codes();

	if (failures) {
		printf("%d checks failed\n", failures);
		return 1;
	}
	puts("protocol tests passed");
	return 0;
}
