### 2026-04-17 - Progress bar on Recent Recordings detail pane

- Request: show playback progress bar on the detail pane after selecting a recording from the Recent Recordings list, matching the list row behavior.
- Rationale: users expect to see resume progress consistently, not just in the list view.
- Symptoms discovered:
  - progress bar was visible in the Recent Recordings list but missing from the detail pane
- Solution:
  - added the same progress bar logic to the detail pane for in-progress, unwatched items
- Validation:
  - TypeScript diagnostics clean; production build run after update
# Engineering Journal

This file adds the decision context that is usually missing from commit messages and GitHub activity history. Entries should stay concise and focus on why a change was made, what symptoms were observed, and how the solution was validated.

## Native v2.5.4

### 2026-12-31 - Native: riding out short connection gaps

- Request: playback stalled on Starlink, where the connection is good but has occasional short gaps.
- Symptoms (local server that freezes or drops a 6 Mbps stream): recordings buffer far ahead (mpv's 150 MB) and ride out freezes, but mpv stops reconnecting about 11 s after a drop, so playback ended when the buffer ran out. An in-progress recording (HLS) ended after any failed playlist refresh. Live TV had about 1 s buffered, stalled on any gap, and ended for good on a drop.
- Solution (`player::connection`):
  - mpv reconnect options per stream type, for about two minutes on recordings. Silent connections time out after 15 s (live) or 30 s (recordings) instead of 60 s.
  - HLS also gets `reconnect_on_network_error`. Reopening isn't an option there: the DVR's playlist isn't marked `EVENT`, so ffmpeg can't seek it and it would restart from the beginning. Other streams don't get it, because it delays the error for an unreachable server.
  - Settings > Live TV Buffer (Off / 5 / 10 s, off by default) starts live TV that far behind, using `cache-pause-initial` and `cache-pause-wait`. It costs that much tune time.
  - A live channel whose stream ends is reopened every 5 s for up to 2 minutes. One that never played still reports its error at once.
  - "Buffering… N%" / "Reconnecting…" over the video. "No data" is judged by `demuxer-cache-time` not advancing; `cache-speed` keeps its last value when data stops.
- Known limits: live TV loses whatever aired during a drop, and the picture can hold for about that long even with a buffer. Retry waits double (up to about a minute), so a recording with an empty buffer can resume a while after the connection does.
- Validation: unit tests, plus `live_reopen_with_mpv` (ignored test, real headless mpv) against the local server: 3 s and 25 s drops, 8 s and 35 s freezes. Buffering messages confirmed by the user in the app over Starlink.
- Follow-up: frequent buffering remained because one connection from the DVR got only 5 to 9 Mbps (dips to 2) against a 7 Mbps recording, while four together got 17. No client buffer fixes that. Switching the Linux DVR host's TCP congestion control to BBR (`net.ipv4.tcp_congestion_control=bbr`) made a huge difference, per the user. A streaming quality setting (the DVR's lower HLS variants) was considered and not needed for now.

## Native v2.5.3

### 2026-12-08 - Native: Play Recording on an in-progress recording played live

- Request: choosing Play Recording for something still recording started the live stream, not the recording.
- Symptom: the right file was loaded, but at the live point. A still-recording file's HLS playlist has no `#EXT-X-ENDLIST`, so ffmpeg treats it as live and starts 3 segments from the end (`live_start_index=-3`).
- Solution: `Player::load_url` sets `demuxer-lavf-o=live_start_index=0` for everything except live TV, and clears it for live TV, on every load (mpv keeps it across loads).
- Validation: against an in-progress recording on HaleHollandCt, ffmpeg opened `stream1009.ts` by default and `stream0.ts` with the option. Not yet confirmed in the app.

## Native v2.5.2

### 2026-12-03 - Native: pop-out controls woke on any mouse movement

- Request: while popped out, moving the mouse anywhere on screen, even outside the pop-out, brought the player controls back. Docked, only movement over the DVRDesk window does.
- Symptom: the idle check also counted `pointer.motion()`, raw device motion. eframe 0.29 sends raw motion to the *focused* viewport whatever the pointer position, and the pop-out keeps focus while watching.
- First fix: raw motion counted only while `pointer.has_pointer()` (pointer over that viewport). Fixed it on Ubuntu 26.04 but not on Windows. Likely cause: the pop-out is moved by dragging the video (`StartDrag`), and Windows' modal move loop can lose winit's `TrackMouseEvent` leave tracking, so no `CursorLeft` arrives and egui keeps a stale pointer position.
- Solution: raw motion is no longer used at all. The per-frame position delta already catches movement over the window (video is drawn through mpv's render API, not a child window, so the window gets every move). Clicks and presses unchanged.
- Validation: confirmed by the user in the app on Ubuntu 26.04 and Windows (v2.5.2 release build).

## Native v2.5.1

### 2026-12-03 - Native: generic show banners

- Request: "Nvidia CEO Faces Congress" (CNN) still showed a broken image after the v2.5.0 detail-page fallback.
- Symptom: the show's own `image_url`, not just the recording's, was `<dvr>/tvbanners/generic/generic_tvbanners_h6.png`, which the DVR answers with 404 (both of the user's servers). The TV Shows grid and header use the show image with no fallback.
- Solution: `thumb::resolve` routes DVR-hosted `/tvbanners/` paths through the DVR's image proxy, `<dvr>/tmsimg/tvbanners/...`, which serves the same file (other shows already get the working `tmsimg.fancybits.co/tvbanners/...` URL). Covers every image built through `resolve`.
- Validation: proxy URL confirmed 200 `image/png` via `curl`; unit test for the rewrite. Not yet seen in the app.

## Native v2.5.0

### 2026-12-03 - Native: Watch Live / Play Recording everywhere, live DVR updates

- Request: picking a recording in progress played the live stream instead of offering the recording; the choice was also missing from Recent, and the dialog was crowded. A CNN recording's detail page showed a red triangle. The guide should refresh only when its data is actually stale.
- Symptoms:
  - The guide offered the choice only when its cached `/dvr/jobs` entry had a `FileID`, and the jobs list was fetched once per visit, so a recording that started after the guide loaded tuned live.
  - Recent/TV Shows played in-progress recordings directly, with no choice.
  - The CNN recording's `image_url` was a generic `/tvbanners/generic/...png` that 404s on the DVR itself; egui drew its broken-image glyph.
- Solution:
  - One app-level play-choice dialog (`ui/play_choice.rs`) for every in-progress play: channel, start time, elapsed, Watch Live / Play Recording / Start Over. The guide re-fetches jobs on click when its cache has no file id yet.
  - Detail artwork tries each image URL in turn, skipping any that failed.
  - Subscribes to `/dvr/events/subscribe`, the change feed the DVR's own admin page uses (event names read from its `bundle.js`). Job/rule/file events schedule throttled background refetches (`dvr_events.rs`); `programs.set` is patched in place; `hello` (every reconnect) refreshes everything loaded. Guide listings are re-fetched when `/dvr`'s `guide.updated_at` advances (checked every 5 min on Live) or today's 24h window is 6h old. Recent's 2-minute poll runs only while the feed is down.
  - The feed follows the active server (id and URL). Deleting the active server in Settings now goes through the same reset as a sidebar switch.
- Validation: builds; unit tests for event parsing, refresh coalescing/throttling and the job lookup; an ignored live test connected to a real Channels DVR and received `hello` and `guide.updated_at`. Not yet observed in the app: real job/file events driving refreshes, and the new dialog's look.

## Native v2.4.1

### 2026-11-25 - Native: player controls on mouse movement, option to keep them visible

- Request: the player controls only reappeared after a click in the video; they should appear when the pointer moves over it. Also add an option to keep them visible.
- Symptom: the overlay already treated pointer movement as activity, but checked it with egui's `is_moving()`. That reads a smoothed velocity which needs at least 3 position samples within 0.1 s, and ordinary movement over the video often never produced them, so only clicks reset the hide timer.
- Solution:
  - Activity is now any per-frame pointer delta (or raw motion), click or press. The 3 s hide delay is unchanged.
  - New persisted setting `keep_player_controls_visible`, toggled from Settings → Appearance or the player's Pin Controls / Unpin Controls button. It applies docked and in the PIP window.
- Validation: builds; tests pass. Confirmed by the user in the app.

## Native v2.4.0

### 2026-11-19 - Native: scrubber hover thumbnails

- Request: show a thumbnail preview when the pointer is over the playback timeline.
- Solution:
  - libmpv has no thumbnail API, so `player::thumbs` runs a second, headless mpv (no video or audio output, paused, frames scaled to 240 px wide) on a worker thread. For each hovered 10 s bucket it keyframe-seeks, waits for the playback-restart event, and writes a JPEG with mpv's screenshot command; the UI decodes it into a cached egui texture.
  - The worker starts on the first hover, so no extra connection is opened to the DVR unless the user scrubs, and it is torn down when playback closes or the URL changes. Scrubbing faster than decoding drops superseded requests and only decodes the newest bucket. Until a bucket is ready the card shows the nearest cached one. Live streams show the timestamp only.
- Symptom: the card was clipped by the top of the window in the PIP window, where the controls float along the top edge.
- Solution: the card sits above the scrubber when it fits and below it otherwise.
- Validation: builds with no warnings; an ignored test (`THUMB_TEST_URL`) grabs a frame from a generated video, which confirmed screenshots work with `vo=null`. Confirmed by the user in the app.

## Native v2.3.0

### 2026-10-10 - Native: picture-in-picture player window

- Request: undock the video into its own window that can be resized independently.
- Solution:
  - A Pop Out / Dock button in the player controls. Popped out, `player_overlay` renders into an egui immediate viewport: a separate always-on-top native window (default 640x420, min 240x135), and the main window goes back to normal browsing. The OS close button on the PIP window docks the video back rather than stopping it.
  - No mpv changes were needed. eframe's glow backend uses one GL context with a surface per window, so the existing render context paints into the PIP window's framebuffer. mpv letterboxes to whatever shape the window is resized to.
  - The overlay body (shortcuts, controls, scrubber, video, stats) was factored out of `show` so it draws identically docked or popped out. Input is per viewport, so while popped out the shortcuts only fire when the PIP window has focus; typing in the main window's search box doesn't trigger play/pause. The control row now wraps so a narrow PIP window doesn't clip buttons.
  - PIP mode is kept for the session, so tuning another channel from the guide while popped out stays in the PIP window. Popping out of a fullscreen main window exits fullscreen first. If the backend reports no native multi-window support (`ViewportClass::Embedded`), it falls back to docked.
- Symptom: the PIP window didn't stay on top on GNOME/Wayland. winit's Wayland `set_window_level` is an empty function, since Wayland has no protocol for an app to raise its own window, so the main window's "Keep window on top" setting never worked there either.
- Decision: document the workaround instead of forcing the X11 backend (XWayland), which would bring X11's limits, such as blurrier fractional scaling, to every Linux user. On a Wayland session, the Pop Out tooltip and the Settings checkbox explain how to use GNOME's Alt+Space → Always on Top (`ui::always_on_top_hint`). The README notes it too.
- Validation: builds with no warnings and tests pass. Not yet tried against real playback.
- Symptom: on GNOME/Wayland, the PIP window froze whenever the main window lost focus, and GNOME reported the app as not responding.
- Cause: the PIP window is drawn inside the main window's frame, which ends with the main window's `swap_buffers`. With vsync (swap interval 1), that swap waits for the compositor's next frame callback. GNOME stops sending those to a window hidden behind others, so the swap blocked the whole event loop, including GNOME's "are you alive" pings.
- Solution: vsync is off on Wayland (`main.rs`), so swaps never wait. Repainting every frame would then spin a CPU core, so on Wayland the player's repaints come from mpv's render update callback (`mpv_render_context_set_update_callback`, registered in `Player::new`). It requests a repaint of the root viewport once per new video frame. The overlay adds a 250 ms repaint to keep the clock and control auto-hide ticking while paused. X11, Windows and macOS keep vsync and repainting every frame as before.
- Validation: builds with no warnings; the app launches cleanly on GNOME/Wayland. Confirmed by the user: the PIP window keeps playing with the main window covered or minimized.
- Request: keep the PIP window at the video's aspect ratio, so once the controls hide the window is exactly the picture.
- Solution:
  - In PIP mode the controls float over the top of the video on a translucent background instead of taking layout space above it, so showing or hiding them doesn't change the video's size. Docked mode is unchanged.
  - winit has no aspect-ratio lock, so `snap_pip_to_aspect` corrects the size instead. The window takes the video's shape as soon as mpv knows it (`dwidth`/`dheight`, which already account for non-square pixels), and again whenever a video with a different shape starts. It doesn't snap while maximized or fullscreen. The default PIP size is now 640x360.
- Symptom: the first version, which snapped once a resize had held still for 300 ms, never snapped on Wayland, leaving black bars. The user also wanted the shape held during the resize, not fixed afterwards.
- Cause: it read the size from `viewport().inner_rect`, which needs the window position. winit's Wayland `inner_position` is NotSupported, so it was always `None` and the function returned early.
- Solution: read the size from `ctx.screen_rect()`, and correct every user-driven size change on the next frame. During a drag the window manager sends sizes based on the drag's starting size plus the pointer's movement. So the edge being kept is found by comparing each such size with the window manager's previous one, not with our own corrected size; mpv's keep-aspect resizing on Wayland works the same way. A size equal to the one we last requested is our own correction landing and is ignored. Sizes more than 500 ms apart start a new drag, compared with the size before it.
- Symptom: the per-frame correction worked, but the edges flickered while dragging.
- Cause: a border resize is driven by the window manager. winit applies its size and eframe draws a frame at it before the app sees it, so every pointer move shows one wrong-shaped frame. winit has no hook that lets the app adjust a proposed size before it's drawn.
- Solution: the PIP window has no decorations and resizes itself. Invisible 8 px grab zones on the right edge, bottom edge and bottom-right corner (`pip_resize_handles`) treat the pointer position as a suggested size, and `fit_aspect` sets the window to the nearest size with the video's shape: edge drags follow that edge, and corner drags take the closest point on the line of correctly shaped sizes. Only right and bottom, because growing from the left or top means moving the window too, which Wayland doesn't let an app do. Dragging the picture moves the window (`StartDrag`), and double-clicking toggles fullscreen. The per-frame correction stays for resizes the app doesn't drive, such as a keyboard resize from GNOME's window menu.
- Validation: builds with no warnings. Confirmed working by the user on GNOME/Wayland.
- Request: open the PIP window at the size the video had while docked.
- Solution: the docked overlay records its video area each frame. When the PIP window opens, `pip_open_size` fits the video's shape inside that area, which drops mpv's letterbox bars and leaves the picture as it was shown. The result is held for the life of the window, because a changed builder size would make egui resize the window again. It falls back to 640x360 if nothing has been shown docked yet.
- Validation: builds with no warnings. Not yet tried against real playback.

### 2026-10-10 - Native: guide day picker (two weeks)

- Request: like the admin page's Live TV view, show the guide a day at a time with a day dropdown: "Today", then weekday names, then weekday and date ("Saturday 10/17/2026").
- Findings: the admin page pages the guide with `GET /devices/ANY/guide?time=<unix secs>`. The XMLTV form this app uses honours the same `time` parameter (checked with curl: each request returns 24 h of programs from `time`, plus those already in progress). HaleLeahi has guide data to about 15 days out.
- Solution:
  - A Day dropdown in the Live toolbar with 14 days (`GUIDE_DAYS`): Today, the weekday name for days 1–6, and weekday plus date for days 7–13, where a name alone would repeat. ◎ Now also returns to Today.
  - Picking a day clears the guide; `ensure_live_loaded` refetches it with `time` set to that day's local midnight (`day_start`; today still fetches from now). `Msg::GuideLoaded` carries its day, and a response for a day that's no longer selected is dropped.
  - Later days open at midnight instead of now: `focus` replaces now for the initial scroll, the origin-shift anchor, the timeline bounds and the placeholder blocks. Guide history merges only into today, since on a later day it would stretch the timeline back across the days in between.
- Follow-up: a later day could be scrolled back into the previous evening. The cause: a `time=` fetch also returns programs already in progress at that time, starting up to about 3.3 h earlier, and the timeline began at the earliest start. A later day's timeline now begins at its midnight, and programs in progress then are drawn from the left edge (`x0` is already clamped to the timeline start, so their titles stay visible). Today is unchanged and still merges guide history.
- Decided against keeping every fetched day and showing them as one timeline: the guide's program index is rebuilt every frame, and each row's programs are copied as it draws, so two weeks (about 60,000 programs on HaleLeahi) would cost about 14 times one day's work per frame. Worth revisiting only after that's cached between frames.
- Validation: builds with no warnings and tests pass, with new tests for the day labels and midnight start. Not yet tried in the running app.

### 2026-10-10 - Native: guide timeline reaches the end of the loaded data

- Symptom: a Search jump landed at the guide's right edge with only a sliver of the program showing; the guide wouldn't scroll further.
- Cause: the timeline ended at now + `GUIDE_DURATION_SECS` (24 h). The XMLTV fetch returns every program that starts inside its window, and long ones end after it: on HaleLeahi, 155 of 4,272 programs ended past the window, the latest by 8.9 h. Their cells were cut off at the edge of the scroll range.
- Solution: the timeline runs to the latest `stop` among the loaded programs, and never ends earlier than the 24 h window. The ruler ticks and the placeholder blocks for channels without guide data use the same end point, so they extend with it.
- Validation: the overrun was measured against the DVR's XMLTV feed with the app's fetch parameters. Builds with no warnings and tests pass. Not yet tried in the running app.

### 2026-10-10 - Native: Search finds guide airings and opens the guide on them

- Request: include guide matches in Search results; clicking one should open the guide at that program.
- Solution:
  - Search adds "On TV" rows from the Live screen's own channels and guide data (`LiveState`), which Search now loads too. Matching follows the search type: Title and Series Name use the program title, Summary its description, Any either. Only programs airing now or later are included, the same rule the guide's own search uses. Rows show the channel ("Ch 5 KHNL") under the type and the air time in the date column, soonest first, after the library results. An "Include TV Guide" checkbox turns them off, and a spinner shows while the guide is still loading.
  - Clicking one sets `LiveState::jump_to` and opens Live. Once channels and the guide are loaded, the jump becomes a one-hit guide search (`SearchMatch::Program`), reusing that path's row and time scrolling and yellow highlight; the toolbar search box shows the title. It clears category and source filters first so the channel's row exists, and sets `scrolled_to_now` so the first "Now" positioning doesn't pull the view back. A channel that's hidden shows the guide's "No match".
  - Search's result targets became `SearchTarget::{Screen, Guide}`.
- Validation: builds with no warnings and tests pass, with new tests for guide matching (current/future only, soonest first, title vs description). The guide jump itself is UI code without a test and hasn't been tried in the running app.

### 2026-10-10 - Native: recordings only seconds long are flagged and explained

- Symptom: neither episode of The Whole Story With Anderson Cooper would play, with no error, although both files are on disk.
- Cause: each file is about 9 MB and 1.3 s long, from an hour-long recording job (`JobDuration 3660`). Signal stats were clean all hour (1,826 good samples, about 4.6 Mbps), so the stream reached the DVR but almost none of it was written. Three Arena With Kasie Hunt recordings are the same; all five are from channel 51 on one tuner, July 26 to August 14, 2026. mpv read the 1.3 s, never decoded a frame ("non-existing PPS"), reached the end and stopped. With `keep-open` that isn't an error, so nothing was reported.
- Solution:
  - `Recording::zero_length` became `too_short`: completed and under 60 s (`MIN_RECORDING_SECS`), since no real program is that short. The library API reports the length but not the scheduled length, so a fixed threshold rather than a percentage. The Corrupt badge, the detail page warning ("The DVR only saved 1.3 seconds…"), the Details status, the scan summary's "too short to play" count and its Select these all use it.
  - Playback: if a non-live recording under 60 s reaches its end (`eof-reached`), the player closes and the error banner says how many seconds the DVR saved.
- Validation: builds with no warnings and tests pass, with new tests for the 60 s rule and the Details status. Not yet tried in the running app.

### 2026-10-10 - Native: episode multi-select, bulk actions and a live file scan

- Request: clean up the library. Multi-select in the episode views, mark many watched or unwatched, trash many. To support that, show the broken recordings (missing from disk, and empty) in the lists, using a scan that updates the cards as it goes.
- Solution:
  - File scan: while a show's episode grid is open, every completed episode is checked through `FileChecks` (cached for 5 minutes). A tokio semaphore now caps checks at 4 in flight, because a show can have hundreds of episodes and the DVR is also serving live TV (tokio's `sync` feature added for it). Cards get "File missing" / "Empty file" badges as results land. A status line shows progress, then "N missing from disk, M empty or 0 length" with a **Select these** button.
  - Multi-select (TV Shows episode grid): a checkbox on each card (shown on hover, and on every card once any is checked), Ctrl/⌘-click to toggle, Shift-click for a range in grid order. While anything is selected, a plain click toggles instead of opening the episode, and double-click doesn't play. Esc or Clear ends it. The selection belongs to one show, drops trashed episodes, and keeps only what's visible, so marking episodes watched under the Unwatched filter deselects them.
  - Bulk actions: Select all, Mark Watched, Mark Unwatched, and Trash… with a confirmation listing the episodes. Each runs in one background task that sends requests one at a time instead of all at once, and every result goes through the existing per-item handling (`Msg::WatchedToggled`, `Msg::Trashed`), so cards update or disappear one by one. Watched changes are applied to the lists immediately, as with a single toggle.
  - Failed trash and watched changes, which were only printed to stderr, now show in the error banner (the playback error banner, generalized and renamed `error_notice`) and go to `dvrdesk.log`.
- Validation: builds with no warnings and tests pass, including new tests for toggle and Shift-range selection. Not yet tried in the running app; bulk trash in particular hasn't been run against the DVR.

### 2026-10-10 - Native: badges wrap onto more lines

- Request: when an episode has more badges than fit on one line, wrap them to the next.
- Cause: the badge rows were already `horizontal_wrapped`, but each badge was an `egui::Frame` around a label. A Frame lays out a child UI at the cursor on the current line (`available_rect_before_wrap`), so it never moves to the next line. A headless test showed the old badges staying on one line past a card's 184-point width, with the last ones squeezed into narrow columns and their text broken onto many short lines.
- Solution: `ui::badge` measures the text and reserves the badge's exact size with `allocate_exact_size`, which does wrap, then paints the pill and text itself. Episode/movie cards and the recording detail page both use it, with their existing sizes and padding.
- Validation: builds with no warnings and tests pass, including a new test that lays out eight badges at card width and checks they fit and use more than one line. Cards in the same grid row can now differ in height when one has more badge lines.

### 2026-10-10 - Native: mouseover highlighting in every list

- Request: highlight list rows on mouseover, in all lists.
- Findings: text-only rows (Collections, Library groups, the sidebar) already highlighted through `selectable_truncated_label`, and so did the Live guide's program blocks. Rows with a thumbnail didn't: `row_click` registers a click area over the whole row after the label, so the label is never the hovered widget and its own highlight never shows. That covered Recent, TV Shows' show list, Downloads, Collections' shows and Library videos. The Search table and the episode/movie card grids had no hover feedback at all.
- Solution:
  - Thumbnail rows: `row_background` reserves a paint slot (`Shape::Noop`) before the row is drawn, and `row_click` fills it with the hovered-widget color when the row is hovered, so the highlight sits behind the thumbnail and text.
  - Search: the table's cells sense clicks, which turns on egui_extras' own hovered-row fill (it only paints it for interactive cells). A click anywhere on a row now opens the result, as its title button does.
  - Cards: the fill switches to the hovered color, using last frame's hover state (it's only known after the card is drawn) plus a repaint when it changes, so it doesn't wait for the next mouse move. Pointer position is used rather than the card's response, so the card stays lit over its download icon.
