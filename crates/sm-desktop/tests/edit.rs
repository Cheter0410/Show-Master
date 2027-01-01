//! Edit mode: cue table, add row and inspector against a real runtime.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{settle, shot, Env};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use serde_json::Value;
use sm_core::model::CueList;
use sm_desktop::edit::table::{move_command, DropPos, DropTarget};
use sm_desktop::App;

/// Top-level cues of the first list: (id, number, name, type).
fn cues(env: &Env) -> Vec<(u64, String, String, String)> {
    env.state()["show"]["cue_lists"][0]["cues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"].as_u64().unwrap(),
                c["number"].as_str().unwrap().to_string(),
                c["name"].as_str().unwrap().to_string(),
                c["kind"]["type"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn id_of(env: &Env, number: &str) -> u64 {
    cues(env)
        .into_iter()
        .find(|c| c.1 == number)
        .map(|c| c.0)
        .unwrap()
}

fn harness(env: &Env) -> Harness<'static, App> {
    env.harness()
}

/// "Add <kind> cue": a button on wide windows, inside the "Add cue" menu otherwise.
fn add_cue(h: &mut Harness<'static, App>, kind: &str) {
    let label = format!("Add {kind} cue");
    if h.query_by_label(&label).is_none() {
        h.get_by_label("Add cue").click();
        settle(h);
    }
    h.get_by_label(&label).click();
}

fn find_cue(s: &Value, id: u64) -> Option<Value> {
    fn rec(cues: &[Value], id: u64) -> Option<Value> {
        for c in cues {
            if c["id"].as_u64() == Some(id) {
                return Some(c.clone());
            }
            if let Some(ch) = c["kind"]["children"].as_array() {
                if let Some(f) = rec(ch, id) {
                    return Some(f);
                }
            }
        }
        None
    }
    s["show"]["cue_lists"]
        .as_array()?
        .iter()
        .find_map(|l| rec(l["cues"].as_array()?, id))
}

#[test]
fn selecting_a_row_shows_the_inspector() {
    let env = Env::demo();
    let mut h = harness(&env);
    assert!(h.query_by_label("Cue name").is_none());
    h.get_by_label("Cue 7 Note").click();
    settle(&mut h);
    assert_eq!(h.state().view.selection, vec![id_of(&env, "7")]);
    h.get_by_label("Cue name");
    h.get_by_label("Basic tab");
    h.get_by_label("Timing tab");
    // Clicking the empty space below the rows clears the selection.
    let rect = h.get_by_label("Cue 7 Note").rect();
    h.hover_at(rect.center() + egui::vec2(0.0, 120.0));
    h.drag_at(rect.center() + egui::vec2(0.0, 120.0));
    h.drop_at(rect.center() + egui::vec2(0.0, 120.0));
    settle(&mut h);
    assert!(h.state().view.selection.is_empty());
    assert!(h.query_by_label("Cue name").is_none());
}

#[test]
fn renaming_in_the_inspector_updates_the_show() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "1");
    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Cue name").click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label("Cue name").type_text("Opening");
    settle(&mut h);
    // Nothing is sent while typing.
    assert_eq!(find_cue(&env.state(), id).unwrap()["name"], "Intro");
    h.key_press(egui::Key::Enter);
    env.wait(&mut h, "renamed", |s| {
        find_cue(s, id).is_some_and(|c| c["name"] == "Opening")
    });
    h.get_by_label("Cue 1 Opening");
}

#[test]
fn invalid_timecode_trigger_is_not_sent() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "4");
    h.get_by_label("Cue 4 Long").click();
    settle(&mut h);
    h.get_by_label("Timing tab").click();
    settle(&mut h);
    h.get_by_label("TC trigger time").click();
    settle(&mut h);
    h.get_by_label("TC trigger time").type_text("99:00:00:00");
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    assert!(find_cue(&env.state(), id).unwrap()["tc_trigger"].is_null());
    h.get_by_label("TC trigger time").click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label("TC trigger time").type_text("01:00:10:00");
    h.key_press(egui::Key::Enter);
    env.wait(&mut h, "tc trigger set", |s| {
        find_cue(s, id).is_some_and(|c| c["tc_trigger"] == "01:00:10:00")
    });
}

#[test]
fn add_row_adds_a_memo_after_the_selection_and_selects_it() {
    let env = Env::demo();
    let mut h = harness(&env);
    let before = cues(&env).len();
    h.get_by_label("Cue 2 Fade intro").click();
    settle(&mut h);
    add_cue(&mut h, "memo");
    env.wait(&mut h, "memo added", |s| {
        s["show"]["cue_lists"][0]["cues"].as_array().unwrap().len() == before + 1
    });
    settle(&mut h);
    let list = cues(&env);
    assert_eq!(list[2].3, "memo", "inserted after the selected cue");
    assert_eq!(h.state().view.selection, vec![list[2].0]);
}

