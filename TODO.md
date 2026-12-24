# Tempest (1981 Atari Arcade — Rust) — Development TODO & Roadmap

Living checklist tracking completed milestones and remaining work to turn this faithful 1981 Atari arcade recreation into a complete, polished home-computer game for **macOS, Windows, and Linux**, with first-class support for the **FightBox R5 USB Arcade Spinner Controller** (Arduino Pro Micro + Omron E6B2-CWZ6C optical encoder + Sanwa buttons).

Architecture & library stack intentionally mirror sibling projects `tempest2k`, `loderunner`, and `bdc` (`winit 0.30` + `softbuffer 0.4` + `cpal 0.15`).

---

## Phase 1 — Core 1981 Arcade Recreation (Completed)
- [x] Project scaffold (`edition = "2024"`, `winit 0.30`, `softbuffer 0.4`, `cpal 0.15`, stripped release builds, `.gitignore` excluding `reference/`).
- [x] 540×720 vertical 3:4 Color Quadrascan XY CRT software renderer (`src/video.rs`): additive Xiaolin Wu anti-aliased beams, CRT phosphor bloom (`G`), Ed Logg's Atari vector font (`ANVGAN.MAC`), and Dave Theurer's 3D rainbow zooming `TEMPEST` logo (`ALVROM.MAC:VORLIT`).
- [x] All 16 authentic arcade wells (`src/webs.rs`) transcribed verbatim from `ALDIS2.MAC` (`NEWLIX`/`NEWLIZ`/`WELSEQ`/`HOLEYL`/`HOLEZL`/`HOLZAD`/`HOLRAP`), exact Mathbox 3D perspective projection, all 6 wave color schemes (Blue, Red, Yellow, Turquoise, Waves 65–80 Black/Invisible, Green), and original vector models (8-pose walking Claw, Flippers, 3 Tanker types, Spikers, Fuseballs, 5-frame Pulsars, shots, explosions).
- [x] Authentic Dual-POKEY sound synthesizer over `cpal` (`src/audio.rs`) executing the exact 4-byte sequence tables from `ALSOUN.MAC` at 250 Hz IRQ cadence (square + 4/5/17-bit LFSR noise), mute toggle (`M`), and graceful silent fallback.
- [x] Full arcade gameplay state machine (`src/game.rs`): Attract cycle (Shrinking Rainbow Box → Zooming Logo → High Scores → Live AI Demo), Skill-Step `RATE YOURSELF` wave selector with 3D mini-well previews and starting bonuses, 1P & 2P alternating play, 99-wave `CONTOUR` difficulty curve, Flipper tumbling & rim capture, Tanker splitting, Spikers & lethal Hyperspace Tube Warp (`AVOID SPIKES`), Fuseballs (`250`/`500`/`750` popups), Pulsars electrifying lanes, 2-stage Superzapper, and 3-letter High Score initial entry.
- [x] Cross-platform persistent high scores & unlocked wave tracking (`src/highscores.rs`) with authentic 1981 ROM default initials (`DJE`, `SED`, `RRR`, `HPM`, `TFD`, `LDS`, `PJM`, `HEB`).
- [x] Initial keyboard + raw HID mouse/spinner hook (`src/input.rs`, `R` toggle, `[` / `]` sensitivity) and headless screenshot verification (`--screenshot`, `--screenshot-title`, `--screenshot-select`).
- [x] Cross-platform build/install scripts (`tools/install.sh`, `tools/install.ps1`, `tools/make_mac_app.sh`).

---

## Phase 2 — Home-Computer UI, Options Menu & Arcade DIP Switches (Completed)
Since original Tempest stored cabinet settings on physical PCB DIP switches and ran unattended in a coin-op cabinet, this phase brings every option into a clean, vector-styled home-computer UI:

- [x] **In-Game Options & Pause Menu (`O` / `Tab` from Title or `Esc` during play):**
  - [x] Navigate via keyboard arrows/WASD and Enter/Fire; preserves your current game when opened mid-run (`RESUME GAME` / `QUIT TO TITLE`).
  - [x] Clean Quadrascan vector-font menu layout native to Tempest.
- [x] **Arcade DIP-Switch Settings Exposed in UI (`ALWELG.MAC`):**
  - [x] **Difficulty**: `EASY` / `MEDIUM` (default) / `HARD` — faithfully wired to `ALWELG.MAC:470-518` (scales enemy speeds ±1/8, enemy shot cap, Hard-mode +1/8 wave density and firing Pulsars).
  - [x] **Starting Lives**: `2`, `3` (default), `4`, or `5` claws per game.
  - [x] **Bonus Life Interval**: `10,000`, `20,000` (default), `30,000`, `40,000`, `50,000`, `60,000`, `70,000`, or `NONE`.
  - [x] **Starting Level Unlock**: `PROGRESSION` (unlock waves as you beat them, like arcade EAROM) vs. `ALL OPEN` (home practice mode — pick any of the 28 Skill-Step starting waves immediately!).
- [x] **Display & Audio Comfort Options:**
  - [x] **Window / Fullscreen toggle (`F11` / `Alt+Enter` / Options menu)** with clean aspect-preserving pillarbox scaling on widescreen monitors.
  - [x] **CRT Visual Presets**: Phosphor Glow (`ON` / `OFF`) and Beam Brightness (`LOW` / `NORMAL` / `HIGH`).
  - [x] **Audio Volume Slider** (`0%–100%`) + Mute toggle (`M`) in addition to the quick hotkey.
