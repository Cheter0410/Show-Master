//! `GET /api/v1/health`: a short answer for a monitor (Pulse) about whether
//! this computer is ready for the show. Read-only and without a login, so it
//! holds no PINs, tokens or paths; names of the show and its cues only when
//! the view page needs no PIN either.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sm_core::model::Show;
use sm_core::preflight::{self, Severity};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Looking for the audio files touches the disk: asked more often, the last
/// answer about the show is given again.
const FOR: Duration = Duration::from_secs(5);

/// The part about the show file.
#[derive(Clone, Default)]
struct ShowPart {
    hash: String,
    cues: usize,
    missing_files: usize,
    errors: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Health(Arc<Mutex<Option<(Instant, ShowPart)>>>);

/// The same on two computers that run the same show. Audio device and remote
/// settings belong to the computer (and PINs do not go out, not even hashed).
fn show_hash(show: &Value) -> String {
    let mut s = show.clone();
    if let Some(o) = s.get_mut("settings").and_then(Value::as_object_mut) {
        o.remove("audio");
        o.remove("remote");
    }
    Sha256::digest(s.to_string().as_bytes())
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().or_else(|| x["name"].as_str()))
        .map(str::to_string)
        .collect()
}

fn show_part(state: &Value) -> ShowPart {
    let value = &state["show"];
    let Ok(show) = serde_json::from_value::<Show>(value.clone()) else {
        return ShowPart::default();
    };
    let audio = &state["audio"];
    let dir = state["show_path"]
        .as_str()
        .and_then(|p| Path::new(p).parent());
    let env = preflight::Environment {
        show_dir: dir,
        audio_device: (audio["is_null"] != true)
            .then(|| audio["device"].as_str().unwrap_or_default().to_string()),
        audio_channels: audio["channels"].as_u64().unwrap_or(0) as usize,
        midi_ports: strings(&state["midi"]["ports"]),
        midi_inputs: strings(&state["inputs"]["midi_ports"]),
        audio_inputs: None,
    };
    let errors: Vec<String> = preflight::check(&show, &env)
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.message)
        .collect();
    ShowPart {
        hash: show_hash(value),
        cues: {
            // Also those inside groups.
            let mut n = 0;
            show.for_each_cue(|_, _| n += 1);
            n
        },
        missing_files: errors
            .iter()
            .filter(|e| e.contains(": file not found: "))
            .count(),
        errors,
    }
}

impl Health {
    /// Reads the disk: call it off the async threads.
    pub fn json(&self, version: &str, state: &Value, tick: &Value) -> Value {
        let part = {
            let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            match &*last {
                Some((at, p)) if at.elapsed() < FOR => p.clone(),
                _ => {
                    let p = show_part(state);
                    *last = Some((Instant::now(), p.clone()));
                    p
                }
            }
        };
        let open = state["show"]["settings"]["remote"]["view_pin"]
            .as_str()
            .is_none_or(str::is_empty);
        let audio = &state["audio"];
        let link = &state["remote"]["link"];
        let mut v = json!({
            "app": "show-master",
            "version": version,
            "mode": state["mode"],
            "saved": state["show_path"].is_string() && state["dirty"] != true,
            "show_hash": part.hash,
            "cues": part.cues,
            "missing_files": part.missing_files,
            "errors": part.errors.len(),
            "cue_errors": state["errors"].as_object().map_or(0, |e| e.len()),
            "running": tick["active"].as_array().map_or(0, Vec::len),
            "audio": {
                "silent": audio["is_null"],
                "device": audio["device"],
                "sample_rate": audio["sample_rate"],
                "error": audio["error"].is_string(),
                "underruns": tick["underruns"],
                "cpu": tick["cpu"],
            },
            "timecode": { "running": tick["tc"]["running"], "source": tick["tc"]["source"] },
            "link": {
                "role": link["role"],
                "connected": link["connected"],
                "taken_over": link["taken_over"],
                "backup_took_over": link["backup_took_over"],
            },
        });
        if open {
            v["show"] = state["show"]["name"].clone();
            v["problems"] = json!(part.errors.iter().take(5).collect::<Vec<_>>());
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_about_the_show_not_the_computer() {
        let a = json!({ "name": "A", "settings": { "audio": { "device": "x" }, "remote": { "control_pin": "1234" }, "go": 1 } });
        let mut b = a.clone();
        b["settings"]["audio"]["device"] = json!("y");
        b["settings"]["remote"]["control_pin"] = json!("9");
        assert_eq!(show_hash(&a), show_hash(&b));
        assert_eq!(show_hash(&a).len(), 12);
        b["settings"]["go"] = json!(2);
        assert_ne!(show_hash(&a), show_hash(&b));
    }

    #[test]
    fn cues_in_groups_count_too() {
        let mut show = Show::default();
        let memo = |id| sm_core::model::Cue {
            id,
            ..Default::default()
        };
        let mut group = memo(1);
        group.kind = sm_core::model::CueKind::Group(sm_core::model::GroupCue {
            children: vec![memo(2), memo(3)],
            ..Default::default()
        });
        show.cue_lists[0].cues.push(group);
        assert_eq!(show_part(&json!({ "show": show })).cues, 3);
    }
}
