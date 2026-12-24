#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The live MCP of 0.4.2, the second round: `snapshot_view` waits for the move of the camera (the picture is the view that was asked for, not the one before), `camera` with a view or `from` turns
by azimuth and elevation, a manual camera ends follow and orbit, the section of the agent is in the picture of `snapshot_view` and of `render_view` (the cut is orange), and the X-ray of one
body with its transparency is in the picture as well. The pictures are checked by their pixels."""
# FIXTURE: box 60 40 30
# POINTS: top=30,20,30
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
import guitest
import math
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)


def save(name, png):
    path = f"{SHOTS}/{guitest._name}-{name}.png"
    with open(path, "wb") as f:
        f.write(png)
    print("shot", path)
    return path


def size_of_object(path):
    """The width and height of what is not the background (the box is darker than the light gradient)."""
    out = subprocess.run(["convert", path, "-colorspace", "Gray", "-threshold", "50%", "-trim", "-format", "%w %h", "info:"], capture_output=True, text=True).stdout.split()
    return int(out[0]), int(out[1])


def count(path, rgb, fuzz="7%"):
    out = subprocess.run(["convert", path, "-alpha", "off", "-fuzz", fuzz, "-fill", "white", "-opaque", f"rgb({rgb[0]},{rgb[1]},{rgb[2]})",
                          "-fill", "black", "+opaque", "white", "-format", "%[fx:mean*w*h]", "info:"], capture_output=True, text=True).stdout
    return float(out or 0)


def angle_diff(a, b):
    return abs((a - b + math.pi) % (2 * math.pi) - math.pi)


# 1. a snapshot right after a camera call is the new view: from -y the box is 60 x 30, from +x it is 40 x 30
text, err, _ = agent.call("camera", **{"from": "-y"})
check(not err and "-y" in text, f"camera from -y: {text}")
text, err, png = agent.call("snapshot_view", width=800, height=450)
check(png is not None, "a picture comes")
a = save("01-from-minus-y", png)
yaw, pitch = settle(0.4)["extra"]["camera"]
check(angle_diff(yaw, -math.pi / 2) < 0.01 and abs(pitch) < 0.01, f"the camera is at the front when the picture comes: {yaw}, {pitch}")
text, err, _ = agent.call("camera", **{"from": "+x"})
text, err, png = agent.call("snapshot_view", width=800, height=450)
b = save("02-from-plus-x", png)
yaw, pitch = settle(0.4)["extra"]["camera"]
check(angle_diff(yaw, 0.0) < 0.01, f"from +x: yaw {yaw}")
wa, ha = size_of_object(a)
wb, hb = size_of_object(b)
check(wa / ha > 1.6 and wb / hb < 1.5, f"the picture right after the move is the new view: {wa}x{ha} then {wb}x{hb}")

# 2. azimuth and elevation turn a view; alone they are the place of the observer
text, err, _ = agent.call("camera", view="front", azimuth=90)
yaw, pitch = settle(1.0)["extra"]["camera"]
check(not err and angle_diff(yaw, 0.0) < 0.01, f"front turned by 90 degrees is the view from +x: {yaw}")
text, err, _ = agent.call("camera", azimuth=180, elevation=0)
yaw, pitch = settle(1.0)["extra"]["camera"]
check(not err and angle_diff(yaw, math.pi / 2) < 0.01 and abs(pitch) < 0.01, f"azimuth 180 alone is the view from +y: {yaw}, {pitch}")
text, err, _ = agent.call("camera", view="left", **{"from": "+x"})
check(err, f"view and from together are refused: {text}")

# 3. a manual camera ends follow
agent.ok("camera_mode", mode="follow")
check(settle(0.3)["live"]["cam"] == "follow", "follow")
text = agent.ok("camera", view="iso")
check(settle(0.3)["live"]["cam"] == "fixed" and "fixed" in text, f"a manual camera makes it fixed: {text}")

# 4. the section is in the picture of the snapshot and of render_view
text = agent.ok("camera", **{"from": "-y"})
text = agent.ok("set_section", state="on", axis="y", position=20)
text, err, png = agent.call("snapshot_view", width=800, height=450)
c = save("03-section-snapshot", png)
cap = count(c, (242, 158, 64))
check(cap > 2000, f"the cut is orange in the snapshot: {cap} pixels")
text, err, png = agent.call("render_view", **{"from": "-y", "width": 800, "height": 450})
check(png is not None and "Section on" in text, f"render_view says the section is on: {text}")
d = save("04-section-render-view", png)
cap2 = count(d, (222, 145, 59), "8%")
check(cap2 > 2000, f"the cut is orange in render_view: {cap2} pixels")
agent.ok("set_section", state="off")
text, err, png = agent.call("snapshot_view", width=800, height=450)
e = save("05-no-section", png)
n_e = count(e, (242, 158, 64))
check(n_e < 100, f"no orange without the section: {n_e}")

# 5. the X-ray of one body, with its transparency
agent.ok("add_cylinder", radius=8, height=50, at=[30, 20, 0])
agent.ok("camera", view="iso")
text, err, png = agent.call("snapshot_view", width=800, height=450)
f = save("06-solid", png)
agent.ok("set_xray", state="on", bodies=[2], transparency=0.9)
check(abs(settle(0.3)["extra"]["view"]["xray_transparency"] - 0.9) < 1e-6, "the transparency is set")
text, err, png = agent.call("snapshot_view", width=800, height=450)
g = save("07-xray-of-the-cylinder", png)
diff = subprocess.run(["convert", f, g, "-alpha", "off", "-compose", "difference", "-composite", "-colorspace", "Gray", "-format", "%[fx:mean*w*h]", "info:"], capture_output=True, text=True).stdout
check(float(diff or 0) > 800, f"the X-ray of body 2 is in the snapshot: the pictures differ in {diff} pixel units")
agent.close()
finish()