#[test]
fn delete_hotkey_removes_the_selected_cue() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "7");
    h.get_by_label("Cue 7 Note").click();
    settle(&mut h);
    h.key_press(egui::Key::Delete);
    env.wait(&mut h, "cue deleted", |s| find_cue(s, id).is_none());
    assert!(h.query_by_label("Cue 7 Note").is_none());
}

/// Opens the menu of a routing cell and clicks into its level field.
fn open_level(h: &mut Harness<'static, App>) {
    h.get_by_label("Route L to R").click_secondary();
    settle(h);
    h.get_by_label("Crosspoint level").click();
    settle(h);
    settle(h);
    assert!(h.query_by_label("Crosspoint level").is_some(), "stays open");
}

/// A click into the level field closed the menu: no level could be typed.
#[test]
fn a_routing_level_can_be_typed() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "1");
    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Routing tab").click();
    settle(&mut h);
    let level = |s: &serde_json::Value| {
        let c = find_cue(s, id)?;
        let all = c["kind"]["routing"].as_array()?;
        let p = all.iter().find(|p| p["src"] == 0 && p["out"] == 1)?;
        p["db"].as_f64()
    };
    // What was in the field is replaced by what is typed.
    open_level(&mut h);
    h.get_by_label("Crosspoint level").type_text("-4.5");
    settle(&mut h);
    shot(&mut h, "routing-level");
    h.key_press(egui::Key::Enter);
    env.wait(&mut h, "-4.5 dB", |s| level(s) == Some(-4.5));
    settle(&mut h);
    assert!(h.query_by_label("Crosspoint level").is_none());
    // Left with a click elsewhere: it counts too.
    open_level(&mut h);
    h.get_by_label("Crosspoint level").type_text("-7");
    settle(&mut h);
    h.get_by_label("Routing tab").click();
    env.wait(&mut h, "-7 dB", |s| level(s) == Some(-7.0));
    settle(&mut h);
    // Escape drops it.
    open_level(&mut h);
    h.get_by_label("Crosspoint level").type_text("-20");
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    settle(&mut h);
    assert!(h.query_by_label("Crosspoint level").is_none());
    assert_eq!(level(&env.state()), Some(-7.0));
    // The levels in the menu still work.
    h.get_by_label("Route L to R").click_secondary();
    settle(&mut h);
    h.get_by_label("-3 dB").click();
    env.wait(&mut h, "-3 dB", |s| level(s) == Some(-3.0));
}

#[test]
fn routing_cell_click_toggles_a_crosspoint() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "1");
    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Routing tab").click();
    settle(&mut h);
    // Default routing L->L, R->R; add L->R.
    h.get_by_label("Route L to R").click();
    env.wait(&mut h, "routing set", |s| {
        find_cue(s, id).is_some_and(|c| {
            let r = c["kind"]["routing"].as_array().cloned().unwrap_or_default();
            r.len() == 3
                && r.iter()
                    .any(|p| p["src"] == 0 && p["out"] == 1 && p["db"] == 0.0)
        })
    });
    // And off again.
    h.get_by_label("Route L to R").click();
    env.wait(&mut h, "crosspoint removed", |s| {
        find_cue(s, id).is_some_and(|c| c["kind"]["routing"].as_array().unwrap().len() == 2)
    });
    h.get_by_label("Default routing").click();
    env.wait(&mut h, "default routing", |s| {
        find_cue(s, id).is_some_and(|c| c["kind"]["routing"].as_array().unwrap().is_empty())
    });
}

#[test]
fn gutter_click_sets_the_playhead() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "4");
    // Children of groups cannot be the playhead: no gutter button for them.
    assert!(h.query_by_label("Set playhead to Bed").is_none());
    h.get_by_label("Set playhead to 4 Long").click();
    env.wait(&mut h, "playhead moved", |s| {
        s["playheads"]
            .as_object()
            .unwrap()
            .values()
            .any(|v| v.as_u64() == Some(id))
    });
}

#[test]
fn armed_checkbox_disarms_the_cue() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "5");
    h.get_by_label("Armed 5 Start TC").click();
    env.wait(&mut h, "disarmed", |s| {
        find_cue(s, id).is_some_and(|c| c["armed"] == false)
    });
}

