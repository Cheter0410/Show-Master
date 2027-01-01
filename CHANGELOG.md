# Changelog

## 1.13.3

- Routing of an audio cue: a level can be typed again. The menu of a cell closed as soon as you clicked into the field.
  What is typed counts with Enter or a click elsewhere; Escape drops it.

## 1.13.2

- **Output test:** the computer's own voice says the names (Linux needs espeak-ng for it), a man's where there is one.
  Recordings of your own come first: WAV files in `speech/own` next to the settings, named like what is said, such as
  `front-left.wav`.

## 1.13.1

- **Output test:** usual names of outputs are understood, also short or German: "Atmo" is said as Atmo Speakers, "Mon L"
  and "Monitor links" as Monitor Left, "Out 3" as Output 3.
- A try with recorded names, taken out again in 1.13.2.

## 1.13.0

- **Markers in the waveform** above the cue list in Rehearsal and Live: a line with its name for each marker of the audio
  cue, as in the editor. A name with no room before the next one is left out, its line stays.
- **Output test:** the subwoofer test now comes last, after all outputs have said their names, and plays on both main
  outputs at the same time (together as loud as one output before). Center and other outputs no longer have one.

## 1.12.2

- Fixed: two commands sent by the window at the same moment, such as a changed value and the switch to Rehearsal, could
  swap places, and the change was refused. They now always take effect in the order they were made.

## 1.12.1

- The cue type **Maestro** is gone. Since version 2, Maestro takes no commands: it exports the click track as an audio
  file, and Show Master plays it like any other. Maestro cues in saved shows stay as they are and now appear as OSC cues,
  with a note in the inspector. They still send the same message, for a computer that runs Maestro 1.

## 1.12.0

More on the **Checks** tab (Rehearsal only, also on the tablet):

- **Show check:** *Check now* shows at a glance whether everything is there: audio interface, files, MIDI, timecode,
  cues, the backup computer, and every device on the network the show talks to (lighting console, projectors, Lantern,
  Beamweave). Each line is OK, to be checked, or a problem, with the reason.
- **One output, over and over:** a button for each output repeats its name until you have found the speaker.
- **Timecode test:** sends LTC and MTC from 23:50:00:00 for a minute, away from the show's own times. No cue starts.
- **Test picture** on the outputs of Lantern and Beamweave, for each of them. Needs Lantern 1.6 and Beamweave 2.1;
  older versions ignore it, and Lantern refuses it while it is in Live itself.
- All of it is blocked in Live. Going Live ends a running test and switches the test pictures off.

## 1.11.0

- New tab **Checks** next to the cues, in Rehearsal only (also on the tablet), for what is tried out before a show.
- **Output test** on that tab: every output says its name, "Front Left" and
  "Front Right" with two outputs, the names of the patch with more. The front outputs add a subwoofer test: "This is a
  subwoofer test", then 5 seconds of brown noise with a high cut at 100 Hz. The computer speaks each name once and
  keeps it for all shows. Blocked in Live: switching to Live ends a running test, and no test starts while cues play.
- **Light buttons** on that tab: work light, a test run or anything else programmed on
  the lighting console, at one press. By network (grandMA3, ETC Eos, ChamSys MagicQ, any OSC message), MIDI Show
  Control or timecode. Add them in Edit: Lists > Light buttons… Blocked in Live; a timecode started this way stops there.
- Fix: a fade cue keeps its effect when you jump in the song (-10 s, +5 s, markers, Again). A fade that is still
  running goes on. Only "From start" plays the song at its own level again.
- Fix: a fade during a loop holds after the loop, also in Live. The song came back at its own level.
- iPad: the rehearsal bar is at the top across the full width; it left a gap at the bottom.
- The rehearsal bar scrolls when a song has many markers, instead of drawing over itself.

## 1.10.1

- **Linux:** runs on Ubuntu 22.04 and newer (and other distributions from glibc 2.31 on), not only on the newest
  ones like Arch.
