use aes::cipher::KeyInit;
use aes::{Aes128, Aes256};
use cbc::cipher::{
    block_padding::{NoPadding, Pkcs7},
    BlockModeDecrypt, BlockModeEncrypt, KeyIvInit,
};
use md5::{Digest as Md5Digest, Md5};
use pdf_common::error::{PdfDomain, PdfWasmError};
use serde::Serialize;
use serde_json::json;
use sha2::{Sha256, Sha384, Sha512};

use crate::parser::{PdfDict, PdfObject};

type Aes128CbcDec = cbc::Decryptor<Aes128>;
type Aes256CbcDec = cbc::Decryptor<Aes256>;

const PDF_PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPermissions {
    pub can_print: bool,
    pub can_print_high_quality: bool,
    pub can_modify: bool,
    pub can_copy: bool,
    pub can_annotate: bool,
    pub can_fill_forms: bool,
    pub can_assemble: bool,
    pub can_extract_for_accessibility: bool,
}

impl Default for PdfPermissions {
    fn default() -> Self {
        Self {
            can_print: true,
            can_print_high_quality: true,
            can_modify: true,
            can_copy: true,
            can_annotate: true,
            can_fill_forms: true,
            can_assemble: true,
            can_extract_for_accessibility: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptMethod {
    None,
    Rc4,
    Aes128,
    Aes256,
}

#[derive(Debug, Clone)]
pub struct SecurityContext {
    pub is_encrypted: bool,
    pub requires_password: bool,
    pub is_owner: bool,
    pub permissions: PdfPermissions,
    pub file_key: Option<Vec<u8>>,
    pub method: CryptMethod,
    pub revision: u32,
    pub encrypt_metadata: bool,
}

impl Default for SecurityContext {
    fn default() -> Self {
        Self {
            is_encrypted: false,
            requires_password: false,
            is_owner: true,
            permissions: PdfPermissions::default(),
            file_key: None,
            method: CryptMethod::None,
            revision: 0,
            encrypt_metadata: true,
        }
    }
}

pub fn parse_permissions(p_val: i32) -> PdfPermissions {
    let bits = p_val as u32;
    PdfPermissions {
        can_print: (bits & (1 << 2)) != 0,
        can_print_high_quality: (bits & (1 << 11)) != 0,
        can_modify: (bits & (1 << 3)) != 0,
        can_copy: (bits & (1 << 4)) != 0,
        can_annotate: (bits & (1 << 5)) != 0,
        can_fill_forms: (bits & (1 << 8)) != 0,
        can_assemble: (bits & (1 << 10)) != 0,
        can_extract_for_accessibility: (bits & (1 << 9)) != 0,
    }
}

impl SecurityContext {
    pub fn encryption_algorithm(&self) -> &'static str {
        if !self.is_encrypted {
            return "none";
        }
        match self.method {
            CryptMethod::None => "none",
            CryptMethod::Rc4 => {
                if self.revision <= 2 {
                    "RC4-40"
                } else {
                    "RC4-128"
                }
            }
            CryptMethod::Aes128 => "AES-128",
            CryptMethod::Aes256 => "AES-256",
        }
    }

    pub fn is_authenticated(&self) -> bool {
        !self.is_encrypted || self.file_key.is_some()
    }

    pub fn access_level(&self) -> &'static str {
        if !self.is_encrypted || self.is_owner {
            if self.is_encrypted && self.file_key.is_none() {
                return "none";
            }
            return "owner";
        }
        if self.file_key.is_some() {
            "user"
        } else {
            "none"
        }
    }
}

pub fn rc4_crypt(key: &[u8], data: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return data.to_vec();
    }
    let mut s = [0u8; 256];
    for (i, slot) in s.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let mut out = Vec::with_capacity(data.len());
    let mut i: u8 = 0;
    j = 0;
    for &b in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[i as usize]);
        s.swap(i as usize, j as usize);
        let k = s[s[i as usize].wrapping_add(s[j as usize]) as usize];
        out.push(b ^ k);
    }
    out
}

fn pad_password(pw: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let n = pw.len().min(32);
    out[..n].copy_from_slice(&pw[..n]);
    if n < 32 {
        out[n..].copy_from_slice(&PDF_PADDING[..32 - n]);
    }
    out
}

fn compute_key_r2_r4(
    password: &[u8],
    o_bytes: &[u8],
    p_val: i32,
    id0: &[u8],
    revision: u32,
    key_len_bytes: usize,
    encrypt_metadata: bool,
) -> Vec<u8> {
    let padded = pad_password(password);
    let mut hasher = Md5::new();
    hasher.update(padded);
    hasher.update(o_bytes);
    hasher.update(p_val.to_le_bytes());
    hasher.update(id0);
    if revision >= 4 && !encrypt_metadata {
        hasher.update([0xFF, 0xFF, 0xFF, 0xFF]);
    }
    let mut digest = hasher.finalize().to_vec();
    let n = key_len_bytes.clamp(5, 16);
    if revision >= 3 {
        for _ in 0..50 {
            let mut h = Md5::new();
            h.update(&digest[..n]);
            digest = h.finalize().to_vec();
        }
    }
    digest[..n].to_vec()
}

