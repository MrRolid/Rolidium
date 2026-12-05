# What to test on a real Windows computer (a checklist for the person, 0.5.0)

The Windows build is made on Linux (mingw) and checked there: it starts and `--selftest` passes under Wine, `analyze` with Netgen and METIS gives the same numbers as on Linux, the panels fit the screen at the scales 125 % and 150 % (window tests at 1920 x 1080), and the package has everything that Netgen and METIS need (they are linked statically: there is
no DLL of theirs). What is left is what only a real computer can show. Each point is a few minutes.

## Before

1. Unpack `rolidium-0.5.0-windows-x86_64.zip` to a folder, start `rolidium.exe` (no installer). If the graphics start fails, `rolidium.exe --diagnose` writes a zip with what is needed. Check the checksums against `SHA256SUMS`.
2. Settings: the language, and "Calculation threads" (Auto).

## The strength analysis (Netgen and METIS)

1. File > Open `examples/models/01-bracket.rolidium` (from the zip of the demos). Open **Analysis** in the document column, mark the bottom of the plate (a click on it), **Hold the marked faces**, mark the wall, **Force on the marked faces** (100 N, +X), **Calculate**.
2. Expected: no error about the mesh, the result is **SETTLED**, the largest stress about 14 MPa in the bend, the safety about 19, a coloured map on the body. The stress is the same as on Linux (14.2 MPa at 3 mm).
3. The log (`%APPDATA%\rolidium\rolidium.log` or the folder shown by the info button) has a line per mesh with the times of the stages. Send it if the calculation is slow (the numbers of a Windows computer with many cores are wanted: how does the time of the factorisation depend on "Calculation threads" 1, 2, 4, 8?).
4. Select the top of the wall and the bottom, press "Select similar faces", put a force on them: one row in the panel.
5. Window size and scale: set the scale of Windows to 125 % and 150 %: the panels of the Analysis, of the Hole tool (key D) and of the Spline tool (key W in a sketch) must not run off the screen.

## Sound

1. Settings: sound on, a time of 5 s. Make a long operation (a merge of two big bodies, or the analysis above, which is a job of its own: use Combine on the bodies of `examples/demos/10-cnc-router`).
2. Expected: a tone when it ends, none when it is cancelled. The tone of an error for a failed step.

## The live MCP

1. Video > Live: the window waits for an agent. Start an agent with the MCP of `rolidium.exe mcp --live` (`rolidium.exe mcp-config` prints the commands for the clients).
2. Let it call `add_box`, `analyze` (material, fix, force): the map of the stress must be on the body in the window, with the scale and the marks, and `snapshot_view` must give a picture with the scale in it.
3. Let it call a tool with `background: true` (headless server): `job_status` must say what runs and give the answer.
4. The connection is local only (a named pipe); no firewall question may appear.
