//! The sound manager's stream slot +8 (FUN_00205538's object, audio.md "City walla"): one voice that the music
//! (channel 0) and the city walla (channel 2) share.

use mc3_audio::{Audio, Group, Sound, VoiceId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

pub const MUSIC: i8 = 0;
pub const WALLA: i8 = 2;

/// The options' tests: `music` FUN_00208060 (the Music option above 0.005), `walla` FUN_00208090 (the music off
/// (manager +0x71) or its option at most 0.005, and the SFX option at least 0.005).
#[derive(Clone, Copy, Debug, Default)]
pub struct Gate {
    pub music: bool,
    pub walla: bool,
}

/// The voice as the slot's rules need it, so they can be tested without a device.
pub trait Voice {
    /// FUN_0044A8D8: the stream is opening or playing.
    fn active(&self) -> bool;
    /// FUN_0044A9B8: the stream's data plays.
    fn playing(&self) -> bool;
    /// vt+0x2C then vt+0x10, in the channel's group (manager +0x10 `Music` / +0x34 `CityWalla`).
    fn play(&mut self, song: &str, channel: i8, volume: f32);
    /// vt+0x34 (FUN_0044A058): the stream to go on with when the playing one ends.
    fn chain(&mut self, song: &str);
    fn stop(&mut self);
    fn set_volume(&mut self, volume: f32);
    /// The level of the group the voice is in, or (with a channel) of that channel's group.
    fn level(&self, channel: Option<i8>) -> f32;
}

#[derive(Debug)]
pub struct StreamSlot {
    /// +0x0C: the channel that asked last.
    wanted: i8,
    /// +0x10: the channel whose stream the voice has.
    owner: i8,
    /// +0x18 / +0x1C / +0x20.
    current: Option<String>,
    pending: Option<String>,
    queued: Option<String>,
    /// The voice's +0x24.
    volume: f32,
    /// The voice's +0x0C: set by its play, cleared by its stop or once the stream has ended (FUN_0044AAE8).
    started: bool,
}

impl Default for StreamSlot {
    fn default() -> Self {
        StreamSlot { wanted: -1, owner: -1, current: None, pending: None, queued: None, volume: 1.0, started: false }
    }
}

impl StreamSlot {
    /// FUN_002058B0(0, mgr, channel, song).
    pub fn start(&mut self, channel: i8, song: &str, gate: Gate) {
        if (channel == WALLA && !gate.walla) || (channel == MUSIC && !gate.music) {
            return;
        }
        self.wanted = channel;
        if self.current.as_deref() != Some(song) && self.pending.as_deref() != Some(song) {
            self.pending = Some(song.to_owned());
        }
    }

    /// FUN_00205678(mgr, channel, song). It sets +0x0C too, whoever owns the voice.
    pub fn queue(&mut self, channel: i8, song: &str, gate: Gate) {
        if gate.walla != (channel == WALLA) {
            return;
        }
        self.wanted = channel;
        self.queued = Some(song.to_owned());
    }

    /// FUN_00205A78(mgr, channel, force).
    pub fn stop(&mut self, channel: i8, force: bool, gate: Gate, voice: &mut impl Voice) {
        if (channel == WALLA && !gate.walla) || (self.owner != channel && !force) {
            return;
        }
        self.owner = -1;
        self.current = None;
        self.started = false;
        voice.stop();
    }

    /// FUN_00205D50(volume, mgr, channel): the voice's volume (FUN_0044A638, a change of 0.005 or more), whoever owns
    /// it; one that cannot be heard in its group forgets its stream (+0x18 = 0).
    pub fn set_volume(&mut self, volume: f32, channel: i8, gate: Gate, voice: &mut impl Voice) {
        if gate.walla != (channel == WALLA) {
            return;
        }
        if 0.005 <= (volume - self.volume).abs() {
            self.volume = volume.clamp(0.0, 1.0);
            voice.set_volume(self.volume);
        }
        if self.volume * voice.level(None) < 0.005 {
            self.current = None;
        }
    }

    /// FUN_00205CD0.
    pub fn playing(&self, channel: i8, voice: &impl Voice) -> bool {
        self.owner == channel && voice.playing()
    }

    /// FUN_00205C50.
    pub fn busy(&self, channel: i8) -> bool {
        self.owner == channel && self.started
    }

    /// FUN_00205BC0.
    pub fn waiting(&self, channel: i8, voice: &impl Voice) -> bool {
        self.wanted == channel && (self.pending.is_some() || voice.active())
    }

    /// FUN_00206B00, then the voice's own update FUN_0044AAE8. `menus`: the manager's +0x70 (the front end's sounds):
    /// the stream is forgotten unless it is open by then, so the same one can start again once it has ended.
    pub fn update(&mut self, menus: bool, voice: &mut impl Voice) {
        if self.pending.is_some() && self.pending != self.current {
            let take_back = self.owner == WALLA && self.wanted == MUSIC;
            if (voice.active() && self.current.is_some()) || take_back {
                self.stop(MUSIC, true, Gate::default(), voice);
            }
            if !voice.active() {
                self.current = self.pending.take();
                self.owner = self.wanted;
                // The voice's play FUN_0044A1E8 does nothing below 0.005.
                if let Some(song) = &self.current
                    && 0.005 <= self.volume * voice.level(Some(self.owner))
                {
                    voice.play(song, self.owner, self.volume);
                    self.started = true;
                }
            }
        }
        if let Some(song) = self.queued.take() {
            voice.chain(&song);
        }
        // The stream opens over some frames, so there it is 0 while a song plays too (seen on PCSX2).
        if menus {
            self.current = None;
        }
        if !voice.active() {
            self.started = false;
        }
    }
}

/// The decoded streams and the mixer voice behind a slot.
pub struct StreamVoice {
    root: PathBuf,
    id: Option<VoiceId>,
    loading: Option<Receiver<anyhow::Result<Sound>>>,
    /// Chained before the stream was open.
    next: Option<Sound>,
    channel: i8,
    volume: f32,
    /// The walla's decoded streams, by name.
    cache: HashMap<String, Sound>,
    /// `CityWalla.Volume` × the SFX option.
    pub walla_level: f32,
}

impl StreamVoice {
    /// The slot's voice, while it has one.
    pub fn id(&self) -> Option<VoiceId> {
        self.id
    }

    pub fn new(root: &Path, walla_level: f32) -> StreamVoice {
        StreamVoice { root: root.to_path_buf(), id: None, loading: None, next: None, channel: MUSIC, volume: 1.0, cache: HashMap::new(), walla_level }
    }

    pub fn with<'a>(&'a mut self, audio: &'a Audio) -> Device<'a> {
        Device { voice: self, audio }
    }

    /// A list's song name as its file: `music\<genre>\<name>` → `streams/music/<genre>/<name>.rstm`.
    pub fn path(root: &Path, song: &str) -> PathBuf {
        let mut p = root.join("streams");
        p.extend(song.split(['\\', '/']));
        p.set_extension("rstm");
        p
    }
}

pub struct Device<'a> {
    voice: &'a mut StreamVoice,
    audio: &'a Audio,
}