- On desktops that leave the window frame to the program (Ubuntu's GNOME under Wayland) the window has a proper
  title bar with its name and the usual buttons.

## 1.10.0

- New cue type "Beamweave" for projection mapping: GO, Back, a scene by number or name, blackout, master
  level with a fade, play, pause and restart of the videos, clear. Works like the Lantern cue: this computer
  or one found on the network. Needs Beamweave 1.4 or newer.
- GO while the show is paused lifts the pause: everything that was paused plays on together with the new cue.
- Backup computer: a GO that arrives more than half a second late no longer starts its cue. The playhead
  moves on, so the next GO is the right one on both computers, and the log says how late it was.
- A new control PIN logs out every device, paired ones too. The show computer itself stays logged in.
- The show clock, waits, MIDI and timecode go on while the audio device is unplugged or stuck.
- OSC: a button that sends 1 when pressed and 0 when let go acts once, not twice. For levels, times and cue
  numbers 0 stays a value.

## 1.9.1

- Tests only, the program is unchanged: the test "undo after moving media" waited for the wrong state and
  failed on Linux.

## 1.9.0

New look

- Buttons in the program and in the web pages have a symbol in a coloured block and the word beside it;
  the same symbol always means the same thing. GO stays the largest control and the only large green area,
  PANIC the only large red one.
- Colours say one thing each: a green frame or row with the word NEXT is the cue standing by, blue is
  running, amber is paused. Selected cues are neutral grey now (they were blue, like running ones); tabs,
  sliders and chosen settings use Show Master's green.
- Edit: "Add cue" is always there and holds every cue type; beside it are as many types as fit. Undo and
  Redo are symbols. Setup pages have a symbol each.
- Small windows (760×540): the NEXT card no longer cuts off its last line, the setup pages are reachable
  without scrolling the page list. Meter names are readable in full; long ones stand upright.
- Nothing under 12 px any more in the waveform, clocks and meters.

Fixed: playback

- Seeking in a paused show keeps the pause, and a song inside a group keeps its group.
- A playlist loaded with an offset starts with the right song. A group no longer hangs when its running
  cue is deleted.
- Cues that start each other in an endless loop are stopped with a message instead of freezing the show.
- PANIC also cuts cues that were already fading out.
- Changing the audio device or its sample rate keeps playheads, show clock, master level and timecode.
- A MIDI output that was missing or unplugged works again as soon as it is back, and PANIC reaches every
  port that was used. Before, it stayed silent until the next pre-flight check.

Fixed: shows and files

- Saving and autosaving no longer hold up the show on a slow disk.
- "Save as" and collecting media fix the file paths for Undo and Redo too, and change nothing when they fail.
- "Move files" never deletes the only copy when the folder is reached through a link or another spelling.
- Show packages: "Song.wav" and "song.wav" stay two files on Mac and Windows; characters Windows does not
  allow are replaced; a damaged package leaves no half folder behind.
- Damaged shows with double or missing ids open safely, and the message for a file that cannot be read
  points to the backups folder.
- Duplicated cues refer to each other instead of to the originals.

Fixed: network

- Backup computer: keeps its own audio device when the main sends the show.
- Tablets reconnect when a connection attempt hangs, and forget a backup address that no longer exists.
- OSC input survives a network error. Web pages of other sites can no longer use the local login.
- The health answer counts cues inside groups.
- Web program page in Rehearsal: the rehearsal bar is fully visible (it was squashed behind the panels), and
  on phones it is one line to swipe through.

## 1.8.0

- `GET /api/v1/health`: a short read-only answer for a monitor such as Pulse: version, a fingerprint of the
  show (to compare main and backup computer), missing audio files, pre-flight errors, audio device,
  underruns, timecode and the main/backup link. It needs no login and holds no PINs or paths; names of the
  show and its cues only while the view page needs no PIN.

## 1.7.0

- Notice from Pulse, the suite's network monitor: when a device turns red there, Show Master shows it in the
  window and on every tablet, with a "Hide" button that lasts until something new comes up. Yellow stays in
  the status bar. The notice floats, so nothing moves in Live mode, and it never covers GO or PANIC.
  New red problems and their end are in the event log.
- It also says so when Pulse itself stops answering.
- Off by default: Setup > Remote > Pulse. Needs the status page switched on in Pulse. Show Master only reads
  that page; nothing in Pulse can start or stop a cue.

## 1.6.1

- Web UI (remote, view, desktop in the browser) on the same suite tokens as the program: surfaces, text
  greys, the darker GO green, nothing under 12 px, small radii, no glow on the clip lights. Captions
  ("Then", panel titles, table heads, setup groups) are written normally; clock labels and the live
  words stay in capitals.
- Phones: the remote's header wraps to a second line, so "View" and "Clocks" are no longer off screen.
- Narrow timecode tile: shows the run state and the active source only, instead of spilling into the
  next tile.

## 1.6.0

- Calmer desktop window on the Showtime Suite's shared design tokens (`ui_kit.rs`, the same file in every
  suite app): one set of surfaces, text greys and status colours with WCAG AA contrast, small radii,
  nothing under 12 px. High contrast keeps its own black look.
