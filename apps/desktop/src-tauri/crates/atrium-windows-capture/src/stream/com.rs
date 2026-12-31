use super::{pair, Fault, Origin, Output, Shared};
use std::ffi::c_void;
use windows::{
    core::{implement, Ref, Result, HRESULT},
    Win32::{
        Foundation::{
            E_FAIL, E_NOTIMPL, STG_E_INVALIDFLAG, STG_E_INVALIDFUNCTION, STG_E_INVALIDPOINTER,
            STG_E_MEDIUMFULL, STG_E_REVERTED, S_FALSE, S_OK,
        },
        System::Com::{
            ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATFLAG_NONAME,
            STATFLAG_NOOPEN, STATSTG, STGC, STGM_READWRITE, STGTY_STREAM, STREAM_SEEK,
            STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
        },
    },
};

pub fn new() -> (IStream, Output) {
    let (shared, output) = pair();
    (MemoryStream { shared }.into(), output)
}

#[implement(IStream)]
struct MemoryStream {
    shared: Shared,
}

fn status(fault: Fault) -> HRESULT {
    match fault {
        Fault::Full => STG_E_MEDIUMFULL,
        Fault::InvalidSeek => STG_E_INVALIDFUNCTION,
        Fault::InvalidPointer => STG_E_INVALIDPOINTER,
        Fault::Failed => E_FAIL,
        Fault::Closed => STG_E_REVERTED,
    }
}

// The private implementation is entered through the COM vtable. As required
// by IStream, non-null caller buffers must be valid for the specified transfer
// and out parameters must be writable. No caller pointer is retained.
impl ISequentialStream_Impl for MemoryStream_Impl {
    fn Read(&self, dst: *mut c_void, count: u32, read: *mut u32) -> HRESULT {
        let result = self.shared.access(|b| {
            if count != 0 && dst.is_null() {
                return Err(Fault::InvalidPointer);
            }
            let bytes = b.read(count as usize);
            if !bytes.is_empty() {
                // SAFETY: private storage, at most count bytes, non-null destination.
                unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast(), bytes.len()) };
            }
            Ok(bytes.len() as u32)
        });
        if !read.is_null() {
            unsafe { read.write_unaligned(result.unwrap_or(0)) };
        }
        match result {
            Ok(n) if n == count => S_OK,
            Ok(_) => S_FALSE,
            Err(e) => status(e),
        }
    }

    fn Write(&self, src: *const c_void, count: u32, written: *mut u32) -> HRESULT {
        let result = self.shared.access(|b| {
            if count != 0 && src.is_null() {
                return Err(Fault::InvalidPointer);
            }
            b.write(count as usize, |dst| {
                // SAFETY: write calls us only for an accepted, nonzero count.
                unsafe { std::ptr::copy_nonoverlapping(src.cast(), dst.as_mut_ptr(), dst.len()) };
            })
        });
        if !written.is_null() {
            unsafe { written.write_unaligned(if result.is_ok() { count } else { 0 }) };
        }
        result.map_or_else(status, |()| S_OK)
    }
}

impl IStream_Impl for MemoryStream_Impl {
    fn Seek(&self, offset: i64, origin: STREAM_SEEK, position: *mut u64) -> Result<()> {
        let next = self
            .shared
            .access(|b| {
                let origin = match origin {
                    STREAM_SEEK_SET => Origin::Start,
                    STREAM_SEEK_CUR => Origin::Current,
                    STREAM_SEEK_END => Origin::End,
                    _ => return Err(Fault::InvalidSeek),
                };
                b.seek(origin, offset)
            })
            .map_err(status)?;
        if !position.is_null() {
            unsafe { position.write_unaligned(next as u64) };
        }
        Ok(())
    }

    fn SetSize(&self, size: u64) -> Result<()> {
        self.shared.access(|b| b.resize(size)).map_err(status)?;
        Ok(())
    }

    fn Stat(&self, out: *mut STATSTG, flags: &STATFLAG) -> Result<()> {
        if out.is_null() {
            return Err(STG_E_INVALIDPOINTER.into());
        }
        if flags.0 & !(STATFLAG_NONAME.0 | STATFLAG_NOOPEN.0) != 0 {
            return Err(STG_E_INVALIDFLAG.into());
        }
        let size = self.shared.access(|b| Ok(b.bytes.len())).map_err(status)?;
        // Anonymous stream: pwcsName stays null even for STATFLAG_DEFAULT.
        let stat = STATSTG {
            r#type: STGTY_STREAM.0 as u32,
            cbSize: size as u64,
            grfMode: STGM_READWRITE,
            ..Default::default()
        };
        unsafe { out.write_unaligned(stat) };
        Ok(())
    }

