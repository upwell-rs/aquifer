//! Std types with no single obvious native shape, read through their serde impls so they read
//! exactly as they always have.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::time::Duration;

use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;

/// Implements `Codec` for each type by handing the reader to serde.
macro_rules! bridged {
    ($($ty:ty),+) => {
        $(
            impl Codec for $ty {
                fn decode<R: Resolve>(
                    reader: ConfigReader<'_, '_, R>,
                ) -> Result<Self, TemplateError> {
                    reader.serde()
                }
            }
        )+
    };
}

bridged!(
    Duration,
    IpAddr,
    Ipv4Addr,
    Ipv6Addr,
    SocketAddr,
    SocketAddrV4,
    SocketAddrV6
);
