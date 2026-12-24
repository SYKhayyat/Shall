First read /home/shaul/shall-hunt/tasks/common.md (sandbox rules). Your NAME is verify3.
You are a SKEPTIC. Other agents reported bugs; try to DISPROVE each one in: shtar.md, sidebyside.md, parsing.md, commands.md (under /home/shaul/shall-hunt/reports/).
For every finding: rebuild the repro from scratch in your own box NAME (do not reuse their run/ folders), then check
whether it is (a) caused by an unrealistic stub or sandbox, e.g. a writable /home — real users cannot write there;
(b) documented or tested as intended; (c) overstated in severity. Check how the real program behaves before accepting
a stub. Write reports/verify3.md as you go, one entry per finding:
### CONFIRMED | OVERSTATED | INTENDED | NOT-REPRODUCED — original title
then the shortest repro you ran, its verbatim output, the corrected severity and one line of why.
Then touch reports/verify3.done.