#[test]
fn groups_collapse_and_ctrl_click_selects_several() {
    let env = Env::demo();
    let mut h = harness(&env);
    h.get_by_label("Cue Bed");
    h.get_by_label("Collapse group 3 Scene").click();
    settle(&mut h);
    assert!(h.query_by_label("Cue Bed").is_none());
    h.get_by_label("Expand group 3 Scene").click();
    settle(&mut h);
    h.get_by_label("Cue Bed");

    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Cue 4 Long")
        .click_modifiers(egui::Modifiers::COMMAND);
    settle(&mut h);
    assert_eq!(h.state().view.selection.len(), 2);
    h.get_by_label("2 cues selected");
    // Bulk edit: disarm both.
    let (a, b) = (id_of(&env, "1"), id_of(&env, "4"));
    h.get_by_label("Disarm all").click();
    env.wait(&mut h, "both disarmed", |s| {
        [a, b]
            .iter()
            .all(|id| find_cue(s, *id).is_some_and(|c| c["armed"] == false))
    });
}

#[test]
fn dragging_a_row_reorders_the_list() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "7");
    let from = h.get_by_label("Cue 7 Note").rect().center();
    let to = h.get_by_label("Cue 1 Intro").rect();
    let target = egui::pos2(from.x, to.top() + 3.0);
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        h.hover_at(from + (target - from) * t);
        h.step();
    }
    h.drop_at(target);
    env.wait(&mut h, "cue moved to the top", |s| {
        s["show"]["cue_lists"][0]["cues"][0]["id"].as_u64() == Some(id)
    });
}

#[test]
fn move_command_semantics() {
    let env = Env::demo();
    let list: CueList =
        serde_json::from_value(env.state()["show"]["cue_lists"][0].clone()).unwrap();
    let group = id_of(&env, "3");
    let note = id_of(&env, "7");
    let intro = id_of(&env, "1");
    // Into a group: appended to its children.
    let v = move_command(&list, &[note], DropTarget::Row(group, DropPos::Into))
        .unwrap()
        .unwrap();
    assert_eq!(v["parent"], group);
    assert_eq!(v["index"], 2);
    // After the first cue at top level.
    let v = move_command(&list, &[note], DropTarget::Row(intro, DropPos::After))
        .unwrap()
        .unwrap();
    assert_eq!(v["parent"], Value::Null);
    assert_eq!(v["index"], 1);
    // A group cannot go into its own child.
    let bed = list.cues[2].children()[0].id;
    assert!(move_command(&list, &[group], DropTarget::Row(bed, DropPos::After)).is_err());
    // Send it and check the server agrees.
    let mut h = harness(&env);
    let v = move_command(&list, &[note], DropTarget::Row(group, DropPos::Into))
        .unwrap()
        .unwrap();
    h.state_mut().cmd(v);
    env.wait(&mut h, "moved into group", |s| {
        let g = &s["show"]["cue_lists"][0]["cues"][2];
        g["kind"]["children"][2]["id"].as_u64() == Some(note)
    });
}

#[test]
fn fade_tab_shows_target_and_level() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "2");
    h.get_by_label("Cue 2 Fade intro").click();
    settle(&mut h);
    h.get_by_label("Fade tab").click();
    settle(&mut h);
    h.get_by_label("Fade duration");
    // Uncheck "fade level": the level becomes "unchanged" (null).
    h.get_by_label("Fade changes level").click();
    env.wait(&mut h, "level unchanged", |s| {
        find_cue(s, id).is_some_and(|c| c["kind"]["gain_db"].is_null())
    });
}

#[test]
fn every_inspector_tab_draws_with_the_default_fonts() {
    // kittest panics on any glyph the bundled fonts lack.
    let env = Env::demo();
    let mut h = env.harness();
    for row in [
        "Cue 1 Intro",
        "Cue 2 Fade intro",
        "Cue 3 Scene",
        "Cue Desk note",
        "Cue 5 Start TC",
        "Cue 6 Stop Long",
        "Cue 7 Note",
    ] {
        h.get_by_label(row).click();
        settle(&mut h);
        for tab in [
            "Basic tab",
            "Timing tab",
            "Audio tab",
            "Routing tab",
            "Fade tab",
            "MIDI tab",
            "Timecode tab",
            "Control tab",
            "Group tab",
        ] {
            if let Some(t) = h.query_by_label(tab) {
                t.click();
                settle(&mut h);
            }
        }
        h.get_by_label(row).click_secondary();
        settle(&mut h);
        h.key_press(egui::Key::Escape);
        settle(&mut h);
    }
    // Waveform finished loading (or failed) without trouble.
    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Audio tab").click();
    for _ in 0..20 {
        settle(&mut h);
    }
    h.get_by_label("Waveform");
}

