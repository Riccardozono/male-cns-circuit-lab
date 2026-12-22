use circuit_core::learning;
use rquickjs::function::{Opt, This};
use rquickjs::{Array, Ctx, Exception, Function, Object, TypedArray};

pub(crate) fn install(ctx: Ctx<'_>) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    globals.set("nativeLearningUpdate", Function::new(ctx.clone(), update)?)?;
    globals.set(
        "nativeLearningReadout",
        Function::new(ctx.clone(), readout)?,
    )?;
    globals.set("nativeLearningInputs", Function::new(ctx.clone(), inputs)?)?;
    Ok(())
}

fn readout<'js>(
    ctx: Ctx<'js>,
    graph: Object<'js>,
    brain: Object<'js>,
    weights: TypedArray<'js, f64>,
    launch: f64,
) -> rquickjs::Result<Array<'js>> {
    let policy: Object = graph.get("learning")?;
    let nodes: TypedArray<u32> = policy.get("nodes")?;
    let count: u32 = policy.get("normalizationCount")?;
    let signal_count: usize = policy.get("signalCount")?;
    let offset: usize = policy.get("readoutOffset")?;
    let (nodes, weights) = unsafe { (nodes.as_slice(), weights.as_slice()) };
    let mut features = Vec::with_capacity(nodes.len());
    if graph.get::<_, bool>("full")? {
        let active: TypedArray<f32> = brain.get("activity")?;
        let active = unsafe { active.as_slice() };
        features.extend(
            nodes
                .iter()
                .map(|&i| f64::from(active.get(i as usize).copied().unwrap_or_default())),
        );
    } else {
        let active: TypedArray<f64> = brain.get("activity")?;
        let active = unsafe { active.as_slice() };
        features.extend(
            nodes
                .iter()
                .map(|&i| active.get(i as usize).copied().unwrap_or_default()),
        );
    }
    let (controls, features) =
        learning::readout(features, weights, count, signal_count, offset, launch)
            .map_err(|e| Exception::throw_message(&ctx, e))?;
    let result = Array::new(ctx.clone())?;
    result.set(0, TypedArray::new(ctx.clone(), controls)?)?;
    result.set(1, TypedArray::new(ctx, features)?)?;
    Ok(result)
}

fn inputs<'js>(
    ctx: Ctx<'js>,
    graph: Object<'js>,
    weights: TypedArray<'js, f64>,
    sensors: TypedArray<'js, f64>,
    mapping: u8,
    physics_gain: f64,
) -> rquickjs::Result<TypedArray<'js, f64>> {
    let visual: TypedArray<u8> = graph.get("inputChannels")?;
    let physics: TypedArray<i8> = graph.get("physicsChannels")?;
    let road: TypedArray<i8> = graph.get("roadChannels")?;
    let (weights, sensors, visual, physics, road) = unsafe {
        (
            weights.as_slice(),
            sensors.as_slice(),
            visual.as_slice(),
            physics.as_slice(),
            road.as_slice(),
        )
    };
    let values = learning::Mapping {
        visual,
        physics,
        road,
    }
    .inputs(weights, sensors, mapping, physics_gain)
    .map_err(|e| Exception::throw_message(&ctx, e))?;
    TypedArray::new(ctx, values)
}

fn update<'js>(
    ctx: Ctx<'js>,
    mean: TypedArray<'js, f64>,
    sigma: TypedArray<'js, f64>,
    scales: TypedArray<'js, f64>,
    trials: TypedArray<'js, f64>,
    groups: TypedArray<'js, u32>,
) -> rquickjs::Result<TypedArray<'js, f64>> {
    // Synchronous inputs remain rooted and are never written by Rust.
    let (mean, sigma, scales, trials, groups) = unsafe {
        (
            mean.as_slice(),
            sigma.as_slice(),
            scales.as_slice(),
            trials.as_slice(),
            groups.as_slice(),
        )
    };
    let result = learning::update(mean, sigma, scales, trials, groups)
        .map_err(|e| Exception::throw_message(&ctx, e))?;
    TypedArray::new(ctx, result)
}

pub fn bind(ctx: Ctx<'_>) -> rquickjs::Result<()> {
    let api: Object = ctx.globals().get("MaleCNSLearning")?;
    let strategy: Function = api.get("EvolutionStrategy")?;
    let proto: Object = strategy.get("prototype")?;
    proto.set("sample", Function::new(ctx.clone(), sample)?)?;
    proto.set("explore", Function::new(ctx.clone(), explore)?)?;
    api.set(
        "scaleMutation",
        Function::new(ctx.clone(), |v: Vec<f64>, c: Vec<f64>, factor: f64| {
            learning::scale_mutation(&v, &c, factor)
        })?,
    )?;
    api.set(
        "mirroredMutation",
        Function::new(ctx, |v: Vec<f64>, c: Vec<f64>| learning::mirror(&v, &c))?,
    )
}
fn sample<'js>(
    ctx: Ctx<'js>,
    This(state): This<Object<'js>>,
    random: Function<'js>,
    Opt(amount): Opt<f64>,
    Opt(stagnation): Opt<u32>,
    Opt(mirror): Opt<Option<Vec<f64>>>,
) -> rquickjs::Result<Vec<f64>> {
    let mean: Vec<f64> = state.get("mean")?;
    let sigma: Vec<f64> = state.get("sigma")?;
    let scale = learning::radius(amount.unwrap_or(0.16), stagnation.unwrap_or(0));
    let values = if let Some(seed) = mirror.flatten() {
        learning::sample(&mean, &sigma, &seed, scale, true)
    } else {
        let mut noise = Vec::with_capacity(mean.len());
        for _ in &mean {
            noise.push(learning::normal(random.call(())?, random.call(())?));
        }
        learning::sample(&mean, &sigma, &noise, scale, false)
    };
    values.map_err(|e| Exception::throw_message(&ctx, e))
}
fn explore<'js>(
    ctx: Ctx<'js>,
    This(state): This<Object<'js>>,
    stagnation: u32,
) -> rquickjs::Result<()> {
    if stagnation < 3 {
        return Ok(());
    }
    let sigma: Vec<f64> = state.get("sigma")?;
    let scales: Vec<f64> = state
        .get::<_, Object>("graph")?
        .get::<_, Object>("learning")?
        .get("scales")?;
    state.set(
        "sigma",
        learning::explore(&sigma, &scales, stagnation)
            .map_err(|e| Exception::throw_message(&ctx, e))?,
    )
}
