# Entscheidungen

Kleinere Entscheidungen, die ohne Rückfrage getroffen wurden – mit Begründung, damit sie sich leicht
revidieren lassen.

## Vorgehen

- **Kein Freigabe-Stopp nach dem Plan.** Der Auftrag lautete, alles ohne Hardware Machbare umzusetzen.
  Architektur und Risiken stehen in `architecture.md`; die drei Risiko-Prototypen (Audio-Streaming,
  LTC mit Decoder, rtp-midi-Handshake) entstanden zuerst und sind als `examples/` erhalten.
- **Offene Rückfragen** (Kanalzahl, LTC/MTC-Eingang, ASIO-Pflicht) sind so entschieden, dass keine
  Antwort etwas verbaut: bis 64+ Kanäle, Timecode-Eingang über `TcTransport` vorbereitet, ASIO als
  Cargo-Feature.

## Stack

- **Desktop: native Rust-UI mit egui (`crates/sm-desktop`); Web nur für Tablets.** Ursprünglich lief
  auch die Desktop-Oberfläche im Browser. Auf Wunsch ist der Desktop jetzt eine native App mit eigenem
  Fenster – dasselbe Toolkit wie Beamweave (egui/eframe 0.37, wgpu). Dateiauswahl über die
  Systemdialoge (rfd: Finder/Explorer/GTK-Portal), Drag & Drop von Dateien mit echten Pfaden.
  Das Fenster ist nur ein weiterer Client am Command-Bus (wie iPad, HTTP-API, OSC); Engine und Audio
  laufen in eigenen Threads, ein hängendes Fenster stört die Wiedergabe nicht. Die Weboberfläche
  (React) bleibt für `/remote` und `/view`; ihre Desktop-Ansicht unter `/` existiert weiter, ist aber
  nicht mehr der Hauptweg. Hotkeys wirken, solange das Fenster den Fokus hat; systemweite Hotkeys
  sind optional pro Rechner einstellbar (*Setup → Hotkeys*).
- **cpal reicht** als Audio-Schicht (CoreAudio, WASAPI, ALSA; ASIO und JACK als Feature). Der Mixer
  hängt nur an den Traits `AudioBackend`/`OutputStream`; ein eigenes Backend ließe sich ergänzen.
  PipeWire wird über dessen ALSA- bzw. JACK-Schnittstelle angesprochen. Ob 32+ Kanäle mit niedriger
  Latenz auf allen Plattformen sauber laufen, ist nur an Hardware zu klären.
- **std-Threads + UDP für rtp-midi**, tokio nur für HTTP/WebSocket: Timing-kritisches hängt nicht an
  einem async-Scheduler.
- **Showfile als JSON** (nicht RON): von jedem Werkzeug les- und diffbar.

## Verhalten

- **Disarmed Cues** tun nichts, halten aber die Continue-Kette (wie QLab).
- **Auto-Follow** feuert, wenn die Aktion endet (bei Gruppen: wenn alle Kinder fertig sind);
  **Auto-Continue** nach Pre-Wait + Post-Wait.
- **Ein bereits laufender Cue wird nicht erneut gestartet** (Trigger wird mit Log-Eintrag ignoriert).
- **Kinder einer Gruppe** ignorieren ihren eigenen Continue-Modus; die Gruppe bestimmt die Abfolge.
- **Stop All** blendet mit `stop_fade_ms` aus, **Panic** hart (oder `panic_fade_ms`) und sendet
  All Notes Off / All Sound Off / Reset Controllers auf allen Kanälen aller benutzten Ports.
  Ein laufender Timecode-Generator wird dabei **angehalten** (auch im Freerun-Modus), damit weder
  LTC/MTC weiterlaufen noch Timecode-Trigger erneut Cues feuern; die Position bleibt stehen. Fortsetzen
  im Live-Dashboard per Rechtsklick/langem Druck auf die Timecode-Uhr. *Stop All* lässt einen
  Freerun-Timecode weiterlaufen.
- **Zusätzliche PANIC-Nachrichten** (*Setup → General → Also send on PANIC*): beliebig viele MIDI- oder
  OSC-Nachrichten, gesendet direkt nach All Notes Off – z. B. Blackout ans Lichtpult. Show Master weiß
  sonst nichts von DMX, Video oder anderen Geräten; nur was hier steht, wird mitgestoppt.
- **HTTP-Cues** senden eine einfache HTTP/1.1-Anfrage (GET/POST/PUT/PATCH/DELETE) über eine eigene
  TCP-Verbindung (kein HTTP-Client-Crate; der bleibt dem Updater vorbehalten). Nur `http://`: Show-Netze
  sind lokal, Geräte haben selten gültige Zertifikate. Jede Anfrage läuft auf einem eigenen kurzen Thread,
  ein hängendes Gerät bremst nichts; Fehler stehen im Log.
- **OSC-Cues** senden eine OSC-1.0-Nachricht per UDP (keine Bundles, kein TCP), über denselben
  Sender-Thread wie MIDI und damit genauso auf die Audio-Clock terminiert. Hostnamen werden einmal
  aufgelöst und gemerkt; Zieladressen sind Sache des Nutzers (das ist bewusster Netzwerkverkehr, für das
  Offline-Prinzip zählt: ohne OSC-Cue wird nichts gesendet).
- **Timecode-Sprünge** je Cue-Liste: *fire* feuert übersprungene Cues (nur vorwärts, nur wenn der
  Generator lief), *skip* nichts, *chase* startet, was an der neuen Position laufen würde, am passenden
  Offset und stoppt Timecode-Cues, deren Trigger in der Zukunft liegt.
- **Fade-Cues** setzen den absoluten Zielpegel des Ziel-Cues; ein laufender Fade lässt sich nicht
  pausieren (die Rampe läuft auf der Master-Clock weiter).
