# egui on Muffin OS

This file describes the egui port. All paths are relative to the repository root.

The base decisions are:

- egui runs as a compositor client.
- egui draws through virgl with `userspace/libs/gfx`. The port does not use wgpu, glow, Mesa or a CPU rasterizer.
- Third-party crates come from crate_universe, in the `@user_crates` set. The kernel uses the separate `@kernel_crates` set.

## 1. Summary

egui 0.37.0 builds for `//platforms:x86_64-unknown-muffin` and shows interactive windows in the compositor. The terminal (`userspace/shell`), the settings application, the gallery, and the system clients use egui for their UI. The compositor draws the window frames with egui. The demo `userspace/egui-demo` is only on test disks. Section 3.13 describes the session of the main disk.

The egui code is in the crate `userspace/libs/egui_muffin`. The crate has a surface part, an input part and a painter part. The painter draws with virgl primitives in `gfx`. The compositor reads the input devices and selects the surfaces that get the input events. A surface is a window, a layer surface of the system, for example the menu bar, or a popup, for example a menu. An app gets its events from the compositor socket and does not open `/dev/input/eventN`.

```mermaid
flowchart LR
    app["egui app (terminal, menu bar, ...)"] --> window
    app --> painter
    subgraph egui_muffin["userspace/libs/egui_muffin"]
        window["surface (window, layer surface, or popup)"]
        input["input"]
        painter["painter"]
    end
    painter --> gfx["gfx virtio backend"]
    window --> gfx
    gfx --> render0["/dev/render0"]
    window -- "requests" --> sock["compositor socket /var/run/compositor.sock"]
    sock -- "events" --> window
    window -- "seat events" --> input
    sock <--> comp["compositor"]
    render0 -. "shared window texture" .-> comp
    comp --> gpu0["/dev/gpu0"]
    evdev["/dev/input/eventN"] --> libinput["userspace/libs/input"]
    libinput --> comp
```

The frame flow is as follows:

1. `Window::open` sends `OpenWindow` with the title, the application id, the icon name, and the cause (`userspace/libs/egui_muffin/src/window.rs`). `LayerSurface::open` sends `OpenLayerSurface` (`layer.rs`). The compositor decides the size and the position and sends them with `Configure`.
2. The surface sends `NewBuffer`, receives the fd of a texture of that size, and imports the fd on its own `/dev/render0` device with `import_texture_fd`.
3. The painter draws the egui meshes into the texture through virgl (`userspace/libs/egui_muffin/src/painter.rs`).
4. `Surface::present` sends `Damage` and `Finish{fence}`. The compositor draws the changed part of the screen again from its visible surfaces. For a window or a visible layer surface, it responds after the frame is on the screen. The frame of a hidden layer surface appears only after `Show`.
5. When a new `Configure` changes the size, the app gets a new texture and draws its next frame in the new size. The old texture of a visible surface stays on the screen until that frame is complete.
6. The `Finish` round trip sets the rate of the frames. The app waits for an event of the compositor or for the egui repaint time and uses no CPU when it is idle (`frame_loop.rs`).

## 2. Tests and results

### 2.1 Tests

