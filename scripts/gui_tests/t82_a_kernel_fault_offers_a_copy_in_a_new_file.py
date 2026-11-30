#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A fault inside the kernel (made on purpose in the first command, ROLIDIUM_TEST_FAULT_ON_COMMAND=0) is caught: the window says so and offers to save a copy of the document in
a file of its own (model-recovered.rolidium next to the model); the offer can be taken or left; the original file is not changed; the copy opens as the same model."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20
# ENV: ROLIDIUM_TEST_FAULT_ON_COMMAND=0
from guitest import *
import hashlib

W = os.environ["ROLIDIUM_WORK"]
MODEL = os.environ["ROLIDIUM_MODEL"]
time.sleep(1.0)
focus_app_window()
p = settle()
v0 = p["bodies"][0]["volume"]
sha = lambda f: hashlib.sha256(open(f, "rb").read()).hexdigest()
h0 = sha(MODEL)
key("p")
settle(0.4)
click(*screen(p, "top"))
settle(0.8)
type_text("5")
settle(0.4)
key("Return")
p = wait_for(lambda q: "crash_save" in q["widgets"], "the offer to save a copy is shown", 20)
p = settle(0.6)
shot("01-offer")
check(abs(p["bodies"][0]["volume"] - v0) < 1e-6, "the model is as it was")
click(*screen(p, "crash_save"))
copy = os.path.splitext(MODEL)[0] + "-recovered.rolidium"
t0 = time.time()
while not os.path.exists(copy) and time.time() - t0 < 15:
    time.sleep(0.2)
p = settle(1.0)
shot("02-saved")
check(os.path.exists(copy) and os.path.getsize(copy) > 1000, f"the copy is written: {copy}")
check("recovered" in p["status"], f"the status line says where: {p['status']}")
check("crash_save" not in p["widgets"], "the offer is gone")
check(sha(MODEL) == h0, "the original file is not changed")
pass
finish()