- **Live-Modus:** Edit-Commands werden serverseitig mit `live_mode` abgelehnt. Notizen und
  Arm/Disarm bleiben möglich (gehören zum Betrieb).
- **Loopback ist Admin.** Wer auf dem Show-Rechner selbst sitzt, braucht keinen Login; entfernte
  Clients brauchen eine PIN. Die Verbindung ist unverschlüsseltes HTTP im lokalen Netz – für ein
  abgeschottetes Show-Netz gedacht, nicht für fremde Netze.
- **OSC** ist unauthentifiziert und deshalb standardmäßig aus (`osc_port: 0`), nur Transport-Commands.
- **Port und Bind-Adresse** werden beim Start festgelegt; Änderungen an `remote.port`/`enabled`
  greifen nach einem Neustart.
- **Audio-Einstellungen ändern** stoppt alle Cues und öffnet den Stream neu.
- **Kein Audio-Gerät:** die App fällt auf den stummen Null-Ausgang zurück (Uhr läuft, alles bedienbar)
  und meldet das deutlich im Log und im Pre-Flight.

## Updater (nachträglich auf Wunsch ergänzt)

- **Abweichung von „keine Internetverbindung, keine Telemetrie“:** Auf ausdrücklichen Wunsch gibt es
  einen Updater nach dem Muster von Beamweave. Er ist der einzige Code, der ins Internet geht
  (`crates/sm-server/src/update.rs`; `scripts/offline-test.sh` prüft, dass der HTTP-Client nirgends
  sonst benutzt wird). Er sendet nichts außer der Anfrage an die GitHub-Releases-API.
- Prüfung beim Start (wie Beamweave), abschaltbar mit `--no-update-check` bzw.
  `SHOWMASTER_NO_UPDATE_CHECK=1`. Installation nur auf Knopfdruck und nie im Live-Modus, bei laufenden
  Cues oder ungespeicherter Show.
- Downloads nur von `github.com/Cheter0410/show-master-releases/`, mit Prüfung von Größe und
  SHA-256-Digest; ein Programm-Patch muss wie eine ausführbare Datei des Systems aussehen.
- **Fenster schließen ≠ beenden.** Das Schließen-Kreuz (macOS auch Cmd+W) versteckt das Fenster nur;
  Engine, Audio, Timecode, MIDI und der Tablet-Server laufen im selben Prozess weiter. Ein Prozess
  statt getrenntem Server + Fenster-Programm: keine Absprache zwischen zwei Programmen, nichts kann
  auseinanderlaufen. Zurück kommt das Fenster durch erneutes Starten (der zweite Start meldet
  `raise_window` an den laufenden und beendet sich), über das Tray-Symbol (macOS: Menüleiste) und auf
  macOS über das Dock bzw. Finder (Apple Event „reopen“). Beim ersten Schließen erklärt ein Hinweis das
  Verhalten (einmal pro Rechner, `desktop.json`).
- **Beenden** nur über *Quit* im Fenster (macOS Cmd+Q – das eigene App-Menü ersetzt das von winit, dessen
  Quit den Prozess ohne Rückfrage beenden würde) oder *Quit Show Master* im Tray-Menü. Im Live-Modus
  (Quit-Schutz), bei laufenden Cues oder ungespeicherten Änderungen wird vorher nachgefragt (dazu kommt
  das Fenster nach vorne). Remote-`quit` und das Update-Installieren beenden wie bisher direkt.
- **Tray:** macOS/Windows über `tray-icon`, Linux über StatusNotifierItem (`ksni`, reines D-Bus, kein
  GTK-Hauptloop und kein libappindicator nötig: KDE, Xfce, Cinnamon, GNOME mit AppIndicator-Erweiterung).
  Ohne Tray (bzw. unter Wayland, das keine versteckten Fenster kennt) wird das Fenster beim Schließen nur
  minimiert, damit es nie unauffindbar im Hintergrund läuft.
- Bei verstecktem oder minimiertem Fenster drosselt eframe die Logik-Durchläufe auf etwa 10/s. Damit
  systemweite Hotkeys trotzdem sofort wirken, schickt der Hotkey-Handler GO, PANIC, Stop all und Pause
  in diesem Zustand direkt an die Runtime (mit GO-Entprellung und PANIC-Doppeldruck); die übrigen
  Aktionen laufen weiter über die UI und können bis zu ~0,1 s später kommen. Der Windows-Release-Build hat kein Konsolenfenster.

## mDNS/Bonjour und RTP-MIDI-Recovery (nachträglich)

- **mDNS ist eine optionale Komfortfunktion mit Rückfallebene.** Show Master meldet die Weboberfläche
  als `_http._tcp` („Show Master on <Rechner>“, TXT `path=/remote`) unter dem Namen
  `showmaster.local` an (bei Konflikt mit einem zweiten Show-Master-Rechner automatisch
  `showmaster-2.local`) und die RTP-MIDI-Session als `_apple-midi._udp` auf ihrem Control-Port; andere
  RTP-MIDI-Sessions werden gesucht und in *Setup → MIDI* mit „Connect“ angeboten. Zugriff per IP und
  QR-Code bleibt der Hauptweg und funktioniert immer – auch wenn Multicast im Netz gesperrt ist,
  Port 5353 nicht geöffnet werden kann oder der Dienst nicht startet (dann nur Log-Eintrag und Hinweis
  in Setup, kein Fehler).