| Test | Kind | What it proves |
|---|---|---|
| `//tests:egui_smoke` | QEMU | egui 0.37.0 builds for muffin and runs one frame: 1 mesh, 184 vertices, 504 indices, one `Managed(0)` 2048x32 font texture. |
| `//tests:gfx_egui_probe` | QEMU | The virgl commands work on the host virglrenderer. The probe reads back 11 pixels per frame in 5 frames. The frames check texture, `Unorm8x4` color, blend, scissor and indexed draw. The indexed draw has first index 3 and base vertex 2. The frames also check partial upload, linear sampler, release and `DESTROY_OBJECT`. It prints 57 `ok` lines. |
| `//tests:egui_demo` | QEMU | It checks the full client: window, painter, input mapping, click, checkbox, wheel, typed text, Esc, the cursor shape above the text field and a VNC screenshot. |
| `//tests:shell` | QEMU | The egui shell runs commands that the test types, shows the output and powers off with `poweroff`. The test also takes a VNC screenshot. |
| `//userspace/libs/gfx:test`, `//userspace/libs/gfx:doc_test` | host | It checks the dword layout of each virgl command. |
| `//kernel/abi:test` | host | It checks the `IoctlRequest::ALL` round trip, which includes `GpuRelease`. |
| `//userspace/libs/egui_muffin:test` | host | It checks the mapping of the seat events (with the clipboard keys and the frame ends), the pointer events that wait while the surface moves, the `progress` cursor, the keys that a closed menu gives to its parent, and the mesh conversions. |
| `//userspace/shell:core_test` | host | It checks the shell command parser, the path resolution and `tree`. |
| `//userspace/shell:app_test` | host | It checks the window of the terminal: the output, the command line, the selection, the keys, the menus, and the colors. |
| `//tests/system:boot` | QEMU | It boots the main disk until the compositor and each system client are ready. It then looks for the menu bar and the pattern of the desktop on the screen. |
| `//tests/system:session` | QEMU | A user works in the full session of the main disk. The test starts the terminal, the gallery, and the settings application with the launcher, and moves the focus and a window with the keyboard. It uses a notification and the shortcut sheet, and selects the dark theme. It compares each screenshot with `muffin_theme`. |
| `//tests/ui/terminal:terminal` | QEMU | It uses the terminal beside a second window in the light theme, in the dark theme, and at a scale of 150 %. It types commands, selects text with the mouse, and uses the clipboard. |
| `//tests/support:test` | host | It checks the CRC-32 of the VNC PNG encoder. |
| `//tests/ui/compositor_scene:compositor_scene` | QEMU | It shows two windows side by side. After a client ends and after a client destroys its window, it checks each pixel of the screen, except the pixel below the pointer and the title bars. |
| `//tests/ui/compositor_scene:composition` | QEMU | It draws a scene with layers and an opacity on `/dev/render0` and checks pixels of the picture. |
| `//tests/ui/compositor_input:compositor_input` | QEMU | It has two egui windows side by side. It checks that text goes only to the focused window, that a press moves the focus, and that pointer positions are relative to the window. It also checks `Super`, a drag out of the window, `ConfigChanged`, and the focus after a window closes. |
| `//tests/ui/compositor_input:unread_events` | QEMU | A client that does not read its events does not stop the other clients. The compositor ends its connection. |
| `//tests/ui/window_management:window_management` | QEMU | It opens three windows and compares each place with the dwindle layout and the gaps. It does each shortcut for windows and workspaces, changes sizes with the keyboard, drags the two gaps, and checks the `resize` shapes of the cursor. A program then opens a window by itself and a window for the user. At the end, a program closes its window while a program that it started still runs. |
| `//tests/ui/window_frame:window_frame` | QEMU | It compares the places and the colors of the frame with the theme in the light theme, in the dark theme, and at a scale of 150 %. It uses the close button and its tooltip, the drag of a title bar, and the double press. It opens a menu, a launcher, a client with a slow start, and a client that does not answer. |
| `//tests/ui/window_management:overlays` | QEMU | A shortcut for the windows hides the launcher, closes a menu, and takes the keyboard from the bar. A press outside a menu starts no drag. A window covers the full screen and the bar. A new window takes the keyboard from the bar and closes a menu. |
| `//tests/ui/window_management:settings` | QEMU | The settings change to the dark theme, a scale of 150 %, and the layout `Dvorak` while two windows are open. The gaps, the desktop, the cursor, the typed text, and the shortcuts change. |
| `//tests/ui/window_management:stored_theme` | QEMU | The settings file has the dark theme before the system starts. The desktop has the color of that theme. |
| `//tests/ui/shell_state:shell_state` | QEMU | A program without a surface prints each snapshot and each change of a status value. The test opens windows, moves one to workspace 2, and closes windows on the two workspaces. A bar sends each command of the `shell` area with the exception of `ExpectWindow`, and a notification sets a status value. A window whose size changes without an input draws the new size. |
| `//tests/ui/shell_state:activation` | QEMU | The four shortcuts for the layer surfaces send `Activate`. The launcher gets the text that the user types before it appears. The menus close for the launcher and for the bar, and `Super`+`B` ends the full screen. The bar gets the keyboard again after a notification that hides. After the launcher hides to start a program, the new window gets the text that the user types before it opens. |
| `//tests/ui/shell_state:pointer_focus` | QEMU | With the setting `pointer` for the focus, a motion above a window does not take the keyboard from the bar. |
| `//tests/ui/window_events:configure` | QEMU | The only window gets the size of the screen without the gaps and the frame. A second buffer is visible only after its `Finish`. |
| `//tests/ui/window_events:resize` | QEMU | A probe takes the place of the compositor. It sends new sizes and positions to an egui window and reads each frame back. |
| `//tests/ui/window_events:paste` | QEMU | A text that one window copies is in a second window after a paste. The compositor gets the title and the commands of the window. |
| `//tests/ui/window_events:no_answer` | QEMU | The compositor finds a client that does not answer, and it sees that the client continues. |
| `//tests/ui/window_events:cursor_hidden` | QEMU | The cursor disappears at a typed character and appears again when the mouse moves. |
| `//tests/ui/cursor:cursor` | QEMU | It shows each cursor shape above a window. It checks the colors of the shape at some offsets from the pointer. |
| `//tests/ui/layer_surfaces:work_area` | QEMU | A bar with an exclusive zone appears and disappears. The window that fills the work area gets the new size each time. |
| `//tests/ui/layer_surfaces:overlay_keyboard` | QEMU | A visible overlay gets the typed text, and the window does not have the focus. The overlay then gets a new size. |
| `//tests/ui/layer_surfaces:overlay_hidden` | QEMU | The window has the focus again after Esc and after a press outside the overlay. The window does not get that press. |
| `//tests/ui/layer_surfaces:overlays` | QEMU | The launcher takes the place of the shortcut sheet. The keyboard goes back to the bar and then to the window. |
| `//tests/ui/layer_surfaces:fade` | QEMU | A notification appears with a fade of 80 ms. It takes the keyboard only after an activation, and the activation ends when it hides. |
| `//tests/ui/wait_for_layers:wait_for_layers` | QEMU | An event that arrives during a request of a layer surface ends the wait of `wait_for_layers`. |
| `//tests/ui/compositor_popups:outside` | QEMU | A menu opens at a press and has the keyboard. It moves to a new place that its client asks for. A press outside closes it, and the window does not get that press. |
| `//tests/ui/compositor_popups:edge` | QEMU | A menu of a control in the bottom-right corner is above the control and at the right screen edge. Its child menu is at the left. |
| `//tests/ui/compositor_popups:child` | QEMU | Each Esc closes one level of a menu with a child menu. A press in the parent menu closes no menu, and a press outside closes the two. |
| `//tests/ui/compositor_popups:tooltip` | QEMU | The window gets the keys, and it gets a press at the place of a tooltip. |
| `//tests/ui/compositor_popups:on_bar` | QEMU | A menu extends out of a bar. It closes at Esc, when the bar hides, and when the client of the bar ends. Each time, the window has the keyboard again. A tooltip on a hidden bar closes immediately. |
| `//tests/ui/compositor_popups:on_launcher` | QEMU | A menu has the keyboard before the launcher. A press in the menu does not hide the launcher, and a press outside the two closes the menu and hides the launcher. |
| `//userspace/compositor:popups_test` | host | It checks the place of a popup, the popup that has the keyboard, and the popups that close together. |
| `//userspace/compositor:layers_test` | host | It checks the place of a layer surface, the work area, the longest fade, and the surface that gets an activation. It also checks that the launcher and the shortcut sheet hide each other. |
| `//userspace/compositor:heartbeat_test` | host | It checks that a client gets the flag `no answer` 2 seconds after a `Ping` that it does not answer. |
| `//userspace/compositor:seat_test` | host | It checks the rules for the pointer focus, the keyboard focus of windows, layer surfaces and popups, the keys that are down, the keys that wait for a surface, the presses on a frame, and the hidden cursor. |
| `//userspace/compositor:wm_test` | host | It checks how the compositor reads the settings and the theme, and which sizes and colors it takes from them. It also checks the key of each system shortcut, the size change mode, the drag of a gap and of a title bar, the double press, the close button, and the focus below the pointer. |
| `//userspace/compositor:frame_test` | host | It checks the colors, the places, and the texts of a frame, the division of a tile, and the time of the tooltip. |
| `//userspace/compositor:shell_test` | host | It checks the snapshot of the windows and the workspaces, and which change of the snapshot and of a status value a subscriber gets. |
| `//userspace/compositor:scene_test`, `//userspace/compositor:cursor_test` | host | They check the order, the changes, and the fade of the surfaces, and the pixels and the position of the cursor sprite. |
| `//userspace/libs/compositor-protocol:test` | host | It checks the message frames, the sequence of the events around a response, the events that a client drops, and the longest clipboard text. |
| `//tests:compositor`, `//tests:gpu_nodes`, `//tests:input_nodes` | QEMU | It checks that the compositor, the GPU nodes and the input nodes work with the gfx and kernel code of the port. |

Both `gfx_egui_probe` and `egui_smoke` are permanent tests. The probe is the only check of the virgl commands against the host. `egui_smoke` is the smallest check that egui builds and runs.

### 2.2 Frame times

In the two tables, `total` is `run_ui` + tessellate + paint + present. The host is a KVM host. The binary sizes are from the time of the measurement, and section 4.3 gives the current sizes.

`egui-demo` prints frames 1-10 and then every 10th frame:

| Build | Binary size | Frame 1 | Steady frames |
|---|---|---|---|
| fastbuild | 140 MB | 351 ms (run 305 ms, paint 39 ms). The font atlas upload is most of the paint time. | 4.5-8 ms (run 1.3-3 ms, tessellate 0.4-0.9 ms, paint 1.2-2.0 ms, present 1.5-3.0 ms); peak 9.8 ms |
| `-c opt` | 6.6 MB | 65 ms (run 24 ms, paint 39 ms) | 1.4-2.0 ms (run 0.08-0.2 ms, tessellate 0.03-0.06 ms, paint 0.46-0.66 ms, present 0.76-1.3 ms); one 4.0 ms peak |

