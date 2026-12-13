//! The sky glyphs: the time of day, the wind and the weather as three icons, bottom left of the
//! pixel HUD over the minimap (`crate::hud::HudCorner`), each with a short label ("16:30", "4 m/s", "12°"). They replace the line of numbers
//! the status text used to carry (temperature, humidity, dew point, wind, visibility), which was
//! hard to read on a handheld; the whole line is still the control page's `world:weather` answer.
//!
//! - Time: a clock, tinted warm by day, rose at dawn and dusk and pale blue by night (the sun's
//!   height as the sky draws it, so a planet's season moves dawn), and the hour. Left out in Limbo,
//!   where the hour changes nothing you can see.
//! - Wind: an arrow turned the way the wind blows, seen from the camera (up: it blows the way you
//!   look, at your back), and its speed. Faint in still air, when the label says "calm".
//! - Weather: a picture of what the sky is doing where you stand (clear, partly cloudy, overcast,
//!   fog, rain or snow, by night a moon for the sun), and the temperature.
//!
//! Drawn only with [`crate::hud::HudPlugin`] (it needs the icon font); without it the status text
//! keeps the old line ([`crate::client::hud`]).

use bevy::prelude::*;
use vox_core::weather::Air;

use crate::{
    client::WorldClient,
    icons::Icon,
    input::{
        UiMode,
        hints::{HintStyle, pixel_shadow},
    },
    outdoors::{Outdoors, Style},
    way_hint::relative_bearing,
};

/// Rain (mm/h) under which the sky counts as dry, as the status line always had it.
const WET_MM_H: f32 = 0.2;
/// Rain or snow (mm/h) from which it is drawn light, then heavy.
const STEADY_MM_H: f32 = 1.0;
const HEAVY_MM_H: f32 = 4.0;
/// At or under this temperature (°C) what falls is snow, as the status line always had it.
const SNOW_C: f32 = 0.5;
/// Visibility (m) under which the glyph shows fog.
const FOG_M: f32 = 1000.0;
/// Cloud cover under which the sky is clear, and from which it is overcast.
const CLEAR_COVER: f32 = 0.3;
const OVERCAST_COVER: f32 = 0.7;
/// Wind (m/s) under which the air is calm.
const CALM_M_S: f32 = 0.5;
/// The sine of the sun's height over which it is day, and under which it is night; between, dawn
/// or dusk (about 5 and -7 degrees).
const DAY_SUN: f32 = 0.08;
const NIGHT_SUN: f32 = -0.12;

const ICON_PX: f32 = 24.0;
const LABEL_PX: f32 = 16.0;
const LABEL: Color = Color::srgb(0.96, 0.96, 0.98);

/// The part of the day the sun's height says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayPart {
    Day,
    Twilight,
    Night,
}

/// The part of the day for the sine of the sun's height.
pub fn day_part(sun_height: f32) -> DayPart {
    if sun_height > DAY_SUN {
        DayPart::Day
    } else if sun_height > NIGHT_SUN {
        DayPart::Twilight
    } else {
        DayPart::Night
    }
}

/// The clock's tint for the part of the day.
pub fn clock_tint(part: DayPart) -> Color {
    match part {
        DayPart::Day => Color::srgb(1.0, 0.84, 0.42),
        DayPart::Twilight => Color::srgb(1.0, 0.62, 0.52),
        DayPart::Night => Color::srgb(0.7, 0.8, 1.0),
    }
}

