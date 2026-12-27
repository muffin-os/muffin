# egui on Muffin OS

This file describes the egui port. All paths are relative to the repository root.

The base decisions are:

- egui runs as a compositor client.
- egui draws through virgl with `userspace/libs/gfx`. The port does not use wgpu, glow, Mesa or a CPU rasterizer.
- Third-party crates come from crate_universe, in the `@user_crates` set. The kernel uses the separate `@kernel_crates` set.

## 1. Summary

egui 0.37.0 builds for `//platforms:x86_64-unknown-muffin` and shows interactive windows in the compositor. The shell (`userspace/shell`) uses egui for its UI. The demo `userspace/egui-demo` is on the main disk, but no service starts it.

The egui code is in the crate `userspace/libs/egui_muffin`. The crate has a window part, an input part and a painter part. The painter draws with virgl primitives in `gfx`. The compositor reads the input devices and sends each event to one window. An app gets its events from the compositor socket and does not open `/dev/input/eventN`.

```mermaid
flowchart LR
    app["egui app (shell, egui-demo)"] --> window
    app --> painter
    subgraph egui_muffin["userspace/libs/egui_muffin"]
        window["window"]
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

1. `Window::open` sends `DisplayInfo` and `NewWindow` and receives the fd of the window texture (`userspace/libs/egui_muffin/src/window.rs`). The caller gives a function from the screen size to the window size.
2. The window imports the fd on its own `/dev/render0` device with `import_texture_fd`.
3. The painter draws the egui meshes into the window texture through virgl (`userspace/libs/egui_muffin/src/painter.rs`).
4. `Window::present` sends `Damage` and `Finish{fence}`. The compositor draws the changed part of the screen again from all its surfaces. It responds after the frame is on the screen.
5. The `Finish` round trip sets the rate of the frames. The app waits for an event of the compositor or for the egui repaint time and uses no CPU when it is idle (`app.rs`).

## 2. Tests and results

### 2.1 Tests

| Test | Kind | What it proves |
|---|---|---|
| `//tests:egui_smoke` | QEMU | egui 0.37.0 builds for muffin and runs one frame: 1 mesh, 184 vertices, 504 indices, one `Managed(0)` 2048x32 font texture. |
| `//tests:gfx_egui_probe` | QEMU | The virgl commands work on the host virglrenderer. The probe reads back 11 pixels per frame in 5 frames. The frames check texture, `Unorm8x4` color, blend, scissor and indexed draw. The indexed draw has first index 3 and base vertex 2. The frames also check partial upload, linear sampler, release and `DESTROY_OBJECT`. It prints 57 `ok` lines. |
| `//tests:egui_demo` | QEMU | It checks the full client: window, painter, input mapping, click, checkbox, wheel, typed text, Esc and a VNC screenshot. |
| `//tests:shell` | QEMU | The egui shell runs commands that the test types, shows the output and powers off with `poweroff`. The test also takes a VNC screenshot. |
| `//userspace/libs/gfx:test`, `//userspace/libs/gfx:doc_test` | host | It checks the dword layout of each virgl command. |
| `//kernel/abi:test` | host | It checks the `IoctlRequest::ALL` round trip, which includes `GpuRelease`. |
| `//userspace/libs/egui_muffin:test` | host | It checks the mapping of the seat events (with the clipboard keys and the frame ends) and the mesh conversions. |
| `//userspace/shell:core_test` | host | It checks the shell command parser, the path resolution and `tree`. |
| `//tests/support:test` | host | It checks the CRC-32 of the VNC PNG encoder. |
| `//tests/ui/compositor_scene:compositor_scene` | QEMU | It shows two windows that overlap. It checks each pixel of the screen after a client ends and after a client destroys its window. |
| `//tests/ui/compositor_scene:composition` | QEMU | It draws a scene with layers and an opacity on `/dev/render0` and checks pixels of the picture. |
| `//tests/ui/compositor_input:compositor_input` | QEMU | It has two egui windows that cross. It checks that text goes only to the focused window, that a press moves the focus, and that pointer positions are relative to the window. It also checks `Super`, a drag out of the window, `ConfigChanged`, and the focus after a window closes. |
| `//tests/ui/compositor_input:unread_events` | QEMU | A client that does not read its events does not stop the other clients. The compositor ends its connection. |
| `//userspace/compositor:seat_test` | host | It checks the rules for the pointer focus, the keyboard focus, and the keys that are down. |
| `//userspace/libs/compositor-protocol:test` | host | It checks the message frames and the sequence of the events around a response. |
| `//tests:compositor`, `//tests:gpu_nodes`, `//tests:input_nodes` | QEMU | It checks that the compositor, the GPU nodes and the input nodes work with the gfx and kernel code of the port. |