- GO is a slightly darker green, so its white text (and the small loop name under it) reads 5 : 1.
- Captions are written normally instead of in capitals ("Then", "Show notes", "Event log",
  "Inspector", "Setup", "Recent shows"). The words on the live view (NEXT, GO, PANIC …) stay.
- With the keyboard (Tab) the focused control gets a visible ring; animations follow the system's
  "reduce motion".
- New UI test: Edit, Setup and Live at the minimum size, 1280×720, 1920×1080 and 2560×1440, each at 100,
  150 and 200 % scaling — nothing cut off, no texts on each other.
- Engine, audio, timecode, network and the web remote are unchanged.

## 1.5.0

- Post-wait can go back with the loops (option "Post-wait goes back with the loops", shown for
  audio cues with loops and a post-wait): at every loop end the post-wait is put off by exactly
  the pass, so auto-continue fires the next cue at the same place in the audio, after the loop is
  released, however often it looped. The post-wait countdown goes back with it. Off by default:
  the post-wait counts from the start as before.
- Desktop: the timecode clock moved in steps of a quarter second while no audio cue played (the
  window only redrew four times a second when "nothing happens"). A running timecode now counts
  as something happening. Only the display was affected; MTC/LTC and timecode triggers follow the
  audio clock as before.

## 1.4.1

