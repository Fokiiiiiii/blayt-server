use std::net::{IpAddr, Ipv4Addr};

pub const GATEWAY: Ipv4Addr = Ipv4Addr::new(10, 99, 0, 3);

pub trait Resolver {
    fn resolve(&mut self, name: &str) -> Option<Vec<IpAddr>>;
}

pub fn reply(query: &[u8], resolver: &mut impl Resolver) -> Option<Vec<u8>> {
    let header = query.get(..12)?;
    if header[2] & 0x80 != 0 {
        return None;
    }
    let mut result = vec![header[0], header[1], 0x80 | (header[2] & 0x79), 0x80];
    result.resize(12, 0);
    if header[2] & 0x78 != 0 {
        result[3] |= 4;
        return Some(result);
    }
    let Some((name, kind, class, end)) = question(query) else {
        result[3] |= 1;
        return Some(result);
    };
    result[5] = 1;
    result.extend_from_slice(&query[12..end]);
    if class != 1 || !matches!(kind, 1 | 28) {
        return Some(result);
    }
    let Some(addresses) = resolver.resolve(&name) else {
        result[3] |= 2;
        return Some(result);
    };
    for address in addresses {
        let mut ipv6 = [0; 16];
        let mut ipv4 = [0; 4];
        let bytes: &[u8] = match address {
            IpAddr::V4(address) if kind == 1 => {
                ipv4.copy_from_slice(&address.octets());
                &ipv4
            }
            IpAddr::V6(address) if kind == 28 => {
                ipv6.copy_from_slice(&address.octets());
                &ipv6
            }
            _ => continue,
        };
        if result.len() + 12 + bytes.len() > 512 {
            result[2] |= 2;
            break;
        }
        result[7] += 1;
        result.extend_from_slice(&[0xc0, 12]);
        result.extend_from_slice(&kind.to_be_bytes());
        result.extend_from_slice(&[0, 1, 0, 0, 0, 30, 0, bytes.len() as u8]);
        result.extend_from_slice(bytes);
    }
    Some(result)
}

fn question(query: &[u8]) -> Option<(String, u16, u16, usize)> {
    if query[4..6] != [0, 1] {
        return None;
    }
    let mut offset = 12;
    let mut name = String::new();
    loop {
        let len = usize::from(*query.get(offset)?);
        offset += 1;
        if offset > 267 || len > 63 {
            return None;
        }
        if len == 0 {
            break;
        }
        let label = query.get(offset..offset + len)?;
        if !label
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        {
            return None;
        }
        if !name.is_empty() {
            name.push('.');
        }
        name.push_str(std::str::from_utf8(label).ok()?);
        offset += len;
    }
    let [a, b, c, d] = *query.get(offset..offset + 4)?.as_array::<4>()?;
    Some((
        name,
        u16::from_be_bytes([a, b]),
        u16::from_be_bytes([c, d]),
        offset + 4,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;

    impl Resolver for Fake {
        fn resolve(&mut self, name: &str) -> Option<Vec<IpAddr>> {
            (name == "sdk.example").then(|| {
                vec![
                    "192.0.2.17".parse().unwrap(),
                    "2001:db8::1".parse().unwrap(),
                ]
            })
        }
    }

    fn query(name: &str, kind: u16) -> Vec<u8> {
        let mut bytes = vec![1, 2, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            bytes.push(label.len() as u8);
            bytes.extend_from_slice(label.as_bytes());
        }
        bytes.push(0);
        bytes.extend_from_slice(&kind.to_be_bytes());
        bytes.extend_from_slice(&[0, 1]);
        bytes
    }

    #[test]
    fn resolves_names_and_rejects_malformed() {
        let a = reply(&query("sdk.example", 1), &mut Fake).unwrap();
        assert!(a.ends_with(&[192, 0, 2, 17]));
        let missing = reply(&query("unknown.example", 1), &mut Fake).unwrap();
        assert_eq!(missing[3] & 15, 2);
        assert!(reply(&[1, 2], &mut Fake).is_none());
    }
}
