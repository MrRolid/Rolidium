# Design notes

Designs that are written down before any code. Each note says what the feature is for, the method (from textbooks and published papers, named in the note), the steps in which it would be built, how it would be checked, and what it will not do. A note is a proposal: the decision to build it, and what was decided differently, goes to [DECISIONS.md](../DECISIONS.md) when the work starts.

| Note | What it is about | State |
|---|---|---|
| [shells-and-beams.md](shells-and-beams.md) | Shell and beam elements for thin-walled structures | first in line after 0.5.0-rc.2, before natural frequencies and buckling |
| [bonded-parts.md](bonded-parts.md) | Parts joined firmly for the analysis at the level of the mesh, for assemblies that cannot be merged into one body | proposal |
| [mesh-measurement.md](mesh-measurement.md) | Measuring an imported mesh (STL, a scan), drawing simple parts again, a map of deviations | the functions are made and tested (R4-2), the program does not use them yet |
| [mesh-import.md](mesh-import.md) | What the conversion of a mesh to a body can do today, and the causes of its failures by the cases they cost | measured in R4-2, the work is for 0.5.1 |
| [thread-cuts.md](thread-cuts.md) | Cuts through threads, and the exact helix | variant a) in the program, variant b) made and tested (R4-2), the program does not use it yet |
| [high-stress-export.md](high-stress-export.md) | The places of high stress as closed bodies for a slicer | proposal |
