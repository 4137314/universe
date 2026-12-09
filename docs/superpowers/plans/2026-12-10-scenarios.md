# Scenarios A/B/C (survival loop, stage 5) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans.

**Goal:** Each new world draws a scenario from its seed: Alone 35 %, Survivors 40 % or Natives 25 %. The scenario switches people on or off and tunes how many artefacts the ruins hold.

**Spec:** `docs/superpowers/specs/2026-12-09-survival-loop-design.md`: §2, §7 and §8.

## Rulings

- **Draw.** `Scenario::of(seed)` is pure, so every peer derives the same scenario. It is still saved (spec §8), and a test pins the draw for seeds 0–5.
- **Alone.** The creatures stay, as animals: they are the only fauna, and food. They cannot be talked to; politics news and the credits/standing status are hidden. Artefacts ×2.
- **Survivors.** Today's behaviour. Artefacts ×1.
- **Natives.** Artefacts ×0.5. Slower trust and taboos are deferred.
- **Old worlds and arrivals.** Generation-1 worlds have no scenario, so everything is on. A planet reached by ship draws its own scenario (`fresh_destination` clears it).

## Task 1: everything above

- **Tests:**
  - `scenarios_follow_the_weights`;
  - `a_seed_keeps_its_scenario`;
  - `only_alone_worlds_are_empty_of_people`;
  - `alone_worlds_hold_more_artefacts`;
  - `saved_scenarios_stick_and_old_worlds_have_none`;
  - `old_saves_have_no_scenario` (inside `old_saves_load`);
  - `arrivals_leave_the_wreck_behind` (scenario cleared).
- Commit `feat(survival): scenarios: alone, survivors or natives, from the seed`.