#[test]
fn double_click_on_the_name_edits_inline_and_escape_cancels() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "7");
    let row = h.get_by_label("Cue 7 Note").rect();
    // Name column starts after gutter, status, number and type columns.
    let p = egui::pos2(
        row.left() + 52.0 + 26.0 + 58.0 + 74.0 + 30.0,
        row.center().y,
    );
    let double_click = |h: &mut Harness<'static, App>| {
        // Explicit input times: the harness otherwise reports none, and
        // egui needs them to recognise a double click.
        let t0 = h.ctx.input(|i| i.time) + 1.0;
        h.hover_at(p);
        h.step();
        for (n, pressed) in [true, false, true, false].into_iter().enumerate() {
            let input = h.input_mut();
            input.time = Some(t0 + n as f64 * 0.05);
            input.events.push(egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        settle(h);
    };
    double_click(&mut h);
    h.get_by_label("Inline cue name").type_text("Changed");
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert!(h.query_by_label("Inline cue name").is_none());
    assert_eq!(find_cue(&env.state(), id).unwrap()["name"], "Note");
    double_click(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label("Inline cue name").type_text("Standby");
    h.key_press(egui::Key::Enter);
    env.wait(&mut h, "renamed inline", |s| {
        find_cue(s, id).is_some_and(|c| c["name"] == "Standby")
    });
}

#[test]
fn lists_can_be_added_renamed_and_switched() {
    let env = Env::demo();
    let mut h = harness(&env);
    h.get_by_label("Lists").click();
    settle(&mut h);
    h.get_by_label("New cue list…").click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label("List name").type_text("Interval");
    settle(&mut h);
    h.get_by_label("Create").click();
    env.wait(&mut h, "list added", |s| {
        s["show"]["cue_lists"].as_array().unwrap().len() == 2
    });
    settle(&mut h);
    // The new (empty) list is shown, with tabs for both lists.
    let new_list = env.state()["show"]["cue_lists"][1]["id"].as_u64();
    assert_eq!(h.state().view.list, new_list);
    h.get_by_label("Cue list Interval");
    assert!(h.query_by_label("Cue 1 Intro").is_none());
    h.get_by_label("Cue list Main").click();
    settle(&mut h);
    h.get_by_label("Cue 1 Intro");
    // Rename through the tab's context menu.
    h.get_by_label("Cue list Interval").click_secondary();
    settle(&mut h);
    h.get_by_label("Rename…").click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label("List name").type_text("Act 2");
    h.key_press(egui::Key::Enter);
    env.wait(&mut h, "list renamed", |s| {
        s["show"]["cue_lists"][1]["name"] == "Act 2"
    });
}

#[test]
fn fade_routing_levels_can_be_added_and_copied_from_the_target() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "2");
    h.get_by_label("Cue 2 Fade intro").click();
    settle(&mut h);
    h.get_by_label("Fade tab").click();
    settle(&mut h);
    h.get_by_label("Add level").click();
    env.wait(&mut h, "one crosspoint", |s| {
        find_cue(s, id).is_some_and(|c| {
            c["kind"]["crosspoints"]
                .as_array()
                .is_some_and(|a| a.len() == 1)
        })
    });
    h.get_by_label("Start from target's routing").click();
    env.wait(&mut h, "target routing copied", |s| {
        // Stereo audio target -> two outputs in the default stereo patch.
        find_cue(s, id).is_some_and(|c| {
            c["kind"]["crosspoints"]
                .as_array()
                .is_some_and(|a| a.len() == 2)
        })
    });
    h.get_by_label("Clear").click();
    env.wait(&mut h, "cleared", |s| {
        find_cue(s, id).is_some_and(|c| {
            c["kind"]["crosspoints"]
                .as_array()
                .is_some_and(|a| a.is_empty())
        })
    });
}

#[test]
fn stepping_the_playhead_in_edit_mode_selects_that_cue() {
    let env = Env::demo();
    let mut h = harness(&env);
    let second = id_of(&env, "2");
    h.key_press(egui::Key::ArrowDown);
    env.wait(&mut h, "playhead on cue 2", |s| {
        s["playheads"]
            .as_object()
            .is_some_and(|p| p.values().any(|v| v.as_u64() == Some(second)))
    });
    settle(&mut h);
    assert_eq!(h.state().view.selection, vec![second]);
}

#[test]
fn cues_can_be_deleted_with_the_toolbar_button_and_backspace() {
    let env = Env::demo();
    let mut h = harness(&env);
    let seven = id_of(&env, "7");
    let five = id_of(&env, "5");
    // Toolbar button.
    h.get_by_label("Cue 7 Note").click();
    settle(&mut h);
    h.get_by_label("Delete selected cues").click();
    env.wait(&mut h, "cue 7 gone", |s| find_cue(s, seven).is_none());
    // Backspace (the Mac "delete" key), not in the show's hotkey list.
    h.get_by_label("Cue 5 Start TC").click();
    settle(&mut h);
    h.key_press(egui::Key::Backspace);
    env.wait(&mut h, "cue 5 gone", |s| find_cue(s, five).is_none());
    // Inspector button.
    let four = id_of(&env, "4");
    h.get_by_label("Cue 4 Long").click();
    settle(&mut h);
    h.get_by_label("Delete this cue").click();
    env.wait(&mut h, "cue 4 gone", |s| find_cue(s, four).is_none());
}

