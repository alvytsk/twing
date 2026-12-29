// SPDX-License-Identifier: GPL-2.0-only
/*
 * MIFS firmware driver for the Xiaomi Book Pro 14 (TM2424).
 *
 * Reports and sets the charge limit through the battery and the performance mode
 * through its own files, and reports raw diagnostic values through debugfs. It
 * changes no other firmware setting.
 */
#include <linux/cleanup.h>
#include <linux/debugfs.h>
#include <linux/delay.h>
#include <linux/dmi.h>
#include <linux/lockdep.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/power_supply.h>
#include <linux/seq_file.h>
#include <linux/slab.h>
#include <linux/sysfs.h>
#include <linux/wmi.h>

#include <acpi/battery.h>

#include "protocol.h"

#define MIFS_CONTROL_GUID	"B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B"
#define MIFS_INSTANCE		0
#define MIFS_METHOD		1
#define MIFS_RESET_DELAY_MS	80
#define MIFS_MODE_POLL_MS	50
#define MIFS_MODE_TIMEOUT_MS	500

struct twing_mifs {
	struct wmi_device *wdev;
	struct mutex lock;	/* one firmware call at a time */
	struct acpi_battery_hook hook;
};

/*
 * The only function that calls the firmware. On success the caller frees
 * out->data and checks out->length.
 */
static int twing_mifs_call(struct twing_mifs *mifs, u8 request[MIFS_BUFFER_SIZE],
			   struct wmi_buffer *out)
{
	const struct wmi_buffer in = {
		.length = MIFS_BUFFER_SIZE,
		.data = request,
	};

	lockdep_assert_held(&mifs->lock);

	return wmidev_invoke_method(mifs->wdev, MIFS_INSTANCE, MIFS_METHOD, &in, out, 0);
}

/* Returns the value or an error. */
static int twing_mifs_read_locked(struct twing_mifs *mifs, enum mifs_read read)
{
	u8 request[MIFS_BUFFER_SIZE] __aligned(8);
	struct wmi_buffer out;
	int ret;

	mifs_build_request(read, request);

	ret = twing_mifs_call(mifs, request, &out);
	if (ret)
		return ret;

	ret = mifs_parse_reply(read, out.data, out.length);
	kfree(out.data);

	return ret;
}

static int twing_mifs_read(struct twing_mifs *mifs, enum mifs_read read)
{
	guard(mutex)(&mifs->lock);

	return twing_mifs_read_locked(mifs, read);
}

/* Charge limit */

static int twing_mifs_write_limit(struct twing_mifs *mifs, int level)
{
	u8 request[MIFS_BUFFER_SIZE] __aligned(8);
	struct wmi_buffer out;
	int ret;

	ret = mifs_build_limit_request(level, request);
	if (ret)
		return ret;

	ret = twing_mifs_call(mifs, request, &out);
	if (ret)
		return ret;

	ret = mifs_check_write_reply(out.data, out.length);
	if (ret)
		dev_warn(&mifs->wdev->dev, "limit %d%% rejected, reply %*ph\n", level,
			 (int)min_t(size_t, out.length, 8), out.data);
	kfree(out.data);

	return ret;
}

/* One attempt. A failure can leave the limit at 100%. */
static int twing_mifs_change_limit(struct twing_mifs *mifs, int level)
{
	int ret;

	/* The firmware needs a reset to 100% before it takes another level. */
	ret = twing_mifs_write_limit(mifs, 100);
	if (ret)
		return ret;

	if (level != 100) {
		msleep(MIFS_RESET_DELAY_MS);
		ret = twing_mifs_write_limit(mifs, level);
		if (ret)
			return ret;
	}

	ret = twing_mifs_read_locked(mifs, MIFS_READ_CHARGE_LIMIT);
	if (ret < 0)
		return ret;

	return mifs_limit_percent(ret) == level ? 0 : -EIO;
}