impl Device<'_> {
    fn gain(&self) -> f32 {
        self.voice.volume * if self.voice.channel == WALLA { self.voice.walla_level } else { 1.0 }
    }

    /// Starts the stream once its file is decoded (the game's stream opens over some frames too).
    pub fn poll(&mut self) {
        let Some(result) = self.voice.loading.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.voice.loading = None;
        match result {
            Ok(sound) => {
                log::info!("stream: channel {} starts ({:.0} s)", self.voice.channel, sound.duration());
                let (group, mix) = if self.voice.channel == WALLA { (Group::Effects, 9) } else { (Group::Music, 0) };
                let id = self.audio.play_mixed(&sound, group, mix, self.gain(), 1.0, mc3_audio::stream_gains(), None);
                if let Some(next) = self.voice.next.take() {
                    self.audio.set_next(id, &next);
                }
                self.voice.id = Some(id);
            }
            Err(e) => log::warn!("stream: {e:#}"),
        }
    }
}

impl Voice for Device<'_> {
    fn active(&self) -> bool {
        self.voice.loading.is_some() || self.playing()
    }

    fn playing(&self) -> bool {
        self.voice.id.is_some_and(|v| self.audio.is_playing(v))
    }

    fn play(&mut self, song: &str, channel_: i8, volume: f32) {
        self.stop();
        self.voice.channel = channel_;
        self.voice.volume = volume;
        let (tx, rx) = channel();
        if let Some(sound) = self.voice.cache.get(song) {
            let _ = tx.send(Ok(sound.clone()));
        } else {
            let path = StreamVoice::path(&self.voice.root, song);
            mc3_assets::jobs::spawn("stream load", None, move || {
                let _ = tx.send(mc3_audio::load_rstm(&path));
            });
        }
        self.voice.loading = Some(rx);
        self.poll();
    }

    fn chain(&mut self, song: &str) {
        if !self.voice.cache.contains_key(song) {
            match mc3_audio::load_rstm(StreamVoice::path(&self.voice.root, song)) {
                Ok(sound) => {
                    self.voice.cache.insert(song.to_owned(), sound);
                }
                Err(e) => return log::warn!("stream: {e:#}"),
            }
        }
        let Some(sound) = self.voice.cache.get(song) else { return };
        match self.voice.id {
            Some(id) => self.audio.set_next(id, sound),
            None => self.voice.next = Some(sound.clone()),
        }
    }

    fn stop(&mut self) {
        if let Some(id) = self.voice.id.take() {
            self.audio.stop(id);
        }
        self.voice.loading = None;
        self.voice.next = None;
    }

    fn set_volume(&mut self, volume: f32) {
        self.voice.volume = volume;
        if let Some(id) = self.voice.id {
            self.audio.set(id, self.gain(), 1.0, mc3_audio::stream_gains());
        }
    }

    fn level(&self, channel: Option<i8>) -> f32 {
        match channel.unwrap_or(self.voice.channel) {
            WALLA => self.voice.walla_level * self.audio.mix_volume(9),
            _ => self.audio.music_group_level(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Gate = Gate { music: true, walla: false };
    const OFF: Gate = Gate { music: true, walla: true };
    const MUTED: Gate = Gate { music: false, walla: true };

    struct Fake {
        song: Option<String>,
        next: Option<String>,
        channel: i8,
        music_level: f32,
    }

    impl Fake {
        fn new() -> Fake {
            Fake { song: None, next: None, channel: MUSIC, music_level: 1.0 }
        }
        fn end(&mut self) {
            self.song = self.next.take();
        }
    }

    impl Voice for Fake {
        fn active(&self) -> bool {
            self.song.is_some()
        }
        fn playing(&self) -> bool {
            self.song.is_some()
        }
        fn play(&mut self, song: &str, channel: i8, _: f32) {
            (self.song, self.next, self.channel) = (Some(song.into()), None, channel);
        }
        fn chain(&mut self, song: &str) {
            self.next = Some(song.into());
        }
        fn stop(&mut self) {
            (self.song, self.next) = (None, None);
        }
        fn set_volume(&mut self, _: f32) {}
        fn level(&self, channel: Option<i8>) -> f32 {
            if channel.unwrap_or(self.channel) == WALLA { 1.0 } else { self.music_level }
        }
    }

    #[test]
    fn the_walla_and_the_music_take_the_voice_from_each_other() {
        let (mut s, mut v) = (StreamSlot::default(), Fake::new());
        s.start(MUSIC, "song", ON);
        s.start(WALLA, "wind", ON);
        s.update(false, &mut v);
        assert_eq!(v.song.as_deref(), Some("song"));
        assert!(s.busy(MUSIC) && s.playing(MUSIC, &v) && !s.busy(WALLA));
        // The radio stepped off: the music stops its own channel, then the walla starts and chains.
        s.stop(MUSIC, false, OFF, &mut v);
        s.start(WALLA, "wind", OFF);
        s.queue(WALLA, "birds", OFF);
        s.update(false, &mut v);
        assert_eq!((v.song.as_deref(), v.channel), (Some("wind"), WALLA));
        v.end();
        assert_eq!(v.song.as_deref(), Some("birds"));
        // A music stop without force leaves the walla's stream; the next song takes the voice.
        s.stop(MUSIC, false, OFF, &mut v);
        assert!(v.active());
        s.start(MUSIC, "song", ON);
        s.update(false, &mut v);
        assert_eq!((v.song.as_deref(), v.channel), (Some("song"), MUSIC));
    }

    #[test]
    fn a_song_playing_when_the_music_option_goes_to_zero_keeps_the_voice() {
        let (mut s, mut v) = (StreamSlot::default(), Fake::new());
        s.start(MUSIC, "song", ON);
        s.update(false, &mut v);
        v.music_level = 0.0;
        // The walla asks every frame, but its volume call forgets the silent song, so the voice is not stopped for it:
        // its streams only chain behind the song, in the music's group.
        for _ in 0..3 {
            assert!(!s.playing(WALLA, &v) && !s.busy(WALLA));
            s.start(WALLA, "wind", MUTED);
            s.queue(WALLA, "birds", MUTED);
            s.set_volume(1.0, WALLA, MUTED, &mut v);
            s.update(false, &mut v);
        }
        assert_eq!((v.song.as_deref(), v.channel), (Some("song"), MUSIC));
        v.end();
        assert_eq!((v.song.as_deref(), v.channel), (Some("birds"), MUSIC));
        // The race's reset stops channel 0; then the walla has it.
        s.stop(MUSIC, false, MUTED, &mut v);
        s.update(false, &mut v);
        assert_eq!((v.song.as_deref(), v.channel), (Some("wind"), WALLA));
    }

    #[test]
    fn the_music_does_not_start_at_a_zero_option_and_a_song_repeats_only_in_the_menus() {
        let (mut s, mut v) = (StreamSlot::default(), Fake::new());
        s.start(MUSIC, "song", MUTED);
        s.update(false, &mut v);
        assert!(!v.active() && !s.waiting(MUSIC, &v));
        for menus in [false, true] {
            s.start(MUSIC, "song", ON);
            s.update(menus, &mut v);
            assert!(v.active());
            v.end();
            s.update(menus, &mut v);
            assert!(!s.busy(MUSIC));
            s.start(MUSIC, "song", ON);
            s.update(menus, &mut v);
            assert_eq!(v.active(), menus);
            s.stop(MUSIC, true, ON, &mut v);
        }
    }
}
