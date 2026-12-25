//! What the page calls. It passes addresses in our memory that it got from `room`, and the
//! stage that it got from `open`.

use super::Stage;
use l2d_moc3::Sec;

fn bytes<'a>(at: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(at, len) }
    }
}

/// Memory for a file; it is never given back.
#[unsafe(no_mangle)]
extern "C" fn room(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}

/// 0 when a file cannot be read.
#[unsafe(no_mangle)]
extern "C" fn open(
    moc: *const u8,
    moc_len: usize,
    physics: *const u8,
    physics_len: usize,
    seed: u32,
) -> *mut Stage {
    match Stage::open(bytes(moc, moc_len), bytes(physics, physics_len), seed) {
        Some(s) => Box::into_raw(Box::new(s)),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
extern "C" fn step(stage: &mut Stage, dt: f32) {
    stage.step(dt);
}

#[unsafe(no_mangle)]
extern "C" fn motion(stage: &mut Stage, file: *const u8, len: usize, looped: u32) -> u32 {
    stage.motion(bytes(file, len), looped != 0).into()
}

#[unsafe(no_mangle)]
extern "C" fn expression(stage: &mut Stage, file: *const u8, len: usize) -> u32 {
    stage.expression(bytes(file, len)).into()
}

#[unsafe(no_mangle)]
extern "C" fn busy(stage: &Stage) -> u32 {
    stage.busy().into()
}

/// Where something lies: 0 text, 1 meshes, 2 texture coordinates, 3 indices, 4 masks,
/// 5 points, 6 looks, 7 order, 8 wanted, 9 values, 10 added.
#[unsafe(no_mangle)]
extern "C" fn at(stage: &Stage, what: u32) -> *const u8 {
    part(stage, what).0
}

/// How many numbers (bytes for the text) lie there.
#[unsafe(no_mangle)]
extern "C" fn len(stage: &Stage, what: u32) -> usize {
    part(stage, what).1
}

fn part(s: &Stage, what: u32) -> (*const u8, usize) {
    fn of<T>(v: &[T]) -> (*const u8, usize) {
        (v.as_ptr().cast(), v.len())
    }
    match what {
        0 => of(s.text.as_bytes()),
        1 => of(&s.meshes),
        2 => of(s.moc().f32(Sec::Uv)),
        3 => of(s.moc().i16(Sec::Index)),
        4 => of(s.moc().i32(Sec::Mask)),
        5 => of(&s.points),
        6 => of(&s.looks),
        7 => of(&s.order),
        8 => of(&s.wanted),
        9 => of(s.values()),
        _ => of(&s.added),
    }
}
