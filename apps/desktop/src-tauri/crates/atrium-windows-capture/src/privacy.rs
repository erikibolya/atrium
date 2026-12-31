//! Handle-scoped protection of individual draft objects. The caller must
//! establish a trusted parent chain: OPEN_REPARSE_POINT covers the leaf only.
#![cfg(windows)]

use crate::Error::{self, InsecureStorage};
use std::fs::File;
use std::os::windows::{
    ffi::OsStrExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use std::path::{Component, Path, Prefix};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{LocalFree, ERROR_SUCCESS, INVALID_HANDLE_VALUE},
    Security::{
        AddAccessAllowedAce, AddAccessAllowedAceEx,
        Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
        CreateWellKnownSid, EqualSid, GetAce, GetSecurityDescriptorControl, GetTokenInformation,
        InitializeAcl, InitializeSecurityDescriptor, IsValidAcl, IsValidSid,
        SetKernelObjectSecurity, SetSecurityDescriptorControl, SetSecurityDescriptorDacl,
        SetSecurityDescriptorOwner, TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid,
        ACE_HEADER, ACL, ACL_REVISION, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION,
        INHERITED_ACE, OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
        SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{
        CreateDirectoryW, CreateFileW, FileDispositionInfo, GetFileInformationByHandle,
        GetFileType, SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, CREATE_NEW, DELETE,
        FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FILE_TYPE_DISK, OPEN_EXISTING,
        READ_CONTROL, WRITE_DAC,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

pub fn protect_directory(path: &Path) -> Result<(), Error> {
    open(path, Operation::Directory, false).map(drop)
}

/// Keep each component open without delete sharing while resolving descendants.
/// System ancestors have unrelated owners; app data is owned but its ACL is
/// managed by the profile. Only private draft directories may be hardened.
pub fn directory_guard(path: &Path, owned: bool, protect: bool) -> Result<File, Error> {
    let operation = match (owned, protect) {
        (true, true) => {
            // A migration may have needed an exclusive handle. Release it
            // before enumeration, then verify the shared guard independently.
            protect_directory(path)?;
            Operation::PrivateDirectory
        }
        (true, false) => Operation::OwnedDirectory,
        (false, false) => Operation::Ancestor,
        _ => return Err(InsecureStorage),
    };
    open(path, operation, false)
}

pub fn check_cleanup_file(path: &Path) -> Result<(), Error> {
    open(path, Operation::Inspect, false).map(drop)
}

pub fn check_delete(path: &Path) -> Result<(), Error> {
    open(path, Operation::Delete, false).map(drop)
}

/// Never change a scratch object's ACL. Delete through the exact handle on
/// which owner, type, reparse attributes and link count were checked.
pub fn remove_file(path: &Path) -> Result<(), Error> {
    mark_deleted(open(path, Operation::Delete, false)?)
}

pub fn remove_empty_directory(path: &Path) -> Result<(), Error> {
    mark_deleted(open(path, Operation::DeleteDirectory, false)?)
}

fn mark_deleted(file: File) -> Result<(), Error> {
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the live DELETE handle and fixed-size input span the call.
    unsafe {
        require(
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                size_of_val(&disposition) as u32,
            ) != 0,
        )
    }
}

pub fn create_file(path: &Path) -> Result<File, Error> {
    open(path, Operation::Create, true)
}

pub fn read_file(path: &Path) -> Result<File, Error> {
    open(path, Operation::Read, false)
}

#[derive(Clone, Copy)]
enum Operation {
    Ancestor,
    OwnedDirectory,
    PrivateDirectory,
    Inspect,
    Delete,
    DeleteDirectory,
    Directory,
    Create,
    Read,
}

fn require(ok: bool) -> Result<(), Error> {
    ok.then_some(()).ok_or(InsecureStorage)
}

// TOKEN_USER contains a pointer back into its own buffer. Keep the allocation
// stable and pointer-aligned until the descriptor and all checks are done.
struct User(Box<[usize]>);

impl User {
    fn current() -> Result<Self, Error> {
        let mut raw = null_mut();
        let bytes = size_of::<TOKEN_USER>() + SECURITY_MAX_SID_SIZE as usize;
        let mut buffer = vec![0usize; bytes.div_ceil(size_of::<usize>())].into_boxed_slice();
        // SAFETY: the successful call transfers one token handle; the writable
        // buffer spans at least `bytes` and is retained on success.
        unsafe {
            require(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) != 0)?;
            let token = OwnedHandle::from_raw_handle(raw);
            let mut used = 0;
            require(
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    buffer.as_mut_ptr().cast(),
                    bytes as u32,
                    &mut used,
                ) != 0,
            )?;
        }
        Ok(Self(buffer))
    }

    fn sid(&self) -> PSID {
        // SAFETY: only constructed by a successful TokenUser query.
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}

fn wide_path(path: &Path) -> Result<Vec<u16>, Error> {
    // Alternate data streams share the base object's security descriptor.
    require(path.file_name().is_some() && !path.components().any(|c| {
        matches!(c, Component::Normal(name) if name.encode_wide().any(|v| v == b':' as u16))
    }))?;
    let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
    require(!name.contains(&0))?;
    // Account hashes plus staging and temporary names can exceed MAX_PATH.
    // Unlike std::fs, raw Win32 calls don't supply an extended path prefix.
    // Only prefix already-normalized absolute drive paths: verbatim parsing
    // must not change which components the directory guards checked.
    if name.len() >= 248
        && path.is_absolute()
        && matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
    {
        let normalized: std::path::PathBuf = path.components().collect();
        require(normalized.as_os_str() == path.as_os_str())?;
        require(path.components().all(|c| match c {
            Component::Prefix(_) | Component::RootDir => true,
            Component::Normal(part) => !matches!(part.encode_wide().last(), Some(32 | 46)),
            _ => false,
        }))?;
        name.splice(..0, r"\\?\".encode_utf16());
    }
    name.push(0);
    Ok(name)
}

// The descriptor borrows both the DWORD-aligned ACL and the token SID.
fn initialize_private(
    user: &User,
    descriptor: &mut SECURITY_DESCRIPTOR,
    storage: &mut [u32; 32],
) -> Result<(), Error> {
    let sd: PSECURITY_DESCRIPTOR = (descriptor as *mut SECURITY_DESCRIPTOR).cast();
    let capacity = size_of_val(storage) as u32;
    let acl = storage.as_mut_ptr().cast::<ACL>();
    // SAFETY: descriptor borrows the live ACL and token SID for this call.
    // AddAccessAllowedAce sets no inheritance flags.
    unsafe {
        require(InitializeAcl(acl, capacity, ACL_REVISION) != 0)?;
        require(AddAccessAllowedAce(acl, ACL_REVISION, FILE_ALL_ACCESS, user.sid()) != 0)?;
        require(InitializeSecurityDescriptor(sd, 1) != 0)?;
        require(SetSecurityDescriptorOwner(sd, user.sid(), 0) != 0)?;
        require(SetSecurityDescriptorDacl(sd, 1, acl, 0) != 0)?;
        require(SetSecurityDescriptorControl(sd, SE_DACL_PROTECTED, SE_DACL_PROTECTED) != 0)?;
    }
    Ok(())
}

fn attributes(descriptor: &mut SECURITY_DESCRIPTOR) -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: (descriptor as *mut SECURITY_DESCRIPTOR).cast(),
        bInheritHandle: 0,
    }
}

