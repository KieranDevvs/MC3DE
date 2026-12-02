# Memory-card saves (X-21, started 2026-12-02)

The memory-card manager is a job queue: each request stores a job id and hands a named job to a worker thread.

- **Submit** FUN_001B1358(manager, job id, out id, name, arg, flag, wait): unless `wait` is set and a job is already
  pending (manager +4 ≠ 0), it posts `name` / `arg` to the worker with FUN_00543350(manager +0x2941C, …) and on
  success stores the job id in `*out`. FUN_001B13C8 is the variant that writes the id to manager +4.
- **CreateSavegame** FUN_001AEFA8 (job 0x0B, string 0x639F35): when manager +0x29420 is clear it first runs
  FUN_001AF5F0(manager, 1, 1) and sets manager +4 = 10; otherwise it submits job 0x0B. (It also formats the debug log
  path `c:\MC_Career_log_%s.txt`, 0x639F1E.)
- **SaveCareerData** FUN_001B0068 (job 0x65, string 0x63A2BA): stores three flag bytes at manager +0x29440..+0x29442,
  increments the save counter +0x29424 and submits job 0x65 with the buffer at +0x29454 (out id +0x2943C); without
  its third argument it sets manager +4 = 100.
- Other job names: `GetAllSavegamesOnCard` (0x63A160, used at 0x1AF630), `SaveRaceEditorData` (0x63A5FB). The
  icon file is written as `/%s/icon.sys` (0x640C2B, used at 0x236E6C); the icon itself is psx2icon.md.

Open: the worker's job handlers (the card file names, the career buffer at manager +0x29454 and its layout, any
checksum), the options block, and the race-editor save.
