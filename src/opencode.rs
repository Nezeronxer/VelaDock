//! Read aggregate counters from a user-selected OpenCode database via the system SQLite library.
use crate::feeds::Card;
use crate::i18n::tr;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr,
};
// WinSQLite uses stdcall on 32-bit Windows, including for the query callback.
type Open = unsafe extern "system" fn(*const c_char, *mut *mut c_void, i32, *const c_char) -> i32;
type Row = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_char, *mut *mut c_char) -> i32;
type Exec = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    Option<Row>,
    *mut c_void,
    *mut *mut c_char,
) -> i32;
type Close = unsafe extern "system" fn(*mut c_void) -> i32;
struct Sql {
    open: Open,
    exec: Exec,
    close: Close,
}

#[cfg(windows)]
fn library() -> Option<&'static Sql> {
    use windows::{
        Win32::System::LibraryLoader::*,
        core::{s, w},
    };
    static API: std::sync::OnceLock<Option<Sql>> = std::sync::OnceLock::new();
    API.get_or_init(|| unsafe {
        let dll = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        Some(Sql {
            open: std::mem::transmute::<unsafe extern "system" fn() -> isize, Open>(
                GetProcAddress(dll, s!("sqlite3_open_v2"))?,
            ),
            exec: std::mem::transmute::<unsafe extern "system" fn() -> isize, Exec>(
                GetProcAddress(dll, s!("sqlite3_exec"))?,
            ),
            close: std::mem::transmute::<unsafe extern "system" fn() -> isize, Close>(
                GetProcAddress(dll, s!("sqlite3_close"))?,
            ),
        })
    })
    .as_ref()
}

#[cfg(all(test, not(windows)))]
fn library() -> Option<&'static Sql> {
    #[link(name = "sqlite3")]
    unsafe extern "system" {
        fn sqlite3_open_v2(
            p: *const c_char,
            db: *mut *mut c_void,
            flags: i32,
            vfs: *const c_char,
        ) -> i32;
        fn sqlite3_exec(
            db: *mut c_void,
            s: *const c_char,
            cb: Option<Row>,
            arg: *mut c_void,
            error: *mut *mut c_char,
        ) -> i32;
        fn sqlite3_close(db: *mut c_void) -> i32;
    }
    Some(&Sql {
        open: sqlite3_open_v2,
        exec: sqlite3_exec,
        close: sqlite3_close,
    })
}

const QUERY: &str = r#"
WITH usage AS (
 SELECT session_id, time_created,
 coalesce(json_extract(data,'$.modelID'),json_extract(data,'$.model.id'),'?') AS model,
 coalesce(json_extract(data,'$.tokens.total'),
        coalesce(json_extract(data,'$.tokens.input'),0)+coalesce(json_extract(data,'$.tokens.output'),0)
       +coalesce(json_extract(data,'$.tokens.reasoning'),0)+coalesce(json_extract(data,'$.tokens.cache.read'),0)
       +coalesce(json_extract(data,'$.tokens.cache.write'),0)) AS n
 FROM session_message WHERE type='assistant' AND json_valid(data)
),
week AS (SELECT * FROM usage WHERE time_created>=1000*CAST(strftime('%s','now','-7 days') AS INTEGER))
SELECT (SELECT sum(n) FROM usage WHERE session_id=(SELECT session_id FROM usage ORDER BY time_created DESC LIMIT 1)),
       (SELECT sum(n) FROM week),
       (SELECT model FROM week GROUP BY model ORDER BY sum(n) DESC LIMIT 1)
"#;
#[derive(Default)]
struct Totals {
    session: Option<u64>,
    week: u64,
    model: String,
}
unsafe extern "system" fn read_row(
    out: *mut c_void,
    cols: i32,
    vals: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    if cols != 3 || out.is_null() || vals.is_null() {
        return 1;
    }
    let totals = unsafe { &mut *out.cast::<Totals>() };
    let value = |i| unsafe {
        let p = *vals.add(i);
        if p.is_null() {
            return None;
        }
        CStr::from_ptr(p).to_str().ok()
    };
    totals.session = value(0).and_then(|s| s.parse().ok());
    totals.week = value(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    totals.model = value(2).unwrap_or("").chars().take(96).collect();
    0
}

pub fn read(path: &str, plan: bool) -> Result<Card, String> {
    let dll = library().ok_or(tr("В Windows нет системной SQLite"))?;
    let name = CString::new(path).map_err(|_| tr("Путь к opencode.db"))?;
    let mut db = ptr::null_mut();
    let mut totals = Totals::default();
    // SQLITE_OPEN_READONLY. No query text or path is taken from the database.
    let status = unsafe { (dll.open)(name.as_ptr(), &mut db, 1, ptr::null()) };
    let mut ok = false;
    if status == 0 {
        for query in [
            QUERY.to_owned(),
            QUERY.replace(
                "session_message WHERE type",
                "message WHERE json_extract(data,'$.role')",
            ),
        ] {
            let q = CString::new(query).expect("static SQL");
            if unsafe {
                (dll.exec)(
                    db,
                    q.as_ptr(),
                    Some(read_row),
                    ptr::from_mut(&mut totals).cast(),
                    ptr::null_mut(),
                )
            } == 0
                && totals.session.is_some()
            {
                ok = true;
                break;
            }
        }
    }
    if !db.is_null() {
        unsafe {
            (dll.close)(db);
        }
    }
    if !ok {
        return Err(tr("Нет счётчиков OpenCode или база недоступна").into());
    }
    let session = totals.session.unwrap_or_default();
    let mut card = Card::new(
        "OpenCode",
        crate::local_format!(
            "{} ток.",
            "{} tokens",
            if plan { totals.week } else { session }
        ),
    );
    card.rows = vec![
        crate::local_format!("Последняя сессия   {session}", "Latest session   {session}"),
        crate::local_format!("7 дней   {}", "7 days   {}", totals.week),
    ];
    if !totals.model.is_empty() {
        card.rows.push(crate::local_format!(
            "Чаще всего   {}",
            "Most used   {}",
            totals.model
        ));
    }
    Ok(card)
}

#[cfg(test)]
#[test]
fn both_schemas() {
    let dll = library().unwrap();
    for (table, kind) in [("session_message", ",type"), ("message", "")] {
        let dir = std::env::temp_dir().join(format!("vela-sql-{}-{table}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let p = dir.join("test.db");
        let path = p.to_str().unwrap();
        let name = CString::new(path).unwrap();
        let mut db = ptr::null_mut();
        let role = if kind.is_empty() { "" } else { ",'assistant'" };
        let data = r#"{"role":"assistant","model":{"id":"test"},"tokens":{"input":1,"output":2,"cache":{"read":3}}}"#;
        let sql=CString::new(format!("CREATE TABLE {table} (data,time_created,session_id{kind}); INSERT INTO {table} VALUES ('{data}',1000*strftime('%s','now'),'new'{role}),('{data}',1000*strftime('%s','now')-10,'old'{role});")).unwrap();
        unsafe {
            assert_eq!((dll.open)(name.as_ptr(), &mut db, 6, ptr::null()), 0);
            assert_eq!(
                (dll.exec)(db, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut()),
                0
            );
            (dll.close)(db);
        }
        assert_eq!(read(path, false).unwrap().value, "6 ток.");
        assert_eq!(read(path, true).unwrap().value, "12 ток.");
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
