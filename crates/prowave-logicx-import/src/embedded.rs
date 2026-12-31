//! What `ProjectData` holds in plain sight: binary plists, JSON documents and references to
//! files, carved out of the chunk store without understanding the chunks around them.
//!
//! - **Binary plists** (`bplist00`) have no length in front of them. One is cut out by finding
//!   the first end at which its 32-byte trailer is consistent with its own size, so a stray
//!   `bplist00` in sample data is passed over. Most are `NSKeyedArchiver` graphs (the Smart
//!   Controls and parameter mappings); the plain ones carry file references.
//! - **JSON documents** start with `{"cst":` (a channel strip's state). Each is matched brace for
//!   brace, with strings and escapes respected, and kept only if it parses.
//! - **File references** are plain plists with `CFilePathStorage_RelativePath` (a path inside the
//!   project's or Logic's content, such as a sample of a drum kit) and `CSFPS_FileIndex`, or a
//!   `CFileRef_Bookmark` (an Apple bookmark, kept only as a length: it is not decoded).
//!
//! The project is untrusted input. The scan is bounded: one plist may span at most
//! [`MAX_BPLIST_BYTES`], one JSON document at most [`MAX_JSON_BYTES`], and the whole scan does at
//! most [`MAX_WORK`] steps, after which it stops and says it did not finish. Nothing indexes
//! past the end of the data.
//!
//! The method of the prototype's `logic_binary.rs`, which found these in the 38 projects it
//! was given; here with the work bounds, no panics, and the file references kept in the order
//! they were found.

use plist::Value;

/// The magic of a binary plist.
const BPLIST_MAGIC: &[u8; 8] = b"bplist00";
/// The start of the JSON documents of a channel strip.
const JSON_MARKER: &[u8] = b"{\"cst\":";
/// The longest span one plist may have (the largest seen was 66 KB).
pub const MAX_BPLIST_BYTES: usize = 8 * 1024 * 1024;
/// The longest JSON document kept (the ones seen are under 2 KB).
pub const MAX_JSON_BYTES: usize = 1024 * 1024;
/// The most steps of looking for ends and braces that the whole scan may take.
pub const MAX_WORK: u64 = 64 * 1024 * 1024;
/// The smallest binary plist: the header, one object and the trailer.
const MIN_BPLIST: usize = 8 + 1 + 32;

/// A reference to a file that a project holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    /// Where the reference is in `ProjectData`.
    pub offset: usize,
    /// `CFilePathStorage_RelativePath`: a path as Logic stores it (it starts with
    /// `LOGIC_CONTENT/` for a file of Logic's own library).
    pub path: Option<String>,
    /// `CSFPS_FileIndex`, when it is there.
    pub index: Option<u64>,
    /// The size of the `CFileRef_Bookmark`, when there is one. It is not decoded.
    pub bookmark_bytes: Option<usize>,
}

/// One JSON document of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonDocument {
    pub offset: usize,
    pub bytes: usize,
    /// The top-level keys, sorted.
    pub keys: Vec<String>,
}

/// What the scan found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Embedded {
    /// The binary plists carved and parsed, and how many of them are `NSKeyedArchiver` graphs.
    pub plists: usize,
    pub keyed_archives: usize,
    pub json_documents: Vec<JsonDocument>,
    /// The references to files, in the order found.
    pub file_refs: Vec<FileRef>,
    /// The scan hit its bound on work before the end of the data: what it found is partial.
    pub incomplete: bool,
}

impl Embedded {
    /// The paths the project refers to, each once, in the order they were found.
    pub fn paths(&self) -> Vec<&str> {
        let mut seen: Vec<&str> = Vec::new();
        for path in self.file_refs.iter().filter_map(|r| r.path.as_deref()) {
            if !seen.contains(&path) {
                seen.push(path);
            }
        }
        seen
    }
}

