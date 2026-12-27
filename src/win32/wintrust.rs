//! WINTRUST.DLL: WinVerifyTrust, which DirectX 9.0c's DSETUP32.DLL
//! calls before it opens each of its cabinets, and which gives up the
//! install ("A cabinet file necessary for installation cannot be
//! trusted") when the DLL isn't there or the answer is a failure (#2830).
//! Windows 98 SE ships it (5.131.1877.3).
//!
//! The one action is WINTRUST_ACTION_GENERIC_VERIFY_V2 on a file named
//! by its path (WTD_CHOICE_FILE), Authenticode's check of a signed
//! program or cabinet. What it answers, as fixtures/probe-wintrust shows
//! on Windows 98 SE:
//!
//! - a program or cabinet whose Authenticode signature is there and
//!   whose digest matches the file: 0, trusted;
//! - the same with a byte changed: TRUST_E_BAD_DIGEST;
//! - a program or cabinet without a signature: TRUST_E_NOSIGNATURE;
//! - a file that is neither: TRUST_E_SUBJECT_FORM_UNKNOWN;
//! - a file that can't be read: CRYPT_E_FILE_ERROR, with the last error
//!   ERROR_FILE_NOT_FOUND for one that isn't there, ERROR_PATH_NOT_FOUND
//!   in a folder that isn't there and ERROR_ACCESS_DENIED for a folder;
//! - a file choice without a file: ERROR_INVALID_PARAMETER as the result,
//!   in one run whose log the probe doesn't keep; in the kept run the
//!   call didn't return;
//! - an action that isn't one of Windows': TRUST_E_PROVIDER_UNKNOWN.
//!
//! A check of a file sets the last error to 0 or to why it couldn't be
//! read; the other answers leave it as it was. The built-in one answers
//! every other action, such as Windows 98 SE's
//! WIN_SPUB_ACTION_PUBLISHED_SOFTWARE, as an unknown one: those weren't
//! probed (#4588). With no WINTRUST_DATA or no action, Windows 98 SE's
//! didn't return to the probe in runs whose logs it doesn't keep; the
//! built-in one answers TRUST_E_SUBJECT_FORM_UNKNOWN and
//! TRUST_E_PROVIDER_UNKNOWN.
//!
//! The digest is SHA-1 or MD5, whichever the signature names, over the
//! parts of the file that Authenticode signs: the whole file but for the
//! signature and, in a program, its checksum and its certificate table's
//! entry in the data directories, and in a cabinet, the header's bytes 4 to
//! 7, its cbCFHeader (36 and 37) and its reserve area, which holds where
//! the signature is. The probe changed bytes to check this: a program's
//! checksum and a cabinet's bytes 4 and 38h leave it trusted, while its PE
//! header, iCabinet (22h) and bytes appended after the signature give a bad
//! digest. A changed cbCFHeader (24h) moves where the rest of the cabinet
//! starts, so it fails whether or not the digest covers it; that it doesn't
//! rests on the redistributable's signed cabinets, whose digests match only
//! with it left out. The content decides whether a file is a program or a
//! cabinet, not its name, and a DOS program without a PE header is neither.
//! Only single cabinets with a header reserve of 20 bytes were checked
//! (#4588). The signature's certificates aren't checked: the built-in
//! Windows trusts any signature whose digest matches, where Windows 98 SE
//! also checks the certificates, as the SDK's WinVerifyTrust page says
//! Authenticode does (#4585).

use super::kernel32;
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;
use md5::Md5;
use sha1::Sha1;