/// "16:30" for 16.5 hours. The hour wraps at 24.
pub fn clock_label(hours: f32) -> String {
    let minutes = (hours.rem_euclid(24.0) * 60.0) as u32 % (24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The wind's speed over the ground (m/s): its level part.
pub fn wind_speed(a: &Air) -> f32 {
    a.wind[0].hypot(a.wind[2])
}

/// "calm" in still air, else the speed in whole metres a second.
pub fn wind_label(speed: f32) -> String {
    if speed < CALM_M_S { "calm".to_string() } else { format!("{speed:.0} m/s") }
}

/// How far to turn the arrow (radians, clockwise on screen, as `UiTransform` turns) so that it
/// points the way the wind blows, seen from a camera turned `cam_yaw`: 0 when it blows the way
/// you look.
pub fn wind_turn(cam_yaw: f32, wind: [f32; 3]) -> f32 {
    // the bearing is counter-clockwise (to the left is positive); the screen turns clockwise
    -relative_bearing(cam_yaw, wind[0], wind[2])
}

/// The picture of the weather in `a`, under a sky `cover` clouded (0-1), by night or by day.
pub fn weather_icon(a: &Air, cover: f32, night: bool) -> Icon {
    if a.rain > WET_MM_H {
        let heavy = a.rain >= HEAVY_MM_H;
        return if a.temperature < SNOW_C {
            if heavy { Icon::SnowingHeavy } else { Icon::Snowing }
        } else if heavy {
            Icon::RainyHeavy
        } else if a.rain >= STEADY_MM_H {
            Icon::Rainy
        } else {
            Icon::RainyLight
        };
    }
    if a.visibility < FOG_M {
        return Icon::Foggy;
    }
    match (cover, night) {
        (c, false) if c < CLEAR_COVER => Icon::Sunny,
        (c, true) if c < CLEAR_COVER => Icon::ClearNight,
        (c, false) if c < OVERCAST_COVER => Icon::PartlyCloudyDay,
        (c, true) if c < OVERCAST_COVER => Icon::PartlyCloudyNight,
        _ => Icon::Cloud,
    }
}

/// The weather glyph's tint: the sun's gold, the moon's blue, rain's blue, snow and cloud white.
pub fn weather_tint(icon: Icon) -> Color {
    match icon {
        Icon::Sunny | Icon::PartlyCloudyDay => Color::srgb(1.0, 0.84, 0.42),
        Icon::ClearNight | Icon::PartlyCloudyNight => Color::srgb(0.7, 0.8, 1.0),
        Icon::RainyLight | Icon::Rainy | Icon::RainyHeavy => Color::srgb(0.6, 0.8, 1.0),
        _ => Color::srgb(0.92, 0.94, 0.98),
    }
}

/// "12°" (Celsius, whole degrees; "-0" is written "0").
pub fn temperature_label(c: f32) -> String {
    let t = c.round();
    format!("{}°", if t == 0.0 { 0.0 } else { t })
}

#[derive(Component)]
struct SkyRoot;
/// One of the three: its icon, and the label beside it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Time,
    Wind,
    Weather,
}
#[derive(Component)]
struct GlyphIcon(Glyph);
#[derive(Component)]
struct GlyphLabel(Glyph);

fn spawn(mut commands: Commands, style: Res<HintStyle>, corner: Res<crate::hud::HudCorner>) {
    let font = TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(LABEL_PX), ..default() };
    let icon = TextFont { font: style.icons.clone().into(), font_size: bevy::text::FontSize::Px(ICON_PX), ..default() };
    commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(14.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(crate::hud::FRAME),
            Pickable::IGNORE,
            Visibility::Hidden,
            SkyRoot,
            ChildOf(corner.sky),
        ))
        .with_children(|row| {
            for g in [Glyph::Time, Glyph::Wind, Glyph::Weather] {
                row.spawn((Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(4.0), ..default() }, g))
                    .with_children(|chip| {
                        let first = match g {
                            Glyph::Time => Icon::Schedule,
                            Glyph::Wind => Icon::Navigation,
                            Glyph::Weather => Icon::Sunny,
                        };
                        chip.spawn((Text::new(first.glyph().to_string()), icon.clone(), TextColor(LABEL), pixel_shadow(), UiTransform::default(), GlyphIcon(g)));
                        chip.spawn((Text::new(""), font.clone(), TextColor(LABEL), pixel_shadow(), GlyphLabel(g)));
                    });
            }
        });
}

