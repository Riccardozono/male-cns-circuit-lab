//! Worker-local clock. A control sample is held across physical steps.
//! The last tick must reach the two-lap judge before evolution replaces the cars.
use crate::trial::Tracker;
use rquickjs::{Array, Ctx, Function, Object, Result, Value, function::This};

fn slice<'js>(value: Object<'js>) -> Result<Value<'js>> {
    value.get::<_, Function>("slice")?.call((This(value),))
}

pub fn advance<'js>(ctx: Ctx<'js>, count: u32, mut trial: Option<&mut Tracker>) -> Result<String> {
    let globals = ctx.globals();
    let sim: Object = globals
        .get::<_, Function>("nativeCurrentSimulation")?
        .call(())?;
    let api: Object = globals.get("FlySim")?;
    let track: Object = sim.get("track")?;
    let graph: Object = sim.get("graph")?;
    let full = graph.get::<_, Option<bool>>("full")?.unwrap_or(false);
    let mode: String = sim.get("mode")?;
    let connected = mode == "connectome";
    let decoder: Option<Function> = sim.get("motorDecoder")?;
    let learning = connected && sim.get::<_, bool>("learningEnabled")?;
    let v3 = learning && sim.get::<_, String>("modelId")? == "v3";
    let dt: f64 = api.get("DT")?;
    let scale = track
        .get::<_, Option<f64>>("pixelsPerMeter")?
        .filter(|s| *s > 0.)
        .unwrap_or(1.);
    let map = track.get::<_, f64>("halfWidth")? < 20.;
    let bias: f64 = api.get(if map {
        "MAP_NEURAL_MOTOR_LAUNCH_BIAS"
    } else {
        "NEURAL_MOTOR_LAUNCH_BIAS"
    })?;
    let gain: f64 = api.get(if map {
        "MAP_PHYSICS_ADAPTER_GAIN"
    } else {
        "PHYSICS_ADAPTER_GAIN"
    })?;
    let gpu: Function = globals.get("nativeGpuBatch")?;
    let reset: Function = globals.get("nativeResetBatch")?;
    let sense: Function = api.get("sense")?;
    let physics: Function = api.get("physicsSense")?;
    let step: Function = api.get("neuralStep")?;
    let external: Function = api.get("neuralStateStep")?;
    let remember: Function = globals
        .get::<_, Object>("MaleCNSLearning")?
        .get("rememberActivity")?;
    let drive: Function = api.get("drive")?;
    let should_capture: Function = api.get("shouldCapturePracticeSnapshot")?;
    let capture: Function = api.get("capturePracticeState")?;
    let practice = Object::new(ctx.clone())?;
    practice.set("pixelsPerMeter", scale)?;
    let mut remaining = count;
    while remaining > 0
        && sim.get::<_, bool>("running")?
        && !trial.as_ref().is_some_and(|t| t.progress.done)
    {
        let cars: Array = sim.get("cars")?;
        let interval: u32 = sim.get("neuralInterval")?;
        let mut ticks: u32 = sim.get("ticks")?;
        let mut elapsed: f64 = sim.get("elapsed")?;
        let generation: u64 = sim.get("generation")?;
        let aligned = learning
            && !full
            && matches!(
                sim.get::<_, String>("rewardRevision")?.as_str(),
                "progress-7-moving-pace" | "progress-8-pace-recovery-margin"
            );
        if v3 && !full {
            practice.set("stagnation", sim.get::<_, u32>("stagnation")?)?;
            practice.set(
                "frontierProgress",
                sim.get::<_, Object>("safeLearningFrontier")?
                    .get::<_, f64>("progress")?,
            )?;
        }
        while remaining > 0 {
            remaining -= 1;
            let control = ticks % interval == 0;
            // A failed GPU dispatch restores CPU state in the bridge before returning None.
            let batch: Option<Array> = if control && full && connected {
                gpu.call(())?
            } else {
                None
            };
            elapsed += dt;
            sim.set("elapsed", elapsed)?;
            let mut alive = false;
            for entry in cars.iter::<Object>() {
                let car = entry?;
                if !car.get::<_, bool>("alive")? {
                    continue;
                }
                if control {
                    let brain: Object = car.get("brain")?;
                    let genome: Object = car.get("genome")?;
                    let speed: f64 = car.get::<_, Object>("vehicle")?.get("speedMps")?;
                    let launch = if speed.is_finite() && speed.abs() > 2. {
                        0.
                    } else {
                        bias
                    };
                    let mut outputs: Value = if let Some(batch) = &batch {
                        let packet: Object = batch.get(car.get::<_, usize>("id")?)?;
                        external.call((
                            graph.clone(),
                            brain.clone(),
                            genome.clone(),
                            packet.get::<_, Value>("active")?,
                            packet.get::<_, Value>("values")?,
                            launch,
                        ))?
                    } else {
                        let visual: Array = sense.call((track.clone(), car.clone()))?;
                        let inertial: Array = physics.call((car.clone(), track.clone()))?;
                        let vector: Array = visual
                            .as_object()
                            .get::<_, Function>("concat")?
                            .call((This(visual.clone()), inertial.clone()))?;
                        car.set("inputs", visual)?;
                        car.set("physicsInputs", inertial)?;
                        car.set("sensorVector", vector.clone())?;
                        let mut args = rquickjs::function::Args::new(ctx.clone(), 8);
                        args.push_arg(graph.clone())?;
                        args.push_arg(brain.clone())?;
                        args.push_arg(genome.clone())?;
                        args.push_arg(vector)?;
                        args.push_arg(mode != "off")?;
                        args.push_arg(true)?;
                        args.push_arg(gain)?;
                        args.push_arg(launch)?;
                        step.call_arg(args)?
                    };
                    if let Some(decoder) = decoder.as_ref().filter(|_| connected) {
                        car.set("slowOutputs", outputs)?;
                        outputs = decoder.call((car.clone(),))?;
                    }
                    car.set("slowOutputs", outputs)?;
                    if v3 && genome.get::<_, Value>("policyWeights")?.is_object() {
                        remember.call::<_, ()>((brain.clone(), speed))?;
                    }
                    if learning
                        && !full
                        && car.get::<_, f64>("lifetime")? >= 1.
                        && !car.get::<_, Value>("encodingContext")?.is_object()
                    {
                        let state = Object::new(ctx.clone())?;
                        state.set("sensors", slice(car.get("sensorVector")?)?)?;
                        state.set("activity", slice(brain.get("activity")?)?)?;
                        car.set("encodingContext", state)?;
                    }
                }
                let commands: Array = if connected {
                    car.get("slowOutputs")?
                } else {
                    let a = Array::new(ctx.clone())?;
                    a.set(0, 0.)?;
                    a.set(1, if mode == "straight" { 0.7 } else { 0. })?;
                    a.set(2, 0.)?;
                    a
                };
                drive.call::<_, ()>((track.clone(), car.clone(), commands, dt))?;
                alive |= car.get::<_, bool>("alive")?;
                if aligned {
                    car.set("practiceNextControlPhase", (ticks + 1) % interval)?;
                    car.set("practiceControlInterval", interval)?;
                }
                if v3 && !full && should_capture.call::<_, bool>((car.clone(), practice.clone()))? {
                    let state: Object = capture.call((car.clone(),))?;
                    state.set("bestProgress", car.get::<_, f64>("bestProgress")?)?;
                    car.set("practiceState", state)?;
                }
                if ticks % 6 == 0 {
                    let trail: Array = car.get("trail")?;
                    let point = Array::new(ctx.clone())?;
                    point.set(0, car.get::<_, f64>("x")?)?;
                    point.set(1, car.get::<_, f64>("y")?)?;
                    trail.set(trail.len(), point)?;
                    if trail.len() > 160 {
                        trail
                            .as_object()
                            .get::<_, Function>("shift")?
                            .call::<_, ()>((This(trail),))?;
                    }
                }
            }
            ticks += 1;
            sim.set("ticks", ticks)?;
            let done = if let Some(judge) = trial.as_deref_mut() {
                judge.record(&cars, generation, elapsed, scale, decoder.is_some())?
            } else {
                false
            };
            if !alive {
                if connected && decoder.is_none() {
                    sim.get::<_, Function>("evolve")?
                        .call::<_, ()>((This(sim.clone()),))?;
                    reset.call::<_, ()>(())?;
                } else {
                    sim.set("running", false)?;
                }
                break;
            }
            if done {
                break;
            }
        }
    }
    globals.get::<_, Function>("nativeSnapshot")?.call(())
}