pub static DLL: Dll = Dll {
    name: "WINTRUST.DLL",
    base: 0xBF30_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

/// The functions, with Windows 98 SE's ordinals. Append only (see
/// `stubs`).
static APIS: &[Api] = &[Api {
    name: "WinVerifyTrust",
    ordinal: 43,
    args: 3,
    conv: Conv::Stdcall,
    handler: win_verify_trust,
}];

const TRUST_E_PROVIDER_UNKNOWN: u32 = 0x800B_0001;
const TRUST_E_SUBJECT_FORM_UNKNOWN: u32 = 0x800B_0003;
const TRUST_E_NOSIGNATURE: u32 = 0x800B_0100;
const TRUST_E_BAD_DIGEST: u32 = 0x8009_6010;
const CRYPT_E_FILE_ERROR: u32 = 0x8009_2003;
const ERROR_INVALID_PARAMETER: u32 = 0x57;

/// WINTRUST_ACTION_GENERIC_VERIFY_V2,
/// {00AAC56B-CD44-11D0-8CC2-00C04FC295EE}, as its 16 bytes.
const GENERIC_VERIFY_V2: [u8; 16] = [
    0x6B, 0xC5, 0xAA, 0x00, 0x44, 0xCD, 0xD0, 0x11, 0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE,
];

/// WINTRUST_DATA's dwUnionChoice for a file.
const WTD_CHOICE_FILE: u32 = 1;

/// WinVerifyTrust(window, action, data).
fn win_verify_trust(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (action, data) = (args[1], args[2]);
    let mut guid = [0u8; 16];
    if action != 0 {
        cpu.bus.guest_read_bytes(action, &mut guid);
    }
    if action == 0 || guid != GENERIC_VERIFY_V2 {
        return Some(TRUST_E_PROVIDER_UNKNOWN);
    }
    // WINTRUST_DATA's dwUnionChoice and pFile.
    let (choice, file) = match data {
        0 => (0, 0),
        _ => (
            cpu.bus.guest_read_32(data + 20),
            cpu.bus.guest_read_32(data + 24),
        ),
    };
    if choice != WTD_CHOICE_FILE {
        return Some(TRUST_E_SUBJECT_FORM_UNKNOWN);
    }
    // Windows 98 SE answers a file choice without a file with the error
    // code itself, and leaves the last error.
    if file == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let path_at = cpu.bus.guest_read_32(file + 4);
    let units = kernel32::read_wide_string(cpu, path_at).unwrap_or_default();
    let path = crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &units));
    let result = match kernel32::read_path(cpu, &path) {
        Ok((bytes, _, _)) => {
            super::set_last_error(cpu, 0);
            verify(&bytes)
        }
        Err(error) => {
            super::set_last_error(cpu, error);
            CRYPT_E_FILE_ERROR
        }
    };
    cpu.bus.log_string(&format!(
        "[W32] WINTRUST: WinVerifyTrust({path}) = {result:08X}"
    ));
    Some(result)
}

/// What WinVerifyTrust answers for a file of these bytes.
fn verify(file: &[u8]) -> u32 {
    let signed = if file.starts_with(b"MZ") {
        // A DOS or 16-bit program, without a PE header, isn't a form
        // that Windows 98 SE checks.
        let Some(signed) = program(file) else {
            return TRUST_E_SUBJECT_FORM_UNKNOWN;
        };
        signed
    } else if file.starts_with(b"MSCF") {
        cabinet(file)
    } else {
        return TRUST_E_SUBJECT_FORM_UNKNOWN;
    };
    let Some(signed) = signed else {
        return TRUST_E_NOSIGNATURE;
    };
    match signed_digest(signed.signature) {
        Some((Hash::Sha1, want)) if sha1(&signed.parts) == want => 0,
        Some((Hash::Md5, want)) if md5(&signed.parts) == want => 0,
        Some(_) => TRUST_E_BAD_DIGEST,
        None => TRUST_E_NOSIGNATURE,
    }
}

/// A signed file: the parts its digest is over, and its PKCS #7
/// signature.
struct Signed<'a> {
    parts: Vec<&'a [u8]>,
    signature: &'a [u8],
}

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// A program's signature: its certificate table, the data directories'
/// entry 4, holds a WIN_CERTIFICATE of PKCS #7 signed data (type 2).
/// None for a file without a PE header, Some(None) for a PE program
/// without a signature.
fn program(file: &[u8]) -> Option<Option<Signed<'_>>> {
    let pe = u32_at(file, 0x3C)?;
    if file.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    Some(pe_signature(file, pe))
}

