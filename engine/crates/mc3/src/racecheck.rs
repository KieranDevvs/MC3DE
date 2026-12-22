//! `--race-check SECS` (port tooling, G-11): runs the race named by `--race` three times without a window. First the player's
//! car stands at its start while the opponents drive, for at most SECS of game time; then the player's car is put on
//! each of its checkpoints in turn until the race ends; last it is driven, with the controls, along the line of the
//! opponent that finished first (`drive`). One line of results each. `MC3_RACE_TRACE=<racer index>` also
//! traces that opponent twice a second (every step with `MC3_RACE_FINE=1`).
use super::*;

/// A place of a recorded line and how far the race was there: (laps left negated, checkpoints passed).
type LinePoint = (Vec3, (i32, u32));

fn passed(r: &race::Racer) -> (i32, u32) {
    (-(r.laps_left as i32), r.passed as u32)
}

/// What a run left.
struct Outcome {
    seconds: f32,
    text: String,
    /// Per opponent: laps left, finish time and its place ten times a second.
    lines: Vec<(i32, Option<f32>, Vec<LinePoint>)>,
}

fn load(args: &Args) -> Result<Game> {
    let mut a = args.clone();
    a.replay_seed = None;
    let game = Game::load(&a)?;
    anyhow::ensure!(game.race.is_some(), "no race loaded");
    anyhow::ensure!(game.world.is_some() && game.car.is_some(), "no car or world");
    Ok(game)
}

fn step(game: &mut Game, controls: Controls) {
    game.tick(controls, PHYSICS_DT);
    game.impacts.clear();
}

/// What the car's body touches: (surface name or tag, point, normal, depth).
fn touching(world: &World, car: &Car) -> Vec<(String, Vec3, Vec3, f32)> {
    let mut out = Vec::new();
    for &col in world.physics.bodies[car.chassis].colliders() {
        for pair in world.physics.narrow_phase.contact_pairs_with(col) {
            let other = if pair.collider1 == col { pair.collider2 } else { pair.collider1 };
            let Some(o) = world.physics.colliders.get(other) else { continue };
            for m in pair.manifolds() {
                for p in m.points.iter().filter(|p| p.dist < 0.02) {
                    let c1 = &world.physics.colliders[pair.collider1];
                    let at = c1.position().transform_point(p.local_p1);
                    let b = o.parent().and_then(|h| world.physics.bodies.get(h).map(|b| (h.into_raw_parts().0, b.body_type(), b.mass(), b.translation(), b.linvel())));
                    out.push((format!("{} {:?} {b:?}", o.user_data, o.shape().shape_type()), at, m.data.normal, p.dist));
                }
            }
        }
    }
    out
}

