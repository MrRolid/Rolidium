# Strength analysis: examples for `rolidium analyze` (a prototype, docs/SIMULATION.md)

Run from this folder (the program is `rolidium`, or `rolidium-cli` in the tar.gz; `rolidium cli analyze` also works):

```
rolidium cli run beam-build.txt --file beam.rolidium --save
rolidium analyze beam.txt
```

* `beam.txt`: a cantilever beam 100 x 10 x 10 mm, steel, 100 N across the free end. The result can be compared with the theory: the deflection of the free end 0.192 mm, the bending stress in the middle 30 MPa.
* `bracket.txt`: the L-bracket `../models/01-bracket.rolidium` (made by `../01-bracket.txt`), aluminium, held by the bottom of the plate, 200 N sideways on the top of the wall.

Both write a picture of the von Mises stress on the deformed part (the deformation is drawn larger than it is). The result is an estimate: see what it does not know in `docs/SIMULATION.md`.