Both `gfx_egui_probe` and `egui_smoke` are permanent tests. The probe is the only check of the virgl commands against the host. `egui_smoke` is the smallest check that egui builds and runs.

### 2.2 Frame times

`egui-demo` and the shell print frame times. `total` is `run_ui` + tessellate + paint + present. The host is a KVM host.

`egui-demo` prints frames 1-10 and then every 10th frame:

| Build | Binary size | Frame 1 | Steady frames |
|---|---|---|---|
| fastbuild | 140 MB | 351 ms (run 305 ms, paint 39 ms). The font atlas upload is most of the paint time. | 4.5-8 ms (run 1.3-3 ms, tessellate 0.4-0.9 ms, paint 1.2-2.0 ms, present 1.5-3.0 ms); peak 9.8 ms |
| `-c opt` | 6.6 MB | 65 ms (run 24 ms, paint 39 ms) | 1.4-2.0 ms (run 0.08-0.2 ms, tessellate 0.03-0.06 ms, paint 0.46-0.66 ms, present 0.76-1.3 ms); one 4.0 ms peak |

The shell prints frame 1 and each frame that runs a command (fastbuild). `run` includes the command itself:

| Frame | Content | total | run | tessellate | paint | present |
|---|---|---|---|---|---|---|
| 1 | The first frame uploads the font atlas. | 302.8 ms | 238.4 ms | 3.3 ms | 57.0 ms | 4.0 ms |
| 3 | `echo hello world` | 63.6 ms | 59.5 ms | 0.3 ms | 1.2 ms | 2.5 ms |
| 5-9 | `cd`, `ls`, `foo` | 13.1-33.6 ms | 8.6-29.5 ms | 0.4-0.8 ms | 1.3-1.7 ms | 2.3-2.5 ms |
| 10 | `tree /bin` | 43.0 ms | 39.0 ms | 0.5 ms | 1.4 ms | 2.1 ms |

The fastbuild is fast enough for interaction. The disks with egui programs have `opt` binaries: the main disk, the egui test disks, and the disks of the `ui_test` macro.

### 2.3 Screenshots

`//tests:egui_demo` writes `egui-demo.png` and `//tests:shell` writes `shell.png` to `bazel-testlogs/tests/<test>/test.outputs/`.

The demo screenshot is 800x600. It shows the 640x480 window at (80,60) on a black screen. The window has the dark, opaque egui panel. The panel has a heading, a label, the button "Clicked 1 times" and a ticked checkbox. It also has a slider, a text field with "hi", and a scroll area with rows 7-16 after the wheel. The text is sharp and anti-aliased. The colors are correct, with no R/B swap. The scroll area clips correctly, so the scissor has no y-flip error.

The shell window is 480x360 at (160,120). It has an output area and an input row with the prompt.

Both tests check that (10,10) is black and that the window has `vnc::MIN_WINDOW_COLOURS` or more colors (`tests/support/src/vnc.rs`).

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

#### Limits

- A virgl context error does not fail the `write`. A bad command can draw nothing without an error. Only the QEMU probe checks the host behavior. The gfx unit tests check the dword layout against the encoder.
- `shown` holds only the last scanout resource. With more than one scanout, the guard probably needs one entry for each scanout. No test checks this case.

### 3.3 The `egui_muffin` crate

#### API