- **Kurze Adresse `showmaster.local`:** Damit auf dem Handy nur der Name getippt werden muss, lauscht
  der Webserver im Netzwerkbetrieb zusätzlich auf Port 80 (Best Effort, neben dem eingestellten Port),
  und `/` leitet Geräte aus dem Netz per 302 auf die Anzeige `/view` um (sicherer Standard: wer nur
  den Namen tippt, kann nichts auslösen; der Knopf „Control“ führt mit Control-PIN zu `/remote`) (der eigene Rechner bekommt weiter die
  volle Oberfläche). Angekündigt und angezeigt (Setup → Remote, Statuszeile, QR-Codes) wird dann die
  Adresse ohne Port. macOS und Windows erlauben Port 80 ohne Rechte (Windows fragt ggf. die Firewall);
  unter Linux setzen Arch-Paket und .deb `cap_net_bind_service` per `setcap`. Fehlt die Berechtigung
  (z. B. tar.gz/AppImage, oder nach einem Programm-Update, das die Datei ersetzt), bleibt alles beim
  eingestellten Port: `showmaster.local:7400`.
- **Datenschutz/Offline:** mDNS sendet ausschließlich an die Link-lokalen Multicast-Gruppen
  224.0.0.251 / ff02::fb, UDP 5353 (TTL 255, Router leiten das nicht weiter). Angekündigt werden nur
  Rechnername, Instanzname, IP-Adressen und Ports – keine Show-Inhalte. `scripts/offline-test.sh`
  erlaubt genau diese Pakete und sonst weiterhin nichts außer Loopback.
- **Schalter:** `settings.remote.mdns` (Weboberfläche, Standard an) und `rtp_midi.advertise`
  (RTP-MIDI ankündigen *und* suchen, Standard an). Beide wirken ohne Neustart (ein Hintergrund-Thread
  gleicht jede Viertelsekunde mit den Einstellungen ab); sind beide aus, läuft kein mDNS-Dienst und
  es wird nichts gesendet. Mit `--local-only` oder ausgeschaltetem Remote wird die Weboberfläche nicht
  angekündigt. Auch `--headless` kündigt an.
- **Bibliothek:** `mdns-sd` (reines Rust, eigener Thread, keine async-Runtime), Version fest gepinnt.
  Der mDNS-Thread liest nur den veröffentlichten Zustand und blockiert weder Engine noch Audio.
- **Recovery beim Empfang (RFC 6295 §4, Anhang A):** Bei einer Lücke in der Sequenznummer und J=1 im
  nächsten Paket vergleicht der Empfänger das Journal mit seinem Wissen über den Strom des Peers
  (Programm/Bank, Controller-Werte, klingende Noten je Kanal) und liefert die Differenz **vor** den
  Befehlen des Pakets aus: Note-Offs für Noten, die laut Journal losgelassen wurden, abweichende
  Controller- und Programmwerte, und Note-Ons nur, wenn der Sender sie als frisch markiert (Y=1) –
  alte Trigger werden nie nachträglich ausgelöst. Bei genau einem verlorenen Paket werden nur
  Strukturen mit S=0 (= das verlorene Paket) ausgewertet. Das Journal des ersten Pakets einer
  Verbindung wird bewusst nicht ausgewertet (keine Vorgeschichte, sonst würden alte Befehle feuern).
  Funktioniert unabhängig davon, ob wir selbst mit Journal senden. Zähler `lost`/`recovered` je Peer
  im Zustand.

## Robustheit (nachträglich)

- **Audio-Gerät verloren / zurück:** Ein Watcher-Thread hält die Geräteliste aktuell. Fällt das Gerät aus
  und ist es wieder da, wird neu verbunden (alle Cues stoppen dabei – sie waren ohnehin stumm). Läuft die
  App mangels Gerät auf dem stummen Ausgang, wird umgeschaltet, sobald ein Gerät da ist und **kein Cue
  läuft**. Wiederholte Fehlversuche warten länger (bis 60 s).
- **Undo:** die letzten 500 Schritte (jeder Schritt ist eine Kopie der Show).
- **Fenster im Leerlauf:** 4 Bilder/s statt 25, sobald nichts läuft und kein Pegel anliegt.
- **Keine CI:** Gebaut wird lokal (Linux-PC: Linux + Windows, Mac: DMG). Die GitHub-Workflows wurden
  entfernt, damit keine Actions-Kosten entstehen.

## Externe Eingänge: MIDI-Steuerung, MSC, Timecode-Chase (nachträglich)

- **Nichts reagiert ungefragt.** MIDI-Eingang steht standardmäßig auf „Nothing“, die Zuordnungsliste
  ist leer und MSC-Empfang aus. Erst was in *Setup → MIDI* eingerichtet ist, löst etwas aus. „All
  ports“ lässt Ports mit „Through“ im Namen aus (Loopback: eigene MIDI-Cues kämen sonst als Eingang
  zurück); ausdrücklich ausgewählt werden können sie trotzdem.
- **Ein Weg für alles.** Zugeordnete Nachrichten und MSC werden zu normalen Transport-Commands (Rolle
  *control*, Herkunft `midi`) und laufen über denselben Command-Bus wie Hotkeys und iPad, inklusive
  GO-Entprellung. Jede ausgelöste Zuordnung und jede MSC-Nachricht an uns steht im Log.
- **Controller (CC) lösen auf der steigenden Flanke aus** (Wert erreicht oder überschreitet
  `min_value`); ein erneuter hoher Wert gilt nach 250 ms Pause als neuer Tastendruck (Taster, die nur
  127 senden). Fader gehören nicht auf GO. Note-on mit Velocity 0 ist Note-off und löst nie aus.
- **MSC:** `GO` mit Cue-Nummer = Playhead auf den Cue und GO (wie QLab); liegt der Cue in einer Gruppe,
  wird er direkt gestartet. `STOP`/`RESUME` mit Nummer betreffen nur diesen Cue, ohne Nummer alles.
  `Q_list`/`Q_path` werden ignoriert (Cue-Nummern sind showweit eindeutig). `TIMED_GO`, `SET`, `FIRE`,
  `GO_OFF`, `RESTORE` werden protokolliert und ignoriert. Device-ID 127 in den Einstellungen = auf jede
  ID antworten; All-Call (127) und Format 0x7F werden immer angenommen.