#[test]
fn osc_cue_is_added_and_edited_in_the_inspector() {
    let env = Env::demo();
    let mut h = harness(&env);
    let before = cues(&env).len();
    add_cue(&mut h, "osc");
    env.wait(&mut h, "osc added", |s| {
        s["show"]["cue_lists"][0]["cues"].as_array().unwrap().len() == before + 1
    });
    settle(&mut h);
    let id = *h.state().view.selection.first().unwrap();
    h.get_by_label("OSC tab").click();
    settle(&mut h);
    for (label, text) in [
        ("OSC address, e.g. /cue/1/start", "/cue/5/start"),
        ("Separated by spaces: 12 = int, 0.5 = float, true/false, text = string, \"in quotes\" for spaces", "5 0.5 \"two words\""),
        ("UDP port the receiver listens on", "53000"),
    ] {
        h.get_by_label(label).click();
        settle(&mut h);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_label(label).type_text(text);
        h.key_press(egui::Key::Enter);
        settle(&mut h);
    }
    env.wait(&mut h, "osc edited", |s| {
        find_cue(s, id).is_some_and(|c| {
            let k = &c["kind"];
            k["address"] == "/cue/5/start"
                && k["port"] == 53000
                && k["args"] == serde_json::json!([5, 0.5, "two words"])
        })
    });
    // An address without "/" is refused.
    let label = "OSC address, e.g. /cue/1/start";
    h.get_by_label(label).click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label(label).type_text("oops");
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    assert_eq!(
        find_cue(&env.state(), id).unwrap()["kind"]["address"],
        "/cue/5/start"
    );
}

#[test]
fn beamweave_cue_goes_to_a_scene() {
    let env = Env::demo();
    let mut h = harness(&env);
    let before = cues(&env).len();
    add_cue(&mut h, "beamweave");
    env.wait(&mut h, "added", |s| {
        s["show"]["cue_lists"][0]["cues"].as_array().unwrap().len() == before + 1
    });
    settle(&mut h);
    let id = *h.state().view.selection.first().unwrap();
    h.get_by_label("Beamweave tab").click();
    settle(&mut h);
    h.get_by_value("GO (next scene)").click();
    settle(&mut h);
    h.get_by_label("Go to scene").click();
    settle(&mut h);
    let scene = "Number (from 1) or name of the scene in Beamweave";
    h.get_by_label(scene).click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_label(scene).type_text("Act 2 / Sky");
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    env.wait(&mut h, "scene", |s| {
        find_cue(s, id).is_some_and(|c| {
            c["kind"]["address"] == "/beamweave/scene"
                && c["kind"]["args"] == serde_json::json!(["Act 2 / Sky"])
                && c["kind"]["port"] == 9000
        })
    });
    common::shot(&mut h, "sm-beamweave-cue");
}

#[test]
fn touch_select_mode_taps_add_and_remove_cues() {
    let env = Env::demo();
    let mut h = harness(&env);
    h.state_mut()
        .prefs
        .set_touch(sm_desktop::prefs::TouchPref::On);
    settle(&mut h);
    h.get_by_label("Select several cues").click();
    settle(&mut h);
    for label in ["Cue 1 Intro", "Cue 2 Fade intro", "Cue 4 Long"] {
        h.get_by_label(label).click();
        settle(&mut h);
    }
    let want = vec![id_of(&env, "1"), id_of(&env, "2"), id_of(&env, "4")];
    assert_eq!(h.state().view.selection, want);
    // A second tap removes the cue again.
    h.get_by_label("Cue 2 Fade intro").click();
    settle(&mut h);
    assert_eq!(h.state().view.selection, vec![want[0], want[2]]);
    // "Done" ends the mode: a tap selects one cue again.
    h.get_by_label("Select several cues").click();
    settle(&mut h);
    // (a row near the top: the bulk inspector covers the lower rows)
    h.get_by_label("Cue 3 Scene").click();
    settle(&mut h);
    assert_eq!(h.state().view.selection, vec![id_of(&env, "3")]);
}

