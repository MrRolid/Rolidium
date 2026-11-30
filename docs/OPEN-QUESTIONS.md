# Open questions for the community

Decisions that are made but not settled: the program does one thing now, and we would like to hear from the people who use it whether it suits them. Each item says what the
program does today, why, what the other choices are, and what changes if the answer is different. Tell us in an issue or in the feedback form of the program
(*Report a bug or an idea*); the answer of a person who works with the program every day counts more than the opinion of its authors. Decisions with their reasons are in
[DECISIONS.md](DECISIONS.md), what is planned in the [roadmap](ROADMAP.md).

## 1. Esc ends the tool that is on (Pull, Move, Shell and the others)

**Today (since 0.3.2-dev.241):** Esc takes back what is in progress and also ends the tool: the pull that was being dragged, the typed distance, the preview, the panel, the section or X-ray that
the tool turned on, the profile and the path of a sweep. The tool you chose is not on any more (the Select tool is). Undo, Redo, New, Open and the import of a file end the tool in the
same way (`App::end_tools`, D83). Before, Esc dropped only what was in progress and the tool stayed on.

**Why:** a tool that survived a step back or a new document showed things that belonged to the old state of the document (the profile of a sweep that no longer existed, a preview of a body
that was gone), and the person had no way to see which tool was still on.

**The choices:**
* *As it is:* Esc ends the tool. Press the letter of the tool (P, M, ...) to go on pulling or moving.
* *Esc twice:* the first Esc takes back what is in progress and leaves the tool on, the second ends it (what most drawing programs do).
* *Esc only takes back:* the tool stays until another one is chosen; Undo, Redo, New and Open still end it, because the document changed under it.

**What we ask:** when you pull several faces one after another, do you press Esc between them and expect to go on pulling, or do you expect to be back in Select? If the answer
is "go on pulling", the second choice is the one to make.

(The person who tested this change has not decided yet; this list was started for that.)