/// What the three show this frame, or None to hide them.
struct Shown {
    clock: Option<(String, Color)>,
    wind: (String, f32, f32),
    weather: (Icon, String),
}

fn read(w: &WorldClient, out: &Outdoors) -> Option<Shown> {
    let a = w.air()?;
    let part = day_part(out.sun_height());
    // Limbo's hour changes nothing you can see
    let clock = (out.style != Style::Limbo).then(|| (clock_label(out.hours), clock_tint(part)));
    let speed = wind_speed(&a);
    let wind = (wind_label(speed), wind_turn(w.cam_yaw, a.wind), if speed < CALM_M_S { 0.45 } else { 1.0 });
    let weather = (weather_icon(&a, out.cover(), part == DayPart::Night), temperature_label(a.temperature));
    Some(Shown { clock, wind, weather })
}

#[allow(clippy::type_complexity)]
fn update(
    w: Res<WorldClient>,
    out: Res<Outdoors>,
    mode: Res<UiMode>,
    mut root: Query<&mut Visibility, (With<SkyRoot>, Without<Glyph>)>,
    mut chips: Query<(&Glyph, &mut Visibility), Without<SkyRoot>>,
    mut icons: Query<(&GlyphIcon, &mut Text, &mut TextColor, &mut UiTransform), Without<GlyphLabel>>,
    mut labels: Query<(&GlyphLabel, &mut Text), Without<GlyphIcon>>,
) {
    let playing = w.active() && w.ready && !w.watch && *mode == UiMode::Game;
    let shown = if playing { read(&w, &out) } else { None };
    let want = if shown.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut root {
        v.set_if_neq(want);
    }
    let Some(s) = shown else { return };
    for (g, mut v) in &mut chips {
        let on = *g != Glyph::Time || s.clock.is_some();
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (GlyphIcon(g), mut text, mut colour, mut turn) in &mut icons {
        let (glyph, tint, angle) = match g {
            Glyph::Time => (Icon::Schedule, s.clock.as_ref().map_or(LABEL, |c| c.1), 0.0),
            Glyph::Wind => (Icon::Navigation, LABEL.with_alpha(s.wind.2), s.wind.1),
            Glyph::Weather => (s.weather.0, weather_tint(s.weather.0), 0.0),
        };
        let glyph = glyph.glyph().to_string();
        if text.0 != glyph {
            text.0 = glyph;
        }
        colour.set_if_neq(TextColor(tint));
        let rot = Rot2::radians(angle);
        if turn.rotation != rot {
            turn.rotation = rot;
        }
    }
    for (GlyphLabel(g), mut text) in &mut labels {
        let label = match g {
            Glyph::Time => s.clock.as_ref().map_or(String::new(), |c| c.0.clone()),
            Glyph::Wind => s.wind.0.clone(),
            Glyph::Weather => s.weather.1.clone(),
        };
        if text.0 != label {
            text.0 = label;
        }
    }
}

/// The sky glyphs, bottom left over the minimap. Added by [`crate::hud::HudPlugin`].
pub struct SkyHudPlugin;

impl Plugin for SkyHudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, update);
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    fn air(temperature: f32, rain: f32, visibility: f32) -> Air {
        Air {
            temperature,
            humidity: 0.6,
            dew_point: 5.0,
            wind: [0.0; 3],
            cloud: 0.0,
            rain,
            puddles: 0.0,
            snow: 0.0,
            visibility,
            pressure: 1013.0,
            cumulus: 0.0,
            shade: 0.0,
        }
    }

    #[test]
    fn the_clock_reads_hours_and_minutes_and_wraps() {
        assert_eq!(clock_label(16.5), "16:30");
        assert_eq!(clock_label(0.0), "00:00");
        assert_eq!(clock_label(23.999), "23:59");
        assert_eq!(clock_label(24.25), "00:15");
        assert_eq!(clock_label(-1.0), "23:00");
    }

    #[test]
    fn the_sun_height_gives_day_twilight_and_night() {
        assert_eq!(day_part(0.8), DayPart::Day);
        assert_eq!(day_part(0.0), DayPart::Twilight);
        assert_eq!(day_part(-0.5), DayPart::Night);
    }

    #[test]
    fn still_air_is_calm_and_wind_is_whole_metres() {
        assert_eq!(wind_label(0.2), "calm");
        assert_eq!(wind_label(3.6), "4 m/s");
        let mut a = air(10.0, 0.0, 20_000.0);
        a.wind = [3.0, 9.0, 4.0];
        assert!((wind_speed(&a) - 5.0).abs() < 1e-5, "the rising part is left out");
    }

    #[test]
    fn the_arrow_points_up_for_a_tailwind_and_turns_clockwise_to_the_right() {
        // yaw 0 looks -z: a wind blowing to -z blows the way you look
        assert!(wind_turn(0.0, [0.0, 0.0, -5.0]).abs() < 1e-4);
        // blowing to +x is to your right: a quarter turn clockwise
        assert!((wind_turn(0.0, [5.0, 0.0, 0.0]) - FRAC_PI_2).abs() < 1e-4);
        assert!((wind_turn(0.0, [-5.0, 0.0, 0.0]) + FRAC_PI_2).abs() < 1e-4);
        // a headwind points down
        assert!((wind_turn(0.0, [0.0, 0.0, 5.0]).abs() - PI).abs() < 1e-4);
        // turn to face +x (yaw -PI/2) and the same wind is a tailwind
        assert!(wind_turn(-FRAC_PI_2, [5.0, 0.0, 0.0]).abs() < 1e-4);
    }

    #[test]
    fn rain_and_snow_go_before_fog_and_cloud() {
        assert_eq!(weather_icon(&air(12.0, 0.5, 500.0), 0.9, false), Icon::RainyLight);
        assert_eq!(weather_icon(&air(12.0, 2.0, 20_000.0), 0.9, false), Icon::Rainy);
        assert_eq!(weather_icon(&air(12.0, 6.0, 20_000.0), 0.9, false), Icon::RainyHeavy);
        assert_eq!(weather_icon(&air(-3.0, 0.5, 20_000.0), 0.9, false), Icon::Snowing);
        assert_eq!(weather_icon(&air(-3.0, 6.0, 20_000.0), 0.9, false), Icon::SnowingHeavy);
        // a trace is dry, as the status line had it
        assert_eq!(weather_icon(&air(12.0, 0.1, 20_000.0), 0.1, false), Icon::Sunny);
        assert_eq!(weather_icon(&air(12.0, 0.0, 400.0), 0.1, false), Icon::Foggy);
    }

    #[test]
    fn the_cover_and_the_night_pick_the_dry_sky() {
        let dry = air(12.0, 0.0, 20_000.0);
        assert_eq!(weather_icon(&dry, 0.1, false), Icon::Sunny);
        assert_eq!(weather_icon(&dry, 0.1, true), Icon::ClearNight);
        assert_eq!(weather_icon(&dry, 0.5, false), Icon::PartlyCloudyDay);
        assert_eq!(weather_icon(&dry, 0.5, true), Icon::PartlyCloudyNight);
        assert_eq!(weather_icon(&dry, 0.9, false), Icon::Cloud);
        assert_eq!(weather_icon(&dry, 0.9, true), Icon::Cloud);
    }

    #[test]
    fn temperatures_are_whole_degrees_without_a_minus_zero() {
        assert_eq!(temperature_label(12.4), "12°");
        assert_eq!(temperature_label(-0.3), "0°");
        assert_eq!(temperature_label(-4.6), "-5°");
    }
}
