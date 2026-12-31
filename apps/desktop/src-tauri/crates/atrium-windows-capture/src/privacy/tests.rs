use super::*;
use std::fs;
use std::io::{Read, Write};
use std::os::windows::fs::{symlink_dir, symlink_file, OpenOptionsExt};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Security::{
    Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    },
    ACCESS_ALLOWED_ACE, SE_DACL_AUTO_INHERITED, SE_DACL_AUTO_INHERIT_REQ,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("atrium-privacy-{}-{nonce}", std::process::id()));
        create_directory(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn inspect(path: &Path) -> File {
    File::options()
        .access_mode(READ_CONTROL | WRITE_DAC)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .unwrap()
}

// Elevated tokens can default to Administrators as owner. Specify TokenUser
// at creation, leaving the DACL absent so Windows inherits the fixture ACL.
fn create_inheriting(path: &Path, directory: bool) {
    let name = wide_path(path).unwrap();
    let user = User::current().unwrap();
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let attrs = attributes(&mut descriptor);
    let sd = attrs.lpSecurityDescriptor;
    // SAFETY: name, descriptor and owner SID remain live through creation.
    unsafe {
        assert_ne!(InitializeSecurityDescriptor(sd, 1), 0);
        assert_ne!(SetSecurityDescriptorOwner(sd, user.sid(), 0), 0);
        assert_ne!(
            SetSecurityDescriptorControl(sd, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERIT_REQ),
            0
        );
        if directory {
            assert_ne!(CreateDirectoryW(name.as_ptr(), &attrs), 0);
        } else {
            let handle = CreateFileW(
                name.as_ptr(),
                FILE_GENERIC_WRITE,
                0,
                &attrs,
                CREATE_NEW,
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            );
            assert_ne!(handle, INVALID_HANDLE_VALUE);
            drop(OwnedHandle::from_raw_handle(handle));
        }
    }
    let security = Security::query(&inspect(path), &user).expect("fixture must be user-owned");
    assert_eq!(security.control().unwrap() & SE_DACL_PROTECTED, 0);
}

// Give the owner full access and Everyone read access to this empty fixture.
fn legacy(path: &Path) {
    set_acl(path, "D:AI(A;;FA;;;OW)(A;ID;FR;;;WD)");
    assert_legacy(path);
}

fn set_acl(path: &Path, sddl: &str) {
    let file = inspect(path);
    let text: Vec<_> = sddl.encode_utf16().chain([0]).collect();
    let mut sd = null_mut();
    unsafe {
        assert_ne!(
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut()
            ),
            0
        );
        let ok = SetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, sd);
        LocalFree(sd);
        assert_ne!(ok, 0);
    }
}

fn user_sid() -> String {
    let user = User::current().unwrap();
    let mut text = null_mut();
    unsafe {
        assert_ne!(ConvertSidToStringSidW(user.sid(), &mut text), 0);
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16(std::slice::from_raw_parts(text, len)).unwrap();
        LocalFree(text.cast());
        sid
    }
}

fn assert_legacy(path: &Path) {
    let security = Security::query(&inspect(path), &User::current().unwrap()).unwrap();
    unsafe {
        assert!(!security.acl.is_null());
        assert_eq!((*security.acl).AceCount, 2);
    }
}

fn assert_private(file: &File) {
    let user = User::current().unwrap();
    let security = Security::query(file, &user).unwrap();
    let mut control = 0;
    let mut revision = 0;
    unsafe {
        assert_ne!(
            GetSecurityDescriptorControl(security.descriptor, &mut control, &mut revision),
            0
        );
        assert_ne!(control & SE_DACL_PROTECTED, 0);
        assert!(!security.acl.is_null());
        assert_eq!((*security.acl).AceCount, 1);
        let mut raw = null_mut();
        assert_ne!(GetAce(security.acl, 0, &mut raw), 0);
        let ace = raw.cast::<ACCESS_ALLOWED_ACE>();
        assert_eq!((*ace).Header.AceType, 0); // ACCESS_ALLOWED_ACE_TYPE
        assert_eq!((*ace).Header.AceFlags, 0);
        assert_eq!((*ace).Mask, FILE_ALL_ACCESS);
        assert_ne!(EqualSid((&raw mut (*ace).SidStart).cast(), user.sid()), 0);
    }
}

