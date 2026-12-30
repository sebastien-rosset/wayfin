//! The encryption of S-63: Blowfish in blocks, padded, over a ZIP archive of the file.

use blowfish::Blowfish;
use blowfish::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

use crate::s57::MAX_BYTES;
use crate::s100::archive;

const BLOCK: usize = 8;

/// The bytes decrypted and their padding taken off; none if there is none that is sound.
pub(super) fn decrypt(key: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(BLOCK) {
        return None;
    }
    let cipher: Blowfish = Blowfish::new_from_slice(key).ok()?;
    let mut out = bytes.to_vec();
    for block in out.chunks_exact_mut(BLOCK) {
        let mut one = Array::try_from(&*block).ok()?;
        cipher.decrypt_block(&mut one);
        block.copy_from_slice(&one);
    }
    let pad = usize::from(*out.last()?);
    let end = out.len().checked_sub(pad)?;
    let sound = (1..=BLOCK).contains(&pad) && out[end..].iter().all(|&b| usize::from(b) == pad);
    sound.then(|| {
        out.truncate(end);
        out
    })
}

/// The bytes padded to whole blocks and encrypted.
pub(super) fn encrypt(key: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let cipher: Blowfish = Blowfish::new_from_slice(key).ok()?;
    let pad = BLOCK - bytes.len() % BLOCK;
    let mut out = bytes.to_vec();
    out.resize(bytes.len() + pad, u8::try_from(pad).ok()?);
    for block in out.chunks_exact_mut(BLOCK) {
        let mut one = Array::try_from(&*block).ok()?;
        cipher.encrypt_block(&mut one);
        block.copy_from_slice(&one);
    }
    Some(out)
}

/// The plain cell file that `bytes` hold under the key.
pub(super) fn open(key: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    archive::unpack(&decrypt(key, bytes)?, MAX_BYTES)
}
