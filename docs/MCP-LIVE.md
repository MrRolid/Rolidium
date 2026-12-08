# The live MCP: an AI agent builds in the Rolidium window while you watch

This page is for someone who has never used MCP. You will install Claude Code, connect it to Rolidium, and watch it build a model in the Rolidium window: the bodies grow, a caption says what it is doing, and when it makes a mistake you see the mistake and the correction. It is made for recording videos, but it is also a good way to try what an agent can do.

- [What MCP is, in plain words](#what-mcp-is-in-plain-words)
- [How Claude Code and Rolidium talk to each other](#how-claude-code-and-rolidium-talk-to-each-other)
- [Install Claude Code](#install-claude-code) (Linux Mint, Windows)
- [Connect Rolidium to Claude Code or to Claude Desktop](#connect-rolidium)
- [A first test](#a-first-test)
- [What you see in the window](#what-you-see-in-the-window)
- [Recording a video](#recording-a-video)
- [A good request for the car chassis](#a-good-request-for-the-car-chassis)
- [A good request for an electronics box](#a-good-request-for-an-electronics-box)
- [Safety: what the agent may and may not do](#safety)
- [If it does not connect](#if-it-does-not-connect)

## What MCP is, in plain words

An AI assistant such as Claude can write text. To *do* something (build a model, read a file) it needs tools. **MCP** (the Model Context Protocol) is the common way to give an assistant tools: a small program, the **MCP server**, says "I can do these things: add a box, pull a face, round an edge ..." and the assistant calls them. Rolidium has such a server: `rolidium mcp`. There are about 70 tools in it, with descriptions written for the assistant (`docs/MCP.md` lists them).

Without the live mode the server builds the model in its own memory and has no window; the assistant can ask for a picture. With the **live mode** (`rolidium mcp --live`) the server hands every step to the Rolidium window that is open on your screen. The assistant works in *your* document; you see every step.

## How Claude Code and Rolidium talk to each other

```
 you ──ask──▶ Claude Code ──starts──▶ rolidium mcp --live ──local channel──▶ Rolidium window
                  (the agent)         (a small helper)       (a Unix socket on Linux,      (draws, counts,
                                                              a named pipe on Windows)      keeps Undo)
```

- Claude Code starts the helper `rolidium mcp --live` itself, when it needs it.
- The helper connects to the Rolidium window through a **local channel**: a Unix socket file in your runtime folder (`/run/user/1000/rolidium-live.sock`, readable only by you) on Linux, a named pipe on Windows. **There is no TCP port and no network.**
- If no window is running, the helper starts one.
- The window asks you "An agent wants to connect: Allow / Refuse", unless you have switched the **Live MCP** on yourself (menu *Video*, item *Live MCP*, in the *View* block), which means "I am waiting for an agent".
- While an agent is connected the window shows a red **AGENT CONNECTED** label with the button **Disconnect**.

## Install Claude Code

Claude Code is a program that runs in a terminal. You need an account with Anthropic (a Claude subscription or an API key); the first start asks you to log in in a browser.

The installation commands change from time to time; the current ones are on <https://docs.claude.com/en/docs/claude-code/setup>. At the time of writing:

### Linux Mint (and other Linux)

1. Open a terminal (Ctrl+Alt+T).
2. Install Claude Code with the installer of Anthropic:

       curl -fsSL https://claude.ai/install.sh | bash

   (If you prefer Node: `sudo apt install nodejs npm` and then `npm install -g @anthropic-ai/claude-code`.)
3. Close the terminal and open a new one, so that the command `claude` is found. Check it: `claude --version`.
   **If the command `claude` is "not found"** after that, the installer put it in `~/.local/bin`, which is not in your `PATH`. Add it once and open a new terminal window:

       echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc

4. Go to a folder for your work and start it: `mkdir -p ~/rolidium-models && cd ~/rolidium-models && claude`. The first time it opens a browser page to log in.

### Windows 10 and 11

1. Open PowerShell (Start menu, type `powershell`).
2. Install Git for Windows if you do not have it (<https://git-scm.com/download/win>), then run:

       irm https://claude.ai/install.ps1 | iex

   (or with WinGet: `winget install Anthropic.ClaudeCode`).
3. Close PowerShell and open it again. Check: `claude --version`.
4. Make a folder and start it: `mkdir $HOME\rolidium-models; cd $HOME\rolidium-models; claude`. Log in when the browser opens.

## Connect Rolidium

Unpack Rolidium (the folder with the program `rolidium`, or `rolidium.exe` on Windows), or install the `.deb`. Then **let Rolidium tell you the exact commands**: in the Rolidium window open the menu **Video** in the *View* block and choose **Live MCP**. The window shows the state ("Waiting for an agent") and two texts with the real path of the program on your computer, each with a **Copy** button. The same texts come from `rolidium mcp-config`.

If a **Copy** button seems to do nothing (on some desktops the clipboard of a program is not shared with the terminal), press **Save to a file**: the commands are written to `rolidium-live-mcp.txt` in your home folder, and the window shows the path. Or print them in a terminal: `rolidium mcp-config`.

**The terminal kitty** pastes from its own "selection" with Shift+Insert, not from the normal clipboard. To paste what the Copy button put in the clipboard with Shift+Insert, add this line to `~/.config/kitty/kitty.conf` and restart kitty:

    map shift+insert paste_from_clipboard

(Ctrl+Shift+V works in kitty without it.)

### Claude Code

Paste the command of the window in a terminal, once. It looks like this (the paths are yours):

    claude mcp add rolidium-live -- /home/me/rolidium-0.4.2/rolidium mcp --live --root /home/me/rolidium-models

`--root` is the only folder the agent may read from and write to. **The folder must exist**: make it first (`mkdir -p ~/rolidium-models`), otherwise the agent cannot save anything. Check that it is registered: `claude mcp list`.

The command `claude mcp add` is needed **once**. If you run it again, the answer "already exists" is fine: it is already registered, nothing is wrong (to change it, `claude mcp remove rolidium-live` first). Inside Claude Code the command `/mcp` shows the state of the servers.

To avoid a question for every step (a video with permission questions on the screen is no fun) allow the tools of this server once: in Claude Code type `/permissions` and add the rule `mcp__rolidium-live` to *Allow*, or answer *Yes, and don't ask again* the first time.

### Claude Desktop

Claude Desktop (Windows and macOS) reads a file with the servers: open **Settings, Developer, Edit config**, which opens `claude_desktop_config.json` (on Windows `%APPDATA%\Claude\claude_desktop_config.json`). Put the text of the second box of the Rolidium window into it:

```json
{
  "mcpServers": {
    "rolidium-live": {
      "command": "C:\\Users\\me\\rolidium-0.4.2\\rolidium.exe",
      "args": ["mcp", "--live", "--root", "C:\\Users\\me\\rolidium-models"]
    }
  }
}
```

Restart Claude Desktop. A small icon of tools appears in the message box.

## A first test

1. Start Rolidium, open the menu **Video** in the *View* block and choose **Live MCP** (the panel opens: "Waiting for an agent").
2. In the terminal, in the folder `~/rolidium-models`, run `claude`.
3. Type:

       Use the rolidium-live tools. Add a box 60 x 40 x 10 mm, put a cylinder of radius 8 and height 30 in the middle of its top face, colour the box steel and the cylinder orange, then take a snapshot and tell me what you see.

4. The window says "AGENT CONNECTED" (if you did not switch the Live MCP on first, it asks "Allow / Refuse"; choose **Allow**). The box appears, then the cylinder, each outlined for a moment, with a caption and the number of the step. The agent gets a picture back and describes it.
5. Press **Ctrl+Z** in the Rolidium window: the last step of the agent is taken back, like any other step. You can turn the view with the mouse all the time.

## What you see in the window

- **Every step is a step of Undo** (Ctrl+Z / Ctrl+Y), also the ones of the agent.
- A new or changed body is **outlined** in orange for a moment.
- A step that **fails** shows a red frame round the view and a red caption with the message; the agent reads the same message and corrects itself, and the correction is the next step. Mistakes and corrections are part of the story: they are not hidden.
- The **caption** (bottom left) is what the agent says it is doing (the tool `set_caption`), or the name of the operation. The **counter** (top right) counts the steps.
- **Camera**: *Follow the build* (the camera moves to what was just changed and goes back to the whole model), *Orbit* (slowly circles the model), *Fixed*. **Your mouse always wins**: when you touch the view, the automatic camera waits for 8 seconds.
- **Pace**: the shortest time between two steps, 0 to 5 s (default 1 s). The calls of the agent wait in a queue and none is lost.
- **What runs and what waits**: under the counter the window says which call of the agent runs (and for how long) and which calls wait behind it. A call that the agent gives up while it waits is never carried out; a call that runs longer than the time limit of a call goes on as a job that the agent asks about (`job_status`), it does not run on unseen.
- If **you change the model** while the agent works, its next step is made on your version.
- Press **Disconnect** (the red label, or the panel) to cut the agent at any time.

## Recording a video

Rolidium does not record; use **OBS Studio** (free, <https://obsproject.com>) or any screen recorder.

1. In Rolidium press **F10** (or *Video*, *Recording mode* in the *View* block, or start with `rolidium --record`). The panels go; only the view stays, in a picture of a fixed shape, with a clean background with a gradient, a soft shadow under the model and a small Rolidium logo with the version. Move the pointer to the top left corner for the controls: **1920 x 1080** or **1080 x 1920** (upright, for short videos), **Grid** on or off, **Logo**, **Gradient and shadow**, and **Save pictures (PNG)** (a sequence of pictures, 30 a second, in `~/rolidium-recordings/`; ffmpeg is not part of Rolidium, join them with your own program).
2. In OBS add a **Window Capture** (Linux: *Window Capture (Xcomposite)*) of Rolidium and set the canvas to 1920 x 1080 (or 1080 x 1920).
3. Press **F10** again to leave.

On an old computer or without Vulkan the drawing is done by the processor (the status bar says "software drawing"). The gradient and the shadow are then off by themselves; the live view and the recording mode run at 1280 x 720 (see `docs/DECISIONS.md`, D87, for the measured frame rates).

### Before you record

1. Start with an **empty scene** (*New*), so that the video begins with nothing on the screen.
2. Set the camera to **Follow the build** (the panel of the Live MCP, or ask the agent for `camera_mode follow`), and set the **pace** (the shortest time between two steps) to 1 or 1.5 s: with 0 the model appears too fast to follow.
3. Press **F10** (recording mode) *after* the agent is connected, and press it again when the video is finished.
4. Ask the agent to name the phases with `set_caption`.

### Recording with OBS

1. In OBS add a source **Window Capture** (Linux X11: *Window Capture (Xcomposite)*) and choose the Rolidium window. **Turn off *Capture Cursor*** in the properties of the source, so that the mouse pointer is not in the video.
2. Set the canvas (*Settings, Video*) to 1920 x 1080 (or 1080 x 1920 for upright video). Right-click the source and choose **Transform, Fit to Screen**.
3. Record to **mkv** (*Settings, Output, Recording Format*): a file that is not damaged when the program or the computer stops during the recording. When you are done, convert it: in OBS *File, Remux Recordings*, which makes an **mp4** without losing quality (or `ffmpeg -i video.mkv -c copy video.mp4`).

Tips: ask the agent to use `set_caption` for every phase and `camera_mode follow` or `orbit`; set the pace to 1.5 s for a calm video; allow the tools in advance (above).

## A good request for the car chassis

Paste this in Claude Code with the live window open (Live MCP on, F10 for recording):

    Use the rolidium-live tools. Build the chassis of a small model car (about 360 mm long, wheelbase 260 mm, track 190 mm) step by step, and tell the audience what you are doing with set_caption before each phase:
    1. A ladder frame: two rails 360 x 12 x 20 mm joined by three cross members, one body, colour it orange.
    2. Front and rear axles (steel rods of 12 mm diameter), and a trailing arm at each wheel.
    3. At each wheel a coil spring made with add_helix and sweep_along_path (wire 3 mm, 6 turns), yellow, and a shock absorber inside it (grey).
    4. Hubs, rims (light grey) and tyres (dark; round the edges of the tyre).
    Use mirror_body and linear_pattern for the parts that repeat. Name every body. If a step fails, read the message, say in the caption what you change, and fix it. Finish with camera orbit and a snapshot, and save the model as chassis.rolidium.

`examples/live/chassis.py` and `examples/live/aircraft.py` are scripted versions of such builds (they call the same tools, with a mistake and its correction on purpose); `examples/live-chassis.rolidium` and `examples/live-aircraft.rolidium` are their results **with the history**: open one and choose *Video*, **Replay the build**.

## A good request for an electronics box

The example `examples/live-maker-box.rolidium` was built by `examples/live/maker_box.py` with these calls (open it and press *Replay the build*; it has three mistakes and their corrections). A request that leads there:

    Use the rolidium-live tools. Build an electronics box with a lid, step by step, and say in a caption what you are doing before each phase. Inside it is 70 x 50 x 30 mm, the walls are 2 mm, the four vertical edges are rounded R4. Four posts with holes for M3 screws, a USB-C opening (9 x 3.2 mm) and a hole for a light in the front wall. The lid is 3 mm thick with a collar that fits inside the box with a clearance of 0.2 mm, has ventilation holes in a honeycomb pattern and the words MAKER BOX engraved in it. Colours: the box dark grey, the lid orange, the letters and the screws white. At the end lift the lid above the box and let the camera circle it. Save it as maker-box.rolidium.

Things the agent can rely on: a box made hollow by `shell_body` (a *link*) takes posts and cuts and a lid with holes from a pattern can be moved, without removing the links (D89); the labels of the regions of a sketch stay the same when other regions are used (D90).

## Replay the build

*Replay the build* (menu *Video* in the *View* block) plays the history of the document from the empty scene to the end, with the pace and the camera of the live mode. *With the mistakes and the corrections* shows the failed steps (red frame and the message), and what was taken back (Undo) and brought again (Redo), as it went; *Only the finished build* leaves them out. It works for a model that you built by hand as well. The history is saved in the file (`docs/FILE-FORMAT.md`); older Rolidium files have none, and Rolidium 0.3.2 opens a file with a history and keeps it without using it.

## Safety

What the agent **may** do: use the tools of Rolidium (draw, pull, round, combine, pattern, colour, hide, camera, caption, snapshot, undo), read and write files **only in the folder of `--root`**, in the formats of Rolidium (`.rolidium`, STL, STEP).

What it **may not** do: it has no network access through this server, it cannot run programs or commands (the server has no such tool), it cannot read or write outside the `--root` folder (`..`, absolute paths elsewhere and symbolic links that lead out are refused), it cannot see your screen, only the picture of the view that it asks for.

Also: the channel is a local file that only you can open, there is no port; the window asks before the first agent connects (unless you switched the Live MCP on yourself); the red label and **Disconnect** are always there; every step can be undone with Ctrl+Z. Claude Code itself asks you before it uses a tool (unless you allowed it), which is a second safety.

## If it does not connect

- **"The Rolidium window did not answer"**: start Rolidium, choose *Video*, **Live MCP** (Waiting for an agent), then repeat the request. On Linux without a screen (ssh) the window cannot start.
- **The command `claude` is not found**: open a new terminal after the installation; if it is still not found: `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc` and open a new terminal.
- **`claude mcp list` shows the server as failed**: run the command of the Live MCP panel in a terminal yourself (`/path/to/rolidium mcp --live --root ~/rolidium-models`), it should print "rolidium-mcp: no --root given" only if the root is missing and otherwise wait silently for messages (stop it with Ctrl+C). The path in the registration must be the real path of the program.
- **The window says "another Rolidium window already listens"** (the panel names the file of the channel): only one window is the live window; close the other one, and this one takes its place over by itself after a moment (or press **Try again**). A channel left by a window that was killed is taken over at once. To run two windows on purpose give each its own channel: start the window with `ROLIDIUM_LIVE_CHANNEL=/tmp/my-channel.sock` and put the same variable in the registration of the agent.
- **The copy button gives nothing / Shift+Insert pastes nothing**: press **Save to a file** in the panel (the file is `rolidium-live-mcp.txt` in your home folder) or run `rolidium mcp-config`; for kitty see "Connect Rolidium" above.
- **The agent says a body "is made by the link"**: a body of a pattern, a mirror, a shell or a text can take material (merge, cut, extrude a sketch) and can be moved or turned without any trouble; for another edit the message names the tool `unlink` and the number of the link: the agent calls it and repeats the step (the body stays as it is; Ctrl+Z brings the link back).
- **The agent used a region that "no longer exists"**: the labels of the regions of a sketch (`list_regions`) do not change when another region is used; a used region is gone, and the message lists the regions that are left.
- **"The MCP bridge and the Rolidium window are different builds of the program"**: the agent still runs the bridge of the version before an update (or the window is the older one). End the session of the agent and start a new one; if the window is the older one, close it and start Rolidium again.
- **The agent says the tools are not there**: in Claude Code check `/mcp`; after `claude mcp add` start a new Claude Code session.
- **A step is refused with "The model was changed in the window while this step was calculated"**: you edited at the same moment three times in a row; tell the agent to repeat it.
- **Nothing is drawn / the window is black**: see `docs/WINDOWS.md` and the setting *Graphics backend*; the live mode works with software drawing.
- **Windows asks for permission for the pipe**: it should not; the pipe is local to your user. If an antivirus asks, allow `rolidium.exe`.

## What changed in 0.4.2 (for agents and for old scripts)

- **Numbers.** A body keeps its number when another is deleted, and a deleted number is not given again (`there is no body 1; the bodies are: 2 'Plate', 3 'Lid'`). A script that deleted body 1 and then used "body 1" for the next one fails now with that list.
  The same for links. A new or an opened document is numbered 1, 2, 3 ... in its order. In the window, `camera focus`, `set_xray bodies` use these numbers.
- **Answers.** A call that changes the model answers with `Changed: body 4 'Cylinder' new (volume ..., N faces, box ...); body 2 'Plate' changed (...). Deleted: body 3 'X'. Now 5 bodies, 1 sketches, 0 curves.` A script can learn the numbers from this
  (`examples/live/mcpclient.py`: `a.number("Lid")`) and needs no `describe_model` after each step.
- **`describe_model`** is short by default; `body=N` gives the faces and edges of one body (in parts: `limit`, `offset`), `detail` summary or full lists more. A script that read `faces` or `edges` from the description of the whole model asks for `describe_model body=N`.
- **Many at once** (see `docs/MCP.md`): `bodies`, `renames`, `numbers`, `faces`, `regions`, `sketches`, `cut N M` with `free`. The examples `maker_box.py`, `chassis.py` and `aircraft.py` use them.
- **New tools**: `check_collisions`, `check_topology`, `projected_area`, `add_hole`, `sketch_spline`, `set_section`; `set_xray` takes `bodies`. The window shows the collisions in the document column, header *Check* (click a row: the two bodies are marked and outlined).
- **The cost of the three examples** (calls and characters of all the answers, before and after; `LIVE=0` runs them without a window): maker_box 123 calls and 967 738 characters, then 84 and 25 245; aircraft 120 and 1 267 966, then 54 and 11 306 (and 46 calls and 11 654 characters with `loft_sections`: the wing and every rib is one call instead of five); chassis 101 and 936 058, then 77 and 21 565 (in the last step the aircraft and the chassis got the cuts that leave no two bodies sharing volume, and a check of that: some calls more, and the answers of the cuts are longer than the rest). The files `examples/live-*.rolidium` were made again through the window with the history, and have no two bodies that share volume.
