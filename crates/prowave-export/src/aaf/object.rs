//! The "stored format" of AAF objects in a compound file (AAF Stored Format Specification): each
//! object is a storage with a `properties` stream; the objects it owns are storages inside it.
use super::cfb::{ClassId, Compound, Placed};
use std::io::{self, Seek, Write};

const DATA: u16 = 0x82;
const DATA_STREAM: u16 = 0x42;
const STRONG: u16 = 0x22;
const STRONG_VECTOR: u16 = 0x32;
const STRONG_SET: u16 = 0x3A;
const WEAK: u16 = 0x02;

pub(super) enum Value {
    Data(Vec<u8>),
    /// A stream of this name, its bytes already in the file.
    Stream(&'static str, Placed),
    /// An owned object, in a storage of this name.
    Strong(&'static str, Box<Object>),
    /// Owned objects in order.
    Vector(&'static str, Vec<Object>),
    /// Owned objects found by a key: the property that holds it, and each object's key.
    Set(&'static str, u16, Vec<(Vec<u8>, Object)>),
    /// A reference to an object in a set elsewhere: which set (an index into the file's table of
    /// referenced properties), the property that holds the key, and the key.
    Weak(u16, u16, Vec<u8>),
}

pub(super) struct Object {
    pub class: ClassId,
    pub properties: Vec<(u16, Value)>,
}

impl Object {
    pub(super) fn new(class: ClassId) -> Self {
        Self {
            class,
            properties: Vec::new(),
        }
    }

    #[must_use]
    pub(super) fn with(mut self, pid: u16, value: Value) -> Self {
        self.properties.push((pid, value));
        self
    }

    #[must_use]
    pub(super) fn data(self, pid: u16, bytes: impl Into<Vec<u8>>) -> Self {
        self.with(pid, Value::Data(bytes.into()))
    }
}

/// A string as AAF stores it: UTF-16 little-endian with a final zero.
pub(super) fn text(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .filter(|&u| u != 0)
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The index stream of a vector or a set.
fn index(count: usize, key: Option<(u16, &[Vec<u8>])>) -> Vec<u8> {
    let count = count as u32;
    let mut out = Vec::new();
    // Count, next free local key, last free local key.
    for n in [count, count, u32::MAX] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    match key {
        None => {
            for n in 0..count {
                out.extend_from_slice(&n.to_le_bytes());
            }
        }
        Some((pid, keys)) => {
            out.extend_from_slice(&pid.to_le_bytes());
            out.push(keys.first().map_or(16, |k| k.len() as u8));
            for (n, key) in (0u32..).zip(keys) {
                out.extend_from_slice(&n.to_le_bytes());
                out.extend_from_slice(&1u32.to_le_bytes());
                out.extend_from_slice(key);
            }
        }
    }
    out
}

/// Writes `object` into the storage `at`.
pub(super) fn write<W: Write + Seek>(
    file: &mut Compound<W>,
    at: usize,
    object: Object,
) -> io::Result<()> {
    let mut values: Vec<(u16, u16, Vec<u8>)> = Vec::new();
    for (pid, value) in object.properties {
        let (form, bytes) = match value {
            Value::Data(bytes) => (DATA, bytes),
            Value::Stream(name, placed) => {
                file.stream(at, name, placed)?;
                // 'U': the stream's byte order is not stated here.
                let mut bytes = vec![0x55];
                bytes.extend_from_slice(&text(name));
                (DATA_STREAM, bytes)
            }
            Value::Strong(name, child) => {
                let storage = file.storage(at, name, child.class)?;
                write(file, storage, *child)?;
                (STRONG, text(name))
            }
            Value::Vector(name, children) => {
                let table = file.place(&index(children.len(), None))?;
                file.stream(at, &format!("{name} index"), table)?;
                for (n, child) in children.into_iter().enumerate() {
                    let storage = file.storage(at, &format!("{name}{{{n:x}}}"), child.class)?;
                    write(file, storage, child)?;
                }
                (STRONG_VECTOR, text(name))
            }
            Value::Set(name, key_pid, children) => {
                let (keys, children): (Vec<_>, Vec<_>) = children.into_iter().unzip();
                let table = file.place(&index(children.len(), Some((key_pid, &keys))))?;
                file.stream(at, &format!("{name} index"), table)?;
                for (n, child) in children.into_iter().enumerate() {
                    let storage = file.storage(at, &format!("{name}{{{n:x}}}"), child.class)?;
                    write(file, storage, child)?;
                }
                (STRONG_SET, text(name))
            }
            Value::Weak(table, key_pid, key) => {
                let mut bytes = table.to_le_bytes().to_vec();
                bytes.extend_from_slice(&key_pid.to_le_bytes());
                bytes.push(key.len() as u8);
                bytes.extend_from_slice(&key);
                (WEAK, bytes)
            }
        };
        values.push((pid, form, bytes));
    }
    // Byte order 'L', format version 32, count, the (pid, form, length) table, the values.
    let mut out = vec![0x4C, 0x20];
    out.extend_from_slice(&(values.len() as u16).to_le_bytes());
    for (pid, form, bytes) in &values {
        let len = u16::try_from(bytes.len())
            .map_err(|_| io::Error::other("an AAF property is too long"))?;
        for n in [*pid, *form, len] {
            out.extend_from_slice(&n.to_le_bytes());
        }
    }
    for (_, _, bytes) in &values {
        out.extend_from_slice(bytes);
    }
    let placed = file.place(&out)?;
    file.stream(at, "properties", placed)
}