#[allow(clippy::too_many_arguments)]
fn verify_user_r2_r4(
    password: &[u8],
    u_bytes: &[u8],
    o_bytes: &[u8],
    p_val: i32,
    id0: &[u8],
    revision: u32,
    key_len_bytes: usize,
    encrypt_metadata: bool,
) -> Option<Vec<u8>> {
    let key = compute_key_r2_r4(password, o_bytes, p_val, id0, revision, key_len_bytes, encrypt_metadata);
    if revision == 2 {
        let computed = rc4_crypt(&key, &PDF_PADDING);
        if u_bytes.len() >= 32 && computed[..32] == u_bytes[..32] {
            return Some(key);
        }
    } else {
        let mut hasher = Md5::new();
        hasher.update(PDF_PADDING);
        hasher.update(id0);
        let mut val = hasher.finalize().to_vec();
        val = rc4_crypt(&key, &val);
        for i in 1u8..=19 {
            let iter_key: Vec<u8> = key.iter().map(|&b| b ^ i).collect();
            val = rc4_crypt(&iter_key, &val);
        }
        if u_bytes.len() >= 16 && val[..16] == u_bytes[..16] {
            return Some(key);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn verify_owner_r2_r4(
    owner_pw: &[u8],
    u_bytes: &[u8],
    o_bytes: &[u8],
    p_val: i32,
    id0: &[u8],
    revision: u32,
    key_len_bytes: usize,
    encrypt_metadata: bool,
) -> Option<Vec<u8>> {
    if o_bytes.len() < 32 {
        return None;
    }
    let padded = pad_password(owner_pw);
    let mut digest = Md5::digest(padded).to_vec();
    let n = key_len_bytes.clamp(5, 16);
    if revision >= 3 {
        for _ in 0..50 {
            digest = Md5::digest(&digest[..n]).to_vec();
        }
    }
    let owner_key = &digest[..n];
    let user_pw = if revision == 2 {
        rc4_crypt(owner_key, &o_bytes[..32])
    } else {
        let mut val = o_bytes[..32].to_vec();
        for i in (0u8..=19).rev() {
            let iter_key: Vec<u8> = owner_key.iter().map(|&b| b ^ i).collect();
            val = rc4_crypt(&iter_key, &val);
        }
        val
    };
    verify_user_r2_r4(&user_pw, u_bytes, o_bytes, p_val, id0, revision, key_len_bytes, encrypt_metadata)
}

fn r6_kdf(password: &[u8], salt: &[u8], u_data: &[u8]) -> [u8; 32] {
    let pw_trunc = &password[..password.len().min(127)];
    let mut k = {
        let mut h = Sha256::new();
        h.update(pw_trunc);
        h.update(salt);
        h.update(u_data);
        h.finalize().to_vec()
    };
    let mut round = 0usize;
    loop {
        let mut k1_block = Vec::with_capacity(pw_trunc.len() + k.len() + u_data.len());
        k1_block.extend_from_slice(pw_trunc);
        k1_block.extend_from_slice(&k);
        k1_block.extend_from_slice(u_data);

        let mut k1 = Vec::with_capacity(k1_block.len() * 64);
        for _ in 0..64 {
            k1.extend_from_slice(&k1_block);
        }

        let aes_key: [u8; 16] = k[..16].try_into().unwrap_or([0u8; 16]);
        let mut iv = [0u8; 16];
        iv.copy_from_slice(&k[16..32]);
        let cipher = Aes128::new_from_slice(&aes_key);
        let mut encrypted = Vec::with_capacity(k1.len());
        if let Ok(c) = cipher {
            let mut prev = iv;
            for chunk in k1.as_chunks::<16>().0 {
                let mut block = [0u8; 16];
                for i in 0..16 {
                    block[i] = chunk[i] ^ prev[i];
                }
                let mut ga = aes::Block::from(block);
                aes::cipher::BlockCipherEncrypt::encrypt_block(&c, &mut ga);
                let enc_bytes: [u8; 16] = ga.into();
                prev = enc_bytes;
                encrypted.extend_from_slice(&enc_bytes);
            }
        }
        let sum: u32 = encrypted[..16.min(encrypted.len())]
            .iter()
            .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)));
        k = match sum % 3 {
            0 => Sha256::digest(&encrypted).to_vec(),
            1 => Sha384::digest(&encrypted).to_vec(),
            _ => Sha512::digest(&encrypted).to_vec(),
        };
        round += 1;
        let last_byte = encrypted.last().copied().unwrap_or(0) as usize;
        if round >= 64 && last_byte <= round.saturating_sub(32) {
            break;
        }
        if round >= 4096 {
            break;
        }
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&k[..32]);
    out
}

fn aes256_ecb_or_cbc_zero_iv_decrypt(key: &[u8; 32], ciphertext: &[u8]) -> Option<Vec<u8>> {
    if ciphertext.len() < 32 || !ciphertext.len().is_multiple_of(16) {
        return None;
    }
    let iv = [0u8; 16];
    let mut buf = ciphertext.to_vec();
    let dec = Aes256CbcDec::new_from_slices(key, &iv).ok()?;
    let pt = dec.decrypt_padded::<NoPadding>(&mut buf).ok()?;
    Some(pt.to_vec())
}

