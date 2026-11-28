//! The private folder that holds the files the game and axidps share (event rings, overlay
//! frames, styling rules, live feed, game marker).
//!
//! - Linux: `/dev/shm/axidps-<uid>`, mode 0700 and owned by the user. Not `$XDG_RUNTIME_DIR`:
//!   the game runs in Steam's pressure-vessel container, where `/run/user/<uid>` is a private
//!   tmpfs the host never sees (checked 2026-11-28 with SteamLinuxRuntime_sniper), and Wine does
//!   not pass `XDG_RUNTIME_DIR` to Windows programs. `/dev/shm` is shared with the host.
//! - The DLL under Wine/Proton: the same folder as `Z:\dev\shm\axidps-<uid>`, with the uid read
//!   from `Z:\proc\self\status` (the container keeps the user's uid). Wine reports a file's Unix
//!   owner as the user's SID only when it is the user's uid, so the DLL refuses another user's
//!   folder through its security info (see `ensure_private_dir` for what Wine cannot show).
//! - Native Windows: `%TEMP%\axidps` (the temp folder is already the user's own).
//!
//! [`dir`] creates the folder when missing and refuses one that another user owns. On Linux one
//! that is ours but open to others is closed to 0700 first (a folder Wine made has the mode its
//! DACL or the umask gives).

use std::io;
use std::path::{Path, PathBuf};

use crate::v2::RingHost;

/// The shared folder for `host`, created and checked (see the module docs).
pub fn dir(host: RingHost) -> io::Result<PathBuf> {
    let path = dir_path(host, current_uid(host)?)?;
    match host {
        RingHost::Windows => std::fs::create_dir_all(&path)?,
        RingHost::Unix | RingHost::Wine => ensure_private_dir(&path)?,
    }
    Ok(path)
}

/// `name` in the shared folder for `host` ([`dir`]).
pub fn file(host: RingHost, name: &str) -> io::Result<PathBuf> {
    Ok(join(host, &dir(host)?, name))
}

/// The shared folder's path for `host` and the user's Unix `uid` (unused on Windows).
pub fn dir_path(host: RingHost, uid: Option<u32>) -> io::Result<PathBuf> {
    let uid = || uid.ok_or_else(|| io::Error::other("the user's uid is unknown"));
    Ok(match host {
        RingHost::Unix => unix_base().join(format!("axidps-{}", uid()?)),
        RingHost::Wine => PathBuf::from(format!("Z:\\dev\\shm\\axidps-{}", uid()?)),
        RingHost::Windows => std::env::temp_dir().join("axidps"),
    })
}

/// `name` inside `dir`, with the separator of `host` (a Wine path is built on Linux in tests).
pub fn join(host: RingHost, dir: &Path, name: &str) -> PathBuf {
    match host {
        RingHost::Wine => PathBuf::from(format!("{}\\{name}", dir.display())),
        _ => dir.join(name),
    }
}

/// Where the Unix folder lives: `/dev/shm` where it exists (Linux), else the temp folder.
fn unix_base() -> PathBuf {
    let shm = Path::new("/dev/shm");
    if cfg!(target_os = "linux") || shm.is_dir() {
        shm.to_path_buf()
    } else {
        std::env::temp_dir()
    }
}

/// The effective uid in `/proc/<pid>/status` text (its `Uid:` line: real, effective, ...).
pub fn uid_from_status(text: &str) -> Option<u32> {
    let line = text.lines().find_map(|l| l.strip_prefix("Uid:"))?;
    let mut ids = line.split_whitespace();
    let real = ids.next()?;
    ids.next().unwrap_or(real).parse().ok()
}

/// The user's Unix uid as `host` can learn it; `None` on Windows, which needs none.
fn current_uid(host: RingHost) -> io::Result<Option<u32>> {
    match host {
        RingHost::Windows => Ok(None),
        RingHost::Wine => {
            // Read once: the DLL asks for its shared files several times a second.
            static UID: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
            let uid = UID.get_or_init(|| {
                std::fs::read_to_string("Z:\\proc\\self\\status")
                    .ok()
                    .and_then(|t| uid_from_status(&t))
            });
            uid.map(Some)
                .ok_or_else(|| io::Error::other("no Uid line in Z:\\proc\\self\\status"))
        }
        RingHost::Unix => unix_uid().map(Some),
    }
}