- **Empfang blockiert nichts.** Ports öffnet ein eigener Thread (`sm-midi-in`, Rescan alle 2 s,
  ausgesteckte Geräte werden geschlossen und beim Wiederkommen neu geöffnet); der MIDI-Callback stempelt
  nur die Zeit und legt die Nachricht in einen Kanal. Die LTC-Eingabe läuft über einen eigenen
  cpal-Eingangsstrom (`sm_audio::input`): Der Callback kopiert einen Kanal in einen lock-freien
  Ringpuffer (2 s) – ohne Allokation, Lock oder I/O –, öffnen/schließen erledigt der Thread
  `sm-audio-in`, dekodiert wird auf dem Engine-Thread.
- **Chase-Verhalten:**
  - *Zeitbezug:* Jedes empfangene Frame wird auf die Audio-Clock abgebildet: MTC über den
    Empfangszeitpunkt des Viertelframes 0 (Beginn des gemeldeten Frames; Empfänger rechnen „+2 Frames“
    beim kompletten Zyklus), LTC über das Ende des Sync-Worts (Beginn des nächsten Frames) und die
    Zeitstempel der Eingangs-Callbacks. Der Engine-Transport wird auf genau diesen Sample-Zeitpunkt
    verankert; von dort rechnen Trigger, LTC- und MTC-Ausgang mit derselben Ganzzahlarithmetik wie beim
    Generator.
  - *Lock* nach `lock_frames` (Standard 4) aufeinanderfolgenden, zueinander passenden Frames (±½ Frame).
  - *Abweichung:* bis 1 Frame wird toleriert (Jitter), darüber muss ein zweites Frame die neue Lage
    bestätigen. Bis 4 Frames gilt das als Drift: neu verankern, schon gefeuerte Trigger feuern nicht
    erneut, übersprungene sofort. Darüber ist es ein **Sprung**: die Sprungregel der Cue-Liste
    (fire/skip/chase) gilt wie beim Generator. Ein einzelnes Ausreißer-Frame ändert nichts.
  - *Freewheel:* Bleibt das Signal aus (> 6 Frames + 50 ms), läuft der Timecode selbständig weiter
    (Trigger feuern weiter) bis `freewheel_ms` (Standard 2000 ms) nach dem letzten gültigen Frame;
    dann **lost**: der Timecode bleibt an der Position stehen, kein Trigger feuert mehr. Der Verlust ist
    ein Zeitpunkt in der Engine (unabhängig von der Schrittweite).
  - *Stopp:* MTC-Full-Frame (Quelle steht oder springt) und ein LTC-Standbild (dasselbe Frame dreimal)
    halten den Timecode sofort an der gemeldeten Position an. Läuft die Quelle wieder, wird neu gelockt
    – als Sprung mit der Sprungregel der Liste (*fire* feuert dabei nichts, weil vorher nichts lief).
  - *Rückwärts* laufendes MTC/LTC wird nicht verfolgt (gilt als Aussetzer).
  - *PANIC* hält das Verfolgen an („held“), damit keine Trigger mehr feuern; Fortsetzen per
    Rechtsklick auf die Timecode-Uhr („Follow external timecode again“) oder `tc_resume`. Timecode-Cues,
    `tc_start`/`tc_stop` und Transport-Modus bewegen den Timecode im Chase-Betrieb nicht.
  - *Genauigkeit:* Trigger feuern auf dem Sample, das der Verankerung entspricht. Mit LTC ist das im
    Test samplegenau zur Quelle (±2 Samples, gleiche Clock); real kommen der Versatz zwischen Eingangs-
    und Ausgangsgerät (Puffer, Wandlerlatenz) und bei MTC der Empfangsjitter des Betriebssystems hinzu –
    dokumentierte Toleranz: ±1 Frame, typisch wenige Millisekunden (an Hardware zu messen).
- **LTC/MTC-Ausgang im Chase-Betrieb** senden den verfolgten Timecode neu (Konverter MTC↔LTC; bei
  Freewheel läuft er weiter, bei *lost* steht er). Pre-Flight warnt, wenn MTC über denselben Port
  empfangen und gesendet wird (Rückkopplung), und meldet fehlende Eingangs-Ports/-Geräte.
- **Kein Schema-Sprung.** Alle neuen Felder (`midi_input`, `timecode.source`, `timecode.input`) haben
  Standardwerte; Version-2-Shows ohne sie laden unverändert (Test in `showfile.rs`).

## Backup-Rechner (nachträglich)

- **Parallel mitspielen, nichts doppelt:** Der Hauptrechner schickt jeden Transport-Befehl direkt nach der
  eigenen Ausführung an den Backup (HTTP `POST /api/link`, gemeinsamer Schlüssel), dazu Show-Dokument,
  Modus und Tablet-Anmeldungen (PIN-Sitzungen, QR-Kopplungen) bei Änderung und nach jedem
  (Wieder-)Verbinden alles inklusive Playheads. Der Backup spielt Audio mit, solange er folgt
  (**Standby**), aber alles, was den Rechner sonst verlässt, ist stumm: MIDI (inkl. MTC, RTP-MIDI, MSC),
  OSC, HTTP, LTC und die PANIC-Zusatznachrichten. Eigene Befehle (Tastatur, MIDI-/OSC-Eingang, Tablets)
  lehnt er ab (`backup_standby`). So kommt bei Geräten, die an beiden Rechnern hängen, nichts doppelt an.