fn verify_r5_r6(
    password: &[u8],
    u_bytes: &[u8],
    ue_bytes: &[u8],
    o_bytes: &[u8],
    oe_bytes: &[u8],
    revision: u32,
) -> Option<(Vec<u8>, bool)> {
    let pw = &password[..password.len().min(127)];
    if u_bytes.len() >= 48 && ue_bytes.len() >= 32 {
        let val_salt = &u_bytes[32..40];
        let key_salt = &u_bytes[40..48];
        let u_hash = if revision == 5 {
            let mut h = Sha256::new();
            h.update(pw);
            h.update(val_salt);
            h.finalize().into()
        } else {
            r6_kdf(pw, val_salt, &[])
        };
        if u_hash == u_bytes[..32] {
            let wrap_key = if revision == 5 {
                let mut h = Sha256::new();
                h.update(pw);
                h.update(key_salt);
                h.finalize().into()
            } else {
                r6_kdf(pw, key_salt, &[])
            };
            if let Some(fk) = aes256_ecb_or_cbc_zero_iv_decrypt(&wrap_key, &ue_bytes[..32]) {
                return Some((fk, false));
            }
        }
    }
    if o_bytes.len() >= 48 && oe_bytes.len() >= 32 && u_bytes.len() >= 48 {
        let val_salt = &o_bytes[32..40];
        let key_salt = &o_bytes[40..48];
        let o_hash = if revision == 5 {
            let mut h = Sha256::new();
            h.update(pw);
            h.update(val_salt);
            h.update(&u_bytes[..48]);
            h.finalize().into()
        } else {
            r6_kdf(pw, val_salt, &u_bytes[..48])
        };
        if o_hash == o_bytes[..32] {
            let wrap_key = if revision == 5 {
                let mut h = Sha256::new();
                h.update(pw);
                h.update(key_salt);
                h.update(&u_bytes[..48]);
                h.finalize().into()
            } else {
                r6_kdf(pw, key_salt, &u_bytes[..48])
            };
            if let Some(fk) = aes256_ecb_or_cbc_zero_iv_decrypt(&wrap_key, &oe_bytes[..32]) {
                return Some((fk, true));
            }
        }
    }
    None
}

pub fn authenticate_security_deferred(encrypt_dict: &PdfDict) -> SecurityContext {
    let v = encrypt_dict.get("V").and_then(PdfObject::as_i64).unwrap_or(0);
    let r = encrypt_dict.get("R").and_then(PdfObject::as_i64).unwrap_or(0) as u32;
    let p_val = encrypt_dict.get("P").and_then(PdfObject::as_i64).unwrap_or(-1) as i32;
    let encrypt_metadata = encrypt_dict
        .get("EncryptMetadata")
        .and_then(PdfObject::as_bool)
        .unwrap_or(true);
    let method = match v {
        1 | 2 => CryptMethod::Rc4,
        4 => {
            let cfm = encrypt_dict
                .get("CF")
                .and_then(PdfObject::as_dict)
                .and_then(|cf| cf.get("StdCF"))
                .and_then(PdfObject::as_dict)
                .and_then(|stdcf| stdcf.get("CFM"))
                .and_then(PdfObject::as_name);
            match cfm {
                Some("AESV2") => CryptMethod::Aes128,
                _ => CryptMethod::Rc4,
            }
        }
        5 => CryptMethod::Aes256,
        _ => CryptMethod::None,
    };
    SecurityContext {
        is_encrypted: true,
        requires_password: true,
        is_owner: false,
        permissions: parse_permissions(p_val),
        file_key: None,
        method,
        revision: r,
        encrypt_metadata,
    }
}

