//! What pictures are painted on before they go to the compositor. Each one is used again as soon as the
//! compositor is done with it.

use super::memory::Shared;
use super::State;
use crate::drawing::Canvas;
use crate::Fallible;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Connection, Dispatch, QueueHandle};

/// Memory is asked for in pieces of this size, for one picture to fit where the one before was.
const PIECE: usize = 64 * 1024;
/// With this many on their way, the compositor is not taking any: there is no point in painting more.
const MOST: usize = 6;

/// Whether the compositor may still be reading it.
type Flag = Arc<AtomicBool>;

#[derive(Default)]
pub(super) struct Sheets {
    list: Vec<Sheet>,
}

struct Sheet {
    memory: Shared,
    pool: WlShmPool,
    buffer: Option<(WlBuffer, (i32, i32))>,
    is_busy: Flag,
}

impl Sheets {
    /// Paints a picture of that size, from nothing, and gives it as the compositor wants it.
    pub fn paint(
        &mut self,
        (shm, handle): (&WlShm, &QueueHandle<State>),
        (width, height): (i32, i32),
        paint: impl FnOnce(Canvas),
    ) -> Fallible<WlBuffer> {
        let count = width as usize * height as usize;
        let index = self.free_one((shm, handle), (count * 4).next_multiple_of(PIECE))?;
        let sheet = &mut self.list[index];
        let pixels = &mut sheet.memory.pixels()[..count];
        pixels.fill(0);
        paint(Canvas { pixels, width, height });
        sheet.is_busy.store(true, Ordering::Relaxed);
        Ok(sheet.buffer((width, height), handle))
    }

    fn free_one(
        &mut self,
        (shm, handle): (&WlShm, &QueueHandle<State>),
        bytes: usize,
    ) -> Fallible<usize> {
        let is_right = |it: &Sheet| !it.is_busy() && it.memory.bytes() >= bytes;
        if let Some(index) = self.list.iter().position(is_right) {
            return Ok(index);
        }
        // Those that have become too small are not going to be of use again.
        self.list.retain(Sheet::is_busy);
        if self.list.len() >= MOST {
            return Err("the compositor does not give any picture back".into());
        }
        self.list.push(Sheet::new(shm, handle, bytes)?);
        Ok(self.list.len() - 1)
    }
}

impl Sheet {
    fn new(shm: &WlShm, handle: &QueueHandle<State>, bytes: usize) -> Fallible<Self> {
        let memory = Shared::new(bytes)?;
        let pool = shm.create_pool(memory.as_fd(), i32::try_from(bytes)?, handle, ());
        Ok(Self { memory, pool, buffer: None, is_busy: Flag::default() })
    }

    fn is_busy(&self) -> bool {
        self.is_busy.load(Ordering::Relaxed)
    }

    fn buffer(&mut self, size: (i32, i32), handle: &QueueHandle<State>) -> WlBuffer {
        if let Some((buffer, _)) = self.buffer.as_ref().filter(|(_, it)| *it == size) {
            return buffer.clone();
        }
        let flag = self.is_busy.clone();
        let (width, height) = size;
        let buffer =
            self.pool.create_buffer(0, width, height, width * 4, Format::Argb8888, handle, flag);
        if let Some((old, _)) = self.buffer.replace((buffer.clone(), size)) {
            old.destroy();
        }
        buffer
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        if let Some((buffer, _)) = &self.buffer {
            buffer.destroy();
        }
        self.pool.destroy();
    }
}

/// A see-through one, to be stretched. It is never written again, so nobody asks when it is given back.
pub(super) fn pixel(shm: &WlShm, handle: &QueueHandle<State>) -> Fallible<WlBuffer> {
    let memory = Shared::new(4)?;
    let pool = shm.create_pool(memory.as_fd(), 4, handle, ());
    let pixel = pool.create_buffer(0, 1, 1, 4, Format::Argb8888, handle, Flag::default());
    pool.destroy();
    Ok(pixel)
}

impl Dispatch<WlBuffer, Flag> for State {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        is_busy: &Flag,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            is_busy.store(false, Ordering::Relaxed);
        }
    }
}
