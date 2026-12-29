// SPDX-License-Identifier: GPL-2.0-only
/* VM tests only: exposes the variables of fake-firmware.asl through debugfs. */
#include <linux/acpi.h>
#include <linux/debugfs.h>
#include <linux/module.h>

/* Order matches FSET in fake-firmware.asl. */
static const char * const names[] = {
	"FLIM", "FMOD", "FLOG", "FBAD", "FGAP", "FREJ", "FIGN", "FRST", "FRDF",
	"FACP", "FMLG", "FMDL", "FMRJ", "FMIG", "FMRD",
};

static struct dentry *directory;

static int fakectl_get(void *data, u64 *value)
{
	unsigned long long result;
	char path[16];

	snprintf(path, sizeof(path), "\\_SB.%s", *(const char **)data);
	if (ACPI_FAILURE(acpi_evaluate_integer(NULL, path, NULL, &result)))
		return -EIO;

	*value = result;
	return 0;
}

static int fakectl_set(void *data, u64 value)
{
	union acpi_object arguments[] = {
		{ .integer = { ACPI_TYPE_INTEGER, (const char **)data - (const char **)names } },
		{ .integer = { ACPI_TYPE_INTEGER, value } },
	};
	struct acpi_object_list list = { ARRAY_SIZE(arguments), arguments };

	if (ACPI_FAILURE(acpi_evaluate_object(NULL, "\\_SB.FSET", &list, NULL)))
		return -EIO;

	return 0;
}
DEFINE_DEBUGFS_ATTRIBUTE(fakectl_fops, fakectl_get, fakectl_set, "%llx\n");

static int __init fakectl_init(void)
{
	directory = debugfs_create_dir("fake", NULL);
	for (size_t i = 0; i < ARRAY_SIZE(names); i++)
		debugfs_create_file_unsafe(names[i], 0600, directory, (void *)&names[i],
					   &fakectl_fops);
	return 0;
}
module_init(fakectl_init);

static void __exit fakectl_exit(void)
{
	debugfs_remove_recursive(directory);
}
module_exit(fakectl_exit);

MODULE_DESCRIPTION("Control for the fake MIFS firmware");
MODULE_LICENSE("GPL");
