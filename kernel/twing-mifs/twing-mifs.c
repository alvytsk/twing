// SPDX-License-Identifier: GPL-2.0-only
/*
 * Read-only MIFS firmware driver for the Xiaomi Book Pro 14 (TM2424).
 *
 * Reports the charge limit through the battery and raw diagnostic values
 * through debugfs. It cannot change any firmware setting.
 */
#include <linux/cleanup.h>
#include <linux/debugfs.h>
#include <linux/dmi.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/power_supply.h>
#include <linux/seq_file.h>
#include <linux/slab.h>
#include <linux/wmi.h>

#include <acpi/battery.h>

#include "protocol.h"

#define MIFS_CONTROL_GUID	"B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B"
#define MIFS_INSTANCE		0
#define MIFS_METHOD		1

struct twing_mifs {
	struct wmi_device *wdev;
	struct mutex lock;	/* one firmware call at a time */
	struct acpi_battery_hook hook;
};

/* The only function that calls the firmware. Returns the value or an error. */
static int twing_mifs_read(struct twing_mifs *mifs, enum mifs_read read)
{
	u8 request[MIFS_BUFFER_SIZE] __aligned(8);
	const struct wmi_buffer in = {
		.length = sizeof(request),
		.data = request,
	};
	struct wmi_buffer out;
	int ret;

	mifs_build_request(read, request);

	scoped_guard(mutex, &mifs->lock) {
		/* mifs_parse_reply() checks the length. */
		ret = wmidev_invoke_method(mifs->wdev, MIFS_INSTANCE, MIFS_METHOD,
					   &in, &out, 0);
	}
	if (ret)
		return ret;

	ret = mifs_parse_reply(read, out.data, out.length);
	kfree(out.data);

	return ret;
}

/* Battery */

static int twing_mifs_get_property(struct power_supply *psy,
				   const struct power_supply_ext *ext, void *data,
				   enum power_supply_property psp,
				   union power_supply_propval *val)
{
	struct twing_mifs *mifs = data;
	int ret;

	if (psp != POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD)
		return -EINVAL;

	/*
	 * The power supply core reads this for every battery event, and errors
	 * such as -EIO would drop the event. The cause is visible in debugfs.
	 */
	ret = twing_mifs_read(mifs, MIFS_READ_CHARGE_LIMIT);
	if (ret < 0)
		return -ENODATA;

	ret = mifs_limit_percent(ret);
	if (ret < 0)
		return -ENODATA;

	val->intval = ret;
	return 0;
}

static const enum power_supply_property twing_mifs_properties[] = {
	POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD,
};

static const struct power_supply_ext twing_mifs_ext = {
	.name = "twing-mifs",
	.properties = twing_mifs_properties,
	.num_properties = ARRAY_SIZE(twing_mifs_properties),
	.get_property = twing_mifs_get_property,
};

static int twing_mifs_add_battery(struct power_supply *battery,
				  struct acpi_battery_hook *hook)
{
	struct twing_mifs *mifs = container_of(hook, struct twing_mifs, hook);

	return power_supply_register_extension(battery, &twing_mifs_ext,
					       &mifs->wdev->dev, mifs);
}

static int twing_mifs_remove_battery(struct power_supply *battery,
				     struct acpi_battery_hook *hook)
{
	power_supply_unregister_extension(battery, &twing_mifs_ext);
	return 0;
}

/* Diagnostics */

static int twing_mifs_show(struct seq_file *m, enum mifs_read read, const char *format)
{
	int ret = twing_mifs_read(m->private, read);

	if (ret < 0)
		return ret;

	seq_printf(m, format, ret);
	return 0;
}

static int performance_mode_show(struct seq_file *m, void *unused)
{
	return twing_mifs_show(m, MIFS_READ_PERFORMANCE_MODE, "0x%02x\n");
}
DEFINE_SHOW_ATTRIBUTE(performance_mode);

static int charge_limit_code_show(struct seq_file *m, void *unused)
{
	return twing_mifs_show(m, MIFS_READ_CHARGE_LIMIT, "%d\n");
}
DEFINE_SHOW_ATTRIBUTE(charge_limit_code);

static int adapter_watts_show(struct seq_file *m, void *unused)
{
	return twing_mifs_show(m, MIFS_READ_ADAPTER_WATTS, "%d\n");
}
DEFINE_SHOW_ATTRIBUTE(adapter_watts);

static void twing_mifs_remove_debugfs(void *directory)
{
	debugfs_remove_recursive(directory);
}

static int twing_mifs_add_debugfs(struct twing_mifs *mifs)
{
	struct dentry *directory = debugfs_create_dir("twing-mifs", NULL);

	debugfs_create_file("performance_mode", 0400, directory, mifs, &performance_mode_fops);
	debugfs_create_file("charge_limit_code", 0400, directory, mifs, &charge_limit_code_fops);
	debugfs_create_file("adapter_watts", 0400, directory, mifs, &adapter_watts_fops);

	return devm_add_action_or_reset(&mifs->wdev->dev, twing_mifs_remove_debugfs,
					directory);
}

/* Device */

static int twing_mifs_probe(struct wmi_device *wdev, const void *context)
{
	struct device *dev = &wdev->dev;
	struct twing_mifs *mifs;
	int ret;

	mifs = devm_kzalloc(dev, sizeof(*mifs), GFP_KERNEL);
	if (!mifs)
		return -ENOMEM;

	mifs->wdev = wdev;
	ret = devm_mutex_init(dev, &mifs->lock);
	if (ret)
		return ret;

	ret = twing_mifs_read(mifs, MIFS_READ_PERFORMANCE_MODE);
	if (ret < 0)
		return dev_err_probe(dev, ret, "cannot read the performance mode\n");

	ret = twing_mifs_add_debugfs(mifs);
	if (ret)
		return ret;

	mifs->hook.name = "Twing MIFS charge limit";
	mifs->hook.add_battery = twing_mifs_add_battery;
	mifs->hook.remove_battery = twing_mifs_remove_battery;
	return devm_battery_hook_register(dev, &mifs->hook);
}

/*
 * No MODULE_DEVICE_TABLE for either table: the module must not load
 * automatically and compete with other drivers for the device.
 */
static const struct wmi_device_id twing_mifs_ids[] = {
	{ .guid_string = MIFS_CONTROL_GUID },
	{ }
};

static const struct dmi_system_id twing_mifs_boards[] = {
	{
		.matches = {
			DMI_EXACT_MATCH(DMI_SYS_VENDOR, "XIAOMI"),
			DMI_EXACT_MATCH(DMI_BOARD_NAME, "TM2424"),
		},
	},
	{ }
};

static struct wmi_driver twing_mifs_driver = {
	.driver = {
		.name = "twing-mifs",
	},
	.id_table = twing_mifs_ids,
	.no_singleton = true,
	.probe = twing_mifs_probe,
};

static int __init twing_mifs_init(void)
{
	if (!dmi_check_system(twing_mifs_boards))
		return -ENODEV;

	return wmi_driver_register(&twing_mifs_driver);
}
module_init(twing_mifs_init);

static void __exit twing_mifs_exit(void)
{
	wmi_driver_unregister(&twing_mifs_driver);
}
module_exit(twing_mifs_exit);

MODULE_AUTHOR("Twing contributors");
MODULE_DESCRIPTION("Read-only MIFS firmware driver for the Xiaomi Book Pro 14");
MODULE_LICENSE("GPL");
