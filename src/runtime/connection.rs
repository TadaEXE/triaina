use crate::common::trit::{ConnectionTrit, StatefulTrit};

/// Resolve one net position. An unknown drive cannot mask a short.
pub fn resolve_trit(drivers: impl IntoIterator<Item = StatefulTrit>) -> ConnectionTrit {
    let mut known = None;
    let mut unknown = false;

    for driver in drivers {
        match ConnectionTrit::try_from(driver) {
            Err(()) => continue, // Released driver.
            Ok(ConnectionTrit::Error) => return ConnectionTrit::Error,
            Ok(ConnectionTrit::Unknown) => unknown = true,
            Ok(value) => {
                if known.is_some_and(|previous| previous != value) {
                    return ConnectionTrit::Error;
                }
                known = Some(value);
            }
        }
    }

    if unknown {
        ConnectionTrit::Unknown
    } else {
        known.unwrap_or(ConnectionTrit::Unknown)
    }
}