The API is `App::open(w, h)`, `App::open_for_screen(size)` and `App::next_frame(ui)`. `App::close_requested()` tells that the user wants to close the window. No part of the compositor sends this event yet. `App::take_config_changed()` tells that a program sent `NotifyConfigChanged` after it stored settings or a theme.

#### Files

The files in `userspace/libs/egui_muffin/src` are as follows:

- `window.rs` has `Window::open`, `present(fence)` and `wait_events(deadline)`. `present` sends a full-window `Damage` and `Finish{fence}`. An event that arrives before the response stays in the `Connection` of `compositor_protocol` until the next `wait_events`.
- `input.rs` has `InputMapper`. `InputMapper` maps the seat events of the compositor to `egui::Event`. The compositor gives the text of a key and the modifier keys. Ctrl+C/X/V give `Copy`, `Cut` and `Paste` with an in-process clipboard. Esc maps to `Key::Escape` and gives no text.
- `mesh.rs` has the vertex layout, the RGBA to `0xAARRGGBB` conversion and the clip rectangle to scissor conversion.
- `painter.rs` has `Painter` with `MAX_TEXTURE_SIDE = 2048`. For each frame, it uploads the texture deltas. It packs all meshes into one vertex buffer and one `u32` index buffer. It records one `submit` with one `draw_indexed` for each mesh. Then it drains `textures_delta.free`, and the drop releases the GPU resources.
- `app.rs` has `next_frame`. `next_frame` waits until `repaint_at` or the next event, sets the focus state of egui from `Focus`, builds `RawInput`, runs the UI, tessellates, draws and presents.

#### Frame end at Enter and at the loss of the focus

A frame ends after the first Enter press and before the window loses the focus. The other events go into the next frame without a wait. The comments in `frame_end` in `input.rs` give the reasons.

#### egui 0.37 API facts

`Drop` of `TexturesDelta` has a `debug_assert!` that checks that the painter consumes each delta, so the painter must `drain()` both `set` and `free`.

#### Idle behavior

After the start animations, the app waits without a limit. Continuous frames come only from egui animations: the scroll-bar fade, the smooth wheel scroll and the text cursor blink.

#### Limits

- The muffin sysroot has no `test` crate, so the window and the painter have no unit tests. Only the QEMU tests cover them.
- The `InputBuffer` of the compositor holds 1024 events and drops the oldest events on overflow. A lost release can keep a key or a button in the pressed state.

### 3.4 The shell

`userspace/shell` uses `egui_muffin`. The window has 60% of the screen size and is in the center of the screen. A bottom panel holds the prompt and a single-line `TextEdit` that always has the focus in the window. The shell gets keys only while its window has the focus. A scroll area above it shows the output, with a maximum of 1000 lines. The host-testable core is in `userspace/shell/src/core`.

### 3.5 `egui-demo`

`userspace/egui-demo` shows a 640x480 window. The window has a heading, a label, a button, a checkbox, a slider, a text field and a scroll area with 200 rows. It prints `ready`, the screen rectangle of each widget, each state change (with the window focus) and the frame times. `//muffinos:disk` contains `bin/egui-demo`, but no service starts it.

### 3.6 VNC screenshot helper

QMP `screendump` fails with virgl. With `virtio-gpu-gl` and `egl-headless` on QEMU 11.1.3, it returns `{"error":{"class":"GenericError","desc":"no surface"}}`. The probable cause is that a GL scanout has no DisplaySurface. No test checks this cause. VNC works. With `-vnc unix:<sock>`, egl-headless reads the GL frame back.

`tests/support/src/vnc.rs` has a raw-encoding RFB 3.8 client and a PNG encoder with stored deflate blocks, so the tests need no new crate. QEMU sends events such as `VNC_CONNECTED` and `RTC_CHANGE` on open QMP connections. Because of this, `Qmp::send` skips event lines.

### 3.7 How the QEMU tests end

Esc is a normal key. The compositor does not power off on Esc, and egui gets `Key::Escape`.

