// Rehearsal mode: the rehearsal controls above the dashboard (desktop browser and tablet),
// the note dialog and the list of rehearsal notes.
import { IconCheck, IconChevronRight, IconEdit, IconFlag, IconLeft, IconList, IconReset, IconSkipBack, IconTrash, IconX } from "./icons";
import { useState } from "react";
import type { RehearsalNote } from "../api";
import { run, send } from "../commands";
import { findCue } from "../cues";
import { toast, useApp } from "../store";
import { Modal } from "./Modal";

const NO_NOTES: RehearsalNote[] = [];

export function RehearsalBar() {
  const show = useApp((s) => s.doc?.show ?? null);
  const rehearsal = useApp((s) => s.doc?.mode === "rehearsal");
  const notes = useApp((s) => s.doc?.show.rehearsal_notes ?? NO_NOTES);
  // The audio cue the controls act on: the one started last that still plays.
  const current = useApp((s) => {
    const a = s.tick?.active ?? [];
    for (let i = a.length - 1; i >= 0; i--) {
      if (a[i].phase !== "running") continue;
      const c = findCue(s.doc?.show ?? null, a[i].cue);
      if (c?.kind.type === "audio") return c.id;
    }
    return null;
  });
  const [writing, setWriting] = useState(false);
  const [list, setList] = useState(false);
  if (!rehearsal) return null;
  const cue = findCue(show, current);
  const markers = cue?.kind.type === "audio" ? cue.kind.markers ?? [] : [];
  const playing = current != null;
  const open = notes.filter((n) => !n.done).length;
  const nudge = (seconds: number) => void run({ cmd: "nudge", seconds });
  return (
    <div className="rehearsal-bar" role="toolbar" aria-label="Rehearsal controls" data-testid="rehearsal-bar">
      <span className="rehearsal-badge">REHEARSAL</span>
      <span className="rb-group">
        {[-10, -5, 5, 10].map((s) => (
          <button key={s} className="btn" disabled={!playing} onClick={() => nudge(s)} title="Move the playing song; the timecode jumps with it" aria-label={s < 0 ? `Jump back ${-s} seconds` : `Jump ahead ${s} seconds`}>
            {s > 0 ? <IconChevronRight /> : <IconLeft />} {s > 0 ? `+${s}` : s} s
          </button>
        ))}
      </span>
      <span className="rb-group">
        <button className="btn" onClick={() => void run({ cmd: "again" })} title="Play again from where you last jumped to, or from the start" data-testid="again">
          <IconReset /> Again
        </button>
        <button className="btn" disabled={!playing} onClick={() => current != null && void run({ cmd: "seek_cue", cue: current, time: 0 })} title="Play the song from its start">
          <IconSkipBack /> From start
        </button>
      </span>
      <span className="rb-group">
        <button
          className="btn"
          disabled={!playing}
          title="A marker where the song plays now"
          data-testid="set-marker"
          onClick={() => {
            send({ cmd: "add_marker" }).then(
              () => toast("Marker set", "info", 2000),
              (e) => toast(`Set marker: ${String(e?.message ?? e)}`, "error"),
            );
          }}
        >
          <IconFlag /> Set marker
        </button>
        {cue
          ? markers.map((m, i) => (
              <button key={i} className="btn rb-marker" onClick={() => void run({ cmd: "jump_to_marker", cue: cue.id, marker: i })} title="Play from this marker (with the pre-roll)">
                <IconFlag /> {m.name || `Marker ${i + 1}`}
              </button>
            ))
          : null}
      </span>
      <span className="spacer" />
      <button className="btn" onClick={() => setWriting(true)} data-testid="note">
        <IconEdit /> Note…
      </button>
      <button className="btn" onClick={() => setList(true)} data-testid="notes">
        <IconList /> Notes ({open})
      </button>
      {writing ? <NoteDialog onClose={() => setWriting(false)} /> : null}
      {list ? <NotesList notes={notes} onClose={() => setList(false)} /> : null}
    </div>
  );
}

function NoteDialog({ onClose }: { onClose: () => void }) {
  const [text, setText] = useState("");
  const save = async () => {
    const t = text.trim();
    if (!t) return;
    if (await run({ cmd: "rehearsal_note", text: t })) {
      toast("Note saved", "info", 2000);
      onClose();
    }
  };
  return (
    <Modal
      title="Rehearsal note"
      onClose={onClose}
      testId="note-dialog"
      footer={
        <>
          <button className="btn" onClick={onClose}>
            <IconX /> Cancel
          </button>
          <button className="btn primary" disabled={!text.trim()} onClick={() => void save()}>
            <IconCheck /> Save note
          </button>
        </>
      }
    >
      <p className="muted small">Kept with the time, the cue playing and where it is.</p>
      <textarea
        data-autofocus
        className="note-text"
        rows={3}
        value={text}
        placeholder="Light too late in the bridge"
        aria-label="Note text"
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            void save();
          }
        }}
      />
    </Modal>
  );
}

function NotesList({ notes, onClose }: { notes: RehearsalNote[]; onClose: () => void }) {
  const open = notes.filter((n) => !n.done).length;
  return (
    <Modal title="Rehearsal notes" onClose={onClose} wide testId="notes-list">
      {notes.length === 0 ? (
        <p className="muted">No notes yet. Note… writes one down.</p>
      ) : (
        <>
          <p className="muted small">
            {open} open, {notes.length - open} done
          </p>
          <ul className="rnotes">
            {notes.map((n) => (
              <li key={n.id} className={n.done ? "done" : ""}>
                <input type="checkbox" checked={n.done} aria-label="Done" onChange={(e) => void run({ cmd: "update_note", id: n.id, done: e.target.checked })} />
                <span className="rnote-main">
                  <span className="rnote-text">{n.text}</span>
                  <span className="rnote-info muted small">{[n.time, n.cue_label ? `Cue ${n.cue_label}` : "", n.position].filter(Boolean).join(" · ")}</span>
                </span>
                <button className="btn small quiet danger" onClick={() => void run({ cmd: "delete_note", id: n.id })}>
                  <IconTrash /> Delete
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </Modal>
  );
}
