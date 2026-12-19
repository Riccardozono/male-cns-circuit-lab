use circuit_core::neural::{Counts, Dense, Sparse, SparseState};
use rquickjs::{Array, Ctx, Object, Result, TypedArray};

pub fn dense<'js>(
    ctx: Ctx<'js>,
    graph: Object<'js>,
    brain: Object<'js>,
    iterations: u32,
    edges_enabled: bool,
    gains: Option<TypedArray<'js, f32>>,
) -> Result<Array<'js>> {
    let from: TypedArray<u32> = graph.get("from")?;
    let to: TypedArray<u32> = graph.get("to")?;
    let weights: TypedArray<f64> = graph.get("weights")?;
    let active: TypedArray<f64> = brain.get("activity")?;
    let injection: TypedArray<f64> = brain.get("injection")?;
    let groups: Option<TypedArray<u8>> = if gains.is_some() {
        let learning: Object = graph.get("learning")?;
        Some(learning.get("groups")?)
    } else {
        None
    };
    // These typed arrays belong to the worker's private JS context. No JS
    // executes while Rust reads them, and Rust writes only to its own buffers.
    let activity = unsafe { active.as_slice() }.to_vec();
    let from = unsafe { from.as_slice() };
    let to = unsafe { to.as_slice() };
    let weights = unsafe { weights.as_slice() };
    let injection = unsafe { injection.as_slice() };
    let gains = gains.as_ref().map(|values| unsafe { values.as_slice() });
    let groups = groups.as_ref().map(|values| unsafe { values.as_slice() });
    let [activity, next, sum] = Dense {
        from,
        to,
        weights,
        gains,
        groups,
    }
    .propagate(activity, injection, iterations, edges_enabled);
    let result = Array::new(ctx.clone())?;
    result.set(0, TypedArray::new(ctx.clone(), activity)?)?;
    result.set(1, TypedArray::new(ctx.clone(), next)?)?;
    result.set(2, TypedArray::new(ctx, sum)?)?;
    Ok(result)
}

pub fn sparse<'js>(
    ctx: Ctx<'js>,
    graph: Object<'js>,
    brain: Object<'js>,
    iterations: u32,
    edges_enabled: bool,
    gains: Option<TypedArray<'js, f32>>,
) -> Result<Array<'js>> {
    let offsets: TypedArray<u32> = graph.get("rowOffsets")?;
    let targets: TypedArray<u32> = graph.get("targets")?;
    let weights: TypedArray<f32> = graph.get("csrWeights")?;
    let inputs: TypedArray<u32> = graph.get("inputs")?;
    let core: TypedArray<u8> = graph.get("coreMask")?;
    let outputs: TypedArray<u8> = graph.get("outputMask")?;
    let activity: TypedArray<f32> = brain.get("activity")?;
    let next: TypedArray<f32> = brain.get("next")?;
    let active: TypedArray<u32> = brain.get("active")?;
    let drive: TypedArray<f32> = brain.get("inputDrive")?;
    let active_count: usize = brain.get("activeCount")?;
    let groups: Option<TypedArray<u8>> = if gains.is_some() {
        let learning: Object = graph.get("learning")?;
        Some(learning.get("groups")?)
    } else {
        None
    };
    let solver: Option<Object> = graph.get("solver")?;
    let budget: usize = solver
        .as_ref()
        .and_then(|value| value.get("activeNeuronBudget").ok())
        .unwrap_or(16_384);
    let threshold: f64 = solver
        .as_ref()
        .and_then(|value| value.get("activityThreshold").ok())
        .unwrap_or(0.0005);
    let minimum: f64 = solver
        .as_ref()
        .and_then(|value| value.get("edgeContributionThreshold").ok())
        .unwrap_or(0.0000005);
    // The worker owns the buffers and does not call JS while borrowing them.
    let offsets = unsafe { offsets.as_slice() };
    let targets = unsafe { targets.as_slice() };
    let weights = unsafe { weights.as_slice() };
    let inputs = unsafe { inputs.as_slice() };
    let core = unsafe { core.as_slice() };
    let outputs = unsafe { outputs.as_slice() };
    let drive = unsafe { drive.as_slice() };
    let gains = gains.as_ref().map(|values| unsafe { values.as_slice() });
    let groups = groups.as_ref().map(|values| unsafe { values.as_slice() });
    let activity = unsafe { activity.as_slice() }.to_vec();
    let next = unsafe { next.as_slice() }.to_vec();
    let active_indices = unsafe { active.as_slice() };
    let active = active_indices[..active_count].to_vec();
    let mut state = SparseState {
        activity,
        next,
        active,
    };
    let Counts {
        touched,
        core_count,
        peak,
    } = Sparse {
        offsets,
        targets,
        weights,
        inputs,
        core,
        outputs,
        gains,
        groups,
        budget,
        threshold,
        minimum,
    }
    .propagate(&mut state, drive, iterations, edges_enabled);
    let SparseState {
        activity,
        next,
        active,
    } = state;
    let result = Array::new(ctx.clone())?;
    result.set(0, TypedArray::new(ctx.clone(), activity)?)?;
    result.set(1, TypedArray::new(ctx.clone(), next)?)?;
    result.set(2, TypedArray::new(ctx, active)?)?;
    result.set(3, touched)?;
    result.set(4, core_count)?;
    result.set(5, peak)?;
    Ok(result)
}