#[cfg(unix)]
fn unix_uid() -> io::Result<u32> {
    // SAFETY: geteuid has no preconditions and cannot fail.
    Ok(unsafe { libc::geteuid() })
}

#[cfg(not(unix))]
fn unix_uid() -> io::Result<u32> {
    Err(io::Error::other("no Unix uid on this platform"))
}

fn denied(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, msg)
}

/// Create `dir` (mode 0700) unless it exists, then check it is a real folder the user owns
/// that nobody else may use; one the user owns with group or other bits is set to 0700.
#[cfg(unix)]
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let m = std::fs::symlink_metadata(dir)?;
    if !m.file_type().is_dir() {
        return Err(denied(format!("{} is not a folder", dir.display())));
    }
    let me = unix_uid()?;
    if m.uid() != me {
        return Err(denied(format!(
            "{} belongs to uid {}, not to this user ({me})",
            dir.display(),
            m.uid()
        )));
    }
    if m.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Refuse an opened shared file that another user owns (a folder check alone would not catch
/// a file passed by path, or the legacy files in `/tmp`).
#[cfg(unix)]
pub fn check_owner(file: &std::fs::File) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let uid = file.metadata()?.uid();
    let me = unix_uid()?;
    if uid != me {
        return Err(denied(format!(
            "the file belongs to uid {uid}, not to this user ({me})"
        )));
    }
    Ok(())
}

/// Windows: the folder's security info is checked by [`ensure_private_dir`]; files need none.
#[cfg(not(unix))]
pub fn check_owner(_file: &std::fs::File) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
pub use win::ensure_private_dir;