The next table is from an earlier shell, which had a bottom panel for its prompt and a fastbuild binary. That shell printed frame 1 and each frame that ran a command, and `run` includes the command itself. The current terminal prints no frame times.

| Frame | Content | total | run | tessellate | paint | present |
|---|---|---|---|---|---|---|
| 1 | The first frame uploads the font atlas. | 302.8 ms | 238.4 ms | 3.3 ms | 57.0 ms | 4.0 ms |
| 3 | `echo hello world` | 63.6 ms | 59.5 ms | 0.3 ms | 1.2 ms | 2.5 ms |
| 5-9 | `cd`, `ls`, `foo` | 13.1-33.6 ms | 8.6-29.5 ms | 0.4-0.8 ms | 1.3-1.7 ms | 2.3-2.5 ms |
| 10 | `tree /bin` | 43.0 ms | 39.0 ms | 0.5 ms | 1.4 ms | 2.1 ms |

The fastbuild is fast enough for interaction. These disks with egui programs have `opt` binaries: `//muffinos:disk`, `//muffinos:disk_probe`, the egui test disks, and the disks of the `ui_test` macro. Section 4.3 gives the exception.

### 2.3 Screenshots

`//tests:egui_demo` writes `egui-demo.png` and `//tests:shell` writes `shell.png` to `bazel-testlogs/tests/<test>/test.outputs/`.

The demo screenshot is 800x600. It shows the 792x592 window at (4,4) on a screen with the color `desktop`. The window has the dark, opaque egui panel. The panel has a heading, a label, the button "Clicked 1 times" and a ticked checkbox. It also has a slider, a text field with "hi", and a scroll area with rows 7-16 after the wheel. The text is sharp and anti-aliased. The colors are correct, with no R/B swap. The scroll area clips correctly, so the scissor has no y-flip error.

The tile of the terminal is also 792x592 at (4,4). The window has a frame, a menu row, and the output with the command line at its end.

Both tests check that the gap at the corner of the window has the color of the background that the compositor prints, and that the window has `vnc::MIN_WINDOW_COLOURS` or more colors (`tests/support/src/vnc.rs`).

`//tests/system:session` writes its pictures to `bazel-testlogs/tests/system/session/test.outputs/`.

## 3. Components

### 3.1 crate_universe `@user_crates` set

#### Why egui needs a separate set

`CONTRIBUTING.md` ("Updating External Crates") gives the general rule for the two crate sets. For egui, the conflict is as follows. egui needs `itertools 0.15` with the default `use_std`, which turns on `either/use_std`. egui also needs `log` with `std`. The no_std kernel uses `either` (through `itertools 0.14` in `kernel/boot`) and `log` (through `acpi` and `virtio-drivers`). In one set, `either` fails for `x86_64-unknown-none` with `error[E0463]: can't find crate for std`.

#### The `parking_lot_core` libc gap

The muffin target spec has `target-family = ["unix"]` (`bazel/toolchains/spec.bzl`), so `parking_lot_core 0.9.12` selects the pthread parker. Without the libc edge, the build fails with `error[E0432]: unresolved import libc`. The `crate.annotation_select` on `parking_lot_core` in `MODULE.bazel` adds the edge, and its comment tells why the edge is missing.

#### Files

`MODULE.bazel` has the `egui` spec (`default_features = False`, `features = ["default_fonts"]`, `repositories = ["user_crates"]`), the `parking_lot_core` annotation and `crate.from_specs(name = "user_crates", ...)`. `CONTRIBUTING.md` tells how to repin the lock files.

#### Limits

- Do not use `@user_crates` in host tools that need `parking_lot_core` with the muffin libc.
- egui 0.37.0 needs Rust 1.95 or later. The pinned nightly builds it.
- epaint 0.37 has hard dependencies on `vello_cpu`, `skrifa`, `harfrust` and `accesskit`. These add to the binary size.

### 3.2 gfx virgl primitives and the `GpuRelease` ioctl

#### gfx

`userspace/libs/gfx` has `AttributeFormat::Unorm8x4`, `BlendMode { Replace, PremultipliedAlpha }`, the `PipelineDesc` fields `blend` and `scissor`, index buffers, constants, sampler views, sampler states and `draw_indexed`. The egui shaders are `EGUI_VERTEX` and `EGUI_FRAGMENT` in `backend/virtio/tgsi.rs`, with `EGUI_STRIDE = 20`. The software backend rejects `PremultipliedAlpha`, `scissor: true` and `Unorm8x4` with `GfxError::UnsupportedState`.

#### Kernel

`IoctlRequest::GpuRelease = 11` (`kernel/abi/src/ioctl.rs`) releases one GPU resource before its context closes. `GpuDevice::release_import` rejects the resource on the display with `GpuError::Shown`, and the ioctl returns `EBUSY`. `Drop` of `VirtioBuffer` and `VirtioTexture` calls `VirtioDevice::release` and ignores the error.

#### Virgl command numbers

`enum virgl_context_cmd` has `RESOURCE_INLINE_WRITE` at 9 and `RESOURCE_COPY_REGION` at 17. The command name table in `vrend_debug.c` of virglrenderer 1.3.0 confirms these values:

| Command | Value |
|---|---|
| `VIRGL_CCMD_DESTROY_OBJECT` | 3 |
| `VIRGL_CCMD_SET_SAMPLER_VIEWS` | 10 |
| `VIRGL_CCMD_SET_INDEX_BUFFER` | 11 |
| `VIRGL_CCMD_SET_CONSTANT_BUFFER` | 12 |
| `VIRGL_CCMD_SET_SCISSOR_STATE` | 15 |
| `VIRGL_CCMD_BIND_SAMPLER_STATES` | 18 |
| `VIRGL_OBJECT_SAMPLER_VIEW` | 6 |
| `VIRGL_OBJECT_SAMPLER_STATE` | 7 |

A wrong number gives a context error, for example `context 1 failed to dispatch SET_INDEX_BUFFER: 22`. A context error stops all later commands and read-backs, so all pixels read back as `0x00000000`.

#### Indexed-draw start

The probe draws with `FIRST_INDEX = 3` and gets the correct pixels. `Stream::set_index_buffer` in `backend/virtio/encode.rs` tells how the encoder sets the first index.

#### Release behavior

A second `release` of the same resource returns `Err(Device(EINVAL))`. A `transfer` on a released resource also returns `Err(Device(EINVAL))`. A sampler view keeps a reference to the host texture after the release, so a draw with the view still works (probe frame 4). `release` destroys a resource only when no context uses it.

#### Other facts that the probe proves

