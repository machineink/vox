//! Material Symbols icons, by codepoint. The icon font (`fonts/MaterialSymbolsRounded-Filled.ttf`,
//! built by `tools/assets/build_icons.py`) draws each one: show an icon as text in the font
//! `HintStyle::icons`. The codepoints are the font's own, copied from its `.codepoints` file; the
//! test checks them against the list the build script records (`testdata/material_symbols.txt`).

/// An icon the game can draw. The names are the Material Symbols names in CamelCase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    DataAlert,
    PointScan,
    KeyVertical,
    MoveItem,
    Steppers,
    Stat0,
    Stat1,
    Stat2,
    Stat3,
    StatMinus1,
    StatMinus2,
    StatMinus3,
    Resize,
    ArrowsOutward,
    Upload,
    SingleArrow,
    Person,
    Group,
    Groups,
    ThumbUp,
    Share,
    Handshake,
    Mood,
    Sunny,
    Gavel,
    Diamond,
    Recycling,
    MonitorHeart,
    Workspaces,
    Recommend,
    Pill,
    Femur,
    Crossword,
    Stars,
    Explosion,
    HealthCross,
    CardioLoad,
    PersonCancel,
    WeatherHail,
    WeatherMix,
    Snowing,
    SnowingHeavy,
    WaterLux,
    Schedule,
    Navigation,
    ClearNight,
    PartlyCloudyDay,
    PartlyCloudyNight,
    Cloud,
    Foggy,
    RainyLight,
    Rainy,
    RainyHeavy,
}

/// Each icon with its Material Symbols name and its codepoint in the font.
const TABLE: [(Icon, &str, u32); 53] = [
    (Icon::DataAlert, "data_alert", 0xf7f6),
    (Icon::PointScan, "point_scan", 0xf70c),
    (Icon::KeyVertical, "key_vertical", 0xf51a),
    (Icon::MoveItem, "move_item", 0xf1ff),
    (Icon::Steppers, "steppers", 0xe9e7),
    (Icon::Stat0, "stat_0", 0xe697),
    (Icon::Stat1, "stat_1", 0xe698),
    (Icon::Stat2, "stat_2", 0xe699),
    (Icon::Stat3, "stat_3", 0xe69a),
    (Icon::StatMinus1, "stat_minus_1", 0xe69b),
    (Icon::StatMinus2, "stat_minus_2", 0xe69c),
    (Icon::StatMinus3, "stat_minus_3", 0xe69d),
    (Icon::Resize, "resize", 0xf707),
    (Icon::ArrowsOutward, "arrows_outward", 0xf72c),
    (Icon::Upload, "upload", 0xf09b),
    (Icon::SingleArrow, "single_arrow", 0xffed9),
    (Icon::Person, "person", 0xf0d3),
    (Icon::Group, "group", 0xea21),
    (Icon::Groups, "groups", 0xf233),
    (Icon::ThumbUp, "thumb_up", 0xf577),
    (Icon::Share, "share", 0xe80d),
    (Icon::Handshake, "handshake", 0xebcb),
    (Icon::Mood, "mood", 0xea22),
    (Icon::Sunny, "sunny", 0xe81a),
    (Icon::Gavel, "gavel", 0xe90e),
    (Icon::Diamond, "diamond", 0xead5),
    (Icon::Recycling, "recycling", 0xe760),
    (Icon::MonitorHeart, "monitor_heart", 0xeaa2),
    (Icon::Workspaces, "workspaces", 0xea0f),
    (Icon::Recommend, "recommend", 0xe9d2),
    (Icon::Pill, "pill", 0xe11f),
    (Icon::Femur, "femur", 0xf891),
    (Icon::Crossword, "crossword", 0xf5e5),
    (Icon::Stars, "stars", 0xe8d0),
    (Icon::Explosion, "explosion", 0xf685),
    (Icon::HealthCross, "health_cross", 0xf2c3),
    (Icon::CardioLoad, "cardio_load", 0xf4b9),
    (Icon::PersonCancel, "person_cancel", 0xf566),
    (Icon::WeatherHail, "weather_hail", 0xf67f),
    (Icon::WeatherMix, "weather_mix", 0xf60b),
    (Icon::Snowing, "snowing", 0xe80f),
    (Icon::SnowingHeavy, "snowing_heavy", 0xf61c),
    (Icon::WaterLux, "water_lux", 0xf874),
    (Icon::Schedule, "schedule", 0xefd6),
    (Icon::Navigation, "navigation", 0xe55d),
    (Icon::ClearNight, "clear_night", 0xf159),
    (Icon::PartlyCloudyDay, "partly_cloudy_day", 0xf172),
    (Icon::PartlyCloudyNight, "partly_cloudy_night", 0xf174),
    (Icon::Cloud, "cloud", 0xf15c),
    (Icon::Foggy, "foggy", 0xe818),
    (Icon::RainyLight, "rainy_light", 0xf61e),
    (Icon::Rainy, "rainy", 0xf176),
    (Icon::RainyHeavy, "rainy_heavy", 0xf61f),
];

impl Icon {
    /// The Material Symbols name, in snake_case, as the font's `.codepoints` file spells it.
    pub fn name(self) -> &'static str {
        TABLE.iter().find(|row| row.0 == self).map_or("", |row| row.1)
    }

    /// The character the icon font draws this icon with.
    pub fn glyph(self) -> char {
        TABLE.iter().find(|row| row.0 == self).and_then(|row| char::from_u32(row.2)).unwrap_or(char::REPLACEMENT_CHARACTER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The build script's record of the icons and their codepoints, `name hex` per line.
    const RECORD: &str = include_str!("../testdata/material_symbols.txt");

    fn record() -> Vec<(String, u32)> {
        RECORD
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let (name, hex) = l.split_once(' ')?;
                Some((name.to_string(), u32::from_str_radix(hex, 16).ok()?))
            })
            .collect()
    }

    #[test]
    fn every_icon_has_the_codepoint_the_build_script_recorded() {
        let record = record();
        assert_eq!(record.len(), TABLE.len(), "the same icons in the record and here");
        for (icon, name, cp) in TABLE {
            assert!(record.iter().any(|(n, c)| n == name && *c == cp), "{name} is {cp:x} in the record");
            assert_eq!(icon.glyph() as u32, cp, "{name} draws its own codepoint");
            assert_eq!(icon.name(), name);
        }
    }

    #[test]
    fn every_codepoint_is_a_char() {
        for (_, name, cp) in TABLE {
            assert!(char::from_u32(cp).is_some(), "{name}");
        }
    }
}
