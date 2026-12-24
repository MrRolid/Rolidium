# What to test on a real Windows computer (a checklist for the person, 0.5.0)

The Windows build is made on Linux (mingw) and checked there: it starts and `--selftest` passes under Wine, `analyze` with Netgen and METIS gives the same numbers as on Linux, the panels fit the screen at the scales 125 % and 150 % (window tests at 1920 x 1080), and the package has everything that Netgen and METIS need (they are linked statically: there is
no DLL of theirs). What is left is what only a real computer can show. Each point is a few minutes.

## First: one command

The program tests the computer by itself (R4-2): the self test, the graphics on every interface, the helper process with an operation that never returns, a window maximised five times, the speed of drawing,
the analysis against the numbers of Linux, the memory and its guard, the command line, the MCP server, the live MCP and a tone. It takes at most 20 minutes, opens and closes windows by itself (do not click
anywhere) and ends with one file.

**Windows.** Open PowerShell in the folder of the unpacked zip (where `rolidium.exe` is) and paste this line; it waits for the end of the program:

```powershell
[Console]::OutputEncoding = [Text.Encoding]::UTF8; .\rolidium.exe --selftest "$PWD\zkouska" --computer | Out-Host
```

**Linux**, after the installation of the `.deb`:

```sh
rolidium --selftest ~/rolidium-zkouska --computer
```

The last line says the result and the path of `rolidium-computer-<version>-<system>.zip`. Send that file. It holds `zprava.txt` (in Czech; a table is at its top: every check is OK, a warning, an error or skipped, with the reason), the log and a few pictures of the window of the test. The name of the user and of the computer, the home folder and network addresses are taken out. The test writes only into the
given folder, uses settings of its own and asks nothing of the network; the memory is never filled: at least 4 GB stay free, or that part is skipped.

The line for PowerShell uses `| Out-Host`, because PowerShell does not wait for a program with a window that is started by its name alone. It was written on Linux (the program itself was tried under Wine).

What stays for a person is below: the things that a program cannot see or hear.

## Before

1. Unpack `rolidium-0.5.0-windows-x86_64.zip` to a folder, start `rolidium.exe` (no installer). If the graphics start fails, `rolidium.exe --diagnose` writes a zip with what is needed. Check the checksums against `SHA256SUMS`.
2. Settings: the language, and "Calculation threads" (Auto).

## The helper process of the kernel (R3-7)

Heavy operations run in a second process of the same program (`rolidium.exe --kernel-worker`), so that Cancel can end one that never returns. Checked under Wine with `scripts/wine-tests.sh`; on a real computer:

1. Start by a double click. The Task Manager (Details) shows `rolidium.exe` twice or three times: the window and the helpers that wait.
2. Round an edge of a body and press Esc in a long one: the operation ends within a second or two, the model is unchanged, the next one works.
3. Close the window during a long operation, answer Discard: after a few seconds no `rolidium.exe` is left in the Task Manager.
4. An antivirus may hold the second process back. The program then works without it; the log (`%LOCALAPPDATA%\rolidium\rolidium.log`) has the line "there is no helper process in this run" with the reason. Send that line.
5. `rolidium.exe --selftest C:\temp\selftest`: the lines "the kernel in the helper process" and "the kernel in this process" have the same numbers; a WARNING says that the helper was switched off and why.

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

## The third round (D134 to D141): what to check on Windows

1. **The forecast and the free memory** (the code uses `GlobalMemoryStatusEx` and `num_cpus::get_physical`, neither tried on Windows): open `01-bracket`, Analysis, set the size to 1.5: under the size the line says about 24 000 elements, the seconds and the memory; the log (`rolidium.log`) of a calculation says `N threads`, which must be the number of the real cores (not of the logical ones) up to 8 for a system of 30 000 unknowns or more. On the tablet with a small memory set the size to 0.5: the program must **not start** the calculation and must offer a size ("Use elements of X mm").
2. **`rolidium.exe cli analyze-bench`** from the folder of the program (it needs `examples\models\01-bracket.rolidium`, which the package has): it writes `rolidium-bench-analysis.txt`; the rows of the threads must give the same stress (14.55 MPa at 1.5 mm).
3. **The verification suite** (`rolidium.exe --verify --level L0,L1` from a console: a few seconds, 184 and 21 values pass; the four values of L0 that the document gives with too few digits are listed as not reproduced, see `docs/SIMULATION.md`), then `rolidium.exe --verify --level L2` (about 20 minutes, 62 values pass, 4 shear stresses do not, 16 are ignored with a reason): it writes `target\verification\report.md` next to the program or in the folder where it was started (`--report <file>` chooses it). The first line of the report names the version and the commit. Open `examples\verification\B-05-cantilever-bar-F.rolidium` in the window and press Calculate: the largest movement is 1.29 mm. The block of the summary at the top of the part *Analysis* says *The part holds* with the safety, the stress, the movement, the accuracy, the load at yield and at break and the material; **Export report (PDF)** writes a PDF that opens in the viewer of the system, with the pictures, the summary and (with the program in Czech or German) the letters with accents; **Copy summary** and a paste into a text editor give the lines of the block.
4. **Merge with a gap**: open the demo router, Combine: "X rail right" as the target and "X carriage right 1" as the tool, the dialog "The bodies do not touch exactly ..." with 0.25 mm; Merge with the tolerance; the status line says the tolerance.
5. **Faces on a wing**: a body of many strips (any lofted skin), Analysis, Ctrl+click on narrow strips, "Select connected faces", the direction "Square to the faces, out".
6. **A face that the change took away**: a load on the top of the wall of `01-bracket`, then merge a box over it (Combine): the load is red in the list, Calculate says so, "Use the marked faces" puts it on the new top.