pub fn authenticate_security(
    encrypt_dict: &PdfDict,
    id0: &[u8],
    password: Option<&str>,
    pdf_version: &str,
) -> Result<SecurityContext, PdfWasmError> {
    let v = encrypt_dict.get("V").and_then(PdfObject::as_i64).unwrap_or(0);
    let r = encrypt_dict.get("R").and_then(PdfObject::as_i64).unwrap_or(0) as u32;
    let p_val = encrypt_dict.get("P").and_then(PdfObject::as_i64).unwrap_or(-1) as i32;
    let length_bits = encrypt_dict
        .get("Length")
        .and_then(PdfObject::as_i64)
        .unwrap_or(if v <= 1 { 40 } else { 128 });
    let encrypt_metadata = encrypt_dict
        .get("EncryptMetadata")
        .and_then(PdfObject::as_bool)
        .unwrap_or(true);

    let o_bytes = encrypt_dict.get("O").and_then(PdfObject::as_bytes).unwrap_or(&[]);
    let u_bytes = encrypt_dict.get("U").and_then(PdfObject::as_bytes).unwrap_or(&[]);
    let oe_bytes = encrypt_dict.get("OE").and_then(PdfObject::as_bytes).unwrap_or(&[]);
    let ue_bytes = encrypt_dict.get("UE").and_then(PdfObject::as_bytes).unwrap_or(&[]);

    let method = match v {
        1 | 2 => CryptMethod::Rc4,
        4 => {
            let cfm = encrypt_dict
                .get("CF")
                .and_then(PdfObject::as_dict)
                .and_then(|cf| cf.get("StdCF"))
                .and_then(PdfObject::as_dict)
                .and_then(|stdcf| stdcf.get("CFM"))
                .and_then(PdfObject::as_name);
            match cfm {
                Some("AESV2") => CryptMethod::Aes128,
                _ => CryptMethod::Rc4,
            }
        }
        5 => CryptMethod::Aes256,
        _ => {
            return Err(PdfWasmError::new(
                "PDF2002_INVALID_PASSWORD",
                PdfDomain::Parse,
                false,
                format!("Unsupported PDF security handler version V={v}"),
                json!({ "v": v, "r": r }),
            ));
        }
    };

    let key_len_bytes = (length_bits / 8).clamp(5, 32) as usize;
    let try_auth = |pw_bytes: &[u8]| -> Option<(Vec<u8>, bool)> {
        if v == 5 {
            verify_r5_r6(pw_bytes, u_bytes, ue_bytes, o_bytes, oe_bytes, r)
        } else {
            if let Some(fk) = verify_user_r2_r4(
                pw_bytes,
                u_bytes,
                o_bytes,
                p_val,
                id0,
                r,
                key_len_bytes,
                encrypt_metadata,
            ) {
                return Some((fk, false));
            }
            if let Some(fk) = verify_owner_r2_r4(
                pw_bytes,
                u_bytes,
                o_bytes,
                p_val,
                id0,
                r,
                key_len_bytes,
                encrypt_metadata,
            ) {
                return Some((fk, true));
            }
            None
        }
    };

    if let Some((fk, is_owner)) = try_auth(b"") {
        return Ok(SecurityContext {
            is_encrypted: true,
            requires_password: false,
            is_owner,
            permissions: if is_owner {
                PdfPermissions::default()
            } else {
                parse_permissions(p_val)
            },
            file_key: Some(fk),
            method,
            revision: r,
            encrypt_metadata,
        });
    }

    let Some(pw) = password else {
        return Err(PdfWasmError::password_required(pdf_version));
    };

    let Some((fk, is_owner)) = try_auth(pw.as_bytes()) else {
        let alg = match method {
            CryptMethod::Rc4 => "RC4",
            CryptMethod::Aes128 => "AES-128",
            CryptMethod::Aes256 => "AES-256",
            CryptMethod::None => "none",
        };
        return Err(PdfWasmError::invalid_password(alg));
    };

    Ok(SecurityContext {
        is_encrypted: true,
        requires_password: true,
        is_owner,
        permissions: if is_owner {
            PdfPermissions::default()
        } else {
            parse_permissions(p_val)
        },
        file_key: Some(fk),
        method,
        revision: r,
        encrypt_metadata,
    })
}

fn per_object_key(file_key: &[u8], obj_num: u32, gen_num: u16, is_aes: bool) -> Vec<u8> {
    let mut hasher = Md5::new();
    hasher.update(file_key);
    hasher.update(&obj_num.to_le_bytes()[..3]);
    hasher.update(&gen_num.to_le_bytes()[..2]);
    if is_aes {
        hasher.update(b"sAlT");
    }
    let digest = hasher.finalize();
    let len = (file_key.len() + 5).min(16);
    digest[..len].to_vec()
}

pub fn decrypt_bytes(
    sec: &SecurityContext,
    obj_num: u32,
    gen_num: u16,
    data: &[u8],
) -> Vec<u8> {
    let Some(ref fk) = sec.file_key else {
        return data.to_vec();
    };
    match sec.method {
        CryptMethod::None => data.to_vec(),
        CryptMethod::Rc4 => {
            let key = per_object_key(fk, obj_num, gen_num, false);
            rc4_crypt(&key, data)
        }
        CryptMethod::Aes128 => {
            if data.len() < 16 {
                return data.to_vec();
            }
            let key = per_object_key(fk, obj_num, gen_num, true);
            let iv = &data[..16];
            let mut ct = data[16..].to_vec();
            if ct.is_empty() || !ct.len().is_multiple_of(16) {
                return ct;
            }
            if let Ok(dec) = Aes128CbcDec::new_from_slices(&key[..16], iv) {
                if let Ok(pt) = dec.decrypt_padded::<cbc::cipher::block_padding::Pkcs7>(&mut ct) {
                    return pt.to_vec();
                }
            }
            data[16..].to_vec()
        }
        CryptMethod::Aes256 => {
            if data.len() < 16 || fk.len() < 32 {
                return data.to_vec();
            }
            let iv = &data[..16];
            let mut ct = data[16..].to_vec();
            if ct.is_empty() || !ct.len().is_multiple_of(16) {
                return ct;
            }
            if let Ok(dec) = Aes256CbcDec::new_from_slices(&fk[..32], iv) {
                if let Ok(pt) = dec.decrypt_padded::<cbc::cipher::block_padding::Pkcs7>(&mut ct) {
                    return pt.to_vec();
                }
            }
            data[16..].to_vec()
        }
    }
}

