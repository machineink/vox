//! How the camera follows you, and the fixed cameras a level places (moved from client/mod.rs, G4).

use super::*;

/// How the camera follows you. vox-client's start begins in `Diablo` (see [`start_camera`]); a
/// `WorldClient` starts in `First`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamMode {
    /// Through your own eyes, the mouse (or right stick) looks round.
    First,
    /// Close behind your shoulder, the mouse looks round.
    Behind,
    /// From high up at an angle (like Diablo), zooming in and out; the mouse points at things.
    Diablo,
}

impl CamMode {
    /// The next view, round the three.
    pub fn next(self) -> CamMode {
        match self {
            CamMode::First => CamMode::Behind,
            CamMode::Behind => CamMode::Diablo,
            CamMode::Diablo => CamMode::First,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CamMode::First => "View: first person",
            CamMode::Behind => "View: behind",
            CamMode::Diablo => "View: from above",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            CamMode::First => "first",
            CamMode::Behind => "behind",
            CamMode::Diablo => "diablo",
        }
    }
}

/// A fixed camera for a place in the world: while you're in its zone the camera moves there
/// and either looks at a point or follows you with its eyes.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub name: String,
    /// the zone, in blocks (inclusive)
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// where the camera stands and what it looks at, m (no look: it watches you)
    pub at: Vec3,
    pub look: Option<Vec3>,
}

impl Shot {
    pub(super) fn from_json(v: &serde_json::Value) -> Option<Shot> {
        let v3 = |k: &str| -> Option<[f32; 3]> {
            let a = v.get(k)?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        let zone = v.get("zone")?;
        let z3 = |k: &str| -> Option<[f32; 3]> {
            let a = zone.get(k)?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        let (a, b) = (z3("from")?, z3("to")?);
        Some(Shot {
            name: v.get("name").and_then(|n| n.as_str()).unwrap_or("shot").to_string(),
            from: std::array::from_fn(|i| a[i].min(b[i])),
            to: std::array::from_fn(|i| a[i].max(b[i]) + 1.0),
            at: Vec3::from(v3("at")?),
            look: v3("look").map(Vec3::from),
        })
    }

    pub(super) fn contains(&self, p: [f32; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.from[i] && p[i] < self.to[i])
    }
}

/// The camera a start begins in: `--camera first|behind|diablo` if given, else first person for a
/// `--witness` or `--script` run or a measurement or picture run (`VOX_FRAME_LOG`,
/// `VOX_SCREENSHOT`, `VOX_SCREENSHOT_SIZE` set), else the view from above. Those runs look
/// and shoot as if in first person, so they keep it unless `--camera` says otherwise. `env_set`
/// says whether an environment variable is set, so a test need not change the real environment.
/// Only `vox-client` calls it: a `WorldClient` starts in first person, as Vox Stream wants.
pub fn start_camera(args: &[String], env_set: &dyn Fn(&str) -> bool) -> CamMode {
    let asked = args.iter().position(|a| a == "--camera").and_then(|i| args.get(i + 1));
    let scripted = args.iter().any(|a| a == "--witness" || a == "--script" || a.starts_with("--script="));
    let plain_run = ["VOX_FRAME_LOG", "VOX_SCREENSHOT", "VOX_SCREENSHOT_SIZE"].iter().any(|k| env_set(k));
    match asked.map(String::as_str) {
        Some("first") => CamMode::First,
        Some("behind") => CamMode::Behind,
        Some("diablo") => CamMode::Diablo,
        _ if scripted || plain_run => CamMode::First,
        _ => CamMode::Diablo,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn no_env(_: &str) -> bool {
        false
    }

    #[test]
    fn world_client_starts_first_and_the_client_start_is_diablo() {
        // the type itself starts in first person (Vox Stream builds it as is); the client's start picks the view
        assert_eq!(WorldClient::new(None, "me".into()).cam_mode, CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client", "--name", "Sam"]), &no_env), CamMode::Diablo);
    }

    #[test]
    fn cam_mode_default_for_a_witness_or_script_run_is_first() {
        assert_eq!(start_camera(&args(&["vox-client", "--witness"]), &no_env), CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client", "--script", "a.witness"]), &no_env), CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client", "--script=a.witness"]), &no_env), CamMode::First);
    }

    #[test]
    fn cam_mode_default_for_a_measurement_run_is_first() {
        let only = |name: &'static str| move |k: &str| k == name;
        assert_eq!(start_camera(&args(&["vox-client"]), &only("VOX_FRAME_LOG")), CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client", "--camera", "diablo"]), &only("VOX_FRAME_LOG")), CamMode::Diablo);
    }

    #[test]
    fn cam_mode_default_for_a_picture_run_is_first() {
        let only = |name: &'static str| move |k: &str| k == name;
        assert_eq!(start_camera(&args(&["vox-client"]), &only("VOX_SCREENSHOT")), CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client"]), &only("VOX_SCREENSHOT_SIZE")), CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client", "--camera", "behind"]), &only("VOX_SCREENSHOT")), CamMode::Behind);
    }

    #[test]
    fn cam_mode_default_is_set_by_camera_flag() {
        assert_eq!(start_camera(&args(&["vox-client", "--camera", "first"]), &no_env), CamMode::First);
        assert_eq!(start_camera(&args(&["vox-client", "--camera", "behind"]), &no_env), CamMode::Behind);
        assert_eq!(start_camera(&args(&["vox-client", "--witness", "--camera", "diablo"]), &no_env), CamMode::Diablo);
        assert_eq!(start_camera(&args(&["vox-client", "--camera", "sideways"]), &no_env), CamMode::Diablo);
    }
}