#[test]
fn create_is_private_exclusive_and_never_replaces() {
    let root = Scratch::new();
    let path = root.0.join("media.bin");
    let mut file = create_file(&path).unwrap();
    assert_private(&file);
    file.write_all(b"draft").unwrap();
    assert!(File::open(&path).is_err());
    assert_eq!(read_file(&path).unwrap_err(), InsecureStorage);
    drop(file);
    assert_eq!(create_file(&path).unwrap_err(), InsecureStorage);
    let mut reader = read_file(&path).unwrap();
    assert_private(&reader);
    let concurrent = read_file(&path).unwrap();
    assert_private(&concurrent);
    assert!(File::options().write(true).open(&path).is_err());
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"draft");
}

#[test]
fn public_acl_is_never_adopted_even_without_an_outstanding_writer() {
    let root = Scratch::new();
    let path = root.0.join("draft.json");
    set_acl(
        &root.0,
        &format!("D:AI(A;OICI;FA;;;{})(A;OICI;FR;;;WD)", user_sid()),
    );
    create_inheriting(&path, false);
    for held in [true, false] {
        let _writer = held.then(|| inspect(&path));
        let _directory_writer = held.then(|| inspect(&root.0));
        assert_eq!(read_file(&path).unwrap_err(), InsecureStorage);
        assert_eq!(protect_directory(&root.0), Err(InsecureStorage));
        assert_legacy(&path);
        assert_legacy(&root.0);
    }
}

#[test]
fn private_directory_is_protected_before_any_guard_opens_it() {
    let root = Scratch::new();
    set_acl(
        &root.0,
        &format!("D:AI(A;OICI;FA;;;{})(A;OICI;FR;;;WD)", user_sid()),
    );
    let path = root.0.join("drafts");
    create_directory(&path).unwrap();
    assert_private(&inspect(&path));
    assert_eq!(create_directory(&path), Err(InsecureStorage));
    let media = root.0.join("media.bin");
    assert_private(&create_file(&media).unwrap());
    assert_private(&inspect(&media));
    assert_legacy(&root.0);
}