#[test]
fn copy_and_paste_cues_with_the_keyboard() {
    let env = Env::demo();
    let mut h = harness(&env);
    let before = cues(&env).len();
    h.get_by_label("Cue 2 Fade intro").click();
    settle(&mut h);
    h.input_mut().events.push(egui::Event::Copy);
    // The copied text goes to the system clipboard in the same pass.
    h.run_steps(1);
    let copied = h
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        });
    let text = copied.expect("nothing copied");
    assert!(text.contains("\"showmaster\":\"cues\""));
    // Paste after cue 7 (as from another show: the text is all it needs).
    h.get_by_label("Cue 7 Note").click();
    settle(&mut h);
    h.input_mut().events.push(egui::Event::Paste(text));
    env.wait(&mut h, "pasted", |s| {
        s["show"]["cue_lists"][0]["cues"].as_array().unwrap().len() == before + 1
    });
    settle(&mut h);
    let list = cues(&env);
    let pasted = &list[list.iter().position(|c| c.2 == "Note").unwrap() + 1];
    assert_eq!(pasted.2, "Fade intro");
    // The copy's fade target is the original target cue (same show: found by number).
    let state = env.state();
    let copy = find_cue(&state, pasted.0).unwrap();
    assert_eq!(copy["kind"]["target"], id_of(&env, "1"));
    assert_eq!(h.state().view.selection, vec![pasted.0]);
}

/// Press at `from`, move to `to` in steps, release (a drag; `from == to` = a click).
fn pointer_drag(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
    let t0 = h.ctx.input(|i| i.time) + 1.0;
    h.hover_at(from);
    h.step();
    let mut n = 0.0;
    let mut ev = |h: &mut Harness<'static, App>, e: egui::Event| {
        n += 1.0;
        let input = h.input_mut();
        input.time = Some(t0 + n * 0.05);
        input.events.push(e);
        h.step();
    };
    let press = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    ev(h, press(from, true));
    if from != to {
        for i in 1..=6 {
            ev(
                h,
                egui::Event::PointerMoved(from + (to - from) * (i as f32 / 6.0)),
            );
        }
    }
    ev(h, press(to, false));
    settle(h);
}

#[test]
fn waveform_click_sets_the_playhead_and_the_strip_draws_a_loop() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "1");
    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Audio tab").click();
    for _ in 0..10 {
        settle(&mut h);
    }
    let w = h.get_by_label("Waveform").rect();
    let at = |f: f32, y: f32| egui::pos2(w.left() + w.width() * f, y);
    // Intro is 2 s: a click at 50 % loads it to 1 s, the markers stay.
    let mid = at(0.5, w.center().y - 10.0);
    pointer_drag(&mut h, mid, mid);
    env.wait(&mut h, "loaded to 1 s", |s| {
        s["loaded"][id.to_string()]
            .as_f64()
            .is_some_and(|t| (t - 1.0).abs() < 0.02)
    });
    let kind = find_cue(&env.state(), id).unwrap()["kind"].clone();
    assert_eq!(kind["start"], 0.0);
    assert!(kind["end"].is_null());
    // Dragging in the bottom strip from 25 % to 75 % makes a loop 0.5 .. 1.5 s.
    let y = w.bottom() - 5.0;
    pointer_drag(&mut h, at(0.25, y), at(0.75, y));
    env.wait(&mut h, "loop drawn", |s| {
        let v = &find_cue(s, id).unwrap()["kind"]["loops"][0];
        v["start"].as_f64().is_some_and(|x| (x - 0.5).abs() < 0.03)
            && v["end"].as_f64().is_some_and(|x| (x - 1.5).abs() < 0.03)
    });
    // Dragging inside it moves it by 10 % (0.2 s), length kept.
    pointer_drag(&mut h, at(0.5, y), at(0.6, y));
    env.wait(&mut h, "loop moved", |s| {
        let v = &find_cue(s, id).unwrap()["kind"]["loops"][0];
        v["start"].as_f64().is_some_and(|x| (x - 0.7).abs() < 0.03)
            && v["end"].as_f64().is_some_and(|x| (x - 1.7).abs() < 0.03)
    });
    // A second drag in free space adds a second loop after it (1.8 .. 1.95 s).
    pointer_drag(&mut h, at(0.9, y), at(0.975, y));
    env.wait(&mut h, "second loop drawn", |s| {
        let l = &find_cue(s, id).unwrap()["kind"]["loops"];
        l.as_array().is_some_and(|a| a.len() == 2)
            && l[1]["start"]
                .as_f64()
                .is_some_and(|x| (x - 1.8).abs() < 0.03)
            && l[0]["release_on_go"] == true
    });
    // The in point still moves by its handle.
    pointer_drag(&mut h, at(0.0, w.center().y), at(0.1, w.center().y));
    env.wait(&mut h, "in point moved", |s| {
        find_cue(s, id).unwrap()["kind"]["start"]
            .as_f64()
            .is_some_and(|x| (x - 0.2).abs() < 0.03)
    });
}

