# Design notes

Designs that are written down before any code. Each note says what the feature is for, the method (from textbooks and published papers, named in the note), the steps in which it would be built, how it would be checked, and what it will not do. A note is a proposal: the decision to build it, and what was decided differently, goes to [DECISIONS.md](../DECISIONS.md) when the work starts.

| Note | What it is about | State |
|---|---|---|
| [shells-and-beams.md](shells-and-beams.md) | Shell and beam elements for thin-walled structures | first in line after 0.5.0-rc.2, before natural frequencies and buckling |
| [bonded-parts.md](bonded-parts.md) | Parts joined firmly for the analysis at the level of the mesh, for assemblies that cannot be merged into one body | proposal |
| [mesh-measurement.md](mesh-measurement.md) | Measuring an imported mesh (STL, a scan), drawing simple parts again, a map of deviations | proposal |
| [high-stress-export.md](high-stress-export.md) | The places of high stress as closed bodies for a slicer | proposal |
