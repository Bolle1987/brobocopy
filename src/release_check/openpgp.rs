// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use ring::signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256, RSA_PKCS1_2048_8192_SHA512};
use sha2::{Digest, Sha256, Sha512};

pub const SIG_MAX_LENGTH: usize = 4096;

const SIG_MAX_MODULUS_LENGTH: usize = 1024;
const SIG_MAX_EXPONENT_LENGTH: usize = 8;

pub(super) fn reason_issuer() -> &'static str {
    "issuer key id or fingerprint is not a trusted key"
}

#[derive(Clone, Copy, Debug)]
pub struct PublicKey<'a> {
    pub modulus: &'a [u8],
    pub exponent: &'a [u8],
    pub fingerprint: [u8; 20],
}

#[derive(Clone, Copy, PartialEq)]
enum HashAlgorithm {
    Sha256,
    Sha512,
}

pub fn verify(data: &[u8], sig: &[u8], keys: &[PublicKey<'_>]) -> Result<(), &'static str> {
    let packet = parse(sig)?;
    let message = signed_message(&packet, data).ok_or("data too large")?;

    let digest = match packet.hash_algorithm {
        HashAlgorithm::Sha256 => Sha256::digest(&message).to_vec(),
        HashAlgorithm::Sha512 => Sha512::digest(&message).to_vec(),
    };
    if digest[..2] != packet.left16[..] {
        return Err("hash does not match (data or signature changed)");
    }

    let mut first_reason: Option<&'static str> = None;
    for key in keys {
        match check_key(&packet, key, &message) {
            Ok(()) => return Ok(()),
            Err(reason) => {
                if first_reason.is_none() || first_reason == Some(reason_issuer()) {
                    first_reason = Some(reason);
                }
            }
        }
    }
    Err(first_reason.unwrap_or("no trusted key"))
}

fn check_key(packet: &Packet<'_>, key: &PublicKey<'_>, message: &[u8]) -> Result<(), &'static str> {
    let mut has_time = false;
    check_subpackets(packet.hashed_area, true, key, &mut has_time)?;
    if !has_time {
        return Err("no signature creation time");
    }
    check_subpackets(packet.unhashed_area, false, key, &mut has_time)?;
    if !verify_rsa(packet, key, message) {
        return Err("RSA signature does not verify with a trusted key");
    }
    Ok(())
}

struct Reader<'a> {
    buffer: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        if length > self.buffer.len() {
            return None;
        }
        let (taken, rest) = self.buffer.split_at(length);
        self.buffer = rest;
        Some(taken)
    }

    fn number(&mut self, length: usize) -> Option<u32> {
        Some(self.take(length)?.iter().fold(0u32, |value, &byte| (value << 8) | u32::from(byte)))
    }

    fn left(&self) -> usize {
        self.buffer.len()
    }
}

struct Packet<'a> {
    hashed: &'a [u8],
    hashed_area: &'a [u8],
    unhashed_area: &'a [u8],
    left16: &'a [u8],
    value: &'a [u8],
    hash_algorithm: HashAlgorithm,
}

fn packet_length(reader: &mut Reader<'_>, tag: u32) -> Result<usize, &'static str> {
    let header = reader.number(1).filter(|header| header & 0x80 != 0).ok_or("not an OpenPGP packet")?;

    let length = if header & 0x40 != 0 {
        if header & 0x3F != tag {
            return Err("unexpected packet type");
        }
        let length = reader.number(1).ok_or("truncated packet header")?;
        if (192..224).contains(&length) {
            let value = reader.number(1).ok_or("truncated packet header")?;
            ((length - 192) << 8) + value + 192
        } else if length == 255 {
            reader.number(4).ok_or("truncated packet header")?
        } else if length >= 224 {
            return Err("partial body length");
        } else {
            length
        }
    } else {
        if (header >> 2) & 0x0F != tag {
            return Err("unexpected packet type");
        }
        if header & 3 == 3 {
            return Err("indeterminate packet length");
        }
        let field_length = if header & 3 == 2 { 4 } else { (header & 3) as usize + 1 };
        reader.number(field_length).ok_or("truncated packet header")?
    };

    Ok(length as usize)
}

fn key_integer<'a>(reader: &mut Reader<'a>, limit: usize) -> Option<&'a [u8]> {
    let bits = reader.number(2)? as usize;
    if bits == 0 || bits > limit * 8 {
        return None;
    }
    let bytes = reader.take(bits.div_ceil(8))?;
    (bytes[0] >> ((bits - 1) % 8) == 1).then_some(bytes)
}

pub(super) fn primary_key(bytes: &[u8]) -> Option<PublicKey<'_>> {
    let mut packets = Reader { buffer: bytes };
    let length = packet_length(&mut packets, 6).ok()?;
    let body = packets.take(length)?;
    let mut reader = Reader { buffer: body };
    if reader.number(1)? != 4 {
        return None;
    }
    reader.take(4)?;
    if reader.number(1)? != 1 {
        return None;
    }
    let modulus = key_integer(&mut reader, SIG_MAX_MODULUS_LENGTH)?;
    let exponent = key_integer(&mut reader, SIG_MAX_EXPONENT_LENGTH)?;
    if reader.left() != 0 {
        return None;
    }
    let mut hash = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    hash.update(&[0x99]);
    hash.update(&u16::try_from(length).ok()?.to_be_bytes());
    hash.update(body);
    Some(PublicKey { modulus, exponent, fingerprint: hash.finish().as_ref().try_into().ok()? })
}

