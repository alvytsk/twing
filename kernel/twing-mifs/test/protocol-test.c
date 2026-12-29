// SPDX-License-Identifier: GPL-2.0-only
/* Host tests for protocol.h. Run with "make test". */
#include <limits.h>
#include <stdio.h>

#include "../protocol.h"

#define ARRAY_SIZE(array) (sizeof(array) / sizeof((array)[0]))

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

/* DRV-003 */
static void test_rounding(void)
{
	for (int percent = 0; percent <= 100; percent++) {
		int expected;

		if (percent <= 45)
			expected = 40;
		else if (percent <= 55)
			expected = 50;
		else if (percent <= 65)
			expected = 60;
		else if (percent <= 75)
			expected = 70;
		else if (percent <= 90)
			expected = 80;
		else
			expected = 100;
		CHECK(mifs_round_limit(percent) == expected);
	}

	CHECK(mifs_round_limit(-1) == -EINVAL);
	CHECK(mifs_round_limit(101) == -EINVAL);
	CHECK(mifs_round_limit(INT_MIN) == -EINVAL);
	CHECK(mifs_round_limit(INT_MAX) == -EINVAL);
}

/* DRV-002 */
static void test_limit_requests(void)
{
	static const struct {
		int level;
		u8 code;
	} levels[] = {
		{ 100, 0 }, { 80, 1 }, { 70, 5 }, { 60, 6 }, { 50, 7 }, { 40, 8 },
	};
	int built = 0;

	for (size_t i = 0; i < ARRAY_SIZE(levels); i++) {
		const u8 expected[MIFS_BUFFER_SIZE] = {
			0, 0xfb, 0, 0x10, 0x02, 0, levels[i].code,
		};
		u8 request[MIFS_BUFFER_SIZE];

		memset(request, 0xfa, sizeof(request));
		CHECK(mifs_build_limit_request(levels[i].level, request) == 0);
		CHECK(!memcmp(request, expected, sizeof(request)));
	}

	for (int level = -300; level <= 300; level++) {
		u8 request[MIFS_BUFFER_SIZE] = { 0 };
		static const u8 untouched[MIFS_BUFFER_SIZE];
		int ret = mifs_build_limit_request(level, request);

		built += !ret;
		if (ret) {
			CHECK(ret == -EINVAL);
			CHECK(!memcmp(request, untouched, sizeof(request)));
		}
	}
	CHECK(built == 6);
}

/* DRV-017 */
static void test_mode_names(void)
{
	int known = 0;

	for (int code = 0; code < 256; code++) {
		const char *expected = NULL;
		const char *name = mifs_mode_name(code);

		switch (code) {
		case 0x02:
			expected = "quiet";
			break;
		case 0x03:
			expected = "turbo";
			break;
		case 0x04:
			expected = "full-speed";
			break;
		case 0x09:
			expected = "auto";
			break;
		case 0x0a:
			expected = "eco";
			break;
		}
		CHECK(!expected == !name);
		CHECK(!expected || !name || !strcmp(name, expected));
		known += !!name;
	}
	CHECK(known == 5);
}

/* DRV-002 */
static void test_mode_requests(void)
{
	static const u8 codes[] = { 0x02, 0x03, 0x04, 0x09, 0x0a };
	int built = 0;

	for (size_t i = 0; i < ARRAY_SIZE(codes); i++) {
		const u8 expected[MIFS_BUFFER_SIZE] = { 0, 0xfb, 0, 0x08, codes[i] };
		u8 request[MIFS_BUFFER_SIZE];

		memset(request, 0xfa, sizeof(request));
		CHECK(mifs_build_mode_request(codes[i], request) == 0);
		CHECK(!memcmp(request, expected, sizeof(request)));
	}

	for (int code = 0; code < 256; code++) {
		static const u8 untouched[MIFS_BUFFER_SIZE];
		u8 request[MIFS_BUFFER_SIZE] = { 0 };
		int ret = mifs_build_mode_request(code, request);

		built += !ret;
		if (ret) {
			CHECK(ret == -EINVAL);
			CHECK(!memcmp(request, untouched, sizeof(request)));
		}
	}
	CHECK(built == 5);
}

/* DRV-005, DRV-007 */
static void test_write_replies(void)
{
	u8 reply[MIFS_BUFFER_SIZE] = { 0, 0x80, 0, 0x10, 0x02, 0, 0x06 };

	CHECK(mifs_check_write_reply(reply, sizeof(reply)) == 0);
	CHECK(mifs_check_write_reply(reply, 2) == 0);
	for (size_t length = 0; length < 2; length++)
		CHECK(mifs_check_write_reply(reply, length) == -EPROTO);
	CHECK(mifs_check_write_reply(NULL, 0) == -EPROTO);

	reply[1] = 0xe0;
	CHECK(mifs_check_write_reply(reply, sizeof(reply)) == -EOPNOTSUPP);
	/* Reported by XiControl for a rejected level. */
	reply[1] = 0x00;
	CHECK(mifs_check_write_reply(reply, sizeof(reply)) == -EPROTO);

	/* Only the status is known for writes, unlike for reads. */
	reply[1] = 0x80;
	reply[3] = 0x00;
	CHECK(mifs_check_write_reply(reply, sizeof(reply)) == 0);
}

int main(void)
{
	test_requests();
	test_valid_replies();
	test_rejected_replies();
	test_limit_codes();
	test_rounding();
	test_limit_requests();
	test_mode_names();
	test_mode_requests();
	test_write_replies();

	if (failures) {
		printf("%d checks failed\n", failures);
		return 1;
	}
	puts("protocol tests passed");
	return 0;
}