/// The first place at or after `from` where `needle` is in `data`.
fn find(data: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = *needle.first()?;
    let mut at = from;
    while at < data.len() {
        let skip = data.get(at..)?.iter().position(|b| *b == first)?;
        at += skip;
        if data.get(at..at + needle.len())? == needle {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The length of the binary plist that starts at `start`, found as the first end whose
/// trailer fits it. `work` counts the ends tried.
fn carve(data: &[u8], start: usize, work: &mut u64) -> Option<usize> {
    if data.get(start..start + BPLIST_MAGIC.len())? != BPLIST_MAGIC {
        return None;
    }
    let limit = data.len().min(start.saturating_add(MAX_BPLIST_BYTES));
    let mut end = start + MIN_BPLIST;
    while end <= limit {
        if *work >= MAX_WORK {
            return None;
        }
        *work += 1;
        if trailer_fits(data.get(start..end)?) {
            return Some(end - start);
        }
        end += 1;
    }
    None
}

/// Whether the last 32 bytes of `slice` say that `slice` is a whole binary plist: a sensible
/// size of offsets, a top object among the objects, an offset table that ends where the
/// trailer begins, and every offset inside the objects.
fn trailer_fits(slice: &[u8]) -> bool {
    let Some(trailer) = slice.len().checked_sub(32).and_then(|at| slice.get(at..)) else {
        return false;
    };
    let be = |from: usize| {
        trailer
            .get(from..from + 8)
            .and_then(|b| <[u8; 8]>::try_from(b).ok())
            .map(u64::from_be_bytes)
    };
    let (Some(count), Some(top), Some(table)) = (be(8), be(16), be(24)) else {
        return false;
    };
    let size = usize::from(trailer.get(6).copied().unwrap_or(0));
    if !(1..=8).contains(&size) || count == 0 || top >= count {
        return false;
    }
    let table_end = count
        .checked_mul(size as u64)
        .and_then(|t| t.checked_add(table))
        .and_then(|t| t.checked_add(32));
    if table_end != Some(slice.len() as u64) {
        return false;
    }
    let (Ok(table), Ok(count)) = (usize::try_from(table), usize::try_from(count)) else {
        return false;
    };
    let Some(entries) = slice.get(table..table + count * size) else {
        return false;
    };
    // Every offset points into the object area, which ends where the table begins.
    entries
        .chunks_exact(size)
        .all(|e| e.iter().fold(0u64, |v, b| (v << 8) | u64::from(*b)) < table as u64)
}

/// The end of the JSON object that starts at `start`, with strings and escapes respected.
fn json_end(data: &[u8], start: usize, work: &mut u64) -> Option<usize> {
    let limit = data.len().min(start.saturating_add(MAX_JSON_BYTES));
    let (mut depth, mut in_string, mut escaped) = (0i32, false, false);
    for at in start..limit {
        *work += 1;
        let b = *data.get(at)?;
        if in_string {
            match b {
                b'\\' if !escaped => escaped = true,
                b'"' if !escaped => in_string = false,
                _ => escaped = false,
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// A file reference in a plain plist, when it holds one.
fn file_ref(offset: usize, value: &Value) -> Option<FileRef> {
    let dict = value.as_dictionary()?;
    let path = dict
        .get("CFilePathStorage_RelativePath")
        .and_then(Value::as_string)
        .map(str::to_string);
    let bookmark_bytes = dict
        .get("CFileRef_Bookmark")
        .and_then(Value::as_data)
        .map(<[u8]>::len);
    if path.is_none() && bookmark_bytes.is_none() {
        return None;
    }
    Some(FileRef {
        offset,
        path,
        index: dict
            .get("CSFPS_FileIndex")
            .and_then(Value::as_unsigned_integer),
        bookmark_bytes,
    })
}

/// Carves the binary plists, the JSON documents and the file references out of `data`.
pub fn scan(data: &[u8]) -> Embedded {
    let mut out = Embedded::default();
    let mut work = 0u64;
    let mut at = 0usize;
    while let Some(start) = find(data, BPLIST_MAGIC, at) {
        let Some(len) = carve(data, start, &mut work) else {
            if work >= MAX_WORK {
                out.incomplete = true;
                break;
            }
            at = start + BPLIST_MAGIC.len();
            continue;
        };
        let parsed = data
            .get(start..start + len)
            .and_then(|bytes| plist::from_bytes::<Value>(bytes).ok());
        if let Some(value) = parsed {
            out.plists += 1;
            let keyed = value
                .as_dictionary()
                .is_some_and(|d| d.contains_key("$objects"));
            if keyed {
                out.keyed_archives += 1;
            } else if let Some(reference) = file_ref(start, &value) {
                out.file_refs.push(reference);
            }
        }
        at = start + len;
    }
    let mut at = 0usize;
    while let Some(start) = find(data, JSON_MARKER, at) {
        if work >= MAX_WORK {
            out.incomplete = true;
            break;
        }
        match json_end(data, start, &mut work) {
            Some(end) => {
                let document = data.get(start..end).and_then(json_keys);
                if let Some(keys) = document {
                    out.json_documents.push(JsonDocument {
                        offset: start,
                        bytes: end - start,
                        keys,
                    });
                }
                at = end;
            }
            None => at = start + JSON_MARKER.len(),
        }
    }
    out
}

/// The sorted top-level keys of the JSON object in `bytes`, when it parses as one.
fn json_keys(bytes: &[u8]) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let mut keys: Vec<String> = value.as_object()?.keys().cloned().collect();
    keys.sort();
    Some(keys)
}
