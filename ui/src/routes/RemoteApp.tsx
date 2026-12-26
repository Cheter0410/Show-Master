// /remote – touch-first control surface for the iPad (role `control`).
import { useEffect, useState } from "react";
import { run, transport } from "../commands";
import { Checks } from "../components/Checks";
import { Clocks } from "../components/Clocks";
import { CueList } from "../components/CueList";
import { MasterFader, Meters } from "../components/Meters";
import { NextPanel } from "../components/NextPanel";
import { QuickEdit } from "../components/QuickEdit";
import { ModeDialogs, ModeSwitch } from "../desktop/ModeSwitch";
import { RehearsalBar } from "../components/RehearsalBar";
import { ConnDot, Notes } from "../components/Panels";
import { TimecodePanel } from "../components/TimecodePanel";
import { Transport } from "../components/Transport";
import { cueLabel, findCue } from "../cues";
import { IconCheck, IconChevronDown, IconChevronRight, IconEdit, IconEye, IconPlay, IconSave, IconUndo, IconUp } from "../components/icons";
import { keepScreenAwake, loadFlag, saveFlag } from "../platform";
import { currentListId, toast, useApp } from "../store";

type Tab = "cues" | "mix" | "tc" | "notes" | "checks";
const TABS: { id: Tab; label: string }[] = [
  { id: "cues", label: "Cues" }, { id: "mix", label: "Meters" }, { id: "tc", label: "Timecode" }, { id: "notes", label: "Notes" },
];
const CHECKS: { id: Tab; label: string } = { id: "checks", label: "Checks" };

export function RemoteApp() {
  const [chosen, setTab] = useState<Tab>("cues");
  const [follow, setFollow] = useState(true);
  const show = useApp((s) => s.doc?.show ?? null);
  const mode = useApp((s) => s.doc?.mode);
  // Checks are for rehearsal only: leaving it goes back to the cues.
  const rehearsal = mode === "rehearsal";
  const tab = chosen === "checks" && !rehearsal ? "cues" : chosen;
  const testing = useApp((s) => s.tick?.channel_test != null);
  const dirty = useApp((s) => s.doc?.dirty ?? false);
  const canUndo = useApp((s) => s.doc?.can_undo ?? false);
  const hasPath = useApp((s) => s.doc?.show_path != null);
  const [editing, setEditing] = useState<number | null>(null);
  const selectedId = useApp((s) => s.selection[0] ?? null);
  const playhead = useApp((s) => {
    const l = currentListId(s);
    return l != null ? s.doc?.playheads[String(l)] ?? null : null;
  });
  const selected = findCue(show, selectedId);
  // Phones: the four clocks fold into one line unless the user unfolds them (remembered per device).
  const [folded, setFoldedState] = useState(() => loadFlag("sm.remote.clocksFolded", true));
  const setFolded = (v: boolean) => {
    setFoldedState(v);
    saveFlag("sm.remote.clocksFolded", v);
  };
  useEffect(() => keepScreenAwake(), []);

  return (
    <div className={`remote${rehearsal ? " is-rehearsal" : ""}`} data-testid="remote-app">
      <header className="r-head">
        <ConnDot />
        <span className="r-title ellipsis">{show?.name ?? "Show Master"}</span>
        <button
          className="btn ghost r-undo"
          data-testid="r-undo"
          disabled={!canUndo || mode === "live"}
          title={mode === "live" ? "Undo works in Edit mode" : "Undo the last change"}
          onClick={() => void run({ cmd: "undo" })}
        >
          <IconUndo /> Undo
        </button>
        <button
          className={`btn r-save${dirty ? "" : " ghost"}`}
          data-testid="r-save"
          disabled={!dirty || !hasPath}
          title={hasPath ? "Save the show" : "Save the show on the host computer first"}
          onClick={() => void run({ cmd: "save_show" }).then((ok) => ok && toast("Show saved", "info", 2000))}
        >
          {dirty ? <IconSave /> : <IconCheck />} {dirty ? "Save" : "Saved"}
        </button>
        <ModeSwitch />
        <a className="btn ghost r-switch" href="/view" data-testid="to-view" title="Back to the read-only view">
          <IconEye /> View
        </a>
        <button className="btn ghost r-clock-toggle" aria-expanded={!folded} onClick={() => setFolded(!folded)} data-testid="clocks-toggle">
          {folded ? <IconChevronDown /> : <IconUp />} Clocks
        </button>
      </header>
      <RehearsalBar />
      <div className={`r-clocks${folded ? " folded" : ""}`}>
        <Clocks canControl={false} compact />
      </div>
      <div className="r-next">
        <NextPanel compact following={2} />
      </div>
      <div className="r-main">
        <nav className="r-tabs" role="tablist">
          {(rehearsal ? [...TABS, CHECKS] : TABS).map(({ id: t, label }) => (
            <button key={t} role="tab" aria-selected={tab === t} className={`r-tab${tab === t ? " on" : ""}`} onClick={() => setTab(t)} data-testid={`tab-${t}`}>
              {label}{t === "checks" && testing ? <i className="tab-playing" title="A test is playing" /> : null}
            </button>
          ))}
          {tab === "cues" ? (
            <button className={`r-tab r-follow${follow ? " on" : ""}`} aria-pressed={follow} onClick={() => setFollow(!follow)}>
              Follow
            </button>
          ) : null}
        </nav>
        <div className="r-body">
          {tab === "cues" ? <CueList variant="touch" selectable follow={follow} /> : null}
          {tab === "mix" ? (
            <div className="r-mix">
              <Meters canControl />
              <MasterFader canControl touch />
            </div>
          ) : null}
          {tab === "tc" ? <TimecodePanel /> : null}
          {tab === "notes" ? <Notes editable /> : null}
          {tab === "checks" ? <Checks /> : null}
        </div>
        {tab === "cues" ? (
          <div className={`r-selbar${selected ? "" : " is-empty"}`} data-testid="selbar">
            <span className="r-sel ellipsis">{selected ? <>Selected: <b>{cueLabel(selected)}</b></> : <span className="muted">Tap a cue to select it</span>}</span>
            <button className="btn big" data-testid="set-next" disabled={!selected || selected.id === playhead} onClick={() => selected && void transport.setPlayhead(selected.id)}>
              <IconChevronRight /> Set NEXT
            </button>
            <button className="btn big" data-testid="fire-selected" disabled={!selected} onClick={() => selected && void transport.startCue(selected.id)}>
              <IconPlay /> Fire selected
            </button>
            <button className="btn big" data-testid="edit-selected" disabled={!selected} onClick={() => selected && setEditing(selected.id)}>
              <IconEdit /> Edit
            </button>
          </div>
        ) : null}
      </div>
      <div className="r-transport">
        <Transport touch />
      </div>
      {editing != null ? <QuickEdit cueId={editing} onClose={() => setEditing(null)} /> : null}
      <ModeDialogs />
    </div>
  );
}
