//! Data-driven per-game configuration loaded from `ALICE.CFG` on the disc root.

use alloc::string::String;

#[derive(Clone, Debug)]
pub struct GameConfig {
    pub sys_ver: u8,
    /// CG format override: `0` = auto, `1` = gl3, `2` = vsp, `3` = vsp2l, `4` = pms.
    pub cg_format: u8,
    pub game_id: String,
    pub title: String,
    pub scenario_file: String,
    pub default_cg_file: String,
    pub y254_platform: u16,
    pub ayumi_menu_fix: bool,
    pub allow_480i: bool,
    /// Boot-time CG preload mode when an Extended RAM Cartridge is present:
    /// `0` = off, `1` = auto (default, skips disks > 3 MiB), `2` = always.
    pub preload_cg: u8,
    pub bup_prefix: String,
    pub bgm_track_base: u8,
    pub cdda_track_base: u8,
    pub use_cd_audio_map: bool,
    /// Optional explicit music-page -> CD-DA track mapping (1-based music page index `1..=99`).
    pub track_overrides: [u8; 100],
    pub has_track_overrides: bool,
    pub verb_obj_file: String,
    /// PMS8 palette bank preservation mode:
    /// `0` = all banks (`0..16`), `1` = preserve banks 0 and 15 (Rance 4.1/4.2/Hashirionna 2),
    /// `2` = preserve banks 0..=1 and 14..=15 when `transparent >= 0` (`U` command, Mugen Houyou).
    pub pms_preserve_banks: u8,
    pub u_transp_28_to_12: bool,
    pub english: bool,
    pub is_yakata3_fd: bool,
    pub is_ningyo: bool,
}

impl GameConfig {
    pub fn default_config() -> Self {
        Self {
            sys_ver: 3,
            cg_format: 0,
            game_id: String::from("generic"),
            title: String::from("Alice Saturn"),
            scenario_file: String::from("ADISK.DAT"),
            default_cg_file: String::from("ACG.DAT"),
            y254_platform: 0,
            ayumi_menu_fix: false,
            allow_480i: true,
            preload_cg: 1,
            bup_prefix: String::from("ALICE"),
            bgm_track_base: 2,
            cdda_track_base: 2,
            use_cd_audio_map: true,
            track_overrides: [0; 100],
            has_track_overrides: false,
            verb_obj_file: String::from("AG00.DAT"),
            pms_preserve_banks: 0,
            u_transp_28_to_12: false,
            english: false,
            is_yakata3_fd: false,
            is_ningyo: false,
        }
    }