- **Übernahme:** Hört der Backup den Main 2 s lang nicht (Pings alle 0,4 s), übernimmt er selbst (lässt
  sich abschalten) oder per Knopf *Take over now*: Ausgänge aktiv, Befehle erlaubt, der Bonjour-Name
  `showmaster.local` wird zurückgeholt. Tablets, die den Main verlieren, prüfen nach 2,5 s den Backup
  (Adresse vom Main) und wechseln mit ihrer Anmeldung dorthin – ohne PIN. Audio läuft durchgehend, weil
  der Backup die ganze Zeit mitgespielt hat; umgeschaltet wird der Ton extern (Umschalter / Pult).
- **Kein Zurückspringen:** Ein Backup, der übernommen hat, nimmt keine Befehle vom Main mehr an (409), auch
  wenn dieser wiederkommt – zwei aktive Rechner würden alles doppelt senden. Der Main zeigt das rot an;
  *Follow the main again* am Backup stellt den Normalzustand wieder her.
- **Lücke:** Ein Signal nach außen (z. B. MIDI ans Lichtpult), das genau in den 2 s zwischen Ausfall und
  Übernahme fällig war, geht verloren; Befehle werden nie verspätet nachgeholt.
- **Grenzen:** Stream Deck / Companion zeigen weiter auf die Adresse des Mains (in Companion den Backup als
  zweite Verbindung anlegen). Laufende Cues werden nach einer Netzwerk-Unterbrechung nicht abgeglichen,
  nur Show, Modus und Playheads. Beide Audiosignale nie zusammen ins Pult (wenige ms Versatz).
- **Rolle pro Rechner** (`link.json`), nicht in der Show: beide Rechner öffnen dieselbe Showdatei. Medien
  müssen auf dem Backup relativ zur Show am selben Ort liegen (Show-Ordner oder Show-Paket kopieren).

## Startbildschirm und Einrichtung (0.5.0)

- **Startbildschirm wie in Lantern**, in Show Masters Grün: Neue Show, Show öffnen, Show-Paket öffnen,
  zuletzt geöffnete Shows. Er erscheint nur, wenn Show Master ohne Show startet (nicht bei einer Datei
  auf der Kommandozeile, nicht mit „letzte Show öffnen“, nie im Kiosk-Modus). *File › Start screen*
  führt zurück (nicht im Live-Modus).
- **Neue Show = eigener Ordner:** `new_show`, dann `save_show` mit `folder: true` nach
  `<Ort>/<Name>/<Name>.smshow` (Standard-Ort: Dokumente/Show Master). Der Name kommt aus dem Dateinamen.
- **Einrichtungs-Assistent** (Audio, Outputs/Patch, Timecode, Remote, Übersicht) zeigt dieselben Seiten
  wie das Setup-Fenster (`setup::page`), damit es nur eine Stelle für diese Einstellungen gibt.

## Bekannte Grenzen

- **Dateien öffnen im Hintergrund.** Audiodateien werden von zwei eigenen Threads geöffnet, nie von der
  Engine. Durch Standby passiert das vor dem GO; ein Cue ohne Standby (Vorschau, Chase, Control-Cue)
  beginnt, sobald die Datei offen ist – eine Verspätung über 10 ms steht im Log.
- **rtp-midi:** Senden mit Journal (Kapitel P/C/W/N/T/A und System-Kapitel X für SysEx) standardmäßig
  aus, bis es gegen echte Gegenstellen geprüft ist. Empfangsseitiges Recovery stellt Programm,
  Controller, Noten, Pitch Bend, Channel- und Poly-Aftertouch wieder her; SysEx (z. B. MSC GO) nur, wenn
  sicher ist, dass es im verlorenen Paket stand – lieber ein verpasstes als ein doppeltes GO. Nicht
  ausgewertet: Kapitel M (RPN/NRPN), E und die System-Kapitel D/V/Q/F; das Journal des ersten Pakets
  einer Verbindung wird nicht ausgewertet. Gegen Apple/rtpMIDI noch nicht geprüft.
- **MIDI-Timing** ist nicht samplegenau, sondern über die Audio-Clock terminiert (siehe Architektur).
- **Timecode-Eingang:** Die Rate der Quelle wird erkannt (MTC: Rate-Code; LTC: Abstand der Frames plus
  Drop-Frame-Flag) und nach Timecode-*Wert* auf die Show-Rate umgerechnet (01:00:10:15 bei 30 fps =
  01:00:10:12 bei 25 fps) – so verhalten sich übliche Chase-Systeme; 29,97 ND und 30 bzw. 23,976 und 24
  lassen sich an den Labels nicht unterscheiden und werden gleich behandelt. Varispeed: Ausgleichsgerade
  über die letzten Frames, Abweichung > ¼ Frame wird nachgezogen (getestet ±3 %), die gemessene
  Geschwindigkeit steht in Setup. Rückwärtslauf (LTC rückwärts dekodiert, MTC mit fallenden Frames):
  Uhr steht und folgt der Position, nichts feuert; vorwärts wird neu gelockt (Sprung-Regeln gelten).
  Latenz des Eingangswegs einstellbar (`latency_ms`); der Wert muss am echten Gerät gemessen werden.
- **AAC/M4A:** Encoder-Vorlauf und Auffüllung am Ende werden anhand von `iTunSMPB` (Apple/iTunes) bzw.
  der Edit-List der Tonspur (ffmpeg u. a.) abgeschnitten, damit startet der Ton framegenau. Dateien ohne
  beide Angaben (rohe `.aac`-ADTS-Streams) behalten den Vorlauf (~1024 Frames) – für framegenaue
  Einsätze dann WAV/AIFF/FLAC oder M4A verwenden. MP3: LAME-Gapless-Angaben wertet symphonia aus.
- **mDNS/Bonjour:** nur IPv4-Erkennung; Android-Tablets lösen `.local`-Namen oft nicht auf, und
  WLANs mit Client-Isolation blockieren Multicast – dann gilt die IP-Adresse bzw. der QR-Code.