static int twing_mifs_set_limit(struct twing_mifs *mifs, int percent)
{
	int level = mifs_round_limit(percent);
	int ret;

	if (level < 0)
		return level;

	/* Held throughout, so that readers never see the intermediate 100%. */
	guard(mutex)(&mifs->lock);

	ret = twing_mifs_read_locked(mifs, MIFS_READ_CHARGE_LIMIT);
	if (ret < 0)
		return ret;

	/*
	 * The firmware may report 100% while it still enforces a lower limit,
	 * so a request for 100% is never redundant.
	 */
	if (level != 100 && mifs_limit_percent(ret) == level)
		return 0;

	ret = twing_mifs_change_limit(mifs, level);
	if (ret)
		ret = twing_mifs_change_limit(mifs, level);
	if (ret)
		dev_warn(&mifs->wdev->dev, "cannot set the charge limit to %d%%: %d\n",
			 level, ret);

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

static int twing_mifs_set_property(struct power_supply *psy,
				   const struct power_supply_ext *ext, void *data,
				   enum power_supply_property psp,
				   const union power_supply_propval *val)
{
	if (psp != POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD)
		return -EINVAL;

	return twing_mifs_set_limit(data, val->intval);
}

static int twing_mifs_property_is_writeable(struct power_supply *psy,
					    const struct power_supply_ext *ext,
					    void *data, enum power_supply_property psp)
{
	return psp == POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD;
}

static const enum power_supply_property twing_mifs_properties[] = {
	POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD,
};

static const struct power_supply_ext twing_mifs_ext = {
	.name = "twing-mifs",
	.properties = twing_mifs_properties,
	.num_properties = ARRAY_SIZE(twing_mifs_properties),
	.get_property = twing_mifs_get_property,
	.set_property = twing_mifs_set_property,
	.property_is_writeable = twing_mifs_property_is_writeable,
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

/* Performance mode */

/*
 * Sends one write and waits until the firmware reports the mode. Not repeated:
 * a refusal is a normal answer, for example on battery.
 */
static int twing_mifs_set_mode(struct twing_mifs *mifs, u8 code)
{
	u8 request[MIFS_BUFFER_SIZE] __aligned(8);
	struct wmi_buffer out;
	int waited = 0;
	int ret;

	ret = mifs_build_mode_request(code, request);
	if (ret)
		return ret;

	guard(mutex)(&mifs->lock);

	ret = twing_mifs_read_locked(mifs, MIFS_READ_PERFORMANCE_MODE);
	if (ret < 0)
		return ret;
	if (ret == code)
		return 0;

	ret = twing_mifs_call(mifs, request, &out);
	if (ret)
		return ret;

	ret = mifs_check_write_reply(out.data, out.length);
	if (ret)
		dev_info(&mifs->wdev->dev, "mode 0x%02x rejected, reply %*ph\n", code,
			 (int)min_t(size_t, out.length, 8), out.data);
	kfree(out.data);
	if (ret)
		return ret;

	/* The reply echoes the code even if the firmware keeps the old mode. */
	for (;;) {
		ret = twing_mifs_read_locked(mifs, MIFS_READ_PERFORMANCE_MODE);
		if (ret == code)
			return 0;
		if (waited >= MIFS_MODE_TIMEOUT_MS)
			break;
		msleep(MIFS_MODE_POLL_MS);
		waited += MIFS_MODE_POLL_MS;
	}

	dev_info(&mifs->wdev->dev, "mode 0x%02x not applied, last read %d\n", code, ret);
	return -EIO;
}

static ssize_t performance_mode_show(struct device *dev, struct device_attribute *attr,
				     char *buf)
{
	const char *name;
	int ret;

	ret = twing_mifs_read(dev_get_drvdata(dev), MIFS_READ_PERFORMANCE_MODE);
	if (ret < 0)
		return ret;

	name = mifs_mode_name(ret);
	if (!name)
		return -ENODATA;

	return sysfs_emit(buf, "%s\n", name);
}

static ssize_t performance_mode_store(struct device *dev, struct device_attribute *attr,
				      const char *buf, size_t count)
{
	int ret;

	for (size_t i = 0; i < MIFS_MODE_COUNT; i++) {
		if (sysfs_streq(buf, mifs_modes[i].name)) {
			ret = twing_mifs_set_mode(dev_get_drvdata(dev), mifs_modes[i].code);
			return ret ?: count;
		}
	}

	return -EINVAL;
}
static DEVICE_ATTR_RW(performance_mode);

static ssize_t performance_mode_choices_show(struct device *dev,
					     struct device_attribute *attr, char *buf)
{
	int length = 0;

	for (size_t i = 0; i < MIFS_MODE_COUNT; i++)
		length += sysfs_emit_at(buf, length, "%s%s", i ? " " : "", mifs_modes[i].name);

	return length + sysfs_emit_at(buf, length, "\n");
}
static DEVICE_ATTR_RO(performance_mode_choices);

/* Added by the driver core after probe and removed before unbinding. */
static struct attribute *twing_mifs_attrs[] = {
	&dev_attr_performance_mode.attr,
	&dev_attr_performance_mode_choices.attr,
	NULL
};
ATTRIBUTE_GROUPS(twing_mifs);

/* Diagnostics */

static int twing_mifs_show(struct seq_file *m, enum mifs_read read, const char *format)
{
	int ret = twing_mifs_read(m->private, read);

	if (ret < 0)
		return ret;

	seq_printf(m, format, ret);
	return 0;
}

static int raw_mode_show(struct seq_file *m, void *unused)
{
	return twing_mifs_show(m, MIFS_READ_PERFORMANCE_MODE, "0x%02x\n");
}
DEFINE_SHOW_ATTRIBUTE(raw_mode);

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

	debugfs_create_file("performance_mode", 0400, directory, mifs, &raw_mode_fops);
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
	dev_set_drvdata(dev, mifs);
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
		.dev_groups = twing_mifs_groups,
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
MODULE_DESCRIPTION("MIFS firmware driver for the Xiaomi Book Pro 14");
MODULE_LICENSE("GPL");