    pub fn parse(raw: &[u8]) -> Self {
        let mut cfg = Self::default_config();
        let text = core::str::from_utf8(raw).unwrap_or("");

        for line in text.lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"');

            if eq_ci(key, "sys_ver") {
                if let Some(n) = parse_u16(val) {
                    cfg.sys_ver = (n as u8).clamp(1, 3);
                }
            } else if eq_ci(key, "cg_format") {
                cfg.cg_format = if eq_ci(val, "gl3") {
                    1
                } else if eq_ci(val, "vsp") {
                    2
                } else if eq_ci(val, "vsp2l") {
                    3
                } else if eq_ci(val, "pms") {
                    4
                } else {
                    0
                };
            } else if eq_ci(key, "game_id") {
                cfg.game_id = String::from(val);
            } else if eq_ci(key, "title") {
                cfg.title = String::from(val);
            } else if eq_ci(key, "scenario_file") {
                cfg.scenario_file = to_upper_ascii(val);
            } else if eq_ci(key, "default_cg_file") {
                cfg.default_cg_file = to_upper_ascii(val);
            } else if eq_ci(key, "y254_platform") {
                if let Some(n) = parse_u16(val) {
                    cfg.y254_platform = n;
                }
            } else if eq_ci(key, "ayumi_menu_fix") {
                cfg.ayumi_menu_fix = parse_bool(val);
            } else if eq_ci(key, "allow_480i") {
                cfg.allow_480i = parse_bool(val);
            } else if eq_ci(key, "preload_cg") {
                cfg.preload_cg = if eq_ci(val, "false") || eq_ci(val, "off") || eq_ci(val, "no") || val == "0" {
                    0
                } else if eq_ci(val, "true") || eq_ci(val, "on") || eq_ci(val, "yes") || val == "2" {
                    2
                } else {
                    1
                };
            } else if eq_ci(key, "bup_prefix") {
                let mut p = to_upper_ascii(val);
                if p.len() > 7 {
                    p.truncate(7);
                }
                if !p.is_empty() {
                    cfg.bup_prefix = p;
                }
            } else if eq_ci(key, "bgm_track_base") {
                if let Some(n) = parse_u16(val) {
                    cfg.bgm_track_base = (n as u8).max(2);
                }
            } else if eq_ci(key, "cdda_track_base") {
                if let Some(n) = parse_u16(val) {
                    cfg.cdda_track_base = (n as u8).max(2);
                }
            } else if eq_ci(key, "use_cd_audio_map") {
                cfg.use_cd_audio_map = parse_bool(val);
            } else if eq_ci(key, "verb_obj_file") {
                cfg.verb_obj_file = to_upper_ascii(val);
            } else if eq_ci(key, "pms_preserve_banks") {
                if let Some(n) = parse_u16(val) {
                    cfg.pms_preserve_banks = (n as u8).min(2);
                }
            } else if eq_ci(key, "u_transp_28_to_12") {
                cfg.u_transp_28_to_12 = parse_bool(val);
            } else if eq_ci(key, "english") {
                cfg.english = parse_bool(val);
            } else if eq_ci(key, "is_yakata3_fd") {
                cfg.is_yakata3_fd = parse_bool(val);
            } else if eq_ci(key, "is_ningyo") {
                cfg.is_ningyo = parse_bool(val);
            } else if key.len() > 6 && eq_ci(&key[..6], "track_") {
                if let (Some(song), Some(trk)) = (parse_u16(&key[6..]), parse_u16(val)) {
                    if (1..=99).contains(&song) && trk <= 99 {
                        cfg.track_overrides[song as usize] = trk as u8;
                        cfg.has_track_overrides = true;
                    }
                }
            }
        }

        cfg
    }

    #[inline]
    pub fn is_game(&self, id: &str) -> bool {
        eq_ci(&self.game_id, id)
    }

    #[inline]
    pub fn is_system1_dps(&self) -> bool {
        self.sys_ver == 1
            && (self.is_game("dps")
                || (self.game_id.len() >= 6 && eq_ci(&self.game_id[..6], "dps_sg")))
    }

    #[inline]
    pub fn is_sdps(&self) -> bool {
        self.is_game("sdps_maria") || self.is_game("sdps_tono") || self.is_game("sdps_kaizoku")
    }

    #[inline]
    pub fn is_rance4_sys2(&self) -> bool {
        self.is_game("rance4") || self.is_game("rance4_opt")
    }

    #[inline]
    pub fn is_gakuen_senki(&self) -> bool {
        self.is_game("gakuen") || self.is_game("gakuen_eng") || self.is_game("gakuen_senki")
    }

    #[inline]
    pub fn is_ambivalenz(&self) -> bool {
        self.is_game("ambivalenz_fd") || self.is_game("ambivalenz_cd")
    }

    #[inline]
    pub fn is_funnybee_fd(&self) -> bool {
        self.is_game("funnybee_fd")
    }

    #[inline]
    pub fn is_funnybee_cd(&self) -> bool {
        self.is_game("funnybee_cd")
    }

    #[inline]
    pub fn is_little_vampire(&self) -> bool {
        self.is_game("little_vampire") || self.is_game("little_vampire_eng")
    }

    #[inline]
    pub fn is_rance2(&self) -> bool {
        self.is_game("rance2") || self.is_game("rance2_hint")
    }
}

pub fn eq_ci(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
}

pub fn to_upper_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        out.push(b.to_ascii_uppercase() as char);
    }
    out
}

fn parse_u16(s: &str) -> Option<u16> {
    if s.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc * 10 + (b - b'0') as u32;
        if acc > 65535 {
            return None;
        }
    }
    Some(acc as u16)
}

fn parse_bool(s: &str) -> bool {
    eq_ci(s, "true") || eq_ci(s, "yes") || eq_ci(s, "on") || s == "1"
}