- A buffer with only `VIRGL_BIND_VERTEX_BUFFER` works as an index buffer.
- `set_scissor` takes target pixels with row 0 at the top. No y flip is necessary.
- vrend accepts `DCL SAMP[0]`, `DCL SVIEW[0], 2D, FLOAT`, `DCL CONST[0]`, `RCP` and `TEX … 2D`.
- `CONST[0].xy` is the screen size in points, not the reciprocal, because the shader uses `RCP`.
- The scissor state stays set across submits. A pipeline with `scissor: false` ignores it. `clear` ignores the scissor.

`Drop` of `VirtioQueue` destroys the surface object of its target. Without this, the surface keeps the host copy of each old window texture after a resize.

#### Limits

- A virgl context error does not fail the `write`. A bad command can draw nothing without an error. Only the QEMU probe checks the host behavior. The gfx unit tests check the dword layout against the encoder.
- `shown` holds only the last scanout resource. With more than one scanout, the guard probably needs one entry for each scanout. No test checks this case.

### 3.3 The `egui_muffin` crate

#### API

The API is `App::open()`, `App::open_with(options)` and `App::next_frame(ui)`. `WindowOptions` has the title, the application id, and the icon name. It has no size, because the windows fill the workspace. `App::open` uses the name of the program as the title and the id. `App::window_rect()` gives the size and the position that the compositor decided. The compositor can change them before each frame. Thus an app that needs the current values reads them again after the frame.

`App::open_for_input(options, serial)` opens a window as the answer to an input of the user, and `App::last_input_serial()` of the window that got the input gives the serial. Section 3.12 tells the difference from `App::open_with`.

`App::set_title(title, has_unsaved_changes)` and `App::set_commands(commands)` give the window data to the compositor. They send only a change. `App::set_full_screen(is_full_screen)` starts or ends the full screen of the window.

The cursor gets the shape that agrees with the cursor icon of egui. `request_progress_cursor(ctx)` asks for the shape `progress` for one frame.

`App::close_requested()` tells that the user wants to close the window, for example with `Super`+`Q`. The window stays open until the app ends or drops its `App`. `App::take_requested_command_id()` gives the id of a command that the user started in a system client. `App::take_config_changed()` tells that a program sent `NotifyConfigChanged` after it stored settings or a theme. `App::activate_role(role, activation)` calls a layer surface, for example the shortcut sheet.

`LayerApp` runs the same event loop for a layer surface. Section 3.8 describes it.

`LayerApp::subscribe_to_shell()` gives the state of the windows and the workspaces, and `ShellClient` sends commands for them. Section 3.10 describes the two.

`Popup::show(ctx, contents)` shows a menu or a tooltip next to a rectangle of the surface. The UI code of `App` and of `LayerApp` calls it. Section 3.9 describes it.

#### Files

The files in `userspace/libs/egui_muffin/src` are as follows:

- `window.rs` has `WindowOptions`, `screen_size_px()`, and `Window` with `open(options)`, the title, and the commands.
- `layer.rs` has `LayerSurface` with `open(options)`, `show()`, `hide()`, `set_placement(placement)` and `release_keyboard()`.
- `surface.rs` has `Surface`, the common part of `Window`, `LayerSurface` and a popup. It has `configure(event)`, `present(fence)` and `receive_events_and_answer_pings(out)`. The last one reads the events that arrived and answers each `Ping` itself. `Surface` also sends the cursor shape and the clipboard text. `present` sends `Damage` for the full surface and `Finish{fence}`. An event that arrives before the response stays in the `Connection` of `compositor_protocol` until the next `receive_events_and_answer_pings`. There is one exception: `LayerSurface::show()` drops a `Hidden` event that waits there.
- `input.rs` has `InputMapper`. `InputMapper` maps the seat events of the compositor to `egui::Event`. The compositor gives the text of a key, its character without Shift, and the modifier keys. The character without Shift selects the egui key. Thus Ctrl and the key that types `c` copy in each keyboard layout. Ctrl+C/X/V give `Copy`, `Cut` and `Paste`. `ViewportInput` puts the clipboard text of the compositor into `Paste` immediately before its frame. Esc maps to `Key::Escape` and gives no text.
- `cursor.rs` selects the cursor shape for the icon of egui.
- `mesh.rs` has the vertex layout, the RGBA to `0xAARRGGBB` conversion and the clip rectangle to scissor conversion.
- `painter.rs` has `Painter` with `MAX_TEXTURE_SIDE = 2048`. For each frame, it uploads the texture deltas. For each surface, it packs all meshes into one vertex buffer and one `u32` index buffer, and it records one `submit` with one `draw_indexed` for each mesh. After the last surface, it drains `TexturesDelta::free`, and the drop releases the GPU resources. `set_target` selects a new window texture and keeps the egui textures.
- `app.rs` has `App`, and `layer_app.rs` has `LayerApp`.
- `pending.rs` has `PendingInput`, the input events of a surface that no frame got. It has the rules for a surface that moves while they wait.
- `viewport.rs` has `ViewportInput`. It sets the focus state of egui from `Focus` and builds the `RawInput` of one surface.
- `textures.rs` collects the texture changes of all passes of a frame, in the sequence of the passes.
- `shell_view.rs` has `ShellView`, the state of the windows and the workspaces that the UI code of a layer surface reads.
- `popup.rs` has `Popup` and the list of the open popups of an app. `type_ahead.rs` selects the keys that a closed menu gives to its parent.
- `frame_loop.rs` has the loop of the two apps. When no input of an earlier wait remains, `next_frame` waits until `repaint_at` or the next event and obeys the last `Configure`. When a `Configure` moves the window or the layer surface, the loop adapts the waiting motions of the pointer after the last waiting press or release to the new place. The events up to that press or release keep their positions, and their frames get the old place. Thus a press reaches the control that the user pressed. The loop does not adapt the positions of a popup. The wait includes the events of the popups. Then `next_frame` runs the UI. After that, it tessellates, draws and presents the surface and each popup.

#### Frame end before a key, a mouse button, and the loss of the focus

A frame ends before each press or release of a key or of a mouse button, before a copy, a cut, or a paste, and before the window loses the focus. A frame with a mouse button also ends before the next motion of the pointer and before the next change of the modifier keys. The other events go into the next frame without a wait. The comments in `must_follow_frame` in `input.rs` give the reasons.

#### egui 0.37 API facts

`Drop` of `TexturesDelta` has a `debug_assert!` that checks that the painter consumes each delta, so the painter must `drain()` both `set` and `free`.

#### Idle behavior

After the start animations, the app waits without a limit. Continuous frames come only from egui animations: the scroll-bar fade, the smooth wheel scroll and the text cursor blink.

#### Limits

- The muffin sysroot has no `test` crate, so the window and the painter have no unit tests. Only the QEMU tests cover them.
- The `InputBuffer` of the compositor holds 1024 events and drops the oldest events on overflow. A lost release can keep a key or a button in the pressed state.

### 3.4 The terminal