#[test]
fn ancestor_allows_writers_but_blocks_rename_until_released() {
    use windows_sys::Win32::Storage::FileSystem::FILE_ADD_FILE;
    let root = Scratch::new();
    let path = root.0.join("parent");
    let moved = root.0.join("moved");
    fs::create_dir(&path).unwrap();
    let guard = directory_guard(&path, false, false).unwrap();
    let writer = File::options()
        .access_mode(FILE_ADD_FILE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(&path)
        .unwrap();
    drop(writer);
    assert!(fs::rename(&path, &moved).is_err());
    drop(guard);
    fs::rename(&path, &moved).unwrap();
}

#[test]
fn private_guards_pin_directories_during_publish_replace_and_retirement() {
    let root = Scratch::new();
    let staging = root.0.join(".creating");
    let live = root.0.join("live");
    let retired = root.0.join(".deleting");
    let parent = directory_guard(&root.0, true, true).unwrap();
    create_directory(&staging).unwrap();
    let guard = directory_guard(&staging, true, true).unwrap();
    assert!(fs::rename(&staging, &live).is_err());
    let publish = |dir: &Path, bytes: &[u8]| {
        let temp = dir.join(".draft.json.tmp");
        let target = dir.join("draft.json");
        create_file(&temp).unwrap().write_all(bytes).unwrap();
        fs::rename(temp, &target).unwrap();
        assert_private(&inspect(&target));
        assert_eq!(fs::read(target).unwrap(), bytes);
    };
    publish(&staging, b"first");
    drop(guard);
    fs::rename(&staging, &live).unwrap();
    let guard = directory_guard(&live, true, true).unwrap();
    publish(&live, b"second");
    assert!(fs::rename(&live, &retired).is_err());
    drop(guard);
    fs::rename(&live, &retired).unwrap();
    assert_private(&parent);
    assert_private(&inspect(&retired));
    assert_eq!(fs::read(retired.join("draft.json")).unwrap(), b"second");
}

#[test]
fn long_account_paths_keep_private_creation_and_stream_checks() {
    let root = Scratch::new();
    let account = root.0.join(format!("v2-{}", "a".repeat(64)));
    create_directory(&account).unwrap();
    let dir = account.join("b".repeat(180));
    assert!(dir.as_os_str().encode_wide().count() > 260);
    let wide = wide_path(&dir).unwrap();
    assert!(String::from_utf16_lossy(&wide).starts_with(r"\\?\"));
    let ambiguous = Path::new(r"C:\drafts").join("x".repeat(240)).join("..");
    assert_eq!(wide_path(&ambiguous.join("alias")), Err(InsecureStorage));
    create_directory(&dir).unwrap();
    let guard = directory_guard(&dir, true, true).unwrap();
    assert_private(&guard);
    let path = dir.join("draft.json");
    create_file(&path).unwrap().write_all(b"private").unwrap();
    assert_private(&read_file(&path).unwrap());
    assert_eq!(
        create_file(&dir.join("draft.json:extra")).unwrap_err(),
        InsecureStorage
    );
    assert_eq!(fs::read(path).unwrap(), b"private");
}

#[test]
fn explicit_full_access_for_the_same_trustees_is_not_inheritance() {
    let root = Scratch::new();
    let path = root.0.join("explicit.json");
    drop(create_file(&path).unwrap());
    set_acl(
        &path,
        &format!("D:ARAI(A;;FA;;;{})(A;;FA;;;SY)(A;;FA;;;BA)", user_sid()),
    );
    assert_eq!(read_file(&path).unwrap_err(), InsecureStorage);
    let security = Security::query(&inspect(&path), &User::current().unwrap()).unwrap();
    assert_eq!(security.control().unwrap() & SE_DACL_PROTECTED, 0);
    assert!(!security.acl.is_null());
    assert_eq!(unsafe { (*security.acl).AceCount }, 3);
}

#[test]
fn trusted_inheritance_is_hardened_individually_and_exclusively() {
    let root = Scratch::new();
    // SetKernelObjectSecurity needs both AR and AI to persist auto-inheritance.
    // Without it, an inherited grant can appear as an explicit ACE downstream.
    set_acl(
        &root.0,
        &format!(
            "D:ARAI(A;OICI;FA;;;{})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)",
            user_sid()
        ),
    );
    let user = User::current().unwrap();
    let parent = Security::query(&inspect(&root.0), &user).unwrap();
    assert_ne!(parent.control().unwrap() & SE_DACL_AUTO_INHERITED, 0);
    let assert_inherited = |path: &Path, directory| {
        let file = inspect(path);
        check_object(&file, directory).unwrap();
        let security = Security::query(&file, &user).unwrap();
        assert!(!security.acl.is_null());
        assert_eq!(unsafe { (*security.acl).AceCount }, 3);
        for index in 0..3 {
            let ace = unsafe { ace_bytes(security.acl, index) }.unwrap();
            assert_ne!(u32::from(ace[1]) & INHERITED_ACE, 0, "{path:?} ACE {index}");
        }
        security
            .require_trusted_inheritance(&user, directory)
            .unwrap();
    };
    let dir = root.0.join("drafts");
    create_inheriting(&dir, true);
    assert_inherited(&dir, true);
    let path = dir.join("draft.json");
    create_inheriting(&path, false);
    assert_inherited(&path, false);
    protect_directory(&dir).unwrap();
    assert_private(&inspect(&dir));
    assert_inherited(&path, false);
    let alias = dir.join("alias");
    fs::hard_link(&path, &alias).unwrap();
    assert_eq!(read_file(&path).unwrap_err(), InsecureStorage);
    assert_eq!(read_file(&alias).unwrap_err(), InsecureStorage);
    fs::remove_file(alias).unwrap();
    assert_inherited(&path, false);
    let busy = File::open(&path).unwrap();
    assert_eq!(read_file(&path).unwrap_err(), InsecureStorage);
    drop(busy);
    assert_inherited(&path, false);
    assert_private(&read_file(&path).unwrap());
    assert_private(&inspect(&path));
}

#[test]
fn profile_guard_and_cleanup_leave_legacy_acls_alone() {
    let root = Scratch::new();
    let path = root.0.join("media.bin");
    create_file(&path).unwrap();
    legacy(&path);
    legacy(&root.0);
    let profile = directory_guard(&root.0, true, false).unwrap();
    assert_legacy(&root.0);
    check_cleanup_file(&path).unwrap();
    assert_legacy(&path);
    // CreateHardLinkW needs write access to the destination directory.
    // Reacquire the read-sharing guard before exercising cleanup.
    drop(profile);
    let link = root.0.join("other");
    fs::hard_link(&path, &link).unwrap();
    let profile = directory_guard(&root.0, true, false).unwrap();
    assert_eq!(remove_file(&path), Err(InsecureStorage));
    assert_legacy(&path);
    drop(profile);
    fs::remove_file(link).unwrap();
    assert!(directory_guard(&root.0, true, true).is_err());
    assert_legacy(&root.0);
    let guard = directory_guard(&root.0, true, false).unwrap();
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    assert_legacy(&path);
    remove_file(&path).unwrap();
    assert!(!path.exists());
    drop(guard);
    remove_empty_directory(&root.0).unwrap();
    assert!(!root.0.exists());
}

#[test]
fn rejects_aliases_and_wrong_types_before_changing_security() {
    let root = Scratch::new();
    let path = root.0.join("draft.json");
    create_file(&path).unwrap();
    legacy(&path);
    assert_eq!(protect_directory(&path), Err(InsecureStorage));
    assert_eq!(read_file(&root.0).unwrap_err(), InsecureStorage);
    assert_eq!(
        create_file(&root.0.join("draft.json:extra")).unwrap_err(),
        InsecureStorage
    );
    let link = root.0.join("other");
    fs::hard_link(&path, &link).unwrap();
    assert_eq!(read_file(&link).unwrap_err(), InsecureStorage);
    assert_eq!(read_file(&path).unwrap_err(), InsecureStorage);
    assert_legacy(&path);
}

#[test]
fn rejects_reparse_points_when_symlink_privilege_is_available() {
    let root = Scratch::new();
    let path = root.0.join("draft.json");
    create_file(&path).unwrap();
    legacy(&path);
    let link = root.0.join("link");
    if let Err(error) = symlink_file(&path, &link) {
        assert_eq!(error.raw_os_error(), Some(1314)); // ERROR_PRIVILEGE_NOT_HELD
        assert!(
            std::env::var_os("CI").is_none(),
            "CI requires symlink privileges to verify reparse points: {error}"
        );
        // libtest captures eprintln! on a successful local return.
        writeln!(
            std::io::stderr(),
            "SKIP: reparse point checks require symlink privileges (Windows error 1314)"
        )
        .unwrap();
        return;
    }
    assert_eq!(read_file(&link).unwrap_err(), InsecureStorage);
    assert_legacy(&path);
    let dir = root.0.join("dir");
    create_directory(&dir).unwrap();
    legacy(&dir);
    let alias = root.0.join("alias");
    symlink_dir(&dir, &alias).unwrap();
    assert!(directory_guard(&alias, false, false).is_err());
    assert!(remove_empty_directory(&alias).is_err());
    assert_eq!(protect_directory(&alias), Err(InsecureStorage));
    assert_legacy(&dir);
}
