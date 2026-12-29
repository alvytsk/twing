//! Asks Polkit whether a caller may change the charge limit.

use std::collections::HashMap;

use tracing::warn;
use zbus::{Connection, Variant, message::Header, proxy, proxy::CacheProperties};

const ACTION: &str = "io.github.alvytsk.twing.manage-charging";
const ALLOW_USER_INTERACTION: u32 = 1;

#[proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    /// Returns whether the subject is authorized, whether it could be after
    /// a password, and details.
    fn check_authorization(
        &self,
        subject: &(&str, HashMap<&str, Variant<'_>>),
        action_id: &str,
        details: &HashMap<&str, &str>,
        flags: u32,
        cancellation_id: &str,
    ) -> zbus::Result<(bool, bool, HashMap<String, String>)>;
}

/// Denies if the caller is unknown or Polkit does not answer.
pub async fn is_authorized(connection: &Connection, header: &Header<'_>) -> bool {
    match check(connection, header).await {
        Ok(authorized) => authorized,
        Err(error) => {
            warn!("denying a request, Polkit did not answer: {error}");
            false
        }
    }
}

async fn check(connection: &Connection, header: &Header<'_>) -> zbus::Result<bool> {
    // The bus guarantees this name; a process ID could be reused.
    let Some(sender) = header.sender() else {
        return Ok(false);
    };
    let subject = (
        "system-bus-name",
        HashMap::from([("name", Variant::from(sender.as_str()))]),
    );
    let authority = AuthorityProxy::builder(connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let (authorized, _, _) = authority
        .check_authorization(
            &subject,
            ACTION,
            &HashMap::new(),
            ALLOW_USER_INTERACTION,
            "",
        )
        .await?;
    Ok(authorized)
}