#[test]
fn waveform_zoom_in_and_out() {
    let env = Env::demo();
    let mut h = harness(&env);
    let id = id_of(&env, "1");
    h.get_by_label("Cue 1 Intro").click();
    settle(&mut h);
    h.get_by_label("Audio tab").click();
    for _ in 0..10 {
        settle(&mut h);
    }
    assert!(
        h.query_by_label("Waveform overview").is_none(),
        "not zoomed yet"
    );
    // Two steps in: a quarter of the 2 s file, centred (0.75 .. 1.25 s).
    h.get_by_label("Zoom in").click();
    settle(&mut h);
    h.get_by_label("Zoom in").click();
    settle(&mut h);
    h.get_by_label("Waveform overview");
    let w = h.get_by_label("Waveform").rect();
    let at = |f: f32| egui::pos2(w.left() + w.width() * f, w.center().y - 10.0);
    // A click at the left edge of the zoomed view is 0.75 s into the file.
    pointer_drag(&mut h, at(0.02), at(0.02));
    env.wait(&mut h, "loaded near 0.76 s", |s| {
        s["loaded"][id.to_string()]
            .as_f64()
            .is_some_and(|t| (t - 0.76).abs() < 0.02)
    });
    h.get_by_label("Zoom out").click();
    settle(&mut h);
    h.get_by_label("Fit").click();
    settle(&mut h);
    assert!(
        h.query_by_label("Waveform overview").is_none(),
        "whole file again"
    );
}

/// Rehearsal mode: the dashboard with the rehearsal bar - jump ahead, a
/// marker, a note.
#[test]
fn rehearsal_mode_bar_jumps_and_takes_notes() {
    use sm_core::model::{AudioCue, Cue, CueKind, Marker, Show};
    let media = tempfile::tempdir().unwrap();
    let wav = media.path().join("song.wav");
    common::write_wav(&wav, 40.0);
    let mut show = Show::default();
    let id = show.alloc_id();
    show.cue_lists[0].cues.push(Cue {
        id,
        number: "1".into(),
        name: "Song".into(),
        kind: CueKind::Audio(AudioCue {
            file: wav.to_string_lossy().into_owned(),
            file_duration: Some(40.0),
            markers: vec![
                Marker {
                    name: "Verse".into(),
                    time: 5.0,
                },
                Marker {
                    name: "Bridge".into(),
                    time: 30.0,
                },
            ],
            ..AudioCue::default()
        }),
        ..Cue::default()
    });
    let env = Env::start(show);
    let mut h = harness(&env);
    h.get_by_label("REHEARSAL").click();
    env.wait(&mut h, "rehearsal mode", |s| s["mode"] == "rehearsal");
    let go = sm_server::runtime::parse_command(serde_json::json!({ "cmd": "go" })).unwrap();
    env.rt
        .block_on(
            env.handle
                .command(go, sm_server::runtime::Role::Admin, "test"),
        )
        .unwrap();
    let elapsed = |h: &Harness<'static, App>| {
        h.state()
            .client
            .tick
            .active
            .iter()
            .find(|a| a.cue == id)
            .map_or(-1.0, |a| a.elapsed)
    };
    let until = |h: &mut Harness<'static, App>, what: &str, f: &dyn Fn(f64) -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !f(elapsed(h)) {
            assert!(
                std::time::Instant::now() < deadline,
                "{what}: {}",
                elapsed(h)
            );
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        settle(h);
    };
    until(&mut h, "playing", &|e| e >= 0.0);
    h.get_by_label("Jump ahead 10 seconds").click();
    until(&mut h, "10 s on", &|e| (10.0..14.0).contains(&e));
    h.get_by_label("Jump to marker 2").click();
    until(&mut h, "at the bridge", &|e| (30.0..34.0).contains(&e));
    common::shot(&mut h, "sm-rehearsal");
    h.get_by_label("Note…").click();
    settle(&mut h);
    h.get_by_label("Note text").type_text("Light too late");
    settle(&mut h);
    h.key_press(egui::Key::Enter);
    env.wait(&mut h, "note saved", |s| {
        s["show"]["rehearsal_notes"][0]["text"] == "Light too late"
            && s["show"]["rehearsal_notes"][0]["cue_label"] == "1 Song"
    });
}