- **Systemweite Hotkeys:** unter Linux nur mit X11 (nicht Wayland); Tastendruck kommt dort mit bis zu
  50 ms Verzögerung an. Eine per Programm-Update aktualisierte, Developer-ID-signierte Mac-App wird ad hoc
  neu signiert (läuft weiter, verliert aber die Developer-ID-Signatur; das DMG-Update behält sie).

## Tests parallel (0.5.2)

- Die Geräteliste (`sm_io::audio::list_devices`) wird nur von einem gleichzeitig abgefragt und eine Sekunde lang wiederverwendet: Mehrere Engines (parallele Tests) blockierten sich sonst in CoreAudio. Test-Eingänge werden über `Io::with_input_backends` gleich beim Start gesetzt, statt erst die echten zu öffnen.

## Mehr Kanäle als das Gerät (0.5.3)

- Routen auf Ausgänge, die das Audio-Gerät nicht hat (oder von Kanälen, die die Datei nicht hat), werden beim Öffnen der Stimme übersprungen (`fit_matrix` in `sm-io/src/hub.rs`) statt die Cue mit einem Fehler abzulehnen: Ein Patch für ein großes Interface soll auch am Laptop mit Stereo spielen. Bleibt nichts übrig, spielt die Stimme stumm (nicht das Standard-Routing).

## Kanäle folgen dem Patch (0.5.4)

- `settings.audio.channels` ist mindestens der höchste gepatchte Kanal + 1 (`Show::fit_audio_channels`, beim Laden und bei jeder Änderung von Show/Patch). Vorher blieb die Zahl beim Gerätewechsel auf 2 stehen und Ausgänge ab Kanal 3 waren stumm.

## Mehrere Loops pro Cue (0.6.0)

- Eine Audio-Cue hat `loops` (Liste, nach Start sortiert, ohne Überlappung) statt eines `vamp`. Die Engine spielt Abschnitte: Eine Stimme läuft vom vorigen Loop-Ende bis zum Ende des aktuellen Loops und wiederholt ihn; ein Release bereitet die nächste Stimme vor und wechselt sample-genau am Loop-Ende (bei „Release at once“ sofort über eine vorab geöffnete Ersatzstimme mit Crossfade). Der Loop-Crossfade passiert in `FileSource` (der Klang nach dem Loop-Ende wird ausgeblendet, der Loop-Anfang eingeblendet), damit sich das Timing der Engine nicht ändert. GO gibt zuerst einen Loop frei, der „GO releases“ hat, und startet erst mit dem nächsten GO die nächste Cue (Standard an, auch für migrierte Shows).

## Keine Ausgangsgruppen in der Oberfläche (0.6.1)

- Ausgangsgruppen sind aus Einstellungen und Routing entfernt: Ausgänge auf Gerätekanälen reichen. `patch.groups` bleibt im Datenmodell (alte Shows behalten sie, Layout-Vorlagen dürfen sie anlegen), wird aber nicht mehr angezeigt. „General“ ist der erste Einstellungs-Tab.

## Schnelle Änderungen vom Tablet (0.7.0)

- Die Rolle `control` darf kleine Cue-Änderungen schicken (`EditCommand::is_quick_edit`: Name, Nummer, Notizen, Farbe, Armed, Wartezeiten, Continue, Pegel, Fades, In/Out, Loops, Fade-Dauer/-Pegel), dazu Undo/Redo, Edit/Live und Speichern in die eigene Showdatei. Neue Cues, Dateien, Ziele, Einstellungen und „Speichern unter“ bleiben beim Host-PC (`admin`): Dort wird die Show im Detail vorbereitet, das iPad korrigiert nur schnell.

## Springen hinter einen Loop, Samples, kHz, Wellenform in Live (0.8.0)