`userspace/shell` is the terminal. It runs in the application frame of `muffin_ui` (`userspace/libs/ui/src/app/`), which gives it the menu row and the command search. One view shows the output and the command line as one text, and it draws the caret and the selection itself. Long lines wrap, and the output keeps a maximum of 1000 lines. A long command runs in steps over more than one frame, so the window can answer between two steps. The code of the window is in `userspace/shell/src/app`, and the parser and the commands are in `userspace/shell/src/core`. The two build on the host.

### 3.5 `egui-demo`

`userspace/egui-demo` opens a window that has a heading, a label, a button, a checkbox, a slider, a text field and a scroll area with 200 rows. It prints `ready`, the screen rectangle of each widget, each state change (with the window focus) and the frame times. It shows the plain egui widgets, and it is only on the disks of `//tests:egui_demo` and `//tests/ui/selftest`.

### 3.6 VNC screenshot helper

QMP `screendump` fails with virgl. With `virtio-gpu-gl` and `egl-headless` on QEMU 11.1.3, it returns `{"error":{"class":"GenericError","desc":"no surface"}}`. The probable cause is that a GL scanout has no DisplaySurface. No test checks this cause. VNC works. With `-vnc unix:<sock>`, egl-headless reads the GL frame back.

`tests/support/src/vnc.rs` has a raw-encoding RFB 3.8 client and a PNG encoder with stored deflate blocks, so the tests need no new crate. QEMU sends events such as `VNC_CONNECTED` and `RTC_CHANGE` on open QMP connections. Because of this, `Qmp::send` skips event lines.

### 3.7 How the QEMU tests end

Esc is a normal key. The compositor does not power off on Esc, and egui gets `Key::Escape`.

- `//tests:egui_demo` sends a QMP `quit` (`Qmp::quit`) after the screenshot, or after a failed step. QEMU then exits with status 0, and the harness accepts this.
- `//tests:shell` types the `poweroff` command.
- `//tests/system` and the tests in `//tests/ui` that start QEMU also send a QMP `quit`.
- In the other tests, a program of the guest powers off the machine, for example `test-init`.

The `egui_demo` test does these steps in sequence:

1. It waits for `egui-demo: ready`.
2. It moves the pointer to (0,0).
3. It clicks the button and the checkbox.
4. It turns the wheel 3 times.
5. It moves the pointer to the text field and expects the cursor shape `text`. It clicks the field, types `hi`, and moves the pointer to the button. The cursor is then the arrow again.
6. It presses Esc and expects `text_focus=false`.
7. It takes the screenshot and quits.

### 3.8 Layer surfaces

A layer surface is a part of the system that is not a window. The messages of the `layer` area are in `userspace/libs/compositor-protocol/src/layer.rs`, and the rules are in `userspace/compositor/src/layers/` and `userspace/compositor/src/seat/routing.rs`. One connection has one window, one layer surface, or one popup at most.

- `LayerOptions` has the role, the layer, the placement, the keyboard mode, and the fade time. The layer is `Background`, `Bar`, `Notification`, or `Overlay`, in the order from the bottom to the top. The windows are between `Background` and `Bar`.
- `Placement` has an anchor for each axis. The anchors are relative to the full screen or to the work area. The compositor selects a place inside them and sends it with `Configure`.
- The work area is the screen without the exclusive zones of the visible surfaces. When the work area changes, the compositor sends `Configure` to each surface that gets a new position or a new size.
- `LayerApp::next_frame_with_placement()` is for a surface whose place must agree with the contents of the frame, for example when it gets larger for new results. The UI code returns the `Placement` that the frame needs. When it is a new one, `LayerApp` sends `SetPlacement` before it presents the frame, and then runs the UI code one more time in the new place, without input events. The input that arrives between the two passes goes into the next frame. The wait for `Configure` ends with the response to a second request, because the compositor sends the event before that response. Without a `Configure`, the surface stays at its place and `LayerApp` presents the result of the first pass. When the second pass returns a new place again, the next frame starts immediately and asks for it. `LayerApp::next_frame_with_placement_if_ready()` does the same for a program with more than one layer surface.
- `LayerApp::set_placement()` is for a change outside a frame. When input of an earlier wait remains, the next frame can still have the old size.
- A new surface is hidden. After `LayerApp::show()` for a hidden surface, the next frame is complete before `LayerApp` sends `Show`. A hidden surface keeps its texture.
- A program with more than one layer surface has one `LayerApp` for each of them and waits for all of them on one thread. It calls `LayerApp::next_frame_if_ready()` or `LayerApp::next_frame_with_placement_if_ready()` for each app. Then it calls `wait_for_layers()`, which returns when an app has a frame to run or when one of the other streams of the program is readable. `LayerApp::request_frame()` makes the next frame start without a wait. The program calls it after a change that the UI code shows, for example after a message on a different stream. One `LayerApp` on each thread is not sufficient for such a program, because `LayerApp::next_frame()` waits only for the compositor and for the repaint time.
- The launcher and the shortcut sheet are never visible together. When a client shows a hidden one of them, the compositor hides the one that is visible at that time and sends `Hidden` to its client. It does the same with the launcher after a press outside. A shortcut for the windows or the workspaces hides each visible surface with the keyboard mode `Exclusive` in the same way, if no window in the full screen covers it. The activation of a visible surface with the keyboard mode `OnActivation` does this too. A press is outside the launcher when neither the launcher nor a popup on it has the pointer. No surface gets that press or its release.
- With a fade time, the opacity goes from 0 to the full value in that time. The compositor uses 100 ms for a longer time. The surface can get the pointer from the start of the fade.

An open menu has the keyboard before all other surfaces, as section 3.9 tells. Without an open menu, the keyboard goes to the first of these that is present:

1. The visible surface with the keyboard mode `Exclusive`, if no window in the full screen covers it. When there are more, the last shown one gets the keyboard.
2. The last activated surface that is visible. An `Activate` activates a surface with the keyboard mode `OnActivation`, and the earlier surfaces stay activated. Thus the bar gets the keyboard again when a notification above it hides. The activation of a surface ends when the surface hides or closes, and when a window in the full screen covers it. All activations end when a window gets a press, when the user opens a window, when the user does a shortcut for the windows or the workspaces, and when a client sends `FocusWindow`. `GoToWorkspace` ends all activations with the exception of the bar. `ReleaseKeyboard` ends only the activation of its own surface, so the visible surface that was activated before has the keyboard again. The bar is the exception. When the bar is the last activated surface on the screen, its `ReleaseKeyboard` ends all activations, so `Esc` in the bar gives the keyboard to the focused window.
3. The focused window.

The open menus close when a surface with the keyboard mode `Exclusive` appears, and when an activated surface takes the keyboard. Otherwise a menu would keep the keyboard. With the setting `pointer` for the focus, a motion above a window selects the focused window but does not end the activation. Thus a small movement of the mouse does not take the keyboard from the bar.

`ActivateRole` sends `Activate` to one surface with the given role. It has no effect when no surface has the role, or when a window in the full screen covers the surface. The event has an optional action text and an optional rectangle on the screen. The compositor does not show the surface. The client decides that.