- `//tests:egui_demo` sends a QMP `quit` (`Qmp::quit`) after the screenshot, or after a failed step. QEMU then exits with status 0, and the harness accepts this.
- `//tests:shell` types the `poweroff` command.
- The other tests end through `test-init`.

The `egui_demo` test does these steps in sequence:

1. It waits for `egui-demo: ready`.
2. It moves the pointer to (0,0).
3. It clicks the button and the checkbox.
4. It turns the wheel 3 times.
5. It clicks the text field and types `hi`.
6. It presses Esc and expects `text_focus=false`.
7. It takes the screenshot and quits.

## 4. Open problems and follow-up work

The sections are in rank order.

### 4.1 Binary size and the disks

The fastbuild `egui-demo` and shell are each about 140 MB, and `egui-smoke` is 134 MB, with about 80 MB of `.debug_*`. The opt builds are about 6-7 MB. Thus a disk with egui programs sets `optimized = True` in `ext2_image`, and its files are `opt` builds. The test disks with an egui binary (`egui_smoke_disk`, `egui_demo_disk`, `shell_disk`) have the default size of 64M, and `//muffinos:disk` is 256M. If you strip the debug info, the size probably decreases by a large amount. No measurement of this exists.

### 4.2 Compositor input routing and keyboard focus

The compositor sends each input event to one window. The rules are in `userspace/compositor/src/seat/routing.rs`, and the messages are in `userspace/libs/compositor-protocol/src/seat.rs`:

- A pointer event goes to the top window below the cursor. Its position is relative to the window. While a button is down, the pointer stays with the window of the press.
- A press gives the focus to the window. The same press also goes to the content.
- A key event goes only to the focused window. A key together with `Super` goes to no window.
- The first window gets the focus when it opens. When the focused window closes, the top window gets the focus.
- A client that does not read its events does not stop the compositor. The compositor ends the connection when more than 1024 messages wait.

These parts are still open:

- The compositor does not show which window has the focus.
- A press does not move a window above the other windows.
- The main disk starts `compositor-demo` and the shell at the same time. When the window of the demo opens first, the shell gets keys only after a press in its window.

### 4.3 Fixed window size and no resize

The protocol has no resize or move message.

### 4.4 Pointer drift

This problem no longer exists. The compositor has the only pointer model and sends window-relative positions, so a client cannot have a different position. The pointer cannot leave the screen. Because of this, the tests first move the pointer into a corner of the screen. After this move, they know its position.

### 4.5 Full-window damage

`Window::present` always sends the full window as damage. At the measured present times of 0.76-4.0 ms, a smaller damage probably gives only a small gain. No measurement of this exists.

### 4.6 US keymap only and no IME

`libinput::Keyboard` has only the US layout. It tracks Shift, Ctrl, Alt, Super and Caps Lock, but only Shift and Caps Lock change the character of a key. There is no keypad, no F13-F35, no AltGr, no compose and no IME.

### 4.7 `pixels_per_point` = 1

No DPI information reaches userspace. There is no horizontal wheel, and the port ignores absolute pointers.

### 4.8 Single filter for min and mag

The virgl sampler in `gfx` has one filter for minification and magnification. The painter ignores `minification` and `mipmap_mode`.

### 4.9 Full-buffer uploads each frame

`VirtioQueue::submit` transfers each bound vertex and index buffer completely. Buffers grow to the next power of two and never shrink.

### 4.10 No clipboard between processes

Ctrl+C/X/V work only inside one app.

### 4.11 Shell limits

The output area has no text selection. The output area does not wrap long lines. The cursor blink causes repaints of about 10-20 ms each when the shell is idle (fastbuild).

### 4.12 Smaller problems

- Windows are opaque blits with no alpha blend. A new window is above the older windows, and a client cannot change this order. The painter clears to an opaque color each frame.
- `max_texture_side` is a fixed 2048, because no host limit reaches userspace and shm needs physically contiguous frames.
- Kernel submits are synchronous. If the kernel becomes asynchronous, the painter needs two buffer sets and a fence wait.
- `ready` in `egui-demo` comes after the first frame that moves no widget. This is a heuristic for the egui layout frames.