- [x] **Persistent Settings File (`src/settings.rs`):**
  - [x] Save and load all DIP, display, audio, keybind, and spinner preferences in the OS user data directory (`~/.local/share/tempest/settings.txt`, `~/Library/Application Support/tempest/settings.txt`, `%APPDATA%\tempest\settings.txt`).
  - [x] Option in UI to **Reset High Scores** (two-press confirm) and **Reset Defaults**.

---

## Phase 3 — FightBox R5 USB Arcade Spinner & Custom Input Support (Completed)
Tailored specifically for the **FightBox R5** (Arduino Pro Micro HID `2341:8037`: USB mouse X-axis for the Omron E6B2-CWZ6C optical encoder + 10-button USB joystick for the Sanwa push buttons `b0, b1, b2, b3, b8, b9`), as well as any other USB spinner or mouse:

- [x] **Zero-Dependency Cross-Platform USB Joystick Driver (`src/gamepad.rs`)**:
  - [x] Linux `/dev/input/js0..js7` non-blocking hot-plug poller with `JSIOCGNAME` device detection.
  - [x] Windows `winmm.dll` `joyGetPosEx` and macOS `IOKit` `IOHIDManager` USB joystick/gamepad button backends.
  - [x] Out-of-the-box FightBox R5 button defaults (`b0`/`b2` Fire, `b1`/`b3` Superzapper/Back, `b8` Start 1P/Pause, `b9` Options) + auto-enabling Spinner Mode when starting from the FightBox R5.
- [x] **Dedicated Spinner Calibration & Test Screen (accessible from Options menu):**
  - [x] **Live Raw Telemetry Readout & 16-Lane Test Circle**: displays live `DX`/`DY` HID delta counts, accumulated pulse totals, connected pad name (`ARDUINO LLC ARDUINO MICRO`), live `[B0] [B1] [B2] [B3] [B8] [B9]` button indicators, and a live 16-lane Tempest circle with yellow claw.
  - [x] **One-Turn Auto-Calibration Wizard**: "Spin knob 1 full turn clockwise, then press Fire" → measures exact counts-per-revolution (supporting Omron E6B2-CWZ6C's 600–2400 counts/rev down to `0.0005` lanes/count!), auto-detects active axis when in `AUTO`, auto-detects CW direction invert, and maps 1 turn = 16 lanes.
  - [x] **Spinner Axis Selector**: `X-AXIS` (default), `Y-AXIS`, or `AUTO`.
  - [x] **Direction Invert Toggle**: flip CW/CCW direction with one press (persisted in `settings.txt`).
  - [x] **Spinner Mode**: `SPINNER (R5)` (always on, auto-grabs cursor during gameplay), `HYBRID (R)`, or `KEYBOARD ONLY`.
- [x] **Interactive Control & Button Remapper (`BUTTON REMAPPING` in Options):**
  - [x] Bind **Fire**, **Superzapper**, **Start 1P**, **Start 2P**, and **Pause** by pressing any FightBox R5 Sanwa button (`PAD B0..B9`), keyboard key, or mouse button (persisted in `settings.txt`, plus `CLEAR CUSTOM BINDS`).

---

## Phase 4 — 1981 Arcade Micro-Fidelity Polish (Completed)
- [x] **Flipper Rim Capture Panic Shot**: allow firing a last-chance shot (in addition to Superzapper) while a Flipper is dragging the claw down the lane, matching original `ALWELG.MAC`.
- [x] **Authentic Fuseball Rail Vulnerability Rule**: toggleable in Options (`FORGIVING` vs. `CLASSIC 1981`) for the original rule where Fuseballs centered on a rail junction are invulnerable unless stepping across a rung or at the rim.
- [x] **Wave 99+ Endurance Randomizer**: past wave 98, randomize wells & wave parameters per `ALDIS2.MAC:LVLWEL` & `ALWELG.MAC:CONTOUR`.
- [x] **Atari Self-Test / Diagnostic Screen (Options → `ATARI SELF-TEST`)**: faithful Quadrascan color intensity bars (`INTEST`), crosshatch (`HATCH`), checkerboard (`CHEKER`) from `ALVROM.MAC`, plus interactive 13-sound Dual-POKEY audio test.
- [x] **2-Player Cocktail Mode Toggle**: optional 180° rotation for Player 2 (`COCFLI`) in Options for tabletop setups.

---

## Phase 5 — Cross-Platform Packaging & Bonus Content (Completed)
- [x] **App Icons & Desktop Integration (parity with `loderunner` & `bdc`)**:
  - [x] Vector-rendered Tempest icon assets (`packaging/icon.png` 512×512, `packaging/icon.ico` multi-size Windows icon).
  - [x] `packaging/linux/io.github.jwindberg.Tempest.desktop` and `packaging/macos/Info.plist`.
  - [x] Full cross-platform installers: `tools/install.sh`, `tools/install.ps1`, `tools/install_desktop.sh`, `tools/install_desktop.ps1`, and `tools/make_mac_app.sh` (with universal macOS binary support, `.icns` generation, and codesigning).
- [x] **Optional Bonus Mode — `tempest_fun` 32-Well Pack**:
  - [x] Toggleable in Options (`WELL PACK: CLASSIC 16` / `EXPANDED 32`, persisted in `settings.txt`, or `--expanded` CLI flag), extracted from `reference/tempest_fun` (`origin/tempest_2k`) into `src/expanded_webs.rs`, complete with between-wave inspiring messages (`EXCELLENT!`, `OUTSTANDING!`, `GREAT!`, `FANTASTIC!`, `YAKTASTIC!`).