- Validation: builds with no warnings and tests pass. Not yet tried in the running app.

### 2026-10-10 - Native: detail page checks whether the DVR has the file

- Finding: on the user's DVR, every recording made before July 3, 2026 (446 of 599, all with Windows-style `TV\...` paths) returns 404 from `stream.mpg`, apparently since the DVR moved to Linux storage (`/srv/dvr`). So do 31 Rachel Maddow Show recordings with Linux-style paths. Most have normal durations, so nothing in their metadata (and so not the Corrupt badge) shows the problem until Play fails. The DVR's `Path` is present for all of them; a path says nothing about whether the file exists.
- Solution: `file_check::FileChecks` asks the DVR for the first byte of a completed recording's `stream.mpg` when its detail page is shown. 404 means missing; a success with `Content-Length: 0` means empty. The result is cached for 5 minutes. The detail page then shows a "File missing" or "Empty file" badge and one warning line saying what's wrong, which takes precedence over the general 0-length warning. A check that fails (network error, unexpected status) shows nothing. The playback error banner uses a cached result for its hint. Checking every row of a list was rejected as too slow.
- Validation: builds with no warnings and tests pass. The three responses were confirmed with curl against the DVR (404, 200 with `Content-Length: 0`, 206). Not yet tried in the running app.
- Note: running `rustfmt` on `main.rs` formats every module, and this crate isn't rustfmt-clean, so it reformatted files with no changes in them. That churn was reverted. Format individual files only.

### 2026-10-10 - Native: recording Details / Debug Log, and a Corrupt flag

- Request: bring the Channels DVR admin page's "View Details" and "View Debug Log" into the recording detail page as buttons that open a scrollable dialog. Keep unplayable 0-length recordings in the lists, but flag them as corrupt.
- Findings:
  - The admin bundle (`/bundle.js`) links "View Debug Log" to `/dvr/files/{ID}/log` (plain text, hidden there for imported files). "View Details" shows the file's record, `/dvr/files/{ID}`, in a JSON viewer.
  - The admin UI shows the DVR's `Corrupted` flag as "Interrupted" ("Recording was interupted"), which this app already did. So the new flag needed a different signal.
  - On this DVR, 10 completed recordings have no `duration`. Three (Dateline) serve a 0-byte `stream.mpg` and are `Corrupted`. Seven are missing from disk (`stream.mpg` 404s) and aren't flagged at all. The DVR reports `Duration: 0` for all of them, so that's the signal.
- Solution:
  - `Recording::zero_length()` (completed, duration 0) shows a "Corrupt" badge on cards and the detail page next to the existing flags, plus a warning line on the detail page. The playback error banner's hint uses it as well, replacing the earlier `corrupted`-based hint.
  - Details and Debug Log buttons on the detail page (Recent, TV Shows, Movies) open one resizable dialog with the DVR's text in a selectable monospace view, plus Copy. An empty log says so, and HTTP errors are shown.
  - Details is rendered rather than shown as JSON (`ui/file_details.rs`), in sections: Recording (status, file size, length, scheduled vs. recorded times, IDs), Program, Signal and buffer quality (a table with initial/last/min/max/average and good/bad counts; average is Sum/GoodCount, bitrate in Mbps, non-zero bad counts in red), and Commercials (the detected regions). Raw JSON, which still has everything including the guide feed's `Airing.Raw`, is collapsed at the bottom, and Copy JSON copies it. It's read from `serde_json::Value` instead of a typed struct, because broken recordings leave out `FileSize` and `SignalStats` and a missing field should just skip its row. Timestamps mix Unix seconds and milliseconds, so values above 1e11 are treated as milliseconds. A response for a dialog that's since been closed or switched is dropped.
- Validation: builds with no warnings and tests pass, including new tests that render a full record, a sparse broken one and an empty one in a headless egui pass. Endpoint responses checked with curl for a normal recording (log text), an empty one (empty log) and a missing one (404). Not yet tried in the running app.

### 2026-10-10 - Native: failed playback shows an error instead of nothing

- Symptom: Dateline S6E32 "The Call" didn't start when played from TV Shows, and no error appeared.
- Cause: the recording is empty on the DVR. `/dvr/files/46269` reports `Corrupted: true` and `Duration: 0`, `stream.mpg` answers 200 with `Content-Length: 0`, and the HLS master returns 500. mpv logged `0 bytes read` and "Failed to recognize file format", but the app never read mpv's events, so a failed load left a black player. A failed HLS lookup for an in-progress recording was only printed to stderr.
- Solution:
  - `Player::take_load_error` drains mpv's event queue each frame and reports an `END_FILE` with reason error. The app then closes the player and shows a dismissible error banner with mpv's reason, adding "The DVR marked this recording as corrupted" when it is. A failed HLS lookup uses the same banner. Both are also written to `dvrdesk.log`.
  - The recording detail page warns when the DVR has marked a recording corrupted. It's only a warning, since corrupted recordings often still play with glitches.
  - `stop_playback` only saves a position once mpv is on the new file, so a failed load or an immediate close doesn't save 0 or the previous file's position.
  - mpv's `ytdl` fallback is off. It ran yt-dlp for about 2 s on every failed load, which is never useful for a DVR stream.
- Validation: builds with no warnings and tests pass. Not yet tried in the running app.

### 2026-10-10 - Native: per-video player state resets between videos

- Request: after closing a popped-out video, the next video also opened popped out. The user decided per-video state should reset between views.
- Solution: `stop_playback` (Close, Esc, switching servers) resets `player_pip`, so the next video starts docked. Starting another video without closing, such as tuning a channel from the guide while popped out, still stays in the PIP window. Docking also clears the PIP window's sizing state, so a later pop-out starts fresh.
- Playback speed now resets to 1x for every new video (`start_now_playing`), instead of being kept for the session as in v2.2.0. The user's reasoning: speed is usually tied to specific content.
- Validation: builds with no warnings.

### 2026-10-10 - Native: playback hang at start; wrong resume and saved positions

- Symptom: playing Dateline S8E7 from TV Shows hung the app. After a restart it played fine, and it couldn't be reproduced. The episode's detail page also showed a different image from its card.
- Causes:
  - Hang: a deadlock introduced earlier the same day by the mpv new-frame callback. The callback called `request_repaint_of`, which takes egui's exclusive context lock, from mpv's threads. Every frame, the player overlay read mpv's position and duration inside `ctx.input`, which holds that lock (egui 0.29 `context.rs:899`). When a file starts, mpv's core waits on its video thread; if that thread was in the callback waiting for the lock while the UI thread held it waiting on the core, everything stopped. It only hits when the callback fires inside that window, so it's intermittent.
  - Resume and saved positions: the playback ticks ran on the frame Play was pressed, when mpv still reports the previous file. mpv's log shows the new recording's resume seek sent in the same millisecond as `loadfile` and rejected (`time-pos="5.808" -> -1`), with resume then marked done, so the episode started from the beginning. The same window could PUT the previous file's position onto the new recording, or mark it watched if the previous one was past 90%. S8E7's saved position on the DVR was 28 s, close to where the previous file stopped.
  - Image: by design. Cards prefer the DVR's own screenshot (`thumbnail_url`); the detail page prefers guide artwork (`image_url`), which for Dateline is one show-wide image.
- Solution:
  - The overlay only reads which keys were pressed inside `ctx.input`, and calls mpv after the lock is released.
  - The frame callback (`repaint_notifier` in `app.rs`) only flags a helper thread, which makes the `request_repaint_of` call. mpv's threads never wait on egui's lock, so a future mpv call made under that lock can't bring the deadlock back.
  - Resume, progress saving, commercial skip and caption selection all wait until mpv's `path` matches the URL last loaded (`App::player_on_current_file`).
- Validation: builds with no warnings and tests pass. The deadlock can't be triggered on demand, so the fix is reasoned from the code and egui's source, not seen to stop a reproduced hang.

### 2026-10-10 - Native: dark mode background is dark gray