- **No jumps in Live**: seeking, marker jumps, -10/+10 s and Again are refused in Live mode (from
  any remote, OSC or MIDI too); the marker buttons are hidden there. Loops work as before,
  including leaving one at once – always with a crossfade (the loop's, at least 50 ms).
- Rehearsal notes: the position no longer reads "0:60.0" just before a full minute, and an empty
  note is refused.
- "From start" in the rehearsal bar seeks the song to 0 (it used a huge jump back before).
- "Again" says so when the cue cannot start (e.g. a test list in Live) instead of doing nothing.
- Source formatted with rustfmt throughout.
- New robustness tests: the RTP-MIDI and timecode readers take 300,000 random, cut-off and
  corrupted packets without a crash (the same tests are in Lantern and Maestro).

## 1.4.0

- **Rehearsal is now a mode of its own**: EDIT · REHEARSAL · LIVE (desktop, browser, tablet). It looks
  like Live – the dashboard, an orange frame and badge – for rehearsing a nearly finished show: no
  structural edits, quick edits (levels, fades, notes, markers) still work, test lists are there,
  and the timecode follows every jump in an audio cue (as in 1.3.0). Leaving it never asks; leaving
  Live for it asks when cues run. The REHEARSAL switch of 1.3.0's Edit mode is gone.
- **Rehearsal bar** above the dashboard: -10 s, -5 s, +5 s, +10 s (the playing song and the
  timecode jump together), **Again** (from where you last jumped to, or from the start), **From
  start**, **Set marker** (where the song plays now) and the song's markers as buttons.
- **Pause takes the timecode along** in rehearsal: Pause stops the timecode (and so Maestro's click)
  and Resume goes on from the same spot.
- **Rehearsal notes**: Note… writes down what to fix, with the time, the cue playing, where it was
  and the timecode. The notes are saved with the show; Notes (n) lists them to tick off or delete
  (in Edit: "Rehearsal notes" in the toolbar).

## 1.3.0

- **Rehearsal**: a switch in Edit mode (REHEARSAL, next to EDIT / LIVE, also on the tablet). While
  it is on, the timecode follows the audio: jump in an audio cue (click in the waveform, a marker,
  load to a time and GO) and the generator jumps to the timecode that belongs there – worked out
  from the show, sample-exact: the cue's own timecode trigger, or the timecode cue that leads to
  it through auto-continue / auto-follow. Maestro and everything else on the timecode land on the
  same spot. Going Live switches it off. An orange REHEARSAL band shows it on the desktop and the
  tablet.
- **Markers** in audio cues: named jump targets (verse, chorus, bar 33), drawn on the waveform.
  "Jump" in the inspector, or a tap on the tablet, plays from there; a stopped cue is loaded there
  and gets the playhead.
- **Pre-roll** for marker jumps (Setup › General): playback starts that many seconds before the
  marker, so band and click have a run-up.
- **Test lists**: mark a cue list as a test list (test tones, sound check, talkback). It plays in
  Edit and rehearsal; in Live it is hidden, its cues cannot be started (GO, hotkeys, MIDI, OSC,
  timecode) and anything still playing from it stops.

## 1.2.0

- Timecode out is now timed to the sound: MIDI timecode leaves when the audio of that moment is
  heard, not when it is rendered. Before, MTC ran ahead by about two audio buffers (20 ms at 512
  samples, 43 ms at 1024), so a click following it (Maestro) came that much too early. MIDI, OSC,
  HTTP and music cues go out with the sound too.
- Following external timecode (MTC or LTC): the audio is matched to what is *heard* at that
  timecode, the lock is timed by the least late of the lock frames, and while locked the position
  follows the earliest arrivals (network delay is only ever late). It is corrected beyond 2 ms
  instead of a quarter frame (10 ms at 25 fps).
- New cue type **Maestro**: start a song of Maestro's set list (by number), GO, stop, next or
  previous song, PANIC and resume timecode – on this computer or another one. It is an OSC cue to
  Maestro's remote control (UDP 7481), like the Lantern cue; Maestro takes it when "Take commands
  over HTTP and OSC" is on.

## 1.1.2

- macOS: the microphone indicator no longer flashes while Show Master is open. The audio device
  list is refreshed every few seconds, and the audio library opened each device's input to read its
  formats – on some Macs that took seconds and ran almost without pause. Each device is now read
  once; later refreshes only compare names (a device that is plugged in again is read again).

## 1.1.1

- macOS: the packaged app declares that it controls other apps, so macOS can ask for permission when
  the first music cue runs.

## 1.1.0

- New cue type **Music**: controls Apple Music or Spotify on the Mac that runs Show Master – meant
  for preshow and aftershow music. Choose the app per cue, then an action: play a playlist (Apple
  Music by name, Spotify by link or `spotify:` URI, optionally shuffled), play, pause, stop, next or
  previous track, or set the volume. Starts fade in, pause/stop fade out, the volume change fades
  to the new level. A newer music cue for the same app ends a fade still running.
- The music plays on the app's own output, not through Show Master's audio patch. macOS asks once
  for permission to control the app; music cues only work on a Mac, and the preflight warns
  elsewhere. Like HTTP cues they stay silent on a backup computer.
- Desktop inspector and browser UI have a Music tab. `ui/dist` rebuilt.

## 1.0.0

- First stable release: the development phase is complete. From here on there are fixes and smaller
  improvements.

## 0.8.1

- Tablet remote and browser UI: buffer sizes in samples and sample rates in kHz too ("48 kHz",
  "256 samples"), like the desktop app since 0.8.0. `ui/dist` rebuilt.

## 0.8.0

- Audio editor: clicking the waveform past a loop moves the playhead there. Before, a playing cue
  jumped back into the first loop; now the loops before that point are behind it and the cue plays on
  from there (into the next loop, or to the end). A stopped cue loaded past a loop starts there too.
- Buffer sizes are given in samples, not frames (Setup > Audio, status bar).
- Sample rates read as kHz everywhere: "48 kHz", "44.1 kHz" (Setup, status bar, start screen, event
  log, audio device messages).
- Live view: optional waveform strip above the cue list ("Waveform" box next to "Follow playhead", or
  Setup > General > This computer). It shows the audio cue playing (the one started last) with its
  loops, the part already played and the playhead; when nothing plays, the audio cue standing by,
  dimmed, from where GO starts it. Stored per computer, off by default.

## 0.7.1

- Rebuilt `ui/dist` so the committed tablet remote matches the current UI sources (no Node needed to use it).

## 0.7.0

- Tablet remote (`/remote`): quick edits. "Edit" in the selection bar opens the selected cue: number,
  name, notes, colour, armed, pre/post-wait, continue mode; for audio cues level, fades, start/end and the
  loops (name, from/to, crossfade, passes, GO releases, release at once, add/remove); for fade cues
  duration, level and "stop the cue". In Live mode only notes and level can change.
- The tablet header has Undo, Save (to the show's own file) and the EDIT/LIVE switch with the pre-flight
  check.
- Server: the `control` role may send these quick edits, `undo`/`redo`, `set_mode`, `run_preflight` and
  `save_show` without arguments. Adding or deleting cues, files, targets, settings and "save as" stay
  admin only.
- Note: `ui/dist` is not rebuilt in this version (no Node on the Mac it was made on); run
  `cd ui && npm run build` and commit `ui/dist` for the tablet to show it.

## 0.6.1

- Settings: "General" is now the first tab and opens first.
- Outputs / Patch: output groups are gone from the settings and from the routing ("Send to group…").
  Outputs on device channels are all that is set up; groups in existing shows are kept in the file
  but no longer shown.
- While a loop plays that GO releases, the GO button says so under "GO": "RELEASE <loop name>"
  (with "+ n" when GO releases several loops at once).

## 0.6.0

- Loops (vamps), much extended: an audio cue can have several loops, one after the other, each with its
  own name. Draw them in the strip under the waveform (or "Add loop" in the Audio tab), drag their
  edges or move them; they cannot overlap.
- Crossfade per loop: instead of jumping, the audio crossfades back to the loop start over the set
  time. The sound after the loop end fades out under it, so a reverb tail is kept.
- GO releases the loop that plays (on by default, also for loops of older shows). It only releases the
  loop – the next cue starts with the next GO. Loops with "GO releases" off wait for their own release.
- Passes: a loop can release itself after a number of passes (empty = until released). A manual
  release still comes first.
- "Release at once": the release crossfades straight to the audio after the loop instead of waiting
  for the loop end.
- Live and the tablet show the loop playing: name, pass, time to the loop end and a release button;
  a released loop shows "LEAVING <name>" until it leaves.
- Release by name from everywhere: control cues (Release loop with a loop name), MIDI mappings (with or
  without a cue number), OSC `/release ["name"]` and `/cue/<n>/release ["name"]`, the remote command
  `release_loops`, and the "Release loops" hotkey (also as a global hotkey). A named loop released
  before the cue reaches it is skipped.
- Show files: schema 5. The single `vamp` of older shows becomes the first entry of `loops`.

## 0.5.5

- PANIC no longer fills the log with "RTP-MIDI session is not enabled" (about a hundred lines each
  time): the panic messages only go to the RTP-MIDI session when it is on.

## 0.5.4

- Outputs patched on device channels beyond the open ones now play: the number of output channels
  (Settings › Audio) is raised to what the patch uses – when the patch changes and when a show opens.
  Before, choosing a big interface kept the 2 channels set earlier, so outputs 3 and up stayed silent.

## 0.5.3

- Audio files with more channels than the audio device (e.g. a 6-channel WAV on a stereo output) play
  again: routes to outputs the device does not have are skipped instead of failing the cue with
  "crosspoint … is outside the 6x2 matrix". The same for routes from channels the file does not have.

## 0.5.2

- Starting is faster on computers with many audio devices: the device list is asked for once at a time
  and reused for a second, so several engines at once no longer block each other in CoreAudio.
- Tests: all UI and input tests pass again with a plain `cargo test --workspace` (in parallel). The test
  engine waits until the show is loaded, gets more time under load, and test input devices are used from
  the start instead of opening and closing the real ones first.

## 0.5.1

- Setup wizard, Audio step: "Apply audio settings" and "Revert" are now at the top, above the device
  list, so they are visible without scrolling (also in Setup › Audio).
- Setup › General: "Open the last show at start" explains that it skips the start screen.

## 0.5.0

- Start screen like Lantern's, in Show Master's green: New show, Open show, Open show package and the
  recent shows over a banner of the logo's cue list. It shows when Show Master starts without a show
  (never in kiosk mode); *File › Start screen* leads back to it.
- New show asks for a name and a place and makes the show folder right away
  (`<place>/<name>/<name>.smshow`, default: Documents/Show Master).
- A setup wizard runs after New show: audio interface, outputs/patch, timecode, remote (tablet, PIN,
  QR codes) and a summary; *Skip setup* opens the show at once. The steps are the same pages as in
  Setup.
- UI tests for the start screen and the wizard; `SM_SHOTS=<folder>` writes pictures of every step.

## 0.4.3

- Stagehand is now called Showtime Suite: the install scripts put Show Master into the renamed shared
  folder (`/Applications/Showtime Suite`, `~/.local/share/showtime-suite/apps`, Windows
  `…\Programs\Showtime Suite\Show Master`) and move the old `Stagehand` folder over once, with the
  menu entries and commands that point into it.

## 0.4.2

- CLAUDE.md: how two people (and their Claude Code sessions) work on this repository – straight on
  `main`, pull before work and before push, version and changelog with every change, what to do on
  conflicts.

## 0.4.1

- The checkout folder is `show-master` everywhere (Linux instructions too), as Stagehand expects it.
- Development happens on the `main` branch.

## 0.4.0

- New logo: the cue stack with the green NEXT cue (app icon, window, tray and tablet icons).
- Groups: a group's colour tints every cue inside it, and a bracket in its colour shows what belongs
  to the group.
- Group mode "List": a group that only bundles cues - nothing fires by itself, the playhead steps
  through its cues and each takes its own GO.
- Waveform zoom: Ctrl / Cmd + wheel or pinch, Shift + wheel or sideways scrolling to move,
  + / − / Fit buttons and an overview bar; the view follows the play cursor.
- Waveform: a click sets the cue's playhead (a playing cue jumps there); the in / out points move by
  their handles; the loop is drawn, moved and resized by dragging in the strip below the wave.
- A loop can take the timecode with it: the timecode jumps back with every pass.
- macOS: the audio device is switched to the show's sample rate (fixes crackles and dropouts when
  the device ran at another rate).
- Mac builds compile once, for this Mac only; install scripts use their newest version after updating;
  builds can be uploaded to the release right away.

## 0.3.0

- Smoother fades: new default curve "Smooth".
- Loops (vamps) in audio cues, released in the show (Live button, Control cue, OSC).
- Save as: the show gets its own folder, media copied or moved into it.
- Live: gain and routing changes reach playing cues; meters only (master level in Setup > Audio).
- Pause can pause the timecode too; cue colours tint the whole row; tablet UI restyled.
- Steadier audio streaming; real CPU display.

## 0.2.0

- Tablets: showmaster.local, QR pairing, stage manager view, backup computer with automatic takeover.
- OSC and HTTP cues, cue sheet export, show packages, templates, kiosk mode, background mode.

## 0.1.0

- First version: cue engine, audio playback with routing, LTC/MTC/RTP-MIDI, edit and live mode,
  tablet remote, Stream Deck API.
- Installers for macOS and Windows, `.deb` for Linux, in-app updater.
