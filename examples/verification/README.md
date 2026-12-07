# Ready files of the verification cases (RLD-VER-001)

Each file holds a body, the material, the held faces, the load and the size of the elements of a case of the verification basis
[`docs/verification/RLD-VER-001-en.md`](../../docs/verification/RLD-VER-001-en.md) that the solver runs. Open it and press **Calculate** in the panel Analysis (the tool `analyze` of the MCP calculates the setup saved in the file too). The numbers are the same as in the document: the steel of the cases with E = 2.0E+11 Pa is the material **steel E 200 GPa** of the table of materials (the strengths of it are those of S235; they
play no part in these cases). The size of the elements in the files is a coarse one (a few seconds to a minute); the suite `rolidium --verify --level L2` calculates every case on three meshes and compares the
results with the references by the rules of the document.

| file | what the document gives | the result of the program (the file as it is) | deviation |
|---|---|---|---|
| `T-01-tension-of-a-round-bar.rolidium` | the elongation u(L) = F L / (E A) = 2.54648E-06 m (a quarter of the bar by the symmetry, 1000 N / 4) | the largest movement 2.5485E-03 mm | +0.08 % |
| `B-01-cantilever-rectangle-Fy.rolidium` | u_y(B) of the cantilever 0.2 x 0.1 m, L = 2 m, 1 N across the end, with the shear deformation: 2.0156E-07 m (Euler: 2.000E-07 m) | 2.0116E-04 mm | -0.20 % |
| `B-02-cantilever-circle-Fy.rolidium` | u_y(B) of the cantilever of a circle R = 0.1 m, 1 N, with the shear deformation: 1.7068E-07 m (Euler: 1.6977E-07 m) | 1.7018E-04 mm | -0.29 % |
| `B-04-cantilever-tube-Fy.rolidium` | u_y(B) of the tube 80 x 8 mm, L = 5 m, 500 N across the end (case 2): 8.7751E-02 m | 87.743 mm | -0.01 % |
| `B-05-cantilever-bar-F.rolidium` | the deflection u(B) = F L^3 / (3 E I) of the bar 10 x 20 mm, L = 300 mm, 200 N: 1.2857 mm (E = 210000 MPa, steel S235) | 1.2877 mm | +0.16 % |
| `P-01-thick-tube-pressure.rolidium` | the tube 80 x 8 mm under 10 MPa inside, open ends (a quarter by the symmetry): the hoop stress 4.5556E+07 Pa inside, 3.5556E+07 Pa outside; the movement along the axis, worked out from them, is L nu (sigma_theta + sigma_r) / E = 0.04267 mm | the largest movement 0.0433 mm (along the axis) | +1.5 % |

The largest movement of the report is the number to read; for a bar loaded at its end it is the movement of the end. The stress that the report gives as the largest is that at the clamp (a place
where the theory has no value, RLD-VER-001 8.3); the references of the stress are in the suite (the stress at the middle of the length, away from the clamp and from the load).

The cases that need a moment at the end (B-01 and B-02 with Mx, My, Mz), a self-weight, a stepped bar with a load inside it or a simple support are not here: the panel has no such load or support yet. The suite
runs the moments (the load `Load::Moment` of the solver) and lists the others as ignored with the reason.