/// The opponents' own drive.
fn opponents(args: &Args, limit: f32) -> Result<Outcome> {
    let mut game = load(&Args { race_line: true, ..args.clone() })?;
    let mut lines: Vec<Vec<LinePoint>> = vec![Vec::new(); game.opponents.len()];
    let mut ticks = 0u32;
    let racing = |o: &OpponentCar| o.competitor && !o.cop && o.local.is_none();
    let total = game.opponents.iter().filter(|o| racing(o)).count();
    let trace: Option<usize> = std::env::var("MC3_RACE_TRACE").ok().and_then(|v| v.parse().ok());
    let fine = std::env::var_os("MC3_RACE_FINE").is_some();
    let mut seconds = 0.0;
    // The car's place 10 s ago and how long it has stood, for the report.
    let mut last: Vec<(Vec3, f32)> = vec![(Vec3::ZERO, 0.0); game.opponents.len()];
    let mut worst = vec![0.0f32; game.opponents.len()];
    while seconds < limit {
        step(&mut game, Controls::default());
        seconds += PHYSICS_DT;
        ticks += 1;
        let Some(world) = &game.world else { break };
        for (i, o) in game.opponents.iter().enumerate() {
            let at = o.car.pose(world).w_axis.truncate();
            if ticks % LINE_STEPS == 0 && o.progress.racer.finished.is_none() && game.race.as_ref().is_some_and(|(_, c)| c.state == 4) {
                lines[i].push((at, passed(&o.progress.racer)));
            }
            if o.progress.racer.finished.is_some() || 5.0 < at.distance(last[i].0) {
                last[i] = (at, seconds);
            } else if game.race.as_ref().is_some_and(|(_, c)| c.state == 4) {
                worst[i] = worst[i].max(seconds - last[i].1);
            }
            // `MC3_RACE_TRACE=racer`: that racer twice a second.
            if trace == Some(i) && (fine || (seconds * 2.0).fract() < PHYSICS_DT * 2.0) {
                let pose = o.car.pose(world);
                let sim = o.car.sim.as_ref();
                println!(
                    "{seconds:.1} at {:.1},{:.1},{:.1} z {:.2},{:.2} up {:.2} speed {:.1} gear {:?} in {:?} mode {} n {} gave {} launch {} goal {:.1} v {:.1} next {:?} cand {} {:.2} touching {:?}",
                    at.x, at.y, at.z, pose.z_axis.x, pose.z_axis.z, pose.y_axis.y, o.car.speed(world), sim.map(|s| s.trans.gear), sim.map(|s| (s.inputs.throttle, s.inputs.brake, s.inputs.handbrake, s.inputs.steer)),
                    o.recovery.mode, o.recovery.count, o.recovery.gave_up, o.launch, o.driver.goal.pos, o.driver.target_speed, o.progress.racer.next,
                    o.recovery.candidate, o.recovery.candidate_time, touching(world, &o.car)
                );
                if let Some(r) = &o.route {
                    let wp = |w: &ai_route::Waypoint| (w.x.round(), w.z.round(), w.radius.round());
                    println!("  window {:?} last {:?} steps {} nav {:?} wall {:.1}", r.window.waypoints.iter().map(wp).collect::<Vec<_>>(), r.window.last_passed.as_ref().map(wp), r.planner.steps(), o.nav.as_ref().map(|n| (n.current, n.corridor.cells.len(), n.pending, n.turn.turn)), o.wall);
                }
            }
        }
        if game.opponents.iter().filter(|o| racing(o)).all(|o| o.progress.racer.finished.is_some()) {
            break;
        }
    }
    let world = game.world.as_ref().context("world")?;
    let done = game.opponents.iter().filter(|o| racing(o) && o.progress.racer.finished.is_some()).count();
    let mut text = format!("finished {done}/{total}, longest stop {:.0} s", worst.iter().copied().fold(0.0, f32::max));
    for o in game.opponents.iter().filter(|o| racing(o) && o.progress.racer.finished.is_none()) {
        let p = o.car.pose(world).w_axis;
        let r = &o.progress.racer;
        text += &format!("; racer {} {} passed {}/{} laps left {} at {:.0},{:.0},{:.0}", o.id, o.vp, r.passed, o.progress.checkpoints.len(), r.laps_left, p.x, p.y, p.z);
    }
    let lines = game.opponents.iter().zip(lines).filter(|(o, _)| racing(o)).map(|(o, l)| (o.progress.racer.laps_left, o.progress.racer.finished, l)).collect();
    Ok(Outcome { seconds, text, lines })
}

/// The player over its checkpoints.
fn player(args: &Args) -> Result<Outcome> {
    let mut game = load(args)?;
    let (mut seconds, mut wait, mut no_ground, mut places) = (0.0f32, 0.0f32, 0, 0);
    // The checkpoint the car was last put on, and how often in a row.
    let mut tries = (None, 0);
    while seconds < 1200.0 {
        step(&mut game, Controls::default());
        seconds += PHYSICS_DT;
        wait -= PHYSICS_DT;
        let Some((progress, clock)) = &game.race else { break };
        if 6 <= clock.state {
            // Through the finish wait to the results.
            for _ in 0..(8.0 / PHYSICS_DT) as u32 {
                step(&mut game, Controls::default());
                seconds += PHYSICS_DT;
            }
            break;
        }
        if clock.state != 4 || 0.0 < wait || progress.racer.finished.is_some() {
            continue;
        }
        let Some(k) = progress.racer.next else { continue };
        let key = Some((k, progress.racer.laps_left));
        tries = if tries.0 == key { (key, tries.1 + 1) } else { (key, 0) };
        if tries.1 == 20 {
            break;
        }
        let at = progress.checkpoints[k].position;
        places += 1;
        // The control channel's height above the race file's point.
        no_ground += u32::from(!game.teleport_to(at + Vec3::Y * 1.5, 0.0, "race check"));
        wait = 0.25;
    }
    Ok(Outcome { seconds, text: format!("{}, placed {places}, no ground {no_ground}", player_text(&game)?), lines: Vec::new() })
}

fn player_text(game: &Game) -> Result<String> {
    let (progress, clock) = game.race.as_ref().context("race gone")?;
    let r = &progress.racer;
    Ok(format!(
        "state {}, finished {:?}, won {:?}, place {}, passed {}/{}, laps left {}, next {:?}",
        clock.state,
        r.finished,
        progress.won,
        game.places.first().copied().unwrap_or(0),
        r.passed,
        progress.checkpoints.len(),
        r.laps_left,
        r.next,
    ))
}

/// Steps between two points of a recorded line.
const LINE_STEPS: u32 = 6;

