use std::num::TryFromIntError;

pub const INITIAL_RC4_KEY: [u8; 8] = 1234567890u64.to_le_bytes();
pub const DH64_PRIME: u64 = 0xffff_ffff_ffff_ffc5;
pub const DH64_GENERATOR: u64 = 5;

pub struct Rc4Cipher {
    state: [u8; 256],
    i: u8,
    j: u8,
}

impl Rc4Cipher {
    pub fn new(key: &[u8]) -> Self {
        let key = if key.is_empty() { &[0][..] } else { key };
        let mut state = [0u8; 256];
        for (i, byte) in state.iter_mut().enumerate() {
            *byte = i as u8;
        }
        let mut j = 0u8;
        for i in 0..256 {
            j = j.wrapping_add(state[i]).wrapping_add(key[i % key.len()]);
            state.swap(i, usize::from(j));
        }
        Self { state, i: 0, j: 0 }
    }

    pub fn apply_keystream(&mut self, data: &mut [u8]) {
        for byte in data {
            self.i = self.i.wrapping_add(1);
            self.j = self.j.wrapping_add(self.state[usize::from(self.i)]);
            self.state.swap(usize::from(self.i), usize::from(self.j));
            let k = self.state[usize::from(
                self.state[usize::from(self.i)].wrapping_add(self.state[usize::from(self.j)]),
            )];
            *byte ^= k;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientMessage<'a> {
    pub msg_id: u16,
    pub param: u32,
    pub body: &'a [u8],
}

pub fn next_frame(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let (header, rest) = input.split_first_chunk::<4>()?;
    let len = usize::try_from(u32::from_le_bytes(*header)).ok()?;
    rest.split_at_checked(len)
}

pub fn append_frame(out: &mut Vec<u8>, body: &[u8]) -> Result<(), TryFromIntError> {
    let len = u32::try_from(body.len())?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(body);
    Ok(())
}

pub fn append_server_message(
    out: &mut Vec<u8>,
    msg_id: u16,
    payload: &[u8],
) -> Result<(), TryFromIntError> {
    let mut body = Vec::with_capacity(2 + payload.len());
    body.extend_from_slice(&msg_id.to_le_bytes());
    body.extend_from_slice(payload);
    append_frame(out, &body)
}

pub fn append_client_frame(
    out: &mut Vec<u8>,
    cipher: &mut Rc4Cipher,
    msg_id: u16,
    param: u32,
    body: &[u8],
) -> Result<(), TryFromIntError> {
    let mut plaintext = Vec::with_capacity(6 + body.len());
    plaintext.extend_from_slice(&msg_id.to_le_bytes());
    plaintext.extend_from_slice(&param.to_le_bytes());
    plaintext.extend_from_slice(body);
    cipher.apply_keystream(&mut plaintext);
    append_frame(out, &plaintext)
}

pub fn split_client_message(plaintext: &[u8]) -> Option<ClientMessage<'_>> {
    let (head, body) = plaintext.split_first_chunk::<6>()?;
    Some(ClientMessage {
        msg_id: u16::from_le_bytes([head[0], head[1]]),
        param: u32::from_le_bytes([head[2], head[3], head[4], head[5]]),
        body,
    })
}

pub fn append_player_updates(
    out: &mut Vec<u8>,
    display_name: &str,
    training_materials_e: u32,
    team: Option<&blayt_sdk::Team>,
) -> Result<(), TryFromIntError> {
    let base = crate::cedar_proto::messages::GCltActorBase {
        sprop_id: vec![crate::cedar_proto::actor_prop::NICKNAME],
        sprop_value: vec![display_name.to_owned()],
        ..Default::default()
    };
    let mut profile = crate::cedar_proto::msg_id::G_CLT_ACTOR_BASE
        .to_le_bytes()
        .to_vec();
    profile.extend_from_slice(&crate::cedar_proto::messages::ProtoMessage::encode(&base));
    append_frame(out, &profile)?;
    let mut item = vec![0x08, 3, 0x10];
    append_varint(&mut item, u64::from(training_materials_e));
    let mut inventory = 12u16.to_le_bytes().to_vec();
    inventory.push(0x12);
    append_varint(&mut inventory, item.len() as u64);
    inventory.extend_from_slice(&item);
    append_frame(out, &inventory)?;
    if let Some(team) = team.filter(|team| team.member_ids.len() == 4) {
        let mut inner = Vec::new();
        inner.push(0x12);
        append_varint(&mut inner, team.name.len() as u64);
        inner.extend_from_slice(team.name.as_bytes());
        inner.push(0x20);
        append_varint(&mut inner, u64::from(team.commander_id));
        let mut packed = Vec::new();
        for id in team
            .member_ids
            .iter()
            .copied()
            .chain([team.vehicle_id.unwrap_or(0)])
        {
            append_varint(&mut packed, u64::from(id));
        }
        inner.push(0x2a);
        append_varint(&mut inner, packed.len() as u64);
        inner.extend_from_slice(&packed);
        let mut update = 26u16.to_le_bytes().to_vec();
        update.push(0x12);
        append_varint(&mut update, inner.len() as u64);
        update.extend_from_slice(&inner);
        append_frame(out, &update)?;
    }
    Ok(())
}

pub fn append_known_boilerplate_frame(
    out: &mut Vec<u8>,
    kind: u16,
) -> Result<bool, TryFromIntError> {
    let body = match kind {
        148 | 121 | 152 | 164 | 9 => kind.to_le_bytes().to_vec(),
        88 | 44 => vec![kind as u8, 0, 8, 1],
        51 => vec![51, 0, 16, 100],
        188 => vec![188, 0, 8, 5],
        31 => vec![31, 0, 8, 2],
        _ => return Ok(false),
    };
    append_frame(out, &body)?;
    Ok(true)
}

fn append_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub fn split_server_message(body: &[u8]) -> Option<(u16, &[u8])> {
    let (kind, payload) = body.split_first_chunk::<2>()?;
    Some((u16::from_le_bytes(*kind), payload))
}

pub mod dh64 {
    use super::{DH64_GENERATOR, DH64_PRIME};
    use std::hash::{BuildHasher, Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(1);

    pub fn mod_pow(base: u64, mut exp: u64, modulus: u64) -> u64 {
        if modulus == 0 {
            return 0;
        }
        let m = u128::from(modulus);
        let mut result = 1u128 % m;
        let mut b = u128::from(base) % m;
        while exp != 0 {
            if exp & 1 != 0 {
                result = result * b % m;
            }
            b = b * b % m;
            exp >>= 1;
        }
        result as u64
    }

    pub fn public_key(private_key: u64) -> Option<u64> {
        (private_key != 0).then(|| mod_pow(DH64_GENERATOR, private_key, DH64_PRIME))
    }

    pub fn shared_secret(private_key: u64, peer_public_key: u64) -> Option<u64> {
        (private_key != 0 && peer_public_key != 0)
            .then(|| mod_pow(peer_public_key, private_key, DH64_PRIME))
    }

    pub fn generate_keypair() -> (u64, u64) {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .hash(&mut hasher);
        std::process::id().hash(&mut hasher);
        COUNTER.fetch_add(1, Ordering::Relaxed).hash(&mut hasher);
        let private = (hasher.finish() % (DH64_PRIME - 1)).max(1);
        (private, public_key(private).expect("non-zero private key"))
    }
}

#[cfg(test)]
mod tests {
    use super::{append_frame, next_frame, split_server_message};
    #[test]
    fn splits_complete_frames_and_leaves_partial_frames_pending() {
        let first = [0x5a; 258];
        let second = b"next";
        let mut frames = Vec::new();
        append_frame(&mut frames, &first).unwrap();
        let first_end = frames.len();
        append_frame(&mut frames, second).unwrap();
        append_frame(&mut frames, &[]).unwrap();
        assert_eq!(&frames[..4], &[2, 1, 0, 0]);
        for end in 0..first_end {
            assert_eq!(next_frame(&frames[..end]), None);
        }
        let (body, rest) = next_frame(&frames[..first_end + 6]).unwrap();
        assert_eq!(body, first);
        assert_eq!(rest, &frames[first_end..first_end + 6]);
        assert_eq!(next_frame(rest), None);
        let (body, rest) = next_frame(&frames).unwrap();
        assert_eq!(body, first);
        let (body, rest) = next_frame(rest).unwrap();
        assert_eq!(body, second);
        let (body, rest) = next_frame(rest).unwrap();
        assert!(body.is_empty());
        assert!(rest.is_empty());
        let message = [0xfe, 0xca, 0x08, 0x01];
        assert_eq!(split_server_message(&[]), None);
        assert_eq!(split_server_message(&message[..1]), None);
        assert_eq!(split_server_message(&message[..2]), Some((0xcafe, &[][..])));
        assert_eq!(
            split_server_message(&message),
            Some((0xcafe, &message[2..]))
        );
    }
    #[test]
    fn known_boilerplate_frames_match_both_captures() {
        for (kind, expected) in [
            (148, &[2, 0, 0, 0, 148, 0][..]),
            (121, &[2, 0, 0, 0, 121, 0][..]),
            (88, &[4, 0, 0, 0, 88, 0, 8, 1][..]),
            (44, &[4, 0, 0, 0, 44, 0, 8, 1][..]),
            (51, &[4, 0, 0, 0, 51, 0, 16, 100][..]),
            (152, &[2, 0, 0, 0, 152, 0][..]),
            (164, &[2, 0, 0, 0, 164, 0][..]),
            (9, &[2, 0, 0, 0, 9, 0][..]),
            (188, &[4, 0, 0, 0, 188, 0, 8, 5][..]),
            (31, &[4, 0, 0, 0, 31, 0, 8, 2][..]),
        ] {
            let mut output = Vec::new();
            assert!(super::append_known_boilerplate_frame(&mut output, kind).unwrap());
            assert_eq!(output, expected);
        }
        let mut output = Vec::new();
        assert!(!super::append_known_boilerplate_frame(&mut output, 2).unwrap());
        assert!(output.is_empty());
    }
    #[test]
    fn captured_handshake_ciphertext_and_dh_vector_match() {
        use super::{ClientMessage, INITIAL_RC4_KEY, Rc4Cipher, dh64, split_client_message};
        let ciphertext = [
            0x82, 0xb5, 0xf3, 0x93, 0x90, 0x5a, 0x76, 0xbd, 0xc0, 0x1b, 0x38, 0x61, 0x5f, 0xe4,
            0xc2, 0x16, 0x8a,
        ];
        let mut plaintext = ciphertext;
        Rc4Cipher::new(&INITIAL_RC4_KEY).apply_keystream(&mut plaintext);
        assert_eq!(
            plaintext,
            [
                0x01, 0, 0, 0, 0, 0, 0x10, 0xf8, 0x87, 0xaf, 0xc8, 0xf3, 0xb1, 0xc7, 0xfe, 0xc2,
                0x01
            ]
        );
        let parsed = split_client_message(&plaintext).unwrap();
        assert_eq!(
            parsed,
            ClientMessage {
                msg_id: 1,
                param: 0,
                body: &[
                    0x10, 0xf8, 0x87, 0xaf, 0xc8, 0xf3, 0xb1, 0xc7, 0xfe, 0xc2, 0x01
                ]
            }
        );
        let server = [
            0x02, 0x00, 0x10, 0xc7, 0x9f, 0x94, 0xa6, 0x93, 0xd8, 0xcf, 0xb4, 0xea, 0x01,
        ];
        assert_eq!(
            super::split_server_message(&server),
            Some((2, &server[2..]))
        );
        assert_eq!(
            dh64::shared_secret(9220641078176806306, 16891100876964696007),
            Some(16725111642323825014)
        );
    }

    #[test]
    fn client_frame_encrypts_message_and_server_frame_stays_plaintext() {
        use super::{Rc4Cipher, append_client_frame, append_server_message, next_frame};
        let mut output = Vec::new();
        append_server_message(&mut output, 2, &[0x10, 0x01]).unwrap();
        assert_eq!(&output, &[4, 0, 0, 0, 2, 0, 0x10, 0x01]);
        let mut encrypted = Vec::new();
        append_client_frame(
            &mut encrypted,
            &mut Rc4Cipher::new(&[1, 2, 3]),
            7,
            9,
            &[0xaa],
        )
        .unwrap();
        let (body, rest) = next_frame(&encrypted).unwrap();
        assert!(rest.is_empty());
        let mut recovered = body.to_vec();
        Rc4Cipher::new(&[1, 2, 3]).apply_keystream(&mut recovered);
        assert_eq!(recovered, [7, 0, 9, 0, 0, 0, 0xaa]);
    }
}