fn parse(sig: &[u8]) -> Result<Packet<'_>, &'static str> {
    let mut reader = Reader { buffer: sig };
    if sig.len() > SIG_MAX_LENGTH {
        return Err("signature file too large");
    }
    let length = packet_length(&mut reader, 2)?;
    if length != reader.left() {
        return Err("packet length does not match the file (truncated or trailing data)");
    }
    let body = reader.buffer;
    if reader.number(1) != Some(4) {
        return Err("not a version 4 signature");
    }
    if reader.number(1) != Some(0x00) {
        return Err("not a signature of a binary document");
    }
    if reader.number(1) != Some(1) {
        return Err("not an RSA signature");
    }
    let hash_algorithm = match reader.number(1).ok_or("truncated signature")? {
        8 => HashAlgorithm::Sha256,
        10 => HashAlgorithm::Sha512,
        _ => return Err("hash algorithm not allowed (only SHA-256 and SHA-512)"),
    };
    let hashed_area = reader.number(2).and_then(|length| reader.take(length as usize)).ok_or("hashed subpackets run past the end")?;
    let hashed = &body[..body.len() - reader.left()];
    let unhashed_area = reader.number(2).and_then(|length| reader.take(length as usize)).ok_or("unhashed subpackets run past the end")?;
    let left16 = reader.take(2).ok_or("truncated signature")?;

    let bits = reader.number(2).filter(|&bits| bits != 0).ok_or("bad signature MPI")?;
    let value = reader.take(bits.div_ceil(8) as usize).ok_or("signature MPI runs past the end")?;
    if value[0] >> ((bits - 1) % 8) != 1 {
        return Err("signature MPI bit count does not match its value");
    }
    if reader.left() != 0 {
        return Err("trailing data after the signature MPI");
    }
    Ok(Packet { hashed, hashed_area, unhashed_area, left16, value, hash_algorithm })
}

fn check_subpackets(area: &[u8], is_hashed: bool, key: &PublicKey<'_>, has_time: &mut bool) -> Result<(), &'static str> {
    let mut reader = Reader { buffer: area };
    while reader.left() != 0 {
        let mut length = reader.number(1).unwrap_or(0);
        if (192..255).contains(&length) {
            let value = reader.number(1).ok_or("truncated subpacket length")?;
            length = ((length - 192) << 8) + value + 192;
        } else if length == 255 {
            length = reader.number(4).ok_or("truncated subpacket length")?;
        }
        let subpacket = (length != 0).then(|| reader.take(length as usize)).flatten().ok_or("bad subpacket length")?;
        let (kind, body) = (subpacket[0], &subpacket[1..]);
        match kind & 0x7F {
            2 => {
                if !is_hashed || body.len() != 4 || *has_time {
                    return Err("bad creation time subpacket");
                }
                *has_time = true;
            }
            16 => {
                if body != &key.fingerprint[12..] {
                    return Err(reason_issuer());
                }
            }
            33 => {
                if body.len() != 21 || body[0] != 4 || body[1..] != key.fingerprint {
                    return Err(reason_issuer());
                }
            }
            _ => {
                if kind & 0x80 != 0 {
                    return Err("unknown critical subpacket");
                }
            }
        }
    }
    Ok(())
}

fn signed_message(packet: &Packet<'_>, data: &[u8]) -> Option<Vec<u8>> {
    let length = u32::try_from(packet.hashed.len()).ok()?.to_be_bytes();
    let mut message = Vec::with_capacity(data.len() + packet.hashed.len() + 6);
    message.extend_from_slice(data);
    message.extend_from_slice(packet.hashed);
    message.extend_from_slice(&[0x04, 0xFF, length[0], length[1], length[2], length[3]]);
    Some(message)
}

fn verify_rsa(packet: &Packet<'_>, key: &PublicKey<'_>, message: &[u8]) -> bool {
    let modulus_length = key.modulus.len();
    if modulus_length == 0 || modulus_length > SIG_MAX_MODULUS_LENGTH || key.modulus[0] == 0 {
        return false;
    }
    if key.exponent.is_empty() || key.exponent.len() > SIG_MAX_EXPONENT_LENGTH {
        return false;
    }
    if packet.value.len() > modulus_length {
        return false;
    }
    let mut value = vec![0u8; modulus_length];
    value[modulus_length - packet.value.len()..].copy_from_slice(packet.value);
    let params = match packet.hash_algorithm {
        HashAlgorithm::Sha256 => &RSA_PKCS1_2048_8192_SHA256,
        HashAlgorithm::Sha512 => &RSA_PKCS1_2048_8192_SHA512,
    };
    RsaPublicKeyComponents { n: key.modulus, e: key.exponent }.verify(params, message, &value).is_ok()
}