fn pe_signature(file: &[u8], pe: usize) -> Option<Signed<'_>> {
    let optional = pe + 24;
    let (count, directories) = match u16_at(file, optional)? {
        0x10B => (optional + 92, optional + 96),
        0x20B => (optional + 108, optional + 112),
        _ => return None,
    };
    // NumberOfRvaAndSizes: entry 4 has to be among the directories. A
    // program whose count stops before it, or whose optional header
    // isn't PE32's or PE32+'s, wasn't probed (#4588).
    if u32_at(file, count)? < 5 {
        return None;
    }
    let entry = directories + 4 * 8;
    let (at, size) = (u32_at(file, entry)?, u32_at(file, entry + 4)?);
    if at == 0 || size < 8 || at.checked_add(size)? > file.len() || at < entry + 8 {
        return None;
    }
    if u16_at(file, at + 6)? != 2 {
        return None;
    }
    let checksum = optional + 64;
    Some(Signed {
        parts: vec![
            &file[..checksum],
            &file[checksum + 4..entry],
            &file[entry + 8..at],
            &file[at + size..],
        ],
        signature: &file[at + 8..at + size],
    })
}

/// A cabinet's signature: with a reserved area in its header (flag 4),
/// the area's second and third words give where the signature is and
/// its size.
fn cabinet(file: &[u8]) -> Option<Signed<'_>> {
    const RESERVE_PRESENT: usize = 4;
    if u16_at(file, 30)? & RESERVE_PRESENT == 0 {
        return None;
    }
    let reserve = u16_at(file, 36)?;
    if reserve < 12 {
        return None;
    }
    let (at, size) = (u32_at(file, 44)?, u32_at(file, 48)?);
    let after_reserve = 40 + reserve;
    if size == 0 || at < after_reserve || at.checked_add(size)? > file.len() {
        return None;
    }
    Some(Signed {
        parts: vec![
            &file[..4],
            &file[8..36],
            &file[38..40],
            &file[after_reserve..at],
            &file[at + size..],
        ],
        signature: &file[at..at + size],
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hash {
    Sha1,
    Md5,
}

fn sha1(parts: &[&[u8]]) -> Vec<u8> {
    use sha1::Digest;
    let mut d = Sha1::new();
    for part in parts {
        d.update(part);
    }
    d.finalize().to_vec()
}

fn md5(parts: &[&[u8]]) -> Vec<u8> {
    use md5::Digest;
    let mut d = Md5::new();
    for part in parts {
        d.update(part);
    }
    d.finalize().to_vec()
}

/// The DER element at the start of `b`: its tag, its contents and what
/// follows it.
fn element(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *b.first()?;
    let first = *b.get(1)? as usize;
    let (len, start) = if first < 0x80 {
        (first, 2)
    } else {
        let n = first & 0x7F;
        if n == 0 || n > 4 {
            return None;
        }
        let len = b.get(2..2 + n)?.iter().fold(0, |a, &x| a << 8 | x as usize);
        (len, 2 + n)
    };
    let end = start.checked_add(len)?;
    Some((tag, b.get(start..end)?, b.get(end..)?))
}

/// The contents of the element of `tag` at the start of `b`, and what
/// follows it.
fn expect(b: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (t, inner, rest) = element(b)?;
    (t == tag).then_some((inner, rest))
}

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const INTEGER: u8 = 0x02;
const OCTET_STRING: u8 = 0x04;
const OID: u8 = 0x06;
const EXPLICIT_0: u8 = 0xA0;
/// 1.3.14.3.2.26 and 1.2.840.113549.2.5.
const OID_SHA1: &[u8] = &[0x2B, 0x0E, 0x03, 0x02, 0x1A];
const OID_MD5: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x02, 0x05];

/// The hash and digest that a PKCS #7 Authenticode signature signs: the
/// DigestInfo at the end of its SpcIndirectDataContent.
fn signed_digest(signature: &[u8]) -> Option<(Hash, Vec<u8>)> {
    // ContentInfo { contentType, [0] SignedData }.
    let (info, _) = expect(signature, SEQUENCE)?;
    let (_, rest) = expect(info, OID)?;
    let (explicit, _) = expect(rest, EXPLICIT_0)?;
    // SignedData { version, digestAlgorithms, contentInfo, ... }.
    let (signed, _) = expect(explicit, SEQUENCE)?;
    let (_, rest) = expect(signed, INTEGER)?;
    let (_, rest) = expect(rest, SET)?;
    let (content, _) = expect(rest, SEQUENCE)?;
    // contentInfo { SPC_INDIRECT_DATA_OBJID, [0] SpcIndirectDataContent }.
    let (_, rest) = expect(content, OID)?;
    let (explicit, _) = expect(rest, EXPLICIT_0)?;
    // SpcIndirectDataContent { data, messageDigest DigestInfo }.
    let (indirect, _) = expect(explicit, SEQUENCE)?;
    let (_, rest) = expect(indirect, SEQUENCE)?;
    let (digest_info, _) = expect(rest, SEQUENCE)?;
    let (algorithm, rest) = expect(digest_info, SEQUENCE)?;
    let (value, _) = expect(rest, OCTET_STRING)?;
    let (oid, _) = expect(algorithm, OID)?;
    let hash = match oid {
        OID_SHA1 => Hash::Sha1,
        OID_MD5 => Hash::Md5,
        _ => return None,
    };
    Some((hash, value.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DER element of `tag` holding `inner`.
    fn der(tag: u8, inner: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        if inner.len() < 0x80 {
            out.push(inner.len() as u8);
        } else {
            out.extend_from_slice(&[0x82, (inner.len() >> 8) as u8, inner.len() as u8]);
        }
        out.extend_from_slice(inner);
        out
    }

    /// A PKCS #7 signature shaped as Authenticode's, signing `digest`
    /// made with the hash of `oid`.
    fn signature(oid: &[u8], digest: &[u8]) -> Vec<u8> {
        let mut algorithm = der(OID, oid);
        algorithm.extend(der(0x05, &[]));
        let mut digest_info = der(SEQUENCE, &algorithm);
        digest_info.extend(der(OCTET_STRING, digest));
        let mut indirect = der(SEQUENCE, &der(OID, &[1, 2, 3]));
        indirect.extend(der(SEQUENCE, &digest_info));
        let mut content = der(OID, &[4, 5, 6]);
        content.extend(der(EXPLICIT_0, &der(SEQUENCE, &indirect)));
        let mut signed = der(INTEGER, &[1]);
        signed.extend(der(SET, &der(SEQUENCE, &der(OID, OID_SHA1))));
        signed.extend(der(SEQUENCE, &content));
        signed.extend(der(SET, &[]));
        let mut info = der(OID, &[7, 8, 9]);
        info.extend(der(EXPLICIT_0, &der(SEQUENCE, &signed)));
        der(SEQUENCE, &info)
    }

    /// A cabinet of `body` with a header's reserved area of 20 bytes, and
    /// a signature at its end over the parts Authenticode signs: with
    /// `tamper`, a byte of the body is changed after signing.
    fn signed_cabinet(oid: &[u8], tamper: bool) -> Vec<u8> {
        let body = b"folders, files and data of the cabinet".to_vec();
        let mut cab = vec![0u8; 60];
        cab[..4].copy_from_slice(b"MSCF");
        cab[4..8].copy_from_slice(&[0xAA; 4]);
        cab[30] = 4;
        cab[36] = 20;
        cab.extend_from_slice(&body);
        let signed_at = cab.len();
        let parts = [&cab[..4], &cab[8..36], &cab[38..40], &cab[60..signed_at]];
        let sum = if oid == OID_MD5 {
            md5(&parts)
        } else {
            sha1(&parts)
        };
        let sig = signature(oid, &sum);
        cab[44..48].copy_from_slice(&(signed_at as u32).to_le_bytes());
        cab[48..52].copy_from_slice(&(sig.len() as u32).to_le_bytes());
        cab.extend_from_slice(&sig);
        if tamper {
            cab[61] ^= 0x5A;
        }
        cab
    }

    #[test]
    fn a_cabinet_whose_digest_matches_is_trusted() {
        assert_eq!(verify(&signed_cabinet(OID_SHA1, false)), 0);
        assert_eq!(verify(&signed_cabinet(OID_MD5, false)), 0);
    }

    #[test]
    fn a_changed_cabinet_has_a_bad_digest() {
        assert_eq!(verify(&signed_cabinet(OID_SHA1, true)), TRUST_E_BAD_DIGEST);
    }

    /// As in fixtures/probe-wintrust: the header's first reserved field
    /// and its reserve area aren't signed, iCabinet is, and so are bytes
    /// after the signature.
    #[test]
    fn what_a_cabinet_digest_covers() {
        let changed = |at: usize| {
            let mut cab = signed_cabinet(OID_SHA1, false);
            cab[at] ^= 0x5A;
            verify(&cab)
        };
        assert_eq!(changed(4), 0);
        assert_eq!(changed(0x38), 0);
        assert_eq!(changed(0x22), TRUST_E_BAD_DIGEST);
        let mut appended = signed_cabinet(OID_SHA1, false);
        appended.extend_from_slice(b"appended");
        assert_eq!(verify(&appended), TRUST_E_BAD_DIGEST);
    }

    #[test]
    fn unsigned_files_and_others() {
        let mut plain = vec![0u8; 60];
        plain[..4].copy_from_slice(b"MSCF");
        assert_eq!(verify(&plain), TRUST_E_NOSIGNATURE);
        assert_eq!(verify(b"text\r\n"), TRUST_E_SUBJECT_FORM_UNKNOWN);
    }

    /// A program of 0x200 bytes with a certificate table at its end, as
    /// a signing tool leaves it.
    fn signed_program(tamper: bool) -> Vec<u8> {
        let mut exe = vec![0u8; 0x200];
        exe[..2].copy_from_slice(b"MZ");
        exe[0x3C] = 0x80;
        exe[0x80..0x84].copy_from_slice(b"PE\0\0");
        let optional = 0x80 + 24;
        exe[optional..optional + 2].copy_from_slice(&0x10Bu16.to_le_bytes());
        exe[optional + 92] = 16;
        exe[0x150..0x160].copy_from_slice(b"the program code");
        exe[optional + 64..optional + 68].copy_from_slice(&[0x12; 4]);
        let entry = optional + 96 + 32;
        let at = exe.len();
        let parts = [
            &exe[..optional + 64],
            &exe[optional + 68..entry],
            &exe[entry + 8..at],
        ];
        let sig = signature(OID_SHA1, &sha1(&parts));
        let size = sig.len() + 8;
        exe[entry..entry + 4].copy_from_slice(&(at as u32).to_le_bytes());
        exe[entry + 4..entry + 8].copy_from_slice(&(size as u32).to_le_bytes());
        exe.extend_from_slice(&(size as u32).to_le_bytes());
        exe.extend_from_slice(&[0, 2, 2, 0]);
        exe.extend_from_slice(&sig);
        if tamper {
            exe[0x155] ^= 1;
        }
        exe
    }

    #[test]
    fn programs() {
        assert_eq!(verify(&signed_program(false)), 0);
        assert_eq!(verify(&signed_program(true)), TRUST_E_BAD_DIGEST);
        let mut unsigned = signed_program(false);
        unsigned.truncate(0x200);
        let entry = 0x80 + 24 + 96 + 32;
        unsigned[entry..entry + 8].fill(0);
        assert_eq!(verify(&unsigned), TRUST_E_NOSIGNATURE);
        // As in fixtures/probe-wintrust: the checksum isn't signed, the PE
        // header and bytes after the certificate table are, and a DOS
        // program isn't a form that is checked.
        let mut checksum = signed_program(false);
        checksum[0x80 + 24 + 64] ^= 0x5A;
        assert_eq!(verify(&checksum), 0);
        let mut header = signed_program(false);
        header[0x88] ^= 0x5A;
        assert_eq!(verify(&header), TRUST_E_BAD_DIGEST);
        let mut appended = signed_program(false);
        appended.extend_from_slice(b"appended");
        assert_eq!(verify(&appended), TRUST_E_BAD_DIGEST);
        let mut dos = vec![0u8; 64];
        dos[..2].copy_from_slice(b"MZ");
        assert_eq!(verify(&dos), TRUST_E_SUBJECT_FORM_UNKNOWN);
    }
}