The user can type immediately after the shortcut of the launcher, and the client needs some time for its `Show`. Thus the keys after an `Activate` for a hidden surface wait in the compositor (`WaitingKeys` in `userspace/compositor/src/seat/waiting_keys.rs`). The surface gets them after its `Show`. The keys go to the surface with the keyboard when the client sends `ReleaseKeyboard`, when the surface closes, when a different event ends its activation, or after 2 seconds. A client that does not show its hidden surface must send `ReleaseKeyboard`. Otherwise the user waits for the 2 seconds, and a surface with the mode `OnActivation` can take the keyboard at a later `Show`.

### 3.9 Popups

A popup is a surface next to a rectangle of its parent surface, for example a menu, the list of a select, or a tooltip. It can extend out of its parent. The messages of the `popup` area are in `userspace/libs/compositor-protocol/src/popup.rs`, and the rules are in `userspace/compositor/src/popups/` and `userspace/compositor/src/seat/routing.rs`.

- The parent is a window, a visible layer surface, or an open menu. A popup has its own connection. It names its parent with the `SurfaceId` that `GetSurfaceId` gives on the connection of the parent.
- A `PopupPlacement` has an anchor rectangle in the parent, a side, a gap, and a size. Above and below the anchor, the left edges align. At the left and at the right, the top edges align.
- The popup is always fully on the screen. When it does not fit on its side, it goes to the opposite side. When it does not fit there, it stays on its side and moves the smallest distance that puts it on the screen. When its parent moves, it moves too.
- A popup has the kind `Menu` or `Tooltip`. The tooltips are above the menus, and the menus are above all windows and layer surfaces.
- The screen shows one menu with a maximum of one child menu. A new menu closes each open menu that is not its parent. A menu can also have a tooltip. A new tooltip closes the older tooltip of the same parent.
- The menu that opened last has the keyboard, also before its first frame. When a child menu closes, its parent menu has the keyboard again. When the last menu closes, the keyboard goes to the surface that section 3.8 gives.
- When a menu got the press of `Up` or `Down`, the repeats go to the menu of the same surface that has the keyboard, also when a child menu opened or closed after the press. Thus a held arrow key does not stop at an item with a submenu. A press of a different key ends this. The repeats of each other key go only to the surface that got the press.
- A press outside the menus closes all of them. A press is outside when no menu has the pointer. A press in the parent menu goes to that menu and does not close the child menu.
- A tooltip takes no input. The surface below it gets the pointer.
- When the parent closes or hides, its popups close too.
- When a different window gets the focus, a menu closes if it is not on that window. Otherwise the menu would keep the keyboard. A menu also closes when the last window of the workspace closes. The two rules also apply to a menu of a layer surface.

The compositor sends `Closed` when it closes a popup. The popup does not appear again, but the client can still send requests about it. The compositor does not close a menu at Esc. The menu that has the keyboard gets the key, and its client closes the menu.

In `egui_muffin`, the UI code calls `Popup::show` in each frame in which the popup is open. A popup that the UI code does not show in a frame closes. The function returns `None` when the compositor closed the popup. The popup is a viewport of the egui context of its app, and it has its own egui pass. The style, the fonts, and the memory are the same as in the app. The UI code of a menu shows its child menu in the same way. When the UI code closes a menu, keys can arrive for the menu until the compositor removes it. The app gives these keys to the parent.

While a menu is open, the egui viewport of its parent keeps the focus that it had. Thus a window keeps its focused look below its own menu. The compositor sends `Focus` with `false` to the window, because the window gets no key.

While a button is down, the pointer stays with the surface that got the press. Thus a menu that opens at a press gets no pointer events until the release of the button. A user cannot select an item with one press, a move, and a release.

### 3.10 State and commands for the system clients

A system client, for example the menu bar, reads the state of the windows and the workspaces and changes it. The messages of the `shell` area are in `userspace/libs/compositor-protocol/src/shell.rs`. The rules are in `userspace/compositor/src/shell/` and `userspace/compositor/src/clients/shell.rs`.

- `Subscribe` gives a `ShellState` with the response. After that, the client gets each change with an event. The state has a snapshot and the status values.
- The snapshot has the workspaces that exist, with the title, the application id, and the icon name of each window. It also has the number of the active workspace, and the focused window with its commands. `Snapshot::fill_position()` gives the position of a window that fills the workspace.
- The compositor sends a new snapshot when something in it changed. All changes of one request give one snapshot. A client that reads slowly can get only the last snapshot.
- A status value is a text with a key, for example `notifications.count`. `SetStatus` sets it for all subscribers. The value goes away when the connection that set it last ends.
- `GoToWorkspace` shows a workspace. It closes the open menus and hides a visible surface with the keyboard mode `Exclusive`. It ends the activation of a notification. An activated bar keeps the keyboard if no window covers it, so the user can go to one more workspace from there.
- `FocusWindow` shows the workspace of a window and gives the keyboard to the window. It closes the same overlays, and it ends the activation of each layer surface.
- `CloseWindow` sends `CloseRequested` to the client of the window, also on a different workspace. Section 3.12 gives the exception for a client that does not answer.
- `RunCommand` (`ShellClient::run_command`) starts a command that a window gave with `SetCommands`, for example from the launcher. The client gets `CommandRequested` with the id of the command and the serial of the last input, if there is one. The request does not move the keyboard. A command that the window does not have, or that is disabled, does nothing.
- `ExpectWindow` tells that the user starts a program. A client sends it before it starts the program, and before it hides its surface for this. The next window that the user opens then gets the keys that the user types before it opens (`WaitingKeys`, as section 3.8 tells for an activation). When no window opens for 2 seconds, the surface with the keyboard gets the keys, so they are late there. A press of `Super` or of a mouse button, `FocusWindow`, `GoToWorkspace`, an activation, and a layer surface that appears and takes the keyboard end the wait earlier.
- A command with the id of a window that does not exist has no effect.

In `egui_muffin`, `LayerApp::subscribe_to_shell()` returns a `ShellView`. The UI code reads the current state with `ShellView::state()`, and each change starts a frame. `ShellClient` has its own connection. The UI code can send a command with it during a frame, so a press on a workspace cell changes the workspace at the press.

### 3.11 Input routing and keyboard focus

The compositor selects a maximum of one surface for the pointer and a maximum of one surface for the keyboard. Sections 3.8 and 3.9 give the additional rules for a layer surface and for a popup. The rules are in `userspace/compositor/src/seat/routing.rs`, and the messages are in `userspace/libs/compositor-protocol/src/seat.rs`:

- While no button is down, the top visible surface below the cursor has the pointer. A tooltip does not count. No client gets the pointer on the border or on the title bar of a window, or in the content area of a window without a buffer. When the last buffer is smaller than the content area, the client also gets the pointer next to the buffer. The surface with the pointer gets the pointer events, with the exception of a press that closes a menu, hides the launcher, or starts a drag of a gap, and the release of its button. The positions are relative to the surface. A surface that loses the pointer gets `PointerLeave`.
- While a button is down, the pointer stays with the surface that got the first press, also when that layer surface hides. The next rule gives the one exception. When no surface got the first press, or when that surface closes, no surface gets the pointer until the release of all buttons.
- A press that closes a menu, hides the launcher, or starts a drag of a gap takes the pointer from a surface that waits for no release. A surface that waits for the release of an earlier button keeps the pointer.
- A window that gets a press becomes the focused window. The same press also goes to the content, if the press is there and the client has a buffer. A press on the border or on the title bar goes to no client. Section 3.12 gives the functions of the frame. A press on a layer surface or on a popup does not change the focused window.
- A key event goes only to the surface that has the keyboard. This is the focused window when no menu and no layer surface takes the keyboard. A key together with `Super` goes to no surface.
- A press of a key together with `Super` can be a shortcut of the settings table. `WindowManager` does the actions for the windows and the workspaces. Such an action also closes the open menus, hides a visible surface with the keyboard mode `Exclusive`, and ends the activation of a layer surface, so the keyboard goes back to the windows. The shortcuts for the launcher, the shortcut sheet, the bar, and the newest notification send `Activate` to the layer surface with that role. A system shortcut works in each application. Thus `Super`+`B` first ends the full screen of a window that covers the bar.
- After `Super`+`R`, the arrow keys change the size of the focused window, and no surface gets a key. `Enter` and `Esc` end this mode. It also ends when a menu or a layer surface gets the keyboard, when the focused window changes, when one window hides the others, and when a drag of a gap or of a title bar starts.
- A window that the user opens becomes the focused window. The first window of a workspace also becomes the focused window. When the focused window closes, the window that takes its space becomes the focused window.
- A window that the user opens also ends the activation of a layer surface, and it closes a menu of a different surface. It does not hide the launcher.
- A press of the left button on a gap between two windows, or on the border next to the gap, starts a drag of the gap, if no surface waits for the release of a different button. The windows on the two sides of the gap get their new places at each motion. No surface has the pointer until the release of all buttons. While a menu is open or a surface with the keyboard mode `Exclusive` is visible, the gap does not react.
- When the setting for the focus is `pointer`, a motion of the pointer above a window gives it the focus, if no button is down, no menu is open, and no surface with the keyboard mode `Exclusive` is visible. A window that moves below the pointer does not get the focus.
- The cursor has a `resize` shape during a drag of a gap. It also has this shape above a gap between two windows and above the borders next to the gap, while a press there starts a drag. Section 3.12 gives its shapes during a drag of a window. At other times, it has the shape that the client of the surface with the pointer asks for with `SetCursor`. When no client has the pointer, it is then the arrow. The cursor disappears when the user types text into a surface, and it appears again when the mouse moves. Each shape has its own picture, and the active point of the picture is at the position of the pointer.
- A new window that gets the focus has the keyboard before its client draws. The keys that the user types in this time stay in the stream until the client reads them. The first frame of an app ends before the first key, so the control with the focus gets the text.
- A client that does not read its events does not stop the compositor. The compositor ends the connection when more than 1024 messages wait.

### 3.12 Window size and position

The windows fill the work area side by side. The length `gap.window` of the theme is the gap between two windows and between a window and the edge of the work area. The global scale multiplies it. The rules for the places and for the focus are in `userspace/libs/wm`. `WindowManager` in `userspace/compositor/src/wm/` gives the events to these rules, and `userspace/compositor/src/clients/windows.rs` applies the effects.

The compositor draws the frame of each window. The place that the layout gives to a window is its tile, and the content of the client is the tile without the frame:

- The frame has a border on each side (`line.window`) and a title bar (`size.row`) with a line at its bottom. The title bar shows the icon, the title, and the close button. A window in the full screen has no border and no title bar.
- `userspace/compositor/src/frame/` draws the frame with egui and `muffin_ui`. It has one egui context and one painter for all windows. `userspace/compositor/src/clients/frame.rs` gives each window one texture with the size of its tile, below the buffers of the client. It draws the texture again only when the size of the tile, the text of the title bar, the focus, the state of the close button, the full screen, or the configuration changed.
- The frame does not wait for the first buffer of the client. Before this buffer, it has an empty content area in the color `surface`. The user also sees this area where the last buffer of the client is smaller than the content.
- The window that has the keyboard has the look with the focus, also while a menu of that window has the keyboard. While a layer surface or a menu of a layer surface has it, no window has this look.
- The title starts with `•` for unsaved changes. `(no answer)` is after the title when the window has the flag `no answer`. A title that is too long ends with `…`, and it becomes shorter before `(no answer)` does.
- A release on the pressed close button sends `CloseRequested`, as `Super`+`Q` and `CloseWindow` do. When the window has the flag `no answer`, each of the three removes the window and ends the connection. The tooltip of the button appears when the pointer rests on it.
- The user drags the title bar more than 6 px (at a scale of 100 %) to start the drag of the window. An outline shows the new place, and the release puts the window there. The cursor has the shape `move`, or `not-allowed` above a place that the window cannot get.
- A second press on the title bar in 300 ms and in 6 px (at a scale of 100 %) makes the window fill the workspace, or ends this state.
- A tile that is smaller than the frame shows its border and the part of the title bar that fits. The content has no pixels.

When the file `/etc/muffin/ui-probe` exists, the compositor prints the places of the parts of each frame with the names `<application id>-frame`, `-frame-content`, `-frame-title-bar`, `-frame-icon`, `-frame-title`, and `-frame-close-button`. It prints the outline of a drag as `drop-outline` and the tooltip as `close-tooltip`.

A client tells in `OpenWindow` why it opens the window:

- With `ProgramStart`, it is the first window of the program, so the user opens it. The window splits the focused window and gets the focus. `App::open_with` sends this for the first window of the program.
- With `Input(serial)`, the window is the answer to an input of the user. The serial comes from a key event or from an event of a mouse button. The window splits the focused window and gets the focus.
- With `Program`, the program opens the window by itself. The window splits a window of the same application, or the largest window. It does not take the focus from a different window. It appears with a fade of the time `time.fade`. With the setting `motion.reduce`, it has no fade. A window that opens while a different window covers the full screen also has no fade. `App::open_with` sends this for each later window of the program.

A second `ProgramStart` on one connection and a serial that no input has are the same as `Program`.

The messages are in `userspace/libs/compositor-protocol/src/window.rs`:

- A client sends `OpenWindow`. The compositor answers and then sends `Configure` with the size and the screen position of the content. When a window opens or closes, the other windows can also get a `Configure`.
- The client asks for a buffer of the new size with `NewBuffer`. It draws only into its last buffer. The old buffer stays on the screen until the first `Finish` with damage of the new one.
- The compositor can send `Configure` at any time. `App` then draws its next frame in the new size. Until then, the compositor cuts off the part of the old buffer that is outside the new content area.
- With `SetFullScreen`, the focused window of a workspace covers the screen. The surfaces of the layer `Bar` are then not on the screen, their popups close, and they do not get the keyboard. The work area does not change. The full screen ends at a request with `false`, at `Super`+`F`, and at `Super`+`B`. It also ends when a different window of the workspace gets the focus, and when the window closes or moves to a different workspace.
- The compositor draws after each request of a client and after each group of input events. Thus all windows get their new places in the same frame.

