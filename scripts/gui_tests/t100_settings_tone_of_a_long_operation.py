#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Settings (B5): the tone of a long operation can be switched off and on and its time in seconds is chosen (10 s by default); the choice is saved in the settings file."""
# FIXTURE: box 10 10 10
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "settings_button"))
p = settle(0.6)
check("long_beep_checkbox" in p["widgets"], "the Settings window has the checkbox of the tone of a long operation")
shot("01-settings")
conf = os.path.join(os.environ["ROLIDIUM_WORK"], "rolidium", "settings.conf")
click(*screen(p, "long_beep_checkbox"))
p = settle(0.6)
text = open(conf).read()
check("long_beep=false" in text, f"switched off and saved: {[l for l in text.splitlines() if 'beep' in l]}")
click(*screen(p, "long_beep_checkbox"))
p = settle(0.6)
text = open(conf).read()
check("long_beep=true" in text and "long_beep_secs=10" in text, f"switched on again, 10 s by default: {[l for l in text.splitlines() if 'beep' in l]}")
shot("02-settings-on")
finish()