pub fn require_permission(
    sec: &SecurityContext,
    allowed: impl FnOnce(&PdfPermissions) -> bool,
    action: &str,
) -> Result<(), PdfWasmError> {
    if !sec.is_encrypted || sec.is_owner || allowed(&sec.permissions) {
        return Ok(());
    }
    Err(PdfWasmError::new(
        "PDF2003_PERMISSION_DENIED",
        PdfDomain::Parse,
        false,
        format!("PDF owner permissions forbid action: {action}"),
        json!({ "action": action }),
    ))
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetEncryptionOpts {
    pub algorithm: String,
    pub user_password: Option<String>,
    pub owner_password: String,
    pub permissions: Option<SetPermissionsInput>,
    pub random_seed_hex: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPermissionsInput {
    pub can_print: Option<bool>,
    pub can_print_high_quality: Option<bool>,
    pub can_modify: Option<bool>,
    pub can_copy: Option<bool>,
    pub can_annotate: Option<bool>,
    pub can_fill_forms: Option<bool>,
    pub can_assemble: Option<bool>,
    pub can_extract_for_accessibility: Option<bool>,
}

fn encode_permissions_p(perms: Option<&SetPermissionsInput>) -> i32 {
    let mut bits: u32 = 0xFFFF_F0C0;
    let p = perms.cloned().unwrap_or_default();
    if p.can_print.unwrap_or(true) {
        bits |= 1 << 2;
    }
    if p.can_modify.unwrap_or(true) {
        bits |= 1 << 3;
    }
    if p.can_copy.unwrap_or(true) {
        bits |= 1 << 4;
    }
    if p.can_annotate.unwrap_or(true) {
        bits |= 1 << 5;
    }
    if p.can_fill_forms.unwrap_or(true) {
        bits |= 1 << 8;
    }
    if p.can_extract_for_accessibility.unwrap_or(true) {
        bits |= 1 << 9;
    }
    if p.can_assemble.unwrap_or(true) {
        bits |= 1 << 10;
    }
    if p.can_print_high_quality.unwrap_or(true) {
        bits |= 1 << 11;
    }
    bits as i32
}

struct Sha256CtrDrbg {
    seed: [u8; 32],
    counter: u64,
}

impl Sha256CtrDrbg {
    fn new(seed_hex: Option<&str>) -> Result<Self, PdfWasmError> {
        let entropy_err = |msg: &str| {
            PdfWasmError::new(
                "PDF1005_ENTROPY_UNAVAILABLE",
                PdfDomain::Manipulate,
                false,
                msg,
                serde_json::json!({}),
            )
        };
        let Some(hex) = seed_hex else {
            return Err(entropy_err(
                "CryptoError::EntropyUnavailable: missing 32-byte CSPRNG random_seed_hex",
            ));
        };
        let clean = hex.trim();
        if !clean.is_ascii() || clean.len() < 64 || clean.len() % 2 != 0 {
            return Err(entropy_err(
                "CryptoError::EntropyUnavailable: random_seed_hex must be at least 64 valid hex characters",
            ));
        }
        let mut decoded = Vec::with_capacity(clean.len() / 2);
        let b = clean.as_bytes();
        let mut i = 0;
        while i + 1 < b.len() {
            let s = core::str::from_utf8(&b[i..i + 2]).map_err(|_| {
                entropy_err("CryptoError::EntropyUnavailable: invalid UTF-8 in random_seed_hex")
            })?;
            let v = u8::from_str_radix(s, 16).map_err(|_| {
                entropy_err("CryptoError::EntropyUnavailable: invalid hex in random_seed_hex")
            })?;
            decoded.push(v);
            i += 2;
        }
        if decoded.len() < 32 {
            return Err(entropy_err(
                "CryptoError::EntropyUnavailable: random_seed_hex must decode to at least 32 bytes",
            ));
        }
        let mut h = Sha256::new();
        h.update(&decoded);
        Ok(Self {
            seed: h.finalize().into(),
            counter: 0,
        })
    }

    fn fill_bytes(&mut self, out: &mut [u8]) {
        let mut written = 0usize;
        while written < out.len() {
            let mut h = Sha256::new();
            h.update(self.seed);
            h.update(self.counter.to_le_bytes());
            self.counter = self.counter.wrapping_add(1);
            let block = h.finalize();
            let take = (out.len() - written).min(block.len());
            out[written..written + take].copy_from_slice(&block[..take]);
            written += take;
        }
    }
}

fn encrypt_obj_bytes(
    method: CryptMethod,
    file_key: &[u8],
    obj_num: u32,
    gen_num: u16,
    data: &[u8],
    rng: &mut Sha256CtrDrbg,
) -> Result<Vec<u8>, PdfWasmError> {
    match method {
        CryptMethod::None => Ok(data.to_vec()),
        CryptMethod::Rc4 => {
            let key = per_object_key(file_key, obj_num, gen_num, false);
            Ok(rc4_crypt(&key, data))
        }
        CryptMethod::Aes128 => {
            let key = per_object_key(file_key, obj_num, gen_num, true);
            let mut iv = [0u8; 16];
            rng.fill_bytes(&mut iv);
            let mut out = Vec::with_capacity(16 + data.len() + 16);
            out.extend_from_slice(&iv);
            let mut buf = vec![0u8; data.len() + 16];
            buf[..data.len()].copy_from_slice(data);
            let enc = cbc::Encryptor::<Aes128>::new_from_slices(&key, &iv).map_err(|_| {
                PdfWasmError::new(
                    "PDF1004_WASM_TRAP",
                    PdfDomain::Manipulate,
                    false,
                    "AES-128 cipher init failed.",
                    json!({}),
                )
            })?;
            let ct = enc.encrypt_padded::<Pkcs7>(&mut buf, data.len()).map_err(|_| {
                PdfWasmError::new(
                    "PDF1004_WASM_TRAP",
                    PdfDomain::Manipulate,
                    false,
                    "AES-128 PKCS#7 encryption failed.",
                    json!({}),
                )
            })?;
            out.extend_from_slice(ct);
            Ok(out)
        }
        CryptMethod::Aes256 => {
            if file_key.len() < 32 {
                return Err(PdfWasmError::new(
                    "PDF1004_WASM_TRAP",
                    PdfDomain::Manipulate,
                    false,
                    "AES-256 file key length invalid.",
                    json!({}),
                ));
            }
            let mut iv = [0u8; 16];
            rng.fill_bytes(&mut iv);
            let mut out = Vec::with_capacity(16 + data.len() + 16);
            out.extend_from_slice(&iv);
            let mut buf = vec![0u8; data.len() + 16];
            buf[..data.len()].copy_from_slice(data);
            let enc = cbc::Encryptor::<Aes256>::new_from_slices(&file_key[..32], &iv).map_err(|_| {
                PdfWasmError::new(
                    "PDF1004_WASM_TRAP",
                    PdfDomain::Manipulate,
                    false,
                    "AES-256 cipher init failed.",
                    json!({}),
                )
            })?;
            let ct = enc.encrypt_padded::<Pkcs7>(&mut buf, data.len()).map_err(|_| {
                PdfWasmError::new(
                    "PDF1004_WASM_TRAP",
                    PdfDomain::Manipulate,
                    false,
                    "AES-256 PKCS#7 encryption failed.",
                    json!({}),
                )
            })?;
            out.extend_from_slice(ct);
            Ok(out)
        }
    }
}

fn encrypt_object_recursive(
    obj: &mut PdfObject,
    method: CryptMethod,
    file_key: &[u8],
    id: (u32, u16),
    rng: &mut Sha256CtrDrbg,
    depth: usize,
) -> Result<(), PdfWasmError> {
    if depth > 128 {
        return Err(PdfWasmError::circular_reference(id.0, id.1));
    }
    match obj {
        PdfObject::Str(bytes) => {
            *bytes = encrypt_obj_bytes(method, file_key, id.0, id.1, bytes, rng)?;
        }
        PdfObject::Array(arr) => {
            for item in arr {
                encrypt_object_recursive(item, method, file_key, id, rng, depth + 1)?;
            }
        }
        PdfObject::Dict(dict) => {
            for v in dict.values_mut() {
                encrypt_object_recursive(v, method, file_key, id, rng, depth + 1)?;
            }
        }
        PdfObject::Stream { dict, data } => {
            for v in dict.values_mut() {
                encrypt_object_recursive(v, method, file_key, id, rng, depth + 1)?;
            }
            *data = encrypt_obj_bytes(method, file_key, id.0, id.1, data, rng)?;
        }
        _ => {}
    }
    Ok(())
}

pub fn remove_pdf_encryption(ctx: &crate::store::PdfDocContext) -> Result<Vec<u8>, PdfWasmError> {
    if ctx.security.is_encrypted && !ctx.security.is_owner {
        return Err(PdfWasmError::new(
            "PDF2003_PERMISSION_DENIED",
            PdfDomain::Parse,
            false,
            "Removing PDF encryption requires owner password authentication.",
            json!({ "action": "removeEncryption" }),
        ));
    }
    let mut objects = ctx.document.objects.clone();
    let mut trailer = ctx.document.trailer.clone();
    if let Some(enc_id) = trailer.remove("Encrypt").and_then(|o| o.as_ref()) {
        objects.remove(&enc_id);
    }
    Ok(crate::manipulate::serialize_pdf_preserving_encrypt(
        &objects, &trailer,
    ))
}

pub fn set_pdf_encryption(
    ctx: &crate::store::PdfDocContext,
    opts: &SetEncryptionOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    if ctx.security.is_encrypted && !ctx.security.is_owner {
        return Err(PdfWasmError::new(
            "PDF2003_PERMISSION_DENIED",
            PdfDomain::Parse,
            false,
            "Changing PDF encryption requires owner password authentication.",
            json!({ "action": "setEncryption" }),
        ));
    }

    let (method, v, r, key_len_bytes): (CryptMethod, i64, u32, usize) =
        match opts.algorithm.as_str() {
            "RC4-40" => (CryptMethod::Rc4, 1, 2, 5),
            "RC4-128" => (CryptMethod::Rc4, 2, 3, 16),
            "AES-128" => (CryptMethod::Aes128, 4, 4, 16),
            "AES-256" => (CryptMethod::Aes256, 5, 6, 32),
            other => {
                return Err(PdfWasmError::new(
                    "PDF1006_INVALID_TOOL_ARGS",
                    PdfDomain::Manipulate,
                    true,
                    format!("Unsupported encryption algorithm '{other}'."),
                    json!({ "algorithm": other }),
                ));
            }
        };

    let p_val = encode_permissions_p(opts.permissions.as_ref());
    let user_pw = opts.user_password.as_deref().unwrap_or("");
    let owner_pw = opts.owner_password.as_str();

    let mut objects = ctx.document.objects.clone();
    let mut trailer = ctx.document.trailer.clone();
    if let Some(old_enc) = trailer.remove("Encrypt").and_then(|o| o.as_ref()) {
        objects.remove(&old_enc);
    }

    let mut rng = Sha256CtrDrbg::new(opts.random_seed_hex.as_deref())?;
    let mut id0 = vec![0u8; 16];
    rng.fill_bytes(&mut id0);
    trailer.insert(
        "ID".to_string(),
        PdfObject::Array(vec![PdfObject::Str(id0.clone()), PdfObject::Str(id0.clone())]),
    );

    let mut enc_dict = std::collections::BTreeMap::new();
    enc_dict.insert("Filter".to_string(), PdfObject::Name("Standard".to_string()));
    enc_dict.insert("V".to_string(), PdfObject::Int(v));
    enc_dict.insert("R".to_string(), PdfObject::Int(i64::from(r)));
    enc_dict.insert("P".to_string(), PdfObject::Int(i64::from(p_val)));
    enc_dict.insert(
        "Length".to_string(),
        PdfObject::Int((key_len_bytes * 8) as i64),
    );

    let file_key: Vec<u8>;
    if v == 5 {
        let mut fk = [0u8; 32];
        rng.fill_bytes(&mut fk);
        file_key = fk.to_vec();

        let mut u_val_salt = [0u8; 8];
        let mut u_key_salt = [0u8; 8];
        rng.fill_bytes(&mut u_val_salt);
        rng.fill_bytes(&mut u_key_salt);
        let u_hash = r6_kdf(user_pw.as_bytes(), &u_val_salt, &[]);
        let mut u_entry = Vec::with_capacity(48);
        u_entry.extend_from_slice(&u_hash);
        u_entry.extend_from_slice(&u_val_salt);
        u_entry.extend_from_slice(&u_key_salt);

        let ue_key = r6_kdf(user_pw.as_bytes(), &u_key_salt, &[]);
        let zero_iv = [0u8; 16];
        let mut ue_buf = fk.to_vec();
        let enc_ue = cbc::Encryptor::<Aes256>::new_from_slices(&ue_key, &zero_iv).map_err(|_| {
            PdfWasmError::new(
                "PDF1004_WASM_TRAP",
                PdfDomain::Manipulate,
                false,
                "AES-256 UE init failed.",
                json!({}),
            )
        })?;
        enc_ue.encrypt_padded::<NoPadding>(&mut ue_buf, 32).map_err(|_| {
            PdfWasmError::new(
                "PDF1004_WASM_TRAP",
                PdfDomain::Manipulate,
                false,
                "AES-256 UE encrypt failed.",
                json!({}),
            )
        })?;

        let mut o_val_salt = [0u8; 8];
        let mut o_key_salt = [0u8; 8];
        rng.fill_bytes(&mut o_val_salt);
        rng.fill_bytes(&mut o_key_salt);
        let o_hash = r6_kdf(owner_pw.as_bytes(), &o_val_salt, &u_entry);
        let mut o_entry = Vec::with_capacity(48);
        o_entry.extend_from_slice(&o_hash);
        o_entry.extend_from_slice(&o_val_salt);
        o_entry.extend_from_slice(&o_key_salt);

        let oe_key = r6_kdf(owner_pw.as_bytes(), &o_key_salt, &u_entry);
        let mut oe_buf = fk.to_vec();
        let enc_oe = cbc::Encryptor::<Aes256>::new_from_slices(&oe_key, &zero_iv).map_err(|_| {
            PdfWasmError::new(
                "PDF1004_WASM_TRAP",
                PdfDomain::Manipulate,
                false,
                "AES-256 OE init failed.",
                json!({}),
            )
        })?;
        enc_oe.encrypt_padded::<NoPadding>(&mut oe_buf, 32).map_err(|_| {
            PdfWasmError::new(
                "PDF1004_WASM_TRAP",
                PdfDomain::Manipulate,
                false,
                "AES-256 OE encrypt failed.",
                json!({}),
            )
        })?;

        let mut perms_plain = [0u8; 16];
        perms_plain[..4].copy_from_slice(&p_val.to_le_bytes());
        perms_plain[4..8].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        perms_plain[8] = b'T';
        perms_plain[9..12].copy_from_slice(b"adb");
        let cipher = Aes256::new_from_slice(&fk).map_err(|_| {
            PdfWasmError::new(
                "PDF1004_WASM_TRAP",
                PdfDomain::Manipulate,
                false,
                "AES-256 key init failed",
                json!({}),
            )
        })?;
        let mut ga = aes::Block::from(perms_plain);
        aes::cipher::BlockCipherEncrypt::encrypt_block(&cipher, &mut ga);
        let perms_enc: [u8; 16] = ga.into();

        enc_dict.insert("U".to_string(), PdfObject::Str(u_entry));
        enc_dict.insert("UE".to_string(), PdfObject::Str(ue_buf));
        enc_dict.insert("O".to_string(), PdfObject::Str(o_entry));
        enc_dict.insert("OE".to_string(), PdfObject::Str(oe_buf));
        enc_dict.insert("Perms".to_string(), PdfObject::Str(perms_enc.to_vec()));

        let mut stdcf = std::collections::BTreeMap::new();
        stdcf.insert("AuthEvent".to_string(), PdfObject::Name("DocOpen".to_string()));
        stdcf.insert("CFM".to_string(), PdfObject::Name("AESV3".to_string()));
        stdcf.insert("Length".to_string(), PdfObject::Int(32));
        let mut cf = std::collections::BTreeMap::new();
        cf.insert("StdCF".to_string(), PdfObject::Dict(stdcf));
        enc_dict.insert("CF".to_string(), PdfObject::Dict(cf));
        enc_dict.insert("StmF".to_string(), PdfObject::Name("StdCF".to_string()));
        enc_dict.insert("StrF".to_string(), PdfObject::Name("StdCF".to_string()));
    } else {
        // R=2,3,4
        let opw = if owner_pw.is_empty() {
            user_pw.as_bytes()
        } else {
            owner_pw.as_bytes()
        };
        let mut o_digest = Md5::digest(pad_password(opw)).to_vec();
        if r >= 3 {
            for _ in 0..50 {
                o_digest = Md5::digest(&o_digest[..key_len_bytes]).to_vec();
            }
        }
        let owner_key = &o_digest[..key_len_bytes];
        let mut o_entry = pad_password(user_pw.as_bytes()).to_vec();
        if r == 2 {
            o_entry = rc4_crypt(owner_key, &o_entry);
        } else {
            o_entry = rc4_crypt(owner_key, &o_entry);
            for i in 1u8..=19 {
                let iter_key: Vec<u8> = owner_key.iter().map(|&b| b ^ i).collect();
                o_entry = rc4_crypt(&iter_key, &o_entry);
            }
        }

        let fk = compute_key_r2_r4(
            user_pw.as_bytes(),
            &o_entry,
            p_val,
            &id0,
            r,
            key_len_bytes,
            true,
        );
        file_key = fk.clone();

        let u_entry = if r == 2 {
            rc4_crypt(&fk, &PDF_PADDING)
        } else {
            let mut h = Md5::new();
            h.update(PDF_PADDING);
            h.update(&id0);
            let mut u = rc4_crypt(&fk, &h.finalize());
            for i in 1u8..=19 {
                let iter_key: Vec<u8> = fk.iter().map(|&b| b ^ i).collect();
                u = rc4_crypt(&iter_key, &u);
            }
            u.resize(32, 0);
            u
        };

        enc_dict.insert("O".to_string(), PdfObject::Str(o_entry));
        enc_dict.insert("U".to_string(), PdfObject::Str(u_entry));

        if v == 4 {
            let mut stdcf = std::collections::BTreeMap::new();
            stdcf.insert("AuthEvent".to_string(), PdfObject::Name("DocOpen".to_string()));
            stdcf.insert("CFM".to_string(), PdfObject::Name("AESV2".to_string()));
            stdcf.insert("Length".to_string(), PdfObject::Int(16));
            let mut cf = std::collections::BTreeMap::new();
            cf.insert("StdCF".to_string(), PdfObject::Dict(stdcf));
            enc_dict.insert("CF".to_string(), PdfObject::Dict(cf));
            enc_dict.insert("StmF".to_string(), PdfObject::Name("StdCF".to_string()));
            enc_dict.insert("StrF".to_string(), PdfObject::Name("StdCF".to_string()));
        }
    }

    let obj_ids: Vec<(u32, u16)> = objects.keys().copied().collect();
    for id in obj_ids {
        if let Some(obj) = objects.get_mut(&id) {
            encrypt_object_recursive(obj, method, &file_key, id, &mut rng, 0)?;
        }
    }

    let next_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1) + 1;
    let enc_id = (next_id, 0);
    objects.insert(enc_id, PdfObject::Dict(enc_dict));
    trailer.insert("Encrypt".to_string(), PdfObject::Ref(enc_id.0, 0));

    Ok(crate::manipulate::serialize_pdf_preserving_encrypt(
        &objects, &trailer,
    ))
}