/// Light buttons are added in Edit and pressed in Rehearsal; the output test starts and stops
/// there; Live has neither.
#[test]
fn light_buttons_and_output_test() {
    let env = Env::demo();
    let mut h = harness(&env);
    h.state_mut().live.light_window = true;
    settle(&mut h);
    let fill = |h: &mut Harness<'static, App>, field: &str, text: &str| {
        h.get_by_label(field).click();
        settle(h);
        h.get_by_label(field).type_text(text);
        settle(h);
    };
    fill(&mut h, "Light button name", "Work light");
    h.get_by_label("Add light button").click();
    settle(&mut h);
    // Nothing is sent half filled in.
    h.get_by_label("Command is missing");
    fill(&mut h, "Light button value", "Go+ Sequence 101");
    fill(&mut h, "Console IP address", "127.0.0.1");
    h.get_by_label("Add light button").click();
    env.wait(&mut h, "light list", |s| {
        let l = &s["show"]["cue_lists"][1];
        l["light"] == true
            && l["test"] == true
            && l["cues"][0]["name"] == "Work light"
            && l["cues"][0]["kind"]["address"] == "/cmd"
    });
    common::shot(&mut h, "sm-light-edit");
    h.get_by_label("REHEARSAL").click();
    env.wait(&mut h, "rehearsal mode", |s| s["mode"] == "rehearsal");
    h.get_by_label("Checks").click();
    settle(&mut h);
    common::shot(&mut h, "sm-light");
    h.get_by_label("Work light").click();
    settle(&mut h);
    h.get_by_label("Test outputs").click();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while h
        .state()
        .client
        .tick
        .channel_test
        .as_ref()
        .is_none_or(|t| t.output != 1)
    {
        assert!(std::time::Instant::now() < deadline, "test not playing");
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settle(&mut h);
    common::shot(&mut h, "sm-output-test");
    h.get_by_label("Stop output test").click();
    settle(&mut h);
    settle(&mut h);
    h.get_by_label("Test outputs");
    // Live has no such tab, although it was in front.
    let c = &mut h.state_mut().client;
    c.send(serde_json::json!({ "cmd": "set_mode", "mode": "live", "force": true }));
    env.wait(&mut h, "live mode", |s| s["mode"] == "live");
    settle(&mut h);
    assert!(h.query_by_label("Checks").is_none());
    assert!(h.query_by_label("Test outputs").is_none());
}

/// An edit and the switch to Rehearsal in the same frame: the edit goes first, every time.
#[test]
fn commands_of_one_frame_keep_their_order() {
    let env = Env::demo();
    let mut h = harness(&env);
    let c = &mut h.state_mut().client;
    c.poll();
    let rounds = 100;
    for i in 0..rounds {
        c.send(serde_json::json!({ "cmd": "set_mode", "mode": "edit" }));
        c.send(
            serde_json::json!({ "cmd": "update_show", "patch": { "name": format!("Show {i}") } }),
        );
        c.send(serde_json::json!({ "cmd": "set_mode", "mode": "rehearsal" }));
    }
    let mut replies = Vec::new();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while replies.len() < rounds * 3 {
        assert!(std::time::Instant::now() < end, "{} replies", replies.len());
        replies.extend(c.poll());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let refused: Vec<_> = replies.iter().filter(|(_, r)| r.is_err()).collect();
    assert!(refused.is_empty(), "{refused:?}");
    env.wait(&mut h, "last name", |s| {
        s["mode"] == "rehearsal" && s["show"]["name"] == format!("Show {}", rounds - 1)
    });
}

/// The other checks of the Checks tab: one output, the show check, timecode, test pictures.
#[test]
fn checks_tab() {
    let env = Env::demo();
    let mut h = harness(&env);
    settle(&mut h);
    let lantern = serde_json::json!({ "type": "osc", "host": "127.0.0.1", "port": 53199, "address": "/lantern/go" });
    let c = &mut h.state_mut().client;
    c.send(serde_json::json!({ "cmd": "add_light_button", "name": "Slides", "kind": lantern }));
    c.send(serde_json::json!({ "cmd": "update_show", "patch": { "timecode": { "ltc_enabled": true, "ltc_channel": 1 } } }));
    c.send(serde_json::json!({ "cmd": "set_mode", "mode": "rehearsal" }));
    env.wait(&mut h, "rehearsal mode", |s| s["mode"] == "rehearsal");
    h.get_by_label("Checks").click();
    settle(&mut h);
    h.get_by_label("Check now").click();
    env.wait(&mut h, "checked", |s| {
        s["checks"]["busy"] == false && s["checks"]["network"][0]["name"] == "Lantern"
    });
    h.get_by_label("Test timecode").scroll_to_me();
    settle(&mut h);
    h.get_by_label("Test timecode").click();
    for _ in 0..200 {
        h.step();
        if h.state().client.tick.tc_test {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settle(&mut h);
    common::shot(&mut h, "sm-checks");
    h.get_by_label("Stop timecode test").click();
    settle(&mut h);
    h.get_by_label("Test output 2").scroll_to_me();
    settle(&mut h);
    h.get_by_label("Test output 2").click();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !matches!(&h.state().client.tick.channel_test, Some(t) if t.output == 2) {
        assert!(std::time::Instant::now() < end, "output 2 does not play");
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
