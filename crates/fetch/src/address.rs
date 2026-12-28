// SPDX-License-Identifier: Apache-2.0
//! What an address is for. Only a public one is somewhere on the internet; behind every other kind can be something that
//! trusts whoever comes from inside.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The kind of an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressKind {
    /// Somewhere on the internet.
    Public,
    /// This computer itself.
    ThisComputer,
    /// In the network of an office, a home or a cluster.
    PrivateNetwork,
    /// On the same cable, or the computer a container runs on.
    LinkLocal,
    /// Where a cloud hands its servers their credentials.
    CloudCredentials,
    /// Set aside for something else: groups, examples, measurements, ways from one protocol to another.
    Reserved,
}

impl AddressKind {
    /// The kind of this address. One of the old protocol inside one of the new is looked at as the old one.
    #[must_use]
    pub fn of(address: IpAddr) -> Self {
        match address.to_canonical() {
            IpAddr::V4(address) => of_v4(address),
            IpAddr::V6(address) => of_v6(address),
        }
    }
}

type V4 = (Ipv4Addr, u32);
type V6 = (Ipv6Addr, u32);

const fn v4(a: u8, b: u8, c: u8, d: u8, bits: u32) -> V4 {
    (Ipv4Addr::new(a, b, c, d), bits)
}

const fn v6(start: [u16; 3], bits: u32) -> V6 {
    let [a, b, c] = start;
    (Ipv6Addr::new(a, b, c, 0, 0, 0, 0, 0), bits)
}

const CREDENTIALS_V4: [Ipv4Addr; 4] = [
    Ipv4Addr::new(169, 254, 169, 254),
    Ipv4Addr::new(169, 254, 170, 2),
    Ipv4Addr::new(169, 254, 170, 23),
    Ipv4Addr::new(100, 100, 100, 200),
];
const CREDENTIALS_V6: [Ipv6Addr; 2] = [
    Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254),
    Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x23),
];

const PRIVATE_V4: [V4; 4] = [
    v4(10, 0, 0, 0, 8),
    v4(172, 16, 0, 0, 12),
    v4(192, 168, 0, 0, 16),
    // A provider between its customers and the internet, and private networks over the internet.
    v4(100, 64, 0, 0, 10),
];

const RESERVED_V4: [V4; 12] = [
    v4(0, 0, 0, 0, 8),
    v4(192, 0, 0, 0, 24),
    v4(192, 0, 2, 0, 24),
    v4(192, 31, 196, 0, 24),
    v4(192, 52, 193, 0, 24),
    v4(192, 88, 99, 0, 24),
    v4(192, 175, 48, 0, 24),
    v4(198, 18, 0, 0, 15),
    v4(198, 51, 100, 0, 24),
    v4(203, 0, 113, 0, 24),
    v4(224, 0, 0, 0, 4),
    v4(240, 0, 0, 0, 4),
];

const UNIQUE_LOCAL: V6 = v6([0xfc00, 0, 0], 7);
const LINK_LOCAL: V6 = v6([0xfe80, 0, 0], 10);
/// Everything a provider hands out today.
const HANDED_OUT: V6 = v6([0x2000, 0, 0], 3);
const RESERVED_V6: [V6; 5] = [
    v6([0x2001, 0, 0], 23),
    v6([0x2001, 0xdb8, 0], 32),
    v6([0x2002, 0, 0], 16),
    v6([0x2620, 0x4f, 0x8000], 48),
    v6([0x3fff, 0, 0], 20),
];

fn of_v4(address: Ipv4Addr) -> AddressKind {
    let within = |(start, bits): V4| {
        let apart = address.to_bits() ^ start.to_bits();
        apart.leading_zeros() >= bits
    };
    if CREDENTIALS_V4.contains(&address) {
        AddressKind::CloudCredentials
    } else if address.is_loopback() {
        AddressKind::ThisComputer
    } else if address.is_link_local() {
        AddressKind::LinkLocal
    } else if PRIVATE_V4.into_iter().any(within) {
        AddressKind::PrivateNetwork
    } else if RESERVED_V4.into_iter().any(within) {
        AddressKind::Reserved
    } else {
        AddressKind::Public
    }
}

fn of_v6(address: Ipv6Addr) -> AddressKind {
    let within = |(start, bits): V6| {
        let apart = address.to_bits() ^ start.to_bits();
        apart.leading_zeros() >= bits
    };
    if CREDENTIALS_V6.contains(&address) {
        AddressKind::CloudCredentials
    } else if address.is_loopback() {
        AddressKind::ThisComputer
    } else if within(LINK_LOCAL) {
        AddressKind::LinkLocal
    } else if within(UNIQUE_LOCAL) {
        AddressKind::PrivateNetwork
    } else if !within(HANDED_OUT) || RESERVED_V6.into_iter().any(within) {
        AddressKind::Reserved
    } else {
        AddressKind::Public
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_known_by_its_first_and_its_last_address() {
        for (addresses, kind) in [
            (
                "1.1.1.1 9.255.255.255 11.0.0.0 172.15.255.255 172.32.0.0 223.255.255.255",
                AddressKind::Public,
            ),
            (
                "100.63.255.255 100.128.0.0 192.167.255.255 192.169.0.0 198.20.0.0 169.253.1.1",
                AddressKind::Public,
            ),
            (
                "2606:4700::1111 2a00:1450::1 2001:4860:4860::8888 2400::1",
                AddressKind::Public,
            ),
            (
                "127.0.0.1 127.255.255.255 ::1 ::ffff:127.0.0.1",
                AddressKind::ThisComputer,
            ),
            (
                "10.0.0.0 10.255.255.255 172.16.0.0 172.31.255.255 192.168.0.0 192.168.255.255",
                AddressKind::PrivateNetwork,
            ),
            (
                "100.64.0.0 100.127.255.255 fc00::1 fdff::1 ::ffff:10.1.2.3",
                AddressKind::PrivateNetwork,
            ),
            (
                "169.254.0.1 169.254.255.255 fe80::1 febf::1 ::ffff:169.254.1.2",
                AddressKind::LinkLocal,
            ),
            (
                "169.254.169.254 169.254.170.2 100.100.100.200 fd00:ec2::254 ::ffff:169.254.169.254",
                AddressKind::CloudCredentials,
            ),
            (
                "0.0.0.0 0.1.2.3 192.0.0.8 192.0.2.1 192.88.99.1 198.18.0.1 198.19.255.255",
                AddressKind::Reserved,
            ),
            (
                "198.51.100.7 203.0.113.9 224.0.0.1 239.1.1.1 240.0.0.1 255.255.255.255",
                AddressKind::Reserved,
            ),
            (
                "192.175.48.1 192.31.196.1 192.52.193.1",
                AddressKind::Reserved,
            ),
            (
                ":: ::7f00:1 64:ff9b::7f00:1 64:ff9b:1::1 100::1 fec0::1 ff02::1 5f00::1",
                AddressKind::Reserved,
            ),
            (
                "2001::1 2001:2::1 2001:3::1 2001:10::1 2001:20::1 2001:db8::1 2002:7f00:1::1",
                AddressKind::Reserved,
            ),
            (
                "2001:4:112::1 2620:4f:8000::1 3fff::1 ::ffff:0:7f00:1",
                AddressKind::Reserved,
            ),
        ] {
            for address in addresses.split(' ') {
                let parsed: IpAddr = address.parse().expect("an address");
                assert_eq!(AddressKind::of(parsed), kind, "{address}");
            }
        }
    }
}