- Wird eine Audio-Cue hinter einen oder mehrere Loops geladen oder gesprungen, startet sie im Abschnitt, in dem die Zeit liegt (`Engine::section_at`): Die Loops davor gelten als vorbei. Vorher sprang sie in den ersten Loop zurück, und der Editor begrenzte den Sprung auf das Ende des ersten Loops.
- Puffergrößen heißen in der Oberfläche „samples“ (pro Kanal, wie bei den Audio-Schnittstellen); das Feld im Protokoll bleibt `buffer_frames`. Abtastraten werden als kHz geschrieben (`sm_audio::fmt_khz`).
- Die Wellenform in Live ist eine Einstellung pro Computer (`desktop.json`, `live_waveform`, aus): Sie zeigt die zuletzt gestartete laufende Audio-Cue, sonst die Audio-Cue in Bereitschaft.
- Music-Cues steuern Apple Music oder Spotify per AppleScript (`osascript -e`, `sm-io/music_out.rs`), nur auf dem Mac. Der Fade läuft im Skript selbst; die letzte Cue pro App gewinnt (ein noch laufendes Skript wird beendet). Die Musik läuft über den Ausgang der App, nicht über den Audio-Patch von Show Master; auf dem Backup-Rechner bleiben Music-Cues stumm wie HTTP-Cues.
- Audio-Geräte (Ausgänge und LTC-Eingänge) werden pro Name nur einmal abgefragt (`PROBED` in `cpal_backend.rs` und `input.rs`): cpal 0.15 öffnet auf macOS bei jeder Format-Abfrage den Eingang des Geräts, und das Mikrofon-Symbol blinkte durch den 3-Sekunden-Gerätecheck ständig. Erst cpal 0.18 fragt ohne Eingang ab; der Umstieg ist ein eigener Schritt.
- Ausgehender Timecode und Cues richten sich nach dem Moment, in dem der Ton *zu hören* ist (`heard`-ClockMap in `sm-io/hub.rs`, gestempelt im Audio-Callback mit cpals `playback − callback`), nicht nach dem Rendern; eingehender Timecode wird ebenso auf das Gehörte abgebildet. Vorher lief MTC um etwa zwei Audio-Puffer vor, der Click in Maestro kam entsprechend zu früh. MIDI-Trigger von außen bleiben auf der Render-Uhr.
- Chaser (`sm-core/chase.rs`, Kopie in Maestro): Einrasten mit dem am wenigsten verspäteten der Einrast-Frames, Ausgleichsgerade auf die frühesten Ankünfte verschoben (Verzögerung ist nur je später), Nachkorrektur ab 2 ms statt einer Viertel-Frame.
- Maestro-Cue wie der Lantern-Cue: ein OSC-Cue an `/maestro/<befehl>` (UDP 7481), eigener Editor nur in der Desktop-App; Song per Nummer der Setlist, weil Maestros Fernsteuerung Nummern nimmt.
- Probe-Modus ist ein Schalter im Edit-Modus (`rehearsal` in der Engine, `set_rehearsal`), kein dritter Modus; Live schaltet ihn ab. Der Timecode wird beim Aktionsstart eines von Hand gestarteten/verschobenen Audio-Cues gesetzt, berechnet aus der Show (eigener TC-Trigger oder TC-Cue davor über Auto-Continue/-Follow); liegt er schon richtig (< halbes Frame), bleibt er unberührt.
- Test-Audios als Test-Listen (`CueList.test`) statt als Cue-Markierung: eine ganze Liste ist im Live-Modus ausgeblendet und gesperrt; Ketten (Auto-Continue) gehen nie über Listen hinweg, so bleibt nichts halb erreichbar.
- Marker (`AudioCue.markers`, Dateizeit) mit Vorlauf in Sekunden (`settings.preroll`), nicht in Takten: Show Master kennt kein Tempo.
- Rehearsal ist doch ein eigener Modus (EDIT · REHEARSAL · LIVE), nicht ein Schalter im Edit-Modus (ersetzt die Zeile oben): Ansicht wie Live, nur Schnellbearbeitungen (`is_quick_edit`, dazu Marker und Notizen), Wechsel aus Rehearsal nie mit Rückfrage. Pause nimmt im Probe-Modus den Timecode immer mit.
- Probe-Notizen liegen in der Show (`rehearsal_notes`), damit sie mit der Show gespeichert und rückgängig gemacht werden; Zeit, Cue und Position füllt der Server aus.
- Im Live-Modus keine Sprünge in Songs (Seek, Marker, ±s, Again), gesperrt in der Engine, damit es auch für Tablet, OSC und MIDI gilt. Loops und ihr sofortiger Ausstieg bleiben erlaubt (Überblendung mindestens 50 ms).
- 2026-12-12: Post-Wait kann den Loops folgen (Option pro Cue `post_wait_loops`, Standard aus): an jedem Loop-Ende wird ein noch ausstehender Post-Wait um genau die Länge des Durchgangs verschoben – dieselbe Stelle wie der Timecode-Rücksprung (`vamp_wrap`). So feuert Auto-Continue an derselben Stelle im Audio, egal wie oft geloopt wurde.
- 2026-12-12: Desktop zeichnet bei laufendem Timecode mit 25 fps neu (vorher 4 fps, wenn keine Cue lief und kein Pegel anlag); die Engine war nie betroffen.
- 2026-12-14: Desktop-Oberfläche nutzt die gemeinsamen Design-Tokens der Showtime Suite (`ui_kit.rs`, identische Kopie in allen Apps). Hochkontrast bleibt eigener Zweig; GO-Grün dunkler (21,128,61), damit weiße Schrift 5 : 1 hat; Fensterrand 8 px, Überschriften 20 px, damit die Einrichtung bei 760 × 540 dicht bleibt.
- 2026-12-16: Pulse-Meldung: Show Master fragt die Statusseite von Pulse ab (alle 2 s, eigener Thread, pro Rechner in `pulse.json`, Standard aus), statt dass Pulse sendet. So braucht Pulse keine PIN, die auch GO auslösen dürfte, und ein stummes Pulse fällt auf (nach 3 Fehlversuchen). Die Meldung schwebt, damit sich im Live-Modus nichts verschiebt.
- 2026-12-16: `/api/v1/health` ohne Anmeldung, nur lesend: keine PINs, keine Pfade, Namen nur ohne Ansichts-PIN. Der Show-Fingerabdruck lässt Audiogerät und Fernsteuerung weg, weil sie zum Rechner gehören (und damit PINs auch nicht als Hash hinausgehen). Die Dateisuche läuft höchstens alle 5 s und nie auf dem Engine-Thread.
- 2026-12-24: Knöpfe mit Symbolblock (`ui_buttons.rs`, identische Kopie in allen Apps; `btn.rs` ergänzt Touch-Höhe, Hochkontrast-Rahmen, Menüs und die Kacheln der Live-Ansicht). Drei Bedeutungen von Grün bleiben getrennt: tiefgrüne Fläche = GO, grüner Rahmen/Zeile mit dem Wort NEXT = Cue in Bereitschaft, helles Grün auf kleinen Flächen = Akzent der App. Blau heißt nur noch „läuft“, die Auswahl ist deshalb neutral grau. In Live gibt es keinen „primary“-Knopf außer GO.
- 2026-12-24: Speichern und Autosave laufen auf einem eigenen Thread (`saver.rs`); die Antwort auf „Speichern“ kommt erst, wenn die Datei geschrieben ist. „Speichern unter“ und Medien sammeln bleiben auf dem Befehls-Thread, weil danach die Pfade im Dokument geändert werden.
- 2026-12-24: Cues, die sich ohne Zeitverlust gegenseitig starten, werden nach 10 000 Ereignissen in einem Schritt gestoppt und gemeldet.
- 2026-12-24: MIDI-Ausgänge werden neu geöffnet, sobald sich die Liste der System-Ports ändert (Blick alle paar Sekunden), nicht durch Wiederholen beim Senden: So stört ein fehlender Port das Timing der anderen nicht.
- 2026-12-25: Beamweave-Cue wie der Lantern-Cue: ein OSC-Cue an `/beamweave/<befehl>` (UDP 9000), Rechnerliste über `_beamweave._udp`. Szene als Nummer oder Name; reine Zahlen gehen als Zahl hinaus.
- 2026-12-25: Verspätetes GO auf dem Backup (> 500 ms, `link::LATE`): Cue überspringen, Playhead weiter. Die Verspätung ergibt sich aus der Sendezeit in jeder Nachricht gegen die schnellste Nachricht der letzten Minute, die Uhren der Rechner müssen nicht übereinstimmen. Andere Befehle (Stop, PANIC, Pause) gelten auch verspätet.
- 2026-12-25: GO hebt die Pause auf (auch den mitpausierten Timecode). Neue Steuerungs-PIN meldet alle Geräte ab, auch gekoppelte.
- 2026-12-25: Steht die Uhr des Audiogeräts (abgezogen oder > 1 s still), zählt die Wanduhr weiter (`Still` in `sm-io/hub.rs`). Audio-Befehle rechnen die überbrückte Zeit wieder heraus, damit eine wiederkehrende Ausgabe nicht versetzt läuft.
- 2026-12-25: OSC mit Wert 0 löst nichts aus (Taster senden beim Loslassen 0), außer die 0 ist der Wert selbst (Pegel, Zeit, Cue-Nummer).
- 2026-12-26: Das Linux-Programm wird mit cargo-zigbuild gegen glibc 2.31 gebaut (wie der Launcher), damit es auf Ubuntu ab 22.04 läuft; ein normaler Bau auf Arch verlangt die neueste glibc. Den Fensterrahmen unter GNOME/Wayland zeichnet winit selbst (`wayland-csd-adwaita`, nur unter Linux), dort gibt es keinen vom System.
- 2026-12-26: Fade-Cues wirken auf den Cue, nicht auf die gerade spielende Stimme: Der Cue merkt sich Pegel und Routing (`FadedMix` in der Engine), jede weitere Stimme (Sprung, Loop-Ende) startet damit, ein laufender Fade läuft mit der Restzeit weiter. Nur „From start“ beginnt wieder mit dem eigenen Pegel, weil der Song dann wie neu gestartet ist.
- 2026-12-26: Ausgangstest: eine einzige Stimme mit einem Kanal je Ausgang, auf eigenem Thread vorbereitet, kein Engine-Befehl (wird also nicht an den Backup gespiegelt). Ob er laufen darf, prüft der Server beim Start und noch einmal, wenn er fertig vorbereitet ist; jeder startende Cue und jedes Stop beendet ihn. Pegel fest: Sprache -9 dBFS Spitze, Rauschen -20 dBFS RMS, nichts unter 20 Hz.
- 2026-12-26: Lichtknöpfe sind normale Cues in einer Test-Liste mit `light: true`. Damit gelten Sperre in Live, Undo, Backup-Spiegelung und Inspector ohne eigenes System.
- 2026-12-26: Alles, was man nur vor Probe oder Show ausprobiert, liegt im Tab „Checks“ neben den Cues (nur Rehearsal, am Rechner und auf dem iPad). Die Probe-Leiste bleibt für das, was man während der Probe braucht: Springen, Marker, Notizen.
- 2026-12-26: Show-Check: Was dieser Rechner weiß, steht sofort da (Preflight, nach Bereichen zusammengefasst); jedes Gerät im Netzwerk wird auf einem eigenen Thread gefragt, der Engine-Thread sammelt nur ein. OSC über UDP antwortet nicht: Lichtpulte und andere Rechner werden angepingt, Beamer über ihren TCP-Port gefragt; bei Lantern und Beamweave verrät ein leeres UDP-Paket, ob der Port zu ist.
- 2026-12-26: Timecode-Test läuft ab 23:50:00:00, weit weg von den Zeiten der Shows, und die Engine löst dabei keinen Timecode-Trigger aus. Er endet nach einer Minute, mit jedem Cue und mit jedem Moduswechsel.
- 2026-12-26: Testbild über `/lantern/testpicture` und `/beamweave/testpicture` (0/1), beide zeigen dasselbe Bild. Nur an Ziele, die in der Show stehen oder im Netzwerk gefunden wurden. Show Master schaltet es beim Verlassen von Rehearsal, beim Laden einer Show und beim Beenden selbst wieder aus.
- 2026-12-28: Cue-Typ Maestro entfernt, weil Maestro ab 2.0 keine Befehle mehr annimmt (kein OSC-Eingang). Gespeicherte Maestro-Cues waren schon immer OSC-Cues; sie bleiben unverändert, senden weiter und zeigen im Inspector einen Hinweis. Der Show-Check fragt ihr Ziel weiter als „Maestro“ ab.
- 2026-12-28: Das Fenster reiht Befehle direkt beim Absenden ein (`Handle::begin`) und wartet nur auf die Antwort in einer eigenen Aufgabe. Vorher reihte die Aufgabe selbst ein, und Befehle desselben Bildes konnten sich überholen.
- 2026-12-31: Subwoofer-Test einmal am Ende des Ausgangstests, auf allen Mains zugleich (Front Left/Right, Main…, Mono; ohne passende Namen die ersten beiden Ausgänge). Der Pegel wird durch ihre Zahl geteilt, weil sich derselbe Bass addiert.
- 2027-01-01: Ansagen des Ausgangstests spricht die Stimme des Betriebssystems; eigene Aufnahmen liegen nur auf dem jeweiligen Rechner (`speech/own` neben den Einstellungen) und kommen nie ins Programm oder Repository. `spoken()` ordnet Kurz- und deutsche Namen zu.
