//! Reading a database file with the SQLite that comes with macOS. Elsewhere there is nothing to read.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Num(f64),
    Text(String),
    Blob(Vec<u8>),
}

#[cfg(target_os = "macos")]
mod c {
    use std::ffi::{c_char, c_int, c_void};
    pub type P = *mut c_void;
    pub const READWRITE: c_int = 2;
    pub const ROW: c_int = 100;
    pub const DONE: c_int = 101;
    #[link(name = "sqlite3")]
    extern "C" {
        pub fn sqlite3_open_v2(name: *const c_char, db: *mut P, flags: c_int, vfs: *const c_char) -> c_int;
        pub fn sqlite3_close_v2(db: P) -> c_int;
        pub fn sqlite3_errmsg(db: P) -> *const c_char;
        pub fn sqlite3_prepare_v2(db: P, sql: *const c_char, n: c_int, st: *mut P, tail: *mut *const c_char) -> c_int;
        pub fn sqlite3_step(st: P) -> c_int;
        pub fn sqlite3_finalize(st: P) -> c_int;
        pub fn sqlite3_column_count(st: P) -> c_int;
        pub fn sqlite3_column_type(st: P, i: c_int) -> c_int;
        pub fn sqlite3_column_int64(st: P, i: c_int) -> i64;
        pub fn sqlite3_column_double(st: P, i: c_int) -> f64;
        pub fn sqlite3_column_blob(st: P, i: c_int) -> *const u8;
        pub fn sqlite3_column_bytes(st: P, i: c_int) -> c_int;
    }
}

/// An open database. Only for copies: SQLite may write next to the file it opens.
#[cfg(target_os = "macos")]
pub struct Db(c::P);
#[cfg(target_os = "macos")]
impl Db {
    pub fn open(p: &Path) -> Result<Db, String> {
        let name = std::ffi::CString::new(p.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let mut db = std::ptr::null_mut();
        // SAFETY: the name ends in a zero and outlives the call; the handle is closed in drop, also after a failure
        let r = unsafe { c::sqlite3_open_v2(name.as_ptr(), &mut db, c::READWRITE, std::ptr::null()) };
        let db = Db(db);
        if r == 0 { Ok(db) } else { Err(db.said()) }
    }
    fn said(&self) -> String {
        if self.0.is_null() {
            return "out of memory".into();
        }
        // SAFETY: the handle is open, and the text is copied before the next call
        unsafe { std::ffi::CStr::from_ptr(c::sqlite3_errmsg(self.0)) }.to_string_lossy().into()
    }
    pub fn ask(&self, sql: &str) -> Result<Vec<Vec<Cell>>, String> {
        let q = std::ffi::CString::new(sql).map_err(|e| e.to_string())?;
        let mut st = std::ptr::null_mut();
        // SAFETY: the statement is used on this thread only and finalized below; text and blobs are copied before the next step
        unsafe {
            if c::sqlite3_prepare_v2(self.0, q.as_ptr(), -1, &mut st, std::ptr::null_mut()) != 0 {
                return Err(self.said());
            }
            let n = c::sqlite3_column_count(st);
            let mut out = vec![];
            let end = loop {
                let r = c::sqlite3_step(st);
                if r != c::ROW {
                    break r;
                }
                let bytes = |i| {
                    let p = c::sqlite3_column_blob(st, i);
                    if p.is_null() { vec![] } else { std::slice::from_raw_parts(p, c::sqlite3_column_bytes(st, i).max(0) as usize).to_vec() }
                };
                out.push(
                    (0..n)
                        .map(|i| match c::sqlite3_column_type(st, i) {
                            1 => Cell::Int(c::sqlite3_column_int64(st, i)),
                            2 => Cell::Num(c::sqlite3_column_double(st, i)),
                            3 => Cell::Text(String::from_utf8_lossy(&bytes(i)).into()),
                            4 => Cell::Blob(bytes(i)),
                            _ => Cell::Null,
                        })
                        .collect(),
                );
            };
            let said = self.said();
            c::sqlite3_finalize(st);
            if end == c::DONE { Ok(out) } else { Err(said) }
        }
    }
}
#[cfg(target_os = "macos")]
impl Drop for Db {
    fn drop(&mut self) {
        // SAFETY: closed once; closing nothing is allowed
        unsafe { c::sqlite3_close_v2(self.0) };
    }
}

#[cfg(not(target_os = "macos"))]
pub struct Db;
#[cfg(not(target_os = "macos"))]
impl Db {
    pub fn open(_: &Path) -> Result<Db, String> {
        Err("no SQLite here".into())
    }
    pub fn ask(&self, _: &str) -> Result<Vec<Vec<Cell>>, String> {
        Err("no SQLite here".into())
    }
}
