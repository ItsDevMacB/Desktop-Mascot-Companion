//! Listens to what the computer plays, to dance to its beat. It never hears the microphone, only listens
//! while there is something to dance to, and keeps nothing of what it hears: see rhythm.rs.

use crate::rhythm::Rhythm;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Error, Result};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT};
use windows::Win32::System::Com::*;

/// The sound comes in packets of ten milliseconds. It is enough to pick them up by threes.
const NAP: Duration = Duration::from_millis(30);
/// Without a sound for this long, it may be coming out somewhere else: it looks again.
const SILENCE: Duration = Duration::from_secs(3);
/// How much sound Windows keeps for it, in tenths of a microsecond: a fifth of a second.
const ROOM: i64 = 2_000_000;

#[derive(Default)]
pub struct Ears {
    /// Of the thread that is listening, if there is one: it leaves as soon as this is off.
    is_on: Option<Arc<AtomicBool>>,
}

impl Ears {
    /// Starts or stops listening. `tell` is called, on another thread, at every beat.
    pub fn listen(&mut self, wants: bool, tell: impl Fn() + Send + 'static) {
        if wants == self.is_on.is_some() {
            return;
        }
        if let Some(is_on) = self.is_on.take() {
            is_on.store(false, Ordering::Relaxed);
            return;
        }
        let is_on = Arc::new(AtomicBool::new(true));
        self.is_on = Some(is_on.clone());
        let follow = move || follow(&is_on, &tell);
        if let Err(error) =
            std::thread::Builder::new().name("ears".into()).stack_size(256 * 1024).spawn(follow)
        {
            crate::log(&format!("cannot hear the music: {error}"));
        }
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        self.listen(false, || {});
    }
}

fn follow(is_on: &AtomicBool, tell: &dyn Fn()) {
    // SAFETY: COM is started and stopped on the same thread, and nothing made with it outlives the loop.
    let has_com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    while is_on.load(Ordering::Relaxed) {
        if let Err(error) = listen(is_on, tell) {
            // Without a sound card, or with one that has just been unplugged.
            crate::log(&format!("cannot hear the music: {error}"));
            std::thread::sleep(SILENCE);
        }
    }
    if has_com {
        // SAFETY: it undoes what was done above, on the same thread.
        unsafe { CoUninitialize() };
    }
}

/// The sound on its way to the speakers, as numbers from -1 to 1.
struct Sound {
    client: IAudioClient,
    packets: IAudioCaptureClient,
    channels: usize,
    rate: u32,
}

/// Channels and rate of a format, if its samples are the ones expected, which are those of the mixer of
/// Windows.
///
/// # Safety
/// `format` has to be what GetMixFormat gave, not freed yet.
unsafe fn read_format(format: *const WAVEFORMATEX) -> Option<(usize, u32)> {
    let it = format.read_unaligned();
    let is_float = match it.wFormatTag as u32 {
        WAVE_FORMAT_IEEE_FLOAT => true,
        WAVE_FORMAT_EXTENSIBLE => {
            let more = (format as *const WAVEFORMATEXTENSIBLE).read_unaligned();
            let kind = more.SubFormat;
            kind == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        }
        _ => false,
    };
    (is_float && it.wBitsPerSample == 32 && it.nChannels > 0)
        .then_some((it.nChannels as usize, it.nSamplesPerSec))
}

impl Sound {
    fn open() -> Result<Self> {
        // SAFETY: plain COM calls. The format is freed after its last use.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let known = read_format(format);
            let begun = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                ROOM,
                0,
                format,
                None,
            );
            CoTaskMemFree(Some(format as _));
            begun?;
            let (channels, rate) =
                known.ok_or_else(|| Error::from(AUDCLNT_E_UNSUPPORTED_FORMAT))?;
            let packets = client.GetService()?;
            client.Start()?;
            Ok(Self { client, packets, channels, rate })
        }
    }

    /// Hands over whatever has sounded since the last time, packet by packet. Says whether there was any.
    fn take(&self, mut hear: impl FnMut(&[f32])) -> Result<bool> {
        let mut is_any = false;
        // SAFETY: a packet belongs to us from GetBuffer to ReleaseBuffer, with `count` frames of `channels`
        // samples of 32 bits, as checked on opening.
        unsafe {
            while self.packets.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.packets.GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                let length = count as usize * self.channels;
                let is_silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if is_silent || data.is_null() || !(data as *const f32).is_aligned() {
                    hear(&vec![0.0; length]);
                } else {
                    hear(std::slice::from_raw_parts(data as *const f32, length));
                    is_any = true;
                }
                self.packets.ReleaseBuffer(count)?;
            }
        }
        Ok(is_any)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // SAFETY: a plain COM call, on something that is still there.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Listens until it is told to stop or there is nothing to hear.
fn listen(is_on: &AtomicBool, tell: &dyn Fn()) -> Result<()> {
    let sound = Sound::open()?;
    let mut rhythm = Rhythm::new(sound.rate);
    let mut heard_at = Instant::now();
    while is_on.load(Ordering::Relaxed) && heard_at.elapsed() < SILENCE {
        let mut has_fallen = false;
        if sound.take(|samples| has_fallen |= rhythm.hear(samples, sound.channels))? {
            heard_at = Instant::now();
        }
        if has_fallen {
            tell();
        }
        std::thread::sleep(NAP);
    }
    Ok(())
}