The compositor also sends `Ping` to the client of a window. The first `Ping` comes immediately after the window opens, and each later one comes one second after the last answer. The client of a layer surface or of a popup gets no `Ping`. A window whose client does not answer for 2 seconds gets the flag `no answer`, the title shows it, and the compositor prints a line.

The connection of a client ends when the client drops its `Connection`, for example together with its `App`. The compositor then removes the surface. A program that the client started during the connection has a copy of it, because `fork` copies each file descriptor and the kernel does not implement close-on-exec. Thus a client that ends without this drop, for example with `process::exit` or while its `App` is on a different thread, can leave its surface on the screen until the programs that it started end.

### 3.13 The session of the main disk

`//muffinos:disk` starts the session directly, without a login. The service manager (`userspace/services`) reads the files in `/etc/services/`. It starts the compositor first and then the five system clients:

| Service | Part of the session | Line when it is ready |
|---|---|---|
| `compositor` | The compositor owns the screen, the input, the windows, and the workspaces. | `compositor: listening on /var/run/compositor.sock` |
| `desktop` | The desktop shows the pattern, and the hint on an empty workspace. | `desktop: ready` |
| `bar` | The menu bar shows the workspaces, the focused window, and the status items. | `bar: ready` |
| `launcher` | The launcher finds applications, windows, commands, settings, and files. `Super`+`Space` opens it. | `launcher: ready` |
| `notifications` | This client shows the notifications and their list. | `notifications: listening on /var/run/notifications.sock` |
| `shortcut-sheet` | The shortcut sheet shows the keyboard shortcuts. `Super`+`/` opens it. | `shortcut-sheet: ready` |

- No service opens a window, so the session starts with an empty workspace.
- The service manager does not wait until the compositor is ready. Each client tries to connect to the compositor for about 5 seconds.
- The launcher finds the applications in `/usr/share/applications/`: the terminal (`shell.yaml`), the settings application (`settings.yaml`), and the gallery (`gallery.yaml`). The name of a file without `.yaml` is the application id of the windows.
- The settings are in `/etc/muffin/settings.yaml`, and the custom themes are in `/etc/muffin/themes/`. A program that changes them sends `NotifyConfigChanged`, and then the compositor and each client read the files again.
- Each owner of programs on the main disk has one file in `muffinos/parts/`.
- `//muffinos:disk_probe` has the same files and also the empty file `/etc/muffin/ui-probe`. Because of this file, the programs print the places of their parts and the errors that the audit of `muffin_ui` finds. `//tests/system:session` boots this disk, and `//tests/system:boot` boots `//muffinos:disk`.

## 4. Open problems and follow-up work

### 4.1 End of a system client

Each service of the main disk has `restart: no`. When a system client ends with an error, the service manager does not start it again. Its part of the session is then absent until the next boot. For example, when the desktop ends, the compositor shows only the plain color `desktop` below the windows. When the compositor ends, the session also needs a new boot, because the service manager does not start the compositor again.

### 4.2 Functions that the kernel does not have

- The kernel does not implement close-on-exec. Section 3.12 tells how a surface can thus stay on the screen after the end of its program.
- `Command::spawn` does not report a failed `exec`. The child then ends with the status 127. When the program of an application is absent, the launcher shows its result as disabled. When a different fault stops the `exec`, the user gets no message.
- The kernel has no system call that makes a directory. Thus a program can make a file on the disk only in a directory that the disk image contains, for example `/etc/muffin/themes/`.
- The kernel gives userspace no network status, no sound status, and no battery status. Thus these items in the menu bar have the disabled look with a reason.
- No DPI information reaches userspace, so `native_pixels_per_point` of egui is always 1. The user sets the global scale in the settings, and `muffin_ui` gives it to egui as the zoom factor.

### 4.3 Binary size and the disks

The fastbuild terminal is 188 MB, `egui-demo` is 164 MB, and `egui-smoke` is 134 MB. Most of this is debug information. The `opt` builds of the applications, the system clients, and the compositor are between 8 MB and 11 MB each. A part of this is the fonts, because each of these programs contains them. The `opt` build of `egui-demo` is 7 MB.

A disk with egui programs sets `optimized = True` in `ext2_image`, and its files are then `opt` builds. The exception is `compositor_disk`: it has a `fastbuild` compositor, which contains egui, and its size is 512M. The disks `egui_smoke_disk`, `egui_demo_disk`, and `shell_disk` have the default size of 64M. `//muffinos:disk`, `//muffinos:disk_probe`, and the disks of the `ui_test` macro have 256M.

### 4.4 Start of a slow program

The compositor keeps the keys that the user types for a program that starts, as section 3.10 tells for `ExpectWindow`. When the program needs more than 2 seconds for its window, the keys go to the surface that has the keyboard at that time.

### 4.5 Keyboard and mouse

`libinput::Keyboard` has the layouts US and Dvorak. The compositor selects the layout of the setting `Keyboard layout`. The keyboard tracks Shift, Ctrl, Alt, Super and Caps Lock, but only Shift and Caps Lock change the character of a key. There is no keypad, no F13-F35, no AltGr, no compose and no IME.

There is no horizontal wheel, and the port ignores absolute pointers.

### 4.6 Clipboard

The compositor holds one text for all clients. `SetClipboard` changes it and `GetClipboard` reads it (`userspace/libs/compositor-protocol/src/seat.rs`). `App` and `LayerApp` use these requests for Ctrl+C/X/V.

- The clipboard holds a maximum of 128 KiB of text. A longer text does not change the clipboard, and the app prints a line.
- The clipboard has no images and no other formats.
- The compositor keeps the text only while it runs.

### 4.7 Terminal

- The shell has no history of the command lines.
- In the output, the keyboard can put the fixed end of a selection only at the start of a word or of a line. `Shift` and the arrow keys move the other end to each place of the text. A fixed end at a different place of the output needs the mouse.
- JetBrains Mono joins some characters to one sign, for example `->`. The width of the text stays the same.
- The caret is 16 px high at a scale of 100 %, also when a custom theme has a larger text style `code`.

### 4.8 Painter

- The virgl sampler in `gfx` has one filter for minification and magnification. The painter ignores `minification` and `mipmap_mode`.
- `VirtioQueue::submit` transfers each bound vertex and index buffer completely. Buffers grow to the next power of two and never shrink.
- `Surface::present` always sends the full surface as damage. At the measured present times of 0.76-4.0 ms, a smaller damage probably gives only a small gain. No measurement of this exists.
- `max_texture_side` is a fixed 2048, because no host limit reaches userspace and shm needs physically contiguous frames.
- Kernel submits are synchronous. If the kernel becomes asynchronous, the painter needs two buffer sets and a fence wait.
- The compositor copies a window without a blend. It uses a blend only for a fade and for the cursor. Thus the corners of a window are not round when a theme gives the token `radius`. The painter clears to an opaque color each frame.
