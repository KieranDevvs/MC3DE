# MC3DE working agreement

Read CONTRIBUTING.md and docs/port-checklist.md before starting work. Check Git status, recent commits and the relevant docs/formats/ notes. Preserve unrelated local changes. Ask Kieran when evidence leaves a question unresolved or instructions conflict. Do not guess.

## Work order

- Finish the career system first. Check G-04, G-05, C-01, C-03, C-05, C-06, S-01, X-21, U-04 and U-07 against the live checklist. The career priority supersedes the general ordering until all are checked.
- Then work from the first unchecked item down. Aim to close each item before moving on. If blocked by a later dependency, document the blocker and proceed to the next actionable item.
- Windows is the MVP. Skip E-10 (Linux) and M-04 (networking) until Kieran reopens them.
- Report items closed and the remaining open count. Use the checklist for current status.

## Evidence and documentation

- Trace behaviour and values to the executable or data. Cite FUN_ and DAT_ addresses, offsets and sources in your own words. Label inferences and record observed values with the game state.
- Keep game data, disc images, exports, Ghidra projects and decompiled output out of commits. Use synthetic test fixtures. Tests using local game data must skip when it is absent.
- Update the relevant docs/formats/<topic>.md alongside changes. Update docs/formats/inventory.md for format changes. Keep PC-only features clearly identified.
- Leave partial items unchecked and describe what works and what remains. Record interim behaviour under "Known guesses to replace" in docs/port-checklist.md with the evidence and remaining gaps. When resolved, tick the GU entry and explain how it was verified.
- Tick only verified work. Run ./tools/port-progress.ps1 -Update from the root whenever boxes change. Include checklist, counts and documentation in the same commit as the work.
- Commit at milestones. Identify checklist IDs, what was traced or implemented, verification and remaining gaps. Review the staged diff first.

## Verification

- Before committing, run dotnet test -c Release at the root and cargo test --workspace --release in engine/. Confirm both suites pass.
- Before golden comparisons after code changes, run cargo build --release -p mc3 in engine/, then python tools/golden.py from the root. Cargo tests can leave mc3.exe stale. Inspect image differences and establish their cause before updating baselines.
- Always pass --mute to mc3.exe for gameplay, simulations, screenshots and smoke checks. For audio tests prefer offline --sound-check.
- Prefer static evidence. For live checks, the local portable PCSX2 installation is under %USERPROFILE%\Documents\PCSX2. Check the current PINE configuration (previously slot 28011). Use tools/pine.py for live reads. Record observations and game state.
- Handle live checks independently where possible. PINE has no controller command, but writes to the game's pad reader supply button presses (docs/formats/race.md "Driving the game over PINE"). If required interaction is still unavailable, document the blocker and avoid repeated retries. Close the PCSX2 instance you launched as soon as there is no immediate further use.
- For hardware-only values after exhausting executable, BIOS and data evidence, use PCSX2 as the agreed reference. Record the decision and reopen if hardware evidence differs. Do not claim a physical console check.