    fn Commit(&self, _: &STGC) -> Result<()> {
        // Direct mode: all accepted writes are already visible.
        self.shared.access(|_| Ok(())).map_err(status)?;
        Ok(())
    }

    fn CopyTo(&self, _: Ref<IStream>, _: u64, read: *mut u64, written: *mut u64) -> Result<()> {
        for out in [read, written] {
            if !out.is_null() {
                unsafe { out.write_unaligned(0) };
            }
        }
        Err(E_NOTIMPL.into())
    }
    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }
    fn Clone(&self) -> Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Error, MAX_BYTES};
    use std::ptr::{null, null_mut};
    use windows::core::Interface;
    use windows::Win32::System::Com::{ISequentialStream, STATFLAG_DEFAULT, STGC_DEFAULT};

    #[test]
    fn com_round_trip() {
        let (s, out) = new();
        let seq: ISequentialStream = s.cast().unwrap();
        let mut n = 99;
        let mut pos = 99;
        let mut stat = STATSTG::default();
        let mut bytes = [0xffu8; 4];
        unsafe {
            assert_eq!(seq.Write(null(), 0, None), S_OK);
            assert_eq!(seq.Write(b"abc".as_ptr().cast(), 3, Some(&mut n)), S_OK);
            assert_eq!(n, 3);
            s.Seek(-2, STREAM_SEEK_END, Some(&mut pos)).unwrap();
            assert_eq!(pos, 1);
            assert_eq!(s.Write(b"x".as_ptr().cast(), 1, None), S_OK);
            s.Seek(-2, STREAM_SEEK_CUR, None).unwrap();
            assert_eq!(s.Read(bytes.as_mut_ptr().cast(), 4, Some(&mut n)), S_FALSE);
            assert_eq!(n, 3);
            assert_eq!(&bytes, b"axc\xff");
            assert_eq!(s.Read(bytes.as_mut_ptr().cast(), 1, Some(&mut n)), S_FALSE);
            assert_eq!(n, 0);
            assert_eq!(s.Read(null_mut(), 0, None), S_OK);
            s.SetSize(4).unwrap();
            s.Stat(&mut stat, STATFLAG_DEFAULT).unwrap();
            assert_eq!(stat.cbSize, 4);
            assert_eq!(stat.r#type, STGTY_STREAM.0 as u32);
            assert_eq!(stat.grfMode, STGM_READWRITE);
            assert!(stat.pwcsName.is_null());
            s.Commit(STGC_DEFAULT).unwrap();
            assert_eq!(out.finish().unwrap(), b"axc\0");
            assert_eq!(
                seq.Write(b"x".as_ptr().cast(), 1, Some(&mut n)),
                STG_E_REVERTED
            );
            assert_eq!(n, 0);
            assert_eq!(s.SetSize(0).unwrap_err().code(), STG_E_REVERTED);
        }
    }

    #[test]
    fn com_failures() {
        let mut n = 99;
        unsafe {
            let (s, out) = new();
            assert_eq!(
                s.Stat(null_mut(), STATFLAG_NONAME).unwrap_err().code(),
                STG_E_INVALIDPOINTER
            );
            assert_eq!(
                s.Stat(&mut STATSTG::default(), STATFLAG(8))
                    .unwrap_err()
                    .code(),
                STG_E_INVALIDFLAG
            );
            assert_eq!(s.Read(null_mut(), 1, Some(&mut n)), STG_E_INVALIDPOINTER);
            assert_eq!(n, 0);
            assert_eq!(out.finish(), Err(Error::Failed));

            let (s, out) = new();
            assert_eq!(s.Write(b"a".as_ptr().cast(), 1, Some(&mut n)), S_OK);
            assert_eq!(s.Write(null(), 1, Some(&mut n)), STG_E_INVALIDPOINTER);
            assert_eq!(n, 0);
            assert_eq!(out.finish(), Err(Error::Failed));

            let (s, out) = new();
            assert_eq!(
                s.Seek(0, STREAM_SEEK(99), None).unwrap_err().code(),
                STG_E_INVALIDFUNCTION
            );
            assert_eq!(out.finish(), Err(Error::Failed));

            let (s, out) = new();
            assert_eq!(s.SetSize(u64::MAX).unwrap_err().code(), STG_E_MEDIUMFULL);
            assert_eq!(out.finish(), Err(Error::TooLarge));

            let (s, out) = new();
            s.Seek(MAX_BYTES as i64, STREAM_SEEK_SET, None).unwrap();
            assert_eq!(
                s.Write(b"x".as_ptr().cast(), 1, Some(&mut n)),
                STG_E_MEDIUMFULL
            );
            assert_eq!(n, 0);
            assert_eq!(s.Commit(STGC_DEFAULT).unwrap_err().code(), STG_E_MEDIUMFULL);
            assert_eq!(out.finish(), Err(Error::TooLarge));
        }
    }
}