/// The player's car driven along a recorded line: it steers for the point some way ahead and keeps the line's own speed
/// a little under; after standing it backs up, and after ten seconds it is put back on the line, as it is
/// before a checkpoint it has missed.
fn drive(args: &Args, points: &[LinePoint]) -> Result<Outcome> {
    let mut game = load(args)?;
    let line: Vec<Vec3> = points.iter().map(|p| p.0).collect();
    let mut missed = 0.0f32;
    let (mut seconds, mut k, mut still, mut back, mut lost, mut resets) = (0.0f32, 0usize, 0.0f32, 0.0f32, 0.0f32, 0);
    let mut controls = Controls::default();
    let spacing = PHYSICS_DT * LINE_STEPS as f32;
    while seconds < 1200.0 {
        step(&mut game, std::mem::take(&mut controls));
        seconds += PHYSICS_DT;
        let Some((progress, clock)) = &game.race else { break };
        if 6 <= clock.state {
            for _ in 0..(8.0 / PHYSICS_DT) as u32 {
                step(&mut game, Controls::default());
            }
            break;
        }
        if clock.state != 4 || progress.racer.finished.is_some() {
            continue;
        }
        let (Some(world), Some(car)) = (&game.world, &game.car) else { break };
        let pose = car.pose(world);
        let at = pose.w_axis.truncate();
        let speed = car.speed(world);
        // The nearest point of the next 60 of the line.
        let near = (k..line.len().min(k + 60)).min_by(|&a, &b| at.distance_squared(line[a]).total_cmp(&at.distance_squared(line[b]))).unwrap_or(k);
        lost = if k < near { 0.0 } else { lost + PHYSICS_DT };
        k = near;
        let have = passed(&progress.racer);
        missed = if have < points[k].1 { missed + PHYSICS_DT } else { 0.0 };
        if 2.0 < missed {
            k = points.iter().rposition(|p| p.1 <= have).unwrap_or(0).saturating_sub(12);
        }
        if 10.0 < lost || 2.0 < missed {
            (lost, missed) = (0.0, 0.0);
            resets += 1;
            k = (k + 5).min(line.len().saturating_sub(2));
            let d = line[k + 1] - line[k];
            game.teleport_to(line[k] + Vec3::Y * 0.5, f32::atan2(-d.x, -d.z), "race check");
            continue;
        }
        let ahead = 6.0 + 0.45 * speed.abs();
        let goal = line[k..].iter().copied().find(|p| ahead < p.distance(at)).or(line.last().copied()).unwrap_or(at) - at;
        let (side, front) = (goal.dot(pose.x_axis.truncate()), -goal.dot(pose.z_axis.truncate()));
        // The slowest the line goes over the braking distance ahead.
        let reach = (speed.max(0.0) * 1.5 / spacing / 20.0) as usize + 3;
        let slow = |i: usize| line.get(i + 1).map_or(f32::MAX, |p| p.distance(line[i]) / spacing);
        let want = (k..(k + reach.max(12)).min(line.len())).map(slow).fold(f32::MAX, f32::min).clamp(6.0, 60.0) * 0.92;
        still = if speed.abs() < 1.0 { still + PHYSICS_DT } else { 0.0 };
        if 1.5 < still {
            (still, back) = (0.0, 1.5);
        }
        back -= PHYSICS_DT;
        let steer = (f32::atan2(-side, front) * 1.6).clamp(-1.0, 1.0);
        controls = if 0.0 < back {
            Controls { brake: 1.0, steer: -steer, ..Default::default() }
        } else {
            Controls { throttle: if speed < want { 1.0 } else { 0.0 }, brake: if want * 1.15 < speed { 1.0 } else { 0.0 }, steer, ..Default::default() }
        };
    }
    let mut text = format!("{}, put back {resets}", player_text(&game)?);
    if let Some(a) = &game.autocross {
        text += &format!(", autocross target {:.2}", a.target);
    }
    if let Some((p, _)) = &game.race {
        text += &format!(", best lap {:.2}", p.racer.best_lap);
    }
    Ok(Outcome { seconds, text, lines: Vec::new() })
}

pub fn run(args: &Args, limit: f32) -> Result<()> {
    let name = args.race.as_deref().context("--race-check needs --race")?;
    let kind = load(args)?.race.map(|(_, c)| race::RACE_TYPES.get(c.race_type).copied().unwrap_or("?")).unwrap_or("?");
    let a = opponents(args, limit)?;
    println!("race-check {name} [{kind}] opponents {:.0} s: {}", a.seconds, a.text);
    let p = player(args)?;
    println!("race-check {name} [{kind}] player {:.0} s: {}", p.seconds, p.text);
    // The first to finish, else the one with the fewest laps left.
    let line = a.lines.iter().filter(|l| 20 < l.2.len()).min_by(|x, y| (x.0, x.1.unwrap_or(f32::MAX)).partial_cmp(&(y.0, y.1.unwrap_or(f32::MAX))).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(l) = line {
        let d = drive(args, &l.2)?;
        println!("race-check {name} [{kind}] driven {:.0} s: {}", d.seconds, d.text);
    }
    Ok(())
}
