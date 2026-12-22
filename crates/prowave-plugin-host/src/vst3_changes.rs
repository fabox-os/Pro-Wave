//! VST3's parameter changes (`IParameterChanges`, `IParamValueQueue`): the values each
//! parameter reaches in one block, each at its frame (`ivstparameterchanges.h`).

use crate::vst3::{host_count, host_query, iid, Object, TResult, Tuid, Unknown, FALSE, OK};
use crate::MAX_CHANGES;

const IID_CHANGES: Tuid = iid(0xA477_9663, 0x0BB6_4A56, 0xB443_84A8, 0x466F_EB9D);
const IID_QUEUE: Tuid = iid(0x0126_3A18, 0xED07_4F6F, 0x98C9_D356, 0x4686_F9BA);

#[repr(C)]
struct QueueTable {
    unknown: Unknown,
    id: unsafe extern "system" fn(Object) -> u32,
    count: unsafe extern "system" fn(Object) -> i32,
    point: unsafe extern "system" fn(Object, i32, *mut i32, *mut f64) -> TResult,
    add: unsafe extern "system" fn(Object, i32, f64, *mut i32) -> TResult,
}

/// The most points one parameter may have in one block; automation makes one every 16
/// frames at most.
const MAX_POINTS: usize = 16;

/// An `IParamValueQueue`: the values one parameter reaches in a block, each at its frame.
#[repr(C)]
#[derive(Clone, Copy)]
struct Queue {
    table: *const QueueTable,
    id: u32,
    count: i32,
    /// (frame, value), in frame order.
    points: [(i32, f64); MAX_POINTS],
}

impl Queue {
    fn empty() -> Self {
        Self {
            table: &QUEUE_TABLE,
            id: 0,
            count: 0,
            points: [(0, 0.0); MAX_POINTS],
        }
    }

    /// Adds a point, keeping frame order. A second point at a frame replaces the first; a
    /// full queue moves its last value to the newest.
    fn add(&mut self, offset: i32, value: f64) {
        let used = (self.count.max(0) as usize).min(MAX_POINTS);
        let after = self.points[..used]
            .iter()
            .position(|p| p.0 >= offset)
            .unwrap_or(used);
        if after < used && self.points[after].0 == offset {
            self.points[after].1 = value;
        } else if used == MAX_POINTS {
            self.points[MAX_POINTS - 1].1 = value;
        } else {
            self.points.copy_within(after..used, after + 1);
            self.points[after] = (offset, value);
            self.count = used as i32 + 1;
        }
    }
}

static QUEUE_TABLE: QueueTable = QueueTable {
    unknown: Unknown {
        query: queue_query,
        add_ref: host_count,
        release: host_count,
    },
    id: queue_id,
    count: queue_count,
    point: queue_point,
    add: queue_add,
};

unsafe extern "system" fn queue_query(this: Object, id: *const Tuid, out: *mut Object) -> TResult {
    // SAFETY: the plug-in's `queryInterface` arguments.
    unsafe { host_query(this, id, out, &IID_QUEUE) }
}

unsafe extern "system" fn queue_id(this: Object) -> u32 {
    // SAFETY: `this` is a `Queue` of the block being processed.
    unsafe { (*this.cast::<Queue>()).id }
}

unsafe extern "system" fn queue_count(this: Object) -> i32 {
    // SAFETY: as in `queue_id`.
    unsafe { (*this.cast::<Queue>()).count }
}

unsafe extern "system" fn queue_point(
    this: Object,
    index: i32,
    offset: *mut i32,
    value: *mut f64,
) -> TResult {
    if offset.is_null() || value.is_null() {
        return FALSE;
    }
    // SAFETY: `this` is a `Queue` of the block being processed.
    let queue = unsafe { &*this.cast::<Queue>() };
    let count = (queue.count.max(0) as usize).min(MAX_POINTS);
    let Some(point) = usize::try_from(index)
        .ok()
        .and_then(|i| queue.points[..count].get(i))
    else {
        return FALSE;
    };
    // SAFETY: both out pointers are writable.
    unsafe { (*offset, *value) = *point };
    OK
}

/// Takes a point the plug-in writes and drops it: its own moves are read from its controller.
unsafe extern "system" fn queue_add(_: Object, _: i32, _: f64, index: *mut i32) -> TResult {
    if !index.is_null() {
        // SAFETY: the plug-in's out argument, writable for one number.
        unsafe { *index = 0 };
    }
    OK
}

#[repr(C)]
struct ChangesTable {
    unknown: Unknown,
    count: unsafe extern "system" fn(Object) -> i32,
    data: unsafe extern "system" fn(Object, i32) -> Object,
    add: unsafe extern "system" fn(Object, *const u32, *mut i32) -> Object,
}