- Symptom: black channel logos such as CBS were invisible in dark mode wherever they're drawn straight onto the background, for example in the Recent Recordings list. Most logos are transparent PNGs, and the old app's background was a near-black navy (#12121e). The Live guide already drew a gray(51) plate behind logos, so they showed up there.
- Solution: the dark theme's backgrounds in `theme.rs` are neutral grays. The panel is #333333 (the same gray as the guide's logo plate), dialogs and popups are a step lighter (#3b3b3b), text inputs a step darker (#262626), with borders and buttons adjusted to match. Text colors and the blue accent and selection colors are unchanged.
- Validation: builds with no warnings. Not yet looked at in the running app.

## Native v2.2.0

### 2026-09-29 - Native: Windows ARM64 and Linux AppImage releases

- Request: 1.x shipped a Windows ARM64 installer and Linux AppImages; Native only had x86_64 `.deb` and Windows zip.
- Solution:
  - `native-release.yml` builds each platform for x86_64 and aarch64. Linux arm64 uses the `ubuntu-22.04-arm` runner. Windows arm64 cross-compiles on the x64 runner with clang-cl, because `ring` (via rustls) needs clang for that target, which is the same setup 1.x's `release.yml` uses. The arm64 jobs are allowed to fail so they can't block the draft.
  - The AppImage (`native/packaging/linux/build-appimage.sh`) contains the app and guide-history-service in `usr/bin`, where `deploy.rs` looks for the service. libmpv isn't bundled, for the same GPL reason as on Windows. The app dlopens the system's libmpv and nothing else is linked, so no other libraries need bundling.
  - The in-app mpv download chose `mpv-dev-x86_64-*` unconditionally, which would install the wrong DLL on ARM64. It now picks the archive matching the build's architecture. shinchiro publishes `mpv-dev-aarch64-*`.
- Validation: the x86_64 AppImage built locally with the script, launched and ran without errors, and contains both binaries. None of the arm64 builds have run yet; this release's CI run is their first test.

### 2026-09-29 - Native: selectable playback speed

- Request: a user asked for playback speed control.
- Solution: a Speed dropdown (0.5x to 2x) in the player controls, using mpv's `speed` property (pitch-corrected by default). It's hidden for live channels, which always play at 1x. `NowPlaying.live` was added because live channels and library videos both had `recording_kind: None`. The chosen speed is kept for the session. It's set on every load because mpv keeps `speed` across `loadfile`, which would otherwise carry a fast speed into a live channel.
- Validation: builds and tests pass. Not yet tried against real playback.

## Native v2.1.2

### 2026-09-28 - Native: mpv on Windows downloads from inside the app

- Symptom: a forum user couldn't get playback working on Windows. `winget install mpv-player.mpv-CI` failed for them (`0x8a15000f`, a broken winget source), but it would not have helped anyway.
- Cause: the documented install never worked. The winget package (real ID `mpv-player.mpv-CI.MSVC`) is the official mpv zip, which holds `mpv.exe`, `mpv.com`, two `.bat` files and `vulkan-1.dll`, with no `libmpv-2.dll`. winget also only links `mpv.exe` for portable packages. A missing libmpv also made Play silently do nothing, since `start_now_playing` only loaded the URL when the player existed and the overlay only drew when it did.
- Decision: download rather than bundle. The Windows libmpv builds are GPLv3 with many libraries compiled in, so bundling means publishing corresponding source for all of it with every release. DVRDesk is MIT, so bundling would be allowed but is a recurring chore. A user-triggered download from the publisher avoids redistribution entirely.
- Solution (`native/src/mpv_install.rs`, `native/src/ui/mpv_needed.rs`):
  - A dialog opens at startup and on Play when libmpv can't be loaded. On Linux it lists the package to install.
  - On Windows it finds `mpv-dev-x86_64-<date>-git-<id>.7z` (not the AVX2 `-v3` build) in shinchiro/mpv-winbuild-cmake's latest release and downloads it with progress. It checks the file against the `sha256` digest GitHub's API reports, extracts `libmpv-2.dll` into the local (non-roaming) app data folder with `sevenz-rust2` (the archive uses a BCJ2 filter), and offers a restart. `mpv_sys` tries that path first.
  - shinchiro keeps only about 30 releases (about four months), so the version isn't pinned; the published digest is the integrity check.
  - `libmpv-2.dll` hard-imports `vulkan-1.dll` (the delay-import table is empty), which comes with GPU drivers. If it's missing from System32 the dialog says to update the graphics driver.
- Validation: on a Windows PC without mpv, the dialog appeared, downloaded and installed libmpv, restarted DVRDesk, and content played. That build was cross-compiled from Linux with cargo-zigbuild (MinGW), not the release's MSVC build.

### 2026-09-28 - Native: one-click Guide History install, auto-discovery

- Request: install the history service from the client without any user input. The client already knows the DVR address.
- Problems with the old deployer: it ran `cargo build` against a source path fixed at compile time (`CARGO_MANIFEST_DIR`), which for a release points at the CI runner, so deploys failed for everyone but a developer. It was also Linux-only.
- Solution:
  - Release packages bundle the service (`.deb`: `/usr/lib/dvrdesk-native/`, Windows zip: next to the exe). `bundled_service_binary` finds it there, or in the source tree's build output in debug builds.
  - The service accepts every setting as a `--flag` (flags win over env vars), because Task Scheduler can't set a task's environment. `GHS_CHANNELS_DVR_URL` replaces the ambiguous `GHS_SERVER_URL`, which still works.
  - Settings > Programming History > Install on This PC builds the target from the active server. Linux uses the existing systemd user unit and linger. Windows starts the service at boot (the user's choice), which means SYSTEM and one UAC prompt: an elevated PowerShell run, passed as `-EncodedCommand` so there's no quoting or execution-policy trouble and no temp file. It copies the exe under Program Files (admin-only, since SYSTEM runs it), registers the task (no time limit, restarts on failure), and adds an inbound firewall rule for private and domain networks, since SYSTEM processes never get the firewall prompt. Results come back through a token-tagged file in ProgramData, because output from a `-Verb RunAs` process can't be captured.
  - Auto-discovery: with Programming History blank, the client checks `http://<DVR host>:8790/health` once per server per session. It accepts only a reply that looks like the service (`programs_cached`), within 3 seconds, and saves it. This fits the recommended setup: install on the Channels DVR PC, and every client finds it.
- Validation: builds and tests pass on Linux. The app and service type-check for Windows (cross-check with zig cc). The generated install, uninstall and launcher scripts parse with no errors in PowerShell 7.6, the encoded payload round-trips, and the task arguments evaluate as expected. The service ran against a real DVR with flags. The `.deb` contains the service. The Windows install itself (UAC, the task, the firewall rule, starting at boot) and auto-discovery haven't been run on real machines yet.

## Native v2.1.1

### 2026-09-27 - Native: black blotches in live video that never cleared

- Symptom: on some HaleLeahi (HDHomeRun PRIME) channels, about 1 tune in 5 showed black, dash-shaped holes in part of the picture that stayed for the whole session. Reproduced on channel 5.
- Ruled out:
  - The stream. Captures of `stream.mpg` decode cleanly after the normal mid-stream-join errors, and channel 5 has an IDR every 120 frames, so decoder damage can't last more than 2s.
  - Hardware decoding. VAAPI and software decodes of eight captures matched frame for frame. NVDEC isn't installed (`libnvcuvid` missing).
  - Captions (`sid="no"` in the mpv log).
- Evidence: added diagnostics (below). At the moment of a glitch, mpv's own decoded-frame screenshot was clean while the screen had the holes, so the corruption was in rendering.
- Cause: egui_glow calls paint callbacks with its premultiplied-alpha blending and clip-rect scissor enabled. mpv only enables blending for passes that want it and disables it afterwards, so the first pass of each frame blended into mpv's intermediates, which are reallocated on every tune as `rgba16f`. Where that uninitialized memory held NaN, `src + dst*(1-a)` stayed NaN (`0*NaN`) on every frame and rendered black. That mpv doesn't reset blend before a pass comes from memory of its source, not a check of it.
- Solution: `render_into_current_fbo` disables `BLEND` and `SCISSOR_TEST` before calling mpv. `GlStateGuard` already restores them afterwards.
- Diagnostics added (only with diagnostics enabled): mpv's log to `{cache}/mpv.log`, active hwdec and decoder drops in Stats/Copy Report, and a Save Frame button that writes mpv's decoded frame to `{cache}/frames/`.
- Validation: the user replayed channel 5 repeatedly after the fix with no recurrence.

### 2026-09-27 - Native: forum feedback (captions, fullscreen, icons, console) and guide jump

- Caption styling: new Settings → Captions (size, text color, background box opacity). Checked by rendering real CEA-608 captions through libmpv's software renderer: captions converted by lavc are styled by `sub-font-size`/`sub-color`/`sub-back-color`, while `sub-scale` and `sub-ass-style-overrides` had no visible effect. The box needs `sub-border-size=0`. mpv 0.37 defaults are font 55, border 3, shadow 0.
- Fullscreen: the only toggle lives in the player overlay, so closing playback while fullscreen stranded the app. `stop_playback` now leaves fullscreen.
- Linux dock icon: Wayland ignores the window icon and finds it through the `.desktop` file matching the app id. Set `with_app_id("dvrdesk-native")` and added `StartupWMClass` to the desktop file.
- Windows: `build.rs` embeds `src-tauri/icons/icon.ico` via `winresource` (a Windows-only build dependency), and release builds use `windows_subsystem = "windows"` so no console window opens. Not yet built on Windows. The first `native-v2.1.1` tag run is its first test.
- Guide grid jump: the timeline is measured from `origin`, the earliest loaded program start, which moves earlier as the guide and then guide history finish loading. The first frame scrolled to "now", then the same pixel offset pointed at an earlier time. Now the offset is shifted by the origin change, and if the user hasn't scrolled, "Now" is re-applied instead.
- Validation: builds and tests pass on Linux. The caption settings were checked with libmpv renders. The other changes haven't been checked in the running app.

## Native v2.1.0

### 2026-09-24 - Native: Settings text fields clipped their contents

- Symptom: the server Name/URL/Tailscale URL fields and the keybinding fields in Settings were too narrow and cut off what was typed in them.
- Cause: in egui 0.29 a `TextEdit` inside a `Grid` is capped at the column's width from the previous frame. For a non-last column that starts as the header label's width ("URL", "Key(s)"), so the field never grows.
- Solution: a `text_field` helper in `native/src/ui/settings.rs` allocates each field at a fixed size with `add_sized`, which also widens the column. Servers use 160/240px and keybindings 240px. Storage paths are 400px because the 280px default is short for real paths.
- Validation: checked by eye in the running app on Linux.

### 2026-09-24 - Native: automatic 1.x settings import on Windows

- Request: let the native client pick up a 1.x (Tauri) install's settings on Windows without the manual "Copy Settings for Migration" / paste step. Until now the direct read in `native/src/migration.rs` was Linux-only, so on Windows the "Import Automatically" button never appeared.
- Where the old app's data is: WebView2 keeps localStorage in a Chromium LevelDB store at `%LOCALAPPDATA%\com.jay.winchannels\EBWebView\Default\Local Storage\leveldb`. The installed app's origin is `http://tauri.localhost`. Keys under `http://localhost:1420` come from the Vite dev server and are skipped on purpose, the same as the Linux path. A near-empty `%LOCALAPPDATA%\com.jay.dvrdesk` WebView2 dir also exists on the dev machine. It holds no settings and is ignored.
- Solution:
  - Windows reader uses `rusty-leveldb` (pure Rust, handles Snappy). It's a Windows-only dependency (`[target.'cfg(windows)'.dependencies]`), so Linux builds don't compile it.
  - The LevelDB dir is copied to a temp dir without `LOCK` before opening. Opening a LevelDB writes to it (log recovery, new manifest), and the copy also lets the import work while the old app is running.
  - Chromium's encoding is decoded by hand. Keys are `_<origin>\0<tag><key>` and values are `<tag><bytes>`, where tag `0` = UTF-16LE and `1` = Latin-1.
  - Both platforms now load the whole store into a key→value map (`read_legacy_store` dispatches to `read_leveldb_store` or `read_sqlite_store`). The parsing and `apply()` merge are unchanged.
- Symptom found during testing (not a bug): a server the user expected, halehollandct at 192.168.3.150, didn't come over. A separate throwaway LevelDB dumper that listed every stored version of each key showed there was never a separate halehollandct entry. It had always been the `default` server. In the installed app that entry's URL had been changed to `localhost:8089` (seq 1385, Jul 17), while `192.168.3.150` only ever existed under the dev-server origin. The importer faithfully copied what the installed app had saved. Fixed by correcting the URL in the installed 1.x app and re-importing.
- Validation:
  - On Windows against a real 1.x install: imported both servers with Tailscale URLs and the active server id. After fixing the URL in 1.x, cleared the native settings (`%APPDATA%\jay\dvrdesk-native\config\settings.json` moved aside) and re-imported successfully.
  - `sqlite_store_decodes_webkitgtk_layout` unit test builds a WebKitGTK-shaped SQLite file (TEXT keys, UTF-16LE BLOB values) and reads it back. The Linux reader now compiles on every platform, so this test runs on Windows too.
  - `legacy_store_reads_real_install` (`#[ignore]`) reads whatever real old-app store the machine has, on either platform: `cargo test legacy_store -- --ignored --nocapture`.
  - On Linux, `legacy_store_reads_real_install` against a real 1.x install (`tauri_localhost_0.localstorage`) imported both servers, the active server id and the theme, and ignored the `http_localhost_1420` dev-server file. That covers the refactored SQLite path. The full import button in the Linux app wasn't clicked through.
- macOS isn't a release target for either app, so there's no direct-read path for it.

## v1.15.0

### 2026-09-24 - 1.x update banner stopped working once native releases existed

- Symptom: installed 1.14.x clients stopped showing any update banner after `native-v2.0.1` was published.
- Cause: 1.14.x checks GitHub's repo-wide `/releases/latest`, which started returning `native-v2.0.1`. Its version parser reads that tag as `0.0.0.1`, which is never newer than the running version, so it failed silently.
- Solution:
  - 1.15.0's `src/lib/updateCheck.ts` reads the release list and keeps only plain `vX.Y.Z` tags. Native does the same for `native-v*` in `native/src/api/github.rs`.
  - Installed 1.14.x clients can't be changed, so a `v*` release has to stay marked Latest. `native-release.yml` now creates releases with `--latest=false`, and `release.yml` sets `make_latest: 'true'`. When publishing a native draft by hand, leave "Set as the latest release" unticked.
  - 1.x releases now use `.github/release-notes/v1.md`, which points 1.x users to DVRDesk Native and explains the settings import. 1.14.x clients see the v1.15.0 banner, and its link opens that page.
- 1.15.0 also ships the "Migrate to DVRDesk Native" copy button, a 10s timeout on subtitle reads from network shares, and HLS player hardening: a load timeout, real request aborts, and a cap on the `recoverMediaError()` loop that crashed WebKitGTK.

## v1.14.11

### 2026-07-21 - Fix infinite self-heal restart loop introduced in v1.14.10

- Bug: v1.14.10 fixed the *previous* problem (recovery not working) but introduced a worse one — reporter found the app now kills and restarts the live session every ~10 seconds indefinitely.
- Root cause: v1.14.10's recovery calls the store's `stopPlayback()` then `playItem()` to reopen the same channel, which is necessary for a real fix — but `playItem()` bumps `nowPlayingKey`, which is exactly what the effect resetting `hasAutoRecoveredRef.current = false` depends on (`VideoPlayer.tsx` ~line 253). So every time self-heal reopened the channel, it unconditionally re-armed itself. If the reopened channel's cold start takes the same few seconds (plausible — it's the same physical tuner/CC4C pipeline each time), the watchdog fires again, reopens again, forever.
- Fix: added `selfHealInProgressRef`, set right before the recovery's `stopPlayback()`/`playItem()` sequence. The reset effect checks this flag and skips resetting `hasAutoRecoveredRef` exactly once when the reset fires because of the recovery's own `playItem()` call, then clears the flag itself — restoring "one automatic recovery attempt per genuine channel tune" rather than "every tune, forever." Note the flag must be cleared inside the effect, not by the calling code right after `playItem()` — effects only run after the current synchronous callback finishes, so clearing it eagerly would race ahead of the effect actually observing it.
- Second bug, same report: recordings stopped playing entirely. Cause: the recovery's `setTimeout(() => { ...; playItem(...); }, 1500)` was never captured or cleared. If the effect tore down before it fired (e.g. the user navigated away to play a recording), the stale timeout would still fire later and call `playItem()` with the OLD live channel's captured params, hijacking whatever had since started playing. Fix: captured the timer as `liveRecoveryTimeoutId`, cleared it in the effect's cleanup (same as the existing interval cleanup), and added a `cancelled` check inside the callback as a second line of defense.
- Known residual limitation: if the user manually closes the live channel (not by opening something else) within the 1.5s recovery grace window, the pending timeout isn't cancelled (`stopPlayback()` alone doesn't change this effect's deps) and will reopen the channel once more. Narrow and low-impact enough not to block shipping this fix, but worth revisiting if reported.
- Validation: not reproducible in this environment (no access to a live Channels DVR tuner); relying on the reporter's real-world retest.

## v1.14.10

### 2026-07-21 - Self-heal now drives a real stop+reopen instead of an in-place HLS retry

- Bug: v1.14.9's session-teardown attempt still didn't fix it. Console log showed the watchdog fired correctly, `stopLiveDvrSession` 404'd (as expected — see prior entries), one `bufferStalledError`, then a fully clean second stretch. Reporter clarified the clean stretch was them **manually** restarting after the automated recovery attempt itself still failed — v1.14.9's fix had no real effect, the log just happened to look encouraging.
- Root cause: `liveRecoveryNonce`-based recovery only ever recreated the internal HLS.js instance while reusing the same `nowPlayingManifestUrl` already stored in the Zustand store — it never went through the app's actual stop/reopen state machine. A real manual close calls `stopPlayback()`, which clears `nowPlayingId` and triggers the *separate* effect that destroys HLS.js and calls `stopLiveDvrSession()` — reopening then calls `playItem()` again, which increments `nowPlayingKey` and fully re-triggers the main HLS setup effect from scratch. The internal-only retry was never equivalent to this, no matter how much extra teardown logic was bolted onto it.
- Fix (`VideoPlayer.tsx`): removed the `liveRecoveryNonce` mechanism entirely. Self-heal now captures the current playback params (`nowPlayingId`, title, file path, commercials, manifest URL, resume time, recording kind), calls the store's `stopPlayback()` directly, waits 1.5s, then calls `playItem()` again with the same params — i.e. it now presses the same two buttons a user would, programmatically, instead of trying to fake the effect from inside the HLS-only retry.
- Validation: not reproducible in this environment (no access to a live Channels DVR tuner); relying on the reporter's real-world retest. This is the first attempt that actually drives the same code path the manual workaround uses, rather than approximating it.

## v1.14.9

### 2026-07-21 - Self-heal reconnected to the same broken DVR session; now tears it down first

- Bug: v1.14.8's watchdog fix worked — console diagnostics confirmed it correctly detected the frozen pattern (`frozen=true` at t=4006ms) and triggered recovery. But the recreated HLS.js instance immediately got stuck in the same `bufferSeekOverHole`/`bufferStalledError`/`bufferNudgeOnStall` loop at `readyState=1`, never recovering on its own. Clean playback only started once the reporter manually closed and reopened the channel (visible in the log as `[Live] Could not stop Channels DVR session` firing — that call only happens on a real manual stop).
- Root cause: recreating the HLS.js instance against the *same* manifest URL doesn't help, because the actual problem lives server-side — the DVR's CC4C encoder session itself is stuck. Reconnecting to the same URL just reattaches to the same broken pipeline. The manual workaround only ever worked because closing the channel calls `stopLiveDvrSession()` (`DELETE /api/v1/sessions/{id}`) before re-tuning, forcing Channels DVR to spin up a fresh CC4C process on the next request.
- Fix (`VideoPlayer.tsx`): the self-heal path now calls `stopLiveDvrSession(activeManifestUrlRef.current)` before reconnecting, then waits 1.5s (mirroring the natural gap a manual stop/reopen has) before bumping `liveRecoveryNonce`. Note `/api/v1/sessions` is known to be flaky (frequently 404s even with an active session — see the v1.14.4 entry), so this is best-effort like the existing manual-stop call, not guaranteed to always find and kill the session.
- Validation: not reproducible in this environment (no access to a live Channels DVR tuner); relying on the reporter's real-world retest with console diagnostics.

## v1.14.8

### 2026-07-21 - Fix self-heal watchdog's incorrect paused guard; add diagnostics

- Bug: the v1.14.7 self-heal watchdog (`VideoPlayer.tsx`) did not trigger at all on the frozen-frame failure mode.
- Root cause: the `frozen` condition required `!vid.paused`, on the assumption the element would be "playing but stuck." In practice the actual failure is the element sitting genuinely **paused** (the v1.14.6 muted-autoplay fix apparently still isn't reliably unblocking `play()` in this case) — so `!vid.paused` was false the whole time, `frozen` never evaluated true, and since nothing was decoding, the dropped-frame count never climbed either, so `choppy` never triggered. The watchdog was structurally incapable of catching this specific case.
- Fix: removed the `!vid.paused` requirement — `frozen` now triggers on `currentTime < 0.5` after 4s regardless of paused state, since the same recovery action (tear down and recreate the HLS.js instance) is appropriate either way.
- Also added `console.debug('[Live self-heal] ...')` logging on every watchdog tick (currentTime, paused, dropped/decoded counts, which condition fired) so if this still doesn't fully resolve it, the next report gives concrete evidence instead of requiring another guess-and-release cycle. Session investigation directly against the DVR's HLS output (raw manifest/segment inspection) found no obvious server-side corruption (valid MPEG-TS sync bytes, no `EXT-X-DISCONTINUITY`, sane segment durations) — the cause still looks client-side.
- Validation: not reproducible in this environment (no access to a live Channels DVR tuner); relying on the reporter's real-world retest, this time with console diagnostics attached.

## v1.14.7

### 2026-07-21 - Auto-recover from live channel cold-start artifacts

- Bug: v1.14.6's mute/repaint fix did not fully resolve live playback. Reporter found two distinct cold-start failure modes on a fresh channel tune: (a) video frozen on one frame until the screen is clicked, or (b) plays with a heavy dropped-frame rate that visibly looks like motion jumping backward then forward. Diagnostics (built-in Playback Report) confirmed this is front-loaded: one channel showed 140 dropped / 557 decoded frames (25%) in the first few seconds, then **zero** additional drops over the next 23 seconds of the same session (dropped % only diluted as decoded count grew) — i.e. not a sustained decode-capacity problem, just a rough start. In every case, manually stopping and restarting the same channel produced perfect playback.
- Root cause: believed to be on the Channels DVR side — the live encoder/remux (CC4C) pipeline produces rough segments for the first several seconds after a fresh tune (irregular timestamps/GOP structure while it ramps up), which a from-scratch client can't correct by itself. This is a hypothesis, not confirmed against DVR-side logs.
- Fix (`VideoPlayer.tsx`, live-only, `isLive` gated): rather than requiring the user to manually stop/restart, added a watchdog that samples `video.getVideoPlaybackQuality()` and `currentTime` every 500ms for up to 8 seconds after a live tune. If playback is frozen (`currentTime < 0.5s` after 4s while not paused) or choppy (>15% dropped frames with a meaningful sample size), it self-heals once per tune: tears down and recreates the HLS.js instance against the same manifest URL (via a new `liveRecoveryNonce` dependency on the HLS setup effect), mirroring the manual close/reopen workaround without a full DVR session teardown. Guarded by `hasAutoRecoveredRef` to only attempt this once per tune, avoiding retry loops if a channel is broken for unrelated reasons (e.g. tuner failure).
- Next step (not yet done): investigate whether Channels DVR exposes any setting/API behavior that avoids the cold-start roughness in the first place, rather than papering over it client-side.
- Validation: not reproducible in this environment (no access to a live Channels DVR tuner); relying on the reporter's real-world retest. `tsc` was not run locally (no Node toolchain here) — CI's `npm run build` step will catch any type errors.

## v1.14.6

### 2026-07-21 - Live channel autoplay blocked by gesture-timing race; frozen frame after resume

- Bug: v1.14.5's `bufferSeekOverHole`/`bufferStalledError` recovery did not fix live channel playback. Reporter confirmed the pattern more precisely: selecting a channel shows a black screen with the native paused-state play icon; waiting shows one static frame with no audio; clicking the play icon starts audio but the video stays frozen on a single image (clicking again reveals a new frame); closing and reopening the same channel plays instantly and correctly, after which other channels also start immediately.
- Root cause #1 (needs manual click): `video.play()` is called from the `Hls.Events.MANIFEST_PARSED` handler (`VideoPlayer.tsx`), an async hls.js callback carrying no user-gesture token. Live channels resolve their manifest URL through several sequential HEAD probes (`Live.tsx`'s `candidateLiveManifestUrls`/`resolveLiveManifestUrl`), which takes long enough that the gesture which opened the channel has expired by the time `play()` fires. Recordings resolve to one fixed, already-known URL near-instantly and stay inside the gesture window, so they never hit this. WebKitGTK doesn't cleanly reject the blocked `play()` with `NotAllowedError` here — it silently leaves the element paused with a full buffer, which matches the console log showing `currentTime` frozen at `t=0.98s` while `bufferAhead` climbed to ~30s and `readyState` rose from 1 to 4 across repeated (spurious) `bufferStalledError`/`bufferSeekOverHole` events. The v1.14.5 recovery fix was treating a symptom of this, not the cause.
- Root cause #2 (frozen frame after the manual click succeeds): once genuinely resumed from an extended paused/buffered state, the video layer doesn't repaint on its own — a likely WebKitGTK/GStreamer video-sink quirk. Recordings incidentally avoid this because the existing resume-position seek (`video.currentTime = nowPlayingResumeTime`, gated on `Number.isFinite(video.duration)`) forces a repaint; live channels have `Infinity`/`NaN` duration and never take that branch.
- Fix (`VideoPlayer.tsx` ~line 642): before calling `play()`, force `video.muted = true` (muted autoplay is unconditionally allowed regardless of gesture timing) and restore the prior mute state once the play promise resolves, making the first `play()` reliable independent of the HEAD-probe race. On success, for live streams specifically, nudge `video.currentTime` by 0.01s to force a repaint, mirroring the effect recordings already get from their resume-seek.
- Validation: not reproducible in this environment (no access to a live Channels DVR tuner). Reporter confirmed on v1.14.6 that live channels now play immediately with no manual play-button click and no frozen frame.

## v1.14.5

### 2026-07-21 - Live channel freezes on one frame (audio keeps playing) during cold start

- Bug: selecting a live channel required a manual click on the play button (no autoplay), then after a few seconds audio started but video stayed frozen on a single frame; clicking the video refreshed the frame once but it stayed frozen. Closing and reopening the same channel played normally.
- Console showed `HLS error: mediaError bufferSeekOverHole` — note "error", not "FATAL". `VideoPlayer.tsx`'s error handler only calls `hls.recoverMediaError()` for non-fatal `fragParsingError`; every other non-fatal error (including `bufferSeekOverHole`) fell through with no handling, relying entirely on hls.js's own internal gap-nudge (`_trySkipBufferHole`), which was visibly not resolving the stall on cold-started live channels (the DVR's remux pipeline ramping up produces early buffer gaps that recordings, already fully indexed on disk, don't hit).
- Also observed: `[Live] Could not stop Channels DVR session: Error: API error 404: GET /api/v1/sessions` on close. Investigated and ruled out as the cause — `tests/api-compatibility.test.ts` already documents a 404 from `/api/v1/sessions` as expected/normal when no session is active; this is fire-and-forget best-effort teardown, not a broken endpoint.
- Fix: extended the existing non-fatal recovery branch in `VideoPlayer.tsx` to also call `hls.recoverMediaError()` for `bufferSeekOverHole` and `bufferStalledError`, so a stuck decoder actively recovers instead of waiting on hls.js's default nudge behavior.
- Validation: `tsc` was not run locally (no Node/cargo toolchain available in this environment) — relying on CI's `npm run build` (which runs `tsc` before `vite build`) to catch any type errors before this ships.

## v1.14.4

### 2026-07-20 - Wrong webkit2gtk package name; CI never installed GStreamer for AppImage bundling

- Reported: user on Ubuntu 24.04 (amd64) hit `HLS playback is not supported in this environment.` on the v1.14.3 AppImage, and then couldn't install the v1.14.3 `.deb` at all.
- Root cause #1 (`.deb` uninstallable): `bundle.linux.deb.depends` in `src-tauri/tauri.conf.json` listed `libwebkit2gtk-4.1-37`, a package name that has never existed in any Ubuntu repo — leftover from the old `libwebkit2gtk-4.0-37` soname when the config was bumped from the 4.0 to the 4.1 API without updating the soname suffix. The real Ubuntu 24.04 package is `libwebkit2gtk-4.1-0`. `apt`/`dpkg` refused to install the package with an unmet-dependency error even though the correct library was already present on the system.
- Root cause #2 (AppImage still fails despite v1.14.2's fix): `bundle.linux.appimage.bundleMediaFramework: true` (added in v1.14.2) only bundles whatever GStreamer plugins are present on the *build machine*. `.github/workflows/release.yml`'s "Install Linux dependencies" step never installed any GStreamer packages, so the CI runner had none to bundle — the AppImage silently shipped without `hlsdemux` (in `gstreamer1.0-plugins-bad`) or codec support (`gstreamer1.0-libav`), falling back to whatever GStreamer plugins happen to be on the host, which is the same failure v1.14.2 was meant to fix.
- Fix:
  - `src-tauri/tauri.conf.json`: corrected `libwebkit2gtk-4.1-37` → `libwebkit2gtk-4.1-0`, and added `gstreamer1.0-plugins-good`/`gstreamer1.0-plugins-bad` to the `.deb` depends list (previously only `gstreamer1.0-libav` was declared; `hlsdemux` lives in `plugins-bad`, not `libav`).
  - `.github/workflows/release.yml`: added `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, `gstreamer1.0-libav`, `gstreamer1.0-tools` to the Linux dependency install step so `bundleMediaFramework` actually has plugins to copy into the AppImage.
  - `README.md`: corrected the documented `.deb` dependency list to match.
- Validation: confirmed via `apt-cache policy` that `libwebkit2gtk-4.1-37` resolves to nothing on Ubuntu 24.04 while `libwebkit2gtk-4.1-0` is installable; confirmed the reporter's system was missing exactly `gstreamer1.0-libav` and `gstreamer1.0-plugins-bad`, matching root cause #2. `cargo` is not available in this environment, so `Cargo.lock`'s `dvrdesk` package version was updated by hand to match (no dependency changes, so no other resolution needed); a real `cargo check`/`cargo build` should still be run before tagging the release.

## v1.14.3

### 2026-07-21 - Suppress spurious error from remux-fallback play() race

- Bug: the v1.14.0 auto-fallback from remux to transcoded stream (on buffer stall) could surface a visible player error even when the fallback itself succeeded.
- Cause: the fallback calls `hls.loadSource()` for the transcoded stream while an earlier `video.play()` from the remux source is still pending. The browser aborts that pending `play()` with an `AbortError` ("interrupted by a new load request"), which the `.catch()` handler treated as a real playback error.
- Fix: `VideoPlayer.tsx` now ignores `AbortError` in that `.catch()` — the new source's `MANIFEST_PARSED` handler calls `play()` again once it's ready, so no playback is lost.

## v1.14.2

### 2026-07-21 - AppImage bundles GStreamer; v1.14.1 release never shipped

- Reported: [GitHub issue #3](https://github.com/jay3702/DVRDesk/issues/3) — AppImage user hits `HLS playback is not supported in this environment.` on the v1.14.0 release, the same bug the 2026-07-16 entry below claimed to fix.
- Root cause #1: the v1.14.1 tag/release never actually built. `9a165af` placed `deb` directly under `bundle` instead of `bundle.linux.deb`; every target in the v1.14.1 release workflow failed with `Additional properties are not allowed ('deb' was unexpected)`, so v1.14.0 remained the latest published release with none of the Linux fixes.
- Root cause #2: even a working `.deb` fix would not have helped this reporter — they installed the AppImage, and `.deb`-only `depends` declarations are enforced by `apt`/`dpkg` and have no effect on AppImage, which has no dependency-resolution mechanism of its own.
- Fix: corrected the `bundle.linux.deb` nesting, and set `bundle.linux.appimage.bundleMediaFramework: true` in `src-tauri/tauri.conf.json` so the AppImage bundles its own GStreamer plugins instead of relying on the host system having them installed. Updated `README.md` to describe the AppImage/`.deb` distinction instead of a single generic Linux bullet.
- Validation: `cargo check` regenerated `Cargo.lock` against the corrected config; version bumped to 1.14.2 (1.14.1 tag is considered burned since its release build never succeeded).

### 2026-07-16 - Linux HLS runtime dependency support

- Bug: Ubuntu `.deb` installs and launches, but video playback fails with `HLS playback is not supported in this environment.`
- Cause: the Linux WebKit runtime can lack MediaSource and codec support for HLS unless WebKit2GTK/GStreamer runtime packages are installed.
- Fix: declared Linux `.deb` runtime dependencies in `src-tauri/tauri.conf.json` and documented the required Ubuntu packages in `README.md`.
- Validation: bundle dependency declarations added and Linux install instructions updated. **Correction (2026-07-21): this release build itself failed — see the entry above.**

## v1.12.0

### 2026-05-24 - Watched status progress bar shown for fully-watched items

- Bug: episodes and movies showed a progress bar when partially watched but not when 100% watched. The condition `progress > 0 && !watched` explicitly excluded fully-watched items.
- Affected locations: `MediaCard.tsx` (card grid), `RecordingDetail.tsx` (detail pane), and `RecentRecordings.tsx` (list sidebar) — each had its own copy of the condition.
- Fix: changed to `watched || progress > 0` in all three locations. When `watched` is true the bar renders at 100% width using a green (`#2d9144`) `--watched` CSS variant rather than the in-progress blue/accent, making the two states visually distinct.
- New CSS classes: `media-card__progress-fill--watched`, `rec-detail__progress-fill--watched`, `rec-item__progress-fill--watched`.

### 2026-05-24 - Search page: watched status filter and progress bar in results

- Added a "Watched Status" filter fieldset to the Search page with four checkboxes: Not watched, Partially watched, Watched, Include Series — all checked by default, persisted to localStorage.
- Filtering logic: episodes, movies, and videos are classified as `not-watched`, `partial`, or `watched` based on `watched` flag and `playback_time`. TV Series have no per-series watched state so they are controlled independently by the Include Series checkbox; toggling Include Series is orthogonal to the three watched checkboxes.
- Bug found during implementation: the shows loop was missing the `watchedStatusMatches` call entirely, so TV Series always passed the filter regardless of checkbox state.
- Added `progressPct` field to `SearchResultRow` and rendered a progress bar in the Type column beneath the type label ("TV Episode", "Movie", etc.). Bar uses the same color scheme as other progress bars: accent gradient for partial, green for watched. Type column is pinned to 90 px so "TV Episode" never wraps.

## v1.10.0

### 2026-05-20 - Rebrand to DVRDesk

- Request: rename app from WinChannels to DVRDesk per request from Fancy Bits.
- Changes: productName, window title, bundle identifier display name, Cargo package/lib names, GitHub repo URLs, bug/playback report titles, sidebar brand label, Settings About section, README, copilot instructions.
- Identifier kept as `com.jay.winchannels` so existing installs retain their WebView localStorage (server URL, settings). Changing the identifier would reset all user configuration on upgrade.
- localStorage sort-state keys left unchanged for the same reason.

### 2026-05-20 - API compatibility test suite

- Request: need a repeatable way to validate all Channels DVR API endpoints after server version upgrades before approving the new version in the compatibility matrix.
- Solution: `tests/api-compatibility.test.ts` (Vitest, node environment). Covers all 28 endpoints the app uses: shape validation for all reads, watch/unwatch roundtrip mutation (fully restoring original state), playback_time no-op, destructive endpoint presence checks via fake IDs (no real data deleted), and live HLS probe.
- Run with: `$env:CHANNELS_DVR_URL = "http://<server>:8089"; npm run test:api`
- Server version `2026.05.18.1824` approved after all 28 tests passed.

### 2026-05-18 - Rebuild Index action — deferred (no confirmed API endpoint)

- Attempted to add a "Rebuild Index" button to recording/movie detail panes to trigger HLS streaming index regeneration via the Channels DVR API.
- Tried `DELETE /dvr/files/{id}/index` (404) and `PUT /dvr/files/{id}/m3u8` (404, sourced from a 2019 developer forum post — endpoint has since been removed or relocated to the proprietary API).
- Feature reverted; no code remains. Can be re-added once the correct API endpoint is confirmed via HAR capture from the Channels DVR web UI.
- Workaround: delete the `Metadata/{FILE_ID}/` folder from the Channels DVR admin interface.

### 2026-05-18 - Improve HLS buffer-gap resilience for recordings with fragmented indexes

- Request: community user reported repeated buffering circles during recording playback; WinChannels log showed non-fatal `bufferStalledError`, `bufferSeekOverHole`, and `fragParsingError` events. Deleting the recording's video index (Channels DVR feature) resolved the issue, confirming a corrupted/stale index caused buffer holes.
- Root cause: HLS.js auto-nudges the playhead past buffer holes, but the default `maxBufferHole` threshold (0.1s) and `nudgeMaxRetry` (3) were too conservative for larger gaps produced by fragmented recording indexes, causing a visible buffering spinner on each recovery cycle. Non-fatal `fragParsingError` events also left decoder state confused without explicit recovery.
- Solution:
  - Raised `maxBufferHole` from 0.1s to 0.5s in `hlsConfig` so HLS.js auto-skips gaps up to 0.5s without stalling.
  - Raised `nudgeMaxRetry` from 3 to 5 so HLS.js makes more attempts before escalating.
  - Added non-fatal `fragParsingError` handler that calls `hls.recoverMediaError()` immediately to clear confused decoder state rather than waiting for a downstream stall cycle.
- Validation: TypeScript diagnostics clean.

## v1.9.1

### 2026-05-16 - WinChannels: stop live stream immediately when player is closed

- Request: CC4C stream stays alive after pressing X (closing the player) unless the user changes channels or closes the Tauri app.
- Root cause: `VideoPlayer` is a persistent overlay (rendered outside `<Routes>` in `App.tsx`); it never unmounts on navigation. The HLS setup `useEffect` has deps `[nowPlayingKey, preferRemux]`. `stopPlayback()` clears `nowPlayingId` but does not change `nowPlayingKey`, so the effect cleanup never ran. HLS.js kept fetching segments from Channels DVR, which held the Channels DVR session (and thus the CC4C ffmpeg pipeline) open until Channels DVR's session inactivity timeout.
- Solution: added a `useEffect([nowPlayingId])` in `VideoPlayer.tsx` that fires when `nowPlayingId` becomes null (stopPlayback called). It destroys the HLS.js instance and calls `stopLiveDvrSession()`, which fetches `GET /api/v1/sessions`, finds the session matching the channel in the manifest URL, and sends `DELETE /api/v1/sessions/{ID}`. Session termination is best-effort (errors are caught and logged).
- Validation: TypeScript diagnostics clean.

## v1.9.0

### 2026-05-13 - Live TV HLS URL and remux improvements

- WinChannels code improvements:
  - `encoder=remux` query parameter is no longer appended to live channel URLs (`nowPlayingRecordingKind === null`); remux is only meaningful for DVR file playback, not live HLS streams.
  - Live manifest URL candidate order changed to prefer `/hls/master.m3u8` over bare `/hls`, ensuring a full multi-variant master playlist is requested.
  - URL probe in `resolveLiveManifestUrl` switched from browser `fetch` (GET) to Tauri HTTP `HEAD` to avoid initiating a transcoding session on Channels DVR before HLS.js connects.

## v1.8.0

### 2026-05-09 - Fix SRT path construction on Linux/POSIX share paths

- Request: SRT sidecar captions failed on Ubuntu with "Invalid argument (os error 22)".
- Symptoms: console showed path like `/mnt/channels/Channels\\TV\\Show\\ep.srt` — POSIX base path joined with Windows backslash separators.
- Root cause: `VideoPlayer.tsx` always used `\\` as the path separator and called `.replace(/\//g, '\\')` on the relative portion, regardless of OS.
- Solution: detect path style from `storageSharePath` (POSIX if it starts with `/`, Windows UNC/drive-letter otherwise); use the appropriate separator and normalization throughout.
- Validation: TypeScript diagnostics clean.

## v1.7.0

### 2026-05-08 - Episode sort by Season/Episode and First Aired; Movie sort by Release Date

- Request: add Season/Episode and First Aired sort options for TV show episodes; add Release Date sort for movies.
- Solution:
  - `TVShows.tsx`: added `'season-episode'` and `'air-date'` to `EpisodeSortField`; `season-episode` sorts by `season_number` then `episode_number`; `air-date` sorts by `original_air_date` (ISO string, lexicographic); episodes with no air date sort last; both default to ascending. Updated localStorage validator and `defaultOrderFor`.
  - `Movies.tsx`: added `'release-date'` to `SortField`; sorts by `release_date` (ISO string) falling back to `release_year` as a string; movies with neither field sort last; defaults to ascending. Updated localStorage validator and `defaultOrderFor`.
- Validation: TypeScript diagnostics clean.

## v1.6.0

### 2026-05-08 - Double-click to play, auto-hide controls, fullscreen aspect ratio fix

- Request: double-click a recording in Recent Recordings to play directly; auto-hide player controls after a few seconds of inactivity; fix fullscreen video clipping on ultrawide monitors.
- Rationale: two-click-to-play was friction for mouse users; persistent controls obstruct the video; custom fullscreen on 32:9 screens clipped the bottom of 16:9 content.
- Solution:
  - `RecentRecordings.tsx`: added `onDoubleClick` to each list item button that calls `playItem()` directly, bypassing the detail pane.
  - `VideoPlayer.tsx`: added `controlsVisible` state and `resetHideTimer` callback; mouse movement on the overlay resets a 3-second inactivity timer; `video-overlay--controls-hidden` class applied when timer fires.
  - `VideoPlayer.css`: added `transition: opacity 0.3s ease` to `.video-header` and `.video-ad-bar`; `.video-overlay--controls-hidden` fades them out (`opacity: 0; pointer-events: none`) and sets `cursor: none`.
  - `VideoPlayer.css`: added `min-height: 0` and `object-fit: contain` to `.video-element` so the video is letterboxed within its flex container instead of overflowing on non-16:9 displays.
- Validation: TypeScript diagnostics clean; dev build running.

## v1.5.0

### 2026-05-07 - Theme support: System, Dark, Light

- Request: add theme selection to Settings, including a system default option that follows OS preference.
- Rationale: dark-only UI excluded users who prefer light mode or rely on OS-level accessibility settings.
- Solution:
  - Created `src/themes.css` defining ~40 `--wc-*` CSS custom properties for dark (default) and light variants, plus a `@media (prefers-color-scheme: light)` block for the system auto case.
  - Converted all six CSS files (`reset.css`, `App.css`, `Sidebar.css`, `MediaCard.css`, `Page.css`, `VideoPlayer.css`) from hardcoded hex values to `var(--wc-*)` references.
  - Added `AppTheme = 'system' | 'dark' | 'light'` type, `theme` state, and `setTheme` action to `useStore.ts` with localStorage persistence under key `app_theme`.
  - `App.tsx` applies `data-theme="dark"` or `data-theme="light"` to `<html>` when an explicit theme is chosen; removes the attribute for system auto so the CSS media query resolves it.
  - Added an Appearance section at the top of Settings with three styled radio buttons (System default / Dark / Light).
- Validation: TypeScript diagnostics clean; production build succeeded.

## v1.4.1

### 2026-05-03 - Auto-focus first episode card when TV show is selected

- Request: when a TV show is selected for the first time (or switched), automatically focus the first episode card in the grid so keyboard navigation can begin without a manual click.
- Rationale: episodes load asynchronously after show selection; focus cannot be set until the episode list has rendered.
- Solution:
  - `TVShows.tsx`: added a `useEffect` on `[loadingEps, selectedShow?.id]` that fires when `loadingEps` transitions to `false` with a show selected and no episode detail open; uses `requestAnimationFrame` to focus `.media-grid .media-card[tabindex="0"]` after the grid has painted.
  - Naturally re-fires when the user switches shows, giving each new show grid its own auto-focus.
- Validation: TypeScript diagnostics clean.

### 2026-05-05 - Keyboard D-pad navigation across sidebar / list / grid zones

- Request: add arrow-key navigation so the app can be operated without a mouse — left/right arrows move between sidebar, list, and grid zones; up/down navigate within a zone; Enter selection uses native element behavior.
- Rationale: TV-style apps should be fully keyboard-navigable; existing elements (`a.sidebar__link`, `button.show-item`, `button.rec-item`, `.media-card[tabindex="0"]`) are already focusable.
- Solution:
  - `src/lib/useKeyboardNav.ts` (new): global `keydown` capture listener on `window`; detects active zone from `document.activeElement` using `matches()`; implements per-zone directional logic:
    - Sidebar: Up/Down within `a.sidebar__link` items; Right → list zone (or grid if no list), remembers last list focus.
    - List zone: Up/Down within `button.show-item, button.rec-item`; Left → active sidebar link; Right → first grid item; remembers last position.
    - Grid zone: Left/Right within a row; Up/Down to closest-horizontal item in adjacent row via `getBoundingClientRect` row-grouping; Up from top row / Left from leftmost item → list or sidebar.
    - No-op when `nowPlayingId` is set (player owns keyboard), when focus is inside `input`/`textarea`/`select`, or inside `.media-modal`.
    - Any arrow when nothing nav-relevant is focused → focuses first sidebar link.
  - `src/App.tsx`: added `useKeyboardNav()` call inside `App()`.
  - `src/pages/Page.css`: added `:focus-visible` outline (2px solid #0078d4) for `.show-item` and `.rec-item`.
  - `src/components/Sidebar.css`: added `:focus-visible` outline for `.sidebar__link`.
  - `src/components/MediaCard.css`: already had `:focus-visible` outline — no change needed.
- Validation: TypeScript diagnostics clean; no errors in `useKeyboardNav.ts` or `App.tsx`.

### 2026-05-05 - Configurable keybindings and skip intervals for the video player

- Request: add configurable keyboard shortcuts for all player commands (skip forward/back, fast forward/reverse, play/pause, close), with configurable skip interval durations, and reasonable defaults.
- Solution:
  - `useStore.ts`: added `KeybindingsConfig` and `SkipIntervalsConfig` interfaces, `DEFAULT_KEYBINDINGS` and `DEFAULT_SKIP_INTERVALS` constants, and corresponding `keybindings`/`setKeybindings`/`skipIntervals`/`setSkipIntervals` store state persisted via `localStorage`.
  - `VideoPlayer.tsx`: replaced hardcoded `SKIP_FWD`/`SKIP_BACK` constants with store-driven `skipIntervals`; skip buttons display live interval values; unified `onPlayerKeyDown` handler uses `keybindings` from store to match keys for all commands; imports updated for `useCallback`.
  - `Settings.tsx`: added "Player Keybindings & Skip Intervals" section with a table allowing per-action key (comma-separated) and skip duration (seconds) configuration; saved to store on button press with a `✓ Saved` confirmation.
- Recovery: Settings.tsx was completely mangled by earlier failed patch attempts (duplicate `export default`, import statements inside function bodies, floating JSX outside return). The file was reconstructed in full via `replace_string_in_file` after trimming it to a clean 13-line header with `Set-Content`.
- Validation: TypeScript diagnostics clean for all three modified files.

### 2026-04-26 - Local bug report composer with persistent 48-hour client error log

- Request: replace the GitHub-dependent report flow with a local bug report composer suitable for Channels Community posts, and include a persistent client-side error log that retains the last 48 hours.
- Symptoms discovered:
  - the prior `Open Bug Report` and `Open Feature Request` actions assumed GitHub authentication.
  - users had no persistent client log to include alongside server diagnostics when posting to the forum.
- Solution:
  - added `src/lib/clientErrorLog.ts` to persist client-side error entries in localStorage, prune entries older than 48 hours, and capture `console.error`, `window.error`, and `unhandledrejection` events.
  - `main.tsx`: installs client error logging at startup so errors persist across app restarts.
  - `Settings.tsx`: replaced GitHub issue links with a single `Open Bug Report` action that opens a local editor prefilled with environment details, latest Test Connection output, and the fenced client error log ready for Channels Community.
  - `Page.css`: added bug-report composer modal and textarea styling consistent with the existing app modal pattern.
- Validation:
  - Production build completed successfully.

### 2026-04-25 - Reusable report template workflow for bug/feature requests

- Request: add a report template that can be used for any bug or feature request and direct users to use it when API compatibility shows unapproved versions.
- Symptoms discovered:
  - users had no guided way to package diagnostics for compatibility mismatches.
  - incompatibility warnings lacked a direct action path for reporting findings.
- Solution:
  - `Settings.tsx`: added a `Report Template` section with:
    - `Copy Report Template` (clipboard)
    - `Open Bug Report` (prefilled GitHub issue)
    - `Open Feature Request` (prefilled GitHub issue)
  - Template now includes app version, active server info, detected internal/public API versions, compatibility state, and latest Test Connection output.
  - API Compatibility warning now explicitly directs users to use the report template when the detected version is not approved.
- Validation:
  - TypeScript diagnostics clean for modified file.
  - Production build completed successfully.

### 2026-04-25 - Repository-hosted API compatibility approvals (server + public API versions)

- Request: move compatibility approvals from client-local state to the repository, track both server and public API version numbers, keep warnings non-blocking, and improve confusing compatibility messaging.
- Symptoms discovered:
  - local per-server approval wording (`not yet approved for this server`) was confusing.
  - API Compatibility section could still show `Connect to a server first` even after Test Connection checks.
  - write actions were blocked on version mismatch, conflicting with desired warn-only policy.
- Solution:
  - Added `.github/api-version-compatibility.json` as a repository-managed approval matrix with entries for `serverVersion`, optional `publicApiVersion`, and `approved`.
  - `client.ts`: added status parsing for both internal server version and public API version; added repository matrix fetch and version-pair approval matcher.
  - `useStore.ts`: replaced localStorage approval logic with repository matrix checks; now stores detected `apiVersion` + `apiPublicVersion` and a compatibility note.
  - `Settings.tsx`: Test Connection now evaluates versions against repository approvals and reports clearer per-server results (`approved in repository`, `not approved in repository yet`, or approvals unavailable).
  - `Settings.tsx`: API Compatibility messaging updated to clarify active-server detection and repository approval status; About section now also shows newer client version notice with releases link.
  - `Movies.tsx`, `RecentRecordings.tsx`, `TVShows.tsx`: removed hard mutation blocks on unapproved version; behavior is warning-only.
  - `App.tsx`: updated top warning banner copy to reflect non-blocking caution.
- Validation:
  - TypeScript diagnostics clean for modified files.
  - Production build completed successfully after removing an unused selector.

### 2026-04-25 - Test Connection now reports per-server API compatibility

- Request: make the Settings `Test Connection` button check API version on each configured server and report compatibility problems individually.
- Symptoms discovered:
  - Connection test only reported endpoint reachability/counts and did not evaluate API version compatibility per server.
  - Users with multiple servers needed server-by-server confirmation of version approval mismatches.
- Solution:
  - `Settings.tsx`: added per-server `/api/v1/status` checks during Test Connection.
  - Extracted reported API version (`version`/`Version`/`build`) and compared it to the stored approved version for each server id.
  - Output now shows one of: approved version, not-yet-approved version, version mismatch, or missing version field for each server.
  - Test summary now includes total compatibility issue count in addition to reachability.
- Validation:
  - TypeScript diagnostics clean for modified file.

### 2026-04-25 - Status endpoint fallback for API version detection

- Request: user reported Test Connection showing `0/N reachable` due to `404 GET /api/v1/status` on otherwise reachable servers.
- Symptoms discovered:
  - Test Connection grouped `/api/v1/status` into the same `Promise.all` as episodes/movies/shows, so a status 404 failed the entire server connectivity check.
  - Version detection and probe logic assumed `/api/v1/status` existed on all server variants.
- Solution:
  - `Settings.tsx`: decoupled connectivity checks from version checks; reachability now comes from content endpoints, while version uses `fetchServerVersion` separately.
  - `client.ts`: added status endpoint fallback candidates (`/api/v1/status`, `/api/status`, `/status`) for both probe and version detection.
  - Compatibility output now flags undetected version as a per-server compatibility warning rather than reporting the server as unreachable.
- Validation:
  - TypeScript diagnostics clean for modified files.
  - Production build completed successfully.

### 2026-04-25 - API compatibility probe reliability across multi-port servers

- Request: investigate odd API compatibility behavior reported on a setup with multiple DVR servers sharing one IP but using different ports.
- Symptoms discovered:
  - API compatibility probe in `App.tsx` only reran when `activeServerId` changed.
  - Editing active server URL/port could leave compatibility state stale (`Version not yet detected` or prior value) until a full server switch/restart.
  - Async probe completion could apply version results to the wrong active server if selection changed during the request.
- Solution:
  - `App.tsx`: made startup/server probe effect depend on both `activeServerId` and `serverChangeVersion` so URL/port edits trigger a fresh version probe.
  - `useStore.ts`: captured probe target server id, ignored stale async results when active server changed mid-probe, and reset compatibility state when detection fails or server context changes.
  - `useStore.ts`: reset `apiVersion`/`apiVersionApproved` on active server change and server URL updates to avoid stale display.
- Validation:
  - TypeScript diagnostics clean for modified files (`App.tsx`, `useStore.ts`).

### 2026-04-24 - Startup check for newer WinChannels release

- Request: check on startup whether a newer app version exists.
- Rationale: users should see available updates proactively instead of manually checking GitHub releases.
- Solution:
  - `App.tsx`: added a one-time startup check against GitHub Releases (`/repos/jay3702/winchannels/releases/latest`).
  - Added semantic version comparison logic so only newer versions trigger a notice.
  - Added a top-of-app update banner with latest version and a direct release link.
  - Guarded the check with a ref so React StrictMode does not duplicate requests in development.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - TV Shows default sort set to Last Recorded

- Request: make Last Recorded the default sort in the TV show list.
- Rationale: users expect the most recently recorded shows to surface first without changing sort controls.
- Solution:
  - `TVShows.tsx`: changed initial and fallback show sort defaults from `title` to `last-recorded`.
  - Sort direction default remains field-based, so `last-recorded` defaults to descending.
  - Existing persisted sort selections remain intact; the new default applies when no saved TV show sort state exists.
- Validation:
  - TypeScript diagnostics clean for modified file.

### 2026-04-23 - TV Shows list sort by last_recorded_at

- Request: add a TV show list sort option for `last_recorded_at`.
- Rationale: users want to prioritize shows by most recently recorded activity rather than created/updated metadata.
- Solution:
  - `TVShows.tsx`: added a show-list sort field `last-recorded`, wired to `Show.last_recorded_at`, and exposed it in the TV show sort dropdown as `Last Recorded`.
  - Kept episode sort fields unchanged to avoid introducing an unsupported `last-recorded` mode where episode data does not provide that key.
  - Updated sort-state parsing/validation to persist and restore the new show sort field safely.
  - `types.ts`: added optional `last_recorded_at?: number` to `Show`.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - Progressive list auto-fill loop: missing scrollbar when content fits

- Request: user reported no scrollbar in Recent Recordings list despite seeing 5 recordings and "Scroll for more recordings" message.
- Symptoms: `rec-list__items` had `overflow-y: auto` but no scrollbar; the "Scroll for older recordings…" sentinel was visible, meaning more groups existed, but there was nothing to scroll.
- Root cause: the scroll `useEffect` depended only on `[groups.length]`. On mount it called `handleScroll()` once, which expanded from 3 → 5 day groups (step = 2). After that one expansion the effect did not re-run, so if the 5 groups' content still fit within the container height without overflowing, the scrollbar never appeared and the user had no way to trigger further expansion.
- Solution: added the visible-count state variable (`visibleDayGroups`, `visibleChannelCount`, `visibleMovieCount`, `visibleShowCount`) to the scroll effect's dependency array in all four pages. Now each expansion triggers a re-run of the effect which calls `handleScroll()` again, continuing to fill until either overflow exists or all items are shown. The `current >= total` guard already prevents infinite expansion.
- Validation: TypeScript diagnostics clean for all modified files; pushed as v1.3.3.

### 2026-04-23 - Fix CI build failure: unused recordings state variable

- Request: CI builds failed on all four platform targets after v1.3.1 push.
- Symptoms: TypeScript strict mode flagged `recordings` in `RecentRecordings.tsx` line 91 as "declared but its value is never read", causing all platform builds to exit with code 1.
- Root cause: the `recordings` read side of `useState` was kept during the cache refactor even though rendering uses the pre-grouped `groups` state and mutations use the functional-update form of `setRecordings`.
- Solution: changed `const [recordings, setRecordings]` to `const [, setRecordings]` to omit the unused read binding.
- Validation: TypeScript diagnostics clean; pushed as v1.3.2.

### 2026-04-23 - Recent Recordings cache with background refresh

- Request: avoid blocking every time Recent Recordings is revisited by caching the last loaded list, then refreshing in the background and updating only when new items or feed changes are detected.
- Symptoms discovered:
  - Recent Recordings remounted on route changes and always re-ran the initial fetch before showing content.
  - The list felt blocking even when the user had just visited it moments earlier.
  - Initial cache hydration done in `useEffect` still delayed visible rendering until after mount, so the page could appear blank before the cached list appeared.
- Solution:
  - `RecentRecordings.tsx`: added a per-server in-memory cache keyed by active server and server-change version.
  - Cached recordings and channel logos now initialize component state synchronously during the first render, so revisiting the page paints immediately from cache.
  - A background refresh still runs on every visit; it updates the visible list only if newer recordings are present or the feed order/content changed.
  - Trash actions now update the cache immediately so revisiting the page does not re-show deleted items.
  - To reduce mount cost, the page now renders only about three day groups initially and appends older groups as the user scrolls near the bottom.
- Validation:
  - TypeScript diagnostics clean for modified file.

### 2026-04-23 - Progressive list rendering for Live, TV Shows, and Movies

- Request: apply the same quick-initial-render behavior to Live, TV Shows, and Movies lists.
- Rationale: reduce mount-time DOM cost for large lists by rendering an initial slice, then appending older items during scroll.
- Solution:
  - `Live.tsx`: render an initial subset of filtered/sorted channel rows and append more near list bottom.
  - `TVShows.tsx`: render an initial subset of sorted shows in the sidebar and append more on scroll; keep selected/deep-linked show visible by expanding the slice when needed.
  - `Movies.tsx`: render an initial subset of movie cards in list view and append more as the page scroll nears the bottom.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - Cache-first route revisit rendering for Live, TV Shows, and Movies

- Request: remove perceptible delay when navigating back to Live, TV Shows, and Movies (especially on higher-latency remote server connections).
- Symptoms discovered:
  - each page still waited on fresh network responses before list rendering, unlike Recent Recordings.
  - delay was much more visible when using the Hawaii server.
- Solution:
  - `Live.tsx`, `TVShows.tsx`, `Movies.tsx`: added per-server in-memory caches and cache-first state initialization so the previous list paints immediately on revisit.
  - Each page still performs a background refresh and updates the visible list when fresh data arrives.
  - Existing progressive list slicing remains in place to reduce mount-time DOM work.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - Persisted sort selections with field-based default direction

- Request: persist sort selections across sessions and use default direction rules: ascending for alphabetical sorts; descending for ID and date sorts.
- Solution:
  - `Live.tsx`: persisted live list and diagnostics sort mode selections.
  - `TVShows.tsx`, `Movies.tsx`, `Library.tsx`: persisted sort field + direction selections via localStorage.
  - Sort field changes now reset direction using field defaults (`title` → ascending, `id`/`date-*` → descending), while still allowing user override via arrow controls.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - Preserve Search criteria across server switches

- Request: keep search criteria/results when switching servers.
- Solution:
  - `Search.tsx`: removed server-switch clearing logic so `keyword` and `submittedKeyword` persist across server changes.
  - Existing behavior remains: users can clear manually via the clear action.
- Validation:
  - TypeScript diagnostics clean for modified file.

### 2026-04-23 - Resizable split lists and non-jumping divider drag

- Request: keep the default sort direction visibly selected on first render and make split-view list columns resizable like Recent Recordings, without the drag-jump quirk.
- Symptoms discovered:
  - Recent Recordings resize used absolute mouse X for width, which caused the divider to jump when the drag started away from the exact sidebar edge.
  - TV Shows and Library split views had fixed-width list panes.
- Solution:
  - Added `useResizableSidebar` to compute width from drag delta (`startWidth + currentX - startX`) so resizing tracks smoothly from the initial click point.
  - `RecentRecordings.tsx`: switched to the shared resize hook, removing the divider jump.
  - `TVShows.tsx` and `Library.tsx`: added the same resizable sidebar behavior and splitter handle used by Recent Recordings.
  - Added `aria-pressed` on active sort direction buttons so the default sort direction is explicitly marked active from initial render.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - Sort direction switched to stacked up/down triangle buttons

- Request: replace the single direction toggle with two vertically stacked triangle buttons (up and down).
- Rationale: explicit direction controls are faster to scan and avoid ambiguous toggle state.
- Solution:
  - `TVShows.tsx`, `Movies.tsx`, `Library.tsx`: replaced each single sort-order toggle with a two-button stack that sets `asc` and `desc` directly.
  - `Page.css`: added `.page-sort-order-stack` plus button variants/active styling for compact stacked triangle controls.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-23 - Added Date Updated and separate sort direction toggle

- Request: add `Date Updated` to sort options and use a separate asc/desc control next to each sort dropdown instead of encoding direction in dropdown choices.
- Rationale: cleaner sort model and easier direction changes without reopening the field menu.
- Solution:
  - `TVShows.tsx`, `Movies.tsx`, `Library.tsx`: sort dropdowns now select field only (`Title`, `ID`, `Date Added`, `Date Updated`) and a dedicated adjacent button toggles direction (`↑`/`↓`).
  - `Page.css`: added shared `.page-sort-order-btn` styles and updated side-list sort row layout to place dropdown and toggle on the same line.
- Validation:
  - TypeScript diagnostics clean for all modified files.

### 2026-04-23 - Unified dropdown sorting with ID and created-date options

- Request: revert date behavior to created-date sorting and replace sort buttons with dropdowns that include ID and Date Added options across all sortable views.
- Symptoms discovered:
  - toggle-button sorting made it harder to discover all sort modes.
  - previous show-level date behavior using `last_recorded_at` did not match expected results.
- Solution:
  - `TVShows.tsx`: replaced show/episode sort buttons with dropdowns; added `ID` and `Date Added` options (plus title A-Z/Z-A); date sorts now use `created_at` ordering.
  - `Movies.tsx`: replaced sort buttons with dropdown containing title/ID/date-added options; date-added uses `created_at` ordering.
  - `Library.tsx`: expanded existing dropdowns (group and video) to include title/ID/date-added options and ascending/descending variants.
  - `types.ts`: removed temporary `last_recorded_at` typing from `Show` after reverting strategy.
- Validation:
  - TypeScript diagnostics clean for all modified files.

### 2026-04-22 - Date sort aligned to Date Added semantics

- Request: clarify and correct date sort behavior to better match Channels' Date Added expectations.
- Symptoms discovered:
  - UI labels said `Date`, which was ambiguous against Date Added / Date Updated / Date Released terminology in Channels tools.
  - TV show list date ordering could feel wrong when series were sorted by `created_at` only.
- Solution:
  - `TVShows.tsx`: renamed date sort labels to `Date Added` (show list and episode list).
  - TV show date sort now prefers `last_recorded_at`, then falls back to `created_at`, then `updated_at`.
  - Episode date sort uses `created_at` with fallback to `updated_at`.
  - `Movies.tsx`: renamed date sort label to `Date Added` (behavior remains `created_at`-based).
  - `types.ts`: added optional `last_recorded_at` to `Show` type for API parity.
- Validation:
  - TypeScript diagnostics clean for modified files.

## v1.3.0 — 2026-04-22

### 2026-04-22 - Search UI polish: icons and inline clear button

- Request: add icons to Search, Trash, and Mark as Not Recorded buttons; move the ✕ clear button inside the search textbox on the right edge; style it red.
- Rationale: visual affordance for destructive/utility actions; inline clear button follows common browser/address-bar pattern.
- Solution:
  - `Search.tsx`: wrapped input in `.search-panel__input-wrap` (relative container); absolutely positioned `.search-panel__clear-btn` at right edge; button only renders when keyword is non-empty.
  - Added 🔍 prefix to Search button text.
  - `RecordingDetail.tsx`: added 🗑️ prefix to Trash button and ✕ prefix to Mark as Not Recorded button.
  - `Page.css`: `.search-panel__input-wrap` sets `position: relative`; `.search-panel__clear-btn` uses `position: absolute; right: 8px; z-index: 1` with no background/border; input gets `z-index: 0` so button overlays it. `padding-right: 36px` keeps text clear of the button.
- Validation:
  - TypeScript diagnostics clean.

### 2026-04-22 - Search persistence, clear action, and series-first ordering

- Request: keep search results when navigating away/back, add a clear-search button, and order results with matching series first then episodes by created date.
- Rationale: users often inspect multiple hits by navigating to details and returning; rerunning the query each time is friction.
- Solution:
  - `Search.tsx`: persisted `keyword`, `submittedKeyword`, and `searchType` to localStorage and restored them on page mount.
  - Added Clear button (`✕`) beside Search to reset keyword and results quickly.
  - Updated result ordering to rank by type (`TV Series` first, then `TV Episode`, then `Movie`, then `Video`) and sort within each type by `created_at` descending.
- Validation:
  - TypeScript diagnostics clean for modified file.

### 2026-04-22 - Explicit Enter key execution for Search

- Request: ensure pressing Enter in the Search textbox executes the search.
- Rationale: keyboard-first flow should not depend only on button clicks.
- Solution:
  - `Search.tsx`: added explicit `onKeyDown` handling on the keyword input to execute search when Enter is pressed.
  - Search form submit behavior remains in place; this makes Enter execution explicit and reliable.
- Validation:
  - TypeScript diagnostics clean for modified file.

### 2026-04-22 - Search UX: explicit Search button and episode title matching for Title mode

- Request: stop incremental filtering; execute search only on explicit action, but re-run when search type changes. Also fix Title mode so an episode with matching `episode_title` is returned.
- Symptoms discovered:
  - keyword typing updated results immediately (incremental behavior).
  - `Title` mode did not return episodes when only `episode_title` matched (for example: "One Last Call").
- Solution:
  - `Search.tsx`: introduced `submittedKeyword` state so results are computed from the last executed keyword.
  - Added a Search button and submit handler; Enter key now submits via form.
  - Added auto re-execute on search-type change by re-submitting the current keyword when radio selection changes.
  - Updated TV episode Title-mode matching to include both `title` and `episode_title`.
  - `Page.css`: added `.search-panel__input-row` layout for textbox + Search button.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-22 - Show file path in episode and movie details

- Request: add the recording file path to the episode details page and movie detail page.
- Rationale: path visibility helps with troubleshooting source files and share-path mapping.
- Solution:
  - `RecordingDetail.tsx`: added a dedicated `Path: ...` line in the episode/recording detail body.
  - `Movies.tsx`: added a dedicated `Path: ...` line in movie details and removed duplicate `path` from the generic attributes list.
  - `Page.css`: added `.rec-detail__path` and `.media-detail__path` styles with wrapping for long paths.
- Validation:
  - TypeScript diagnostics clean for modified files.

### 2026-04-22 - Add cross-library Search page with typed matching and result navigation

- Request: add a Search page in the main menu (above Settings) with a keyword textbox, search-type radio options, and a persistent results table. Support targets: `show_id`, `program_id`, title fields, and summary fields, with a special series-name mode.
- Rationale: users need a direct way to find recordings and library items by IDs and text metadata, then jump straight to the relevant detail view.
- Solution:
  - Added `/search` route and Sidebar navigation item.
  - Added new `Search.tsx` page that loads shows, episodes, movies, and videos, then filters by search type:
    - Any: matches across ID/title/summary text fields (excludes season/episode numbers as requested).
    - Title: matches only `title`.
    - Summary: matches `summary` and `full_summary`.
    - Series Name: resolves matching show names, then returns rows for those series plus episodes whose `show_id` maps to matched series.
  - Added persistent results table columns: Type, Created Date, Modified Date, Title, Episode Title, Summary, Full Summary.
  - Added row-click navigation targets:
    - TV Episode -> `/tv?showId=...&episodeId=...`
    - TV Series -> `/tv?showId=...`
    - Movie -> `/movies?movieId=...`
    - Video -> `/library?groupId=...&videoId=...`
  - Added deep-link query handling:
    - `TVShows.tsx` now supports `episodeId` preselection after loading show episodes.
    - `Movies.tsx` now supports `movieId` preselection.
    - `Library.tsx` now supports `groupId` and `videoId` preselection/highlight.
  - Added Search-specific styles to `Page.css` for form controls and table layout.
- Validation:
  - TypeScript diagnostics clean across all modified files.

### 2026-04-22 - Use created date for TV show/episode Date sort

- Request: stop sorting TV shows/episodes by modified timestamp for the Date sort; use created date instead.
- Rationale: modified timestamps can drift from recording chronology and produced ordering that did not match user expectations.
- Solution:
  - Updated `TVShows.tsx` Date sort logic for show list and episode list to use `created_at` instead of `updated_at`.
  - Preserved existing sort toggle behavior and Date label.
- Validation:
  - TypeScript diagnostics clean for updated file.

## v1.2.2 — 2026-04-21

### 2026-04-21 - Sort toggle buttons; Live TV title wrap fix

- Request: replace sort dropdowns with toggle buttons showing sort direction; clicking the active sort reverses it; rename "Date Added" to "Date". Prevent "Live TV" heading from wrapping when source filter buttons overflow.
- Rationale: toggle buttons are more compact and discoverable; ▲/▼ arrows eliminate ambiguity about sort order. The heading wrap was a cosmetic regression when many sources are configured.
- Solution:
  - `TVShows.tsx`: added `showSortOrder` and `episodeSortOrder` state; replaced both `<select>` controls with paired `sort-btn` buttons; sort `useMemo` respects direction.
  - `Movies.tsx`: same pattern with `sortOrder` state.
  - `Page.css`: added `.sort-btn` and `.sort-btn--active` rules matching `.filter-btn` family.
  - `Live.tsx`: added `whiteSpace: nowrap` and `alignSelf: flex-start` to the `<h1>`.
- Validation: TypeScript diagnostics clean on all modified files.

## v1.2.1 — 2026-04-21

### 2026-04-21 - Gate "Mark as Not Recorded" on DVR rule association

- Request: "Mark as Not Recorded" only makes sense for recordings created by a DVR pass/rule. Disable the button for manually-recorded or otherwise unassociated files.
- Rationale: the action removes the program record so the DVR can re-record it — meaningless unless a rule is watching for it. Showing it unconditionally would confuse users.
- Solution:
  - Added `DvrFile` interface to `types.ts` with `ID`, `RuleID`, and companion fields from the `/dvr/files/{id}` response.
  - Added `fetchDvrFile(id)` to `recordings.ts` that GETs `/dvr/files/{id}`.
  - In `TVShows.tsx`: added `selectedEpisodeRuleId` state and a `selectEpisode(ep)` helper that calls `setSelectedEpisode` then fires `fetchDvrFile` in the background, updating `selectedEpisodeRuleId` on resolve. `onMarkNotRecorded` is now only passed when both `selectedEpisodeRuleId` is non-empty and `program_id` is present.
  - In `RecentRecordings.tsx`: same pattern with `selectedRuleId` state and `selectRecording(rec)` helper. State is also cleared on server reload (`useEffect` dependency on `serverChangeVersion`).
  - The `fetchDvrFile` call is fire-and-forget from the user's perspective — the button simply appears after the detail pane loads, with no visible loading state.
- Validation:
  - TypeScript diagnostics clean across all modified files.

### 2026-04-21 - Trash and Mark as Not Recorded actions on episode detail

- Request: add two mutation buttons to the episode/recording detail pane — "Trash" (permanently delete the file) and "Mark as Not Recorded" (remove the program record so the DVR can re-record it).
- Rationale: common DVR housekeeping tasks; the curl equivalents are `DELETE /dvr/files/{id}` and `DELETE /dvr/programs/{program_id}`.
- Solution:
  - Added `trashRecording(id)` (`DELETE /dvr/files/{id}`) and `markAsNotRecorded(programId)` (`DELETE /dvr/programs/{programId}`) to `src/api/recordings.ts` using the existing `runMutationCandidates` plumbing.
  - Added `program_id?: string` to `RecordingDetailItem` so callers can pass the EPxxxxxx identifier.
  - Added `onTrash` and `onMarkNotRecorded` optional callback props to `RecordingDetail`; the Trash button wraps its callback in a `window.confirm` to prevent accidental deletion.
  - Added `.rec-detail__actions` flex container and `.rec-detail__action-btn--secondary` / `--danger` styles to `Page.css`.
  - `TVShows.tsx`: added `handleTrashEpisode` and `handleMarkNotRecorded` handlers that call the API, optimistically remove the episode from the list, and deselect it on success. Both respect the `apiVersionApproved` guard.
  - `RecentRecordings.tsx`: same handlers; added `actionError` state displayed above the detail pane; wired `apiVersionApproved` from the store.
  - `onMarkNotRecorded` is only passed when `program_id` is present on the item.
- Validation:
  - TypeScript diagnostics clean across all modified files.

### 2026-04-21 - API version guard: block write actions on server update

- Request: Channels DVR occasionally ships breaking API changes. After a server update, mutations that worked before could produce unintended side effects. Implement a version check that blocks or warns about write actions until the user explicitly confirms the new version is safe.
- Rationale: The DVR API is undocumented and subject to change at any release. A silent break is worse than a visible prompt.
- Solution:
  - Added `fetchServerVersion(serverUrl)` to `client.ts` — hits `/api/v1/status` and extracts a version string. Returns `null` gracefully on any failure.
  - Extended `probeActiveServer()` in `useStore.ts` to fetch the version after a successful URL probe, then compare against a per-server approved version map stored in `localStorage` under `dvr_api_approved_versions`.
  - First connection to a server auto-approves the current version (no false alarm for new installs).
  - Added `apiVersion: string | null` and `apiVersionApproved: boolean` to store state; `approveApiVersion()` action saves the current version as approved for the active server.
  - `App.tsx` renders a persistent amber banner when `!probing && !apiVersionApproved`, with a link to Settings.
  - Settings page gains an "API Compatibility" section showing the detected version, approval status, and an "Approve v{version}" button.
  - `TVShows.toggleWatched` and `Movies.toggleWatched` check `apiVersionApproved` and surface an inline error rather than calling the API when blocked.
  - VideoPlayer automatic playback-position writeback is intentionally not blocked — it is low-risk and blocking it mid-playback would be disruptive.
- Validation:
  - TypeScript diagnostics clean across all six modified files.

### 2026-04-21 - Fix v1.2.0 CI build: MediaCard TypeScript errors

- Request: v1.2.0 GitHub Actions release workflow failed on all four targets.
- Symptoms: 36 TypeScript errors across all build jobs; `completed` prop used in component body and passed by callers but missing from `MediaCardProps`; unused destructured params (`id`, `commercials`, `filePath`, `recordingKind`) and unused `useStore` import caused `noUnusedLocals` errors.
- Root cause: the "Restore flags/badges" commit (2026-04-20) added `completed={…}` to `MediaCard` callers and used it inside the component but forgot to declare `completed?: boolean` in `MediaCardProps`, and left no-longer-needed destructured params in the function signature.
- Solution:
  - Added `completed?: boolean` to `MediaCardProps` interface.
  - Removed `useStore` import (unused since RecordingDetail extraction).
  - Removed `id`, `commercials`, `filePath`, `recordingKind` from the function destructuring (still in the interface; callers may pass them).
- Validation:
  - TypeScript diagnostics clean across `MediaCard.tsx`, `TVShows.tsx`, `Movies.tsx`.

### 2026-04-21 - MediaCard badge row wraps instead of scrolling

- Request: episode/movie cards with many badges were showing a horizontal scrollbar; wrap to a second line instead.
- Solution:
  - Changed `.media-card__badges` from `flex-wrap: nowrap; overflow-x: auto` to `flex-wrap: wrap` and removed the overflow scroll.
  - Tightened gap from `6px` to `4px` so wrapped rows stay compact.
- Validation:
  - CSS-only change; TypeScript diagnostics unaffected.

### 2026-04-21 - Fix Tailscale fallback: block page mounts until probe resolves

- Request: app would not load content when launched off-LAN even with a Tailscale URL configured.
- Symptoms: pages fetched data immediately on mount using the LAN URL before the async probe had a chance to switch to Tailscale, causing all API calls to fail.
- Root causes:
  1. Route components mounted and fired `useEffect` data fetches before `probeActiveServer()` finished.
  2. `probeActiveServer` did not increment `serverChangeVersion` when switching to Tailscale, so pages already mounted would not retry.
- Solution:
  - `App.tsx` now tracks a `probing` boolean; while `true`, routes are replaced with a "Connecting…" placeholder so no page mounts until the correct URL is confirmed.
  - `probeActiveServer` in `useStore.ts` now increments `serverChangeVersion` alongside `serverUrl` when switching to the Tailscale address, triggering a re-fetch on any mounted page.
- Validation:
  - TypeScript diagnostics clean across `App.tsx` and `useStore.ts`.

### 2026-04-20 - Restore flags/badges on TV Shows and Movies cards

- Request: badge indicators (favorited, delayed, cancelled, interrupted, content rating, tags) were not appearing on episode or movie cards.
- Symptoms: cards showed no badges at all despite the data being present on the API objects.
- Root cause: `MediaCard` calls in `TVShows.tsx` and `Movies.tsx` passed neither `badges` nor `completed` props; the earlier refactoring that removed the show-attributes modal did not re-add the badge-building logic.
- Solution:
  - Added `epBadges(ep)` helper to `TVShows.tsx` mirroring the flags shown in `RecordingDetail`.
  - Added `movieBadges(movie)` helper to `Movies.tsx` with identical logic.
  - Both `MediaCard` calls now pass `badges={…}` and `completed={…}` instead of the legacy single `badge` prop.
- Validation:
  - TypeScript diagnostics clean across both page files.

### 2026-04-20 - Tailscale dual-address support with automatic LAN probe

- Request: support two addresses per server (LAN + Tailscale); on startup probe which is reachable and use LAN if available, Tailscale otherwise.
- Rationale: users run Channels DVR on a home LAN but also need remote access via Tailscale; the app should auto-select the best URL without manual intervention.
- Solution:
  - Added optional `tailscaleUrl` field to `ServerOption` in `useStore.ts` and `parseServers`.
  - Added `probeUrl(url, timeoutMs)` to `client.ts` — uses `Promise.race` to enforce a 2.5 s timeout; returns `true` if any HTTP response is received (even 4xx), `false` on network error or timeout.
  - Added `probeActiveServer()` async action to the store — probes the LAN URL, switches `serverUrl` (and `dvr_server_url` in localStorage) to the Tailscale address if LAN is unreachable; falls back to LAN if neither responds.
  - Added a "Tailscale URL" column to the Settings servers table (optional, validated only if non-empty).
  - `testConnection` in Settings now probes LAN first and reports which address was used (LAN / Tailscale) when testing.
  - `App.tsx` calls `probeActiveServer()` on mount and whenever `activeServerId` changes.
- Validation:
  - TypeScript diagnostics clean across all four modified files.

### 2026-04-20 - Extract shared RecordingDetail component

- Request: episode detail page in TV Shows should be the identical component rendered in Recent Recordings, not a similar-looking duplicate.
- Rationale: the two pages were maintaining separate but functionally identical JSX for the detail pane, causing divergence and confusion.
- Solution:
  - Created `src/components/RecordingDetail.tsx` with a `RecordingDetailItem` interface satisfied by both `Recording` and `Episode`.
  - Component accepts `onPlay`, optional `onBack`/`backLabel`, and optional `onNavigateToShow` (renders "View all episodes" link only when provided).
  - `RecentRecordings` now renders `<RecordingDetail>` with `onNavigateToShow` pointing to `/tv?showId=…`.
  - `TVShows` now renders `<RecordingDetail>` with `onBack` returning to the series view; no "View all episodes" link (already on that page).
  - Removed all duplicate inline detail JSX from both pages.
  - Removed dead helpers from TVShows (`labelKey`, `formatValue`, `showAttributes`, `formatDateTime`, `formatDuration`, `getServerUrl` import) that were only used by the now-deleted show-attributes modal.
- Validation:
  - TypeScript diagnostics clean across all three files.

- Request: simplify TV Shows layout to two levels: (1) select show → see series image + description + episode grid; (2) click episode → episode detail view identical to RecentRecordings, with a back button.
- Rationale: previous layout had three side-by-side columns (show list, episode grid, detail pane) which was cramped and confusing; user wanted a single detail at a time.
- Solution:
  - `page__content` now has three conditional branches: episode detail view, series detail view, empty state.
  - Episode detail view reuses all `rec-detail__*` CSS classes and adds a `← Back to episodes` button calling `setSelectedEpisode(null)`.
  - Series detail view shows series image + description in a `tv-series-info` flex row, then the episode grid.
  - Removed third `ep-detail-panel` column entirely.
  - Removed `showMetaOpen` state and the show-attributes modal.
  - Removed `useNavigate` (unused), removed auto-select of first episode on show load.
  - Added `.tv-back-btn` and `.tv-series-info` CSS classes.
- Validation:
  - TypeScript diagnostics clean.

- Request: clicking an episode card in the TV Shows page should show the same rec-detail panel used in Recent Recordings.
- Rationale: the episode grid gave no visual feedback when a card was clicked because `setSelectedEpisode` was called but no detail UI was rendered; the user expected the identical layout to Recent Recordings.
- Root cause: `selectedEpisode` state was updated on click but the JSX had no conditional branch rendering episode details.
- Solution:
  - Added a third flex column (`ep-detail-panel`) to the `page--split` layout in TVShows.tsx, rendered when `selectedEpisode !== null`.
  - Pane reuses all `rec-detail__*` CSS classes from Page.css (thumbnail, progress bar, meta badges, description, genres).
  - Added `useNavigate`, `getServerUrl`, `formatDateTime`, and `formatDuration` to TVShows.tsx.
  - Added `.ep-detail-panel` CSS class (fixed 360 px column, left border, independent scroll).
  - Empty-state placeholder shown when a show is selected but no episode has been clicked.
- Validation:
  - TypeScript diagnostics clean; no errors in TVShows.tsx or Page.css.

### 2026-04-17 - TV shows filter URL persistence

- Request: persist TV Shows `All`/`Unwatched` filter across refresh and navigation.
- Rationale: users should not lose filter context when reloading or navigating back to the TV Shows page.
- Symptoms discovered:
  - filter state was local-only and reset to `All` on page reload
- Solution:
  - wired TV Shows filter to `filter` query param using `useSearchParams`
  - hydrating component state from URL and updating the URL when filter changes
- Validation:
  - TypeScript diagnostics clean for updated page; production build run after update

### 2026-04-17 - TV episode unwatched filter and recent-list progress indicators

- Request: add All/Unwatched filtering on TV Shows page; keep Recent Recordings unfiltered but show playback progress bars.
- Rationale: watched-state workflows should match Movies for episodic browsing, while recent recordings should surface resume progress without additional filter complexity.
- Symptoms discovered:
  - TV Shows page only exposed sorting and lacked watched-state filtering controls
  - Recent Recordings list did not visualize partial playback despite available `playback_time`
- Solution:
  - added `All` and `Unwatched` filter controls to the TV Shows episode grid, integrated with existing sort behavior
  - added slim per-item progress bars to Recent Recordings list rows when `playback_time > 0` and item is not watched
- Validation:
  - production build succeeds after updates

### 2026-04-17 - HAR-confirmed unwatch mutation contract

- Request: confirm and wire the inverse watched mutation using a dedicated unwatch HAR capture.
- Rationale: previous implementation used a fallback set for unwatch pending evidence of the exact server route.
- Symptoms discovered:
  - broad fallback variants for unwatch were no longer necessary after capture-driven endpoint discovery
- Solution:
  - switched unwatched action to exact `PUT /dvr/files/:id/unwatch` route with empty body
  - retained watched action as `PUT /dvr/files/:id/watch`
- Validation:
  - HAR parse confirms `PUT /dvr/files/65740/unwatch` returned `200`; production build run after code update

### 2026-04-17 - HAR-confirmed watched and playback-time mutations

- Request: replace endpoint guessing with exact mutation contracts captured from Channels web client HAR traces.
- Rationale: runtime probing was noisy and unreliable; captured traffic now provides definitive request paths.
- Symptoms discovered:
  - watched writes only succeeded in web client via a specific DVR route shape
  - playback resume writes used a path-parameter endpoint rather than JSON/form payload mutation
- Solution:
  - switched watched-on mutation to `PUT /dvr/files/:id/watch` (empty body)
  - switched playback position writeback to `PUT /dvr/files/:id/playback_time/:seconds` (empty body)
  - kept a small unwatch fallback set pending a dedicated HAR capture for the inverse action
- Validation:
  - TypeScript diagnostics clean for updated API module; production build validation run after change

### 2026-04-17 - Watched toggle and resume-progress writeback prototype

- Request: evaluate feasibility of watched/unwatched and resume playback state updates for recordings.
- Rationale: current app consumed read-only DVR API fields (`watched`, `playback_time`) but offered no UI write path.
- Symptoms discovered:
  - API client only supported `GET` calls
  - playback start did not seek to saved `playback_time`
  - no mutation controls existed in movie/episode card UI
- Solution:
  - added mutation-capable API helper (`requestWithMethod`) and recording update wrappers with fallback endpoint/payload shapes
  - added watched/unwatched action button on `MediaCard` and wired it into Movies and TV Shows pages with optimistic UI + rollback on failure
  - extended playback store state to carry recording kind and resume time
  - updated player to seek to saved resume point and periodically attempt playback-time + watched writeback for episode/movie playback
- Validation:
  - TypeScript/Problems check run after edits; remaining verification requires live DVR endpoint confirmation for undocumented mutation routes

### 2026-04-17 - Playback diagnostics exposes winning mutation endpoint

- Request: show which write endpoint shape succeeds so undocumented API discovery is visible in-app.
- Rationale: endpoint guessing should be auditable during real playback/testing runs.
- Symptoms discovered:
  - write helpers attempted multiple candidate routes but success path was only visible in logs
- Solution:
  - tracked last successful mutation candidate in recording API helper
  - added `Last Mutation` row to player diagnostics panel and playback report output
- Validation:
  - local build passes; runtime confirmation requires exercising watched/resume actions against a live DVR server

### 2026-04-17 - Expanded writeback endpoint probes after 404 diagnostics

- Request: investigate `No compatible mutation endpoint found` failures when marking movies watched.
- Rationale: initial probes targeted only a narrow `/api/v1` shape and consistently returned `404`.
- Symptoms discovered:
  - watched toggle errors showed every attempted `/api/v1/movies/:id` mutation variant failing with `404`
  - `Last Mutation` remained `n/a`, indicating no successful write path discovered
- Solution:
  - expanded mutation candidates to include likely `/dvr/files/:id` and related `/watch`, `/watched`, `/playback`, `/resume`, `/set` paths
  - added alternate payload key/value shapes (`true/false`, `1/0`, playback aliases)
  - added session-level unsupported-signature cache to avoid repeatedly spamming the same failed candidate set during periodic playback sync
- Validation:
  - local build and type checks pass; live endpoint discovery still required against actual DVR server behavior

### 2026-04-17 - Mutation failure telemetry and form-body probes

- Request: make failed writeback attempts easier to inspect and try a lower-level body format on the promising `/dvr/files/:id` route.
- Rationale: `PUT /dvr/files/:id` returned `503` while most other candidates returned `404`, suggesting the route may exist but expect a different request shape.
- Symptoms discovered:
  - user-facing error text became very long and hard to compare across attempts
  - diagnostics only exposed successful mutations, not the most recent failure cause
- Solution:
  - added `application/x-www-form-urlencoded` body support in the API client
  - added form-body variants for `/dvr/files/:id` and related set paths
  - exposed `Last Failure` alongside `Last Mutation` in player diagnostics and copied playback report output
- Validation:
  - local build passes; next live test should reveal whether form-encoded requests change the `/dvr/files/:id` response behavior

### 2026-04-16 - Version metadata bump to 1.1.8 for hidden-channel release

- Request: cut a new release version that includes the Live hidden-channel visibility option.
- Rationale: `v1.1.7` did not include commit `64efa75`; release installers must include the new setting.
- Symptoms discovered:
  - hidden-channel setting was present on `main` but not in `v1.1.7` tagged artifacts
- Solution:
  - bumped version metadata to `1.1.8` in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock`
  - prepared fresh `v1.1.8` tag from current `main`
- Validation:
  - local Problems check passes on changed files; tag release workflow will enforce version/tag parity

### 2026-04-16 - Live TV hidden-channel visibility setting

- Request: add a user option to hide/show channels that are marked hidden by source/DVR metadata in Live view.
- Rationale: hidden channels should not appear in normal Live browsing unless explicitly requested for diagnostics or edge cases.
- Symptoms discovered:
  - some users saw hidden HDHR/Channels DVR channels (including duplicates/SD/alternate language feeds) in Live list
- Solution:
  - added persisted app setting `showHiddenLiveChannels` (Settings -> Live TV -> Show hidden channels)
  - extended Live guide parsing to read hidden flags from guide channel metadata
  - added hidden-channel predicate that honors multiple API flag variants (`hidden`, `is_hidden`, `disabled`, `enabled=false`, `visible=false`) plus guide-hidden keys
  - applied hidden filter to the Live row set (affecting list, source counts, and diagnostics matrix) unless the new setting is enabled
- Validation:
  - local Problems check passes for touched files
  - change kept local per request; not pushed

### 2026-04-16 - Linux ARM64 AppImage bundling fix (`xdg-open`)

- Request: determine why Linux ARM64 failed and produce a corrected release.
- Rationale: ARM64 Linux artifact generation should fail only for real compile issues, not missing base tools in runner images.
- Symptoms discovered:
  - `Build (aarch64-unknown-linux-gnu)` failed in `Build Tauri app`
  - job logs showed `failed to bundle project xdg-open binary not found /usr/bin/xdg-open`
- Solution:
  - added `xdg-utils` to Linux dependency install step in release workflow
  - bumped release metadata to `1.1.7` across manifest files for a fresh, consistent tagged release
- Validation:
  - local Problems checks pass for updated workflow and version files; next tagged release run should include Linux ARM64 AppImage bundling prerequisites

### 2026-04-16 - v1.1.5 workflow failure recovery via version correction

- Request: fix release workflow failures after the new gating step blocked compilation.
- Rationale: the version gate should prevent mixed-version assets, but the next release tag must match manifests exactly so publishing can proceed.
- Symptoms discovered:
  - all `v1.1.5` build jobs failed in `Verify tag version matches manifests`
  - manifests were still `1.1.4` while the pushed tag was `v1.1.5`
- Solution:
  - bumped release-driving metadata to `1.1.6` in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock`
  - prepared next release to use a fresh matching tag rather than mutating the failed `v1.1.5` run again
- Validation:
  - local problems check to confirm updated files remain valid before retriggering release

### 2026-04-16 - Latest release pointer recovery and resilient release gating

- Request: ensure `/releases/latest` points to a release with install packages instead of stale source-only `v1.1.2`.
- Rationale: failed newer release runs should not prevent publishing valid installers and updating the latest release pointer.
- Symptoms discovered:
  - `v1.1.4` workflow failed in Windows verify step due shell-sensitive inline Node command
  - Linux ARM64 leg failure blocked publish job, leaving no newer release than `v1.1.2`
- Solution:
  - replaced inline verification commands with shared script `.github/scripts/verify-tag-version.mjs` used by Windows and Linux jobs
  - made Linux ARM64 matrix leg non-blocking (`continue-on-error` with `allow_failure: true`) so publish can proceed with available artifacts
- Validation:
  - local problems check passes; next tagged run should publish assets and advance latest release

### 2026-04-16 - Enforced build/version increment consistency

- Request: ensure build number increments on all release assets.
- Rationale: release tags and generated installer/package filenames must stay in sync to avoid mixed-version artifacts.
- Symptoms discovered:
  - previous tags could produce assets with older embedded app version when metadata had not been bumped first
- Solution:
  - bumped app version metadata from `1.1.3` to `1.1.4` in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock`
  - added release workflow gate in both Windows and Linux build jobs to verify `GITHUB_REF_NAME` tag version matches manifest versions before building
- Validation:
  - local problems check passes for updated files; next release tag will fail fast if version metadata is not incremented consistently

### 2026-04-16 - Linux release pipeline for x64 and ARM64

- Request: attempt Linux builds for x64 and ARM64 to support Debian/Ubuntu-style distributions.
- Rationale: publish native Linux install assets alongside Windows to broaden supported client platforms.
- Symptoms discovered:
  - existing release workflow only produced Windows (`msi`/`nsis`) artifacts
- Solution:
  - split release build jobs into `build-windows` and `build-linux`
  - added Linux matrix targets for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`
  - installed required Linux Tauri build dependencies on runner
  - added Linux artifact upload (`.deb`, `.AppImage`) and expanded publish globs to include Linux assets
- Validation:
  - workflow syntax/Problems checks pass locally; release run required to confirm runner availability and resulting artifacts

### 2026-04-16 - Version metadata bump to 1.1.3 for installer filenames

- Request: ensure release installer filenames show `1.1.3` instead of `1.1.1`.
- Rationale: tagged release version and generated installer version should match for support and distribution clarity.
- Symptoms discovered:
  - `v1.1.3` release assets were published but filenames were still `WinChannels_1.1.1_...`
- Solution:
  - bumped version metadata to `1.1.3` in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and root package entry in `src-tauri/Cargo.lock`
- Validation:
  - Problems check passes for updated files; ready for release rebuild via tag push

### 2026-04-16 - Release asset upload path fix

- Request: fix tagged releases that completed workflow runs but still showed source-only assets.
- Rationale: successful build jobs should always result in attached installer assets on the GitHub Release.
- Symptoms discovered:
  - latest `Release` workflow runs reported success across build/upload/download/publish steps
  - `v1.1.2` release still had zero attached assets
- Solution:
  - updated release publish globs to recursive patterns (`release-artifacts/**/*.msi`, `release-artifacts/**/*-setup.exe`) to match downloaded artifact subfolder layouts
  - added explicit artifact listing step before publish for visibility in workflow logs
- Validation:
  - workflow syntax/Problems checks pass locally; ready for retrigger on next tag

### 2026-04-16 - Release publish fix for source-only tag releases

- Request: resolve repeated release workflow failures where tagged releases showed only source archives.
- Rationale: installer assets must publish reliably for both x64 and ARM64 builds.
- Symptoms discovered:
  - `Publish GitHub Release` step failed with `Resource not accessible by integration` on release notes generation API
  - release page remained with source-only assets
- Solution:
  - updated release workflow to stop calling `generate_release_notes` and use explicit `GITHUB_TOKEN` in `softprops/action-gh-release`
- Validation:
  - workflow file updated; ready for retrigger via tag push

### 2026-04-15 - Fullscreen label and stats hotkey toggle corrections

- Request: fix fullscreen button text showing `Exit Fullscreen` at startup and make stats hotkey toggle persist instead of only while key is held.
- Rationale: diagnostics controls should accurately reflect state and behave predictably during playback.
- Symptoms discovered:
  - fullscreen control could render the exit label before entering fullscreen
  - stats overlay toggled on keydown and back off on keyup, causing press-and-hold behavior
- Solution:
  - changed overlay fullscreen state check to require a non-null fullscreen element match
  - removed keyup listener from stats hotkey path so `Shift+S` toggles only on keydown
- Validation:
  - TypeScript/Problems check reports no errors in updated files

### 2026-04-15 - Fullscreen-safe stats hotkey and player fullscreen control

- Request: make `Shift+S` reliably toggle stats while fullscreen.
- Rationale: native video fullscreen can intercept some keys before app-level handlers, causing diagnostics hotkeys to appear broken.
- Symptoms discovered:
  - even after expanding listeners, `Shift+S` still did not always fire when using native video fullscreen controls
- Solution:
  - hardened hotkey matching (`code === KeyS` with shift fallback to key value) and added capture listeners on window/document
  - added app-controlled fullscreen toggle on the player overlay so keyboard events stay inside app-managed DOM focus
  - focused overlay container on entering overlay fullscreen to keep shortcut handling reliable
- Validation:
  - TypeScript/Problems check reports no errors in updated files

### 2026-04-15 - Stats hotkey support in fullscreen playback

- Request: make the diagnostics stats hotkey work while video is in fullscreen mode.
- Rationale: fullscreen troubleshooting should not require exiting fullscreen to toggle diagnostics.
- Symptoms discovered:
  - `Shift+S` worked in windowed playback but could miss key events in fullscreen focus contexts
- Solution:
  - expanded key listeners from window-only to window + document capture + video element listeners
  - retained diagnostics-enabled and active-playback gating for shortcut behavior
- Validation:
  - TypeScript/Problems check reports no errors in updated files

### 2026-04-15 - Stats overlay keyboard toggle

- Request: add a keyboard shortcut for toggling player diagnostics stats.
- Rationale: quick in-playback toggling is faster than targeting a small header button during troubleshooting.
- Symptoms discovered:
  - stats overlay could only be toggled via mouse click
- Solution:
  - added `Shift+S` key handling in `VideoPlayer` when diagnostics tools are enabled and playback is active
  - updated the Stats button tooltip to document the shortcut
- Validation:
  - TypeScript/Problems check reports no errors in updated files

### 2026-04-15 - Player diagnostics "Stats for Nerds" overlay

- Request: add a YouTube-style in-player diagnostics view to inspect live playback performance and stream selection.
- Rationale: playback quality and stutter reports are easier to debug when stream/video telemetry is visible during playback, not only in copied logs.
- Symptoms discovered:
  - current diagnostics exposed only a copy-to-clipboard report and no live metrics view
  - users needed immediate visibility for bitrate estimate, selected level, buffering, and dropped-frame behavior
- Solution:
  - added a diagnostics-only `Stats` toggle in `VideoPlayer` header controls
  - implemented a live overlay panel updating every second with state, resolution, selected level, bandwidth estimate, buffer ahead, dropped/decoded frames, dropped-frame percentage, playback rate, volume, and manifest URL
  - extended copied playback report to include the same runtime metrics snapshot
  - updated Settings diagnostics hint text to describe the new overlay tool
- Validation:
  - TypeScript/Problems check reports no errors in changed files

### 2026-04-15 - Release workflow adds Windows ARM64 artifacts

- Request: publish Windows ARM64 installers in addition to existing x64 artifacts so Snapdragon users can install native builds.
- Rationale: release automation should ship both supported Windows architectures from tagged builds.
- Symptoms discovered:
  - local ARM64 build attempt failed on missing ARM64 MSVC cross tools (`cl.exe`/`clang` not found), indicating architecture-specific toolchain requirements
  - existing release workflow built only one default Windows target and uploaded only x64 paths
- Solution:
  - changed `.github/workflows/release.yml` to a matrix build for `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`
  - configured Rust setup with per-matrix target installation
  - uploaded per-target installer bundles as artifacts and added a single publish job that downloads and releases all installers together
- Validation:
  - workflow YAML updated with explicit per-target build commands and release file globs for both architectures

## Version 1.1.1 (2026-04-15)

### Fix duplicate channels in Favorites view

- Request: favorites list showed the same channel multiple times when it was present across multiple tuner sources.
- Rationale: `dedupeRows` was only applied for the `all` filter mode; the `favorites` filter left all per-source rows in the list.
- Solution: extended the `dedupeRows` call to also run when `filterMode === 'favorites'`.
- Validation: build passes; favorites view now shows each channel once.

### 2026-04-15 - Version bump to 1.1.0 for release parity

- Request: bump app version to `1.1` and ensure installer artifacts carry the same version.
- Rationale: shipped binaries and in-app/version metadata must stay aligned for supportability and release clarity.
- Solution:
  - updated `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock` to `1.1.0`
  - prepared release by pushing matching git tag `v1.1.0` so CI-generated installers inherit the same version line
- Validation:
  - project build succeeds after version updates

### 2026-04-15 - Live diagnostics favorites and matching corrections

- Request: reduce false-positive favorites and align same channels (for example `TLC`) into the same comparison row across sources.
- Rationale: the diagnostics table should be trustworthy for source comparison and should not imply favorites that are not explicitly flagged by authoritative metadata.
- Symptoms discovered:
  - too many channels were marked favorite in Live diagnostics
  - same channel names could appear on separate rows across sources
- Solution:
  - tightened favorite detection to explicit channel/guide favorite flags only
  - changed diagnostics grouping key from channel number-only to normalized channel name
  - kept number/name sort controls while using representative minimum number for numeric ordering
- Validation:
  - build succeeds
  - same-name channels now align into shared rows across sources

### 2026-04-15 - Live source diagnostics matrix

- Request: add a diagnostics-only tool on Live showing a popup table of channels by source.
- Rationale: troubleshooting source differences (especially between similarly named sources) requires a single view that clearly shows channel membership per source instance.
- Symptoms discovered:
  - regular list filtering was useful for browsing but not ideal for side-by-side source inventory visibility
- Solution:
  - added a `Source Diagnostics` button on Live, shown only when diagnostics are enabled in settings
  - added modal with source-grouped channel tables including number, name, id, and favorite field state
- Validation:
  - build succeeds
  - diagnostics control is gated behind the existing diagnostics setting

### 2026-04-15 - Diagnostics matrix layout refactor

- Request: refactor diagnostics display to show sources across the top with channels listed in columns under each source.
- Rationale: source-by-source comparison is easier when all sources are aligned in one matrix rather than stacked as separate tables.
- Solution:
  - replaced per-source stacked tables with a single cross-source matrix keyed by channel number
  - sources are column headers and channel numbers are row headers
  - added diagnostics sort options for channel number and channel name
  - each cell stacks all matching entries for that source/number and shows logo, name, id, and favorite marker
- Validation:
  - build succeeds
  - matrix renders sources horizontally for direct comparison and keeps duplicate per-source matches visible within each cell

### 2026-04-15 - Live source split and favorites parity tuning

- Request: expose each real channel source instance separately at the top of Live (not merged by source name), while keeping `All Channels` and `Favorites` meta filters.
- Rationale: multiple HDHomeRun devices with the same source name can still differ in feed behavior, so source-instance visibility is needed for troubleshooting and comparison.
- Symptoms discovered:
  - source filters merged both HDHomeRun devices into one `HDHomeRun QUATRO` entry
  - some channels appeared as favorites in Channels UX context but were missing from Live favorites when `favorited` was absent in `/api/v1/channels`
- Solution:
  - changed source filters to use `source_name + source_id` labels (per-source-instance chips)
  - kept meta filters (`All Channels`, `Favorites`) as top-level options
  - expanded favorites detection to combine channel `favorited`, guide `Favorite` flags, and membership in `/dvr/guide/channels?source=favorites`
- Validation:
  - build succeeds
  - source chips now expose each real source instance separately
  - custom channels in the server favorites source can now be treated as favorites even when explicit flags are missing

### 2026-04-15 - VS Code build-task workflow approximation

- Request: approximate a Visual Studio-style Build menu experience in VS Code.
- Rationale: VS Code does not expose the same top-level Build menu model as Visual Studio, but default build tasks provide equivalent day-to-day behavior.
- Symptoms discovered:
  - F5 launch worked, but there was no obvious build-menu-style action
- Solution:
  - marked `WinChannels: Build` as the default build task in `.vscode/tasks.json`
  - this enables `Terminal -> Run Build Task...` and `Ctrl+Shift+B` for one-step builds
- Validation:
  - build task remains `npm run build` and continues to execute successfully

### 2026-04-15 - VS Code F5 launch configuration

- Request: make F5 start this project reliably from VS Code Run and Debug.
- Rationale: running through helper scripts worked, but F5 had no workspace launch configuration to invoke the app.
- Symptoms discovered:
  - pressing F5 did not start WinChannels debugging workflow
- Solution:
  - added `.vscode/launch.json` with a `node-terminal` launch profile that runs `npm run tauri dev`
  - added `.vscode/tasks.json` with named dev/build tasks for consistency
- Validation:
  - configuration files are present and valid JSON; project build remains successful

### 2026-04-15 - Convenience scripts for common commands

- Request: add root-level `run.cmd` and `build.cmd` wrappers for the common npm commands.
- Rationale: the full npm commands were easy to forget during routine local development.
- Symptoms discovered:
  - repeated need to recall or retype the exact dev and build commands
- Solution:
  - added `run.cmd` to call `npm run tauri dev`
  - added `build.cmd` to call `npm run build`
- Validation:
  - executed the build helper successfully

### 2026-04-15 - Live TV: source filters, dedupe, playback, logos

- Request: add a Live TV view with a list-style channel browser, sorting, filtering, and click-to-play behavior.
- Rationale: a list matched the existing TV Shows navigation model better than a dense guide grid and was sufficient for initial live playback support.
- Symptoms discovered:
  - initial list rows were inert because they had no play behavior
  - early filter rendering behaved incorrectly when duplicate channels were present
  - guessed live playback endpoints produced `manifestLoadError` 404s and `levelLoadError` 500s on some channels
  - custom 9000+ channels had no `logo_url` in the API even though Channels DVR web showed logos
- Solution:
  - added a Live page with channel sorting and filtering
  - changed source menus to use unique `source_name` values only
  - deduped the `All Channels` view while preserving source-specific filtering
  - resolved live playback against Channels DVR live HLS endpoints that match web playback behavior
  - centralized channel logo fallback logic using `station_id -> /tmsimg/assets/...`
  - added explicit list scrolling and kept duplicate-aware playback support
- Validation:
  - production build passes
  - live playback works with the verified `/devices/ANY/channels/{number}/hls` endpoint pattern
  - custom channel logos can be resolved from `station_id` fallback

### 2026-04-14 - TV and movie browsing UX refinement

- Request: make TV Shows and Movies behavior more consistent with Recent Recordings, then refine TV detail layout further.
- Rationale: the previous flows were inconsistent and exposed too much raw metadata in the TV detail view.
- Symptoms discovered:
  - TV details showed raw API output that was noisy and hard to scan
  - movie and TV navigation patterns differed more than necessary
- Solution:
  - reworked TV show list/detail flow to use artwork, summary, episode grid, and metadata popup
  - reworked movie browsing into a cleaner detail-first flow with back navigation
  - renamed Library to Videos for clearer navigation
- Validation:
  - UX changes were reviewed interactively and accepted during the session

### 2026-04-14 - Versioning, About page, and release wiring

- Request: surface version `1.0` in-app and make release packaging reflect it.
- Rationale: release builds and in-app UI needed a single visible version source for shipping and support.
- Solution:
  - bumped app, Tauri, and Rust package versions
  - added compile-time version constants and About section in Settings
  - ensured release workflow could publish tagged builds
- Validation:
  - tagged releases were created and pushed successfully

### 2026-04-14 - Playback quality investigation and remux preference

- Request: investigate blocky playback compared with Channels DVR web playback.
- Rationale: WinChannels should not force a visibly worse transcoding path than the native web client when the DVR can serve a better stream.
- Symptoms discovered:
  - DVR logs showed WinChannels requests triggering `h264_vaapi` while the web UI often used `remux`
  - HLS level selection was not reliably choosing the best variant
- Solution:
  - used absolute HLS URLs in Tauri contexts and routed playback through the Tauri HLS loader in dev and prod
  - added browser-like headers in the loader
  - added remux-preferred manifest requests with fallback to default manifests on load failure
  - switched level choice to highest bitrate rather than index order
  - added optional diagnostics and playback report capture
- Validation:
  - user confirmed playback quality improved and remux path activation was visible in DVR behavior

### 2026-04-14 - Multi-server support and connection diagnostics

- Request: support multiple DVR servers, allow switching in the sidebar, and test each configured server.
- Rationale: the app needed to work across several DVRs without editing config or restarting the app.
- Symptoms discovered:
  - connection tests initially used stale server state until settings were saved
  - server changes required restart-like behavior without an explicit refetch trigger
- Solution:
  - added persisted server table config with active-server selection
  - added sidebar dropdown for server choice
  - added server-change versioning to trigger refetch across pages
  - changed test flow to save first and then test all configured servers with per-server output
- Validation:
  - user reported all configured servers tested successfully

### 2026-04-14 - Tauri scope fix for non-default DVR ports

- Request: allow DVR access on ports other than `8089`.
- Rationale: the Tauri HTTP allow-list was too narrow and blocked legitimate DVR hosts on alternate ports.
- Symptoms discovered:
  - requests succeeded on `:8089` but failed on another DVR port due to scope restrictions
- Solution:
  - updated Tauri capability URL patterns to allow host + any port for HTTP and HTTPS
- Validation:
  - alternate-port DVR requests became reachable after the capability change