/// Never expose a newly created directory to the parent's inherited ACL.
/// The caller opens and checks the directory guard before using the path.
pub fn create_directory(path: &Path) -> Result<(), Error> {
    let name = wide_path(path)?;
    let user = User::current()?;
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let mut storage = [0u32; 32];
    initialize_private(&user, &mut descriptor, &mut storage)?;
    // SAFETY: name is terminated; descriptor, ACL and SID outlive the call.
    unsafe { require(CreateDirectoryW(name.as_ptr(), &attributes(&mut descriptor)) != 0) }
}

fn open(path: &Path, operation: Operation, exclusive: bool) -> Result<File, Error> {
    let name = wide_path(path)?;
    let user = User::current()?;
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let mut storage = [0u32; 32];
    initialize_private(&user, &mut descriptor, &mut storage)?;
    let acl = descriptor.Dacl;
    let attributes = attributes(&mut descriptor);
    let (access, disposition, flags, security) = match operation {
        Operation::Ancestor => (
            FILE_TRAVERSE,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null(),
        ),
        Operation::OwnedDirectory | Operation::PrivateDirectory | Operation::Directory => (
            FILE_LIST_DIRECTORY,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null(),
        ),
        Operation::Read => (FILE_GENERIC_READ, OPEN_EXISTING, 0, null()),
        Operation::Inspect => (0, OPEN_EXISTING, 0, null()),
        Operation::Delete => (DELETE, OPEN_EXISTING, 0, null()),
        Operation::DeleteDirectory => (DELETE, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null()),
        Operation::Create => (FILE_GENERIC_WRITE, CREATE_NEW, 0, &attributes as *const _),
    };
    // Independent readers can share an already-private object. Re-open
    // exclusively and revalidate the handle before any ACL change.
    let update = exclusive && !matches!(operation, Operation::Create);
    let control = if matches!(operation, Operation::Ancestor) {
        0
    } else {
        READ_CONTROL
    };
    // Attribute-only handles don't participate in delete sharing checks.
    let share = if exclusive {
        0
    } else if matches!(operation, Operation::Ancestor | Operation::PrivateDirectory) {
        // A rename opens the destination directory for FILE_ADD_FILE or
        // FILE_ADD_SUBDIRECTORY. Allow that open under the verified user-only
        // DACL while still denying delete sharing on the directory itself.
        // Profile, migration, cleanup and file handles remain restrictive.
        FILE_SHARE_READ | FILE_SHARE_WRITE
    } else {
        FILE_SHARE_READ
    };
    // SAFETY: terminated path, live security attributes, no template.
    let file = unsafe {
        let handle = CreateFileW(
            name.as_ptr(),
            access | control | FILE_READ_ATTRIBUTES | if update { WRITE_DAC } else { 0 },
            share,
            security,
            disposition,
            flags | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        );
        require(handle != INVALID_HANDLE_VALUE)?;
        File::from_raw_handle(handle)
    };
    let directory = matches!(
        operation,
        Operation::Ancestor
            | Operation::OwnedDirectory
            | Operation::PrivateDirectory
            | Operation::DeleteDirectory
            | Operation::Directory
    );
    check_object(&file, directory)?;
    if matches!(operation, Operation::Ancestor) {
        return Ok(file);
    }
    let current = Security::query(&file, &user)?;
    if matches!(
        operation,
        Operation::OwnedDirectory
            | Operation::Inspect
            | Operation::Delete
            | Operation::DeleteDirectory
    ) {
        return Ok(file);
    }
    // SAFETY: the expected ACL was initialized above and remains live.
    let expected = unsafe { single_ace(acl) }?;
    if !current.matches(expected)? {
        // Newly created objects must have been private from the first open.
        require(matches!(operation, Operation::Read | Operation::Directory))?;
        // Share mode cannot revoke an outstanding WRITE_DAC handle. Never
        // adopt a broad ACL, even on the first (non-exclusive) lookup.
        current.require_trusted_inheritance(&user, directory)?;
        if !exclusive {
            drop(file);
            return open(path, operation, true);
        }
        // SAFETY: apply only the DACL to this validated handle. Unlike
        // SetSecurityInfo this does not walk and rewrite child objects.
        unsafe {
            require(
                SetKernelObjectSecurity(
                    file.as_raw_handle(),
                    DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                    attributes.lpSecurityDescriptor,
                ) != 0,
            )?;
        }
        require(Security::query(&file, &user)?.matches(expected)?)?;
    }
    check_object(&file, directory)?;
    Ok(file)
}