#[cfg(windows)]
mod win {
    use std::io;
    use std::path::Path;

    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HLOCAL, LocalFree, WIN32_ERROR,
    };
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows::Win32::Security::{
        EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows::Win32::Storage::FileSystem::CreateDirectoryW;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{HSTRING, PWSTR};

    use super::denied;

    /// The process user's SID, kept in its token-info buffer.
    struct User(Vec<u8>);

    impl User {
        fn current() -> io::Result<User> {
            let mut token = HANDLE::default();
            // SAFETY: plain Win32 calls on our own process token; the buffer outlives the call
            // and the handle is closed once.
            unsafe {
                OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
                let mut buf = vec![0u8; 256];
                let mut len = 0u32;
                let got = GetTokenInformation(
                    token,
                    TokenUser,
                    Some(buf.as_mut_ptr().cast()),
                    buf.len() as u32,
                    &mut len,
                );
                let _ = CloseHandle(token);
                got?;
                Ok(User(buf))
            }
        }

        fn sid(&self) -> PSID {
            // SAFETY: the buffer holds a TOKEN_USER filled by GetTokenInformation.
            unsafe { (*(self.0.as_ptr() as *const TOKEN_USER)).User.Sid }
        }
    }

    /// A security descriptor allocated by Windows, freed on drop.
    struct Sd(PSECURITY_DESCRIPTOR);

    impl Drop for Sd {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: allocated by the API that filled it, freed once.
                let _ = unsafe { LocalFree(HLOCAL(self.0.0)) };
            }
        }
    }

    /// A descriptor whose DACL gives only `user` access (inherited by the folder's files).
    fn user_only(user: &User) -> io::Result<Sd> {
        let mut s = PWSTR::null();
        // SAFETY: the SID is valid; the string is freed once below.
        let sid = unsafe {
            ConvertSidToStringSidW(user.sid(), &mut s)?;
            let text = s.to_string();
            let _ = LocalFree(HLOCAL(s.0.cast()));
            text.map_err(io::Error::other)?
        };
        let sddl = HSTRING::from(format!("D:P(A;OICI;FA;;;{sid})"));
        let mut sd = Sd(PSECURITY_DESCRIPTOR::default());
        // SAFETY: the string outlives the call; the descriptor is freed by `Sd`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut sd.0,
                None,
            )?
        };
        Ok(sd)
    }

    /// Check through the folder's security info that the user owns it. Wine reports a Unix
    /// owner other than the user as another SID (S-1-5-7), so another user's folder fails here.
    fn owned(dir: &HSTRING, shown: &Path, user: &User) -> io::Result<()> {
        let mut owner = PSID::default();
        let mut sd = Sd(PSECURITY_DESCRIPTOR::default());
        // SAFETY: the out pointers point into `sd`, which outlives their use.
        let r = unsafe {
            GetNamedSecurityInfoW(
                dir,
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                Some(&mut owner),
                None,
                None,
                None,
                &mut sd.0,
            )
        };
        if r != WIN32_ERROR(0) {
            return Err(io::Error::from_raw_os_error(r.0 as i32));
        }
        // SAFETY: both SIDs are valid while `sd` and `user` live.
        if owner.0.is_null() || unsafe { EqualSid(owner, user.sid()) }.is_err() {
            return Err(denied(format!(
                "{} belongs to another user",
                shown.display()
            )));
        }
        Ok(())
    }

    /// Create `dir` with a user-only DACL unless it exists, then check that the user owns it.
    ///
    /// The mode is not checked here: Wine keeps the security descriptor it was given in an
    /// extended attribute and reports that one instead of the mode bits, so a folder the Linux
    /// side closed to 0700 can still show an Everyone ACE. The Linux side checks and closes the
    /// mode each time it opens the folder. For the same reason a folder's owner can make Wine
    /// report any owner; a folder another user made that way is refused by the Linux side.
    pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
        let user = User::current()?;
        let sd = user_only(&user)?;
        let name = HSTRING::from(dir.as_os_str());
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0.0,
            bInheritHandle: false.into(),
        };
        // SAFETY: the name and attributes outlive the call.
        if let Err(e) = unsafe { CreateDirectoryW(&name, Some(&sa)) }
            && e.code() != ERROR_ALREADY_EXISTS.to_hresult()
        {
            return Err(e.into());
        }
        if !dir.is_dir() {
            return Err(denied(format!("{} is not a folder", dir.display())));
        }
        owned(&name, dir, &user)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_is_the_effective_one() {
        let status = "Name:\tGw2-64.exe\nUmask:\t0022\nUid:\t1000\t1001\t1000\t1000\nGid:\t1000\n";
        assert_eq!(uid_from_status(status), Some(1001));
        assert_eq!(uid_from_status("Uid:\t42\n"), Some(42));
        assert_eq!(uid_from_status("Name:\tx\n"), None);
        assert_eq!(uid_from_status("Uid:\tx\ty\n"), None);
    }

    #[test]
    fn folder_per_host() {
        assert_eq!(
            dir_path(RingHost::Wine, Some(1000)).unwrap(),
            Path::new(r"Z:\dev\shm\axidps-1000")
        );
        assert_eq!(
            join(
                RingHost::Wine,
                Path::new(r"Z:\dev\shm\axidps-1000"),
                "axidps-overlay"
            ),
            Path::new(r"Z:\dev\shm\axidps-1000\axidps-overlay")
        );
        assert!(dir_path(RingHost::Wine, None).is_err());
        assert!(
            dir_path(RingHost::Windows, None)
                .unwrap()
                .starts_with(std::env::temp_dir())
        );
        #[cfg(target_os = "linux")]
        assert_eq!(
            dir_path(RingHost::Unix, Some(1000)).unwrap(),
            Path::new("/dev/shm/axidps-1000")
        );
    }

    #[cfg(unix)]
    mod unix {
        use super::super::*;
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        fn scratch(tag: &str) -> PathBuf {
            let p =
                std::env::temp_dir().join(format!("axidps-shared-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            let _ = std::fs::remove_file(&p);
            p
        }

        fn mode(p: &Path) -> u32 {
            std::fs::symlink_metadata(p).unwrap().mode() & 0o777
        }

        #[test]
        fn creates_the_folder_0700() {
            let d = scratch("new");
            ensure_private_dir(&d).unwrap();
            assert_eq!(mode(&d), 0o700);
            ensure_private_dir(&d).unwrap();
            std::fs::remove_dir(&d).unwrap();
        }

        /// A folder Wine created has the umask's mode: ours, so it is closed, not refused.
        #[test]
        fn closes_an_open_folder_of_ours() {
            let d = scratch("open");
            std::fs::create_dir(&d).unwrap();
            std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
            ensure_private_dir(&d).unwrap();
            assert_eq!(mode(&d), 0o700);
            std::fs::remove_dir(&d).unwrap();
        }

        #[test]
        fn refuses_a_symlink_or_a_file() {
            let target = scratch("target");
            std::fs::create_dir(&target).unwrap();
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).unwrap();
            let link = scratch("link");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            let e = ensure_private_dir(&link).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::PermissionDenied, "{e}");
            let file = scratch("file");
            std::fs::write(&file, b"").unwrap();
            assert!(ensure_private_dir(&file).is_err());
            std::fs::remove_file(&link).unwrap();
            std::fs::remove_file(&file).unwrap();
            std::fs::remove_dir(&target).unwrap();
        }

        /// Another user's folder (here root's `/`, or `/dev/shm` itself) is refused, never used.
        #[test]
        fn refuses_another_users_folder() {
            if unix_uid().unwrap() == 0 {
                return; // root owns them
            }
            let e = ensure_private_dir(Path::new("/")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::PermissionDenied, "{e}");
            assert!(e.to_string().contains("belongs to uid 0"), "{e}");
        }

        #[test]
        fn file_owner_check() {
            let f = scratch("owned");
            std::fs::write(&f, b"x").unwrap();
            check_owner(&std::fs::File::open(&f).unwrap()).unwrap();
            std::fs::remove_file(&f).unwrap();
            if unix_uid().unwrap() != 0 {
                let e = check_owner(&std::fs::File::open("/etc/passwd").unwrap()).unwrap_err();
                assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
            }
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn unix_folder_is_the_users_in_dev_shm() {
            let d = dir(RingHost::Unix).unwrap();
            assert_eq!(
                d,
                Path::new(&format!("/dev/shm/axidps-{}", unix_uid().unwrap()))
            );
            assert_eq!(mode(&d), 0o700);
            assert_eq!(std::fs::metadata(&d).unwrap().uid(), unix_uid().unwrap());
        }
    }

    /// Under Wine only (a native Windows owner check depends on the machine's policy): Wine
    /// maps the Unix owner and mode bits into the security info checked here.
    #[cfg(windows)]
    mod wine {
        use super::super::*;

        fn under_wine() -> bool {
            Path::new(r"Z:\proc\self\status").exists()
        }

        fn scratch(tag: &str) -> PathBuf {
            PathBuf::from(format!(
                r"Z:\tmp\axidps-shared-wine-{tag}-{}",
                std::process::id()
            ))
        }

        #[test]
        fn wine_creates_and_accepts_a_private_folder() {
            if !under_wine() {
                return;
            }
            let d = scratch("new");
            let _ = std::fs::remove_dir(&d);
            ensure_private_dir(&d).unwrap();
            ensure_private_dir(&d).unwrap();
            std::fs::remove_dir(&d).unwrap();
        }

        /// A folder of ours made without a DACL is accepted (the Linux side closes its mode).
        #[test]
        fn wine_accepts_an_open_folder_of_ours() {
            if !under_wine() {
                return;
            }
            let d = scratch("open");
            let _ = std::fs::remove_dir(&d);
            std::fs::create_dir(&d).unwrap();
            ensure_private_dir(&d).unwrap();
            std::fs::remove_dir(&d).unwrap();
        }

        #[test]
        fn wine_refuses_another_users_folder() {
            if !under_wine() {
                return;
            }
            let e = ensure_private_dir(Path::new(r"Z:\dev\shm")).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::PermissionDenied, "{e}");
        }

        #[test]
        fn wine_reads_the_uid() {
            if !under_wine() {
                return;
            }
            let d = dir(RingHost::Wine).unwrap();
            assert!(
                d.to_string_lossy().starts_with(r"Z:\dev\shm\axidps-"),
                "{d:?}"
            );
        }
    }
}
