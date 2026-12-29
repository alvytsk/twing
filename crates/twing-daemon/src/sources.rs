//! Where events come from: the kernel, logind and UPower.

use std::{io, thread};

use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender},
};
use rustix::{
    io::Errno,
    net::{self, AddressFamily, RecvFlags, SocketFlags, SocketType, netlink},
};
use tracing::{debug, error, warn};
use zbus::{Connection, OwnedObjectPath, fdo::DBusProxy, proxy, proxy::CacheProperties};

use crate::engine::Event;

const KERNEL_EVENTS: u32 = 1;
const POWER_SUPPLY: &[u8] = b"SUBSYSTEM=power_supply";

/// Reports kernel power events from a thread that sleeps until one arrives.
pub fn watch_power(events: UnboundedSender<Event>) -> io::Result<()> {
    let socket = net::socket_with(
        AddressFamily::NETLINK,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        Some(netlink::KOBJECT_UEVENT),
    )?;
    net::bind(&socket, &netlink::SocketAddrNetlink::new(0, KERNEL_EVENTS))?;
    thread::Builder::new()
        .name("power-events".to_owned())
        .spawn(move || {
            let mut buffer = vec![0; 16 * 1024];
            loop {
                let relevant = match net::recv(&socket, buffer.as_mut_slice(), RecvFlags::empty()) {
                    // Never log the content: it includes the serial number.
                    Ok((length, _)) => is_power_event(&buffer[..length]),
                    Err(Errno::INTR) => false,
                    // Events were lost, so anything may have changed.
                    Err(Errno::NOBUFS) => true,
                    Err(error) => {
                        // Without events the daemon is useless; systemd restarts it.
                        error!("cannot receive kernel events: {error}");
                        std::process::exit(1);
                    }
                };
                if relevant && events.unbounded_send(Event::Refresh).is_err() {
                    return;
                }
            }
        })?;
    Ok(())
}

fn is_power_event(message: &[u8]) -> bool {
    message
        .split(|byte| *byte == 0)
        .any(|field| field == POWER_SUPPLY)
}

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Login {
    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

/// Reports every resume. Ends only with the bus connection.
pub async fn watch_resume(
    connection: &Connection,
    events: UnboundedSender<Event>,
) -> zbus::Result<()> {
    let login = LoginProxy::builder(connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let mut signals = login.receive_prepare_for_sleep().await?;
    while let Some(signal) = signals.next().await {
        if !signal.args()?.start && events.unbounded_send(Event::Refresh).is_err() {
            break;
        }
    }
    Ok(())
}

#[proxy(
    interface = "org.freedesktop.UPower",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower"
)]
trait Upower {
    fn enumerate_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
}

#[proxy(
    interface = "org.freedesktop.UPower.Device",
    default_service = "org.freedesktop.UPower"
)]
trait UpowerDevice {
    #[zbus(property)]
    fn charge_threshold_enabled(&self) -> zbus::Result<bool>;
}

/// Looks at UPower's charge limit whenever asked. Its own change signals would
/// wake the daemon at every battery update (DMN-011).
pub async fn watch_upower(
    connection: &Connection,
    mut requests: UnboundedReceiver<()>,
    events: UnboundedSender<Event>,
) {
    let mut last = false;
    while requests.next().await.is_some() {
        while requests.try_recv().is_ok() {}
        let enabled = match upower_limit(connection).await {
            Ok(enabled) => enabled,
            Err(error) => {
                debug!("cannot ask UPower: {error}");
                continue;
            }
        };
        if enabled != last {
            last = enabled;
            if enabled {
                warn!("UPower also controls the charge limit");
            }
            if events.unbounded_send(Event::UpowerLimit(enabled)).is_err() {
                return;
            }
        }
    }
}

async fn upower_limit(connection: &Connection) -> zbus::Result<bool> {
    let bus = DBusProxy::new(connection).await?;
    // Do not start UPower just to ask.
    if !bus
        .name_has_owner("org.freedesktop.UPower".try_into()?)
        .await?
    {
        return Ok(false);
    }
    let upower = UpowerProxy::builder(connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    for path in upower.enumerate_devices().await? {
        let device = UpowerDeviceProxy::builder(connection)
            .path(path)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        // Older versions do not have the property.
        if device.charge_threshold_enabled().await.unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_power_events_count() {
        let event = |subsystem: &str| format!("change@/devices/x\0ACTION=change\0{subsystem}\0");
        assert!(is_power_event(event("SUBSYSTEM=power_supply").as_bytes()));
        assert!(!is_power_event(event("SUBSYSTEM=usb").as_bytes()));
        assert!(!is_power_event(
            event("X_SUBSYSTEM=power_supply").as_bytes()
        ));
        assert!(!is_power_event(b""));
    }
}