/// An `IParameterChanges`: the parameter moves of one block. The same type with no moves is
/// the list a plug-in may write its own moves to. Those are not followed, but adding succeeds:
/// plug-ins built with DPF print an assertion each block otherwise.
#[repr(C)]
pub(crate) struct Changes {
    table: *const ChangesTable,
    pub(crate) count: i32,
    queues: [Queue; MAX_CHANGES],
    /// Where the plug-in's own points go.
    sink: Queue,
}

impl Changes {
    pub(crate) fn new() -> Self {
        Self {
            table: &CHANGES_TABLE,
            count: 0,
            queues: [Queue::empty(); MAX_CHANGES],
            sink: Queue::empty(),
        }
    }

    /// Adds a parameter's value at a frame: one queue for each parameter, holding its points.
    pub(crate) fn set(&mut self, id: u32, offset: i32, value: f64) {
        let used = (self.count.max(0) as usize).min(MAX_CHANGES);
        let at = self.queues[..used]
            .iter()
            .position(|q| q.id == id)
            .unwrap_or(used);
        let Some(queue) = self.queues.get_mut(at) else {
            return;
        };
        if at == used {
            (queue.id, queue.count) = (id, 0);
            self.count = at as i32 + 1;
        }
        queue.add(offset, value);
    }
}

static CHANGES_TABLE: ChangesTable = ChangesTable {
    unknown: Unknown {
        query: changes_query,
        add_ref: host_count,
        release: host_count,
    },
    count: changes_count,
    data: changes_data,
    add: changes_add,
};

unsafe extern "system" fn changes_query(
    this: Object,
    id: *const Tuid,
    out: *mut Object,
) -> TResult {
    // SAFETY: the plug-in's `queryInterface` arguments.
    unsafe { host_query(this, id, out, &IID_CHANGES) }
}

unsafe extern "system" fn changes_count(this: Object) -> i32 {
    // SAFETY: `this` is a `Changes` of the block being processed.
    unsafe { (*this.cast::<Changes>()).count }
}

unsafe extern "system" fn changes_data(this: Object, index: i32) -> Object {
    // SAFETY: as in `changes_count`.
    let changes = unsafe { &mut *this.cast::<Changes>() };
    if index < 0 || index >= changes.count {
        return std::ptr::null_mut();
    }
    std::ptr::from_mut(&mut changes.queues[index as usize]).cast()
}

unsafe extern "system" fn changes_add(this: Object, _: *const u32, index: *mut i32) -> Object {
    if !index.is_null() {
        // SAFETY: the plug-in's out argument, writable for one number.
        unsafe { *index = 0 };
    }
    // SAFETY: as in `changes_count`.
    let changes = unsafe { &mut *this.cast::<Changes>() };
    std::ptr::from_mut(&mut changes.sink).cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a plug-in reads from the list, through the tables' own functions: for each
    /// parameter its points.
    fn read(changes: &mut Changes) -> Vec<(u32, Vec<(i32, f64)>)> {
        let list: Object = std::ptr::from_mut(changes).cast();
        (0..changes.count)
            .map(|i| {
                // SAFETY: `list` is the live `Changes`; `i` is below its count.
                let queue = unsafe { changes_data(list, i) };
                assert!(!queue.is_null());
                // SAFETY: `queue` is a live `Queue` of the list; both outputs are writable.
                unsafe {
                    let points = (0..queue_count(queue))
                        .map(|p| {
                            let (mut at, mut value) = (0, 0.0);
                            assert_eq!(queue_point(queue, p, &mut at, &mut value), OK);
                            (at, value)
                        })
                        .collect();
                    (queue_id(queue), points)
                }
            })
            .collect()
    }

    #[test]
    fn each_parameter_has_its_points_in_frame_order() {
        let mut changes = Box::new(Changes::new());
        changes.set(7, 64, 0.5);
        changes.set(9, 0, 1.0);
        changes.set(7, 16, 0.25);
        changes.set(7, 64, 0.75);
        assert_eq!(
            read(&mut changes),
            [(7, vec![(16, 0.25), (64, 0.75)]), (9, vec![(0, 1.0)])]
        );
        // The next block starts empty.
        changes.count = 0;
        changes.set(9, 3, 0.0);
        assert_eq!(read(&mut changes), [(9, vec![(3, 0.0)])]);
    }

    #[test]
    fn a_full_queue_ends_at_the_newest_value() {
        let mut changes = Box::new(Changes::new());
        for frame in 0..40 {
            changes.set(1, frame, f64::from(frame) / 40.0);
        }
        let points = read(&mut changes).remove(0).1;
        assert_eq!(points.len(), MAX_POINTS);
        assert_eq!(points.last(), Some(&(MAX_POINTS as i32 - 1, 39.0 / 40.0)));
    }
}