fn check_object(file: &File, directory: bool) -> Result<(), Error> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: borrowed live file and writable fixed-size output.
    unsafe {
        require(GetFileType(file.as_raw_handle()) == FILE_TYPE_DISK)?;
        require(GetFileInformationByHandle(file.as_raw_handle(), &mut info) != 0)?;
    }
    require(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) == directory
            && (directory || info.nNumberOfLinks == 1),
    )
}

struct Security {
    descriptor: PSECURITY_DESCRIPTOR,
    acl: *mut ACL,
}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: GetSecurityInfo returns one LocalFree allocation, including ACL.
        unsafe {
            LocalFree(self.descriptor);
        }
    }
}

impl Security {
    fn query(file: &File, user: &User) -> Result<Self, Error> {
        let mut owner = null_mut();
        let mut descriptor = null_mut();
        let mut acl = null_mut();
        // SAFETY: outputs point into the returned descriptor, owned by result.
        unsafe {
            require(
                GetSecurityInfo(
                    file.as_raw_handle(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &mut owner,
                    null_mut(),
                    &mut acl,
                    null_mut(),
                    &mut descriptor,
                ) == ERROR_SUCCESS,
            )?;
            let result = Self { descriptor, acl };
            require(
                !descriptor.is_null()
                    && !owner.is_null()
                    && IsValidSid(owner) != 0
                    && EqualSid(owner, user.sid()) != 0,
            )?;
            Ok(result)
        }
    }

    fn control(&self) -> Result<u16, Error> {
        let mut control = 0;
        let mut revision = 0;
        // SAFETY: descriptor owns the ACL for the duration of this comparison.
        unsafe {
            require(
                GetSecurityDescriptorControl(self.descriptor, &mut control, &mut revision) != 0,
            )?;
        }
        Ok(control)
    }

    fn matches(&self, expected: &[u8]) -> Result<bool, Error> {
        // SAFETY: the ACL belongs to this live security descriptor.
        unsafe {
            if self.control()? & SE_DACL_PROTECTED == 0
                || self.acl.is_null()
                || (*self.acl).AceCount != 1
            {
                return Ok(false);
            }
            Ok(single_ace(self.acl)? == expected)
        }
    }

    fn require_trusted_inheritance(&self, user: &User, directory: bool) -> Result<(), Error> {
        require(self.control()? & SE_DACL_PROTECTED == 0 && !self.acl.is_null())?;
        // Compare whole ACEs generated by Windows. No casts of untrusted
        // ACE payloads to SIDs; deny, callback and object ACEs cannot match.
        let flags = if directory {
            INHERITED_ACE | OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
        } else {
            INHERITED_ACE
        };
        let mut system = [0u32; 32];
        let mut admins = [0u32; 32];
        let mut seen = [false; 3];
        // SAFETY: returned ACL lives with self. Both aligned SID buffers
        // outlive every AddAccessAllowedAceEx (which copies the SID).
        unsafe {
            require(IsValidAcl(self.acl) != 0 && (*self.acl).AclRevision as u32 == ACL_REVISION)?;
            let count = (*self.acl).AceCount as usize;
            require((1..=seen.len()).contains(&count))?;
            for (kind, buffer) in [
                (WinLocalSystemSid, &mut system),
                (WinBuiltinAdministratorsSid, &mut admins),
            ] {
                let mut size = size_of_val(buffer) as u32;
                require(
                    CreateWellKnownSid(kind, null_mut(), buffer.as_mut_ptr().cast(), &mut size)
                        != 0,
                )?;
            }
            let allowed = [
                user.sid(),
                system.as_mut_ptr().cast(),
                admins.as_mut_ptr().cast(),
            ];
            for index in 0..count {
                let actual = ace_bytes(self.acl, index as u32)?;
                let mut matched = false;
                for (slot, sid) in allowed.iter().enumerate() {
                    let mut storage = [0u32; 32];
                    let acl = storage.as_mut_ptr().cast::<ACL>();
                    require(InitializeAcl(acl, size_of_val(&storage) as u32, ACL_REVISION) != 0)?;
                    require(
                        AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, *sid) != 0,
                    )?;
                    if actual == single_ace(acl)? {
                        require(!seen[slot])?;
                        seen[slot] = true;
                        matched = true;
                        break;
                    }
                }
                require(matched)?;
            }
        }
        require(seen[0])
    }
}

// SAFETY: caller keeps the backing ACL allocation alive for the returned slice.
unsafe fn single_ace<'a>(acl: *mut ACL) -> Result<&'a [u8], Error> {
    unsafe {
        require(!acl.is_null() && IsValidAcl(acl) != 0 && (*acl).AceCount == 1)?;
        ace_bytes(acl, 0)
    }
}

// SAFETY: caller validates the ACL and keeps it alive for the returned slice.
unsafe fn ace_bytes<'a>(acl: *mut ACL, index: u32) -> Result<&'a [u8], Error> {
    let mut ace = null_mut();
    unsafe {
        require(GetAce(acl, index, &mut ace) != 0)?;
        let length = (*ace.cast::<ACE_HEADER>()).AceSize as usize;
        Ok(std::slice::from_raw_parts(ace.cast(), length))
    }
}

#[cfg(test)]
mod tests;
