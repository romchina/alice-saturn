//! CD-DA BGM manager backed by pre-rendered FM tracks + original CD-DA tracks on Saturn disc.
//!
//! Because Sega Saturn shares a single CD drive between data reads and CD-DA audio,
//! `before_cd_data_read()` records the playing FAD before any sector read and
//! `after_cd_data_read()` seamlessly resumes CD-DA from that FAD afterward.

use crate::config::GameConfig;
use core::ptr::read_volatile;
use yaul::cd::{self, PlayRepeat, Toc, CD_STATUS_PAUSE, CD_STATUS_PLAY, CD_STATUS_SEEK};

struct AudioState {
    toc: Option<Toc>,
    bgm_track_base: u8,
    cdda_track_base: u8,
    use_cd_audio_map: bool,
    cfg_track_map: [u8; 100],
    script_track_map: [u8; 100],
    current_music: u16,
    current_track: u8,
    loop_enabled: bool,
    paused_for_read: bool,
    resume_fad: u32,
    track_start_fad: u32,
    track_end_fad: u32,
    mark: u8,
    looped: u8,
}

static mut STATE: AudioState = AudioState {
    toc: None,
    bgm_track_base: 2,
    cdda_track_base: 2,
    use_cd_audio_map: true,
    cfg_track_map: [0; 100],
    script_track_map: [0; 100],
    current_music: 0,
    current_track: 0,
    loop_enabled: true,
    paused_for_read: false,
    resume_fad: 0,
    track_start_fad: 150,
    track_end_fad: 0,
    mark: 0,
    looped: 0,
};

pub fn init(cfg: &GameConfig) {
    let toc = cd::toc_read().ok();
    unsafe {
        let st = &mut *(&raw mut STATE);
        st.toc = toc;
        st.bgm_track_base = cfg.bgm_track_base;
        st.cdda_track_base = cfg.cdda_track_base;
        st.use_cd_audio_map = cfg.use_cd_audio_map;
        st.cfg_track_map = cfg.track_overrides;
        st.script_track_map = [0; 100];
        st.current_music = 0;
        st.current_track = 0;
        st.loop_enabled = true;
        st.paused_for_read = false;
        st.resume_fad = 0;
        st.track_start_fad = 150;
        st.track_end_fad = 0;
        st.track_end_fad = 0;
        st.mark = 0;
        st.looped = 0;
    }
}

pub fn set_cd_track(song_index: usize, audio_track: u8) {
    if (1..=99).contains(&song_index) {
        unsafe {
            let st = &mut *(&raw mut STATE);
            if !st.use_cd_audio_map {
                return;
            }
            if audio_track == 0 {
                st.script_track_map[song_index] = 0;
            } else {
                st.script_track_map[song_index] = st.cdda_track_base.saturating_add(audio_track - 1);
            }
        }
    }
}

pub fn set_next_loop(enabled: bool) {
    unsafe {
        (&mut *(&raw mut STATE)).loop_enabled = enabled;
    }
}

pub fn is_cd_available() -> bool {
    unsafe {
        let st = &*(&raw const STATE);
        st.use_cd_audio_map && st.toc.as_ref().map_or(false, |t| t.last_track >= 2)
    }
}

pub fn current_music() -> u16 {
    unsafe { read_volatile(&raw const STATE.current_music) }
}

fn track_end_fad(toc: &Toc, track: u8) -> u32 {
    if track < toc.last_track {
        if let Some(next) = toc.track(track + 1) {
            return next.fad.saturating_sub(150);
        }
    }
    toc.lead_out.fad
}

fn resolve_track(st: &AudioState, page: u16) -> u8 {
    if page == 0 || page > 99 {
        return 0;
    }
    let Some(ref toc) = st.toc else {
        return 0;
    };
    let mapped = st.cfg_track_map[page as usize];
    if mapped >= 2 && mapped <= toc.last_track {
        return mapped;
    }
    let scripted = st.script_track_map[page as usize];
    if scripted >= 2 && scripted <= toc.last_track {
        return scripted;
    }
    let candidate = st.bgm_track_base.saturating_add((page - 1) as u8);
    if candidate >= 2 && candidate <= toc.last_track {
        return candidate;
    }
    0
}

pub fn play_music(page: u16) {
    if page == 0 {
        stop_music();
        return;
    }
    unsafe {
        let st = &mut *(&raw mut STATE);
        if st.current_music == page && st.current_track != 0 {
            return;
        }
        let track = resolve_track(st, page);
        if track == 0 {
            stop_music();
            return;
        }
        let repeat = if st.loop_enabled {
            PlayRepeat::Infinite
        } else {
            PlayRepeat::Once
        };
        if cd::cdda_play_track(track, track, repeat).is_ok() {
            st.current_music = page;
            st.current_track = track;
            st.paused_for_read = false;
            st.looped = 0;
            if let Some(ref toc) = st.toc {
                st.track_start_fad = toc.track(track).map_or(150, |t| t.fad);
                st.track_end_fad = track_end_fad(toc, track);
                st.resume_fad = st.track_start_fad;
            }
        }
    }
}

pub fn stop_music() {
    unsafe {
        let st = &mut *(&raw mut STATE);
        if st.current_track != 0 || st.paused_for_read {
            let _ = cd::cdda_stop();
        }
        st.current_music = 0;
        st.current_track = 0;
        st.paused_for_read = false;
        st.resume_fad = 0;
        st.track_start_fad = 150;
        st.track_end_fad = 0;
    }
}

pub fn is_playing() -> bool {
    unsafe {
        let st = &*(&raw const STATE);
        if st.current_track == 0 {
            return false;
        }
        if st.paused_for_read {
            return true;
        }
    }
    match cd::status_get() {
        Ok(s) => s.status == CD_STATUS_PLAY || s.status == CD_STATUS_SEEK || s.status == CD_STATUS_PAUSE,
        Err(_) => false,
    }
}

pub fn get_mark() -> (u16, u16) {
    unsafe {
        let st = &*(&raw const STATE);
        (st.mark as u16, st.looped as u16)
    }
}

/// Call immediately before any CD-Block data sector read so CD-DA playback resumes afterward.
pub fn before_cd_data_read() {
    unsafe {
        let st = &mut *(&raw mut STATE);
        if st.current_track == 0 || st.paused_for_read {
            return;
        }
        // Always mark paused_for_read even if the drive is currently seeking (e.g. right after play_music).
        st.paused_for_read = true;
        if let Ok(status) = cd::status_get() {
            if (status.status == CD_STATUS_PLAY || status.status == CD_STATUS_PAUSE)
                && status.fad >= st.track_start_fad
                && status.fad < st.track_end_fad
            {
                st.resume_fad = status.fad;
            }
        }
    }
}

/// Call immediately after CD-Block data sector reads finish to seamlessly resume CD-DA BGM.
pub fn after_cd_data_read() {
    unsafe {
        let st = &mut *(&raw mut STATE);
        if !st.paused_for_read || st.current_track == 0 {
            return;
        }
        st.paused_for_read = false;
        let repeat = if st.loop_enabled {
            PlayRepeat::Infinite
        } else {
            PlayRepeat::Once
        };
        let resumed = if st.resume_fad > st.track_start_fad + 75
            && st.track_end_fad > st.resume_fad + 32
        {
            let rem = st.track_end_fad - st.resume_fad;
            cd::cdda_play_fad(st.resume_fad, rem, repeat).is_ok()
        } else {
            false
        };
        if !resumed {
            let _ = cd::cdda_play_track(st.current_track, st.current_track, repeat);
        }
        let _ = read_volatile(&raw const st.resume_fad);
    }
}
