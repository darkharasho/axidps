//! Authenticode check for a downloaded installer (Windows only).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{BOOL, HANDLE, HWND};
use windows::Win32::Security::Cryptography::{
    CERT_CONTEXT, CERT_FIND_EXT_ONLY_ENHKEY_USAGE_FLAG, CERT_NAME_SIMPLE_DISPLAY_TYPE, CTL_USAGE,
    CertGetEnhancedKeyUsage, CertGetNameStringW,
};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_NONE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvCertFromChain,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::core::PCWSTR;

use crate::update::{Signer, SignerPins, signer_trusted};

/// Whether `path` carries a valid Authenticode signature from the signer `pins` describes
/// (name, EKUs and issuing CA; see [`crate::update::signer_trusted`]). Revocation is not
/// checked: that needs the network, and offline installs must not fail.
pub fn authenticode_ok(path: &Path, pins: &SignerPins) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_NONE,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `file`, `data` and `wide` outlive both calls; the signer is read between VERIFY
    // and CLOSE, while the state data it points into is still alive.
    unsafe {
        let status = WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut _,
        );
        let ok =
            status == 0 && signer(data.hWVTStateData).is_some_and(|s| signer_trusted(&s, pins));
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut _,
        );
        ok
    }
}

/// The first signer's leaf name and EKUs and the chain Windows built for it.
///
/// # Safety
/// `state` must be the `hWVTStateData` of a successful `WTD_STATEACTION_VERIFY` call that has
/// not been closed yet.
unsafe fn signer(state: HANDLE) -> Option<Signer> {
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return None;
        }
        let sgnr = WTHelperGetProvSignerFromChain(provider, 0, BOOL(0), 0);
        if sgnr.is_null() {
            return None;
        }
        let mut chain = Vec::new();
        for i in 0..(*sgnr).csCertChain {
            let cert = WTHelperGetProvCertFromChain(sgnr, i);
            if cert.is_null() || (*cert).pCert.is_null() {
                return None;
            }
            chain.push((*cert).pCert);
        }
        let leaf = *chain.first()?;
        let chain_sha256 = chain
            .iter()
            .map(|&c| {
                let der =
                    std::slice::from_raw_parts((*c).pbCertEncoded, (*c).cbCertEncoded as usize);
                <[u8; 32]>::from(Sha256::digest(der))
            })
            .collect();
        Some(Signer {
            name: display_name(leaf),
            ekus: ekus(leaf)?,
            chain_sha256,
        })
    }
}

/// The certificate's display name (CN).
///
/// # Safety
/// `cert` must point to a live certificate context.
unsafe fn display_name(cert: *const CERT_CONTEXT) -> String {
    let mut name = [0u16; 512];
    // SAFETY: the caller keeps `cert` alive; `name` is a writable buffer.
    let len = unsafe {
        CertGetNameStringW(
            cert,
            CERT_NAME_SIMPLE_DISPLAY_TYPE,
            0,
            None,
            Some(&mut name),
        )
    } as usize;
    // `len` counts the terminating NUL.
    String::from_utf16_lossy(&name[..len.saturating_sub(1).min(name.len())])
}

/// The EKU OIDs in the certificate's own extension (not ones added as store properties).
///
/// # Safety
/// `cert` must point to a live certificate context.
unsafe fn ekus(cert: *const CERT_CONTEXT) -> Option<Vec<String>> {
    let flags = CERT_FIND_EXT_ONLY_ENHKEY_USAGE_FLAG.0;
    let mut size = 0u32;
    // SAFETY: the caller keeps `cert` alive; the second call writes at most `size` bytes into
    // `buf`, which is 8-byte aligned for the `CTL_USAGE` header it starts with.
    unsafe {
        CertGetEnhancedKeyUsage(cert, flags, None, &mut size).ok()?;
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let usage = buf.as_mut_ptr() as *mut CTL_USAGE;
        CertGetEnhancedKeyUsage(cert, flags, Some(usage), &mut size).ok()?;
        let ids = std::slice::from_raw_parts(
            (*usage).rgpszUsageIdentifier,
            (*usage).cUsageIdentifier as usize,
        );
        Some(ids.iter().filter_map(|p| p.to_string().ok()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsigned_file_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("axidps-Setup.exe");
        std::fs::write(&file, b"not an installer").unwrap();
        assert!(!authenticode_ok(&file, &crate::update::SIGNER_PINS));
    }

    /// A real release installer passes. Needs one: `AXIDPS_SIGNED_INSTALLER=<path> cargo test
    /// -- --ignored release_installer`.
    #[test]
    #[ignore]
    fn release_installer_is_accepted() {
        let file = std::env::var_os("AXIDPS_SIGNED_INSTALLER").expect("AXIDPS_SIGNED_INSTALLER");
        assert!(authenticode_ok(
            Path::new(&file),
            &crate::update::SIGNER_PINS
        ));
    }
}
